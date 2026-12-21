pub mod analysis;
pub mod compare;
pub mod flow;
pub mod layouts;
pub mod paper;
pub mod pine;
pub mod research;

use serde::{Deserialize, Serialize};
use std::io::{Read, Write};

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "UPPERCASE")]
pub struct Bar {
    #[serde(alias = "time", alias = "timestamp")]
    pub t: i64,
    #[serde(alias = "open")]
    pub o: f64,
    #[serde(alias = "high")]
    pub h: f64,
    #[serde(alias = "low")]
    pub l: f64,
    #[serde(alias = "close")]
    pub c: f64,
    #[serde(alias = "volume", default)]
    pub v: f64,
}
impl Bar {
    pub fn valid(&self) -> bool {
        self.t >= 0
            && self.t < 253402300800000
            && [self.o, self.h, self.l, self.c, self.v]
                .iter()
                .all(|n| n.is_finite())
            && self.l <= self.o.min(self.c)
            && self.h >= self.o.max(self.c)
            && self.v >= 0.
    }
}
pub fn read_csv(r: impl Read) -> Result<Vec<Bar>, String> {
    let mut bars = Vec::<Bar>::new();
    for row in csv::ReaderBuilder::new()
        .trim(csv::Trim::All)
        .from_reader(r)
        .deserialize()
    {
        let b: Bar = row.map_err(|e| e.to_string())?;
        if !b.valid() || bars.last().is_some_and(|p| p.t >= b.t) {
            return Err(format!(
                "Invalid OHLCV or timestamp on row {}",
                bars.len() + 2
            ));
        }
        bars.push(b);
        if bars.len() > 1_000_000 {
            return Err("CSV exceeds one million rows".into());
        }
    }
    if bars.is_empty() {
        return Err("Empty CSV".into());
    }
    Ok(bars)
}
pub fn write_csv(w: impl Write, bars: &[Bar]) -> Result<(), String> {
    let mut out = csv::WriterBuilder::new().has_headers(false).from_writer(w);
    out.write_record(["timestamp", "open", "high", "low", "close", "volume"])
        .map_err(|e| e.to_string())?;
    for b in bars {
        out.serialize(b).map_err(|e| e.to_string())?
    }
    out.flush().map_err(|e| e.to_string())
}
/// Pass only the source prefix visible at the replay clock.
pub fn aggregate(bars: &[Bar], minutes: i64) -> Vec<Bar> {
    let step = minutes.max(1) * 60000;
    let mut out = Vec::<Bar>::new();
    for &b in bars {
        let t = b.t / step * step;
        if let Some(p) = out.last_mut().filter(|p| p.t == t) {
            p.c = b.c;
            p.v += b.v;
            p.h = p.h.max(b.h);
            p.l = p.l.min(b.l);
        } else {
            out.push(Bar { t, ..b })
        }
    }
    out
}
pub fn sample(symbol: &str, n: usize) -> Vec<Bar> {
    let base = match symbol {
        "ETHUSDT" => 3240.,
        "SOLUSDT" => 175.,
        "BNBUSDT" => 620.,
        "XRPUSDT" => 2.4,
        "ADAUSDT" => 0.82,
        _ => 96800.,
    };
    let mut seed = symbol
        .bytes()
        .fold(1889u64, |s, b| s.wrapping_mul(31) + b as u64);
    let mut rand = || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        (seed >> 32) as f64 / u32::MAX as f64
    };
    let mut c = base;
    (0..n)
        .map(|i| {
            let x = i as f64;
            let o = c;
            c = (o + base
                * ((rand() - 0.5) * 0.0025
                    + 0.00028 * (x / 28.).cos()
                    + 0.00012 * (x / 116.).sin()))
            .max(base * 0.2);
            let h = o.max(c) + base * rand() * 0.00065;
            let l = o.min(c) - base * rand() * 0.00065;
            Bar {
                t: 1735689600000 + i as i64 * 60000,
                o,
                h,
                l,
                c,
                v: (rand() * 12. + 1.) * (1. + (c - o).abs() / base * 2000.),
            }
        })
        .collect()
}
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Alert {
    pub symbol: String,
    pub price: f64,
    pub triggered: bool,
}
impl Alert {
    pub fn update(&mut self, symbol: &str, old: f64, new: f64) -> bool {
        if !self.triggered
            && self.symbol == symbol
            && ((old < self.price && new >= self.price) || (old > self.price && new <= self.price))
        {
            self.triggered = true;
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replay_prefix() {
        let b = sample("BTCUSDT", 100);
        let a = aggregate(&b[..7], 5);
        assert_eq!(a.len(), 2);
        assert_eq!(a[1].c, b[6].c);
        assert_eq!(a[1].h, b[5].h.max(b[6].h));
    }
    #[test]
    fn csv() {
        let b = sample("BTCUSDT", 100);
        let mut v = Vec::new();
        write_csv(&mut v, &b).unwrap();
        assert_eq!(read_csv(v.as_slice()).unwrap(), b);
        assert!(read_csv("T,O,H,L,C,V\n1,5,1,2,5,1".as_bytes()).is_err());
    }
    #[test]
    fn once() {
        let mut a = Alert {
            symbol: "A".into(),
            price: 2.,
            triggered: false,
        };
        assert!(!a.update("B", 1., 3.));
        assert!(a.update("A", 1., 2.));
        assert!(!a.update("A", 3., 1.));
    }
}
