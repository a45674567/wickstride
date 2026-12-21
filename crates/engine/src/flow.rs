use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Depth {
    pub time: i64,
    pub sequence: u64,
    pub bids: Vec<(f64, f64)>,
    pub asks: Vec<(f64, f64)>,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Print {
    pub time: i64,
    pub id: u64,
    pub price: f64,
    pub amount: f64,
    pub buy: bool,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Flow {
    pub books: VecDeque<Depth>,
    pub trades: VecDeque<Print>,
    pub delta: f64,
}
impl Flow {
    /// Complete partial-book snapshots replace the previous book. Never apply a diff to a stale snapshot.
    pub fn snapshot(&mut self, d: Depth) {
        if self
            .books
            .back()
            .is_some_and(|old| old.sequence >= d.sequence)
        {
            return;
        }
        if d.bids.is_empty() || d.asks.is_empty() || d.bids[0].0 >= d.asks[0].0 {
            return;
        }
        if self.books.len() >= 240 {
            self.books.pop_front();
        }
        self.books.push_back(d)
    }
    pub fn trade(&mut self, p: Print) {
        if self.trades.back().is_some_and(|old| old.id >= p.id) {
            return;
        }
        self.delta += if p.buy { p.amount } else { -p.amount };
        if self.trades.len() >= 10000 {
            self.trades.pop_front();
        }
        self.trades.push_back(p)
    }
    pub fn footprint(&self, from: i64, tick: f64) -> BTreeMap<i64, [f64; 2]> {
        let mut m = BTreeMap::new();
        for p in self.trades.iter().filter(|p| p.time >= from) {
            m.entry((p.price / tick).floor() as i64).or_insert([0.; 2])[usize::from(p.buy)] +=
                p.amount;
        }
        m
    }
}
#[test]
fn no_duplicates() {
    let mut f = Flow::default();
    let p = Print {
        id: 7,
        time: 2,
        price: 123.,
        amount: 2.,
        buy: true,
    };
    f.trade(p);
    f.trade(p);
    f.trade(Print {
        id: 8,
        buy: false,
        ..p
    });
    assert_eq!(f.delta, 0.);
    assert_eq!(f.footprint(1, 1.)[&123], [2., 2.]);
    assert!(f.footprint(3, 1.).is_empty());
}
#[test]
fn stale() {
    let mut f = Flow::default();
    let d = Depth {
        time: 1,
        sequence: 3,
        bids: vec![(2., 1.)],
        asks: vec![(3., 1.)],
    };
    f.snapshot(d.clone());
    f.snapshot(Depth { sequence: 1, ..d });
    assert_eq!(f.books.len(), 1);
}
