use std::process::Command;

#[test]
fn native_snapshot_has_causal_studies_and_no_sample_fallback() {
    let app = env!("CARGO_BIN_EXE_wickstride");
    let run = |source: &str, symbol: &str, interval: &str| {
        Command::new(app)
            .args(["--chart-data", "--", source, symbol, interval])
            .output()
            .unwrap()
    };
    let demo = run("Demo", "ethusdt", "5");
    assert!(demo.status.success());
    let payload: serde_json::Value = serde_json::from_slice(&demo.stdout).unwrap();
    assert_eq!(payload["version"], 1);
    assert_eq!(payload["symbol"], "ETHUSDT");
    let series = payload["bars"].as_array().unwrap();
    assert_eq!(series.len(), 600);
    assert!(series[18]["ema"].is_null() && series[48]["sma"].is_null());
    let prefix = engine::aggregate(&engine::sample("ETHUSDT", 500), 5);
    let closes = prefix.iter().map(|b| b.c).collect::<Vec<_>>();
    assert_eq!(series[99]["close"], closes[99]);
    assert_eq!(series[99]["rsi"], engine::analysis::rsi(&closes, 14)[99]);
    assert_eq!(series[99]["ema"], engine::analysis::ema(&closes, 20)[99]);
    assert_eq!(series[99]["sma"], engine::analysis::sma(&closes, 50)[99]);
    for (source, symbol, interval) in [
        ("Demo", "A", "0"),
        ("invalid", "A", "1"),
        ("Demo", "A?", "1"),
        ("Frankfurter", "EURUSD", "1"),
    ] {
        let bad = run(source, symbol, interval);
        assert!(!bad.status.success() && bad.stdout.is_empty());
    }
}
