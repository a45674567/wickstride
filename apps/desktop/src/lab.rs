use super::*;
use engine::research::{self, Lab, Study};

#[derive(Default)]
pub struct Scanner {
    active: Option<Receiver<(String, Result<Study, String>)>>,
    rows: Vec<(String, Result<Study, String>)>,
    above: bool,
    threshold: f64,
    positive: bool,
}
impl Scanner {
    fn scan(&mut self, watch: Vec<String>, venue: Venue) {
        let (tx, rx) = channel();
        self.rows.clear();
        self.active = Some(rx);
        tokio::spawn(async move {
            let client = feed::client();
            for s in watch.into_iter().take(25) {
                if tx
                    .send((
                        s.clone(),
                        feed::history(&client, venue, &s).await.and_then(|b| {
                            research::screen(&b).ok_or_else(|| "Need 26 bars".into())
                        }),
                    ))
                    .is_err()
                {
                    break;
                }
                if venue != Venue::Demo {
                    tokio::time::sleep(Duration::from_millis(750)).await;
                }
            }
        });
    }
}
impl App {
    pub fn scanner(&mut self, ui: &mut Ui, t: Theme) {
        if self.replay.is_some() || self.w.venue == Venue::File {
            ui.label("Exit replay and choose a market source to scan.");
            return;
        }
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(self.scanner.active.is_none(), Button::new("Scan watchlist"))
                .clicked()
            {
                self.scanner.scan(self.w.watch.clone(), self.w.venue)
            }
            ui.checkbox(&mut self.scanner.above, "Above EMA 26");
            ui.checkbox(&mut self.scanner.positive, "Gainers");
            ui.add(Slider::new(&mut self.scanner.threshold, 0.0..=100.).text("Minimum RSI"));
        });
        ui.colored_label(t.muted,"First 25 symbols, ranked by 24-bar return. Each symbol uses one history request from the selected source.");
        if let Some(rx) = &self.scanner.active {
            loop {
                match rx.try_recv() {
                    Ok(row) => self.scanner.rows.push(row),
                    Err(std::sync::mpsc::TryRecvError::Empty) => {
                        ui.ctx().request_repaint_after(Duration::from_millis(150));
                        ui.spinner();
                        break;
                    }
                    Err(_) => {
                        self.scanner.active = None;
                        break;
                    }
                }
            }
            self.scanner.rows.sort_by(|a, b| {
                let change =
                    |x: &Result<Study, String>| x.as_ref().map_or(f64::NEG_INFINITY, |v| v.change);
                change(&b.1).total_cmp(&change(&a.1))
            });
        }
        let mut select = None;
        ScrollArea::horizontal().show(ui, |ui| {
            Grid::new("scanner")
                .striped(true)
                .min_col_width(80.)
                .show(ui, |ui| {
                    for label in ["Symbol", "Last", "Change", "RSI 14", "Volume", "EMA 26"] {
                        ui.strong(label);
                    }
                    ui.end_row();
                    for (s, val) in &self.scanner.rows {
                        match val {
                            Ok(v) => {
                                if v.rsi < self.scanner.threshold
                                    || self.scanner.above && !v.above
                                    || self.scanner.positive && v.change <= 0.
                                {
                                    continue;
                                }
                                if ui.button(s).clicked() {
                                    select = Some(s.clone())
                                }
                                ui.monospace(price(v.price));
                                ui.colored_label(
                                    t.direction(v.change > 0.),
                                    format!("{:+.2}%", v.change),
                                );
                                ui.monospace(format!("{:.1}", v.rsi));
                                ui.monospace(format!("{:.2}", v.volume));
                                ui.label(if v.above { "Above" } else { "Below" });
                            }
                            Err(e) => {
                                ui.label(s);
                                ui.colored_label(t.amber, e);
                            }
                        }
                        ui.end_row();
                    }
                });
        });
        if let Some(s) = select {
            self.switch(s)
        }
    }
    pub fn lab(&mut self, ui: &mut Ui, t: Theme) {
        ui.horizontal_wrapped(|ui| {
            if ui.button("Test nine EMA pairs").clicked() {
                let b = aggregate(self.pane_data(self.active), self.minutes());
                self.lab = Some(research::study(
                    &b,
                    self.w.fee + self.w.slippage,
                    self.minutes(),
                ));
            }
            ui.label(format!(
                "Long only   ·   {} bps per side   ·   Next open fills",
                self.w.fee + self.w.slippage
            ));
        });
        ui.colored_label(t.muted,"Snapshot of visible history. Each fold starts with cash. Ranking uses only earlier bars. Re-run after changing costs.");
        match &self.lab {
            Some(Ok(Lab {
                trials,
                folds,
                out_pct,
            })) => {
                ui.strong(format!("Walk-forward return   {out_pct:+.2}%"));
                Grid::new("walk")
                    .striped(true)
                    .min_col_width(95.)
                    .show(ui, |ui| {
                        for s in [
                            "From (UTC)",
                            "Through",
                            "Fast / slow",
                            "Training",
                            "Next window",
                        ] {
                            ui.strong(s);
                        }
                        ui.end_row();
                        for f in folds {
                            ui.monospace(when(f.from, "%d %b %H:%M"));
                            ui.monospace(when(f.to, "%d %b %H:%M"));
                            ui.monospace(format!("{} / {}", f.best.0, f.best.1));
                            ui.monospace(format!("{:+.2}%", f.train_pct));
                            ui.colored_label(
                                t.direction(f.test_pct >= 0.),
                                format!("{:+.2}%", f.test_pct),
                            );
                            ui.end_row();
                        }
                    });
                ui.separator();
                ui.strong("Fixed split comparison");
                Grid::new("compare")
                    .striped(true)
                    .min_col_width(95.)
                    .show(ui, |ui| {
                        for s in [
                            "Fast / slow",
                            "Entries",
                            "First 75%",
                            "Drawdown",
                            "Final 25%",
                        ] {
                            ui.strong(s);
                        }
                        ui.end_row();
                        for f in trials {
                            ui.monospace(format!("{} / {}", f.pair.0, f.pair.1));
                            ui.monospace(f.trades.to_string());
                            ui.monospace(format!("{:+.2}%", f.score.net / 100.));
                            ui.monospace(format!("{:.2}%", f.score.drawdown));
                            ui.colored_label(
                                t.direction(f.holdout.net >= 0.),
                                format!("{:+.2}%", f.holdout.net / 100.),
                            );
                            ui.end_row();
                        }
                    });
            }
            Some(Err(e)) => {
                ui.colored_label(t.amber, e);
            }
            None => {
                ui.label(
                    "The test uses four expanding training windows and four out-of-sample periods.",
                );
            }
        }
    }
}
