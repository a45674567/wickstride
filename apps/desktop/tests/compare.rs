use std::{
    io::Write,
    process::{Command, Stdio},
};

#[test]
fn compare_csv_from_stdin_and_file() {
    let path = std::env::temp_dir().join(format!("wickstride test {}.csv", std::process::id()));
    let mut file = std::fs::File::create_new(&path).unwrap();
    let csv =
        "timestamp,open,high,low,close,volume\n0,4,4,4,4,1\n60000,6,6,6,6,1\n120000,3,3,3,3,1\n";
    file.write_all(csv.as_bytes()).unwrap();
    drop(file);
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_wickstride"));
    cmd.args(["--compare", "--json", "-o", "-", "--", "-"])
        .arg(&path);
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(csv.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    std::fs::remove_file(path).unwrap();
    assert!(out.status.success());
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(json["timestamps"], serde_json::json!([0, 60000, 120000]));
    assert_eq!(
        json["series"][0]["returns_pct"],
        serde_json::json!([0.0, 50.0, -25.0])
    );
    assert_eq!(json["series"][1]["max_drawdown_pct"], -50.0);
    assert!(json["series"][1]["correlation"].as_f64().unwrap() > 0.999);
}
