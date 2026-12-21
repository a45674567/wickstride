# Third-party software

Wickstride's Rust application and engine are MIT licensed. Source versions are pinned by Cargo.lock. The release package includes a dependency inventory with declared licenses.

- The 30 scripts in indicators, layout definitions, and the Pine compiler, runtime and language resources compiled into wick-pine come from [OpenBar at 2bb318a](https://github.com/margbug01/OpenBar/tree/2bb318aa6524b493ceb73a2e2505ec37a30a805b). Copyright (c) 2026 margbug01. MIT terms appear in indicators/LICENSE and OpenBar-LICENSE in binary packages. The build copies the upstream pine and lang packages without their tests. Our offline worker supplies a minimal candle type and symbol adapter. It does not link OpenBar's UI or brokerage clients.
- The Go runtime is distributed under the Go project BSD license included with binary packages.
- The interface uses egui, eframe, and wgpu. SQLite is in the public domain.
- [HIGAgentSkills](https://github.com/justinwetch/HIGAgentSkills/tree/2206ff935b4affa9ad249a5399a3e8e29f5f6edd) informed desktop spacing, legibility, keyboard access, progressive disclosure and the chart layout. Apple assets are not bundled.
- Project inspiration includes Flowsurface, Barter, Freqtrade, QuantConnect LEAN and RR Metrics. Wickstride uses its own Rust implementations for chart rendering, market data and paper accounts.

Third-party names identify compatible formats or data providers. Wickstride is independent of TradingView, Apple, OpenBar and the exchanges.
- A Noto Sans CJK subset supplies glyphs for the included Pine scripts. See assets/OFL.txt.
