use super::feed::Venue;
use engine::{Alert, Bar, analysis::Style, paper::Account};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Drawing {
    pub kind: usize,
    pub symbol: String,
    pub points: Vec<(i64, f64)>,
    pub text: String,
}
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Workspace {
    pub venue: Venue,
    pub symbol: String,
    pub watch: Vec<String>,
    pub intervals: [i64; 8],
    pub style: Style,
    pub layout: usize,
    pub pane_symbols: [Option<String>; 7],
    pub pane_venue: Venue,
    pub sync_time: bool,
    pub link_intervals: bool,
    pub returns: Vec<String>,
    pub linked_draft: Vec<String>,
    pub manual_refresh: bool,
    pub markets_view: bool,
    pub sidebar: bool,
    pub overlay: String,
    pub study: String,
    pub volume: bool,
    pub profile: bool,
    pub contrast: bool,
    pub drawings: Vec<Drawing>,
    pub alerts: Vec<Alert>,
    pub notes: BTreeMap<String, String>,
    pub books: BTreeMap<String, Account>,
    pub fee: u32,
    pub slippage: u32,
    pub max_exposure: u32,
    pub script: String,
    pub source: String,
    pub scale: f32,
    pub mode: u8,
}
impl Default for Workspace {
    fn default() -> Self {
        Self {
            venue: Venue::Demo,
            symbol: "BTCUSDT".into(),
            watch: [
                "BTCUSDT", "ETHUSDT", "SOLUSDT", "BNBUSDT", "XRPUSDT", "ADAUSDT",
            ]
            .map(str::to_owned)
            .to_vec(),
            intervals: [5, 15, 30, 60, 1, 3, 10, 120],
            style: Style::Candles,
            layout: 0,
            pane_symbols: Default::default(),
            pane_venue: Venue::Demo,
            sync_time: false,
            link_intervals: false,
            returns: vec![],
            linked_draft: vec![],
            manual_refresh: false,
            markets_view: false,
            sidebar: true,
            overlay: "EMA".into(),
            study: "None".into(),
            volume: true,
            profile: false,
            contrast: false,
            drawings: vec![],
            alerts: vec![],
            notes: BTreeMap::new(),
            books: BTreeMap::new(),
            fee: 10,
            slippage: 2,
            max_exposure: 100,
            script: "strat_ma_cross".into(),
            source: engine::pine::SCRIPTS
                .iter()
                .find(|p| p.0 == "strat_ma_cross")
                .unwrap()
                .1
                .into(),
            scale: 1.,
            mode: 0,
        }
    }
}
impl Workspace {
    pub fn key(&self) -> String {
        format!("{:?} / {}", self.venue, self.symbol)
    }
    pub fn validate(&self) -> bool {
        self.layout < 42
            && (1..=100).contains(&self.max_exposure)
            && self.fee <= 1000
            && self.slippage <= 1000
            && self.intervals.iter().all(|m| (1..=43200).contains(m))
            && self
                .drawings
                .iter()
                .all(|d| d.points.len() >= 2 && d.kind <= 17)
            && self
                .pane_symbols
                .iter()
                .flatten()
                .all(|s| super::feed::valid_ticker(s))
            && self.returns.len() <= 3
            && self.linked_draft.len() <= 3
            && self
                .linked_draft
                .iter()
                .all(|s| super::feed::valid_ticker(s))
            && self.returns.iter().enumerate().all(|(i, s)| {
                super::feed::valid_ticker(s) && *s != self.symbol && !self.returns[..i].contains(s)
            })
            && self.watch.len() <= 100
            && (0.8..=2.).contains(&self.scale)
    }
}
pub struct Store {
    db: Connection,
}
impl Store {
    pub fn new() -> Result<Self, String> {
        let dir = directories::ProjectDirs::from("org", "Wickstride", "Wickstride")
            .ok_or("No app directory")?;
        let base = dir.data_local_dir();
        std::fs::create_dir_all(base).map_err(|e| e.to_string())?;
        Self::open(Connection::open(base.join("workspace.db")).map_err(|e| e.to_string())?)
    }
    pub(super) fn open(db: Connection) -> Result<Self, String> {
        db.execute_batch("PRAGMA journal_mode=WAL; CREATE TABLE IF NOT EXISTS records (key TEXT PRIMARY KEY, data TEXT NOT NULL); PRAGMA user_version=1;").map_err(|e|e.to_string())?;
        Ok(Self { db })
    }
    pub fn put(&self, k: &str, val: &impl Serialize) -> Result<(), String> {
        let text = serde_json::to_string(val).map_err(|e| e.to_string())?;
        self.db
            .execute(
                "INSERT OR REPLACE INTO records VALUES(?1,?2)",
                params![k, text],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    pub fn get<T: serde::de::DeserializeOwned>(&self, k: &str) -> Option<T> {
        let s: String = self
            .db
            .query_row("SELECT data FROM records WHERE key=?1", [k], |r| r.get(0))
            .ok()?;
        serde_json::from_str(&s).ok()
    }
    pub fn cache(&self, key: &str, bars: &[Bar]) -> Result<(), String> {
        self.put(&format!("bars:{key}"), &bars)
    }
}
#[test]
fn restore() {
    let s = Store::open(Connection::open_in_memory().unwrap()).unwrap();
    let mut w = Workspace::default();
    w.intervals[1] = 7;
    s.put("space", &w).unwrap();
    assert_eq!(s.get::<Workspace>("space").unwrap().intervals[1], 7);
}
