//! Native chart studies operate entirely on the supplied replay prefix.
//! No network calls, saved scripts or implicit desktop state.
use crate::{Bar, feed};
use engine::{compare, pine};
use serde_json::{Value, json};

#[derive(serde::Deserialize)]
struct Request {
    symbol: String,
    minutes: i64,
    closed: bool,
    range: usize,
    bars: Vec<Bar>,
    #[serde(default)]
    script: String,
    #[serde(default)]
    peers: Vec<Vec<Bar>>,
}

fn valid(bars: &[Bar]) -> bool {
    bars.len() <= 3000 && bars.iter().all(Bar::valid) && bars.windows(2).all(|w| w[0].t < w[1].t)
}

pub fn evaluate(bytes: &[u8]) -> Result<Value, String> {
    if bytes.len() > 8_000_000 {
        return Err("Chart request too large".into());
    }
    let r: Request = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    if !feed::valid_ticker(&r.symbol)
        || !(1..=43200).contains(&r.minutes)
        || !(1..=3000).contains(&r.range)
        || r.bars.is_empty()
        || !valid(&r.bars)
        || r.peers.len() > 3
        || !r.peers.iter().all(|p| valid(p))
    {
        return Err("Invalid chart data or study interval".into());
    }
    let start = r.bars.len().saturating_sub(r.range);
    let window = &r.bars[start..];
    let mut lines = Vec::new();
    let mut messages = Vec::new();
    if !r.peers.is_empty() {
        let mut inputs = vec![window];
        inputs.extend(r.peers.iter().map(Vec::as_slice));
        match compare::compare(&inputs, None, window.len()) {
            Ok(result) => {
                // Rebase every peer to the same primary close. Preserve gaps.
                let base = result.series[0].closes[0];
                let indices = result
                    .timestamps
                    .iter()
                    .map(|t| window.partition_point(|b| b.t < *t))
                    .collect::<Vec<_>>();
                for (i, series) in result.series.iter().enumerate() {
                    let pct = series.returns_pct.last().unwrap();
                    if i == 0 {
                        messages.push(format!("{} {pct:+.2}%", r.symbol));
                        continue;
                    }
                    let mut values = vec![None; window.len()];
                    for (&index, change) in indices.iter().zip(&series.returns_pct) {
                        values[index] = Some(base * (1. + change / 100.));
                    }
                    lines
                        .push(json!({"kind":"peer","values":values,"label":format!("{pct:+.2}%")}));
                }
                let last = *result.timestamps.last().unwrap();
                messages.push(format!(
                    "{} shared bars through {} UTC",
                    indices.len(),
                    crate::when(last, "%d %b %H:%M")
                ));
            }
            Err(e) => messages.push(format!("Comparison: {e}")),
        }
    }
    if !r.script.trim().is_empty() {
        match pine::run(&r.script, &r.bars, &r.symbol, r.minutes, r.closed) {
            Ok(out) => {
                let mut summary = format!(
                    "Pine · {} plots · {} drawings · {} alerts",
                    out.plots.len(),
                    out.labels.len() + out.segments.len(),
                    out.alerts.len()
                );
                if let Some(equity) = out.curve.last() {
                    summary.push_str(&format!(
                        " · {} simulated trades · Equity {equity:.2}",
                        out.trades.len()
                    ));
                }
                messages.push(summary);
                messages.extend(out.warnings.into_iter().take(3));
                for (index, plot) in out.plots.iter().enumerate() {
                    let values = (start..r.bars.len())
                        .map(|i| {
                            let source = i as i64 - i64::from(plot.offset);
                            plot.values
                                .get(usize::try_from(source).ok()?)
                                .copied()
                                .flatten()
                                .filter(|v| v.is_finite())
                        })
                        .collect::<Vec<_>>();
                    lines.push(json!({"kind":if out.overlay {"plot"} else {"panel"},
                        "values":values,"label":format!("Plot {}",index+1)}));
                }
            }
            Err(e) => messages.push(format!("Pine error: {e}")),
        }
    }
    Ok(json!({"version":1,"lines":lines,"summary":messages.join("   ·   ")}))
}
