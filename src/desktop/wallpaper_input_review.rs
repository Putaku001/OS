// Opt-in native event check against the isolated interaction.html fixture.
impl DesktopApp {
    fn measure_wallpaper_handoff(&self, ctx: &egui::Context) {
        let id = egui::Id::new("wallpaper-handoff-start");
        type Sample = (Instant, Instant, u32, Duration);
        let Some((start, last, frames, gap)) = ctx.data(|data| data.get_temp::<Sample>(id)) else {
            return;
        };
        let now = Instant::now();
        let worst = gap.max(now - last);
        let size = wallpaper_playback_size(ctx.screen_rect().size()).map(|x| x as usize);
        if self
            .wallpaper_player
            .as_ref()
            .is_some_and(|player| player.is_interactive())
            && self
                .wallpaper_animated_texture
                .as_ref()
                .is_some_and(|texture| texture.size() == size)
        {
            eprintln!("MBS_HTML_HANDOFF first_full_frame_ms={:.1} desktop_frames={} max_frame_gap_ms={:.1}",
                (now - start).as_secs_f64() * 1000., frames + 1, worst.as_secs_f64() * 1000.);
            ctx.data_mut(|data| {
                data.remove::<Sample>(id);
                data.insert_temp(egui::Id::new("wallpaper-handoff-ready"), true);
            });
        } else {
            ctx.data_mut(|data| data.insert_temp(id, (start, now, frames + 1, worst)));
        }
    }

    fn inject_wallpaper_desktop_review(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        if !std::env::args().any(|arg| arg == "--mbs-review-wallpaper-input") {
            return;
        }
        if std::env::var_os("MBS_CONFIG_DIR").is_none() {
            std::process::exit(2);
        }
        #[derive(Clone)]
        struct Review {
            stage: u8,
            tick: u32,
            wait: u32,
            started: Instant,
            radio_sample: Option<(Instant, Instant, u32, Duration)>,
        }
        let id = egui::Id::new("wallpaper-desktop-input-review");
        let mut review = ctx
            .data(|data| data.get_temp::<Review>(id))
            .unwrap_or(Review {
                stage: 0,
                tick: 0,
                wait: 0,
                started: Instant::now(),
                radio_sample: None,
            });
        if let Some((start, last, frames, worst)) = review.radio_sample {
            let now = Instant::now();
            let worst = worst.max(now - last);
            if !self.radio_busy(0) && !self.radio_busy(1) {
                eprintln!("MBS_RADIO_DESKTOP simulated_delay_ms={} desktop_frames={} max_frame_gap_ms={:.1}",
                    start.elapsed().as_millis(), frames, worst.as_secs_f64() * 1000.);
                if worst >= Duration::from_millis(500) || frames < 10 {
                    std::process::exit(2);
                }
                review.radio_sample = None;
            } else {
                review.radio_sample = Some((start, now, frames + 1, worst));
            }
        }
        review.tick += 1;
        raw.time = Some(10.0 + review.tick as f64 / 60.0);
        raw.focused = true;
        for viewport in raw.viewports.values_mut() {
            viewport.focused = Some(true);
        }
        raw.events.clear();
        ctx.request_repaint();
        if review.started.elapsed() > Duration::from_secs(20) {
            eprintln!("MBS_DESKTOP_HTML_INPUT failed stage={}", review.stage);
            std::process::exit(2);
        }
        let color = ctx
            .data(|data| data.get_temp::<Color32>(egui::Id::new("wallpaper-input-review-color")));
        let green = color.is_some_and(|color| color.g() > 150 && color.r() < 80 && color.b() < 130);
        let blue = color.is_some_and(|color| color.b() > color.g() && color.g() > color.r());
        let center = self.wallpaper_screen_rect.center();
        let bar = self.taskbar_rect(self.wallpaper_screen_rect, 1.0);
        let blocked = pos2(bar.left() + 4.0, bar.center().y);
        let usable = self.desktop_grid_area(self.wallpaper_screen_rect);
        let selection_start = desktop_grid_cell_rect(0, 0, usable).min + vec2(1.0, 1.0);
        let selection_end = desktop_grid_cell_rect(1, 3, usable).max - vec2(1.0, 1.0);
        let mut click = None;
        match review.stage {
            0 => {
                raw.events.push(egui::Event::PointerGone);
                if blue {
                    if std::env::args().any(|arg| arg == "--mbs-review-slow-radios") {
                        let now = Instant::now();
                        review.radio_sample = Some((now, now, 0, Duration::ZERO));
                        self.review_delayed_switches(ctx);
                    }
                    review.stage = 1;
                }
            }
            1 => {
                click = Some((blocked, true));
                review.stage = 2;
            }
            2 => {
                click = Some((blocked, false));
                review.stage = 3;
            }
            3 => {
                raw.events.push(egui::Event::PointerMoved(blocked));
                if green {
                    eprintln!("MBS_DESKTOP_HTML_INPUT failed shell click leaked");
                    std::process::exit(2);
                }
                review.wait += 1;
                if review.wait >= 20 {
                    review.stage = 4;
                    review.wait = 0;
                }
            }
            4 => {
                click = Some((selection_start, true));
                review.stage = 5;
            }
            5 => {
                raw.events.push(egui::Event::PointerMoved(selection_end));
                review.stage = 6;
            }
            6 => {
                click = Some((selection_end, false));
                review.stage = 7;
            }
            7 => {
                raw.events.push(egui::Event::PointerMoved(selection_end));
                review.wait += 1;
                if review.wait >= 20 {
                    if self.selected_desktop_items.len() < 4 || green {
                        eprintln!("MBS_DESKTOP_HTML_INPUT failed selection={} html_click_after_drag={green}", self.selected_desktop_items.len());
                        std::process::exit(2);
                    }
                    review.stage = 8;
                }
            }
            8 => {
                click = Some((center, true));
                review.stage = 9;
            }
            9 => {
                click = Some((center, false));
                review.stage = 10;
            }
            _ => {
                raw.events.push(egui::Event::PointerMoved(center));
                if green && review.radio_sample.is_none() {
                    eprintln!("MBS_DESKTOP_HTML_INPUT passed trusted_background_click=true shell_click_blocked=true marquee_without_modifier=true drag_does_not_click_html=true");
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
        if let Some((position, pressed)) = click {
            raw.events.push(egui::Event::PointerMoved(position));
            raw.events.push(egui::Event::PointerButton {
                pos: position,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
        }
        ctx.data_mut(|data| data.insert_temp(id, review));
    }
}
