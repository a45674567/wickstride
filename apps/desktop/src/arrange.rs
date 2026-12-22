use super::*;

pub fn rect(area: Rect, [x, y, w, h]: [f32; 4]) -> Rect {
    Rect::from_min_size(
        area.min + area.size() * vec2(x, y),
        area.size() * vec2(w, h),
    )
}

impl Workspace {
    pub fn handles(&mut self, ui: &mut Ui, area: Rect, g: &layouts::Geometry, t: Theme) {
        if g.tiles.len() < 2 {
            return;
        }
        for (id, d) in g.dividers.iter().enumerate() {
            let parent = rect(area, d.parent);
            let k = d.axis;
            let mut mid = parent.center();
            mid[k] = parent.min[k] + parent.size()[k] * d.position;
            let mut size = parent.size();
            size[k] = 9.;
            let hit = Rect::from_center_size(mid, size);
            let response = ui
                .interact(hit, ui.id().with(("split", id)), Sense::click_and_drag())
                .on_hover_cursor(if k == 0 {
                    CursorIcon::ResizeHorizontal
                } else {
                    CursorIcon::ResizeVertical
                })
                .on_hover_text("Drag to resize · Double-click to reset");
            let hot = response.hovered() || response.dragged();
            if hot {
                ui.painter().rect_filled(
                    hit.shrink2(if k == 0 { vec2(3., 0.) } else { vec2(0., 3.) }),
                    1,
                    t.accent,
                );
            }
            size[k] = 4.;
            size[1 - k] = size[1 - k].min(34.);
            ui.painter().rect_filled(
                Rect::from_center_size(mid, size),
                2,
                if hot { t.accent } else { t.muted },
            );
            if response.double_clicked() {
                self.cuts[id] = d.origin.clamp(d.min, d.max) - d.origin;
            } else if response.dragged()
                && let Some(p) = response.interact_pointer_pos()
            {
                self.cuts[id] = ((p[k] - parent.min[k]) / parent.size()[k].max(1.))
                    .clamp(d.min, d.max)
                    - d.origin;
            } else {
                continue;
            }
            ui.ctx().request_repaint();
        }
        for (slot, &tile) in g.tiles.iter().enumerate() {
            let r = rect(area, tile);
            let mid = r.right_top() + vec2(-21., 18.);
            let grip = Rect::from_center_size(mid, vec2(26., 23.));
            let resp = ui
                .interact(grip, ui.id().with(("move_chart", slot)), Sense::drag())
                .on_hover_cursor(CursorIcon::Grab)
                .on_hover_text("Drag onto another chart to swap places");
            let moving = resp.dragged() || resp.drag_stopped();
            let color = if moving || resp.hovered() {
                t.accent
            } else {
                t.muted
            };
            ui.painter().rect_filled(grip, 5, t.panel);
            for x in [-3., 3.] {
                for y in [-5., 0., 5.] {
                    ui.painter().circle_filled(mid + vec2(x, y), 1.45, color);
                }
            }
            if moving {
                ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                if let Some(pointer) = ui.input(|i| i.pointer.latest_pos())
                    && let Some(to) = g
                        .tiles
                        .iter()
                        .position(|&v| rect(area, v).contains(pointer))
                    && to != slot
                {
                    let dest = rect(area, g.tiles[to]).shrink(3.);
                    ui.painter()
                        .rect_filled(dest, 4, t.accent.gamma_multiply(0.1));
                    ui.painter()
                        .rect_stroke(dest, 4, (2., t.accent), StrokeKind::Inside);
                    if resp.drag_stopped() {
                        self.positions.swap(slot, to);
                        ui.ctx().request_repaint();
                    }
                }
            }
        }
    }
}
