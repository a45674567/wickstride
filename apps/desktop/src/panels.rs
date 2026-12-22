use super::*;
use crate::theme::{Theme, spark};
use engine::Alert;
const PANELS: [(Panel, &str); 12] = [
    (Panel::Chart, "Chart"),
    (Panel::Compare, "Compare"),
    (Panel::Flow, "Order flow"),
    (Panel::Pine, "Pine editor"),
    (Panel::Tester, "Strategy tester"),
    (Panel::Paper, "Paper trading"),
    (Panel::Journal, "Journal"),
    (Panel::Alerts, "Alerts"),
    (Panel::Scanner, "Screener"),
    (Panel::Lab, "Research"),
    (Panel::Data, "Data"),
    (Panel::Settings, "Settings"),
];

fn group(ui: &mut Ui, label: impl Into<WidgetText>, inner: impl FnOnce(&mut Ui)) {
    ui.menu_button(label, |ui| {
        ui.set_min_width(145.);
        inner(ui);
    });
}
fn choice(ui: &mut Ui, label: &str, on: bool) -> bool {
    let clicked = ui.selectable_label(on, label).clicked();
    if clicked {
        ui.close_menu()
    }
    clicked
}
impl App {
    pub fn toolbar(&mut self, ctx: &Context, t: Theme) {
        ctx.send_viewport_cmd(ViewportCommand::Title(format!(
            "{} — {} — Wickstride",
            self.w.symbol, self.spaces.name
        )));
        let target = if self.panel == Panel::Compare {
            0
        } else {
            self.active
        };
        let ticker = self.w.pane(target).to_owned();
        TopBottomPanel::top("toolbar")
            .frame(
                Frame::NONE
                    .fill(t.panel)
                    .inner_margin(Margin::symmetric(12, 8)),
            )
            .show(ctx, |ui| {
                let compact = ui.available_width() < 1060.;
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .button(RichText::new(format!("{ticker}  ")).strong().size(15.))
                        .on_hover_text("Find a symbol or command  ·  Ctrl / Cmd K")
                        .clicked()
                    {
                        self.search = true;
                        self.query.clear()
                    }
                    if !compact && let Some(bar) = self.pane_data(target).last() {
                        ui.label(RichText::new(price(bar.c)).monospace().size(15.).strong());
                    }
                    ui.separator();
                    let interval0 = self.minutes();
                    if ctx.screen_rect().width() > 1040. {
                        for m in [1, 5, 15, 60] {
                            if self.base <= m {
                                ui.selectable_value(
                                    &mut self.w.intervals[self.active],
                                    m,
                                    interval(m),
                                );
                            }
                        }
                    }
                    group(
                        ui,
                        if ctx.screen_rect().width() > 1040.
                            && [1, 5, 15, 60].contains(&self.minutes())
                        {
                            "More".into()
                        } else {
                            interval(self.minutes()).to_string()
                        },
                        |ui| {
                            for m in [1, 3, 5, 10, 15, 30, 60, 120, 240, 360, 720, 1440, 10080] {
                                if m >= self.base && choice(ui, &interval(m), self.minutes() == m) {
                                    self.w.intervals[self.active] = m
                                }
                            }
                            ui.add(
                                DragValue::new(&mut self.w.intervals[self.active])
                                    .range(self.base..=43200)
                                    .suffix(" min"),
                            );
                        },
                    );
                    if self.minutes() != interval0 {
                        if self.w.link_intervals {
                            self.w.intervals = [self.minutes(); 8];
                        }
                        self.view[self.active].offset = 0.;
                        if self.w.sync_time && self.driver == self.active {
                            self.driver = if self.active == 0 && self.w.layout != 0 {
                                1
                            } else {
                                0
                            };
                        }
                        self.invalidate();
                    }
                    if self.panel != Panel::Compare {
                        group(ui, format!("{:?}", self.w.style), |ui| {
                            for s in analysis::STYLES {
                                if choice(ui, &format!("{s:?}"), self.w.style == s) {
                                    self.w.style = s
                                }
                            }
                        });
                        group(ui, "Indicators", |ui| {
                            ui.label(RichText::new("Price overlay").color(t.muted));
                            for name in ["None", "EMA", "MA", "EMA 20", "SMA 50", "BOLL"] {
                                ui.selectable_value(&mut self.w.overlay, name.into(), name);
                            }
                            ui.separator();
                            ui.checkbox(&mut self.w.volume, "Volume");
                            ui.checkbox(&mut self.w.profile, "Volume profile");
                            ui.separator();
                            ui.label(RichText::new("Lower panel").color(t.muted));
                            for name in ["None", "RSI", "MACD", "KDJ", "VOL", "AMO"] {
                                ui.selectable_value(&mut self.w.study, name.into(), name);
                            }
                            if ui.button("Browse Pine studies").clicked() {
                                self.panel = Panel::Pine;
                                ui.close_menu()
                            }
                        });
                        group(ui, "Layout", |ui| {
                            if ui.button("Linked charts and returns…").clicked() {
                                self.open_linked();
                                ui.close_menu();
                            }
                            ui.label("Choose a layout");
                            ScrollArea::vertical().max_height(410.).show(ui, |ui| {
                                for n in 1..=8 {
                                    ui.label(
                                        RichText::new(format!(
                                            "{n} chart{}",
                                            if n == 1 { "" } else { "s" }
                                        ))
                                        .color(t.muted),
                                    );
                                    ui.set_max_width(275.);
                                    ui.horizontal_wrapped(|ui| {
                                        for i in 0..42 {
                                            let parts = layouts::tiles(i);
                                            if parts.len() != n {
                                                continue;
                                            }
                                            let (r, resp) = ui.allocate_exact_size(
                                                vec2(45., 30.),
                                                Sense::click(),
                                            );
                                            for [x, y, w, h] in parts {
                                                ui.painter().rect_filled(
                                                    Rect::from_min_size(
                                                        r.min + vec2(x * r.width(), y * r.height()),
                                                        vec2(w * r.width(), h * r.height()),
                                                    )
                                                    .shrink(1.),
                                                    2,
                                                    if self.w.layout == i || resp.hovered() {
                                                        t.accent
                                                    } else {
                                                        t.muted
                                                    },
                                                );
                                            }
                                            if resp.on_hover_text(layouts::PRESETS[i].0).clicked() {
                                                self.w.set_layout(i);
                                                self.active = 0;
                                                self.driver = 0;
                                                self.invalidate();
                                                ui.close_menu();
                                            }
                                        }
                                    });
                                }
                            });
                        });
                    }
                    ui.separator();
                    if ui
                        .selectable_label(self.replay.is_some(), "Replay")
                        .on_hover_text("Toggle bar replay  ·  R")
                        .clicked()
                    {
                        self.replay_toggle()
                    }
                    if ctx.screen_rect().width() > 780.
                        && ui.selectable_label(self.w.sidebar, "Watchlist").clicked()
                    {
                        self.w.sidebar = !self.w.sidebar;
                    }
                    group(ui, if compact { "Menu" } else { "Workspace" }, |ui| {
                        if ui
                            .checkbox(&mut self.w.markets_view, "Markets view")
                            .changed()
                        {
                            self.panel = Panel::Chart;
                            ui.close_menu();
                        }
                        ui.separator();
                        for (p, s) in PANELS {
                            if choice(ui, s, self.panel == p) {
                                self.panel = p
                            }
                        }
                        ui.separator();
                        ui.label(RichText::new(&self.spaces.name).strong());
                        if ui.button("Manage workspaces…").clicked() {
                            self.spaces.open = true;
                            self.playing = false;
                            ui.close_menu();
                        }
                        if ui.button("Save workspace").clicked() {
                            self.save_workspace();
                            ui.close_menu()
                        }
                    });
                });
                ui.add_space(2.);
                ui.horizontal_wrapped(|ui| {
                    let quick = [PANELS[0], PANELS[1], PANELS[5], PANELS[6]];
                    let markets = [PANELS[0], PANELS[3], PANELS[10]];
                    let views = if self.w.markets_view {
                        &markets[..]
                    } else if compact {
                        &quick[..]
                    } else {
                        &PANELS[..10]
                    };
                    for (i, (p, s)) in views.iter().enumerate() {
                        if i == 5 || i == 8 {
                            ui.separator();
                        }
                        let selected = self.panel == *p;
                        let label = if selected {
                            RichText::new(*s).strong().color(t.accent)
                        } else {
                            RichText::new(*s)
                        };
                        if ui.selectable_label(selected, label).clicked() {
                            self.panel = if selected { Panel::Chart } else { *p }
                        }
                    }
                    if self.w.markets_view {
                        if ui.button("Linked charts…").clicked() {
                            self.open_linked();
                        }
                        if ui.button("Full workspace").clicked() {
                            self.w.markets_view = false;
                        }
                    }
                    if self.panel != Panel::Compare && !self.w.markets_view {
                        self.drawing_menu(ui);
                    }
                    let status = if self.w.layout != 0 && self.panel != Panel::Compare {
                        format!(
                            "{:?}   ·   {}   ·   {}",
                            self.w.venue, self.w.symbol, self.status
                        )
                    } else {
                        format!("{:?}   ·   {}", self.w.venue, self.status)
                    };
                    let text = RichText::new(&status).color(if self.status == "Streaming" {
                        t.up
                    } else {
                        t.muted
                    });
                    let width = (ui.available_size_before_wrap().x - 1.).max(100.);
                    ui.allocate_ui_with_layout(
                        vec2(width, 32.),
                        Layout::right_to_left(Align::Center),
                        |ui| {
                            if ui
                                .add(Button::new(text).frame(false).truncate())
                                .on_hover_text(format!("{status}\nChoose a data source"))
                                .clicked()
                            {
                                self.panel = Panel::Data
                            }
                        },
                    );
                });
                if self.w.markets_view {
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Refresh").clicked() {
                            self.connect();
                        }
                        for count in [50, 100, 200] {
                            if ui
                                .selectable_label(
                                    self.view[self.active].count == count as f32,
                                    format!("{count} bars"),
                                )
                                .clicked()
                            {
                                self.view[self.active].count = count as f32;
                                self.driver = self.active;
                            }
                        }
                        if ui.button("Earlier").clicked() {
                            self.page(true);
                        }
                        if ui.button("Later").clicked() {
                            self.page(false);
                        }
                        if ui.button("Latest").clicked() {
                            self.reset_view();
                        }
                    });
                }
                if !self.w.returns.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(t.muted, "Compare returns");
                        for peer in self.w.returns.clone() {
                            if ui
                                .button(format!("{peer}  ×"))
                                .on_hover_text("Remove this comparison")
                                .clicked()
                            {
                                self.w.returns.retain(|s| *s != peer);
                            }
                        }
                        if matches!(self.w.style, Style::Renko | Style::Heikin) {
                            ui.label("Use untransformed prices to see comparisons.");
                        }
                    });
                }
                self.pane_controls(ui, t);
                if let Some(mut n) = self.replay {
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .button(if self.playing { "Pause" } else { "Play" })
                            .clicked()
                        {
                            self.playing = !self.playing
                        }
                        if ui.button("Previous").clicked() {
                            n = n.saturating_sub(1)
                        }
                        if ui.button("Next").clicked() {
                            n += 1
                        }
                        ui.add(Slider::new(&mut n, 1..=self.bars.len()).text("bar"));
                        ui.add(
                            DragValue::new(&mut self.speed)
                                .range(0.25..=30.)
                                .speed(0.25)
                                .suffix(" bars/s"),
                        );
                        if !self.hold_seek && Some(n) != self.replay {
                            self.seek(n)
                        }
                        if ui.button("Exit replay").clicked() {
                            self.replay_toggle()
                        }
                    });
                }
                if self.panel != Panel::Compare {
                    self.drawing_controls(ui, t);
                }
                if !self.notice.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(t.amber, &self.notice);
                        if ui.button("Dismiss").clicked() {
                            self.notice.clear()
                        }
                    });
                }
                if self.script_on {
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(
                            t.accent,
                            format!(
                                "Pine   /   {}   /   {}",
                                self.w.pane(self.active),
                                self.w.script
                            ),
                        );
                        if !self.script_error.is_empty() {
                            ui.colored_label(t.down, &self.script_error);
                        }
                        if self.w.style == Style::Renko {
                            ui.label("Script uses time bars. Switch styles to see plots.");
                        }
                        if let Some(out) = &self.result {
                            for w in &out.warnings {
                                ui.colored_label(t.amber, w);
                            }
                        }
                        if ui.button("Remove").clicked() {
                            self.watch_script = false;
                            self.script_on = false;
                            self.invalidate()
                        }
                    });
                }
            });
    }
    pub fn sidebar(&mut self, ctx: &Context, t: Theme) {
        SidePanel::right("watch")
            .default_width(282.)
            .width_range(245.0..=460.)
            .frame(Frame::NONE.fill(t.panel).inner_margin(16))
            .show(ctx, |ui| {
                ScrollArea::vertical().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Watchlist").size(17.).strong());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.button("+").on_hover_text("Add symbol").clicked() {
                                self.search = true;
                                self.query.clear()
                            }
                        });
                    });
                    ui.add_space(6.);
                    ui.add(
                        TextEdit::singleline(&mut self.filter)
                            .hint_text("Search watchlist")
                            .desired_width(f32::INFINITY),
                    );
                    ui.add_space(4.);
                    let (h, _) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 18.), Sense::hover());
                    let label = |x: f32, align: Align2, txt: &str| {
                        ui.painter().text(
                            pos2(x, h.center().y),
                            align,
                            txt,
                            FontId::proportional(12.),
                            t.muted,
                        );
                    };
                    label(h.left() + 7., Align2::LEFT_CENTER, "Symbol");
                    label(h.right() - 72., Align2::RIGHT_CENTER, "Last");
                    label(h.right() - 7., Align2::RIGHT_CENTER, "24h");
                    let mut remove = None;
                    for s in self.w.watch.clone() {
                        if !s.contains(&self.filter.to_uppercase()) {
                            continue;
                        }
                        let (r, resp) =
                            ui.allocate_exact_size(vec2(ui.available_width(), 39.), Sense::click());
                        let p = ui.painter();
                        let active = s
                            == self.w.pane(if self.panel == Panel::Compare {
                                0
                            } else {
                                self.active
                            });
                        resp.widget_info(|| {
                            WidgetInfo::selected(
                                WidgetType::SelectableLabel,
                                true,
                                active,
                                s.clone(),
                            )
                        });
                        if active || resp.hovered() || resp.has_focus() {
                            p.rect_filled(
                                r,
                                7,
                                if active {
                                    t.accent.gamma_multiply(0.16)
                                } else {
                                    t.raised
                                },
                            );
                        }
                        p.text(
                            r.left_center() + vec2(7., 0.),
                            Align2::LEFT_CENTER,
                            s.trim_end_matches("USDT"),
                            FontId::proportional(14.),
                            if active { t.accent } else { t.text },
                        );
                        if let Some((v, o, points)) = self
                            .quotes
                            .get(&s)
                            .filter(|v| v.1 > 0. && self.replay.is_none())
                        {
                            let change = (v / o - 1.) * 100.;
                            let color = t.direction(change >= 0.);
                            spark(
                                p,
                                Rect::from_min_size(
                                    r.left_center() + vec2(49., -10.),
                                    vec2((r.width() - 209.).max(0.), 20.),
                                ),
                                points,
                                color,
                            );
                            p.text(
                                r.right_center() - vec2(72., 0.),
                                Align2::RIGHT_CENTER,
                                price(*v),
                                FontId::monospace(12.),
                                t.text,
                            );
                            p.text(
                                r.right_center() - vec2(7., 0.),
                                Align2::RIGHT_CENTER,
                                format!("{change:+.2}%"),
                                FontId::monospace(12.),
                                color,
                            );
                        } else {
                            p.text(
                                r.right_center() - vec2(8., 0.),
                                Align2::RIGHT_CENTER,
                                "—",
                                FontId::proportional(14.),
                                t.muted,
                            );
                        }
                        if resp.clicked() {
                            self.change_symbol(s.clone())
                        }
                        resp.context_menu(|ui| {
                            if self.w.venue != Venue::File
                                && s != self.w.symbol
                                && ui.button("Compare with chart").clicked()
                            {
                                self.panel = Panel::Compare;
                                self.comparison.add(self.w.venue, &self.w.symbol, s.clone());
                                ui.close_menu();
                            }
                            if ui.button("Remove from watchlist").clicked() {
                                remove = Some(s.clone());
                                ui.close_menu();
                            }
                        });
                    }
                    if let Some(s) = remove {
                        self.w.watch.retain(|x| x != &s)
                    }
                    ui.add_space(8.);
                    ui.separator();
                    ui.add_space(8.);
                    let data = self.visible();
                    if let Some(b) = data.last() {
                        ui.label(RichText::new(&self.w.symbol).strong().size(15.));
                        ui.label(RichText::new(price(b.c)).size(26.).strong());
                        ui.label(
                            RichText::new(format!("{} UTC", when(b.t, "%d %b %Y  %H:%M")))
                                .color(t.muted),
                        );
                        ui.add_space(8.);
                        let win = &data[data.len().saturating_sub(1440)..];
                        let lo = win.iter().map(|b| b.l).fold(f64::INFINITY, f64::min);
                        let hi = win.iter().map(|b| b.h).fold(f64::NEG_INFINITY, f64::max);
                        let delta = b.c - win[0].o;
                        ui.colored_label(
                            t.direction(delta >= 0.),
                            format!(
                                "{delta:+.4}    {:+.2}%",
                                delta / win[0].o.abs().max(1e-10) * 100.
                            ),
                        );
                        ui.label(
                            RichText::new(format!("Range   ·   {} source bars", win.len()))
                                .color(t.muted),
                        );
                        let (r, _) =
                            ui.allocate_exact_size(vec2(ui.available_width(), 12.), Sense::hover());
                        ui.painter()
                            .rect_filled(r.shrink2(vec2(0., 4.)), 2, t.raised);
                        let k = ((b.c - lo) / (hi - lo).max(1e-12)) as f32;
                        ui.painter().circle_filled(
                            r.left_center() + vec2(k * r.width(), 0.),
                            5.,
                            t.accent,
                        );
                        ui.horizontal(|ui| {
                            ui.monospace(price(lo));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.monospace(price(hi));
                            });
                        });
                        ui.add_space(12.);
                        let last = b.c;
                        if ui
                            .add_sized(
                                [ui.available_width(), 31.],
                                Button::new("Create price alert"),
                            )
                            .clicked()
                        {
                            self.level = last;
                            self.panel = Panel::Alerts
                        }
                        ui.add_space(6.);
                        ui.label(RichText::new("Notes").strong());
                        let key = self.w.key();
                        ui.add(
                            TextEdit::multiline(self.w.notes.entry(key).or_default())
                                .hint_text("Add a note for this symbol")
                                .desired_rows(3)
                                .desired_width(f32::INFINITY),
                        );
                    }
                });
            });
    }
    pub fn rail(&mut self, ctx: &Context, t: Theme) {
        SidePanel::left("drawing")
            .exact_width(47.)
            .resizable(false)
            .frame(
                Frame::NONE
                    .fill(t.panel)
                    .inner_margin(Margin::symmetric(6, 10)),
            )
            .show(ctx, |ui| {
                ScrollArea::vertical()
                    .scroll_bar_visibility(scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 3.;
                        for i in 0..20 {
                            if [1, 7, 11, 16, 18].contains(&i) {
                                ui.separator();
                            }
                            let name = chart::TOOLS.get(i).copied().unwrap_or(if i == 18 {
                                "Undo"
                            } else {
                                "Redo"
                            });
                            let (r, resp) = ui.allocate_exact_size(vec2(35., 29.), Sense::click());
                            let p = ui.painter();
                            let active = self.tool == i;
                            resp.widget_info(|| {
                                WidgetInfo::selected(
                                    WidgetType::SelectableLabel,
                                    true,
                                    active,
                                    name,
                                )
                            });
                            if active || resp.hovered() || resp.has_focus() {
                                p.rect_filled(
                                    r,
                                    7,
                                    if active {
                                        t.accent.gamma_multiply(0.20)
                                    } else {
                                        t.raised
                                    },
                                );
                            }
                            let c = if active { t.accent } else { t.text };
                            let stroke = Stroke::new(1.4_f32, c);
                            let pt = |x, y| r.center() + vec2(x, y);
                            let line = |a, b| {
                                p.line_segment([a, b], stroke);
                            };
                            let path = |v: Vec<(f32, f32)>| {
                                p.add(Shape::line(
                                    v.into_iter().map(|(x, y)| pt(x, y)).collect(),
                                    stroke,
                                ));
                            };
                            let dot = |a| {
                                p.circle_filled(a, 2.1, c);
                            };
                            match i {
                                0 => {
                                    line(pt(0., -9.), pt(0., 9.));
                                    line(pt(-9., 0.), pt(9., 0.));
                                    p.circle_stroke(r.center(), 5., stroke);
                                }
                                1 | 2 => {
                                    line(pt(-7., 6.), pt(7., -6.));
                                    dot(pt(-7., 6.));
                                    if i == 1 {
                                        dot(pt(7., -6.))
                                    } else {
                                        path(vec![(1., -6.), (7., -6.), (7., 0.)]);
                                    }
                                }
                                3 | 5 => {
                                    line(pt(-8., 0.), pt(8., 0.));
                                    dot(pt(if i == 3 { 0. } else { -8. }, 0.))
                                }
                                4 => {
                                    line(pt(0., -8.), pt(0., 8.));
                                    dot(r.center())
                                }
                                6 => {
                                    for d in [-4., 4.] {
                                        line(pt(-8., 4. + d), pt(8., -4. + d));
                                    }
                                }
                                7 => {
                                    p.rect_stroke(
                                        Rect::from_center_size(r.center(), vec2(15., 12.)),
                                        2,
                                        stroke,
                                        StrokeKind::Inside,
                                    );
                                    dot(pt(-7., -6.));
                                    dot(pt(7., 6.));
                                }
                                8 => {
                                    for d in [-7., -2., 1., 7.] {
                                        line(pt(-8., d), pt(8., d))
                                    }
                                }
                                9 => {
                                    path(vec![
                                        (-8., 6.),
                                        (-5., 1.),
                                        (-2., -1.),
                                        (3., 1.),
                                        (6., -1.),
                                        (8., -6.),
                                    ]);
                                    dot(pt(-8., 6.))
                                }
                                10 | 12 | 13 => {
                                    for d in [-1., 1.] {
                                        if i == 10 || i == 12 && d < 0. || i == 13 && d > 0. {
                                            p.arrow(pt(0., -8. * d), vec2(0., 16. * d), stroke);
                                        }
                                    }
                                }
                                11 => {
                                    p.text(
                                        r.center(),
                                        Align2::CENTER_CENTER,
                                        "T",
                                        FontId::proportional(18.),
                                        c,
                                    );
                                }
                                14 => {
                                    path(vec![
                                        (-8., -6.),
                                        (8., -6.),
                                        (8., 4.),
                                        (0., 4.),
                                        (-5., 8.),
                                        (-5., 4.),
                                        (-8., 4.),
                                        (-8., -6.),
                                    ]);
                                }
                                15 => {
                                    path(vec![
                                        (-8., 7.),
                                        (-6., 2.),
                                        (4., -8.),
                                        (8., -4.),
                                        (-2., 6.),
                                        (-8., 7.),
                                    ]);
                                }
                                16 | 17 => {
                                    let d = if i == 16 { 1. } else { -1. };
                                    line(pt(-8., -7. * d), pt(8., -7. * d));
                                    line(pt(-8., 3. * d), pt(8., 3. * d));
                                    line(pt(-8., 7. * d), pt(8., 7. * d));
                                    p.arrow(pt(0., 3. * d), vec2(0., -10. * d), stroke);
                                }
                                _ => {
                                    let d = if i == 18 { 1. } else { -1. };
                                    path(vec![
                                        (7. * d, 6.),
                                        (7. * d, 0.),
                                        (5. * d, -3.),
                                        (-7. * d, -3.),
                                    ]);
                                    path(vec![(-2. * d, -8.), (-7. * d, -3.), (-2. * d, 2.)]);
                                }
                            }
                            if resp.on_hover_text(name).clicked() {
                                match i {
                                    18 => self.undo(),
                                    19 => self.redo(),
                                    _ => {
                                        self.cancel_drawing();
                                        self.tool = i;
                                        self.w.hide_drawings = false;
                                    }
                                }
                            }
                        }
                    });
            });
    }
    pub fn palette(&mut self, ctx: &Context) {
        if !self.search {
            return;
        }
        let mut open = true;
        Window::new("Symbols and commands")
            .anchor(Align2::CENTER_TOP, vec2(0., 85.))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                let r = ui.add(
                    TextEdit::singleline(&mut self.query)
                        .hint_text("Symbol or command")
                        .desired_width(370.),
                );
                r.request_focus();
                let q = self.query.trim().to_uppercase();
                let mut hit = ui.input(|i| i.key_pressed(Key::Enter));
                for (p, label) in PANELS {
                    if label.to_uppercase().contains(&q)
                        && (ui.selectable_label(false, label).clicked() || (hit && !q.is_empty()))
                    {
                        self.panel = p;
                        self.search = false;
                        hit = false
                    }
                }
                ui.separator();
                let mut names = self.w.watch.clone();
                if !q.is_empty()
                    && !names.contains(&q)
                    && q.len() <= 22
                    && q.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"/._-".contains(&b))
                {
                    names.insert(0, q.clone())
                }
                for s in names.iter().filter(|s| s.contains(&q)).take(10) {
                    if ui.selectable_label(false, s).clicked() || hit {
                        if !self.w.watch.contains(s) && self.w.watch.len() < 100 {
                            self.w.watch.push(s.clone())
                        }
                        self.change_symbol(s.clone());
                        self.search = false;
                        break;
                    }
                }
            });
        self.search &= open;
    }
}

impl App {
    pub fn bottom(&mut self, ctx: &Context, t: Theme) {
        TopBottomPanel::bottom("desk")
            .default_height(304.)
            .height_range(
                120.0
                    ..=(ctx.available_rect().height() - 138.)
                        .clamp(125., (ctx.screen_rect().height() * 0.66).max(125.)),
            )
            .resizable(true)
            .frame(
                Frame::NONE
                    .fill(t.panel)
                    .inner_margin(Margin::symmetric(15, 10)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(PANELS.iter().find(|x| x.0 == self.panel).unwrap().1)
                            .strong()
                            .size(15.),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Close").clicked() {
                            self.panel = Panel::Chart
                        }
                    });
                });
                ui.separator();
                ScrollArea::vertical()
                    .id_salt(format!("{:?}", self.panel))
                    .show(ui, |ui| match self.panel {
                        Panel::Lab => self.lab(ui, t),
                        Panel::Scanner => self.scanner(ui, t),
                        Panel::Data => self.data_panel(ui, t),
                        Panel::Settings => self.settings(ui),
                        Panel::Pine | Panel::Tester => self.research(ui, t),
                        Panel::Paper | Panel::Journal => self.paper(ui, t),
                        Panel::Alerts => self.alerts(ui, t),
                        Panel::Flow => self.orderflow(ui, t),
                        _ => {}
                    });
            });
    }
    fn data_panel(&mut self, ui: &mut Ui, t: Theme) {
        ui.horizontal_wrapped(|ui| {
            ui.label("Source");
            ComboBox::from_id_salt("venue")
                .selected_text(format!("{:?}", self.venue))
                .show_ui(ui, |ui| {
                    for v in [
                        Venue::Demo,
                        Venue::Binance,
                        Venue::Futures,
                        Venue::Bybit,
                        Venue::Kraken,
                        Venue::Frankfurter,
                        Venue::Alpaca,
                        Venue::TwelveData,
                    ] {
                        if ui
                            .selectable_value(&mut self.venue, v, format!("{v:?}"))
                            .clicked()
                        {
                            self.symbol = self.venue.sample().into()
                        }
                    }
                });
            ui.label("Symbol");
            ui.add(TextEdit::singleline(&mut self.symbol).desired_width(130.));
            if ui
                .add_enabled(
                    self.venue != Venue::File && !self.symbol.is_empty(),
                    Button::new("Load chart"),
                )
                .clicked()
            {
                self.active = 0;
                self.w.symbol = self.symbol.trim().to_uppercase();
                self.w.venue = self.venue;
                self.w.intervals = if self.w.link_intervals {
                    [5; 8]
                } else {
                    Workspace::default().intervals
                };
                self.w.style = if self.venue == Venue::Frankfurter {
                    Style::Line
                } else {
                    Style::Candles
                };
                self.connect();
                self.panel = Panel::Chart;
            }
        });
        if ui
            .checkbox(
                &mut self.w.manual_refresh,
                "Manual snapshots only · stops streaming, order flow and live alerts",
            )
            .changed()
        {
            self.connect();
        }
        ui.colored_label(t.muted,match self.venue{
 Venue::Demo=>"Offline simulation. All symbols use generated prices.",
 Venue::Binance=>"Binance spot. Public one-minute bars, trades and top 20 depth levels. No key required.",
 Venue::Frankfurter=>"Daily FX reference rates without intraday OHLC or volume. Enter a pair such as EURUSD.",
 Venue::TwelveData=>"Stocks or FX. Set TWELVE_DATA_API_KEY in the environment before starting.",
 Venue::Alpaca=>"US equities on IEX. Set APCA_API_KEY_ID and APCA_API_SECRET_KEY before starting.",
 Venue::Futures=>"Binance USD-M futures. Public snapshots refresh every 30 seconds.",
 Venue::File=>"Load a CSV below.",
 _=>"Public spot market snapshots refresh every 30 seconds.",
 });
        ui.separator();
        ui.collapsing("CME futures   ·   Databento",|ui|{
 ui.label("One UTC day of historical minute bars. Requires DATABENTO_API_KEY. Your provider may charge for this request.");
 ui.horizontal_wrapped(|ui|{
 ui.add(TextEdit::singleline(&mut self.contract).hint_text("Contract, e.g. ESZ5").desired_width(150.));
 ui.add(TextEdit::singleline(&mut self.day).hint_text("YYYY-MM-DD").desired_width(118.));
 if ui.add_enabled(self.download.is_none()&&!self.contract.is_empty()&&!self.day.is_empty(),Button::new("Request one day")).clicked(){
 let symbol=self.contract.trim().to_uppercase();let date=self.day.trim().to_owned();
 let(tx,rx)=channel();self.download=Some(rx);
 tokio::spawn(async move{let _=tx.send(cme::fetch(&symbol,&date).await.map(|bars|(format!("CME-{symbol}-{date}"),bars)));});
 }
 if self.download.is_some(){ui.spinner();}
 });
 });
        ui.label("Local file   ·   timestamp (UTC milliseconds), open, high, low, close, volume");
        ui.horizontal_wrapped(|ui| {
            ui.add(
                TextEdit::singleline(&mut self.path)
                    .hint_text("Full path to a local CSV")
                    .desired_width(340.),
            );
            if ui.button("Import CSV").clicked() {
                match std::fs::File::open(&self.path)
                    .map_err(|e| e.to_string())
                    .and_then(engine::read_csv)
                {
                    Err(e) => self.notice = e,
                    Ok(data) => {
                        self.w.venue = Venue::File;
                        self.w.symbol = std::path::Path::new(&self.path)
                            .file_stem()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned();
                        self.w.intervals = [infer(&data); 8];
                        if let Some(db) = &self.db
                            && let Err(e) = db.cache(&self.w.key(), &data)
                        {
                            self.notice = e
                        }
                        self.connect();
                        self.bars = data;
                        self.base = infer(&self.bars);
                        self.panel = Panel::Chart;
                    }
                }
            }
            if ui.button("Export CSV").clicked() {
                self.notice = match std::fs::File::create_new(&self.path)
                    .map_err(|e| e.to_string())
                    .and_then(|f| {
                        engine::write_csv(
                            f,
                            &aggregate(self.pane_data(self.active), self.minutes()),
                        )
                    }) {
                    Ok(()) => "Saved chart bars".into(),
                    Err(e) => e.to_string(),
                }
            }
        });
    }
    fn settings(&mut self, ui: &mut Ui) {
        self.legacy_settings(ui);
        ui.horizontal_wrapped(|ui| {
            ui.label("Appearance");
            for (i, s) in ["System", "Light", "Dark"].iter().enumerate() {
                ui.selectable_value(&mut self.w.mode, i as u8, *s);
            }
            ui.checkbox(&mut self.w.contrast, "Increase contrast");
        });
        ui.horizontal_wrapped(|ui| {
            if ui
                .add(Slider::new(&mut self.w.scale, 0.8..=2.).text("Zoom"))
                .changed()
            {
                ui.ctx().set_zoom_factor(self.w.scale)
            }
        });
        ui.label(
            "Drag to pan. Scroll to zoom. Double-click to reset. Right-click to create an alert.",
        );
        ui.checkbox(&mut self.w.markets_view, "Markets view · compact controls");
        ui.label("Ctrl / Cmd Shift E   Pine editor      Ctrl / Cmd Enter   Run      Ctrl / Cmd R   Refresh");
        ui.label("Ctrl / Cmd ,   Settings      Ctrl / Cmd P   Paper trading");
        ui.label("Ctrl / Cmd K   Search      Ctrl / Cmd Z   Undo");
        ui.label("R   Replay      Space   Play or pause      Left / Right   Step");
        ui.separator();
        ui.label("Workspace file   ·   Excludes account history, API keys and market data");
        ui.horizontal_wrapped(|ui| {
            ui.add(
                TextEdit::singleline(&mut self.path)
                    .hint_text("Path to workspace.json")
                    .desired_width(320.),
            );
            if ui.button("Export").clicked() {
                self.capture_views();
                let mut w = self.w.clone();
                w.books.clear();
                w.book_id = 0;
                self.notice = match std::fs::File::create_new(&self.path)
                    .map_err(|e| e.to_string())
                    .and_then(|f| serde_json::to_writer_pretty(f, &w).map_err(|e| e.to_string()))
                {
                    Ok(()) => "Saved workspace".into(),
                    Err(e) => e,
                }
            }
            if ui.button("Import").clicked() {
                match std::fs::read(&self.path)
                    .ok()
                    .and_then(|x| serde_json::from_slice::<Workspace>(&x).ok())
                    .filter(Workspace::validate)
                {
                    Some(mut w) => {
                        w.book_id = self.w.book_id;
                        w.books = std::mem::take(&mut self.w.books);
                        self.w = w;
                        self.restore_workspace(ui.ctx());
                    }
                    None => self.notice = "Cannot read this workspace".into(),
                }
            }
        });
    }
    fn research(&mut self, ui: &mut Ui, t: Theme) {
        ui.horizontal_wrapped(|ui| {
            ComboBox::from_id_salt("script")
                .selected_text(&self.w.script)
                .show_ui(ui, |ui| {
                    for &(key, src) in &pine::SCRIPTS {
                        if ui.selectable_label(self.w.script == key, key).clicked() {
                            self.watch_script = false;
                            self.w.script = key.into();
                            self.w.source = src.into();
                            self.invalidate();
                            self.run()
                        }
                    }
                });
            if ui
                .add_enabled(self.job.is_none(), Button::new("Run on chart"))
                .clicked()
            {
                self.run()
            }
            if self.job.is_some() {
                ui.spinner();
            }
            if self.panel == Panel::Pine {
                if ui.button("View results").clicked() {
                    self.panel = Panel::Tester
                }
            } else if ui.button("Edit script").clicked() {
                self.panel = Panel::Pine
            }
            ui.colored_label(
                t.muted,
                format!(
                    "{}   ·   {} source bars   ·   UTC   ·   Local simulation",
                    self.w.pane(self.active),
                    self.pane_data(self.active).len()
                ),
            );
        });
        if self.panel == Panel::Pine {
            ui.collapsing("Local script", |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.add(
                        TextEdit::singleline(&mut self.pine_path)
                            .hint_text("Path to a trusted .pine file")
                            .desired_width(320.),
                    );
                    if ui.button("Load and run").clicked() {
                        self.load_script()
                    }
                    ui.checkbox(&mut self.watch_script, "Reload on changes");
                    if ui.button("Save a copy").clicked() {
                        use std::io::Write;
                        self.notice = match std::fs::File::create_new(&self.pine_path)
                            .and_then(|mut f| f.write_all(self.w.source.as_bytes()))
                        {
                            Ok(()) => "Saved script".into(),
                            Err(e) => e.to_string(),
                        }
                    }
                });
            });
            if ui
                .add(
                    TextEdit::multiline(&mut self.w.source)
                        .id_salt(("pine", self.w.book_id))
                        .layouter(&mut |ui, text, width| syntax::layout(ui, text, width, t))
                        .code_editor()
                        .desired_rows(8)
                        .desired_width(f32::INFINITY),
                )
                .changed()
            {
                self.w.script = "Custom".into();
                self.watch_script = false;
                self.script_on = false;
                self.invalidate();
            }
            return;
        }
        let Some(o) = &self.result else {
            ui.label("Choose a strategy or run the current script to see results.");
            return;
        };
        if o.curve.is_empty() {
            ui.label(format!(
                "{} plots   ·   {} drawings   ·   {} alert conditions fired",
                o.plots.len(),
                o.segments.len() + o.labels.len(),
                o.alerts.len()
            ));
            ui.label("Choose a strat_ script to backtest orders.");
            return;
        }
        let m = analysis::metrics(&o.curve, 525600. / self.minutes() as f64);
        let wins = o.trades.iter().filter(|f| f.pnl > 0.).count();
        ui.horizontal_wrapped(|ui|{
 ui.colored_label(t.direction(m.net>=0.),format!("Net  {:+.2}",m.net));
 ui.label(format!("Max drawdown  {:.2}%      Trades  {}      Wins  {}      Sharpe  {:.2}      Sortino  {:.2}",m.drawdown,o.trades.len(),wins,m.sharpe,m.sortino));
 });
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 59.), Sense::hover());
        spark(ui.painter(), r.shrink(4.), &o.curve, t.accent);
        ui.colored_label(
            t.muted,
            "Equity   ·   Ratios assume a 24/7 market, zero risk-free rate",
        );
        let mut seek = None;
        let bars = aggregate(self.pane_data(self.active), self.minutes());
        ScrollArea::horizontal().show(ui, |ui| {
            Grid::new("strategy fills")
                .striped(true)
                .min_col_width(68.)
                .show(ui, |ui| {
                    for label in ["Side", "Entry", "Exit", "Size", "Fees", "P&L", "Review"] {
                        ui.strong(label);
                    }
                    ui.end_row();
                    for tr in o.trades.iter().rev() {
                        ui.label(if tr.side > 0 { "Long" } else { "Short" });
                        ui.monospace(price(tr.entry));
                        ui.monospace(price(tr.exit));
                        ui.monospace(format!("{:.5}", tr.qty));
                        ui.monospace(price(tr.fee));
                        ui.colored_label(t.direction(tr.pnl >= 0.), format!("{:+.2}", tr.pnl));
                        if ui.button("Replay entry").clicked()
                            && let Some(b) = bars.get(tr.entry_bar)
                        {
                            seek = Some(self.bars.partition_point(|x| x.t <= b.t))
                        }
                        ui.end_row();
                    }
                });
        });
        if let Some(n) = seek {
            self.seek(n)
        }
    }
    fn alerts(&mut self, ui: &mut Ui, t: Theme) {
        ui.label("Local alerts monitor the active Binance spot chart while the app is running.");
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("{} crosses", self.w.symbol));
            ui.add(DragValue::new(&mut self.level).speed(0.01).max_decimals(8));
            if ui.button("Add alert").clicked() {
                self.w.alerts.push(Alert {
                    symbol: self.w.key(),
                    price: self.level,
                    triggered: false,
                })
            }
        });
        self.w.alerts.retain_mut(|a| {
            let mut keep = true;
            ui.horizontal_wrapped(|ui| {
                ui.monospace(format!("{}   {}", a.symbol, price(a.price)));
                ui.colored_label(
                    if a.triggered { t.amber } else { t.muted },
                    if a.triggered { "Triggered" } else { "Waiting" },
                );
                if a.triggered && ui.button("Reset").clicked() {
                    a.triggered = false
                }
                if ui.button("Remove").clicked() {
                    keep = false
                }
            });
            keep
        });
    }
    fn orderflow(&mut self, ui: &mut Ui, t: Theme) {
        if self.replay.is_some()
            || self.w.venue != Venue::Binance
            || !matches!(self.status.as_str(), "Streaming" | "Polling • 5s")
        {
            ui.label("Order flow requires a Binance spot connection. Candles alone do not contain order book data.");
            if ui.button("Choose market data").clicked() {
                self.panel = Panel::Data
            }
            return;
        }
        let Some(last) = self.flow.books.back() else {
            ui.label("Waiting for a depth snapshot…");
            return;
        };
        ui.label(format!(
            "Top 20 depth   ·   {} UTC      Trade delta since connection  {:+.4}",
            when(last.time, "%H:%M:%S"),
            self.flow.delta
        ));
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 84.), Sense::hover());
        let max = self
            .flow
            .books
            .iter()
            .flat_map(|b| b.asks.iter().chain(&b.bids))
            .map(|p| p.1)
            .fold(1e-12, f64::max);
        let width = r.width() / self.flow.books.len().max(1) as f32;
        for (i, snap) in self.flow.books.iter().enumerate() {
            for (j, (_, size)) in snap.asks.iter().rev().chain(&snap.bids).enumerate() {
                let c = t.direction(j >= snap.asks.len());
                let top = r.min + vec2(i as f32 * width, j as f32 * 2.);
                ui.painter().rect_filled(
                    Rect::from_min_size(top, vec2(width + 0.1, 2.)),
                    0,
                    c.gamma_multiply(0.1 + 0.9 * (size / max).sqrt() as f32),
                );
            }
        }
        ui.colored_label(t.muted,"Depth by rank over time   ·   Asks above, bids below   ·   Brighter levels show more size");
        ScrollArea::horizontal().show(ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_min_width(186.);
                    ui.strong("Order book");
                    for (level, (p, q)) in last.asks.iter().rev().chain(&last.bids).enumerate() {
                        let ask = level < last.asks.len();
                        ui.colored_label(
                            t.direction(!ask),
                            RichText::new(format!(
                                "{} {:>10}   {q:.4}",
                                if ask { "Ask" } else { "Bid" },
                                price(*p)
                            ))
                            .monospace(),
                        );
                    }
                });
                ui.vertical(|ui| {
                    ui.set_min_width(210.);
                    ui.strong("Time and sales");
                    for tr in self.flow.trades.iter().rev().take(40) {
                        ui.colored_label(
                            t.direction(tr.buy),
                            RichText::new(format!(
                                "{} {} {} {:.4}",
                                when(tr.time, "%H:%M:%S"),
                                if tr.buy { "B" } else { "S" },
                                price(tr.price),
                                tr.amount
                            ))
                            .monospace(),
                        );
                    }
                });
                ui.vertical(|ui| {
                    ui.strong("Footprint   ·   Last minute");
                    ui.label("Price          Bid        Ask");
                    let tick = 10f64.powf(last.bids[0].0.log10().floor() - 4.);
                    for (k, [sell, buy]) in self
                        .flow
                        .footprint(last.time - 60000, tick)
                        .iter()
                        .rev()
                        .take(80)
                    {
                        ui.monospace(format!(
                            "{:>10}   {:.4}   {:.4}",
                            price(*k as f64 * tick),
                            sell,
                            buy
                        ));
                    }
                });
            });
        });
    }
}
