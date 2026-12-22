use super::*;
use serde::{Deserialize, Serialize};

#[derive(Debug, Copy, Clone, PartialEq, Serialize, Deserialize)]
pub struct Ink {
    pub color: usize,
    pub width: f32,
    pub reward: f32,
}
impl Default for Ink {
    fn default() -> Self {
        Self {
            color: 0,
            width: 1.5,
            reward: 2.,
        }
    }
}
impl Ink {
    pub fn valid(self) -> bool {
        self.color < 6 && (1.0..=5.).contains(&self.width) && (0.5..=10.).contains(&self.reward)
    }
    pub fn paint(self, t: Theme) -> Color32 {
        [t.accent, t.violet, t.amber, t.up, t.down, t.text]
            .get(self.color)
            .copied()
            .unwrap_or(t.accent)
    }
    fn controls(&mut self, ui: &mut Ui, t: Theme, kind: usize) {
        for (idx, name) in ["Accent", "Violet", "Amber", "Positive", "Negative", "Text"]
            .iter()
            .enumerate()
        {
            let color = Self {
                color: idx,
                ..*self
            }
            .paint(t);
            let selected = self.color == idx;
            let (rect, response) = ui.allocate_exact_size(vec2(24., 26.), Sense::click());
            response.widget_info(|| {
                WidgetInfo::selected(WidgetType::SelectableLabel, true, selected, *name)
            });
            ui.painter().circle_filled(rect.center(), 7., color);
            if selected || response.hovered() || response.has_focus() {
                ui.painter().circle_stroke(
                    rect.center(),
                    10.,
                    (1.5, if selected { t.text } else { t.muted }),
                );
            }
            if response.on_hover_text(*name).clicked() {
                self.color = idx;
            }
        }
        if kind != 11 {
            ui.add(
                DragValue::new(&mut self.width)
                    .range(1.0..=5.)
                    .speed(0.05)
                    .suffix(" px"),
            )
            .on_hover_text("Line width");
        }
        if matches!(kind, 16 | 17) {
            ui.label("Reward / risk");
            ui.add(
                DragValue::new(&mut self.reward)
                    .range(0.5..=10.)
                    .speed(0.1)
                    .suffix(" : 1"),
            );
        }
    }
}

pub fn magnet(bar: &Bar, price: f64) -> f64 {
    [bar.o, bar.h, bar.l, bar.c]
        .into_iter()
        .min_by(|a, b| (price - a).abs().total_cmp(&(price - b).abs()))
        .unwrap()
}

impl Drawing {
    pub fn visible(&self, id: &str, last: i64) -> bool {
        self.symbol == id && self.points.len() >= 2 && self.points.iter().all(|p| p.0 <= last)
    }
    pub fn anchors(&self) -> &[(i64, f64)] {
        match self.kind {
            3..=5 | 9 | 12 | 13 => &self.points[..1],
            11 => &self.points[1..2],
            _ => &self.points,
        }
    }
    pub fn anchor_index(&self, idx: usize) -> usize {
        if self.kind == 11 { 1 } else { idx }
    }
}

// Store only the affected drawing. A deletion re-inserts at its original layer.
struct Edit {
    index: usize,
    before: Option<Drawing>,
    after: Option<Drawing>,
}
impl Edit {
    fn apply(&self, list: &mut Vec<Drawing>, forward: bool) -> Option<usize> {
        let (remove, add) = if forward {
            (&self.before, &self.after)
        } else {
            (&self.after, &self.before)
        };
        if remove.is_some() {
            list.remove(self.index);
        }
        add.as_ref().map(|d| {
            list.insert(self.index, d.clone());
            self.index
        })
    }
}

#[derive(Default)]
pub struct History {
    pub selected: Option<usize>,
    undo: Vec<Edit>,
    redo: Vec<Edit>,
}

impl History {
    pub fn change(&mut self, list: &mut Vec<Drawing>, idx: Option<usize>, after: Option<Drawing>) {
        let index = idx.unwrap_or(list.len());
        let before = list.get(index).cloned();
        if before == after {
            return;
        }
        let edit = Edit {
            index,
            before,
            after,
        };
        self.selected = edit.apply(list, true);
        self.undo.push(edit);
        if self.undo.len() > 128 {
            self.undo.remove(0);
        }
        self.redo.clear();
    }
    fn step(&mut self, list: &mut Vec<Drawing>, forward: bool) {
        let (src, dest) = if forward {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        if let Some(edit) = src.pop() {
            self.selected = edit.apply(list, forward);
            dest.push(edit);
        }
    }
}
impl App {
    pub fn cancel_drawing(&mut self) {
        self.history.selected = None;
        self.tool = 0;
        for v in &mut self.view {
            v.draft = None;
            v.edit = None;
        }
    }
    pub fn undo(&mut self) {
        self.cancel_drawing();
        self.history.step(&mut self.w.drawings, false);
    }
    pub fn redo(&mut self) {
        self.cancel_drawing();
        self.history.step(&mut self.w.drawings, true);
    }
    fn current_drawing(&self, i: usize) -> bool {
        let id = format!("{:?} / {}", self.w.venue, self.w.pane(self.active));
        !self.w.hide_drawings
            && self
                .pane_data(self.active)
                .last()
                .is_some_and(|bar| self.w.drawings[i].visible(&id, bar.t))
    }
    pub fn delete_drawing(&mut self) {
        if let Some(i) = self.history.selected
            && self.current_drawing(i)
            && !self.w.drawings[i].locked
        {
            self.cancel_drawing();
            self.history.change(&mut self.w.drawings, Some(i), None);
        }
    }
    pub fn drawing_menu(&mut self, ui: &mut Ui) {
        ui.menu_button(
            if self.w.hide_drawings {
                "Drawings hidden"
            } else {
                "Drawings"
            },
            |ui| {
                if ui
                    .checkbox(&mut self.w.hide_drawings, "Hide drawings")
                    .changed()
                {
                    self.cancel_drawing();
                }
                ui.checkbox(&mut self.w.snap, "Snap to OHLC");
                ui.separator();
                let mut any = false;
                ScrollArea::vertical().max_height(260.).show(ui, |ui| {
                    for i in (0..self.w.drawings.len()).rev() {
                        if !self.current_drawing(i) {
                            continue;
                        }
                        any = true;
                        let d = &self.w.drawings[i];
                        let name = format!(
                            "{}   {}   {}",
                            i + 1,
                            chart::TOOLS[d.kind],
                            if d.locked { "Locked" } else { "" }
                        );
                        if ui
                            .selectable_label(self.history.selected == Some(i), name)
                            .clicked()
                        {
                            self.cancel_drawing();
                            self.history.selected = Some(i);
                            ui.close_menu();
                        }
                    }
                });
                if !any && !self.w.hide_drawings {
                    ui.weak("No drawings for this symbol");
                }
            },
        );
    }
    pub fn drawing_controls(&mut self, ui: &mut Ui, t: Theme) {
        if self.tool > 0 {
            ui.horizontal_wrapped(|ui| {
                ui.strong(chart::TOOLS[self.tool]);
                if matches!(self.tool, 11 | 14) {
                    ui.add(TextEdit::singleline(&mut self.text).desired_width(140.));
                }
                self.w.ink.controls(ui, t, self.tool);
                ui.checkbox(&mut self.w.snap, "Snap to OHLC");
                ui.colored_label(t.muted, "Drag on the chart");
                if ui.button("Cancel").clicked() {
                    self.cancel_drawing();
                }
            });
        } else if let Some(i) = self.history.selected {
            if !self.current_drawing(i) {
                self.history.selected = None;
                return;
            }
            let mut d = self.w.drawings[i].clone();
            ui.horizontal_wrapped(|ui| {
                ui.strong(chart::TOOLS[d.kind]);
                if !d.locked {
                    if matches!(d.kind, 11 | 14) {
                        ui.add(TextEdit::singleline(&mut d.text).desired_width(140.));
                    }
                    d.ink.controls(ui, t, d.kind);
                    ui.checkbox(&mut self.w.snap, "Snap to OHLC");
                }
                ui.checkbox(&mut d.locked, "Lock");
                if d != self.w.drawings[i] {
                    self.history
                        .change(&mut self.w.drawings, Some(i), Some(d.clone()));
                }
                if ui.add_enabled(!d.locked, Button::new("Delete")).clicked() {
                    self.delete_drawing();
                }
                if ui.button("Done").clicked() {
                    self.cancel_drawing();
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edits_undo_redo_and_branch_without_moving_layers() {
        let mut h = History::default();
        let d = Drawing {
            kind: 1,
            ..Default::default()
        };
        let mut list = vec![
            d.clone(),
            Drawing {
                kind: 3,
                ..Default::default()
            },
        ];
        h.change(
            &mut list,
            Some(0),
            Some(Drawing {
                locked: true,
                ..d.clone()
            }),
        );
        h.change(&mut list, Some(1), None);
        h.step(&mut list, false);
        h.step(&mut list, false);
        assert_eq!(list[0], d);
        h.step(&mut list, true);
        assert!(list[0].locked);
        h.change(&mut list, None, Some(d));
        h.step(&mut list, true);
        assert_eq!(list[1].kind, 3);
        assert_eq!(list.len(), 3);
    }
    #[test]
    fn legacy_and_replay_drawings() {
        let d: Drawing =
            serde_json::from_str(r#"{"kind":1,"symbol":"BTC","points":[[1,4],[3,4]],"text":""}"#)
                .unwrap();
        assert_eq!(d.ink, Ink::default());
        assert!(!d.visible("BTC", 2));
        assert!(d.visible("BTC", 3));
        let b = engine::sample("BTCUSDT", 1)[0];
        assert_eq!(magnet(&b, b.h + 1.), b.h);
    }
}
