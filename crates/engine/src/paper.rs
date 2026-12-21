use rust_decimal::Decimal as D;
use serde::{Deserialize, Serialize};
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
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Account {
    pub cash: D,
    pub qty: D,
    pub basis: D,
    pub fills: Vec<Fill>,
}
impl Default for Account {
    fn default() -> Self {
        Self {
            cash: D::from(10000),
            qty: D::ZERO,
            basis: D::ZERO,
            fills: vec![],
        }
    }
}
impl Account {
    pub fn mark(&self, p: f64) -> f64 {
        f64::try_from(self.cash + self.qty * D::try_from(p).unwrap_or_default()).unwrap_or_default()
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
        if !(0.0..=1e12).contains(&price)
            || price == 0.
            || !size.is_finite()
            || size.abs() > 1e10
            || fee_bps > 1000
            || slip_bps > 1000
        {
            return Err("Check price, size and costs".into());
        }
        if self
            .fills
            .last()
            .is_some_and(|f| f.t > t || f.symbol != symbol)
        {
            return Err("Start a separate paper session before changing time or symbol".into());
        }
        let qty = D::try_from(size).map_err(|e| e.to_string())?.round_dp(10);
        if qty.is_zero() || self.qty + qty < D::ZERO {
            return Err("Use a positive size within your long position".into());
        }
        let slip = D::new(slip_bps as i64, 4);
        let p = D::try_from(price).map_err(|e| e.to_string())?
            * (D::ONE + if size > 0. { slip } else { -slip });
        let value = p * qty;
        let fee = value.abs() * D::new(fee_bps as i64, 4);
        if value + fee > self.cash {
            return Err("Insufficient paper cash".into());
        }
        let mut pnl = D::ZERO;
        if size > 0. {
            self.basis = (self.basis * self.qty + value + fee) / (self.qty + qty)
        } else {
            pnl = (self.basis - p) * qty - fee
        }
        self.cash -= value + fee;
        self.qty += qty;
        if self.qty.is_zero() {
            self.basis = D::ZERO
        }
        self.fills.push(Fill {
            symbol: symbol.into(),
            t,
            qty,
            price: p,
            fee,
            pnl,
            note: String::new(),
            tag: String::new(),
        });
        Ok(())
    }
}
#[test]
fn roundtrip() {
    let mut a = Account::default();
    a.fill("BTC", 1, 100., 2., 10, 0).unwrap();
    assert!(a.fill("BTC", 0, 120., -2., 10, 0).is_err());
    assert!(a.fill("BTC", 2, 120., -3., 10, 0).is_err());
    a.fill("BTC", 2, 120., -2., 10, 0).unwrap();
    assert_eq!(a.cash, D::new(1003956, 2));
    assert_eq!(a.fills[1].pnl, D::new(3956, 2));
}
