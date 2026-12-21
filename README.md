# Wickstride

Native Rust desktop charts, order flow and local strategy research. Runs offline with simulated data. No Wickstride account or browser runtime.

**Development preview.** Paper trading only. Quotes may be delayed or unavailable. Simulated fills are simplified and do not predict actual execution.

![Wickstride in offline mode](docs/workspace.png)

## Start

Download the archive for your platform from [Releases](https://github.com/a45674567/wickstride/releases). Extract the entire archive before launching. The desktop executable includes the native Rust script engine. Extract Alpha 8 into a fresh folder when upgrading. Windows binaries are unsigned. The macOS app has an ad hoc signature and is not notarized. Windows SmartScreen or macOS Gatekeeper may require review.

### Native market views

- **macOS 14 or later on Apple Silicon** — Open Wickstride.app for SwiftUI. Use the sidebar for sources, ticker search and favorites. Use Cmd R to refresh. Right-click a watchlist row to remove it.
- **Windows x64** — Open Wickstride.Native.exe for the Fluent interface. It includes .NET 10 and uses WPF's system Fluent theme. Use Ctrl K for symbols and Ctrl R to refresh. Keep wickstride.exe alongside it.
- **Linux x64** — Launch wickstride for the full Rust workspace.

The native views start offline in Demo. Select a provider to request a snapshot, choose a time interval, toggle Candles or Line, and choose EMA 20 or SMA 50. Hover to inspect prices, volume and RSI 14. Use the slider to rewind, Play to advance, and Latest to return to the end of the snapshot. Replay steps through aggregated candles. Refreshing or changing the interval ends replay. Provider charges and limits may apply. Native watchlists are saved separately from the full workspace.

For keyless live prices, select **Binance** and turn on **Live prices** in the sidebar. **Streaming** appears after the first accepted WebSocket candle. The current bar and its indicators can change until it closes. If the connection drops, the view displays the connection status and retries with fresh history. The feed keeps up to 3,000 one-minute bars and uses up to 1,000 from each history request. Exchange availability varies by region.

Changing Binance symbols or intervals and refreshing restart an active stream. Switching providers, turning off Live prices or rewinding stops it. **Latest** moves to the end of the frozen series. Enable **Live prices** again to return to the market. Other native sources use manual snapshots.

Choose **Full Workspace** to open the existing Rust desktop with its saved provider, layout and ticker. This opens a separate window and keeps the native chart independent. Use the full workspace for all 41 layouts, Pine drawing objects, order flow, named comparison sets, source-bar replay and paper trading. On Windows you can also start wickstride.exe directly.

#### Linked charts and comparisons

1. In Demo, keep BTCUSDT as the primary chart. Open **Layout**, choose **Grid** and enter `ETHUSDT, SOLUSDT, BNBUSDT`. **Columns** and **Rows** show just the first peer. **Single** keeps one chart.
2. Select **Compare returns** to draw up to three dashed lines over the primary price chart, even in Single. The legend reports each percentage change across the shared visible timestamps. Each line starts at the primary close at the first shared bar. Gaps remain blank. The comparison needs at least two common timestamps.
3. Select **Apply**, then hover any pane. The crosshair, interval, range, slider and replay use the same UTC clock. Use the double chevrons on Mac or Page Up and Page Down on Windows to move half a page. Choosing a peer as the primary swaps the two symbols.
4. Peer charts use snapshots and omit the last network bar, which may be incomplete. Refresh, changing the primary or interval, and applying a layout request fresh snapshots. Each peer can count against provider limits. Switching providers resets the layout to Single. The last entered ticker list is saved locally.

#### Pine editor

Open **Pine editor** with Cmd Shift E on Mac or Ctrl Shift E on Windows. Edit the local draft or load one of 30 bundled examples. Choose **Run** with Cmd Enter or Ctrl Enter. The script runs on the primary chart through the replay cursor. Changing the range keeps prior bars available for indicator warm-up. Choose **Remove study** to stop recalculation and retain your draft.

Try `hma` for a price overlay, `atr` for a separate scale and `strat_ma_cross` for simulated trades and equity. The native views draw numeric plots and report drawing and alert counts. The full workspace displays drawing objects and detailed strategy results. Only run trusted scripts. See [Pine support](docs/PINE.md).

### Full workspace

1. The initial chart uses deterministic **Demo** prices. Select the data source at the top to load Binance spot BTCUSDT, or choose another source. Binance spot uses public REST history and a WebSocket feed. **Streaming** appears only after stream activity. The WebSocket handshake uses the HTTPS client’s proxy and trust settings. If the stream fails, the app polls HTTPS trades and depth every five seconds and retries the socket after six successful snapshots. Polling may miss trades and price crossings.
2. Scroll to zoom under the pointer. Drag to pan. Double-click or press Home to reset. Choose Layout for 41 multi-chart presets. Click a chart to change its interval. Select a secondary chart and choose its symbol from the watchlist. Drag with a drawing tool to place an annotation. Ctrl or Cmd Z undoes a drawing. Add Shift to redo.
3. Press Ctrl or Cmd K to find a symbol or command. Use a venue-specific ticker. Switching from a CSV via search opens Demo. Right-click a watchlist item to remove it.
4. Press R for replay. Step with left and right arrows or use Space to play and pause. The slider counts source bars. Each interval is reconstructed from the visible prefix. Returning to the feed reconnects.
5. Choose Pine editor and Run on chart. Select Strategy tester for equity, trades and drawdown. Use any of the three strat_ scripts to test. Script code is local. The built-in Rust runtime interprets a subset of Pine v5 and v6 syntax. Use trusted scripts only. See [supported features and limits](docs/PINE.md).
6. Select Paper trading or press Ctrl or Cmd P to simulate long-only orders with adjustable slippage and fees. Journal records notes and tags per fill. Replay and paper balances are separate per data source and symbol. Snapshot opens a separate window with up to 2,000 recorded chart bars, annotations, available Pine output and the most recent depth snapshot. Account values use quote units, with no leverage, lot sizing or contract multipliers.
7. Open Workspace → Settings to change zoom, contrast and appearance or export a workspace. Local SQLite data includes notes, scripts and trade history. Exported JSON includes notes and script text. Inspect it before sharing.

## Independent charts

Choose **Layout** and select a grid. Click a secondary chart, then select a watchlist row or use **Change symbol**. Press Ctrl or Cmd K to search. Each of the eight chart slots can show its own symbol and interval. Secondary slots initially track chart 1. **Follow primary** restores that behavior. The workspace remembers your assignments, intervals and link setting. Changing providers clears secondary assignments.

![BTC, SOL and ETH on linked five-, fifteen- and thirty-minute charts](docs/panes.png)

- **Link time** synchronizes pan, zoom and reset by UTC range on time-based charts. Drag any chart or scroll over it to lead the group. Each pane shows available candles that overlap the range. Endpoints can differ by a partial interval. Renko uses independent navigation. Crosshairs still follow time.
- Chart 1 controls paper orders, price alerts, order flow, the replay clock and the comparison base. Pane selection controls Pine, the strategy tester, Research and chart CSV export. Drawings belong to the provider and ticker. Replaying clips each market at the primary source timestamp before aggregation. Load network symbols before entering replay.
- Panes share one provider. Demo operates offline. Binance spot uses a candle stream for each distinct secondary ticker. Other online sources refresh snapshots on the provider schedule. Additional markets can count against API limits and incur provider fees. Local CSV and Databento history use one base file across the layout. Use Compare to overlay additional CSVs.

## Compare markets

Select **Compare** beside Chart. In Demo, ETHUSDT appears alongside BTCUSDT automatically. Use **From watchlist** or enter a ticker and choose **Add symbol**. You can also right-click a watchlist row and select **Compare with chart**. For local data, import the base CSV through Data, then add another CSV by path in Compare.

![BTC, ETH and SOL returns on the same simulated bars](docs/compare.png)

- Choose up to three peers. Chart 1 stays the base. Compare uses its interval and a window of 50 to 2,000 shared bars. Hover to inspect, click to pin, step through points with Up and Down, and select **Latest** to clear the pin.
- **Return** starts at zero on the first displayed close. **Drawdown** measures the drop from each series' own highest close since then. **vs. base** subtracts the base return in percentage points. Max drawdown and Pearson correlation of consecutive simple returns use the entire displayed window. A dash indicates an undefined or inapplicable correlation.
- Only identical UTC source timestamps participate. The last match in each chart interval is used, including a partial replay interval. Rewinding removes later observations before aggregation. Shared observations are evenly spaced, so missing periods are compressed. Values require positive closes. Use CSV files with matching bar durations and timestamp conventions. The app checks the shortest observed spacing in whole minutes, which can be affected by gaps.
- Comparisons use the same provider as the chart. Network peers are snapshots. Adding one makes a history request, and **Refresh peers** makes one per peer. The newest source bar from each network feed is excluded because it may be unfinished. Check the displayed UTC range for freshness. Provider fees and limits apply. Use **Saved sets** to keep a selection across sessions.

### Saved comparison sets

In **Compare → Saved sets**, name the current comparison and choose **Save set**. Open, update or delete it from the same menu. **Open set** restores the provider, base symbol, peer list, interval, display mode and window size. It reloads peer data, which can issue provider requests. Exit replay before opening a set with a different base. Sets live in the local SQLite database and are excluded from workspace exports. File sets use the cached base dataset and the saved paths of peer CSVs. Keep those files in place.

## Replay orders

Press **R** to start replay, open **Paper trading**, and use **Paper Buy** to open a position. Select **Paired Exits**, choose **All** or enter a quantity, and adjust the stop and target. Place the exits and press Space to play. The chart pauses at the first fill. **B** and **S** show buys and sells on time-based charts. The journal records the fill price and a snapshot ending at the fill bar.

![Paired exit levels in replay](docs/replay.png)

- Market orders fill at the visible source close with slippage. Limit, stop and paired exits work in replay only. They start on the next source bar, even when the chart shows aggregated candles. Each account can have one working order. Cancel it to submit a different one.
- A limit fills at its level or better. A stop becomes a market order and can fill beyond the trigger after a gap. An opening gap takes priority. If both exits are touched later in a single bar, the stop wins. The other leg is cancelled. Fills assume sufficient liquidity.
- The exposure cap limits position value as a percentage of post-fill equity on buys. Each working order keeps its original costs and cap. A gap can cause rejection at execution. Sells cannot exceed the position. Reconciliation rebuilds cash, units, average cost and realized profit from fills.
- Replay resumes at the most recent account event or working order checkpoint if present. Rewinding hides later balances and orders. A working order stays paused when replay is closed. Use distinct filenames for unrelated CSV datasets because the filename stem identifies their account.

On Linux the header and panel navigation adapt to window width. Ctrl or Cmd comma opens Settings for light, dark, high contrast and zoom options. Wickstride uses egui across platforms. The [project design skill](.claude/skills/wickstride-design/SKILL.md) records the GNOME, macOS and CLI conventions.

## Research tools

- Screener scans up to 25 watchlist symbols and filters by RSI, gains or price above EMA 26. A scan uses one request per symbol. Use Demo to try it offline.
- Research compares nine long-only EMA crossover models with a fixed 75/25 split and four expanding walk-forward windows. Trades use next-bar opens, configurable costs and flat starts. Re-run after changing inputs.
- Pine editor → Local script loads a trusted file and optionally reloads it when changed. Save a copy writes to a new file. Bundled scripts use the original OpenBar input labels.

![The strategy tester running on synthetic data](docs/backtest.png)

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
| CME via Databento | Manual one-day GLBX.MDP3 historical request with DATABENTO_API_KEY. Provider charges may apply. |
| CSV | Local historical data including exported futures and equities |

Provider access depends on region, entitlements and rate limits. Supply optional API keys through the process environment. Use data-only credentials. Select a provider to connect. Its selection persists on restart. Prices and charts use UTC. No market data subscription is bundled. For CME use Workspace → Data → CME futures and specify a raw contract code and a completed UTC date. Requests are never made automatically.

Import CSV through Workspace → Data. Use ascending, unique Unix millisecond timestamps. Files have a header and comma-separated decimal values. A new export path must not already exist.

```csv
timestamp,open,high,low,close,volume
1735689600000,100,102,99,101,1500
1735689660000,101,103,100,102,1700
```

## Command line

Run `wickstride --stream-check` to confirm the Binance WebSocket itself delivers candles, trades and depth. This check never uses the polling fallback. Run `wickstride --help` for the command list or `wickstride --version` for the build version. On macOS the Rust CLI is `Wickstride.app/Contents/MacOS/wickstride`. Run `wickstride --chart-data Demo BTCUSDT 5` to print the same versioned JSON snapshot read by the native views.

Run `wickstride --chart-stream Binance BTCUSDT 5` for newline-delimited JSON. Each line carries the version, source, symbol, interval in minutes, status and complete chart series. An empty bars array means history is still unavailable. Replace the displayed series on each nonempty update. Timestamps are UTC milliseconds at bar open. Stop with Ctrl C. Substitute Demo for Binance to run a finite, simulated stream offline.

Run `wickstride --pine-library` to get a JSON map of script names to source. Pipe a JSON request to `wickstride --chart-study` for the same plots and comparison series as the native views. See the [request format](docs/PINE.md#native-chart-interface).

From the repository after a debug build, try

```sh
target/debug/wickstride --backtest data.csv indicators/strat_ma_cross.pine
target/debug/wickstride --backtest --json -o result.json - indicators/strat_ma_cross.pine < data.csv
target/debug/wickstride --compare base.csv peer.csv
target/debug/wickstride --compare --json -o comparison.json base.csv peer.csv third.csv
```

Comparison accepts two to four CSVs and uses all exact source matches without chart resampling or a window limit. Comparison JSON includes input filenames in order, shared UTC millisecond timestamps and each series' closes, percentage returns, drawdowns, maximum drawdown and correlation to the first series. Review local paths before sharing.

Backtest JSON includes bar count, interval, metrics, trade records, equity and warnings. Use `-` to read either input from stdin. Output defaults to stdout. The equivalent long option `--output=FILE` creates a new file and refuses to replace an existing file. Use `--` before operands with leading dashes.

## Build

Install stable Rust with rustfmt and a C toolchain. Packaging additionally uses Python 3.11+. macOS packaging requires Apple Silicon and an Xcode toolchain with the macOS 14 SDK or newer. Windows packaging requires the .NET 10 SDK. Linux requires a working X11 or Wayland desktop with Vulkan or OpenGL support. At repository root run

```sh
cargo build --locked
target/debug/wickstride
```

Run `python3 tools/package.py` to build an optimized release in `dist/desktop`. Pass `--debug` for a development build. Packaging runs the Rust tests and verifies all 30 scripts on deterministic candles. The scripts and standard formulas are bundled at compile time. No Go installation or separate Pine executable is needed.

```sh
cargo test --workspace --locked
target/debug/wickstride --verify
target/debug/wickstride --quotes
target/debug/wickstride --snapshot-check
target/debug/wickstride --backtest data.csv indicators/strat_ma_cross.pine
```

See [third-party notices](THIRD_PARTY.md) and [development status](docs/STATUS.md).
