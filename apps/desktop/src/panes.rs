//! Secondary panes share a data connection per distinct ticker. The primary
//! remains the only source for order flow, paper balances and price alerts.
use super::*;

pub struct Market {
    feed: Option<feed::Feed>,
    bars: Vec<Bar>,
    status: String,
}
impl Market {
    fn open(venue: Venue, symbol: &str, replay: bool, manual: bool) -> Self {
        if venue == Venue::Demo {
            return Self {
                feed: None,
                bars: engine::sample(symbol, 3000),
                status: String::new(),
            };
        }
        Self {
            feed: (!replay).then(|| {
                if manual {
                    feed::once(venue, symbol.into())
                } else {
                    feed::start(venue, symbol.into(), None)
                }
            }),
            bars: vec![],
            status: "Connecting…".into(),
        }
    }
    fn poll(&mut self) -> bool {
        let Some(source) = &self.feed else {
            return false;
        };
        let mut changed = false;
        for event in source.rx.try_iter().take(512) {
            match event {
                Tick::History(mut bars) if !bars.is_empty() => {
                    self.bars
                        .truncate(self.bars.partition_point(|b| b.t < bars[0].t));
                    self.bars.append(&mut bars);
                    changed = true;
                }
                Tick::Candle(b) => {
                    if let Some(last) = self.bars.last_mut() {
                        if last.t > b.t || (last.t == b.t && last.v > b.v) {
                            continue;
                        }
                        if last.t == b.t {
                            *last = b;
                            changed = true;
                            continue;
                        }
                    }
                    self.bars.push(b);
                    changed = true;
                }
                Tick::Status(s) => self.status = s,
                _ => {}
            }
        }
        if self.status.starts_with("Snapshot ·") || self.status.starts_with("Snapshot failed") {
            self.feed = None;
        }
        if self.bars.len() > 100000 {
            self.bars.drain(..self.bars.len() - 100000);
        }
        changed
    }
}
impl Workspace {
    pub fn pane(&self, i: usize) -> &str {
        if i == 0 || self.venue == Venue::File || self.venue != self.pane_venue {
            return &self.symbol;
        }
        self.pane_symbols[i - 1].as_deref().unwrap_or(&self.symbol)
    }
}
fn through(bars: &[Bar], clock: Option<i64>) -> &[Bar] {
    &bars[..clock.map_or(0, |t| bars.partition_point(|b| b.t <= t))]
}
impl App {
    pub fn pane_data(&self, i: usize) -> &[Bar] {
        let symbol = self.w.pane(i);
        if symbol == self.w.symbol {
            return self.visible();
        }
        let Some(m) = self.markets.get(symbol) else {
            return &[];
        };
        if self.replay.is_some() {
            through(&m.bars, self.visible().last().map(|b| b.t))
        } else {
            &m.bars
        }
    }
    pub fn pane_status(&self, i: usize) -> &str {
        if self.w.pane(i) == self.w.symbol {
            return "";
        }
        if self.replay.is_some() {
            return if self.pane_data(i).is_empty() {
                "No replay history"
            } else {
                "Replay"
            };
        }
        self.markets
            .get(self.w.pane(i))
            .map_or("Connecting…", |m| m.status.as_str())
    }
    pub fn chart_returns(&self) -> Option<linked::Returns<'_>> {
        if self.w.returns.is_empty() || matches!(self.w.style, Style::Renko | Style::Heikin) {
            return None;
        }
        let peers = self
            .w
            .returns
            .iter()
            .map(|name| {
                let bars = self
                    .markets
                    .get(name)
                    .map_or(&[][..], |m| m.bars.as_slice());
                (name.as_str(), bars)
            })
            .collect();
        Some(linked::Returns {
            primary: self.visible(),
            peers,
            minutes: self.w.intervals[0],
        })
    }
    pub fn market_events(&mut self, ctx: &Context) {
        let n = layouts::tiles(self.w.layout).len();
        let w = &self.w;
        let wanted = || {
            (1..n)
                .map(|i| w.pane(i))
                .chain(w.returns.iter().map(String::as_str))
        };
        // Keep already-loaded histories frozen in replay, even if a pane is hidden.
        if self.replay.is_none() {
            self.markets
                .retain(|s, _| wanted().any(|symbol| symbol == s && w.symbol != *s));
        }
        for symbol in wanted() {
            if symbol != w.symbol && !self.markets.contains_key(symbol) {
                self.markets.insert(
                    symbol.to_owned(),
                    Market::open(w.venue, symbol, self.replay.is_some(), w.manual_refresh),
                );
            }
        }
        for (s, m) in &mut self.markets {
            if self.replay.is_some() {
                m.feed = None;
            }
            if m.poll() && s == w.pane(self.active) {
                self.script_dirty = true;
            }
            if m.feed.is_some() {
                ctx.request_repaint_after(Duration::from_millis(150));
            }
        }
    }
    pub fn change_symbol(&mut self, s: String) {
        if self.active == 0 || self.w.venue == Venue::File || self.panel == Panel::Compare {
            if self.w.venue == Venue::File {
                self.w.venue = Venue::Demo;
            }
            self.switch(s);
            return;
        }
        if !feed::valid_ticker(&s) {
            self.notice = "Check the symbol for this provider.".into();
            return;
        }
        if self.replay.is_some()
            && self.w.venue != Venue::Demo
            && s != self.w.symbol
            && !self.markets.contains_key(&s)
        {
            self.notice = "Exit replay to load another market.".into();
            return;
        }
        let old = self.w.pane(self.active).to_owned();
        if let Some(index) = self.w.returns.iter().position(|name| *name == old) {
            if s == self.w.symbol || self.w.returns.contains(&s) {
                if s != old {
                    self.w.returns.remove(index);
                }
            } else {
                self.w.returns[index] = s.clone();
            }
        }
        self.w.pane_symbols[self.active - 1] = Some(s);
        self.view[self.active] = Default::default();
        self.panel = Panel::Chart;
        self.invalidate();
    }
    pub fn pane_controls(&mut self, ui: &mut Ui, t: Theme) {
        if self.w.layout == 0 || self.panel == Panel::Compare {
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(format!(
                    "Chart {}   ·   {}",
                    self.active + 1,
                    self.w.pane(self.active)
                ))
                .strong()
                .color(t.accent),
            );
            if self.w.venue != Venue::File {
                if ui
                    .button("Change symbol")
                    .on_hover_text("Choose a ticker for the selected chart")
                    .clicked()
                {
                    self.query.clear();
                    self.search = true;
                }
                if self.active > 0
                    && self.w.pane_symbols[self.active - 1].is_some()
                    && ui.button("Follow primary").clicked()
                {
                    self.w.pane_symbols[self.active - 1] = None;
                    self.view[self.active] = Default::default();
                    self.invalidate();
                }
            }
            ui.separator();
            if ui
                .add_enabled(
                    self.w.style != Style::Renko,
                    Checkbox::new(&mut self.w.sync_time, "Link time"),
                )
                .on_hover_text("Pan, zoom and reset all charts by UTC range")
                .changed()
            {
                self.driver = self.active;
            }
            if ui
                .checkbox(&mut self.w.link_intervals, "Link intervals")
                .changed()
                && self.w.link_intervals
            {
                self.w.intervals = [self.minutes(); 8];
                self.driver = self.active;
                self.invalidate();
            }
            if ui.button("Reset view").clicked() {
                self.reset_view();
            }
            if ui
                .button("Reset layout")
                .on_hover_text("Restore pane order and equal splits")
                .clicked()
            {
                self.w.set_layout(self.w.layout);
            }
            let primary = if ui.available_width() < 272. {
                "Primary"
            } else {
                "Orders, flow and alerts"
            };
            ui.colored_label(t.muted, format!("{primary}   ·   {}", self.w.symbol))
                .on_hover_text("Chart 1 controls paper orders, flow, alerts and replay.");
            if self.w.style == Style::Renko {
                ui.colored_label(t.muted, "Link time requires time bars.");
            }
        });
    }
    pub fn reset_view(&mut self) {
        if self.w.sync_time {
            self.view = Default::default();
            self.driver = self.active;
        } else {
            self.view[self.active] = Default::default();
        }
    }
    pub fn linked_window(&self) -> Option<Window> {
        if !self.w.sync_time || self.w.layout == 0 || self.w.style == Style::Renko {
            return None;
        }
        let m = self.w.intervals[self.driver];
        Window::read(
            &aggregate(self.pane_data(self.driver), m),
            m,
            &self.view[self.driver],
        )
    }
}

/// Inclusive time range covered by the driver's visible buckets.
#[derive(Debug, PartialEq)]
pub struct Window {
    first: i64,
    last: i64,
}
impl Window {
    fn read(bars: &[Bar], minutes: i64, v: &chart::View) -> Option<Self> {
        if bars.is_empty() {
            return None;
        }
        let n = if v.count == 0. { 64 } else { v.count as usize }.clamp(1, bars.len());
        let end = bars.len() - (v.offset.round() as usize).min(bars.len() - n);
        Some(Self {
            first: bars[end - n].t,
            last: bars[end - 1].t + minutes * 60000 - 1,
        })
    }
    pub fn apply(&self, bars: &[Bar], minutes: i64, v: &mut chart::View) -> bool {
        let start = bars.partition_point(|b| b.t + minutes * 60000 <= self.first);
        let end = bars.partition_point(|b| b.t <= self.last);
        if start >= end {
            return false;
        }
        v.offset = (bars.len() - end) as f32;
        v.count = (end - start) as f32;
        true
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pins_survive_workspace_and_follow_is_dynamic() {
        let mut w = Workspace::default();
        w.pane_symbols[1] = Some("ETHUSDT".into());
        w.symbol = "SOLUSDT".into();
        let loaded: Workspace = serde_json::from_str(&serde_json::to_string(&w).unwrap()).unwrap();
        assert_eq!(loaded.pane(0), "SOLUSDT");
        assert_eq!(loaded.pane(1), "SOLUSDT");
        assert_eq!(loaded.pane(2), "ETHUSDT");
        w.venue = Venue::Binance;
        assert_eq!(w.pane(2), "SOLUSDT");
        let old: Workspace = serde_json::from_str("{}").unwrap();
        assert!(old.validate() && old.pane(7) == "BTCUSDT");
    }
    #[test]
    fn linked_window_uses_time_not_bar_counts() {
        let b = engine::sample("BTCUSDT", 300);
        let driver = chart::View {
            count: 12.,
            offset: 5.,
            ..Default::default()
        };
        let win = Window::read(&aggregate(&b, 5), 5, &driver).unwrap();
        let mut v = chart::View::default();
        assert!(win.apply(&b, 1, &mut v));
        assert_eq!((v.count, v.offset), (60., 25.));
        assert!(win.apply(&aggregate(&b, 15), 15, &mut v));
        assert_eq!((v.count, v.offset), (5., 1.));
        assert!(!win.apply(&b[..50], 1, &mut v));
    }
    #[test]
    fn replay_freezes_before_bucket_aggregation() {
        let bars = engine::sample("ETHUSDT", 300);
        let visible = through(&bars, Some(bars[16].t));
        assert_eq!(aggregate(visible, 15)[1].c, bars[16].c);
        assert!(through(&bars, None).is_empty());
        assert!(through(&bars, Some(bars[0].t - 1)).is_empty());
    }
}
