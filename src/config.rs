//! Конфигурация хостов Lite-Invest Cassandra.

/// Заголовок `x-frontend`, как в терминале Cassandra.
pub const FRONTEND_HEADER: &str = "Terminal v.1.0.1";

/// Prod auth origin (Login / Refresh).
pub const DEFAULT_AUTH_BASE: &str = "https://cassandra.lite-invest.com";

/// Prod API origin (Account, Order, hubs).
pub const DEFAULT_API_BASE: &str = "https://api-cassandra.lite-invest.com";

/// Конфиг клиента.
#[derive(Debug, Clone)]
pub struct Config {
    /// База auth: `https://cassandra.lite-invest.com`
    pub auth_base: String,
    /// База API: `https://api-cassandra.lite-invest.com`
    pub api_base: String,
    /// Значение заголовка `x-frontend`.
    pub frontend_header: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            auth_base: DEFAULT_AUTH_BASE.to_string(),
            api_base: DEFAULT_API_BASE.to_string(),
            frontend_header: FRONTEND_HEADER.to_string(),
        }
    }
}

impl Config {
    /// Prod-конфиг по умолчанию.
    pub fn production() -> Self {
        Self::default()
    }

    /// Кастомные базы (для тестов / прокси).
    pub fn with_bases(auth_base: impl Into<String>, api_base: impl Into<String>) -> Self {
        Self {
            auth_base: auth_base.into().trim_end_matches('/').to_string(),
            api_base: api_base.into().trim_end_matches('/').to_string(),
            frontend_header: FRONTEND_HEADER.to_string(),
        }
    }
}
