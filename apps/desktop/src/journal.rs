use super::*;
use serde::{Deserialize, Serialize};
/// Capture the actual last visible bars, including any still-forming candle.
/// Review never reaches into the current feed, even after a later correction.
#[derive(Serialize, Deserialize)]
pub struct Capture {
    symbol: String,
    key: String,
    minute: i64,
    style: Style,
    overlay: String,
    study: String,
    drawings: Vec<Drawing>,
    data: Vec<Bar>,
    depth: Option<engine::flow::Depth>,
    delta: Option<f64>,
    script: Option<pine::Output>,
    pub(super) price: f64,
}
pub struct Review {
    pub record: Capture,
    pub view: chart::View,
}
impl App {
    pub fn snapshot(&self) -> Capture {
        let id = self.w.key();
        let primary = self.w.pane(self.active) == self.w.symbol;
        let minute = if primary {
            self.minutes()
        } else {
            self.w.intervals[0]
        };
        let mut b = aggregate(self.visible(), minute);
        let start = b.len().saturating_sub(2000);
        let flow =
            self.replay.is_none() && matches!(self.status.as_str(), "Streaming" | "Polling • 5s");
        let script = if primary
            && start == 0
            && !self.script_dirty
            && self.job.is_none()
            && self.w.style != Style::Renko
        {
            self.result.clone()
        } else {
            None
        };
        b.drain(..start);
        Capture {
            symbol: self.w.symbol.clone(),
            minute,
            key: id.clone(),
            style: self.w.style,
            overlay: self.w.overlay.clone(),
            study: self.w.study.clone(),
            drawings: self
                .w
                .drawings
                .iter()
                .filter(|d| d.symbol == id)
                .cloned()
                .collect(),
            data: analysis::transform(&b, self.w.style),
            depth: if flow {
                self.flow.books.back().cloned()
            } else {
                None
            },
            delta: flow.then_some(self.flow.delta),
            script,
            price: self.visible().last().map_or(0., |b| b.c),
        }
    }
    pub fn review_window(&mut self, ctx: &Context, t: Theme) {
        let Some(review) = self.review.as_mut() else {
            return;
        };
        let c = &review.record;
        let mut close = false;
        ctx.show_viewport_immediate(
            ViewportId::from_hash_of("review"),
            ViewportBuilder::default()
                .with_title("Trade review")
                .with_inner_size([1000., 650.]),
            |child, _| {
                if child.input(|i| i.viewport().close_requested()) {
                    close = true
                }
                TopBottomPanel::top("entry-header").show(child, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.strong("Recorded at entry");
                        ui.label(&c.key);
                        ui.monospace(price(c.price));
                        if let Some(last) = c.data.last() {
                            ui.label(when(last.t, "%F %R UTC"));
                        } else {
                            ui.label("No bricks formed");
                        }
                        if ui.button("Close review").clicked() {
                            close = true
                        }
                    });
                });
                if let Some(book) = &c.depth {
                    SidePanel::right("snapshot")
                        .default_width(206.)
                        .show(child, |ui| {
                            ui.heading("Recorded book");
                            ui.label(when(book.time, "%T UTC"));
                            if let Some(d) = c.delta {
                                ui.label(format!("Trade delta {d:+.4}"));
                            }
                            ScrollArea::vertical().show(ui, |ui| {
                                for (label, side, color) in
                                    [("Ask", &book.asks, t.down), ("Bid", &book.bids, t.up)]
                                {
                                    for (p, v) in side.iter().take(12) {
                                        ui.colored_label(
                                            color,
                                            RichText::new(format!(
                                                "{label} {:>10}  {v:.4}",
                                                price(*p)
                                            ))
                                            .monospace(),
                                        );
                                    }
                                }
                            });
                        });
                }
                CentralPanel::default().show(child, |ui| {
                    chart::Chart {
                        returns: None,
                        data: &c.data,
                        label: format!("{}   ·   {}", c.symbol, interval(c.minute)),
                        id: &c.key,
                        style: c.style,
                        overlay: &c.overlay,
                        study: &c.study,
                        profile: false,
                        volume: true,
                        script: c.script.as_ref(),
                        account: None,
                        drawings: &c.drawings,
                        tool: 0,
                        ink: Default::default(),
                        selected: None,
                        snap: false,
                        text: "",
                        active: true,
                        single: true,
                        cross: None,
                        alert: Some(c.price),
                    }
                    .show(
                        ui,
                        ui.available_rect_before_wrap(),
                        0,
                        &mut review.view,
                        t,
                    );
                });
            },
        );
        if close {
            self.review = None
        }
    }
}
