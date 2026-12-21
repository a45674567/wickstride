//! Compare source closes at shared times. The primary slice defines the replay clock.
use crate::Bar;
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct Comparison {
    pub timestamps: Vec<i64>,
    pub series: Vec<Series>,
}

#[derive(Debug, Serialize)]
pub struct Series {
    pub closes: Vec<f64>,
    pub returns_pct: Vec<f64>,
    pub drawdowns_pct: Vec<f64>,
    pub max_drawdown_pct: f64,
    pub correlation: Option<f64>,
}

impl Series {
    fn new(closes: Vec<f64>) -> Result<Self, String> {
        let mut peak = closes[0];
        let mut returns_pct = Vec::with_capacity(closes.len());
        let mut drawdowns_pct = Vec::with_capacity(closes.len());
        let mut max_drawdown_pct = 0.0_f64;
        for &c in &closes {
            if !c.is_finite() || c <= 0. {
                return Err("Comparison requires positive, finite closes".into());
            }
            peak = peak.max(c);
            let change = (c / closes[0] - 1.) * 100.;
            if !change.is_finite() {
                return Err("Percentage change out of range".into());
            }
            let dip = (c / peak - 1.) * 100.;
            max_drawdown_pct = max_drawdown_pct.min(dip);
            drawdowns_pct.push(dip);
            returns_pct.push(change);
        }
        Ok(Self {
            closes,
            returns_pct,
            drawdowns_pct,
            max_drawdown_pct,
            correlation: None,
        })
    }
}

// Online covariance of consecutive simple returns, not price levels.
fn correlation(a: &[f64], b: &[f64]) -> Option<f64> {
    let (mut mx, mut my, mut xx, mut yy, mut xy) = (0., 0., 0., 0., 0.);
    for (i, (x, y)) in a.windows(2).zip(b.windows(2)).enumerate() {
        let n = (i + 1) as f64;
        let (x, y) = (x[1] / x[0] - 1., y[1] / y[0] - 1.);
        let (dx, dy) = (x - mx, y - my);
        mx += dx / n;
        my += dy / n;
        xx += dx * (x - mx);
        yy += dy * (y - my);
        xy += dx * (y - my);
    }
    let result = xy / xx.sqrt() / yy.sqrt();
    (a.len() >= 3 && xx > 0. && yy > 0. && result.is_finite()).then(|| result.clamp(-1., 1.))
}

/// Inputs must be sorted, unique UTC bars of the same cadence, as returned by
/// the feed and CSV readers. None preserves every matching source timestamp.
/// Some(minutes) keeps the last exact match in each UTC interval.
pub fn compare(
    inputs: &[&[Bar]],
    minutes: Option<i64>,
    limit: usize,
) -> Result<Comparison, String> {
    if !(2..=4).contains(&inputs.len())
        || limit < 2
        || minutes.is_some_and(|m| !(1..=43200).contains(&m))
    {
        return Err("Choose two to four series and at least two bars".into());
    }
    let mut timestamps = Vec::new();
    let mut columns = vec![Vec::new(); inputs.len()];
    let mut remaining = inputs.to_vec();
    // Intersect before resampling. Independent OHLC aggregation can pair
    // closes from different source bars, especially at a partial replay bar.
    'scan: while timestamps.len() < limit {
        let Some(t) = remaining
            .iter()
            .map(|v| v.last().map(|b| b.t))
            .min()
            .flatten()
        else {
            break;
        };
        for slice in &mut remaining {
            if slice.last().unwrap().t > t {
                *slice = &slice[..slice.partition_point(|b| b.t <= t)];
                if slice.last().is_none_or(|b| b.t != t) {
                    continue 'scan;
                }
            }
        }
        timestamps.push(t);
        let bucket_start = minutes.map_or(t, |m| {
            let step = m * 60000;
            t / step * step
        });
        for (slice, col) in remaining.iter_mut().zip(&mut columns) {
            let (bar, rest) = slice.split_last().unwrap();
            col.push(bar.c);
            // Skip older matches in this bucket even on very long CSVs.
            *slice = if rest.last().is_some_and(|b| b.t >= bucket_start) {
                &rest[..rest.partition_point(|b| b.t < bucket_start)]
            } else {
                rest
            };
        }
    }
    if timestamps.len() < 2 {
        return Err(
            "Need two matching times. Try a shorter interval or check the date ranges.".into(),
        );
    }
    timestamps.reverse();
    let mut series = columns
        .into_iter()
        .map(|mut c| {
            c.reverse();
            Series::new(c)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let (primary, peers) = series.split_first_mut().unwrap();
    for s in peers {
        s.correlation = correlation(&primary.closes, &s.closes);
    }
    Ok(Comparison { timestamps, series })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn bars(prices: &[f64]) -> Vec<Bar> {
        prices
            .iter()
            .enumerate()
            .map(|(i, &c)| Bar {
                t: i as i64 * 60000,
                c,
                ..Default::default()
            })
            .collect()
    }
    #[test]
    fn exact_join_precedes_aggregation_and_replay() {
        let a = bars(&[10., 11., 12., 13., 14., 15., 16., 17., 18.]);
        let mut b = bars(&[20., 21., 22., 23., 24., 25., 26., 27., 28.]);
        b.remove(4);
        let c = compare(&[&a[..7], &b], Some(5), 100).unwrap();
        assert_eq!(c.timestamps, [180000, 360000]);
        assert_eq!(c.series[0].closes, [13., 16.]);
        assert_eq!(c.series[1].closes, [23., 26.]);
        assert!(compare(&[&a[..4], &b], Some(5), 100).is_err());
    }
    #[test]
    fn four_way_intersection_rebases_after_windowing() {
        let v = bars(&[1., 2., 4., 5., 3., 6., 9., 1.]);
        let mut w = v.clone();
        w.remove(5);
        let c = compare(&[&v, &v[1..], &w, &v[..7]], None, 3).unwrap();
        assert_eq!(c.timestamps, [180000, 240000, 360000]);
        assert_eq!(c.series[2].closes, [5., 3., 9.]);
        assert_eq!(c.series[3].returns_pct, [0., -40., 80.]);
        assert_eq!(c.series[0].max_drawdown_pct, -40.);
        assert!((c.series[1].correlation.unwrap() - 1.).abs() < 1e-10);
    }
    #[test]
    fn correlation_uses_returns_and_handles_flat_series() {
        let a = bars(&[4., 6., 3., 3.]);
        let b = bars(&[4., 2., 3., 3.]);
        let flat = bars(&[5.; 4]);
        let c = compare(&[&a, &b, &flat], None, 4).unwrap();
        assert!((c.series[1].correlation.unwrap() + 1.).abs() < 1e-10);
        assert_eq!(c.series[2].correlation, None);
        assert_eq!(c.series[0].max_drawdown_pct, -50.);
        assert!(
            compare(&[&a, &b], None, 2).unwrap().series[1]
                .correlation
                .is_none()
        );
    }
    #[test]
    fn sparse_alignment_matches_a_forward_reference() {
        let a = crate::sample("BTCUSDT", 500);
        let b = crate::sample("SOLUSDT", 520)
            .into_iter()
            .enumerate()
            .filter(|(i, _)| i % 7 != 0)
            .map(|(_, x)| x)
            .collect::<Vec<_>>();
        let c = a.iter().copied().step_by(3).collect::<Vec<_>>();
        for step in [1, 2, 5, 13, 60] {
            for end in [10, 133, 248, 500] {
                let mut expected = std::collections::BTreeMap::new();
                for bar in &a[..end] {
                    if b.iter().any(|v| v.t == bar.t) && c.iter().any(|v| v.t == bar.t) {
                        expected.insert(bar.t / (step * 60000), bar.t);
                    }
                }
                let result = compare(&[&a[..end], &b, &c], Some(step), 18);
                if expected.len() < 2 {
                    assert!(result.is_err());
                    continue;
                }
                let all = expected.into_values().collect::<Vec<_>>();
                assert_eq!(
                    result.unwrap().timestamps,
                    all[all.len().saturating_sub(18)..]
                );
            }
        }
    }
    #[test]
    fn rejects_missing_and_invalid_samples() {
        let a = bars(&[4., 5., 6., 7.]);
        assert!(compare(&[&a, &[]], None, 100).is_err());
        assert!(compare(&[&a[..2], &a[2..]], None, 100).is_err());
        assert!(compare(&[&a, &bars(&[0., 1.])], None, 100).is_err());
        assert!(compare(&[&a, &a], Some(0), 100).is_err());
    }
}
