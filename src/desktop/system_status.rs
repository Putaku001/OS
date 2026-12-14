impl DesktopApp {
    fn poll_desktop_inventory(&mut self, ctx: &egui::Context, defer_heavy_refresh: bool) {
        if !ENABLE_WINDOWS_DESKTOP_ITEMS {
            self.desktop_items_rx = None;
            self.desktop_items.clear();
            self.selected_desktop_items.clear();
            self.desktop_drag = None;
            self.marquee_start = None;
            self.marquee_current = None;
        } else if !defer_heavy_refresh && self.desktop_drag.is_none() {
            if let Some(receiver) = &self.desktop_items_rx {
                match receiver.try_recv() {
                    Ok(Some(items)) => {
                        self.receive_desktop_items(ctx, items);
                        self.desktop_items_rx = None;
                    }
                    Ok(None) => self.desktop_items_rx = None,
                    Err(TryRecvError::Disconnected) => self.desktop_items_rx = None,
                    Err(TryRecvError::Empty) => {}
                }
            }
        }
        if ENABLE_WINDOWS_DESKTOP_ITEMS
            && !defer_heavy_refresh
            && self.desktop_drag.is_none()
            && self.desktop_items_rx.is_none()
            && self.last_desktop_items_refresh.elapsed() >= Duration::from_secs(5)
        {
            self.refresh_desktop_inventory();
        }
    }

    fn refresh_desktop_inventory(&mut self) {
        let (sender, receiver) = mpsc::channel();
        self.desktop_items_rx = Some(receiver);
        self.last_desktop_items_refresh = Instant::now();
        thread::spawn(move || {
            let _ = sender.send(platform::desktop_items());
        });
    }

    fn refresh_system_status(&mut self, ctx: &egui::Context) {
        let defer_heavy_refresh = self.animations_busy();
        self.poll_desktop_inventory(ctx, defer_heavy_refresh);

        if !defer_heavy_refresh {
            if let Some(receiver) = &self.notifications_rx {
                match receiver.try_recv() {
                    Ok(poll) => {
                        self.notification_access_allowed = Some(poll.access_allowed);
                        let incoming_ids =
                            poll.items.iter().map(|item| item.id).collect::<Vec<_>>();
                        let new_push_id =
                            if self.notifications_seen_ready && !self.notifications_dnd {
                                poll.items
                                    .iter()
                                    .find(|item| {
                                        !self.seen_notification_ids.contains(&item.id)
                                            && !self.dismissed_notification_ids.contains(&item.id)
                                    })
                                    .map(|item| item.id)
                            } else {
                                None
                            };
                        self.seen_notification_ids.extend(incoming_ids);
                        if !self.notifications_seen_ready {
                            self.notifications_seen_ready = true;
                        }

                        let changed =
                            poll.items.len() != self.notifications.len()
                                || poll.items.iter().zip(&self.notifications).any(
                                    |(next, current)| {
                                        next.id != current.id
                                            || next.app_name != current.app_name
                                            || next.message != current.message
                                            || next.target != current.target
                                    },
                                );
                        if changed {
                            let notifications = poll
                                .items
                                .into_iter()
                                .filter(|item| !self.dismissed_notification_ids.contains(&item.id))
                                .map(|item| SystemNotification {
                                    id: item.id,
                                    created: item.created,
                                    app_name: item.app_name,
                                    message: item.message,
                                    target: item.target,
                                    icon: item.icon.map(|image| {
                                        ctx.load_texture(
                                            format!("notification-icon-{}", item.id),
                                            image,
                                            TextureOptions::LINEAR,
                                        )
                                    }),
                                })
                                .collect::<Vec<_>>();
                            if let Some(push_id) = new_push_id {
                                if let Some(notification) = notifications
                                    .iter()
                                    .find(|item| item.id == push_id)
                                    .cloned()
                                {
                                    self.last_bell = Some(Instant::now());
                                    self.push_notification = Some(PushNotification {
                                        id: notification.id,
                                        created: notification.created,
                                        app_name: notification.app_name,
                                        message: notification.message,
                                        target: notification.target,
                                        icon: notification.icon,
                                        born_at: Instant::now(),
                                        reveal: 0.0,
                                        pill: 0.0,
                                        expanded: 0.0,
                                        expanded_open: false,
                                        closing: false,
                                    });
                                }
                            }
                            self.notifications = notifications;
                        }
                        self.notifications_rx = None;
                    }
                    Err(TryRecvError::Disconnected) => self.notifications_rx = None,
                    Err(TryRecvError::Empty) => {}
                }
            }
        }
        if !defer_heavy_refresh
            && self.notifications_rx.is_none()
            && self.last_notification_refresh.elapsed() >= Duration::from_secs(2)
        {
            let (sender, receiver) = mpsc::channel();
            self.notifications_rx = Some(receiver);
            self.last_notification_refresh = Instant::now();
            thread::spawn(move || {
                let _ = sender.send(platform::system_notifications());
            });
        }

        if let Some(receiver) = &self.battery_rx {
            match receiver.try_recv() {
                Ok(status) => {
                    self.battery = status.unwrap_or_default();
                    self.battery_rx = None;
                }
                Err(TryRecvError::Disconnected) => self.battery_rx = None,
                Err(TryRecvError::Empty) => {}
            }
        }
        if self.battery_rx.is_none()
            && self.last_battery_refresh.elapsed() >= Duration::from_secs(10)
        {
            let (sender, receiver) = mpsc::channel();
            self.battery_rx = Some(receiver);
            self.last_battery_refresh = Instant::now();
            thread::spawn(move || {
                let _ = sender.send(platform::battery_status());
            });
        }

        if let Some(receiver) = &self.music_process_rx {
            match receiver.try_recv() {
                Ok(music) => {
                    self.running_music = music;
                    self.music_process_rx = None;
                }
                Err(TryRecvError::Disconnected) => self.music_process_rx = None,
                Err(TryRecvError::Empty) => {}
            }
        }
        if self.music_process_rx.is_none()
            && self.last_music_refresh.elapsed() >= Duration::from_secs(2)
        {
            let (sender, receiver) = mpsc::channel();
            self.music_process_rx = Some(receiver);
            self.last_music_refresh = Instant::now();
            thread::spawn(move || {
                let _ = sender.send(platform::running_music_app());
            });
        }

        if !defer_heavy_refresh {
            if let Some(receiver) = &self.taskbar_signature_rx {
                match receiver.try_recv() {
                    Ok(refresh) => {
                        if let Some(refresh) = refresh {
                            let (taskbar_items, pinned_music_item) =
                                load_taskbar_items(ctx, refresh.shortcuts);
                            self.taskbar_items = taskbar_items;
                            self.pinned_music_item = pinned_music_item;
                            self.press_levels = vec![0.0; self.taskbar_items.len()];
                            self.hover_levels = vec![0.0; self.taskbar_items.len()];
                            self.taskbar_signature = refresh.signature;
                        }
                        self.taskbar_signature_rx = None;
                    }
                    Err(TryRecvError::Disconnected) => self.taskbar_signature_rx = None,
                    Err(TryRecvError::Empty) => {}
                }
            }
        }
        if !defer_heavy_refresh
            && self.taskbar_signature_rx.is_none()
            && self.last_taskbar_refresh.elapsed() >= Duration::from_secs(3)
        {
            let (sender, receiver) = mpsc::channel();
            self.taskbar_signature_rx = Some(receiver);
            self.last_taskbar_refresh = Instant::now();
            let previous = self.taskbar_signature.clone();
            thread::spawn(move || {
                let signature = platform::taskbar_signature();
                // Resolving Windows shortcuts can involve the network. Keep
                // shell calls and icon extraction off the desktop event loop.
                let refresh = (signature != previous).then(|| TaskbarRefresh {
                    signature,
                    shortcuts: platform::taskbar_shortcuts(),
                });
                let _ = sender.send(refresh);
            });
        }

        if !defer_heavy_refresh {
            if let Some(receiver) = &self.running_taskbar_apps_rx {
                match receiver.try_recv() {
                    Ok(apps) => {
                        let changed = apps.len() != self.running_taskbar_apps.len()
                            || apps.iter().zip(&self.running_taskbar_apps).any(
                                |(next, current)| {
                                    next.process_name != current.process_name
                                        || next.name != current.name
                                        || next.process_count != current.process_count
                                        || next.window_titles != current.window_titles
                                },
                            );
                        if changed {
                            self.running_taskbar_apps = apps
                                .into_iter()
                                .enumerate()
                                .map(|(index, app)| RunningTaskbarApp {
                                    name: app.name,
                                    process_name: app.process_name,
                                    process_count: app.process_count,
                                    window_titles: app.window_titles,
                                    icon: app.icon.map(|image| {
                                        ctx.load_texture(
                                            format!("running-taskbar-icon-{index}"),
                                            image,
                                            TextureOptions::LINEAR,
                                        )
                                    }),
                                })
                                .collect();
                        }
                        self.running_taskbar_apps_rx = None;
                    }
                    Err(TryRecvError::Disconnected) => self.running_taskbar_apps_rx = None,
                    Err(TryRecvError::Empty) => {}
                }
            }
        }
        if !defer_heavy_refresh
            && self.running_taskbar_apps_rx.is_none()
            && self.last_running_taskbar_refresh.elapsed() >= Duration::from_secs(2)
        {
            let (sender, receiver) = mpsc::channel();
            self.running_taskbar_apps_rx = Some(receiver);
            self.last_running_taskbar_refresh = Instant::now();
            thread::spawn(move || {
                let _ = sender.send(platform::running_taskbar_apps());
            });
        }

        if !defer_heavy_refresh {
            if let Some(receiver) = &self.background_apps_rx {
                match receiver.try_recv() {
                    Ok(apps) => {
                        let changed = apps.len() != self.background_apps.len()
                            || apps
                                .iter()
                                .zip(&self.background_apps)
                                .any(|(next, current)| {
                                    next.process_name != current.process_name
                                        || next.name != current.name
                                        || next.process_count != current.process_count
                                });
                        if changed {
                            self.background_apps = apps
                                .into_iter()
                                .enumerate()
                                .map(|(index, app)| BackgroundApp {
                                    name: app.name,
                                    process_name: app.process_name,
                                    process_count: app.process_count,
                                    icon: app.icon.map(|image| {
                                        ctx.load_texture(
                                            format!("background-app-icon-{index}"),
                                            image,
                                            TextureOptions::LINEAR,
                                        )
                                    }),
                                })
                                .collect();
                        }
                        self.background_apps_rx = None;
                    }
                    Err(TryRecvError::Disconnected) => self.background_apps_rx = None,
                    Err(TryRecvError::Empty) => {}
                }
            }
        }
        if !defer_heavy_refresh
            && self.background_apps_rx.is_none()
            && self.last_background_apps_refresh.elapsed() >= Duration::from_secs(6)
        {
            let (sender, receiver) = mpsc::channel();
            self.background_apps_rx = Some(receiver);
            self.last_background_apps_refresh = Instant::now();
            thread::spawn(move || {
                let _ = sender.send(platform::background_apps());
            });
        }

        self.receive_media_snapshot(ctx);
        let media_refresh_interval = if Instant::now() < self.media_fast_refresh_until {
            Duration::from_millis(180)
        } else {
            Duration::from_millis(900)
        };
        if self.media_refresh_rx.is_none()
            && self.last_media_refresh.elapsed() >= media_refresh_interval
        {
            let (sender, receiver) = mpsc::channel();
            self.media_refresh_rx = Some(receiver);
            self.last_media_refresh = Instant::now();
            thread::spawn(move || {
                let _ = sender.send(platform::media_snapshot());
            });
        }
    }

    fn receive_media_snapshot(&mut self, ctx: &egui::Context) {
        let result = match self.media_refresh_rx.as_ref().map(Receiver::try_recv) {
            Some(Ok(snapshot)) => Some(snapshot),
            Some(Err(TryRecvError::Disconnected)) => Some(None),
            Some(Err(TryRecvError::Empty)) | None => None,
        };
        let Some(mut snapshot) = result else {
            return;
        };

        self.media_refresh_rx = None;
        let previous_media = self.media_snapshot.as_ref();
        let next_media = snapshot.as_ref();
        let track_changed = previous_media.map(|media| media.title.as_str())
            != next_media.map(|media| media.title.as_str())
            || previous_media.map(|media| media.source.as_str())
                != next_media.map(|media| media.source.as_str())
            || previous_media.map(|media| media.source_id.as_str())
                != next_media.map(|media| media.source_id.as_str())
            || previous_media.map(|media| media.end) != next_media.map(|media| media.end);

        if !track_changed {
            let visible_position = self.current_media_position();
            if let Some(next) = snapshot.as_mut().filter(|media| media.is_playing) {
                let incoming = next.position;
                if incoming < visible_position {
                    next.position = visible_position.clamp(next.start, next.end.max(next.start));
                }
            }
        }

        let next_media = snapshot.as_ref();
        let next_track_key = next_media.map(media_track_key);
        let art_is_current = self.media_art_track.as_ref() == next_track_key.as_ref();
        if track_changed {
            self.music_seek_preview = None;
            self.media_fast_refresh_until = Instant::now() + Duration::from_secs(4);
        }
        if let Some((track_key, bytes)) = next_track_key
            .as_ref()
            .zip(next_media.and_then(|media| media.thumbnail.as_ref()))
        {
            let signature = thumbnail_signature(bytes);
            let should_load = track_changed
                || self.media_art.is_none()
                || self.media_art_track.as_ref() != Some(track_key)
                || self.media_art_signature != Some(signature);

            if should_load {
                if let Ok(image) = image::load_from_memory(bytes) {
                    let mut rgba = image.to_rgba8();
                    round_image_corners(&mut rgba, 10.0 / 112.0);
                    let size = [rgba.width() as usize, rgba.height() as usize];
                    self.media_art = Some(ctx.load_texture(
                        format!("current-media-art-{track_key}-{signature}"),
                        ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()),
                        TextureOptions::LINEAR,
                    ));
                    self.media_art_track = Some(track_key.clone());
                    self.media_art_signature = Some(signature);
                }
            }
        } else if track_changed || !art_is_current {
            self.media_art = None;
            self.media_art_track = None;
            self.media_art_signature = None;
            self.media_fast_refresh_until = Instant::now() + Duration::from_secs(4);
        }

        self.media_snapshot = snapshot;
        self.media_snapshot_received_at = Instant::now();
    }

    fn current_media_position(&self) -> i64 {
        let Some(snapshot) = &self.media_snapshot else {
            return 0;
        };
        let elapsed = if snapshot.is_playing {
            self.media_snapshot_received_at.elapsed().as_nanos() as i64 / 100
        } else {
            0
        };
        snapshot
            .position
            .saturating_add(elapsed)
            .clamp(snapshot.start, snapshot.end.max(snapshot.start))
    }

    fn force_media_refresh(&mut self) {
        self.media_fast_refresh_until = Instant::now() + Duration::from_secs(4);
        self.last_media_refresh = Instant::now() - Duration::from_secs(1);
    }

    fn receive_desktop_items(&mut self, ctx: &egui::Context, items: Vec<DesktopItemData>) {
        let usable = self
            .desktop_usable_rect
            .unwrap_or_else(|| self.desktop_grid_area(ctx.screen_rect()));
        let old_visual_positions = self
            .desktop_items
            .iter()
            .map(|item| (item.key.clone(), item.visual_pos))
            .collect::<HashMap<_, _>>();
        let mut next_items = Vec::with_capacity(items.len());
        for item in items {
            let key = item.path.to_string_lossy().to_string();
            let pos = old_visual_positions
                .get(&key)
                .copied()
                .unwrap_or(usable.min);
            let icon = item.icon.map(|image| {
                ctx.load_texture(format!("desktop-icon-{key}"), image, TextureOptions::LINEAR)
            });
            let visual_pos = old_visual_positions.get(&key).copied().unwrap_or(pos);
            next_items.push(DesktopItem {
                key,
                name: item.name,
                path: item.path,
                launch_path: item.launch_path,
                is_dir: item.is_dir,
                icon,
                pos,
                visual_pos,
            });
        }
        self.app_drawers
            .merge_desktop_links(&mut next_items, &old_visual_positions, usable.min);
        let keys = next_items
            .iter()
            .map(|item| item.key.clone())
            .collect::<Vec<_>>();
        self.desktop_layout.retain_inventory(&keys);
        self.selected_desktop_items
            .retain(|key| next_items.iter().any(|item| &item.key == key));
        self.desktop_items = next_items;
        self.reflow_desktop_items(usable);
        for item in &mut self.desktop_items {
            if !old_visual_positions.contains_key(&item.key) {
                item.visual_pos = item.pos;
            }
        }
    }

    fn animations_busy(&self) -> bool {
        [
            self.taskbar_reveal,
            self.start_menu_reveal,
            self.system_tray_reveal,
            self.assistant_tray_reveal,
            self.tray_menu_reveal,
            self.notification_panel_reveal,
            self.date_panel_reveal,
            self.wifi_panel_reveal,
            self.wifi_detail_reveal,
            self.bluetooth_panel_reveal,
            self.quick_settings_reveal,
            self.background_apps_reveal,
            self.detailed_connectivity_reveal,
            self.music_menu_reveal,
            self.taskbar_preview_reveal,
        ]
        .into_iter()
        .any(level_is_moving)
            || self.connectivity.power_transition_active()
            || self
                .press_levels
                .iter()
                .chain(self.hover_levels.iter())
                .any(|value| *value > 0.01 && *value < 0.99)
            || self
                .tray_press_levels
                .iter()
                .any(|value| *value > 0.01 && *value < 0.99)
            || self
                .assistant_press_levels
                .iter()
                .any(|value| *value > 0.01 && *value < 0.99)
            || self.push_notification.as_ref().is_some_and(|notification| {
                level_is_moving(notification.reveal)
                    || level_is_moving(notification.pill)
                    || level_is_moving(notification.expanded)
            })
    }
}
