#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod arrange;
mod chart;
mod cli;
mod cme;
mod compare;
mod drawing;
mod feed;
mod journal;
mod lab;
mod legacy;
mod linked;
mod orders;
mod panels;
mod panes;
mod spaces;
mod state;
mod study;
mod syntax;
mod theme;
use eframe::egui::{self, *};
use engine::{
    Bar, aggregate,
    analysis::{self, Style},
    flow::Flow,
    layouts, pine,
};
use feed::{Event as Tick, Venue};
use state::{Drawing, Store, Workspace};
use std::{
    collections::HashMap,
    sync::mpsc::{Receiver, channel},
    time::{Duration, Instant},
};
use theme::{Theme, price, when};

#[tokio::main(worker_threads = 2)]
async fn main() -> Result<(), String> {
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    if !args.is_empty() {
        if let Err(e) = cli::run(args).await {
            eprintln!("wickstride: {e}");
            std::process::exit(1)
        }
        return Ok(());
    }
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title("BTCUSDT")
            .with_inner_size([1420., 880.])
            .with_min_inner_size([720., 480.]),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    eframe::run_native(
        "Wickstride",
        options,
        Box::new(|cc| Ok(Box::new(App::new(&cc.egui_ctx)))),
    )
    .map_err(|e| e.to_string())
}
fn infer(b: &[Bar]) -> i64 {
    b.windows(2)
        .map(|p| (p[1].t - p[0].t) / 60000)
        .min()
        .unwrap_or(1)
        .clamp(1, 43200)
}
#[derive(PartialEq, Clone, Copy, Default, Debug)]
enum Panel {
    #[default]
    Chart,
    Compare,
    Pine,
    Tester,
    Flow,
    Paper,
    Journal,
    Scanner,
    Lab,
    Alerts,
    Data,
    Settings,
}
type DownloadJob = Receiver<Result<(String, Vec<Bar>), String>>;
type ScriptJob = Receiver<Result<pine::Output, String>>;
struct App {
    spaces: spaces::Manager,
    linked: Option<linked::Draft>,
    pine_path: String,
    watch_script: bool,
    checked: Instant,
    contract: String,
    day: String,
    download: Option<DownloadJob>,
    review: Option<journal::Review>,
    scanner: lab::Scanner,
    comparison: compare::Desk,
    library: compare::Library,
    lab: Option<Result<engine::research::Lab, String>>,
    w: Workspace,
    db: Option<Store>,
    feed: Option<feed::Feed>,
    bars: Vec<Bar>,
    base: i64,
    flow: Flow,
    quotes: HashMap<String, (f64, f64, Vec<f64>)>,
    status: String,
    notice: String,
    view: [chart::View; 8],
    active: usize,
    driver: usize,
    markets: HashMap<String, panes::Market>,
    cross: Option<i64>,
    tool: usize,
    history: drawing::History,
    text: String,
    panel: Panel,
    replay: Option<usize>,
    hold_seek: bool,
    speed: f32,
    playing: bool,
    last_step: Instant,
    last_save: Instant,
    result: Option<pine::Output>,
    job: Option<ScriptJob>,
    script_on: bool,
    script_dirty: bool,
    ran: Instant,
    script_error: String,
    symbol: String,
    venue: Venue,
    path: String,
    filter: String,
    level: f64,
    quantity: f64,
    order: orders::Editor,
    query: String,
    search: bool,
}
impl App {
    fn new(ctx: &Context) -> Self {
        let mut fonts = FontDefinitions::default();
        fonts.font_data.insert(
            "studies".into(),
            FontData::from_static(include_bytes!("../../../assets/studies.otf")).into(),
        );
        for family in fonts.families.values_mut() {
            family.push("studies".into());
        }
        for path in [
            #[cfg(target_os = "windows")]
            "C:/Windows/Fonts/segoeui.ttf",
            #[cfg(target_os = "macos")]
            "/System/Library/Fonts/Supplemental/Arial.ttf",
            "/usr/share/fonts/truetype/adwaita/AdwaitaSans-Regular.ttf",
            "/usr/share/fonts/truetype/cantarell/Cantarell-Regular.ttf",
            "/usr/share/fonts/opentype/cantarell/Cantarell-Regular.otf",
            "/usr/share/fonts/cantarell/Cantarell-Regular.otf",
        ] {
            if let Ok(data) = std::fs::read(path) {
                fonts
                    .font_data
                    .insert("desktop".into(), FontData::from_owned(data).into());
                fonts
                    .families
                    .get_mut(&FontFamily::Proportional)
                    .unwrap()
                    .insert(0, "desktop".into());
                break;
            }
        }
        ctx.set_fonts(fonts);
        let db = Store::new();
        let notice = db
            .as_ref()
            .err()
            .map(|e| format!("Settings cannot be saved. {e}"))
            .unwrap_or_default();
        let db = db.ok();
        let w = db
            .as_ref()
            .and_then(|d| d.get::<Workspace>("workspace"))
            .filter(Workspace::validate)
            .unwrap_or_else(legacy::fresh);
        ctx.set_zoom_factor(w.scale);
        let mut app = Self {
            spaces: spaces::Manager::load(db.as_ref()),
            linked: None,
            pine_path: String::new(),
            watch_script: false,
            checked: Instant::now(),
            contract: "".into(),
            day: "".into(),
            download: None,
            review: None,
            scanner: Default::default(),
            comparison: Default::default(),
            library: compare::Library::load(db.as_ref()),
            lab: None,
            w,
            db,
            notice,
            feed: None,
            bars: vec![],
            flow: Flow::default(),
            base: 1,
            quotes: HashMap::new(),
            status: String::new(),
            view: Default::default(),
            active: 0,
            driver: 0,
            markets: HashMap::new(),
            cross: None,
            tool: 0,
            history: Default::default(),
            text: "Note".into(),
            panel: Panel::Chart,
            replay: None,
            hold_seek: false,
            speed: 2.,
            playing: false,
            last_step: Instant::now(),
            last_save: Instant::now(),
            result: None,
            job: None,
            script_on: false,
            script_dirty: false,
            ran: Instant::now(),
            script_error: String::new(),
            symbol: String::new(),
            venue: Venue::Demo,
            path: String::new(),
            filter: String::new(),
            level: 0.,
            quantity: 0.01,
            order: Default::default(),
            query: String::new(),
            search: false,
        };
        app.restore_workspace(ctx);
        app
    }
    fn connect(&mut self) {
        self.markets.clear();
        self.driver = 0;
        if self.w.pane_venue != self.w.venue {
            self.w.pane_symbols = Default::default();
            self.w.returns.clear();
            self.w.pane_venue = self.w.venue;
        }
        self.w.returns.retain(|s| *s != self.w.symbol);
        self.comparison = Default::default();
        self.order = Default::default();
        self.scanner = Default::default();
        self.lab = None;
        self.feed = None;
        self.flow = Flow::default();
        self.quotes.clear();
        self.playing = false;
        self.replay = None;
        self.cross = None;
        self.view = Default::default();
        self.result = None;
        self.job = None;
        self.script_dirty = true;
        self.history.selected = None;
        self.symbol = self.w.symbol.clone();
        self.venue = self.w.venue;
        self.base = self.venue.minutes();
        self.bars = self
            .db
            .as_ref()
            .and_then(|d| d.get(&format!("bars:{}", self.w.key())))
            .unwrap_or_default();
        match self.venue {
            Venue::Demo => {
                self.bars = engine::sample(&self.symbol, 3000);
                for s in &self.w.watch {
                    let b = engine::sample(s, 3000);
                    self.quotes.insert(
                        s.clone(),
                        (
                            b[2999].c,
                            b[1559].o,
                            b.iter()
                                .rev()
                                .take(300)
                                .step_by(6)
                                .map(|b| b.c)
                                .collect::<Vec<_>>()
                                .into_iter()
                                .rev()
                                .collect(),
                        ),
                    );
                }
                self.status = "Simulated prices".into();
            }
            Venue::File => {
                self.status = if self.w.symbol.starts_with("CME-") {
                    "Databento • Historical"
                } else {
                    "CSV • Historical"
                }
                .into();
                self.base = infer(&self.bars);
            }
            _ => {
                self.status = if self.bars.is_empty() {
                    "Connecting…"
                } else {
                    "Cached • Connecting…"
                }
                .into();
                self.feed = Some(if self.w.manual_refresh {
                    feed::once(self.venue, self.symbol.clone())
                } else {
                    feed::start(self.venue, self.symbol.clone(), Some(self.w.watch.clone()))
                });
            }
        }
        for m in &mut self.w.intervals {
            *m = (*m).max(self.base)
        }
        self.level = self.bars.last().map_or(0., |b| b.c);
    }
    fn save_workspace(&mut self) {
        self.capture_views();
        if let Some(db) = &self.db
            && let Err(e) = db.put("workspace", &self.w)
        {
            self.notice = e
        }
        self.last_save = Instant::now();
    }
    fn events(&mut self, ctx: &Context) {
        let Some(feed) = &self.feed else { return };
        let mut changed = false;
        let mut finished = false;
        for event in feed.rx.try_iter().take(2048) {
            match event {
                Tick::History(mut b) => {
                    self.bars.retain(|p| p.t < b[0].t);
                    self.bars.append(&mut b);
                    if self.bars.len() > 100000 {
                        self.bars.drain(..self.bars.len() - 100000);
                    }
                    if self.level == 0. {
                        self.level = self.bars.last().unwrap().c
                    }
                    self.flow = Flow::default();
                    changed = true;
                    if let Some(d) = &self.db
                        && let Err(e) = d.cache(&self.w.key(), &self.bars)
                    {
                        self.notice = e
                    }
                }
                Tick::Status(s) => {
                    finished = self.w.manual_refresh;
                    self.status = s;
                }
                Tick::Quote(s, p, o) => {
                    let v = self.quotes.entry(s).or_default();
                    v.0 = p;
                    v.1 = o;
                    v.2.push(p);
                    if v.2.len() > 60 {
                        v.2.remove(0);
                    }
                }
                Tick::Candle(b) => {
                    let old = self.bars.last().copied().unwrap_or(b);
                    if b.t < old.t || (b.t == old.t && b.v < old.v) {
                        continue;
                    }
                    if b.t == old.t {
                        self.bars.pop();
                    }
                    self.bars.push(b);
                    changed = true;
                    let key = self.w.key();
                    for a in &mut self.w.alerts {
                        if a.update(&key, old.c, b.c) {
                            self.notice = format!("{} crossed {}", self.w.symbol, price(a.price));
                            ctx.send_viewport_cmd(ViewportCommand::RequestUserAttention(
                                egui::UserAttentionType::Informational,
                            ));
                        }
                    }
                }
                Tick::Trade(p) => self.flow.trade(p),
                Tick::Book(d) => self.flow.snapshot(d),
            }
        }
        if finished {
            self.feed = None;
        }
        if changed && self.w.pane(self.active) == self.w.symbol {
            self.script_dirty = true;
        }
        ctx.request_repaint_after(Duration::from_millis(125));
    }
    fn visible(&self) -> &[Bar] {
        &self.bars[..self.replay.unwrap_or(self.bars.len()).min(self.bars.len())]
    }
    fn minutes(&self) -> i64 {
        self.w.intervals[self.active]
    }
    fn invalidate(&mut self) {
        self.lab = None;
        self.job = None;
        self.result = None;
        self.script_dirty = true;
        self.script_error.clear();
    }
    fn load_script(&mut self) {
        let path = std::path::Path::new(&self.pine_path);
        if path.extension().and_then(|x| x.to_str()) != Some("pine")
            || !path.is_file()
            || path.metadata().map_or(true, |m| m.len() > 128000)
        {
            self.watch_script = false;
            self.notice = "Select an existing .pine file up to 128 KB".into();
            return;
        }
        match std::fs::read_to_string(path) {
            Ok(s) => {
                if s != self.w.source || !self.script_on {
                    self.w.script = path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned();
                    self.w.source = s;
                    self.invalidate();
                    self.run()
                }
            }
            Err(e) => {
                self.notice = e.to_string();
                self.watch_script = false;
            }
        }
    }
    fn run(&mut self) {
        self.script_on = true;
        if self.pane_data(self.active).is_empty() {
            self.script_dirty = false;
            self.script_error = "Waiting for chart data".into();
            return;
        }
        self.script_dirty = false;
        self.script_error.clear();
        self.ran = Instant::now();
        let (tx, rx) = channel();
        self.job = Some(rx);
        let m = self.minutes();
        let b = aggregate(self.pane_data(self.active), m);
        let source = self.w.source.clone();
        let symbol = self.w.pane(self.active).to_owned();
        let closed = self.replay.is_some() || matches!(self.w.venue, Venue::Demo | Venue::File);
        std::thread::spawn(move || {
            let _ = tx.send(pine::run(&source, &b, &symbol, m, closed));
        });
    }
    fn seek(&mut self, n: usize) {
        if self.bars.is_empty() {
            return;
        }
        self.feed = None;
        let n = n.clamp(1, self.bars.len());
        if self.replay.is_none_or(|prev| prev > n) {
            self.order = Default::default();
            self.notice.clear();
        }
        self.replay = Some(n);
        self.status = "Replay".into();
        self.last_step = Instant::now();
        self.invalidate();
        self.match_replay(n);
        self.cross = None;
        for v in &mut self.view {
            v.offset = 0.;
        }
    }
    fn replay_toggle(&mut self) {
        if self.replay.is_some() {
            let desk = std::mem::take(&mut self.comparison);
            self.connect();
            self.comparison = desk;
        } else {
            let start = self
                .w
                .books
                .get(&format!("Replay / {}", self.w.key()))
                .and_then(|a| a.checkpoint())
                .map(|time| self.bars.partition_point(|b| b.t <= time).max(1))
                .unwrap_or(self.bars.len() * 2 / 3);
            self.seek(start)
        }
    }
    fn switch(&mut self, s: String) {
        self.active = 0;
        for name in self
            .w
            .returns
            .iter_mut()
            .chain(self.w.linked_draft.iter_mut())
            .chain(self.w.pane_symbols.iter_mut().flatten())
        {
            if *name == s {
                *name = self.w.symbol.clone();
            }
        }
        self.w.symbol = s;
        self.connect();
        self.panel = Panel::Chart
    }
    fn keyboard(&mut self, ctx: &Context) {
        if self.linked.is_some() || self.spaces.open {
            return;
        }
        if ctx.input(|i| i.modifiers.command && i.modifiers.shift && i.key_pressed(Key::E)) {
            self.panel = Panel::Pine;
            self.playing = false;
        }
        if self.panel == Panel::Pine
            && ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Enter))
        {
            self.run();
            return;
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.search = false;
            self.cancel_drawing();
            self.panel = Panel::Chart;
            self.playing = false
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::K)) {
            self.search = true;
            self.query.clear();
        }
        if ctx.wants_keyboard_input() {
            return;
        }
        if ctx.input(|i| i.key_pressed(Key::Delete)) && self.panel == Panel::Chart {
            self.delete_drawing();
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::Z)) {
            if ctx.input(|i| i.modifiers.shift) {
                self.redo()
            } else {
                self.undo()
            }
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::Comma)) {
            self.panel = Panel::Settings;
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::P)) {
            self.panel = if self.panel == Panel::Paper {
                Panel::Chart
            } else {
                Panel::Paper
            };
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::R)) {
            self.connect();
            return;
        }
        if ctx.input(|i| i.key_pressed(Key::PageUp)) {
            self.page(true);
        }
        if ctx.input(|i| i.key_pressed(Key::PageDown)) {
            self.page(false);
        }
        if ctx.input(|i| i.key_pressed(Key::R)) {
            self.replay_toggle()
        }
        if let Some(n) = self.replay {
            if ctx.input(|i| i.key_pressed(Key::Space)) {
                self.playing = !self.playing
            }
            if ctx.input(|i| i.key_pressed(Key::ArrowRight)) {
                self.seek(n + 1)
            }
            if ctx.input(|i| i.key_pressed(Key::ArrowLeft)) {
                self.seek(n.saturating_sub(1))
            }
        }
        if ctx.input(|i| i.key_pressed(Key::Home)) {
            self.reset_view()
        }
    }
    fn charts(&mut self, ui: &mut Ui, t: Theme) {
        let area = ui.available_rect_before_wrap();
        let geometry = layouts::arrange(self.w.layout, &self.w.cuts);
        let tiles = &geometry.tiles;
        let mut focus = None;
        let mut hover = None;
        let linked = self.linked_window();
        for (slot, &tile) in tiles.iter().enumerate() {
            let i = self.w.positions[slot];
            let r = arrange::rect(area, tile).shrink(1.);
            let m = self.w.intervals[i];
            let symbol = self.w.pane(i).to_owned();
            let primary = symbol == self.w.symbol;
            let b = aggregate(self.pane_data(i), m);
            let mut b = analysis::transform(&b, self.w.style);
            let selected = i == self.active;
            let key = format!("{:?} / {}", self.w.venue, symbol);
            let mut label = format!("{symbol}   ·   {}", interval(m));
            let status = self.pane_status(i);
            if !status.is_empty() {
                label.push_str(&format!("   ·   {status}"));
            }
            if i != self.driver
                && !b.is_empty()
                && let Some(window) = &linked
                && !window.apply(&b, m, &mut self.view[i])
            {
                b.clear();
                label.push_str("   ·   Outside history");
            }
            let mut view = std::mem::take(&mut self.view[i]);
            let chart = chart::Chart {
                data: &b,
                returns: if i == 0 { self.chart_returns() } else { None },
                label,
                id: &key,
                style: self.w.style,
                overlay: &self.w.overlay,
                study: &self.w.study,
                volume: self.w.volume,
                profile: self.w.profile,
                script: if selected && self.w.style != Style::Renko {
                    self.result.as_ref()
                } else {
                    None
                },
                account: if primary
                    && (self.replay.is_some()
                        || matches!(self.panel, Panel::Paper | Panel::Journal))
                {
                    let mode = if self.replay.is_some() {
                        "Replay"
                    } else {
                        "Paper"
                    };
                    self.w.books.get(&format!("{mode} / {key}")).filter(|a| {
                        a.checkpoint()
                            .zip(self.visible().last())
                            .is_some_and(|(stamp, bar)| stamp <= bar.t)
                    })
                } else {
                    None
                },
                drawings: if self.w.hide_drawings {
                    &[]
                } else {
                    &self.w.drawings
                },
                selected: self.history.selected,
                snap: self.w.snap,
                ink: self.w.ink,
                tool: self.tool,
                text: &self.text,
                active: selected,
                single: tiles.len() == 1,
                cross: self.cross,
                alert: self
                    .w
                    .alerts
                    .iter()
                    .find(|a| primary && a.symbol == key && !a.triggered)
                    .map(|a| a.price),
            };
            let reply = chart.show(ui, r, i, &mut view, t);
            self.view[i] = view;
            if reply.navigated && self.w.sync_time {
                self.driver = i;
                ui.ctx().request_repaint();
            }
            if reply.clicked || reply.navigated {
                focus = Some(i)
            }
            if reply.clicked && self.tool == 0 {
                self.history.selected = reply.selected;
            }
            if let Some(d) = reply.drawing {
                self.history
                    .change(&mut self.w.drawings, reply.replaced, Some(d));
                self.tool = 0;
                ui.ctx().request_repaint();
            }
            if let Some(v) = reply.level {
                if primary {
                    self.level = v;
                    self.panel = Panel::Alerts;
                } else {
                    self.notice = format!("Open {symbol} in chart 1 to create price alerts.");
                }
            }
            hover = hover.or(reply.cross);
        }
        self.w.handles(ui, area, &geometry, t);
        if hover != self.cross {
            self.cross = hover;
            ui.ctx().request_repaint()
        }
        if let Some(i) = focus.filter(|i| *i != self.active) {
            self.active = i;
            self.invalidate()
        }
    }
}
fn interval(m: i64) -> String {
    if m % 1440 == 0 {
        format!("{}D", m / 1440)
    } else if m % 60 == 0 {
        format!("{}h", m / 60)
    } else {
        format!("{m}m")
    }
}
impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        let dark = match self.w.mode {
            1 => false,
            2 => true,
            _ => ctx.system_theme() != Some(egui::Theme::Light),
        };
        if ctx.style().visuals.dark_mode != dark {
            ctx.set_visuals(if dark {
                Visuals::dark()
            } else {
                Visuals::light()
            })
        }
        let t = Theme::new(dark, self.w.contrast);
        t.apply(ctx);
        if ctx.input(|i| {
            i.pointer.primary_pressed()
                || i.events
                    .iter()
                    .any(|e| matches!(e, Event::Key { pressed: true, .. }))
        }) {
            self.hold_seek = false;
        }
        self.events(ctx);
        self.market_events(ctx);
        if self.watch_script {
            ctx.request_repaint_after(Duration::from_secs(1));
            if self.checked.elapsed().as_secs() >= 1 {
                self.load_script();
                self.checked = Instant::now()
            }
        }

        if let Some(rx) = &self.download {
            ctx.request_repaint_after(Duration::from_millis(200));
            if let Ok(r) = rx.try_recv() {
                self.download = None;
                match r {
                    Err(e) => self.notice = e,
                    Ok((name, bars)) => {
                        self.w.venue = Venue::File;
                        self.w.symbol = name;
                        self.w.intervals = Workspace::default().intervals;
                        if let Some(db) = &self.db
                            && let Err(e) = db.cache(&self.w.key(), &bars)
                        {
                            self.notice = e
                        }
                        self.connect();
                        self.bars = bars;
                        self.status = "Databento • Historical".into();
                        self.panel = Panel::Chart;
                    }
                }
            }
        }
        self.keyboard(ctx);
        if self.playing
            && let Some(n) = self.replay
        {
            if self.last_step.elapsed().as_secs_f32() >= 1. / self.speed
                && (!self.script_on || (self.job.is_none() && !self.script_dirty))
            {
                if n < self.bars.len() {
                    self.seek(n + 1)
                } else {
                    self.playing = false
                }
            }
            ctx.request_repaint_after(Duration::from_millis(30));
        }
        if let Some(job) = &self.job {
            if let Ok(res) = job.try_recv() {
                self.job = None;
                match res {
                    Ok(r) => self.result = Some(r),
                    Err(e) => {
                        self.result = None;
                        self.script_error = e
                    }
                }
            }
            ctx.request_repaint_after(Duration::from_millis(40));
        }
        if self.script_on && self.job.is_none() && self.script_dirty {
            if self.ran.elapsed().as_millis() > 250 {
                self.run()
            } else {
                ctx.request_repaint_after(Duration::from_millis(100))
            }
        }
        self.toolbar(ctx, t);
        if self.w.sidebar && ctx.screen_rect().width() > 780. {
            self.sidebar(ctx, t)
        }
        if self.panel == Panel::Compare {
            CentralPanel::default()
                .frame(Frame::NONE.fill(t.bg).inner_margin(16))
                .show(ctx, |ui| self.compare_panel(ui, t));
        } else {
            if self.panel != Panel::Chart {
                self.bottom(ctx, t)
            }
            if !self.w.markets_view && ctx.screen_rect().width() > 610. {
                self.rail(ctx, t)
            }
            CentralPanel::default()
                .frame(Frame::NONE.fill(t.grid))
                .show(ctx, |ui| self.charts(ui, t));
        }
        self.palette(ctx);
        self.linked_dialog(ctx, t);
        self.workspace_dialog(ctx, t);
        self.review_window(ctx, t);
        if self.last_save.elapsed().as_secs() >= 5 {
            self.save_workspace()
        }
        ctx.request_repaint_after(Duration::from_secs(5));
    }
    fn on_exit(&mut self) {
        self.save_workspace()
    }
}
