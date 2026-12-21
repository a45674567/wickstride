//! Only settled bars enter a signal. Trades fill at the following open.
use crate::{
    Bar,
    analysis::{Metrics, ema, metrics, rsi},
};
#[derive(Debug)]
pub struct Study {
    pub price: f64,
    pub change: f64,
    pub rsi: f64,
    pub volume: f64,
    pub above: bool,
}
pub fn screen(bars: &[Bar]) -> Option<Study> {
    if bars.len() < 26 {
        return None;
    }
    let close: Vec<_> = bars.iter().map(|b| b.c).collect();
    let price = *close.last()?;
    let change =
        100. * (price - close[close.len() - 25]) / close[close.len() - 25].abs().max(1e-12);
    Some(Study {
        price,
        change,
        rsi: *rsi(&close, 14).last()?,
        volume: bars.last()?.v,
        above: price > *ema(&close, 26).last()?,
    })
}
pub struct Trial {
    pub pair: (usize, usize),
    pub score: Metrics,
    pub holdout: Metrics,
    pub trades: usize,
}
pub struct Fold {
    pub from: i64,
    pub to: i64,
    pub best: (usize, usize),
    pub train_pct: f64,
    pub test_pct: f64,
}
pub struct Lab {
    pub trials: Vec<Trial>,
    pub folds: Vec<Fold>,
    pub out_pct: f64,
}
struct Model {
    pair: (usize, usize),
    signal: Vec<bool>,
}
impl Model {
    fn new(close: &[f64], fast: usize, slow: usize) -> Self {
        Self {
            pair: (fast, slow),
            signal: ema(close, fast)
                .iter()
                .zip(ema(close, slow))
                .map(|(a, b)| *a > b)
                .collect(),
        }
    }
    fn simulate(&self, b: &[Bar], start: usize, end: usize, cost: f64) -> (Vec<f64>, usize) {
        let mut cash = 10000.;
        let mut qty = 0.;
        let mut curve = vec![cash];
        let mut trades = 0;
        for i in start..end {
            if i > 0 && self.signal[i - 1] && qty == 0. {
                qty = cash / (b[i].o * (1. + cost));
                cash = 0.;
                trades += 1;
            } else if i > 0 && !self.signal[i - 1] && qty > 0. {
                cash = qty * b[i].o * (1. - cost);
                qty = 0.;
            }
            curve.push(cash + qty * b[i].c * if i + 1 == end { 1. - cost } else { 1. });
        }
        (curve, trades)
    }
}
/// Four expanding windows. Every fold starts flat and pays exit costs.
pub fn study(b: &[Bar], cost_bps: u32, minutes: i64) -> Result<Lab, String> {
    if b.len() < 200 || b.iter().any(|b| !b.valid() || b.l <= 0.) {
        return Err("Use at least 200 positive-price bars".into());
    }
    let xs: Vec<_> = b.iter().map(|b| b.c).collect();
    let mut models = vec![];
    for f in [5, 9, 12] {
        for s in [21, 34, 55] {
            models.push(Model::new(&xs, f, s));
        }
    }
    let cost = cost_bps as f64 / 10000.;
    let split = b.len() * 3 / 4;
    let periods = 525600. / minutes.max(1) as f64;
    let mut trials: Vec<_> = models
        .iter()
        .map(|m| {
            let (curve, trades) = m.simulate(b, 0, split, cost);
            let (test, _) = m.simulate(b, split, b.len(), cost);
            Trial {
                pair: m.pair,
                score: metrics(&curve, periods),
                holdout: metrics(&test, periods),
                trades,
            }
        })
        .collect();
    trials.sort_by(|a, b| b.score.net.total_cmp(&a.score.net));
    let mut folds = vec![];
    let mut growth = 1.;
    for i in 4..8 {
        let start = b.len() * i / 8;
        let end = b.len() * (i + 1) / 8;
        let (winner, profit) = models
            .iter()
            .map(|m| {
                let (curve, _) = m.simulate(b, 0, start, cost);
                (m, curve.last().unwrap() - 10000.)
            })
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap();
        let (test, _) = winner.simulate(b, start, end, cost);
        let ratio = test.last().unwrap() / 10000.;
        growth *= ratio;
        folds.push(Fold {
            from: b[start].t,
            to: b[end - 1].t,
            best: winner.pair,
            train_pct: profit / 100.,
            test_pct: (ratio - 1.) * 100.,
        })
    }
    Ok(Lab {
        trials,
        folds,
        out_pct: (growth - 1.) * 100.,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_future_leak() {
        let mut b = crate::sample("BTC", 800);
        let initial = study(&b, 10, 1).unwrap();
        for x in &mut b[600..] {
            x.h *= 4.;
            x.c = x.h
        }
        let end = study(&b, 10, 1).unwrap();
        for (a, b) in initial.trials.iter().zip(end.trials) {
            assert_eq!(a.pair, b.pair);
            assert_eq!(a.score.net, b.score.net)
        }
        assert_eq!(initial.folds[0].test_pct, end.folds[0].test_pct);
        assert_eq!(initial.folds[2].best, end.folds[2].best);
    }
    #[test]
    fn costs() {
        let b = crate::sample("BTC", 400);
        let model = Model {
            pair: (5, 21),
            signal: vec![true; 400],
        };
        let (clear, n) = model.simulate(&b, 0, 400, 0.);
        let (net, _) = model.simulate(&b, 0, 400, 0.01);
        assert_eq!(n, 1);
        assert!(net.last() < clear.last());
    }
}
