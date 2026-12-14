fn load_taskbar_items(
    ctx: &egui::Context,
    shortcuts: Vec<platform::SystemShortcut>,
) -> (Vec<TaskbarItem>, Option<TaskbarItem>) {
    let mut items = vec![TaskbarItem {
        name: "Menú".to_owned(),
        path: None,
        icon: None,
        kind: TaskbarItemKind::Start,
    }];
    let mut pinned_music = None;

    for shortcut in shortcuts {
        let icon = if crate::file_manager::is_file_manager_item(&shortcut.name, Some(&shortcut.path)) {
            Some(crate::app_art::Art::Explorer.texture(ctx))
        } else {
            shortcut.icon.map(|image| {
                ctx.load_texture(format!("system-icon-{}", shortcut.name), image, TextureOptions::LINEAR)
            })
        };
        let item = TaskbarItem {
            name: shortcut.name,
            path: Some(shortcut.path),
            icon,
            kind: TaskbarItemKind::Shortcut,
        };
        if is_music_app(&item.name) {
            pinned_music.get_or_insert(item);
        } else {
            items.push(item);
        }
    }

    (items, pinned_music)
}

fn taskbar_item_key(item: &TaskbarItem) -> String {
    if item.kind == TaskbarItemKind::Start {
        "start".to_owned()
    } else if let Some(path) = &item.path {
        format!("pinned:{}", path.to_string_lossy().to_ascii_lowercase())
    } else {
        format!("pinned:{}", normalize_taskbar_name(&item.name))
    }
}

fn taskbar_app_matches_item(app: &RunningTaskbarApp, item: &TaskbarItem) -> bool {
    let app_name = normalize_taskbar_name(&app.name);
    let process_name = normalize_taskbar_name(app.process_name.trim_end_matches(".exe"));
    let item_name = normalize_taskbar_name(&item.name);
    let path_name = item
        .path
        .as_ref()
        .and_then(|path| path.file_stem())
        .and_then(|name| name.to_str())
        .map(normalize_taskbar_name)
        .unwrap_or_default();

    !item_name.is_empty()
        && (item_name == app_name
            || item_name == process_name
            || path_name == process_name
            || app_name.contains(&item_name)
            || item_name.contains(&app_name))
}

fn normalize_taskbar_name(value: &str) -> String {
    value
        .to_ascii_lowercase()
        .replace(".exe", "")
        .replace("google ", "")
        .replace("microsoft ", "")
        .replace("file ", "")
        .replace(' ', "")
        .replace('-', "")
        .replace('_', "")
}

fn preview_window_titles(item: &TaskbarVisualItem) -> Vec<String> {
    let mut titles = item
        .window_titles
        .iter()
        .filter(|title| !title.trim().is_empty())
        .take(3)
        .cloned()
        .collect::<Vec<_>>();
    if titles.is_empty() {
        titles.push(item.name.clone());
    }
    titles
}

fn install_system_icon_font(ctx: &egui::Context) {
    ctx.set_fonts(system_font_definitions());
}

fn paint_system_glyph(painter: &Painter, center: Pos2, glyph: &str, size: f32, color: Color32) {
    painter.text(
        center,
        Align2::CENTER_CENTER,
        glyph,
        FontId::new(size, FontFamily::Name("system-icons".into())),
        color,
    );
}

fn paint_phosphor_glyph(painter: &Painter, center: Pos2, glyph: &str, size: f32, color: Color32) {
    painter.text(
        center,
        Align2::CENTER_CENTER,
        glyph,
        FontId::proportional(size),
        color,
    );
}

impl DesktopApp {
    fn paint_system_setting_glyph(&self, painter: &Painter, center: Pos2, index: usize, size: f32, color: Color32) {
        match index {
            0 => self.wifi_symbol().draw(painter, center, size, color, true),
            1 => self.bluetooth_icon().draw(painter, center, size, color, true),
            2..=6 => system_icons::Toggle::ALL[index - 2].draw(painter, center, size, color, self.quick_toggles[index]),
            _ => paint_phosphor_glyph(painter, center, egui_phosphor::regular::SHIELD_CHECK, size, color),
        }
    }
}

fn paint_background_icon(
    painter: &Painter,
    app: Option<&BackgroundApp>,
    rect: Rect,
    reveal: f32,
    fallback: Color32,
) {
    if let Some(icon) = app.and_then(|app| app.icon.as_ref()) {
        painter.image(
            icon.id(),
            rect,
            Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
            Color32::from_rgba_unmultiplied(255, 255, 255, (255.0 * reveal) as u8),
        );
    } else {
        paint_system_glyph(
            painter,
            rect.center(),
            "\u{E71D}",
            rect.width() * 0.75,
            fallback,
        );
    }
}

fn shrink_rect_around_center(rect: Rect, scale: f32) -> Rect {
    Rect::from_center_size(rect.center(), rect.size() * scale.clamp(0.0, 1.0))
}

fn submenu_content_amount(amount: f32, opening: bool) -> f32 {
    if opening {
        ease_out_cubic((amount / 0.94).clamp(0.0, 1.0))
    } else {
        ease_out_cubic(((amount - 0.06) / 0.94).clamp(0.0, 1.0))
    }
}

fn paint_vertical_list_scrollbar(
    ui: &mut Ui,
    id: egui::Id,
    viewport: Rect,
    content_height: f32,
    scroll: &mut f32,
    color: Color32,
) -> f32 {
    let max_scroll = (content_height - viewport.height()).max(0.0);
    *scroll = scroll.clamp(0.0, max_scroll);
    if max_scroll <= 0.5 || viewport.width() <= 0.0 || viewport.height() <= 6.0 {
        return 0.0;
    }

    let track = Rect::from_min_max(
        pos2(viewport.right() - 4.0, viewport.top() + 3.0),
        pos2(viewport.right(), viewport.bottom() - 3.0),
    );
    let thumb_height = (track.height() * viewport.height() / content_height)
        .clamp(28.0_f32.min(track.height()), track.height());
    let travel = (track.height() - thumb_height).max(1.0);
    let thumb_top = track.top() + travel * (*scroll / max_scroll);
    let thumb = Rect::from_min_size(
        pos2(track.left(), thumb_top),
        vec2(track.width(), thumb_height),
    );
    let hitbox = track.expand2(vec2(7.0, 2.0)).intersect(viewport);
    let response = ui.interact(hitbox, id, Sense::click_and_drag());
    if response.clicked() || response.dragged() {
        if let Some(pointer) = ui.input(|input| input.pointer.interact_pos()) {
            let ratio = ((pointer.y - track.top() - thumb_height * 0.5) / travel).clamp(0.0, 1.0);
            *scroll = ratio * max_scroll;
        }
    }
    if response.hovered() || response.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    let track_color =
        Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), (color.a() / 3).max(24));
    let thumb_color =
        Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), color.a().max(105));
    let painter = ui
        .painter()
        .with_clip_rect(ui.clip_rect().intersect(viewport));
    painter.rect_filled(track, Rounding::same(2.0), track_color);
    painter.rect_filled(thumb, Rounding::same(2.0), thumb_color);
    max_scroll
}

fn lerp_rect(start: Rect, end: Rect, amount: f32) -> Rect {
    let amount = amount.clamp(0.0, 1.0);
    Rect::from_min_max(
        pos2(
            egui::lerp(start.left()..=end.left(), amount),
            egui::lerp(start.top()..=end.top(), amount),
        ),
        pos2(
            egui::lerp(start.right()..=end.right(), amount),
            egui::lerp(start.bottom()..=end.bottom(), amount),
        ),
    )
}

fn paint_background_app_line(
    painter: &Painter,
    rect: Rect,
    anchor: Pos2,
    align: Align2,
    text: &str,
    size: f32,
    color: Color32,
) {
    let clip = Rect::from_min_max(
        pos2(anchor.x, rect.top()),
        pos2(rect.right() - 6.0, rect.bottom()),
    );
    if !clip.is_positive() {
        return;
    }

    let layout = |label| painter.layout_no_wrap(label, FontId::proportional(size), color);
    let mut galley = layout(text.to_owned());
    if galley.size().x > clip.width() {
        galley = layout("...".to_owned());
        if galley.size().x > clip.width() {
            return;
        }

        // Measure the prefix and dots together so kerning and DPI rounding are included.
        let mut fits = 0;
        let mut too_long = text.chars().count();
        while fits + 1 < too_long {
            let count = (fits + too_long) / 2;
            let mut label = String::with_capacity(count + 3);
            label.extend(text.chars().take(count));
            label.push_str("...");
            let candidate = layout(label);
            if candidate.size().x <= clip.width() {
                galley = candidate;
                fits = count;
            } else {
                too_long = count;
            }
        }
    }
    let pos = align.anchor_size(anchor, galley.size()).min;
    painter.with_clip_rect(clip).galley(pos, galley, color);
}

impl BackgroundApp {
    fn process_label(&self) -> String {
        match self.process_count {
            1 => "1 proceso".into(),
            count => format!("{count} procesos"),
        }
    }
}

fn paint_background_app_text(
    painter: &Painter,
    rect: Rect,
    app: &BackgroundApp,
    foreground: Color32,
    muted: Color32,
) {
    let left = rect.left() + 55.0;
    paint_background_app_line(
        painter,
        rect,
        pos2(left, rect.center().y - 7.0),
        Align2::LEFT_CENTER,
        &app.name,
        11.0,
        foreground,
    );
    paint_background_app_line(
        painter,
        rect,
        pos2(left, rect.center().y + 9.0),
        Align2::LEFT_CENTER,
        &app.process_label(),
        8.8,
        muted,
    );
}

fn paint_small_chevron(painter: &Painter, center: Pos2, expanded: bool, color: Color32) {
    let stroke = Stroke::new(1.2, color);
    let direction = if expanded { -1.0 } else { 1.0 };
    painter.line_segment(
        [
            center + vec2(-3.5, -2.0 * direction),
            center + vec2(0.0, 2.0 * direction),
        ],
        stroke,
    );
    painter.line_segment(
        [
            center + vec2(0.0, 2.0 * direction),
            center + vec2(3.5, -2.0 * direction),
        ],
        stroke,
    );
}


fn paint_sun_icon(painter: &Painter, center: Pos2, color: Color32) {
    painter.circle_stroke(center, 4.2, Stroke::new(1.3, color));
    for index in 0..8 {
        let angle = index as f32 * std::f32::consts::TAU / 8.0;
        let dir = vec2(angle.cos(), angle.sin());
        painter.line_segment(
            [center + dir * 6.7, center + dir * 9.0],
            Stroke::new(1.2, color),
        );
    }
}

fn paint_volume_icon(painter: &Painter, center: Pos2, color: Color32) {
    let stroke = Stroke::new(1.35, color);
    let speaker = vec![
        center + vec2(-7.0, -3.0),
        center + vec2(-3.0, -3.0),
        center + vec2(2.0, -7.0),
        center + vec2(2.0, 7.0),
        center + vec2(-3.0, 3.0),
        center + vec2(-7.0, 3.0),
    ];
    painter.add(Shape::closed_line(speaker, stroke));
    paint_arc(painter, center + vec2(0.0, 0.0), 7.5, -0.28, 0.28, stroke);
}

fn paint_system_slider(
    ui: &mut Ui,
    id: egui::Id,
    rect: Rect,
    value: f32,
    reveal: f32,
) -> Option<f32> {
    let response = ui.interact(rect, id, Sense::click_and_drag());
    let track = Rect::from_center_size(rect.center(), vec2(rect.width(), 5.0));
    let value = value.clamp(0.0, 1.0);
    let pointer_value = response
        .interact_pointer_pos()
        .map(|pos| ((pos.x - track.left()) / track.width()).clamp(0.0, 1.0))
        .unwrap_or(value);
    let display_value = if response.dragged() || response.clicked() {
        pointer_value
    } else {
        value
    };
    let muted = Color32::from_rgba_unmultiplied(42, 48, 64, (62.0 * reveal) as u8);
    let accent = Color32::from_rgba_unmultiplied(91, 116, 202, (218.0 * reveal) as u8);
    ui.painter().rect_filled(track, Rounding::same(3.0), muted);
    let filled = Rect::from_min_max(
        track.min,
        pos2(track.left() + track.width() * display_value, track.bottom()),
    );
    ui.painter()
        .rect_filled(filled, Rounding::same(3.0), accent);
    let knob_center = pos2(
        track.left() + track.width() * display_value,
        track.center().y,
    );
    ui.painter().circle_filled(knob_center, 6.0, accent);
    if response.hovered() || response.dragged() {
        paint_slider_percentage(ui.painter(), knob_center, display_value, reveal);
    }
    if response.drag_stopped() {
        Some(value)
    } else if response.dragged() || response.clicked() {
        Some(pointer_value)
    } else {
        None
    }
}

fn paint_vertical_system_slider(
    ui: &mut Ui,
    id: egui::Id,
    rect: Rect,
    value: f32,
    reveal: f32,
) -> Option<f32> {
    let response = ui.interact(rect, id, Sense::click_and_drag());
    let value = value.clamp(0.0, 1.0);
    let pointer_value = response
        .interact_pointer_pos()
        .map(|pos| ((rect.bottom() - pos.y) / rect.height()).clamp(0.0, 1.0))
        .unwrap_or(value);
    let display_value = if response.dragged() || response.clicked() {
        pointer_value
    } else {
        value
    };
    let muted = Color32::from_rgba_unmultiplied(42, 48, 64, (42.0 * reveal) as u8);
    let fill = Color32::from_rgba_unmultiplied(245, 249, 255, (214.0 * reveal) as u8);
    ui.painter().rect_filled(rect, Rounding::same(17.0), muted);
    let filled = Rect::from_min_max(
        pos2(rect.left(), rect.bottom() - rect.height() * display_value),
        rect.right_bottom(),
    );
    ui.painter()
        .with_clip_rect(filled)
        .rect_filled(rect, Rounding::same(17.0), fill);
    if response.drag_stopped() {
        Some(value)
    } else if response.dragged() || response.clicked() {
        Some(pointer_value)
    } else {
        None
    }
}

fn paint_horizontal_system_slider(
    ui: &mut Ui,
    id: egui::Id,
    rect: Rect,
    value: f32,
    reveal: f32,
) -> Option<f32> {
    let response = ui.interact(rect, id, Sense::click_and_drag());
    let value = value.clamp(0.0, 1.0);
    let pointer_value = response
        .interact_pointer_pos()
        .map(|pos| ((pos.x - rect.left()) / rect.width()).clamp(0.0, 1.0))
        .unwrap_or(value);
    let display_value = if response.dragged() || response.clicked() {
        pointer_value
    } else {
        value
    };
    let muted = Color32::from_rgba_unmultiplied(42, 48, 64, (42.0 * reveal) as u8);
    let fill = Color32::from_rgba_unmultiplied(245, 249, 255, (214.0 * reveal) as u8);
    let rounding = Rounding::same(rect.height() * 0.5);
    ui.painter().rect_filled(rect, rounding, muted);
    let filled = Rect::from_min_max(
        rect.min,
        pos2(rect.left() + rect.width() * display_value, rect.bottom()),
    );
    ui.painter()
        .with_clip_rect(filled)
        .rect_filled(rect, rounding, fill);
    if response.drag_stopped() {
        Some(value)
    } else if response.dragged() || response.clicked() {
        Some(pointer_value)
    } else {
        None
    }
}

fn paint_slider_percentage(painter: &Painter, pointer: Pos2, value: f32, reveal: f32) {
    let rect = Rect::from_center_size(pointer + vec2(0.0, -25.0), vec2(39.0, 19.0));
    painter.rect_filled(
        rect,
        Rounding::same(7.0),
        Color32::from_rgba_unmultiplied(245, 248, 255, (178.0 * reveal) as u8),
    );
    painter.rect_stroke(
        rect,
        Rounding::same(7.0),
        Stroke::new(
            0.7,
            Color32::from_rgba_unmultiplied(255, 255, 255, (160.0 * reveal) as u8),
        ),
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        format!("{}%", (value.clamp(0.0, 1.0) * 100.0).round() as u32),
        FontId::proportional(9.5),
        Color32::from_rgba_unmultiplied(18, 21, 29, (230.0 * reveal) as u8),
    );
}

fn truncate_label(value: &str, max_chars: usize) -> String {
    if value.chars().count() <= max_chars {
        return value.to_owned();
    }
    let mut result = value
        .chars()
        .take(max_chars.saturating_sub(1))
        .collect::<String>();
    result.push_str("...");
    result
}

fn load_wallpaper() -> ColorImage {
    load_builtin_wallpaper(3)
}

fn load_builtin_wallpaper(index: usize) -> ColorImage {
    let image = image::load_from_memory(crate::settings_app::built_in_wallpaper_bytes(index))
        .expect("No se pudo cargar fondo/fondopreliminar.png")
        .to_rgba8();
    let size = [image.width() as usize, image.height() as usize];
    ColorImage::from_rgba_unmultiplied(size, image.as_raw())
}

fn load_wallpaper_from_path(path: &PathBuf) -> Result<ColorImage, image::ImageError> {
    let image = image::open(path)?.to_rgba8();
    let size = [image.width() as usize, image.height() as usize];
    Ok(ColorImage::from_rgba_unmultiplied(size, image.as_raw()))
}

fn paint_wallpaper_tinted(painter: &Painter, rect: Rect, texture: &TextureHandle, tint: Color32) {
    painter.image(
        texture.id(),
        rect,
        Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
        tint,
    );
}

fn display_name(path: &PathBuf) -> String {
    path.file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("archivo")
        .to_owned()
}

fn paint_wallpaper_depth(painter: &Painter, rect: Rect) {
    let mut mesh = Mesh::default();
    let top = Color32::from_rgba_unmultiplied(255, 255, 255, 7);
    let bottom = Color32::from_rgba_unmultiplied(42, 69, 128, 22);
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(mesh));
}

fn desktop_item_rect(pos: Pos2) -> Rect {
    Rect::from_min_size(pos, vec2(DESKTOP_ITEM_WIDTH, DESKTOP_ITEM_HEIGHT))
}

#[cfg(test)]
fn desktop_usable_rect(desktop_rect: Rect) -> Rect {
    let settings = settings_app::AppliedTaskbarSettings::default();
    reserve_taskbar_space(
        desktop_rect,
        shelf_layout(desktop_rect, settings, 1, false).bar,
        settings.edge_position,
        8.0,
    )
}

#[cfg(debug_assertions)]
fn desktop_grid_position(index: usize, usable: Rect, occupied: &[Pos2]) -> Pos2 {
    let rows = desktop_grid_rows(usable);
    let total = desktop_grid_total_cells(usable).max(1);
    find_free_desktop_grid_position(index.min(total - 1), usable, occupied)
        .unwrap_or_else(|| desktop_grid_cell_position(index / rows, index % rows, usable))
}

fn snap_desktop_position(pos: Pos2, usable: Rect, occupied: &[Pos2]) -> Pos2 {
    let (_, rows, _) = desktop_grid_metrics(usable);
    let cell = desktop_cell_at(pos, usable);
    let start = cell.col.saturating_mul(rows).saturating_add(cell.row);

    find_free_desktop_grid_position(start, usable, occupied)
        .unwrap_or_else(|| constrain_desktop_position(pos, usable))
}

fn find_free_desktop_grid_position(start: usize, usable: Rect, occupied: &[Pos2]) -> Option<Pos2> {
    let total = desktop_grid_total_cells(usable);
    if total == 0 {
        return None;
    }

    for offset in 0..total {
        let index = (start + offset) % total;
        let candidate = desktop_grid_position_by_index(index, usable);
        if !desktop_position_is_occupied(candidate, occupied) {
            return Some(candidate);
        }
    }

    None
}

fn desktop_grid_position_by_index(index: usize, usable: Rect) -> Pos2 {
    let rows = desktop_grid_rows(usable);
    desktop_grid_cell_position(index / rows, index % rows, usable)
}

fn desktop_grid_cell_position(col: usize, row: usize, usable: Rect) -> Pos2 {
    let cell = desktop_grid_cell_rect(col, row, usable);
    let centered = cell.min
        + vec2(
            (cell.width() - DESKTOP_ITEM_WIDTH) * 0.5,
            (cell.height() - DESKTOP_ITEM_HEIGHT) * 0.5,
        );
    constrain_desktop_position(centered, usable)
}

fn desktop_grid_size() -> Vec2 {
    Vec2::splat(DESKTOP_GRID_PITCH)
}

fn desktop_grid_metrics(usable: Rect) -> (usize, usize, Vec2) {
    let content = desktop_grid_bounds(usable);
    let target = desktop_grid_size().x;
    let cols = (content.width() / target).floor().max(1.0) as usize;
    let rows = (content.height() / target).floor().max(1.0) as usize;
    // Grow both axes together. Remaining space is shared by the gutters,
    // instead of accumulating as an unused strip after the final row/column.
    let side = (content.width() / cols as f32)
        .min(content.height() / rows as f32)
        .max(1.0);
    (cols, rows, Vec2::splat(side))
}

fn desktop_grid_inset(usable: Rect) -> f32 {
    DESKTOP_GRID_MARGIN
        .min(((usable.width().min(usable.height()) - DESKTOP_ITEM_WIDTH) * 0.5).max(0.0))
}

fn desktop_grid_bounds(usable: Rect) -> Rect {
    Rect::from_min_max(
        usable.min + Vec2::splat(desktop_grid_inset(usable)),
        usable.max,
    )
}

fn desktop_grid_step(usable: Rect) -> Vec2 {
    let (cols, rows, cell) = desktop_grid_metrics(usable);
    let bounds = desktop_grid_bounds(usable);
    vec2(
        if cols > 1 {
            (bounds.width() - cell.x) / (cols - 1) as f32
        } else {
            cell.x
        },
        if rows > 1 {
            (bounds.height() - cell.y) / (rows - 1) as f32
        } else {
            cell.y
        },
    )
}

fn desktop_grid_cell_rect(col: usize, row: usize, usable: Rect) -> Rect {
    let (_, _, cell) = desktop_grid_metrics(usable);
    let step = desktop_grid_step(usable);
    Rect::from_min_size(
        desktop_grid_bounds(usable).min + vec2(col as f32 * step.x, row as f32 * step.y),
        cell,
    )
}

fn desktop_grid_rows(usable: Rect) -> usize {
    desktop_grid_metrics(usable).1
}

fn desktop_grid_cols(usable: Rect) -> usize {
    desktop_grid_metrics(usable).0
}

fn desktop_grid_total_cells(usable: Rect) -> usize {
    desktop_grid_rows(usable).saturating_mul(desktop_grid_cols(usable))
}

fn desktop_position_is_occupied(candidate: Pos2, occupied: &[Pos2]) -> bool {
    let candidate_rect = desktop_item_rect(candidate).shrink2(vec2(4.0, 4.0));
    occupied
        .iter()
        .any(|pos| candidate_rect.intersects(desktop_item_rect(*pos).shrink2(vec2(4.0, 4.0))))
}

fn constrain_desktop_position(pos: Pos2, usable: Rect) -> Pos2 {
    pos2(
        pos.x.clamp(
            usable.left(),
            (usable.right() - DESKTOP_ITEM_WIDTH).max(usable.left()),
        ),
        pos.y.clamp(
            usable.top(),
            (usable.bottom() - DESKTOP_ITEM_HEIGHT).max(usable.top()),
        ),
    )
}

fn desktop_drop_target(
    items: &[DesktopItem],
    selected: &HashSet<String>,
    visible: &HashSet<String>,
    pointer: Pos2,
) -> Option<DesktopDropTarget> {
    items
        .iter()
        .filter(|item| visible.contains(&item.key) && !selected.contains(&item.key))
        .find(|item| desktop_item_rect(item.pos).expand(8.0).contains(pointer))
        .map(|item| {
            let kind = if item.is_dir {
                DesktopDropKind::MoveToFolder
            } else if desktop_item_is_app(item) {
                DesktopDropKind::OpenWithApp
            } else {
                DesktopDropKind::Copy
            };
            DesktopDropTarget {
                name: item.name.clone(),
                path: item.path.clone(),
                rect: desktop_item_rect(item.pos),
                kind,
            }
        })
}

fn desktop_item_is_app(item: &DesktopItem) -> bool {
    item.path
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "exe" | "lnk" | "url" | "appref-ms"
            )
        })
}

fn paint_selection_rect(painter: &Painter, rect: Rect) {
    if rect.width().abs() < 2.0 || rect.height().abs() < 2.0 {
        return;
    }
    painter.rect_filled(
        rect,
        Rounding::same(4.0),
        Color32::from_rgba_unmultiplied(102, 132, 219, 58),
    );
    painter.rect_stroke(
        rect,
        Rounding::same(4.0),
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(102, 132, 219, 145)),
    );
}

fn paint_desktop_item(painter: &Painter, item: &DesktopItem, selected: bool, icon_size: f32) {
    paint_desktop_item_at(painter, item, item.visual_pos, selected, 1.0, icon_size);
}

fn paint_desktop_selection(painter: &Painter, rect: Rect, opacity: f32) {
    painter.rect_filled(
        rect.shrink2(vec2(3.0, 2.0)),
        Rounding::same(5.0),
        Color32::from_rgba_unmultiplied(102, 132, 219, (62.0 * opacity) as u8),
    );
}

fn paint_desktop_item_at(
    painter: &Painter,
    item: &DesktopItem,
    pos: Pos2,
    selected: bool,
    opacity: f32,
    icon_size: f32,
) {
    let opacity = opacity.clamp(0.0, 1.0);
    let rect = desktop_item_rect(pos);
    if selected {
        paint_desktop_selection(painter, rect, opacity);
    }

    let icon_rect = Rect::from_center_size(
        pos2(rect.center().x, rect.top() + 28.0),
        Vec2::splat(icon_size),
    );
    if item.is_dir {
        crate::app_art::Art::folder(painter.ctx(), &item.launch_path)
            .paint(painter, icon_rect, opacity);
    } else if let Some(icon) = &item.icon {
        painter.image(
            icon.id(),
            icon_rect,
            Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
            Color32::from_rgba_unmultiplied(255, 255, 255, (255.0 * opacity) as u8),
        );
    } else {
        paint_missing_icon(painter, icon_rect, opacity);
    }

    let label_pos = pos2(rect.center().x, rect.top() + 56.0);
    paint_app_drawer_label(
        painter,
        label_pos + vec2(0.8, 0.8),
        &item.name,
        DESKTOP_ITEM_WIDTH,
        11.5,
        Color32::from_rgba_unmultiplied(0, 0, 0, (150.0 * opacity) as u8),
    );
    paint_app_drawer_label(
        painter,
        label_pos,
        &item.name,
        DESKTOP_ITEM_WIDTH,
        11.5,
        Color32::from_rgba_unmultiplied(248, 252, 255, (235.0 * opacity) as u8),
    );
}

fn paint_desktop_drop_target(painter: &Painter, target: &DesktopDropTarget) {
    painter.rect_filled(
        target.rect.expand(5.0),
        Rounding::same(4.0),
        Color32::from_rgba_unmultiplied(102, 132, 219, 54),
    );
    painter.rect_stroke(
        target.rect.expand(5.0),
        Rounding::same(4.0),
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(102, 132, 219, 120)),
    );
}

fn paint_desktop_drop_hint(painter: &Painter, pos: Pos2, target: &DesktopDropTarget) {
    let text = "Soltar para elegir".to_owned();
    let width = (text.chars().count() as f32 * 7.2 + 34.0).clamp(76.0, 210.0);
    let rect = Rect::from_min_size(pos, vec2(width, 25.0));

    painter.rect_filled(
        rect.translate(vec2(1.5, 2.0)),
        Rounding::same(2.0),
        Color32::from_rgba_unmultiplied(0, 0, 0, 45),
    );
    painter.rect_filled(
        rect,
        Rounding::same(2.0),
        Color32::from_rgba_unmultiplied(255, 255, 255, 244),
    );
    painter.rect_stroke(
        rect,
        Rounding::same(2.0),
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(190, 200, 216, 180)),
    );

    let symbol = match target.kind {
        DesktopDropKind::MoveToFolder => "->",
        DesktopDropKind::OpenWithApp | DesktopDropKind::Copy => "+",
    };
    painter.text(
        pos2(rect.left() + 14.0, rect.center().y),
        Align2::CENTER_CENTER,
        symbol,
        FontId::proportional(18.0),
        Color32::from_rgba_unmultiplied(18, 24, 34, 235),
    );
    painter.text(
        pos2(rect.left() + 28.0, rect.center().y),
        Align2::LEFT_CENTER,
        text,
        FontId::proportional(15.0),
        Color32::from_rgba_unmultiplied(0, 78, 210, 245),
    );
}

#[derive(Clone, Copy)]
struct SystemSurfacePalette {
    shell: Color32,
    card: Color32,
    soft: Color32,
    foreground: Color32,
    muted: Color32,
    border: Color32,
    accent: Color32,
}

fn mix_system_color(first: Color32, second: Color32, amount: f32) -> Color32 {
    let amount = amount.clamp(0.0, 1.0);
    Color32::from_rgb(
        egui::lerp(first.r() as f32..=second.r() as f32, amount).round() as u8,
        egui::lerp(first.g() as f32..=second.g() as f32, amount).round() as u8,
        egui::lerp(first.b() as f32..=second.b() as f32, amount).round() as u8,
    )
}

fn fade_system_color(color: Color32, amount: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(
        color.r(),
        color.g(),
        color.b(),
        ((color.a() as f32) * amount.clamp(0.0, 1.0)).round() as u8,
    )
}

fn color_is_dark(color: Color32) -> bool {
    let luminance =
        (0.2126 * color.r() as f32 + 0.7152 * color.g() as f32 + 0.0722 * color.b() as f32) / 255.0;
    luminance < 0.52
}

/// Ink for an accent-filled control, including custom pale or saturated accents.
fn system_accent_foreground(accent: Color32) -> Color32 {
    let luminance = |color: Color32| {
        let linear = |channel: u8| {
            let value = channel as f32 / 255.0;
            if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(color.r()) + 0.7152 * linear(color.g()) + 0.0722 * linear(color.b())
    };
    let dark = Color32::from_rgb(17, 22, 30);
    let light = Color32::WHITE;
    let background = luminance(accent);
    let contrast = |ink| {
        let foreground = luminance(ink);
        (background.max(foreground) + 0.05) / (background.min(foreground) + 0.05)
    };
    if contrast(light) >= contrast(dark) {
        light
    } else {
        dark
    }
}

fn system_surface_palette(
    appearance: &crate::settings_app::SystemAppearance,
) -> SystemSurfacePalette {
    use crate::settings_app::SettingsSurfaceMode;

    let dark = appearance.dark;
    let default_shell = if dark {
        Color32::from_rgb(29, 34, 44)
    } else {
        Color32::from_rgb(219, 228, 240)
    };
    let default_card = if dark {
        Color32::from_rgb(46, 53, 67)
    } else {
        Color32::from_rgb(249, 251, 255)
    };
    let default_soft = if dark {
        Color32::from_rgb(57, 65, 81)
    } else {
        Color32::from_rgb(235, 242, 250)
    };
    let default_fg = if dark {
        Color32::from_rgb(241, 244, 249)
    } else {
        Color32::from_rgb(20, 25, 34)
    };
    let default_muted = if dark {
        Color32::from_rgb(183, 190, 202)
    } else {
        Color32::from_rgb(73, 84, 101)
    };

    let (shell, card, soft, foreground, muted, border) = match appearance.surface_mode {
        SettingsSurfaceMode::Glass => (
            Color32::from_rgba_unmultiplied(
                default_shell.r(),
                default_shell.g(),
                default_shell.b(),
                if dark { 182 } else { 154 },
            ),
            Color32::from_rgba_unmultiplied(
                default_card.r(),
                default_card.g(),
                default_card.b(),
                if dark { 230 } else { 236 },
            ),
            Color32::from_rgba_unmultiplied(
                default_soft.r(),
                default_soft.g(),
                default_soft.b(),
                if dark { 218 } else { 225 },
            ),
            default_fg,
            default_muted,
            Color32::from_rgba_unmultiplied(
                if dark { 238 } else { 255 },
                if dark { 242 } else { 255 },
                if dark { 248 } else { 255 },
                if dark { 72 } else { 142 },
            ),
        ),
        SettingsSurfaceMode::Diffuse => {
            let amount = (appearance.diffuse_amount / 100.0).clamp(0.0, 1.0);
            let tint = appearance.diffuse_tint.unwrap_or_else(|| {
                if dark {
                    Color32::from_rgb(74, 92, 128)
                } else {
                    Color32::from_rgb(191, 211, 238)
                }
            });
            let shell = mix_system_color(default_shell, tint, 0.36 + amount * 0.38);
            let card = mix_system_color(default_card, tint, 0.10 + amount * 0.20);
            let soft = mix_system_color(default_soft, tint, 0.16 + amount * 0.24);
            (
                Color32::from_rgba_unmultiplied(
                    shell.r(),
                    shell.g(),
                    shell.b(),
                    (198.0 + amount * 50.0).round() as u8,
                ),
                Color32::from_rgba_unmultiplied(
                    card.r(),
                    card.g(),
                    card.b(),
                    (234.0 + amount * 18.0).round() as u8,
                ),
                Color32::from_rgba_unmultiplied(
                    soft.r(),
                    soft.g(),
                    soft.b(),
                    (228.0 + amount * 24.0).round() as u8,
                ),
                default_fg,
                default_muted,
                Color32::from_rgba_unmultiplied(
                    if dark { 235 } else { 255 },
                    if dark { 240 } else { 255 },
                    if dark { 248 } else { 255 },
                    (72.0 + amount * 72.0).round() as u8,
                ),
            )
        }
        SettingsSurfaceMode::Solid => {
            let shell = appearance.solid_color;
            let solid_is_dark = color_is_dark(shell);
            let foreground = if solid_is_dark {
                Color32::from_rgb(247, 249, 252)
            } else {
                Color32::from_rgb(17, 22, 30)
            };
            let muted = if solid_is_dark {
                Color32::from_rgb(215, 221, 231)
            } else {
                Color32::from_rgb(66, 75, 88)
            };
            let card = mix_system_color(
                shell,
                if solid_is_dark {
                    Color32::from_rgb(255, 255, 255)
                } else {
                    Color32::from_rgb(0, 0, 0)
                },
                if solid_is_dark { 0.13 } else { 0.045 },
            );
            let soft = mix_system_color(
                shell,
                if solid_is_dark {
                    Color32::from_rgb(255, 255, 255)
                } else {
                    Color32::from_rgb(0, 0, 0)
                },
                if solid_is_dark { 0.22 } else { 0.09 },
            );
            (
                Color32::from_rgba_unmultiplied(shell.r(), shell.g(), shell.b(), 252),
                Color32::from_rgba_unmultiplied(card.r(), card.g(), card.b(), 252),
                Color32::from_rgba_unmultiplied(soft.r(), soft.g(), soft.b(), 252),
                foreground,
                muted,
                Color32::from_rgba_unmultiplied(
                    if solid_is_dark { 255 } else { 0 },
                    if solid_is_dark { 255 } else { 0 },
                    if solid_is_dark { 255 } else { 0 },
                    if solid_is_dark { 92 } else { 54 },
                ),
            )
        }
    };

    SystemSurfacePalette {
        shell,
        card,
        soft,
        foreground,
        muted,
        border,
        accent: appearance.accent,
    }
}

fn system_music_glass_color(reveal: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(150, 158, 170, (4.0 * reveal) as u8)
}

fn tray_pressed_center(center: Pos2, press: f32) -> Pos2 {
    center + vec2(0.0, ease_out_cubic(press.clamp(0.0, 1.0)) * 1.2)
}

fn paint_music_button(
    painter: &Painter,
    rect: Rect,
    reveal: f32,
    press: f32,
    icon: Option<&TextureHandle>,
    source_kind: MediaSourceKind,
    active: bool,
    icon_scale: f32,
) {
    let press = ease_out_cubic(press.clamp(0.0, 1.0));
    let center = rect.center() + vec2(0.0, press * 1.5);
    let radius = rect.width() * 0.5;
    painter.circle_filled(center, radius, system_music_glass_color(reveal));
    if active {
        painter.circle_stroke(
            center,
            radius - 0.5,
            Stroke::new(
                1.0,
                Color32::from_rgba_unmultiplied(255, 255, 255, (230.0 * reveal) as u8),
            ),
        );
    }

    let icon_size = 34.0 * icon_scale.max(0.1) * (1.0 - press * 0.1);
    if source_kind == MediaSourceKind::YouTubeMusic {
        paint_youtube_music_logo(painter, center, reveal, icon_size);
    } else if source_kind == MediaSourceKind::Spotify {
        paint_spotify_logo(painter, center, reveal, icon_size);
    } else if let Some(texture) = icon {
        painter.image(
            texture.id(),
            Rect::from_center_size(center, Vec2::splat(icon_size)),
            Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
            Color32::from_rgba_unmultiplied(255, 255, 255, (255.0 * reveal) as u8),
        );
    } else {
        painter.circle_filled(
            center,
            icon_size * 0.5,
            Color32::from_rgba_unmultiplied(151, 78, 244, (230.0 * reveal) as u8),
        );
        paint_music_note(painter, center, (245.0 * reveal) as u8);
    }
}

fn paint_spotify_logo(painter: &Painter, center: Pos2, reveal: f32, size: f32) {
    let green = Color32::from_rgba_unmultiplied(30, 215, 96, (255.0 * reveal) as u8);
    let ink = Color32::from_rgba_unmultiplied(18, 18, 18, (255.0 * reveal) as u8);
    painter.circle_filled(center, size * 0.5, green);
    for (offset, width, weight) in [
        (-0.14, 0.60, 0.075),
        (0.04, 0.51, 0.062),
        (0.20, 0.41, 0.052),
    ] {
        let half = size * width * 0.5;
        let points = (0..=20)
            .map(|step| {
                let x = -half + 2.0 * half * step as f32 / 20.0;
                let curve = 0.085 * size * (x / half).powi(2);
                center + vec2(x, offset * size + curve)
            })
            .collect();
        painter.add(Shape::line(points, Stroke::new(size * weight, ink)));
    }
}

fn paint_youtube_music_logo(painter: &Painter, center: Pos2, reveal: f32, size: f32) {
    let red = Color32::from_rgba_unmultiplied(255, 0, 52, (255.0 * reveal) as u8);
    let white = Color32::from_rgba_unmultiplied(255, 255, 255, (245.0 * reveal) as u8);
    let radius = size * 0.5;
    painter.circle_filled(center, radius, red);
    painter.circle_stroke(center, radius * 0.63, Stroke::new(1.4, white));
    let triangle = vec![
        center + vec2(-3.2, -5.3),
        center + vec2(-3.2, 5.3),
        center + vec2(6.0, 0.0),
    ];
    painter.add(Shape::convex_polygon(triangle, white, Stroke::NONE));
}

fn paint_music_note(painter: &Painter, center: Pos2, alpha: u8) {
    let color = Color32::from_rgba_unmultiplied(255, 255, 255, alpha);
    painter.line_segment(
        [center + vec2(2.5, -9.0), center + vec2(2.5, 5.0)],
        Stroke::new(2.0, color),
    );
    painter.line_segment(
        [center + vec2(2.5, -9.0), center + vec2(9.0, -6.5)],
        Stroke::new(2.0, color),
    );
    painter.circle_filled(center + vec2(-1.3, 6.6), 4.2, color);
}

fn paint_media_control(
    painter: &Painter,
    center: Pos2,
    index: usize,
    is_playing: bool,
    color: Color32,
) {
    let stroke = Stroke::new(1.6, color);
    match index {
        0 => {
            painter.line_segment([center + vec2(-5.0, 0.0), center + vec2(4.0, -7.0)], stroke);
            painter.line_segment([center + vec2(-5.0, 0.0), center + vec2(4.0, 7.0)], stroke);
        }
        1 => {
            if is_playing {
                painter.line_segment(
                    [center + vec2(-3.0, -7.0), center + vec2(-3.0, 7.0)],
                    Stroke::new(2.1, color),
                );
                painter.line_segment(
                    [center + vec2(3.0, -7.0), center + vec2(3.0, 7.0)],
                    Stroke::new(2.1, color),
                );
            } else {
                painter.add(Shape::convex_polygon(
                    vec![
                        center + vec2(-4.0, -7.0),
                        center + vec2(-4.0, 7.0),
                        center + vec2(6.0, 0.0),
                    ],
                    color,
                    Stroke::NONE,
                ));
            }
        }
        _ => {
            painter.line_segment([center + vec2(5.0, 0.0), center + vec2(-4.0, -7.0)], stroke);
            painter.line_segment([center + vec2(5.0, 0.0), center + vec2(-4.0, 7.0)], stroke);
        }
    }
}

fn is_music_app(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    [
        "spotify",
        "youtube music",
        "yt music",
        "apple music",
        "amazon music",
        "media player",
        "groove",
        "musicbee",
        "itunes",
        "foobar",
        "winamp",
        "aimp",
        "tidal",
        "deezer",
        "vlc",
    ]
    .iter()
    .any(|candidate| name.contains(candidate))
        || name == "music"
        || name == "música"
}

fn truncate_text(text: &str, max_chars: usize) -> String {
    let mut chars = text.chars();
    let shortened = chars.by_ref().take(max_chars).collect::<String>();
    if chars.next().is_some() {
        format!("{shortened}...")
    } else {
        shortened
    }
}

fn notification_message_parts(message: &str) -> (&str, &str) {
    message.split_once(" - ").unwrap_or((message, ""))
}

fn notification_time_label(created: i64) -> String {
    if created <= 0 {
        return String::new();
    }

    let unix_seconds = (created - 116_444_736_000_000_000) / 10_000_000;
    chrono::DateTime::<chrono::Utc>::from_timestamp(unix_seconds, 0)
        .map(|time| {
            time.with_timezone(&chrono::Local)
                .format("%H:%M")
                .to_string()
        })
        .unwrap_or_default()
}

fn media_track_key(media: &MediaSnapshot) -> String {
    format!(
        "{}|{}|{}",
        media.source_id.trim(),
        media.title.trim(),
        media.end
    )
}

fn thumbnail_signature(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in bytes {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn days_in_month(year: i32, month: u32) -> u32 {
    let (next_year, next_month) = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };

    chrono::NaiveDate::from_ymd_opt(next_year, next_month, 1)
        .and_then(|date| date.pred_opt())
        .map(|date| date.day())
        .unwrap_or(30)
}

fn push_notification_rect(desktop_rect: Rect, reveal: f32, pill: f32, expanded: f32) -> Rect {
    let reveal = ease_out_cubic(reveal.clamp(0.0, 1.0));
    let pill = ease_out_cubic(pill.clamp(0.0, 1.0));
    let expanded = ease_out_cubic(expanded.clamp(0.0, 1.0));
    let circle = 52.0;
    let pill_width = 410.0_f32.min(desktop_rect.width() - 26.0);
    let width = egui::lerp(circle..=pill_width, pill);
    let height = egui::lerp(circle..=54.0, pill) + (148.0 - 54.0) * expanded;
    let visible_top = 18.0;
    let top = egui::lerp(-height..=visible_top, reveal);
    let left = if pill < 0.999 {
        desktop_rect.center().x - width * 0.5
    } else {
        desktop_rect.center().x - pill_width * 0.5
    };

    Rect::from_min_size(pos2(left, top), vec2(width, height))
}

fn round_image_corners(image: &mut image::RgbaImage, radius_ratio: f32) {
    let width = image.width() as f32;
    let height = image.height() as f32;
    let radius = width.min(height) * radius_ratio;
    if radius <= 0.0 {
        return;
    }

    for (x, y, pixel) in image.enumerate_pixels_mut() {
        let x = x as f32 + 0.5;
        let y = y as f32 + 0.5;
        let corner_x = if x < radius {
            radius
        } else if x > width - radius {
            width - radius
        } else {
            x
        };
        let corner_y = if y < radius {
            radius
        } else if y > height - radius {
            height - radius
        } else {
            y
        };
        let distance = ((x - corner_x).powi(2) + (y - corner_y).powi(2)).sqrt();
        let coverage = (radius + 0.5 - distance).clamp(0.0, 1.0);
        pixel[3] = (pixel[3] as f32 * coverage) as u8;
    }
}

fn format_media_time(ticks: i64) -> String {
    let seconds = ticks.max(0) / 10_000_000;
    let minutes = seconds / 60;
    let seconds = seconds % 60;
    format!("{minutes}:{seconds:02}")
}

fn paint_chevron_up(painter: &Painter, center: Pos2, color: Color32) {
    paint_chevron_up_scaled(painter, center, color, 1.0);
}

fn paint_chevron_up_scaled(painter: &Painter, center: Pos2, color: Color32, scale: f32) {
    paint_phosphor_glyph(
        painter,
        center,
        egui_phosphor::regular::CARET_UP,
        15.0 * scale,
        color,
    );
}

fn paint_wifi_icon_scaled(painter: &Painter, center: Pos2, connected: bool, color: Color32, scale: f32) {
    use system_icons::Wifi;
    let state = if connected { Wifi::Connected(3) } else { Wifi::Disconnected };
    state.draw(painter, center, 20.0 * scale, color, false);
}

fn paint_wifi_strength_bars(painter: &Painter, origin: Pos2, signal: u8, color: Color32) {
    let active = ((signal as f32 / 100.0) * 4.0).ceil().clamp(1.0, 4.0) as usize;
    for index in 0..4 {
        let height = 4.0 + index as f32 * 3.0;
        let rect = Rect::from_min_size(
            pos2(origin.x + index as f32 * 4.8, origin.y - height),
            vec2(3.2, height),
        );
        let alpha = if index < active { color.a() } else { 52 };
        painter.rect_filled(
            rect,
            Rounding::same(1.4),
            Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha),
        );
    }
}

fn paint_arrow_left(painter: &Painter, center: Pos2, color: Color32) {
    painter.line_segment(
        [center + vec2(8.0, -8.0), center + vec2(-3.0, 0.0)],
        Stroke::new(2.0, color),
    );
    painter.line_segment(
        [center + vec2(-3.0, 0.0), center + vec2(8.0, 8.0)],
        Stroke::new(2.0, color),
    );
}

fn paint_bell_icon_scaled(painter: &Painter, center: Pos2, color: Color32, scale: f32) {
    system_icons::bell(painter, center, 20.0 * scale, color, false, false, None);
}

fn paint_arc(
    painter: &Painter,
    center: Pos2,
    radius: f32,
    start_pi: f32,
    end_pi: f32,
    stroke: Stroke,
) {
    let points = (0..=18)
        .map(|index| {
            let amount = index as f32 / 18.0;
            let angle = std::f32::consts::PI * egui::lerp(start_pi..=end_pi, amount);
            pos2(
                center.x + angle.cos() * radius,
                center.y + angle.sin() * radius,
            )
        })
        .collect::<Vec<_>>();
    painter.add(Shape::line(points, stroke));
}

fn paint_taskbar_item(
    painter: &Painter,
    slot: Rect,
    menu_open: bool,
    hover_amount: f32,
    item: &TaskbarVisualItem,
    reveal: f32,
    press: f32,
) {
    let press = ease_out_cubic(press.clamp(0.0, 1.0));
    let hover_amount = ease_out_cubic(hover_amount.clamp(0.0, 1.0));
    let base_slot = slot;
    let lift = -1.4 * hover_amount + press * 2.0;
    let slot = slot.translate(vec2(0.0, lift));
    let alpha = |value: u8| ((value as f32) * reveal) as u8;

    let scale = 1.0 + 0.075 * hover_amount - press * 0.13;
    let slot_scale = base_slot.width() / ICON_SLOT;
    let icon_rect =
        Rect::from_center_size(slot.center(), Vec2::splat(ICON_SIZE * slot_scale * scale));
    match item.kind {
        TaskbarItemKind::Start => system_icons::home(
            painter, icon_rect, reveal, (item.key == "start").then_some(menu_open),
        ),
        TaskbarItemKind::Shortcut => {
            if item.key == "system:settings" {
                crate::app_art::Art::Settings.paint(painter, icon_rect, reveal);
            } else if crate::file_manager::is_file_manager_item(&item.name, item.path.as_ref()) {
                crate::app_art::Art::Explorer.paint(painter, icon_rect, reveal);
            } else if let Some(texture) = &item.icon {
                painter.image(
                    texture.id(),
                    icon_rect,
                    Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
                    Color32::from_rgba_unmultiplied(255, 255, 255, alpha(255)),
                );
            } else {
                paint_missing_icon(painter, icon_rect, reveal);
            }
        }
    }

    if item.open_count > 0 {
        paint_taskbar_running_indicator(painter, base_slot, hover_amount, reveal);
    }
}

fn paint_taskbar_running_indicator(painter: &Painter, slot: Rect, hover_amount: f32, reveal: f32) {
    let width = egui::lerp(6.0..=19.0, hover_amount);
    let indicator =
        Rect::from_center_size(pos2(slot.center().x, slot.bottom() - 3.5), vec2(width, 3.2));
    painter.rect_filled(
        indicator,
        Rounding::same(2.0),
        Color32::from_rgba_unmultiplied(102, 132, 219, (210.0 * reveal) as u8),
    );
}

fn paint_taskbar_preview_card(
    painter: &Painter,
    rect: Rect,
    item: &TaskbarVisualItem,
    title: &str,
    hovered: bool,
    close_hovered: bool,
    amount: f32,
    thumbnail: Option<&NativeWindowPreview>,
) {
    let alpha = |value: u8| ((value as f32) * amount) as u8;
    let hover = if hovered { 1.0 } else { 0.0 };
    painter.rect_filled(
        rect,
        Rounding::same(10.0),
        Color32::from_rgba_unmultiplied(246, 247, 249, alpha(255)),
    );
    painter.rect_stroke(
        rect,
        Rounding::same(10.0),
        Stroke::new(
            1.0,
            Color32::from_rgba_unmultiplied(255, 255, 255, alpha((150.0 + hover * 70.0) as u8)),
        ),
    );

    let header = Rect::from_min_max(
        rect.min + vec2(8.0, 6.0),
        pos2(rect.right() - 8.0, rect.top() + 28.0),
    );
    let icon_rect =
        Rect::from_center_size(header.left_center() + vec2(9.0, 0.0), Vec2::splat(15.0));
    if item.key == "system:settings" {
        crate::app_art::Art::Settings.paint(painter, icon_rect, amount);
    } else if crate::file_manager::is_file_manager_item(&item.name, item.path.as_ref()) {
        crate::app_art::Art::Explorer.paint(painter, icon_rect, amount);
    } else if let Some(texture) = &item.icon {
        painter.image(
            texture.id(),
            icon_rect,
            Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
            Color32::from_rgba_unmultiplied(255, 255, 255, alpha(255)),
        );
    }
    painter
        .with_clip_rect(Rect::from_min_max(
            header.min,
            pos2(
                taskbar_preview_close_rect(rect).left() - 3.0,
                header.bottom(),
            ),
        ))
        .text(
            header.left_center() + vec2(21.0, 0.0),
            Align2::LEFT_CENTER,
            title,
            FontId::proportional(10.5),
            Color32::from_rgba_unmultiplied(35, 38, 45, alpha(245)),
        );

    let close = taskbar_preview_close_rect(rect);
    if close_hovered {
        painter.circle_filled(
            close.center(),
            9.0,
            Color32::from_rgba_unmultiplied(224, 72, 72, alpha(235)),
        );
    }
    painter.text(
        close.center(),
        Align2::CENTER_CENTER,
        egui_phosphor::regular::X,
        FontId::proportional(11.5),
        if close_hovered {
            Color32::from_rgba_unmultiplied(255, 255, 255, alpha(255))
        } else {
            Color32::from_rgba_unmultiplied(70, 73, 80, alpha(220))
        },
    );

    let preview = Rect::from_min_max(
        pos2(rect.left() + 7.0, header.bottom() + 1.0),
        rect.right_bottom() - vec2(7.0, 7.0),
    );
    if let Some(thumbnail) = thumbnail {
        thumbnail.paint(painter, preview, amount);
    } else if item.key == "system:settings" {
        paint_settings_taskbar_thumbnail(painter, preview, amount);
    } else if crate::file_manager::is_file_manager_item(&item.name, item.path.as_ref()) {
        paint_explorer_taskbar_thumbnail(painter, preview, amount);
    } else {
        paint_generic_taskbar_thumbnail(painter, preview, item, amount);
    }
}

fn taskbar_preview_close_rect(card: Rect) -> Rect {
    Rect::from_center_size(
        pos2(card.right() - 14.0, card.top() + 16.5),
        Vec2::splat(22.0),
    )
}

fn paint_explorer_taskbar_thumbnail(painter: &Painter, rect: Rect, amount: f32) {
    let alpha = |value: u8| ((value as f32) * amount) as u8;
    painter.rect_filled(
        rect,
        Rounding::same(6.0),
        Color32::from_rgba_unmultiplied(255, 255, 253, alpha(255)),
    );
    let top = Rect::from_min_max(rect.min, pos2(rect.right(), rect.top() + 19.0));
    painter.rect_filled(
        top,
        Rounding {
            nw: 6.0,
            ne: 6.0,
            sw: 0.0,
            se: 0.0,
        },
        Color32::from_rgba_unmultiplied(244, 243, 239, alpha(255)),
    );
    let sidebar = Rect::from_min_max(
        pos2(rect.left(), top.bottom()),
        pos2(rect.left() + rect.width() * 0.25, rect.bottom()),
    );
    painter.rect_filled(
        sidebar,
        Rounding {
            nw: 0.0,
            ne: 0.0,
            sw: 6.0,
            se: 0.0,
        },
        Color32::from_rgba_unmultiplied(238, 238, 234, alpha(255)),
    );
    for row in 0..4 {
        let y = sidebar.top() + 10.0 + row as f32 * 17.0;
        painter.circle_filled(
            pos2(sidebar.left() + 10.0, y),
            3.0,
            Color32::from_rgba_unmultiplied(66, 117, 211, alpha(210)),
        );
        painter.rect_filled(
            Rect::from_min_size(pos2(sidebar.left() + 17.0, y - 2.0), vec2(24.0, 4.0)),
            Rounding::same(2.0),
            Color32::from_rgba_unmultiplied(106, 111, 121, alpha(105)),
        );
    }
    let content = Rect::from_min_max(
        pos2(sidebar.right() + 7.0, top.bottom() + 7.0),
        rect.right_bottom() - vec2(7.0, 7.0),
    );
    for column in 0..3 {
        let folder = Rect::from_min_size(
            pos2(content.left() + column as f32 * 42.0, content.top() + 5.0),
            vec2(25.0, 22.0),
        );
        crate::app_art::Art::Folder.paint(painter, folder, amount);
    }
    for row in 0..3 {
        let y = content.top() + 39.0 + row as f32 * 17.0;
        painter.rect_filled(
            Rect::from_min_size(pos2(content.left(), y), vec2(content.width(), 13.0)),
            Rounding::same(3.0),
            Color32::from_rgba_unmultiplied(243, 244, 245, alpha(255)),
        );
        painter.rect_filled(
            Rect::from_min_size(pos2(content.left() + 7.0, y + 4.0), vec2(62.0, 4.0)),
            Rounding::same(2.0),
            Color32::from_rgba_unmultiplied(99, 104, 114, alpha(100)),
        );
    }
}

fn paint_settings_taskbar_thumbnail(painter: &Painter, rect: Rect, amount: f32) {
    let alpha = |value: u8| ((value as f32) * amount) as u8;
    painter.rect_filled(
        rect,
        Rounding::same(6.0),
        Color32::from_rgba_unmultiplied(248, 248, 246, alpha(255)),
    );
    let sidebar = Rect::from_min_max(
        rect.min,
        pos2(rect.left() + rect.width() * 0.31, rect.bottom()),
    );
    painter.rect_filled(
        sidebar,
        Rounding {
            nw: 6.0,
            ne: 0.0,
            sw: 6.0,
            se: 0.0,
        },
        Color32::from_rgba_unmultiplied(237, 237, 234, alpha(255)),
    );
    painter.rect_filled(
        Rect::from_min_size(
            sidebar.min + vec2(7.0, 7.0),
            vec2(sidebar.width() - 14.0, 12.0),
        ),
        Rounding::same(6.0),
        Color32::from_rgba_unmultiplied(220, 219, 215, alpha(255)),
    );
    for row in 0..5 {
        let y = sidebar.top() + 29.0 + row as f32 * 17.0;
        painter.circle_filled(
            pos2(sidebar.left() + 11.0, y),
            4.0,
            Color32::from_rgba_unmultiplied(
                70 + row * 12,
                105 + row * 8,
                205 - row * 12,
                alpha(235),
            ),
        );
        painter.rect_filled(
            Rect::from_min_size(pos2(sidebar.left() + 19.0, y - 2.0), vec2(29.0, 4.0)),
            Rounding::same(2.0),
            Color32::from_rgba_unmultiplied(84, 88, 97, alpha(100)),
        );
    }
    let content = Rect::from_min_max(
        pos2(sidebar.right() + 8.0, rect.top() + 8.0),
        rect.right_bottom() - vec2(8.0, 8.0),
    );
    painter.rect_filled(
        Rect::from_min_size(content.min, vec2(content.width() * 0.52, 7.0)),
        Rounding::same(3.0),
        Color32::from_rgba_unmultiplied(50, 53, 60, alpha(190)),
    );
    for row in 0..4 {
        let card = Rect::from_min_size(
            pos2(content.left(), content.top() + 17.0 + row as f32 * 20.0),
            vec2(content.width(), 16.0),
        );
        painter.rect_filled(
            card,
            Rounding::same(4.0),
            Color32::from_rgba_unmultiplied(255, 255, 253, alpha(255)),
        );
        painter.circle_filled(
            card.left_center() + vec2(9.0, 0.0),
            4.0,
            Color32::from_rgba_unmultiplied(74, 110, 217, alpha(225)),
        );
        painter.rect_filled(
            Rect::from_min_size(card.left_center() + vec2(17.0, -2.0), vec2(48.0, 4.0)),
            Rounding::same(2.0),
            Color32::from_rgba_unmultiplied(84, 88, 97, alpha(95)),
        );
    }
}

fn paint_generic_taskbar_thumbnail(
    painter: &Painter,
    rect: Rect,
    item: &TaskbarVisualItem,
    amount: f32,
) {
    let alpha = |value: u8| ((value as f32) * amount) as u8;
    painter.rect_filled(
        rect,
        Rounding::same(6.0),
        Color32::from_rgba_unmultiplied(230, 237, 246, alpha(255)),
    );
    let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(38.0));
    if let Some(texture) = &item.icon {
        painter.image(
            texture.id(),
            icon_rect,
            Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
            Color32::from_rgba_unmultiplied(255, 255, 255, alpha(255)),
        );
    } else {
        paint_missing_icon(painter, icon_rect, amount);
    }
}


fn paint_missing_icon(painter: &Painter, rect: Rect, reveal: f32) {
    painter.rect_filled(
        rect,
        Rounding::same(6.0),
        Color32::from_rgba_unmultiplied(55, 114, 180, (180.0 * reveal) as u8),
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        "?",
        FontId::proportional(18.0),
        Color32::from_rgba_unmultiplied(255, 255, 255, (230.0 * reveal) as u8),
    );
}

fn ease_out_cubic(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

fn animate_level(value: &mut f32, target: f32, dt: f32, show_speed: f32, hide_speed: f32) {
    let speed = if target > *value {
        show_speed
    } else {
        hide_speed
    };
    *value += (target - *value) * (1.0 - (-speed * dt).exp());
    if *value < 0.002 {
        *value = 0.0;
    }
    if *value > 0.998 {
        *value = 1.0;
    }
}

fn level_is_moving(value: f32) -> bool {
    value > 0.002 && value < 0.998
}

fn reserve_taskbar_space(
    desktop: Rect,
    bar: Rect,
    edge: crate::settings_app::TaskbarEdgePosition,
    gap: f32,
) -> Rect {
    let mut area = desktop;
    use crate::settings_app::TaskbarEdgePosition;
    match edge {
        TaskbarEdgePosition::Top => area.min.y = (bar.bottom() + gap).min(desktop.bottom() - 1.0),
        TaskbarEdgePosition::Left => area.min.x = (bar.right() + gap).min(desktop.right() - 1.0),
        TaskbarEdgePosition::Right => area.max.x = (bar.left() - gap).max(desktop.left() + 1.0),
        TaskbarEdgePosition::Bottom => area.max.y = (bar.top() - gap).max(desktop.top() + 1.0),
    }
    area
}

fn taskbar_edge_hit(
    desktop: Rect,
    pointer: Pos2,
    edge: crate::settings_app::TaskbarEdgePosition,
) -> bool {
    use crate::settings_app::TaskbarEdgePosition::*;
    desktop.contains(pointer)
        && match edge {
            Top => pointer.y <= desktop.top() + 8.0,
            Bottom => pointer.y >= desktop.bottom() - 8.0,
            Left => pointer.x <= desktop.left() + 8.0,
            Right => pointer.x >= desktop.right() - 8.0,
        }
}

fn taskbar_reveal_levels(
    mut levels: (f32, f32, f32),
    targets: (f32, f32, f32),
    dt: f32,
    full_bar: bool,
) -> (f32, f32, f32) {
    animate_level(&mut levels.0, targets.0, dt, 12.0, 9.0);
    if full_bar {
        (levels.0, levels.0, levels.0)
    } else {
        animate_level(&mut levels.1, targets.1, dt, 13.0, 10.0);
        animate_level(&mut levels.2, targets.2, dt, 13.0, 10.0);
        levels
    }
}

#[cfg(test)]
mod desktop_layout_tests {
    use super::*;

    #[test]
    fn background_app_names_fit_compact_and_expanded_cards_in_both_layouts() {
        let ctx = egui::Context::default();
        ctx.set_pixels_per_point(2.0);
        for detailed in [false, true] {
            for (name, width, truncated) in [
                ("NVIDIA", 131.0, false),
                // The detailed layout starts text 9 points further left.
                ("RazerAppEngine", 131.0, !detailed),
                ("RazerAppEngine", 115.0, true),
                ("iiiiiiiiiiiiii", 115.0, false),
                ("RazerAppEngine", 272.0, false),
                ("Música 東京 — WWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWW", 272.0, true),
            ] {
                let app = BackgroundApp {
                    name: name.to_owned(),
                    process_name: String::new(),
                    process_count: if detailed { 1 } else { 7 },
                    icon: None,
                };
                let row = Rect::from_min_size(pos2(20.0, 30.0), vec2(width, 40.0));
                let output = ctx.run(egui::RawInput::default(), |ctx| {
                    let painter = ctx.layer_painter(egui::LayerId::background());
                    let paint = if detailed {
                        paint_detailed_background_text
                    } else {
                        paint_background_app_text
                    };
                    paint(&painter, row, &app, Color32::BLACK, Color32::GRAY);
                });
                let mut lines = output.shapes.iter().filter_map(|shape| {
                    let Shape::Text(text) = &shape.shape else {
                        return None;
                    };
                    assert_eq!(text.galley.rows.len(), 1);
                    assert!(shape.clip_rect.right() <= row.right() - 6.0);
                    assert!(text.pos.x + text.galley.size().x <= row.right() - 6.0);
                    Some(text.galley.job.text.as_str())
                });
                let title = lines.next().expect("app name");
                assert_eq!(title.ends_with("..."), truncated, "{title} {width} {detailed}");
                if truncated {
                    let prefix = title.strip_suffix("...").expect("visible ellipsis");
                    assert!(!prefix.is_empty() && name.starts_with(prefix));
                } else {
                    assert_eq!(title, name);
                }
                let expected = if detailed { "1 proceso" } else { "7 procesos" };
                assert_eq!(lines.next(), Some(expected));
            }
        }
    }

    #[test]
    fn list_scrollbar_stays_bounded_in_short_viewports() {
        let ctx = egui::Context::default();
        for height in [4.0, 8.0, 24.0, 40.0] {
            let viewport = Rect::from_min_size(pos2(20.0, 20.0), vec2(100.0, height));
            let mut scroll = 999.0;
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    paint_vertical_list_scrollbar(
                        ui,
                        egui::Id::new("short-list-scrollbar"),
                        viewport,
                        200.0,
                        &mut scroll,
                        Color32::WHITE,
                    );
                });
            });
            assert_eq!(scroll, 200.0 - height);
        }
    }

    #[test]
    fn full_bar_trays_share_one_animation_in_both_directions() {
        let mut levels = (0.0, 0.8, 0.4);
        for target in [1.0, 0.0, 1.0] {
            for _ in 0..60 {
                levels = taskbar_reveal_levels(levels, (target, 0.0, 0.0), 1.0 / 60.0, true);
                assert_eq!(levels.0, levels.1);
                assert_eq!(levels.0, levels.2);
            }
            assert_eq!(levels.0, target);
        }
        let pills = taskbar_reveal_levels((0.0, 0.0, 0.0), (0.0, 1.0, 0.0), 0.05, false);
        assert_eq!(pills.0, 0.0);
        assert!(pills.1 > 0.0);
        assert_eq!(pills.2, 0.0);
    }

    #[test]
    fn attached_full_bar_meets_window_without_a_gap() {
        use crate::settings_app::TaskbarEdgePosition::*;
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0));
        let bar = Rect::from_min_max(pos2(0.0, 740.0), screen.max);
        assert_eq!(
            reserve_taskbar_space(screen, bar, Bottom, 0.0).bottom(),
            bar.top()
        );
        assert_eq!(
            reserve_taskbar_space(screen, bar, Bottom, 8.0).bottom(),
            bar.top() - 8.0
        );
        for (edge, point) in [
            (Top, pos2(600.0, 1.0)),
            (Bottom, pos2(600.0, 799.0)),
            (Left, pos2(1.0, 400.0)),
            (Right, pos2(1199.0, 400.0)),
        ] {
            assert!(taskbar_edge_hit(screen, point, edge));
            assert!(!taskbar_edge_hit(screen, screen.center(), edge));
        }
    }

    #[test]
    fn fixed_taskbar_has_its_own_space_on_every_edge() {
        use crate::settings_app::TaskbarEdgePosition::*;
        let screen = Rect::from_min_max(pos2(0.0, 0.0), pos2(1200.0, 800.0));
        for (edge, bar) in [
            (
                Bottom,
                Rect::from_min_max(pos2(400.0, 720.0), pos2(800.0, 780.0)),
            ),
            (
                Top,
                Rect::from_min_max(pos2(400.0, 20.0), pos2(800.0, 80.0)),
            ),
            (
                Left,
                Rect::from_min_max(pos2(20.0, 200.0), pos2(80.0, 600.0)),
            ),
            (
                Right,
                Rect::from_min_max(pos2(1120.0, 200.0), pos2(1180.0, 600.0)),
            ),
        ] {
            let area = reserve_taskbar_space(screen, bar, edge, 8.0);
            assert!(!area.intersects(bar));
            assert!(screen.contains_rect(area));
            assert!(area.width() >= 1000.0 && area.height() >= 600.0);
        }
    }

    #[test]
    fn desktop_grid_stays_above_the_system_shelf() {
        let desktop = Rect::from_min_max(pos2(0.0, 0.0), pos2(1600.0, 900.0));
        let usable = desktop_usable_rect(desktop);

        assert_eq!(usable.bottom(), 900.0 - 78.0);
        for index in 0..desktop_grid_total_cells(usable) {
            let item = desktop_item_rect(desktop_grid_position_by_index(index, usable));
            assert!(item.bottom() <= usable.bottom());
        }
    }

    #[test]
    fn fullscreen_edge_is_split_into_three_exclusive_zones() {
        let desktop = Rect::from_min_max(pos2(0.0, 0.0), pos2(1000.0, 700.0));

        assert_eq!(
            fullscreen_edge_zone(desktop, pos2(100.0, 699.0)),
            Some(FullscreenEdgeZone::Assistant)
        );
        assert_eq!(
            fullscreen_edge_zone(desktop, pos2(500.0, 699.0)),
            Some(FullscreenEdgeZone::Taskbar)
        );
        assert_eq!(
            fullscreen_edge_zone(desktop, pos2(900.0, 699.0)),
            Some(FullscreenEdgeZone::Tray)
        );
        assert_eq!(fullscreen_edge_zone(desktop, pos2(500.0, 680.0)), None);
    }
}
