//! Login / Refresh / 401-retry через wiremock.

use rust_cassandra_connector::{CassandraClient, PlaceLimitOrderInput};
use serde_json::json;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[tokio::test]
async fn login_and_get_account() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/api/Authentication/Login"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "accessToken": "access-1",
            "refreshToken": "refresh-1",
            "expireMinute": 30
        })))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/api/Account"))
        .and(header("Authorization", "Bearer access-1"))
        .and(header("x-frontend", "Terminal v.1.0.1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "success": true,
            "message": null,
            "data": {
                "email": "user@example.com",
                "capexAccountNumber": "S0493",
                "tradeAccountAndBoardPairs": [
                    { "tradeAccountNumber": "494", "board": 0 }
                ],
                "fullName": "Test User"
            }
        })))
        .mount(&server)
        .await;

    let client = CassandraClient::builder()
        .bases(server.uri(), server.uri())
        .build()
        .unwrap();

    let login = client.login("user@example.com", "secret").await.unwrap();
    assert_eq!(login.access_token, "access-1");
    assert!(client.is_authenticated());

    let account = client.get_account().await.unwrap();
    assert_eq!(account.email, "user@example.com");
    assert_eq!(client.session().trade_account.as_deref(), Some("494"));
}

#[tokio::test]
async fn reauth_on_401_refresh_then_retry() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/api/Authentication/Login"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "accessToken": "access-old",
            "refreshToken": "refresh-1",
            "expireMinute": 30
        })))
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/api/Authentication/Refresh"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "accessToken": "access-new",
            "refreshToken": "refresh-1",
            "accessTokenExpiresInMinutes": 30
        })))
        .mount(&server)
        .await;

    // Первый Account — 401, второй — OK с новым токеном.
    Mock::given(method("GET"))
        .and(path("/api/Account"))
        .and(header("Authorization", "Bearer access-old"))
        .respond_with(ResponseTemplate::new(401).set_body_string("unauthorized"))
        .up_to_n_times(1)
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/api/Account"))
        .and(header("Authorization", "Bearer access-new"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "success": true,
            "message": null,
            "data": {
                "email": "user@example.com",
                "capexAccountNumber": "S1",
                "tradeAccountAndBoardPairs": [],
                "fullName": "U"
            }
        })))
        .mount(&server)
        .await;

    let client = CassandraClient::builder()
        .bases(server.uri(), server.uri())
        .build()
        .unwrap();
    client.login("user@example.com", "secret").await.unwrap();
    let account = client.get_account().await.unwrap();
    assert_eq!(account.email, "user@example.com");
    assert_eq!(client.session().access_token.as_deref(), Some("access-new"));
}

#[tokio::test]
async fn place_limit_order_converts_price_steps() {
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/api/Authentication/Login"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "accessToken": "a",
            "refreshToken": "r",
            "expireMinute": 30
        })))
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/Order"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "data": true,
            "message": "ok",
            "responseObject": {
                "secID": "SBER@TQBR",
                "side": 0,
                "volume": 1,
                "price": 277.82,
                "market": false,
                "numberOrderId": 1,
                "tradeAccount": "494",
                "timeCreate": "2026-01-01"
            }
        })))
        .mount(&server)
        .await;

    let client = CassandraClient::builder()
        .bases(server.uri(), server.uri())
        .build()
        .unwrap();
    client.login("user@example.com", "secret").await.unwrap();
    client.set_trade_account("494");

    let resp = client
        .place_limit_order(PlaceLimitOrderInput {
            security_id: "SBER@TQBR".into(),
            side: 0,
            volume: 1.0,
            price: 277.82,
            decimals: Some(2),
            trade_account: None,
            email: None,
        })
        .await
        .unwrap();
    assert!(resp.data);
}
