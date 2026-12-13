//! Authenticated HTTP с 401 → refresh/login → один retry.

use std::sync::Arc;

use parking_lot::Mutex;
use reqwest::{Client, Method, RequestBuilder, Response, StatusCode};
use tokio::sync::Mutex as AsyncMutex;

use crate::auth::{self, login_to_tokens, refresh_to_tokens};
use crate::config::Config;
use crate::error::{Error, Result};
use crate::session::Session;

/// Общий HTTP-слой клиента.
pub struct HttpTransport {
    /// reqwest client.
    pub http: Client,
    /// Конфиг хостов.
    pub config: Config,
    /// Сессия.
    pub session: Arc<Session>,
    /// Mutex reauth (один полёт на пачку 401).
    reauth: AsyncMutex<()>,
    /// Флаг: reauth уже идёт (для waiters через async mutex достаточно).
    _marker: Mutex<()>,
}

impl HttpTransport {
    /// Создаёт транспорт.
    pub fn new(http: Client, config: Config, session: Arc<Session>) -> Self {
        Self {
            http,
            config,
            session,
            reauth: AsyncMutex::new(()),
            _marker: Mutex::new(()),
        }
    }

    /// Базовые заголовки API.
    pub fn apply_api_headers(&self, builder: RequestBuilder, access_token: &str) -> RequestBuilder {
        builder
            .header("Accept", "application/json, text/plain, */*")
            .header("x-frontend", &self.config.frontend_header)
            .header("Authorization", format!("Bearer {access_token}"))
    }

    /// Refresh → fallback Login; обновляет session.
    pub async fn reauth(&self) -> Result<()> {
        let _guard = self.reauth.lock().await;
        // После ожидания другой поток мог уже обновить токены.
        let snap = self.session.snapshot();
        if let (Some(access), Some(refresh)) =
            (snap.access_token.clone(), snap.refresh_token.clone())
        {
            match auth::refresh(&self.http, &self.config, &access, &refresh).await {
                Ok(refreshed) => {
                    self.session
                        .set_tokens(refresh_to_tokens(&refreshed, &refresh));
                    return Ok(());
                }
                Err(e) => {
                    tracing::warn!("Cassandra refresh не удался: {e}");
                }
            }
        }
        let email = self.session.email().unwrap_or_default();
        let password = self.session.password().unwrap_or_default();
        if email.is_empty() || password.is_empty() {
            return Err(Error::auth(
                "reauth: нет refresh и нет email/password для login",
            ));
        }
        let login = auth::login(&self.http, &self.config, &email, &password).await?;
        self.session.set_tokens(login_to_tokens(&login));
        self.session.set_email(&email);
        Ok(())
    }

    /// Выполняет запрос к API с Bearer; при 401 — reauth и один retry.
    pub async fn api_request(
        &self,
        method: Method,
        path: &str,
        body: Option<serde_json::Value>,
    ) -> Result<Response> {
        let url = join_url(&self.config.api_base, path);
        let do_once = |token: String| {
            let mut builder = self.http.request(method.clone(), &url);
            builder = self.apply_api_headers(builder, &token);
            if let Some(ref b) = body {
                builder = builder.header("Content-Type", "application/json").json(b);
            }
            builder
        };

        let token = self.session.access_token().ok_or(Error::NotAuthenticated)?;
        let response = do_once(token).send().await?;
        if response.status() != StatusCode::UNAUTHORIZED {
            return Ok(response);
        }

        self.reauth().await?;
        let token = self.session.access_token().ok_or(Error::NotAuthenticated)?;
        Ok(do_once(token).send().await?)
    }

    /// Текст ответа; ошибка если !success.
    pub async fn api_text(
        &self,
        method: Method,
        path: &str,
        body: Option<serde_json::Value>,
    ) -> Result<(StatusCode, String)> {
        let response = self.api_request(method, path, body).await?;
        let status = response.status();
        let text = response.text().await.unwrap_or_default();
        Ok((status, text))
    }

    /// JSON-ответ; при !success — Error::HttpStatus.
    pub async fn api_json<T: serde::de::DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        body: Option<serde_json::Value>,
    ) -> Result<T> {
        let (status, text) = self.api_text(method, path, body).await?;
        if !status.is_success() {
            return Err(Error::http_status(status.as_u16(), text));
        }
        serde_json::from_str(&text).map_err(|e| Error::Decode(format!("{e}; body={text}")))
    }

    /// Negotiate SignalR (POST) с 401-retry.
    pub async fn negotiate(
        &self,
        hub_path: &str,
        email: Option<&str>,
        extra_query: &[(&str, &str)],
    ) -> Result<String> {
        let mut url = url::Url::parse(&join_url(
            &self.config.api_base,
            &format!("/hubs/{hub_path}/negotiate"),
        ))?;
        {
            let mut q = url.query_pairs_mut();
            q.append_pair("negotiateVersion", "1");
            for (k, v) in extra_query {
                q.append_pair(k, v);
            }
            if let Some(email) = email.map(str::trim).filter(|e| !e.is_empty()) {
                q.append_pair("email", email);
            }
        }

        let send = |token: String| {
            self.apply_api_headers(self.http.post(url.clone()), &token)
                .header("Content-Type", "application/json")
        };

        let token = self.session.access_token().ok_or(Error::NotAuthenticated)?;
        let mut response = send(token).send().await?;
        if response.status() == StatusCode::UNAUTHORIZED {
            self.reauth().await?;
            let token = self.session.access_token().ok_or(Error::NotAuthenticated)?;
            response = send(token).send().await?;
        }
        let status = response.status();
        let text = response.text().await.unwrap_or_default();
        if !status.is_success() {
            return Err(Error::http_status(status.as_u16(), text));
        }
        let data: serde_json::Value = serde_json::from_str(&text)?;
        if let Some(err) = data.get("error").and_then(|v| v.as_str()) {
            return Err(Error::signalr(err.to_string()));
        }
        let token = data
            .get("connectionToken")
            .or_else(|| data.get("connectionId"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if token.is_empty() {
            return Err(Error::signalr(format!(
                "negotiate /hubs/{hub_path}: нет connectionToken"
            )));
        }
        Ok(token)
    }
}

/// Склеивает base + path.
pub fn join_url(base: &str, path: &str) -> String {
    let base = base.trim_end_matches('/');
    if path.starts_with('/') {
        format!("{base}{path}")
    } else {
        format!("{base}/{path}")
    }
}

/// http(s) → ws(s).
pub fn http_to_ws_origin(http_base: &str) -> String {
    if let Some(rest) = http_base.strip_prefix("https://") {
        format!("wss://{rest}")
    } else if let Some(rest) = http_base.strip_prefix("http://") {
        format!("ws://{rest}")
    } else {
        http_base.replace("http", "ws")
    }
}
