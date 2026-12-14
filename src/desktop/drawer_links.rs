// The drawer picker can reference files outside the Windows desktop. Dragging
// one out creates a persistent MBS shortcut pointing to the original file.
impl AppDrawerEntry {
    fn desktop_link(&self, pos: Pos2) -> DesktopItem {
        DesktopItem {
            key: self.source.to_string_lossy().into_owned(),
            name: self.name.clone(),
            path: self.source.clone(),
            launch_path: self.launch.clone(),
            is_dir: self.directory,
            icon: self.icon.clone(),
            pos,
            visual_pos: pos,
        }
    }
}

impl AppDrawers {
    fn remember_desktop_link(&mut self, entry: &AppDrawerEntry) {
        if !self.desktop_links.iter().any(|link| {
            link.source
                .as_os_str()
                .eq_ignore_ascii_case(entry.source.as_os_str())
        }) {
            self.desktop_links.push(entry.clone());
        }
    }

    fn load_desktop_links(&mut self, ctx: &egui::Context, connection: &rusqlite::Connection) {
        let Ok(mut statement) = connection.prepare(
            "SELECT source,launch,name,directory FROM desktop_links ORDER BY rowid LIMIT 4096",
        ) else {
            // Older drawer databases do not have this table.
            return;
        };
        let Ok(rows) = statement.query_map([], |row| {
            Ok(AppDrawerEntry {
                source: PathBuf::from(row.get::<_, String>(0)?),
                launch: PathBuf::from(row.get::<_, String>(1)?),
                name: row.get(2)?,
                directory: row.get(3)?,
                icon: None,
            })
        }) else {
            return;
        };
        for mut link in rows.flatten() {
            if link.source.as_os_str().is_empty() || link.launch.as_os_str().is_empty() {
                continue;
            }
            if !link.directory {
                link.icon = app_drawer_load_icon(ctx, &link.source);
            }
            self.desktop_links.push(link);
        }
    }

    fn save_desktop_links(&self, transaction: &rusqlite::Transaction<'_>) -> rusqlite::Result<()> {
        transaction.execute_batch(
            "CREATE TABLE IF NOT EXISTS desktop_links(
                source TEXT PRIMARY KEY, launch TEXT NOT NULL, name TEXT NOT NULL,
                directory INTEGER NOT NULL
             );
             DELETE FROM desktop_links;",
        )?;
        for link in &self.desktop_links {
            transaction.execute(
                "INSERT INTO desktop_links(source,launch,name,directory) VALUES(?1,?2,?3,?4)",
                rusqlite::params![
                    link.source.to_string_lossy(),
                    link.launch.to_string_lossy(),
                    link.name,
                    link.directory
                ],
            )?;
        }
        Ok(())
    }

    fn merge_desktop_links(
        &mut self,
        items: &mut Vec<DesktopItem>,
        old_positions: &HashMap<String, Pos2>,
        fallback: Pos2,
    ) {
        // A real desktop file can arrive after the drawer was opened, e.g.
        // before the first Windows snapshot. Keep just the real item then.
        let before = self.desktop_links.len();
        if before == 0 {
            return;
        }
        let real = items
            .iter()
            .map(|item| item.path.as_os_str().to_ascii_lowercase())
            .collect::<HashSet<_>>();
        self.desktop_links.retain(|link| {
            if real.contains(&link.source.as_os_str().to_ascii_lowercase()) {
                return false;
            }
            let source = link.source.to_string_lossy();
            let pos = old_positions
                .get(source.as_ref())
                .copied()
                .unwrap_or(fallback);
            items.push(link.desktop_link(pos));
            true
        });
        if before != self.desktop_links.len() {
            self.changed();
        }
    }

    fn remove_desktop_selection(
        &mut self,
        items: &mut Vec<DesktopItem>,
        selected: &HashSet<String>,
    ) -> Vec<PathBuf> {
        let mut files = Vec::new();
        let mut removed_links = HashSet::new();
        items.retain(|item| {
            if !selected.contains(&item.key) || self.contains_path(&item.path) {
                return true;
            }
            if let Some(link) = self.desktop_links.iter().find(|link| {
                link.source
                    .as_os_str()
                    .eq_ignore_ascii_case(item.path.as_os_str())
            }) {
                removed_links.insert(link.source.clone());
            } else {
                files.push(item.path.clone());
            }
            false
        });
        if !removed_links.is_empty() {
            self.desktop_links
                .retain(|link| !removed_links.contains(&link.source));
            self.changed();
        }
        files
    }
}

impl DesktopApp {
    fn delete_selected_desktop_items(&mut self) {
        let files = self
            .app_drawers
            .remove_desktop_selection(&mut self.desktop_items, &self.selected_desktop_items);
        self.selected_desktop_items.clear();
        if !files.is_empty() {
            platform::delete_paths(&files);
            self.last_desktop_items_refresh = Instant::now() - Duration::from_secs(5);
        }
    }
}

#[cfg(test)]
mod drawer_link_tests {
    use super::*;

    fn entry(source: &str) -> AppDrawerEntry {
        AppDrawerEntry {
            source: source.into(),
            launch: "target.exe".into(),
            name: "Música".into(),
            directory: false,
            icon: None,
        }
    }

    #[test]
    fn external_links_survive_refresh_and_reload_and_delete_only_the_reference() {
        let mut db = rusqlite::Connection::open_in_memory().unwrap();
        let mut library = AppDrawers::default();
        let external = entry("Programas/Música.lnk");
        library.remember_desktop_link(&external);
        library.remember_desktop_link(&external);
        let transaction = db.transaction().unwrap();
        library.save_desktop_links(&transaction).unwrap();
        transaction.commit().unwrap();

        let mut library = AppDrawers::default();
        library.load_desktop_links(&egui::Context::default(), &db);
        let pos = pos2(19.0, 38.0);
        let key = external.desktop_link(pos).key;
        let previous = HashMap::from([(key.clone(), pos)]);
        let real = entry("Desktop/File.lnk").desktop_link(Pos2::ZERO);
        let selected = HashSet::from([key, real.key.clone()]);
        let mut items = vec![real];
        library.merge_desktop_links(&mut items, &previous, Pos2::ZERO);
        assert_eq!(items.len(), 2);
        assert_eq!(items[1].visual_pos, pos);
        assert_eq!(items[1].launch_path, external.launch);
        assert_eq!(items[1].path, external.source);
        let files = library.remove_desktop_selection(&mut items, &selected);
        assert_eq!(files, vec![PathBuf::from("Desktop/File.lnk")]);
        assert!(library.desktop_links.is_empty());
        assert!(items.is_empty());
    }

    #[test]
    fn regrouped_link_is_hidden_and_a_late_windows_snapshot_does_not_duplicate_it() {
        let mut library = AppDrawers::default();
        let app = entry("Desktop/App.lnk");
        library.remember_desktop_link(&app);
        library.create("Apps", DesktopCell { col: 0, row: 0 }, vec![app.clone()]);
        let mut items = vec![];
        library.merge_desktop_links(&mut items, &HashMap::new(), Pos2::ZERO);
        let selected = HashSet::from([items[0].key.clone()]);
        assert!(library
            .remove_desktop_selection(&mut items, &selected)
            .is_empty());
        assert_eq!(library.desktop_links.len(), 1);
        assert!(library.contains_path(&items[0].path));

        let mut snapshot = vec![app.desktop_link(Pos2::ZERO)];
        library.merge_desktop_links(&mut snapshot, &HashMap::new(), Pos2::ZERO);
        assert_eq!(snapshot.len(), 1);
        assert!(library.desktop_links.is_empty());
    }
}
