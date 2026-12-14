// Desktop-only groups. Their entries are references: grouping never moves,
// copies, renames or deletes any file on the user's desktop.
#[derive(Clone)]
struct AppDrawerEntry {
    source: PathBuf,
    launch: PathBuf,
    name: String,
    directory: bool,
    icon: Option<TextureHandle>,
}

#[derive(Clone)]
struct AppDrawer {
    id: String,
    name: String,
    cell: DesktopCell,
    large: bool,
    entries: Vec<AppDrawerEntry>,
}

struct AppDrawerDrag {
    id: String,
    pointer: Pos2,
    position: Pos2,
}

#[derive(Default)]
struct AppDrawers {
    drawers: Vec<AppDrawer>,
    desktop_links: Vec<AppDrawerEntry>,
    open: Option<String>,
    editing_name: String,
    opened_at: f64,
    reveal: f32,
    closing: bool,
    motion: Option<AppDrawerMotion>,
    dragging: Option<AppDrawerDrag>,
    member_drag: Option<(String, usize)>,
    revision: u64,
    storage_path: Option<PathBuf>,
}

struct AppDrawerMotion {
    from: f32,
    to: f32,
    started: f64,
    duration: f64,
}

#[derive(Clone, Copy)]
struct AppDrawerPlacement {
    index: usize,
    cell: DesktopCell,
    span: usize,
    rect: Rect,
}

impl AppDrawers {
    fn load(ctx: &egui::Context) -> Self {
        let Some(path) = app_drawer_database_path() else {
            return Self::default();
        };
        Self::load_from(ctx, &path)
    }

    fn load_from(ctx: &egui::Context, path: &std::path::Path) -> Self {
        let mut library = Self {
            storage_path: Some(path.to_path_buf()),
            ..Self::default()
        };
        let Ok(connection) =
            rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
        else {
            return library;
        };
        let Ok(mut statement) = connection.prepare(
            "SELECT id,name,column_index,row_index,large FROM drawers ORDER BY ordinal,id LIMIT 512",
        ) else {
            return library;
        };
        let Ok(rows) = statement.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, usize>(2)?,
                row.get::<_, usize>(3)?,
                row.get::<_, bool>(4)?,
            ))
        }) else {
            return library;
        };
        for (id, name, col, row, large) in rows.flatten() {
            if id.is_empty() || col > 16_383 || row > 16_383 {
                continue;
            }
            let mut drawer = AppDrawer {
                id,
                name: app_drawer_name(&name),
                cell: DesktopCell { col, row },
                large,
                entries: Vec::new(),
            };
            if let Ok(mut entries) = connection.prepare(
                "SELECT source,launch,name,directory FROM drawer_entries WHERE drawer_id=?1 ORDER BY ordinal LIMIT 4096",
            ) {
                if let Ok(rows) = entries.query_map([&drawer.id], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, bool>(3)?,
                    ))
                }) {
                    for (source, launch, name, directory) in rows.flatten() {
                        if source.is_empty() || launch.is_empty() {
                            continue;
                        }
                        let source = PathBuf::from(source);
                        if library.contains_path(&source)
                            || drawer.entries.iter().any(|entry| entry.source == source)
                        {
                            continue;
                        }
                        let icon = if directory { None } else { app_drawer_load_icon(ctx, &source) };
                        drawer.entries.push(AppDrawerEntry {
                            source,
                            launch: PathBuf::from(launch),
                            name,
                            directory,
                            icon,
                        });
                    }
                }
            }
            library.drawers.push(drawer);
        }
        library.load_desktop_links(ctx, &connection);
        library.revision = 1;
        library
    }

    fn contains_path(&self, path: &std::path::Path) -> bool {
        self.drawers
            .iter()
            .any(|drawer| drawer.entries.iter().any(|entry| entry.source == path))
    }

    fn placements(&self, usable: Rect) -> Vec<AppDrawerPlacement> {
        let (cols, rows, cell_size) = desktop_grid_metrics(usable);
        let origin = desktop_grid_bounds(usable).min;
        let step = desktop_grid_step(usable);
        let mut occupied = HashSet::new();
        let mut placements = Vec::with_capacity(self.drawers.len());
        let mut pending = Vec::new();
        let fits = |cell: DesktopCell, span: usize, occupied: &HashSet<DesktopCell>| {
            cell.col.saturating_add(span) <= cols
                && cell.row.saturating_add(span) <= rows
                && (0..span).all(|col| {
                    (0..span).all(|row| {
                        !occupied.contains(&DesktopCell {
                            col: cell.col + col,
                            row: cell.row + row,
                        })
                    })
                })
        };
        for (index, drawer) in self.drawers.iter().enumerate() {
            let span = if drawer.large && cols >= 2 && rows >= 2 {
                2
            } else {
                1
            };
            if fits(drawer.cell, span, &occupied) {
                reserve_app_drawer_cells(&mut occupied, drawer.cell, span);
                placements.push((index, drawer.cell, span));
            } else {
                pending.push((index, span));
            }
        }
        for (index, preferred_span) in pending {
            let drawer = &self.drawers[index];
            // A temporarily narrow desktop may compact a large drawer, without
            // replacing its saved size or position.
            for span in (1..=preferred_span).rev() {
                let candidate = (0..cols.saturating_mul(rows))
                    .map(|slot| DesktopCell {
                        col: slot / rows,
                        row: slot % rows,
                    })
                    .filter(|cell| fits(*cell, span, &occupied))
                    .min_by_key(|cell| {
                        (
                            cell.col.abs_diff(drawer.cell.col),
                            cell.row.abs_diff(drawer.cell.row),
                            cell.col,
                            cell.row,
                        )
                    });
                if let Some(cell) = candidate {
                    reserve_app_drawer_cells(&mut occupied, cell, span);
                    placements.push((index, cell, span));
                    break;
                }
            }
        }
        placements.sort_by_key(|(index, _, _)| *index);
        placements
            .into_iter()
            .map(|(index, cell, span)| AppDrawerPlacement {
                index,
                cell,
                span,
                rect: Rect::from_min_size(
                    origin + vec2(cell.col as f32 * step.x, cell.row as f32 * step.y),
                    cell_size + step * (span - 1) as f32,
                ),
            })
            .collect()
    }

    fn reserved_cells(&self, usable: Rect) -> HashSet<DesktopCell> {
        let mut reserved = HashSet::new();
        for placement in self.placements(usable) {
            reserve_app_drawer_cells(&mut reserved, placement.cell, placement.span);
        }
        reserved
    }

    fn drop_target(&self, pointer: Pos2, usable: Rect) -> Option<&str> {
        if self
            .overlay_rect(usable)
            .is_some_and(|rect| rect.contains(pointer))
        {
            return self.open.as_deref();
        }
        self.placements(usable)
            .into_iter()
            .find(|placement| placement.rect.contains(pointer))
            .map(|placement| self.drawers[placement.index].id.as_str())
    }

    fn overlay_rect(&self, usable: Rect) -> Option<Rect> {
        let (source, expanded) = self.expansion_rects(usable)?;
        Some(Rect::from_min_max(
            source.min.lerp(expanded.min, self.reveal),
            source.max.lerp(expanded.max, self.reveal),
        ))
    }

    fn expansion_rects(&self, usable: Rect) -> Option<(Rect, Rect)> {
        let id = self.open.as_ref()?;
        let placement = self
            .placements(usable)
            .into_iter()
            .find(|placement| &self.drawers[placement.index].id == id)?;
        let source = app_drawer_card_rect(placement.rect);
        let (_, _, cell) = desktop_grid_metrics(usable);
        let footprint = cell + desktop_grid_step(usable) * 2.0;
        let side = (footprint.x - 12.0)
            .min(footprint.y - 33.0)
            .min(usable.width() - 12.0)
            .min(usable.height() - 12.0)
            .max(1.0);
        let size = Vec2::splat(side);
        let min = pos2(
            if source.left() + size.x > usable.right() - 6.0 {
                source.right() - size.x
            } else {
                source.left()
            },
            if source.top() + size.y > usable.bottom() - 6.0 {
                source.bottom() - size.y
            } else {
                source.top()
            },
        );
        let min = pos2(
            min.x.clamp(
                usable.left() + 6.0,
                (usable.right() - size.x - 6.0).max(usable.left() + 6.0),
            ),
            min.y.clamp(
                usable.top() + 6.0,
                (usable.bottom() - size.y - 6.0).max(usable.top() + 6.0),
            ),
        );
        Some((source, Rect::from_min_size(min, size)))
    }

    fn start_open(&mut self, id: String, now: f64) {
        self.member_drag = None;
        if self.open.as_ref() != Some(&id) {
            self.reveal = 0.0;
        }
        self.open = Some(id);
        self.closing = false;
        self.opened_at = now;
        self.motion = Some(AppDrawerMotion {
            from: self.reveal,
            to: 1.0,
            started: now,
            duration: 0.24,
        });
    }

    fn request_close(&mut self, now: f64) {
        if self.open.is_none() || self.closing {
            return;
        }
        self.closing = true;
        self.member_drag = None;
        self.motion = Some(AppDrawerMotion {
            from: self.reveal,
            to: 0.0,
            started: now,
            duration: 0.16,
        });
    }

    fn advance_motion(&mut self, now: f64) -> bool {
        let Some(motion) = &self.motion else {
            return false;
        };
        let t = ((now - motion.started) / motion.duration).clamp(0.0, 1.0) as f32;
        let eased = 1.0 - (1.0 - t).powi(3);
        self.reveal = egui::lerp(motion.from..=motion.to, eased);
        if t >= 1.0 {
            if self.closing {
                self.open = None;
                self.closing = false;
            }
            self.motion = None;
        }
        true
    }

    fn create(&mut self, name: &str, cell: DesktopCell, entries: Vec<AppDrawerEntry>) -> String {
        let sequence = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let id = format!("drawer-{sequence}-{}", self.drawers.len());
        self.drawers.push(AppDrawer {
            id: id.clone(),
            name: app_drawer_name(name),
            cell,
            large: true,
            entries: Vec::new(),
        });
        self.move_entries(&id, entries);
        self.changed();
        id
    }

    fn add_entries(&mut self, id: &str, entries: Vec<AppDrawerEntry>) -> bool {
        let changed = self.move_entries(id, entries);
        if changed {
            self.changed();
        }
        changed
    }

    fn move_entries(&mut self, id: &str, entries: Vec<AppDrawerEntry>) -> bool {
        let Some(target) = self.drawers.iter().position(|drawer| drawer.id == id) else {
            return false;
        };
        let mut changed = false;
        for entry in entries {
            if self.drawers[target]
                .entries
                .iter()
                .any(|existing| existing.source == entry.source)
            {
                continue;
            }
            for drawer in &mut self.drawers {
                drawer
                    .entries
                    .retain(|existing| existing.source != entry.source);
            }
            self.drawers[target].entries.push(entry);
            changed = true;
        }
        changed
    }

    fn changed(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        #[cfg(debug_assertions)]
        if std::env::args().any(|arg| arg.starts_with("--mbs-review")) {
            return;
        }
        if let Err(error) = self.save() {
            eprintln!("No se pudieron guardar los cajones: {error}");
        }
    }

    fn reorder_entry(&mut self, id: &str, from: usize, to: usize) -> bool {
        let Some(drawer) = self.drawers.iter_mut().find(|drawer| drawer.id == id) else {
            return false;
        };
        if from == to || from >= drawer.entries.len() || to >= drawer.entries.len() {
            return false;
        }
        let entry = drawer.entries.remove(from);
        drawer.entries.insert(to, entry);
        self.changed();
        true
    }

    fn extract_to_desktop(
        &mut self,
        id: &str,
        from: usize,
        point: Pos2,
        usable: Rect,
        items: &mut Vec<DesktopItem>,
        layout: &mut DesktopLayout,
    ) -> Option<String> {
        if !usable.contains(point) {
            return None;
        }
        // Pick a free cell before removing the member. A full desktop must
        // leave the drawer intact, and a busy cell must not displace its owner.
        let mut occupied = self.reserved_cells(usable);
        occupied.extend(
            items
                .iter()
                .filter(|item| !self.contains_path(&item.path))
                .map(|item| desktop_cell_at(item.pos, usable)),
        );
        let (cols, rows, _) = desktop_grid_metrics(usable);
        let distance = |cell: &DesktopCell| {
            desktop_grid_cell_rect(cell.col, cell.row, usable)
                .center()
                .distance_sq(point)
        };
        let cell = (0..cols * rows)
            .map(|index| DesktopCell {
                col: index / rows,
                row: index % rows,
            })
            .filter(|cell| !occupied.contains(cell))
            .min_by(|a, b| distance(a).total_cmp(&distance(b)))?;
        let pos = desktop_grid_cell_position(cell.col, cell.row, usable);
        let drawer = self.drawers.iter_mut().find(|drawer| drawer.id == id)?;
        if from >= drawer.entries.len() {
            return None;
        }
        let entry = drawer.entries.remove(from);
        let key = if let Some(item) = items.iter_mut().find(|item| item.path == entry.source) {
            item.visual_pos = pos;
            item.pos = pos;
            item.key.clone()
        } else {
            self.remember_desktop_link(&entry);
            let item = entry.desktop_link(pos);
            let key = item.key.clone();
            items.push(item);
            key
        };
        layout.commit(&key, cell);
        self.changed();
        Some(key)
    }

    fn save(&self) -> rusqlite::Result<()> {
        let Some(path) = &self.storage_path else {
            return Ok(());
        };
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|_| rusqlite::Error::InvalidPath(path.clone()))?;
        }
        let mut connection = rusqlite::Connection::open(path)?;
        connection.execute_batch("PRAGMA foreign_keys=ON; CREATE TABLE IF NOT EXISTS drawers(id TEXT PRIMARY KEY,name TEXT NOT NULL,column_index INTEGER NOT NULL,row_index INTEGER NOT NULL,large INTEGER NOT NULL,ordinal INTEGER NOT NULL); CREATE TABLE IF NOT EXISTS drawer_entries(drawer_id TEXT NOT NULL REFERENCES drawers(id) ON DELETE CASCADE,ordinal INTEGER NOT NULL,source TEXT NOT NULL,launch TEXT NOT NULL,name TEXT NOT NULL,directory INTEGER NOT NULL,PRIMARY KEY(drawer_id,ordinal));")?;
        let transaction = connection.transaction()?;
        self.save_desktop_links(&transaction)?;
        transaction.execute("DELETE FROM drawer_entries", [])?;
        transaction.execute("DELETE FROM drawers", [])?;
        for (ordinal, drawer) in self.drawers.iter().enumerate() {
            transaction.execute(
                "INSERT INTO drawers VALUES(?1,?2,?3,?4,?5,?6)",
                rusqlite::params![
                    drawer.id,
                    drawer.name,
                    drawer.cell.col,
                    drawer.cell.row,
                    drawer.large,
                    ordinal
                ],
            )?;
            for (ordinal, entry) in drawer.entries.iter().enumerate() {
                transaction.execute(
                    "INSERT INTO drawer_entries VALUES(?1,?2,?3,?4,?5,?6)",
                    rusqlite::params![
                        drawer.id,
                        ordinal,
                        entry.source.to_string_lossy(),
                        entry.launch.to_string_lossy(),
                        entry.name,
                        entry.directory
                    ],
                )?;
            }
        }
        transaction.commit()
    }
}

fn reserve_app_drawer_cells(occupied: &mut HashSet<DesktopCell>, cell: DesktopCell, span: usize) {
    for col in 0..span {
        for row in 0..span {
            occupied.insert(DesktopCell {
                col: cell.col + col,
                row: cell.row + row,
            });
        }
    }
}

fn app_drawer_name(name: &str) -> String {
    let name = name.trim().chars().take(80).collect::<String>();
    if name.is_empty() {
        "Aplicaciones".to_owned()
    } else {
        name
    }
}

fn app_drawer_database_path() -> Option<PathBuf> {
    desktop_layout_config_path()
        .ok()
        .map(|path| path.with_file_name("app-drawers.sqlite"))
}

fn app_drawer_load_icon(ctx: &egui::Context, path: &PathBuf) -> Option<TextureHandle> {
    #[cfg(windows)]
    {
        platform::application_icon(path).map(|image| {
            ctx.load_texture(
                format!("drawer-icon-{}", path.display()),
                image,
                TextureOptions::LINEAR,
            )
        })
    }
    #[cfg(not(windows))]
    {
        let _ = (ctx, path);
        None
    }
}

impl DesktopApp {
    #[cfg(debug_assertions)]
    fn prepare_app_drawer_review(&mut self, ctx: &egui::Context) {
        if !std::env::args().any(|arg| arg == "--mbs-review-drawers") {
            return;
        }
        self.last_desktop_items_refresh = Instant::now();
        self.desktop_items_rx = None;
        let configured = egui::Id::new("mbs-app-drawer-review-configured");
        if ctx
            .data(|data| data.get_temp::<bool>(configured))
            .unwrap_or(false)
        {
            return;
        }
        ctx.data_mut(|data| data.insert_temp(configured, true));
        let icons = self
            .taskbar_items
            .iter()
            .filter_map(|item| item.icon.clone())
            .collect::<Vec<_>>();
        let entry = |index: usize| {
            let path = PathBuf::from(format!("__mbs_drawer_review__/app-{index}.lnk"));
            AppDrawerEntry {
                source: path.clone(),
                launch: path,
                name: format!("Aplicación {}", index + 1),
                directory: false,
                icon: (!icons.is_empty()).then(|| icons[index % icons.len()].clone()),
            }
        };
        self.app_drawers = AppDrawers::default();
        if std::env::args().any(|arg| {
            arg.strip_prefix("--mbs-review-drop-choice=")
                .is_some_and(|kind| kind != "add")
        }) {
            self.pending_desktop_drop = Some(PendingDesktopDrop {
                keys: vec!["review-source".into()],
                target_key: Some("review-target".into()),
                target_path: PathBuf::from("__review__/Warp.lnk"),
                name: "Warp".into(),
                app: true,
                position: ctx.screen_rect().center(),
            });
        }
        let large = self.app_drawers.create(
            "Aplicaciones",
            DesktopCell { col: 0, row: 0 },
            (0..9).map(entry).collect(),
        );
        if std::env::args().any(|arg| arg == "--mbs-review-drawer-edge") {
            let usable = self.desktop_grid_area(ctx.screen_rect());
            let (cols, _, _) = desktop_grid_metrics(usable);
            self.app_drawers.drawers[0].cell.col = cols.saturating_sub(2);
        }
        let compact = self.app_drawers.create(
            "Herramientas",
            DesktopCell { col: 4, row: 0 },
            (9..18).map(entry).collect(),
        );
        if let Some(drawer) = self
            .app_drawers
            .drawers
            .iter_mut()
            .find(|drawer| drawer.id == compact)
        {
            drawer.large = false;
        }
        if std::env::args().any(|arg| arg == "--mbs-review-drawer-open") {
            self.app_drawers.open = Some(large);
            self.app_drawers.reveal = 1.0;
            self.app_drawers.editing_name = "Aplicaciones".to_owned();
            self.app_drawers.opened_at = ctx.input(|input| input.time) - 1.0;
            if let Some(reveal) = std::env::args().find_map(|arg| {
                arg.strip_prefix("--mbs-review-drawer-reveal=")
                    .and_then(|value| value.parse::<f32>().ok())
            }) {
                self.app_drawers.reveal = reveal.clamp(0.0, 1.0);
            }
        }
    }

    fn create_app_drawer(&mut self, ctx: &egui::Context, position: Pos2) {
        let usable = self.desktop_grid_area(ctx.screen_rect());
        let selected = self.selected_desktop_items.clone();
        let entries = self
            .desktop_items
            .iter()
            .filter(|item| selected.contains(&item.key))
            .map(app_drawer_entry_from_desktop)
            .collect();
        let id =
            self.app_drawers
                .create("Aplicaciones", desktop_cell_at(position, usable), entries);
        self.app_drawers
            .start_open(id, ctx.input(|input| input.time));
        self.app_drawers.editing_name = "Aplicaciones".to_owned();
        self.selected_desktop_items.clear();
        self.desktop_context.dismiss();
        ctx.request_repaint();
    }

    fn add_selection_to_app_drawer(
        &mut self,
        ctx: &egui::Context,
        id: &str,
        selected: &HashSet<String>,
    ) -> bool {
        let entries = self
            .desktop_items
            .iter()
            .filter(|item| selected.contains(&item.key))
            .map(app_drawer_entry_from_desktop)
            .collect();
        let changed = self.app_drawers.add_entries(id, entries);
        if changed {
            self.selected_desktop_items.clear();
            ctx.request_repaint();
        }
        changed
    }

    fn activate_app_drawer_entry(&mut self, ctx: &egui::Context, entry: AppDrawerEntry) {
        self.app_drawers
            .request_close(ctx.input(|input| input.time));
        #[cfg(debug_assertions)]
        if drawer_cycle_review_action(ctx, "launch") {
            return;
        }
        if entry.directory {
            self.open_path_in_explorer(ctx, entry.launch);
        } else {
            platform::open_path(&entry.launch);
        }
    }

    fn paint_desktop_app_drawers(&mut self, ctx: &egui::Context, ui: &mut Ui, usable: Rect) {
        use egui_phosphor::regular as icons;
        let placements = self.app_drawers.placements(usable);
        let mut open = None;
        for placement in placements {
            let drawer = self.app_drawers.drawers[placement.index].clone();
            if self.app_drawers.open.as_ref() == Some(&drawer.id) {
                continue;
            }
            let mut rect = placement.rect;
            if let Some(drag) = &self.app_drawers.dragging {
                if drag.id == drawer.id {
                    if let Some(pointer) = ctx.pointer_latest_pos() {
                        rect = rect.translate(pointer - drag.pointer);
                    }
                }
            }
            let card = app_drawer_card_rect(rect);
            let response = ui.interact(
                card,
                ui.id().with(("app-drawer", &drawer.id)),
                Sense::click_and_drag(),
            );
            if response.clicked() {
                open = Some(drawer.id.clone());
            }
            if response.drag_started() {
                if let Some(pointer) = response.interact_pointer_pos() {
                    self.app_drawers.dragging = Some(AppDrawerDrag {
                        id: drawer.id.clone(),
                        pointer,
                        position: placement.rect.min,
                    });
                }
            }
            self.paint_app_drawer_glass(
                ui.painter(),
                card,
                if placement.span > 1 { 23.0 } else { 16.0 },
                false,
            );
            let columns = 3;
            let padding = if placement.span > 1 { 13.0 } else { 7.0 };
            let icon_area = card.shrink(padding);
            let slot = vec2(icon_area.width() / columns as f32, icon_area.height() / 3.0);
            for (index, entry) in drawer.entries.iter().take(9).enumerate() {
                let bounds = Rect::from_min_size(
                    icon_area.min
                        + vec2(
                            (index % columns) as f32 * slot.x,
                            (index / columns) as f32 * slot.y,
                        ),
                    slot,
                );
                let icon = Rect::from_center_size(
                    bounds.center(),
                    Vec2::splat(
                        if placement.span > 1 {
                            30.0_f32.min(slot.x - 6.0)
                        } else {
                            14.0_f32.min(slot.x - 2.0)
                        }
                        .max(6.0),
                    ),
                );
                paint_app_drawer_entry_icon(ui.painter(), entry, icon);
            }
            if drawer.entries.is_empty() {
                let ink = self.app_drawer_ink(card);
                ui.painter().text(
                    card.center(),
                    Align2::CENTER_CENTER,
                    icons::PLUS,
                    FontId::proportional(28.0),
                    ink,
                );
            }
            let label = truncate_label(&drawer.name, if placement.span > 1 { 25 } else { 13 });
            let position = pos2(rect.center().x, card.bottom() + 7.0);
            ui.painter().text(
                position + vec2(0.7, 0.8),
                Align2::CENTER_TOP,
                &label,
                FontId::proportional(10.0),
                Color32::from_black_alpha(160),
            );
            ui.painter().text(
                position,
                Align2::CENTER_TOP,
                label,
                FontId::proportional(10.0),
                Color32::WHITE,
            );
        }
        if ctx.input(|input| input.pointer.primary_released()) {
            if let Some(drag) = self.app_drawers.dragging.take() {
                if let Some(pointer) = ctx
                    .pointer_latest_pos()
                    .filter(|point| usable.contains(*point))
                {
                    let next = drag.position + (pointer - drag.pointer);
                    let cell = desktop_cell_at(next, usable);
                    if let Some(drawer) = self
                        .app_drawers
                        .drawers
                        .iter_mut()
                        .find(|drawer| drawer.id == drag.id)
                    {
                        if drawer.cell != cell {
                            drawer.cell = cell;
                            self.app_drawers.changed();
                        }
                    }
                }
            }
        }
        if let Some(id) = open {
            self.app_drawers.editing_name = self
                .app_drawers
                .drawers
                .iter()
                .find(|drawer| drawer.id == id)
                .map(|drawer| drawer.name.clone())
                .unwrap_or_default();
            self.app_drawers
                .start_open(id, ctx.input(|input| input.time));
            self.desktop_context.dismiss();
        }
    }

    fn finish_drawer_drag(
        &mut self,
        ctx: &egui::Context,
        drawer: &AppDrawer,
        rect: Rect,
        usable: Rect,
        reorder_target: Option<usize>,
    ) {
        let Some((id, from)) = self.app_drawers.member_drag.take() else {
            return;
        };
        ctx.request_repaint();
        let Some(point) = ctx.pointer_latest_pos().filter(|p| usable.contains(*p)) else {
            return;
        };
        if id != drawer.id || self.app_drawers.closing {
            return;
        }
        if rect.contains(point) {
            if let Some(to) = reorder_target {
                self.app_drawers.reorder_entry(&id, from, to);
            }
            return;
        }
        if self.desktop_drop_blocked(ctx, ctx.screen_rect(), Some(point)) {
            return;
        }
        if let Some(target) = self
            .app_drawers
            .drop_target(point, usable)
            .map(str::to_owned)
        {
            let Some(entry) = drawer.entries.get(from) else {
                return;
            };
            if target == id || !self.app_drawers.add_entries(&target, vec![entry.clone()]) {
                return;
            }
        } else {
            let Some(key) = self.app_drawers.extract_to_desktop(
                &id,
                from,
                point,
                usable,
                &mut self.desktop_items,
                &mut self.desktop_layout,
            ) else {
                return;
            };
            self.selected_desktop_items = HashSet::from([key]);
            self.reflow_desktop_items(usable);
        }
        self.app_drawers
            .request_close(ctx.input(|input| input.time));
    }

    fn paint_app_drawer_overlay(&mut self, ctx: &egui::Context, usable: Rect) {
        use egui_phosphor::regular as icons;
        let Some(rect) = self.app_drawers.overlay_rect(usable) else {
            return;
        };
        let Some(id) = self.app_drawers.open.clone() else {
            return;
        };
        let Some(drawer) = self
            .app_drawers
            .drawers
            .iter()
            .find(|drawer| drawer.id == id)
            .cloned()
        else {
            return;
        };
        if !self.app_drawers.closing
            && !self.desktop_context.active()
            && app_drawer_dismiss_requested(ctx, rect, self.app_drawers.opened_at)
        {
            self.app_drawers
                .request_close(ctx.input(|input| input.time));
        }
        let layer = app_drawer_overlay_layer(ctx);
        let mut launch = None;
        let mut add = false;
        let mut close = false;
        let mut rename = false;
        let mut reorder_target = None;
        let (pointer, down, released, focused) = ctx.input(|input| {
            (
                input.pointer.latest_pos(),
                input.pointer.primary_down(),
                input.pointer.primary_released(),
                input.focused,
            )
        });
        if !focused || (!down && !released) {
            self.app_drawers.member_drag = None;
        }
        let foreground = self.app_drawer_ink(rect);
        let reveal = self.app_drawers.reveal;
        let header_ink = foreground.gamma_multiply(reveal);
        let source = self.app_drawers.expansion_rects(usable).unwrap().0;
        let (_, _, cell) = desktop_grid_metrics(usable);
        let large_preview = source.width() > cell.x * 1.5;
        let preview_padding = if large_preview { 13.0 } else { 7.0 };
        let preview_icon = if large_preview { 30.0 } else { 14.0 };
        egui::Area::new(layer.id)
            .order(egui::Order::Foreground)
            .fixed_pos(rect.min)
            .movable(false)
            .fade_in(false)
            .constrain(false)
            .show(ctx, |ui| {
                if self.app_drawers.closing {
                    ui.disable();
                }
                ui.set_min_size(rect.size());
                ui.set_max_size(rect.size());
                ui.set_clip_rect(ctx.screen_rect());
                let _ = ui.interact(rect, ui.id().with("shell"), Sense::click_and_drag());
                self.paint_app_drawer_glass(
                    ui.painter(),
                    rect,
                    egui::lerp(if large_preview { 23.0 } else { 16.0 }..=28.0, reveal),
                    true,
                );
                ui.set_clip_rect(rect);
                let inset = egui::lerp(preview_padding..=14.0, reveal);
                let title_rect = Rect::from_min_max(
                    rect.min + vec2(inset, 10.0),
                    pos2(
                        (rect.right() - 72.0).max(rect.left() + inset + 1.0),
                        rect.top() + 38.0,
                    ),
                );
                let response = ui.put(
                    title_rect,
                    egui::TextEdit::singleline(&mut self.app_drawers.editing_name)
                        .frame(false)
                        .font(FontId::proportional(17.0))
                        .text_color(header_ink)
                        .desired_width(title_rect.width()),
                );
                rename = response.lost_focus()
                    || (response.has_focus()
                        && ui.input(|input| input.key_pressed(egui::Key::Enter)));
                for (glyph, offset, hint, target) in [
                    (icons::PLUS, 53.0, "Agregar aplicaciones", &mut add),
                    (icons::X, 22.0, "Cerrar cajón", &mut close),
                ] {
                    let button = Rect::from_center_size(
                        pos2(rect.right() - offset, rect.top() + 24.0),
                        Vec2::splat(26.0),
                    );
                    let response = ui.interact(button, ui.id().with(hint), Sense::click());
                    let close_hovered = glyph == icons::X && response.hovered();
                    if response.hovered() {
                        ui.painter().circle_filled(
                            button.center(),
                            15.0,
                            if close_hovered {
                                Color32::from_rgba_unmultiplied(175, 74, 79, 210)
                            } else {
                                Color32::from_white_alpha(32)
                            },
                        );
                    }
                    ui.painter().text(
                        button.center(),
                        Align2::CENTER_CENTER,
                        glyph,
                        FontId::proportional(20.0),
                        if close_hovered {
                            Color32::WHITE
                        } else {
                            header_ink
                        },
                    );
                    *target = response.on_hover_text(hint).clicked();
                }
                let content = Rect::from_min_max(
                    pos2(
                        rect.left() + inset,
                        rect.top() + egui::lerp(preview_padding..=48.0, reveal),
                    ),
                    rect.max - vec2(inset, egui::lerp(preview_padding..=12.0, reveal)),
                );
                let mut child = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(content)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                child.set_clip_rect(content);
                egui::ScrollArea::vertical()
                    .id_salt(("drawer-apps", &id))
                    .auto_shrink([false, false])
                    .show(&mut child, |ui| {
                        let columns = 3;
                        let row_height = (content.height() / 3.0).max(1.0);
                        let slot_width = content.width() / columns as f32;
                        let rows = drawer.entries.len().div_ceil(columns).max(1);
                        let (grid, _) = ui.allocate_exact_size(
                            vec2(content.width(), rows as f32 * row_height),
                            Sense::hover(),
                        );
                        for (index, entry) in drawer.entries.iter().enumerate() {
                            let bounds = Rect::from_min_size(
                                grid.min
                                    + vec2(
                                        (index % columns) as f32 * slot_width,
                                        (index / columns) as f32 * row_height,
                                    ),
                                vec2(slot_width, row_height),
                            );
                            let response = ui.interact(
                                bounds,
                                ui.id().with(("app", index)),
                                Sense::click_and_drag(),
                            );
                            if focused && response.drag_started_by(egui::PointerButton::Primary) {
                                self.app_drawers.member_drag = Some((id.clone(), index));
                            }
                            if let Some((_, from)) = &self.app_drawers.member_drag {
                                if *from == index {
                                    // The dragged icon is painted above the scroll clip below.
                                    continue;
                                }
                                if pointer.is_some_and(|point| {
                                    content.contains(point) && bounds.contains(point)
                                }) {
                                    paint_desktop_selection(ui.painter(), bounds, reveal);
                                    reorder_target = Some(index);
                                }
                            } else if down && response.is_pointer_button_down_on() {
                                paint_desktop_selection(ui.painter(), bounds, reveal);
                            }
                            paint_app_drawer_entry_icon(
                                ui.painter(),
                                entry,
                                Rect::from_center_size(
                                    pos2(
                                        bounds.center().x,
                                        bounds.top() + row_height * egui::lerp(0.5..=0.34, reveal),
                                    ),
                                    Vec2::splat(egui::lerp(
                                        preview_icon
                                            ..=(row_height * 0.56)
                                                .min(slot_width * 0.56)
                                                .clamp(10.0, DESKTOP_ICON_SIZE),
                                        reveal,
                                    )),
                                ),
                            );
                            paint_app_drawer_label(
                                ui.painter(),
                                pos2(bounds.center().x, bounds.top() + row_height * 0.76),
                                &entry.name,
                                bounds.width() - 8.0,
                                11.0,
                                header_ink,
                            );
                            if response.secondary_clicked() && !self.desktop_context.active() {
                                self.open_member_context(ctx, bounds.center(), entry);
                            }
                            if response.clicked() && self.app_drawers.member_drag.is_none() {
                                launch = Some(entry.clone());
                            }
                        }
                        if drawer.entries.is_empty() {
                            let response = ui.interact(
                                Rect::from_center_size(grid.center(), vec2(76.0, 76.0)),
                                ui.id().with("empty-add"),
                                Sense::click(),
                            );
                            ui.painter().text(
                                response.rect.center(),
                                Align2::CENTER_CENTER,
                                icons::PLUS,
                                FontId::proportional(34.0),
                                foreground,
                            );
                            if response.on_hover_text("Agregar aplicaciones").clicked() {
                                add = true;
                            }
                        }
                    });
            });
        if rename {
            let name = app_drawer_name(&self.app_drawers.editing_name);
            if let Some(drawer) = self
                .app_drawers
                .drawers
                .iter_mut()
                .find(|drawer| drawer.id == id)
            {
                if drawer.name != name {
                    drawer.name = name;
                    self.app_drawers.changed();
                }
            }
        }
        if released {
            self.finish_drawer_drag(ctx, &drawer, rect, usable, reorder_target);
        } else if let (Some((_, from)), Some(point)) = (&self.app_drawers.member_drag, pointer) {
            if let Some(entry) = drawer.entries.get(*from) {
                ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
                let painter = ctx.layer_painter(egui::LayerId::new(
                    egui::Order::Tooltip,
                    layer.id.with("dragged-app"),
                ));
                let pos = point - vec2(DESKTOP_ITEM_WIDTH * 0.5, 28.0);
                paint_desktop_item_at(
                    &painter,
                    &entry.desktop_link(pos),
                    pos,
                    true,
                    0.95,
                    self.desktop_view.size(),
                );
            }
        }
        if add {
            #[cfg(debug_assertions)]
            let review_add = drawer_cycle_review_action(ctx, "add");
            #[cfg(not(debug_assertions))]
            let review_add = false;
            if !review_add {
                if let Some(paths) = rfd::FileDialog::new()
                    .set_title("Agregar aplicaciones")
                    .add_filter("Aplicaciones", &["lnk", "exe", "url", "appref-ms"])
                    .pick_files()
                {
                    let entries = paths
                        .into_iter()
                        .filter(|path| path.is_file())
                        .map(|path| AppDrawerEntry {
                            name: display_name(&path),
                            icon: app_drawer_load_icon(ctx, &path),
                            directory: path.is_dir(),
                            launch: path.clone(),
                            source: path,
                        })
                        .collect();
                    self.app_drawers.add_entries(&id, entries);
                }
            }
        }
        if close {
            self.app_drawers
                .request_close(ctx.input(|input| input.time));
        }
        if let Some(entry) = launch {
            self.activate_app_drawer_entry(ctx, entry);
        }
    }

    fn app_drawer_ink(&self, rect: Rect) -> Color32 {
        self.material_ink(rect, 1.0).fg
    }

    fn paint_app_drawer_glass(&self, painter: &Painter, rect: Rect, radius: f32, expanded: bool) {
        let rounding = Rounding::same(radius);
        painter.add(
            egui::epaint::Shadow {
                offset: vec2(0.0, if expanded { 5.0 } else { 2.0 }),
                blur: if expanded { 16.0 } else { 8.0 },
                spread: 0.0,
                color: Color32::from_black_alpha(if expanded { 26 } else { 14 }),
            }
            .as_shape(rect, rounding),
        );
        if expanded {
            // The local backdrop reveals the live wallpaper, keeping covered
            // desktop shortcuts from mixing with the drawer's own app grid.
            let screen = self.wallpaper_screen_rect;
            let uv = Rect::from_min_max(
                pos2(
                    (rect.left() - screen.left()) / screen.width().max(1.0),
                    (rect.top() - screen.top()) / screen.height().max(1.0),
                ),
                pos2(
                    (rect.right() - screen.left()) / screen.width().max(1.0),
                    (rect.bottom() - screen.top()) / screen.height().max(1.0),
                ),
            );
            let mut backdrop = egui::epaint::RectShape::filled(rect, rounding, Color32::WHITE);
            backdrop.fill_texture_id = self.wallpaper.id();
            backdrop.uv = uv;
            painter.add(backdrop);
            self.desktop_view.paint_development_filter(painter, rect, rounding);
        }
        self.paint_system_material(
            painter,
            rect,
            rounding,
            1.0,
            self.taskbar_settings.show_borders,
        );
    }
}

fn app_drawer_overlay_layer(ctx: &egui::Context) -> egui::LayerId {
    let layer = egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::new("desktop-app-drawer-overlay"),
    );
    let shell = egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::new("desktop-system-overlay"),
    );
    // move_to_top marks a set in egui 0.29; call order does not break ties.
    // A hidden drawer falls behind the shell, whose pointer shield would then
    // swallow its controls forever after reopening. Retain an explicit order.
    ctx.set_sublayer(shell, layer);
    ctx.move_to_top(layer);
    layer
}

fn app_drawer_dismiss_requested(ctx: &egui::Context, rect: Rect, opened_at: f64) -> bool {
    // Context::input holds an exclusive Context lock in egui 0.29.
    // Read popup state first; acquiring Context memory inside input deadlocks
    // on every primary press, including a press on the close button.
    let popup_open = ctx.memory(|memory| memory.any_popup_open());
    ctx.input(|input| {
        input.key_pressed(egui::Key::Escape)
            || (input.pointer.primary_pressed()
                && input.time > opened_at
                && !popup_open
                && input
                    .pointer
                    .latest_pos()
                    .is_some_and(|point| !rect.contains(point)))
    })
}

fn app_drawer_entry_from_desktop(item: &DesktopItem) -> AppDrawerEntry {
    AppDrawerEntry {
        source: item.path.clone(),
        launch: item.launch_path.clone(),
        name: item.name.clone(),
        directory: item.is_dir,
        icon: item.icon.clone(),
    }
}

fn app_drawer_card_rect(rect: Rect) -> Rect {
    let side = (rect.width() - 12.0).min(rect.height() - 33.0).max(1.0);
    Rect::from_min_size(
        pos2(rect.center().x - side * 0.5, rect.top() + 6.0),
        Vec2::splat(side),
    )
}

fn paint_app_drawer_entry_icon(painter: &Painter, entry: &AppDrawerEntry, rect: Rect) {
    if entry.directory {
        crate::app_art::Art::folder(painter.ctx(), &entry.launch).paint(painter, rect, 1.0);
    } else if let Some(icon) = &entry.icon {
        painter.image(
            icon.id(),
            rect,
            Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    } else {
        paint_missing_icon(painter, rect, 1.0);
    }
}

fn paint_app_drawer_label(
    painter: &Painter,
    position: Pos2,
    text: &str,
    width: f32,
    size: f32,
    color: Color32,
) {
    let mut job = egui::text::LayoutJob::simple(
        text.to_owned(),
        FontId::proportional(size),
        color,
        width.max(1.0),
    );
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('…');
    let galley = painter.layout_job(job);
    let position = position - vec2(galley.size().x * 0.5, 0.0);
    painter
        .with_clip_rect(painter.clip_rect().intersect(Rect::from_min_size(
            position,
            vec2(width.max(1.0), size * 1.8),
        )))
        .galley(position, galley, color);
}

#[cfg(test)]
mod app_drawer_tests {
    use super::*;
    fn drawer(id: &str, col: usize, row: usize) -> AppDrawer {
        AppDrawer {
            id: id.to_owned(),
            name: id.to_owned(),
            cell: DesktopCell { col, row },
            large: true,
            entries: Vec::new(),
        }
    }
    #[test]
    fn expansion_uses_three_cells_and_preserves_the_source_corner_at_edges() {
        let usable = Rect::from_min_size(pos2(11.0, 17.0), vec2(920.0, 660.0));
        let (cols, rows, cell) = desktop_grid_metrics(usable);
        for (col, row) in [(0, 0), (cols - 2, 0), (0, rows - 2), (cols - 2, rows - 2)] {
            let mut library = AppDrawers {
                drawers: vec![drawer("a", col, row)],
                ..Default::default()
            };
            let homes = library.reserved_cells(usable);
            library.start_open("a".into(), 10.0);
            let (source, expanded) = library.expansion_rects(usable).unwrap();
            assert!((source.width() - source.height()).abs() < 0.001);
            assert_eq!(library.overlay_rect(usable), Some(source));
            let footprint = cell + desktop_grid_step(usable) * 2.0;
            let expected_side = (footprint.x - 12.0).min(footprint.y - 33.0);
            assert!((expanded.size() - Vec2::splat(expected_side)).length() < 0.001);
            assert!(usable.contains_rect(expanded));
            if col == 0 {
                assert!((source.left() - expanded.left()).abs() < 0.001);
            } else {
                assert!((source.right() - expanded.right()).abs() < 0.001);
            }
            if row == 0 {
                assert!((source.top() - expanded.top()).abs() < 0.001);
            } else {
                assert!((source.bottom() - expanded.bottom()).abs() < 0.001);
            }
            library.advance_motion(10.3);
            let final_rect = library.overlay_rect(usable).unwrap();
            assert!(
                final_rect.min.distance(expanded.min) < 0.001
                    && final_rect.max.distance(expanded.max) < 0.001
            );
            assert_eq!(library.reserved_cells(usable), homes);
        }
    }

    #[test]
    fn closing_keeps_the_drawer_until_animation_ends_and_can_reverse_smoothly() {
        let mut library = AppDrawers {
            drawers: vec![drawer("a", 0, 0)],
            ..Default::default()
        };
        library.start_open("a".into(), 1.0);
        library.advance_motion(1.1);
        let partly_open = library.reveal;
        assert!(partly_open > 0.0 && partly_open < 1.0);
        library.request_close(1.1);
        assert_eq!(library.reveal, partly_open);
        library.advance_motion(1.15);
        let partly_closed = library.reveal;
        assert!(partly_closed < partly_open && library.open.is_some());
        library.start_open("a".into(), 1.15);
        assert_eq!(library.reveal, partly_closed);
        library.advance_motion(1.5);
        assert_eq!(library.reveal, 1.0);
        library.request_close(1.5);
        library.advance_motion(1.7);
        assert!(library.open.is_none());
        assert_eq!(library.reveal, 0.0);
    }
    #[test]
    fn large_drawer_reserves_four_cells_and_temporarily_compacts_without_losing_its_preference() {
        let library = AppDrawers {
            drawers: vec![drawer("a", 4, 3)],
            ..Default::default()
        };
        let wide = Rect::from_min_size(Pos2::ZERO, vec2(920.0, 660.0));
        assert_eq!(library.reserved_cells(wide).len(), 4);
        let small = Rect::from_min_size(Pos2::ZERO, vec2(92.0, 330.0));
        let placement = library.placements(small)[0];
        assert_eq!(placement.span, 1);
        assert!(small.contains_rect(placement.rect));
        assert_eq!(library.drawers[0].cell, DesktopCell { col: 4, row: 3 });
        assert_eq!(
            library.placements(wide)[0].cell,
            DesktopCell { col: 4, row: 3 }
        );
    }
    #[test]
    fn relocating_drawers_never_reserves_the_same_cell_twice() {
        let library = AppDrawers {
            drawers: vec![drawer("a", 0, 0), drawer("b", 0, 0), drawer("c", 8, 8)],
            ..Default::default()
        };
        let usable = Rect::from_min_size(Pos2::ZERO, vec2(552.0, 440.0));
        let placements = library.placements(usable);
        let total = placements
            .iter()
            .map(|placement| placement.span * placement.span)
            .sum::<usize>();
        assert_eq!(library.reserved_cells(usable).len(), total);
        for placement in placements {
            assert!(usable.contains_rect(placement.rect));
        }
    }

    #[test]
    fn drawer_membership_and_manual_position_survive_reload_without_changing_files() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory =
            std::env::temp_dir().join(format!("mbs-drawer-test-{}-{unique}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let source = directory.join("Música_日本語.txt");
        std::fs::write(&source, b"unchanged local file").unwrap();
        let entry = AppDrawerEntry {
            source: source.clone(),
            launch: source.clone(),
            name: "Música 日本語".into(),
            directory: false,
            icon: None,
        };
        let mut library = AppDrawers::default();
        let first = library.create(
            "Trabajo",
            DesktopCell { col: 3, row: 2 },
            vec![entry.clone()],
        );
        let second_source = directory.join("second.txt");
        std::fs::write(&second_source, b"second unchanged file").unwrap();
        let second_entry = AppDrawerEntry {
            source: second_source.clone(),
            launch: second_source.clone(),
            name: "Second".into(),
            directory: false,
            icon: None,
        };
        let second = library.create(
            "Herramientas",
            DesktopCell { col: 7, row: 0 },
            vec![second_entry],
        );
        assert!(library.add_entries(&second, vec![entry.clone()]));
        assert!(!library.add_entries(&second, vec![entry]));
        assert!(library.reorder_entry(&second, 1, 0));
        assert!(!library.reorder_entry(&second, 0, 99));
        assert!(library
            .drawers
            .iter()
            .find(|drawer| drawer.id == first)
            .unwrap()
            .entries
            .is_empty());
        library.storage_path = Some(directory.join("drawers.sqlite"));
        library.save().unwrap();
        let loaded = AppDrawers::load_from(
            &egui::Context::default(),
            library.storage_path.as_ref().unwrap(),
        );
        assert_eq!(loaded.drawers.len(), 2);
        let drawer = loaded
            .drawers
            .iter()
            .find(|drawer| drawer.id == second)
            .unwrap();
        assert_eq!(drawer.cell, DesktopCell { col: 7, row: 0 });
        assert_eq!(drawer.entries.len(), 2);
        assert_eq!(drawer.entries[0].source, source);
        assert_eq!(drawer.entries[0].name, "Música 日本語");
        assert_eq!(drawer.entries[1].source, second_source);
        assert_eq!(std::fs::read(&source).unwrap(), b"unchanged local file");
        assert_eq!(
            std::fs::read(&second_source).unwrap(),
            b"second unchanged file"
        );
        std::fs::remove_file(directory.join("drawers.sqlite")).unwrap();
        std::fs::remove_file(source).unwrap();
        std::fs::remove_file(second_source).unwrap();
        std::fs::remove_dir(directory).unwrap();
    }
}
