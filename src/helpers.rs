//! Хелперы цены / счёта / security (паритет с TS).

use crate::types::{PlaceLimitOrderInput, PlaceOrderRequest, Security};

/// Код площадки API из classCode.
pub fn class_code_to_board_number(class_code: &str) -> i32 {
    let code = class_code.trim().to_uppercase();
    match code.as_str() {
        "RFUD" | "FORTS" | "FUT" => 1,
        "CETS" | "CURR" => 2,
        _ => 0,
    }
}

/// Счёт для API: 494 → 00494.
pub fn format_trade_account_for_api(account: &str) -> String {
    let raw = account.trim();
    if raw.is_empty() {
        return String::new();
    }
    if raw.chars().all(|c| c.is_ascii_digit()) {
        return format!("{raw:0>5}");
    }
    raw.to_string()
}

/// Человеческая цена → шаги (half-up).
pub fn price_to_steps(price: f64, decimals: u32) -> i64 {
    let d = decimals as i32;
    let factor = 10f64.powi(d.max(0));
    (price * factor).round() as i64
}

/// URL отмены по SecId и цене в шагах.
pub fn cancel_by_security_by_price_path(
    security_id: &str,
    price_steps: i64,
    trade_account: &str,
) -> String {
    let trade_account = format_trade_account_for_api(trade_account);
    let sec = urlencoding::encode(security_id.trim());
    format!("/api/orders/cancelbysecuritybyprice/{sec}/{price_steps}?tradeAccount={trade_account}")
}

/// Собирает тело POST /Order.
pub fn build_place_order_request(
    input: &PlaceLimitOrderInput,
    session_email: Option<&str>,
    session_trade_account: Option<&str>,
) -> PlaceOrderRequest {
    let email = input
        .email
        .as_deref()
        .or(session_email)
        .unwrap_or("")
        .trim()
        .to_string();
    let trade_account = format_trade_account_for_api(
        input
            .trade_account
            .as_deref()
            .or(session_trade_account)
            .unwrap_or(""),
    );
    let decimals = input.decimals.unwrap_or(2);
    PlaceOrderRequest {
        price: price_to_steps(input.price, decimals),
        security_id: input.security_id.trim().to_string(),
        side: if input.side == 1 { 1 } else { 0 },
        volume: input.volume,
        email,
        trade_account,
    }
}

/// Точное совпадение из sortedfind.
pub fn pick_security_match(list: &[Security], watch_symbol: &str) -> Option<Security> {
    let bare = watch_symbol.trim().to_uppercase();
    if bare.is_empty() || list.is_empty() {
        return None;
    }
    if let Some(row) = list
        .iter()
        .find(|r| r.isin.trim().eq_ignore_ascii_case(&bare))
    {
        return Some(row.clone());
    }
    if let Some(row) = list
        .iter()
        .find(|r| r.short_name.trim().eq_ignore_ascii_case(&bare))
    {
        return Some(row.clone());
    }
    list.iter()
        .find(|r| {
            let sid = r.security_id.trim().to_uppercase();
            sid == bare || sid.starts_with(&format!("{bare}@"))
        })
        .cloned()
}

/// Нормализация сырого JSON Security (camel/Pascal уже через serde aliases при необходимости).
pub fn normalize_security(value: &serde_json::Value) -> Option<Security> {
    let obj = value.as_object()?;
    let pick = |names: &[&str]| -> Option<&serde_json::Value> {
        for name in names {
            if let Some(v) = obj.get(*name) {
                if !v.is_null() {
                    return Some(v);
                }
            }
        }
        None
    };
    let security_id = pick(&["securityId", "SecurityId"])
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let isin = pick(&["isin", "Isin"])
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if security_id.is_empty() && isin.is_empty() {
        return None;
    }
    let num = |names: &[&str]| -> f64 {
        pick(names)
            .and_then(|v| v.as_f64().or_else(|| v.as_i64().map(|i| i as f64)))
            .unwrap_or(0.0)
    };
    let int = |names: &[&str]| -> i32 {
        pick(names)
            .and_then(|v| {
                v.as_i64()
                    .map(|i| i as i32)
                    .or_else(|| v.as_f64().map(|f| f as i32))
            })
            .unwrap_or(0)
    };
    let uint = |names: &[&str]| -> u32 {
        pick(names)
            .and_then(|v| {
                v.as_u64()
                    .map(|i| i as u32)
                    .or_else(|| v.as_f64().map(|f| f as u32))
            })
            .unwrap_or(0)
    };
    let strv = |names: &[&str]| -> String {
        pick(names)
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    };
    Some(Security {
        id: strv(&["id", "Id"]),
        board: int(&["board", "Board"]),
        class_code: strv(&["classCode", "ClassCode"]),
        date_expiration: strv(&["dateExpiration", "DateExpiration"]),
        decimals: uint(&["decimals", "Decimals"]),
        full_name: strv(&["fullName", "FullName"]),
        isin,
        lot: num(&["lot", "Lot"]),
        max_value_order: num(&["maxValueOrder", "MaxValueOrder"]),
        price_limit_high: num(&["priceLimitHigh", "PriceLimitHigh"]),
        price_limit_low: num(&["priceLimitLow", "PriceLimitLow"]),
        price_step: num(&["priceStep", "PriceStep"]),
        price_step_cost: num(&["priceStepCost", "PriceStepCost"]),
        security_id,
        short_name: strv(&["shortName", "ShortName"]),
        is_favorite: int(&["isFavorite", "IsFavorite"]),
        is_shortable: int(&["isShortable", "IsShortable"]),
        permitted_trade: int(&["permittedTrade", "PermittedTrade"]),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_trade_account_pads() {
        assert_eq!(format_trade_account_for_api("494"), "00494");
        assert_eq!(format_trade_account_for_api("00494"), "00494");
    }

    #[test]
    fn price_steps_half_up() {
        assert_eq!(price_to_steps(277.82, 2), 27782);
        assert_eq!(price_to_steps(277.415, 2), 27742);
    }

    #[test]
    fn board_from_class_code() {
        assert_eq!(class_code_to_board_number("TQBR"), 0);
        assert_eq!(class_code_to_board_number("RFUD"), 1);
        assert_eq!(class_code_to_board_number("CETS"), 2);
    }
}
