//! Explicit, non-recurring requests for one historical UTC date.
use chrono::NaiveDate;
use engine::Bar;
use serde_json::Value;

fn decode(text: &str) -> Result<Vec<Bar>, String> {
    let mut bars = vec![];
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let v: Value = serde_json::from_str(line).map_err(|e| e.to_string())?;
        let t = v
            .pointer("/hd/ts_event")
            .or_else(|| v.get("ts_event"))
            .ok_or("Missing event timestamp")?;
        let ns = t
            .as_i64()
            .or_else(|| t.as_str()?.parse().ok())
            .ok_or("Expected a nanosecond timestamp")?;
        let field = |name: &str| {
            v[name]
                .as_f64()
                .or_else(|| v[name].as_str()?.parse().ok())
                .ok_or_else(|| format!("Bad {name}"))
        };
        let b = Bar {
            t: ns / 1_000_000,
            o: field("open")?,
            h: field("high")?,
            l: field("low")?,
            c: field("close")?,
            v: field("volume")?,
        };
        if !b.valid() || bars.last().is_some_and(|p: &Bar| p.t >= b.t) {
            return Err("Invalid order or bar".into());
        }
        bars.push(b);
    }
    if bars.is_empty() {
        return Err("No prints for that contract and UTC date".into());
    }
    Ok(bars)
}
pub async fn fetch(symbol: &str, day: &str) -> Result<Vec<Bar>, String> {
    if symbol.len() > 16 || symbol.is_empty() || !symbol.bytes().all(|b| b.is_ascii_alphanumeric())
    {
        return Err("Enter a single raw contract such as ESZ5".into());
    }
    let from = NaiveDate::parse_from_str(day, "%Y-%m-%d").map_err(|_| "Use YYYY-MM-DD")?;
    if from >= chrono::Utc::now().date_naive() {
        return Err("Choose a completed UTC date".into());
    }
    let start = from.to_string();
    let end = from.succ_opt().ok_or("Invalid date")?.to_string();
    let key =
        std::env::var("DATABENTO_API_KEY").map_err(|_| "Set DATABENTO_API_KEY before starting")?;
    let response = super::feed::client()
        .post("https://hist.databento.com/v0/timeseries.get_range")
        .basic_auth(key, Some(""))
        .form(&[
            ("dataset", "GLBX.MDP3"),
            ("schema", "ohlcv-1m"),
            ("encoding", "json"),
            ("compression", "none"),
            ("pretty_px", "true"),
            ("pretty_ts", "false"),
            ("stype_in", "raw_symbol"),
            ("symbols", symbol),
            ("start", &start),
            ("end", &end),
            ("limit", "1440"),
        ])
        .send()
        .await
        .map_err(|_| "Could not reach Databento. Check your account before retrying.")?;
    if !response.status().is_success() {
        return Err(format!(
            "Databento returned {}. Check your contract, date and subscription.",
            response.status()
        ));
    }
    decode(&response.text().await.map_err(|_| "Incomplete response")?)
}
#[test]
fn prices_and_times() {
    let row = r#"{"hd":{"ts_event":"1735689600000000000"},"open":"20610.25","high":"20613.75","low":"20609.00","close":"20612.50","volume":"218"}"#;
    let b = decode(row).unwrap();
    assert_eq!(b[0].t, 1735689600000);
    assert_eq!(b[0].o, 20610.25);
    assert!(decode(&format!("{row}\n{row}")).is_err());
}
