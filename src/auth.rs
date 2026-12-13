//! Login / Refresh без записи сессии (чистые HTTP-вызовы).

use reqwest::Client;
use serde_json::json;

use crate::config::Config;
use crate::error::{Error, Result};
use crate::session::SessionTokens;
use crate::types::{LoginResponse, RefreshResponse};

/// POST /api/Authentication/Login.
pub async fn login(
    http: &Client,
    config: &Config,
    email: &str,
    password: &str,
) -> Result<LoginResponse> {
    let email = email.trim();
    if email.is_empty() || password.is_empty() {
        return Err(Error::auth("нужны email и пароль"));
    }
    let url = format!(
        "{}/api/Authentication/Login",
        config.auth_base.trim_end_matches('/')
    );
    let response = http
        .post(&url)
        .header("Accept", "application/json, text/plain, */*")
        .header("Content-Type", "application/json")
        .json(&json!({ "email": email, "password": password }))
        .send()
        .await?;
    let status = response.status();
    let body = response.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(Error::http_status(status.as_u16(), body));
    }
    let data: LoginResponse = serde_json::from_str(&body)
        .map_err(|e| Error::auth(format!("login decode: {e}; body={}", truncate(&body))))?;
    if data.access_token.trim().is_empty() {
        return Err(Error::auth("login: пустой accessToken"));
    }
    Ok(data)
}

/// POST /api/Authentication/Refresh.
pub async fn refresh(
    http: &Client,
    config: &Config,
    access_token: &str,
    refresh_token: &str,
) -> Result<RefreshResponse> {
    let access = access_token.trim();
    let refresh = refresh_token.trim();
    if access.is_empty() || refresh.is_empty() {
        return Err(Error::auth("нужны accessToken и refreshToken"));
    }
    let url = format!(
        "{}/api/Authentication/Refresh",
        config.auth_base.trim_end_matches('/')
    );
    let response = http
        .post(&url)
        .header("Accept", "application/json, text/plain, */*")
        .header("Content-Type", "application/json")
        .json(&json!({
            "accessToken": access,
            "refreshToken": refresh,
        }))
        .send()
        .await?;
    let status = response.status();
    let body = response.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(Error::http_status(status.as_u16(), body));
    }
    let raw: serde_json::Value = serde_json::from_str(&body)
        .map_err(|e| Error::auth(format!("refresh decode: {e}; body={}", truncate(&body))))?;
    let next_access = raw
        .get("accessToken")
        .or_else(|| raw.get("AccessToken"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if next_access.is_empty() {
        return Err(Error::auth("refresh: пустой accessToken"));
    }
    let next_refresh = raw
        .get("refreshToken")
        .or_else(|| raw.get("RefreshToken"))
        .and_then(|v| v.as_str())
        .unwrap_or(refresh)
        .trim()
        .to_string();
    let expires = raw
        .get("accessTokenExpiresInMinutes")
        .or_else(|| raw.get("AccessTokenExpiresInMinutes"))
        .and_then(|v| v.as_u64())
        .map(|v| v as u32);
    Ok(RefreshResponse {
        access_token: next_access,
        access_token_expires_in_minutes: expires,
        refresh_token: Some(if next_refresh.is_empty() {
            refresh.to_string()
        } else {
            next_refresh
        }),
        refresh_token_expires_in_minutes: raw
            .get("refreshTokenExpiresInMinutes")
            .or_else(|| raw.get("RefreshTokenExpiresInMinutes"))
            .and_then(|v| v.as_i64()),
    })
}

/// LoginResponse → SessionTokens.
pub fn login_to_tokens(login: &LoginResponse) -> SessionTokens {
    SessionTokens {
        access_token: login.access_token.clone(),
        refresh_token: login.refresh_token.clone(),
        expire_minute: login.expire_minute,
    }
}

/// RefreshResponse → SessionTokens.
pub fn refresh_to_tokens(refresh: &RefreshResponse, fallback_refresh: &str) -> SessionTokens {
    SessionTokens {
        access_token: refresh.access_token.clone(),
        refresh_token: refresh
            .refresh_token
            .clone()
            .unwrap_or_else(|| fallback_refresh.to_string()),
        expire_minute: refresh.access_token_expires_in_minutes,
    }
}

fn truncate(s: &str) -> String {
    if s.len() > 200 {
        format!("{}…", &s[..200])
    } else {
        s.to_string()
    }
}
