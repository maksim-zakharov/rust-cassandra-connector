# rust-cassandra-connector — контекст для LLM

Rust-клиент Lite-Invest **Cassandra** (Prop): REST + SignalR. Не Apache Cassandra.

## Preflight перед «готово»

```bash
cargo fmt
cargo clippy --all-targets -- -D warnings
cargo test
```

## Структура

- `src/config.rs` — auth/api bases, `x-frontend`
- `src/session.rs` — in-memory токены + email/password
- `src/auth.rs` — Login / Refresh
- `src/http.rs` — Bearer + 401 reauth + retry
- `src/rest.rs` — REST-методы на `HttpTransport`
- `src/signalr.rs` — negotiate + WS JSON protocol
- `src/client.rs` — `CassandraClient`
- `tests/http_reauth.rs` — wiremock login / 401

## Публикация

Крейт внутренний: `publish = false`. На crates.io не публиковать.
Потребители подключают его локальным `path` к соседнему репозиторию.

## Конвенции

- Публичный API на английском; комментарии/`tracing` — можно на русском.
- Credentials только аргументами (`login` / `set_credentials`), не из `.env`.
- Не тащить React/stores — потребитель держит UI-состояние.
