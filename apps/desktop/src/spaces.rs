use super::*;
use rusqlite::params;

#[derive(Default)]
pub struct Manager {
    pub open: bool,
    pub name: String,
    input: String,
    confirm: Option<String>,
    error: String,
}

impl Manager {
    pub fn load(db: Option<&Store>) -> Self {
        Self {
            name: db
                .and_then(|d| d.get("workspace_name"))
                .unwrap_or_else(|| "Main".into()),
            ..Default::default()
        }
    }
}

enum Action {
    Blank,
    Copy,
    Open,
    Rename,
    Delete,
}

impl Store {
    fn names(&self) -> rusqlite::Result<Vec<String>> {
        self.db
            .prepare("SELECT name FROM saved_workspaces ORDER BY name")?
            .query_map([], |row| row.get(0))?
            .collect()
    }

    // The current workspace continues to occupy the Alpha 9 record. Move the
    // outgoing snapshot and change the active pair in one SQLite transaction.
    fn change(
        &self,
        current: &Workspace,
        name: &str,
        target: &str,
        action: Action,
    ) -> Result<Option<Workspace>, String> {
        if target.is_empty() || target.chars().count() > 40 || target.chars().any(char::is_control)
        {
            return Err("Use a name between 1 and 40 characters.".into());
        }
        let tx = self.db.unchecked_transaction().map_err(|e| e.to_string())?;
        let exists: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM saved_workspaces WHERE name=?1)",
                [target],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        if matches!(action, Action::Delete) {
            if !exists || name.eq_ignore_ascii_case(target) {
                return Err("Only inactive workspaces can be deleted.".into());
            }
            let data: String = tx
                .query_row(
                    "SELECT data FROM saved_workspaces WHERE name=?1",
                    [target],
                    |r| r.get(0),
                )
                .map_err(|e| e.to_string())?;
            let removed: Workspace = serde_json::from_str(&data).map_err(|e| e.to_string())?;
            if removed.book_id != current.book_id {
                tx.execute(
                    "DELETE FROM records WHERE key GLOB ?1",
                    [format!("{}*", removed.snapshot_prefix())],
                )
                .map_err(|e| e.to_string())?;
            }
            tx.execute("DELETE FROM saved_workspaces WHERE name=?1", [target])
                .map_err(|e| e.to_string())?;
            tx.commit().map_err(|e| e.to_string())?;
            return Ok(None);
        }
        if !matches!(action, Action::Open)
            && (exists || name.eq_ignore_ascii_case(target) && !matches!(action, Action::Rename))
        {
            return Err("That name is already in use.".into());
        }
        if !current.validate() {
            return Err("Check your current workspace before switching.".into());
        }
        let mut next = match action {
            Action::Open => {
                let data: String = tx
                    .query_row(
                        "SELECT data FROM saved_workspaces WHERE name=?1",
                        [target],
                        |r| r.get(0),
                    )
                    .map_err(|e| e.to_string())?;
                let incoming: Workspace = serde_json::from_str(&data).map_err(|e| e.to_string())?;
                if !incoming.validate() {
                    return Err(
                        "Cannot open this workspace. Your current workspace is unchanged.".into(),
                    );
                }
                tx.execute("DELETE FROM saved_workspaces WHERE name=?1", [target])
                    .map_err(|e| e.to_string())?;
                Some(incoming)
            }
            Action::Blank => Some(Workspace::default()),
            Action::Copy => {
                let mut w = current.clone();
                w.books.clear();
                Some(w)
            }
            Action::Rename => None,
            Action::Delete => unreachable!(),
        };
        if matches!(action, Action::Blank | Action::Copy)
            && let Some(incoming) = next.as_mut()
        {
            incoming.book_id = self
                .get::<u64>("last_book_id")
                .unwrap_or_default()
                .max(current.book_id)
                .checked_add(1)
                .ok_or("No book ID available")?;
            self.put("last_book_id", &incoming.book_id)?;
        }
        if next.is_some() {
            tx.execute(
                "INSERT INTO saved_workspaces VALUES(?1,?2)",
                params![
                    name,
                    serde_json::to_string(current).map_err(|e| e.to_string())?
                ],
            )
            .map_err(|e| e.to_string())?;
        }
        self.put("workspace_name", &target)?;
        self.put("workspace", next.as_ref().unwrap_or(current))?;
        tx.commit().map_err(|e| e.to_string())?;
        Ok(next)
    }
}

impl App {
    pub fn capture_views(&mut self) {
        self.w.active = self.active;
        self.w.driver = self.driver;
        self.w.windows = std::array::from_fn(|i| [self.view[i].offset, self.view[i].count]);
    }

    pub fn restore_workspace(&mut self, ctx: &Context) {
        self.download = None;
        self.review = None;
        self.watch_script = false;
        self.pine_path.clear();
        self.script_on = false;
        self.script_error.clear();
        self.tool = 0;
        self.history = Default::default();
        self.text = "Note".into();
        self.search = false;
        self.panel = Panel::Chart;
        self.connect();
        self.active = self.w.active;
        self.driver = self.w.driver;
        for (v, [offset, count]) in self.view.iter_mut().zip(self.w.windows) {
            v.offset = offset;
            v.count = count;
        }
        ctx.set_zoom_factor(self.w.scale);
        ctx.request_repaint();
    }

    pub fn workspace_dialog(&mut self, ctx: &Context, t: Theme) {
        if !self.spaces.open {
            return;
        }
        self.capture_views();
        let Some(db) = self.db.as_ref() else {
            self.notice = "Workspace storage is unavailable.".into();
            self.spaces.open = false;
            return;
        };
        let m = &mut self.spaces;
        let mut command = None;
        let modal = Modal::new(Id::new("workspaces")).show(ctx, |ui| {
            ui.set_width(408.);
            ui.heading("Workspaces");
            ui.add_space(6.);
            ui.label(
                RichText::new(format!("{}   ·   Current", m.name))
                    .strong()
                    .color(t.accent),
            );
            ui.label(
                "Switching saves your charts, drawings, script and paper account on this device.",
            );
            ui.separator();
            ScrollArea::vertical()
                .max_height(200.)
                .show(ui, |ui| match db.names() {
                    Err(e) => m.error = e.to_string(),
                    Ok(names) => {
                        for name in names {
                            ui.horizontal_wrapped(|ui| {
                                if m.confirm.as_ref() == Some(&name) {
                                    ui.label(format!("Delete {name} and its paper history?"));
                                    if ui.button(RichText::new("Delete").color(t.down)).clicked() {
                                        command = Some((name, Action::Delete));
                                    }
                                    if ui.button("Cancel").clicked() {
                                        m.confirm = None;
                                    }
                                } else {
                                    if ui.button("Open").clicked() {
                                        command = Some((name.clone(), Action::Open));
                                    }
                                    ui.label(&name);
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if ui.button("Delete…").clicked() {
                                            m.confirm = Some(name);
                                        }
                                    });
                                }
                            });
                        }
                    }
                });
            ui.add_space(6.);
            ui.add(
                TextEdit::singleline(&mut m.input)
                    .hint_text("Workspace name")
                    .desired_width(f32::INFINITY)
                    .char_limit(40),
            );
            ui.horizontal_wrapped(|ui| {
                for (label, action) in [
                    ("New", Action::Blank),
                    ("Save a copy", Action::Copy),
                    ("Rename current", Action::Rename),
                ] {
                    if ui
                        .add_enabled(!m.input.trim().is_empty(), Button::new(label))
                        .clicked()
                    {
                        command = Some((m.input.trim().to_owned(), action));
                    }
                }
            });
            ui.colored_label(t.muted, "Copies start with an empty paper account.");
            if !m.error.is_empty() {
                ui.colored_label(t.down, &m.error);
            }
            ui.separator();
            if ui.button("Done").clicked() {
                m.open = false;
            }
        });
        if modal.should_close() {
            m.open = false;
        }
        if !m.open {
            m.error.clear();
            m.confirm = None;
            m.input.clear();
        }
        if let Some((target, action)) = command {
            let deleting = matches!(action, Action::Delete);
            match db.change(&self.w, &m.name, &target, action) {
                Err(e) => m.error = e,
                Ok(next) => {
                    m.error.clear();
                    m.confirm = None;
                    if !deleting {
                        m.input.clear();
                        m.open = false;
                        m.name = target;
                        self.notice.clear();
                        if let Some(w) = next {
                            self.w = w;
                            self.restore_workspace(ctx);
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn switches_restore_the_active_record_and_isolate_books() {
        let db = Store::open(rusqlite::Connection::open_in_memory().unwrap()).unwrap();
        let mut w = Workspace::default();
        w.set_layout(9);
        w.positions.swap(0, 3);
        w.cuts[1] = 0.125;
        w.windows[3] = [7., 53.];
        w.active = 3;
        w.books.insert("Paper".into(), Default::default());
        db.put("workspace", &w).unwrap();
        assert_eq!(Manager::load(Some(&db)).name, "Main");
        let mut copy = db
            .change(&w, "Main", "Research", Action::Copy)
            .unwrap()
            .unwrap();
        assert!(copy.books.is_empty());
        let legacy = w.snapshot_key("Paper", 0);
        let copied = copy.snapshot_key("Paper", 0);
        assert_eq!(legacy, "snapshot/Paper/0");
        assert_ne!(copied, legacy);
        db.put(&legacy, &1u32).unwrap();
        db.put(&copied, &2u32).unwrap();
        copy.source = "edited".into();
        db.change(&copy, "Research", "Studies", Action::Rename)
            .unwrap();
        assert_eq!(Manager::load(Some(&db)).name, "Studies");
        assert!(db.change(&copy, "Studies", "main", Action::Blank).is_err());
        let restored = db
            .change(&copy, "Studies", "Main", Action::Open)
            .unwrap()
            .unwrap();
        assert_eq!(restored.positions[0], 3);
        assert_eq!(restored.cuts, w.cuts);
        assert_eq!(restored.books.len(), 1);
        assert_eq!(
            db.get::<Workspace>("workspace").unwrap().windows[3],
            [7., 53.]
        );
        let edited = db
            .change(&restored, "Main", "Studies", Action::Open)
            .unwrap()
            .unwrap();
        assert_eq!(edited.source, "edited");
        assert!(
            db.change(&edited, "Studies", "Studies", Action::Delete)
                .is_err()
        );
        db.change(&edited, "Studies", "Main", Action::Delete)
            .unwrap();
        assert!(db.names().unwrap().is_empty());
        assert_eq!(edited.snapshot_key("Paper", 0), copied);
        assert_eq!(db.get::<u32>(&copied), Some(2));
        assert_eq!(db.get::<u32>(&legacy), None);
    }

    #[test]
    fn invalid_pane_order_does_not_replace_current() {
        let db = Store::open(rusqlite::Connection::open_in_memory().unwrap()).unwrap();
        let w = Workspace::default();
        let mut invalid = w.clone();
        invalid.positions[0] = 1;
        db.db
            .execute(
                "INSERT INTO saved_workspaces VALUES('Broken',?1)",
                [serde_json::to_string(&invalid).unwrap()],
            )
            .unwrap();
        assert!(db.change(&w, "Main", "Broken", Action::Open).is_err());
        assert_eq!(db.names().unwrap(), ["Broken"]);
        assert_eq!(Manager::load(Some(&db)).name, "Main");
    }
}
