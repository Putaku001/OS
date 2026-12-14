impl DesktopApp {
    fn sync_wallpaper_selection(&mut self, ctx: &egui::Context) {
        use crate::wallpapers::{WallpaperKind, WallpaperSelection};
        let catalog = crate::wallpapers::catalog(ctx);
        let selected = catalog.selected;
        if self.wallpaper_selection != Some(selected)
            || self.wallpaper_catalog_revision != catalog.revision
        {
            let entry = crate::wallpapers::selected_entry(ctx);
            let web_path = entry
                .as_ref()
                .filter(|entry| entry.kind == WallpaperKind::Web)
                .map(|entry| entry.path.as_path());
            let preview = settings_app::take_web_preview(ctx, web_path);
            #[cfg(debug_assertions)]
            if web_path.is_some() && std::env::args().any(|a| a == "--mbs-review-wallpaper-cycle") {
                eprintln!("MBS_HTML reused_preview={}", preview.is_some());
            }
            self.pending_web = None;
            if web_path.is_none() {
                self.wallpaper_player = None;
                self.wallpaper_animated_texture = None;
            }
            self.wallpaper_load_rx = None;
            ctx.data_mut(|data| data.remove::<String>(egui::Id::new("wallpaper-playback-error")));
            match selected {
                WallpaperSelection::Builtin(index) => {
                    if let Some(texture) = settings_app::builtin_wallpaper_texture(ctx, index) {
                        self.previous_wallpaper = Some(self.wallpaper.clone());
                        self.wallpaper = texture;
                        self.wallpaper_transition = 0.0;
                        self.wallpaper_origin = WallpaperOrigin::Builtin(index);
                        self.wallpaper_selection = Some(selected);
                        self.wallpaper_catalog_revision = catalog.revision;
                    }
                }
                WallpaperSelection::Imported(_) => {
                    self.wallpaper_selection = Some(selected);
                    self.wallpaper_catalog_revision = catalog.revision;
                    if let Some(entry) = entry {
                        if entry.kind == WallpaperKind::Web {
                            let size = wallpaper_playback_size(ctx.screen_rect().size());
                            let player = preview.unwrap_or_else(|| {
                                crate::wallpaper_player::WallpaperPlayer::start(
                                    entry.path.clone(),
                                    entry.kind,
                                    size,
                                    ctx.clone(),
                                )
                            });
                            self.pending_web = Some((entry.path, player));
                        } else if entry.kind == WallpaperKind::Image {
                            self.wallpaper_origin = WallpaperOrigin::File(entry.path.clone());
                            let (tx, rx) = mpsc::channel();
                            self.wallpaper_load_rx = Some(rx);
                            let repaint = ctx.clone();
                            thread::spawn(move || {
                                let result = load_wallpaper_from_path(&entry.path)
                                    .map_err(|_| "No se pudo abrir este fondo.".to_owned());
                                let _ = tx.send(result);
                                repaint.request_repaint();
                            });
                        } else {
                            self.wallpaper_origin = WallpaperOrigin::Animated(entry.path.clone());
                            self.wallpaper_player =
                                Some(crate::wallpaper_player::WallpaperPlayer::start(
                                    entry.path,
                                    entry.kind,
                                    wallpaper_playback_size(ctx.screen_rect().size()),
                                    ctx.clone(),
                                ));
                        }
                    } else {
                        self.report_wallpaper_error(ctx, "No se encontró este fondo.".into());
                    }
                }
            }
        }
        if let Some(receiver) = &self.wallpaper_load_rx {
            match receiver.try_recv() {
                Ok(result) => {
                    self.wallpaper_load_rx = None;
                    match result {
                        Ok(image) => {
                            self.previous_wallpaper = Some(self.wallpaper.clone());
                            self.wallpaper = ctx.load_texture(
                                "imported-wallpaper",
                                image,
                                TextureOptions::LINEAR,
                            );
                            self.wallpaper_transition = 0.0;
                        }
                        Err(error) => self.report_wallpaper_error(ctx, error),
                    }
                }
                Err(TryRecvError::Disconnected) => self.wallpaper_load_rx = None,
                Err(TryRecvError::Empty) => {}
            }
        }
        let size = wallpaper_playback_size(ctx.screen_rect().size());
        let paused = ctx.input(|input| input.viewport().minimized.unwrap_or(false));
        // Keep advancing the old player until the new page has actually painted.
        // A promoted hover player may still contain a thumbnail-sized frame.
        let mut first_frame = None;
        if let Some((path, mut next)) = self.pending_web.take() {
            next.resize(size);
            next.set_paused(paused);
            match next.take_frame() {
                Some(Ok(image)) if image.size == size.map(|v| v as usize) => {
                    self.wallpaper_origin = WallpaperOrigin::Animated(path);
                    self.wallpaper_player = Some(next);
                    first_frame = Some(Ok(image));
                }
                Some(Err(error)) => {
                    settings_app::take_web_preview(ctx, None);
                    self.report_wallpaper_error(ctx, error);
                }
                _ => self.pending_web = Some((path, next)),
            }
        }
        if let Some(player) = &mut self.wallpaper_player {
            player.resize(size);
            player.set_paused(paused);
            if !paused && player.follows_display_refresh() {
                // Keep the swap chain running at the display cadence. Relying only
                // on decoder wakeups loses frames when a wakeup misses a swap.
                ctx.request_repaint();
            }
            if let Some(result) = first_frame.or_else(|| player.take_frame()) {
                match result {
                    Ok(image) => {
                        #[cfg(debug_assertions)]
                        if std::env::args().any(|arg| arg == "--mbs-review-wallpaper-input") {
                            let center = image[(image.size[0] / 2, image.size[1] / 2)];
                            ctx.data_mut(|data| {
                                data.insert_temp(
                                    egui::Id::new("wallpaper-input-review-color"),
                                    center,
                                )
                            });
                        }
                        #[cfg(debug_assertions)]
                        if std::env::args().any(|arg| arg == "--mbs-wallpaper-present-fps") {
                            let id = egui::Id::new("wallpaper-presentation-meter");
                            let (started, count) = ctx
                                .data(|data| data.get_temp::<(Instant, u64)>(id))
                                .unwrap_or((Instant::now(), 0));
                            let count = count + 1;
                            ctx.data_mut(|data| data.insert_temp(id, (started, count)));
                            if started.elapsed() >= Duration::from_secs(4) {
                                eprintln!("MBS_VIDEO_PRESENT received_fps={:.2} frames={count} seconds={:.3}", (count - 1) as f64 / started.elapsed().as_secs_f64(), started.elapsed().as_secs_f64());
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                        }
                        let image = std::sync::Arc::new(image);
                        self.wallpaper_backdrop.refresh_animated(
                            ctx,
                            &self.wallpaper_origin,
                            &image,
                        );
                        let pixels = egui::ImageData::Color(image.clone());
                        // Reuse one GPU texture; frames are never accumulated in a queue.
                        if let Some(texture) = &mut self.wallpaper_animated_texture {
                            if texture.size() == image.size {
                                // Update the allocated surface instead of reallocating it
                                // with glTexImage2D for every decoded video frame.
                                texture.set_partial([0, 0], pixels, TextureOptions::LINEAR);
                            } else {
                                texture.set(pixels, TextureOptions::LINEAR);
                            }
                        } else {
                            self.wallpaper_animated_texture = Some(ctx.load_texture(
                                "animated-wallpaper-frame",
                                pixels,
                                TextureOptions::LINEAR,
                            ));
                        }
                        self.wallpaper = self.wallpaper_animated_texture.as_ref().unwrap().clone();
                        if player.is_interactive() && self.pending_web.is_none() {
                            if let WallpaperOrigin::Animated(path) = &self.wallpaper_origin {
                                settings_app::update_web_preview(
                                    ctx,
                                    path,
                                    &image,
                                    &self.wallpaper,
                                );
                            }
                        }
                        self.previous_wallpaper = None;
                        self.wallpaper_transition = 1.0;
                    }
                    Err(error) => self.report_wallpaper_error(ctx, error),
                }
            }
        }
    }

    fn report_wallpaper_error(&mut self, ctx: &egui::Context, error: String) {
        ctx.data_mut(|data| data.insert_temp(egui::Id::new("wallpaper-playback-error"), error));
        ctx.request_repaint();
    }

    fn show_personalization(&mut self, ctx: &egui::Context, wallpaper: bool) {
        let instance = self
            .settings_windows
            .first()
            .map(|slot| slot.instance)
            .unwrap_or(0);
        if let Some(slot) = self
            .settings_windows
            .iter_mut()
            .find(|slot| slot.instance == instance)
        {
            slot.open = true;
        }
        settings_app::open_personalization(ctx, instance, wallpaper);
        self.focus_settings(ctx, instance);
    }
}

pub(crate) fn wallpaper_playback_size(size: Vec2) -> [u32; 2] {
    let scale = (1600.0 / size.x.max(1.0))
        .min(900.0 / size.y.max(1.0))
        .min(1.0);
    [
        (size.x * scale).round().max(1.0) as u32,
        (size.y * scale).round().max(1.0) as u32,
    ]
}
