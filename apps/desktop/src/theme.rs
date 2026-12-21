use eframe::egui::*;
pub type C = Color32;
#[derive(Copy, Clone)]
pub struct Theme {
    pub bg: C,
    pub panel: C,
    pub raised: C,
    pub text: C,
    pub muted: C,
    pub grid: C,
    pub up: C,
    pub down: C,
    pub accent: C,
    pub amber: C,
    pub violet: C,
}
impl Theme {
    pub fn new(dark: bool, contrast: bool) -> Self {
        let pair = |l: u32, d: u32| {
            let b = if dark { d } else { l }.to_be_bytes();
            C::from_rgb(b[1], b[2], b[3])
        };
        let text = pair(0x162338, 0xf3f6ff);
        Self {
            bg: pair(0xffffff, 0x10141c),
            panel: pair(0xf5f7fb, 0x161b25),
            raised: pair(0xe4eaf4, 0x262e3d),
            text,
            muted: if contrast {
                text
            } else {
                pair(0x52617a, 0xa3b1c6)
            },
            grid: if contrast {
                pair(0xb2bfd0, 0x475268)
            } else {
                pair(0xe3e9f0, 0x242d3a)
            },
            up: pair(0x007565, 0x4cd8b3),
            down: pair(0xb92848, 0xff758a),
            accent: pair(0x225fc1, 0x83b8ff),
            amber: pair(0x965900, 0xeeb464),
            violet: pair(0x7949b0, 0xb79afa),
        }
    }
    pub fn apply(self, ctx: &Context) {
        ctx.style_mut(|s| {
            s.spacing.interact_size = vec2(28., 28.);
            s.spacing.button_padding = vec2(9., 5.);
            s.spacing.item_spacing = vec2(7., 6.);
            s.animation_time = 0.08;
            s.text_styles
                .insert(TextStyle::Body, FontId::proportional(13.));
            s.text_styles
                .insert(TextStyle::Button, FontId::proportional(13.));
            let v = &mut s.visuals;
            v.panel_fill = self.panel;
            v.window_fill = self.panel;
            v.extreme_bg_color = self.bg;
            v.selection.bg_fill = self.accent.gamma_multiply(0.24);
            v.selection.stroke = Stroke::new(1.0_f32, self.accent);
            v.override_text_color = Some(self.text);
            v.window_stroke = Stroke::new(1.0_f32, self.grid);
            v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, self.grid);
            v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, self.muted);
            for w in [
                &mut v.widgets.inactive,
                &mut v.widgets.active,
                &mut v.widgets.hovered,
                &mut v.widgets.open,
            ] {
                w.corner_radius = CornerRadius::same(7);
                w.bg_stroke = Stroke::NONE;
                w.fg_stroke = Stroke::new(1.4_f32, self.text);
                w.weak_bg_fill = self.raised;
                w.bg_fill = self.raised;
            }
            v.widgets.hovered.weak_bg_fill = self.accent.gamma_multiply(0.24);
            v.widgets.inactive.fg_stroke = Stroke::new(1.3_f32, self.muted);
        });
    }
    pub fn direction(&self, up: bool) -> C {
        if up { self.up } else { self.down }
    }
}
pub fn price(n: f64) -> String {
    if n == 0. {
        "0.00".into()
    } else if n.abs() < 0.01 {
        format!("{n:.8}")
    } else if n.abs() < 10. {
        format!("{n:.5}")
    } else if n.abs() < 100. {
        format!("{n:.3}")
    } else {
        format!("{n:.2}")
    }
}
pub fn when(t: i64, format: &str) -> String {
    chrono::DateTime::from_timestamp_millis(t)
        .map_or_else(String::new, |v| v.format(format).to_string())
}
pub fn spark(p: &Painter, r: Rect, points: &[f64], color: C) {
    if points.len() < 2 || r.width() < 2. {
        return;
    }
    let lo = points.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = points.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let path = points
        .iter()
        .enumerate()
        .map(|(i, x)| {
            pos2(
                r.left() + r.width() * i as f32 / (points.len() - 1) as f32,
                r.bottom() - r.height() * ((x - lo) / (hi - lo).max(1e-10)) as f32,
            )
        })
        .collect();
    p.add(Shape::line(path, Stroke::new(1.5_f32, color)));
}
