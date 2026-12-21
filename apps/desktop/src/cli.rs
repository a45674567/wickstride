//! Headless commands share the desktop's data readers and Pine engine.
use super::*;
use std::{
    ffi::OsString,
    io::{self, Read, Write},
    path::PathBuf,
};

const HELP: &str = "Usage: wickstride [OPTION]
       wickstride --backtest [--json] [-o FILE] [--] DATA.csv STRATEGY.pine
       wickstride --chart-data SOURCE SYMBOL MINUTES
       wickstride --compare [--json] [-o FILE] [--] BASE.csv PEER.csv [PEER.csv ...]

Launch the desktop with no arguments.

  -h, --help             display this help and exit
  -V, --version          display version and license information
      --verify           check all bundled scripts and Pine v5 offline
      --backtest         run a trusted Pine strategy on OHLCV data
      --compare          compare 2 to 4 CSVs on matching timestamps
      --json             include full series or backtest results as JSON
  -o, --output=FILE      write results to a new file (default stdout)
      --chart-data       emit a chart snapshot and indicators as JSON
      --quotes           request recent BTCUSDT bars
      --snapshot-check   check public trades, depth and candles
      --stream-check     check Binance WebSocket connectivity

Use - for standard input in place of one input file or for standard output.
Report problems at https://github.com/a45674567/wickstride/issues";

#[derive(Default, Debug)]
struct Args {
    command: String,
    json: bool,
    output: Option<PathBuf>,
    files: Vec<PathBuf>,
}
fn parse(args: Vec<OsString>) -> Result<Args, String> {
    let mut opts = Args::default();
    let mut iter = args.into_iter();
    let mut flags = true;
    while let Some(arg) = iter.next() {
        let s = arg.to_string_lossy();
        if !flags || !s.starts_with('-') || s == "-" {
            opts.files.push(arg.into());
        } else if s == "--" {
            flags = false;
        } else if matches!(s.as_ref(), "-o" | "--output")
            || s.starts_with("--output=")
            || s.starts_with("-o")
        {
            let name = if let Some(value) = s
                .strip_prefix("--output=")
                .or_else(|| s.strip_prefix("-o").filter(|v| !v.is_empty()))
            {
                OsString::from(value)
            } else {
                iter.next().ok_or("missing file name after --output")?
            };
            if name.is_empty() || opts.output.replace(name.into()).is_some() {
                return Err("provide one nonempty output path".into());
            }
        } else if s == "--json" {
            opts.json = true;
        } else if matches!(
            s.as_ref(),
            "-h" | "--help"
                | "-V"
                | "--version"
                | "--verify"
                | "--backtest"
                | "--compare"
                | "--chart-data"
                | "--quotes"
                | "--snapshot-check"
                | "--stream-check"
        ) {
            if !opts.command.is_empty() {
                return Err("choose one command".into());
            }
            opts.command = s.into_owned();
        } else {
            return Err(format!("unrecognized option '{s}'"));
        }
    }
    if opts.command == "--backtest" {
        if opts.files.len() != 2 || opts.files.iter().all(|f| f.as_os_str() == "-") {
            return Err(
                "supply DATA.csv and STRATEGY.pine with at most one input from stdin".into(),
            );
        }
    } else if opts.command == "--compare" {
        if !(2..=4).contains(&opts.files.len())
            || opts.files.iter().filter(|f| f.as_os_str() == "-").count() > 1
        {
            return Err("supply 2 to 4 CSVs with at most one input from stdin".into());
        }
    } else if opts.command == "--chart-data" {
        if opts.files.len() != 3 || opts.output.is_some() || opts.json {
            return Err("supply SOURCE SYMBOL MINUTES for --chart-data".into());
        }
    } else if opts.command.is_empty()
        || opts.json
        || opts.output.is_some()
        || !opts.files.is_empty()
    {
        return Err("file operands, --json and --output require --backtest or --compare".into());
    }
    Ok(opts)
}
fn input(path: &std::path::Path) -> Result<Box<dyn Read>, String> {
    if path.as_os_str() == "-" {
        Ok(Box::new(io::stdin()))
    } else {
        std::fs::File::open(path)
            .map(|f| Box::new(f) as Box<dyn Read>)
            .map_err(|e| format!("{}: {e}", path.display()))
    }
}
fn backtest(args: Args) -> Result<(), String> {
    let bars = engine::read_csv(input(&args.files[0])?)?;
    let mut script = String::new();
    input(&args.files[1])?
        .take(128001)
        .read_to_string(&mut script)
        .map_err(|e| e.to_string())?;
    let minutes = infer(&bars);
    let out = pine::run(&script, &bars, "CSV", minutes, true)?;
    if out.curve.is_empty() {
        return Err("supply a strategy script".into());
    }
    let metrics = analysis::metrics(&out.curve, 525600. / minutes as f64);
    let report = if args.json {
        serde_json::json!({"interval_minutes":minutes,"bars":bars.len(),"metrics":metrics,
        "trades":out.trades,"equity":out.curve,"warnings":out.warnings})
        .to_string()
    } else {
        for warning in out.warnings {
            eprintln!("wickstride: {warning}");
        }
        format!("{} trades, {metrics:?}", out.trades.len())
    };
    write_report(args.output, report)
}
fn compare_files(args: Args) -> Result<(), String> {
    let data = args
        .files
        .iter()
        .map(|file| engine::read_csv(input(file)?))
        .collect::<Result<Vec<_>, String>>()?;
    let minutes = infer(&data[0]);
    if data.iter().skip(1).any(|b| infer(b) != minutes) {
        return Err("use CSVs with the same source bar duration".into());
    }
    let inputs = data.iter().map(Vec::as_slice).collect::<Vec<_>>();
    let output = engine::compare::compare(&inputs, None, usize::MAX)?;
    let report = if args.json {
        let names = args
            .files
            .iter()
            .map(|p| p.to_string_lossy())
            .collect::<Vec<_>>();
        serde_json::json!({"files":names,"timestamps":output.timestamps,"series":output.series})
            .to_string()
    } else {
        let mut lines = vec![format!("{} shared bars", output.timestamps.len())];
        for (name, series) in args.files.iter().zip(output.series) {
            let corr = series
                .correlation
                .map_or_else(|| "—".to_owned(), |r| format!("{r:.3}"));
            lines.push(format!(
                "{}   Return {:+.2}%   Max drawdown {:.2}%   Correlation {corr}",
                name.display(),
                series.returns_pct.last().unwrap(),
                series.max_drawdown_pct
            ));
        }
        lines.join("\n")
    };
    write_report(args.output, report)
}
fn write_report(output: Option<PathBuf>, report: String) -> Result<(), String> {
    let mut dest: Box<dyn Write> = match output {
        Some(p) if p.as_os_str() != "-" => {
            Box::new(std::fs::File::create_new(&p).map_err(|e| format!("{}: {e}", p.display()))?)
        }
        _ => Box::new(io::stdout()),
    };
    writeln!(dest, "{report}")
        .and_then(|_| dest.flush())
        .map_err(|e| e.to_string())
}
pub async fn run(args: Vec<OsString>) -> Result<(), String> {
    let opts =
        parse(args).map_err(|e| format!("{e}\nTry 'wickstride --help' for more information."))?;
    match opts.command.as_str() {
        "-h" | "--help" => println!("{HELP}"),
        "-V" | "--version" => println!(
            "Wickstride {}\nCopyright (c) 2026 Wickstride contributors\nMIT License. This software comes with no warranty.",
            env!("CARGO_PKG_VERSION")
        ),
        "--backtest" => return backtest(opts),
        "--compare" => return compare_files(opts),
        "--chart-data" => return chart_data(&opts.files).await,
        "--verify" => return pine::verify(),
        "--snapshot-check" => {
            let (tx, rx) = std::sync::mpsc::sync_channel(512);
            feed::snapshot(&feed::client(), &tx, "BTCUSDT").await?;
            let (mut depth, mut trades, mut candles) = (0, 0, 0);
            for msg in rx.try_iter() {
                match msg {
                    Tick::Book(b) => depth = b.bids.len() + b.asks.len(),
                    Tick::Trade(_) => trades += 1,
                    Tick::Candle(_) => candles += 1,
                    _ => {}
                }
            }
            println!("{trades} trades, {depth} depth levels, {candles} candles");
            if depth == 0 || trades == 0 || candles == 0 {
                return Err("Incomplete market snapshot".into());
            }
            return Ok(());
        }
        "--stream-check" => {
            let f = feed::stream_check();
            let start = Instant::now();
            let (mut candle, mut book, mut trade) = (false, false, false);
            while start.elapsed().as_secs() < 25 {
                match f.rx.recv_timeout(Duration::from_secs(2)) {
                    Ok(Tick::Candle(_)) => candle = true,
                    Ok(Tick::Book(_)) => book = true,
                    Ok(Tick::Trade(_)) => trade = true,
                    Ok(Tick::Status(s)) if s == "Streaming" => println!("{s}"),
                    Ok(Tick::Status(s)) => return Err(s),
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                        return Err("Socket disconnected".into());
                    }
                    _ => {}
                }
                if candle && book && trade {
                    println!("Received candles, depth and trades");
                    return Ok(());
                }
            }
            return Err(format!(
                "Missing stream events. Candles {candle}, book {book}, trades {trade}"
            ));
        }
        "--quotes" => {
            let bars = feed::history(&feed::client(), Venue::Binance, "BTCUSDT").await?;
            println!(
                "{} candles. Last UTC {} at {}",
                bars.len(),
                when(bars.last().unwrap().t, "%F %T"),
                bars.last().unwrap().c
            );
            return Ok(());
        }
        _ => unreachable!(),
    }
    Ok(())
}

// One request per refresh. Native UIs read stdout via a pipe, without a server
// or shell. Replay uses only these causal, per-bar studies.
async fn chart_data(args: &[PathBuf]) -> Result<(), String> {
    let venue = match args[0].to_str() {
        Some("Demo") => Venue::Demo,
        Some("Binance") => Venue::Binance,
        Some("Kraken") => Venue::Kraken,
        Some("Bybit") => Venue::Bybit,
        Some("Futures") => Venue::Futures,
        Some("Frankfurter") => Venue::Frankfurter,
        Some("Alpaca") => Venue::Alpaca,
        Some("TwelveData") => Venue::TwelveData,
        _ => return Err("Unknown chart provider".into()),
    };
    let symbol = args[1]
        .to_str()
        .ok_or("Expected a ticker")?
        .to_ascii_uppercase();
    let minutes = args[2]
        .to_str()
        .and_then(|s| s.parse::<i64>().ok())
        .filter(|m| (venue.minutes()..=43200).contains(m))
        .ok_or("Interval outside source range")?;
    let data = feed::history(&feed::client(), venue, &symbol).await?;
    let candles = aggregate(&data, minutes);
    let closes = candles.iter().map(|b| b.c).collect::<Vec<_>>();
    let ema = analysis::ema(&closes, 20);
    let sma = analysis::sma(&closes, 50);
    let rsi = analysis::rsi(&closes, 14);
    let rows = candles
        .iter()
        .enumerate()
        .map(|(i, b)| {
            serde_json::json!({
                "time":b.t,"open":b.o,"high":b.h,"low":b.l,"close":b.c,"volume":b.v,
                "ema":ema[i],"sma":sma[i],"rsi":rsi[i]
            })
        })
        .collect::<Vec<_>>();
    write_report(None,serde_json::json!({"version":1,"symbol":symbol,"minutes":minutes,"source":venue,"bars":rows}).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn options(s: &str) -> Result<Args, String> {
        parse(s.split_whitespace().map(OsString::from).collect())
    }
    #[test]
    fn help_and_version() {
        for flag in ["--help", "--version", "-h", "-V"] {
            assert!(options(flag).is_ok());
        }
    }
    #[test]
    fn pipes_and_paths() {
        assert!(options("--compare --json -o - -- - -second.csv third.csv fourth.csv").is_ok());
        for arg in [
            "--output=result",
            "-o result",
            "--output result",
            "-oresult",
        ] {
            let opts = options(&format!("{arg} --backtest --json -- - -script.pine")).unwrap();
            assert_eq!(opts.output, Some("result".into()));
            assert_eq!(opts.files[1].as_os_str(), "-script.pine");
            assert!(opts.json);
        }
    }
    #[test]
    fn invalid_invocations() {
        for args in [
            "--verify unexpected",
            "--backtest - -",
            "--compare x",
            "--compare x y z a b",
            "--compare x - -",
            "--compare --backtest x y",
            "--backtest x y -o",
            "-o x --output=y --backtest a b",
            "--json",
            "--unknown",
            "--quotes --verify",
        ] {
            assert!(options(args).is_err(), "{args}");
        }
    }
}
