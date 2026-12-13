//! Ошибки клиента Lite-Invest Cassandra.

use thiserror::Error;

/// Ошибка REST / auth / SignalR.
#[derive(Debug, Error, Clone)]
pub enum Error {
    /// HTTP-ошибка (статус или транспорт reqwest).
    #[error("http: {0}")]
    Http(String),

    /// Ответ с неожиданным статусом.
    #[error("http status {status}: {body}")]
    HttpStatus {
        /// HTTP status code.
        status: u16,
        /// Тело ответа (обрезанное).
        body: String,
    },

    /// Ошибка авторизации / токена.
    #[error("auth: {0}")]
    Auth(String),

    /// Нет сессии (нужен login).
    #[error("not authenticated")]
    NotAuthenticated,

    /// Ошибка разбора JSON.
    #[error("decode: {0}")]
    Decode(String),

    /// Ошибка SignalR (negotiate / WS / handshake).
    #[error("signalr: {0}")]
    SignalR(String),

    /// Внутренняя ошибка.
    #[error("internal: {0}")]
    Internal(String),
}

impl Error {
    /// Создаёт HTTP-ошибку.
    pub fn http(msg: impl Into<String>) -> Self {
        Self::Http(msg.into())
    }

    /// Создаёт auth-ошибку.
    pub fn auth(msg: impl Into<String>) -> Self {
        Self::Auth(msg.into())
    }

    /// Создаёт SignalR-ошибку.
    pub fn signalr(msg: impl Into<String>) -> Self {
        Self::SignalR(msg.into())
    }

    /// HTTP status + body.
    pub fn http_status(status: u16, body: impl Into<String>) -> Self {
        let mut body = body.into();
        if body.len() > 512 {
            body.truncate(512);
            body.push('…');
        }
        Self::HttpStatus { status, body }
    }
}

impl From<reqwest::Error> for Error {
    fn from(value: reqwest::Error) -> Self {
        Self::Http(value.to_string())
    }
}

impl From<serde_json::Error> for Error {
    fn from(value: serde_json::Error) -> Self {
        Self::Decode(value.to_string())
    }
}

impl From<url::ParseError> for Error {
    fn from(value: url::ParseError) -> Self {
        Self::Internal(value.to_string())
    }
}

/// Результат библиотеки.
pub type Result<T> = std::result::Result<T, Error>;
