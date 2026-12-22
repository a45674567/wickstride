# Development status

This is a pre-release of the Rust desktop application. The first stable release requires additional work.

## Available in the alpha

- One Rust desktop for macOS, Windows and Linux with compact Markets and full workspace controls, watchlists, a single chart and 41 resizable multi-chart presets with draggable pane handles, linked intervals and price-chart comparison lines.
- Native wgpu charts, eight price styles, up to eight symbols per layout, optional linked UTC navigation, linked crosshair, selectable intervals, visible-range volume estimate, and 17 annotation modes. Drawings support anchor edits, OHLC snapping, styling, locking, undo and redo. Position boxes have adjustable reward/risk ratios.
- Named SQLite workspaces with automatic restoration of pane geometry, bar offsets, watchlists, drafts, notes and independent paper ledgers. Opening a workspace leaves Pine execution and replay stopped.
- Watchlist screening, walk-forward EMA experiments, public market snapshots, manual Databento CME history, optional environment-keyed providers, Binance spot streaming, SQLite persistence, CSV, notes and workspace import/export.
- Proxy-aware Binance WebSocket upgrade, automatic ping replies, bounded subscriptions and a standalone socket connectivity check.
- Session depth by rank, order book, tape, minute footprint table and cumulative trade delta on the Binance spot stream. Complete snapshots replace stale depth. Candle-only feeds do not supply these features.
- Rust studies including EMA 20 and SMA 50 and a local Pine editor with syntax highlighting, 27 indicator and three strategy examples. The native Rust interpreter runs all 30 examples and a v5 smoke test. Regression fixtures check output against Alpha 2. See [Pine support](PINE.md).
- Compare up to four symbols on shared UTC bars, including replay, drawdown, differences in return, correlation, named local comparison sets and offline CSV reports.
- Paper accounts, manual journal, strategy results, replay and local price-crossing alerts.
- Replay limit orders, stops and paired exits, a position exposure cap, fill-ledger checks, execution markers and JSON backtest output.
- GNOME-inspired Linux colors, adaptive navigation and keyboard shortcuts. The full workspace uses egui and wgpu across platforms.

## Limitations and next milestones

- Market caches and the saved comparison library are shared across workspaces. Only the open workspace runs feeds and alerts. When enabled, manual snapshots stop streaming and polling for chart feeds. The dedicated Compare view loads its own snapshots.

- The Rust interpreter supports a subset of Pine. Multi-symbol script feeds, full plotting styles, independent TradingView parity checks and untrusted-code hardening remain open. Some plot decorations and script-specific colors are omitted. Re-running a script recomputes the visible history.
- Layouts use a single provider. File layouts share one dataset. Linked time ranges require time bars. Compare is a separate view with manually refreshed peer snapshots. Cross-provider comparisons, free docking, independent monitor windows, watchlist groups, full screening and configurable shortcuts remain open. The volume profile assigns a candle's volume to its close. Renko uses a fixed 0.1% of the first price per brick. Drawing undo history lasts for the current workspace session.
- Local alerts require the active Binance spot connection. Native background notifications, custom sounds and scripted alerts remain open. Snapshot providers refresh periodically. Depth history is in memory apart from saved fill snapshots. Historical order book reconstruction is not available.
- Data imports support CSV. Exchange calendars, contract rolls, live CME integration, Parquet datasets, secure credential-manager setup, test coverage for authenticated providers, and Bybit derivatives remain open. Daily FX references have no exchange volume.
- Backtest statistics use a 24/7 annualization convention. Journal review navigates to a loaded bar. Captured fill snapshots open in a separate window. Full session restoration, screenshots, arbitrary parameter optimization and portfolio-wide risk dashboards remain open.
- Replay supports one working order per account and assumes full fills. It has no queue model, partial fills, shorting, margin, contract multipliers, tick rules or broker reconciliation. Replaying a changed dataset with the same identifier can affect pending orders.
- The software has no live order submission. The first venue decision is deferred until simulation, reconciliation, broker sandbox and risk tests are designed and passed.
- Remaining release work includes signed packages, assistive technology audits, native macOS menus, Windows and macOS interactive checks and benchmark validation. Performance goals are targets, not measured claims.
