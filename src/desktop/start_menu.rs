#[derive(Clone)]
struct StartMenuEntry {
    key: String,
    name: String,
    detail: String,
    icon: Option<TextureHandle>,
    glyph: &'static str,
    color: Color32,
    action: StartMenuAction,
}

impl DesktopApp {
    fn handle_start_menu_keyboard(&mut self, ctx: &egui::Context) {
        if self.start_menu_open && ctx.input(|input| input.key_pressed(egui::Key::Escape)) {
            self.close_start_menu();
        }
    }

    fn toggle_start_menu(&mut self) {
        if self.start_menu_open {
            self.close_start_menu();
            return;
        }
        self.start_menu_open = true;
        self.start_menu_focus_search = true;
        self.desktop_context.dismiss();
        self.wifi_panel_open = false;
        self.tray_menu_open = false;
        self.notification_panel_open = false;
        self.date_panel_open = false;
        self.taskbar_preview_key = None;
    }

    fn close_start_menu(&mut self) {
        self.start_menu_open = false;
        self.start_menu_search.clear();
        self.start_menu_focus_search = false;
        self.start_menu_all_apps = false;
    }

    fn activate_start_menu_action(&mut self, ctx: &egui::Context, action: StartMenuAction) {
        self.close_start_menu();
        match action {
            // Desde el menu o con el atajo se abre una ventana nueva si ya habia otra abierta.
            StartMenuAction::Settings => self.new_settings_window(ctx),
            StartMenuAction::Explorer => self.new_explorer_window(ctx, None),
            StartMenuAction::OpenPath(path) => {
                if path.is_dir() {
                    self.open_path_in_explorer(ctx, path);
                } else {
                    platform::open_path(&path);
                }
            }
            StartMenuAction::Taskbar(item) => {
                if crate::file_manager::is_file_manager_item(&item.name, item.path.as_ref()) {
                    self.open_or_focus_explorer(ctx);
                } else if let Some(title) = item.window_titles.first() {
                    platform::activate_window(title);
                } else if let Some(process) = &item.running_process {
                    platform::activate_process(process);
                } else if let Some(path) = &item.path {
                    platform::open_path(path);
                }
            }
            StartMenuAction::Power(power) => match power {
                PowerAction::ShutDown => platform::shut_down(),
                PowerAction::Restart => platform::restart(),
                PowerAction::Suspend => platform::suspend(),
            },
        }
    }

    fn start_menu_entries(&self, ctx: &egui::Context) -> Vec<StartMenuEntry> {
        use egui_phosphor::regular as icons;

        let visual_items = self.taskbar_visual_items();
        let mut entries = vec![
            StartMenuEntry {
                key: "system-settings".to_owned(),
                name: "Ajustes".to_owned(),
                detail: "Sistema".to_owned(),
                icon: Some(crate::app_art::Art::Settings.texture(ctx)),
                glyph: icons::GEAR_SIX,
                color: Color32::from_rgb(78, 108, 211),
                action: StartMenuAction::Settings,
            },
            StartMenuEntry {
                key: "system-explorer".to_owned(),
                name: "Explorador".to_owned(),
                detail: "Archivos locales".to_owned(),
                icon: Some(crate::app_art::Art::Explorer.texture(ctx)),
                glyph: icons::FOLDER_SIMPLE,
                color: Color32::from_rgb(238, 174, 48),
                action: StartMenuAction::Explorer,
            },
        ];
        let mut seen = HashSet::from([
            normalize_taskbar_name("Ajustes"),
            normalize_taskbar_name("Explorador"),
        ]);

        for item in visual_items
            .into_iter()
            .filter(|item| item.kind != TaskbarItemKind::Start)
        {
            if crate::file_manager::is_file_manager_item(&item.name, item.path.as_ref()) {
                continue;
            }
            let normalized = normalize_taskbar_name(&item.name);
            let process = item
                .running_process
                .as_deref()
                .map(normalize_taskbar_name)
                .unwrap_or_default();
            const INTERNAL_APPS: [&str; 7] = [
                "textinputhost",
                "applicationframehost",
                "searchhost",
                "shellexperiencehost",
                "startmenuexperiencehost",
                "runtimebroker",
                "systemsettings",
            ];
            if INTERNAL_APPS
                .iter()
                .any(|internal| normalized == *internal || process == *internal)
            {
                continue;
            }
            if normalized.is_empty() || !seen.insert(normalized) {
                continue;
            }
            entries.push(StartMenuEntry {
                key: item.key.clone(),
                name: item.name.clone(),
                detail: if item.open_count > 0 {
                    "En ejecucion".to_owned()
                } else {
                    "Aplicacion".to_owned()
                },
                icon: item.icon.clone(),
                glyph: icons::APP_WINDOW,
                color: Color32::from_rgb(71, 144, 190),
                action: StartMenuAction::Taskbar(item),
            });
        }

        for item in self.desktop_items.iter().filter(|item| !item.is_dir) {
            let extension = item
                .path
                .extension()
                .and_then(|value| value.to_str())
                .unwrap_or_default();
            if !["lnk", "url", "exe"]
                .iter()
                .any(|candidate| extension.eq_ignore_ascii_case(candidate))
            {
                continue;
            }
            let normalized = normalize_taskbar_name(&item.name);
            if normalized.is_empty() || !seen.insert(normalized) {
                continue;
            }
            entries.push(StartMenuEntry {
                key: format!("desktop-app:{}", item.key),
                name: item.name.clone(),
                detail: "Aplicacion".to_owned(),
                icon: item.icon.clone(),
                glyph: icons::APP_WINDOW,
                color: Color32::from_rgb(72, 151, 172),
                action: StartMenuAction::OpenPath(item.path.clone()),
            });
        }
        entries
    }

    fn paint_start_menu(&mut self, ctx: &egui::Context, ui: &mut Ui, desktop: Rect) {
        let dt = ctx.input(|input| input.unstable_dt).clamp(0.0, 0.04);
        animate_level(
            &mut self.start_menu_reveal,
            if self.start_menu_open { 1.0 } else { 0.0 },
            dt,
            18.0,
            18.0,
        );
        if self.start_menu_reveal <= 0.01 {
            self.start_menu_rect = None;
            return;
        }

        START_MENU_DARK.with(|dark| dark.set(self.system_appearance.dark));
        let amount = ease_out_cubic(self.start_menu_reveal);
        let taskbar = self.taskbar_rect(desktop, 1.0);
        let menu_scale = (self.start_menu_scale / 100.0).clamp(0.8, 1.15);
        let width = ((desktop.width() - 36.0).clamp(680.0, 820.0) * menu_scale)
            .min((desktop.width() - 24.0).max(1.0));
        let height = ((desktop.height() - 112.0).clamp(430.0, 520.0) * menu_scale)
            .min((desktop.height() - 92.0).max(1.0));
        let anchor = Rect::from_center_size(
            if self.taskbar_is_vertical() {
                pos2(taskbar.center().x, desktop.center().y)
            } else {
                pos2(desktop.center().x, taskbar.center().y)
            },
            taskbar.size(),
        );
        let panel = edge_popup_rect(
            desktop,
            anchor,
            self.taskbar_settings.edge_position,
            vec2(width, height),
            amount,
        );
        self.start_menu_rect = Some(panel);

        if ctx.input(|input| input.pointer.primary_clicked()) {
            if let Some(pointer) = ctx.pointer_latest_pos() {
                if !panel.contains(pointer) && !taskbar.expand(8.0).contains(pointer) {
                    self.close_start_menu();
                }
            }
        }

        paint_start_menu_surface(ui.painter(), panel, amount);
        let mut menu_ui = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("start-menu-surface")
                .max_rect(panel),
        );
        menu_ui.set_clip_rect(ui.clip_rect().intersect(panel.shrink(1.0)));
        let ui = &mut menu_ui;
        let compact_sidebar = panel.width() < 620.0;
        let sidebar_width = if compact_sidebar { 60.0 } else { 206.0 };
        let sidebar = Rect::from_min_max(
            pos2(panel.right() - sidebar_width, panel.top()),
            panel.right_bottom(),
        );
        ui.painter().rect_filled(
            sidebar,
            Rounding {
                nw: 0.0,
                ne: 18.0,
                sw: 0.0,
                se: 18.0,
            },
            start_menu_color(Color32::from_rgb(235, 239, 248), amount),
        );
        ui.painter().line_segment(
            [sidebar.left_top(), sidebar.left_bottom()],
            Stroke::new(
                1.0,
                start_menu_color(Color32::from_rgb(210, 215, 226), amount),
            ),
        );

        let main = Rect::from_min_max(
            panel.left_top() + vec2(24.0, 20.0),
            pos2(sidebar.left() - 22.0, panel.bottom() - 20.0),
        );
        let search = Rect::from_min_max(
            pos2(main.left(), main.top() + 48.0),
            pos2(main.right(), main.top() + 88.0),
        );

        system_icons::home(
            ui.painter(),
            Rect::from_center_size(main.left_top() + vec2(17.0, 15.0), Vec2::splat(27.0)),
            amount,
            None,
        );
        ui.painter().text(
            main.left_top() + vec2(42.0, 15.0),
            Align2::LEFT_CENTER,
            "Inicio",
            FontId::proportional(21.0),
            start_menu_color(Color32::from_rgb(31, 35, 44), amount),
        );
        ui.painter().text(
            main.right_top() + vec2(0.0, 15.0),
            Align2::RIGHT_CENTER,
            chrono::Local::now().format("%H:%M").to_string(),
            FontId::proportional(12.0),
            start_menu_color(Color32::from_rgb(94, 99, 112), amount),
        );

        if self.start_menu_show_search {
            ui.painter().rect_filled(
                search,
                Rounding::same(8.0),
                start_menu_color(Color32::from_rgb(236, 238, 242), amount),
            );
            paint_start_menu_glyph(
                ui.painter(),
                search.left_center() + vec2(19.0, 0.0),
                egui_phosphor::regular::MAGNIFYING_GLASS,
                16.0,
                start_menu_color(Color32::from_rgb(91, 97, 111), amount),
            );
            let search_input = Rect::from_min_max(
                search.left_top() + vec2(38.0, 0.0),
                search.right_bottom() - vec2(10.0, 0.0),
            );
            ui.scope_builder(egui::UiBuilder::new().max_rect(search_input), |ui| {
                ui.visuals_mut().override_text_color =
                    Some(start_menu_theme_color(Color32::from_rgb(38, 42, 51)));
                let response = ui.add(
                    egui::TextEdit::singleline(&mut self.start_menu_search)
                        .frame(false)
                        .hint_text("Buscar aplicaciones y archivos")
                        .font(FontId::proportional(12.0))
                        .margin(egui::Margin::same(0.0))
                        .vertical_align(egui::Align::Center)
                        .min_size(search_input.size())
                        .desired_width(f32::INFINITY),
                );
                if self.start_menu_focus_search {
                    response.request_focus();
                    self.start_menu_focus_search = false;
                }
            });
        }

        let query = self.start_menu_search.trim().to_lowercase();
        let mut entries = self
            .start_menu_entries(ctx)
            .into_iter()
            .filter(|entry| {
                query.is_empty()
                    || entry.name.to_lowercase().contains(&query)
                    || entry.detail.to_lowercase().contains(&query)
            })
            .collect::<Vec<_>>();
        if !query.is_empty() {
            let mut identities = entries
                .iter()
                .map(|entry| normalize_taskbar_name(&entry.name))
                .collect::<HashSet<_>>();
            for item in &self.desktop_items {
                if !item.name.to_lowercase().contains(&query) {
                    continue;
                }
                let identity = normalize_taskbar_name(&item.name);
                if identity.is_empty() || !identities.insert(identity) {
                    continue;
                }
                let key = format!("desktop-result:{}", item.key);
                entries.push(StartMenuEntry {
                    key,
                    name: item.name.clone(),
                    detail: if item.is_dir { "Carpeta" } else { "Archivo" }.to_owned(),
                    icon: if item.is_dir {
                        Some(crate::app_art::Art::folder(ctx, &item.launch_path).texture(ctx))
                    } else {
                        item.icon.clone()
                    },
                    glyph: if item.is_dir {
                        egui_phosphor::regular::FOLDER_SIMPLE
                    } else {
                        egui_phosphor::regular::FILE
                    },
                    color: if item.is_dir {
                        Color32::from_rgb(230, 168, 43)
                    } else {
                        Color32::from_rgb(89, 124, 181)
                    },
                    action: StartMenuAction::OpenPath(item.path.clone()),
                });
            }
        }

        let apps_top = if self.start_menu_show_search {
            search.bottom() + 20.0
        } else {
            main.top() + 48.0
        };
        let list_mode = self.start_menu_all_apps || !query.is_empty();
        let mut heading_left = main.left();
        if self.start_menu_all_apps && query.is_empty() {
            let back =
                Rect::from_center_size(pos2(main.left() + 12.0, apps_top + 9.0), vec2(28.0, 28.0));
            let response = ui.interact(back, ui.id().with("start-menu-apps-back"), Sense::click());
            if response.hovered() {
                ui.painter().circle_filled(
                    back.center(),
                    14.0,
                    start_menu_color(Color32::from_rgb(232, 236, 245), amount),
                );
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            paint_start_menu_glyph(
                ui.painter(),
                back.center(),
                egui_phosphor::regular::ARROW_LEFT,
                16.0,
                start_menu_color(Color32::from_rgb(62, 68, 82), amount),
            );
            if response.clicked() {
                self.start_menu_all_apps = false;
            }
            heading_left += 34.0;
        }
        ui.painter().text(
            pos2(heading_left, apps_top),
            Align2::LEFT_TOP,
            if self.start_menu_all_apps && query.is_empty() {
                "Todas las aplicaciones"
            } else if query.is_empty() {
                "Aplicaciones"
            } else {
                "Resultados"
            },
            FontId::proportional(14.0),
            start_menu_color(Color32::from_rgb(44, 48, 58), amount),
        );
        if query.is_empty() && !self.start_menu_all_apps {
            let compact_button = main.width() < 250.0;
            let all_apps = Rect::from_min_size(
                pos2(
                    main.right() - if compact_button { 28.0 } else { 94.0 },
                    apps_top - 6.0,
                ),
                vec2(if compact_button { 28.0 } else { 94.0 }, 28.0),
            );
            let response = ui
                .interact(
                    all_apps,
                    ui.id().with("start-menu-show-all-apps"),
                    Sense::click(),
                )
                .on_hover_text("Ver todas las aplicaciones");
            ui.painter().rect_filled(
                all_apps,
                Rounding::same(7.0),
                start_menu_color(
                    if response.hovered() {
                        Color32::from_rgb(222, 228, 242)
                    } else {
                        Color32::from_rgb(237, 240, 247)
                    },
                    amount,
                ),
            );
            if !compact_button {
                ui.painter().text(
                    all_apps.left_center() + vec2(12.0, 0.0),
                    Align2::LEFT_CENTER,
                    "Ver todas",
                    FontId::proportional(10.0),
                    start_menu_color(Color32::from_rgb(61, 68, 83), amount),
                );
            }
            paint_start_menu_glyph(
                ui.painter(),
                all_apps.right_center() - vec2(12.0, 0.0),
                egui_phosphor::regular::CARET_RIGHT,
                11.0,
                start_menu_color(Color32::from_rgb(99, 106, 122), amount),
            );
            if response.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if response.clicked() {
                self.start_menu_all_apps = true;
            }
        }
        let grid_top = apps_top + 25.0;
        let mut action = None;
        if list_mode {
            entries.sort_by_key(|entry| entry.name.to_lowercase());
            let list_rect = Rect::from_min_max(
                pos2(main.left(), grid_top),
                pos2(main.right(), main.bottom()),
            );
            let mut list_action = None;
            ui.scope_builder(egui::UiBuilder::new().max_rect(list_rect), |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("start-menu-app-list")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_width((list_rect.width() - 7.0).max(1.0));
                        ui.spacing_mut().item_spacing.y = 4.0;
                        for entry in &entries {
                            if paint_start_menu_app_row(ui, entry, amount).clicked() {
                                list_action = Some(entry.action.clone());
                            }
                        }
                    });
            });
            action = list_action;
        } else {
            let body = Rect::from_min_max(pos2(main.left(), grid_top), main.right_bottom());
            ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
                ui.set_clip_rect(ui.clip_rect().intersect(body));
                egui::ScrollArea::vertical()
                    .id_salt("start-menu-pinned-content")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let grid_top = ui.cursor().top();
                        let columns =
                            ((main.width() - 8.0) / 100.0).floor().clamp(1.0, 4.0) as usize;
                        let gap = 8.0;
                        let tile_width =
                            (main.width() - 8.0 - gap * (columns - 1) as f32) / columns as f32;
                        let tile_height = 78.0;
                        let grid_rows = entries.len().min(8).div_ceil(columns);
                        let grid_height = grid_rows as f32 * (tile_height + gap);
                        let recent_count = self.desktop_items.len().min(4);
                        let recent_columns = if main.width() < 260.0 { 1 } else { 2 };
                        let recent_rows = recent_count.div_ceil(recent_columns);
                        let content_height = grid_height
                            + if self.start_menu_show_continue {
                                43.0 + recent_rows as f32 * 48.0
                            } else {
                                0.0
                            };
                        ui.allocate_space(vec2((main.width() - 8.0).max(1.0), content_height));
                        for (index, entry) in entries.iter().take(8).enumerate() {
                            let column = index % columns;
                            let row = index / columns;
                            let tile = Rect::from_min_size(
                                pos2(
                                    main.left() + column as f32 * (tile_width + gap),
                                    grid_top + row as f32 * (tile_height + gap),
                                ),
                                vec2(tile_width, tile_height),
                            );
                            if paint_start_menu_app(ui, tile, entry, amount).clicked() {
                                action = Some(entry.action.clone());
                            }
                        }

                        if self.start_menu_show_continue {
                            let continue_top = grid_top + grid_height + 10.0;
                            ui.painter().text(
                                pos2(main.left(), continue_top),
                                Align2::LEFT_TOP,
                                "Continuar",
                                FontId::proportional(14.0),
                                start_menu_color(Color32::from_rgb(44, 48, 58), amount),
                            );
                            let recent_top = continue_top + 25.0;
                            let recent_gap = 8.0;
                            let recent_width =
                                (main.width() - 8.0 - recent_gap * (recent_columns - 1) as f32)
                                    / recent_columns as f32;
                            for (index, item) in self.desktop_items.iter().take(4).enumerate() {
                                let column = index % recent_columns;
                                let row = index / recent_columns;
                                let item_rect = Rect::from_min_size(
                                    pos2(
                                        main.left() + column as f32 * (recent_width + recent_gap),
                                        recent_top + row as f32 * 48.0,
                                    ),
                                    vec2(recent_width, 42.0),
                                );
                                if paint_start_menu_recent(ui, item_rect, item, amount).clicked() {
                                    action = Some(StartMenuAction::OpenPath(item.path.clone()));
                                }
                            }
                        }
                    });
            });
        }

        if entries.is_empty() {
            ui.painter().text(
                pos2(main.center().x, grid_top + 54.0),
                Align2::CENTER_CENTER,
                "No se encontraron coincidencias",
                FontId::proportional(12.0),
                start_menu_color(Color32::from_rgb(112, 116, 127), amount),
            );
        }

        ui.scope_builder(egui::UiBuilder::new().max_rect(sidebar), |ui| {
            ui.set_clip_rect(ui.clip_rect().intersect(sidebar));
            egui::ScrollArea::vertical()
                .id_salt("start-menu-sidebar-scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let content = Rect::from_min_size(
                        ui.cursor().min,
                        vec2(
                            sidebar.width() - 1.0,
                            sidebar
                                .height()
                                .max(if compact_sidebar { 510.0 } else { 450.0 }),
                        ),
                    );
                    ui.allocate_space(content.size());
                    if compact_sidebar {
                        self.paint_compact_start_menu_sidebar(ui, content, amount, &mut action);
                    } else {
                        self.paint_start_menu_sidebar(ui, content, amount, &mut action);
                    }
                });
        });
        if let Some(action) = action {
            self.activate_start_menu_action(ui.ctx(), action);
        }
    }

    fn paint_compact_start_menu_sidebar(
        &self,
        ui: &mut Ui,
        rect: Rect,
        amount: f32,
        action: &mut Option<StartMenuAction>,
    ) {
        use egui_phosphor::regular as icons;
        let center_x = rect.center().x;
        let avatar = pos2(center_x, rect.top() + 32.0);
        ui.painter().circle_filled(
            avatar,
            18.0,
            start_menu_color(Color32::from_rgb(93, 104, 126), amount),
        );
        paint_start_menu_glyph(
            ui.painter(),
            avatar,
            icons::USER,
            20.0,
            start_menu_color(Color32::WHITE, amount),
        );
        let mut y = rect.top() + 74.0;
        if self.start_menu_show_places {
            for (label, glyph, known, color) in [
                (
                    "Escritorio",
                    icons::DESKTOP,
                    "desktop",
                    Color32::from_rgb(40, 155, 119),
                ),
                (
                    "Documentos",
                    icons::FILE_TEXT,
                    "documents",
                    Color32::from_rgb(221, 111, 54),
                ),
                (
                    "Descargas",
                    icons::DOWNLOAD_SIMPLE,
                    "downloads",
                    Color32::from_rgb(101, 82, 202),
                ),
                (
                    "Imagenes",
                    icons::IMAGE,
                    "pictures",
                    Color32::from_rgb(204, 76, 128),
                ),
            ] {
                let row = Rect::from_center_size(pos2(center_x, y), vec2(44.0, 38.0));
                if ui
                    .push_id(("compact-place", known), |ui| {
                        paint_start_menu_location(ui, row, "", glyph, color, amount)
                    })
                    .inner
                    .on_hover_text(label)
                    .clicked()
                {
                    if let Some(path) = platform::known_folder_path(known) {
                        *action = Some(StartMenuAction::OpenPath(path));
                    }
                }
                y += 44.0;
            }
        }
        let settings = Rect::from_center_size(pos2(center_x, y + 12.0), vec2(44.0, 38.0));
        if paint_start_menu_location(
            ui,
            settings,
            "",
            icons::GEAR_SIX,
            Color32::from_rgb(78, 108, 211),
            amount,
        )
        .on_hover_text("Ajustes del sistema")
        .clicked()
        {
            *action = Some(StartMenuAction::Settings);
        }
        y += 66.0;
        if self.start_menu_show_power {
            for (label, glyph, color, power) in [
                (
                    "Suspender",
                    icons::MOON,
                    Color32::from_rgb(84, 107, 179),
                    PowerAction::Suspend,
                ),
                (
                    "Reiniciar",
                    icons::ARROW_COUNTER_CLOCKWISE,
                    Color32::from_rgb(54, 139, 128),
                    PowerAction::Restart,
                ),
                (
                    "Apagar",
                    icons::POWER,
                    Color32::from_rgb(201, 78, 76),
                    PowerAction::ShutDown,
                ),
            ] {
                let row = Rect::from_center_size(pos2(center_x, y), vec2(44.0, 40.0));
                if ui
                    .push_id(("compact-power", label), |ui| {
                        paint_start_menu_power(ui, row, "", glyph, color, amount)
                    })
                    .inner
                    .on_hover_text(label)
                    .clicked()
                {
                    *action = Some(StartMenuAction::Power(power));
                }
                y += 44.0;
            }
        }
    }

    fn paint_start_menu_sidebar(
        &self,
        ui: &mut Ui,
        rect: Rect,
        amount: f32,
        action: &mut Option<StartMenuAction>,
    ) {
        use egui_phosphor::regular as icons;
        let left = rect.left() + 18.0;
        let avatar = pos2(left + 20.0, rect.top() + 34.0);
        ui.painter().circle_filled(
            avatar,
            20.0,
            start_menu_color(Color32::from_rgb(93, 104, 126), amount),
        );
        paint_start_menu_glyph(
            ui.painter(),
            avatar,
            icons::USER,
            21.0,
            start_menu_color(Color32::WHITE, amount),
        );
        ui.painter().text(
            pos2(left + 49.0, avatar.y - 6.0),
            Align2::LEFT_CENTER,
            "Kenneth",
            FontId::proportional(13.0),
            start_menu_color(Color32::from_rgb(38, 42, 51), amount),
        );
        ui.painter().text(
            pos2(left + 49.0, avatar.y + 10.0),
            Align2::LEFT_CENTER,
            "Cuenta local",
            FontId::proportional(9.5),
            start_menu_color(Color32::from_rgb(111, 116, 128), amount),
        );

        if self.start_menu_show_places {
            ui.painter().text(
                pos2(left, rect.top() + 82.0),
                Align2::LEFT_TOP,
                "Lugares",
                FontId::proportional(12.5),
                start_menu_color(Color32::from_rgb(58, 63, 75), amount),
            );
            let home = std::env::var_os("USERPROFILE")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(r"C:\"));
            let locations = [
                (
                    "Escritorio",
                    icons::DESKTOP,
                    "desktop",
                    "Desktop",
                    Color32::from_rgb(40, 155, 119),
                ),
                (
                    "Documentos",
                    icons::FILE_TEXT,
                    "documents",
                    "Documents",
                    Color32::from_rgb(221, 111, 54),
                ),
                (
                    "Descargas",
                    icons::DOWNLOAD_SIMPLE,
                    "downloads",
                    "Downloads",
                    Color32::from_rgb(101, 82, 202),
                ),
                (
                    "Imagenes",
                    icons::IMAGE,
                    "pictures",
                    "Pictures",
                    Color32::from_rgb(204, 76, 128),
                ),
            ];
            for (index, (label, glyph, known, fallback, color)) in locations.iter().enumerate() {
                let row = Rect::from_min_size(
                    pos2(left - 7.0, rect.top() + 106.0 + index as f32 * 43.0),
                    vec2(rect.width() - 22.0, 37.0),
                );
                let response = paint_start_menu_location(ui, row, label, glyph, *color, amount);
                if response.clicked() {
                    let path =
                        platform::known_folder_path(known).unwrap_or_else(|| home.join(fallback));
                    *action = Some(StartMenuAction::OpenPath(path));
                }
            }
        }

        let settings = Rect::from_min_size(
            pos2(
                left - 7.0,
                rect.bottom()
                    - if self.start_menu_show_power {
                        112.0
                    } else {
                        52.0
                    },
            ),
            vec2(rect.width() - 22.0, 40.0),
        );
        if paint_start_menu_location(
            ui,
            settings,
            "Ajustes del sistema",
            icons::GEAR_SIX,
            Color32::from_rgb(78, 108, 211),
            amount,
        )
        .clicked()
        {
            *action = Some(StartMenuAction::Settings);
        }

        if self.start_menu_show_power {
            ui.painter().line_segment(
                [
                    pos2(left, rect.bottom() - 66.0),
                    pos2(rect.right() - 18.0, rect.bottom() - 66.0),
                ],
                Stroke::new(
                    1.0,
                    start_menu_color(Color32::from_rgb(211, 216, 228), amount),
                ),
            );
            let controls = [
                (
                    "Suspender",
                    icons::MOON,
                    Color32::from_rgb(84, 107, 179),
                    PowerAction::Suspend,
                ),
                (
                    "Reiniciar",
                    icons::ARROW_COUNTER_CLOCKWISE,
                    Color32::from_rgb(54, 139, 128),
                    PowerAction::Restart,
                ),
                (
                    "Apagar",
                    icons::POWER,
                    Color32::from_rgb(201, 78, 76),
                    PowerAction::ShutDown,
                ),
            ];
            let controls_width = rect.width() - 36.0;
            let control_width = controls_width / controls.len() as f32;
            for (index, (label, glyph, color, power)) in controls.iter().enumerate() {
                let control = Rect::from_min_size(
                    pos2(left + index as f32 * control_width, rect.bottom() - 58.0),
                    vec2(control_width - 3.0, 42.0),
                );
                if paint_start_menu_power(ui, control, label, glyph, *color, amount).clicked() {
                    *action = Some(StartMenuAction::Power(*power));
                }
            }
        }
    }
}

fn paint_start_menu_surface(painter: &Painter, rect: Rect, amount: f32) {
    painter.rect_filled(
        rect.translate(vec2(0.0, 7.0)).expand(2.0),
        Rounding::same(20.0),
        start_menu_color(Color32::from_rgba_unmultiplied(25, 35, 55, 48), amount),
    );
    painter.rect_filled(
        rect,
        Rounding::same(18.0),
        start_menu_color(Color32::from_rgb(250, 250, 249), amount),
    );
    painter.rect_stroke(
        rect,
        Rounding::same(18.0),
        Stroke::new(
            1.0,
            start_menu_color(Color32::from_rgb(214, 216, 220), amount),
        ),
    );
}

fn paint_start_menu_app(
    ui: &mut Ui,
    rect: Rect,
    entry: &StartMenuEntry,
    amount: f32,
) -> egui::Response {
    let response = ui.interact(
        rect,
        ui.id().with(("start-menu-app", &entry.key)),
        Sense::click(),
    );
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    ui.painter().rect_filled(
        rect,
        Rounding::same(8.0),
        start_menu_color(
            if response.hovered() {
                Color32::from_rgb(235, 239, 248)
            } else {
                Color32::TRANSPARENT
            },
            amount,
        ),
    );
    let icon_center = pos2(rect.center().x, rect.top() + 27.0);
    if let Some(icon) = &entry.icon {
        ui.painter().image(
            icon.id(),
            Rect::from_center_size(icon_center, Vec2::splat(35.0)),
            Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
            start_menu_color(Color32::WHITE, amount),
        );
    } else {
        ui.painter().rect_filled(
            Rect::from_center_size(icon_center, Vec2::splat(36.0)),
            Rounding::same(8.0),
            start_menu_color(entry.color, amount),
        );
        paint_start_menu_glyph(
            ui.painter(),
            icon_center,
            entry.glyph,
            21.0,
            start_menu_color(Color32::WHITE, amount),
        );
    }
    ui.painter().text(
        pos2(rect.center().x, rect.bottom() - 15.0),
        Align2::CENTER_CENTER,
        truncate_text(&entry.name, 14),
        FontId::proportional(10.5),
        start_menu_color(Color32::from_rgb(46, 50, 60), amount),
    );
    response
}

fn paint_start_menu_app_row(ui: &mut Ui, entry: &StartMenuEntry, amount: f32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::click());
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    ui.painter().rect_filled(
        rect,
        Rounding::same(8.0),
        start_menu_color(
            if response.hovered() {
                Color32::from_rgb(234, 238, 247)
            } else {
                Color32::from_rgb(247, 247, 246)
            },
            amount,
        ),
    );
    let icon_center = rect.left_center() + vec2(23.0, 0.0);
    if let Some(icon) = &entry.icon {
        ui.painter().image(
            icon.id(),
            Rect::from_center_size(icon_center, Vec2::splat(30.0)),
            Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
            start_menu_color(Color32::WHITE, amount),
        );
    } else {
        ui.painter().rect_filled(
            Rect::from_center_size(icon_center, Vec2::splat(30.0)),
            Rounding::same(7.0),
            start_menu_color(entry.color, amount),
        );
        paint_start_menu_glyph(
            ui.painter(),
            icon_center,
            entry.glyph,
            18.0,
            start_menu_color(Color32::WHITE, amount),
        );
    }
    ui.painter().text(
        rect.left_center() + vec2(46.0, -7.0),
        Align2::LEFT_CENTER,
        truncate_text(&entry.name, 34),
        FontId::proportional(11.0),
        start_menu_color(Color32::from_rgb(45, 50, 60), amount),
    );
    ui.painter().text(
        rect.left_center() + vec2(46.0, 9.0),
        Align2::LEFT_CENTER,
        &entry.detail,
        FontId::proportional(8.5),
        start_menu_color(Color32::from_rgb(113, 118, 130), amount),
    );
    paint_start_menu_glyph(
        ui.painter(),
        rect.right_center() - vec2(14.0, 0.0),
        egui_phosphor::regular::CARET_RIGHT,
        11.0,
        start_menu_color(Color32::from_rgb(126, 131, 143), amount),
    );
    response
}

fn paint_start_menu_recent(
    ui: &mut Ui,
    rect: Rect,
    item: &DesktopItem,
    amount: f32,
) -> egui::Response {
    let response = ui.interact(
        rect,
        ui.id().with(("start-menu-recent", &item.key)),
        Sense::click(),
    );
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    ui.painter().rect_filled(
        rect,
        Rounding::same(7.0),
        start_menu_color(
            if response.hovered() {
                Color32::from_rgb(239, 241, 246)
            } else {
                Color32::from_rgb(247, 247, 246)
            },
            amount,
        ),
    );
    let icon_center = rect.left_center() + vec2(22.0, 0.0);
    if item.is_dir {
        crate::app_art::Art::folder(ui.ctx(), &item.launch_path).paint(
            ui.painter(),
            Rect::from_center_size(icon_center, Vec2::splat(25.0)),
            amount,
        );
    } else if let Some(icon) = &item.icon {
        ui.painter().image(
            icon.id(),
            Rect::from_center_size(icon_center, Vec2::splat(25.0)),
            Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
            start_menu_color(Color32::WHITE, amount),
        );
    } else {
        paint_start_menu_glyph(
            ui.painter(),
            icon_center,
            egui_phosphor::regular::FILE,
            22.0,
            start_menu_color(Color32::from_rgb(220, 158, 39), amount),
        );
    }
    ui.painter().text(
        rect.left_center() + vec2(43.0, -6.0),
        Align2::LEFT_CENTER,
        truncate_text(&item.name, 18),
        FontId::proportional(10.0),
        start_menu_color(Color32::from_rgb(48, 52, 61), amount),
    );
    ui.painter().text(
        rect.left_center() + vec2(43.0, 9.0),
        Align2::LEFT_CENTER,
        if item.is_dir { "Carpeta" } else { "Archivo" },
        FontId::proportional(8.5),
        start_menu_color(Color32::from_rgb(112, 116, 127), amount),
    );
    response
}

fn paint_start_menu_location(
    ui: &mut Ui,
    rect: Rect,
    label: &str,
    glyph: &str,
    color: Color32,
    amount: f32,
) -> egui::Response {
    let response = ui.interact(
        rect,
        ui.id().with(("start-menu-location", label)),
        Sense::click(),
    );
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        ui.painter().rect_filled(
            rect,
            Rounding::same(7.0),
            start_menu_color(Color32::from_rgb(220, 226, 241), amount),
        );
    }
    let center = rect.left_center() + vec2(18.0, 0.0);
    if glyph == egui_phosphor::regular::GEAR_SIX {
        crate::app_art::Art::Settings.paint(
            ui.painter(),
            Rect::from_center_size(center, Vec2::splat(18.0)),
            amount,
        );
    } else {
        paint_start_menu_glyph(ui.painter(), center, glyph, 16.0, start_menu_color(color, amount));
    }
    ui.painter().text(
        rect.left_center() + vec2(38.0, 0.0),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(10.5),
        start_menu_color(Color32::from_rgb(52, 57, 68), amount),
    );
    paint_start_menu_glyph(
        ui.painter(),
        rect.right_center() - vec2(12.0, 0.0),
        egui_phosphor::regular::CARET_RIGHT,
        11.0,
        start_menu_color(Color32::from_rgb(121, 126, 139), amount),
    );
    response
}

fn paint_start_menu_power(
    ui: &mut Ui,
    rect: Rect,
    label: &str,
    glyph: &str,
    color: Color32,
    amount: f32,
) -> egui::Response {
    let response = ui.interact(
        rect,
        ui.id().with(("start-menu-power", label)),
        Sense::click(),
    );
    ui.painter().rect_filled(
        rect,
        Rounding::same(8.0),
        start_menu_color(
            if response.hovered() {
                Color32::from_rgb(218, 224, 238)
            } else {
                Color32::TRANSPARENT
            },
            amount,
        ),
    );
    paint_start_menu_glyph(
        ui.painter(),
        pos2(rect.center().x, rect.top() + 13.0),
        glyph,
        15.0,
        start_menu_color(color, amount),
    );
    ui.painter().text(
        pos2(rect.center().x, rect.bottom() - 9.0),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(7.5),
        start_menu_color(Color32::from_rgb(72, 77, 89), amount),
    );
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

fn paint_start_menu_glyph(painter: &Painter, center: Pos2, glyph: &str, size: f32, color: Color32) {
    painter.text(
        center,
        Align2::CENTER_CENTER,
        glyph,
        FontId::proportional(size),
        color,
    );
}

thread_local! {
    static START_MENU_DARK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// El menu se dibuja con colores de modo claro; en modo oscuro los tonos neutros (fondos, textos,
/// bordes) se invierten conservando su matiz, y los colores de marca e iconos se mantienen.
fn start_menu_theme_color(color: Color32) -> Color32 {
    // El blanco puro solo se usa como tinte de iconos e imagenes: nunca se oscurece.
    if !START_MENU_DARK.with(|dark| dark.get()) || color.a() < 255 || color == Color32::WHITE {
        return color;
    }
    let (r, g, b) = (color.r() as f32, color.g() as f32, color.b() as f32);
    let chroma = r.max(g).max(b) - r.min(g).min(b);
    if chroma > 42.0 {
        return color;
    }
    let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let target = if lum >= 253.0 {
        // Tarjetas blancas: en oscuro quedan un poco mas claras que el fondo.
        44.0
    } else {
        24.0 + (255.0 - lum) * 0.86
    };
    let delta = target - lum;
    let channel = |value: f32| (value + delta).clamp(0.0, 255.0).round() as u8;
    Color32::from_rgb(channel(r), channel(g), channel(b))
}

fn start_menu_color(color: Color32, amount: f32) -> Color32 {
    let color = start_menu_theme_color(color);
    Color32::from_rgba_unmultiplied(
        color.r(),
        color.g(),
        color.b(),
        ((color.a() as f32) * amount.clamp(0.0, 1.0)) as u8,
    )
}
