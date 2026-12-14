pub fn run() -> eframe::Result {
    let custom_review_size = cfg!(debug_assertions)
        .then(|| {
            std::env::args().find_map(|arg| {
                let value = arg.strip_prefix("--mbs-review-size=")?;
                let (width, height) = value.split_once('x')?;
                let width = width.parse::<f32>().ok()?;
                let height = height.parse::<f32>().ok()?;
                (width.is_finite() && height.is_finite() && width >= 240.0 && height >= 240.0)
                    .then_some([width, height])
            })
        })
        .flatten();
    let review_size = if let Some(size) = custom_review_size {
        size
    } else if cfg!(debug_assertions) && std::env::args().any(|arg| arg == "--mbs-review-user-size")
    {
        [1533.0, 899.0]
    } else if cfg!(debug_assertions) && std::env::args().any(|arg| arg == "--mbs-review=narrow") {
        [900.0, 660.0]
    } else {
        [1280.0, 760.0]
    };
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_inner_size(review_size)
            .with_min_inner_size(if custom_review_size.is_some() {
                [240.0, 240.0]
            } else {
                [640.0, 480.0]
            })
            .with_title("MBS")
            .with_decorations(true)
            .with_transparent(true),
        ..Default::default()
    };

    eframe::run_native(
        "MBS",
        options,
        Box::new(|cc| Ok(Box::new(DesktopApp::new(cc)))),
    )
}

impl DesktopApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        install_system_icon_font(&cc.egui_ctx);
        crate::shortcuts::initialize(&cc.egui_ctx);
        let wallpaper =
            cc.egui_ctx
                .load_texture("fondopreliminar", load_wallpaper(), TextureOptions::LINEAR);

        let (taskbar_items, pinned_music_item) =
            load_taskbar_items(&cc.egui_ctx, platform::taskbar_shortcuts());
        platform::install_start_key_hook();

        Self {
            mbs: crate::mbs::MbsManager::default(),
            percival: percival::Overlay::connect(&cc.egui_ctx),
            wallpaper,
            previous_wallpaper: None,
            wallpaper_transition: 1.0,
            wallpaper_selection: None,
            wallpaper_catalog_revision: u64::MAX,
            wallpaper_player: None,
            pending_web: None,
            wallpaper_animated_texture: None,
            wallpaper_load_rx: None,
            wallpaper_origin: WallpaperOrigin::Builtin(3),
            wallpaper_backdrop: WallpaperBackdrop::default(),
            wallpaper_screen_rect: Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 760.0)),
            material_over_app: false,
            desktop_items: Vec::new(),
            app_drawers: AppDrawers::load(&cc.egui_ctx),
            desktop_drawer_revision: u64::MAX,
            desktop_layout: DesktopLayout {
                preferred: load_desktop_layout(),
                ..DesktopLayout::default()
            },
            desktop_items_rx: None,
            last_desktop_items_refresh: Instant::now() - Duration::from_secs(3),
            selected_desktop_items: HashSet::new(),
            marquee_start: None,
            marquee_current: None,
            desktop_drag: None,
            pending_desktop_drop: None,
            desktop_usable_rect: None,
            focused_window: AppWindow::Explorer(0),
            press_levels: vec![0.0; taskbar_items.len()],
            hover_levels: vec![0.0; taskbar_items.len()],
            taskbar_order: Vec::new(),
            taskbar_dragging: None,
            taskbar_layout_x: Vec::new(),
            taskbar_preview_key: None,
            taskbar_preview_hover_key: None,
            taskbar_preview_hover_started: Instant::now(),
            taskbar_preview_reveal: 0.0,
            taskbar_preview_rect: None,
            window_preview_cache: HashMap::new(),
            settings_titles: HashMap::new(),
            settings_window_rects: Vec::new(),
            tray_press_levels: [0.0; 4],
            assistant_press_levels: [0.0; 2],
            taskbar_items,
            taskbar_visual_cache: Vec::new(),
            taskbar_scroll: 0.0,
            taskbar_reveal: 1.0,
            system_tray_reveal: 0.0,
            assistant_tray_reveal: 0.0,
            taskbar_auto_hide: true,
            taskbar_settings: crate::settings_app::AppliedTaskbarSettings::default(),
            system_appearance: crate::settings_app::SystemAppearance::default(),
            submenu_alternate_layout: false,
            start_menu_scale: 100.0,
            start_menu_show_search: true,
            start_menu_show_continue: true,
            start_menu_show_places: true,
            start_menu_show_power: true,
            start_menu_open: false,
            start_menu_reveal: 0.0,
            start_menu_rect: None,
            start_menu_search: String::new(),
            start_menu_focus_search: false,
            start_menu_all_apps: false,
            hover_x: 0.0,
            hover_strength: 0.0,
            pointer_seen: false,
            desktop_context: radial_menu::DesktopContext::default(),
            desktop_view: DesktopViewOptions::load(),
            connectivity: Default::default(),
            wifi_connected: false,
            wifi_icon: system_icons::Wifi::Off,
            wifi_networks: Vec::new(),
            wifi_refresh_rx: None,
            last_wifi_refresh: Instant::now() - Duration::from_secs(5),
            wifi_panel_open: false,
            wifi_panel_reveal: 0.0,
            wifi_detail_ssid: None,
            wifi_detail_reveal: 0.0,
            wifi_scroll: 0.0,
            bluetooth_changed: None,
            bluetooth_devices: Vec::new(),
            bluetooth_refresh_rx: None,
            last_bluetooth_refresh: Instant::now() - Duration::from_secs(10),
            bluetooth_panel_open: false,
            bluetooth_panel_reveal: 0.0,
            bluetooth_scroll: 0.0,
            pinned_music_item,
            running_music: None,
            music_process_rx: None,
            last_music_refresh: Instant::now() - Duration::from_secs(2),
            taskbar_signature: platform::taskbar_signature(),
            taskbar_signature_rx: None,
            last_taskbar_refresh: Instant::now() - Duration::from_secs(1),
            running_taskbar_apps: Vec::new(),
            running_taskbar_apps_rx: None,
            last_running_taskbar_refresh: Instant::now() - Duration::from_secs(2),
            music_menu_reveal: 0.0,
            music_button_press: 0.0,
            music_control_press: [0.0; 3],
            media_snapshot: None,
            media_art: None,
            media_art_track: None,
            media_art_signature: None,
            media_refresh_rx: None,
            last_media_refresh: Instant::now() - Duration::from_secs(2),
            media_fast_refresh_until: Instant::now(),
            media_snapshot_received_at: Instant::now(),
            music_seek_preview: None,
            tray_menu_open: false,
            tray_menu_reveal: 0.0,
            notification_panel_open: false,
            notification_panel_reveal: 0.0,
            date_panel_open: false,
            date_panel_reveal: 0.0,
            notifications: Vec::new(),
            notification_scroll: 0.0,
            notifications_rx: None,
            notification_access_allowed: None,
            last_notification_refresh: Instant::now() - Duration::from_secs(2),
            notifications_dnd: false,
            last_bell: None,
            dismissed_notification_ids: HashSet::new(),
            seen_notification_ids: HashSet::new(),
            notifications_seen_ready: false,
            push_notification: None,
            quick_settings_expanded: false,
            quick_settings_reveal: 0.0,
            background_apps_expanded: false,
            background_apps_reveal: 0.0,
            detailed_connectivity_expanded: None,
            detailed_connectivity_page: 0,
            detailed_connectivity_reveal: 0.0,
            background_apps: Vec::new(),
            background_apps_scroll: 0.0,
            background_apps_rx: None,
            last_background_apps_refresh: Instant::now() - Duration::from_secs(4),
            battery: Default::default(),
            battery_rx: None,
            last_battery_refresh: Instant::now() - Duration::from_secs(10),
            quick_toggles: [false; 8],
            brightness: 0.58,
            volume: 0.52,
            settings_windows: vec![SettingsWindowSlot {
                instance: 0,
                open: false,
            }],
            file_managers: vec![FileManagerState::new()],
        }
    }
}

impl eframe::App for DesktopApp {
    #[cfg(debug_assertions)]
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        self.inject_drawer_cycle_review(ctx, raw_input);
        // Explicit capture-only option: physical hover must not open an
        // unrelated tray panel while reviewing desktop geometry.
        if !drawer_cycle_review_enabled()
            && std::env::args().any(|arg| arg == "--mbs-review-pointer-neutral")
            && std::env::args().any(|arg| arg.starts_with("--mbs-capture="))
        {
            raw_input.events.retain(|event| {
                !matches!(
                    event,
                    egui::Event::PointerMoved(_)
                        | egui::Event::PointerButton { .. }
                        | egui::Event::PointerGone
                )
            });
            raw_input.events.push(egui::Event::PointerGone);
        }
        settings_app::inject_wallpaper_gallery_review(ctx, raw_input);
        self.inject_wallpaper_desktop_review(ctx, raw_input);
        self.inject_radial_review(ctx, raw_input);
        self.percival.review_selector(ctx, raw_input);
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        #[cfg(debug_assertions)]
        let review_frame_started = Instant::now();
        if ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::F11)) {
            let fullscreen = ctx.input(|input| input.viewport().fullscreen.unwrap_or(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!fullscreen));
        }
        self.percival.sync(ctx);
        if self.percival.covers_desktop() {
            self.paint_environment(ctx);
            self.forward_wallpaper_input(ctx);
            custom_cursors::paint(self, ctx);
            #[cfg(debug_assertions)]
            self.capture_visual_review(ctx);
            return;
        }
        let actions = crate::shortcuts::dispatch(ctx);
        if !self.desktop_context.active() {
            for action in actions {
                self.execute_shortcut(ctx, action);
            }
        }
        let mut execution = crate::shortcuts::get(ctx);
        if execution.clear_cache {
            self.window_preview_cache.clear();
            execution.clear_cache = false;
            execution.status = Some("Miniaturas eliminadas".into());
            crate::shortcuts::put(ctx, execution.clone());
        }
        self.mbs.begin_frame(ctx);
        self.advance_wallpaper_transition(ctx);
        if self
            .app_drawers
            .advance_motion(ctx.input(|input| input.time))
        {
            ctx.request_repaint();
        }
        self.handle_start_menu_keyboard(ctx);
        self.handle_dropped_wallpaper(ctx);
        crate::wallpapers::poll_gallery(ctx);
        self.sync_wallpaper_selection(ctx);
        self.update_connectivity(ctx, execution.preferences.polling);
        if execution.preferences.polling {
            self.refresh_system_status(ctx);
        } else {
            // User-initiated refreshes still finish with periodic polling off.
            if self.desktop_items_rx.is_some() {
                self.poll_desktop_inventory(ctx, false);
            }
        }
        self.taskbar_visual_cache = self.build_taskbar_visual_items();
        let processes: Vec<(String, usize)> = self
            .running_taskbar_apps
            .iter()
            .map(|app| (app.name.clone(), app.process_count))
            .collect();
        ctx.data_mut(|data| data.insert_temp(egui::Id::new("execution-process-list"), processes));

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(Color32::TRANSPARENT))
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                self.wallpaper_screen_rect = rect;
                let origin = self.wallpaper_origin.clone();
                self.wallpaper_backdrop.sync(ctx, &origin);
                crate::mbs::set_window_backdrop(
                    ctx,
                    self.wallpaper_backdrop
                        .blurred
                        .as_ref()
                        .map(|texture| texture.id()),
                    rect,
                );
                let preferences = settings_app::desktop_preferences(ctx);
                self.taskbar_auto_hide = preferences.taskbar_auto_hide;
                self.taskbar_settings = preferences.taskbar;
                self.system_appearance = preferences.system_appearance;
                #[cfg(debug_assertions)]
                self.prepare_system_visual_review(ctx);
                self.update_percival(rect);
                self.handle_desktop_context_menu(ctx, rect);
                self.paint_desktop_background(ctx, ui, rect);
                self.paint_custom_desktop_grid(ui, rect);
                self.paint_desktop_items(ctx, ui, rect);
                if !self.desktop_view.icons_hidden {
                    self.paint_desktop_app_drawers(ctx, ui, self.desktop_grid_area(rect));
                }
                let settings_preview = self.settings_preview();
                let preferences = settings_app::desktop_preferences(ctx);
                self.taskbar_auto_hide = preferences.taskbar_auto_hide;
                self.taskbar_settings = preferences.taskbar;
                let work_rect = self.native_work_area(rect);
                ctx.data_mut(|d| d.insert_temp(egui::Id::new("mbs-work-area"), work_rect));
                #[cfg(debug_assertions)]
                self.prepare_visual_review(ctx);
                #[cfg(debug_assertions)]
                self.prepare_app_drawer_review(ctx);
                self.paint_app_windows(ctx, work_rect, settings_preview);
                self.update_native_window_focus(ctx);
                let zones = self.visible_window_zones(ctx);
                let mut split_occluders = self.split_control_occluders(ctx);
                if let Some(layout) = self.percival.layout {
                    split_occluders.extend([layout.bar, layout.metrics]);
                }
                crate::mbs::paint_split_control(
                    ctx,
                    work_rect,
                    [zones.first().copied(), zones.get(1).copied()],
                    &split_occluders,
                    self.start_menu_open
                        || self.tray_menu_open
                        || self.wifi_panel_open
                        || self.bluetooth_panel_open
                        || self.notification_panel_open
                        || self.date_panel_open
                        || self.mbs.overlay_active()
                        || ctx.memory(|m| m.any_popup_open()),
                );
                let settings_preferences = settings_app::desktop_preferences(ctx);
                self.taskbar_auto_hide = settings_preferences.taskbar_auto_hide;
                self.taskbar_settings = settings_preferences.taskbar;
                self.system_appearance = settings_preferences.system_appearance;
                self.submenu_alternate_layout = settings_preferences.submenu_alternate_layout;
                self.start_menu_scale = settings_preferences.start_menu_scale;
                self.start_menu_show_search = settings_preferences.start_menu_show_search;
                self.start_menu_show_continue = settings_preferences.start_menu_show_continue;
                self.start_menu_show_places = settings_preferences.start_menu_show_places;
                self.start_menu_show_power = settings_preferences.start_menu_show_power;
                #[cfg(debug_assertions)]
                self.prepare_system_visual_review(ctx);
                self.mbs.paint_workspace_transition(ctx, rect);
                if let Some(action) = self.mbs.paint_overview(ctx, rect) {
                    self.handle_mbs_action(ctx, action);
                }
                let app_covers_desktop = self.app_covers_desktop(ctx, work_rect);
                self.paint_system_overlay(ctx, rect, app_covers_desktop);
                self.paint_app_drawer_overlay(ctx, self.desktop_grid_area(rect));
                self.paint_desktop_drop_choices(ctx, rect);
                self.paint_push_notification_overlay(ctx, rect);
                self.paint_connectivity_notice(ctx, rect);
                self.paint_context_menu(ctx, rect);
                self.paint_percival(ctx);
                self.percival.show_menu(ctx, rect, system_surface_palette(&self.system_appearance));
                self.percival.fade(ctx);
            });
        self.forward_wallpaper_input(ctx);
        settings_app::finish_wallpaper_gallery_frame(ctx);
        custom_cursors::paint(self, ctx);
        let input_active = ctx.input(|input| {
            !input.events.is_empty()
                || input.pointer.any_down()
                || input.smooth_scroll_delta != Vec2::ZERO
        });
        let icons_moving = self
            .desktop_items
            .iter()
            .any(|item| item.visual_pos.distance_sq(item.pos) > 0.04);
        let media_moving = self.music_menu_reveal > 0.01
            && self
                .media_snapshot
                .as_ref()
                .is_some_and(|media| media.is_playing);
        ctx.request_repaint_after(desktop_repaint_interval(
            execution.preferences.fps as u32,
            input_active || self.animations_busy() || icons_moving
                || self.pending_web.is_some() || self.radio_busy(0) || self.radio_busy(1),
            media_moving,
        ));
        #[cfg(debug_assertions)]
        self.capture_visual_review(ctx);
        #[cfg(debug_assertions)]
        self.measure_wallpaper_handoff(ctx);
        #[cfg(debug_assertions)]
        self.record_shell_review_profile(ctx, review_frame_started);
    }
}

impl DesktopApp {
    fn native_work_area(&self, desktop: Rect) -> Rect {
        if self.taskbar_auto_hide {
            return desktop;
        }
        let bar = self.taskbar_rect(desktop, 1.0);
        let gap = if self.taskbar_is_full_bar() && !self.taskbar_settings.floating {
            0.0
        } else {
            8.0
        };
        reserve_taskbar_space(desktop, bar, self.taskbar_settings.edge_position, gap)
    }

    fn advance_wallpaper_transition(&mut self, ctx: &egui::Context) {
        if self.previous_wallpaper.is_none() {
            self.wallpaper_transition = 1.0;
            return;
        }
        let dt = ctx.input(|input| input.unstable_dt).clamp(0.0, 0.05);
        self.wallpaper_transition = (self.wallpaper_transition + dt / 0.42).clamp(0.0, 1.0);
        if self.wallpaper_transition >= 1.0 {
            self.previous_wallpaper = None;
        } else {
            ctx.request_repaint();
        }
    }

    fn handle_mbs_action(&mut self, ctx: &egui::Context, action: crate::mbs::MbsDesktopAction) {
        let crate::mbs::MbsDesktopAction::Activate(owner) = action;
        if let Some(explorer) = self.file_managers.iter().find(|e| e.owner() == owner) {
            let instance = explorer.instance();
            self.focus_explorer(ctx, instance);
        } else if let Some(slot) = self
            .settings_windows
            .iter()
            .find(|slot| settings_app::owner(slot.instance) == owner)
        {
            let instance = slot.instance;
            self.focus_settings(ctx, instance);
        }
    }

    fn paint_system_overlay(
        &mut self,
        ctx: &egui::Context,
        desktop_rect: Rect,
        app_covers_desktop: bool,
    ) {
        let overlay = egui::Area::new(egui::Id::new("desktop-system-overlay"))
            .order(egui::Order::Foreground)
            .fixed_pos(desktop_rect.min)
            .movable(false)
            .fade_in(false)
            .sense(egui::Sense::hover());
        let overlay_layer = overlay.layer();
        overlay.show(ctx, |overlay_ui| {
            overlay_ui.set_clip_rect(desktop_rect);
            self.register_shell_pointer_blockers(overlay_ui, desktop_rect);
            self.paint_taskbar(ctx, overlay_ui, desktop_rect, app_covers_desktop);
            self.paint_start_menu(ctx, overlay_ui, desktop_rect);
        });
        ctx.move_to_top(overlay_layer);
    }

    fn settings_preview(&self) -> settings_app::SettingsPreview {
        let wallpaper = Some(self.wallpaper.clone());
        let taskbar_icons = self
            .taskbar_items
            .iter()
            .filter(|item| item.kind != TaskbarItemKind::Start)
            .filter_map(|item| item.icon.clone())
            .collect();
        settings_app::SettingsPreview {
            wallpaper,
            taskbar_icons,
            wifi_connected: self.wifi_connected,
            overlays: self.desktop_view.overlays,
        }
    }
}
