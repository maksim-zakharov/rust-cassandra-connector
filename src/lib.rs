//! Rust-клиент **Lite-Invest Cassandra** (Prop-терминал): REST + SignalR WebSockets.
//!
//! Это **не** драйвер Apache Cassandra.
//!
//! Учётные данные (`email` / `password`) передаются в [`CassandraClient::login`] /
//! [`CassandraClient::set_credentials`] — библиотека не читает их из `.env`.
//!
//! При HTTP 401 выполняется Refresh, при неудаче — Login по сохранённым credentials,
//! затем **один** повтор исходного запроса.

#![deny(missing_docs)]

pub mod auth;
pub mod client;
pub mod config;
pub mod error;
pub mod helpers;
pub mod http;
pub mod rest;
pub mod session;
pub mod signalr;
pub mod types;

pub use client::{CassandraClient, CassandraClientBuilder};
pub use config::{Config, DEFAULT_API_BASE, DEFAULT_AUTH_BASE, FRONTEND_HEADER};
pub use error::{Error, Result};
pub use helpers::{
    build_place_order_request, cancel_by_security_by_price_path, class_code_to_board_number,
    format_trade_account_for_api, normalize_security, pick_security_match, price_to_steps,
};
pub use session::{Session, SessionSnapshot, SessionTokens};
pub use signalr::{
    build_hub_ws_url, hubs, split_records, HubConnectOptions, HubEvent, SignalRHub,
    RECORD_SEPARATOR,
};
pub use types::*;
