// A browser process is not evidence that a music service owns its media session.
// Only IDs or registered app names may identify the service; track titles and
// unrelated visible windows are deliberately never used here.
fn music_source_identity(
    source_id: &str,
    registered_name: &str,
) -> Option<(MediaSourceKind, &'static str)> {
    let identity = format!("{} {}", source_id, registered_name).to_lowercase();
    let compact = identity.replace([' ', '-', '_', '.'], "");
    if compact.contains("youtubemusic") || identity.contains("music.youtube.com") {
        Some((MediaSourceKind::YouTubeMusic, "YouTube Music"))
    } else if compact.contains("spotify") {
        Some((MediaSourceKind::Spotify, "Spotify"))
    } else if compact.contains("applemusic") || compact.contains("itunes") {
        Some((MediaSourceKind::Other, "Apple Music"))
    } else if compact.contains("amazonmusic") {
        Some((MediaSourceKind::Other, "Amazon Music"))
    } else if compact.contains("musicbee") {
        Some((MediaSourceKind::Native, "MusicBee"))
    } else if compact.contains("foobar2000") {
        Some((MediaSourceKind::Native, "foobar2000"))
    } else if compact.contains("winamp") {
        Some((MediaSourceKind::Native, "Winamp"))
    } else if compact.contains("aimp") {
        Some((MediaSourceKind::Native, "AIMP"))
    } else if compact.contains("vlc") {
        Some((MediaSourceKind::Native, "VLC"))
    } else if compact.contains("zunemusic")
        || compact.contains("musicui")
        || compact.contains("wmplayer")
        || compact.contains("mediaplayer")
        || compact.trim() == "música"
        || compact.trim() == "music"
    {
        Some((MediaSourceKind::Native, "Música local"))
    } else if compact.contains("tidal") {
        Some((MediaSourceKind::Other, "TIDAL"))
    } else if compact.contains("deezer") {
        Some((MediaSourceKind::Other, "Deezer"))
    } else {
        None
    }
}

fn music_session_rank(is_music: bool, is_playing: bool, is_current: bool) -> Option<(bool, bool)> {
    is_music.then_some((is_playing, is_current))
}

#[cfg(windows)]
fn music_playback_allowed(
    kind: MediaSourceKind,
    playback_type: Option<windows::Media::MediaPlaybackType>,
) -> bool {
    use windows::Media::MediaPlaybackType;
    kind != MediaSourceKind::Native
        || !matches!(
            playback_type,
            Some(MediaPlaybackType::Video | MediaPlaybackType::Image)
        )
}

fn paint_music_text(
    painter: &Painter,
    position: Pos2,
    text: &str,
    size: f32,
    color: Color32,
    width: f32,
) {
    let width = width.max(1.0);
    let mut job =
        egui::text::LayoutJob::simple(text.to_owned(), FontId::proportional(size), color, width);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('…');
    let galley = painter.layout_job(job);
    let clip = Rect::from_min_size(position, vec2(width, size * 1.8));
    painter
        .with_clip_rect(painter.clip_rect().intersect(clip))
        .galley(position, galley, color);
}

impl DesktopApp {
    fn music_available(&self) -> bool {
        self.media_snapshot.is_some()
            || self.pinned_music_item.is_some()
            || self.running_music.is_some()
    }

    fn music_display_name(&self) -> &str {
        if let Some(media) = &self.media_snapshot {
            return &media.source;
        }
        self.running_music
            .as_ref()
            .map(|app| app.display_name.as_str())
            .or_else(|| self.pinned_music_item.as_ref().map(|app| app.name.as_str()))
            .unwrap_or("Música")
    }

    fn open_music_app(&self) {
        if let Some(media) = &self.media_snapshot {
            platform::activate_media_app(&media.source_id);
            return;
        }
        if let Some(app) = &self.running_music {
            if let Some(title) = &app.window_title {
                platform::activate_window(title);
            } else {
                platform::activate_process(&app.process_name);
            }
            return;
        }

        if let Some(item) = &self.pinned_music_item {
            if let Some(path) = &item.path {
                platform::open_path(path);
            }
        }
    }

    fn paint_music_system(
        &mut self,
        ctx: &egui::Context,
        ui: &mut Ui,
        desktop_rect: Rect,
        reveal: f32,
        dt: f32,
    ) {
        let button_rect = self.music_button_rect(desktop_rect, reveal);
        let panel_probe = self.music_panel_rect(desktop_rect, reveal, 1.0);
        let pointer = ctx.pointer_latest_pos();
        let music_running = self.media_snapshot.is_some();
        let pointer_on_panel = music_running
            && self.music_menu_reveal > 0.01
            && pointer.is_some_and(|pos| panel_probe.expand(10.0).contains(pos));
        let button = ui.interact(button_rect, ui.id().with("music-system"), Sense::click());
        let menu_target = if !self.tray_menu_open
            && !self.notification_panel_open
            && !self.date_panel_open
            && music_running
            && (button.hovered() || pointer_on_panel)
        {
            1.0
        } else {
            0.0
        };
        #[cfg(debug_assertions)]
        let menu_target = if (std::env::args().any(|arg| arg == "--mbs-review=system")
            && std::env::args().any(|arg| arg.starts_with("--mbs-review-music=")))
            || (std::env::args().any(|arg| arg == "--mbs-review=music-live")
                && self.media_snapshot.is_some())
        {
            1.0
        } else {
            menu_target
        };

        animate_level(&mut self.music_menu_reveal, menu_target, dt, 14.0, 10.0);
        animate_level(
            &mut self.music_button_press,
            if button.is_pointer_button_down_on() {
                1.0
            } else {
                0.0
            },
            dt,
            24.0,
            15.0,
        );

        if button.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if button.clicked() {
            self.open_music_app();
            self.date_panel_open = false;
        }

        if self.music_menu_reveal > 0.0 {
            self.paint_music_menu(ctx, ui, desktop_rect, reveal, dt);
        }

        paint_music_button(
            ui.painter(),
            button_rect,
            reveal,
            self.music_button_press,
            if self.media_snapshot.is_none() {
                self.pinned_music_item
                    .as_ref()
                    .filter(|item| item.name == self.music_display_name())
                    .and_then(|item| item.icon.as_ref())
            } else {
                None
            },
            self.media_snapshot
                .as_ref()
                .map(|media| media.source_kind)
                .or_else(|| {
                    music_source_identity(self.music_display_name(), "").map(|(kind, _)| kind)
                })
                .unwrap_or(MediaSourceKind::Native),
            music_running,
            1.0,
        );
    }

    fn paint_music_menu(
        &mut self,
        ctx: &egui::Context,
        ui: &mut Ui,
        desktop_rect: Rect,
        tray_reveal: f32,
        dt: f32,
    ) {
        let amount = ease_out_cubic(self.music_menu_reveal);
        let rect = self.music_panel_rect(desktop_rect, tray_reveal, amount);
        let content_amount =
            ease_out_cubic(((self.music_menu_reveal - 0.13) / 0.87).clamp(0.0, 1.0));
        let panel_alpha = |value: u8| ((value as f32) * amount * tray_reveal) as u8;
        let alpha = |value: u8| ((value as f32) * content_amount * tray_reveal) as u8;
        let radius = 18.0;
        let media = self.media_snapshot.clone();

        ui.painter().rect_filled(
            rect,
            Rounding::same(radius),
            Color32::from_rgba_unmultiplied(222, 231, 241, panel_alpha(250)),
        );

        let content = rect.shrink2(vec2(14.0, 14.0));
        let artwork_size = if rect.width() < 300.0 { 80.0 } else { 112.0 };
        let artwork = Rect::from_min_size(content.min, Vec2::splat(artwork_size));
        ui.painter().rect_filled(
            artwork,
            Rounding::same(12.0),
            Color32::from_rgba_unmultiplied(45, 50, 61, alpha(238)),
        );

        if let Some(texture) = self.media_art.as_ref() {
            ui.painter().image(
                texture.id(),
                artwork,
                Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
                Color32::from_rgba_unmultiplied(255, 255, 255, alpha(255)),
            );
        } else {
            paint_music_note(ui.painter(), artwork.center(), alpha(230));
        }

        let info_left = artwork.right() + 14.0;
        let fg = Color32::from_rgba_unmultiplied(18, 21, 29, alpha(255));
        let muted = Color32::from_rgba_unmultiplied(38, 46, 59, alpha(230));
        let title = media
            .as_ref()
            .map(|snapshot| snapshot.title.as_str())
            .filter(|title| !title.is_empty())
            .unwrap_or("Sin reproducción");
        let source = self.music_display_name();
        let info_width = (content.right() - info_left).max(1.0);
        paint_music_text(
            ui.painter(),
            pos2(info_left, content.top() + 8.0),
            title,
            14.0,
            fg,
            info_width,
        );
        paint_music_text(
            ui.painter(),
            pos2(info_left, content.top() + 34.0),
            source,
            11.5,
            muted,
            info_width,
        );

        let progress = Rect::from_min_size(
            pos2(info_left, artwork.bottom() - 24.0),
            vec2((content.right() - info_left).max(54.0), 3.0),
        );
        let (start, end, mut position) = media
            .as_ref()
            .map(|snapshot| (snapshot.start, snapshot.end, self.current_media_position()))
            .unwrap_or((0, 0, 0));
        if let Some(preview) = self.music_seek_preview {
            position = preview;
        }
        position = position.clamp(start, end.max(start));
        let duration = end.saturating_sub(start);
        let fraction = if duration > 0 {
            (position.saturating_sub(start) as f32 / duration as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let progress_response = ui.interact(
            progress.expand2(vec2(0.0, 8.0)),
            ui.id().with("music-progress"),
            Sense::click_and_drag(),
        );
        if progress_response.hovered() || progress_response.dragged() {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if duration > 0 && (progress_response.clicked() || progress_response.dragged()) {
            if let Some(pointer) = progress_response.interact_pointer_pos() {
                let seek_fraction =
                    ((pointer.x - progress.left()) / progress.width()).clamp(0.0, 1.0);
                let requested = start + (duration as f32 * seek_fraction) as i64;
                self.music_seek_preview = Some(requested);
                if progress_response.clicked() {
                    if let Some(media) = media.as_ref() {
                        platform::seek_media(media, requested);
                    }
                    self.music_seek_preview = None;
                }
            }
        }
        if progress_response.drag_stopped() {
            if let Some(requested) = self.music_seek_preview.take() {
                if let Some(media) = media.as_ref() {
                    platform::seek_media(media, requested);
                }
            }
        }
        ui.painter().rect_filled(
            progress,
            Rounding::same(2.0),
            Color32::from_rgba_unmultiplied(24, 28, 36, alpha(74)),
        );
        let played = Rect::from_min_max(
            progress.min,
            pos2(
                progress.left() + progress.width() * fraction,
                progress.bottom(),
            ),
        );
        ui.painter().rect_filled(played, Rounding::same(2.0), fg);
        let thumb = pos2(
            progress.left() + progress.width() * fraction,
            progress.center().y,
        );
        ui.painter().circle_filled(thumb, 3.5, fg);
        ui.painter().text(
            pos2(progress.left(), progress.bottom() + 5.0),
            Align2::LEFT_TOP,
            format_media_time(position.saturating_sub(start)),
            FontId::proportional(9.5),
            muted,
        );
        ui.painter().text(
            pos2(progress.right(), progress.bottom() + 5.0),
            Align2::RIGHT_TOP,
            format_media_time(duration),
            FontId::proportional(9.5),
            muted,
        );

        let controls_y = rect.bottom() - 29.0;
        let centers = [
            pos2(rect.center().x - 46.0, controls_y),
            pos2(rect.center().x, controls_y),
            pos2(rect.center().x + 46.0, controls_y),
        ];
        let is_playing = media.as_ref().is_some_and(|snapshot| snapshot.is_playing);
        let mut action = None;
        for (index, center) in centers.into_iter().enumerate() {
            let control_rect = Rect::from_center_size(center, vec2(38.0, 30.0));
            let response = ui.interact(
                control_rect,
                ui.id().with(("music-control", index)),
                Sense::click(),
            );
            animate_level(
                &mut self.music_control_press[index],
                if response.is_pointer_button_down_on() {
                    1.0
                } else {
                    0.0
                },
                dt,
                24.0,
                15.0,
            );
            if response.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if response.clicked() {
                action = Some(index);
            }

            let pressed = ease_out_cubic(self.music_control_press[index]);
            ui.painter().rect_filled(
                control_rect.translate(vec2(0.0, pressed)),
                Rounding::same(7.0),
                Color32::from_rgba_unmultiplied(43, 48, 59, alpha(34)),
            );
            paint_media_control(
                ui.painter(),
                center + vec2(0.0, pressed),
                index,
                is_playing,
                fg,
            );
        }

        match action {
            Some(0) => {
                if let Some(media) = media.as_ref() {
                    platform::media_previous(media);
                }
                self.force_media_refresh();
            }
            Some(1) => {
                if let Some(media) = media.as_ref() {
                    platform::media_play_pause(media);
                }
                self.force_media_refresh();
            }
            Some(2) => {
                if let Some(media) = media.as_ref() {
                    platform::media_next(media);
                }
                self.force_media_refresh();
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod music_source_tests {
    use super::*;

    #[test]
    fn browsers_and_unrelated_video_never_impersonate_youtube_music() {
        for (source, registered) in [
            ("msedge.exe", "Microsoft Edge"),
            (
                "Microsoft.MicrosoftEdge.Stable_8wekyb3d8bbwe!MSEDGE",
                "Microsoft Edge",
            ),
            ("chrome.exe", "Google Chrome"),
            ("firefox.exe", "Mozilla Firefox"),
            ("Facebook", "Facebook"),
            ("YouTube", "YouTube"),
        ] {
            assert!(
                music_source_identity(source, registered).is_none(),
                "{source}"
            );
        }
    }

    #[test]
    fn dedicated_services_and_registered_music_pwas_keep_their_own_identity() {
        assert_eq!(
            music_source_identity("Spotify.exe", ""),
            Some((MediaSourceKind::Spotify, "Spotify"))
        );
        assert_eq!(
            music_source_identity("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify", ""),
            Some((MediaSourceKind::Spotify, "Spotify"))
        );
        assert_eq!(
            music_source_identity("YouTubeMusic.exe", ""),
            Some((MediaSourceKind::YouTubeMusic, "YouTube Music"))
        );
        assert_eq!(
            music_source_identity("Chrome._crx_registered_app", "YouTube Music"),
            Some((MediaSourceKind::YouTubeMusic, "YouTube Music"))
        );
        assert_eq!(
            music_source_identity("PWA.music.youtube.com", ""),
            Some((MediaSourceKind::YouTubeMusic, "YouTube Music"))
        );
    }

    #[test]
    fn native_players_use_the_music_note_category() {
        for source in [
            "wmplayer.exe",
            "Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic",
            "VLC.exe",
            "MusicBee.exe",
            "foobar2000.exe",
            "AIMP64.exe",
        ] {
            assert_eq!(
                music_source_identity(source, "").map(|identity| identity.0),
                Some(MediaSourceKind::Native),
                "{source}"
            );
        }
    }

    #[test]
    #[cfg(windows)]
    fn native_video_is_excluded_but_music_and_service_music_videos_remain() {
        use windows::Media::MediaPlaybackType;
        assert!(!music_playback_allowed(
            MediaSourceKind::Native,
            Some(MediaPlaybackType::Video)
        ));
        assert!(!music_playback_allowed(
            MediaSourceKind::Native,
            Some(MediaPlaybackType::Image)
        ));
        assert!(music_playback_allowed(
            MediaSourceKind::Native,
            Some(MediaPlaybackType::Music)
        ));
        assert!(music_playback_allowed(
            MediaSourceKind::Native,
            Some(MediaPlaybackType::Unknown)
        ));
        assert!(music_playback_allowed(MediaSourceKind::Native, None));
        assert!(music_playback_allowed(
            MediaSourceKind::YouTubeMusic,
            Some(MediaPlaybackType::Video)
        ));
        assert!(music_playback_allowed(
            MediaSourceKind::Spotify,
            Some(MediaPlaybackType::Music)
        ));
    }

    #[test]
    fn unrelated_current_playback_does_not_displace_paused_music() {
        let candidates = [
            ("msedge.exe", true, true),
            ("Spotify.exe", false, false),
            ("chrome.exe", true, false),
        ];
        let selected = candidates
            .iter()
            .enumerate()
            .filter_map(|(index, (source, playing, current))| {
                music_session_rank(
                    music_source_identity(source, "").is_some(),
                    *playing,
                    *current,
                )
                .map(|rank| (index, rank))
            })
            .max_by_key(|(_, rank)| *rank)
            .map(|(index, _)| index);
        assert_eq!(selected, Some(1));
        assert!(music_session_rank(true, true, false) > music_session_rank(true, false, true));
        assert!(music_session_rank(true, true, true) > music_session_rank(true, true, false));
    }

    #[test]
    fn identical_track_titles_in_different_sessions_have_separate_artwork_keys() {
        let mut media = MediaSnapshot {
            title: "同じ曲 — Canción".to_owned(),
            source: "Spotify".to_owned(),
            source_id: "Spotify.exe".to_owned(),
            source_kind: MediaSourceKind::Spotify,
            #[cfg(windows)]
            session: None,
            position: 0,
            start: 0,
            end: 120,
            is_playing: false,
            thumbnail: None,
        };
        let spotify = media_track_key(&media);
        media.source_id = "YouTubeMusic.exe".to_owned();
        media.source_kind = MediaSourceKind::YouTubeMusic;
        assert_ne!(spotify, media_track_key(&media));
    }

    #[test]
    fn long_multilingual_metadata_is_elided_and_clipped_to_its_available_width() {
        let ctx = egui::Context::default();
        let output = ctx.run(egui::RawInput::default(), |ctx| {
            let painter = ctx.layer_painter(egui::LayerId::background());
            paint_music_text(
                &painter,
                pos2(20.0, 20.0),
                "世界の音楽 — Canción WWWWWWWWWWWWWWWWWWWWWWWW",
                14.0,
                Color32::BLACK,
                112.0,
            );
        });
        let text = output
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                Shape::Text(text) => Some((clipped.clip_rect, text)),
                _ => None,
            })
            .expect("metadata text");
        assert!(text.1.galley.elided);
        assert_eq!(text.1.galley.rows.len(), 1);
        assert!(text.1.galley.size().x <= 112.1);
        assert!(text.0.right() <= 132.0);
    }
}
