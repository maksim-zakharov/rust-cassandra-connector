# rust-cassandra-connector

Rust-клиент **Lite-Invest Cassandra** (Prop-терминал): REST + SignalR WebSockets.

> Это **не** драйвер [Apache Cassandra](https://cassandra.apache.org/). Пакет для торгового API `cassandra.lite-invest.com` / `api-cassandra.lite-invest.com`.

## Quickstart

```toml
[dependencies]
rust-cassandra-connector = "0.1"
```

или git:

```toml
[dependencies]
rust-cassandra-connector = { git = "https://github.com/maksim-zakharov/rust-cassandra-connector" }
```

```rust
use rust_cassandra_connector::{CassandraClient, HubConnectOptions, HubEvent};

#[tokio::main]
async fn main() -> rust_cassandra_connector::Result<()> {
    let client = CassandraClient::production()?;
    // credentials передаются с сервера / из UI — не из .env библиотеки
    client.login("user@example.com", "password").await?;

    let account = client.get_account().await?;
    println!("email={}", account.email);

    let hub = client.order_hub();
    let mut events = hub.subscribe();
    hub.start().await;
    while let Ok(ev) = events.recv().await {
        if let HubEvent::Invocation { target, .. } = ev {
            println!("hub event: {target}");
        }
    }
    Ok(())
}
```

## Auth и 401

1. `POST {auth}/api/Authentication/Login` — `email` + `password`
2. `POST {auth}/api/Authentication/Refresh` — `accessToken` + `refreshToken`
3. При **HTTP 401** на API/negotiate: Refresh → при ошибке Login по сохранённым credentials → **один** повтор запроса

`.env` для credentials **не используется**. Передавайте логин/пароль в `login` / `set_credentials`.

## REST

| Метод | Путь |
|-------|------|
| GET | `/api/Account` |
| GET | `/api/Account/boards/accessible` |
| POST | `/Order` |
| DELETE | `/api/orders/cancel/{email}` |
| DELETE | `/api/orders/cancelbysecuritybyprice/...` |
| DELETE | `/api/positions/closebyTradeAccountBySecId?...` |
| GET | `/Security/sortedfind/{board}/{name}` |
| GET | `/Clusters/Candles/periodUnix` |

## SignalR hubs

`positions`, `order` (`scale=1`), `trade`, `finrez`, `orderconditional`, `orderstoplimit`, `marketdata`, `levels`.

JSON protocol, negotiate + WSS, ping type=6, reconnect.

## Тесты

```bash
cargo fmt
cargo clippy --all-targets -- -D warnings
cargo test
```

## License

MIT
