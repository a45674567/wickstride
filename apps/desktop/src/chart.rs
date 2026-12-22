use crate::theme::Theme;
use crate::{state::Drawing, theme::*};
use eframe::egui::*;
use engine::{
    Bar,
    analysis::{self, Style},
    pine::Output,
};
pub const TOOLS: [&str; 18] = [
    "Crosshair",
    "Trend line",
    "Ray",
    "Horizontal line",
    "Vertical line",
    "Horizontal ray",
    "Parallel channel",
    "Rectangle",
    "Fibonacci",
    "Anchored VWAP",
    "Price range",
    "Text",
    "Arrow up",
    "Arrow down",
    "Callout",
    "Brush",
    "Long position",
    "Short position",
];
#[derive(Default)]
pub struct View {
    pub offset: f32,
    pub count: f32,
    pub draft: Option<Drawing>,
    pub edit: Option<(usize, usize)>,
}
pub struct Chart<'a> {
    pub data: &'a [Bar],
    pub returns: Option<crate::linked::Returns<'a>>,
    pub label: String,
    pub id: &'a str,
    pub style: Style,
    pub overlay: &'a str,
    pub study: &'a str,
    pub profile: bool,
    pub volume: bool,
    pub script: Option<&'a Output>,
    pub drawings: &'a [Drawing],
    pub selected: Option<usize>,
    pub ink: crate::drawing::Ink,
    pub snap: bool,
    pub tool: usize,
    pub text: &'a str,
    pub active: bool,
    pub single: bool,
    pub cross: Option<i64>,
    pub account: Option<&'a engine::paper::Account>,
    pub alert: Option<f64>,
}
pub struct Reply {
    pub clicked: bool,
    pub navigated: bool,
    pub drawing: Option<Drawing>,
    pub selected: Option<usize>,
    pub replaced: Option<usize>,
    pub cross: Option<i64>,
    pub level: Option<f64>,
}
fn line(p: &Painter, a: Pos2, b: Pos2, c: C, w: f32) {
    p.line_segment([a, b], Stroke::new(w, c));
}
fn text(p: &Painter, a: Pos2, align: Align2, s: impl ToString, c: C) {
    p.text(a, align, s.to_string(), FontId::monospace(12.), c);
}
fn series(p: &Painter, vals: impl Iterator<Item = Pos2>, c: C) {
    stroke_series(p, vals, c, 1.45)
}
fn stroke_series(p: &Painter, vals: impl Iterator<Item = Pos2>, c: C, width: f32) {
    let mut prev = None;
    for pt in vals {
        if pt.is_finite() {
            if let Some(last) = prev {
                line(p, last, pt, c, width)
            }
            prev = Some(pt)
        } else {
            prev = None
        }
    }
}

impl Chart<'_> {
    pub fn show(&self, ui: &mut Ui, rect: Rect, i: usize, view: &mut View, t: Theme) -> Reply {
        let response = ui.interact(rect, ui.id().with(("chart", i)), Sense::click_and_drag());
        let mut reply = Reply {
            navigated: response.double_clicked(),
            clicked: response.clicked() || response.drag_started(),
            drawing: None,
            selected: None,
            replaced: None,
            cross: None,
            level: None,
        };
        let painter = ui.painter().with_clip_rect(rect);
        let p = &painter;
        p.rect_filled(rect, 0, t.bg);
        if self.active && !self.single {
            p.rect_stroke(rect, 0, Stroke::new(1.4_f32, t.accent), StrokeKind::Inside);
        }
        let bars = self.data;
        let narrow = rect.width() < 340.;
        let axis = if narrow { 6. } else { 85. };
        let font = if self.single { 17. } else { 13. };
        let mut title_clip = rect;
        if !self.single {
            title_clip.max.x = (rect.right() - 36.).max(rect.left());
        }
        let title = p.with_clip_rect(title_clip).text(
            rect.min + vec2(14., 10.),
            Align2::LEFT_TOP,
            &self.label,
            FontId::proportional(font),
            t.text,
        );
        if bars.is_empty() || rect.width() < 85. || rect.height() < 96. {
            return reply;
        }
        let has_study = (self.study != "None" || self.script.is_some_and(|s| !s.overlay))
            && rect.height() > 300.;
        let sub = if has_study { rect.height() * 0.2 } else { 0. };
        let vol = if self.volume && rect.height() > 230. {
            rect.height() * 0.14
        } else {
            0.
        };
        let height =
            if self.single { 55. } else { 32. } + if self.returns.is_some() { 23. } else { 0. };
        let plot = Rect::from_min_max(
            rect.min + vec2(9., height),
            rect.max - vec2(axis, vol + sub + 28.),
        );
        let bottom = plot.bottom() + vol;
        if plot.width() < 20. || plot.height() < 18. {
            return reply;
        }
        let hover = response.hover_pos();
        if view.count == 0. {
            view.count = if self.single { 112. } else { 64. }
        }
        if response.double_clicked() {
            view.count = 112.;
            view.offset = 0.;
        }
        if response.hovered() {
            let wheel = ui.input(|x| x.smooth_scroll_delta);
            if wheel != Vec2::ZERO
                && let Some(pos) = hover
            {
                reply.navigated = true;
                let frac = ((plot.right() - pos.x) / plot.width()).clamp(0., 1.);
                let n = (view.count * (-wheel.y / 320.).exp()).clamp(10., 2000.);
                view.offset += (view.count - n) * frac + wheel.x * view.count / plot.width();
                view.count = n;
            }
            if self.tool == 0
                && view.edit.is_none()
                && response.dragged()
                && !response.drag_started()
            {
                reply.navigated = true;
                view.offset += ui.input(|x| x.pointer.delta().x) * view.count / plot.width()
            }
        }
        let count = (view.count as usize).clamp(1, bars.len());
        view.offset = view.offset.clamp(0., (bars.len() - count) as f32);
        let end = bars.len() - view.offset.round() as usize;
        let start = end - count;
        let win = &bars[start..end];
        let dx = plot.width() / (count as f32 + 2.);
        let x = |idx: i32| plot.left() + (idx as f32 - start as f32 + 0.5) * dx;
        let at = |pos: Pos2| start + (((pos.x - plot.left()) / dx).floor() as usize).min(count - 1);
        let mut lo = win.iter().map(|b| b.l).fold(f64::INFINITY, f64::min);
        let mut hi = win.iter().map(|b| b.h).fold(f64::NEG_INFINITY, f64::max);
        let mut curves = vec![];
        let palette = [t.violet, t.accent, t.up];
        if let Some(peers) = &self.returns {
            let mut anchor = rect.min + vec2(14., height - 20.);
            match peers.project(win) {
                Ok(result) => {
                    curves = result;
                    for (i, c) in curves.iter().enumerate() {
                        for &value in &c.values {
                            if value.is_finite() {
                                lo = lo.min(value);
                                hi = hi.max(value);
                            }
                        }
                        let tag = format!("{}  {:+.2}%", c.name, c.change);
                        let r = p.text(
                            anchor,
                            Align2::LEFT_TOP,
                            tag,
                            FontId::monospace(12.),
                            palette[i],
                        );
                        anchor.x = r.right() + 14.;
                    }
                }
                Err(_) => text(
                    p,
                    anchor,
                    Align2::LEFT_TOP,
                    "Comparison needs two shared bars",
                    t.muted,
                ),
            }
        }
        let pad = (hi - lo).max(hi.abs() * 0.0001).max(1e-10) * 0.09;
        lo -= pad;
        hi += pad;
        let y = |val: f64| plot.bottom() - plot.height() * ((val - lo) / (hi - lo)) as f32;
        let value = |pt: Pos2| lo + (hi - lo) * ((plot.bottom() - pt.y) / plot.height()) as f64;
        let time_index = |t: i64| bars.partition_point(|b| b.t <= t).saturating_sub(1);
        let mut cursor = self
            .cross
            .filter(|&t| t >= bars[0].t)
            .map(time_index)
            .filter(|&i| i >= start && i < end);
        if let Some(pt) = hover.filter(|pt| pt.x < plot.right()) {
            cursor = Some(at(pt));
            reply.cross = Some(bars[at(pt)].t);
            ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
            if response.secondary_clicked() && plot.contains(pt) {
                reply.level = Some(value(pt));
            }
        }
        let b = bars[cursor.unwrap_or(end - 1)];
        response.clone().widget_info(|| {
            WidgetInfo::labeled(
                WidgetType::Other,
                true,
                format!(
                    "{} open {} high {} low {} close {} volume {}",
                    self.label, b.o, b.h, b.l, b.c, b.v
                ),
            )
        });
        let col = t.direction(b.c >= b.o);
        if rect.right() - title.right() > 140. {
            let stats = format!(
                "O {}   H {}   L {}   C {}   {:+.2}%",
                price(b.o),
                price(b.h),
                price(b.l),
                price(b.c),
                100. * (b.c - b.o) / b.o.abs().max(1e-12)
            );
            let available = rect.right() - title.right() - if self.single { 28. } else { 58. };
            let compact = format!(
                "C {}   {:+.2}%",
                price(b.c),
                100. * (b.c - b.o) / b.o.abs().max(1e-12)
            );
            for label in [stats, compact, format!("C {}", price(b.c))] {
                let line = p.layout_no_wrap(label, FontId::monospace(12.), col);
                if line.size().x <= available {
                    p.galley(pos2(title.right() + 16., rect.top() + 11.), line, col);
                    break;
                }
            }
        }
        if self.single {
            let mut legend = match self.overlay {
                "EMA" => "EMA 12 / 26",
                "MA" => "SMA 20",
                "BOLL" => "Bollinger 20",
                "None" => "",
                a => a,
            }
            .to_string();
            if vol > 0. {
                legend += &format!("    Volume  {:.2}", b.v)
            }
            text(
                p,
                rect.min + vec2(14., 36.),
                Align2::LEFT_TOP,
                legend.trim(),
                t.muted,
            )
        }
        let steps = (plot.height() / 66.).round().clamp(1., 14.) as usize;
        for j in 0..=steps {
            let v = lo + (hi - lo) * j as f64 / steps as f64;
            line(
                p,
                pos2(plot.left(), y(v)),
                pos2(plot.right(), y(v)),
                t.grid,
                1.,
            );
            if !narrow {
                text(
                    p,
                    pos2(rect.right() - 8., y(v)),
                    Align2::RIGHT_CENTER,
                    price(v),
                    t.muted,
                )
            }
        }
        let stride = (110. / dx).ceil().max(1.) as usize;
        for j in (start..end).filter(|idx| idx % stride == 0) {
            let a = x(j as i32);
            line(
                p,
                pos2(a, plot.top()),
                pos2(a, rect.bottom() - 26.),
                t.grid,
                1.,
            );
            if a > rect.left() + 24. {
                text(
                    p,
                    pos2(a, rect.bottom() - 13.),
                    Align2::CENTER_CENTER,
                    when(
                        bars[j].t,
                        if win[count - 1].t - win[0].t > 86400000 {
                            "%b %d %H:%M"
                        } else {
                            "%H:%M"
                        },
                    ),
                    t.muted,
                )
            }
        }
        let clipped = p.with_clip_rect(plot);
        let q = &clipped;
        let maxvol = win.iter().map(|b| b.v).fold(1e-12, f64::max);
        let w = (dx * 0.72).max(1.);
        let mut buckets = [0.; 32];
        for (j, b) in win.iter().enumerate() {
            let a = x((j + start) as i32);
            let up = b.c >= b.o;
            let c = t.direction(up);
            let top = y(b.h);
            let low = y(b.l);
            let o = y(b.o);
            let close = y(b.c);
            let body = Rect::from_center_size(
                pos2(a, (o + close) / 2.),
                vec2(w, (close - o).abs().max(1.2)),
            );
            if vol > 0. {
                let h = (b.v / maxvol) as f32 * (vol - 6.);
                p.rect_filled(
                    Rect::from_min_size(pos2(a - w / 2., bottom - h), vec2(w, h)),
                    0,
                    c.gamma_multiply(0.48),
                );
            }
            buckets[(((b.c - lo) / (hi - lo) * 32.) as usize).min(31)] += b.v;
            match self.style {
                Style::Line | Style::Baseline | Style::Area => {
                    if j > 0 {
                        let color = if self.style == Style::Baseline {
                            t.direction(b.c >= win[0].c)
                        } else {
                            t.accent
                        };
                        let prev = pos2(a - dx, y(win[j - 1].c));
                        let pt = pos2(a, close);
                        if self.style == Style::Area {
                            q.add(Shape::convex_polygon(
                                vec![
                                    prev,
                                    pt,
                                    pos2(a, plot.bottom()),
                                    pos2(a - dx, plot.bottom()),
                                ],
                                color.gamma_multiply(0.12),
                                Stroke::NONE,
                            ));
                        }
                        line(q, prev, pt, color, 2.)
                    }
                }
                Style::Bars => {
                    line(q, pos2(a, top), pos2(a, low), c, 1.3);
                    line(q, pos2(a - w / 2., o), pos2(a, o), c, 1.3);
                    line(q, pos2(a, close), pos2(a + w / 2., close), c, 1.3)
                }
                _ => {
                    line(q, pos2(a, top), pos2(a, low), c, 1.);
                    if self.style == Style::Hollow && up {
                        q.rect_filled(body, 0, t.bg);
                        q.rect_stroke(body, 0, Stroke::new(1.0_f32, c), StrokeKind::Inside);
                    } else {
                        q.rect_filled(body, 0, c);
                    }
                }
            }
        }
        if self.profile {
            let max = buckets.iter().copied().fold(1e-15, f64::max);
            for (i, v) in buckets.iter().enumerate() {
                let h = plot.height() / 32.;
                let w = plot.width() * 0.22 * (v / max) as f32;
                q.rect_filled(
                    Rect::from_min_size(
                        pos2(plot.right() - w, plot.bottom() - h * (i + 1) as f32),
                        vec2(w, (h - 1.).max(1.)),
                    ),
                    0,
                    if *v == max { t.amber } else { t.accent }.gamma_multiply(0.42),
                );
            }
        }
        let colors = [t.amber, t.violet, t.accent];
        if self.overlay != "None" {
            let base = start.saturating_sub(220);
            for (n, v) in analysis::series(&bars[base..end], self.overlay)
                .iter()
                .enumerate()
            {
                series(
                    q,
                    (start..end).map(|j| pos2(x(j as i32), y(v[j - base]))),
                    colors[n % 3],
                )
            }
        }
        for (i, curve) in curves.iter().enumerate() {
            let points = curve
                .values
                .iter()
                .enumerate()
                .map(|(j, &v)| pos2(x((start + j) as i32), y(v)))
                .collect::<Vec<_>>();
            for path in points.split(|point| !point.is_finite()) {
                if let [point] = path {
                    q.circle_filled(*point, 2., palette[i]);
                } else if path.len() > 1 {
                    q.extend(Shape::dashed_line(
                        path,
                        Stroke::new(1.75_f32, palette[i]),
                        6. + 2. * i as f32,
                        3.,
                    ));
                }
            }
        }
        let lower = Rect::from_min_max(
            pos2(plot.left(), bottom + 5.),
            pos2(plot.right(), rect.bottom() - 27.),
        );
        if has_study {
            line(p, lower.left_top(), lower.right_top(), t.grid, 1.);
        }
        let subp = p.with_clip_rect(lower);
        if let Some(s) = self.script {
            let outside = !s.overlay;
            let (min, max) = bounds(
                s.plots
                    .iter()
                    .flat_map(|z| z.values.iter().skip(start).take(count).flatten())
                    .chain(&s.levels)
                    .copied(),
            );
            let sy = |v: f64| {
                if outside {
                    lower.bottom() - 4. - ((v - min) / (max - min)) as f32 * (lower.height() - 24.)
                } else {
                    y(v)
                }
            };
            let pen = if outside { &subp } else { q };
            if outside && has_study {
                text(
                    p,
                    lower.left_top() + vec2(6., 3.),
                    Align2::LEFT_TOP,
                    "Pine",
                    t.muted,
                )
            }
            for h in &s.levels {
                line(
                    pen,
                    pos2(plot.left(), sy(*h)),
                    pos2(plot.right(), sy(*h)),
                    t.grid,
                    1.,
                )
            }
            for (n, z) in s.plots.iter().enumerate() {
                series(
                    pen,
                    z.values
                        .iter()
                        .enumerate()
                        .filter(|(j, _)| {
                            let a = *j as i64 + z.offset as i64;
                            a >= start as i64 && a < end as i64
                        })
                        .map(|(j, v)| {
                            pos2(
                                x((j as i32).saturating_add(z.offset)),
                                sy(v.unwrap_or(f64::NAN)),
                            )
                        }),
                    colors[n % 3],
                )
            }
            for z in &s.segments {
                let a = pos2(x(z.a), sy(z.y));
                let b = pos2(x(z.b), sy(z.z));
                if z.is_box {
                    pen.rect_filled(Rect::from_two_pos(a, b), 1, t.accent.gamma_multiply(0.2));
                } else {
                    line(pen, a, b, t.violet, 1.4)
                }
            }
            for l in &s.labels {
                if l.x >= start && l.x < end {
                    text(
                        pen,
                        pos2(x(l.x as i32), sy(l.y)),
                        Align2::CENTER_BOTTOM,
                        &l.text,
                        t.amber,
                    )
                }
            }
            for trade in &s.trades {
                for (idx, v, txt, c) in [
                    (trade.entry_bar, trade.entry, "IN", t.up),
                    (trade.exit_bar, trade.exit, "OUT", t.down),
                ] {
                    if idx >= start && idx < end {
                        text(q, pos2(x(idx as i32), y(v)), Align2::CENTER_BOTTOM, txt, c)
                    }
                }
            }
        }
        if has_study && !self.script.is_some_and(|s| !s.overlay) {
            let base = start.saturating_sub(220);
            let ys = analysis::series(&bars[base..end], self.study);
            let (mn, mx) = if self.study == "RSI" {
                (0., 100.)
            } else {
                bounds(ys.iter().flat_map(|v| v[start - base..].iter().copied()))
            };
            let sy = |v: f64| {
                lower.bottom() - 3. - ((v - mn) / (mx - mn)) as f32 * (lower.height() - 20.)
            };
            text(
                p,
                lower.left_top() + vec2(6., 3.),
                Align2::LEFT_TOP,
                self.study,
                t.muted,
            );
            for v in [mn, mx] {
                if !narrow {
                    text(
                        p,
                        pos2(rect.right() - 9., sy(v)),
                        Align2::RIGHT_CENTER,
                        price(v),
                        t.muted,
                    )
                }
            }
            for (n, v) in ys.iter().enumerate() {
                series(
                    &subp,
                    (start..end).map(|j| pos2(x(j as i32), sy(v[j - base]))),
                    colors[(n + 1) % 3],
                )
            }
        }
        if let Some(book) = self.account.filter(|_| self.style != Style::Renko) {
            if let Some(order) = &book.pending {
                for (name, level) in crate::orders::levels(order.ticket.kind) {
                    if !(lo..=hi).contains(&level) {
                        continue;
                    }
                    let color = if name == "Stop" { t.amber } else { t.accent };
                    let py = y(level);
                    q.extend(Shape::dashed_line(
                        &[pos2(plot.left(), py), pos2(plot.right(), py)],
                        Stroke::new(1.5_f32, color),
                        6.,
                        4.,
                    ));
                    if !narrow {
                        let content = format!("{name}  {}", price(level));
                        let pos = pos2(plot.left() + 5., py);
                        let galley = q.layout_no_wrap(content, FontId::monospace(12.), t.bg);
                        let rect = Rect::from_min_size(
                            pos - vec2(0., galley.size().y / 2.),
                            galley.size(),
                        );
                        q.rect_filled(rect.expand(4.), 4, color);
                        q.galley(rect.min, galley, t.bg);
                    }
                }
            }
            let first = book.fills.partition_point(|f| f.t < win[0].t);
            for f in &book.fills[first..] {
                let i = time_index(f.t);
                if i >= end {
                    break;
                }
                let buy = f.qty.is_sign_positive();
                let color = t.direction(buy);
                let anchor = pos2(x(i as i32), y(if buy { bars[i].l } else { bars[i].h }));
                let center = anchor + vec2(0., if buy { 13. } else { -13. });
                q.circle_filled(center, 9., t.bg);
                q.circle_stroke(center, 8., Stroke::new(1.5_f32, color));
                text(
                    q,
                    center,
                    Align2::CENTER_CENTER,
                    if buy { "B" } else { "S" },
                    color,
                );
                if hover.is_some_and(|pos| pos.distance(center) < 10.) {
                    response.clone().on_hover_text(format!(
                        "Paper {}  {} @ {:.5}",
                        f.kind.label(),
                        f.qty,
                        f.price.round_dp(5)
                    ));
                }
            }
        }
        if let Some(a) = self.alert {
            line(
                q,
                pos2(plot.left(), y(a)),
                pos2(plot.right(), y(a)),
                t.amber,
                1.5,
            );
        }
        let last = win[count - 1];
        let lc = t.direction(last.c >= last.o);
        let ly = y(last.c);
        q.extend(Shape::dashed_line(
            &[pos2(plot.left(), ly), pos2(plot.right(), ly)],
            Stroke::new(1.0_f32, lc),
            3.,
            4.,
        ));
        if !narrow {
            p.rect_filled(
                Rect::from_min_size(pos2(plot.right(), ly - 10.), vec2(axis - 3., 20.)),
                4,
                lc,
            );
            text(
                p,
                pos2(rect.right() - axis / 2., ly),
                Align2::CENTER_CENTER,
                price(last.c),
                t.bg,
            );
        }
        if let Some(idx) = cursor {
            let a = x(idx as i32);
            line(
                p,
                pos2(a, plot.top()),
                pos2(a, rect.bottom() - 26.),
                t.muted,
                1.,
            );
            let tip = pos2(
                a.clamp(rect.left() + 45., rect.right().max(rect.left() + 90.) - 45.),
                rect.bottom() - 13.,
            );
            p.rect_filled(Rect::from_center_size(tip, vec2(100., 21.)), 4, t.raised);
            text(
                p,
                tip,
                Align2::CENTER_CENTER,
                when(bars[idx].t, "%d %b %H:%M"),
                t.text,
            );
            if let Some(pt) = hover.filter(|pt| plot.contains(*pt)) {
                line(
                    q,
                    pos2(plot.left(), pt.y),
                    pos2(plot.right(), pt.y),
                    t.muted,
                    1.,
                );
                if !narrow {
                    p.rect_filled(
                        Rect::from_min_size(pos2(plot.right(), pt.y - 10.), vec2(axis, 20.)),
                        4,
                        t.raised,
                    );
                    text(
                        p,
                        pos2(rect.right() - axis / 2., pt.y),
                        Align2::CENTER_CENTER,
                        price(value(pt)),
                        t.text,
                    );
                }
            }
        }
        let point = |p: (i64, f64)| pos2(x(time_index(p.0) as i32), y(p.1));
        let coordinate = |u: Pos2| {
            let bar = &bars[at(u)];
            let price = value(u);
            (
                bar.t,
                if self.snap {
                    crate::drawing::magnet(bar, price)
                } else {
                    price
                },
            )
        };
        let last = bars.last().unwrap().t;
        if self.tool == 0 {
            let origin = ui
                .input(|input| input.pointer.press_origin())
                .or_else(|| response.interact_pointer_pos())
                .or(hover);
            if let Some(pos) = origin.filter(|pt| plot.contains(*pt)) {
                let hit = self
                    .drawings
                    .iter()
                    .enumerate()
                    .rev()
                    .filter(|(_, d)| d.visible(self.id, last))
                    .find_map(|(idx, d)| {
                        d.anchors()
                            .iter()
                            .position(|&a| point(a).distance(pos) < 9.)
                            .map(|k| (idx, d.anchor_index(k)))
                    });
                if let Some((idx, k)) = hit {
                    let d = &self.drawings[idx];
                    if response.clicked() || response.drag_started() {
                        reply.selected = Some(idx);
                    }
                    if !d.locked {
                        if response.hovered() {
                            ui.ctx().set_cursor_icon(CursorIcon::Grab);
                        }
                        if response.drag_started() {
                            view.draft = Some(d.clone());
                            view.edit = Some((idx, k));
                        }
                    }
                }
            }
            if let Some((idx, k)) = view.edit {
                if let Some(d) = &mut view.draft
                    && let Some(pt) = response.interact_pointer_pos()
                {
                    let next = coordinate(plot.clamp(pt));
                    if matches!(d.kind, 3..=5 | 9 | 11..=13) {
                        d.points.fill(next);
                    } else {
                        d.points[k] = next;
                    }
                    ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                }
                if response.drag_stopped() {
                    reply.drawing = view.draft.take();
                    reply.replaced = Some(idx);
                    view.edit = None;
                }
            }
        } else {
            if let Some(pt) = response.interact_pointer_pos() {
                let point = |u: Pos2| coordinate(plot.clamp(u));
                if response.drag_started() || response.clicked() {
                    let origin = ui.input(|input| input.pointer.press_origin()).unwrap_or(pt);
                    view.draft = Some(Drawing {
                        kind: self.tool,
                        ink: self.ink,
                        locked: false,
                        symbol: self.id.into(),
                        points: vec![point(origin), point(pt)],
                        text: self.text.into(),
                    });
                }
                if let Some(d) = view.draft.as_mut() {
                    if matches!(self.tool, 3..=5 | 9 | 12 | 13) {
                        d.points[1] = d.points[0];
                    } else if self.tool == 11 {
                        d.points.fill(point(pt));
                    } else if self.tool == 15 {
                        d.points.push(point(pt))
                    } else {
                        d.points[1] = point(pt)
                    }
                }
            }
            if response.drag_stopped() || response.clicked() {
                reply.drawing = view.draft.take()
            }
        }
        for (idx, d) in self
            .drawings
            .iter()
            .enumerate()
            .filter(|(idx, d)| d.visible(self.id, last) && !view.edit.is_some_and(|e| e.0 == *idx))
            .chain(view.draft.iter().map(|d| (usize::MAX, d)))
        {
            let (a, b) = (point(d.points[0]), point(d.points[1]));
            let c = d.ink.paint(t);
            let seg = |a, b| line(q, a, b, c, d.ink.width);
            let horizontal = |a: Pos2| seg(a, pos2(plot.right(), a.y));
            match d.kind {
                1 => seg(a, b),
                2 => seg(a, a + (b - a).normalized() * plot.width() * 3.),
                3 => horizontal(pos2(plot.left(), a.y)),
                4 => seg(pos2(a.x, plot.top()), pos2(a.x, plot.bottom())),
                5 => horizontal(a),
                6 => {
                    seg(a, b);
                    seg(a + vec2(0., 25.), b + vec2(0., 25.))
                }
                7 => {
                    q.rect_stroke(
                        Rect::from_two_pos(a, b),
                        1,
                        Stroke::new(d.ink.width, c),
                        StrokeKind::Inside,
                    );
                }
                8 => {
                    for k in [0., 0.236, 0.382, 0.5, 0.618, 0.786, 1.] {
                        let pt = pos2(a.x, a.y + (b.y - a.y) * k);
                        horizontal(pt);
                        text(q, pt, Align2::LEFT_BOTTOM, k, c)
                    }
                }
                9 => {
                    let mut v = 0.;
                    let mut amt = 0.;
                    let begin = time_index(d.points[0].0);
                    stroke_series(
                        q,
                        (begin..end).map(|j| {
                            let b = bars[j];
                            v += b.v;
                            amt += b.v * (b.c + b.h + b.l) / 3.;
                            pos2(x(j as i32), y(amt / v))
                        }),
                        c,
                        d.ink.width,
                    )
                }
                10 => {
                    seg(a, b);
                    text(
                        q,
                        b,
                        Align2::LEFT_BOTTOM,
                        format!("{:+.2}%", 100. * (d.points[1].1 / d.points[0].1 - 1.)),
                        c,
                    )
                }
                11 | 14 => {
                    if d.kind == 14 {
                        seg(a, b)
                    }
                    text(q, b, Align2::LEFT_BOTTOM, &d.text, c)
                }
                12 | 13 => {
                    let v = if d.kind == 12 { -1. } else { 1. };
                    q.arrow(
                        a - vec2(0., 23. * v),
                        vec2(0., 23. * v),
                        Stroke::new(d.ink.width, c),
                    )
                }
                15 => {
                    for pair in d.points.windows(2) {
                        seg(point(pair[0]), point(pair[1]));
                    }
                }
                16 | 17 => {
                    let dist = (b.y - a.y).abs() * if d.kind == 16 { 1. } else { -1. };
                    for (dy, color) in [(dist, t.down), (-dist * d.ink.reward, t.up)] {
                        q.rect_filled(
                            Rect::from_two_pos(a, pos2(b.x, a.y + dy)),
                            0,
                            color.gamma_multiply(0.3),
                        );
                    }
                    seg(a, pos2(b.x, a.y));
                    text(
                        q,
                        a,
                        Align2::LEFT_BOTTOM,
                        format!("{} : 1", d.ink.reward),
                        t.text,
                    )
                }
                _ => {}
            }
            if self.tool == 0 && !d.locked {
                for &anchor in d.anchors() {
                    let pos = point(anchor);
                    if self.selected == Some(idx) && self.active
                        || hover.is_some_and(|p| p.distance(pos) < 10.)
                        || idx == usize::MAX
                    {
                        q.circle(pos, 4., t.bg, (1.8, c));
                    }
                }
            }
        }
        reply
    }
}
fn bounds(v: impl Iterator<Item = f64>) -> (f64, f64) {
    let (a, b) = v
        .filter(|v| v.is_finite())
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| {
            (a.min(x), b.max(x))
        });
    if a < b {
        (a, b)
    } else if a.is_finite() {
        (a - 1., a + 1.)
    } else {
        (0., 1.)
    }
}
