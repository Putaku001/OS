// Deterministic screenshots of the actual desktop; compiled only in debug builds.
// Example: escritorio_sim --mbs-review=glass --mbs-capture=glass.png

#[derive(Clone)]
struct VisualReviewState {
    mode: String,
    capture: Option<PathBuf>,
    frames: u32,
    screenshot_requested: bool,
}

impl DesktopApp {
    fn record_shell_review_profile(&self, ctx: &egui::Context, started: Instant) {
        let builds = TASKBAR_VISUAL_BUILDS.swap(0, std::sync::atomic::Ordering::Relaxed);
        if !std::env::args().any(|arg| arg == "--mbs-review-profile") {
            return;
        }
        let id = egui::Id::new("shell-review-profile");
        let mut samples = ctx
            .data(|d| d.get_temp::<Vec<(f64, u64)>>(id))
            .unwrap_or_default();
        if samples.len() >= 140 {
            return;
        }
        let measure_id = id.with("measure-start");
        if samples.len() == 40 {
            ctx.data_mut(|d| d.insert_temp(measure_id, Instant::now()));
        }
        samples.push((started.elapsed().as_secs_f64() * 1000.0, builds));
        if samples.len() >= 140 {
            let measured = &samples[40..];
            let mean_ms = measured.iter().map(|s| s.0).sum::<f64>() / measured.len() as f64;
            let mean_builds =
                measured.iter().map(|s| s.1).sum::<u64>() as f64 / measured.len() as f64;
            let wall = ctx
                .data(|d| d.get_temp::<Instant>(measure_id))
                .map(|start| start.elapsed().as_secs_f64())
                .unwrap_or(1.0);
            eprintln!("MBS_SHELL_PROFILE update_ms={mean_ms:.4} visual_builds_per_frame={mean_builds:.2} observed_fps={:.2} samples={}", measured.len() as f64 / wall, measured.len());
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        ctx.data_mut(|d| d.insert_temp(id, samples));
        if !std::env::args().any(|arg| arg == "--mbs-review-profile-idle") {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
    }

    fn prepare_system_review_data(&mut self, ctx: &egui::Context) {
        // Explicit debug fixtures, never data shown by an ordinary launch.
        self.background_apps = (0..7)
            .map(|index| BackgroundApp {
                name: match index {
                    0 => "NVIDIA".into(),
                    1 => "Revisión · aplicación en segundo plano".into(),
                    2 => "RazerAppEngine".into(),
                    _ => format!("Revisión · aplicación {}", index + 1),
                },
                process_name: "escritorio_sim".into(),
                process_count: index + 1,
                icon: None,
            })
            .collect();
        self.battery = system_icons::Battery::preview();
        self.brightness = 0.58;
        self.volume = 0.52;
        self.connectivity.review = true;
        self.wifi_connected = true;
        self.wifi_icon = system_icons::Wifi::Connected(3);
        self.quick_toggles = [true, true, false, true, false, false, false, false];
        self.wifi_networks = (0..7)
            .map(|index| WifiNetworkData {
                saved: index < 3,
                ssid: if index == 0 {
                    "Revisión · red conectada".into()
                } else {
                    format!("Revisión · red disponible {index}")
                },
                signal: 88 - index as u8 * 7,
                security: "WPA2".into(),
                connected: index == 0,
            })
            .collect();
        self.bluetooth_devices = (0..8)
            .map(|index| BluetoothDeviceData {
                id: format!("review-{index}"),
                paired: index < 2,
                name: if index == 1 {
                    "Revisión · dispositivo con nombre largo para comprobar el ancho".into()
                } else {
                    format!("Revisión · dispositivo {}", index + 1)
                },
                connected: index == 0,
                kind: if index == 0 {
                    BluetoothDeviceKind::Audio
                } else {
                    BluetoothDeviceKind::Other
                },
            })
            .collect();
        let scroll = std::env::args()
            .find_map(|arg| {
                arg.strip_prefix("--mbs-review-list-scroll=")?
                    .parse::<f32>()
                    .ok()
            })
            .unwrap_or(0.0);
        self.background_apps_scroll = scroll;
        self.wifi_scroll = scroll;
        self.bluetooth_scroll = scroll;
        let notification = SystemNotification {
            id: 0x4d4253,
            created: chrono::Utc::now().timestamp() * 10_000_000 + 116_444_736_000_000_000,
            app_name: "Prueba de notificación".into(),
            message:
                "スクリーンショットを保存しました - Captura guardada · 日本語 · 한글 · canción 🎵"
                    .into(),
            target: NotificationTarget::default(),
            icon: None,
        };
        self.notifications = vec![notification.clone()];
        self.push_notification = std::env::args()
            .any(|arg| {
                matches!(
                    arg.as_str(),
                    "--mbs-review-notification=open" | "--mbs-review-notification=closed"
                )
            })
            .then(|| PushNotification {
                id: notification.id,
                created: notification.created,
                app_name: notification.app_name,
                message: notification.message,
                target: notification.target,
                icon: notification.icon,
                born_at: Instant::now(),
                reveal: 1.0,
                pill: 1.0,
                expanded: 1.0,
                expanded_open: true,
                closing: false,
            });
        if let Some(kind) = std::env::args()
            .find_map(|arg| arg.strip_prefix("--mbs-review-music=").map(str::to_owned))
            .or_else(|| {
                std::env::args()
                    .any(|arg| arg == "--mbs-review-shelf")
                    .then(|| "native".to_owned())
            })
        {
            let (source_kind, source, source_id) = match kind.as_str() {
                "spotify" => (MediaSourceKind::Spotify, "Spotify", "Spotify.exe"),
                "youtube" => (
                    MediaSourceKind::YouTubeMusic,
                    "YouTube Music",
                    "YouTubeMusic",
                ),
                _ => (
                    MediaSourceKind::Native,
                    "Música local",
                    "Microsoft.ZuneMusic",
                ),
            };
            self.media_snapshot = Some(MediaSnapshot {
                title: "Prueba Unicode · 音楽 · canción".into(),
                source: source.into(),
                source_id: source_id.into(),
                source_kind,
                #[cfg(windows)]
                session: None,
                position: 35 * 10_000_000,
                start: 0,
                end: 180 * 10_000_000,
                is_playing: false,
                thumbnail: None,
            });
        }
        if std::env::args().any(|arg| arg == "--mbs-review-shelf") {
            let usable = self.desktop_grid_area(ctx.screen_rect());
            let mut occupied = Vec::new();
            let grouped = std::env::args().any(|arg| arg == "--mbs-review-desktop-layout");
            let shortcut_icons = self
                .taskbar_items
                .iter()
                .filter(|item| item.kind == TaskbarItemKind::Shortcut)
                .filter_map(|item| item.icon.clone())
                .collect::<Vec<_>>();
            if grouped {
                self.desktop_layout.preferred.clear();
                self.desktop_layout.dirty = false;
            }
            self.desktop_items = (0..16)
                .map(|index| {
                    let path = PathBuf::from(format!("__mbs_review__/{index}"));
                    let key = path.to_string_lossy().to_string();
                    let folder = !grouped || index < 8;
                    let pos = if grouped {
                        let group_index = index % 8;
                        let cell = DesktopCell {
                            col: if folder { 0 } else { 4 } + group_index / 4,
                            row: group_index % 4,
                        };
                        self.desktop_layout.preferred.insert(key.clone(), cell);
                        desktop_grid_cell_position(cell.col, cell.row, usable)
                    } else {
                        desktop_grid_position(index, usable, &occupied)
                    };
                    occupied.push(pos);
                    DesktopItem {
                        key,
                        name: if grouped {
                            format!(
                                "{} {:02}",
                                if folder { "Carpeta" } else { "Acceso" },
                                index % 8 + 1
                            )
                        } else {
                            format!("Revisión {:02}", index + 1)
                        },
                        launch_path: path.clone(),
                        path,
                        is_dir: folder,
                        icon: (!folder && !shortcut_icons.is_empty())
                            .then(|| shortcut_icons[index % shortcut_icons.len()].clone()),
                        pos,
                        visual_pos: pos,
                    }
                })
                .collect();
            self.reflow_desktop_items(usable);
            for item in &mut self.desktop_items {
                item.visual_pos = item.pos;
            }
        }
        if std::env::args().any(|arg| arg == "--mbs-review-app-icons") {
            // Read actual app artwork without changing files or the user's
            // saved arrangement. Only an explicit isolated capture uses this.
            if let Some(items) = platform::desktop_items() {
                let mut items = items
                    .into_iter()
                    .filter(|item| !item.is_dir)
                    .collect::<Vec<_>>();
                items.sort_by_key(|item| {
                    let name = item.name.to_ascii_lowercase();
                    let priority = if name.contains("brave") {
                        0
                    } else if name.contains("chrome") {
                        1
                    } else if name.contains("edge") {
                        2
                    } else if name.contains("virtual") {
                        3
                    } else {
                        4
                    };
                    (priority, name)
                });
                items.truncate(15);
                self.desktop_layout.preferred.clear();
                self.desktop_layout.dirty = false;
                self.receive_desktop_items(ctx, items);
                self.desktop_items_rx = None;
                self.last_desktop_items_refresh = Instant::now();
            }
        }
        // No actual notification, player or app is activated by a fixture.
        if std::env::args().any(|arg| arg == "--mbs-review-many-apps") {
            self.running_taskbar_apps = (0..24)
                .map(|index| RunningTaskbarApp {
                    name: format!("Revisión app {}", index + 1),
                    process_name: format!("review-app-{index}"),
                    process_count: 1,
                    window_titles: vec![format!("Revisión ventana {}", index + 1)],
                    icon: None,
                })
                .collect();
        }
        let _ = ctx;
    }

    fn prepare_system_visual_review(&mut self, ctx: &egui::Context) {
        if std::env::args().any(|arg| arg == "--mbs-review=music-live") {
            self.taskbar_auto_hide = false;
            self.system_tray_reveal = 1.0;
            self.taskbar_reveal = 1.0;
            self.music_menu_reveal = 1.0;
            return;
        }
        let active = ctx
            .data(|data| {
                data.get_temp::<VisualReviewState>(egui::Id::new("mbs-visual-review-state"))
            })
            .is_some_and(|state| matches!(state.mode.as_str(), "system" | "layers"));
        if !active {
            return;
        }
        if std::env::args().any(|arg| arg == "--mbs-review=layers") {
            // Raise after both Areas have been registered so this fixture proves
            // a floating app in front of the snapped window, as in normal use.
            self.focus_explorer(ctx, 0);
        }
        let submenu = std::env::args()
            .find_map(|arg| arg.strip_prefix("--mbs-review-submenu=").map(str::to_owned));
        let notice = std::env::args().find_map(|arg| {
            arg.strip_prefix("--mbs-review-notification=")
                .map(str::to_owned)
        });
        let music = std::env::args().any(|arg| arg.starts_with("--mbs-review-music="));
        let tray_page = std::env::args().find_map(|arg| {
            arg.strip_prefix("--mbs-review-tray-page=")
                .map(str::to_owned)
        });
        self.tray_menu_open = submenu.is_some();
        self.tray_menu_reveal = if submenu.is_some() { 1.0 } else { 0.0 };
        self.submenu_alternate_layout = submenu.as_deref() == Some("detailed");
        self.detailed_connectivity_expanded = std::env::args()
            .any(|arg| arg == "--mbs-review-connectivity")
            .then_some(0);
        self.detailed_connectivity_reveal = if self.detailed_connectivity_expanded.is_some() {
            1.0
        } else {
            0.0
        };
        self.quick_settings_expanded = tray_page.as_deref() == Some("quick");
        self.quick_settings_reveal = if self.quick_settings_expanded {
            1.0
        } else {
            0.0
        };
        self.background_apps_expanded = tray_page.as_deref() == Some("apps");
        self.background_apps_reveal = if self.background_apps_expanded {
            1.0
        } else {
            0.0
        };
        self.wifi_panel_open = tray_page.as_deref() == Some("wifi-panel");
        self.wifi_panel_reveal = if self.wifi_panel_open { 1.0 } else { 0.0 };
        self.bluetooth_panel_open = tray_page.as_deref() == Some("bluetooth");
        self.bluetooth_panel_reveal = if self.bluetooth_panel_open { 1.0 } else { 0.0 };
        if std::env::args().any(|arg| arg == "--mbs-review-radios-off") {
            self.quick_toggles[..2].fill(false);
            self.wifi_icon = system_icons::Wifi::Off;
            self.wifi_connected = false;
            self.wifi_networks.clear();
            self.bluetooth_devices.clear();
        }
        if tray_page.as_deref() == Some("wifi-detail") {
            self.wifi_panel_open = true;
            self.wifi_panel_reveal = 1.0;
            self.wifi_detail_ssid = self.wifi_networks.get(1).map(|n| n.ssid.clone());
            self.wifi_detail_reveal = 1.0;
        }
        if tray_page.as_deref() == Some("bt") {
            self.detailed_connectivity_page = 1;
            self.detailed_connectivity_expanded = Some(1);
            self.detailed_connectivity_reveal = 1.0;
        }
        if tray_page.as_deref() == Some("wifi") {
            self.detailed_connectivity_expanded = Some(0);
            self.detailed_connectivity_reveal = 1.0;
        }
        self.notification_panel_open = notice.as_deref() == Some("center");
        self.notification_panel_reveal = if self.notification_panel_open {
            1.0
        } else {
            0.0
        };
        self.system_tray_reveal = 1.0;
        self.taskbar_reveal = 1.0;
        if std::env::args().any(|arg| arg == "--mbs-review-shelf") {
            self.taskbar_auto_hide = false;
            self.assistant_tray_reveal = 1.0;
        }
        if std::env::args().any(|arg| arg == "--mbs-review-start-menu") {
            self.start_menu_open = true;
            self.start_menu_reveal = 1.0;
            self.start_menu_focus_search = false;
        }
        self.music_menu_reveal = if music { 1.0 } else { 0.0 };
        if music {
            self.taskbar_auto_hide = false;
        }
        if let Some(push) = &mut self.push_notification {
            push.reveal = if matches!(notice.as_deref(), Some("open" | "closed")) {
                1.0
            } else {
                0.0
            };
            push.pill = 1.0;
            push.expanded_open = notice.as_deref() == Some("open");
            push.expanded = if push.expanded_open { 1.0 } else { 0.0 };
            push.born_at = Instant::now() - Duration::from_secs(2);
        }
        self.notification_access_allowed = Some(true);
        self.last_notification_refresh = Instant::now();
        self.notifications_rx = None;
        self.last_background_apps_refresh = Instant::now();
        self.background_apps_rx = None;
        self.last_media_refresh = Instant::now();
        self.media_refresh_rx = None;
        self.last_battery_refresh = Instant::now();
        self.battery_rx = None;
        self.last_wifi_refresh = Instant::now();
        self.wifi_refresh_rx = None;
        self.last_bluetooth_refresh = Instant::now();
        self.bluetooth_refresh_rx = None;
        self.last_running_taskbar_refresh = Instant::now();
        self.running_taskbar_apps_rx = None;
        if std::env::args().any(|arg| arg == "--mbs-review-shelf") {
            self.last_desktop_items_refresh = Instant::now();
            self.desktop_items_rx = None;
        }
        if std::env::args().any(|arg| arg == "--mbs-review-pale-accent") {
            self.system_appearance.accent = Color32::from_rgb(229, 237, 148);
        }
        if let Some(material) = std::env::args().find_map(|arg| {
            arg.strip_prefix("--mbs-review-material=")
                .map(str::to_owned)
        }) {
            self.system_appearance.surface_mode = match material.as_str() {
                "solid" => settings_app::SettingsSurfaceMode::Solid,
                "diffuse" => settings_app::SettingsSurfaceMode::Diffuse,
                _ => settings_app::SettingsSurfaceMode::Glass,
            };
        }
        if let Some(edge) = std::env::args()
            .find_map(|arg| arg.strip_prefix("--mbs-review-edge=").map(str::to_owned))
        {
            self.taskbar_settings.edge_position = match edge.as_str() {
                "left" => settings_app::TaskbarEdgePosition::Left,
                "right" => settings_app::TaskbarEdgePosition::Right,
                "top" => settings_app::TaskbarEdgePosition::Top,
                _ => settings_app::TaskbarEdgePosition::Bottom,
            };
        }
        if let Some(mode) = std::env::args().find_map(|arg| {
            arg.strip_prefix("--mbs-review-bar-mode=")
                .map(str::to_owned)
        }) {
            self.taskbar_settings.mode = match mode.as_str() {
                "full" => settings_app::TaskbarMode::FullBar,
                "bubbles" => settings_app::TaskbarMode::Bubbles,
                _ => settings_app::TaskbarMode::Pills,
            };
        }
        if std::env::args().any(|arg| arg == "--mbs-review-bar-large") {
            self.taskbar_settings.size = 130.0;
        }
    }

    fn prepare_visual_review(&mut self, ctx: &egui::Context) {
        let configured_id = egui::Id::new("mbs-visual-review-configured");
        if ctx
            .data(|data| data.get_temp::<bool>(configured_id))
            .unwrap_or(false)
        {
            return;
        }
        ctx.data_mut(|data| data.insert_temp(configured_id, true));
        let Some(mode) =
            std::env::args().find_map(|arg| arg.strip_prefix("--mbs-review=").map(str::to_owned))
        else {
            return;
        };
        if !matches!(
            mode.as_str(),
            "native"
                | "glass"
                | "narrow"
                | "quarters"
                | "dark"
                | "overlap"
                | "system"
                | "layers"
                | "music-live"
                | "wallpaper-gallery"
        ) {
            eprintln!("Modo de revisión MBS desconocido: {mode}");
            return;
        }
        let capture =
            std::env::args().find_map(|arg| arg.strip_prefix("--mbs-capture=").map(PathBuf::from));
        let appearance = crate::mbs::MbsAppearance {
            style: if matches!(
                mode.as_str(),
                "glass" | "overlap" | "system" | "layers" | "wallpaper-gallery"
            ) {
                crate::mbs::MbsStyle::Glass
            } else {
                crate::mbs::MbsStyle::Native
            },
            ..Default::default()
        };
        // Deliberately bypass the persistent setter: review never alters local preferences.
        if !std::env::args().any(|arg| arg == "--mbs-review-use-saved-appearance") {
            ctx.data_mut(|data| {
                data.insert_temp(egui::Id::new("mbs-window-appearance"), appearance);
            });
        }

        if mode == "layers" {
            self.prepare_system_review_data(ctx);
        }
        if mode == "wallpaper-gallery" {
            let dark = std::env::args().any(|arg| arg == "--mbs-review-settings-dark");
            self.focus_settings(ctx, 0);
            let work = self.native_work_area(ctx.screen_rect());
            let rect = work.shrink2(vec2(16.0, 16.0));
            settings_app::prepare_floating_visual_review(ctx, 0, rect.min, rect.size(), dark);
            settings_app::open_wallpaper_page(ctx, 0);
            let paths = std::env::args()
                .filter_map(|arg| {
                    arg.strip_prefix("--mbs-review-wallpaper-path=")
                        .map(PathBuf::from)
                })
                .collect::<Vec<_>>();
            if !paths.is_empty()
                && std::env::var_os("MBS_CONFIG_DIR")
                    .filter(|value| !value.is_empty())
                    .is_none()
            {
                eprintln!("La importación de revisión necesita MBS_CONFIG_DIR aislado.");
            } else {
                for path in paths {
                    if let Err(error) = crate::wallpapers::add_from_gallery(ctx, &path) {
                        eprintln!(
                            "No se pudo agregar el fondo de revisión {}: {error}",
                            path.display()
                        );
                        ctx.data_mut(|data| {
                            data.insert_temp(egui::Id::new("wallpaper-gallery-error"), error)
                        });
                    }
                }
            }
            ctx.data_mut(|data| {
                data.insert_temp(
                    egui::Id::new("mbs-visual-review-state"),
                    VisualReviewState {
                        mode,
                        capture,
                        frames: 0,
                        screenshot_requested: false,
                    },
                )
            });
            ctx.request_repaint();
            return;
        }
        if matches!(mode.as_str(), "system" | "music-live") {
            let dark = std::env::args().any(|arg| arg == "--mbs-review-settings-dark");
            let page = std::env::args().find_map(|arg| arg.strip_prefix("--mbs-review-page=").map(str::to_owned));
            settings_app::prepare_visual_review(ctx, 0, crate::mbs::MbsZone::Right, dark, page.as_deref() == Some("mbs"));
            if mode == "system" {
                self.prepare_system_review_data(ctx);
                if matches!(page.as_deref(), Some("desktop" | "desktop-detail" | "mbs")) {
                    self.focus_settings(ctx, 0);
                }
            }
            ctx.data_mut(|data| {
                data.insert_temp(
                    egui::Id::new("mbs-visual-review-state"),
                    VisualReviewState {
                        mode,
                        capture,
                        frames: 0,
                        screenshot_requested: false,
                    },
                );
            });
            return;
        }
        self.focus_explorer(ctx, 0);
        self.focus_settings(ctx, 0);
        let settings_dark =
            mode == "dark" || std::env::args().any(|arg| arg == "--mbs-review-settings-dark");
        let mut explorer_zones = Vec::new();
        if mode == "layers" {
            let screen = ctx.screen_rect();
            settings_app::prepare_visual_review(
                ctx,
                0,
                crate::mbs::MbsZone::Left,
                settings_dark,
                false,
            );
            self.file_managers[0].prepare_floating_visual_review(
                screen.min + vec2(screen.width() * 0.29, screen.height() * 0.13),
                vec2(screen.width() * 0.64, screen.height() * 0.70),
            );
        } else if mode == "overlap" {
            self.taskbar_reveal = 1.0;
            self.taskbar_preview_reveal = 1.0;
            self.file_managers[0]
                .prepare_floating_visual_review(pos2(40.0, 32.0), vec2(900.0, 620.0));
            settings_app::prepare_floating_visual_review(
                ctx,
                0,
                pos2(430.0, 190.0),
                vec2(800.0, 540.0),
                settings_dark,
            );
        } else if mode == "quarters" {
            self.new_explorer_window(ctx, None);
            self.new_settings_window(ctx);
            explorer_zones.push((
                crate::mbs::instance_owner("explorer", 0),
                crate::mbs::MbsZone::TopLeft,
            ));
            explorer_zones.push((
                crate::mbs::instance_owner("explorer", 1),
                crate::mbs::MbsZone::BottomRight,
            ));
            settings_app::prepare_visual_review(
                ctx,
                0,
                crate::mbs::MbsZone::TopRight,
                settings_dark,
                false,
            );
            settings_app::prepare_visual_review(
                ctx,
                1,
                crate::mbs::MbsZone::BottomLeft,
                settings_dark,
                false,
            );
        } else {
            explorer_zones.push((
                crate::mbs::instance_owner("explorer", 0),
                crate::mbs::MbsZone::Left,
            ));
            settings_app::prepare_visual_review(
                ctx,
                0,
                if std::env::args().any(|arg| arg == "--mbs-review-full-settings") {
                    crate::mbs::MbsZone::Top
                } else {
                    crate::mbs::MbsZone::Right
                },
                settings_dark,
                true,
            );
        }
        // Use the same pending-zone path as normal MBS rearrangements.
        let is_layer_review = mode == "layers";
        ctx.data_mut(|data| {
            data.insert_temp(egui::Id::new("mbs-zone-reassignments"), explorer_zones);
            data.insert_temp(
                egui::Id::new("mbs-visual-review-state"),
                VisualReviewState {
                    mode,
                    capture,
                    frames: 0,
                    screenshot_requested: false,
                },
            );
        });
        if is_layer_review {
            self.focus_explorer(ctx, 0);
        } else {
            self.focus_settings(ctx, 0);
        }
        ctx.request_repaint();
    }

    fn capture_visual_review(&self, ctx: &egui::Context) {
        let state_id = egui::Id::new("mbs-visual-review-state");
        let Some(mut state) = ctx.data(|data| data.get_temp::<VisualReviewState>(state_id)) else {
            return;
        };
        let Some(path) = state.capture.as_ref() else {
            return;
        };
        if state.screenshot_requested {
            let screenshot = ctx.input(|input| {
                input.events.iter().find_map(|event| {
                    if let egui::Event::Screenshot { image, .. } = event {
                        Some(image.clone())
                    } else {
                        None
                    }
                })
            });
            if let Some(screenshot) = screenshot {
                let save = || -> Result<(), String> {
                    if let Some(parent) = path
                        .parent()
                        .filter(|parent| !parent.as_os_str().is_empty())
                    {
                        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
                    }
                    let pixels = screenshot
                        .pixels
                        .iter()
                        .flat_map(Color32::to_srgba_unmultiplied)
                        .collect::<Vec<_>>();
                    image::save_buffer(
                        path,
                        &pixels,
                        screenshot.size[0] as u32,
                        screenshot.size[1] as u32,
                        image::ColorType::Rgba8,
                    )
                    .map_err(|error| error.to_string())
                };
                match save() {
                    Ok(()) => eprintln!("Captura MBS {} guardada: {}", state.mode, path.display()),
                    Err(error) => eprintln!(
                        "No se pudo guardar la captura MBS {}: {error}",
                        path.display()
                    ),
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
        } else {
            state.frames += 1;
            if state.mode == "music-live" && self.media_snapshot.is_none() {
                if state.frames >= 240 {
                    eprintln!("Live music capture failed: no identified Windows session");
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    return;
                }
                ctx.data_mut(|data| data.insert_temp(state_id, state));
                ctx.request_repaint_after(Duration::from_millis(35));
                return;
            }
            let backdrop_ready = !matches!(
                state.mode.as_str(),
                "glass" | "overlap" | "system" | "layers" | "wallpaper-gallery"
            ) || self.wallpaper_backdrop.blurred.is_some();
            let minimum_frames =
                if std::env::args().any(|arg| arg.starts_with("--mbs-review-radial=")) {
                    140
                } else if state.mode == "wallpaper-gallery" {
                    100
                } else {
                    35
                };
            let posters_ready = state.mode != "wallpaper-gallery"
                || settings_app::wallpaper_gallery_posters_ready(ctx)
                || state.frames >= 1200;
            if state.frames >= minimum_frames
                && (backdrop_ready || state.frames >= 180)
                && posters_ready
            {
                // egui 0.29 uses the unit variant; the reply arrives as Event::Screenshot.
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
                state.screenshot_requested = true;
            }
        }
        ctx.data_mut(|data| data.insert_temp(state_id, state));
        ctx.request_repaint_after(Duration::from_millis(35));
    }
}
