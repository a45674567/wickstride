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

#[test]
fn event_history_is_zero_based_and_per_call_site() {
    let r = custom(
        "indicator('Events')
hit = bar_index % 3 == 1
plot(ta.barssince(hit))
plot(ta.valuewhen(hit, bar_index, 0))
plot(ta.valuewhen(condition=hit, source=bar_index, occurrence=1))
plot(ta.valuewhen(bar_index == 0, 100, 0))",
    );
    assert_eq!(
        r.plots[0].values[..5],
        [None, Some(0.), Some(1.), Some(2.), Some(0.)]
    );
    assert_eq!(r.plots[1].values[5], Some(4.));
    assert_eq!(r.plots[2].values[3], None);
    assert_eq!(r.plots[2].values[7], Some(4.));
    assert_eq!(r.plots[3].values[9], Some(100.));
}
#[test]
fn rolling_statistics_match_hand_calculations() {
    let r = custom(
        "indicator('Stats')
x=bar_index
plot(ta.median(x,4))
plot(ta.percentile_linear_interpolation(x,4,25))
plot(ta.percentile_nearest_rank(x,4,25))
plot(ta.variance(x,4))
plot(ta.variance(x,4,false))
plot(ta.range(x,4))
plot(ta.rising(x,2) ? 1 : 0)
plot(ta.falling(-x,2) ? 1 : 0)
plot(ta.swma(x))
plot(ta.cci(x,4))
plot(ta.cmo(x,4))
plot(ta.hma(x,4))
plot(ta.bbw(x,4,2))",
    );
    for (i, expected) in [
        7.5,
        6.75,
        6.,
        1.25,
        5. / 3.,
        3.,
        1.,
        1.,
        7.5,
        100.,
        100.,
        9.,
        4. * 1.25_f64.sqrt() / 7.5,
    ]
    .iter()
    .enumerate()
    {
        assert!(
            (r.plots[i].values[9].unwrap() - expected).abs() < 1e-8,
            "plot {i} {:?}",
            r.plots[i]
        );
    }
    assert_eq!(r.plots[1].values[2], None);
}
#[test]
fn timeframe_anchors_inputs_and_math() {
    let r = custom(
        "indicator('Time')
tf=input.timeframe('5')
plot(timeframe.change(tf) ? 1 : 0)
plot(timeframe.in_seconds())
plot(timeframe.in_seconds('2W'))
plot(time_close - time)
plot(math.sin(math.pi/2) + math.log10(100) + math.todegrees(math.atan(1)))
plot(timeframe.isintraday ? 1 : 0)",
    );
    assert_eq!(r.plots[0].values[4..7], [Some(0.), Some(1.), Some(0.)]);
    for (i, expected) in [60., 1209600., 60000., 48., 1.].iter().enumerate() {
        assert!((r.plots[i + 1].values[3].unwrap() - expected).abs() < 1e-8);
    }
    for expr in [
        "timeframe.change('0')",
        "ta.valuewhen(true,close,-1)",
        "ta.percentile_nearest_rank(close,2,110)",
    ] {
        assert!(
            pine::run(
                &format!("indicator('bad')\nplot({expr})"),
                &sample("X", 4),
                "X",
                1,
                true
            )
            .is_err()
        );
    }
}
#[test]
fn expressions_keep_scoped_history_including_warmup() {
    let r = custom(
        "indicator('Indexed expressions')
previous(x) =>
    ta.sma(x, 2)[1]
plot(previous(bar_index))
plot(previous(bar_index*3))
plot((bar_index+7)[2])
plot(ta.ema(close, 3)[0])",
    );
    assert_eq!(r.plots[0].values[..3], [None, None, Some(0.5)]);
    assert_eq!(r.plots[1].values[2], Some(1.5));
    assert_eq!(r.plots[2].values[2], Some(7.));
    assert!(r.plots[3].values[2].is_some());
}
