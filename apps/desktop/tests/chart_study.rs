use serde_json::{Value, json};
use std::{
    io::Write,
    process::{Command, Stdio},
};
fn study(request: Value) -> Result<Value, String> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_wickstride"))
        .arg("--chart-study")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(request.to_string().as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    if !out.status.success() {
        assert!(out.stdout.is_empty());
        return Err(String::from_utf8(out.stderr).unwrap());
    }
    Ok(serde_json::from_slice(&out.stdout).unwrap())
}

#[test]
fn editor_can_load_and_run_entire_library() {
    let out = Command::new(env!("CARGO_BIN_EXE_wickstride"))
        .arg("--pine-library")
        .output()
        .unwrap();
    assert!(out.status.success());
    let library: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(library.as_object().unwrap().len(), 30);
    let bars = engine::sample("BTCUSDT", 600);
    for (name, source) in engine::pine::SCRIPTS {
        assert_eq!(library[name], source);
        let result = study(
            json!({"symbol":"BTCUSDT","minutes":1,"range":50,"closed":true,
            "bars":bars,"script":library[name]}),
        )
        .unwrap();
        let summary = result["summary"].as_str().unwrap();
        assert!(summary.starts_with("Pine ·"), "{name}: {summary}");
        if name.starts_with("strat_") {
            assert!(summary.contains("simulated trades"));
        }
        for line in result["lines"].as_array().unwrap() {
            assert_eq!(line["values"].as_array().unwrap().len(), 50);
        }
    }
}

#[test]
fn studies_use_replay_prefix_and_preserve_time_gaps() {
    let bars = engine::sample("BTCUSDT", 30);
    let mut peer = engine::sample("ETHUSDT", 60);
    peer.remove(27);
    let mut req = json!({"symbol":"BTCUSDT","minutes":1,"range":5,"closed":true,"bars":bars,"peers":[peer],
    "script":"//@version=5\nindicator(\"test\", overlay=true)\nplot(close, offset=-1)"});
    let frame = study(req.clone()).unwrap();
    let lines = &frame["lines"];
    assert_eq!(lines[0]["kind"], "peer");
    assert_eq!(lines[0]["values"][0], bars[25].c);
    assert!(lines[0]["values"][2].is_null());
    assert_eq!(lines[1]["kind"], "plot");
    assert_eq!(lines[1]["values"][0], bars[26].c);
    assert!(lines[1]["values"][4].is_null());
    req["script"] = json!("//@version=6\nindicator(\"bad\")\nplot(unknown123(close))");
    let error = study(req.clone()).unwrap();
    assert!(error["summary"].as_str().unwrap().contains("Pine error"));
    assert_eq!(error["lines"][0]["kind"], "peer");
    req["bars"][1] = req["bars"][0].clone();
    assert!(study(req).is_err());
}
