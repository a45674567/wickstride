use super::*;
use engine::paper::{Kind, Ticket};

#[derive(Default, Clone, Copy, PartialEq)]
enum Type {
    #[default]
    Market,
    Limit,
    Stop,
    Exits,
}
#[derive(Default)]
pub struct Editor {
    kind: Type,
    sell: bool,
    trigger: f64,
    target: f64,
}

fn price_field(ui: &mut Ui, label: &str, p: &mut f64, close: f64) {
    let decimals = if close < 0.01 {
        8
    } else if close < 100. {
        5
    } else {
        2
    };
    let response = ui.label(label);
    ui.add(
        DragValue::new(p)
            .speed((close * 0.00002).max(1e-8))
            .range(1e-10..=1e12)
            .min_decimals(decimals)
            .max_decimals(10),
    )
    .labelled_by(response.id);
}

pub fn levels(k: Kind) -> Vec<(&'static str, f64)> {
    match k {
        Kind::Market => vec![],
        Kind::Limit(p) => vec![("Limit", p)],
        Kind::Stop(p) => vec![("Stop", p)],
        Kind::Exits { stop, target } => vec![("Stop", stop), ("Target", target)],
    }
}

impl Editor {
    fn ticket(
        &mut self,
        ui: &mut Ui,
        t: Theme,
        bar: Bar,
        w: &mut Workspace,
        key: &str,
        quantity: &mut f64,
    ) -> Option<Ticket> {
        let replay = key.starts_with("Replay / ");
        let account = &w.books[key];
        let mut submit = None;
        if !replay {
            self.kind = Type::Market;
        }
        let last = (self.kind, self.sell);
        ui.horizontal_wrapped(|ui| {
            if replay {
                for (k, label) in [
                    (Type::Market, "Market"),
                    (Type::Limit, "Limit"),
                    (Type::Stop, "Stop"),
                    (Type::Exits, "Paired Exits"),
                ] {
                    ui.selectable_value(&mut self.kind, k, label);
                }
                ui.separator();
            }
            if self.kind == Type::Exits {
                self.sell = true;
                ui.strong("Sell");
            } else {
                ui.selectable_value(&mut self.sell, false, "Buy");
                ui.selectable_value(&mut self.sell, true, "Sell");
            }
            if (self.kind, self.sell) != last || self.trigger == 0. {
                let above = matches!(
                    (self.kind, self.sell),
                    (Type::Limit, true) | (Type::Stop, false)
                );
                self.trigger = bar.c * if above { 1.005 } else { 0.995 };
                self.target = bar.c * 1.01;
            }
            let label = ui.label("Units");
            ui.add(
                DragValue::new(quantity)
                    .speed(0.001)
                    .range(1e-10..=1e10)
                    .max_decimals(10),
            )
            .labelled_by(label.id);
            if self.sell
                && account.qty.is_sign_positive()
                && !account.qty.is_zero()
                && ui.button("All").clicked()
            {
                *quantity = f64::try_from(account.qty).unwrap_or_default();
            }
            if self.kind != Type::Market {
                price_field(
                    ui,
                    if self.kind == Type::Limit {
                        "Limit"
                    } else {
                        "Stop"
                    },
                    &mut self.trigger,
                    bar.c,
                );
            }
            if self.kind == Type::Exits {
                price_field(ui, "Target", &mut self.target, bar.c);
            }
        });
        ui.horizontal_wrapped(|ui|{
            for (name,value) in [("Fee",&mut w.fee),("Slippage",&mut w.slippage)]{
                let label=ui.label(name);
                ui.add(DragValue::new(value).range(0..=1000).suffix(" bps")).labelled_by(label.id);
            }
            let label=ui.label("Exposure cap");
            ui.add(DragValue::new(&mut w.max_exposure).range(1..=100).suffix("%")).labelled_by(label.id)
                .on_hover_text("Maximum position value as a share of paper equity after a buy. Sells can always reduce exposure.");
            ui.separator();
            ui.label(format!("Close  {}",price(bar.c)));
            if !replay {ui.colored_label(t.muted,"Enter replay to stage orders.");}
        });
        let kind = match self.kind {
            Type::Market => Kind::Market,
            Type::Limit => Kind::Limit(self.trigger),
            Type::Stop => Kind::Stop(self.trigger),
            Type::Exits => Kind::Exits {
                stop: self.trigger,
                target: self.target,
            },
        };
        let order = Ticket {
            kind,
            size: if self.sell { -*quantity } else { *quantity },
            fee_bps: w.fee,
            slip_bps: w.slippage,
            max_exposure: w.max_exposure,
        };
        let preview = account.preview(&w.key(), bar, order);
        ui.horizontal_wrapped(|ui| {
            let action = match self.kind {
                Type::Market if self.sell => "Paper Sell",
                Type::Market => "Paper Buy",
                Type::Exits => "Place Paired Exits",
                _ if self.sell => "Place Sell Order",
                _ => "Place Buy Order",
            };
            if ui
                .add_enabled(
                    preview.is_ok(),
                    Button::new(RichText::new(action).strong().color(t.bg)).fill(t.accent),
                )
                .clicked()
            {
                submit = Some(order);
            }
            match preview {
                Ok(f) => {
                    let amount = (f.price * f.qty).abs();
                    ui.monospace(format!("Value {amount:.2}    Fee {:.4}", f.fee));
                    if self.sell {
                        ui.monospace(format!("Est. P&L {:+.2}", f.pnl));
                    }
                    if self.kind == Type::Exits {
                        ui.colored_label(
                            t.muted,
                            "Estimate at stop. First exit cancels the other.",
                        );
                    } else if self.kind != Type::Market {
                        ui.colored_label(t.muted, "Estimate at trigger. Fills start next bar.");
                    }
                }
                Err(e) => {
                    ui.colored_label(t.amber, e);
                }
            }
        });
        submit
    }
}

impl App {
    fn capture_fill(&mut self, key: &str, index: usize) {
        let mut saved = self.snapshot();
        saved.price = f64::try_from(self.w.books[key].fills[index].price).unwrap_or(saved.price);
        if let Some(db) = &self.db
            && let Err(e) = db.put(&format!("snapshot/{key}/{index}"), &saved)
        {
            self.notice = e
        }
    }
    pub fn match_replay(&mut self, n: usize) {
        let id = self.w.key();
        let key = format!("Replay / {id}");
        let Some(book) = self.w.books.get_mut(&key) else {
            return;
        };
        if book.pending.is_none() {
            return;
        }
        if let Err(e) = book.reconcile(&id) {
            self.notice = e;
            self.playing = false;
            return;
        }
        let Some((time, result)) = book.advance(&id, &self.bars[..n]) else {
            return;
        };
        self.playing = false;
        self.hold_seek = true;
        self.order = Default::default();
        // Stop on the actual execution candle, even on a jump spanning thousands of bars.
        self.replay = Some(self.bars.partition_point(|b| b.t <= time));
        match result {
            Ok(index) => {
                let f = &book.fills[index];
                self.notice = format!("Replay {} filled at {:.5}", f.kind.label(), f.price);
                self.capture_fill(&key, index);
            }
            Err(e) => self.notice = format!("Order rejected • {e}"),
        }
        self.save_workspace();
    }
    pub fn paper(&mut self, ui: &mut Ui, t: Theme) {
        let Some(bar) = self.visible().last().copied() else {
            ui.label("Load a chart first.");
            return;
        };
        let id = self.w.key();
        let mode = if self.replay.is_some() {
            "Replay"
        } else {
            "Paper"
        };
        let key = format!("{mode} / {id}");
        let mut restore = None;
        let account = self.w.books.entry(key.clone()).or_default();
        if let Some(stamp) = account.checkpoint().filter(|s| *s > bar.t) {
            ui.label("Account history is hidden while viewing earlier bars.");
            let n = self.bars.partition_point(|b| b.t <= stamp);
            if self.replay.is_some()
                && n > 0
                && self.bars[n - 1].t == stamp
                && ui.button("Resume at last account event").clicked()
            {
                self.seek(n)
            }
            return;
        }
        let equity = account.mark(bar.c);
        let open = account.unrealized(bar.c) + 0.;
        let realized = account
            .fills
            .iter()
            .map(|f| f64::try_from(f.pnl).unwrap_or_default())
            .sum::<f64>()
            + 0.;
        let exposure = if equity > 0. {
            100. * (1. - f64::try_from(account.cash).unwrap_or_default() / equity)
        } else {
            0.
        };
        let valid = account.reconcile(&id);
        ui.horizontal_wrapped(|ui|{
            ui.strong(format!("{mode}  ·  {}",self.w.symbol));
            ui.monospace(format!("Equity {equity:.2}    Cash {:.2}    Units {}    Avg {:.4}    Exposure {exposure:.1}%",account.cash.round_dp(2),account.qty.normalize(),account.basis.round_dp(4)));
            ui.colored_label(t.direction(open>=0.),format!("Open {open:+.2}"));
            ui.colored_label(t.direction(realized>=0.),format!("Realized {realized:+.2}"));
            if !account.fills.is_empty() && valid.is_ok(){ui.colored_label(t.muted,"Reconciled").on_hover_text("Rebuilt cash, units, average cost and realized P&L from all fills.");}
        });
        if let Err(e) = valid {
            ui.colored_label(t.down, format!("Trading paused • {e}"));
        } else if self.panel == Panel::Paper {
            if let Some(p) = &account.pending {
                let mut cancel = false;
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(t.accent, RichText::new("Working").strong());
                    ui.label(format!(
                        "{} {} units",
                        if p.ticket.size > 0. { "Buy" } else { "Sell" },
                        p.ticket.size.abs()
                    ));
                    for (label, v) in levels(p.ticket.kind) {
                        ui.monospace(format!("{label} {}", price(v)));
                    }
                    ui.label(when(p.placed, "%F %R UTC"));
                    cancel = ui.button("Cancel Order").clicked();
                });
                ui.colored_label(t.muted,format!("{} bps fee   ·   {} bps slippage   ·   {}% cap   ·   Advance replay to check each source bar.",p.ticket.fee_bps,p.ticket.slip_bps,p.ticket.max_exposure));
                if cancel && account.cancel(bar.t) {
                    self.notice = "Order cancelled".into();
                    self.save_workspace();
                }
            } else {
                if let Some((_, event)) = &account.last_event {
                    ui.colored_label(t.amber, event);
                }
                if let Some(order) =
                    self.order
                        .ticket(ui, t, bar, &mut self.w, &key, &mut self.quantity)
                {
                    let book = self.w.books.get_mut(&key).unwrap();
                    match book.submit(&id, bar, order) {
                        Err(e) => self.notice = e,
                        Ok(()) => {
                            if order.kind == Kind::Market {
                                let index = book.fills.len() - 1;
                                self.notice =
                                    format!("Simulated fill at {:.5}", book.fills[index].price);
                                self.capture_fill(&key, index);
                            } else {
                                self.notice =
                                    format!("{} working from the next bar", order.kind.label());
                            }
                            self.save_workspace();
                        }
                    }
                }
            }
        }
        let account = self.w.books.get_mut(&key).unwrap();
        if account.fills.is_empty() {
            ui.label("Your simulated fills will appear here.");
            return;
        }
        let mut seek = None;
        for (index, f) in account.fills.iter_mut().enumerate().rev() {
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                ui.label(when(f.t, "%d %b %Y %H:%M"));
                ui.colored_label(
                    t.direction(f.qty.is_sign_positive()),
                    format!(
                        "{}   {} @ {:.5}",
                        f.kind.label(),
                        f.qty,
                        f.price.round_dp(5)
                    ),
                );
                ui.monospace(format!(
                    "P&L {:+.2}    Fee {:.4}",
                    f.pnl.round_dp(2),
                    f.fee.round_dp(4)
                ));
                if ui.button("Snapshot").clicked() {
                    restore = Some(index)
                }
                if ui.button("Replay").clicked() {
                    seek = Some(f.t)
                }
            });
            if self.panel == Panel::Journal {
                ui.horizontal_wrapped(|ui| {
                    ui.add(
                        TextEdit::singleline(&mut f.tag)
                            .desired_width(100.)
                            .hint_text("Tag"),
                    );
                    ui.add(
                        TextEdit::singleline(&mut f.note)
                            .desired_width(420.)
                            .hint_text("Trade notes"),
                    );
                });
            }
        }
        if let Some(index) = restore {
            if let Some(record) = self
                .db
                .as_ref()
                .and_then(|db| db.get(&format!("snapshot/{key}/{index}")))
            {
                self.review = Some(journal::Review {
                    record,
                    view: Default::default(),
                });
            } else {
                self.notice = "Snapshot unavailable for this fill".into()
            }
        }
        if let Some(stamp) = seek {
            let n = self.bars.partition_point(|b| b.t <= stamp);
            if n > 0 && self.bars[n - 1].t == stamp {
                self.seek(n);
                self.panel = Panel::Chart
            } else {
                self.notice = "This bar is outside the loaded history".into()
            }
        }
    }
}
