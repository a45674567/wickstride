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

#[test]
fn stream_frames_are_complete_causal_and_explicitly_simulated() {
    let run = |source: &str, symbol: &str, interval: &str| {
        Command::new(env!("CARGO_BIN_EXE_wickstride"))
            .args(["--chart-stream", "--", source, symbol, interval])
            .output()
            .unwrap()
    };
    let demo = run("Demo", "ethusdt", "5");
    assert!(demo.status.success());
    let frames = std::str::from_utf8(&demo.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(frames.len(), 7);
    let data = engine::sample("ETHUSDT", 3000);
    for (i, frame) in frames.iter().enumerate() {
        assert_eq!(frame["symbol"], "ETHUSDT");
        assert_eq!(frame["source"], "Demo");
        assert_eq!(frame["status"], "Simulated prices");
        assert_eq!(frame["version"], 1);
        assert_eq!(frame["minutes"], 5);
        let candles = engine::aggregate(&data[..2994 + i], 5);
        let rows = frame["bars"].as_array().unwrap();
        assert_eq!(rows.len(), candles.len());
        let last = rows.last().unwrap();
        let closes = candles.iter().map(|b| b.c).collect::<Vec<_>>();
        assert_eq!(last["close"], closes[rows.len() - 1]);
        assert_eq!(last["time"], candles.last().unwrap().t);
        assert_eq!(
            last["ema"],
            engine::analysis::ema(&closes, 20)[rows.len() - 1]
        );
    }
    for args in [
        ("Binance", "BTC/USDT", "1"),
        ("Demo", "BTC", "0"),
        ("Kraken", "BTC", "5"),
    ] {
        let out = run(args.0, args.1, args.2);
        assert!(!out.status.success() && out.stdout.is_empty());
    }
}
