//! In-memory сессия Cassandra (токены + credentials для fallback login).

use parking_lot::RwLock;
use serde::{Deserialize, Serialize};

/// Токены Login / Refresh.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionTokens {
    /// JWT access.
    pub access_token: String,
    /// Refresh token.
    pub refresh_token: String,
    /// TTL access в минутах (если известно).
    pub expire_minute: Option<u32>,
}

/// Снимок сессии для чтения.
#[derive(Debug, Clone, Default)]
pub struct SessionSnapshot {
    /// Access JWT.
    pub access_token: Option<String>,
    /// Refresh token.
    pub refresh_token: Option<String>,
    /// Email логина.
    pub email: Option<String>,
    /// Есть ли сохранённый пароль (сам пароль не отдаём).
    pub has_password: bool,
    /// Выбранный торговый счёт (без pad).
    pub trade_account: Option<String>,
}

#[derive(Default)]
struct Inner {
    access_token: Option<String>,
    refresh_token: Option<String>,
    email: Option<String>,
    password: Option<String>,
    trade_account: Option<String>,
}

/// Потокобезопасная сессия.
#[derive(Default)]
pub struct Session {
    inner: RwLock<Inner>,
}

impl Session {
    /// Пустая сессия.
    pub fn new() -> Self {
        Self::default()
    }

    /// Снимок без пароля.
    pub fn snapshot(&self) -> SessionSnapshot {
        let g = self.inner.read();
        SessionSnapshot {
            access_token: g.access_token.clone(),
            refresh_token: g.refresh_token.clone(),
            email: g.email.clone(),
            has_password: g.password.as_ref().is_some_and(|p| !p.is_empty()),
            trade_account: g.trade_account.clone(),
        }
    }

    /// Есть ли access + email.
    pub fn is_authenticated(&self) -> bool {
        let g = self.inner.read();
        g.access_token.as_ref().is_some_and(|t| !t.is_empty())
            && g.email.as_ref().is_some_and(|e| !e.is_empty())
    }

    /// Access token.
    pub fn access_token(&self) -> Option<String> {
        self.inner.read().access_token.clone()
    }

    /// Refresh token.
    pub fn refresh_token(&self) -> Option<String> {
        self.inner.read().refresh_token.clone()
    }

    /// Email.
    pub fn email(&self) -> Option<String> {
        self.inner.read().email.clone()
    }

    /// Password (для reauth).
    pub fn password(&self) -> Option<String> {
        self.inner.read().password.clone()
    }

    /// Торговый счёт.
    pub fn trade_account(&self) -> Option<String> {
        self.inner.read().trade_account.clone()
    }

    /// Сохраняет credentials (для будущего login / fallback).
    pub fn set_credentials(&self, email: impl Into<String>, password: impl Into<String>) {
        let mut g = self.inner.write();
        g.email = Some(email.into().trim().to_string());
        g.password = Some(password.into());
    }

    /// Обновляет токены после Login/Refresh.
    pub fn set_tokens(&self, tokens: SessionTokens) {
        let mut g = self.inner.write();
        g.access_token = Some(tokens.access_token);
        g.refresh_token = Some(tokens.refresh_token);
        let _ = tokens.expire_minute;
    }

    /// Email из ответа Account.
    pub fn set_email(&self, email: impl Into<String>) {
        let e = email.into().trim().to_string();
        if e.is_empty() {
            return;
        }
        self.inner.write().email = Some(e);
    }

    /// Выбранный торговый счёт.
    pub fn set_trade_account(&self, account: impl Into<String>) {
        let a = account.into().trim().to_string();
        if a.is_empty() {
            return;
        }
        self.inner.write().trade_account = Some(a);
    }

    /// Полный сброс.
    pub fn clear(&self) {
        *self.inner.write() = Inner::default();
    }
}
