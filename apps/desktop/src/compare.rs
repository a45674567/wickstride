//! Session-local comparison snapshots. Peer data never enters a paper account or Pine job.
use super::*;
use engine::compare::{Comparison, Series, compare};

struct Peer {
    name: String,
    source: String,
    pending: Option<Receiver<Result<Vec<Bar>, String>>>,
    data: Result<Vec<Bar>, String>,
    minutes: i64,
}
impl Peer {
    fn load(&mut self, venue: Venue) {
        let source = self.source.clone();
        let (tx, rx) = channel();
        self.pending = Some(rx);
        tokio::spawn(async move {
            let result = if venue == Venue::File {
                tokio::task::spawn_blocking(move || {
                    if !std::path::Path::new(&source).is_file() {
                        return Err("Choose a regular CSV file".into());
                    }
                    engine::read_csv(std::fs::File::open(source).map_err(|e| e.to_string())?)
                })
                .await
                .unwrap_or_else(|_| Err("CSV reader stopped".into()))
            } else {
                feed::history(&feed::client(), venue, &source).await
            };
            let _ = tx.send(result);
        });
    }
    fn poll(&mut self, ctx: &Context) {
        if let Some(rx) = &self.pending {
            self.data = match rx.try_recv() {
                Ok(bars) => bars,
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(75));
                    return;
                }
                Err(_) => Err("Request stopped".into()),
            };
            if let Ok(data) = &self.data {
                self.minutes = infer(data);
            }
            self.pending = None;
        }
    }
}
#[derive(Default, PartialEq, Clone, Copy, serde::Serialize, serde::Deserialize, Debug)]
enum Mode {
    #[default]
    Return,
    Drawdown,
    Difference,
}
impl Mode {
    fn value(self, s: &Series, primary: &Series, i: usize) -> f64 {
        match self {
            Self::Return => s.returns_pct[i],
            Self::Drawdown => s.drawdowns_pct[i],
            Self::Difference => s.returns_pct[i] - primary.returns_pct[i],
        }
    }
    fn unit(self) -> &'static str {
        if self == Self::Difference { " pp" } else { "%" }
    }
}

#[derive(Default)]
pub struct Desk {
    peers: Vec<Peer>,
    initialized: bool,
    input: String,
    error: String,
    mode: Mode,
    window: Option<usize>,
    cursor: Option<i64>,
}
impl Desk {
    pub fn add(&mut self, venue: Venue, primary: &str, source: String) {
        self.initialized = true;
        self.error.clear();
        let source = source.trim();
        let (name, source) = if venue == Venue::File {
            (
                std::path::Path::new(source)
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
                source.to_owned(),
            )
        } else {
            let s = source.to_uppercase();
            (s.clone(), s)
        };
        if name.is_empty()
            || name.eq_ignore_ascii_case(primary)
            || self
                .peers
                .iter()
                .any(|p| p.name.eq_ignore_ascii_case(&name))
        {
            self.error = "Choose a different symbol or CSV name.".into();
        } else if self.peers.len() >= 3 {
            self.error = "Remove a comparison before adding another.".into();
        } else {
            let mut p = Peer {
                name,
                source,
                pending: None,
                data: Ok(vec![]),
                minutes: 1,
            };
            p.load(venue);
            self.peers.push(p);
            self.input.clear();
            self.cursor = None;
        }
    }

    fn controls(&mut self, ui: &mut Ui, w: &Workspace, t: Theme, library: &mut Library) {
        let file = w.venue == Venue::File;
        let network = !matches!(w.venue, Venue::File | Venue::Demo);
        if !self.initialized && w.venue == Venue::Demo {
            self.add(
                w.venue,
                &w.symbol,
                if w.symbol == "ETHUSDT" {
                    "BTCUSDT"
                } else {
                    "ETHUSDT"
                }
                .into(),
            );
        }
        let mut add = None;
        let busy = self.peers.iter().any(|p| p.pending.is_some());
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Compare").size(19.).strong());
            library.menu(ui, self);
            ui.separator();
            if self.peers.len() < 3 {
                ui.label(if file { "CSV path" } else { "Symbol" });
                let entry = ui.add(
                    TextEdit::singleline(&mut self.input)
                        .desired_width(if file { 220. } else { 112. })
                        .hint_text(if file { "Local file" } else { "Ticker" }),
                );
                if ui
                    .add_enabled(
                        !self.input.trim().is_empty(),
                        Button::new(if file { "Add CSV" } else { "Add symbol" }),
                    )
                    .clicked()
                    || entry.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
                {
                    add = Some(self.input.clone());
                }
                if !file {
                    ui.menu_button("From watchlist", |ui| {
                        ScrollArea::vertical().max_height(230.).show(ui, |ui| {
                            for s in &w.watch {
                                if s != &w.symbol
                                    && !self.peers.iter().any(|p| p.name == *s)
                                    && ui.button(s).clicked()
                                {
                                    add = Some(s.clone());
                                    ui.close_menu();
                                }
                            }
                        });
                    });
                }
            }
            if network
                && !self.peers.is_empty()
                && ui
                    .add_enabled(!busy, Button::new("Refresh peers"))
                    .clicked()
            {
                for peer in &mut self.peers {
                    peer.load(w.venue)
                }
            }
        });
        if let Some(s) = add {
            self.add(w.venue, &w.symbol, s);
        }
        if !self.error.is_empty() {
            ui.colored_label(t.down, &self.error);
        }
        let mut remove = None;
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(format!("Base   {}", w.symbol))
                    .strong()
                    .color(t.accent),
            );
            for (i, p) in self.peers.iter_mut().enumerate() {
                p.poll(ui.ctx());
                if ui
                    .button(RichText::new(format!("{}   ×", p.name)).color(color(i + 1, t)))
                    .on_hover_text(format!("Remove {}", p.name))
                    .clicked()
                {
                    remove = Some(i);
                }
                if p.pending.is_some() {
                    ui.spinner();
                } else if let Err(e) = &p.data {
                    ui.colored_label(t.down, e);
                }
            }
        });
        if let Some(i) = remove {
            self.peers.remove(i);
            self.error.clear();
            self.cursor = None;
        }
        if network {
            ui.colored_label(t.muted,"Peer snapshots use one request each. Refresh to update. The latest source bar is excluded on each feed.");
        } else if file {
            ui.colored_label(
                t.muted,
                "Use CSVs with the same bar duration and timestamp convention.",
            );
        }
    }
}
impl App {
    pub fn compare_panel(&mut self, ui: &mut Ui, t: Theme) {
        if self.active != 0 {
            self.active = 0;
            self.invalidate();
            ui.ctx().request_repaint();
        }
        let h = ui.available_height();
        ScrollArea::vertical()
            .id_salt("compare")
            .auto_shrink([false, false])
            .show(ui, |ui| self.comparison_body(ui, t, h));
    }

    fn comparison_body(&mut self, ui: &mut Ui, t: Theme, h: f32) {
        let top = ui.cursor().top();
        self.comparison.controls(ui, &self.w, t, &mut self.library);
        if let Some(action) = self.library.action.take() {
            self.set_action(action);
            ui.ctx().request_repaint();
            return;
        }
        let panel = &self.comparison;
        if panel.peers.is_empty() {
            ui.add_space(16.);
            ui.label(
                "Add up to three series to compare returns and drawdowns on shared timestamps.",
            );
            return;
        }
        if panel
            .peers
            .iter()
            .any(|p| p.pending.is_some() || p.data.is_err())
        {
            return;
        }
        ui.separator();
        let desk = &mut self.comparison;
        let limit = desk.window.get_or_insert(250);
        ui.horizontal_wrapped(|ui| {
            for (mode, name) in [
                (Mode::Return, "Return"),
                (Mode::Drawdown, "Drawdown"),
                (Mode::Difference, "vs. base"),
            ] {
                ui.selectable_value(&mut desk.mode, mode, name);
            }
            ui.separator();
            ComboBox::from_id_salt("compare-window")
                .selected_text(format!("Last {limit} bars"))
                .show_ui(ui, |ui| {
                    for n in [50, 100, 250, 500, 1000, 2000] {
                        if ui
                            .selectable_value(limit, n, format!("Last {n} bars"))
                            .changed()
                        {
                            desk.cursor = None
                        }
                    }
                });
            if desk.cursor.is_some() && ui.button("Latest").clicked() {
                desk.cursor = None
            }
        });
        let limit = *limit;
        let remote = !matches!(self.w.venue, Venue::Demo | Venue::File);
        let end = self
            .replay
            .unwrap_or(self.bars.len())
            .min(self.bars.len().saturating_sub(remote as usize));
        let mut data = vec![&self.bars[..end]];
        let mut names = vec![self.w.symbol.as_str()];
        for p in &desk.peers {
            if self.w.venue == Venue::File && p.minutes != self.base {
                ui.colored_label(
                    t.amber,
                    format!(
                        "{} uses {} bars. Choose a file with {} bars.",
                        p.name,
                        interval(p.minutes),
                        interval(self.base)
                    ),
                );
                return;
            }
            let b = p.data.as_ref().unwrap();
            data.push(&b[..b.len().saturating_sub(remote as usize)]);
            names.push(&p.name);
        }
        let mins = self.w.intervals[self.active];
        let output = match compare(&data, Some(mins), limit) {
            Ok(out) => out,
            Err(e) => {
                ui.colored_label(t.amber, e);
                return;
            }
        };
        let times = &output.timestamps;
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(
                t.muted,
                format!(
                    "{} shared bars   ·   {}   ·   {} – {} UTC",
                    times.len(),
                    interval(mins),
                    when(times[0], "%d %b %Y %H:%M"),
                    when(*times.last().unwrap(), "%d %b %Y %H:%M")
                ),
            );
            if desk.mode == Mode::Difference {
                ui.label("Return difference in percentage points");
            }
        });
        let table_height = (names.len() + 1) as f32 * (ui.spacing().interact_size.y + 8.);
        let height = (h - (ui.cursor().top() - top) - 88. - table_height).max(184.);
        let index = plot(ui, t, &output, desk.mode, &mut desk.cursor, height);
        ui.horizontal_wrapped(|ui| {
            ui.strong(when(times[index], "%d %b %Y  %H:%M UTC"));
            ui.colored_label(
                t.muted,
                "Click to pin   ·   Up / Down to step   ·   Double-click to reset",
            );
        });
        let compact = ui.available_width() < 720.;
        ScrollArea::horizontal()
            .id_salt("compare-table")
            .show(ui, |ui| {
                Grid::new("compare-stats")
                    .min_col_width(if compact { 48. } else { 74. })
                    .spacing(vec2(if compact { 10. } else { 20. }, 8.))
                    .striped(true)
                    .show(ui, |ui| {
                        for label in [
                            "Symbol",
                            "Close",
                            "Return",
                            "vs. base",
                            "Drawdown",
                            "Max drawdown",
                            "Correlation",
                        ] {
                            ui.colored_label(t.muted, label);
                        }
                        ui.end_row();
                        for (i, s) in output.series.iter().enumerate() {
                            ui.horizontal(|ui| {
                                let (rect, _) =
                                    ui.allocate_exact_size(vec2(14., 14.), Sense::hover());
                                mark(ui.painter(), rect.center(), i, t);
                                ui.strong(names[i]);
                            });
                            ui.monospace(price(s.closes[index]));
                            ui.monospace(format!("{:+.2}%", s.returns_pct[index]));
                            ui.monospace(if i == 0 {
                                "—".into()
                            } else {
                                format!(
                                    "{:+.2} pp",
                                    Mode::Difference.value(s, &output.series[0], index)
                                )
                            });
                            ui.monospace(format!("{:.2}%", s.drawdowns_pct[index]));
                            ui.monospace(format!("{:.2}%", s.max_drawdown_pct));
                            ui.monospace(
                                s.correlation
                                    .map_or_else(|| "—".into(), |r| format!("{r:+.3}")),
                            );
                            ui.end_row();
                        }
                    });
            });
        ui.add_space(4.);
        ui.colored_label(t.muted,"Max drawdown and return correlation use the full displayed range. Missing times are skipped.");
    }
}
fn color(i: usize, t: Theme) -> Color32 {
    [t.accent, t.amber, t.violet, t.up][i]
}
fn mark(p: &Painter, at: Pos2, i: usize, t: Theme) {
    let c = color(i, t);
    p.circle_filled(at, 6., t.bg);
    match i {
        0 => {
            p.circle_filled(at, 4.5, c);
        }
        1 => {
            p.rect_filled(Rect::from_center_size(at, vec2(8., 8.)), 0, c);
        }
        2 => {
            p.add(Shape::convex_polygon(
                vec![at + vec2(0., -5.), at + vec2(5., 4.), at + vec2(-5., 4.)],
                c,
                Stroke::NONE,
            ));
        }
        _ => {
            p.add(Shape::convex_polygon(
                vec![
                    at + vec2(0., -6.),
                    at + vec2(5., 0.),
                    at + vec2(0., 6.),
                    at + vec2(-5., 0.),
                ],
                c,
                Stroke::NONE,
            ));
        }
    }
}

fn plot(
    ui: &mut Ui,
    t: Theme,
    out: &Comparison,
    mode: Mode,
    cursor: &mut Option<i64>,
    height: f32,
) -> usize {
    let times = &out.timestamps;
    let last = times.len() - 1;
    let (rect, resp) =
        ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click_and_drag());
    resp.widget_info(|| {
        WidgetInfo::labeled(
            WidgetType::Other,
            true,
            "Comparison chart. Use up and down arrows to inspect shared bars.",
        )
    });
    let p = ui.painter_at(rect);
    let area = rect.shrink2(vec2(8., 14.));
    let r = Rect::from_min_max(area.min, area.max - vec2(84., 22.));
    if r.width() < 50. {
        return last;
    }
    let x = |i: usize| r.left() + r.width() * i as f32 / last as f32;
    let hover = resp
        .hover_pos()
        .or_else(|| resp.interact_pointer_pos())
        .map(|pos| (((pos.x - r.left()) / r.width()).clamp(0., 1.) * last as f32).round() as usize);
    if resp.clicked() || resp.dragged() {
        resp.request_focus();
        *cursor = hover.map(|i| times[i]);
    }
    if resp.double_clicked() {
        *cursor = None;
    }
    let pinned = cursor.and_then(|time| times.binary_search(&time).ok());
    if pinned.is_none() {
        *cursor = None;
    }
    let mut index = pinned.or(hover).unwrap_or(last);
    if resp.has_focus() {
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                resp.id,
                egui::EventFilter {
                    vertical_arrows: true,
                    ..Default::default()
                },
            )
        });
        p.rect_stroke(rect, 6, Stroke::new(2_f32, t.accent), StrokeKind::Inside);
        if ui.input(|i| i.key_pressed(Key::ArrowUp)) {
            index = index.saturating_sub(1);
            *cursor = Some(times[index]);
        }
        if ui.input(|i| i.key_pressed(Key::ArrowDown)) {
            index = (index + 1).min(last);
            *cursor = Some(times[index]);
        }
    }
    let value = |s: &Series, i| mode.value(s, &out.series[0], i);
    let (mut low, mut high) = (0_f64, 0_f64);
    for s in &out.series {
        for i in 0..=last {
            let v = value(s, i);
            low = low.min(v);
            high = high.max(v);
        }
    }
    let range = (high - low).max(0.01);
    if range > 1e12 {
        p.text(
            rect.center(),
            Align2::CENTER_CENTER,
            "Range too large to plot",
            FontId::proportional(14.),
            t.down,
        );
        return index;
    }
    let raw = range / (r.height() / 62.).clamp(2., 10.) as f64;
    let base = 10_f64.powf(raw.log10().floor());
    let step = [1., 2., 2.5, 5., 10.]
        .into_iter()
        .map(|n| n * base)
        .find(|n| *n >= raw)
        .unwrap_or(raw);
    let ymin = (low / step).floor() * step;
    let ymax = (high / step).ceil() * step;
    let (ymin, ymax) = if ymin == ymax {
        (-step, step)
    } else {
        (ymin, ymax)
    };
    let y = |v: f64| r.bottom() - r.height() * ((v - ymin) / (ymax - ymin)) as f32;
    let font = FontId::monospace(12.);
    for i in 0..=((ymax - ymin) / step).round() as usize {
        let v = ymin + i as f64 * step;
        let zero = v.abs() < step / 100.;
        p.hline(
            r.x_range(),
            y(v),
            Stroke::new(1_f32, if zero { t.muted } else { t.grid }),
        );
        let label = if zero {
            format!("0{}", mode.unit())
        } else if step < 0.01 {
            format!("{v:.3}{}", mode.unit())
        } else {
            format!("{v:.2}{}", mode.unit())
        };
        p.text(
            pos2(area.right(), y(v)),
            Align2::RIGHT_CENTER,
            label,
            font.clone(),
            t.muted,
        );
    }
    let ticks = ((r.width() / 145.) as usize).clamp(1, last);
    let date = if times[last] - times[0] >= 86400000 * 10 {
        "%d %b %y"
    } else {
        "%d %b %H:%M"
    };
    for tick in 0..=ticks {
        let i = tick * last / ticks;
        let align = if tick == 0 {
            Align2::LEFT_BOTTOM
        } else if tick == ticks {
            Align2::RIGHT_BOTTOM
        } else {
            Align2::CENTER_BOTTOM
        };
        p.vline(x(i), r.y_range(), Stroke::new(1_f32, t.grid));
        p.text(
            pos2(x(i), rect.bottom() - 3.),
            align,
            when(times[i], date),
            font.clone(),
            t.muted,
        );
    }
    for (i, s) in out.series.iter().enumerate() {
        let points = (0..=last).map(|j| pos2(x(j), y(value(s, j)))).collect();
        p.add(Shape::line(
            points,
            Stroke::new(if i == 0 { 2.4 } else { 1.9_f32 }, color(i, t)),
        ));
    }
    p.vline(x(index), r.y_range(), Stroke::new(1_f32, t.muted));
    for (i, s) in out.series.iter().enumerate() {
        mark(&p, pos2(x(index), y(value(s, index))), i, t);
    }
    index
}

// Store only the recipe, never a snapshot of provider data. Keep this separate
// from importable workspaces so that local CSV paths stay on this computer.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq)]
struct Recipe {
    venue: Venue,
    symbol: String,
    peers: Vec<String>,
    minutes: i64,
    window: usize,
    mode: Mode,
}
impl Recipe {
    fn valid(&self) -> bool {
        (1..=3).contains(&self.peers.len())
            && !self.symbol.is_empty()
            && (1..=43200).contains(&self.minutes)
            && [50, 100, 250, 500, 1000, 2000].contains(&self.window)
            && self
                .peers
                .iter()
                .all(|p| !p.is_empty() && (self.venue == Venue::File || feed::valid_ticker(p)))
    }
}
enum Action {
    Save(String),
    Open(String),
    Delete(String),
}
#[derive(Default)]
pub struct Library {
    sets: std::collections::BTreeMap<String, Recipe>,
    name: String,
    action: Option<Action>,
    deleting: Option<String>,
}
impl Library {
    pub fn load(db: Option<&Store>) -> Self {
        let mut library = Self::default();
        if let Some(sets) = db.and_then(|d| d.get("comparison_sets")) {
            library.sets = sets;
            library.sets.retain(|_, r| r.valid());
        }
        library
    }
    fn menu(&mut self, ui: &mut Ui, desk: &Desk) {
        ui.menu_button("Saved sets", |ui| {
            ui.set_min_width(276.);
            ui.label("Set name");
            ui.horizontal(|ui| {
                ui.add(
                    TextEdit::singleline(&mut self.name)
                        .char_limit(48)
                        .desired_width(156.)
                        .hint_text("My markets"),
                );
                let name = self.name.trim();
                let can_save = !name.is_empty()
                    && !desk.peers.is_empty()
                    && desk
                        .peers
                        .iter()
                        .all(|p| p.pending.is_none() && p.data.is_ok());
                let exists = self.sets.contains_key(name);
                if ui
                    .add_enabled(
                        can_save,
                        Button::new(if exists { "Update set" } else { "Save set" }),
                    )
                    .clicked()
                {
                    self.action = Some(Action::Save(name.to_owned()));
                    ui.close_menu();
                }
            });
            ui.separator();
            if self.sets.is_empty() {
                ui.label("Add peers and name the set to save it here.");
            } else {
                ui.label("Open a set to reload its markets and interval.");
                ScrollArea::vertical().max_height(235.).show(ui, |ui| {
                    for (name, recipe) in &self.sets {
                        ui.push_id(name, |ui| {
                            ui.strong(name);
                            ui.label(format!(
                                "{:?}   ·   {}   ·   {}   ·   {} {}",
                                recipe.venue,
                                recipe.symbol,
                                interval(recipe.minutes),
                                recipe.peers.len(),
                                if recipe.peers.len() == 1 {
                                    "peer"
                                } else {
                                    "peers"
                                }
                            ))
                            .on_hover_text(recipe.peers.join(", "));
                            ui.horizontal(|ui| {
                                if ui.button("Open set").clicked() {
                                    self.action = Some(Action::Open(name.clone()));
                                    self.deleting = None;
                                    ui.close_menu();
                                }
                                if self.deleting.as_ref() == Some(name) {
                                    if ui.button("Confirm delete").clicked() {
                                        self.action = Some(Action::Delete(name.clone()));
                                        self.deleting = None;
                                        ui.close_menu();
                                    }
                                    if ui.button("Cancel").clicked() {
                                        self.deleting = None;
                                    }
                                } else if ui.button("Delete").clicked() {
                                    self.deleting = Some(name.clone());
                                }
                            });
                        });
                    }
                });
            }
            ui.separator();
            ui.label("Sets and CSV paths stay on this device.");
        });
    }
}
impl App {
    fn set_action(&mut self, action: Action) {
        let mut next = self.library.sets.clone();
        let message = match action {
            Action::Open(name) => {
                let r = &next[&name];
                if self.w.venue != r.venue || self.w.symbol != r.symbol {
                    if self.replay.is_some() {
                        self.notice = "Exit replay before changing the base market.".into();
                        return;
                    }
                    if r.venue == Venue::File
                        && self
                            .db
                            .as_ref()
                            .and_then(|db| db.get::<Vec<Bar>>(&format!("bars:File / {}", r.symbol)))
                            .is_none()
                    {
                        self.notice =
                            format!("Import the base CSV {} before opening this set.", r.symbol);
                        return;
                    }
                    self.w.venue = r.venue;
                    self.w.symbol = r.symbol.clone();
                    self.w.intervals = Workspace::default().intervals;
                    self.active = 0;
                    self.connect();
                }
                self.w.intervals[self.active] = r.minutes.max(self.base);
                self.invalidate();
                self.comparison = Desk {
                    mode: r.mode,
                    window: Some(r.window),
                    ..Default::default()
                };
                for s in &r.peers {
                    self.comparison.add(r.venue, &r.symbol, s.clone());
                }
                self.library.name = name;
                self.notice.clear();
                return;
            }
            Action::Save(name) => {
                let recipe = Recipe {
                    venue: self.w.venue,
                    symbol: self.w.symbol.clone(),
                    peers: self
                        .comparison
                        .peers
                        .iter()
                        .map(|p| p.source.clone())
                        .collect(),
                    minutes: self.minutes(),
                    window: self.comparison.window.unwrap_or(250),
                    mode: self.comparison.mode,
                };
                if !recipe.valid() {
                    self.notice = "Choose valid comparison markets before saving.".into();
                    return;
                }
                next.insert(name.clone(), recipe);
                format!("Saved comparison set “{name}”")
            }
            Action::Delete(name) => {
                next.remove(&name);
                if self.library.name == name {
                    self.library.name.clear();
                }
                format!("Deleted comparison set “{name}”")
            }
        };
        match self
            .db
            .as_ref()
            .ok_or_else(|| "Local storage unavailable".to_owned())
            .and_then(|db| db.put("comparison_sets", &next))
        {
            Ok(()) => {
                self.library.sets = next;
                self.notice = message;
            }
            Err(e) => self.notice = e,
        }
    }
}
#[cfg(test)]
mod set_tests {
    use super::*;
    #[test]
    fn library_preserves_recipe_without_workspace_paths() {
        let db = Store::open(rusqlite::Connection::open_in_memory().unwrap()).unwrap();
        let r = Recipe {
            venue: Venue::File,
            symbol: "a".into(),
            minutes: 15,
            peers: vec!["/local/b.csv".into()],
            mode: Mode::Drawdown,
            window: 100,
        };
        let invalid = Recipe {
            window: 0,
            ..r.clone()
        };
        db.put(
            "comparison_sets",
            &std::collections::BTreeMap::from([("pair", r.clone()), ("invalid", invalid)]),
        )
        .unwrap();
        let loaded = Library::load(Some(&db));
        assert_eq!(loaded.sets.len(), 1);
        assert_eq!(loaded.sets["pair"], r);
        assert!(
            !serde_json::to_string(&Workspace::default())
                .unwrap()
                .contains("/local")
        );
    }
}
