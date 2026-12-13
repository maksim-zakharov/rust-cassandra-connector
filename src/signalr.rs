//! SignalR JSON protocol клиент для Cassandra hubs.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::sync::{broadcast, mpsc, RwLock};
use tokio::task::JoinHandle;
use tokio_tungstenite::{connect_async, tungstenite::Message};

use crate::error::{Error, Result};
use crate::http::{http_to_ws_origin, HttpTransport};

/// Разделитель кадров SignalR JSON protocol.
pub const RECORD_SEPARATOR: char = '\x1e';

/// Имена хабов Cassandra.
pub mod hubs {
    /// Позиции.
    pub const POSITIONS: &str = "positions";
    /// Заявки (scale=1).
    pub const ORDER: &str = "order";
    /// Сделки.
    pub const TRADE: &str = "trade";
    /// FinRez.
    pub const FINREZ: &str = "finrez";
    /// Условные заявки.
    pub const ORDER_CONDITIONAL: &str = "orderconditional";
    /// Stop-limit.
    pub const ORDER_STOP_LIMIT: &str = "orderstoplimit";
    /// Market data / свечи.
    pub const MARKETDATA: &str = "marketdata";
    /// Levels.
    pub const LEVELS: &str = "levels";
}

/// Параметры подключения к хабу.
#[derive(Debug, Clone)]
pub struct HubConnectOptions {
    /// Имя хаба: positions | order | …
    pub hub_path: String,
    /// Передавать email в negotiate/WS.
    pub include_email: bool,
    /// Доп. query (например scale=1).
    pub extra_query: Vec<(String, String)>,
    /// Авто-reconnect.
    pub auto_reconnect: bool,
}

impl HubConnectOptions {
    /// Хаб без доп. query.
    pub fn new(hub_path: impl Into<String>) -> Self {
        Self {
            hub_path: hub_path.into(),
            include_email: true,
            extra_query: Vec::new(),
            auto_reconnect: true,
        }
    }

    /// Order hub со scale=1.
    pub fn order() -> Self {
        Self {
            hub_path: hubs::ORDER.to_string(),
            include_email: true,
            extra_query: vec![("scale".into(), "1".into())],
            auto_reconnect: true,
        }
    }

    /// Без email (orderstoplimit / orderconditional / marketdata в TS).
    pub fn without_email(hub_path: impl Into<String>) -> Self {
        let mut o = Self::new(hub_path);
        o.include_email = false;
        o
    }
}

/// Событие хаба.
#[derive(Debug, Clone)]
pub enum HubEvent {
    /// Соединение установлено (handshake ok).
    Connected,
    /// Соединение закрыто.
    Disconnected {
        /// Причина.
        reason: String,
    },
    /// Invocation type=1 от сервера.
    Invocation {
        /// target (Positions, Order, …).
        target: String,
        /// arguments.
        arguments: Vec<Value>,
    },
    /// Прочий JSON-кадр.
    Message(Value),
    /// Ошибка.
    Error(String),
}

/// Разбор кадров SignalR.
pub fn split_records(chunk: &str, pending: &str) -> (Vec<String>, String) {
    let combined = format!("{pending}{chunk}");
    let mut parts: Vec<&str> = combined.split(RECORD_SEPARATOR).collect();
    let rest = parts.pop().unwrap_or("").to_string();
    let frames = parts
        .into_iter()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    (frames, rest)
}

/// Собирает WS URL хаба.
pub fn build_hub_ws_url(
    api_base: &str,
    hub_path: &str,
    connection_token: &str,
    access_token: &str,
    email: Option<&str>,
    extra_query: &[(String, String)],
) -> String {
    let origin = http_to_ws_origin(api_base.trim_end_matches('/'));
    let mut url = format!("{origin}/hubs/{hub_path}");
    let mut q = vec![
        format!("id={}", urlencoding::encode(connection_token)),
        format!("access_token={}", urlencoding::encode(access_token)),
    ];
    for (k, v) in extra_query {
        q.push(format!(
            "{}={}",
            urlencoding::encode(k),
            urlencoding::encode(v)
        ));
    }
    if let Some(email) = email.map(str::trim).filter(|e| !e.is_empty()) {
        q.push(format!("email={}", urlencoding::encode(email)));
    }
    url.push('?');
    url.push_str(&q.join("&"));
    url
}

/// Активное подключение к одному SignalR-хабу.
pub struct SignalRHub {
    transport: Arc<HttpTransport>,
    options: HubConnectOptions,
    events_tx: broadcast::Sender<HubEvent>,
    send_tx: RwLock<Option<mpsc::UnboundedSender<Value>>>,
    running: AtomicBool,
    epoch: AtomicU64,
    task: RwLock<Option<JoinHandle<()>>>,
}

impl SignalRHub {
    /// Создаёт хаб (ещё не подключён).
    pub fn new(transport: Arc<HttpTransport>, options: HubConnectOptions) -> Self {
        let (events_tx, _) = broadcast::channel(256);
        Self {
            transport,
            options,
            events_tx,
            send_tx: RwLock::new(None),
            running: AtomicBool::new(false),
            epoch: AtomicU64::new(0),
            task: RwLock::new(None),
        }
    }

    /// Подписка на события.
    pub fn subscribe(&self) -> broadcast::Receiver<HubEvent> {
        self.events_tx.subscribe()
    }

    /// Запуск (negotiate + WS + reconnect loop).
    pub async fn start(self: &Arc<Self>) {
        if self.running.swap(true, Ordering::SeqCst) {
            return;
        }
        let epoch = self.epoch.fetch_add(1, Ordering::SeqCst) + 1;
        let this = Arc::clone(self);
        let handle = tokio::spawn(async move {
            this.run_loop(epoch).await;
        });
        *self.task.write().await = Some(handle);
    }

    /// Остановка.
    pub async fn stop(&self) {
        self.running.store(false, Ordering::SeqCst);
        self.epoch.fetch_add(1, Ordering::SeqCst);
        if let Some(tx) = self.send_tx.write().await.take() {
            let _ = tx.send(json!({ "type": 7 }));
            drop(tx);
        }
        if let Some(handle) = self.task.write().await.take() {
            handle.abort();
        }
        let _ = self.events_tx.send(HubEvent::Disconnected {
            reason: "stopped".into(),
        });
    }

    /// Client→server invoke после handshake.
    pub async fn send(&self, payload: Value) -> Result<()> {
        let guard = self.send_tx.read().await;
        let tx = guard
            .as_ref()
            .ok_or_else(|| Error::signalr("хаб не подключён"))?;
        tx.send(payload)
            .map_err(|_| Error::signalr("send channel closed"))?;
        Ok(())
    }

    /// SignalR invoke: `{ type: 1, target, arguments }`.
    pub async fn invoke(&self, target: &str, arguments: Vec<Value>) -> Result<()> {
        self.send(json!({
            "type": 1,
            "target": target,
            "arguments": arguments,
        }))
        .await
    }

    async fn run_loop(self: Arc<Self>, epoch: u64) {
        let mut attempt = 0u32;
        while self.running.load(Ordering::SeqCst) && self.epoch.load(Ordering::SeqCst) == epoch {
            match self.connect_once(epoch).await {
                Ok(()) => {
                    attempt = 0;
                }
                Err(e) => {
                    let _ = self.events_tx.send(HubEvent::Error(e.to_string()));
                }
            }
            if !self.running.load(Ordering::SeqCst)
                || self.epoch.load(Ordering::SeqCst) != epoch
                || !self.options.auto_reconnect
            {
                break;
            }
            let delay =
                Duration::from_millis(1000u64.saturating_mul(2u64.saturating_pow(attempt.min(5))))
                    .min(Duration::from_secs(30));
            attempt = attempt.saturating_add(1);
            tokio::time::sleep(delay).await;
        }
    }

    async fn connect_once(&self, epoch: u64) -> Result<()> {
        let email = if self.options.include_email {
            self.transport.session.email()
        } else {
            None
        };
        let extra: Vec<(&str, &str)> = self
            .options
            .extra_query
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        let connection_token = self
            .transport
            .negotiate(&self.options.hub_path, email.as_deref(), &extra)
            .await?;
        if self.epoch.load(Ordering::SeqCst) != epoch {
            return Ok(());
        }
        let access = self
            .transport
            .session
            .access_token()
            .ok_or(Error::NotAuthenticated)?;
        let ws_url = build_hub_ws_url(
            &self.transport.config.api_base,
            &self.options.hub_path,
            &connection_token,
            &access,
            email.as_deref(),
            &self.options.extra_query,
        );
        let (ws, _) = connect_async(&ws_url)
            .await
            .map_err(|e| Error::signalr(format!("ws connect: {e}")))?;
        let (mut sink, mut stream) = ws.split();
        let (send_tx, mut send_rx) = mpsc::unbounded_channel::<Value>();
        *self.send_tx.write().await = Some(send_tx);

        // handshake
        let handshake = format!(
            "{}{RECORD_SEPARATOR}",
            json!({ "protocol": "json", "version": 1 })
        );
        sink.send(Message::Text(handshake.into()))
            .await
            .map_err(|e| Error::signalr(format!("handshake send: {e}")))?;

        let mut pending = String::new();
        let mut handshake_done = false;
        let events_tx = self.events_tx.clone();

        loop {
            if self.epoch.load(Ordering::SeqCst) != epoch || !self.running.load(Ordering::SeqCst) {
                break;
            }
            tokio::select! {
                outgoing = send_rx.recv() => {
                    match outgoing {
                        Some(payload) => {
                            let frame = format!("{payload}{RECORD_SEPARATOR}");
                            if sink.send(Message::Text(frame.into())).await.is_err() {
                                break;
                            }
                        }
                        None => break,
                    }
                }
                incoming = stream.next() => {
                    match incoming {
                        Some(Ok(Message::Text(text))) => {
                            let (frames, rest) = split_records(&text, &pending);
                            pending = rest;
                            for frame in frames {
                                if let Err(e) = handle_frame(
                                    &frame,
                                    &mut handshake_done,
                                    &events_tx,
                                    &mut sink,
                                ).await {
                                    let _ = events_tx.send(HubEvent::Error(e.to_string()));
                                    break;
                                }
                            }
                        }
                        Some(Ok(Message::Ping(p))) => {
                            let _ = sink.send(Message::Pong(p)).await;
                        }
                        Some(Ok(Message::Close(_))) | None => break,
                        Some(Ok(_)) => {}
                        Some(Err(e)) => {
                            let _ = events_tx.send(HubEvent::Error(e.to_string()));
                            break;
                        }
                    }
                }
            }
        }

        *self.send_tx.write().await = None;
        let _ = events_tx.send(HubEvent::Disconnected {
            reason: "socket closed".into(),
        });
        Ok(())
    }
}

async fn handle_frame<S>(
    raw: &str,
    handshake_done: &mut bool,
    events_tx: &broadcast::Sender<HubEvent>,
    sink: &mut S,
) -> Result<()>
where
    S: SinkExt<Message> + Unpin,
    S::Error: std::fmt::Display,
{
    let parsed: Value = serde_json::from_str(raw)?;
    if !*handshake_done {
        if parsed.get("error").and_then(|v| v.as_str()).is_some() {
            return Err(Error::signalr(format!("handshake error: {parsed}")));
        }
        *handshake_done = true;
        let ping = format!("{}{RECORD_SEPARATOR}", json!({ "type": 6 }));
        sink.send(Message::Text(ping.into()))
            .await
            .map_err(|e| Error::signalr(format!("ping send: {e}")))?;
        let _ = events_tx.send(HubEvent::Connected);
        return Ok(());
    }

    let msg_type = parsed.get("type").and_then(|v| v.as_i64()).unwrap_or(-1);
    match msg_type {
        6 => {
            let pong = format!("{}{RECORD_SEPARATOR}", json!({ "type": 6 }));
            let _ = sink.send(Message::Text(pong.into())).await;
        }
        7 => {
            return Err(Error::signalr("server close (type=7)"));
        }
        1 => {
            let target = parsed
                .get("target")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let arguments = parsed
                .get("arguments")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            let _ = events_tx.send(HubEvent::Invocation { target, arguments });
        }
        _ => {
            let _ = events_tx.send(HubEvent::Message(parsed));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_records_works() {
        let (frames, rest) = split_records("{\"a\":1}\x1e{\"b\":2}\x1e{\"c\":", "");
        assert_eq!(frames.len(), 2);
        assert_eq!(rest, "{\"c\":");
    }

    #[test]
    fn ws_url_contains_token() {
        let url = build_hub_ws_url(
            "https://api-cassandra.lite-invest.com",
            "order",
            "tok",
            "jwt",
            Some("a@b.c"),
            &[("scale".into(), "1".into())],
        );
        assert!(url.starts_with("wss://api-cassandra.lite-invest.com/hubs/order?"));
        assert!(url.contains("id=tok"));
        assert!(url.contains("access_token=jwt"));
        assert!(url.contains("scale=1"));
        assert!(url.contains("email=a%40b.c"));
    }
}
