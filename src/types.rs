//! DTO ответов Cassandra REST API.

use serde::{Deserialize, Serialize};

/// Ответ POST /api/Authentication/Login.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoginResponse {
    /// JWT access.
    pub access_token: String,
    /// Refresh token.
    pub refresh_token: String,
    /// TTL access в минутах.
    #[serde(default)]
    pub expire_minute: Option<u32>,
}

/// Ответ POST /api/Authentication/Refresh.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RefreshResponse {
    /// Новый access JWT.
    pub access_token: String,
    /// TTL access в минутах.
    #[serde(default)]
    pub access_token_expires_in_minutes: Option<u32>,
    /// Refresh token (часто тот же).
    #[serde(default)]
    pub refresh_token: Option<String>,
    /// TTL refresh в минутах.
    #[serde(default)]
    pub refresh_token_expires_in_minutes: Option<i64>,
}

/// Пара торговый счёт + board.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TradeAccountBoardPair {
    /// Номер торгового счёта.
    pub trade_account_number: String,
    /// Код board.
    pub board: i32,
}

/// Профиль GET /api/Account → data.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountData {
    /// Email.
    pub email: String,
    /// Capex-номер.
    #[serde(default)]
    pub capex_account_number: String,
    /// Пары счёт/board.
    #[serde(default)]
    pub trade_account_and_board_pairs: Vec<TradeAccountBoardPair>,
    /// ФИО.
    #[serde(default)]
    pub full_name: String,
}

/// Обёртка GET /api/Account.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountResponse {
    /// Успех.
    pub success: bool,
    /// Сообщение.
    #[serde(default)]
    pub message: Option<String>,
    /// Профиль.
    #[serde(default)]
    pub data: Option<AccountData>,
}

/// Доступный board.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccessibleBoard {
    /// Номер board.
    pub board_number: i32,
    /// Название.
    #[serde(default)]
    pub board_name: String,
    /// Статус доступа.
    #[serde(default)]
    pub message: String,
}

/// Обёртка GET /api/Account/boards/accessible.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccessibleBoardsResponse {
    /// Успех.
    pub success: bool,
    /// Сообщение.
    #[serde(default)]
    pub message: Option<String>,
    /// Список board.
    #[serde(default)]
    pub data: Option<Vec<AccessibleBoard>>,
}

/// Тело POST /Order (цена уже в шагах).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaceOrderRequest {
    /// Цена в шагах.
    pub price: i64,
    /// Символ с board (SBER@TQBR).
    pub security_id: String,
    /// 0 buy / 1 sell.
    pub side: i32,
    /// Объём.
    pub volume: f64,
    /// Email сессии.
    pub email: String,
    /// Торговый счёт с ведущими нулями.
    pub trade_account: String,
}

/// Детали успешного ордера.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaceOrderResult {
    /// Символ.
    #[serde(default, alias = "secID")]
    pub sec_id: String,
    /// Сторона.
    #[serde(default)]
    pub side: i32,
    /// Объём.
    #[serde(default)]
    pub volume: f64,
    /// Цена.
    #[serde(default)]
    pub price: f64,
    /// Рыночная заявка.
    #[serde(default)]
    pub market: bool,
    /// Номер заявки.
    #[serde(default)]
    pub number_order_id: i64,
    /// Счёт.
    #[serde(default)]
    pub trade_account: String,
    /// Время создания.
    #[serde(default)]
    pub time_create: String,
}

/// Обёртка ответа POST /Order.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaceOrderResponse {
    /// Успех (часто bool в поле data).
    pub data: bool,
    /// Сообщение.
    #[serde(default)]
    pub message: String,
    /// Детали.
    #[serde(default)]
    pub response_object: Option<PlaceOrderResult>,
}

/// Вход для удобной лимитки (человеческая цена).
#[derive(Debug, Clone)]
pub struct PlaceLimitOrderInput {
    /// SBER@TQBR.
    pub security_id: String,
    /// 0 buy / 1 sell.
    pub side: i32,
    /// Объём.
    pub volume: f64,
    /// Цена в рублях.
    pub price: f64,
    /// Decimals (по умолчанию 2).
    pub decimals: Option<u32>,
    /// Счёт (иначе из сессии).
    pub trade_account: Option<String>,
    /// Email (иначе из сессии).
    pub email: Option<String>,
}

/// Бар истории свечей.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CandleHistoryBar {
    /// Unix time (сек).
    pub time: i64,
    /// Close.
    pub close: f64,
    /// Open.
    pub open: f64,
    /// High.
    pub high: f64,
    /// Low.
    pub low: f64,
    /// Volume.
    pub volume: f64,
}

/// Ответ GET /Clusters/Candles/periodUnix.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CandlesPeriodUnixResponse {
    /// История баров.
    #[serde(default)]
    pub history: Vec<CandleHistoryBar>,
    /// Курсор next.
    #[serde(default)]
    pub next: Option<i64>,
    /// Курсор prev.
    #[serde(default)]
    pub prev: Option<i64>,
}

/// Инструмент Security.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Security {
    /// UUID.
    #[serde(default)]
    pub id: String,
    /// Board enum.
    #[serde(default)]
    pub board: i32,
    /// TQBR / RFUD.
    #[serde(default)]
    pub class_code: String,
    /// Экспирация.
    #[serde(default)]
    pub date_expiration: String,
    /// Знаков цены.
    #[serde(default)]
    pub decimals: u32,
    /// Полное имя.
    #[serde(default)]
    pub full_name: String,
    /// Тикер / ISIN.
    #[serde(default)]
    pub isin: String,
    /// Лот.
    #[serde(default)]
    pub lot: f64,
    /// Макс. объём.
    #[serde(default)]
    pub max_value_order: f64,
    /// Верхний лимит.
    #[serde(default)]
    pub price_limit_high: f64,
    /// Нижний лимит.
    #[serde(default)]
    pub price_limit_low: f64,
    /// Шаг цены.
    #[serde(default)]
    pub price_step: f64,
    /// Стоимость шага.
    #[serde(default)]
    pub price_step_cost: f64,
    /// SBER@TQBR.
    #[serde(default)]
    pub security_id: String,
    /// Короткое имя.
    #[serde(default)]
    pub short_name: String,
    /// Избранное.
    #[serde(default)]
    pub is_favorite: i32,
    /// Shortable.
    #[serde(default)]
    pub is_shortable: i32,
    /// Доступ к торговле.
    #[serde(default)]
    pub permitted_trade: i32,
}
