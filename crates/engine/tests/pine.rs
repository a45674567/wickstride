//! Reference summaries recorded from Alpha 2 on sample("BTCUSDT", 2000).
//! Golden data is test-only. No script is selected by name at runtime.
use engine::{
    pine::{self, Output},
    sample,
};
use serde_json::Value;

fn compare(values: impl Iterator<Item = Option<f64>>, expected: &Value) {
    let valid: Vec<_> = values
        .enumerate()
        .filter_map(|(i, x)| x.map(|v| (i, v)))
        .collect();
    assert_eq!(valid.len(), expected["count"].as_u64().unwrap() as usize);
    assert_eq!(
        valid.first().map(|p| p.0 as u64),
        expected["first"].as_u64()
    );
    let close = |actual: f64, reference: f64| {
        assert!(
            (actual - reference).abs() <= 1e-7 + reference.abs() * 1e-9,
            "{actual} vs {reference}"
        );
    };
    if let Some(last) = valid.last() {
        close(last.1, expected["last"].as_f64().unwrap());
    }
    // Position weighting catches shifts that could preserve an ordinary sum.
    close(
        valid.iter().map(|(i, x)| (*i + 1) as f64 * x).sum(),
        expected["total"].as_f64().unwrap(),
    );
}

#[test]
fn all_bundled_scripts_match_alpha2() {
    let fixtures: Value = serde_json::from_str(include_str!("fixtures/alpha2.json")).unwrap();
    let bars = sample("BTCUSDT", 2000);
    assert_eq!(fixtures.as_object().unwrap().len(), pine::SCRIPTS.len());
    for (name, source) in pine::SCRIPTS {
        eprintln!("Checking {name}");
        let r = pine::run(source, &bars, "BTCUSDT", 1, true).unwrap();
        assert!(r.warnings.is_empty());
        let expected = &fixtures[name];
        assert_eq!(expected["overlay"], r.overlay);
        assert_eq!(expected["levels"], serde_json::json!(r.levels));
        assert_eq!(expected["alerts"], serde_json::json!(r.alerts));
        assert_eq!(expected["segments"], r.segments.len());
        assert_eq!(
            expected["boxes"],
            r.segments.iter().filter(|v| v.is_box).count()
        );
        assert_eq!(expected["labels"], r.labels.len());
        let plots = expected["plots"].as_array().unwrap();
        assert_eq!(r.plots.len(), plots.len());
        for (plot, fixture) in r.plots.iter().zip(plots) {
            assert_eq!(plot.values.len(), bars.len());
            assert_eq!(fixture["color"], plot.color);
            assert_eq!(fixture["offset"], plot.offset);
            compare(plot.values.iter().copied(), fixture);
        }
        let trades = r
            .trades
            .iter()
            .map(|t| (t.entry_bar, t.exit_bar, t.side))
            .collect::<Vec<_>>();
        assert_eq!(expected["trades"], serde_json::json!(trades));
        compare(r.curve.iter().copied().map(Some), &expected["equity"]);
    }
}
fn custom(src: &str) -> Output {
    pine::run(src, &sample("XYZ", 10), "XYZ", 1, false).unwrap()
}
#[test]
fn edited_functions_keep_independent_history() {
    let r = custom(
        "//@version=5\nindicator('Ad hoc')\nf(x) =>\n    y = ta.sma(x, 2)\n    y - y[1]\nplot(f(bar_index))\nplot(f(3 * bar_index))",
    );
    assert_eq!(r.plots[0].values[2], Some(1.));
    assert_eq!(r.plots[1].values[2], Some(3.));
    assert_eq!(r.plots[0].values[1], None);
}
#[test]
fn loops_arrays_and_realtime_flags() {
    let r = custom(
        "//@version=6\nindicator('Test')\nvar array<int> xs = array.new<int>()\nxs.push(bar_index)\ns = 0\nfor j = 0 to xs.size() - 1\n    s += xs.get(j)\nplot(s)\nalertcondition(barstate.islast and not barstate.isconfirmed)",
    );
    assert_eq!(r.plots[0].values[9], Some(45.));
    assert_eq!(r.alerts, [9]);
}
#[test]
fn orders_activate_next_open() {
    let r = custom(
        "strategy('Test', initial_capital=2000)\nif bar_index == 2\n    strategy.entry('L',strategy.long,qty=2)\nif bar_index == 5\n    strategy.close('L')",
    );
    let trade = &r.trades[0];
    let bars = sample("XYZ", 10);
    assert_eq!((trade.entry_bar, trade.exit_bar), (3, 6));
    assert_eq!((trade.entry, trade.exit), (bars[3].o, bars[6].o));
    assert_eq!(trade.pnl, 2. * (bars[6].o - bars[3].o));
}
#[test]
fn malformed_or_unsupported_code_is_rejected() {
    for expr in [
        "plot(close",
        "plot(missing)",
        "plot(request.security('other', 'D', close))",
        "if true",
        "for i = 0 to 999999\n    plot(i)",
        "plot(ta.sma(close,0))",
        "plot(high[-1])",
        "f(x) => f(x)\nf(1)",
    ] {
        let err = pine::run(
            &format!("indicator('x')\n{expr}"),
            &sample("XYZ", 3),
            "XYZ",
            1,
            true,
        )
        .unwrap_err();
        assert!(!err.contains("evaluation failed"), "{expr}: {err}");
    }
}
