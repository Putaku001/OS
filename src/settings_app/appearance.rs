fn paint_personalization(
    ui: &mut egui::Ui,
    inner: Rect,
    fg: Color32,
    muted: Color32,
    card_bg: Color32,
    preview: &SettingsPreview,
    active_panel: &mut Option<usize>,
    wallpaper_options: &mut WallpaperCustomizationState,
    color_options: &mut ColorCustomizationState,
    taskbar_options: &mut TaskbarCustomizationState,
    start_menu_options: &mut StartMenuCustomizationState,
    submenu_options: &mut SubmenuCustomizationState,
    maximized: bool,
    system_accent: Color32,
) {
    if let Some(panel) = *active_panel {
        paint_personalization_detail(
            ui,
            inner,
            fg,
            muted,
            card_bg,
            panel,
            active_panel,
            wallpaper_options,
            color_options,
            taskbar_options,
            start_menu_options,
            submenu_options,
            preview,
            maximized,
            system_accent,
        );
        return;
    }

    paint_personalization_home(ui, inner, fg, muted, card_bg, active_panel);
}

fn wallpaper_cover_uv(texture: &TextureHandle, rect: Rect) -> Rect {
    let [tex_w, tex_h] = texture.size();
    let tex_aspect = tex_w as f32 / tex_h.max(1) as f32;
    let rect_aspect = rect.width() / rect.height().max(1.0);

    if tex_aspect > rect_aspect {
        let visible_w = rect_aspect / tex_aspect;
        let left = (1.0 - visible_w) * 0.5;
        Rect::from_min_max(pos2(left, 0.0), pos2(left + visible_w, 1.0))
    } else {
        let visible_h = tex_aspect / rect_aspect;
        let top = (1.0 - visible_h) * 0.5;
        Rect::from_min_max(pos2(0.0, top), pos2(1.0, top + visible_h))
    }
}

fn paint_preview_wallpaper(ui: &mut egui::Ui, rect: Rect) {
    let mut mesh = egui::Mesh::default();
    let colors = [
        Color32::from_rgb(162, 216, 255),
        Color32::from_rgb(201, 244, 247),
        Color32::from_rgb(244, 198, 245),
        Color32::from_rgb(117, 164, 247),
    ];
    mesh.colored_vertex(rect.left_top(), colors[0]);
    mesh.colored_vertex(rect.right_top(), colors[1]);
    mesh.colored_vertex(rect.right_bottom(), colors[2]);
    mesh.colored_vertex(rect.left_bottom(), colors[3]);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    ui.painter().add(Shape::mesh(mesh));

    let horizon = Rect::from_min_max(
        pos2(rect.left(), rect.center().y + 6.0),
        pos2(rect.right(), rect.bottom()),
    );
    ui.painter().rect_filled(
        horizon,
        Rounding::same(0.0),
        Color32::from_rgba_unmultiplied(255, 255, 255, 72),
    );
}

fn paint_personalization_home(
    ui: &mut egui::Ui,
    inner: Rect,
    fg: Color32,
    muted: Color32,
    card_bg: Color32,
    active_panel: &mut Option<usize>,
) {
    paint_settings_page_header(
        ui,
        inner,
        "Personalizacion",
        "Apariencia y comportamiento visual del sistema.",
        fg,
        muted,
    );
    let body = Rect::from_min_max(inner.left_top() + vec2(0.0, 68.0), inner.right_bottom());
    paint_personalization_options(ui, body, fg, muted, card_bg, active_panel);
}

fn paint_settings_page_header(
    ui: &egui::Ui,
    inner: Rect,
    title: &str,
    subtitle: &str,
    fg: Color32,
    muted: Color32,
) {
    ui.painter().text(
        inner.left_top(),
        Align2::LEFT_TOP,
        title,
        FontId::proportional(25.0),
        fg,
    );
    let subtitle = ui.painter().layout(
        subtitle.to_owned(),
        FontId::proportional(12.0),
        muted,
        inner.width(),
    );
    ui.painter()
        .galley(inner.left_top() + vec2(0.0, 34.0), subtitle, muted);
}

fn paint_personalization_options(
    ui: &mut egui::Ui,
    rect: Rect,
    fg: Color32,
    muted: Color32,
    card_bg: Color32,
    active_panel: &mut Option<usize>,
) {
    let option = |index: usize| {
        let (title, subtitle, _) = PERSONALIZATION_OPTIONS[index];
        (index, title, subtitle)
    };
    let groups = [0..3, 3..7, 7..PERSONALIZATION_OPTIONS.len()]
        .map(|range| range.map(option).collect::<Vec<_>>());
    if let Some(index) = paint_settings_list_card(
        ui,
        rect,
        "Personalizar",
        "personalization-options",
        &groups,
        fg,
        muted,
        card_bg,
    ) {
        *active_panel = Some(index);
    }
}

fn paint_settings_list_card(
    ui: &mut egui::Ui,
    rect: Rect,
    heading: &str,
    id_salt: &str,
    groups: &[Vec<(usize, &'static str, &'static str)>],
    fg: Color32,
    muted: Color32,
    card_bg: Color32,
) -> Option<usize> {
    paint_card(ui, rect, card_bg);
    ui.painter().text(
        rect.left_top() + vec2(18.0, 16.0),
        Align2::LEFT_TOP,
        heading,
        FontId::proportional(15.0),
        fg,
    );

    let list_rect = Rect::from_min_max(
        rect.left_top() + vec2(12.0, 48.0),
        rect.right_bottom() - vec2(12.0, 12.0),
    );
    let mut clicked = None;

    ui.scope_builder(
        UiBuilder::new()
            .max_rect(list_rect)
            .id_salt((id_salt, "ui")),
        |ui| {
            ui.set_width(list_rect.width());
            egui::ScrollArea::vertical()
                .id_salt((id_salt, "scroll"))
                .max_width(list_rect.width())
                .scroll_bar_visibility(ScrollBarVisibility::VisibleWhenNeeded)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let content_width = ui.available_width().min(list_rect.width() - 10.0).max(1.0);
                    ui.set_width(content_width);
                    let group_count = groups.len();

                    for (group_index, group) in groups.iter().enumerate() {
                        let group_height = group.len() as f32 * 62.0;
                        let (group_rect, _) = ui
                            .allocate_exact_size(vec2(content_width, group_height), Sense::hover());
                        settings_rect(
                            ui,
                            group_rect,
                            Rounding::same(8.0),
                            settings_surface(
                                card_bg,
                                Color32::from_rgb(247, 248, 250),
                                Color32::from_gray(43),
                            ),
                            crate::mbs::MaterialSurface::Control,
                        );
                        ui.painter().rect_stroke(
                            group_rect,
                            Rounding::same(8.0),
                            Stroke::new(
                                1.0,
                                settings_surface(
                                    card_bg,
                                    Color32::from_rgb(208, 212, 220),
                                    Color32::from_rgba_unmultiplied(181, 176, 165, 34),
                                ),
                            ),
                        );

                        for (row_index, &(id, title, subtitle)) in group.iter().enumerate() {
                            let compact_text = content_width < 230.0;
                            let subtitle = if compact_text {
                                compact_option_subtitle(title).unwrap_or(subtitle)
                            } else {
                                subtitle
                            };
                            let row = Rect::from_min_size(
                                pos2(
                                    group_rect.left(),
                                    group_rect.top() + row_index as f32 * 62.0,
                                ),
                                vec2(group_rect.width(), 62.0),
                            );
                            let response = ui.interact(
                                row,
                                ui.id().with(("personalization-list-option", id)),
                                Sense::click(),
                            );
                            if response.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                settings_rect(
                                    ui,
                                    row.shrink2(vec2(3.0, 2.0)),
                                    Rounding::same(6.0),
                                    settings_surface(
                                        card_bg,
                                        Color32::from_rgb(234, 238, 246),
                                        Color32::from_gray(53),
                                    ),
                                    crate::mbs::MaterialSurface::Hover,
                                );
                            }
                            if response.clicked() {
                                clicked = Some(id);
                            }

                            // Textos recortados para que no pasen por debajo de la flecha.
                            let text_painter = ui.painter().with_clip_rect(
                                Rect::from_min_max(row.min, row.right_bottom() - vec2(34.0, 0.0))
                                    .intersect(ui.clip_rect()),
                            );
                            text_painter.text(
                                row.left_center() + vec2(18.0, -8.0),
                                Align2::LEFT_CENTER,
                                title,
                                FontId::proportional(if compact_text { 12.2 } else { 13.2 }),
                                fg,
                            );
                            text_painter.text(
                                row.left_center() + vec2(18.0, 11.0),
                                Align2::LEFT_CENTER,
                                subtitle,
                                FontId::proportional(if compact_text { 8.8 } else { 9.8 }),
                                muted,
                            );
                            phosphor_icon(
                                ui.painter(),
                                row.right_center() - vec2(18.0, 0.0),
                                egui_phosphor::regular::CARET_RIGHT,
                                13.0,
                                muted,
                            );

                            if row_index + 1 < group.len() {
                                ui.painter().line_segment(
                                    [
                                        pos2(row.left() + 18.0, row.bottom()),
                                        pos2(row.right() - 18.0, row.bottom()),
                                    ],
                                    Stroke::new(
                                        1.0,
                                        settings_surface(
                                            card_bg,
                                            Color32::from_rgb(222, 225, 231),
                                            Color32::from_rgba_unmultiplied(181, 176, 165, 38),
                                        ),
                                    ),
                                );
                            }
                        }

                        if group_index + 1 < group_count {
                            ui.add_space(10.0);
                        }
                    }
                });
        },
    );
    clicked
}

fn compact_option_subtitle(title: &str) -> Option<&'static str> {
    Some(match title {
        "Fondo" => "Imagen y ajuste",
        "Barra de tareas" => "Iconos y comportamiento",
        "Colores" => "Acento y contraste",
        "Escritorio" => "Filtro y cuadrícula",
        "Pantalla de bloqueo" => "Imagen y estado",
        "Ventanas" => "Bordes y animacion",
        "Entrada de texto" => "Teclado y escritura",
        "Iluminacion dinamica" => "Color de dispositivos",
        "Menu principal" => "Busqueda y apps",
        "Submenu" => "Bandeja y controles",
        "MBS" => "Estilo y mosaico",
        _ => return None,
    })
}

fn paint_personalization_detail(
    ui: &mut egui::Ui,
    inner: Rect,
    fg: Color32,
    muted: Color32,
    card_bg: Color32,
    panel: usize,
    active_panel: &mut Option<usize>,
    wallpaper_options: &mut WallpaperCustomizationState,
    color_options: &mut ColorCustomizationState,
    taskbar_options: &mut TaskbarCustomizationState,
    start_menu_options: &mut StartMenuCustomizationState,
    submenu_options: &mut SubmenuCustomizationState,
    preview: &SettingsPreview,
    maximized: bool,
    system_accent: Color32,
) {
    use egui_phosphor::regular as icons;

    let (title, subtitle, glyph) = PERSONALIZATION_OPTIONS
        .get(panel)
        .copied()
        .unwrap_or(PERSONALIZATION_OPTIONS[0]);

    if title == "MBS" {
        paint_mbs_customization_detail(
            ui,
            inner,
            fg,
            muted,
            card_bg,
            active_panel,
            system_accent,
            preview,
        );
        return;
    }

    if title == "Barra de tareas" {
        paint_taskbar_customization_detail(
            ui,
            inner,
            fg,
            muted,
            card_bg,
            active_panel,
            taskbar_options,
            preview,
            maximized,
            system_accent,
        );
        return;
    }

    if title == "Fondo" {
        paint_wallpaper_customization_detail(
            ui,
            inner,
            fg,
            muted,
            card_bg,
            active_panel,
            wallpaper_options,
            system_accent,
        );
        return;
    }

    if title == "Colores" {
        paint_color_customization_detail(
            ui,
            inner,
            fg,
            muted,
            card_bg,
            active_panel,
            color_options,
            system_accent,
        );
        return;
    }

    if title == "Submenu" {
        paint_submenu_customization_detail(
            ui,
            inner,
            fg,
            muted,
            card_bg,
            active_panel,
            submenu_options,
            system_accent,
        );
        return;
    }

    if title == "Menu principal" {
        paint_start_menu_customization_detail(
            ui,
            inner,
            fg,
            muted,
            card_bg,
            active_panel,
            start_menu_options,
            system_accent,
        );
        return;
    }

    let back = Rect::from_min_size(inner.left_top(), Vec2::splat(34.0));
    let back_response = ui.interact(
        back,
        ui.id().with(("personalization-detail-back", panel)),
        Sense::click(),
    );
    if back_response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        ui.painter().rect_filled(
            back.shrink(2.0),
            Rounding::same(10.0),
            Color32::from_rgb(234, 231, 224),
        );
    }
    if back_response.clicked() {
        *active_panel = None;
    }
    phosphor_icon(ui.painter(), back.center(), icons::ARROW_LEFT, 18.0, fg);

    ui.painter().text(
        inner.left_top() + vec2(48.0, -1.0),
        Align2::LEFT_TOP,
        title,
        FontId::proportional(25.0),
        fg,
    );
    ui.painter().text(
        inner.left_top() + vec2(48.0, 33.0),
        Align2::LEFT_TOP,
        subtitle,
        FontId::proportional(12.0),
        muted,
    );

    let accent = [
        Color32::from_rgb(66, 105, 210),
        Color32::from_rgb(229, 104, 64),
        Color32::from_rgb(116, 82, 198),
        Color32::from_rgb(42, 151, 102),
        Color32::from_rgb(69, 119, 190),
        Color32::from_rgb(51, 151, 178),
        Color32::from_rgb(199, 80, 86),
        Color32::from_rgb(215, 147, 51),
        Color32::from_rgb(45, 148, 139),
        Color32::from_rgb(76, 115, 199),
    ][panel.min(9)];

    let hero = Rect::from_min_size(
        inner.left_top() + vec2(0.0, 70.0),
        vec2(inner.width(), (inner.height() * 0.25).clamp(100.0, 132.0)),
    );
    paint_card(ui, hero, card_bg);
    let chip_center = hero.left_center() + vec2(58.0, 0.0);
    ui.painter().circle_filled(
        chip_center,
        33.0,
        Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 32),
    );
    phosphor_icon(ui.painter(), chip_center, glyph, 30.0, accent);
    ui.painter().text(
        hero.left_center() + vec2(110.0, -14.0),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(19.0),
        fg,
    );
    ui.painter().text(
        hero.left_center() + vec2(110.0, 14.0),
        Align2::LEFT_CENTER,
        subtitle,
        FontId::proportional(11.0),
        muted,
    );

    let rows: [(&str, &str, &str); 3] = match title {
        "Fondo" => [
            (
                "Imagen del escritorio",
                "Elige una imagen o un video",
                icons::IMAGE,
            ),
            (
                "Ajuste de pantalla",
                "Rellenar, encajar o centrar",
                icons::DESKTOP,
            ),
            (
                "Presentacion",
                "Cambia el fondo automaticamente",
                icons::MAGIC_WAND,
            ),
        ],
        "Colores" => [
            (
                "Color principal",
                "Acento para controles y estados",
                icons::PALETTE,
            ),
            ("Modo claro", "Apariencia general del sistema", icons::SUN),
            (
                "Modo oscuro",
                "Reduce el brillo de la interfaz",
                icons::MOON,
            ),
        ],
        "Pantalla de bloqueo" => [
            ("Imagen", "Fondo de la pantalla bloqueada", icons::IMAGE),
            (
                "Estado rapido",
                "Informacion visible al bloquear",
                icons::CLOCK,
            ),
            ("Seguridad", "Comportamiento del bloqueo", icons::LOCK),
        ],
        "Ventanas" => [
            (
                "Apariencia",
                "Bordes y superficie de ventanas",
                icons::APP_WINDOW,
            ),
            (
                "Movimiento",
                "Animaciones al abrir y restaurar",
                icons::MAGIC_WAND,
            ),
            (
                "Organizacion",
                "Tamano y posicion de ventanas",
                icons::SQUARE,
            ),
        ],
        "Entrada de texto" => [
            ("Teclado", "Distribucion y comportamiento", icons::KEYBOARD),
            ("Escritura", "Sugerencias y correccion", icons::TEXT_T),
            (
                "Indicadores",
                "Color del cursor y seleccion",
                icons::PALETTE,
            ),
        ],
        "Iluminacion dinamica" => [
            (
                "Dispositivos",
                "Luces disponibles en el sistema",
                icons::LIGHTBULB,
            ),
            ("Escenas", "Perfiles de color", icons::PALETTE),
            (
                "Intensidad",
                "Brillo y velocidad de efectos",
                icons::SLIDERS,
            ),
        ],
        _ => [
            (
                "Diseno",
                "Organizacion y estilo del menu",
                icons::ROCKET_LAUNCH,
            ),
            (
                "Aplicaciones",
                "Elementos fijados y recientes",
                icons::GRID_FOUR,
            ),
            (
                "Busqueda",
                "Resultados y sugerencias",
                icons::MAGNIFYING_GLASS,
            ),
        ],
    };

    let list = Rect::from_min_max(
        pos2(inner.left(), hero.bottom() + 16.0),
        inner.right_bottom(),
    );
    let gap = 12.0;
    let card_h = ((list.height() - gap * 2.0) / 3.0).clamp(60.0, 78.0);
    for (index, (row_title, row_subtitle, row_icon)) in rows.iter().enumerate() {
        let row = Rect::from_min_size(
            pos2(list.left(), list.top() + index as f32 * (card_h + gap)),
            vec2(list.width(), card_h),
        );
        let response = ui.interact(
            row,
            ui.id().with(("personalization-detail-row", panel, index)),
            Sense::click(),
        );
        if response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        settings_rect(
            ui,
            row,
            Rounding::same(14.0),
            if response.hovered() {
                Color32::from_rgb(255, 255, 253)
            } else {
                card_bg
            },
            if response.hovered() {
                crate::mbs::MaterialSurface::Hover
            } else {
                crate::mbs::MaterialSurface::Control
            },
        );
        ui.painter().rect_stroke(
            row,
            Rounding::same(14.0),
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(181, 176, 165, 35)),
        );

        let row_chip_center = row.left_center() + vec2(31.0, 0.0);
        ui.painter().circle_filled(
            row_chip_center,
            19.0,
            Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 28),
        );
        phosphor_icon(ui.painter(), row_chip_center, row_icon, 18.0, accent);
        ui.painter().text(
            row.left_center() + vec2(62.0, -9.0),
            Align2::LEFT_CENTER,
            *row_title,
            FontId::proportional(13.5),
            fg,
        );
        ui.painter().text(
            row.left_center() + vec2(62.0, 11.0),
            Align2::LEFT_CENTER,
            *row_subtitle,
            FontId::proportional(10.0),
            muted,
        );
        phosphor_icon(
            ui.painter(),
            row.right_center() - vec2(22.0, 0.0),
            icons::CARET_RIGHT,
            14.0,
            muted,
        );
    }
}

fn paint_wallpaper_customization_detail(
    ui: &mut egui::Ui,
    inner: Rect,
    fg: Color32,
    muted: Color32,
    card_bg: Color32,
    active_panel: &mut Option<usize>,
    options: &mut WallpaperCustomizationState,
    system_accent: Color32,
) {
    use crate::wallpapers::{WallpaperKind, WallpaperSelection};
    begin_wallpaper_gallery_frame(ui.ctx());
    use egui_phosphor::regular as icons;

    let back = Rect::from_min_size(inner.left_top(), Vec2::splat(34.0));
    let back_response = ui.interact(
        back,
        ui.id().with("wallpaper-customization-back"),
        Sense::click(),
    );
    #[cfg(debug_assertions)]
    if std::env::args().any(|arg| arg == "--mbs-review-wallpaper-cycle") {
        ui.ctx()
            .data_mut(|data| data.insert_temp(Id::new("wallpaper-review-back"), back));
    }
    if back_response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        settings_rect(
            ui,
            back.shrink(2.0),
            Rounding::same(10.0),
            settings_surface(
                card_bg,
                Color32::from_rgb(234, 231, 224),
                Color32::from_gray(52),
            ),
            crate::mbs::MaterialSurface::Control,
        );
    }
    if back_response.clicked() {
        *active_panel = None;
    }
    phosphor_icon(ui.painter(), back.center(), icons::ARROW_LEFT, 18.0, fg);
    ui.painter().text(
        inner.left_top() + vec2(48.0, -1.0),
        Align2::LEFT_TOP,
        "Fondo",
        FontId::proportional(25.0),
        fg,
    );
    ui.painter().text(
        inner.left_top() + vec2(48.0, 33.0),
        Align2::LEFT_TOP,
        "Elige el fondo del escritorio.",
        FontId::proportional(12.0),
        muted,
    );

    let catalog = crate::wallpapers::catalog(ui.ctx());
    let count = BUILT_IN_WALLPAPERS.len() + catalog.entries.len() + 1;
    let gallery_rect = Rect::from_min_max(inner.left_top() + vec2(0.0, 72.0), inner.right_bottom());
    let error_id = Id::new("wallpaper-gallery-error");
    let mut add_requested = false;

    ui.scope_builder(
        UiBuilder::new()
            .max_rect(gallery_rect)
            .id_salt("wallpaper-gallery-ui"),
        |ui| {
            let scroll = egui::ScrollArea::vertical()
                .id_salt("wallpaper-gallery-scroll")
                .scroll_bar_visibility(ScrollBarVisibility::VisibleWhenNeeded)
                .auto_shrink([false, false]);
            scroll.show(ui, |ui| {
                let available_width = ui
                    .available_width()
                    .min(gallery_rect.width() - 10.0)
                    .max(1.0);
                ui.set_width(available_width);
                ui.add_space(2.0);
                let columns = wallpaper_gallery_columns(available_width);
                let gap = 14.0;
                let card_width = (available_width - gap * (columns - 1) as f32) / columns as f32;
                let image_width = (card_width - 12.0).max(1.0);
                let image_height = image_width * 9.0 / 16.0;
                let card_height = image_height + 44.0;
                let rows = count.div_ceil(columns);

                for row_index in 0..rows {
                    let (row_rect, _) =
                        ui.allocate_exact_size(vec2(available_width, card_height), Sense::hover());
                    for column in 0..columns {
                        let index = row_index * columns + column;
                        if index >= count {
                            break;
                        }
                        let imported = index
                            .checked_sub(BUILT_IN_WALLPAPERS.len())
                            .and_then(|index| catalog.entries.get(index));
                        let is_add = index + 1 == count;
                        #[cfg(debug_assertions)]
                        if is_add
                            && std::env::args()
                                .any(|arg| arg == "--mbs-review-wallpaper-scroll-bottom")
                        {
                            ui.scroll_to_rect(row_rect, Some(egui::Align::BOTTOM));
                        }
                        let name = if is_add {
                            "Agregar"
                        } else if let Some(entry) = imported {
                            entry.name.as_str()
                        } else {
                            BUILT_IN_WALLPAPERS[index].0
                        };
                        let selection = if is_add {
                            None
                        } else if let Some(entry) = imported {
                            Some(WallpaperSelection::Imported(entry.id))
                        } else {
                            Some(WallpaperSelection::Builtin(index))
                        };
                        let selected = selection
                            .as_ref()
                            .is_some_and(|choice| *choice == catalog.selected);
                        let card = Rect::from_min_size(
                            pos2(
                                row_rect.left() + column as f32 * (card_width + gap),
                                row_rect.top(),
                            ),
                            vec2(card_width, card_height),
                        );
                        let response = ui.interact(
                            card,
                            ui.id().with(("wallpaper-option", index)),
                            Sense::click(),
                        );
                        #[cfg(debug_assertions)]
                        if std::env::args().any(|arg| {
                            arg == "--mbs-review-wallpaper-cycle"
                                || arg.starts_with("--mbs-review-wallpaper-hover=")
                        }) && ui.is_rect_visible(card)
                        {
                            if let Some(entry) = imported {
                                ui.ctx().data_mut(|data| {
                                    data.insert_temp(
                                        Id::new(("wallpaper-review-card", entry.id)),
                                        card.intersect(ui.clip_rect()),
                                    )
                                });
                            }
                        }
                        response.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name)
                        });
                        if response.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if response.clicked() {
                            if is_add {
                                add_requested = true;
                            } else if let Some(selection) = selection {
                                match crate::wallpapers::select(ui.ctx(), selection) {
                                    Ok(()) => {
                                        if imported.is_none() {
                                            options.selected = index;
                                        }
                                        ui.ctx().data_mut(|data| {
                                            data.remove::<String>(error_id);
                                        });
                                    }
                                    Err(error) => {
                                        ui.ctx().data_mut(|data| data.insert_temp(error_id, error))
                                    }
                                }
                            }
                        }
                        settings_rect(
                            ui,
                            card,
                            Rounding::same(8.0),
                            if response.hovered() || selected {
                                settings_surface(
                                    card_bg,
                                    Color32::from_rgb(247, 249, 253),
                                    Color32::from_gray(52),
                                )
                            } else {
                                card_bg
                            },
                            if response.hovered() {
                                crate::mbs::MaterialSurface::Hover
                            } else {
                                crate::mbs::MaterialSurface::Control
                            },
                        );
                        let image_rect = Rect::from_min_size(
                            card.min + vec2(6.0, 6.0),
                            vec2(image_width, image_height),
                        );

                        if is_add {
                            settings_rect(
                                ui,
                                image_rect,
                                Rounding::same(6.0),
                                settings_surface(
                                    card_bg,
                                    Color32::from_rgb(235, 240, 249),
                                    Color32::from_rgb(40, 47, 60),
                                ),
                                crate::mbs::MaterialSurface::Control,
                            );
                            phosphor_icon(ui.painter(), image_rect.center(), icons::PLUS, 30.0, fg);
                        } else if let Some(entry) = imported {
                            let texture = ui
                                .is_rect_visible(image_rect)
                                .then(|| {
                                    imported_wallpaper_preview(
                                        ui.ctx(),
                                        entry,
                                        response.hovered() || response.is_pointer_button_down_on()
                                            || response.clicked(),
                                        image_rect,
                                    )
                                })
                                .flatten();
                            if let Some(texture) = texture {
                                ui.painter().image(
                                    texture.id(),
                                    image_rect,
                                    wallpaper_cover_uv(&texture, image_rect),
                                    Color32::WHITE,
                                );
                            } else {
                                settings_rect(
                                    ui,
                                    image_rect,
                                    Rounding::same(6.0),
                                    settings_surface(
                                        card_bg,
                                        Color32::from_rgb(235, 240, 249),
                                        Color32::from_rgb(40, 47, 60),
                                    ),
                                    crate::mbs::MaterialSurface::Control,
                                );
                                phosphor_icon(
                                    ui.painter(),
                                    image_rect.center(),
                                    match entry.kind {
                                        WallpaperKind::Video => icons::VIDEO_CAMERA,
                                        WallpaperKind::Web => icons::GLOBE,
                                        _ => icons::IMAGE,
                                    },
                                    30.0,
                                    muted,
                                );
                            }
                        } else if let Some(texture) = builtin_wallpaper_texture(ui.ctx(), index) {
                            ui.painter().image(
                                texture.id(),
                                image_rect,
                                wallpaper_cover_uv(&texture, image_rect),
                                Color32::WHITE,
                            );
                        } else {
                            paint_preview_wallpaper(ui, image_rect);
                        }

                        let mut job = egui::text::LayoutJob::simple(
                            name.to_owned(),
                            FontId::proportional(12.5),
                            fg,
                            (card_width - 20.0).max(1.0),
                        );
                        job.wrap.max_rows = 1;
                        job.wrap.break_anywhere = true;
                        let label = ui.painter().layout_job(job);
                        ui.painter().galley(
                            pos2(card.left() + 10.0, image_rect.bottom() + 10.0),
                            label,
                            fg,
                        );
                        let border_color = if selected {
                            system_accent
                        } else if response.hovered() {
                            settings_surface(
                                card_bg,
                                Color32::from_rgb(194, 203, 219),
                                Color32::from_rgb(117, 131, 155),
                            )
                        } else {
                            Color32::from_rgba_unmultiplied(181, 176, 165, 45)
                        };
                        ui.painter().rect_stroke(
                            card,
                            Rounding::same(8.0),
                            Stroke::new(if selected { 2.0 } else { 1.0 }, border_color),
                        );
                        if selected {
                            let badge = image_rect.right_top() + vec2(-17.0, 17.0);
                            ui.painter().circle_filled(badge, 11.0, system_accent);
                            phosphor_icon(
                                ui.painter(),
                                badge,
                                icons::CHECK,
                                13.0,
                                wallpaper_check_ink(system_accent),
                            );
                        }
                    }
                    if row_index + 1 < rows {
                        ui.add_space(gap);
                    }
                }
                let error = ui.ctx().data(|data| {
                    data.get_temp::<String>(error_id)
                        .or_else(|| data.get_temp::<String>(Id::new("wallpaper-playback-error")))
                });
                if let Some(error) = error {
                    ui.add_space(10.0);
                    ui.colored_label(
                        settings_surface(
                            card_bg,
                            Color32::from_rgb(151, 39, 45),
                            Color32::from_rgb(255, 163, 168),
                        ),
                        error,
                    );
                }
                ui.add_space(16.0);
            });
        },
    );

    end_wallpaper_gallery_frame(ui.ctx());
    if add_requested {
        if let Some(paths) = rfd::FileDialog::new()
            .set_title("Agregar")
            .add_filter(
                "Fondos",
                &[
                    "jpg", "jpeg", "png", "bmp", "webp", "gif", "mp4", "m4v", "webm", "html", "htm",
                ],
            )
            .pick_files()
        {
            for path in paths {
                match crate::wallpapers::queue_gallery_add(ui.ctx(), path) {
                    Ok(_) => ui.ctx().data_mut(|data| {
                        data.remove::<String>(error_id);
                    }),
                    Err(error) => ui.ctx().data_mut(|data| data.insert_temp(error_id, error)),
                }
            }
        }
        ui.ctx().request_repaint();
    }
}

fn wallpaper_gallery_columns(width: f32) -> usize {
    if width >= 1300.0 {
        4
    } else if width >= 820.0 {
        3
    } else if width >= 440.0 {
        2
    } else {
        1
    }
}

fn wallpaper_check_ink(accent: Color32) -> Color32 {
    let luminance = |color: Color32| {
        let channel = |channel: u8| {
            let value = channel as f32 / 255.0;
            if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(color.r()) + 0.7152 * channel(color.g()) + 0.0722 * channel(color.b())
    };
    let dark = Color32::from_rgb(24, 31, 43);
    let base = luminance(accent);
    let white_contrast = 1.05 / (base + 0.05);
    let dark_contrast = (base.max(luminance(dark)) + 0.05) / (base.min(luminance(dark)) + 0.05);
    if white_contrast >= dark_contrast {
        Color32::WHITE
    } else {
        dark
    }
}

#[derive(Clone, Default)]
struct ImportedWallpaperThumbnails(
    std::sync::Arc<
        std::sync::Mutex<std::collections::HashMap<std::path::PathBuf, ImportedWallpaperThumbnail>>,
    >,
);

#[derive(Default)]
struct ImportedWallpaperThumbnail {
    texture: Option<TextureHandle>,
    decoded: Option<egui::ColorImage>,
    requested: bool,
}

fn imported_image_wallpaper_thumbnail(
    ctx: &Context,
    path: &std::path::Path,
) -> Option<TextureHandle> {
    let cache = ctx.data_mut(|data| {
        data.get_temp_mut_or_default::<ImportedWallpaperThumbnails>(Id::new(
            "imported-wallpaper-thumbnails",
        ))
        .clone()
    });
    let mut entries = cache.0.lock().unwrap_or_else(|error| error.into_inner());
    let entry = entries.entry(path.to_owned()).or_default();
    if let Some(texture) = &entry.texture {
        return Some(texture.clone());
    }
    if let Some(decoded) = entry.decoded.take() {
        let texture = ctx.load_texture(
            format!("wallpaper-thumbnail-{}", path.display()),
            decoded,
            egui::TextureOptions::LINEAR,
        );
        entry.texture = Some(texture.clone());
        return Some(texture);
    }
    if !entry.requested {
        entry.requested = true;
        let path = path.to_owned();
        let shared = std::sync::Arc::clone(&cache.0);
        let repaint = ctx.clone();
        std::thread::spawn(move || {
            let Ok(image) = image::open(&path) else {
                return;
            };
            let image = image.thumbnail(640, 360).to_rgba8();
            let size = [image.width() as usize, image.height() as usize];
            let decoded = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
            if let Some(entry) = shared
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .get_mut(&path)
            {
                entry.decoded = Some(decoded);
            }
            repaint.request_repaint();
        });
    }
    None
}

#[cfg(test)]
mod wallpaper_gallery_tests {
    use super::*;
    use crate::wallpapers::{WallpaperEntry, WallpaperSelection};
    use std::path::PathBuf;

    struct Gallery {
        ctx: Context,
        directory: PathBuf,
        options: WallpaperCustomizationState,
        frames: u64,
    }

    impl Gallery {
        fn new() -> Self {
            static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let directory = std::env::temp_dir().join(format!(
                "mbs-wallpaper-gallery-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            ));
            std::fs::create_dir_all(&directory).unwrap();
            let ctx = Context::default();
            ctx.data_mut(|data| {
                data.insert_temp(
                    Id::new("wallpaper-test-database"),
                    directory.join("wallpapers.sqlite3"),
                )
            });
            // Real gallery geometry and events do not need to decode the seven
            // production wallpaper assets in every test context.
            let texture = ctx.load_texture(
                "gallery-test-thumbnail",
                egui::ColorImage::new([1, 1], Color32::BLACK),
                egui::TextureOptions::LINEAR,
            );
            ctx.data_mut(|data| {
                data.insert_temp(
                    Id::new("builtin-wallpaper-cache"),
                    WallpaperTextureCache(std::sync::Arc::new(std::sync::Mutex::new(
                        WallpaperCacheSlots {
                            textures: vec![Some(texture); BUILT_IN_WALLPAPERS.len()],
                            decoded: vec![None; BUILT_IN_WALLPAPERS.len()],
                            requested: vec![true; BUILT_IN_WALLPAPERS.len()],
                        },
                    ))),
                )
            });
            Self {
                ctx,
                directory,
                options: WallpaperCustomizationState::default(),
                frames: 0,
            }
        }

        fn add(&self, name: &str) -> WallpaperEntry {
            let path = self.directory.join(name);
            std::fs::write(&path, b"<html><body>Wallpaper fixture</body></html>").unwrap();
            crate::wallpapers::add_from_gallery(&self.ctx, &path).unwrap()
        }

        fn frame(&mut self, width: f32, events: Vec<egui::Event>) -> egui::FullOutput {
            self.frames += 1;
            self.ctx.run(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(width, 3200.0))),
                    time: Some(self.frames as f64 / 60.0),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default()
                        .frame(egui::Frame::none())
                        .show(ctx, |ui| {
                            let inner = ui.max_rect().shrink(8.0);
                            paint_wallpaper_customization_detail(
                                ui,
                                inner,
                                Color32::from_gray(24),
                                Color32::from_gray(80),
                                Color32::WHITE,
                                &mut Some(0),
                                &mut self.options,
                                Color32::from_rgb(69, 104, 210),
                            );
                        });
                },
            )
        }

        fn click(&mut self, label: &str) {
            let output = self.frame(740.0, Vec::new());
            let pointer = text_rects(&output)
                .into_iter()
                .find(|(text, _)| text == label)
                .unwrap()
                .1
                .center();
            self.frame(740.0, vec![egui::Event::PointerMoved(pointer)]);
            for pressed in [true, false] {
                self.frame(
                    740.0,
                    vec![egui::Event::PointerButton {
                        pos: pointer,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    }],
                );
            }
            crate::wallpapers::wait_for_gallery(&self.ctx);
        }
    }

    impl Drop for Gallery {
        fn drop(&mut self) {
            // This unique test directory contains only flat fixture files.
            if let Ok(files) = std::fs::read_dir(&self.directory) {
                for file in files.flatten() {
                    let _ = std::fs::remove_file(file.path());
                }
            }
            let _ = std::fs::remove_dir(&self.directory);
        }
    }

    fn text_rects(output: &egui::FullOutput) -> Vec<(String, Rect)> {
        fn collect(shape: &Shape, rects: &mut Vec<(String, Rect)>) {
            match shape {
                Shape::Text(text) => rects.push((
                    text.galley.job.text.clone(),
                    Rect::from_min_size(text.pos, text.galley.size()),
                )),
                Shape::Vec(shapes) => {
                    for shape in shapes {
                        collect(shape, rects);
                    }
                }
                _ => {}
            }
        }
        let mut rects = Vec::new();
        for shape in &output.shapes {
            collect(&shape.shape, &mut rects);
        }
        rects
    }

    #[test]
    fn add_stays_the_final_single_label_tile_as_imports_grow_at_each_gallery_width() {
        for width in [240.0, 480.0, 740.0, 1024.0] {
            let mut gallery = Gallery::new();
            for count in 0..4 {
                if count > 0 {
                    gallery.add(&format!("Mi fondo web {count}.html"));
                }
                let output = gallery.frame(width, Vec::new());
                let labels = text_rects(&output);
                let add = labels
                    .iter()
                    .filter(|(text, _)| text == "Agregar")
                    .collect::<Vec<_>>();
                assert_eq!(add.len(), 1, "one permanent Add tile after {count} imports");
                let add = add[0].1;
                for (text, rect) in &labels {
                    if text == "Fondo" || text == "Elige el fondo del escritorio." {
                        continue;
                    }
                    assert!(
                        rect.right() <= width + 0.1,
                        "gallery label overflows {width}: {text}"
                    );
                    assert!(rect.top() <= add.top() + 0.1, "Add must remain at the end");
                    if (rect.top() - add.top()).abs() < 0.1 {
                        assert!(rect.left() <= add.left() + 0.1);
                    }
                }
            }
        }
    }

    #[test]
    fn real_gallery_clicks_select_imported_and_builtin_wallpapers_independently() {
        let mut gallery = Gallery::new();
        let first = gallery.add("Primer fondo.html");
        let second = gallery.add("Segundo fondo.html");
        assert_eq!(
            crate::wallpapers::catalog(&gallery.ctx).selected,
            WallpaperSelection::Imported(second.id)
        );
        gallery.click(&first.name);
        assert_eq!(
            crate::wallpapers::catalog(&gallery.ctx).selected,
            WallpaperSelection::Imported(first.id)
        );
        assert_eq!(
            gallery.options.selected, 3,
            "custom choices must not change legacy builtin index"
        );
        gallery.click(BUILT_IN_WALLPAPERS[0].0);
        assert_eq!(
            crate::wallpapers::catalog(&gallery.ctx).selected,
            WallpaperSelection::Builtin(0)
        );
        assert_eq!(gallery.options.selected, 0);
        let restarted = Context::default();
        restarted.data_mut(|data| {
            data.insert_temp(
                Id::new("wallpaper-test-database"),
                gallery.directory.join("wallpapers.sqlite3"),
            )
        });
        assert_eq!(
            crate::wallpapers::catalog(&restarted).selected,
            WallpaperSelection::Builtin(0)
        );
    }
}

const ACCENT_PRESETS: [Color32; 10] = [
    Color32::from_rgb(69, 104, 210),
    Color32::from_rgb(0, 120, 212),
    Color32::from_rgb(0, 150, 170),
    Color32::from_rgb(16, 137, 62),
    Color32::from_rgb(98, 140, 40),
    Color32::from_rgb(202, 110, 16),
    Color32::from_rgb(209, 52, 56),
    Color32::from_rgb(200, 30, 120),
    Color32::from_rgb(136, 60, 190),
    Color32::from_rgb(96, 106, 126),
];

const DIFFUSE_TINT_PRESETS: [Color32; 7] = [
    Color32::from_rgb(142, 174, 224),
    Color32::from_rgb(170, 160, 230),
    Color32::from_rgb(232, 168, 200),
    Color32::from_rgb(240, 196, 150),
    Color32::from_rgb(160, 210, 176),
    Color32::from_rgb(150, 205, 220),
    Color32::from_rgb(196, 198, 206),
];

const SOLID_COLOR_PRESETS: [Color32; 8] = [
    Color32::from_rgb(238, 240, 244),
    Color32::from_rgb(250, 250, 250),
    Color32::from_rgb(240, 236, 228),
    Color32::from_rgb(228, 238, 234),
    Color32::from_rgb(226, 232, 244),
    Color32::from_rgb(52, 54, 60),
    Color32::from_rgb(32, 34, 40),
    Color32::from_rgb(24, 32, 48),
];

/// Pagina de Colores: modo claro/oscuro, color de acento, material de la interfaz y contraste.
/// Todo se aplica al instante.
fn paint_color_customization_detail(
    ui: &mut egui::Ui,
    inner: Rect,
    fg: Color32,
    muted: Color32,
    card_bg: Color32,
    active_panel: &mut Option<usize>,
    options: &mut ColorCustomizationState,
    system_accent: Color32,
) {
    use egui_phosphor::regular as icons;

    let back = Rect::from_min_size(inner.left_top(), Vec2::splat(34.0));
    let back_response = ui.interact(
        back,
        ui.id().with("color-customization-back"),
        Sense::click(),
    );
    if back_response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if back_response.clicked() {
        *active_panel = None;
    }
    phosphor_icon(ui.painter(), back.center(), icons::ARROW_LEFT, 18.0, fg);

    ui.painter().text(
        inner.left_top() + vec2(48.0, -1.0),
        Align2::LEFT_TOP,
        "Colores",
        FontId::proportional(25.0),
        fg,
    );
    ui.painter().text(
        inner.left_top() + vec2(48.0, 33.0),
        Align2::LEFT_TOP,
        "Color, apariencia y contraste del sistema.",
        FontId::proportional(12.0),
        muted,
    );

    let body = Rect::from_min_max(inner.left_top() + vec2(0.0, 70.0), inner.right_bottom());
    ui.scope_builder(
        UiBuilder::new().max_rect(body).id_salt("color-settings-ui"),
        |ui| {
            let mut visuals = if settings_is_dark(card_bg) {
                egui::Visuals::dark()
            } else {
                egui::Visuals::light()
            };
            visuals.override_text_color = Some(fg);
            visuals.selection.bg_fill = system_accent;
            visuals.widgets.active.bg_fill = system_accent;
            visuals.widgets.noninteractive.bg_stroke =
                Stroke::new(1.0, settings_separator(card_bg));
            ui.style_mut().visuals = visuals;
            settings_material_widgets(ui, card_bg);

            egui::ScrollArea::vertical()
                .id_salt("color-settings-scroll")
                .scroll_bar_visibility(ScrollBarVisibility::VisibleWhenNeeded)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let width = ui.available_width().min(body.width() - 10.0).max(1.0);
                    ui.set_width(width);

                    paint_color_section_title(ui, "Modo", fg);
                    paint_color_card(ui, width, card_bg, |ui| {
                        paint_theme_mode_choice(ui, fg, muted, card_bg, options);
                    });

                    paint_color_section_title(ui, "Color de acento", fg);
                    paint_color_card(ui, width, card_bg, |ui| {
                        paint_color_row_text(
                            ui,
                            fg,
                            muted,
                            "Color principal",
                            "Botones, selecciones e indicadores del sistema",
                        );
                        ui.add_space(12.0);
                        paint_color_swatch_picker(
                            ui,
                            "accent",
                            &ACCENT_PRESETS,
                            &mut options.draft_accent,
                            fg,
                            muted,
                            card_bg,
                        );
                    });

                    paint_color_section_title(ui, "Material de la interfaz", fg);
                    paint_color_card(ui, width, card_bg, |ui| {
                        paint_surface_mode_selector(ui, fg, muted, card_bg, options, system_accent);
                        ui.add_space(10.0);
                        ui.label(
                            egui::RichText::new(match options.draft_surface_mode {
                                SettingsSurfaceMode::Glass => {
                                    "Paneles translucidos que dejan ver el fondo de pantalla."
                                }
                                SettingsSurfaceMode::Diffuse => {
                                    "Paneles esmerilados con difuminado ajustable."
                                }
                                SettingsSurfaceMode::Solid => {
                                    "Paneles opacos de un solo color, maxima legibilidad."
                                }
                            })
                            .size(10.5)
                            .color(muted),
                        );
                        match options.draft_surface_mode {
                            SettingsSurfaceMode::Glass => {}
                            SettingsSurfaceMode::Diffuse => {
                                paint_color_divider(ui);
                                paint_compact_slider_row(
                                    ui,
                                    fg,
                                    muted,
                                    "Difuminado",
                                    &mut options.draft_blur,
                                    0.0..=100.0,
                                );
                                paint_color_divider(ui);
                                paint_inline_toggle(
                                    ui,
                                    fg,
                                    muted,
                                    card_bg,
                                    system_accent,
                                    "Agregar color",
                                    "Tinte opcional sobre el material difuso",
                                    &mut options.draft_diffuse_tint_enabled,
                                    "diffuse-tint-enabled",
                                );
                                if options.draft_diffuse_tint_enabled {
                                    ui.add_space(10.0);
                                    paint_color_swatch_picker(
                                        ui,
                                        "diffuse",
                                        &DIFFUSE_TINT_PRESETS,
                                        &mut options.draft_diffuse_tint,
                                        fg,
                                        muted,
                                        card_bg,
                                    );
                                }
                            }
                            SettingsSurfaceMode::Solid => {
                                paint_color_divider(ui);
                                paint_color_row_text(
                                    ui,
                                    fg,
                                    muted,
                                    "Color solido",
                                    "Color de fondo de paneles y menus",
                                );
                                ui.add_space(12.0);
                                paint_color_swatch_picker(
                                    ui,
                                    "solid",
                                    &SOLID_COLOR_PRESETS,
                                    &mut options.draft_solid_color,
                                    fg,
                                    muted,
                                    card_bg,
                                );
                            }
                        }
                    });

                    paint_color_section_title(ui, "Contraste", fg);
                    paint_color_card(ui, width, card_bg, |ui| {
                        paint_compact_slider_row(
                            ui,
                            fg,
                            muted,
                            "Contraste del texto",
                            &mut options.draft_contrast,
                            0.0..=100.0,
                        );
                        ui.label(
                            egui::RichText::new(
                                "Valores altos oscurecen el texto en modo claro y lo aclaran en modo oscuro.",
                            )
                            .size(10.5)
                            .color(muted),
                        );
                    });
                    ui.add_space(16.0);
                });
        },
    );
}

fn settings_separator(card_bg: Color32) -> Color32 {
    settings_surface(
        card_bg,
        Color32::from_rgb(222, 225, 231),
        Color32::from_rgba_unmultiplied(224, 228, 236, 36),
    )
}

fn paint_color_section_title(ui: &mut egui::Ui, title: &str, fg: Color32) {
    ui.add_space(16.0);
    ui.label(egui::RichText::new(title).size(14.5).color(fg));
    ui.add_space(8.0);
}

fn paint_color_card(
    ui: &mut egui::Ui,
    width: f32,
    card_bg: Color32,
    add_contents: impl FnOnce(&mut egui::Ui),
) {
    let background = ui.painter().add(Shape::Noop);
    let response = egui::Frame::none()
        .fill(Color32::TRANSPARENT)
        .rounding(12.0)
        .stroke(Stroke::new(1.0, settings_border(card_bg)))
        .inner_margin(egui::Margin::symmetric(18.0, 16.0))
        .show(ui, |ui| {
            let inner_width = (width - 38.0).max(1.0);
            ui.set_min_width(inner_width);
            ui.set_max_width(inner_width);
            add_contents(ui);
        });
    ui.painter().set(
        background,
        settings_surface_shape(
            ui,
            response.response.rect,
            Rounding::same(12.0),
            card_bg,
            crate::mbs::MaterialSurface::Control,
        ),
    );
}

fn paint_color_divider(ui: &mut egui::Ui) {
    ui.add_space(12.0);
    ui.separator();
    ui.add_space(8.0);
}

fn paint_color_row_text(
    ui: &mut egui::Ui,
    fg: Color32,
    muted: Color32,
    title: &str,
    subtitle: &str,
) {
    ui.label(egui::RichText::new(title).size(13.0).color(fg));
    ui.label(egui::RichText::new(subtitle).size(10.5).color(muted));
}

/// Dos miniaturas de escritorio (claro y oscuro); la elegida se marca con el color de acento.
fn paint_theme_mode_choice(
    ui: &mut egui::Ui,
    fg: Color32,
    muted: Color32,
    card_bg: Color32,
    options: &mut ColorCustomizationState,
) {
    let accent = options.draft_accent;
    let available = ui.available_width();
    let gap = 14.0;
    let tile_w = ((available - gap) * 0.5).min(260.0);
    let tile_h = (tile_w * 0.58 + 34.0).max(110.0);
    let (row, _) = ui.allocate_exact_size(vec2(available, tile_h), Sense::hover());
    for (index, (mode, label)) in [
        (SettingsThemeMode::Light, "Claro"),
        (SettingsThemeMode::Dark, "Oscuro"),
    ]
    .into_iter()
    .enumerate()
    {
        let tile = Rect::from_min_size(
            row.min + vec2(index as f32 * (tile_w + gap), 0.0),
            vec2(tile_w, tile_h),
        );
        let response = ui.interact(
            tile,
            ui.id().with(("theme-mode-tile", label)),
            Sense::click(),
        );
        if response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if response.clicked() {
            options.draft_mode = mode;
        }
        let selected = options.draft_mode == mode;
        let preview = Rect::from_min_size(tile.min, vec2(tile_w, tile_h - 32.0));
        paint_theme_preview(ui, preview, mode == SettingsThemeMode::Dark, accent);
        ui.painter().rect_stroke(
            preview,
            Rounding::same(10.0),
            if selected {
                Stroke::new(2.0, accent)
            } else if response.hovered() {
                Stroke::new(1.0, muted)
            } else {
                Stroke::new(1.0, settings_border(card_bg))
            },
        );

        let radio = pos2(tile.left() + 10.0, tile.bottom() - 13.0);
        if selected {
            ui.painter().circle_filled(radio, 8.0, accent);
            ui.painter().circle_filled(radio, 3.2, readable_on(accent));
        } else {
            ui.painter()
                .circle_stroke(radio, 7.5, Stroke::new(1.5, muted));
        }
        ui.painter().text(
            radio + vec2(16.0, 0.0),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(12.5),
            fg,
        );
    }
}

fn paint_theme_preview(ui: &egui::Ui, rect: Rect, dark: bool, accent: Color32) {
    let (desk, window, sidebar, line, strong) = if dark {
        (
            Color32::from_rgb(28, 29, 33),
            Color32::from_rgb(46, 47, 52),
            Color32::from_rgb(38, 39, 44),
            Color32::from_rgb(78, 80, 88),
            Color32::from_rgb(200, 203, 210),
        )
    } else {
        (
            Color32::from_rgb(226, 230, 238),
            Color32::from_rgb(255, 255, 255),
            Color32::from_rgb(240, 241, 244),
            Color32::from_rgb(214, 218, 226),
            Color32::from_rgb(70, 74, 84),
        )
    };
    let painter = ui.painter();
    painter.rect_filled(rect, Rounding::same(10.0), desk);
    let window_rect = Rect::from_min_max(
        rect.min + vec2(rect.width() * 0.12, rect.height() * 0.16),
        rect.max - vec2(rect.width() * 0.12, 0.0),
    );
    painter.rect_filled(
        window_rect,
        Rounding {
            nw: 8.0,
            ne: 8.0,
            sw: 0.0,
            se: 0.0,
        },
        window,
    );
    let side = Rect::from_min_max(
        window_rect.min + vec2(0.0, 14.0),
        pos2(
            window_rect.left() + window_rect.width() * 0.28,
            window_rect.bottom(),
        ),
    );
    painter.rect_filled(side, Rounding::ZERO, sidebar);
    painter.circle_filled(window_rect.left_top() + vec2(9.0, 7.0), 3.0, accent);
    painter.rect_filled(
        Rect::from_min_size(side.min + vec2(6.0, 8.0), vec2(side.width() - 12.0, 7.0)),
        Rounding::same(3.5),
        Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 150),
    );
    for row in 0..2 {
        painter.rect_filled(
            Rect::from_min_size(
                side.min + vec2(6.0, 21.0 + row as f32 * 11.0),
                vec2(side.width() * 0.6, 5.0),
            ),
            Rounding::same(2.5),
            line,
        );
    }
    let content_left = side.right() + 10.0;
    let content_w = window_rect.right() - content_left - 10.0;
    painter.rect_filled(
        Rect::from_min_size(
            pos2(content_left, side.top() + 8.0),
            vec2(content_w * 0.55, 7.0),
        ),
        Rounding::same(3.5),
        strong,
    );
    for row in 0..3 {
        painter.rect_filled(
            Rect::from_min_size(
                pos2(content_left, side.top() + 22.0 + row as f32 * 11.0),
                vec2(content_w * (0.9 - row as f32 * 0.18), 5.0),
            ),
            Rounding::same(2.5),
            line,
        );
    }
    painter.rect_filled(
        Rect::from_min_size(
            pos2(window_rect.right() - 40.0, window_rect.bottom() - 18.0),
            vec2(30.0, 11.0),
        ),
        Rounding::same(5.5),
        accent,
    );
}

/// Fila de colores predefinidos mas un boton "personalizado" que despliega la rueda de color.
fn paint_color_swatch_picker(
    ui: &mut egui::Ui,
    id: &str,
    presets: &[Color32],
    color: &mut Color32,
    fg: Color32,
    muted: Color32,
    card_bg: Color32,
) {
    use egui_phosphor::regular as icons;
    let open_id = ui.id().with(("color-custom-open", id));
    let mut custom_open = ui.data(|data| data.get_temp::<bool>(open_id).unwrap_or(false));
    let is_preset = presets.contains(color);

    let swatch = 30.0;
    let gap = 10.0;
    let available = ui.available_width();
    let per_row = (((available + gap) / (swatch + gap)).floor() as usize).max(1);
    let count = presets.len() + 1;
    let rows = count.div_ceil(per_row);
    let (block, _) = ui.allocate_exact_size(
        vec2(available, rows as f32 * (swatch + gap) - gap + 4.0),
        Sense::hover(),
    );
    for index in 0..count {
        let center = block.min
            + vec2(
                (index % per_row) as f32 * (swatch + gap) + swatch * 0.5 + 2.0,
                (index / per_row) as f32 * (swatch + gap) + swatch * 0.5 + 2.0,
            );
        let rect = Rect::from_center_size(center, Vec2::splat(swatch));
        let response = ui.interact(
            rect,
            ui.id().with(("color-swatch", id, index)),
            Sense::click(),
        );
        if response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let radius = swatch * 0.5 - if response.hovered() { 0.0 } else { 1.5 };

        if let Some(&preset) = presets.get(index) {
            if response.clicked() {
                *color = preset;
                custom_open = false;
            }
            ui.painter().circle_filled(center, radius, preset);
            ui.painter().circle_stroke(
                center,
                radius,
                Stroke::new(1.0, Color32::from_black_alpha(28)),
            );
            if *color == preset {
                ui.painter()
                    .circle_stroke(center, radius + 3.5, Stroke::new(2.0, fg));
                phosphor_icon(
                    ui.painter(),
                    center,
                    icons::CHECK,
                    14.0,
                    readable_on(preset),
                );
            }
            response.on_hover_text(format!(
                "#{:02X}{:02X}{:02X}",
                preset.r(),
                preset.g(),
                preset.b()
            ));
        } else {
            if response.clicked() {
                custom_open = !custom_open;
            }
            paint_hue_ring(ui, center, radius);
            let custom_selected = custom_open || !is_preset;
            ui.painter().circle_filled(
                center,
                radius - 5.0,
                if is_preset { card_bg } else { *color },
            );
            phosphor_icon(
                ui.painter(),
                center,
                if custom_open {
                    icons::CARET_UP
                } else {
                    icons::PLUS
                },
                13.0,
                if is_preset { fg } else { readable_on(*color) },
            );
            if custom_selected {
                ui.painter()
                    .circle_stroke(center, radius + 3.5, Stroke::new(2.0, fg));
            }
            response.on_hover_text("Color personalizado");
        }
    }

    if custom_open {
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            let wheel = 156.0_f32.min(ui.available_width() * 0.5).max(110.0);
            paint_circular_color_picker(ui, color, &format!("{id}-wheel"), wheel);
            ui.add_space(18.0);
            ui.vertical(|ui| {
                ui.add_space(8.0);
                let (preview, _) = ui.allocate_exact_size(vec2(64.0, 40.0), Sense::hover());
                ui.painter()
                    .rect_filled(preview, Rounding::same(8.0), *color);
                ui.painter().rect_stroke(
                    preview,
                    Rounding::same(8.0),
                    Stroke::new(1.0, Color32::from_black_alpha(30)),
                );
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(format!(
                        "#{:02X}{:02X}{:02X}",
                        color.r(),
                        color.g(),
                        color.b()
                    ))
                    .size(13.0)
                    .color(fg),
                );
                ui.add_space(10.0);
                ui.label(egui::RichText::new("Brillo").size(11.0).color(muted));
                let mut hsva = egui::ecolor::Hsva::from(*color);
                let before = hsva.v;
                ui.add_sized(
                    [150.0, 20.0],
                    egui::Slider::new(&mut hsva.v, 0.05..=1.0)
                        .show_value(false)
                        .trailing_fill(true),
                );
                if (before - hsva.v).abs() > f32::EPSILON {
                    *color = Color32::from(hsva);
                }
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new("Arrastra en la rueda para elegir el tono")
                        .size(10.0)
                        .color(muted),
                );
            });
        });
    }
    ui.data_mut(|data| data.insert_temp(open_id, custom_open));
}

fn paint_hue_ring(ui: &egui::Ui, center: egui::Pos2, radius: f32) {
    let segments = 36usize;
    let mut mesh = egui::Mesh::default();
    for index in 0..=segments {
        let hue = index as f32 / segments as f32;
        let angle = hue * std::f32::consts::TAU;
        let direction = vec2(angle.cos(), angle.sin());
        let color = Color32::from(egui::ecolor::Hsva::new(hue, 0.85, 0.95, 1.0));
        mesh.colored_vertex(center + direction * radius, color);
        mesh.colored_vertex(center + direction * (radius - 5.0), color);
        if index > 0 {
            let base = (index as u32 - 1) * 2;
            mesh.add_triangle(base, base + 1, base + 2);
            mesh.add_triangle(base + 1, base + 2, base + 3);
        }
    }
    ui.painter().add(Shape::mesh(mesh));
}

/// Control segmentado Glass / Difuso / Solido.
fn paint_surface_mode_selector(
    ui: &mut egui::Ui,
    fg: Color32,
    muted: Color32,
    card_bg: Color32,
    options: &mut ColorCustomizationState,
    _accent: Color32,
) {
    use egui_phosphor::regular as icons;
    let width = ui.available_width();
    let compact = width < 240.0;
    let (track, _) = ui.allocate_exact_size(
        vec2(width, if compact { 62.0 } else { 40.0 }),
        Sense::hover(),
    );
    settings_rect(
        ui,
        track,
        Rounding::same(10.0),
        settings_surface(
            card_bg,
            Color32::from_rgb(236, 238, 242),
            Color32::from_gray(38),
        ),
        crate::mbs::MaterialSurface::Control,
    );
    let segment_w = (track.width() - 8.0) / 3.0;
    for (index, (label, icon, mode)) in [
        ("Glass", icons::DROP, SettingsSurfaceMode::Glass),
        ("Difuso", icons::CLOUD, SettingsSurfaceMode::Diffuse),
        ("Solido", icons::SQUARE, SettingsSurfaceMode::Solid),
    ]
    .into_iter()
    .enumerate()
    {
        let segment = Rect::from_min_size(
            track.min + vec2(4.0 + index as f32 * segment_w, 4.0),
            vec2(segment_w, track.height() - 8.0),
        );
        let response = ui.interact(
            segment,
            ui.id().with(("surface-mode", label)),
            Sense::click(),
        );
        if response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if response.clicked() {
            options.draft_surface_mode = mode;
        }
        let selected = options.draft_surface_mode == mode;
        if selected {
            ui.painter().rect_filled(
                segment.translate(vec2(0.0, 1.0)),
                Rounding::same(8.0),
                Color32::from_black_alpha(18),
            );
            settings_rect(
                ui,
                segment,
                Rounding::same(8.0),
                settings_surface(card_bg, Color32::WHITE, Color32::from_gray(64)),
                crate::mbs::MaterialSurface::Hover,
            );
        } else if response.hovered() {
            settings_rect(
                ui,
                segment,
                Rounding::same(8.0),
                settings_surface(
                    card_bg,
                    Color32::from_rgb(226, 229, 235),
                    Color32::from_gray(50),
                ),
                crate::mbs::MaterialSurface::Hover,
            );
        }
        let text_color = if selected { fg } else { muted };
        let galley =
            ui.painter()
                .layout_no_wrap(label.to_owned(), FontId::proportional(12.0), text_color);
        let content_w = 16.0 + 6.0 + galley.size().x;
        let start = segment.center().x - content_w * 0.5;
        phosphor_icon(
            ui.painter(),
            if compact {
                pos2(segment.center().x, segment.top() + 15.0)
            } else {
                pos2(start + 8.0, segment.center().y)
            },
            icon,
            14.0,
            text_color,
        );
        ui.painter().galley(
            if compact {
                pos2(
                    segment.center().x - galley.size().x * 0.5,
                    segment.bottom() - 20.0,
                )
            } else {
                pos2(start + 22.0, segment.center().y - galley.size().y * 0.5)
            },
            galley,
            text_color,
        );
    }
}

fn paint_compact_slider_row(
    ui: &mut egui::Ui,
    fg: Color32,
    muted: Color32,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
) {
    if ui.available_width() < 320.0 {
        ui.label(egui::RichText::new(label).size(13.0).color(fg));
        ui.horizontal(|ui| {
            let slider_width = (ui.available_width() - 46.0).max(24.0);
            ui.add_sized(
                [slider_width, 24.0],
                egui::Slider::new(value, range)
                    .show_value(false)
                    .trailing_fill(true),
            );
            ui.label(
                egui::RichText::new(format!("{value:.0}%"))
                    .size(11.0)
                    .color(muted),
            );
        });
        return;
    }
    ui.horizontal(|ui| {
        ui.set_min_height(34.0);
        ui.label(egui::RichText::new(label).size(13.0).color(fg));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_sized(
                [38.0, 20.0],
                egui::Label::new(
                    egui::RichText::new(format!("{value:.0}%"))
                        .size(11.0)
                        .color(muted),
                ),
            );
            ui.add_sized(
                [ui.available_width().min(240.0), 24.0],
                egui::Slider::new(value, range)
                    .show_value(false)
                    .trailing_fill(true),
            );
        });
    });
}

#[allow(clippy::too_many_arguments)]
fn paint_inline_toggle(
    ui: &mut egui::Ui,
    fg: Color32,
    muted: Color32,
    card_bg: Color32,
    accent: Color32,
    title: &str,
    subtitle: &str,
    value: &mut bool,
    id: &str,
) {
    let (row, response) = ui.allocate_exact_size(vec2(ui.available_width(), 48.0), Sense::click());
    if response.clicked() {
        *value = !*value;
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    ui.painter().text(
        row.left_top() + vec2(0.0, 7.0),
        Align2::LEFT_TOP,
        title,
        FontId::proportional(13.0),
        fg,
    );
    ui.painter().text(
        row.left_top() + vec2(0.0, 27.0),
        Align2::LEFT_TOP,
        subtitle,
        FontId::proportional(10.5),
        muted,
    );
    let t = ui
        .ctx()
        .animate_bool_with_time(ui.id().with(("inline-toggle", id)), *value, 0.14);
    let toggle = Rect::from_center_size(row.right_center() - vec2(28.0, 0.0), vec2(46.0, 25.0));
    let off = settings_surface(
        card_bg,
        Color32::from_rgb(196, 202, 214),
        Color32::from_gray(80),
    );
    let lerp = |a: u8, b: u8| egui::lerp(a as f32..=b as f32, t).round() as u8;
    ui.painter().rect_filled(
        toggle,
        Rounding::same(toggle.height() * 0.5),
        Color32::from_rgb(
            lerp(off.r(), accent.r()),
            lerp(off.g(), accent.g()),
            lerp(off.b(), accent.b()),
        ),
    );
    let knob_x = egui::lerp((toggle.left() + 12.5)..=(toggle.right() - 12.5), t);
    ui.painter()
        .circle_filled(pos2(knob_x, toggle.center().y), 9.0, Color32::WHITE);
    response
        .widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, *value, id));
}

fn paint_circular_color_picker(ui: &mut egui::Ui, color: &mut Color32, id: &str, diameter: f32) {
    let mut hsva = egui::ecolor::Hsva::from(*color);
    let (rect, response) =
        ui.allocate_exact_size(vec2(diameter, diameter), Sense::click_and_drag());
    let center = rect.center();
    let radius = rect.width().min(rect.height()) * 0.5 - 2.0;
    let segments = 120usize;
    let mut mesh = egui::Mesh::default();
    let center_color = Color32::from(egui::ecolor::Hsva::new(0.0, 0.0, hsva.v, 1.0));
    mesh.colored_vertex(center, center_color);
    for index in 0..=segments {
        let hue = index as f32 / segments as f32;
        let angle = hue * std::f32::consts::TAU;
        let point = center + vec2(angle.cos(), angle.sin()) * radius;
        mesh.colored_vertex(
            point,
            Color32::from(egui::ecolor::Hsva::new(hue, 1.0, hsva.v, 1.0)),
        );
        if index > 0 {
            mesh.add_triangle(0, index as u32, index as u32 + 1);
        }
    }
    ui.painter().add(Shape::mesh(mesh));
    ui.painter().circle_stroke(
        center,
        radius,
        Stroke::new(1.0, Color32::from_black_alpha(30)),
    );

    if response.dragged() || response.clicked() {
        if let Some(pointer) = response.interact_pointer_pos() {
            let delta = pointer - center;
            hsva.h = (delta.y.atan2(delta.x) / std::f32::consts::TAU).rem_euclid(1.0);
            hsva.s = (delta.length() / radius).clamp(0.0, 1.0);
            *color = Color32::from(hsva);
        }
    }
    if response.hovered() || response.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
    }

    let angle = hsva.h * std::f32::consts::TAU;
    let marker = center + vec2(angle.cos(), angle.sin()) * radius * hsva.s;
    ui.painter().circle_filled(marker, 7.0, Color32::from(hsva));
    ui.painter()
        .circle_stroke(marker, 8.5, Stroke::new(2.0, Color32::WHITE));
    ui.painter().circle_stroke(
        marker,
        10.0,
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(20, 24, 31, 120)),
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::ColorButton, true, id));
}

fn paint_start_menu_customization_detail(
    ui: &mut egui::Ui,
    inner: Rect,
    fg: Color32,
    muted: Color32,
    card_bg: Color32,
    active_panel: &mut Option<usize>,
    options: &mut StartMenuCustomizationState,
    system_accent: Color32,
) {
    use egui_phosphor::regular as icons;

    let back = Rect::from_min_size(inner.left_top(), Vec2::splat(34.0));
    let back_response = ui.interact(
        back,
        ui.id().with("start-menu-customization-back"),
        Sense::click(),
    );
    if back_response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if back_response.clicked() {
        *active_panel = None;
    }
    phosphor_icon(ui.painter(), back.center(), icons::ARROW_LEFT, 18.0, fg);

    ui.painter().text(
        inner.left_top() + vec2(48.0, -1.0),
        Align2::LEFT_TOP,
        "Menu principal",
        FontId::proportional(25.0),
        fg,
    );
    ui.painter().text(
        inner.left_top() + vec2(48.0, 33.0),
        Align2::LEFT_TOP,
        "Personaliza el launcher, sus accesos y contenido.",
        FontId::proportional(12.0),
        muted,
    );

    let content = Rect::from_min_max(
        inner.left_top() + vec2(8.0, 72.0),
        inner.right_bottom() - vec2(8.0, 8.0),
    );
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(content)
            .id_salt("start-menu-customization-scroll-ui"),
        |ui| {
            egui::ScrollArea::vertical()
                .id_salt("start-menu-customization-scroll")
                .scroll_bar_visibility(ScrollBarVisibility::VisibleWhenNeeded)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let width = ui.available_width().min(content.width() - 8.0).max(1.0);
                    ui.set_width(width);
                    let preview_height = (width * 0.56).clamp(250.0, 520.0);
                    let (preview_rect, _) =
                        ui.allocate_exact_size(vec2(width, preview_height), Sense::hover());
                    paint_start_menu_customization_preview(
                        ui,
                        preview_rect,
                        card_bg,
                        system_accent,
                        options,
                    );
                    ui.add_space(14.0);

                    let (header, _) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::hover());
                    ui.painter().text(
                        header.left_center() + vec2(18.0, 0.0),
                        Align2::LEFT_CENTER,
                        "Ajustes",
                        FontId::proportional(14.0),
                        fg,
                    );
                    paint_taskbar_slider_row(
                        ui,
                        fg,
                        muted,
                        card_bg,
                        system_accent,
                        "Tamano del menu",
                        "Escala general del launcher",
                        "%",
                        80.0,
                        115.0,
                        &mut options.scale,
                        "start-menu-scale",
                    );
                    paint_taskbar_toggle_row(
                        ui,
                        fg,
                        muted,
                        card_bg,
                        system_accent,
                        "Mostrar busqueda",
                        "Buscador de aplicaciones y archivos",
                        &mut options.show_search,
                        "start-menu-show-search",
                    );
                    paint_taskbar_toggle_row(
                        ui,
                        fg,
                        muted,
                        card_bg,
                        system_accent,
                        "Mostrar Continuar",
                        "Archivos y carpetas usados recientemente",
                        &mut options.show_continue,
                        "start-menu-show-continue",
                    );
                    paint_taskbar_toggle_row(
                        ui,
                        fg,
                        muted,
                        card_bg,
                        system_accent,
                        "Mostrar lugares",
                        "Accesos locales del panel lateral",
                        &mut options.show_places,
                        "start-menu-show-places",
                    );
                    paint_taskbar_toggle_row(
                        ui,
                        fg,
                        muted,
                        card_bg,
                        system_accent,
                        "Controles de energia",
                        "Suspender, reiniciar y apagar",
                        &mut options.show_power,
                        "start-menu-show-power",
                    );
                });
        },
    );
}

fn paint_start_menu_customization_preview(
    ui: &mut egui::Ui,
    rect: Rect,
    card_bg: Color32,
    accent: Color32,
    options: &StartMenuCustomizationState,
) {
    use egui_phosphor::regular as icons;

    paint_card(ui, rect, card_bg);
    let screen = rect.shrink2(vec2(12.0, 11.0));
    paint_preview_wallpaper(ui, screen);

    let scale = (options.scale / 100.0).clamp(0.8, 1.15);
    let max_size = screen.size() - vec2(22.0, 18.0);
    let menu_size = vec2(max_size.x * 0.72 * scale, max_size.y * 0.86 * scale).min(max_size);
    let menu = Rect::from_min_size(
        pos2(
            screen.center().x - menu_size.x * 0.5,
            screen.bottom() - menu_size.y - 9.0,
        ),
        menu_size,
    );
    let rounding = (menu.height() * 0.04).clamp(8.0, 18.0);
    ui.painter().rect_filled(
        menu.translate(vec2(0.0, 3.0)),
        Rounding::same(rounding),
        Color32::from_rgba_unmultiplied(31, 45, 72, 42),
    );
    ui.painter().rect_filled(
        menu,
        Rounding::same(rounding),
        Color32::from_rgb(250, 250, 249),
    );
    ui.painter().rect_stroke(
        menu,
        Rounding::same(rounding),
        Stroke::new(1.0, Color32::from_rgb(215, 218, 224)),
    );

    let sidebar_w = (menu.width() * 0.25).clamp(78.0, 190.0);
    let sidebar = Rect::from_min_max(pos2(menu.right() - sidebar_w, menu.top()), menu.max);
    ui.painter().rect_filled(
        sidebar,
        Rounding {
            nw: 0.0,
            ne: rounding,
            sw: 0.0,
            se: rounding,
        },
        Color32::from_rgb(235, 239, 248),
    );
    ui.painter().line_segment(
        [sidebar.left_top(), sidebar.left_bottom()],
        Stroke::new(1.0, Color32::from_rgb(211, 216, 226)),
    );

    let unit = (menu.height() / 430.0).clamp(0.42, 1.0);
    let main = Rect::from_min_max(
        menu.left_top() + vec2(18.0 * unit, 14.0 * unit),
        pos2(sidebar.left() - 15.0 * unit, menu.bottom() - 14.0 * unit),
    );
    ui.painter().circle_stroke(
        main.left_top() + vec2(10.0 * unit, 10.0 * unit),
        7.0 * unit,
        Stroke::new((2.0 * unit).max(1.0), accent),
    );
    ui.painter().text(
        main.left_top() + vec2(24.0 * unit, 10.0 * unit),
        Align2::LEFT_CENTER,
        "Inicio",
        FontId::proportional((18.0 * unit).max(8.5)),
        Color32::from_rgb(31, 35, 44),
    );

    let search_bottom = if options.show_search {
        let search = Rect::from_min_size(
            main.left_top() + vec2(0.0, 36.0 * unit),
            vec2(main.width(), 32.0 * unit),
        );
        ui.painter().rect_filled(
            search,
            Rounding::same(7.0 * unit),
            Color32::from_rgb(236, 238, 242),
        );
        phosphor_icon(
            ui.painter(),
            search.left_center() + vec2(15.0 * unit, 0.0),
            icons::MAGNIFYING_GLASS,
            (13.0 * unit).max(7.0),
            Color32::from_rgb(91, 97, 111),
        );
        ui.painter().text(
            search.left_center() + vec2(29.0 * unit, 0.0),
            Align2::LEFT_CENTER,
            "Buscar",
            FontId::proportional((10.0 * unit).max(6.5)),
            Color32::from_rgb(91, 97, 111),
        );
        search.bottom() + 10.0 * unit
    } else {
        main.top() + 31.0 * unit
    };

    ui.painter().text(
        pos2(main.left(), search_bottom),
        Align2::LEFT_TOP,
        "Aplicaciones",
        FontId::proportional((11.5 * unit).max(7.0)),
        Color32::from_rgb(44, 48, 58),
    );
    let apps_top = search_bottom + 20.0 * unit;
    let gap = 6.0 * unit;
    let app_w = (main.width() - gap * 3.0) / 4.0;
    let app_h = 50.0 * unit;
    let app_icons = [
        (icons::GEAR_SIX, Color32::from_rgb(78, 108, 211)),
        (icons::FOLDER_SIMPLE, Color32::from_rgb(238, 174, 48)),
        (icons::GLOBE, Color32::from_rgb(57, 140, 189)),
        (icons::APP_WINDOW, Color32::from_rgb(61, 164, 130)),
        (icons::IMAGE, Color32::from_rgb(200, 86, 137)),
        (icons::MUSIC_NOTE, Color32::from_rgb(111, 84, 202)),
        (icons::TERMINAL_WINDOW, Color32::from_rgb(67, 121, 188)),
        (icons::VIDEO, Color32::from_rgb(221, 105, 66)),
    ];
    for (index, (glyph, color)) in app_icons.into_iter().enumerate() {
        let column = index % 4;
        let row = index / 4;
        let tile = Rect::from_min_size(
            pos2(
                main.left() + column as f32 * (app_w + gap),
                apps_top + row as f32 * (app_h + gap),
            ),
            vec2(app_w, app_h),
        );
        ui.painter().rect_filled(
            tile,
            Rounding::same(6.0 * unit),
            Color32::from_rgb(246, 247, 249),
        );
        phosphor_icon(
            ui.painter(),
            tile.center(),
            glyph,
            (18.0 * unit).max(8.0),
            color,
        );
    }

    if options.show_continue {
        let recent_top = apps_top + (app_h + gap) * 2.0 + 8.0 * unit;
        ui.painter().text(
            pos2(main.left(), recent_top),
            Align2::LEFT_TOP,
            "Continuar",
            FontId::proportional((11.5 * unit).max(7.0)),
            Color32::from_rgb(44, 48, 58),
        );
        let row_top = recent_top + 18.0 * unit;
        let recent_w = (main.width() - gap) * 0.5;
        for index in 0..2 {
            let recent = Rect::from_min_size(
                pos2(main.left() + index as f32 * (recent_w + gap), row_top),
                vec2(recent_w, 28.0 * unit),
            );
            ui.painter().rect_filled(
                recent,
                Rounding::same(5.0 * unit),
                Color32::from_rgb(246, 247, 249),
            );
            phosphor_icon(
                ui.painter(),
                recent.left_center() + vec2(12.0 * unit, 0.0),
                icons::FOLDER_SIMPLE,
                (13.0 * unit).max(7.0),
                Color32::from_rgb(232, 169, 45),
            );
        }
    }

    let side_left = sidebar.left() + 12.0 * unit;
    let avatar = pos2(side_left + 10.0 * unit, sidebar.top() + 20.0 * unit);
    ui.painter()
        .circle_filled(avatar, 10.0 * unit, Color32::from_rgb(93, 104, 126));
    phosphor_icon(
        ui.painter(),
        avatar,
        icons::USER,
        (12.0 * unit).max(6.5),
        Color32::WHITE,
    );
    ui.painter().text(
        avatar + vec2(16.0 * unit, 0.0),
        Align2::LEFT_CENTER,
        "Kenneth",
        FontId::proportional((10.0 * unit).max(6.5)),
        Color32::from_rgb(38, 42, 51),
    );

    if options.show_places {
        for (index, glyph) in [icons::DESKTOP, icons::FILE_TEXT, icons::DOWNLOAD_SIMPLE]
            .into_iter()
            .enumerate()
        {
            let center = pos2(
                side_left + 8.0 * unit,
                sidebar.top() + (58.0 + index as f32 * 31.0) * unit,
            );
            phosphor_icon(
                ui.painter(),
                center,
                glyph,
                (12.0 * unit).max(6.5),
                Color32::from_rgb(71, 117, 188),
            );
            ui.painter().line_segment(
                [
                    center + vec2(15.0 * unit, 0.0),
                    center + vec2((sidebar_w - 38.0) * unit, 0.0),
                ],
                Stroke::new((3.0 * unit).max(1.5), Color32::from_rgb(188, 195, 208)),
            );
        }
    }

    phosphor_icon(
        ui.painter(),
        pos2(side_left + 8.0 * unit, sidebar.bottom() - 47.0 * unit),
        icons::GEAR_SIX,
        (12.0 * unit).max(6.5),
        accent,
    );
    if options.show_power {
        ui.painter().line_segment(
            [
                pos2(sidebar.left() + 10.0 * unit, sidebar.bottom() - 32.0 * unit),
                pos2(
                    sidebar.right() - 10.0 * unit,
                    sidebar.bottom() - 32.0 * unit,
                ),
            ],
            Stroke::new(1.0, Color32::from_rgb(211, 216, 228)),
        );
        for (index, (glyph, color)) in [
            (icons::MOON, Color32::from_rgb(84, 107, 179)),
            (
                icons::ARROW_COUNTER_CLOCKWISE,
                Color32::from_rgb(54, 139, 128),
            ),
            (icons::POWER, Color32::from_rgb(201, 78, 76)),
        ]
        .into_iter()
        .enumerate()
        {
            phosphor_icon(
                ui.painter(),
                pos2(
                    sidebar.left() + sidebar.width() * (index as f32 + 0.5) / 3.0,
                    sidebar.bottom() - 16.0 * unit,
                ),
                glyph,
                (12.0 * unit).max(6.5),
                color,
            );
        }
    }
}

fn paint_submenu_customization_detail(
    ui: &mut egui::Ui,
    inner: Rect,
    fg: Color32,
    muted: Color32,
    card_bg: Color32,
    active_panel: &mut Option<usize>,
    options: &mut SubmenuCustomizationState,
    system_accent: Color32,
) {
    use egui_phosphor::regular as icons;

    let back = Rect::from_min_size(inner.left_top(), Vec2::splat(34.0));
    let back_response = ui.interact(
        back,
        ui.id().with("submenu-customization-back"),
        Sense::click(),
    );
    if back_response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if back_response.clicked() {
        *active_panel = None;
    }
    phosphor_icon(ui.painter(), back.center(), icons::ARROW_LEFT, 18.0, fg);

    ui.painter().text(
        inner.left_top() + vec2(48.0, -1.0),
        Align2::LEFT_TOP,
        "Submenu",
        FontId::proportional(25.0),
        fg,
    );
    ui.painter().text(
        inner.left_top() + vec2(48.0, 33.0),
        Align2::LEFT_TOP,
        "Organiza la bandeja y sus controles del sistema.",
        FontId::proportional(12.0),
        muted,
    );

    let content = Rect::from_min_max(
        inner.left_top() + vec2(8.0, 72.0),
        inner.right_bottom() - vec2(8.0, 8.0),
    );
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(content)
            .id_salt("submenu-customization-scroll-ui"),
        |ui| {
            egui::ScrollArea::vertical()
                .id_salt("submenu-customization-scroll")
                .scroll_bar_visibility(ScrollBarVisibility::VisibleWhenNeeded)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let width = ui.available_width().min(content.width() - 8.0).max(1.0);
                    ui.set_width(width);
                    let preview_height = if options.alternate_layout {
                        (width * 0.62).clamp(330.0, 440.0)
                    } else {
                        (width * 0.44).clamp(250.0, 390.0)
                    };
                    let (preview_rect, _) =
                        ui.allocate_exact_size(vec2(width, preview_height), Sense::hover());
                    paint_submenu_layout_preview(
                        ui,
                        preview_rect,
                        fg,
                        muted,
                        card_bg,
                        system_accent,
                        options,
                    );
                    ui.add_space(14.0);

                    paint_submenu_layout_selector(
                        ui,
                        fg,
                        muted,
                        card_bg,
                        system_accent,
                        &mut options.alternate_layout,
                    );
                });
        },
    );
}

fn paint_submenu_layout_selector(
    ui: &mut egui::Ui,
    fg: Color32,
    muted: Color32,
    card_bg: Color32,
    accent: Color32,
    alternate: &mut bool,
) {
    let width = ui.available_width().max(0.0);
    let (label_rect, _) = ui.allocate_exact_size(vec2(width, 34.0), Sense::hover());
    ui.painter().text(
        label_rect.left_center() + vec2(18.0, 0.0),
        Align2::LEFT_CENTER,
        "Disposicion",
        FontId::proportional(14.0),
        fg,
    );
    let gap = 10.0;
    let card_width = (width - gap) * 0.5;
    let (row, _) = ui.allocate_exact_size(vec2(width, 68.0), Sense::hover());
    for (index, (title, subtitle)) in [
        ("Cubos", "Diseno predeterminado del sistema"),
        ("Detallado", "Procesos y conectividad ampliados"),
    ]
    .into_iter()
    .enumerate()
    {
        let card = Rect::from_min_size(
            pos2(row.left() + index as f32 * (card_width + gap), row.top()),
            vec2(card_width, row.height()),
        );
        let selected = *alternate == (index == 1);
        let response = ui.interact(
            card,
            ui.id().with(("submenu-layout-option", index)),
            Sense::click(),
        );
        if response.clicked() {
            *alternate = index == 1;
        }
        if response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        settings_rect(
            ui,
            card,
            Rounding::same(13.0),
            if crate::mbs::appearance(ui.ctx()).style == crate::mbs::MbsStyle::Glass {
                card_bg
            } else if selected {
                Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 28)
            } else {
                settings_surface(
                    card_bg,
                    Color32::from_rgb(250, 250, 248),
                    Color32::from_gray(51),
                )
            },
            crate::mbs::MaterialSurface::Control,
        );
        ui.painter().rect_stroke(
            card,
            Rounding::same(13.0),
            Stroke::new(
                if selected { 1.5 } else { 1.0 },
                if selected {
                    accent
                } else {
                    settings_border(card_bg)
                },
            ),
        );
        ui.painter().text(
            card.left_center() + vec2(16.0, -9.0),
            Align2::LEFT_CENTER,
            title,
            FontId::proportional(13.0),
            fg,
        );
        ui.painter().text(
            card.left_center() + vec2(16.0, 12.0),
            Align2::LEFT_CENTER,
            subtitle,
            FontId::proportional(9.0),
            muted,
        );
        let radio = card.right_center() - vec2(18.0, 0.0);
        ui.painter().circle_stroke(
            radio,
            8.0,
            Stroke::new(1.4, if selected { accent } else { muted }),
        );
        if selected {
            ui.painter().circle_filled(radio, 4.0, accent);
        }
    }
}

fn paint_submenu_layout_preview(
    ui: &mut egui::Ui,
    rect: Rect,
    fg: Color32,
    muted: Color32,
    card_bg: Color32,
    accent: Color32,
    options: &SubmenuCustomizationState,
) {
    use crate::desktop::system_icons::{Battery, Bluetooth, Toggle, Wifi};
    use egui_phosphor::regular as icons;

    let connectivity_icon = |p: &egui::Painter, center, index| match index {
        0 => Wifi::Connected(3).draw(p, center, 20.0, readable_on(accent), false),
        1 => Bluetooth::Off.draw(p, center, 20.0, fg, false),
        2 => Toggle::Airplane.draw(p, center, 20.0, fg, false),
        _ => Toggle::Night.draw(p, center, 20.0, fg, false),
    };
    let quick_icon = |p: &egui::Painter, center, index| match index {
        0 => Toggle::Location.draw(p, center, 20.0, fg, false),
        1 => phosphor_icon(p, center, icons::SHIELD_CHECK, 19.0, fg),
        2 => Battery::preview().draw(p, center, 22.0, fg),
        _ => phosphor_icon(p, center, icons::TRANSLATE, 19.0, fg),
    };

    paint_card(ui, rect, card_bg);
    let stage = rect.shrink2(vec2(16.0, 14.0));
    let panel_aspect = if options.alternate_layout {
        368.0 / 380.0
    } else {
        336.0 / 304.0
    };
    let mut panel_size = vec2(stage.height() * panel_aspect, stage.height());
    if panel_size.x > stage.width() {
        panel_size = vec2(stage.width(), stage.width() / panel_aspect);
    }
    let panel = Rect::from_center_size(stage.center(), panel_size);
    let shell = settings_surface(
        card_bg,
        Color32::from_rgb(225, 233, 242),
        Color32::from_gray(48),
    );
    let block = settings_surface(
        card_bg,
        Color32::from_rgb(174, 189, 207),
        Color32::from_gray(61),
    );
    if options.alternate_layout {
        paint_detailed_submenu_layout_preview(ui, panel, card_bg, accent);
        return;
    }

    let inset = panel.shrink(8.0);
    ui.painter().rect_filled(panel, Rounding::same(22.0), shell);

    let gap = 10.0;
    let (apps, connectivity, sliders, quick) = if options.alternate_layout {
        let top_height = (inset.height() * 0.45).max(92.0);
        let quick_height = (inset.height() * 0.20).max(48.0);
        let top = Rect::from_min_size(inset.min, vec2(inset.width(), top_height));
        let column_width = (inset.width() - gap) * 0.5;
        let apps = Rect::from_min_size(top.min, vec2(column_width, top.height()));
        let connectivity =
            Rect::from_min_max(pos2(apps.right() + gap, top.top()), top.right_bottom());
        let quick = Rect::from_min_size(
            pos2(inset.left(), top.bottom() + gap),
            vec2(inset.width(), quick_height),
        );
        let sliders = Rect::from_min_max(
            pos2(inset.left(), quick.bottom() + gap),
            inset.right_bottom(),
        );
        (apps, connectivity, sliders, quick)
    } else {
        let row_height = (inset.height() - gap) * 0.5;
        let top = Rect::from_min_size(inset.min, vec2(inset.width(), row_height));
        let bottom =
            Rect::from_min_max(pos2(inset.left(), top.bottom() + gap), inset.right_bottom());
        let column_width = (inset.width() - gap) * 0.5;
        let apps = Rect::from_min_size(top.min, vec2(column_width, top.height()));
        let connectivity =
            Rect::from_min_max(pos2(apps.right() + gap, top.top()), top.right_bottom());
        let sliders = Rect::from_min_size(bottom.min, vec2(column_width, bottom.height()));
        let quick = Rect::from_min_max(
            pos2(sliders.right() + gap, bottom.top()),
            bottom.right_bottom(),
        );
        (apps, connectivity, sliders, quick)
    };

    for card in [apps, connectivity, sliders, quick] {
        ui.painter().rect_filled(card, Rounding::same(15.0), block);
        ui.painter().rect_stroke(
            card,
            Rounding::same(15.0),
            Stroke::new(1.0, settings_border(card_bg)),
        );
    }

    if !options.alternate_layout {
        let mini_gap = 7.0;
        let mini_size =
            ((apps.width() - 20.0 - mini_gap) * 0.5).min((apps.height() - 20.0 - mini_gap) * 0.5);
        let mini_origin =
            apps.center() - vec2(mini_size * 2.0 + mini_gap, mini_size * 2.0 + mini_gap) * 0.5;
        for index in 0..4 {
            let tile = Rect::from_min_size(
                mini_origin
                    + vec2(
                        (index % 2) as f32 * (mini_size + mini_gap),
                        (index / 2) as f32 * (mini_size + mini_gap),
                    ),
                Vec2::splat(mini_size),
            );
            ui.painter().rect_filled(
                tile,
                Rounding::same(10.0),
                if index == 0 {
                    accent
                } else {
                    settings_surface(card_bg, Color32::WHITE, Color32::from_gray(72))
                },
            );
            connectivity_icon(ui.painter(), tile.center(), index);
        }

        let app_inner = connectivity.shrink2(vec2(10.0, 9.0));
        let app_gap = 6.0;
        let app_height = (app_inner.height() - app_gap) * 0.5;
        for (index, (glyph, name, detail)) in [
            (icons::CODE, "Code", "11 procesos"),
            (icons::GRAPHICS_CARD, "NVIDIA", "4 procesos"),
        ]
        .into_iter()
        .enumerate()
        {
            let row = Rect::from_min_size(
                pos2(
                    app_inner.left(),
                    app_inner.top() + index as f32 * (app_height + app_gap),
                ),
                vec2(app_inner.width(), app_height),
            );
            ui.painter().rect_filled(
                row,
                Rounding::same(10.0),
                settings_surface(card_bg, Color32::WHITE, Color32::from_gray(72)),
            );
            phosphor_icon(
                ui.painter(),
                row.left_center() + vec2(21.0, 0.0),
                glyph,
                18.0,
                if index == 0 { accent } else { fg },
            );
            ui.painter().text(
                row.left_center() + vec2(42.0, -7.0),
                Align2::LEFT_CENTER,
                name,
                FontId::proportional(12.0),
                fg,
            );
            ui.painter().text(
                row.left_center() + vec2(42.0, 8.0),
                Align2::LEFT_CENTER,
                detail,
                FontId::proportional(8.5),
                muted,
            );
        }

        let slider_inner = sliders.shrink2(vec2(16.0, 12.0));
        let slider_gap = 10.0;
        let slider_width = (slider_inner.width() - slider_gap) * 0.5;
        for (index, (glyph, value)) in [(icons::SUN, 0.68), (icons::SPEAKER_HIGH, 0.52)]
            .into_iter()
            .enumerate()
        {
            let column = Rect::from_min_size(
                pos2(
                    slider_inner.left() + index as f32 * (slider_width + slider_gap),
                    slider_inner.top(),
                ),
                vec2(slider_width, slider_inner.height()),
            );
            let track = Rect::from_min_max(
                column.left_top() + vec2(8.0, 2.0),
                column.right_bottom() - vec2(8.0, 24.0),
            );
            ui.painter().rect_filled(
                track,
                Rounding::same(track.width() * 0.5),
                settings_surface(card_bg, Color32::from_gray(214), Color32::from_gray(88)),
            );
            let filled = Rect::from_min_max(
                pos2(track.left(), track.bottom() - track.height() * value),
                track.right_bottom(),
            );
            ui.painter().with_clip_rect(filled).rect_filled(
                track,
                Rounding::same(track.width() * 0.5),
                Color32::WHITE,
            );
            phosphor_icon(
                ui.painter(),
                column.center_bottom() - vec2(0.0, 8.0),
                glyph,
                16.0,
                fg,
            );
        }

        let quick_inner = quick.shrink2(vec2(12.0, 10.0));
        let quick_gap = 7.0;
        let quick_size =
            ((quick_inner.width() - quick_gap) * 0.5).min((quick_inner.height() - quick_gap) * 0.5);
        let quick_origin = quick_inner.center()
            - vec2(quick_size * 2.0 + quick_gap, quick_size * 2.0 + quick_gap) * 0.5;
        for index in 0..4 {
            let tile = Rect::from_min_size(
                quick_origin
                    + vec2(
                        (index % 2) as f32 * (quick_size + quick_gap),
                        (index / 2) as f32 * (quick_size + quick_gap),
                    ),
                Vec2::splat(quick_size),
            );
            ui.painter().rect_filled(
                tile,
                Rounding::same(10.0),
                settings_surface(card_bg, Color32::WHITE, Color32::from_gray(72)),
            );
            quick_icon(ui.painter(), tile.center(), index);
        }
        return;
    }

    if options.show_background_apps {
        let rows = [
            (icons::CODE, "Code", "11 procesos"),
            (icons::GRAPHICS_CARD, "NVIDIA", "4 procesos"),
        ];
        let app_inner = apps.shrink2(vec2(10.0, 9.0));
        let row_gap = 6.0;
        let row_height = (app_inner.height() - row_gap) * 0.5;
        for (index, (glyph, name, detail)) in rows.into_iter().enumerate() {
            let row = Rect::from_min_size(
                pos2(
                    app_inner.left(),
                    app_inner.top() + index as f32 * (row_height + row_gap),
                ),
                vec2(app_inner.width(), row_height),
            );
            ui.painter().rect_filled(
                row,
                Rounding::same(10.0),
                settings_surface(card_bg, Color32::WHITE, Color32::from_gray(72)),
            );
            phosphor_icon(
                ui.painter(),
                row.left_center() + vec2(21.0, 0.0),
                glyph,
                18.0,
                if index == 0 { accent } else { fg },
            );
            ui.painter().text(
                row.left_center() + vec2(42.0, -7.0),
                Align2::LEFT_CENTER,
                name,
                FontId::proportional(12.0),
                fg,
            );
            ui.painter().text(
                row.left_center() + vec2(42.0, 8.0),
                Align2::LEFT_CENTER,
                detail,
                FontId::proportional(8.5),
                muted,
            );
        }
    }

    if options.show_connectivity {
        let inner = connectivity.shrink2(vec2(10.0, 9.0));
        let item_gap = 7.0;
        let item_height = (inner.height() - item_gap) * 0.5;
        for (index, label) in ["Wi-Fi", "Bluetooth"].into_iter().enumerate() {
            let item = Rect::from_min_size(
                pos2(
                    inner.left(),
                    inner.top() + index as f32 * (item_height + item_gap),
                ),
                vec2(inner.width(), item_height),
            );
            ui.painter().rect_filled(
                item,
                Rounding::same(11.0),
                if index == 0 {
                    accent
                } else {
                    settings_surface(card_bg, Color32::WHITE, Color32::from_gray(72))
                },
            );
            connectivity_icon(ui.painter(), item.left_center() + vec2(24.0, 0.0), index);
            ui.painter().text(
                item.left_center() + vec2(48.0, 0.0),
                Align2::LEFT_CENTER,
                label,
                FontId::proportional(11.0),
                if index == 0 { readable_on(accent) } else { fg },
            );
        }
    }

    if options.show_system_sliders {
        let inner = sliders.shrink2(vec2(14.0, 12.0));
        for (index, (glyph, value)) in [(icons::SUN, 0.68), (icons::SPEAKER_HIGH, 0.52)]
            .into_iter()
            .enumerate()
        {
            let y = inner.top() + 17.0 + index as f32 * (inner.height() * 0.5);
            phosphor_icon(ui.painter(), pos2(inner.left() + 10.0, y), glyph, 16.0, fg);
            let track = Rect::from_center_size(
                pos2(inner.center().x + 10.0, y),
                vec2((inner.width() - 44.0).max(20.0), 7.0),
            );
            ui.painter().rect_filled(
                track,
                Rounding::same(4.0),
                settings_surface(card_bg, Color32::from_gray(214), Color32::from_gray(88)),
            );
            ui.painter().rect_filled(
                Rect::from_min_max(
                    track.min,
                    pos2(
                        egui::lerp(track.left()..=track.right(), value),
                        track.bottom(),
                    ),
                ),
                Rounding::same(4.0),
                accent,
            );
        }
    }

    if options.show_quick_actions {
        let inner = quick.shrink2(vec2(12.0, 10.0));
        let tile_gap = 7.0;
        let tile_size = ((inner.width() - tile_gap * 3.0) * 0.25).min(inner.height());
        let origin = inner.center() - vec2(tile_size * 4.0 + tile_gap * 3.0, tile_size) * 0.5;
        for index in 0..4 {
            let tile = Rect::from_min_size(
                origin + vec2(index as f32 * (tile_size + tile_gap), 0.0),
                Vec2::splat(tile_size),
            );
            ui.painter().rect_filled(
                tile,
                Rounding::same(10.0),
                settings_surface(card_bg, Color32::WHITE, Color32::from_gray(72)),
            );
            quick_icon(ui.painter(), tile.center(), index);
        }
    }
}

fn paint_detailed_submenu_layout_preview(
    ui: &mut egui::Ui,
    rect: Rect,
    card_bg: Color32,
    accent: Color32,
) {
    crate::desktop::paint_detailed_submenu_design_preview(
        ui.painter(),
        rect,
        card_bg.r() < 96,
        accent,
    );
}

fn paint_taskbar_customization_detail(
    ui: &mut egui::Ui,
    inner: Rect,
    fg: Color32,
    muted: Color32,
    card_bg: Color32,
    active_panel: &mut Option<usize>,
    options: &mut TaskbarCustomizationState,
    preview: &SettingsPreview,
    maximized: bool,
    system_accent: Color32,
) {
    use egui_phosphor::regular as icons;

    let back = Rect::from_min_size(inner.left_top(), Vec2::splat(34.0));
    let back_response = ui.interact(
        back,
        ui.id().with("taskbar-customization-back"),
        Sense::click(),
    );
    if back_response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        ui.painter().rect_filled(
            back.shrink(2.0),
            Rounding::same(10.0),
            settings_surface(
                card_bg,
                Color32::from_rgb(234, 231, 224),
                Color32::from_gray(52),
            ),
        );
    }
    if back_response.clicked() {
        *active_panel = None;
    }
    phosphor_icon(ui.painter(), back.center(), icons::ARROW_LEFT, 18.0, fg);

    ui.painter().text(
        inner.left_top() + vec2(48.0, -1.0),
        Align2::LEFT_TOP,
        "Barra de tareas",
        FontId::proportional(25.0),
        fg,
    );
    ui.painter().text(
        inner.left_top() + vec2(48.0, 33.0),
        Align2::LEFT_TOP,
        "Vista previa del componente real de barra y bandeja.",
        FontId::proportional(12.0),
        muted,
    );

    let content_area = Rect::from_min_max(
        inner.left_top() + vec2(12.0, 74.0),
        inner.right_bottom() - vec2(12.0, 12.0),
    );
    let content_w = if maximized {
        content_area.width().min(1280.0)
    } else {
        content_area.width().min(820.0)
    };
    let stack_rect = Rect::from_min_size(
        pos2(
            content_area.center().x - content_w * 0.5,
            content_area.top(),
        ),
        vec2(content_w, content_area.height()),
    );

    ui.scope_builder(
        UiBuilder::new()
            .max_rect(stack_rect)
            .id_salt("taskbar-customization-scroll-ui"),
        |ui| {
            egui::ScrollArea::vertical()
                .id_salt("taskbar-customization-scroll")
                .scroll_bar_visibility(ScrollBarVisibility::VisibleWhenNeeded)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_min_width(stack_rect.width() - 8.0);
                    let available_w = stack_rect.width() - 8.0;
                    let preview_w = available_w;
                    let preview_h = (preview_w * 0.20 + 20.0).clamp(130.0, 180.0);
                    let (preview_rect, _) =
                        ui.allocate_exact_size(vec2(preview_w, preview_h), Sense::hover());
                    paint_taskbar_sandbox_preview(ui, preview_rect, options, preview, card_bg);
                    ui.add_space(12.0);
                    if options.mode_page_open {
                        paint_taskbar_mode_controls(ui, fg, muted, card_bg, system_accent, options);
                    } else {
                        paint_taskbar_controls(ui, fg, muted, card_bg, system_accent, options);
                    }
                    ui.add_space(16.0);
                });
        },
    );
}

fn paint_taskbar_controls(
    ui: &mut egui::Ui,
    fg: Color32,
    muted: Color32,
    card_bg: Color32,
    accent: Color32,
    options: &mut TaskbarCustomizationState,
) {
    let width = ui.available_width().max(0.0);
    let (header, _) = ui.allocate_exact_size(vec2(width, 42.0), Sense::hover());
    ui.painter().text(
        header.left_center() + vec2(18.0, 0.0),
        Align2::LEFT_CENTER,
        "Ajustes",
        FontId::proportional(14.0),
        fg,
    );
    ui.add_space(4.0);

    paint_taskbar_slider_row(
        ui,
        fg,
        muted,
        card_bg,
        accent,
        "Tamano de barra",
        "Escala del diseno actual",
        "%",
        75.0,
        130.0,
        &mut options.size,
        "taskbar-size",
    );
    paint_taskbar_slider_row(
        ui,
        fg,
        muted,
        card_bg,
        accent,
        "Tamano de iconos",
        "Escala de apps fijadas",
        "%",
        80.0,
        125.0,
        &mut options.icon_scale,
        "taskbar-icon-scale",
    );
    paint_taskbar_toggle_row(
        ui,
        fg,
        muted,
        card_bg,
        accent,
        "Ocultar automaticamente",
        "La barra aparece al acercar el cursor",
        &mut options.auto_hide,
        "taskbar-auto-hide",
    );
    if paint_taskbar_navigation_row(
        ui,
        fg,
        muted,
        card_bg,
        accent,
        "Modo de barra",
        "Elige como se agrupan sus componentes",
        options.mode.label(),
        "taskbar-mode",
    ) {
        options.mode_page_open = true;
    }
}

fn paint_taskbar_mode_controls(
    ui: &mut egui::Ui,
    fg: Color32,
    muted: Color32,
    card_bg: Color32,
    accent: Color32,
    options: &mut TaskbarCustomizationState,
) {
    use egui_phosphor::regular as icons;

    let width = ui.available_width().max(0.0);
    let (back_row, _) = ui.allocate_exact_size(vec2(width, 42.0), Sense::hover());
    let back = Rect::from_min_size(back_row.left_top() + vec2(4.0, 1.0), Vec2::splat(36.0));
    let back_response = ui.interact(
        back,
        ui.id().with("taskbar-mode-inline-back"),
        Sense::click(),
    );
    if back_response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        settings_rect(
            ui,
            back,
            Rounding::same(10.0),
            settings_surface(
                card_bg,
                Color32::from_rgb(234, 231, 224),
                Color32::from_gray(52),
            ),
            crate::mbs::MaterialSurface::Control,
        );
    }
    if back_response.clicked() {
        options.mode_page_open = false;
    }
    phosphor_icon(ui.painter(), back.center(), icons::ARROW_LEFT, 18.0, fg);
    ui.add_space(4.0);

    let choices = [
        (
            TaskbarMode::Pills,
            "Pildoras",
            "Asistente, apps y bandeja en piezas separadas",
        ),
        (
            TaskbarMode::Bubbles,
            "Burbujas",
            "Cada icono de la barra aparece en su propia burbuja",
        ),
        (
            TaskbarMode::FullBar,
            "Barra completa",
            "Todos los componentes forman una sola barra",
        ),
    ];

    for (index, (mode, title, subtitle)) in choices.into_iter().enumerate() {
        let (row_rect, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), 68.0), Sense::click());
        let row = row_rect.shrink2(vec2(4.0, 3.0));
        let selected = options.mode == mode;
        if response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if response.clicked() {
            options.mode = mode;
        }

        let fill = if selected {
            settings_surface(
                card_bg,
                Color32::from_rgb(241, 245, 255),
                Color32::from_rgb(47, 55, 72),
            )
        } else if response.hovered() {
            settings_surface(
                card_bg,
                Color32::from_rgb(255, 255, 253),
                Color32::from_gray(52),
            )
        } else {
            card_bg
        };
        let border = if selected {
            Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 132)
        } else {
            settings_border(card_bg)
        };
        settings_rect(
            ui,
            row,
            Rounding::same(14.0),
            fill,
            if selected || response.hovered() {
                crate::mbs::MaterialSurface::Hover
            } else {
                crate::mbs::MaterialSurface::Control
            },
        );
        ui.painter().rect_stroke(
            row,
            Rounding::same(14.0),
            Stroke::new(if selected { 1.5 } else { 1.0 }, border),
        );
        ui.painter().text(
            row.left_center() + vec2(18.0, -10.0),
            Align2::LEFT_CENTER,
            title,
            FontId::proportional(13.8),
            fg,
        );
        ui.painter().text(
            row.left_center() + vec2(18.0, 11.0),
            Align2::LEFT_CENTER,
            subtitle,
            FontId::proportional(10.0),
            muted,
        );

        let indicator = row.right_center() - vec2(24.0, 0.0);
        ui.painter().circle_stroke(
            indicator,
            10.0,
            Stroke::new(1.5, if selected { accent } else { muted }),
        );
        if selected {
            ui.painter().circle_filled(indicator, 5.5, accent);
        }
        if index + 1 < choices.len() {
            ui.add_space(3.0);
        }
    }

    ui.add_space(12.0);
    paint_taskbar_mode_options(ui, fg, muted, card_bg, accent, options);
}

fn paint_taskbar_mode_options(
    ui: &mut egui::Ui,
    fg: Color32,
    muted: Color32,
    card_bg: Color32,
    accent: Color32,
    options: &mut TaskbarCustomizationState,
) {
    let mode = options.mode;
    let width = ui.available_width().max(0.0);
    let (header, _) = ui.allocate_exact_size(vec2(width, 36.0), Sense::hover());
    ui.painter().text(
        header.left_center() + vec2(18.0, 0.0),
        Align2::LEFT_CENTER,
        format!("Opciones de {}", mode.label()),
        FontId::proportional(14.0),
        fg,
    );
    ui.add_space(2.0);

    let style = options.selected_mode_style_mut();
    if mode != TaskbarMode::Bubbles {
        paint_taskbar_edge_attachment_row(ui, fg, muted, card_bg, accent, style);
        paint_taskbar_toggle_row(
            ui,
            fg,
            muted,
            card_bg,
            accent,
            "Barra flotante",
            "Separa la barra del borde seleccionado",
            &mut style.floating,
            "taskbar-floating",
        );
        paint_taskbar_slider_row(
            ui,
            fg,
            muted,
            card_bg,
            accent,
            "Bordes redondeados",
            "Reduce el redondeo hasta obtener esquinas rectas",
            "%",
            0.0,
            100.0,
            &mut style.corner_radius,
            "taskbar-corner-radius",
        );
    }

    paint_taskbar_toggle_row(
        ui,
        fg,
        muted,
        card_bg,
        accent,
        "Mostrar bordes",
        "Muestra u oculta el contorno de la barra",
        &mut style.show_borders,
        "taskbar-show-borders",
    );
}

fn paint_taskbar_edge_attachment_row(
    ui: &mut egui::Ui,
    fg: Color32,
    muted: Color32,
    card_bg: Color32,
    accent: Color32,
    style: &mut TaskbarModeStyle,
) {
    let width = ui.available_width().max(0.0);
    let (row_rect, _) = ui.allocate_exact_size(vec2(width, 70.0), Sense::hover());
    let row = row_rect.shrink2(vec2(4.0, 3.0));
    settings_rect(
        ui,
        row,
        Rounding::same(14.0),
        card_bg,
        crate::mbs::MaterialSurface::Control,
    );
    ui.painter().rect_stroke(
        row,
        Rounding::same(14.0),
        Stroke::new(1.0, settings_border(card_bg)),
    );
    ui.painter().text(
        row.left_center() + vec2(18.0, -9.0),
        Align2::LEFT_CENTER,
        "Posicion de la barra",
        FontId::proportional(13.5),
        fg,
    );
    ui.painter().text(
        row.left_center() + vec2(18.0, 11.0),
        Align2::LEFT_CENTER,
        "Elige el borde donde aparecera",
        FontId::proportional(10.0),
        muted,
    );

    let gap = 4.0;
    let controls = [
        ("Arriba", TaskbarEdgePosition::Top),
        ("Izquierda", TaskbarEdgePosition::Left),
        ("Abajo", TaskbarEdgePosition::Bottom),
        ("Derecha", TaskbarEdgePosition::Right),
    ];
    let segment_width = 64.0;
    let controls_width = segment_width * controls.len() as f32 + gap * 3.0;
    let controls_left = row.right() - controls_width - 18.0;

    for (index, (label, attachment)) in controls.into_iter().enumerate() {
        let segment = Rect::from_min_size(
            pos2(
                controls_left + index as f32 * (segment_width + gap),
                row.center().y - 16.0,
            ),
            vec2(segment_width, 32.0),
        );
        let response = ui.interact(
            segment,
            ui.id().with(("taskbar-edge-attachment", label)),
            Sense::click(),
        );
        if response.clicked() {
            style.edge_position = attachment;
        }
        if response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let selected = style.edge_position == attachment;
        settings_rect(
            ui,
            segment,
            Rounding::same(9.0),
            if selected {
                settings_surface(
                    card_bg,
                    Color32::from_rgb(235, 241, 255),
                    Color32::from_rgb(47, 55, 72),
                )
            } else if response.hovered() {
                settings_surface(
                    card_bg,
                    Color32::from_rgb(249, 249, 247),
                    Color32::from_gray(58),
                )
            } else {
                settings_surface(
                    card_bg,
                    Color32::from_rgb(244, 243, 239),
                    Color32::from_gray(50),
                )
            },
            if response.hovered() {
                crate::mbs::MaterialSurface::Hover
            } else {
                crate::mbs::MaterialSurface::Control
            },
        );
        ui.painter().rect_stroke(
            segment,
            Rounding::same(9.0),
            Stroke::new(
                1.0,
                if selected {
                    Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 150)
                } else {
                    settings_border(card_bg)
                },
            ),
        );
        ui.painter().text(
            segment.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(10.5),
            if selected { accent } else { fg },
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_taskbar_navigation_row(
    ui: &mut egui::Ui,
    fg: Color32,
    muted: Color32,
    card_bg: Color32,
    accent: Color32,
    title: &str,
    subtitle: &str,
    value: &str,
    id_salt: &'static str,
) -> bool {
    let width = ui.available_width().max(0.0);
    let (row_rect, response) = ui.allocate_exact_size(vec2(width, 58.0), Sense::click());
    let row = row_rect.shrink2(vec2(4.0, 3.0));
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    settings_rect(
        ui,
        row,
        Rounding::same(14.0),
        if response.hovered() {
            settings_surface(
                card_bg,
                Color32::from_rgb(255, 255, 253),
                Color32::from_gray(52),
            )
        } else {
            card_bg
        },
        if response.hovered() {
            crate::mbs::MaterialSurface::Hover
        } else {
            crate::mbs::MaterialSurface::Control
        },
    );
    ui.painter().rect_stroke(
        row,
        Rounding::same(14.0),
        Stroke::new(1.0, settings_border(card_bg)),
    );
    ui.painter().text(
        row.left_center() + vec2(18.0, -9.0),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(13.5),
        fg,
    );
    ui.painter().text(
        row.left_center() + vec2(18.0, 11.0),
        Align2::LEFT_CENTER,
        subtitle,
        FontId::proportional(10.0),
        muted,
    );
    phosphor_icon(
        ui.painter(),
        row.right_center() - vec2(20.0, 0.0),
        egui_phosphor::regular::CARET_RIGHT,
        14.0,
        muted,
    );
    ui.painter().text(
        row.right_center() - vec2(42.0, 0.0),
        Align2::RIGHT_CENTER,
        value,
        FontId::proportional(11.5),
        accent,
    );
    response.clicked() || ui.memory(|memory| memory.has_focus(ui.id().with(id_salt)))
}

#[allow(clippy::too_many_arguments)]
fn paint_taskbar_slider_row(
    ui: &mut egui::Ui,
    fg: Color32,
    muted: Color32,
    card_bg: Color32,
    accent: Color32,
    title: &str,
    subtitle: &str,
    suffix: &str,
    min: f32,
    max: f32,
    value: &mut f32,
    id_salt: &'static str,
) {
    paint_settings_slider_row(
        ui,
        fg,
        muted,
        card_bg,
        accent,
        title,
        subtitle,
        suffix,
        min..=max,
        value,
        id_salt,
        false,
    );
}

#[allow(clippy::too_many_arguments)]
fn paint_settings_slider_row(
    ui: &mut egui::Ui,
    fg: Color32,
    muted: Color32,
    card_bg: Color32,
    accent: Color32,
    title: &str,
    subtitle: &str,
    suffix: &str,
    range: std::ops::RangeInclusive<f32>,
    value: &mut f32,
    id_salt: &str,
    editable: bool,
) -> egui::Response {
    let width = ui.available_width().max(0.0);
    let row_width = (width - 8.0).max(0.0);
    let stacked = row_width < 380.0;
    let slider_start = if stacked {
        18.0
    } else {
        (row_width - 260.0).max(210.0)
    };
    let text_width = if stacked {
        row_width - 36.0
    } else {
        slider_start - 34.0
    };
    let label = ui.painter().layout(
        title.into(),
        FontId::proportional(13.5),
        fg,
        text_width.max(1.0),
    );
    let help = ui.painter().layout(
        subtitle.into(),
        FontId::proportional(10.0),
        muted,
        text_width.max(1.0),
    );
    let text_height = (label.size().y + help.size().y + 5.0).max(34.0);
    let height = text_height + 24.0 + if stacked { 36.0 } else { 0.0 };
    let (outer, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let row = outer.shrink2(vec2(4.0, 3.0));
    paint_card(ui, row, card_bg);
    let text_origin = row.min + vec2(18.0, 9.0);
    let help_origin = text_origin + vec2(0.0, label.size().y + 5.0);
    ui.painter().galley(text_origin, label, fg);
    ui.painter().galley(help_origin, help, muted);

    let y = if stacked {
        row.bottom() - 22.0
    } else {
        row.center().y
    };
    let left = row.left() + slider_start;
    let right = (row.right() - 86.0).max(left + 1.0);
    let track = Rect::from_min_max(pos2(left, y - 2.0), pos2(right, y + 2.0));
    let mut response = ui.interact(
        track.expand2(vec2(8.0, 16.0)),
        ui.id().with(id_salt),
        Sense::click_and_drag(),
    );
    let previous = *value;
    let (min, max) = (*range.start(), *range.end());
    if response.clicked() || response.dragged() {
        if let Some(pos) = response.interact_pointer_pos() {
            let t = ((pos.x - left) / track.width()).clamp(0.0, 1.0);
            let next = egui::lerp(min..=max, t);
            *value = if editable { next.round() } else { next };
        }
    }
    if response.has_focus() {
        ui.memory_mut(|memory| {
            memory.set_focus_lock_filter(
                response.id,
                egui::EventFilter {
                    horizontal_arrows: true,
                    ..Default::default()
                },
            )
        });
        let step = ui.input(|i| {
            i.num_presses(egui::Key::ArrowRight) as f32 - i.num_presses(egui::Key::ArrowLeft) as f32
        });
        *value = (*value + step).clamp(min, max);
    }
    if *value != previous {
        response.mark_changed();
    }
    if response.hovered() || response.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response.widget_info(|| egui::WidgetInfo::slider(true, f64::from(*value), title));

    if editable {
        // MBS also accepts typed values. Leave the number unframed at rest.
        let field = Rect::from_center_size(pos2(row.right() - 38.0, y), vec2(52.0, 32.0));
        let mut number = ui.new_child(
            UiBuilder::new()
                .id_salt((id_salt, "value"))
                .max_rect(field)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        number.style_mut().drag_value_text_style = egui::TextStyle::Body;
        number
            .style_mut()
            .text_styles
            .insert(egui::TextStyle::Body, FontId::proportional(12.0));
        let visuals = number.visuals_mut();
        visuals.override_text_color = Some(muted);
        visuals.widgets.inactive.bg_stroke = Stroke::NONE;
        visuals.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
        let edit = number
            .add_sized(
                field.size(),
                egui::DragValue::new(&mut *value)
                    .range(range)
                    .speed(1.0)
                    .fixed_decimals(0)
                    .suffix(suffix),
            )
            .on_hover_text("Haz clic para escribir un valor");
        response = response.union(edit);
    } else {
        ui.painter().text(
            pos2(row.right() - 22.0, y),
            Align2::RIGHT_CENTER,
            format!("{:.0}{suffix}", *value),
            FontId::proportional(12.0),
            muted,
        );
    }

    // Keep the rail and thumb legible over both translucent and solid cards.
    let t = ((*value - min) / (max - min)).clamp(0.0, 1.0);
    let thumb = pos2(left + track.width() * t, y);
    ui.painter().rect_filled(
        track,
        Rounding::same(2.0),
        settings_surface(
            card_bg,
            Color32::from_rgb(208, 214, 224),
            Color32::from_rgb(98, 110, 132),
        ),
    );
    ui.painter().rect_filled(
        Rect::from_min_max(track.min, pos2(thumb.x, track.bottom())),
        Rounding::same(2.0),
        accent,
    );
    ui.painter().circle(
        thumb,
        7.0,
        Color32::WHITE,
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(42, 49, 63, 40)),
    );
    if response.has_focus() {
        ui.painter()
            .circle_stroke(thumb, 9.0, Stroke::new(1.0, accent));
    }
    response
}

fn paint_taskbar_toggle_row(
    ui: &mut egui::Ui,
    fg: Color32,
    muted: Color32,
    card_bg: Color32,
    accent: Color32,
    title: &str,
    subtitle: &str,
    enabled: &mut bool,
    id_salt: &'static str,
) {
    let width = ui.available_width().max(0.0);
    let text_width = (width - 96.0).max(1.0);
    let label = ui
        .painter()
        .layout(title.into(), FontId::proportional(13.5), fg, text_width);
    let help = ui.painter().layout(
        subtitle.into(),
        FontId::proportional(10.0),
        muted,
        text_width,
    );
    let height = (label.size().y + help.size().y + 29.0).max(58.0);
    let (row_rect, mut response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let row = row_rect.shrink2(vec2(4.0, 3.0));
    if response.clicked() {
        *enabled = !*enabled;
        response.mark_changed();
    }
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, *enabled, title)
    });
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    settings_rect(
        ui,
        row,
        Rounding::same(14.0),
        if response.hovered() {
            settings_surface(
                card_bg,
                Color32::from_rgb(255, 255, 253),
                Color32::from_gray(52),
            )
        } else {
            card_bg
        },
        if response.hovered() {
            crate::mbs::MaterialSurface::Hover
        } else {
            crate::mbs::MaterialSurface::Control
        },
    );
    ui.painter().rect_stroke(
        row,
        Rounding::same(14.0),
        Stroke::new(1.0, settings_border(card_bg)),
    );
    let text_origin = row.min + vec2(18.0, 9.0);
    let help_origin = text_origin + vec2(0.0, label.size().y + 5.0);
    ui.painter().galley(text_origin, label, fg);
    ui.painter().galley(help_origin, help, muted);

    let hover = ui
        .ctx()
        .animate_bool(ui.id().with((id_salt, "hover")), response.hovered());
    let toggle = Rect::from_center_size(row.right_center() - vec2(34.0, 0.0), vec2(48.0, 26.0));
    ui.painter().rect_filled(
        toggle,
        Rounding::same(13.0),
        if *enabled {
            accent
        } else {
            settings_surface(
                card_bg,
                Color32::from_rgb(211, 219, 230),
                Color32::from_gray(84),
            )
        },
    );
    let knob_x = if *enabled {
        toggle.right() - 13.0
    } else {
        toggle.left() + 13.0
    };
    ui.painter()
        .circle_filled(pos2(knob_x, toggle.center().y), 9.5 + hover, Color32::WHITE);
    if response.has_focus() {
        ui.painter().rect_stroke(
            toggle.expand(3.0),
            Rounding::same(16.0),
            Stroke::new(2.0, accent),
        );
    }
    ui.add_space(2.0);
}

fn paint_taskbar_sandbox_preview(
    ui: &mut egui::Ui,
    rect: Rect,
    options: &TaskbarCustomizationState,
    preview: &SettingsPreview,
    card_bg: Color32,
) {
    paint_card(ui, rect, card_bg);

    let stage = rect.shrink(10.0);
    ui.painter()
        .rect_filled(stage, Rounding::same(6.0), Color32::from_rgb(18, 20, 27));
    if let Some(texture) = &preview.wallpaper {
        let uv = wallpaper_cover_uv(texture, stage);
        ui.painter().image(texture.id(), stage, uv, Color32::WHITE);
    } else {
        paint_preview_wallpaper(ui, stage);
    }

    ui.painter().rect_stroke(
        stage,
        Rounding::same(6.0),
        Stroke::new(
            1.0,
            settings_surface(
                card_bg,
                Color32::from_rgba_unmultiplied(255, 255, 255, 36),
                Color32::from_rgba_unmultiplied(92, 101, 118, 90),
            ),
        ),
    );
    let taskbar_painter = ui.painter().with_clip_rect(stage);
    let mode_style = options.selected_mode_style();
    let position_top = mode_style.edge_position == TaskbarEdgePosition::Top;
    let position_left = mode_style.edge_position == TaskbarEdgePosition::Left;
    let position_bottom = mode_style.edge_position == TaskbarEdgePosition::Bottom;
    let position_right = mode_style.edge_position == TaskbarEdgePosition::Right;
    crate::desktop::paint_taskbar_design_preview(
        &taskbar_painter,
        stage,
        &preview.taskbar_icons,
        preview.wifi_connected,
        options.size,
        options.icon_scale,
        options.mode,
        position_top,
        position_left,
        position_bottom,
        position_right,
        mode_style.floating,
        mode_style.show_borders,
        mode_style.corner_radius,
        1.0,
        1.0,
        1.0,
    );
}
