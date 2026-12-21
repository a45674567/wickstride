# Native Pine runtime

Wickstride runs Pine source in Rust inside the desktop executable. The editor, strategy tester and CLI all call the same parser and evaluator. You can edit the bundled scripts or supply a local file. The renderer consumes plots, levels, labels, segments and boxes. Fill shading, dynamic colors and some styling arguments can be omitted by the chart.

## Supported subset

- Pine v5 and v6 examples with indicator or strategy declarations, input defaults, assignments, tuples, expressions, named arguments, indexed series, persistent variables, functions, if/else, switch expressions, bounded for loops and break.
- Moving averages, sums, cumulative series, true range, standard deviation, correlation, regression, oscillators, pivots, crossover tests, daily UTC VWAP, Supertrend and SAR. See [series primitives](../crates/engine/src/pine/ta.rs) and [standard formulas](../crates/engine/src/pine/standard.pine).
- Mutable arrays, line and box updates, label creation, deletion, alert conditions and strategy position variables. An alert condition records its bar index in script output. It does not send a system notification.
- Single-position strategies with next-open market entries, reversals, full closes, stop and limit exits and percentage commissions. Both sides are simulated. The stop takes precedence on an ambiguous bar. The final open position is marked to the last close. These rules are independent of the manual paper account.

## Alpha 5 additions

- Index numeric function results or parenthesized expressions directly, such as `ta.sma(close, 20)[1]` or `(high - low)[2]`. Histories are scoped to each call site and function instance. Evaluate on every bar for continuous history.
- Event studies include `ta.barssince`, numeric `ta.valuewhen` with zero-based occurrences, `ta.rising` and `ta.falling`. Rolling functions include range, variance, median, nearest-rank and linearly interpolated percentiles. Additional formulas include `ta.hma`, `ta.swma`, `ta.cci`, `ta.bbw`, `ta.cmo` and `ta.wpr`.
- Added `hlcc4`, nominal `time_close`, timeframe flags, `timeframe.in_seconds`, and UTC `timeframe.change` for seconds, minutes, days and Monday-based weeks. Time values do not account for venue sessions or holidays. Chart intervals use whole minutes.
- Added trigonometry, angle conversion, exponential and base-10 log functions, pi and e, and defaults for symbol, timeframe, price and time inputs. An input symbol does not fetch external bars. In a multi-chart layout the script receives only the selected pane's history.

## Boundaries

This is a compatibility subset for local research. External series requests, imports, tables, pyramiding, partial exits, tick execution and many TradingView built-ins remain unsupported. Unsupported functions may produce a diagnostic only when reached. Some optional arguments and visual decorations are ignored. Test a strategy against known outcomes before relying on it.

The runtime reads only the supplied source, bars and market metadata. Scripts have no file or network API. Limits include 128,000 source bytes, 100,000 input bars, 64 plots, 500 objects of each drawing type, 10,001 iterations per loop, bounded history and work budgets, and a cooperative ten-second evaluation deadline. Execution shares the app process. Use trusted scripts only.

## Native chart interface

The SwiftUI and WPF clients send one JSON document on stdin to `wickstride --chart-study`. Include `symbol`, `minutes`, `closed` (whether the final bar is confirmed), `range` (visible bar count from 1 to 3000) and `bars` (the full primary prefix through the cursor). Optional fields are `script` (source text) and `peers` (up to three arrays of candles at the same interval). Use the candle objects from `--chart-data` with ascending, unique UTC timestamps. Limit each series to 3000 candles and the entire request to 8 MB. No market data is fetched during evaluation.

Version 1 returns a summary and lines with a kind, label and visible values. Peer lines precede Pine lines. The kinds are `peer` for rebased comparisons, `plot` for price overlays and `panel` for a separate vertical scale. Null values indicate a gap or unavailable calculation. Pine diagnostics appear in the summary so a valid comparison can remain visible. The native clients start a Rust child process for each evaluation and never automatically run saved drafts at startup.

## Verification

Run `cargo test --locked --workspace` and `wickstride --verify`. The build checks 27 indicators and three strategies on 2,000 deterministic one-minute BTCUSDT bars, then checks a separate Pine v5 close plot. The [test fixture](../crates/engine/tests/fixtures/alpha2.json) was recorded with Alpha 2. It tracks warm-up, finite counts, index-weighted totals, final values, colors, offsets, object counts, alert bars, trade direction and timing, and equity. Tests also exercise user-written functions and history, strategy timing, malformed input and loops. This verifies compatibility with the earlier Wickstride release. It does not establish full TradingView parity.
