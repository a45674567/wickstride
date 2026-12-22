//! Quick market layouts share the full desktop's charts, feeds and replay clock.
use super::*;

pub const QUICK: [(usize, &str); 4] = [(0, "Single"), (1, "Columns"), (2, "Rows"), (9, "Grid")];

pub struct Draft {
    layout: usize,
    peers: String,
    compare: bool,
    error: String,
}

impl Draft {
    pub fn from_workspace(w: &Workspace) -> Self {
        let mut peers = w.returns.clone();
        if peers.is_empty() {
            peers = w.linked_draft.clone();
        }
        if peers.is_empty() {
            for i in 1..layouts::tiles(w.layout).len() {
                let name = w.pane(i);
                if name != w.symbol && !peers.iter().any(|s| s == name) {
                    peers.push(name.to_owned());
                }
            }
        }
        if peers.is_empty() {
            peers.extend(w.watch.iter().filter(|s| **s != w.symbol).take(3).cloned());
        }
        Self {
            layout: if QUICK.iter().any(|&(id, _)| w.layout == id) {
                w.layout
            } else {
                0
            },
            peers: peers.join(", "),
            compare: !w.returns.is_empty(),
            error: String::new(),
        }
    }

    fn apply(&self, w: &mut Workspace) -> Result<(), String> {
        let count = layouts::tiles(self.layout).len() - 1;
        let names = self
            .peers
            .split(',')
            .map(|s| s.trim().to_ascii_uppercase())
            .filter(|s| !s.is_empty())
            .take(if self.compare { 4 } else { count })
            .collect::<Vec<_>>();
        if names.len() < count
            || names.len() > 3
            || (self.compare && names.is_empty())
            || names
                .iter()
                .enumerate()
                .any(|(i, s)| !feed::valid_ticker(s) || *s == w.symbol || names[..i].contains(s))
        {
            return Err(format!(
                "Choose {} to 3 distinct peers, excluding {}.",
                count.max(1),
                w.symbol
            ));
        }
        if w.layout != self.layout {
            w.set_layout(self.layout);
        }
        w.pane_venue = w.venue;
        w.pane_symbols = Default::default();
        for (slot, name) in w.pane_symbols.iter_mut().zip(names.iter().take(count)) {
            *slot = Some(name.clone());
        }
        if !names.is_empty() {
            w.linked_draft = names.clone();
        }
        w.returns = if self.compare { names } else { vec![] };
        w.sync_time = true;
        w.link_intervals = true;
        w.intervals = [w.intervals[0]; 8];
        if matches!(w.style, Style::Renko | Style::Heikin) {
            w.style = Style::Candles;
        }
        Ok(())
    }
}

impl App {
    pub fn linked_dialog(&mut self, ctx: &Context, t: Theme) {
        let Some(mut draft) = self.linked.take() else {
            return;
        };
        let mut close = false;
        let modal = Modal::new(Id::new("linked-dialog")).show(ctx, |ui| {
            ui.set_width(406.);
            ui.heading("Linked charts");
            ui.label(format!("{}   ·   {:?}   ·   {}   ·   UTC",self.w.symbol,self.w.venue,interval(self.w.intervals[0])));
            ui.add_space(8.);
            ui.horizontal(|ui|{
                for (id,title) in QUICK {ui.selectable_value(&mut draft.layout,id,title);}
            });
            ui.checkbox(&mut draft.compare,"Compare returns on the primary chart");
            if draft.compare || draft.layout!=0 {
                ui.label("Peer tickers");
                ui.add(TextEdit::singleline(&mut draft.peers).desired_width(f32::INFINITY).char_limit(110));
                ui.colored_label(t.muted,"Columns and Rows use the first ticker. Grid uses three. Separate tickers with commas. Comparison lines use all listed tickers.");
                if self.w.venue!=Venue::Demo {
                    ui.colored_label(t.amber,"Each new ticker loads market data. Provider fees may apply.");
                }
            }
            if !draft.error.is_empty(){ui.colored_label(t.down,&draft.error);}
            ui.add_space(6.);
            ui.horizontal(|ui|{
                if ui.button("Apply layout").clicked(){
                    match draft.apply(&mut self.w){
                        Ok(())=>{
                            self.active=0;self.driver=0;self.reset_view();self.invalidate();
                            self.panel=Panel::Chart;close=true;
                        }
                        Err(e)=>draft.error=e,
                    }
                }
                close|=ui.button("Cancel").clicked();
            });
        });
        if !close && !modal.should_close() {
            self.linked = Some(draft);
        }
    }

    pub fn open_linked(&mut self) {
        if self.w.venue == Venue::File || self.replay.is_some() && self.w.venue != Venue::Demo {
            self.notice =
                "Use linked charts on Demo or exit replay and select an online source.".into();
            return;
        }
        self.playing = false;
        self.linked = Some(Draft::from_workspace(&self.w));
    }

    pub fn page(&mut self, back: bool) {
        let i = self.active;
        let n = aggregate(self.pane_data(i), self.w.intervals[i]).len();
        let view = &mut self.view[i];
        let count = view.count.max(1.).min(n as f32);
        view.offset = (view.offset + count * if back { 0.5 } else { -0.5 })
            .clamp(0., (n as f32 - count).max(0.));
        self.driver = i;
    }
}

pub struct Returns<'a> {
    pub primary: &'a [Bar],
    pub peers: Vec<(&'a str, &'a [Bar])>,
    pub minutes: i64,
}
pub struct Curve<'a> {
    pub name: &'a str,
    pub values: Vec<f64>,
    pub change: f64,
}

impl<'a> Returns<'a> {
    // Align source bars before aggregation, including on a partially replayed bar.
    pub fn project(&self, window: &[Bar]) -> Result<Vec<Curve<'a>>, String> {
        let step = self.minutes * 60_000;
        let first = window.first().ok_or("No visible candles")?.t;
        let limit = window.last().unwrap().t + step;
        let mut inputs = vec![self.primary];
        inputs.extend(self.peers.iter().map(|(_, bars)| *bars));
        for slice in &mut inputs {
            *slice = &slice
                [slice.partition_point(|b| b.t < first)..slice.partition_point(|b| b.t < limit)];
        }
        let shared = engine::compare::compare(&inputs, Some(self.minutes), window.len())?;
        let base = shared.series[0].closes[0];
        let indices = shared
            .timestamps
            .iter()
            .map(|time| window.partition_point(|b| b.t < time / step * step))
            .collect::<Vec<_>>();
        let mut result = vec![];
        for ((name, _), series) in self.peers.iter().zip(shared.series.iter().skip(1)) {
            let mut values = vec![f64::NAN; window.len()];
            for (&idx, change) in indices.iter().zip(&series.returns_pct) {
                values[idx] = base * (1. + change / 100.);
            }
            result.push(Curve {
                name,
                values,
                change: *series.returns_pct.last().unwrap(),
            });
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quick_layout_round_trip_and_invalid_input() {
        let mut w = Workspace::default();
        let mut draft = Draft::from_workspace(&w);
        draft.layout = 9;
        draft.compare = true;
        draft.apply(&mut w).unwrap();
        assert_eq!(w.pane(3), "BNBUSDT");
        assert!(w.sync_time && w.link_intervals);
        let data = serde_json::to_string(&w).unwrap();
        let restored: Workspace = serde_json::from_str(&data).unwrap();
        assert!(restored.validate());
        assert_eq!(restored.returns, ["ETHUSDT", "SOLUSDT", "BNBUSDT"]);
        draft.peers = "ETH,eth,SOL".into();
        assert!(draft.apply(&mut w).is_err());
        assert_eq!(serde_json::to_string(&w).unwrap(), data);
        draft.layout = 0;
        draft.peers = "ETH".into();
        draft.apply(&mut w).unwrap();
        assert_eq!(w.returns, ["ETH"]);
        assert_eq!(w.layout, 0);
    }
    #[test]
    fn overlays_obey_gaps_zoom_and_partial_replay() {
        let a = engine::sample("BTCUSDT", 23);
        let mut b = engine::sample("ETHUSDT", 40);
        b.drain(10..15);
        let win = aggregate(&a, 5);
        let r = Returns {
            primary: &a,
            peers: vec![("ETHUSDT", &b)],
            minutes: 5,
        };
        let result = r.project(&win[1..]).unwrap();
        let v = &result[0].values;
        assert_eq!(v[0], a[9].c);
        assert!(v[1].is_nan());
        assert!((v[3] - a[9].c * b[17].c / b[9].c).abs() < 1e-8);
    }
}
