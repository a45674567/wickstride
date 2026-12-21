# Wickstride

Native Rust desktop charts, order flow and local strategy research. Runs offline with simulated data. No Wickstride account or browser runtime.

**Development preview.** Paper trading only. Quotes may be delayed or unavailable. Simulated fills are simplified and do not predict actual execution.

## Start

Download the archive for your platform from [Releases](https://github.com/a45674567/wickstride/releases). Extract the entire archive before launching. Keep the wick-pine executable next to wickstride. Binaries are unsigned. Windows SmartScreen or macOS Gatekeeper may require review.

1. The initial chart uses deterministic **Demo** prices. Select the data source at the top to load Binance spot BTCUSDT, or choose another source. Binance spot uses public REST history and a WebSocket feed. **Streaming** appears only after stream activity.
2. Scroll to zoom under the pointer. Drag to pan. Double-click or press Home to reset. Choose Layout for 41 multi-chart presets. Click a chart to change its interval. Layouts share a symbol and crosshair. Drag with a drawing tool to place an annotation. Ctrl or Cmd Z undoes a drawing. Add Shift to redo.
3. Press Ctrl or Cmd K to find a symbol or command. Use a venue-specific ticker. Switching from a CSV via search opens Demo. Right-click a watchlist item to remove it.
4. Press R for replay. Step with left and right arrows or use Space to play and pause. The slider counts source bars. Each interval is reconstructed from the visible prefix. Returning to the feed reconnects.
5. Choose Pine editor and Run on chart. Select Strategy tester for equity, trades and drawdown. Use any of the three strat_ scripts to test. Script code is local. The Go compatibility worker runs separately with a timeout. Use trusted scripts only. The worker is not a security sandbox.
6. Select Paper trading to simulate a long-only market fill at the visible close with adjustable slippage and fees. Journal records notes and tags per fill. Replay and paper balances are separate per data source and symbol. Account values use quote units, with no leverage, lot sizing or contract multipliers.
7. Open Workspace → Settings to change zoom, contrast and appearance or export a workspace. Local SQLite data includes notes, scripts and trade history. Exported JSON includes notes and script text. Inspect it before sharing.

## Data

| Source | Coverage |
| --- | --- |
| Demo | Synthetic one-minute bars, independent of live prices |
| Binance spot | One-minute bars, recent trades, 20 levels per side and watchlist mini-tickers |
| Futures | Binance USD-M futures snapshots |
| Kraken, Bybit | Public spot snapshots |
| Frankfurter | Daily reference FX values, shown as a line |
| Alpaca | IEX one-minute US stock data with APCA_API_KEY_ID and APCA_API_SECRET_KEY |
| Twelve Data | One-minute FX and stock data with TWELVE_DATA_API_KEY |
| CSV | Local historical data including exported futures and equities |

Provider access depends on region, entitlements and rate limits. Supply optional API keys through the process environment. Use data-only credentials. Select a provider to connect. Its selection persists on restart. Prices and charts use UTC. No paid CME feed is included.

Import CSV through Workspace → Data. Use ascending, unique Unix millisecond timestamps. Files have a header and comma-separated decimal values. A new export path must not already exist.

```csv
timestamp,open,high,low,close,volume
1735689600000,100,102,99,101,1500
1735689660000,101,103,100,102,1700
```

## Build

Install stable Rust with rustfmt, Git, Go 1.27 or newer, Python 3.11+ and a C toolchain. Linux requires a working X11 or Wayland desktop with Vulkan or OpenGL support. At repository root run

```sh
python3 tools/package.py --debug
target/debug/wickstride
```

Omit --debug to create optimized binaries in dist. The packaging script fetches two MIT-licensed packages from the pinned OpenBar commit, builds the isolated worker, runs Rust tests and verifies all 30 scripts against deterministic candles. Plain cargo build builds the Rust application without that helper.

```sh
cargo test --workspace --locked
target/debug/wickstride --verify
target/debug/wickstride --quotes
target/debug/wickstride --backtest data.csv indicators/strat_ma_cross.pine
```

See [third-party notices](THIRD_PARTY.md) and [development status](docs/STATUS.md).
