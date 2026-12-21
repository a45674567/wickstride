//! Long-only, cash-settled paper accounts. Only the replay clock can advance a resting order.
use crate::Bar;
use rust_decimal::Decimal as D;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Default, Serialize, Deserialize, Debug, PartialEq)]
pub enum Kind {
    #[default]
    Market,
    Limit(f64),
    Stop(f64),
    Exits {
        stop: f64,
        target: f64,
    },
}
impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Market => "Market",
            Self::Limit(_) => "Limit",
            Self::Stop(_) => "Stop",
            Self::Exits { .. } => "Paired exits",
        }
    }
    fn validate(self, buy: bool, close: f64) -> Result<(), String> {
        match self {
            Self::Market => Ok(()),
            Self::Limit(p) if valid_price(p) && (if buy { p < close } else { p > close }) => Ok(()),
            Self::Stop(p) if valid_price(p) && (if buy { p > close } else { p < close }) => Ok(()),
            Self::Exits { stop, target }
                if !buy
                    && valid_price(stop)
                    && valid_price(target)
                    && stop < close
                    && close < target =>
            {
                Ok(())
            }
            Self::Limit(_) if buy => Err("Set the buy limit below the close".into()),
            Self::Limit(_) => Err("Set the sell limit above the close".into()),
            Self::Stop(_) if buy => Err("Set the buy stop above the close".into()),
            Self::Stop(_) => Err("Set the sell stop below the close".into()),
            _ => Err("For a long exit, place the stop below and the target above the close".into()),
        }
    }
    // The open is observable first. With an ambiguous intrabar path take the adverse exit.
    fn hit(self, buy: bool, b: Bar) -> Option<(Self, f64)> {
        match self {
            Self::Limit(p) if buy && b.l <= p => Some((self, b.o.min(p))),
            Self::Limit(p) if !buy && b.h >= p => Some((self, b.o.max(p))),
            Self::Stop(p) if buy && b.h >= p => Some((self, b.o.max(p))),
            Self::Stop(p) if !buy && b.l <= p => Some((self, b.o.min(p))),
            Self::Exits { stop, target } if !buy => {
                if b.o >= target {
                    Some((Self::Limit(target), b.o))
                } else if b.l <= stop {
                    Some((Self::Stop(stop), b.o.min(stop)))
                } else if b.h >= target {
                    Some((Self::Limit(target), target))
                } else {
                    None
                }
            }
            _ => None,
        }
    }
}

fn valid_price(p: f64) -> bool {
    (1e-18..=1e12).contains(&p)
}
fn decimal(n: f64) -> Result<D, String> {
    D::try_from(n).map_err(|e| e.to_string())
}

#[derive(Clone, Copy, Serialize, Deserialize, Debug)]
pub struct Ticket {
    pub kind: Kind,
    pub size: f64,
    pub fee_bps: u32,
    pub slip_bps: u32,
    pub max_exposure: u32,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Pending {
    pub ticket: Ticket,
    pub symbol: String,
    pub placed: i64,
    pub checked: i64,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Fill {
    pub symbol: String,
    pub t: i64,
    pub qty: D,
    pub price: D,
    pub fee: D,
    pub pnl: D,
    pub note: String,
    pub tag: String,
    #[serde(default)]
    pub kind: Kind,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Account {
    pub cash: D,
    pub qty: D,
    pub basis: D,
    pub fills: Vec<Fill>,
    #[serde(default)]
    pub pending: Option<Pending>,
    #[serde(default)]
    pub last_event: Option<(i64, String)>,
}
impl Default for Account {
    fn default() -> Self {
        Self {
            cash: D::from(10000),
            qty: D::ZERO,
            basis: D::ZERO,
            fills: vec![],
            pending: None,
            last_event: None,
        }
    }
}
struct Settlement {
    cash: D,
    qty: D,
    basis: D,
    pnl: D,
}

impl Account {
    pub fn mark(&self, p: f64) -> f64 {
        f64::try_from(self.cash).unwrap_or_default()
            + f64::try_from(self.qty).unwrap_or_default() * p
    }
    pub fn unrealized(&self, p: f64) -> f64 {
        f64::try_from(self.qty).unwrap_or_default()
            * (p - f64::try_from(self.basis).unwrap_or_default())
    }
    pub fn checkpoint(&self) -> Option<i64> {
        [
            self.fills.last().map(|f| f.t),
            self.pending.as_ref().map(|o| o.checked),
            self.last_event.as_ref().map(|e| e.0),
        ]
        .into_iter()
        .flatten()
        .max()
    }
    fn settle(&self, price: D, size: D, fee: D) -> Result<Settlement, String> {
        if price <= D::ZERO || size.is_zero() || fee < D::ZERO {
            return Err("Check price, size and costs".into());
        }
        let overflow = "Order outside supported range";
        let qty = self.qty.checked_add(size).ok_or(overflow)?;
        if qty < D::ZERO {
            return Err("Sell up to the number of units held".into());
        }
        let value = price.checked_mul(size).ok_or(overflow)?;
        let debit = value.checked_add(fee).ok_or(overflow)?;
        let cash = self.cash.checked_sub(debit).ok_or(overflow)?;
        if cash < D::ZERO {
            return Err("Insufficient paper cash".into());
        }
        let mut basis = self.basis;
        let mut pnl = D::ZERO;
        if size > D::ZERO {
            basis = basis
                .checked_mul(self.qty)
                .and_then(|v| v.checked_add(value))
                .and_then(|v| v.checked_add(fee))
                .and_then(|v| v.checked_div(qty))
                .ok_or(overflow)?;
        } else {
            pnl = basis
                .checked_sub(price)
                .and_then(|v| v.checked_mul(size))
                .and_then(|v| v.checked_sub(fee))
                .ok_or(overflow)?;
        }
        if qty.is_zero() {
            basis = D::ZERO;
        }
        Ok(Settlement {
            cash,
            qty,
            basis,
            pnl,
        })
    }
    fn quote(
        &self,
        symbol: &str,
        t: i64,
        raw: f64,
        order: Ticket,
    ) -> Result<(Fill, Settlement), String> {
        if !valid_price(raw)
            || !order.size.is_finite()
            || order.size.abs() > 1e10
            || order.fee_bps > 1000
            || order.slip_bps > 1000
            || !(1..=100).contains(&order.max_exposure)
        {
            return Err("Check price, quantity, costs and exposure".into());
        }
        if self.checkpoint().is_some_and(|last| last > t)
            || self.fills.last().is_some_and(|f| f.symbol != symbol)
        {
            return Err("Resume at the last account event on the same symbol".into());
        }
        let qty = decimal(order.size)?.round_dp(10);
        let slip = D::new(order.slip_bps as i64, 4);
        let buy = qty > D::ZERO;
        let mut price = decimal(raw)? * (D::ONE + if buy { slip } else { -slip });
        if let Kind::Limit(limit) = order.kind {
            let cap = decimal(limit)?;
            price = if buy { price.min(cap) } else { price.max(cap) };
        }
        let fee = (price * qty).abs() * D::new(order.fee_bps as i64, 4);
        let s = self.settle(price, qty, fee)?;
        if buy {
            let exposure = s.qty.checked_mul(price).ok_or("Position too large")?;
            let budget = s.cash.checked_add(exposure).ok_or("Position too large")?
                * D::new(order.max_exposure as i64, 2);
            if exposure > budget {
                return Err(format!("Exceeds {}% exposure cap", order.max_exposure));
            }
        }
        Ok((
            Fill {
                symbol: symbol.into(),
                t,
                qty,
                price,
                fee,
                pnl: s.pnl,
                note: String::new(),
                tag: String::new(),
                kind: order.kind,
            },
            s,
        ))
    }
    fn book(&mut self, fill: Fill, s: Settlement) {
        self.cash = s.cash;
        self.qty = s.qty;
        self.basis = s.basis;
        self.fills.push(fill);
        self.last_event = None;
    }
    pub fn preview(&self, symbol: &str, bar: Bar, order: Ticket) -> Result<Fill, String> {
        if self.pending.is_some() {
            return Err("Cancel the working order first".into());
        }
        if !valid_price(bar.c) {
            return Err("A positive close is required".into());
        }
        order.kind.validate(order.size > 0., bar.c)?;
        let reference = match order.kind {
            Kind::Market => bar.c,
            Kind::Limit(p) | Kind::Stop(p) => p,
            Kind::Exits { stop, .. } => stop,
        };
        self.quote(symbol, bar.t, reference, order).map(|v| v.0)
    }
    pub fn fill(
        &mut self,
        symbol: &str,
        t: i64,
        price: f64,
        size: f64,
        fee_bps: u32,
        slip_bps: u32,
    ) -> Result<(), String> {
        self.submit(
            symbol,
            Bar {
                t,
                c: price,
                ..Bar::default()
            },
            Ticket {
                kind: Kind::Market,
                size,
                fee_bps,
                slip_bps,
                max_exposure: 100,
            },
        )
    }
    pub fn submit(&mut self, symbol: &str, bar: Bar, order: Ticket) -> Result<(), String> {
        let fill = self.preview(symbol, bar, order)?;
        if order.kind == Kind::Market {
            let s = self.settle(fill.price, fill.qty, fill.fee)?;
            self.book(fill, s);
        } else {
            self.pending = Some(Pending {
                ticket: order,
                symbol: symbol.into(),
                placed: bar.t,
                checked: bar.t,
            });
            self.last_event = None;
        }
        Ok(())
    }
    pub fn cancel(&mut self, t: i64) -> bool {
        if self.pending.as_ref().is_some_and(|p| p.checked <= t) {
            self.pending = None;
            self.last_event = Some((t, "Order cancelled".into()));
            true
        } else {
            false
        }
    }
    /// Scan chronological, visible source bars once. Report the first terminal event.
    pub fn advance(&mut self, symbol: &str, bars: &[Bar]) -> Option<(i64, Result<usize, String>)> {
        let pending = self.pending.as_mut()?;
        if pending.symbol != symbol {
            return None;
        }
        let mut order = pending.ticket;
        let first = bars.partition_point(|b| b.t <= pending.checked);
        for &bar in &bars[first..] {
            pending.checked = bar.t;
            let Some((kind, raw)) = order.kind.hit(order.size > 0., bar) else {
                continue;
            };
            order.kind = kind;
            self.pending = None;
            let result = match self.quote(symbol, bar.t, raw, order) {
                Ok((fill, s)) => {
                    self.book(fill, s);
                    Ok(self.fills.len() - 1)
                }
                Err(e) => {
                    self.last_event = Some((bar.t, e.clone()));
                    Err(e)
                }
            };
            return Some((bar.t, result));
        }
        None
    }
    /// Rebuild the ledger from immutable execution values, including legacy market fills.
    pub fn reconcile(&self, symbol: &str) -> Result<(), String> {
        let mut ledger = Self::default();
        let mut last = 0;
        for f in &self.fills {
            if f.t < last || f.symbol != symbol {
                return Err("Inconsistent fill history".into());
            }
            last = f.t;
            let s = ledger.settle(f.price, f.qty, f.fee)?;
            if f.pnl != s.pnl {
                return Err("Realized profit mismatch".into());
            }
            ledger.cash = s.cash;
            ledger.qty = s.qty;
            ledger.basis = s.basis;
        }
        if (ledger.cash, ledger.qty, ledger.basis) != (self.cash, self.qty, self.basis) {
            return Err("Balance mismatch".into());
        }
        if let Some(p) = &self.pending
            && (p.symbol != symbol
                || p.placed < last
                || p.checked < p.placed
                || p.ticket.kind == Kind::Market)
        {
            return Err("Inconsistent working order".into());
        }
        Ok(())
    }
}
