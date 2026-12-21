use crate::Bar;
use serde::Deserialize;
use std::process::{Command, Stdio};

pub const SCRIPTS: [(&str, &str); 30] = [
    ("aroon", include_str!("../../../indicators/aroon.pine")),
    ("atr", include_str!("../../../indicators/atr.pine")),
    ("bias", include_str!("../../../indicators/bias.pine")),
    ("cci", include_str!("../../../indicators/cci.pine")),
    ("chan", include_str!("../../../indicators/chan.pine")),
    ("cmf", include_str!("../../../indicators/cmf.pine")),
    ("dmi", include_str!("../../../indicators/dmi.pine")),
    (
        "donchian",
        include_str!("../../../indicators/donchian.pine"),
    ),
    ("hma", include_str!("../../../indicators/hma.pine")),
    (
        "ichimoku",
        include_str!("../../../indicators/ichimoku.pine"),
    ),
    ("kc", include_str!("../../../indicators/kc.pine")),
    ("linreg", include_str!("../../../indicators/linreg.pine")),
    ("mfi", include_str!("../../../indicators/mfi.pine")),
    ("obv", include_str!("../../../indicators/obv.pine")),
    (
        "patterns",
        include_str!("../../../indicators/patterns.pine"),
    ),
    ("pivots", include_str!("../../../indicators/pivots.pine")),
    ("roc", include_str!("../../../indicators/roc.pine")),
    ("rsi_div", include_str!("../../../indicators/rsi_div.pine")),
    ("sar", include_str!("../../../indicators/sar.pine")),
    ("smc", include_str!("../../../indicators/smc.pine")),
    (
        "stochrsi",
        include_str!("../../../indicators/stochrsi.pine"),
    ),
    (
        "strat_ma_cross",
        include_str!("../../../indicators/strat_ma_cross.pine"),
    ),
    (
        "strat_supertrend",
        include_str!("../../../indicators/strat_supertrend.pine"),
    ),
    (
        "strat_trend",
        include_str!("../../../indicators/strat_trend.pine"),
    ),
    (
        "supertrend",
        include_str!("../../../indicators/supertrend.pine"),
    ),
    ("trix", include_str!("../../../indicators/trix.pine")),
    ("vwap", include_str!("../../../indicators/vwap.pine")),
    ("vwma", include_str!("../../../indicators/vwma.pine")),
    ("wma", include_str!("../../../indicators/wma.pine")),
    ("wr", include_str!("../../../indicators/wr.pine")),
];

#[derive(Deserialize, serde::Serialize, Clone, Debug)]
#[serde(rename_all = "PascalCase")]
pub struct Plot {
    pub values: Vec<Option<f64>>,
    pub offset: i32,
    pub color: u32,
}
#[derive(Deserialize, serde::Serialize, Clone, Debug)]
#[serde(rename_all = "PascalCase")]
pub struct Segment {
    pub a: i32,
    pub b: i32,
    pub y: f64,
    pub z: f64,
    #[serde(rename = "Box")]
    pub is_box: bool,
}
#[derive(Deserialize, serde::Serialize, Clone, Debug)]
#[serde(rename_all = "PascalCase")]
pub struct Label {
    pub x: usize,
    pub y: f64,
    pub text: String,
}
#[derive(Deserialize, serde::Serialize, Clone, Debug)]
#[serde(rename_all = "PascalCase")]
pub struct Trade {
    pub entry_bar: usize,
    pub exit_bar: usize,
    pub entry: f64,
    pub exit: f64,
    pub side: i32,
    pub qty: f64,
    #[serde(rename = "PnL")]
    pub pnl: f64,
    pub fee: f64,
}
#[derive(Deserialize, serde::Serialize, Clone, Debug)]
#[serde(rename_all = "PascalCase")]
pub struct Output {
    pub overlay: bool,
    pub plots: Vec<Plot>,
    pub levels: Vec<f64>,
    pub labels: Vec<Label>,
    pub segments: Vec<Segment>,
    pub curve: Vec<f64>,
    pub trades: Vec<Trade>,
    pub warnings: Vec<String>,
    pub alerts: Vec<usize>,
}
pub fn run(
    source: &str,
    bars: &[Bar],
    symbol: &str,
    minutes: i64,
    closed: bool,
) -> Result<Output, String> {
    if bars.is_empty() || bars.len() > 100000 || source.len() > 128000 {
        return Err("Supply 1–100,000 bars and a script up to 128 KB".into());
    }
    let exe = std::env::current_exe()
        .map_err(|e| e.to_string())?
        .with_file_name(format!("wick-pine{}", std::env::consts::EXE_SUFFIX));
    let mut cmd = Command::new(exe);
    cmd.env_clear();
    #[cfg(windows)]
    if let Some(system) = std::env::var_os("SystemRoot") {
        cmd.env("SystemRoot", system);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Keep wick-pine next to wickstride. {e}"))?;
    let req = serde_json::json!({"Source":source,"Bars":bars,"Minutes":minutes,"Symbol":symbol,"Closed":closed,"Tick":if bars[0].c.abs()<10.{0.00001}else{0.01}});
    let written = serde_json::to_writer(child.stdin.take().unwrap(), &req);
    let res = child.wait_with_output().map_err(|e| e.to_string())?;
    if !res.status.success() {
        return Err(String::from_utf8_lossy(&res.stderr)
            .chars()
            .take(400)
            .collect());
    }
    written.map_err(|e| e.to_string())?;
    serde_json::from_slice(&res.stdout).map_err(|e| e.to_string())
}
pub fn verify() -> Result<(), String> {
    let bars = crate::sample("BTCUSDT", 2000);
    for (name, source) in SCRIPTS {
        let o =
            run(source, &bars, "BTCUSDT", 1, true).map_err(|e| format!("{name} failed: {e}"))?;
        if !o.warnings.is_empty()
            || o.plots.iter().any(|p| p.values.len() != bars.len())
            || (name.starts_with("strat_") && (o.curve.len() != bars.len() || o.trades.is_empty()))
            || (o.segments.is_empty()
                && o.labels.is_empty()
                && !o.plots.iter().any(|p| p.values.iter().any(Option::is_some)))
        {
            return Err(format!(
                "{name} missing expected output or warnings {:?}",
                o.warnings
            ));
        }
        println!(
            "{name}: {} plots, {} objects, {} trades",
            o.plots.len(),
            o.segments.len() + o.labels.len(),
            o.trades.len()
        );
    }
    let v5 = run(
        "//@version=5\nindicator(\"Close\")\nplot(close)",
        &bars,
        "BTCUSDT",
        1,
        true,
    )?;
    if v5.plots[0]
        .values
        .last()
        .copied()
        .flatten()
        .is_none_or(|p| (p - bars.last().unwrap().c).abs() > 1e-9)
    {
        return Err("v5 close mismatch".into());
    }
    println!("30/30 bundled scripts and Pine v5 smoke test passed");
    Ok(())
}
