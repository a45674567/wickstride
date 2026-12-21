//! Single-position strategy simulation. Decisions use close data, orders activate
//! on the next bar. Equity includes both entry fees and the open position.
use super::{Bar, Trade, runtime::Args};

struct Position {
    side: i32,
    qty: f64,
    entry: f64,
    index: usize,
    id: String,
}
struct Entry {
    side: i32,
    qty: f64,
    id: String,
}
struct Exit {
    stop: f64,
    limit: f64,
    id: String,
}
pub struct Broker {
    cash: f64,
    qty: f64,
    kind: String,
    commission: f64,
    position: Option<Position>,
    pending: Option<Entry>,
    exit: Option<Exit>,
}
impl Broker {
    pub fn new(a: &Args) -> Result<Self, String> {
        if a.named("process_orders_on_close").is_some_and(|x| x.yes())
            || a.number("slippage", 0.) != 0.
            || a.named("calc_on_order_fills").is_some_and(|x| x.yes())
        {
            return Err("Only next-bar execution without strategy slippage is supported".into());
        }
        let cash = a.number("initial_capital", 10000.);
        let qty = a.number("default_qty_value", 1.);
        let commission = a.number("commission_value", 0.) / 100.;
        if !cash.is_finite()
            || cash <= 0.
            || !qty.is_finite()
            || qty <= 0.
            || !commission.is_finite()
            || commission < 0.
            || a.number("pyramiding", 0.) != 0.
        {
            return Err("Invalid sizing, fees or unsupported pyramiding".into());
        }
        let kind = a
            .named("default_qty_type")
            .map(|v| v.string())
            .unwrap_or_else(|| "strategy.fixed".into());
        Ok(Self {
            cash,
            qty,
            kind,
            commission,
            position: None,
            pending: None,
            exit: None,
        })
    }
    pub fn size(&self) -> f64 {
        self.position.as_ref().map_or(0., |p| p.qty * p.side as f64)
    }
    pub fn avg(&self) -> f64 {
        self.position.as_ref().map_or(f64::NAN, |p| p.entry)
    }
    pub fn equity(&self, price: f64) -> f64 {
        self.cash
            + self.position.as_ref().map_or(0., |p| {
                (price - p.entry) * self.size() - p.entry * p.qty * self.commission
            })
    }
    fn close(&mut self, i: usize, price: f64, out: &mut Vec<Trade>) {
        if let Some(p) = self.position.take() {
            let fee = (p.entry * p.qty + price * p.qty) * self.commission;
            let pnl = (price - p.entry) * p.side as f64 * p.qty - fee;
            self.cash += pnl;
            out.push(Trade {
                entry_bar: p.index,
                entry: p.entry,
                exit_bar: i,
                exit: price,
                side: p.side,
                qty: p.qty,
                fee,
                pnl,
            });
            self.exit = None;
        }
    }
    pub fn before(&mut self, i: usize, b: Bar, trades: &mut Vec<Trade>) {
        if let Some(order) = self.pending.take()
            && b.o > 0.
            && self.position.as_ref().is_none_or(|p| p.side != order.side)
        {
            self.close(i, b.o, trades);
            let qty = if order.qty.is_finite() {
                order.qty
            } else {
                match self.kind.as_str() {
                    "strategy.percent_of_equity" => self.cash * (self.qty / 100.) / b.o,
                    "strategy.cash" => self.qty / b.o,
                    _ => self.qty,
                }
            };
            if order.side != 0 && qty > 0. && qty.is_finite() {
                self.position = Some(Position {
                    side: order.side,
                    qty,
                    entry: b.o,
                    index: i,
                    id: order.id,
                });
            }
        }
        if let (Some(p), Some(ex)) = (&self.position, &self.exit)
            && (ex.id.is_empty() || ex.id == p.id)
        {
            let price = if p.side > 0 {
                if b.l <= ex.stop {
                    b.o.min(ex.stop)
                } else if b.h >= ex.limit {
                    b.o.max(ex.limit)
                } else {
                    return;
                }
            } else if b.h >= ex.stop {
                b.o.max(ex.stop)
            } else if b.l <= ex.limit {
                b.o.min(ex.limit)
            } else {
                return;
            };
            self.close(i, price, trades);
        }
    }
    pub fn order(&mut self, name: &str, a: &Args) -> Result<(), String> {
        if a.named("qty_percent").is_some()
            || (name != "strategy.entry" && a.named("qty").is_some())
            || a.named("immediately").is_some_and(|x| x.yes())
        {
            return Err("Partial and immediate strategy exits are unsupported".into());
        }
        if a.named("when").is_some_and(|x| !x.yes()) {
            return Ok(());
        }
        let id = a.param("id", 0).string();
        match name {
            "strategy.entry" => {
                let side = a.param("direction", 1).n() as i32;
                if !matches!(side, 1 | -1)
                    || a.named("stop").is_some()
                    || a.named("limit").is_some()
                {
                    return Err("Expected a market entry with a direction".into());
                }
                self.pending = Some(Entry {
                    id,
                    side,
                    qty: a.param("qty", 2).n(),
                });
            }
            "strategy.close" | "strategy.close_all" => {
                if self
                    .position
                    .as_ref()
                    .is_some_and(|p| name == "strategy.close_all" || p.id == id)
                {
                    self.pending = Some(Entry {
                        id,
                        side: 0,
                        qty: 0.,
                    });
                }
            }
            "strategy.exit" => {
                if a.named("stop").is_none() && a.named("limit").is_none() {
                    return Err("strategy.exit requires stop or limit".into());
                }
                let stop = a.number("stop", f64::NAN);
                let limit = a.number("limit", f64::NAN);
                let id = a.param("from_entry", 1).string();
                self.exit = Some(Exit {
                    id: if id == "na" { String::new() } else { id },
                    stop,
                    limit,
                });
            }
            _ => return Err(format!("Unsupported order {name}")),
        }
        Ok(())
    }
}
