const EXPLORER_DEFAULT_SIZE: Vec2 = Vec2::new(980.0, 620.0);

const EXPLORER_ROW_HEIGHT: f32 = 42.0;
const EXPLORER_DIR_CACHE_LIMIT: usize = 48;
/// Tiempo maximo que un clic espera a que la carpeta cargue para mostrarla en el mismo frame.
const EXPLORER_NAVIGATION_WAIT: Duration = Duration::from_millis(30);

#[cfg(test)]
mod wallpaper_file_context_tests {
    use super::*;

    fn has_wallpaper_action(shape: &egui::Shape) -> bool {
        match shape {
            egui::Shape::Text(text) => text.galley.job.text == "Establecer como fondo",
            egui::Shape::Vec(shapes) => shapes.iter().any(has_wallpaper_action),
            _ => false,
        }
    }

    #[test]
    fn real_file_context_clicks_offer_wallpaper_only_for_media_not_development_pages() {
        for (name, is_dir, expected) in [
            ("photo.JPG", false, true),
            ("photo.jpeg", false, true),
            ("motion.gif", false, true),
            ("motion.mp4", false, true),
            ("index.html", false, false),
            ("index.HTM", false, false),
            ("theme.css", false, false),
            ("app.js", false, false),
            ("photos.jpg", true, false),
        ] {
            let ctx = egui::Context::default();
            let entry =
                FileManagerEntry::new(PathBuf::from(name), name.to_owned(), is_dir, 0, None);
            let pointer = pos2(40.0, 35.0);
            let mut time = 0;
            let mut frame = |events| {
                time += 1;
                let mut actions = ExplorerContentActions::default();
                let output = ctx.run(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(640.0, 480.0))),
                        time: Some(time as f64 / 60.0),
                        events,
                        ..Default::default()
                    },
                    |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            let response = ui.interact(
                                Rect::from_min_size(pos2(10.0, 10.0), vec2(300.0, 60.0)),
                                ui.id().with("file-context-fixture"),
                                Sense::click(),
                            );
                            explorer_wallpaper_context_menu(&response, &entry, &mut actions);
                        });
                    },
                );
                assert!(
                    actions.wallpaper.is_none(),
                    "opening a context menu must not set a wallpaper"
                );
                output
            };
            frame(Vec::new());
            frame(vec![egui::Event::PointerMoved(pointer)]);
            for pressed in [true, false] {
                frame(vec![egui::Event::PointerButton {
                    pos: pointer,
                    button: egui::PointerButton::Secondary,
                    pressed,
                    modifiers: Default::default(),
                }]);
            }
            frame(Vec::new());
            let output = frame(Vec::new());
            let offered = output
                .shapes
                .iter()
                .any(|shape| has_wallpaper_action(&shape.shape));
            assert_eq!(
                offered, expected,
                "wrong wallpaper action policy for {name}"
            );
        }
    }
}

struct ExplorerLocation {
    label: String,
    path: PathBuf,
    home: bool,
    computer: bool,
    icon: &'static str,
    color: Color32,
}

#[derive(Clone, Copy)]
struct ExplorerPalette {
    fg: Color32,
    muted: Color32,
    card_bg: Color32,
    accent: Color32,
    dark: bool,
}

#[derive(Default)]
struct ExplorerContentActions {
    navigate: Option<PathBuf>,
    open_file: Option<PathBuf>,
    wallpaper: Option<PathBuf>,
    select: Option<Option<PathBuf>>,
    sort: Option<FileSortColumn>,
    scrolled_to_selection: bool,
}

#[derive(Clone, Copy)]
enum ExplorerMenuAction {
    Sort(FileSortColumn),
    Direction(bool),
    Grid(bool),
    ToggleHidden,
    ToggleFoldersFirst,
}

impl FileManagerEntry {
    fn new(
        path: PathBuf,
        name: String,
        is_dir: bool,
        size: u64,
        modified: Option<std::time::SystemTime>,
    ) -> Self {
        let mut entry = Self {
            name_key: fold_search_text(&name),
            path,
            name,
            is_dir,
            size,
            modified,
            available_size: None,
            system_drive: false,
            kind: String::new(),
            detail: String::new(),
            size_text: String::new(),
            location: None,
            icon: "",
            icon_color: Color32::WHITE,
        };
        entry.refresh_display();
        entry
    }

    fn from_index(directory: &PathBuf, item: &IndexedItem) -> Self {
        let mut entry = Self::new(
            directory.join(&*item.name),
            item.name.to_string(),
            item.is_dir,
            item.size,
            item.modified,
        );
        entry.location = Some(directory.to_string_lossy().into_owned());
        entry
    }

    fn refresh_display(&mut self) {
        let (icon, color) = explorer_entry_icon(self);
        self.icon = icon;
        self.icon_color = color;
        self.kind = explorer_entry_type(self);
        self.detail = self
            .available_size
            .map(|available| format!("{} disponibles", format_explorer_size(available)))
            .unwrap_or_else(|| format_explorer_date(self.modified));
        self.size_text = if self.is_dir && self.available_size.is_none() {
            String::new()
        } else {
            format_explorer_size(self.size)
        };
    }
}

impl FileManagerState {
    pub(crate) fn execute_shortcut(
        &mut self,
        ctx: &egui::Context,
        action: &crate::shortcuts::Action,
    ) {
        use crate::shortcuts::Action;
        if !self.open || self.minimized {
            return;
        }
        match action {
            Action::Copy => self.stage_selected(FileClipboardMode::Copy),
            Action::Cut => self.stage_selected(FileClipboardMode::Cut),
            Action::Paste => self.paste_clipboard(),
            Action::Delete => self.delete_selected(),
            Action::Back => self.go_back(),
            Action::Forward => self.go_forward(),
            Action::Parent => self.go_up(),
            Action::Refresh => self.reload(),
            Action::NewFolder => self.create_folder(),
            Action::Address => {
                ctx.memory_mut(|m| m.request_focus(self.widget_id("explorer-address-input")))
            }
            Action::Search => {
                ctx.memory_mut(|m| m.request_focus(self.widget_id("explorer-search-input")))
            }
            Action::Close => self.close(),
            Action::Minimize => {
                self.minimized = true;
                self.toolbar_menu = None;
                self.mbs_dragging = false;
                self.mbs_preview = None;
            }
            Action::Maximize | Action::Float | Action::SnapLeft | Action::SnapRight => {
                if self.mbs_zone.is_none() && !self.maximized {
                    self.restore_position = self.position;
                    self.restore_size = self.size;
                }
                match action {
                    Action::Maximize if !self.maximized => {
                        self.maximized = true;
                        self.mbs_zone = None;
                    }
                    Action::SnapLeft | Action::SnapRight => {
                        self.maximized = false;
                        let zone = if *action == Action::SnapLeft {
                            crate::mbs::MbsZone::Left
                        } else {
                            crate::mbs::MbsZone::Right
                        };
                        let desktop = crate::mbs::work_area(ctx);
                        let pointer = self
                            .window_rect
                            .map_or(desktop.center(), |rect| rect.center());
                        let plan = crate::mbs::plan_snap(ctx, self.owner, zone, pointer, desktop);
                        crate::mbs::apply_snap_plan(ctx, &plan);
                        self.mbs_zone = Some(plan.zone);
                    }
                    _ => {
                        self.maximized = false;
                        self.mbs_zone = None;
                        self.position = self.restore_position;
                        self.size = self.restore_size;
                    }
                }
            }
            _ => {}
        }
    }

    pub(crate) fn new() -> Self {
        Self::new_instance(0)
    }

    /// Ventana adicional del explorador, independiente de las demas.
    pub(crate) fn new_instance(instance: u32) -> Self {
        let home = explorer_home_dir();
        let mut state = Self {
            instance,
            owner: crate::mbs::instance_owner("explorer", instance),
            open: false,
            minimized: false,
            maximized: false,
            size: EXPLORER_DEFAULT_SIZE,
            position: None,
            restore_size: EXPLORER_DEFAULT_SIZE,
            restore_position: None,
            maximize_progress: 0.0,
            mbs_zone: None,
            mbs_preview: None,
            mbs_dragging: false,
            mbs_resizing: false,
            window_rect: None,
            current_path: home.clone(),
            home_view: true,
            computer_view: false,
            history: vec![(home, true, false)],
            history_index: 0,
            entries: Vec::new(),
            selected: None,
            address_query: "Inicio".to_owned(),
            search_query: String::new(),
            search: ExplorerSearch::default(),
            grid_view: false,
            grid_columns: 1,
            sort_column: FileSortColumn::Name,
            sort_ascending: true,
            clipboard: None,
            operation_rx: None,
            operation_in_progress: false,
            toolbar_menu: None,
            last_menu: FileManagerMenu::Sort,
            toolbar_menu_anchor: Pos2::ZERO,
            menu_buttons: [
                (FileManagerMenu::Sort, Rect::NOTHING),
                (FileManagerMenu::View, Rect::NOTHING),
                (FileManagerMenu::Settings, Rect::NOTHING),
            ],
            show_hidden: false,
            folders_first: true,
            loading: false,
            load_rx: None,
            locations: explorer_locations(),
            dir_cache: HashMap::new(),
            dir_cache_order: VecDeque::new(),
            repaint: None,
            reset_scroll: false,
            scroll_to_selected: false,
        };
        state.reload();
        state
    }

    pub(crate) fn activate(&mut self) {
        self.open = true;
        self.minimized = false;
        if self.entries.is_empty() && !self.loading {
            self.reload();
        }
    }

    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    /// Coloca una ventana nueva desplazada respecto al centro.
    pub(crate) fn offset_new_window(&mut self, ctx: &egui::Context, offset: f32) {
        let screen = crate::mbs::work_area(ctx);
        self.position = Some(screen.center() - self.size * 0.5 + vec2(offset, offset));
    }

    #[cfg(debug_assertions)]
    pub(crate) fn prepare_floating_visual_review(&mut self, position: Pos2, size: Vec2) {
        self.position = Some(position);
        self.size = size;
        self.restore_position = Some(position);
        self.restore_size = size;
        self.mbs_zone = None;
        self.mbs_preview = None;
        self.mbs_dragging = false;
        self.mbs_resizing = false;
        self.maximized = false;
        self.minimized = false;
        self.open = true;
    }

    pub(crate) fn instance(&self) -> u32 {
        self.instance
    }

    pub(crate) fn owner(&self) -> &'static str {
        self.owner
    }

    pub(crate) fn is_minimized(&self) -> bool {
        self.minimized
    }

    /// Titulo para la vista previa de la barra de tareas.
    pub(crate) fn title(&self) -> String {
        let location = if self.computer_view {
            "Este equipo".to_owned()
        } else if self.home_view {
            "Inicio".to_owned()
        } else {
            self.current_path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| self.current_path.to_string_lossy().into_owned())
        };
        format!("Explorador - {location}")
    }

    fn widget_id(&self, name: &str) -> egui::Id {
        egui::Id::new((name, self.instance))
    }

    pub(crate) fn area_id(&self) -> egui::Id {
        egui::Id::new(("rimios-file-explorer", self.instance))
    }

    pub(crate) fn close(&mut self) {
        self.open = false;
        self.minimized = false;
        self.mbs_zone = None;
        self.mbs_preview = None;
        self.mbs_dragging = false;
        self.window_rect = None;
        self.toolbar_menu = None;
        // El indice de busqueda puede ocupar bastante memoria: se libera al cerrar.
        self.search.index = None;
        self.search.clear_query();
        self.search_query.clear();
    }

    pub(crate) fn mbs_zone(&self) -> Option<crate::mbs::MbsZone> {
        (self.open && !self.minimized)
            .then_some(self.mbs_zone)
            .flatten()
    }

    pub(crate) fn open_path(&mut self, path: PathBuf) {
        if path.is_dir() {
            self.open = true;
            self.minimized = false;
            self.navigate(path, false);
        } else {
            crate::desktop::open_system_path(&path);
        }
    }

    fn navigate(&mut self, path: PathBuf, home_view: bool) {
        if !home_view && !path.is_dir() {
            return;
        }
        self.current_path = path.clone();
        self.home_view = home_view;
        self.computer_view = false;
        self.address_query = explorer_address_text(&path, home_view);
        self.selected = None;
        self.search_query.clear();
        self.history.truncate(self.history_index + 1);
        self.history.push((path, home_view, false));
        self.history_index = self.history.len() - 1;
        self.show_new_location();
    }

    fn navigate_computer(&mut self) {
        self.home_view = false;
        self.computer_view = true;
        self.selected = None;
        self.address_query = "Este equipo".to_owned();
        self.search_query.clear();
        self.history.truncate(self.history_index + 1);
        self.history.push((self.current_path.clone(), false, true));
        self.history_index = self.history.len() - 1;
        self.show_new_location();
    }

    /// Muestra al instante la carpeta desde la cache (si existe) y la refresca en segundo plano.
    fn show_new_location(&mut self) {
        self.reset_scroll = true;
        self.toolbar_menu = None;
        match self
            .current_cache_key()
            .and_then(|key| self.dir_cache.get(&key))
        {
            Some(cached) => {
                self.entries = cached.clone();
                self.sort_entries();
                self.start_load(Duration::ZERO);
            }
            None => {
                self.entries.clear();
                self.start_load(EXPLORER_NAVIGATION_WAIT);
            }
        }
    }

    fn current_cache_key(&self) -> Option<PathBuf> {
        (!self.home_view && !self.computer_view).then(|| self.current_path.clone())
    }

    fn remember_directory(&mut self, key: PathBuf, entries: &[FileManagerEntry]) {
        if let Some(position) = self.dir_cache_order.iter().position(|item| *item == key) {
            self.dir_cache_order.remove(position);
        }
        self.dir_cache_order.push_back(key.clone());
        self.dir_cache.insert(key, entries.to_vec());
        while self.dir_cache_order.len() > EXPLORER_DIR_CACHE_LIMIT {
            if let Some(oldest) = self.dir_cache_order.pop_front() {
                self.dir_cache.remove(&oldest);
            }
        }
    }

    fn visible_entries(&self) -> &[FileManagerEntry] {
        if self.search_query.trim().is_empty() {
            &self.entries
        } else {
            &self.search.results
        }
    }

    fn move_selection(&mut self, delta: isize) {
        let entries = self.visible_entries();
        if entries.is_empty() {
            return;
        }
        let last = entries.len() as isize - 1;
        let current = self
            .selected
            .as_ref()
            .and_then(|selected| entries.iter().position(|entry| &entry.path == selected));
        let next = match current {
            Some(index) => (index as isize + delta).clamp(0, last),
            None if delta < 0 => last,
            None => 0,
        };
        self.selected = Some(entries[next as usize].path.clone());
        self.scroll_to_selected = true;
    }

    fn open_selected(&mut self) {
        let Some(selected) = self.selected.clone() else {
            return;
        };
        let Some(is_dir) = self
            .visible_entries()
            .iter()
            .find(|entry| entry.path == selected)
            .map(|entry| entry.is_dir)
        else {
            return;
        };
        if is_dir {
            self.navigate(selected, false);
        } else {
            crate::desktop::open_system_path(&selected);
        }
    }

    fn navigate_without_history(&mut self, path: PathBuf, home_view: bool, computer_view: bool) {
        self.address_query = if computer_view {
            "Este equipo".to_owned()
        } else {
            explorer_address_text(&path, home_view)
        };
        self.current_path = path;
        self.home_view = home_view;
        self.computer_view = computer_view;
        self.selected = None;
        self.search_query.clear();
        self.show_new_location();
    }

    fn go_back(&mut self) {
        if self.history_index == 0 {
            return;
        }
        self.history_index -= 1;
        let (path, home_view, computer_view) = self.history[self.history_index].clone();
        self.navigate_without_history(path, home_view, computer_view);
    }

    fn go_forward(&mut self) {
        if self.history_index + 1 >= self.history.len() {
            return;
        }
        self.history_index += 1;
        let (path, home_view, computer_view) = self.history[self.history_index].clone();
        self.navigate_without_history(path, home_view, computer_view);
    }

    fn go_up(&mut self) {
        if self.home_view || self.computer_view {
            return;
        }
        if let Some(parent) = self.current_path.parent() {
            self.navigate(parent.to_path_buf(), false);
        } else {
            self.navigate_computer();
        }
    }

    fn reload(&mut self) {
        self.dir_cache.clear();
        self.dir_cache_order.clear();
        self.search.invalidate();
        self.start_load(Duration::ZERO);
    }

    /// Tras copiar, mover, borrar o crear: recarga la carpeta sin reiniciar la busqueda visible;
    /// el indice se reconstruye en la proxima busqueda.
    fn refresh_after_change(&mut self) {
        self.dir_cache.clear();
        self.dir_cache_order.clear();
        if let Some(index) = &mut self.search.index {
            index.invalidated = true;
        }
        self.start_load(Duration::ZERO);
    }

    /// Lee la carpeta actual en otro hilo. Con `wait` > 0 espera un instante al resultado
    /// para que las carpetas normales aparezcan sin parpadeo en el mismo clic.
    fn start_load(&mut self, wait: Duration) {
        let path = self.current_path.clone();
        let home_view = self.home_view;
        let computer_view = self.computer_view;
        let show_hidden = self.show_hidden;
        let (sort_column, sort_ascending, folders_first) =
            (self.sort_column, self.sort_ascending, self.folders_first);
        let cache_key = self.current_cache_key();
        let repaint = self.repaint.clone();
        let (tx, rx) = mpsc::channel();
        self.loading = true;
        thread::spawn(move || {
            let mut entries = if computer_view {
                load_system_drive_entries()
            } else if home_view {
                load_recent_entries(&path)
            } else {
                load_directory_entries(&path, show_hidden)
            };
            if !home_view {
                sort_file_manager_entries(&mut entries, sort_column, sort_ascending, folders_first);
            }
            if tx
                .send(FileManagerLoadResult { cache_key, entries })
                .is_ok()
            {
                if let Some(ctx) = repaint {
                    ctx.request_repaint();
                }
            }
        });
        if !wait.is_zero() {
            if let Ok(result) = rx.recv_timeout(wait) {
                self.apply_load(result);
                return;
            }
        }
        self.load_rx = Some(rx);
    }

    fn apply_load(&mut self, result: FileManagerLoadResult) {
        self.entries = result.entries;
        if !self.home_view {
            self.sort_entries();
        }
        if let Some(key) = result.cache_key {
            let entries = std::mem::take(&mut self.entries);
            self.remember_directory(key, &entries);
            self.entries = entries;
        }
        self.loading = false;
        self.load_rx = None;
    }

    fn poll_load(&mut self) {
        let Some(rx) = &self.load_rx else {
            return;
        };
        match rx.try_recv() {
            Ok(result) => self.apply_load(result),
            Err(TryRecvError::Disconnected) => {
                self.loading = false;
                self.load_rx = None;
            }
            Err(TryRecvError::Empty) => {}
        }
    }

    fn poll_operation(&mut self) {
        let Some(rx) = &self.operation_rx else {
            return;
        };
        match rx.try_recv() {
            Ok(()) | Err(TryRecvError::Disconnected) => {
                self.operation_rx = None;
                self.operation_in_progress = false;
                self.refresh_after_change();
            }
            Err(TryRecvError::Empty) => {}
        }
    }

    fn sort_entries(&mut self) {
        sort_file_manager_entries(
            &mut self.entries,
            self.sort_column,
            self.sort_ascending,
            self.folders_first,
        );
        sort_file_manager_entries(
            &mut self.search.results,
            self.sort_column,
            self.sort_ascending,
            self.folders_first,
        );
    }

    fn set_sort(&mut self, column: FileSortColumn) {
        if self.sort_column == column {
            self.sort_ascending = !self.sort_ascending;
        } else {
            self.sort_column = column;
            self.sort_ascending = true;
        }
        self.sort_entries();
    }

    fn create_folder(&mut self) {
        if self.home_view || self.computer_view || !self.current_path.is_dir() {
            return;
        }
        let mut index = 1;
        loop {
            let name = if index == 1 {
                "Nueva carpeta".to_owned()
            } else {
                format!("Nueva carpeta {index}")
            };
            let path = self.current_path.join(name);
            if !path.exists() {
                if std::fs::create_dir(&path).is_ok() {
                    self.selected = Some(path);
                    self.scroll_to_selected = true;
                    self.refresh_after_change();
                }
                break;
            }
            index += 1;
        }
    }

    fn stage_selected(&mut self, mode: FileClipboardMode) {
        let Some(path) = self.selected.clone().filter(|path| path.exists()) else {
            return;
        };
        self.clipboard = Some(FileClipboard { path, mode });
    }

    fn paste_clipboard(&mut self) {
        if self.home_view
            || self.computer_view
            || self.operation_in_progress
            || !self.current_path.is_dir()
        {
            return;
        }
        let Some(clipboard) = self.clipboard.clone().filter(|item| item.path.exists()) else {
            return;
        };
        if clipboard.path.is_dir() && self.current_path.starts_with(&clipboard.path) {
            return;
        }
        if clipboard.mode == FileClipboardMode::Cut
            && clipboard.path.parent() == Some(self.current_path.as_path())
        {
            return;
        }
        let Some(name) = clipboard.path.file_name() else {
            return;
        };
        let source = clipboard.path.clone();
        let destination = unique_file_destination(self.current_path.join(name));
        let mode = clipboard.mode;
        let (tx, rx) = mpsc::channel();
        self.operation_rx = Some(rx);
        self.operation_in_progress = true;
        if mode == FileClipboardMode::Cut {
            self.clipboard = None;
        }
        let repaint = self.repaint.clone();
        thread::spawn(move || {
            match mode {
                FileClipboardMode::Copy => {
                    let _ = copy_file_manager_path(&source, &destination);
                }
                FileClipboardMode::Cut => {
                    if std::fs::rename(&source, &destination).is_err()
                        && copy_file_manager_path(&source, &destination).is_ok()
                    {
                        let _ = remove_file_manager_path(&source);
                    }
                }
            }
            let _ = tx.send(());
            if let Some(ctx) = repaint {
                ctx.request_repaint();
            }
        });
    }

    fn delete_selected(&mut self) {
        if self.operation_in_progress {
            return;
        }
        let Some(path) = self.selected.take().filter(|path| path.exists()) else {
            return;
        };
        crate::desktop::delete_system_paths(&[path.clone()]);
        // Se quita de la vista al instante; la papelera trabaja en segundo plano.
        self.entries.retain(|entry| entry.path != path);
        self.search.results.retain(|entry| entry.path != path);
        let (tx, rx) = mpsc::channel();
        self.operation_rx = Some(rx);
        self.operation_in_progress = true;
        let repaint = self.repaint.clone();
        thread::spawn(move || {
            let started = Instant::now();
            while path.exists() && started.elapsed() < Duration::from_secs(15) {
                thread::sleep(Duration::from_millis(60));
            }
            let _ = tx.send(());
            if let Some(ctx) = repaint {
                ctx.request_repaint();
            }
        });
    }

    pub(crate) fn blocks_pointer(&self, pointer: Option<Pos2>) -> bool {
        self.open
            && !self.minimized
            && self
                .window_rect
                .is_some_and(|rect| pointer.is_some_and(|pos| rect.contains(pos)))
    }

    pub(crate) fn covers_desktop(&self, desktop: Rect) -> bool {
        if !self.open || self.minimized {
            return false;
        }
        self.maximized
            || self
                .window_rect
                .is_some_and(|rect| rect_covers_desktop(rect, desktop))
    }

    pub(crate) fn window_rect(&self) -> Option<Rect> {
        (self.open && !self.minimized)
            .then_some(self.window_rect)
            .flatten()
    }
}

fn rect_covers_desktop(rect: Rect, desktop: Rect) -> bool {
    const TOLERANCE: f32 = 8.0;
    rect.left() <= desktop.left() + TOLERANCE
        && rect.top() <= desktop.top() + TOLERANCE
        && rect.right() >= desktop.right() - TOLERANCE
        && rect.bottom() >= desktop.bottom() - TOLERANCE
}

pub(crate) fn show(
    ctx: &egui::Context,
    desktop: Rect,
    state: &mut FileManagerState,
    mbs: &mut crate::mbs::MbsManager,
    focused: bool,
) {
    if state.repaint.is_none() {
        state.repaint = Some(ctx.clone());
    }
    state.poll_load();
    state.poll_operation();
    let logically_visible = state.open && !state.minimized;
    if !logically_visible {
        state.mbs_preview = None;
        state.window_rect = None;
        state.toolbar_menu = None;
        crate::mbs::paint_preview(ctx, state.owner, desktop, None);
    }
    if logically_visible {
        close_explorer_menu_on_outside_input(ctx, state, focused);
        handle_explorer_keyboard(ctx, state, focused);
        state.update_search(ctx);
    }

    let (mouse_back, mouse_forward) = ctx.input(|input| {
        (
            input.pointer.button_pressed(egui::PointerButton::Extra1),
            input.pointer.button_pressed(egui::PointerButton::Extra2),
        )
    });
    if logically_visible && mouse_back {
        state.go_back();
    }
    if logically_visible && mouse_forward {
        state.go_forward();
    }

    // El MBS puede reacomodar esta ventana cuando otra se suelta en su zona del mosaico.
    if let Some(zone) = crate::mbs::take_zone_reassignment(ctx, state.owner) {
        state.maximized = false;
        state.mbs_zone = Some(zone);
    }
    if logically_visible {
        if let Some(zone) = state.mbs_zone {
            let target = crate::mbs::target_rect_for_context(ctx, zone, desktop);
            state.position = Some(target.min);
            state.size = target.size();
        }
    }

    state.maximize_progress = if state.maximized { 1.0 } else { 0.0 };

    // El MBS decide los limites: tamano entre el minimo de la app y el area de trabajo, y una
    // posicion que puede salir en parte de la pantalla sin perder la barra de titulo.
    let normal_size = if state.mbs_zone.is_some() {
        state.size.min(desktop.size())
    } else {
        crate::mbs::constrain_window_size(state.owner, state.size, desktop)
    };
    let default_position = desktop.center() - normal_size * 0.5;
    let normal_position = if state.mbs_zone.is_some() {
        state.position.unwrap_or(default_position)
    } else {
        crate::mbs::constrain_window_position(
            state.position.unwrap_or(default_position),
            normal_size,
            desktop,
        )
    };
    if !state.maximized {
        state.position = Some(normal_position);
        state.size = normal_size;
        if state.mbs_zone.is_none() {
            state.restore_position = Some(normal_position);
            state.restore_size = normal_size;
        }
    }

    let animation_t = if state.maximized { 1.0 } else { 0.0 };
    let target_rect = if state.maximized {
        desktop
    } else {
        Rect::from_min_size(normal_position, normal_size)
    };
    let visibility = if state.open {
        if state.minimized {
            crate::mbs::MbsWindowVisibility::Minimized
        } else {
            crate::mbs::MbsWindowVisibility::Visible
        }
    } else {
        crate::mbs::MbsWindowVisibility::Closed
    };
    let Some(mbs_frame) = mbs.window_frame(
        ctx,
        desktop,
        crate::mbs::MbsWindowRequest {
            owner: state.owner,
            layer: state.area_id(),
            title: "Explorador",
            target: target_rect,
            visibility,
            dragging: state.mbs_dragging,
            resizing: state.mbs_resizing,
            snapped: state.mbs_zone.is_some(),
            zone: state.mbs_zone,
            maximized: state.maximized,
            focused,
        },
    ) else {
        state.mbs_dragging = false;
        return;
    };

    let _area = egui::Area::new(state.area_id())
        .order(egui::Order::Foreground)
        .movable(false)
        .interactable(mbs_frame.interaction_enabled)
        .fade_in(false)
        .constrain(false)
        .fixed_pos(mbs_frame.rect.min)
        .show(ctx, |ui| {
            ui.set_opacity(mbs_frame.opacity);
            ui.set_clip_rect(mbs_frame.rect.intersect(desktop));
            if !logically_visible {
                ui.disable();
            }
            ui.set_min_size(mbs_frame.rect.size());
            ui.set_max_size(mbs_frame.rect.size());
            crate::mbs::paint_window_effect(
                ui.painter(),
                Rect::from_min_size(ui.min_rect().min, mbs_frame.rect.size()),
                crate::mbs::window_rounding(ctx, state.maximized),
                mbs_frame.opacity,
                mbs_frame.effect_strength,
                focused,
            );
            paint_file_explorer_window(ctx, ui, state, desktop, mbs_frame.rect.size(), animation_t);
            state.mbs_resizing = false;
            if !state.maximized && state.mbs_zone.is_none() && mbs_frame.interaction_enabled {
                let rect = Rect::from_min_size(ui.min_rect().min, mbs_frame.rect.size());
                if let Some(resized) =
                    crate::mbs::window_resize_edges(ui, state.owner, rect, desktop)
                {
                    state.position = Some(resized.min);
                    state.size = resized.size();
                    state.mbs_resizing = true;
                }
            }
        });
    state.window_rect =
        (logically_visible && mbs.is_on_current_workspace(state.owner)).then_some(mbs_frame.rect);
    crate::mbs::paint_preview(ctx, state.owner, desktop, state.mbs_preview);
}

/// Cierra el menu abierto con Esc o con un clic fuera de la ventana (escritorio, barra de
/// tareas, otra ventana). Los clics dentro de la ventana los captura el fondo del propio menu.
fn close_explorer_menu_on_outside_input(
    ctx: &egui::Context,
    state: &mut FileManagerState,
    focused: bool,
) {
    if state.toolbar_menu.is_none() {
        return;
    }
    let explorer_layer = egui::LayerId::new(egui::Order::Foreground, state.area_id());
    let (escape, pressed_at) = ctx.input(|input| {
        (
            input.key_pressed(egui::Key::Escape),
            input
                .pointer
                .any_pressed()
                .then(|| input.pointer.interact_pos())
                .flatten(),
        )
    });
    let pressed_outside = pressed_at.is_some_and(|pointer| {
        !state.window_rect.is_some_and(|rect| rect.contains(pointer))
            || ctx.layer_id_at(pointer) != Some(explorer_layer)
    });
    if (escape && focused) || pressed_outside || !focused {
        state.toolbar_menu = None;
    }
}

fn handle_explorer_keyboard(ctx: &egui::Context, state: &mut FileManagerState, focused: bool) {
    if !focused || state.toolbar_menu.is_some() || ctx.memory(|memory| memory.focused().is_some()) {
        return;
    }
    let grid = state.grid_view && !(state.home_view && state.search_query.trim().is_empty());
    let row_step = if grid {
        state.grid_columns.max(1) as isize
    } else {
        1
    };
    let (delta, enter) = ctx.input(|input| {
        if !input.modifiers.is_none() {
            return (0, false);
        }
        let delta = if input.key_pressed(egui::Key::ArrowUp) {
            -row_step
        } else if input.key_pressed(egui::Key::ArrowDown) {
            row_step
        } else if grid && input.key_pressed(egui::Key::ArrowLeft) {
            -1
        } else if grid && input.key_pressed(egui::Key::ArrowRight) {
            1
        } else {
            0
        };
        (delta, input.key_pressed(egui::Key::Enter))
    });
    if delta != 0 {
        state.move_selection(delta);
    }
    if enter {
        state.open_selected();
    }
}

fn paint_file_explorer_window(
    ctx: &egui::Context,
    ui: &mut Ui,
    state: &mut FileManagerState,
    desktop: Rect,
    size: Vec2,
    maximize_animation: f32,
) {
    let rect = Rect::from_min_size(ui.min_rect().min, size);
    let dark = crate::settings_app::desktop_preferences(ctx)
        .system_appearance
        .dark;
    let (fg, muted, shell, sidebar_bg, card_bg, line, accent, border) = if dark {
        (
            Color32::from_rgb(237, 239, 244),
            Color32::from_rgba_unmultiplied(205, 209, 219, 155),
            Color32::from_rgb(30, 31, 35),
            Color32::from_rgb(35, 36, 40),
            Color32::from_rgb(24, 25, 28),
            Color32::from_rgba_unmultiplied(220, 224, 234, 25),
            Color32::from_rgb(100, 132, 232),
            Color32::from_rgb(71, 73, 80),
        )
    } else {
        (
            Color32::from_rgb(35, 37, 42),
            Color32::from_rgba_unmultiplied(57, 61, 70, 145),
            Color32::from_rgb(245, 244, 240),
            Color32::from_rgb(239, 238, 234),
            Color32::from_rgb(255, 255, 253),
            Color32::from_rgba_unmultiplied(113, 113, 105, 34),
            Color32::from_rgb(76, 105, 203),
            Color32::from_rgb(208, 206, 199),
        )
    };
    let material = crate::mbs::appearance(ctx);
    let fg = crate::mbs::material_text(material, fg, dark, false);
    let muted = crate::mbs::material_text(material, muted, dark, true);
    let shell = crate::mbs::surface_color(material, shell, crate::mbs::MaterialSurface::Shell);
    let sidebar_bg =
        crate::mbs::surface_color(material, sidebar_bg, crate::mbs::MaterialSurface::Sidebar);
    let card_bg =
        crate::mbs::surface_color(material, card_bg, crate::mbs::MaterialSurface::Content);
    let line = crate::mbs::material_border(material, line, dark);
    let border = crate::mbs::material_border(material, border, dark);
    ui.visuals_mut().override_text_color = Some(fg);
    ui.visuals_mut().selection.bg_fill = accent;
    let palette = ExplorerPalette {
        fg,
        muted,
        card_bg,
        accent,
        dark,
    };

    let window_radius = crate::mbs::window_rounding(ctx, state.maximized).nw;
    ui.painter().add(crate::mbs::material_surface_shape(
        ui.ctx(),
        rect,
        Rounding::same(window_radius),
        shell,
        crate::mbs::MaterialSurface::Shell,
    ));
    let border_alpha = (255.0 * (1.0 - maximize_animation)).round() as u8;
    if border_alpha > 0 {
        ui.painter().rect_stroke(
            rect,
            Rounding::same(window_radius),
            Stroke::new(
                1.0,
                Color32::from_rgba_unmultiplied(border.r(), border.g(), border.b(), border_alpha),
            ),
        );
    }

    let title_h = crate::mbs::TITLE_BAR_HEIGHT;
    let nav_h = 48.0;
    let command_h = 42.0;
    let sidebar_w = if size.x < 820.0 { 174.0 } else { 206.0 };
    let title = Rect::from_min_max(rect.min, pos2(rect.right(), rect.top() + title_h));
    let nav = Rect::from_min_max(
        pos2(rect.left(), title.bottom()),
        pos2(rect.right(), title.bottom() + nav_h),
    );
    let command = Rect::from_min_max(
        pos2(rect.left() + sidebar_w, nav.bottom()),
        pos2(rect.right(), nav.bottom() + command_h),
    );
    let sidebar = Rect::from_min_max(
        pos2(rect.left(), nav.bottom()),
        pos2(rect.left() + sidebar_w, rect.bottom()),
    );
    let content = Rect::from_min_max(pos2(sidebar.right(), command.bottom()), rect.right_bottom());

    ui.painter().add(crate::mbs::material_surface_shape(
        ui.ctx(),
        sidebar,
        Rounding {
            nw: 0.0,
            ne: 0.0,
            sw: window_radius,
            se: 0.0,
        },
        sidebar_bg,
        crate::mbs::MaterialSurface::Sidebar,
    ));
    ui.painter().add(crate::mbs::material_surface_shape(
        ui.ctx(),
        content,
        Rounding {
            nw: 0.0,
            ne: 0.0,
            sw: 0.0,
            se: window_radius,
        },
        card_bg,
        crate::mbs::MaterialSurface::Content,
    ));
    ui.painter().line_segment(
        [
            pos2(rect.left(), title.bottom()),
            pos2(rect.right(), title.bottom()),
        ],
        Stroke::new(1.0, line),
    );
    ui.painter().line_segment(
        [
            pos2(rect.left(), nav.bottom()),
            pos2(rect.right(), nav.bottom()),
        ],
        Stroke::new(1.0, line),
    );
    ui.painter().line_segment(
        [
            pos2(sidebar.right(), nav.bottom()),
            pos2(sidebar.right(), rect.bottom()),
        ],
        Stroke::new(1.0, line),
    );

    let app_icon = Rect::from_center_size(title.left_center() + vec2(23.0, 0.0), Vec2::splat(24.0));
    crate::app_art::Art::Explorer.paint(ui.painter(), app_icon, 1.0);
    ui.painter().text(
        title.left_center() + vec2(43.0, 0.0),
        Align2::LEFT_CENTER,
        "Explorador",
        FontId::proportional(16.0),
        fg,
    );

    let controls =
        crate::mbs::paint_window_controls(ui, state.owner, title, state.maximized, dark, fg);
    if controls.minimize.clicked() {
        state.minimized = true;
        state.mbs_preview = None;
        state.mbs_dragging = false;
    }
    if controls.maximize.clicked() {
        if state.maximized {
            state.maximized = false;
            state.mbs_zone = None;
            state.size =
                crate::mbs::constrain_window_size(state.owner, state.restore_size, desktop);
            state.position = state.restore_position;
        } else {
            if state.mbs_zone.is_none() {
                state.restore_size = state.size;
                state.restore_position = state.position;
            }
            state.mbs_zone = None;
            state.maximized = true;
        }
    }
    if controls.close.clicked() {
        state.mbs_preview = None;
        state.mbs_dragging = false;
        state.open = false;
        state.search.index = None;
    }

    let drag = ui.interact(
        controls.drag_rect,
        ui.id().with("explorer-title-drag"),
        Sense::click_and_drag(),
    );
    // Doble clic en la barra de titulo: maximizar / restaurar.
    if drag.double_clicked() {
        if state.maximized || state.mbs_zone.is_some() {
            state.maximized = false;
            state.mbs_zone = None;
            state.size =
                crate::mbs::constrain_window_size(state.owner, state.restore_size, desktop);
            state.position = state.restore_position;
        } else {
            state.restore_size = state.size;
            state.restore_position = state.position;
            state.maximized = true;
        }
    }
    if drag.drag_started() {
        state.mbs_dragging = true;
    }

    if drag.drag_started() && (state.maximized || state.mbs_zone.is_some()) {
        if let Some(pointer) = drag.interact_pointer_pos() {
            let restored_size =
                crate::mbs::constrain_window_size(state.owner, state.restore_size, desktop);
            let restored_position =
                crate::mbs::restored_position(pointer, rect, restored_size, desktop);
            state.maximized = false;
            state.maximize_progress = 0.0;
            state.mbs_zone = None;
            state.size = restored_size;
            state.position = Some(restored_position);
        }
    }

    if drag.dragged() {
        let delta = ctx.input(|input| input.pointer.delta());
        let current = state
            .position
            .unwrap_or(desktop.center() - state.size * 0.5);
        state.position = Some(crate::mbs::constrain_window_position(
            current + delta,
            state.size,
            desktop,
        ));
        state.mbs_preview = drag.interact_pointer_pos().and_then(|pointer| {
            crate::mbs::zone_at(pointer, desktop)
                .map(|zone| crate::mbs::plan_snap(ctx, state.owner, zone, pointer, desktop).zone)
        });
        ctx.request_repaint();
    }

    if drag.drag_stopped() {
        state.mbs_dragging = false;
        if let Some(zone) = state.mbs_preview.take() {
            // Reacomoda las demas ventanas del mosaico segun donde se solto esta.
            let pointer = ctx.pointer_latest_pos().unwrap_or(desktop.center());
            let plan = crate::mbs::plan_snap(ctx, state.owner, zone, pointer, desktop);
            crate::mbs::apply_snap_plan(ctx, &plan);
            let zone = plan.zone;
            state.restore_position = state.position;
            state.restore_size = state.size;
            if zone == crate::mbs::MbsZone::Top {
                state.maximized = true;
                state.mbs_zone = None;
            } else {
                let target = crate::mbs::target_rect_for_context(ctx, zone, desktop);
                state.maximized = false;
                state.maximize_progress = 0.0;
                state.mbs_zone = Some(zone);
                state.position = Some(target.min);
                state.size = target.size();
            }
            ctx.request_repaint();
        }
    }

    explorer_scroll_surface(ui, nav, 560.0, "explorer-nav-overflow", |ui, nav| {
        paint_explorer_navigation(ui, nav, state, palette);
    });
    paint_explorer_sidebar(ui, sidebar, state, fg, muted, accent);
    explorer_scroll_surface(
        ui,
        command,
        480.0,
        "explorer-toolbar-overflow",
        |ui, command| {
            paint_explorer_command_bar(ui, command, state, fg, muted, accent);
        },
    );
    explorer_scroll_surface(
        ui,
        content,
        420.0,
        "explorer-content-overflow",
        |ui, content| {
            paint_explorer_content(ui, content, state, palette);
        },
    );
    if let Some(menu) = state.toolbar_menu {
        state.last_menu = menu;
    }
    let menu_reveal = ctx.animate_bool_with_time(
        ui.id().with("explorer-menu-reveal"),
        state.toolbar_menu.is_some(),
        0.12,
    );
    if menu_reveal > 0.0 {
        paint_explorer_toolbar_menu(ui, rect, state, palette, menu_reveal);
    }
}

fn explorer_scroll_surface(
    ui: &mut Ui,
    rect: Rect,
    min_width: f32,
    id: &str,
    paint: impl FnOnce(&mut Ui, Rect),
) {
    if rect.width() >= min_width {
        paint(ui, rect);
        return;
    }
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect).id_salt(id), |ui| {
        ui.set_clip_rect(rect.intersect(ui.clip_rect()));
        egui::ScrollArea::horizontal()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let (virtual_rect, _) = ui.allocate_exact_size(
                    vec2(min_width, (rect.height() - 8.0).max(1.0)),
                    Sense::hover(),
                );
                paint(ui, virtual_rect);
            });
    });
}

fn paint_explorer_navigation(
    ui: &mut Ui,
    rect: Rect,
    state: &mut FileManagerState,
    palette: ExplorerPalette,
) {
    use egui_phosphor::regular as icons;
    let ExplorerPalette {
        fg,
        card_bg,
        accent,
        ..
    } = palette;
    let button_size = Vec2::splat(30.0);
    let mut x = rect.left() + 14.0;
    let back = Rect::from_min_size(pos2(x, rect.center().y - 15.0), button_size);
    x += 34.0;
    let forward = Rect::from_min_size(pos2(x, rect.center().y - 15.0), button_size);
    x += 34.0;
    let up = Rect::from_min_size(pos2(x, rect.center().y - 15.0), button_size);
    x += 42.0;

    if paint_explorer_nav_button(ui, back, icons::ARROW_LEFT, state.history_index > 0, fg).clicked()
    {
        state.go_back();
    }
    if paint_explorer_nav_button(
        ui,
        forward,
        icons::ARROW_RIGHT,
        state.history_index + 1 < state.history.len(),
        fg,
    )
    .clicked()
    {
        state.go_forward();
    }
    if paint_explorer_nav_button(
        ui,
        up,
        icons::ARROW_UP,
        !state.home_view && !state.computer_view,
        fg,
    )
    .clicked()
    {
        state.go_up();
    }

    let search_w = (rect.width() * 0.28).clamp(190.0, 300.0);
    let search = Rect::from_center_size(
        pos2(rect.right() - search_w * 0.5 - 14.0, rect.center().y),
        vec2(search_w, 32.0),
    );
    let address = Rect::from_min_max(
        pos2(x, rect.center().y - 16.0),
        pos2(search.left() - 10.0, rect.center().y + 16.0),
    );
    let address_id = state.widget_id("explorer-address-input");
    let address_focused = ui.memory(|memory| memory.has_focus(address_id));
    let material = crate::mbs::appearance(ui.ctx());
    let control_bg =
        crate::mbs::surface_color(material, card_bg, crate::mbs::MaterialSurface::Control);
    ui.painter().add(crate::mbs::material_surface_shape(
        ui.ctx(),
        address,
        Rounding::same(8.0),
        control_bg,
        crate::mbs::MaterialSurface::Control,
    ));
    ui.painter().rect_stroke(
        address,
        Rounding::same(8.0),
        if address_focused {
            Stroke::new(1.5, accent)
        } else {
            Stroke::new(
                1.0,
                crate::mbs::material_border(
                    material,
                    Color32::from_rgba_unmultiplied(78, 82, 92, 35),
                    palette.dark,
                ),
            )
        },
    );
    let address_icon = address.left_center() + vec2(17.0, 0.0);
    if state.home_view || state.computer_view {
        paint_explorer_glyph(
            ui.painter(),
            address_icon,
            if state.home_view { icons::HOUSE } else { icons::HARD_DRIVE },
            14.0,
            accent,
        );
    } else {
        crate::app_art::Art::folder(ui.ctx(), &state.current_path).paint(
            ui.painter(),
            Rect::from_center_size(address_icon, Vec2::splat(17.0)),
            1.0,
        );
    }
    let address_input = Rect::from_min_max(
        address.left_top() + vec2(31.0, 0.0),
        address.right_bottom() - vec2(7.0, 0.0),
    );
    let mut requested_path = None;
    ui.scope_builder(egui::UiBuilder::new().max_rect(address_input), |ui| {
        let response = ui.add(
            egui::TextEdit::singleline(&mut state.address_query)
                .id(address_id)
                .frame(false)
                .font(FontId::proportional(11.0))
                .margin(egui::Margin::same(0.0))
                .min_size(address_input.size())
                .vertical_align(egui::Align::Center)
                .desired_width(f32::INFINITY),
        );
        if response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
            let value = state.address_query.trim().trim_matches('"');
            if value.eq_ignore_ascii_case("inicio") {
                requested_path = Some((explorer_home_dir(), true, false));
            } else if value.eq_ignore_ascii_case("este equipo") {
                requested_path = Some((state.current_path.clone(), false, true));
            } else {
                let path = PathBuf::from(value);
                if path.is_dir() {
                    requested_path = Some((path, false, false));
                }
            }
        } else if response.lost_focus() {
            // Esc o clic fuera: se restaura la ruta real.
            state.address_query = if state.computer_view {
                "Este equipo".to_owned()
            } else {
                explorer_address_text(&state.current_path, state.home_view)
            };
        }
    });

    paint_explorer_search_box(ui, search, state, palette);

    if let Some((path, home_view, computer_view)) = requested_path {
        if computer_view {
            state.navigate_computer();
        } else {
            state.navigate(path, home_view);
        }
    }
}

fn paint_explorer_search_box(
    ui: &mut Ui,
    search: Rect,
    state: &mut FileManagerState,
    palette: ExplorerPalette,
) {
    use egui_phosphor::regular as icons;
    let search_id = state.widget_id("explorer-search-input");
    let focused = ui.memory(|memory| memory.has_focus(search_id));
    let has_text = !state.search_query.is_empty();
    let rounding = Rounding::same(16.0);
    let material = crate::mbs::appearance(ui.ctx());
    ui.painter().add(crate::mbs::material_surface_shape(
        ui.ctx(),
        search,
        rounding,
        crate::mbs::surface_color(
            material,
            if focused {
                palette.card_bg
            } else {
                explorer_control_fill(palette.fg)
            },
            crate::mbs::MaterialSurface::Control,
        ),
        crate::mbs::MaterialSurface::Control,
    ));
    if focused {
        ui.painter()
            .rect_stroke(search, rounding, Stroke::new(1.5, palette.accent));
    } else if material.style == crate::mbs::MbsStyle::Glass {
        ui.painter().rect_stroke(
            search,
            rounding,
            Stroke::new(
                1.0,
                crate::mbs::material_border(material, Color32::TRANSPARENT, palette.dark),
            ),
        );
    }
    paint_explorer_glyph(
        ui.painter(),
        search.left_center() + vec2(17.0, 0.0),
        icons::MAGNIFYING_GLASS,
        14.0,
        if focused {
            palette.accent
        } else {
            palette.muted
        },
    );

    let trailing =
        Rect::from_center_size(search.right_center() - vec2(16.0, 0.0), Vec2::splat(22.0));
    let mut clear = false;
    if has_text {
        let response = ui.interact(trailing, search_id.with("clear"), Sense::click());
        if response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            ui.painter()
                .circle_filled(trailing.center(), 10.0, explorer_hover_fill(palette.fg));
        }
        if state.search.searching {
            paint_explorer_spinner(ui, trailing.center(), 6.0, palette.accent);
        } else {
            paint_explorer_glyph(
                ui.painter(),
                trailing.center(),
                icons::X,
                12.0,
                palette.muted,
            );
        }
        clear = response.on_hover_text("Limpiar busqueda").clicked();
    }

    let search_input = Rect::from_min_max(
        search.left_top() + vec2(31.0, 0.0),
        search.right_bottom() - vec2(if has_text { 30.0 } else { 10.0 }, 0.0),
    );
    let hint = if state.computer_view {
        "Buscar en Este equipo".to_owned()
    } else if state.home_view {
        "Buscar en Inicio".to_owned()
    } else {
        state
            .current_path
            .file_name()
            .map(|name| format!("Buscar en {}", name.to_string_lossy()))
            .unwrap_or_else(|| "Buscar".to_owned())
    };
    ui.scope_builder(egui::UiBuilder::new().max_rect(search_input), |ui| {
        ui.set_clip_rect(search_input.intersect(ui.clip_rect()));
        let response = ui.add(
            egui::TextEdit::singleline(&mut state.search_query)
                .id(search_id)
                .frame(false)
                .hint_text(egui::RichText::new(hint).color(palette.muted))
                .font(FontId::proportional(11.0))
                .margin(egui::Margin::same(0.0))
                .min_size(search_input.size())
                .vertical_align(egui::Align::Center)
                .desired_width(f32::INFINITY),
        );
        if response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Escape)) {
            clear = true;
        }
    });
    if clear {
        state.search_query.clear();
    }
}

fn paint_explorer_spinner(ui: &Ui, center: Pos2, radius: f32, color: Color32) {
    let time = ui.input(|input| input.time) as f32;
    let start = time * 6.0;
    let points = (0..=20)
        .map(|step| {
            let angle = start + step as f32 / 20.0 * std::f32::consts::TAU * 0.7;
            center + vec2(angle.cos(), angle.sin()) * radius
        })
        .collect::<Vec<_>>();
    ui.painter()
        .add(egui::Shape::line(points, Stroke::new(1.8, color)));
    ui.ctx().request_repaint();
}

fn paint_explorer_sidebar(
    ui: &mut Ui,
    rect: Rect,
    state: &mut FileManagerState,
    fg: Color32,
    muted: Color32,
    _accent: Color32,
) {
    let list = rect.shrink2(vec2(10.0, 10.0));
    let mut navigate = None;
    let locations = &state.locations;
    let state_view: &FileManagerState = state;
    ui.scope_builder(egui::UiBuilder::new().max_rect(list), |ui| {
        let state = state_view;
        egui::ScrollArea::vertical()
            .id_salt("explorer-sidebar-scroll")
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
            .show(ui, |ui| {
                ui.set_min_width(list.width() - 8.0);
                for (index, location) in locations.iter().enumerate() {
                    if index == 1 || location.label == "Este equipo" {
                        ui.add_space(8.0);
                        ui.label(
                            egui::RichText::new(if index == 1 {
                                "Acceso rapido"
                            } else {
                                "Dispositivos"
                            })
                            .size(9.5)
                            .color(muted),
                        );
                        ui.add_space(3.0);
                    }
                    let (row_rect, response) =
                        ui.allocate_exact_size(vec2(list.width() - 8.0, 34.0), Sense::click());
                    let active = if location.computer {
                        state.computer_view
                    } else if location.home {
                        state.home_view
                    } else {
                        !state.home_view
                            && !state.computer_view
                            && state.current_path == location.path
                    };
                    if response.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if response.clicked() {
                        navigate = Some((location.path.clone(), location.home, location.computer));
                    }
                    ui.painter().add(crate::mbs::material_surface_shape(
                        ui.ctx(),
                        row_rect,
                        Rounding::same(7.0),
                        if active {
                            explorer_selection_fill(fg)
                        } else if response.hovered() {
                            explorer_hover_fill(fg)
                        } else {
                            Color32::TRANSPARENT
                        },
                        crate::mbs::MaterialSurface::Hover,
                    ));
                    paint_explorer_glyph(
                        ui.painter(),
                        row_rect.left_center() + vec2(18.0, 0.0),
                        location.icon,
                        15.0,
                        explorer_semantic_icon_palette(
                            location.color,
                            explorer_dark_from_foreground(fg),
                        )
                        .1,
                    );
                    ui.painter().text(
                        row_rect.left_center() + vec2(38.0, 0.0),
                        Align2::LEFT_CENTER,
                        &location.label,
                        FontId::proportional(11.5),
                        if active { fg } else { muted },
                    );
                }
            });
    });
    if let Some((path, home, computer)) = navigate {
        if computer {
            state.navigate_computer();
        } else {
            state.navigate(path, home);
        }
    }
}

fn paint_explorer_command_bar(
    ui: &mut Ui,
    rect: Rect,
    state: &mut FileManagerState,
    fg: Color32,
    muted: Color32,
    accent: Color32,
) {
    use egui_phosphor::regular as icons;
    let new_folder = Rect::from_min_size(rect.left_center() + vec2(14.0, -15.0), vec2(118.0, 30.0));
    let new_response = ui.interact(
        new_folder,
        ui.id().with("explorer-new-folder"),
        Sense::click(),
    );
    let enabled = !state.home_view && !state.computer_view;
    if new_response.hovered() && enabled {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if new_response.clicked() && enabled {
        state.create_folder();
    }
    ui.painter().add(crate::mbs::material_surface_shape(
        ui.ctx(),
        new_folder,
        Rounding::same(7.0),
        if enabled {
            explorer_selection_fill(fg)
        } else {
            explorer_control_fill(fg)
        },
        crate::mbs::MaterialSurface::Hover,
    ));
    paint_explorer_glyph(
        ui.painter(),
        new_folder.left_center() + vec2(17.0, 0.0),
        icons::FOLDER_PLUS,
        15.0,
        if enabled { accent } else { muted },
    );
    ui.painter().text(
        new_folder.left_center() + vec2(34.0, 0.0),
        Align2::LEFT_CENTER,
        "Nueva carpeta",
        FontId::proportional(11.0),
        if enabled { fg } else { muted },
    );

    let refresh = Rect::from_center_size(
        new_folder.right_center() + vec2(26.0, 0.0),
        Vec2::splat(30.0),
    );
    if paint_explorer_nav_button(ui, refresh, icons::ARROW_CLOCKWISE, true, fg).clicked() {
        state.reload();
    }

    let selected = state.selected.is_some();
    let can_paste = !state.home_view
        && !state.computer_view
        && !state.operation_in_progress
        && state.clipboard.as_ref().is_some();
    let can_change_selected = selected && !state.operation_in_progress;
    let mut x = refresh.right() + 8.0;

    let cut = next_explorer_toolbar_rect(&mut x, rect);
    if paint_explorer_toolbar_button(
        ui,
        cut,
        "cut",
        icons::SCISSORS,
        can_change_selected,
        fg,
        false,
    )
    .on_hover_text("Cortar")
    .clicked()
    {
        state.stage_selected(FileClipboardMode::Cut);
    }

    let copy = next_explorer_toolbar_rect(&mut x, rect);
    if paint_explorer_toolbar_button(
        ui,
        copy,
        "copy",
        icons::COPY,
        can_change_selected,
        fg,
        false,
    )
    .on_hover_text("Copiar")
    .clicked()
    {
        state.stage_selected(FileClipboardMode::Copy);
    }

    let paste = next_explorer_toolbar_rect(&mut x, rect);
    if paint_explorer_toolbar_button(ui, paste, "paste", icons::CLIPBOARD, can_paste, fg, false)
        .on_hover_text("Pegar")
        .clicked()
    {
        state.paste_clipboard();
    }

    let delete = next_explorer_toolbar_rect(&mut x, rect);
    if paint_explorer_toolbar_button(
        ui,
        delete,
        "delete",
        icons::TRASH,
        can_change_selected,
        fg,
        false,
    )
    .on_hover_text("Eliminar")
    .clicked()
    {
        state.delete_selected();
    }

    let separator_x = x + 2.0;
    ui.painter().line_segment(
        [
            pos2(separator_x, rect.center().y - 10.0),
            pos2(separator_x, rect.center().y + 10.0),
        ],
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(77, 81, 90, 45)),
    );
    x += 11.0;

    let sort = next_explorer_toolbar_rect(&mut x, rect);
    if state.toolbar_menu == Some(FileManagerMenu::Sort) {
        state.toolbar_menu_anchor = sort.center_bottom();
    }
    if paint_explorer_toolbar_button(
        ui,
        sort,
        "sort",
        if state.sort_ascending {
            icons::SORT_ASCENDING
        } else {
            icons::SORT_DESCENDING
        },
        true,
        fg,
        state.toolbar_menu == Some(FileManagerMenu::Sort),
    )
    .on_hover_text("Ordenar")
    .clicked()
    {
        toggle_file_manager_menu(state, FileManagerMenu::Sort, sort.center_bottom());
    }

    let view = next_explorer_toolbar_rect(&mut x, rect);
    if state.toolbar_menu == Some(FileManagerMenu::View) {
        state.toolbar_menu_anchor = view.center_bottom();
    }
    if paint_explorer_toolbar_button(
        ui,
        view,
        "view",
        if state.grid_view {
            icons::LIST
        } else {
            icons::GRID_FOUR
        },
        true,
        fg,
        state.toolbar_menu == Some(FileManagerMenu::View),
    )
    .on_hover_text("Ver")
    .clicked()
    {
        toggle_file_manager_menu(state, FileManagerMenu::View, view.center_bottom());
    }

    let settings = next_explorer_toolbar_rect(&mut x, rect);
    if state.toolbar_menu == Some(FileManagerMenu::Settings) {
        state.toolbar_menu_anchor = settings.center_bottom();
    }
    if paint_explorer_toolbar_button(
        ui,
        settings,
        "settings",
        icons::GEAR,
        true,
        fg,
        state.toolbar_menu == Some(FileManagerMenu::Settings),
    )
    .on_hover_text("Ajustes")
    .clicked()
    {
        toggle_file_manager_menu(state, FileManagerMenu::Settings, settings.center_bottom());
    }
    state.menu_buttons = [
        (FileManagerMenu::Sort, sort),
        (FileManagerMenu::View, view),
        (FileManagerMenu::Settings, settings),
    ];
}

fn next_explorer_toolbar_rect(x: &mut f32, bar: Rect) -> Rect {
    let rect = Rect::from_min_size(pos2(*x, bar.center().y - 15.0), Vec2::splat(30.0));
    *x += 34.0;
    rect
}

fn toggle_file_manager_menu(state: &mut FileManagerState, menu: FileManagerMenu, anchor: Pos2) {
    if state.toolbar_menu == Some(menu) {
        state.toolbar_menu = None;
    } else {
        state.toolbar_menu = Some(menu);
        state.toolbar_menu_anchor = anchor;
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_explorer_toolbar_button(
    ui: &mut Ui,
    rect: Rect,
    id: &str,
    icon: &str,
    enabled: bool,
    color: Color32,
    active: bool,
) -> egui::Response {
    let response = ui.interact(
        rect,
        ui.id().with(("file-manager-toolbar", id)),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    if response.hovered() && enabled {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let fill = if active {
        explorer_selection_fill(color)
    } else if response.hovered() && enabled {
        explorer_hover_fill(color)
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().add(crate::mbs::material_surface_shape(
        ui.ctx(),
        rect,
        Rounding::same(7.0),
        fill,
        crate::mbs::MaterialSurface::Hover,
    ));
    let icon_color = if enabled {
        color
    } else {
        Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 62)
    };
    paint_explorer_glyph(ui.painter(), rect.center(), icon, 16.0, icon_color);
    response
}

fn explorer_menu_size(menu: FileManagerMenu) -> Vec2 {
    match menu {
        FileManagerMenu::Sort => vec2(224.0, 40.0 + 4.0 * 32.0 + 13.0 + 2.0 * 32.0 + 8.0),
        FileManagerMenu::View => vec2(204.0, 40.0 + 2.0 * 32.0 + 8.0),
        FileManagerMenu::Settings => vec2(272.0, 40.0 + 2.0 * 38.0 + 8.0),
    }
}

/// Menus desplegables (Ordenar, Ver, Ajustes) con aparicion suave. Mientras estan abiertos un
/// fondo invisible cubre la ventana: un clic fuera del menu lo cierra sin activar lo de debajo.
fn paint_explorer_toolbar_menu(
    ui: &mut Ui,
    window: Rect,
    state: &mut FileManagerState,
    palette: ExplorerPalette,
    reveal: f32,
) {
    let interactive = state.toolbar_menu.is_some();
    let menu = state.toolbar_menu.unwrap_or(state.last_menu);
    let eased = 1.0 - (1.0 - reveal).powi(3);
    let popup =
        explorer_anchored_menu_rect(window, state.toolbar_menu_anchor, explorer_menu_size(menu))
            .translate(vec2(0.0, -8.0 * (1.0 - eased)));

    if interactive {
        let backdrop = ui.interact(
            window,
            ui.id().with("explorer-menu-backdrop"),
            Sense::click(),
        );
        let _surface = ui.interact(popup, ui.id().with("explorer-menu-surface"), Sense::click());
        if backdrop.clicked() {
            let target = backdrop.interact_pointer_pos().and_then(|pointer| {
                state
                    .menu_buttons
                    .iter()
                    .find(|(_, button)| button.contains(pointer))
                    .copied()
            });
            match target {
                // Clic en otro boton de menu: se cambia directamente a ese menu.
                Some((other, button)) if other != menu => {
                    state.toolbar_menu = Some(other);
                    state.toolbar_menu_anchor = button.center_bottom();
                }
                _ => state.toolbar_menu = None,
            }
        }
    }

    let mut action = None;
    ui.scope(|ui| {
        ui.multiply_opacity(eased);
        paint_explorer_menu_surface(ui, popup, palette);
        action = match menu {
            FileManagerMenu::Sort => paint_explorer_sort_menu(ui, popup, state, palette),
            FileManagerMenu::View => paint_explorer_view_menu(ui, popup, state, palette),
            FileManagerMenu::Settings => paint_explorer_settings_menu(ui, popup, state, palette),
        };
    });
    if !interactive {
        return;
    }
    match action {
        Some(ExplorerMenuAction::Sort(column)) => {
            if state.sort_column != column {
                state.sort_column = column;
                state.sort_ascending = true;
                state.sort_entries();
            }
            state.toolbar_menu = None;
        }
        Some(ExplorerMenuAction::Direction(ascending)) => {
            if state.sort_ascending != ascending {
                state.sort_ascending = ascending;
                state.sort_entries();
            }
            state.toolbar_menu = None;
        }
        Some(ExplorerMenuAction::Grid(grid)) => {
            state.grid_view = grid;
            state.toolbar_menu = None;
        }
        Some(ExplorerMenuAction::ToggleHidden) => {
            state.show_hidden = !state.show_hidden;
            state.reload();
        }
        Some(ExplorerMenuAction::ToggleFoldersFirst) => {
            state.folders_first = !state.folders_first;
            state.sort_entries();
        }
        None => {}
    }
}

fn explorer_anchored_menu_rect(window: Rect, anchor: Pos2, size: Vec2) -> Rect {
    let left = (anchor.x - size.x * 0.5).clamp(
        window.left() + 8.0,
        (window.right() - size.x - 8.0).max(window.left() + 8.0),
    );
    Rect::from_min_size(pos2(left, anchor.y + 6.0), size)
}

fn paint_explorer_menu_surface(ui: &mut Ui, popup: Rect, palette: ExplorerPalette) {
    let rounding = Rounding::same(12.0);
    let shadow = egui::epaint::Shadow {
        offset: vec2(0.0, 10.0),
        blur: 28.0,
        spread: 0.0,
        color: Color32::from_black_alpha(if palette.dark { 120 } else { 40 }),
    };
    ui.painter().add(shadow.as_shape(popup, rounding));
    ui.painter().add(crate::mbs::material_surface_shape(
        ui.ctx(),
        popup,
        rounding,
        palette.card_bg,
        crate::mbs::MaterialSurface::Control,
    ));
    ui.painter().rect_stroke(
        popup,
        rounding,
        Stroke::new(
            1.0,
            if palette.dark {
                Color32::from_rgba_unmultiplied(255, 255, 255, 22)
            } else {
                Color32::from_rgba_unmultiplied(40, 44, 54, 30)
            },
        ),
    );
}

fn paint_explorer_menu_header(ui: &Ui, popup: Rect, title: &str, palette: ExplorerPalette) {
    ui.painter().text(
        popup.left_top() + vec2(16.0, 14.0),
        Align2::LEFT_TOP,
        title,
        FontId::proportional(10.0),
        palette.muted,
    );
}

fn explorer_menu_row(popup: Rect, y: f32, height: f32) -> Rect {
    Rect::from_min_size(
        pos2(popup.left() + 6.0, popup.top() + y),
        vec2(popup.width() - 12.0, height),
    )
}

fn paint_explorer_menu_separator(ui: &Ui, popup: Rect, y: f32, palette: ExplorerPalette) {
    ui.painter().line_segment(
        [
            pos2(popup.left() + 14.0, popup.top() + y),
            pos2(popup.right() - 14.0, popup.top() + y),
        ],
        Stroke::new(
            1.0,
            Color32::from_rgba_unmultiplied(
                palette.fg.r(),
                palette.fg.g(),
                palette.fg.b(),
                if palette.dark { 26 } else { 22 },
            ),
        ),
    );
}

fn paint_explorer_sort_menu(
    ui: &mut Ui,
    popup: Rect,
    state: &FileManagerState,
    palette: ExplorerPalette,
) -> Option<ExplorerMenuAction> {
    use egui_phosphor::regular as icons;
    paint_explorer_menu_header(ui, popup, "Ordenar por", palette);
    let columns = [
        (FileSortColumn::Name, icons::TEXT_AA, "Nombre"),
        (
            FileSortColumn::Modified,
            icons::CLOCK,
            "Fecha de modificacion",
        ),
        (FileSortColumn::Kind, icons::TAG, "Tipo"),
        (FileSortColumn::Size, icons::HARD_DRIVES, "Tamano"),
    ];
    let mut action = None;
    let mut y = 36.0;
    for (column, icon, label) in columns {
        let row = explorer_menu_row(popup, y, 30.0);
        if paint_explorer_menu_item(
            ui,
            row,
            ("sort", label),
            icon,
            label,
            state.sort_column == column,
            palette,
        )
        .clicked()
        {
            action = Some(ExplorerMenuAction::Sort(column));
        }
        y += 32.0;
    }
    y += 4.0;
    paint_explorer_menu_separator(ui, popup, y, palette);
    y += 9.0;
    for (ascending, icon, label) in [
        (true, icons::SORT_ASCENDING, "Ascendente"),
        (false, icons::SORT_DESCENDING, "Descendente"),
    ] {
        let row = explorer_menu_row(popup, y, 30.0);
        if paint_explorer_menu_item(
            ui,
            row,
            ("direction", label),
            icon,
            label,
            state.sort_ascending == ascending,
            palette,
        )
        .clicked()
        {
            action = Some(ExplorerMenuAction::Direction(ascending));
        }
        y += 32.0;
    }
    action
}

fn paint_explorer_view_menu(
    ui: &mut Ui,
    popup: Rect,
    state: &FileManagerState,
    palette: ExplorerPalette,
) -> Option<ExplorerMenuAction> {
    use egui_phosphor::regular as icons;
    paint_explorer_menu_header(ui, popup, "Vista", palette);
    let mut action = None;
    for (index, (grid, icon, label)) in [
        (false, icons::LIST, "Lista"),
        (true, icons::GRID_FOUR, "Cuadricula"),
    ]
    .into_iter()
    .enumerate()
    {
        let row = explorer_menu_row(popup, 36.0 + index as f32 * 32.0, 30.0);
        if paint_explorer_menu_item(
            ui,
            row,
            ("view", label),
            icon,
            label,
            state.grid_view == grid,
            palette,
        )
        .clicked()
        {
            action = Some(ExplorerMenuAction::Grid(grid));
        }
    }
    action
}

fn paint_explorer_settings_menu(
    ui: &mut Ui,
    popup: Rect,
    state: &FileManagerState,
    palette: ExplorerPalette,
) -> Option<ExplorerMenuAction> {
    use egui_phosphor::regular as icons;
    paint_explorer_menu_header(ui, popup, "Ajustes del explorador", palette);
    let settings = [
        (
            ExplorerMenuAction::ToggleHidden,
            icons::EYE,
            "Mostrar archivos ocultos",
            state.show_hidden,
        ),
        (
            ExplorerMenuAction::ToggleFoldersFirst,
            icons::FOLDERS,
            "Carpetas primero",
            state.folders_first,
        ),
    ];
    let mut action = None;
    for (index, (setting, icon, label, enabled)) in settings.into_iter().enumerate() {
        let row = explorer_menu_row(popup, 36.0 + index as f32 * 38.0, 36.0);
        if paint_explorer_setting_row(ui, row, label, icon, enabled, palette).clicked() {
            action = Some(setting);
        }
    }
    action
}

fn paint_explorer_menu_item(
    ui: &mut Ui,
    rect: Rect,
    id: impl std::hash::Hash,
    icon: &str,
    label: &str,
    active: bool,
    palette: ExplorerPalette,
) -> egui::Response {
    let response = ui.interact(
        rect,
        ui.id().with(("file-manager-menu", id)),
        Sense::click(),
    );
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let fill = if response.is_pointer_button_down_on() {
        explorer_selection_fill(palette.fg)
    } else if response.hovered() {
        explorer_hover_fill(palette.fg)
    } else if active {
        Color32::from_rgba_unmultiplied(
            palette.accent.r(),
            palette.accent.g(),
            palette.accent.b(),
            22,
        )
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().add(crate::mbs::material_surface_shape(
        ui.ctx(),
        rect,
        Rounding::same(8.0),
        if fill.a() > 0 && crate::mbs::appearance(ui.ctx()).style == crate::mbs::MbsStyle::Glass {
            palette.card_bg
        } else {
            fill
        },
        crate::mbs::MaterialSurface::Hover,
    ));
    paint_explorer_glyph(
        ui.painter(),
        rect.left_center() + vec2(16.0, 0.0),
        icon,
        14.0,
        if active {
            palette.accent
        } else {
            palette.muted
        },
    );
    ui.painter().text(
        rect.left_center() + vec2(34.0, 0.0),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(11.0),
        palette.fg,
    );
    if active {
        paint_explorer_glyph(
            ui.painter(),
            rect.right_center() - vec2(14.0, 0.0),
            egui_phosphor::regular::CHECK,
            12.0,
            palette.accent,
        );
    }
    response
}

fn paint_explorer_setting_row(
    ui: &mut Ui,
    rect: Rect,
    label: &str,
    icon: &str,
    enabled: bool,
    palette: ExplorerPalette,
) -> egui::Response {
    let id = ui.id().with(("file-manager-setting", label));
    let response = ui.interact(rect, id, Sense::click());
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        ui.painter().add(crate::mbs::material_surface_shape(
            ui.ctx(),
            rect,
            Rounding::same(8.0),
            explorer_hover_fill(palette.fg),
            crate::mbs::MaterialSurface::Hover,
        ));
    }
    paint_explorer_glyph(
        ui.painter(),
        rect.left_center() + vec2(16.0, 0.0),
        icon,
        14.0,
        palette.muted,
    );
    ui.painter().text(
        rect.left_center() + vec2(34.0, 0.0),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(11.0),
        palette.fg,
    );
    let t = ui
        .ctx()
        .animate_bool_with_time(id.with("toggle"), enabled, 0.14);
    let toggle = Rect::from_center_size(rect.right_center() - vec2(24.0, 0.0), vec2(34.0, 20.0));
    ui.painter().rect_filled(
        toggle,
        Rounding::same(10.0),
        mix_explorer_color(explorer_inactive_fill(palette.fg), palette.accent, t),
    );
    let knob = pos2(
        egui::lerp((toggle.left() + 10.0)..=(toggle.right() - 10.0), t),
        toggle.center().y,
    );
    ui.painter()
        .circle_filled(knob + vec2(0.0, 0.6), 7.5, Color32::from_black_alpha(40));
    ui.painter().circle_filled(knob, 7.0, Color32::WHITE);
    response
}

fn mix_explorer_color(from: Color32, to: Color32, t: f32) -> Color32 {
    let channel = |a: u8, b: u8| egui::lerp(a as f32..=b as f32, t).round() as u8;
    Color32::from_rgba_premultiplied(
        channel(from.r(), to.r()),
        channel(from.g(), to.g()),
        channel(from.b(), to.b()),
        channel(from.a(), to.a()),
    )
}

fn paint_explorer_content(
    ui: &mut Ui,
    rect: Rect,
    state: &mut FileManagerState,
    palette: ExplorerPalette,
) {
    let ExplorerPalette { fg, muted, .. } = palette;
    let inner = rect.shrink2(vec2(18.0, 14.0));
    let searching_view = !state.search_query.trim().is_empty();
    let title = if searching_view {
        format!("Resultados de \"{}\"", state.search_query.trim())
    } else if state.computer_view {
        "Este equipo".to_owned()
    } else if state.home_view {
        "Inicio".to_owned()
    } else {
        state
            .current_path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| state.current_path.to_string_lossy().to_string())
    };
    let entry_count = state.visible_entries().len();
    let status = if searching_view {
        let count = match entry_count {
            1 => "1 resultado".to_owned(),
            count => format!("{count} resultados"),
        };
        if state.search.searching {
            format!("Buscando...  {count}")
        } else if state.search.capped() {
            format!("{count} (limite alcanzado, escribe algo mas especifico)")
        } else if state
            .search
            .index
            .as_ref()
            .is_some_and(SearchIndex::truncated)
        {
            format!("{count} (busqueda parcial: demasiados archivos)")
        } else {
            count
        }
    } else if state.loading && entry_count == 0 {
        "Cargando...".to_owned()
    } else if entry_count == 1 {
        "1 elemento".to_owned()
    } else {
        format!("{entry_count} elementos")
    };

    ui.scope(|ui| {
        ui.set_clip_rect(inner.intersect(ui.clip_rect()));
        ui.painter().text(
            inner.left_top(),
            Align2::LEFT_TOP,
            title,
            FontId::proportional(20.0),
            fg,
        );
    });
    let status_pos = inner.left_top() + vec2(0.0, 27.0);
    let status_offset = if state.search.searching || (state.loading && entry_count == 0) {
        paint_explorer_spinner(ui, status_pos + vec2(5.0, 6.5), 4.5, palette.accent);
        16.0
    } else {
        0.0
    };
    ui.painter().text(
        status_pos + vec2(status_offset, 0.0),
        Align2::LEFT_TOP,
        status,
        FontId::proportional(10.0),
        muted,
    );

    let body = Rect::from_min_max(inner.left_top() + vec2(0.0, 50.0), inner.right_bottom());
    let mut actions = ExplorerContentActions::default();

    // Clic en una zona vacia: quita la seleccion.
    if ui
        .interact(
            body,
            ui.id().with("explorer-content-background"),
            Sense::click(),
        )
        .clicked()
    {
        actions.select = Some(None);
    }

    state.grid_columns = explorer_grid_columns(body.width() - 8.0);
    let reset_scroll = std::mem::take(&mut state.reset_scroll);
    let state_view: &FileManagerState = state;
    ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
        let mut scroll = egui::ScrollArea::vertical()
            .id_salt("explorer-content-scroll")
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
            .auto_shrink([false, false]);
        if reset_scroll {
            scroll = scroll.vertical_scroll_offset(0.0);
        }
        scroll.show(ui, |ui| {
            let width = body.width() - 8.0;
            ui.set_min_width(width);
            let entries = state_view.visible_entries();
            if state_view.home_view && !searching_view {
                ui.label(egui::RichText::new("Acceso rapido").size(13.5).color(fg));
                ui.add_space(9.0);
                paint_explorer_quick_access(ui, width, state_view, palette, &mut actions);
                ui.add_space(20.0);
                ui.label(
                    egui::RichText::new("Archivos recientes")
                        .size(13.5)
                        .color(fg),
                );
                ui.add_space(8.0);
                paint_explorer_list(ui, width, entries, state_view, palette, &mut actions);
            } else if state_view.grid_view {
                paint_explorer_grid(ui, width, entries, state_view, palette, &mut actions);
            } else {
                paint_explorer_list(ui, width, entries, state_view, palette, &mut actions);
            }
            if entries.is_empty() && !state_view.loading && !state_view.search.searching {
                ui.add_space(50.0);
                ui.vertical_centered(|ui| {
                    paint_explorer_empty_state(ui, searching_view, palette);
                });
            }
            ui.add_space(10.0);
        });
    });

    if let Some(column) = actions.sort {
        state.set_sort(column);
    }
    if let Some(selection) = actions.select {
        state.selected = selection;
    }
    if actions.scrolled_to_selection {
        state.scroll_to_selected = false;
    }
    if let Some(path) = actions.navigate {
        state.navigate(path, false);
    }
    if let Some(path) = actions.open_file {
        crate::desktop::open_system_path(&path);
    }
    if let Some(path) = actions.wallpaper {
        match crate::wallpapers::add_from_desktop(ui.ctx(), &path) {
            Ok(_) => ui.ctx().data_mut(|data| {
                data.remove::<String>(egui::Id::new("wallpaper-playback-error"));
            }),
            Err(error) => ui.ctx().data_mut(|data| {
                data.insert_temp(egui::Id::new("wallpaper-playback-error"), error);
            }),
        }
    }
}

fn explorer_wallpaper_context_menu(
    response: &egui::Response,
    entry: &FileManagerEntry,
    actions: &mut ExplorerContentActions,
) {
    // Ordinary development pages never get this action. Web wallpapers must be
    // deliberately registered from the Agregar tile in the wallpaper gallery.
    if entry.is_dir || !crate::wallpapers::can_offer_in_explorer(&entry.path) {
        return;
    }
    if response.secondary_clicked() {
        actions.select = Some(Some(entry.path.clone()));
    }
    response.context_menu(|ui| {
        if ui.button("Establecer como fondo").clicked() {
            actions.wallpaper = Some(entry.path.clone());
            ui.close_menu();
        }
    });
}

fn paint_explorer_empty_state(ui: &mut Ui, searching: bool, palette: ExplorerPalette) {
    use egui_phosphor::regular as icons;
    let (rect, _) = ui.allocate_exact_size(vec2(56.0, 56.0), Sense::hover());
    if searching {
        ui.painter()
            .circle_filled(rect.center(), 28.0, explorer_control_fill(palette.fg));
        paint_explorer_glyph(ui.painter(), rect.center(), icons::MAGNIFYING_GLASS, 24.0, palette.muted);
    } else {
        crate::app_art::Art::EmptyFolder.paint(ui.painter(), rect, 1.0);
    }
    ui.add_space(10.0);
    ui.label(
        egui::RichText::new(if searching {
            "No se encontraron resultados"
        } else {
            "Esta carpeta esta vacia"
        })
        .size(12.5)
        .color(palette.fg),
    );
    if searching {
        ui.label(
            egui::RichText::new("Prueba con otras palabras o revisa la ortografia")
                .size(10.0)
                .color(palette.muted),
        );
    }
}

fn paint_explorer_quick_access(
    ui: &mut Ui,
    width: f32,
    state: &FileManagerState,
    palette: ExplorerPalette,
    actions: &mut ExplorerContentActions,
) {
    let ExplorerPalette { fg, muted, .. } = palette;
    let quick = state
        .locations
        .iter()
        .filter(|location| !location.home && !location.computer)
        .take(7)
        .collect::<Vec<_>>();
    let columns = if width >= 760.0 {
        4
    } else if width >= 470.0 {
        3
    } else {
        2
    };
    let gap = 10.0;
    let card_w = (width - gap * (columns - 1) as f32) / columns as f32;
    let card_h = 68.0;
    for row_index in 0..quick.len().div_ceil(columns) {
        let (row, _) = ui.allocate_exact_size(vec2(width, card_h), Sense::hover());
        for column in 0..columns {
            let index = row_index * columns + column;
            let Some(location) = quick.get(index) else {
                break;
            };
            let card = Rect::from_min_size(
                pos2(row.left() + column as f32 * (card_w + gap), row.top()),
                vec2(card_w, card_h),
            );
            let response = ui.interact(card, ui.id().with(("quick-folder", index)), Sense::click());
            if response.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if response.clicked() {
                actions.navigate = Some(location.path.clone());
            }
            // Quick-access content must not re-sample the desktop through its
            // cards. Glass remains on the window chrome and surrounding pane.
            let card_fill = explorer_quick_card_fill(
                palette,
                crate::mbs::appearance(ui.ctx()),
                response.hovered(),
            );
            ui.painter()
                .rect_filled(card, Rounding::same(10.0), card_fill);
            ui.painter().rect_stroke(
                card,
                Rounding::same(10.0),
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(87, 91, 100, 28)),
            );
            let icon_rect =
                Rect::from_center_size(card.left_center() + vec2(31.0, 0.0), vec2(40.0, 40.0));
            let (icon_background, icon_ink) =
                explorer_semantic_icon_palette(location.color, palette.dark);
            ui.painter()
                .rect_filled(icon_rect, Rounding::same(10.0), icon_background);
            paint_explorer_glyph(
                ui.painter(),
                icon_rect.center(),
                location.icon,
                21.0,
                icon_ink,
            );
            let text_clip = Rect::from_min_max(
                pos2(card.left() + 58.0, card.top()),
                pos2(card.right() - 8.0, card.bottom()),
            );
            let painter = ui
                .painter()
                .with_clip_rect(text_clip.intersect(ui.clip_rect()));
            painter.text(
                card.left_center() + vec2(61.0, -7.0),
                Align2::LEFT_CENTER,
                &location.label,
                FontId::proportional(11.5),
                fg,
            );
            painter.text(
                card.left_center() + vec2(61.0, 11.0),
                Align2::LEFT_CENTER,
                "Carpeta",
                FontId::proportional(9.0),
                muted,
            );
        }
        if row_index + 1 < quick.len().div_ceil(columns) {
            ui.add_space(gap);
        }
    }
}

fn explorer_quick_card_fill(
    palette: ExplorerPalette,
    material: crate::mbs::MbsAppearance,
    hovered: bool,
) -> Color32 {
    let original = if hovered {
        explorer_hover_fill(palette.fg)
    } else {
        palette.card_bg
    };
    crate::mbs::surface_color(
        material,
        original,
        if hovered {
            crate::mbs::MaterialSurface::Hover
        } else {
            crate::mbs::MaterialSurface::Control
        },
    )
    .to_opaque()
}

fn explorer_mix_color(base: Color32, tint: Color32, amount: f32) -> Color32 {
    let blend =
        |a: u8, b: u8| (f32::from(a) * (1.0 - amount) + f32::from(b) * amount).round() as u8;
    Color32::from_rgb(
        blend(base.r(), tint.r()),
        blend(base.g(), tint.g()),
        blend(base.b(), tint.b()),
    )
}

fn explorer_icon_contrast(a: Color32, b: Color32) -> f32 {
    let luminance = |color: Color32| {
        [color.r(), color.g(), color.b()]
            .into_iter()
            .zip([0.2126, 0.7152, 0.0722])
            .map(|(channel, weight)| {
                let value = f32::from(channel) / 255.0;
                weight
                    * if value <= 0.04045 {
                        value / 12.92
                    } else {
                        ((value + 0.055) / 1.055).powf(2.4)
                    }
            })
            .sum::<f32>()
    };
    let a = luminance(a);
    let b = luminance(b);
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

fn explorer_semantic_icon_palette(semantic: Color32, dark: bool) -> (Color32, Color32) {
    let base = if dark {
        Color32::from_rgb(27, 36, 49)
    } else {
        Color32::from_rgb(255, 255, 253)
    };
    let background = explorer_mix_color(base, semantic, if dark { 0.18 } else { 0.12 });
    let target = if dark { Color32::WHITE } else { Color32::BLACK };
    let mut ink = explorer_mix_color(semantic.to_opaque(), target, if dark { 0.58 } else { 0.18 });
    while explorer_icon_contrast(ink, background) < 4.5 && ink != target {
        ink = explorer_mix_color(ink, target, 0.1);
    }
    (background, ink)
}

/// Rango de filas que cortan el area visible: solo esas se dibujan e interactuan.
fn explorer_visible_rows(ui: &Ui, block: Rect, row_h: f32, rows: usize) -> std::ops::Range<usize> {
    let clip = ui.clip_rect();
    let first = ((clip.top() - block.top()) / row_h).floor().max(0.0) as usize;
    let last = (((clip.bottom() - block.top()) / row_h).ceil().max(0.0) as usize).min(rows);
    first.min(last)..last
}

fn paint_explorer_list(
    ui: &mut Ui,
    width: f32,
    entries: &[FileManagerEntry],
    state: &FileManagerState,
    palette: ExplorerPalette,
    actions: &mut ExplorerContentActions,
) {
    let ExplorerPalette {
        fg, muted, accent, ..
    } = palette;
    let (header, _) = ui.allocate_exact_size(vec2(width, 32.0), Sense::hover());
    ui.painter().add(crate::mbs::material_surface_shape(
        ui.ctx(),
        header,
        Rounding::same(6.0),
        explorer_control_fill(fg),
        crate::mbs::MaterialSurface::Control,
    ));
    let name_x = header.left() + 44.0;
    let modified_x = header.left() + width * 0.58;
    let type_x = header.left() + width * 0.78;
    let size_x = (header.right() - 106.0).max(type_x + 54.0);
    let columns = [
        (
            FileSortColumn::Name,
            "name",
            "Nombre",
            Rect::from_min_max(header.min, pos2(modified_x - 6.0, header.bottom())),
            name_x,
            false,
        ),
        (
            FileSortColumn::Modified,
            "modified",
            "Modificado",
            Rect::from_min_max(
                pos2(modified_x - 6.0, header.top()),
                pos2(type_x - 6.0, header.bottom()),
            ),
            modified_x,
            false,
        ),
        (
            FileSortColumn::Kind,
            "kind",
            "Tipo",
            Rect::from_min_max(
                pos2(type_x - 6.0, header.top()),
                pos2(size_x, header.bottom()),
            ),
            type_x,
            false,
        ),
        (
            FileSortColumn::Size,
            "size",
            "Tamano",
            Rect::from_min_max(pos2(size_x, header.top()), header.max),
            header.right() - 12.0,
            true,
        ),
    ];
    for (column, id, label, rect, text_x, align_right) in columns {
        if paint_explorer_column_header(
            ui,
            rect,
            id,
            label,
            text_x,
            align_right,
            state.sort_column == column,
            state.sort_ascending,
            fg,
            muted,
        )
        .clicked()
        {
            actions.sort = Some(column);
        }
    }

    let row_h = EXPLORER_ROW_HEIGHT;
    let (block, _) =
        ui.allocate_exact_size(vec2(width, row_h * entries.len() as f32), Sense::hover());
    let row_rect = |index: usize| {
        Rect::from_min_size(
            block.min + vec2(0.0, index as f32 * row_h),
            vec2(width, row_h),
        )
    };
    if state.scroll_to_selected {
        if let Some(index) = state
            .selected
            .as_ref()
            .and_then(|selected| entries.iter().position(|entry| &entry.path == selected))
        {
            ui.scroll_to_rect(row_rect(index), None);
        }
        actions.scrolled_to_selection = true;
    }

    let name_clip_right = modified_x - 12.0;
    for index in explorer_visible_rows(ui, block, row_h, entries.len()) {
        let entry = &entries[index];
        let row = row_rect(index);
        let response = ui.interact(row, ui.id().with(("explorer-row", index)), Sense::click());
        explorer_wallpaper_context_menu(&response, entry, actions);
        let selected = state.selected.as_ref() == Some(&entry.path);
        if response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if response.clicked() {
            actions.select = Some(Some(entry.path.clone()));
        }
        if response.double_clicked() {
            if entry.is_dir {
                actions.navigate = Some(entry.path.clone());
            } else {
                actions.open_file = Some(entry.path.clone());
            }
        }
        ui.painter().add(crate::mbs::material_surface_shape(
            ui.ctx(),
            row,
            Rounding::same(6.0),
            if selected {
                explorer_selection_fill(fg)
            } else if response.hovered() {
                explorer_hover_fill(fg)
            } else {
                Color32::TRANSPARENT
            },
            crate::mbs::MaterialSurface::Hover,
        ));
        let icon_center = row.left_center() + vec2(21.0, 0.0);
        paint_entry_icon(ui.painter(), icon_center, entry, 18.0, palette.dark);
        paint_system_drive_badge(ui.painter(), icon_center + vec2(7.0, 7.0), entry);

        let name_painter = ui.painter().with_clip_rect(
            Rect::from_min_max(row.min, pos2(name_clip_right, row.bottom()))
                .intersect(ui.clip_rect()),
        );
        if let Some(location) = &entry.location {
            name_painter.text(
                pos2(name_x, row.center().y - 7.0),
                Align2::LEFT_CENTER,
                &entry.name,
                FontId::proportional(11.0),
                fg,
            );
            name_painter.text(
                pos2(name_x, row.center().y + 8.0),
                Align2::LEFT_CENTER,
                location,
                FontId::proportional(9.0),
                muted,
            );
        } else {
            name_painter.text(
                pos2(name_x, row.center().y),
                Align2::LEFT_CENTER,
                &entry.name,
                FontId::proportional(11.0),
                fg,
            );
        }
        ui.painter().text(
            pos2(modified_x, row.center().y),
            Align2::LEFT_CENTER,
            &entry.detail,
            FontId::proportional(9.5),
            muted,
        );
        ui.painter().text(
            pos2(type_x, row.center().y),
            Align2::LEFT_CENTER,
            &entry.kind,
            FontId::proportional(9.5),
            muted,
        );
        ui.painter().text(
            row.right_center() - vec2(12.0, 0.0),
            Align2::RIGHT_CENTER,
            &entry.size_text,
            FontId::proportional(9.5),
            muted,
        );
        if index + 1 < entries.len() && !selected {
            ui.painter().line_segment(
                [
                    pos2(row.left() + 42.0, row.bottom()),
                    pos2(row.right() - 8.0, row.bottom()),
                ],
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(80, 84, 92, 24)),
            );
        }
        if selected {
            ui.painter().rect_stroke(
                row,
                Rounding::same(6.0),
                Stroke::new(
                    1.0,
                    Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 80),
                ),
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_explorer_column_header(
    ui: &mut Ui,
    rect: Rect,
    id: &str,
    label: &str,
    text_x: f32,
    align_right: bool,
    active: bool,
    ascending: bool,
    fg: Color32,
    muted: Color32,
) -> egui::Response {
    let response = ui.interact(
        rect,
        ui.id().with(("file-manager-column", id)),
        Sense::click(),
    );
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        ui.painter().add(crate::mbs::material_surface_shape(
            ui.ctx(),
            rect.shrink2(vec2(2.0, 3.0)),
            Rounding::same(5.0),
            explorer_hover_fill(fg),
            crate::mbs::MaterialSurface::Hover,
        ));
    }
    let text_color = if active { fg } else { muted };
    ui.painter().text(
        pos2(text_x, rect.center().y),
        if align_right {
            Align2::RIGHT_CENTER
        } else {
            Align2::LEFT_CENTER
        },
        label,
        FontId::proportional(9.5),
        text_color,
    );
    if active {
        let arrow_x = if align_right {
            text_x - 51.0
        } else {
            rect.right() - 12.0
        };
        paint_explorer_glyph(
            ui.painter(),
            pos2(arrow_x, rect.center().y),
            if ascending {
                egui_phosphor::regular::CARET_UP
            } else {
                egui_phosphor::regular::CARET_DOWN
            },
            10.0,
            text_color,
        );
    }
    response
}

fn paint_explorer_grid(
    ui: &mut Ui,
    width: f32,
    entries: &[FileManagerEntry],
    state: &FileManagerState,
    palette: ExplorerPalette,
    actions: &mut ExplorerContentActions,
) {
    let ExplorerPalette {
        fg, muted, accent, ..
    } = palette;
    let columns = explorer_grid_columns(width);
    let gap = 8.0;
    let card_w = (width - gap * (columns - 1) as f32) / columns as f32;
    let card_h = 96.0;
    let row_h = card_h + gap;
    let rows = entries.len().div_ceil(columns);
    let (block, _) = ui.allocate_exact_size(
        vec2(width, (row_h * rows as f32 - gap).max(0.0)),
        Sense::hover(),
    );
    let card_rect = |index: usize| {
        let (row, column) = (index / columns, index % columns);
        Rect::from_min_size(
            block.min + vec2(column as f32 * (card_w + gap), row as f32 * row_h),
            vec2(card_w, card_h),
        )
    };
    if state.scroll_to_selected {
        if let Some(index) = state
            .selected
            .as_ref()
            .and_then(|selected| entries.iter().position(|entry| &entry.path == selected))
        {
            ui.scroll_to_rect(card_rect(index), None);
        }
        actions.scrolled_to_selection = true;
    }

    for row_index in explorer_visible_rows(ui, block, row_h, rows) {
        for column in 0..columns {
            let index = row_index * columns + column;
            let Some(entry) = entries.get(index) else {
                break;
            };
            let card = card_rect(index);
            let response = ui.interact(
                card,
                ui.id().with(("explorer-grid-entry", index)),
                Sense::click(),
            );
            explorer_wallpaper_context_menu(&response, entry, actions);
            let selected = state.selected.as_ref() == Some(&entry.path);
            if response.clicked() {
                actions.select = Some(Some(entry.path.clone()));
            }
            if response.double_clicked() {
                if entry.is_dir {
                    actions.navigate = Some(entry.path.clone());
                } else {
                    actions.open_file = Some(entry.path.clone());
                }
            }
            if response.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            ui.painter().add(crate::mbs::material_surface_shape(
                ui.ctx(),
                card,
                Rounding::same(8.0),
                if selected {
                    explorer_selection_fill(fg)
                } else if response.hovered() {
                    explorer_hover_fill(fg)
                } else {
                    Color32::TRANSPARENT
                },
                crate::mbs::MaterialSurface::Hover,
            ));
            if selected {
                ui.painter()
                    .rect_stroke(card, Rounding::same(8.0), Stroke::new(1.0, accent));
            }
            let icon_center = card.center_top() + vec2(0.0, 32.0);
            paint_entry_icon(ui.painter(), icon_center, entry, 34.0, palette.dark);
            paint_system_drive_badge(ui.painter(), icon_center + vec2(13.0, 12.0), entry);
            let painter = ui
                .painter()
                .with_clip_rect(card.shrink2(vec2(6.0, 0.0)).intersect(ui.clip_rect()));
            painter.text(
                card.center_bottom() - vec2(0.0, 23.0),
                Align2::CENTER_CENTER,
                &entry.name,
                FontId::proportional(10.0),
                fg,
            );
            painter.text(
                card.center_bottom() - vec2(0.0, 8.0),
                Align2::CENTER_CENTER,
                &entry.kind,
                FontId::proportional(8.5),
                muted,
            );
        }
    }
}

fn explorer_grid_columns(width: f32) -> usize {
    if width >= 800.0 {
        6
    } else if width >= 600.0 {
        5
    } else {
        4
    }
}

fn paint_explorer_nav_button(
    ui: &mut Ui,
    rect: Rect,
    icon: &str,
    enabled: bool,
    color: Color32,
) -> egui::Response {
    let response = ui.interact(
        rect,
        ui.id().with(("explorer-nav-button", icon)),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    if response.hovered() && enabled {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        ui.painter().add(crate::mbs::material_surface_shape(
            ui.ctx(),
            rect,
            Rounding::same(7.0),
            explorer_hover_fill(color),
            crate::mbs::MaterialSurface::Hover,
        ));
    }
    paint_explorer_glyph(
        ui.painter(),
        rect.center(),
        icon,
        15.0,
        if enabled {
            color
        } else {
            Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 70)
        },
    );
    response
}

fn explorer_dark_from_foreground(fg: Color32) -> bool {
    fg.r() > 170 && fg.g() > 170 && fg.b() > 170
}

fn explorer_control_fill(fg: Color32) -> Color32 {
    if explorer_dark_from_foreground(fg) {
        Color32::from_rgb(43, 44, 49)
    } else {
        Color32::from_rgb(232, 231, 227)
    }
}

fn explorer_hover_fill(fg: Color32) -> Color32 {
    if explorer_dark_from_foreground(fg) {
        Color32::from_rgb(48, 49, 55)
    } else {
        Color32::from_rgb(243, 243, 240)
    }
}

fn explorer_selection_fill(fg: Color32) -> Color32 {
    if explorer_dark_from_foreground(fg) {
        Color32::from_rgb(48, 58, 84)
    } else {
        Color32::from_rgb(220, 227, 246)
    }
}

fn explorer_inactive_fill(fg: Color32) -> Color32 {
    if explorer_dark_from_foreground(fg) {
        Color32::from_rgb(67, 70, 79)
    } else {
        Color32::from_rgb(211, 216, 226)
    }
}

fn paint_explorer_glyph(painter: &Painter, center: Pos2, glyph: &str, size: f32, color: Color32) {
    painter.text(
        center,
        Align2::CENTER_CENTER,
        glyph,
        FontId::proportional(size),
        color,
    );
}

fn paint_entry_icon(painter: &Painter, center: Pos2, entry: &FileManagerEntry, size: f32, dark: bool) {
    if entry.is_dir && entry.available_size.is_none() {
        let rect = Rect::from_center_size(center, Vec2::splat(size + 2.0));
        if rect.intersects(painter.clip_rect()) {
            crate::app_art::Art::folder(painter.ctx(), &entry.path).paint(painter, rect, 1.0);
        }
    } else {
        paint_explorer_glyph(
            painter,
            center,
            entry.icon,
            size,
            explorer_semantic_icon_palette(entry.icon_color, dark).1,
        );
    }
}

fn paint_system_drive_badge(painter: &Painter, center: Pos2, entry: &FileManagerEntry) {
    if !entry.system_drive {
        return;
    }
    painter.circle_filled(center, 6.5, Color32::from_rgb(62, 103, 205));
    painter.text(
        center,
        Align2::CENTER_CENTER,
        "OS",
        FontId::proportional(6.5),
        Color32::WHITE,
    );
}

fn explorer_home_dir() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\"))
}

fn explorer_address_text(path: &PathBuf, home_view: bool) -> String {
    if home_view {
        "Inicio".to_owned()
    } else {
        path.to_string_lossy().to_string()
    }
}

fn explorer_locations() -> Vec<ExplorerLocation> {
    use egui_phosphor::regular as icons;
    let home = explorer_home_dir();
    let mut locations = vec![ExplorerLocation {
        label: "Inicio".to_owned(),
        path: home.clone(),
        home: true,
        computer: false,
        icon: icons::HOUSE,
        color: Color32::from_rgb(76, 105, 203),
    }];
    let known = [
        (
            "Escritorio",
            "desktop",
            "Desktop",
            icons::DESKTOP,
            Color32::from_rgb(39, 157, 116),
        ),
        (
            "Descargas",
            "downloads",
            "Downloads",
            icons::DOWNLOAD_SIMPLE,
            Color32::from_rgb(104, 83, 204),
        ),
        (
            "Documentos",
            "documents",
            "Documents",
            icons::FILE_TEXT,
            Color32::from_rgb(225, 112, 55),
        ),
        (
            "Imagenes",
            "pictures",
            "Pictures",
            icons::IMAGE,
            Color32::from_rgb(211, 79, 128),
        ),
        (
            "Musica",
            "music",
            "Music",
            icons::MUSIC_NOTE,
            Color32::from_rgb(218, 78, 83),
        ),
        (
            "Videos",
            "videos",
            "Videos",
            icons::VIDEO_CAMERA,
            Color32::from_rgb(49, 151, 177),
        ),
    ];
    for (label, known_folder, fallback, icon, color) in known {
        let path =
            crate::desktop::known_folder_path(known_folder).unwrap_or_else(|| home.join(fallback));
        if path.exists() {
            locations.push(ExplorerLocation {
                label: label.to_owned(),
                path,
                home: false,
                computer: false,
                icon,
                color,
            });
        }
    }
    locations.push(ExplorerLocation {
        label: "Este equipo".to_owned(),
        path: PathBuf::new(),
        home: false,
        computer: true,
        icon: icons::HARD_DRIVE,
        color: Color32::from_rgb(83, 124, 191),
    });
    locations
}

fn load_system_drive_entries() -> Vec<FileManagerEntry> {
    let mut entries = crate::desktop::system_drives()
        .into_iter()
        .map(|drive| {
            let mut entry =
                FileManagerEntry::new(drive.path, drive.name, true, drive.total_bytes, None);
            entry.available_size = Some(drive.available_bytes);
            entry.system_drive = drive.is_system;
            entry.refresh_display();
            entry
        })
        .collect::<Vec<_>>();
    entries.sort_by(|left, right| left.name_key.cmp(&right.name_key));
    entries
}

fn explorer_search_roots(computer_view: bool, current_path: &PathBuf) -> Vec<PathBuf> {
    if !computer_view {
        return vec![current_path.clone()];
    }

    let home = explorer_home_dir();
    let mut roots = [
        ("desktop", "Desktop"),
        ("documents", "Documents"),
        ("downloads", "Downloads"),
        ("pictures", "Pictures"),
        ("music", "Music"),
        ("videos", "Videos"),
    ]
    .into_iter()
    .map(|(known, fallback)| {
        crate::desktop::known_folder_path(known).unwrap_or_else(|| home.join(fallback))
    })
    .filter(|path| path.is_dir())
    .collect::<Vec<_>>();
    roots.push(home);
    roots.extend(
        crate::desktop::system_drives()
            .into_iter()
            .map(|drive| drive.path),
    );
    roots
}

fn sort_file_manager_entries(
    entries: &mut [FileManagerEntry],
    column: FileSortColumn,
    ascending: bool,
    folders_first: bool,
) {
    entries.sort_by(|a, b| {
        let folder_order = if folders_first {
            b.is_dir.cmp(&a.is_dir)
        } else {
            std::cmp::Ordering::Equal
        };
        folder_order.then_with(|| {
            let order = match column {
                FileSortColumn::Name => a.name_key.cmp(&b.name_key),
                FileSortColumn::Modified => a.modified.cmp(&b.modified),
                FileSortColumn::Kind => a.kind.cmp(&b.kind),
                FileSortColumn::Size => a.size.cmp(&b.size),
            }
            .then_with(|| a.name_key.cmp(&b.name_key));
            if ascending {
                order
            } else {
                order.reverse()
            }
        })
    });
}

fn load_directory_entries(path: &PathBuf, show_hidden: bool) -> Vec<FileManagerEntry> {
    let Ok(read_dir) = std::fs::read_dir(path) else {
        return Vec::new();
    };
    read_dir
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let metadata = entry.metadata().ok()?;
            let file_name = entry.file_name();
            if !show_hidden && file_manager_entry_is_hidden(&file_name, &metadata) {
                return None;
            }
            Some(FileManagerEntry::new(
                entry.path(),
                file_name.to_string_lossy().into_owned(),
                metadata.is_dir(),
                metadata.len(),
                metadata.modified().ok(),
            ))
        })
        .collect()
}

fn file_manager_entry_is_hidden(name: &std::ffi::OsStr, metadata: &std::fs::Metadata) -> bool {
    let name = name.to_string_lossy();
    if name.starts_with('.') || name.eq_ignore_ascii_case("desktop.ini") {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        return metadata.file_attributes() & 0x2 != 0;
    }
    #[cfg(not(windows))]
    false
}

fn load_recent_entries(home: &PathBuf) -> Vec<FileManagerEntry> {
    let mut candidates = Vec::new();
    for (known_folder, fallback) in [
        ("desktop", "Desktop"),
        ("downloads", "Downloads"),
        ("documents", "Documents"),
        ("pictures", "Pictures"),
    ] {
        let path =
            crate::desktop::known_folder_path(known_folder).unwrap_or_else(|| home.join(fallback));
        let Ok(read_dir) = std::fs::read_dir(path) else {
            continue;
        };
        for item in read_dir.filter_map(Result::ok) {
            let Ok(metadata) = item.metadata() else {
                continue;
            };
            if metadata.is_file() && !file_manager_entry_is_hidden(&item.file_name(), &metadata) {
                candidates.push((item, metadata));
            }
        }
    }
    // Los mas recientes de verdad, no los primeros que devuelva el disco.
    candidates.sort_by(|a, b| b.1.modified().ok().cmp(&a.1.modified().ok()));
    candidates
        .into_iter()
        .take(18)
        .map(|(item, metadata)| {
            FileManagerEntry::new(
                item.path(),
                item.file_name().to_string_lossy().into_owned(),
                false,
                metadata.len(),
                metadata.modified().ok(),
            )
        })
        .collect()
}

fn unique_file_destination(path: PathBuf) -> PathBuf {
    if !path.exists() {
        return path;
    }
    let parent = path.parent().map(PathBuf::from).unwrap_or_default();
    let stem = path
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("Copia");
    let extension = path.extension().and_then(|value| value.to_str());
    for index in 1..10_000 {
        let suffix = if index == 1 {
            " - copia".to_owned()
        } else {
            format!(" - copia {index}")
        };
        let name = match extension {
            Some(extension) => format!("{stem}{suffix}.{extension}"),
            None => format!("{stem}{suffix}"),
        };
        let candidate = parent.join(name);
        if !candidate.exists() {
            return candidate;
        }
    }
    parent.join(format!("{stem} - copia final"))
}

fn copy_file_manager_path(source: &PathBuf, destination: &PathBuf) -> std::io::Result<()> {
    if source.is_dir() {
        std::fs::create_dir_all(destination)?;
        for entry in std::fs::read_dir(source)? {
            let entry = entry?;
            copy_file_manager_path(&entry.path(), &destination.join(entry.file_name()))?;
        }
        Ok(())
    } else {
        std::fs::copy(source, destination).map(|_| ())
    }
}

fn remove_file_manager_path(path: &PathBuf) -> std::io::Result<()> {
    if path.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    }
}

fn explorer_entry_icon(entry: &FileManagerEntry) -> (&'static str, Color32) {
    use egui_phosphor::regular as icons;
    if entry.available_size.is_some() {
        return (icons::HARD_DRIVE, Color32::from_rgb(74, 120, 199));
    }
    if entry.is_dir {
        return (icons::FOLDER_SIMPLE, Color32::from_rgb(232, 169, 38));
    }
    let extension = entry
        .path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match extension.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" => {
            (icons::IMAGE, Color32::from_rgb(70, 154, 112))
        }
        "mp4" | "mkv" | "mov" | "avi" | "webm" => {
            (icons::VIDEO_CAMERA, Color32::from_rgb(117, 90, 198))
        }
        "mp3" | "wav" | "flac" | "m4a" | "ogg" => {
            (icons::MUSIC_NOTE, Color32::from_rgb(219, 91, 123))
        }
        "pdf" => (icons::FILE_PDF, Color32::from_rgb(210, 72, 72)),
        "zip" | "rar" | "7z" => (icons::FILE_ZIP, Color32::from_rgb(190, 135, 44)),
        "exe" | "msi" => (icons::APP_WINDOW, Color32::from_rgb(67, 126, 196)),
        _ => (icons::FILE, Color32::from_rgb(100, 112, 132)),
    }
}

fn explorer_entry_type(entry: &FileManagerEntry) -> String {
    if entry.available_size.is_some() {
        return if entry.system_drive {
            "Disco del sistema".to_owned()
        } else {
            "Unidad local".to_owned()
        };
    }
    if entry.is_dir {
        return "Carpeta".to_owned();
    }
    entry
        .path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(|extension| extension.to_ascii_uppercase())
        .unwrap_or_else(|| "Archivo".to_owned())
}

fn format_explorer_size(bytes: u64) -> String {
    if bytes >= 1_073_741_824 {
        format!("{:.1} GB", bytes as f64 / 1_073_741_824.0)
    } else if bytes >= 1_048_576 {
        format!("{:.1} MB", bytes as f64 / 1_048_576.0)
    } else if bytes >= 1024 {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

fn format_explorer_date(time: Option<std::time::SystemTime>) -> String {
    time.map(chrono::DateTime::<chrono::Local>::from)
        .map(|date| date.format("%d/%m/%Y %H:%M").to_string())
        .unwrap_or_default()
}

pub(crate) fn is_file_manager_item(name: &str, path: Option<&PathBuf>) -> bool {
    let name = normalize_file_manager_name(name);
    let path_name = path
        .as_ref()
        .and_then(|path| path.file_stem())
        .and_then(|name| name.to_str())
        .map(normalize_file_manager_name)
        .unwrap_or_default();
    name == "explorer"
        || name == "explorador"
        || name.contains("explorer")
        || name.contains("explorador")
        || path_name == "explorer"
        || path_name.contains("explorer")
}

fn normalize_file_manager_name(value: &str) -> String {
    value.trim().trim_end_matches(".exe").to_ascii_lowercase()
}
