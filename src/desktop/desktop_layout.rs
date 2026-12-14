/// A preferred cell belongs to the user's arrangement, independently of pixels,
/// the shelf edge, and temporary reductions in the available desktop area.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct DesktopCell {
    col: usize,
    row: usize,
}

#[derive(Default)]
struct DesktopLayout {
    preferred: HashMap<String, DesktopCell>,
    dirty: bool,
    reserved: HashSet<DesktopCell>,
}

impl DesktopLayout {
    #[cfg(test)]
    fn reconcile(&mut self, keys: &[String], usable: Rect) -> Vec<DesktopCell> {
        self.retain_inventory(keys);
        self.arrange(keys, usable)
    }

    fn retain_inventory(&mut self, keys: &[String]) {
        let current = keys.iter().collect::<HashSet<_>>();
        let before = self.preferred.len();
        self.preferred.retain(|key, _| current.contains(key));
        self.dirty |= before != self.preferred.len();
    }

    // Painting can happen before the first filesystem snapshot. It must not
    // interpret an empty/unloaded view as deletion of the saved arrangement.
    fn arrange(&mut self, keys: &[String], usable: Rect) -> Vec<DesktopCell> {
        // Reserve every existing icon before inserting any newly discovered file.
        // Incoming filesystem order must never steal an existing user's cell.
        let known = keys
            .iter()
            .filter(|key| self.preferred.contains_key(*key))
            .cloned()
            .collect::<Vec<_>>();
        let existing = self.project(&known, usable);
        let mut occupied = existing.into_iter().collect::<HashSet<_>>();
        occupied.extend(self.reserved.iter().copied());
        let mut reserved = self.preferred.values().copied().collect::<HashSet<_>>();
        let (_, rows, _) = desktop_grid_metrics(usable);
        for key in keys {
            if self.preferred.contains_key(key) {
                continue;
            }
            let mut index = 0;
            let cell = loop {
                let cell = DesktopCell {
                    col: index / rows,
                    row: index % rows,
                };
                if !occupied.contains(&cell) && !reserved.contains(&cell) {
                    break cell;
                }
                index += 1;
            };
            self.preferred.insert(key.clone(), cell);
            reserved.insert(cell);
            occupied.insert(cell);
            self.dirty = true;
        }
        self.project(keys, usable)
    }

    fn project(&self, keys: &[String], usable: Rect) -> Vec<DesktopCell> {
        let (cols, rows, _) = desktop_grid_metrics(usable);
        let mut assigned = vec![None; keys.len()];
        let mut occupied = self.reserved.clone();
        let mut order = (0..keys.len()).collect::<Vec<_>>();
        // A stable tie break also handles duplicate cells in an old/corrupt file.
        order.sort_by_key(|index| {
            let cell = self.preferred[&keys[*index]];
            (cell.col, cell.row, &keys[*index])
        });
        for &index in &order {
            let cell = self.preferred[&keys[index]];
            if cell.col < cols && cell.row < rows && occupied.insert(cell) {
                assigned[index] = Some(cell);
            }
        }
        for index in order {
            if assigned[index].is_some() {
                continue;
            }
            let preferred = self.preferred[&keys[index]];
            // Keep the column (spatial group) whenever it still has space.
            let cell = (0..cols.saturating_mul(rows))
                .map(|slot| DesktopCell {
                    col: slot / rows,
                    row: slot % rows,
                })
                .filter(|cell| !occupied.contains(cell))
                .min_by_key(|cell| {
                    (
                        cell.col.abs_diff(preferred.col),
                        cell.row.abs_diff(preferred.row),
                        cell.col,
                        cell.row,
                    )
                })
                .unwrap_or_else(|| {
                    // Preserve distinct logical cells even when a very small
                    // viewport cannot display the entire desktop at once.
                    let mut col = cols;
                    loop {
                        for row in 0..rows {
                            let cell = DesktopCell { col, row };
                            if !occupied.contains(&cell) {
                                return cell;
                            }
                        }
                        col += 1;
                    }
                });
            occupied.insert(cell);
            assigned[index] = Some(cell);
        }
        assigned.into_iter().map(Option::unwrap).collect()
    }

    fn commit(&mut self, key: &str, cell: DesktopCell) {
        if self.preferred.get(key) != Some(&cell) {
            self.preferred.insert(key.to_owned(), cell);
            self.dirty = true;
        }
    }
}

fn desktop_cell_at(pos: Pos2, usable: Rect) -> DesktopCell {
    let (cols, rows, cell) = desktop_grid_metrics(usable);
    let step = desktop_grid_step(usable);
    let origin = desktop_grid_bounds(usable).min;
    let center = pos + vec2(DESKTOP_ITEM_WIDTH * 0.5, DESKTOP_ITEM_HEIGHT * 0.5);
    DesktopCell {
        col: (((center.x - origin.x - cell.x * 0.5) / step.x)
            .round()
            .max(0.0) as usize)
            .min(cols - 1),
        row: (((center.y - origin.y - cell.y * 0.5) / step.y)
            .round()
            .max(0.0) as usize)
            .min(rows - 1),
    }
}

impl DesktopApp {
    fn reflow_desktop_items(&mut self, usable: Rect) {
        self.desktop_layout.reserved = self.app_drawers.reserved_cells(usable);
        let keys = self
            .desktop_items
            .iter()
            .filter(|item| !self.app_drawers.contains_path(&item.path))
            .map(|item| item.key.clone())
            .collect::<Vec<_>>();
        let cells = self.desktop_layout.arrange(&keys, usable);
        let positions = keys.into_iter().zip(cells).collect::<HashMap<_, _>>();
        for item in &mut self.desktop_items {
            if let Some(cell) = positions.get(&item.key) {
                item.pos = desktop_grid_cell_position(cell.col, cell.row, usable);
            }
        }
        self.desktop_drawer_revision = self.app_drawers.revision;
        self.desktop_drag = None;
        self.marquee_start = None;
        self.marquee_current = None;
        self.persist_desktop_layout();
    }

    fn persist_desktop_layout(&mut self) {
        if !self.desktop_layout.dirty {
            return;
        }
        // Explicit review fixtures must never replace a real user's arrangement.
        #[cfg(debug_assertions)]
        if std::env::args().any(|arg| arg.starts_with("--mbs-review")) {
            return;
        }
        match save_desktop_layout(&self.desktop_layout.preferred) {
            Ok(()) => self.desktop_layout.dirty = false,
            Err(error) => eprintln!("No se pudo guardar la distribución del escritorio: {error}"),
        }
    }
}
