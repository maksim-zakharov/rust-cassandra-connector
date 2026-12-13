//! REST-обёртки Cassandra API.

use reqwest::Method;

use crate::error::{Error, Result};
use crate::helpers::{
    build_place_order_request, cancel_by_security_by_price_path, format_trade_account_for_api,
    normalize_security, pick_security_match, price_to_steps,
};
use crate::http::HttpTransport;
use crate::types::{
    AccessibleBoard, AccessibleBoardsResponse, AccountData, AccountResponse,
    CandlesPeriodUnixResponse, PlaceLimitOrderInput, PlaceOrderRequest, PlaceOrderResponse,
    Security,
};

impl HttpTransport {
    /// GET /api/Account.
    pub async fn get_account(&self) -> Result<AccountData> {
        let resp: AccountResponse = self.api_json(Method::GET, "/api/Account", None).await?;
        if !resp.success || resp.data.is_none() {
            return Err(Error::http(resp.message.unwrap_or_else(|| {
                "не удалось загрузить аккаунт Cassandra".into()
            })));
        }
        let data = resp.data.unwrap();
        if !data.email.trim().is_empty() {
            self.session.set_email(&data.email);
        }
        if self.session.trade_account().is_none() {
            if let Some(first) = data
                .trade_account_and_board_pairs
                .first()
                .map(|p| p.trade_account_number.trim().to_string())
            {
                if !first.is_empty() {
                    self.session.set_trade_account(first);
                }
            }
        }
        Ok(data)
    }

    /// GET /api/Account/boards/accessible.
    pub async fn get_accessible_boards(&self) -> Result<Vec<AccessibleBoard>> {
        let resp: AccessibleBoardsResponse = self
            .api_json(Method::GET, "/api/Account/boards/accessible", None)
            .await?;
        if !resp.success {
            return Err(Error::http(
                resp.message
                    .unwrap_or_else(|| "не удалось загрузить boards Cassandra".into()),
            ));
        }
        Ok(resp.data.unwrap_or_default())
    }

    /// POST /Order (сырое тело).
    pub async fn place_order(&self, body: &PlaceOrderRequest) -> Result<PlaceOrderResponse> {
        let value = serde_json::to_value(body)?;
        let resp: PlaceOrderResponse = self.api_json(Method::POST, "/Order", Some(value)).await?;
        if !resp.data {
            return Err(Error::http(if resp.message.trim().is_empty() {
                "не удалось выставить ордер Cassandra".into()
            } else {
                resp.message.clone()
            }));
        }
        Ok(resp)
    }

    /// Лимитка с человеческой ценой.
    pub async fn place_limit_order(
        &self,
        input: PlaceLimitOrderInput,
    ) -> Result<PlaceOrderResponse> {
        let body = build_place_order_request(
            &input,
            self.session.email().as_deref(),
            self.session.trade_account().as_deref(),
        );
        if body.email.is_empty() {
            return Err(Error::auth("нет email Cassandra"));
        }
        if body.trade_account.is_empty() {
            return Err(Error::auth("нет торгового счёта Cassandra"));
        }
        self.place_order(&body).await
    }

    /// DELETE /api/orders/cancel/{email}.
    pub async fn cancel_all_orders(&self, email: Option<&str>) -> Result<()> {
        let email = email
            .map(str::trim)
            .filter(|e| !e.is_empty())
            .map(str::to_string)
            .or_else(|| self.session.email())
            .ok_or_else(|| Error::auth("нет email Cassandra"))?;
        let path = format!("/api/orders/cancel/{}", urlencoding::encode(&email));
        let (status, text) = self.api_text(Method::DELETE, &path, None).await?;
        if !status.is_success() {
            return Err(Error::http_status(status.as_u16(), text));
        }
        Ok(())
    }

    /// DELETE cancelbysecuritybyprice.
    pub async fn cancel_orders_by_security_by_price(
        &self,
        security_id: &str,
        price_steps: i64,
        trade_account: Option<&str>,
    ) -> Result<()> {
        let security_id = security_id.trim();
        if security_id.is_empty() {
            return Err(Error::http("нет SecId"));
        }
        let trade_account = format_trade_account_for_api(
            trade_account
                .or(self.session.trade_account().as_deref())
                .unwrap_or(""),
        );
        if trade_account.is_empty() {
            return Err(Error::auth("нет торгового счёта Cassandra"));
        }
        if price_steps <= 0 {
            return Err(Error::http("некорректная цена"));
        }
        let path = cancel_by_security_by_price_path(security_id, price_steps, &trade_account);
        let (status, text) = self.api_text(Method::DELETE, &path, None).await?;
        if !status.is_success() {
            return Err(Error::http_status(status.as_u16(), text));
        }
        Ok(())
    }

    /// Отмена по человеческой цене.
    pub async fn cancel_orders_by_security_by_human_price(
        &self,
        security_id: &str,
        price: f64,
        decimals: u32,
        trade_account: Option<&str>,
    ) -> Result<()> {
        let steps = price_to_steps(price, decimals);
        self.cancel_orders_by_security_by_price(security_id, steps, trade_account)
            .await
    }

    /// DELETE closebyTradeAccountBySecId.
    pub async fn close_position(
        &self,
        security_id: &str,
        trade_account: Option<&str>,
    ) -> Result<()> {
        let security_id = security_id.trim();
        if security_id.is_empty() {
            return Err(Error::http("нет SecId"));
        }
        let trade_account = format_trade_account_for_api(
            trade_account
                .or(self.session.trade_account().as_deref())
                .unwrap_or(""),
        );
        if trade_account.is_empty() {
            return Err(Error::auth("нет торгового счёта Cassandra"));
        }
        let path = format!(
            "/api/positions/closebyTradeAccountBySecId?tradeAccountNumber={}&SecId={}",
            urlencoding::encode(&trade_account),
            urlencoding::encode(security_id)
        );
        let (status, text) = self.api_text(Method::DELETE, &path, None).await?;
        if !status.is_success() {
            return Err(Error::http_status(status.as_u16(), text));
        }
        Ok(())
    }

    /// GET /Clusters/Candles/periodUnix.
    pub async fn get_candles_period_unix(
        &self,
        security_id: &str,
        time_frame: &str,
        from: i64,
        to: i64,
    ) -> Result<CandlesPeriodUnixResponse> {
        let path = format!(
            "/Clusters/Candles/periodUnix?securityId={}&timeFrame={}&from={}&to={}",
            urlencoding::encode(security_id.trim()),
            urlencoding::encode(time_frame.trim()),
            from,
            to
        );
        let resp: CandlesPeriodUnixResponse = self.api_json(Method::GET, &path, None).await?;
        Ok(resp)
    }

    /// GET /Security/sortedfind/{board}/{name}.
    pub async fn find_securities_sorted(
        &self,
        board: i32,
        name: &str,
        sort_field: Option<&str>,
        sort_direction: Option<i32>,
    ) -> Result<Vec<Security>> {
        let name = name.trim();
        let sort_field = sort_field.unwrap_or("Isin");
        let sort_direction = sort_direction.unwrap_or(0);
        let path = format!(
            "/Security/sortedfind/{board}/{}?sortField={}&sortDirection={sort_direction}",
            urlencoding::encode(name),
            urlencoding::encode(sort_field),
        );
        let raw: serde_json::Value = self.api_json(Method::GET, &path, None).await?;
        let list = raw.as_array().cloned().unwrap_or_default();
        let mut out = Vec::new();
        for item in list {
            if let Some(row) = normalize_security(&item) {
                out.push(row);
            }
        }
        Ok(out)
    }

    /// Поиск security по тикеру (exact match).
    pub async fn find_security_by_ticker(
        &self,
        ticker: &str,
        board: Option<i32>,
    ) -> Result<Option<Security>> {
        let board = board.unwrap_or_else(|| {
            // эвристика: фьючерсы часто с `-` или суффиксом
            let t = ticker.trim().to_uppercase();
            if t.contains('-') || t.ends_with('F') {
                1
            } else {
                0
            }
        });
        let list = self
            .find_securities_sorted(board, ticker, Some("Isin"), Some(0))
            .await?;
        Ok(pick_security_match(&list, ticker))
    }
}
