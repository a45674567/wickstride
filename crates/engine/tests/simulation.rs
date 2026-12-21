use engine::{
    Bar,
    paper::{Account, Kind, Ticket},
};
use rust_decimal::Decimal as D;

fn candle(t: i64, o: f64, h: f64, l: f64) -> Bar {
    Bar {
        t,
        o,
        h,
        l,
        c: o,
        v: 1.,
    }
}
fn request(kind: Kind, size: f64) -> Ticket {
    Ticket {
        kind,
        size,
        fee_bps: 0,
        slip_bps: 0,
        max_exposure: 100,
    }
}
fn buy() -> Account {
    let mut a = Account::default();
    a.fill("BTC", 0, 100., 2., 0, 0).unwrap();
    a
}
#[test]
fn roundtrip_and_reconciliation() {
    let mut a = Account::default();
    a.fill("BTC", 1, 100., 2., 10, 0).unwrap();
    assert!(a.fill("BTC", 0, 120., -2., 10, 0).is_err());
    assert!(a.fill("BTC", 2, 120., -3., 10, 0).is_err());
    a.fill("BTC", 2, 120., -2., 10, 0).unwrap();
    assert_eq!(a.cash, D::new(1003956, 2));
    assert_eq!(a.fills[1].pnl, D::new(3956, 2));
    a.reconcile("BTC").unwrap();
    a.cash += D::ONE;
    assert!(a.reconcile("BTC").is_err());
    a.cash -= D::ONE;
    a.fills[1].pnl += D::ONE;
    assert!(a.reconcile("BTC").is_err());
}
#[test]
fn first_touch_only_and_no_retroactive_fills() {
    let mut a = Account::default();
    let bars = [
        candle(10, 100., 120., 10.),
        candle(20, 100., 101., 98.),
        candle(30, 90., 120., 70.),
        candle(40, 80., 100., 50.),
    ];
    a.submit("BTC", bars[0], request(Kind::Limit(95.), 1.))
        .unwrap();
    assert!(a.advance("BTC", &bars[..2]).is_none());
    assert_eq!(a.checkpoint(), Some(20));
    assert!(!a.cancel(10));
    assert!(a.advance("ETH", &bars).is_none());
    assert!(a.advance("BTC", &[candle(20, 90., 91., 80.)]).is_none());
    assert_eq!(a.advance("BTC", &bars), Some((30, Ok(0))));
    assert_eq!(a.fills[0].price, D::from(90));
    assert!(a.advance("BTC", &bars).is_none());
    assert_eq!(a.fills.len(), 1);
}
#[test]
fn slippage_never_breaks_a_limit() {
    for (kind, size, expected) in [(Kind::Limit(95.), 1., 95), (Kind::Limit(105.), -1., 105)] {
        let mut a = buy();
        a.submit(
            "BTC",
            candle(1, 100., 101., 99.),
            Ticket {
                slip_bps: 100,
                ..request(kind, size)
            },
        )
        .unwrap();
        assert_eq!(
            a.advance("BTC", &[candle(2, 100., 110., 90.)]),
            Some((2, Ok(1)))
        );
        assert_eq!(a.fills[1].price, D::from(expected));
    }
}
#[test]
fn paired_exits_resolve_open_before_intrabar_ambiguity() {
    for (open, low, expected) in [
        (100., 90., 95),
        (100., 99., 105),
        (110., 90., 110),
        (80., 70., 80),
    ] {
        let mut a = buy();
        a.submit(
            "BTC",
            candle(1, 100., 101., 99.),
            request(
                Kind::Exits {
                    stop: 95.,
                    target: 105.,
                },
                -2.,
            ),
        )
        .unwrap();
        assert_eq!(
            a.advance("BTC", &[candle(2, open, 115., low)]),
            Some((2, Ok(1)))
        );
        assert_eq!(a.fills[1].price, D::from(expected));
        assert!(a.pending.is_none() && a.qty.is_zero());
        a.reconcile("BTC").unwrap();
    }
}
#[test]
fn risk_is_rechecked_after_gap() {
    let mut a = Account::default();
    let req = Ticket {
        max_exposure: 10,
        ..request(Kind::Stop(101.), 9.)
    };
    let bar = candle(1, 100., 101., 99.);
    assert!(a.submit("BTC", bar, Ticket { size: 10., ..req }).is_err());
    a.submit("BTC", bar, req).unwrap();
    assert!(
        a.advance("BTC", &[candle(2, 125., 126., 124.)])
            .unwrap()
            .1
            .is_err()
    );
    assert_eq!(a.cash, D::from(10000));
    assert!(a.pending.is_none() && a.fills.is_empty());
    assert_eq!(a.checkpoint(), Some(2));
}
#[test]
fn pending_orders_survive_restore_and_can_be_cancelled() {
    let mut a = buy();
    let b = candle(1, 100., 101., 99.);
    a.submit("BTC", b, request(Kind::Stop(95.), -1.)).unwrap();
    assert!(a.fill("BTC", 1, 100., -2., 0, 0).is_err());
    let mut restored: Account = serde_json::from_str(&serde_json::to_string(&a).unwrap()).unwrap();
    assert!(restored.cancel(1));
    assert!(!restored.cancel(1));
    assert!(
        restored
            .advance("BTC", &[candle(2, 90., 90., 90.)])
            .is_none()
    );
    assert_eq!(restored.qty, D::from(2));
    restored.reconcile("BTC").unwrap();
}
#[test]
fn legacy_accounts_deserialize() {
    let mut data = serde_json::to_value(buy()).unwrap();
    data.as_object_mut().unwrap().remove("pending");
    data.as_object_mut().unwrap().remove("last_event");
    data["fills"][0].as_object_mut().unwrap().remove("kind");
    let restored: Account = serde_json::from_value(data).unwrap();
    assert_eq!(restored.fills[0].kind, Kind::Market);
    restored.reconcile("BTC").unwrap();
}
#[test]
fn rejects_invalid_levels_sizes_and_directions() {
    let mut a = buy();
    for o in [
        request(Kind::Limit(110.), 1.),
        request(Kind::Stop(90.), 1.),
        request(Kind::Limit(98.), -1.),
        request(Kind::Stop(f64::NAN), -1.),
        request(Kind::Market, f64::INFINITY),
        request(Kind::Market, 0.),
        request(
            Kind::Exits {
                stop: 95.,
                target: 101.,
            },
            1.,
        ),
        request(Kind::Stop(90.), -3.),
    ] {
        assert!(a.submit("BTC", candle(1, 100., 101., 99.), o).is_err());
    }
    a.reconcile("BTC").unwrap();
}
