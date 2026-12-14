// The gallery shares one live player. Cached posters stay still; only the
// hovered card runs. No thumbnail is written beside or copied from the source.
#[derive(Clone, Default)]
struct WallpaperGalleryPreviews(std::sync::Arc<std::sync::Mutex<WallpaperGalleryPreviewState>>);

#[derive(Default)]
struct WallpaperGalleryPreviewState {
    posters: std::collections::HashMap<std::path::PathBuf, TextureHandle>,
    failed: std::collections::HashSet<std::path::PathBuf>,
    visible: Vec<crate::wallpapers::WallpaperEntry>,
    hovered: Option<crate::wallpapers::WallpaperEntry>,
    active: Option<WallpaperGalleryLivePreview>,
    parked_web: Option<WallpaperGalleryLivePreview>,
    desktop_web: Option<DesktopWebPreview>,
    last_seen: Option<f64>,
}

struct DesktopWebPreview {
    path: std::path::PathBuf,
    texture: Option<TextureHandle>,
    first_frame: Option<std::time::Instant>,
}

// Ownership passes to the desktop, never the other way around. The gallery
// can sample the same texture on hover without sending clicks to the page.
pub(crate) fn take_web_preview(
    ctx: &Context,
    path: Option<&std::path::Path>,
) -> Option<crate::wallpaper_player::WallpaperPlayer> {
    let cache = wallpaper_gallery_previews(ctx);
    let mut state = cache.0.lock().unwrap_or_else(|error| error.into_inner());
    state.desktop_web = path.map(|path| DesktopWebPreview {
        path: path.to_owned(),
        texture: None,
        first_frame: None,
    });
    let path = path?;
    state.failed.remove(path);
    let mut preview = if state
        .active
        .as_ref()
        .is_some_and(|a| a.entry.path == path && a.player.is_interactive())
    {
        state.active.take()?
    } else if state
        .parked_web
        .as_ref()
        .is_some_and(|a| a.entry.path == path)
    {
        state.parked_web.take()?
    } else {
        return None;
    };
    preview.player.set_paused(false);
    preview
        .player
        .send_input(crate::wallpaper_player::WallpaperInput::Leave);
    Some(preview.player)
}

pub(crate) fn update_web_preview(
    ctx: &Context,
    path: &std::path::Path,
    image: &egui::ColorImage,
    texture: &TextureHandle,
) {
    let cache = wallpaper_gallery_previews(ctx);
    let mut state = cache.0.lock().unwrap_or_else(|error| error.into_inner());
    let Some(web) = state.desktop_web.as_mut().filter(|web| web.path == path) else {
        return;
    };
    if web.texture.is_none() {
        web.texture = Some(texture.clone());
    }
    let elapsed = web
        .first_frame
        .get_or_insert_with(std::time::Instant::now)
        .elapsed();
    if state.posters.contains_key(path)
        || state.last_seen.is_none()
        || !wallpaper_poster_frame_ready(image, elapsed)
    {
        return;
    }
    // A newly imported page may never have had a preview. Freeze a small
    // independent poster without starting a second WebView or copying a full frame.
    let [w, h] = image.size;
    let width = w.min(480);
    let height = (h * width / w).max(1);
    let mut poster = egui::ColorImage::new([width, height], Color32::TRANSPARENT);
    for (y, row) in poster.pixels.chunks_exact_mut(width).enumerate() {
        for (x, pixel) in row.iter_mut().enumerate() {
            *pixel = image[(x * w / width, y * h / height)];
        }
    }
    state.posters.insert(
        path.to_owned(),
        ctx.load_texture("desktop-web-poster", poster, egui::TextureOptions::LINEAR),
    );
}

struct WallpaperGalleryLivePreview {
    entry: crate::wallpapers::WallpaperEntry,
    player: crate::wallpaper_player::WallpaperPlayer,
    texture: Option<TextureHandle>,
    first_frame_at: Option<std::time::Instant>,
    live_ready: bool,
    #[cfg(debug_assertions)]
    frames: u64,
    #[cfg(debug_assertions)]
    center: Color32,
}

fn wallpaper_gallery_previews(ctx: &Context) -> WallpaperGalleryPreviews {
    ctx.data_mut(|data| {
        data.get_temp_mut_or_default::<WallpaperGalleryPreviews>(Id::new(
            "wallpaper-gallery-players",
        ))
        .clone()
    })
}

fn begin_wallpaper_gallery_frame(ctx: &Context) {
    let cache = wallpaper_gallery_previews(ctx);
    let mut state = cache.0.lock().unwrap_or_else(|error| error.into_inner());
    state.last_seen = Some(ctx.input(|input| input.time));
    state.visible.clear();
    state.hovered = None;
    if let Some(mut active) = state.active.take() {
        let mut failed = false;
        if let Some(frame) = active.player.take_frame() {
            match frame {
                Ok(image) => {
                    #[cfg(debug_assertions)]
                    {
                        active.frames += 1;
                        active.center = image[(image.size[0] / 2, image.size[1] / 2)];
                    }
                    let first_frame = active
                        .first_frame_at
                        .get_or_insert_with(std::time::Instant::now);
                    if wallpaper_poster_frame_ready(&image, first_frame.elapsed()) {
                        active.live_ready = true;
                        state
                            .posters
                            .entry(active.entry.path.clone())
                            .or_insert_with(|| {
                                ctx.load_texture(
                                    format!("wallpaper-poster-{}", active.entry.path.display()),
                                    image.clone(),
                                    egui::TextureOptions::LINEAR,
                                )
                            });
                    }
                    if let Some(texture) = &mut active.texture {
                        if texture.size() == image.size {
                            texture.set_partial([0, 0], image, egui::TextureOptions::LINEAR);
                        } else {
                            texture.set(image, egui::TextureOptions::LINEAR);
                        }
                    } else {
                        active.texture = Some(ctx.load_texture(
                            format!("wallpaper-hover-{}", active.entry.path.display()),
                            image,
                            egui::TextureOptions::LINEAR,
                        ));
                    }
                }
                Err(_) => {
                    state.failed.insert(active.entry.path.clone());
                    failed = true;
                }
            }
        }
        if !failed {
            state.active = Some(active);
        }
    }
}

fn imported_wallpaper_preview(
    ctx: &Context,
    entry: &crate::wallpapers::WallpaperEntry,
    hovered: bool,
    rect: Rect,
) -> Option<TextureHandle> {
    use crate::wallpapers::WallpaperKind;
    if entry.kind == WallpaperKind::Image {
        return imported_image_wallpaper_thumbnail(ctx, &entry.path);
    }
    let cache = wallpaper_gallery_previews(ctx);
    let mut state = cache.0.lock().unwrap_or_else(|error| error.into_inner());
    state.visible.push(entry.clone());
    if let Some(web) = state
        .desktop_web
        .as_ref()
        .filter(|web| web.path == entry.path)
    {
        return if hovered {
            web.texture
                .clone()
                .or_else(|| state.posters.get(&entry.path).cloned())
        } else {
            state.posters.get(&entry.path).cloned()
        };
    }
    if hovered {
        state.hovered = Some(entry.clone());
        if let Some(active) = state
            .active
            .as_mut()
            .filter(|active| active.entry.path == entry.path)
        {
            // Start resizing on press so the render thread can prepare the
            // desktop frame while the gallery is still handling the click.
            if active.player.is_interactive() && ctx.input(|i| i.pointer.primary_down()) {
                active
                    .player
                    .resize(crate::desktop::wallpaper_playback_size(
                        ctx.screen_rect().size(),
                    ));
            }
            // Hover/parallax can react inside HTML previews. Buttons and wheel
            // are intentionally never forwarded: the card owns its click.
            if let Some(position) = ctx
                .pointer_hover_pos()
                .filter(|position| rect.contains(*position))
            {
                let point = (position - rect.min) / rect.size();
                active
                    .player
                    .send_input(crate::wallpaper_player::WallpaperInput::Move([
                        point.x, point.y,
                    ]));
            } else {
                active
                    .player
                    .send_input(crate::wallpaper_player::WallpaperInput::Leave);
            }
            if let Some(texture) = active.texture.as_ref().filter(|_| active.live_ready) {
                return Some(texture.clone());
            }
        }
    }
    state.posters.get(&entry.path).cloned()
}

fn end_wallpaper_gallery_frame(ctx: &Context) {
    let cache = wallpaper_gallery_previews(ctx);
    let mut state = cache.0.lock().unwrap_or_else(|error| error.into_inner());
    // Keep the warm page available even if the pointer leaves the card
    // before the catalog writer has confirmed the click.
    if state
        .active
        .as_ref()
        .is_some_and(|a| a.player.is_interactive())
        && crate::wallpapers::gallery_edit_pending(ctx)
    {
        return;
    }
    // Finish the visible posters first. A pointer held on one card must not
    // starve every other thumbnail's first frame.
    let target = state
        .visible
        .iter()
        .find(|entry| {
            !state.posters.contains_key(&entry.path)
                && !state.failed.contains(&entry.path)
                && !state
                    .desktop_web
                    .as_ref()
                    .is_some_and(|web| web.path == entry.path)
        })
        .cloned()
        .or_else(|| {
            state
                .hovered
                .clone()
                .filter(|entry| !state.failed.contains(&entry.path))
        });
    if state.active.as_ref().map(|active| &active.entry.path)
        != target.as_ref().map(|entry| &entry.path)
    {
        // Park at most one page while this gallery is open. In particular,
        // pointer-down can clear egui hover one frame before the click.
        if let Some(mut old) = state.active.take().filter(|a| a.player.is_interactive()) {
            old.player
                .send_input(crate::wallpaper_player::WallpaperInput::Leave);
            old.player.set_paused(true);
            state.parked_web = Some(old);
        }
        state.active = target.map(|entry| {
            if state
                .parked_web
                .as_ref()
                .is_some_and(|a| a.entry.path == entry.path)
            {
                let mut preview = state.parked_web.take().unwrap();
                preview.player.set_paused(false);
                #[cfg(debug_assertions)]
                {
                    preview.frames = 0;
                }
                return preview;
            }
            WallpaperGalleryLivePreview {
                player: crate::wallpaper_player::WallpaperPlayer::start_preview(
                    entry.path.clone(),
                    entry.kind,
                    [640, 360],
                    ctx.clone(),
                ),
                entry,
                texture: None,
                first_frame_at: None,
                live_ready: false,
                #[cfg(debug_assertions)]
                frames: 0,
                #[cfg(debug_assertions)]
                center: Color32::TRANSPARENT,
            }
        });
    }
    if state.active.is_some() {
        ctx.request_repaint_after(std::time::Duration::from_millis(16));
    }
}

fn wallpaper_poster_frame_ready(image: &egui::ColorImage, elapsed: std::time::Duration) -> bool {
    if elapsed < std::time::Duration::from_millis(250) {
        return false;
    }
    if elapsed >= std::time::Duration::from_secs(2) {
        return true;
    }
    let Some(first) = image.pixels.first() else {
        return false;
    };
    image
        .pixels
        .iter()
        .step_by((image.pixels.len() / 256).max(1))
        .any(|pixel| (0..3).any(|channel| pixel[channel].abs_diff(first[channel]) > 8))
}

pub(crate) fn finish_wallpaper_gallery_frame(ctx: &Context) {
    let cache = ctx.data(|data| {
        data.get_temp::<WallpaperGalleryPreviews>(Id::new("wallpaper-gallery-players"))
    });
    if let Some(cache) = cache {
        let mut state = cache.0.lock().unwrap_or_else(|error| error.into_inner());
        if state.last_seen != Some(ctx.input(|input| input.time)) {
            if !crate::wallpapers::gallery_edit_pending(ctx) {
                state.active = None;
                state.parked_web = None;
            }
            state.hovered = None;
            state.visible.clear();
        }
    }
}

#[cfg(test)]
mod wallpaper_preview_tests {
    use super::*;
    use crate::wallpapers::{WallpaperEntry, WallpaperKind};

    #[test]
    fn poster_waits_for_startup_paint_but_accepts_intentionally_plain_wallpapers() {
        use std::time::Duration;
        let mut frame = egui::ColorImage::new([16, 16], Color32::BLACK);
        assert!(!wallpaper_poster_frame_ready(
            &frame,
            Duration::from_millis(500)
        ));
        assert!(wallpaper_poster_frame_ready(&frame, Duration::from_secs(2)));
        frame[(8, 8)] = Color32::BLUE;
        assert!(!wallpaper_poster_frame_ready(
            &frame,
            Duration::from_millis(100)
        ));
        assert!(wallpaper_poster_frame_ready(
            &frame,
            Duration::from_millis(300)
        ));
    }

    #[test]
    fn cached_posters_stay_static_and_player_exists_only_while_hovered() {
        let ctx = Context::default();
        let entry = WallpaperEntry {
            id: 1,
            path: "__missing_preview__.html".into(),
            name: "Web".into(),
            kind: WallpaperKind::Web,
        };
        let cache = wallpaper_gallery_previews(&ctx);
        let poster = ctx.load_texture(
            "test-poster",
            egui::ColorImage::new([2, 2], Color32::BLUE),
            Default::default(),
        );
        cache
            .0
            .lock()
            .unwrap()
            .posters
            .insert(entry.path.clone(), poster.clone());
        let rect = Rect::from_min_size(egui::Pos2::ZERO, vec2(320.0, 180.0));
        begin_wallpaper_gallery_frame(&ctx);
        assert_eq!(
            imported_wallpaper_preview(&ctx, &entry, false, rect)
                .unwrap()
                .id(),
            poster.id()
        );
        end_wallpaper_gallery_frame(&ctx);
        assert!(cache.0.lock().unwrap().active.is_none());
        imported_wallpaper_preview(&ctx, &entry, true, rect);
        end_wallpaper_gallery_frame(&ctx);
        assert!(cache.0.lock().unwrap().active.is_some());
        begin_wallpaper_gallery_frame(&ctx);
        imported_wallpaper_preview(&ctx, &entry, false, rect);
        end_wallpaper_gallery_frame(&ctx);
        let state = cache.0.lock().unwrap();
        assert!(state.active.is_none());
        assert_eq!(state.posters[&entry.path].id(), poster.id());
    }

    #[test]
    fn desktop_takes_the_existing_web_player_and_shares_only_frames_with_the_gallery() {
        let ctx = Context::default();
        let entry = WallpaperEntry {
            id: 42,
            path: "__handoff_test__.html".into(),
            name: "Test".into(),
            kind: WallpaperKind::Web,
        };
        let rect = Rect::from_min_size(egui::Pos2::ZERO, vec2(320.0, 180.0));
        begin_wallpaper_gallery_frame(&ctx);
        imported_wallpaper_preview(&ctx, &entry, true, rect);
        end_wallpaper_gallery_frame(&ctx);
        // Simulate hover disappearing just before the selection is committed.
        let cache = wallpaper_gallery_previews(&ctx);
        {
            let mut state = cache.0.lock().unwrap();
            state.visible.clear();
            state.hovered = None;
        }
        end_wallpaper_gallery_frame(&ctx);
        assert!(cache.0.lock().unwrap().parked_web.is_some());
        let player = take_web_preview(&ctx, Some(&entry.path)).unwrap();
        assert!(player.is_interactive());
        assert!(cache.0.lock().unwrap().active.is_none());
        assert!(cache.0.lock().unwrap().parked_web.is_none());

        let frame = egui::ColorImage::new([8, 6], Color32::BLUE);
        let live = ctx.load_texture("test-live", frame.clone(), Default::default());
        cache
            .0
            .lock()
            .unwrap()
            .desktop_web
            .as_mut()
            .unwrap()
            .first_frame = Some(std::time::Instant::now() - std::time::Duration::from_secs(3));
        update_web_preview(&ctx, &entry.path, &frame, &live);
        begin_wallpaper_gallery_frame(&ctx);
        let poster = imported_wallpaper_preview(&ctx, &entry, false, rect).unwrap();
        assert_ne!(poster.id(), live.id());
        let hovered = imported_wallpaper_preview(&ctx, &entry, true, rect).unwrap();
        assert_eq!(hovered.id(), live.id());
        end_wallpaper_gallery_frame(&ctx);
        assert!(cache.0.lock().unwrap().active.is_none());
        take_web_preview(&ctx, None);
        assert!(cache.0.lock().unwrap().desktop_web.is_none());
    }

    #[test]
    fn leaving_the_gallery_releases_its_live_player() {
        let ctx = Context::default();
        let cache = wallpaper_gallery_previews(&ctx);
        cache.0.lock().unwrap().active = Some(WallpaperGalleryLivePreview {
            entry: WallpaperEntry {
                id: 2,
                path: "__missing_preview__.mp4".into(),
                name: "Video".into(),
                kind: WallpaperKind::Video,
            },
            player: crate::wallpaper_player::WallpaperPlayer::start_preview(
                "__missing_preview__.mp4".into(),
                WallpaperKind::Video,
                [32, 32],
                ctx.clone(),
            ),
            texture: None,
            first_frame_at: None,
            live_ready: false,
            #[cfg(debug_assertions)]
            frames: 0,
            #[cfg(debug_assertions)]
            center: Color32::TRANSPARENT,
        });
        finish_wallpaper_gallery_frame(&ctx);
        assert!(cache.0.lock().unwrap().active.is_none());
    }
}
// Drives real egui hover/click widgets against isolated test media. No OS input
// or user file action is performed by this opt-in native integration check.
#[cfg(debug_assertions)]
pub(crate) fn inject_wallpaper_gallery_review(ctx: &Context, raw: &mut egui::RawInput) {
    use crate::wallpapers::{WallpaperKind, WallpaperSelection};
    if let Some(kind) = std::env::args().find_map(|arg| {
        arg.strip_prefix("--mbs-review-wallpaper-hover=")
            .map(str::to_owned)
    }) {
        let cache = wallpaper_gallery_previews(ctx);
        let entry = cache
            .0
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .visible
            .iter()
            .find(|entry| match kind.as_str() {
                "video" => entry.kind == WallpaperKind::Video,
                "web" => entry.kind == WallpaperKind::Web,
                _ => false,
            })
            .cloned();
        if let Some(entry) = entry {
            if let Some(rect) =
                ctx.data(|data| data.get_temp::<Rect>(Id::new(("wallpaper-review-card", entry.id))))
            {
                raw.events.push(egui::Event::PointerMoved(rect.center()));
            }
        }
    }
    if !std::env::args().any(|arg| arg == "--mbs-review-wallpaper-cycle") {
        return;
    }
    if std::env::var_os("MBS_CONFIG_DIR").is_none() {
        eprintln!("MBS_GALLERY_CYCLE requires isolated config");
        std::process::exit(2);
    }
    #[derive(Clone)]
    struct Review {
        phase: u8,
        ticks: u32,
        start: std::time::Instant,
    }
    let id = Id::new("wallpaper-gallery-review-cycle");
    let mut review = ctx
        .data(|data| data.get_temp::<Review>(id))
        .unwrap_or(Review {
            phase: 0,
            ticks: 0,
            start: std::time::Instant::now(),
        });
    review.ticks += 1;
    raw.time = Some(10.0 + review.ticks as f64 / 60.0);
    raw.focused = true;
    raw.events.clear();
    ctx.request_repaint();
    if review.start.elapsed().as_secs() > 25 {
        eprintln!("MBS_GALLERY_CYCLE failed phase={}", review.phase);
        std::process::exit(2);
    }
    let cache = wallpaper_gallery_previews(ctx);
    let (video, web, posters_ready, active_path, active_frames, active_center, last_seen) = {
        let state = cache.0.lock().unwrap_or_else(|error| error.into_inner());
        (
            state
                .visible
                .iter()
                .find(|entry| entry.kind == WallpaperKind::Video)
                .cloned(),
            state
                .visible
                .iter()
                .find(|entry| entry.kind == WallpaperKind::Web)
                .cloned(),
            state
                .visible
                .iter()
                .filter(|entry| matches!(entry.kind, WallpaperKind::Video | WallpaperKind::Web))
                .all(|entry| state.posters.contains_key(&entry.path)),
            state
                .active
                .as_ref()
                .map(|active| active.entry.path.clone()),
            state.active.as_ref().map_or(
                0,
                |active| if active.live_ready { active.frames } else { 0 },
            ),
            state
                .active
                .as_ref()
                .map_or(Color32::TRANSPARENT, |active| active.center),
            state.last_seen,
        )
    };
    let card = |entry: &crate::wallpapers::WallpaperEntry| {
        ctx.data(|data| data.get_temp::<Rect>(Id::new(("wallpaper-review-card", entry.id))))
    };
    let click = |raw: &mut egui::RawInput, rect: Rect, pressed: bool| {
        raw.events.push(egui::Event::PointerMoved(rect.center()));
        raw.events.push(egui::Event::PointerButton {
            pos: rect.center(),
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
    };
    match review.phase {
        0 => {
            raw.events.push(egui::Event::PointerGone);
            if posters_ready && video.is_some() && web.is_some() && active_path.is_none() {
                let _ = crate::wallpapers::select(ctx, WallpaperSelection::Builtin(4));
                review.phase = 1;
            }
        }
        1 => {
            if let Some(video) = &video {
                if let Some(rect) = card(video) {
                    raw.events.push(egui::Event::PointerMoved(rect.center()));
                }
                if active_path.as_ref() == Some(&video.path) && active_frames >= 4 {
                    review.phase = 2;
                }
            }
        }
        2 => {
            raw.events.push(egui::Event::PointerGone);
            if active_path.is_none() {
                review.phase = 3;
            }
        }
        3 => {
            if let Some(web) = &web {
                if let Some(rect) = card(web) {
                    raw.events.push(egui::Event::PointerMoved(rect.center()));
                }
                if active_path.as_ref() == Some(&web.path) && active_frames >= 4 {
                    review.phase = 4;
                }
            }
        }
        4 | 5 => {
            if let Some(web) = &web {
                if let Some(rect) = card(web) {
                    click(raw, rect, review.phase == 4);
                    if review.phase == 5 {
                        let now = std::time::Instant::now();
                        ctx.data_mut(|data| {
                            data.insert_temp(
                                Id::new("wallpaper-handoff-start"),
                                (now, now, 0_u32, std::time::Duration::ZERO),
                            )
                        });
                    }
                    review.phase += 1;
                }
            }
        }
        6 => {
            if let Some(web) = &web {
                if crate::wallpapers::catalog(ctx).selected == WallpaperSelection::Imported(web.id)
                {
                    // Test page changes its center to green only for trusted clicks.
                    if active_center.g() > 150 && active_center.r() < 80 && active_center.b() < 130
                    {
                        eprintln!("MBS_GALLERY_CYCLE failed preview received a click");
                        std::process::exit(2);
                    }
                    raw.events.push(egui::Event::PointerGone);
                    if ctx
                        .data(|data| data.get_temp::<bool>(Id::new("wallpaper-handoff-ready")))
                        .unwrap_or(false)
                    {
                        review.phase = 7;
                    }
                }
            }
        }
        7 | 8 => {
            if let Some(rect) =
                ctx.data(|data| data.get_temp::<Rect>(Id::new("wallpaper-review-back")))
            {
                click(raw, rect, review.phase == 7);
                review.phase += 1;
            }
        }
        _ => {
            raw.events.push(egui::Event::PointerGone);
            if last_seen != Some(ctx.input(|input| input.time)) && active_path.is_none() {
                eprintln!("MBS_GALLERY_CYCLE passed static_video=true static_html=true hover_video=true hover_html=true clicks_select_only=true stopped=true");
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }
    ctx.data_mut(|data| data.insert_temp(id, review));
}

#[cfg(debug_assertions)]
pub(crate) fn wallpaper_gallery_posters_ready(ctx: &Context) -> bool {
    let cache = wallpaper_gallery_previews(ctx);
    let state = cache.0.lock().unwrap_or_else(|error| error.into_inner());
    state
        .visible
        .iter()
        .all(|entry| state.posters.contains_key(&entry.path) || state.failed.contains(&entry.path))
}
