//! Публичный `CassandraClient`.

use std::sync::Arc;

use reqwest::Client;

use crate::auth::{self, login_to_tokens};
use crate::config::Config;
use crate::error::Result;
use crate::http::HttpTransport;
use crate::session::{Session, SessionSnapshot};
use crate::signalr::{HubConnectOptions, SignalRHub};
use crate::types::{
    AccessibleBoard, AccountData, CandlesPeriodUnixResponse, LoginResponse, PlaceLimitOrderInput,
    PlaceOrderRequest, PlaceOrderResponse, Security,
};

/// Клиент Lite-Invest Cassandra (REST + SignalR).
///
/// Учётные данные передаются в `login` / `set_credentials` — **не** из `.env`.
#[derive(Clone)]
pub struct CassandraClient {
    transport: Arc<HttpTransport>,
}

/// Builder клиента.
#[derive(Default)]
pub struct CassandraClientBuilder {
    config: Config,
    http: Option<Client>,
}

impl CassandraClientBuilder {
    /// Prod bases.
    pub fn new() -> Self {
        Self::default()
    }

    /// Кастомные auth/api bases (тесты, прокси).
    pub fn bases(mut self, auth_base: impl Into<String>, api_base: impl Into<String>) -> Self {
        self.config = Config::with_bases(auth_base, api_base);
        self
    }

    /// Свой reqwest client.
    pub fn http_client(mut self, http: Client) -> Self {
        self.http = Some(http);
        self
    }

    /// Собирает клиент.
    pub fn build(self) -> Result<CassandraClient> {
        let http = self.http.unwrap_or_else(|| {
            Client::builder()
                .user_agent("rust-cassandra-connector/0.1")
                .build()
                .expect("reqwest client")
        });
        let session = Arc::new(Session::new());
        let transport = Arc::new(HttpTransport::new(http, self.config, session));
        Ok(CassandraClient { transport })
    }
}

impl CassandraClient {
    /// Builder.
    pub fn builder() -> CassandraClientBuilder {
        CassandraClientBuilder::default()
    }

    /// Prod-клиент.
    pub fn production() -> Result<Self> {
        Self::builder().build()
    }

    /// Доступ к транспорту (для хабов / advanced).
    pub fn transport(&self) -> Arc<HttpTransport> {
        Arc::clone(&self.transport)
    }

    /// Снимок сессии.
    pub fn session(&self) -> SessionSnapshot {
        self.transport.session.snapshot()
    }

    /// Есть ли access+email.
    pub fn is_authenticated(&self) -> bool {
        self.transport.session.is_authenticated()
    }

    /// Сохраняет email/password без немедленного login.
    pub fn set_credentials(&self, email: impl Into<String>, password: impl Into<String>) {
        self.transport.session.set_credentials(email, password);
    }

    /// Пишет токены в сессию (для Tauri-хаба после Refresh с фронта).
    pub fn set_tokens(&self, tokens: crate::session::SessionTokens) {
        self.transport.session.set_tokens(tokens);
    }

    /// Email в сессию (без смены пароля).
    pub fn set_email(&self, email: impl Into<String>) {
        self.transport.session.set_email(email);
    }

    /// Есть ли access token (достаточно для REST-прокси).
    pub fn has_access_token(&self) -> bool {
        self.transport
            .session
            .access_token()
            .is_some_and(|t| !t.is_empty())
    }

    /// Выбранный торговый счёт.
    pub fn set_trade_account(&self, account: impl Into<String>) {
        self.transport.session.set_trade_account(account);
    }

    /// Login + запись токенов и password в сессию.
    pub async fn login(&self, email: &str, password: &str) -> Result<LoginResponse> {
        let resp = auth::login(
            &self.transport.http,
            &self.transport.config,
            email,
            password,
        )
        .await?;
        self.transport.session.set_credentials(email, password);
        self.transport.session.set_tokens(login_to_tokens(&resp));
        self.transport.session.set_email(email);
        Ok(resp)
    }

    /// Logout (очистка сессии).
    pub fn logout(&self) {
        self.transport.session.clear();
    }

    /// Принудительный reauth (refresh → login).
    pub async fn reauth(&self) -> Result<()> {
        self.transport.reauth().await
    }

    /// GET /api/Account.
    pub async fn get_account(&self) -> Result<AccountData> {
        self.transport.get_account().await
    }

    /// GET boards/accessible.
    pub async fn get_accessible_boards(&self) -> Result<Vec<AccessibleBoard>> {
        self.transport.get_accessible_boards().await
    }

    /// POST /Order.
    pub async fn place_order(&self, body: &PlaceOrderRequest) -> Result<PlaceOrderResponse> {
        self.transport.place_order(body).await
    }

    /// Лимитка.
    pub async fn place_limit_order(
        &self,
        input: PlaceLimitOrderInput,
    ) -> Result<PlaceOrderResponse> {
        self.transport.place_limit_order(input).await
    }

    /// Cancel all.
    pub async fn cancel_all_orders(&self, email: Option<&str>) -> Result<()> {
        self.transport.cancel_all_orders(email).await
    }

    /// Cancel by security + price steps.
    pub async fn cancel_orders_by_security_by_price(
        &self,
        security_id: &str,
        price_steps: i64,
        trade_account: Option<&str>,
    ) -> Result<()> {
        self.transport
            .cancel_orders_by_security_by_price(security_id, price_steps, trade_account)
            .await
    }

    /// Cancel by human price.
    pub async fn cancel_orders_by_security_by_human_price(
        &self,
        security_id: &str,
        price: f64,
        decimals: u32,
        trade_account: Option<&str>,
    ) -> Result<()> {
        self.transport
            .cancel_orders_by_security_by_human_price(security_id, price, decimals, trade_account)
            .await
    }

    /// Close position.
    pub async fn close_position(
        &self,
        security_id: &str,
        trade_account: Option<&str>,
    ) -> Result<()> {
        self.transport
            .close_position(security_id, trade_account)
            .await
    }

    /// Свечи.
    pub async fn get_candles_period_unix(
        &self,
        security_id: &str,
        time_frame: &str,
        from: i64,
        to: i64,
    ) -> Result<CandlesPeriodUnixResponse> {
        self.transport
            .get_candles_period_unix(security_id, time_frame, from, to)
            .await
    }

    /// sortedfind.
    pub async fn find_securities_sorted(
        &self,
        board: i32,
        name: &str,
        sort_field: Option<&str>,
        sort_direction: Option<i32>,
    ) -> Result<Vec<Security>> {
        self.transport
            .find_securities_sorted(board, name, sort_field, sort_direction)
            .await
    }

    /// Exact security по тикеру.
    pub async fn find_security_by_ticker(
        &self,
        ticker: &str,
        board: Option<i32>,
    ) -> Result<Option<Security>> {
        self.transport.find_security_by_ticker(ticker, board).await
    }

    /// Создаёт SignalR-хаб (не стартует).
    pub fn hub(&self, options: HubConnectOptions) -> Arc<SignalRHub> {
        Arc::new(SignalRHub::new(Arc::clone(&self.transport), options))
    }

    /// Positions hub.
    pub fn positions_hub(&self) -> Arc<SignalRHub> {
        self.hub(HubConnectOptions::new(crate::signalr::hubs::POSITIONS))
    }

    /// Order hub (scale=1).
    pub fn order_hub(&self) -> Arc<SignalRHub> {
        self.hub(HubConnectOptions::order())
    }

    /// Произвольный authenticated API request (для прокси-хаба).
    pub async fn api_raw(
        &self,
        method: reqwest::Method,
        path: &str,
        body: Option<serde_json::Value>,
    ) -> Result<(reqwest::StatusCode, String)> {
        self.transport.api_text(method, path, body).await
    }

    /// Auth base (для хаба).
    pub fn auth_base(&self) -> &str {
        &self.transport.config.auth_base
    }

    /// API base.
    pub fn api_base(&self) -> &str {
        &self.transport.config.api_base
    }
}
