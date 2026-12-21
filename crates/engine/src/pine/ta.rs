//! Series state is scoped to the function instance and the source call site.
use super::{
    Bar,
    runtime::{Args, Value},
};
use Value::{Num, Tuple};
const NAN: f64 = f64::NAN;

pub fn tr(bars: &[Bar], i: usize, handle_na: bool) -> f64 {
    let b = bars[i];
    if i == 0 {
        return if handle_na { b.h - b.l } else { NAN };
    }
    let prev = bars[i - 1].c;
    (b.h - b.l).max((b.h - prev).abs()).max((b.l - prev).abs())
}
fn period(v: f64) -> Result<usize, String> {
    if !(1.0..=100000.).contains(&v) {
        return Err("Period must be between 1 and 100000".into());
    }
    Ok(v as usize)
}
fn extreme(window: &[[f64; 3]], col: usize, high: bool) -> (f64, f64) {
    let (mut best, mut offset) = (NAN, NAN);
    for (k, row) in window.iter().rev().enumerate() {
        let v = row[col];
        if v.is_finite() && (best.is_nan() || if high { v > best } else { v < best }) {
            best = v;
            offset = -(k as f64);
        }
    }
    (best, offset)
}
#[derive(Default)]
pub struct State {
    data: Vec<[f64; 3]>,
    smooth: Option<f64>,
    sums: [f64; 3],
}
impl State {
    pub fn update(
        &mut self,
        name: &str,
        args: &Args,
        bars: &[Bar],
        i: usize,
        fuel: &mut usize,
    ) -> Result<Value, String> {
        let b = bars[i];
        let (mut x, mut y, z) = (args.n(0), args.n(1), args.n(2));
        let default_source = |high| if high { b.h } else { b.l };
        let count = args.0.len();
        let n = match name {
            "ta.barssince" => {
                if args.param("condition", 0).yes() {
                    self.smooth = Some(i as f64);
                }
                return Ok(Num(i as f64 - self.smooth.unwrap_or(NAN)));
            }
            "ta.valuewhen" => {
                let occurrence = args.param("occurrence", 2).n();
                if !(0.0..=100000.).contains(&occurrence) || occurrence.fract() != 0. {
                    return Err("Expected a nonnegative integer occurrence".into());
                }
                if args.param("condition", 0).yes() {
                    self.data.push([args.param("source", 1).n(), 0., 0.]);
                }
                return Ok(Num(self
                    .data
                    .len()
                    .checked_sub(1 + occurrence as usize)
                    .map_or(NAN, |j| self.data[j][0])));
            }
            "ta.rising" | "ta.falling" => {
                let n = period(args.param("length", 1).n())?;
                let current = args.param("source", 0).n();
                let window = &self.data[self.data.len().saturating_sub(n)..];
                *fuel = fuel
                    .checked_sub(window.len())
                    .ok_or("Study work limit exceeded")?;
                let high = name == "ta.rising";
                let prev = extreme(window, 0, high).0;
                let better = if high { current > prev } else { current < prev };
                if current.is_finite() {
                    self.data.push([current, 0., 0.]);
                }
                return Ok(Num(if better { 1. } else { 0. }));
            }
            "ta.tr" => return Ok(Num(tr(bars, i, args.get(0).yes()))),
            "ta.cum" => {
                if x.is_finite() {
                    self.sums[0] += x;
                }
                return Ok(Num(self.sums[0]));
            }
            "fixnan" => {
                if x.is_finite() {
                    self.smooth = Some(x);
                }
                return Ok(Num(self.smooth.unwrap_or(NAN)));
            }
            "ta.vwap" => {
                let anchor = if count > 1 {
                    args.get(1).yes()
                } else {
                    i == 0 || bars[i - 1].t / 86400000 != b.t / 86400000
                };
                if anchor {
                    self.sums = [0.; 3];
                }
                self.sums[0] += x * b.v;
                self.sums[1] += b.v;
                self.sums[2] += x * x * b.v;
                let mean = self.sums[0] / self.sums[1];
                if count < 3 {
                    return Ok(Num(mean));
                }
                let band = (self.sums[2] / self.sums[1] - mean * mean).max(0.).sqrt() * z;
                return Ok(Tuple(
                    vec![Num(mean), Num(mean + band), Num(mean - band)].into(),
                ));
            }
            "ta.crossover" | "ta.crossunder" | "ta.cross" => {
                let old = self.smooth.replace(x - y).unwrap_or(NAN);
                let up = x > y && old <= 0.;
                let down = x < y && old >= 0.;
                return Ok(Num(
                    if (up && name != "ta.crossunder") || (down && name != "ta.crossover") {
                        1.
                    } else {
                        0.
                    },
                ));
            }
            "ta.change" | "ta.mom" | "ta.roc" => {
                let p = if count > 1 { period(y)? } else { 1 };
                let old = self
                    .data
                    .len()
                    .checked_sub(p)
                    .map_or(NAN, |k| self.data[k][0]);
                self.data.push([x, 0., 0.]);
                return Ok(Num(if name == "ta.roc" {
                    100. * (x - old) / old
                } else {
                    x - old
                }));
            }
            "ta.atr" => {
                let p = period(x)?;
                x = tr(bars, i, true);
                p
            }
            "ta.highest" | "ta.lowest" | "ta.highestbars" | "ta.lowestbars" => {
                if count == 1 {
                    y = x;
                    x = default_source(name.contains("high"));
                }
                period(y)?
            }
            "ta.pivotlow" | "ta.pivothigh" => {
                if count == 2 {
                    let left = x;
                    x = default_source(name.ends_with("high"));
                    self.data.push([x, b.v, 0.]);
                    return self.pivot(left, y, name, fuel);
                }
                self.data.push([x, b.v, 0.]);
                return self.pivot(y, z, name, fuel);
            }
            "ta.variance"
            | "ta.range"
            | "ta.median"
            | "ta.percentile_nearest_rank"
            | "ta.percentile_linear_interpolation" => {
                x = args.param("source", 0).n();
                period(args.param("length", 1).n())?
            }
            "ta.correlation" => period(z)?,
            "ta.stoch" => period(args.n(3))?,
            "ta.sma" | "ta.ema" | "ta.rma" | "ta.wma" | "ta.vwma" | "math.sum" | "ta.stdev"
            | "ta.dev" | "ta.linreg" => period(y)?,
            _ => return Err(format!("Unsupported study {name}")),
        };
        self.data
            .push([x, if name == "ta.vwma" { b.v } else { y }, z]);
        if self.data.len() < n {
            return Ok(Num(NAN));
        }
        let window = &self.data[self.data.len() - n..];
        let len = n as f64;
        let mean = || window.iter().map(|v| v[0]).sum::<f64>() / len;
        if !matches!(name, "ta.ema" | "ta.atr" | "ta.rma") || self.smooth.is_none() {
            *fuel = fuel.checked_sub(n).ok_or("Study work limit exceeded")?;
        }
        Ok(Num(match name {
            "ta.ema" | "ta.atr" | "ta.rma" => {
                let alpha = if name == "ta.ema" {
                    2. / (len + 1.)
                } else {
                    1. / len
                };
                let value = self
                    .smooth
                    .map_or_else(mean, |p| alpha * x + (1. - alpha) * p);
                self.smooth = value.is_finite().then_some(value);
                value
            }
            "ta.sma" => mean(),
            "math.sum" => window.iter().map(|v| v[0]).sum(),
            "ta.wma" => {
                window
                    .iter()
                    .enumerate()
                    .map(|(j, v)| v[0] * (j + 1) as f64)
                    .sum::<f64>()
                    / (len * (len + 1.) / 2.)
            }
            "ta.vwma" => {
                window.iter().map(|v| v[0] * v[1]).sum::<f64>()
                    / window.iter().map(|v| v[1]).sum::<f64>()
            }
            "ta.range" => extreme(window, 0, true).0 - extreme(window, 0, false).0,
            "ta.median" | "ta.percentile_nearest_rank" | "ta.percentile_linear_interpolation" => {
                *fuel = fuel
                    .checked_sub(n * n.ilog2() as usize)
                    .ok_or("Percentile work limit exceeded")?;
                let pct = if name == "ta.median" {
                    50.
                } else {
                    args.param("percentage", 2).n()
                };
                if !(0.0..=100.).contains(&pct) {
                    return Err("Percentage must be between 0 and 100".into());
                }
                let mut sorted = window.iter().map(|v| v[0]).collect::<Vec<_>>();
                if sorted.iter().any(|x| !x.is_finite()) {
                    return Ok(Num(NAN));
                }
                sorted.sort_unstable_by(f64::total_cmp);
                if name == "ta.percentile_nearest_rank" {
                    sorted[((pct * len / 100.).ceil() as usize).saturating_sub(1)]
                } else {
                    let rank = pct * (len - 1.) / 100.;
                    let a = sorted[rank.floor() as usize];
                    a + (sorted[rank.ceil() as usize] - a) * rank.fract()
                }
            }
            "ta.stdev" | "ta.dev" | "ta.variance" => {
                let avg = mean();
                if name == "ta.dev" {
                    window.iter().map(|v| (v[0] - avg).abs()).sum::<f64>() / len
                } else {
                    let denom = if args.param("biased", 2).n() == 0. {
                        len - 1.
                    } else {
                        len
                    };
                    let variance = window.iter().map(|v| (v[0] - avg).powi(2)).sum::<f64>() / denom;
                    if name == "ta.variance" {
                        variance
                    } else {
                        variance.sqrt()
                    }
                }
            }
            "ta.correlation" => {
                let a = mean();
                let b = window.iter().map(|v| v[1]).sum::<f64>() / len;
                let (mut xx, mut xy, mut yy) = (0., 0., 0.);
                for v in window {
                    let (x, y) = (v[0] - a, v[1] - b);
                    xx += x * x;
                    xy += x * y;
                    yy += y * y;
                }
                xy / (xx * yy).sqrt()
            }
            "ta.linreg" => {
                let (mut xx, mut xy, mut sx, mut sy) = (0., 0., 0., 0.);
                for (j, v) in window.iter().enumerate() {
                    let x = j as f64;
                    xx += x * x;
                    xy += x * v[0];
                    sx += x;
                    sy += v[0];
                }
                let slope = if n == 1 {
                    0.
                } else {
                    (len * xy - sx * sy) / (len * xx - sx * sx)
                };
                (sy - slope * sx) / len + slope * (len - 1. - z)
            }
            "ta.stoch" => {
                let hi = extreme(window, 1, true).0;
                let lo = extreme(window, 2, false).0;
                100. * (x - lo) / (hi - lo)
            }
            _ => {
                let (v, offset) = extreme(window, 0, name.contains("high"));
                if name.ends_with("bars") { offset } else { v }
            }
        }))
    }
    fn pivot(&self, left: f64, right: f64, name: &str, fuel: &mut usize) -> Result<Value, String> {
        let l = period(left)?;
        let n = l + period(right)? + 1;
        if self.data.len() < n {
            return Ok(Num(NAN));
        }
        *fuel = fuel.checked_sub(n).ok_or("Pivot work limit exceeded")?;
        let w = &self.data[self.data.len() - n..];
        let p = w[l][0];
        for (j, v) in w.iter().enumerate() {
            if v[0].is_nan()
                || (v[0] == p && j > l)
                || (if name.ends_with("high") {
                    v[0] > p
                } else {
                    v[0] < p
                })
            {
                return Ok(Num(NAN));
            }
        }
        Ok(Num(p))
    }
}
