---
name: wickstride-design
description: Design or review Wickstride's Rust desktop and CLI. Use for GNOME-inspired Linux layouts, Apple HIG controls, accessible order entry, or GNU-style command options.
---

# Wickstride design

## Desktop

Use the existing egui components and semantic colors in `apps/desktop/src/theme.rs`. Linux uses [GNOME HIG](https://developer.gnome.org/hig/) conventions. Consult the [Apple HIG](https://developer.apple.com/design/human-interface-guidelines/) for macOS. Keep the Rust application portable.

- Group related controls and separate selection from execution. Give each primary action a verb and a clear object. Distinguish simulated trading from broker execution in every order flow.
- Use GNOME's 4-point spacing increments, rounded controls, visible focus and theme-aware foregrounds. Prefer available system fonts and retain fallback glyphs. Keep price columns aligned.
- Collapse secondary navigation into a menu on narrow windows. Keep the active symbol, feed state, replay controls and order entry reachable. Allow detailed panels to scroll.
- Provide visible field labels and keyboard focus. Use text or shapes alongside color for order direction, risk, status and errors. Reserve high-contrast focus outlines for interactions.
- Keep time, quote units and simulation assumptions clear. Render the visible replay prefix only. Check that future fills, prices and account values remain hidden when stepping back.
- Inspect wide and narrow windows in light, dark and increased contrast. Test keyboard navigation, zoom, and display scaling on each available platform. Record any untested platforms.

## Commands

Follow the [GNU command-line conventions](https://www.gnu.org/prep/standards/html_node/Command_002dLine-Interfaces.html). Keep help and version independent of the desktop, network and Pine runtime.

- Document supported operations in `wickstride --help`. Expose the package version and license with `--version`.
- Preserve short and long options, including `-o FILE`, `--output FILE` and `--output=FILE`. Support `--` for paths beginning with a dash and `-` for standard streams.
- Write results to stdout and diagnostics to stderr. Exit unsuccessfully on invalid arguments or I/O failures. Keep JSON parseable and test pipes, spaces in paths, missing operands and existing output files.
