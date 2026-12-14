#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
struct DesktopViewOptions {
    icon_size: Option<u8>,
    pub overlays: settings_app::DesktopOverlays,
    pub icons_hidden: bool,
}

impl DesktopViewOptions {
    fn size(&self) -> f32 {
        self.icon_size.map(f32::from).unwrap_or(DESKTOP_ICON_SIZE)
    }

    fn set_size(&mut self, size: f32) {
        self.icon_size = match size {
            30.0 => Some(30),
            48.0 => Some(48),
            _ => None,
        };
    }

    fn path() -> std::io::Result<PathBuf> {
        Ok(desktop_layout_config_path()?.with_file_name("desktop-view.bin"))
    }

    fn load() -> Self {
        use std::io::Read;
        let mut data = [0; 4];
        if Self::path()
            .and_then(std::fs::File::open)
            .and_then(|mut file| file.read_exact(&mut data))
            .is_err()
        {
            return Self::default();
        }
        Self::decode(data)
    }

    fn decode(data: [u8; 4]) -> Self {
        // Version 1 stored only the grid visibility. Keep its existing
        // alignment, icon size and visibility when loading older desktops.
        let [version, size @ (30 | 38 | 48), hidden, icons @ 0..=1] = data else {
            return Self::default();
        };
        if !matches!((version, hidden), (1, 0..=1) | (2, 0..=3)) {
            return Self::default();
        }
        let mut view = Self {
            overlays: settings_app::DesktopOverlays {
                grid: hidden & 1 == 0,
                development_filter: hidden & 2 == 0,
            },
            icons_hidden: icons != 0,
            ..Self::default()
        };
        view.set_size(f32::from(size));
        view
    }

    fn encode(&self) -> [u8; 4] {
        [
            2,
            self.size() as u8,
            u8::from(!self.overlays.grid) | (u8::from(!self.overlays.development_filter) << 1),
            self.icons_hidden as u8,
        ]
    }

    fn save(&self) {
        #[cfg(debug_assertions)]
        if std::env::args().any(|arg| arg.starts_with("--mbs-review"))
            && std::env::var_os("MBS_CONFIG_DIR").is_none_or(|dir| dir.is_empty())
        {
            return;
        }
        let result = Self::path().and_then(|path| {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(path, self.encode())
        });
        if let Err(error) = result {
            eprintln!("No se pudo guardar la vista del escritorio: {error}");
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DesktopSort {
    Name,
    Size,
    Kind,
    Modified,
}

impl DesktopApp {
    fn sort_desktop_items(&mut self, sort: DesktopSort) {
        let Some(usable) = self.desktop_usable_rect else {
            return;
        };
        if self.desktop_view.icons_hidden {
            return;
        }
        let mut visible = self
            .desktop_items
            .iter()
            .filter(|item| !self.app_drawers.contains_path(&item.path))
            .collect::<Vec<_>>();
        self.desktop_layout.reserved = self.app_drawers.reserved_cells(usable);
        self.desktop_layout.sort_visible(&mut visible, sort, usable);
        self.reflow_desktop_items(usable);
    }
}

impl DesktopLayout {
    // An explicit sort changes just the visible preferred cells. Later refreshes
    // and manual drags continue to use the ordinary persistent layout.
    fn sort_visible(&mut self, items: &mut [&DesktopItem], sort: DesktopSort, usable: Rect) {
        use std::cmp::Reverse;
        items.sort_by_cached_key(|item| {
            // Read metadata once per entry, only for sorts that need it.
            let mut kind = String::new();
            let mut size = None;
            let mut modified = None;
            match sort {
                DesktopSort::Size if !item.is_dir => {
                    size = item.path.symlink_metadata().ok().map(|meta| meta.len());
                }
                DesktopSort::Modified => {
                    modified = item
                        .path
                        .symlink_metadata()
                        .and_then(|meta| meta.modified())
                        .ok();
                }
                DesktopSort::Kind if !item.is_dir => {
                    kind = item
                        .path
                        .extension()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_lowercase();
                }
                _ => {}
            }
            (
                !item.is_dir,
                kind,
                size,
                Reverse(modified),
                item.name.to_lowercase(),
                item.key.clone(),
            )
        });

        let visible = items.iter().map(|item| &item.key).collect::<HashSet<_>>();
        let mut occupied = self.reserved.clone();
        for (key, cell) in &self.preferred {
            if !visible.contains(key) {
                occupied.insert(*cell);
            }
        }
        let rows = desktop_grid_rows(usable);
        let free = (0..)
            .map(|slot| DesktopCell {
                col: slot / rows,
                row: slot % rows,
            })
            .filter(|cell| !occupied.contains(cell));
        for (item, cell) in items.iter().zip(free) {
            self.commit(&item.key, cell);
        }
    }
}

#[cfg(test)]
mod desktop_organize_tests {
    use super::*;

    #[test]
    fn desktop_view_roundtrips_and_recovers_from_bad_data() {
        let mut view = DesktopViewOptions::default();
        assert_eq!(view.size(), 38.0);
        for size in [30.0, 38.0, 48.0] {
            view.set_size(size);
            assert_eq!(view.size(), size);
            for flags in 0..8 {
                view.overlays.grid = flags & 1 == 0;
                view.icons_hidden = flags & 2 != 0;
                view.overlays.development_filter = flags & 4 == 0;
                assert_eq!(DesktopViewOptions::decode(view.encode()), view);
            }
        }
        let old = DesktopViewOptions::decode([1, 30, 1, 1]);
        assert_eq!(old.size(), 30.0);
        assert!(old.icons_hidden && old.overlays.development_filter && !old.overlays.grid);
        assert_eq!(DesktopViewOptions::decode(old.encode()), old);
        for bytes in [
            [3, 30, 1, 1],
            [2, 30, 4, 0],
            [1, 30, 2, 0],
            [1, 255, 1, 1],
            [1, 30, 0, 2],
        ] {
            assert_eq!(
                DesktopViewOptions::decode(bytes),
                DesktopViewOptions::default()
            );
        }
    }

    #[test]
    fn desktop_filter_and_grid_are_independent_paint_layers() {
        let ctx = egui::Context::default();
        let desktop = Rect::from_min_size(Pos2::ZERO, vec2(640., 420.));
        let area = desktop.shrink(12.);
        let (cols, rows, _) = desktop_grid_metrics(area);
        for hidden in 0..4 {
            let view = DesktopViewOptions::decode([2, 38, hidden, 0]);
            let output = ctx.run(egui::RawInput::default(), |ctx| {
                view.paint_overlays(&ctx.debug_painter(), desktop, area);
            });
            let rects = output
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    Shape::Rect(rect) => Some(rect),
                    _ => None,
                })
                .collect::<Vec<_>>();
            let filters = rects.iter().filter(|rect| rect.rect == desktop).count();
            assert_eq!(filters, usize::from(hidden & 2 == 0));
            assert_eq!(
                rects.len() - filters,
                if hidden & 1 == 0 { cols * rows } else { 0 }
            );
        }
    }

    fn item(name: &str, directory: bool) -> DesktopItem {
        DesktopItem {
            key: name.to_owned(),
            name: name.to_owned(),
            path: name.into(),
            launch_path: name.into(),
            is_dir: directory,
            icon: None,
            pos: Pos2::ZERO,
            visual_pos: Pos2::ZERO,
        }
    }

    #[test]
    fn size_and_date_use_the_source_file_and_distinct_sort_directions() {
        use std::time::{SystemTime, UNIX_EPOCH};
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("mbs-sort-{}-{stamp}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let mut files = [item("a", false), item("b", false), item("c", false)];
        for (entry, (bytes, day)) in files.iter_mut().zip([(3, 2), (1, 1), (2, 3)]) {
            entry.path = root.join(&entry.key);
            let file = std::fs::File::create_new(&entry.path).unwrap();
            file.set_len(bytes).unwrap();
            file.set_modified(UNIX_EPOCH + Duration::from_secs(86_400 * day))
                .unwrap();
        }
        let area = Rect::from_min_size(Pos2::ZERO, vec2(800.0, 620.0));
        let mut layout = DesktopLayout::default();
        let mut entries = [&files[0], &files[1], &files[2]];
        layout.sort_visible(&mut entries, DesktopSort::Size, area);
        assert_eq!(entries.map(|item| item.key.as_str()), ["b", "c", "a"]);
        layout.sort_visible(&mut entries, DesktopSort::Modified, area);
        assert_eq!(entries.map(|item| item.key.as_str()), ["c", "a", "b"]);
        for entry in files {
            std::fs::remove_file(entry.path).unwrap();
        }
        std::fs::remove_dir(root).unwrap();
    }

    #[test]
    fn one_time_sort_respects_drawers_hidden_homes_and_later_drags() {
        let area = Rect::from_min_size(Pos2::ZERO, vec2(800.0, 620.0));
        let mut layout = DesktopLayout::default();
        let hidden = DesktopCell { col: 0, row: 1 };
        layout.commit("hidden", hidden);
        layout.reserved.insert(DesktopCell { col: 0, row: 0 });
        let a = item("alpha.txt", false);
        let b = item("Bravo.pdf", false);
        let folder = item("Trabajo", true);
        let mut entries = [&b, &folder, &a];
        layout.sort_visible(&mut entries, DesktopSort::Name, area);
        assert_eq!(
            layout.preferred[&folder.key],
            DesktopCell { col: 0, row: 2 }
        );
        assert_eq!(layout.preferred[&a.key], DesktopCell { col: 0, row: 3 });
        layout.sort_visible(&mut entries, DesktopSort::Kind, area);
        assert_eq!(layout.preferred[&b.key], DesktopCell { col: 0, row: 3 });
        assert_eq!(layout.preferred["hidden"], hidden);
        let moved = DesktopCell { col: 6, row: 2 };
        layout.commit(&a.key, moved);
        assert_eq!(layout.arrange(&[a.key, b.key, folder.key], area)[0], moved);
    }
}
