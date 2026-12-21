//! Headless commands share the desktop's data readers and Pine engine.
use super::*;
use std::{
    ffi::OsString,
    io::{self, Read, Write},
    path::PathBuf,
};

const HELP: &str = "Usage: wickstride [OPTION]
       wickstride --backtest [--json] [-o FILE] [--] DATA.csv STRATEGY.pine

Launch the desktop with no arguments.

  -h, --help             display this help and exit
  -V, --version          display version and license information
      --verify           check all bundled scripts and Pine v5 offline
      --backtest         run a trusted Pine strategy on OHLCV data
      --json             include metrics, trades and equity as JSON
  -o, --output=FILE      write the backtest to a new file (default stdout)
      --quotes           request recent BTCUSDT bars
      --snapshot-check   check public trades, depth and candles
      --stream-check     check Binance WebSocket connectivity

Use - for standard input in place of one backtest file or for standard output.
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
    } else if opts.command.is_empty()
        || opts.json
        || opts.output.is_some()
        || !opts.files.is_empty()
    {
        return Err("file operands, --json and --output require --backtest".into());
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
    let mut dest: Box<dyn Write> = match args.output {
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
