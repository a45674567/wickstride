//! Read the old platform clients' local preferences. Never execute an imported draft.
use super::*;
#[derive(Default)]
struct Preferences {
    favorites: Option<String>,
    peers: Option<String>,
    draft: Option<String>,
}

#[cfg(target_os = "macos")]
fn read() -> Option<Preferences> {
    let path = directories::BaseDirs::new()?
        .home_dir()
        .join("Library/Preferences/org.wickstride.desktop.plist");
    let data = plist::Value::from_file(path).ok()?;
    let dict = data.as_dictionary()?;
    let get = |key: &str| dict.get(key)?.as_string().map(str::to_owned);
    Some(Preferences {
        favorites: get("favorites"),
        peers: get("linkedTickers"),
        draft: get("pineDraft"),
    })
}
#[cfg(windows)]
fn read() -> Option<Preferences> {
    let dir = directories::BaseDirs::new()?
        .data_local_dir()
        .join("Wickstride");
    let get = |name: &str| std::fs::read_to_string(dir.join(name)).ok();
    Some(Preferences {
        favorites: get("native-watchlist.txt"),
        peers: get("linked-tickers.txt"),
        draft: get("native-draft.pine"),
    })
}
#[cfg(not(any(windows, target_os = "macos")))]
fn read() -> Option<Preferences> {
    None
}

fn tickers(text: &str) -> Vec<String> {
    let mut names = vec![];
    for token in text.split([',', '\n']) {
        let name = token.trim().to_ascii_uppercase();
        if feed::valid_ticker(&name) && !names.contains(&name) {
            names.push(name);
        }
        if names.len() == 100 {
            break;
        }
    }
    names
}

impl Preferences {
    fn apply(self, w: &mut Workspace) {
        if let Some(favorites) = self.favorites {
            w.watch = tickers(&favorites);
        }
        if let Some(names) = self.peers {
            w.linked_draft = tickers(&names).into_iter().take(3).collect();
        }
        if let Some(source) = self.draft.filter(|s| s.len() <= 128000) {
            w.script = "Imported draft".into();
            w.source = source;
        }
    }
}

pub fn fresh() -> Workspace {
    let mut w = Workspace::default();
    if cfg!(any(windows, target_os = "macos")) {
        w.markets_view = true;
        w.manual_refresh = true;
        w.overlay = "EMA 20".into();
    }
    if let Some(settings) = read() {
        settings.apply(&mut w);
    }
    w
}

impl App {
    pub fn legacy_settings(&mut self, ui: &mut Ui) {
        if !cfg!(any(windows, target_os = "macos")) {
            return;
        }
        ui.collapsing("Recover Alpha 8 settings",|ui|{
            ui.label("Replaces the current watchlist, peer list and Pine draft where available. Save your current draft first.");
            if ui.button("Load previous preferences").clicked(){
                match read(){
                    Some(p) if p.favorites.is_some()||p.draft.is_some()||p.peers.is_some()=>{
                        p.apply(&mut self.w);
                        self.script_on=false;
                        self.watch_script=false;
                        self.invalidate();
                        self.notice="Preferences recovered. Pine is paused.".into();
                    }
                    _=>self.notice="No Alpha 8 preferences found.".into()
                }
            }
        });
    }
}

#[test]
fn imports_without_connecting_or_changing_accounts() {
    let mut w = Workspace::default();
    Preferences {
        favorites: Some("ethusdt,BTCUSDT\nETHUSDT\n?invalid".into()),
        peers: Some("SOLUSDT, BNBUSDT".into()),
        draft: Some("draft".into()),
    }
    .apply(&mut w);
    assert_eq!(w.watch, ["ETHUSDT", "BTCUSDT"]);
    assert_eq!(w.linked_draft, ["SOLUSDT", "BNBUSDT"]);
    assert!(w.returns.is_empty() && w.books.is_empty() && w.validate());
    assert_eq!(w.source, "draft");
    assert_eq!(w.venue, Venue::Demo);
}
