use crate::Bar;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Style {
    #[default]
    Candles,
    Hollow,
    Heikin,
    Renko,
    Bars,
    Line,
    Area,
    Baseline,
}
pub const STYLES: [Style; 8] = [
    Style::Candles,
    Style::Hollow,
    Style::Heikin,
    Style::Renko,
    Style::Bars,
    Style::Line,
    Style::Area,
    Style::Baseline,
];

pub fn transform(src: &[Bar], style: Style) -> Vec<Bar> {
    let mut out = vec![];
    if src.is_empty() {
        return out;
    }
    let mut prev = src[0];
    for b in src {
        match style {
            Style::Heikin => {
                let o = (prev.o + prev.c) / 2.;
                let c = (b.o + b.c + b.l + b.h) / 4.;
                prev = Bar {
                    o,
                    c,
                    h: b.h.max(o),
                    l: b.l.min(o),
                    ..*b
                };
                out.push(prev)
            }
            Style::Renko => {
                let brick = (src[0].c.abs() * 0.001).max(0.000001);
                let n = (((b.c - prev.c) / brick).abs().floor() as usize).min(1000);
                if out.len() + n > 1_000_000 {
                    break;
                }
                for _ in 0..n {
                    let o = prev.c;
                    let c = o + (b.c - o).signum() * brick;
                    prev = Bar {
                        o,
                        c,
                        h: o.max(c),
                        l: o.min(c),
                        v: b.v / n as f64,
                        ..*b
                    };
                    out.push(prev)
                }
            }
            _ => return src.to_vec(),
        }
    }
    out
}
pub fn sma(xs: &[f64], n: usize) -> Vec<f64> {
    let mut sum = 0.;
    let mut count = 0;
    xs.iter()
        .enumerate()
        .map(|(i, x)| {
            if x.is_finite() {
                sum += x;
                count += 1
            }
            if i >= n && xs[i - n].is_finite() {
                sum -= xs[i - n];
                count -= 1
            }
            if count == n { sum / n as f64 } else { f64::NAN }
        })
        .collect()
}
fn smooth(xs: &[f64], n: usize, a: f64) -> Vec<f64> {
    let mut acc = 0.;
    let mut count = 0;
    xs.iter()
        .map(|&x| {
            if !x.is_finite() {
                return f64::NAN;
            }
            if count < n {
                acc += x;
                count += 1;
                if count < n {
                    return f64::NAN;
                }
                acc /= n as f64
            } else {
                acc += a * (x - acc)
            }
            acc
        })
        .collect()
}
pub fn ema(xs: &[f64], n: usize) -> Vec<f64> {
    smooth(xs, n, 2. / (n + 1) as f64)
}
pub fn rsi(xs: &[f64], n: usize) -> Vec<f64> {
    let mov = |sign: f64| {
        smooth(
            &xs.windows(2)
                .map(|p| ((p[1] - p[0]) * sign).max(0.))
                .collect::<Vec<_>>(),
            n,
            1. / n as f64,
        )
    };
    std::iter::once(f64::NAN)
        .chain(
            mov(1.)
                .into_iter()
                .zip(mov(-1.))
                .map(|(g, l)| if g + l == 0. { 50. } else { 100. * g / (g + l) }),
        )
        .take(xs.len())
        .collect()
}
pub fn series(b: &[Bar], key: &str) -> Vec<Vec<f64>> {
    let xs = b.iter().map(|b| b.c).collect::<Vec<_>>();
    match key {
        "EMA" => vec![ema(&xs, 12), ema(&xs, 26)],
        "MA" => vec![sma(&xs, 20)],
        "EMA 20" => vec![ema(&xs, 20)],
        "SMA 50" => vec![sma(&xs, 50)],
        "RSI" => vec![rsi(&xs, 14)],
        "BOLL" => {
            let m = sma(&xs, 20);
            let band = |s: f64| {
                m.iter()
                    .enumerate()
                    .map(|(i, y)| {
                        y + s
                            * (xs[i.saturating_sub(19)..=i]
                                .iter()
                                .map(|x| (x - y).powi(2))
                                .sum::<f64>()
                                / 20.)
                                .sqrt()
                    })
                    .collect()
            };
            vec![band(2.), band(-2.), m]
        }
        "MACD" => {
            let v = ema(&xs, 12)
                .into_iter()
                .zip(ema(&xs, 26))
                .map(|(f, s)| f - s)
                .collect::<Vec<_>>();
            let sig = ema(&v, 9);
            let hist = v.iter().zip(&sig).map(|(x, y)| x - y).collect();
            vec![v, sig, hist]
        }
        "KDJ" => {
            let (mut k, mut d) = (0., 0.);
            let mut ys = vec![vec![]; 3];
            for (i, b0) in b.iter().enumerate() {
                let win = &b[i.saturating_sub(8)..=i];
                let high = win.iter().map(|x| x.h).fold(f64::NEG_INFINITY, f64::max);
                let low = win.iter().map(|x| x.l).fold(f64::INFINITY, f64::min);
                if high > low {
                    k = (2. * k + 100. * (b0.c - low) / (high - low)) / 3.;
                    d = (2. * d + k) / 3.;
                }
                ys[0].push(k);
                ys[1].push(d);
                ys[2].push(3. * k - 2. * d);
            }
            ys
        }
        "AMO" | "VOL" => {
            let v = b
                .iter()
                .map(|x| {
                    if key == "AMO" {
                        x.v * (x.h + x.l + x.c) / 3.
                    } else {
                        x.v
                    }
                })
                .collect::<Vec<_>>();
            vec![sma(&v, 20), v]
        }
        _ => vec![],
    }
}

#[derive(Default, Debug, Serialize)]
pub struct Metrics {
    pub net: f64,
    pub drawdown: f64,
    pub sharpe: f64,
    pub sortino: f64,
}
pub fn metrics(curve: &[f64], periods: f64) -> Metrics {
    if curve.len() < 2 {
        return Metrics::default();
    }
    let mut peak = curve[0];
    let mut dd: f64 = 0.;
    let (mut sum, mut sq, mut down) = (0., 0., 0.);
    for p in curve.windows(2) {
        peak = peak.max(p[1]);
        if peak > 0. {
            dd = dd.max((peak - p[1]) / peak)
        }
        let r = if p[0] > 0. { p[1] / p[0] - 1. } else { 0. };
        sum += r;
        sq += r * r;
        down += r.min(0.).powi(2)
    }
    let n = (curve.len() - 1) as f64;
    let mean = sum / n;
    let ratio = |v: f64| {
        if v > 1e-18 {
            mean * (periods / v).sqrt()
        } else {
            0.
        }
    };
    Metrics {
        net: curve.last().unwrap() - curve[0],
        drawdown: 100. * dd,
        sharpe: ratio(sq / n - mean * mean),
        sortino: ratio(down / n),
    }
}
#[test]
fn calculations() {
    assert_eq!(ema(&[1., 2., 3., 4.], 3)[3], 3.);
    assert_eq!(rsi(&[1., 2., 3., 4.], 3)[3], 100.);
    assert_eq!(metrics(&[80., 100., 70., 95.], 365.).drawdown, 30.);
}
