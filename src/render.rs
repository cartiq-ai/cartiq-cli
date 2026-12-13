//! Human-readable output.
//!
//! `search`, `offers`, `price_history` and `describe` get a compact summary; every other tool
//! is printed as pretty JSON. An answer that does not have the expected shape falls back to
//! pretty JSON too, so a new field or a changed one never hides data. `--json` bypasses all
//! of this and prints the API's body unchanged.

use serde_json::Value;
use std::fmt::Write as _;

/// Render a successful answer from `tool` for a person.
pub fn human(tool: &str, body: &str) -> String {
    let Ok(value) = serde_json::from_str::<Value>(body) else {
        return ensure_newline(body);
    };
    let rendered = match tool {
        "search" | "browse" => hits(&value),
        "offers" => offers(&value),
        "price_history" => price_history(&value),
        "describe" => describe(&value),
        _ => None,
    };
    rendered.unwrap_or_else(|| pretty(&value))
}

pub fn pretty(value: &Value) -> String {
    let mut out = serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string());
    out.push('\n');
    out
}

pub fn ensure_newline(text: &str) -> String {
    if text.ends_with('\n') {
        text.to_string()
    } else {
        format!("{text}\n")
    }
}

// ---------------------------------------------------------------------------
// Per tool
// ---------------------------------------------------------------------------

fn hits(v: &Value) -> Option<String> {
    let hits = v.get("hits")?.as_array()?;
    let currency = v["price_currency"].as_str().unwrap_or("");
    let mut out = String::new();
    if hits.is_empty() {
        out.push_str("No results.\n");
    } else {
        let rows: Vec<Vec<String>> = hits
            .iter()
            .map(|h| {
                vec![
                    text(&h["sku_id"]),
                    truncate(&text(&h["title"]), 50),
                    text(&h["brand"]),
                    money(&h["price_minor"], currency),
                    stock(&h["in_stock"]),
                ]
            })
            .collect();
        out.push_str(&table(&["SKU", "TITLE", "BRAND", "PRICE", "STOCK"], &rows));
    }
    if let Some(total) = v["total"].as_u64() {
        let _ = write!(out, "\n{} shown of {total} matching", hits.len());
        if let Some(examined) = v["examined"].as_u64() {
            let _ = write!(out, " ({examined} examined)");
        }
        if v["exhaustive"] == Value::Bool(false) && v.get("exhaustive").is_some() {
            out.push_str("; ordering is not exhaustive");
        }
        out.push('\n');
    }
    if let Some(rejected) = v["rejected_filters"].as_array().filter(|r| !r.is_empty()) {
        let list: Vec<String> = rejected.iter().map(text).collect();
        let _ = writeln!(out, "Rejected filters (not applied): {}", list.join(", "));
    }
    if let Some(coverage) = v["facet_coverage"].as_array().filter(|c| !c.is_empty()) {
        let list: Vec<String> = coverage
            .iter()
            .filter_map(|pair| {
                let name = pair.get(0)?.as_str()?;
                let share = pair.get(1)?.as_f64()?;
                Some(format!("{name} {:.0}%", share * 100.0))
            })
            .collect();
        if !list.is_empty() {
            let _ = writeln!(out, "Facet coverage: {}", list.join(", "));
        }
    }
    Some(out)
}

fn offers(v: &Value) -> Option<String> {
    let offers = v.get("offers")?.as_array()?;
    let currency = v["price_currency"].as_str().unwrap_or("");
    let mut out = String::new();
    let _ = writeln!(out, "Offers for {} ({currency})\n", text(&v["sku_id"]));
    if offers.is_empty() {
        out.push_str("No offer with a verified price.\n");
    } else {
        let rows: Vec<Vec<String>> = offers
            .iter()
            .map(|o| {
                vec![
                    text(&o["merchant"]),
                    money(&o["price_minor"], currency),
                    money(&o["shipping_minor"], currency),
                    money(&o["delivered_minor"], currency),
                    stock(&o["in_stock"]),
                    o["verified_secs_ago"].as_u64().map(ago).unwrap_or_else(|| "-".into()),
                ]
            })
            .collect();
        out.push_str(&table(
            &["MERCHANT", "PRICE", "SHIPPING", "DELIVERED", "STOCK", "VERIFIED"],
            &rows,
        ));
    }
    if !v["cheapest"].is_null() && v.get("cheapest").is_some() {
        let _ = writeln!(out, "\nCheapest: {}", money(&v["cheapest"], currency));
    }
    if let Some(n) = v["unquoted"].as_u64().filter(|n| *n > 0) {
        let _ = writeln!(out, "{n} offer(s) without a verified price left out.");
    }
    if let Some(note) = v["note"].as_str().filter(|n| !n.is_empty()) {
        let _ = writeln!(out, "Note: {note}");
    }
    Some(out)
}

fn price_history(v: &Value) -> Option<String> {
    let offers = v.get("offers")?.as_array()?;
    let currency = v["price_currency"].as_str().unwrap_or("");
    let window = &v["window"];
    let mut out = String::new();
    let _ = write!(out, "Price history for {} ({currency})", text(&v["sku_id"]));
    if let (Some(from), Some(to)) = (window["from"].as_i64(), window["to"].as_i64()) {
        let _ = write!(out, ", {} to {}", date(from), date(to));
    }
    out.push('\n');
    if offers.is_empty() {
        out.push_str("\nNo history for this SKU in the window.\n");
    }
    for offer in offers {
        let coverage = &offer["coverage"];
        let _ = writeln!(
            out,
            "\nOffer {}: {}/{} days known, low {}, high {}",
            text(&offer["offer"]),
            coverage["known_days"].as_u64().unwrap_or(0),
            coverage["window_days"].as_u64().unwrap_or(0),
            money(&offer["lowest_minor"], currency),
            money(&offer["highest_minor"], currency),
        );
        let days = offer["days"].as_array().map(Vec::as_slice).unwrap_or_default();
        let rows: Vec<Vec<String>> = days
            .iter()
            .map(|d| {
                vec![
                    d["day"].as_i64().map(date).unwrap_or_else(|| "-".into()),
                    money(&d["price_minor"], currency),
                    stock(&d["in_stock"]),
                ]
            })
            .collect();
        if !rows.is_empty() {
            out.push_str(&table(&["DATE", "PRICE", "STOCK"], &rows));
        }
    }
    if let Some(n) = v["offers_not_read"].as_u64().filter(|n| *n > 0) {
        let _ = writeln!(out, "\n{n} offer(s) could not be read.");
    }
    Some(out)
}

fn describe(v: &Value) -> Option<String> {
    let tools = v.get("tools")?.as_array()?;
    let unavailable: Vec<&str> = v["unavailable"]
        .as_array()
        .map(|u| u.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let mut out = String::from("Tools\n");
    let rows: Vec<Vec<String>> = tools
        .iter()
        .map(|t| {
            let name = text(&t["name"]);
            let state = if unavailable.contains(&name.as_str()) { "unavailable" } else { "ok" };
            vec![name, text(&t["capability"]), state.to_string()]
        })
        .collect();
    out.push_str(&table(&["TOOL", "CAPABILITY", "STATE"], &rows));
    for (label, key) in [
        ("Hard facets (enforced)", "hard_facets"),
        ("Soft facets (preferences, never filters)", "soft_facets"),
        ("Filterable columns", "filterable"),
        ("Sortable columns", "sortable"),
    ] {
        if let Some(items) = v[key].as_array().filter(|i| !i.is_empty()) {
            let list: Vec<String> = items.iter().map(text).collect();
            let _ = writeln!(out, "\n{label}: {}", list.join(", "));
        }
    }
    if let Some(notes) = v["notes"].as_array().filter(|n| !n.is_empty()) {
        out.push_str("\nNotes\n");
        for note in notes {
            let _ = writeln!(out, "- {}", text(note));
        }
    }
    Some(out)
}

// ---------------------------------------------------------------------------
// Formatting
// ---------------------------------------------------------------------------

fn text(v: &Value) -> String {
    match v {
        Value::Null => "-".into(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn stock(v: &Value) -> String {
    match v {
        Value::Bool(true) => "in stock".into(),
        Value::Bool(false) => "out".into(),
        _ => "-".into(),
    }
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut cut: String = s.chars().take(max - 1).collect();
        cut.push('…');
        cut
    }
}

/// ISO 4217 decimal places, for the currencies that do not use two.
fn decimals(currency: &str) -> u32 {
    match currency {
        "BIF" | "CLP" | "DJF" | "GNF" | "ISK" | "JPY" | "KMF" | "KRW" | "PYG" | "RWF" | "UGX"
        | "UYI" | "VND" | "VUV" | "XAF" | "XOF" | "XPF" => 0,
        "BHD" | "IQD" | "JOD" | "KWD" | "LYD" | "OMR" | "TND" => 3,
        _ => 2,
    }
}

/// A price in minor units as `CUR 12.34`.
pub fn money(v: &Value, currency: &str) -> String {
    let Some(minor) = v.as_i64() else { return "-".into() };
    let places = decimals(currency);
    let amount = if places == 0 {
        minor.to_string()
    } else {
        let scale = 10i64.pow(places);
        let sign = if minor < 0 { "-" } else { "" };
        let abs = minor.unsigned_abs();
        let scale = scale.unsigned_abs();
        format!("{sign}{}.{:0width$}", abs / scale, abs % scale, width = places as usize)
    };
    if currency.is_empty() {
        amount
    } else {
        format!("{currency} {amount}")
    }
}

/// Seconds as a short age: `45s`, `12m`, `3h`, `2d`.
pub fn ago(secs: u64) -> String {
    match secs {
        0..=59 => format!("{secs}s ago"),
        60..=3599 => format!("{}m ago", secs / 60),
        3600..=86_399 => format!("{}h ago", secs / 3600),
        _ => format!("{}d ago", secs / 86_400),
    }
}

/// Unix seconds as a UTC calendar date, `YYYY-MM-DD`.
pub fn date(unix_secs: i64) -> String {
    // Howard Hinnant's days-to-civil algorithm.
    let z = unix_secs.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

/// A left-aligned table with a header row, columns separated by two spaces.
fn table(header: &[&str], rows: &[Vec<String>]) -> String {
    let mut widths: Vec<usize> = header.iter().map(|h| h.chars().count()).collect();
    for row in rows {
        for (i, cell) in row.iter().enumerate() {
            widths[i] = widths[i].max(cell.chars().count());
        }
    }
    let mut out = String::new();
    let mut line = |cells: Vec<&str>| {
        let mut l = String::new();
        for (i, cell) in cells.iter().enumerate() {
            if i + 1 == cells.len() {
                l.push_str(cell);
            } else {
                let pad = widths[i] - cell.chars().count();
                l.push_str(cell);
                l.push_str(&" ".repeat(pad + 2));
            }
        }
        out.push_str(l.trim_end());
        out.push('\n');
    };
    line(header.to_vec());
    for row in rows {
        line(row.iter().map(String::as_str).collect());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn money_uses_the_currencys_decimal_places() {
        assert_eq!(money(&json!(12345), "SGD"), "SGD 123.45");
        assert_eq!(money(&json!(5), "USD"), "USD 0.05");
        assert_eq!(money(&json!(-150), "USD"), "USD -1.50");
        assert_eq!(money(&json!(1200), "JPY"), "JPY 1200");
        assert_eq!(money(&json!(1234), "KWD"), "KWD 1.234");
        assert_eq!(money(&Value::Null, "SGD"), "-");
    }

    #[test]
    fn dates_and_ages() {
        assert_eq!(date(0), "1970-01-01");
        assert_eq!(date(1_709_164_800), "2024-02-29");
        assert_eq!(date(1_798_675_200), "2026-12-31");
        assert_eq!(ago(30), "30s ago");
        assert_eq!(ago(7200), "2h ago");
        assert_eq!(ago(3 * 86_400), "3d ago");
    }

    #[test]
    fn an_unexpected_shape_falls_back_to_pretty_json() {
        let out = human("search", r#"{"something":"else"}"#);
        assert!(out.contains("\"something\": \"else\""), "{out}");
        assert_eq!(human("search", "not json"), "not json\n");
    }

    #[test]
    fn tables_align_columns() {
        let out = table(&["A", "BB"], &[vec!["xxx".into(), "y".into()]]);
        assert_eq!(out, "A    BB\nxxx  y\n");
    }
}
