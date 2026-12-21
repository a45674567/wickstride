use engine::{
    Bar,
    flow::{Depth, Print},
};
use futures_util::StreamExt;
use serde_json::Value;
use std::{
    sync::mpsc::{Receiver, SyncSender, sync_channel},
    time::Duration,
};
use tokio::time::{sleep, timeout};
type Tx = SyncSender<Event>;
type Result<T> = std::result::Result<T, String>;
pub enum Event {
    History(Vec<Bar>),
    Candle(Bar),
    Trade(Print),
    Book(Depth),
    Status(String),
    Quote(String, f64, f64),
}
pub struct Feed {
    pub rx: Receiver<Event>,
    job: tokio::task::JoinHandle<()>,
}
impl Drop for Feed {
    fn drop(&mut self) {
        self.job.abort()
    }
}
#[derive(serde::Serialize, serde::Deserialize, Copy, Clone, PartialEq, Debug, Default)]
pub enum Venue {
    #[default]
    Demo,
    Binance,
    Futures,
    Kraken,
    Bybit,
    Frankfurter,
    TwelveData,
    Alpaca,
    File,
}
impl Venue {
    pub fn minutes(self) -> i64 {
        if self == Self::Frankfurter { 1440 } else { 1 }
    }
    pub fn sample(self) -> &'static str {
        match self {
            Self::Frankfurter => "EURUSD",
            Self::Alpaca => "AAPL",
            Self::TwelveData => "EUR/USD",
            Self::Kraken => "XBTUSD",
            _ => "BTCUSDT",
        }
    }
}
fn num(v: &Value) -> Result<f64> {
    let n = v
        .as_f64()
        .or_else(|| v.as_str()?.parse().ok())
        .filter(|n| n.is_finite());
    n.ok_or_else(|| "Bad price or quantity".into())
}
fn fields(v: &Value, time: i64, vol: usize) -> Result<Bar> {
    let b = Bar {
        t: time,
        o: num(&v[1])?,
        h: num(&v[2])?,
        l: num(&v[3])?,
        c: num(&v[4])?,
        v: num(&v[vol])?,
    };
    if b.valid() {
        Ok(b)
    } else {
        Err("Invalid bar".into())
    }
}
fn millis(v: &Value) -> Result<i64> {
    v.as_i64()
        .or_else(|| v.as_str()?.parse().ok())
        .ok_or_else(|| "Missing time".into())
}
async fn get(req: reqwest::RequestBuilder) -> Result<Value> {
    let r = req
        .send()
        .await
        .map_err(|e| format!("Connection failed ({})", e.without_url()))?;
    if !r.status().is_success() {
        return Err(format!("Provider returned {}", r.status()));
    }
    r.json()
        .await
        .map_err(|_| "Invalid provider response".into())
}
fn date(s: &str) -> Result<i64> {
    chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d")
        .map(|d| d.and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp_millis())
        .map_err(|e| e.to_string())
}
pub async fn history(c: &reqwest::Client, venue: Venue, s: &str) -> Result<Vec<Bar>> {
    if s.is_empty()
        || s.len() > 32
        || !s
            .bytes()
            .all(|x| x.is_ascii_alphanumeric() || b"./_-".contains(&x))
    {
        return Err("Check symbol".into());
    }
    let mut bars = vec![];
    match venue {
        Venue::Demo => return Ok(engine::sample(s, 3000)),
        Venue::File => return Err("Open a local CSV".into()),
        Venue::Binance | Venue::Futures | Venue::Bybit | Venue::Kraken => {
            let url = match venue {
                Venue::Bybit => format!(
                    "https://api.bybit.com/v5/market/kline?category=spot&interval=1&limit=1000&symbol={s}"
                ),
                Venue::Kraken => {
                    format!("https://api.kraken.com/0/public/OHLC?interval=1&pair={s}")
                }
                Venue::Futures => format!(
                    "https://fapi.binance.com/fapi/v1/klines?symbol={s}&interval=1m&limit=1000"
                ),
                _ => format!(
                    "https://data-api.binance.vision/api/v3/klines?symbol={s}&interval=1m&limit=1000"
                ),
            };
            let j = get(c.get(url)).await?;
            let kr = venue == Venue::Kraken;
            let rows = match venue {
                Venue::Bybit => j["result"]["list"].as_array(),
                Venue::Kraken => j["result"]
                    .as_object()
                    .and_then(|o| o.values().find_map(Value::as_array)),
                _ => j.as_array(),
            }
            .ok_or("No candles for this symbol")?;
            for v in rows {
                bars.push(fields(
                    v,
                    millis(&v[0])?
                        .checked_mul(if kr { 1000 } else { 1 })
                        .ok_or("Time overflow")?,
                    if kr { 6 } else { 5 },
                )?)
            }
        }
        Venue::Frankfurter => {
            if s.len() != 6 {
                return Err("Enter six letters, e.g. EURUSD".into());
            }
            let start = (chrono::Utc::now() - chrono::Duration::days(730)).format("%Y-%m-%d");
            let j = get(c.get(format!(
                "https://api.frankfurter.dev/v1/{start}..?base={}&symbols={}",
                &s[..3],
                &s[3..]
            )))
            .await?;
            for (d, r) in j["rates"].as_object().ok_or("No daily rates")? {
                let p = num(&r[&s[3..]])?;
                bars.push(Bar {
                    t: date(d)?,
                    o: p,
                    h: p,
                    l: p,
                    c: p,
                    v: 0.,
                })
            }
        }
        Venue::TwelveData => {
            let key = std::env::var("TWELVE_DATA_API_KEY")
                .map_err(|_| "Set TWELVE_DATA_API_KEY and restart")?;
            let j=get(c.get(format!("https://api.twelvedata.com/time_series?symbol={s}&interval=1min&outputsize=1000&timezone=UTC")).header("Authorization",format!("apikey {key}"))).await?;
            for v in j["values"]
                .as_array()
                .ok_or("No data. Check symbol, key and entitlement.")?
            {
                let t = chrono::NaiveDateTime::parse_from_str(
                    v["datetime"].as_str().unwrap_or(""),
                    "%Y-%m-%d %H:%M:%S",
                )
                .map_err(|e| e.to_string())?
                .and_utc()
                .timestamp_millis();
                bars.push(Bar {
                    t,
                    o: num(&v["open"])?,
                    h: num(&v["high"])?,
                    l: num(&v["low"])?,
                    c: num(&v["close"])?,
                    v: num(&v["volume"]).unwrap_or_default(),
                })
            }
        }
        Venue::Alpaca => {
            let key =
                std::env::var("APCA_API_KEY_ID").map_err(|_| "Set APCA_API_KEY_ID and restart")?;
            let secret = std::env::var("APCA_API_SECRET_KEY")
                .map_err(|_| "Set APCA_API_SECRET_KEY and restart")?;
            let start = (chrono::Utc::now() - chrono::Duration::days(10)).format("%Y-%m-%d");
            let j=get(c.get(format!("https://data.alpaca.markets/v2/stocks/{s}/bars?timeframe=1Min&feed=iex&start={start}&sort=desc&limit=1000")).header("APCA-API-KEY-ID",key).header("APCA-API-SECRET-KEY",secret)).await?;
            for v in j["bars"].as_array().ok_or("No stock bars")? {
                let t = chrono::DateTime::parse_from_rfc3339(v["t"].as_str().unwrap_or(""))
                    .map_err(|e| e.to_string())?
                    .timestamp_millis();
                bars.push(Bar {
                    t,
                    o: num(&v["o"])?,
                    h: num(&v["h"])?,
                    l: num(&v["l"])?,
                    c: num(&v["c"])?,
                    v: num(&v["v"])?,
                })
            }
        }
    }
    bars.sort_by_key(|b| b.t);
    bars.dedup_by_key(|b| b.t);
    if bars.is_empty() || bars.iter().any(|b| !b.valid()) {
        return Err("Missing or invalid bars".into());
    }
    Ok(bars)
}
fn levels(v: &Value) -> Result<Vec<(f64, f64)>> {
    v.as_array()
        .ok_or("Missing levels")?
        .iter()
        .map(|p| Ok((num(&p[0])?, num(&p[1])?)))
        .collect()
}
fn parse_event(msg: &str) -> Result<Option<Event>> {
    let j: Value = serde_json::from_str(msg).map_err(|e| e.to_string())?;
    let v = &j["data"];
    Ok(match v["e"].as_str() {
        Some("kline") => {
            let k = &v["k"];
            let b = Bar {
                t: millis(&k["t"])?,
                o: num(&k["o"])?,
                h: num(&k["h"])?,
                l: num(&k["l"])?,
                c: num(&k["c"])?,
                v: num(&k["v"])?,
            };
            if !b.valid() {
                return Err("Bad candle".into());
            }
            Some(Event::Candle(b))
        }
        Some("aggTrade") => Some(Event::Trade(Print {
            time: millis(&v["T"])?,
            price: num(&v["p"])?,
            amount: num(&v["q"])?,
            buy: !v["m"].as_bool().ok_or("Missing side")?,
            id: v["a"].as_u64().ok_or("Missing trade ID")?,
        })),
        Some("24hrMiniTicker") => Some(Event::Quote(
            v["s"].as_str().ok_or("Missing symbol")?.into(),
            num(&v["c"])?,
            num(&v["o"])?,
        )),
        _ if v["lastUpdateId"].is_u64() => Some(Event::Book(Depth {
            time: chrono::Utc::now().timestamp_millis(),
            sequence: v["lastUpdateId"].as_u64().unwrap(),
            bids: levels(&v["bids"])?,
            asks: levels(&v["asks"])?,
        })),
        _ => None,
    })
}
/// Poll complete snapshots when a network permits HTTPS but blocks WebSockets.
/// Trade IDs are deduplicated by Flow. Gaps can occur in highly active markets.
pub async fn snapshot(c: &reqwest::Client, tx: &Tx, s: &str) -> Result<()> {
    let base = "https://data-api.binance.vision/api/v3";
    let (book, prints, bars) = tokio::try_join!(
        get(c.get(format!("{base}/depth?symbol={s}&limit=20"))),
        get(c.get(format!("{base}/aggTrades?symbol={s}&limit=250"))),
        get(c.get(format!("{base}/klines?symbol={s}&interval=1m&limit=2")))
    )?;
    let send = |e| tx.try_send(e).map_err(|_| "Event queue full".to_string());
    let mut last = 0;
    for p in prints.as_array().ok_or("Missing trade data")? {
        last = millis(&p["T"])?;
        send(Event::Trade(Print {
            time: last,
            id: p["a"].as_u64().ok_or("No ID")?,
            price: num(&p["p"])?,
            amount: num(&p["q"])?,
            buy: !p["m"].as_bool().ok_or("Missing aggressor")?,
        }))?;
    }
    send(Event::Book(Depth {
        time: last,
        sequence: book["lastUpdateId"].as_u64().ok_or("No book ID")?,
        bids: levels(&book["bids"])?,
        asks: levels(&book["asks"])?,
    }))?;
    for v in bars.as_array().ok_or("No recent bars")? {
        send(Event::Candle(fields(v, millis(&v[0])?, 5)?))?
    }
    Ok(())
}
async fn stream(tx: &Tx, s: &str, watch: &[String]) -> Result<()> {
    let k = s.to_ascii_lowercase();
    let tickers = watch
        .iter()
        .take(25)
        .map(|w| format!("/{}@miniTicker", w.to_ascii_lowercase()))
        .collect::<String>();
    let url = format!(
        "wss://data-stream.binance.vision/stream?streams={k}@kline_1m/{k}@aggTrade/{k}@depth20@1000ms{tickers}"
    );
    let (mut ws, _) = timeout(
        Duration::from_secs(10),
        tokio_tungstenite::connect_async(url),
    )
    .await
    .map_err(|_| "Socket timeout")?
    .map_err(|_| "Streaming unavailable")?;
    let mut last = tokio::time::Instant::now();
    let mut live = false;
    loop {
        let msg = timeout(Duration::from_secs(15), ws.next())
            .await
            .map_err(|_| "No recent events")?
            .ok_or("Disconnected")?
            .map_err(|_| "Stream interrupted")?;
        if let Ok(txt) = msg.to_text()
            && let Some(e) = parse_event(txt)?
        {
            if matches!(e, Event::Candle(_) | Event::Trade(_)) {
                last = tokio::time::Instant::now();
                if !live {
                    tx.try_send(Event::Status("Streaming".into()))
                        .map_err(|_| "Queue full")?;
                    live = true;
                }
            }
            tx.try_send(e).map_err(|_| "Queue full")?;
        }
        if last.elapsed().as_secs() > 25 {
            return Err("No recent prices".into());
        }
    }
}
pub fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()
        .unwrap()
}
pub fn start(venue: Venue, s: String, watch: Vec<String>) -> Feed {
    let (tx, rx) = sync_channel(4096);
    let job = tokio::spawn(async move {
        let c = client();
        let mut delay = 5;
        loop {
            let result = history(&c, venue, &s).await;
            let status = match result {
                Ok(bars) => {
                    if tx.try_send(Event::History(bars)).is_err() {
                        break;
                    }
                    if venue == Venue::Binance {
                        let _ = tx.try_send(Event::Status("Snapshot • Connecting stream".into()));
                        let err = stream(&tx, &s, &watch).await.unwrap_err();
                        let _ = tx.try_send(Event::Status(format!("{err} • Getting snapshot")));
                        let mut message = "Reconnecting".to_owned();
                        for _ in 0..60 {
                            if let Err(e) = snapshot(&c, &tx, &s).await {
                                message = format!("{e} • Retrying");
                                break;
                            }
                            let _ = tx.try_send(Event::Status("Polling • 5s".into()));
                            sleep(Duration::from_secs(5)).await;
                        }
                        message
                    } else {
                        let _ = tx.try_send(Event::Status(if venue == Venue::Frankfurter {
                            "Daily reference".into()
                        } else {
                            "Snapshot • May be delayed".into()
                        }));
                        sleep(Duration::from_secs(match venue {
                            Venue::Frankfurter => 3600,
                            Venue::TwelveData | Venue::Alpaca => 300,
                            _ => 30,
                        }))
                        .await;
                        continue;
                    }
                }
                Err(e) => format!("{e} • Retrying"),
            };
            if tx.try_send(Event::Status(status)).is_err() {
                break;
            }
            sleep(Duration::from_secs(delay)).await;
            delay = (delay * 2).min(90)
        }
    });
    Feed { rx, job }
}

#[test]
fn parse_trade() {
    let Event::Trade(t) =
        parse_event(r#"{"data":{"e":"aggTrade","T":10,"p":"10","q":"2","a":12,"m":true}}"#)
            .unwrap()
            .unwrap()
    else {
        panic!()
    };
    assert!(!t.buy);
    assert_eq!(t.amount, 2.);
}
