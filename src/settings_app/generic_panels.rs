fn paint_content(
    ui: &mut egui::Ui,
    content: Rect,
    state: &mut SettingsWindowState,
    fg: Color32,
    muted: Color32,
    card_bg: Color32,
    preview: &SettingsPreview,
    system_accent: Color32,
) {
    if !state.search_query.trim().is_empty() {
        paint_settings_search_results(
            ui,
            content.shrink2(vec2(26.0, 24.0)),
            state,
            fg,
            muted,
            card_bg,
            system_accent,
        );
        return;
    }
    let desktop_detail = state.selected == 0
        && state
            .personalization_panel
            .and_then(|index| PERSONALIZATION_OPTIONS.get(index))
            .is_some_and(|(title, _, _)| *title == "Escritorio");
    if state.selected == 1 || desktop_detail {
        let margin = if content.width() < 440.0 { 12.0 } else { 26.0 };
        let mut inner = content.shrink2(vec2(margin, 24.0));
        if desktop_detail {
            let back = Rect::from_min_size(inner.min, vec2(32.0, 36.0));
            let response = ui.interact(back, ui.id().with("desktop-back"), Sense::click());
            response.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::WidgetType::Button,
                    true,
                    "Volver a Personalización",
                )
            });
            mbs_button_surface(ui, back, &response, card_bg, system_accent);
            phosphor_icon(
                ui.painter(),
                back.center(),
                egui_phosphor::regular::ARROW_LEFT,
                18.0,
                fg,
            );
            if response.clicked() {
                state.personalization_panel = None;
                return;
            }
            inner.min.x += 44.0;
        }
        paint_settings_page_header(
            ui,
            inner,
            "Escritorio",
            "Elige qué mostrar sobre el fondo.",
            fg,
            muted,
        );
        let body = Rect::from_min_max(pos2(content.left() + margin, inner.top() + 70.0), inner.max);
        paint_desktop_controls(
            ui,
            body,
            preview.overlays,
            fg,
            muted,
            card_bg,
            system_accent,
        );
        return;
    }
    if state.selected == 6 {
        let margin = if content.width() < 440.0 { 12.0 } else { 36.0 };
        paint_execution(
            ui,
            content.shrink2(vec2(margin, 24.0)),
            fg,
            muted,
            card_bg,
            system_accent,
        );
        return;
    }
    if (content.width() < 540.0 || content.height() < 390.0) && state.selected != 0 {
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(content)
                .id_salt("settings-narrow-scroll"),
            |ui| {
                ui.set_clip_rect(content.intersect(ui.clip_rect()));
                ui.set_width(content.width());
                egui::ScrollArea::vertical()
                    .max_width(content.width())
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let virtual_size = vec2(
                            ui.available_width().min(content.width()),
                            content.height().max(if content.width() < 540.0 {
                                640.0
                            } else {
                                390.0
                            }),
                        );
                        let (virtual_rect, _) =
                            ui.allocate_exact_size(virtual_size, Sense::hover());
                        paint_content_body(
                            ui,
                            virtual_rect,
                            state,
                            fg,
                            muted,
                            card_bg,
                            preview,
                            system_accent,
                        );
                    });
            },
        );
    } else {
        paint_content_body(
            ui,
            content,
            state,
            fg,
            muted,
            card_bg,
            preview,
            system_accent,
        );
    }
}

fn paint_content_body(
    ui: &mut egui::Ui,
    content: Rect,
    state: &mut SettingsWindowState,
    fg: Color32,
    muted: Color32,
    card_bg: Color32,
    preview: &SettingsPreview,
    system_accent: Color32,
) {
    let section = SECTIONS[state.selected];
    let inner = content.shrink2(vec2(
        if content.width() < 440.0 { 12.0 } else { 26.0 },
        24.0,
    ));

    if section.name == "Ejecucion" {
        paint_execution(ui, inner, fg, muted, card_bg, system_accent);
        return;
    }

    if section.name == "Personalizacion" {
        let maximized = state.maximized;
        paint_personalization(
            ui,
            inner,
            fg,
            muted,
            card_bg,
            preview,
            &mut state.personalization_panel,
            &mut state.wallpaper_customization,
            &mut state.color_customization,
            &mut state.taskbar_customization,
            &mut state.start_menu_customization,
            &mut state.submenu_customization,
            maximized,
            system_accent,
        );
        return;
    }

    let accent = match section.name {
        "Panel" => Color32::from_rgb(225, 105, 62),
        "Notificaciones" => Color32::from_rgb(116, 82, 198),
        "Explorador" => Color32::from_rgb(54, 126, 196),
        "Seguridad" => Color32::from_rgb(41, 151, 122),
        "Ejecucion" => Color32::from_rgb(207, 85, 86),
        "Registros" => Color32::from_rgb(91, 103, 128),
        _ => Color32::from_rgb(66, 105, 210),
    };

    ui.painter().text(
        inner.left_top(),
        Align2::LEFT_TOP,
        section.name,
        FontId::proportional(25.0),
        fg,
    );
    ui.painter().text(
        inner.left_top() + vec2(0.0, 34.0),
        Align2::LEFT_TOP,
        section_summary(section.name),
        FontId::proportional(12.0),
        muted,
    );

    let hero = Rect::from_min_size(
        inner.left_top() + vec2(0.0, 72.0),
        vec2(inner.width(), (inner.height() * 0.28).clamp(96.0, 132.0)),
    );
    paint_card(ui, hero, card_bg);
    ui.painter().rect_stroke(
        hero,
        Rounding::same(17.0),
        Stroke::new(
            1.0,
            settings_surface(
                card_bg,
                Color32::from_rgb(208, 212, 220),
                Color32::from_rgba_unmultiplied(181, 176, 165, 34),
            ),
        ),
    );

    let hero_icon_center = hero.left_center() + vec2(56.0, 0.0);
    ui.painter().circle_filled(
        hero_icon_center,
        33.0,
        Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 31),
    );
    phosphor_icon(ui.painter(), hero_icon_center, section.icon, 29.0, accent);
    ui.painter().text(
        hero.left_center() + vec2(108.0, -14.0),
        Align2::LEFT_CENTER,
        format!("Centro de {}", section.name),
        FontId::proportional(19.0),
        fg,
    );
    ui.painter().text(
        hero.left_center() + vec2(108.0, 15.0),
        Align2::LEFT_CENTER,
        "Opciones principales de esta seccion.",
        FontId::proportional(11.0),
        muted,
    );

    let cards = cards_for(section.name);
    let gap = 14.0;
    let columns = if inner.width() < 440.0 { 1 } else { 2 };
    let card_w = (inner.width() - gap * (columns - 1) as f32) / columns as f32;
    let card_h = ((inner.bottom() - hero.bottom() - 34.0 - gap) * 0.5).clamp(64.0, 82.0);
    for (index, (title, subtitle, glyph)) in cards.iter().enumerate() {
        let col = index % columns;
        let row = index / columns;
        let base = Rect::from_min_size(
            pos2(
                inner.left() + col as f32 * (card_w + gap),
                hero.bottom() + 22.0 + row as f32 * (card_h + gap),
            ),
            vec2(card_w, card_h),
        );
        let response = ui.interact(
            base,
            ui.id()
                .with(("settings-content-card", state.selected, index)),
            Sense::click(),
        );
        let hover = ui.ctx().animate_bool(
            ui.id()
                .with(("settings-content-card-hover", state.selected, index)),
            response.hovered(),
        );
        if response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }

        let card = base
            .shrink2(vec2(2.0, 2.0))
            .expand2(vec2(3.0 * hover, 2.0 * hover));
        settings_rect(
            ui,
            card,
            Rounding::same(15.0),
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
            card,
            Rounding::same(15.0),
            Stroke::new(
                1.0,
                settings_surface(
                    card_bg,
                    Color32::from_rgb(208, 212, 220),
                    Color32::from_rgba_unmultiplied(181, 176, 165, 34),
                ),
            ),
        );

        let chip_center = card.left_center() + vec2(32.0, 0.0);
        ui.painter().circle_filled(
            chip_center,
            20.0,
            Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 27),
        );
        phosphor_icon(ui.painter(), chip_center, glyph, 18.0 + hover, accent);
        ui.painter().text(
            card.left_center() + vec2(64.0, -10.0),
            Align2::LEFT_CENTER,
            *title,
            FontId::proportional(13.5),
            fg,
        );
        ui.painter().text(
            card.left_center() + vec2(64.0, 11.0),
            Align2::LEFT_CENTER,
            *subtitle,
            FontId::proportional(9.8),
            muted,
        );
        phosphor_icon(
            ui.painter(),
            card.right_center() - vec2(22.0, 0.0),
            egui_phosphor::regular::CARET_RIGHT,
            14.0,
            muted,
        );
    }
}

// The desktop owns these flags. Only send edits so reopening Settings cannot
// overwrite a newer choice made in the desktop context menu.
pub(crate) fn take_desktop_overlay_change(ctx: &Context) -> Option<DesktopOverlays> {
    ctx.data_mut(|data| data.remove_temp(Id::new("desktop-overlay-change")))
}

fn paint_desktop_controls(
    ui: &mut egui::Ui,
    body: Rect,
    current: DesktopOverlays,
    fg: Color32,
    muted: Color32,
    card_bg: Color32,
    accent: Color32,
) {
    let mut next = current;
    ui.scope_builder(
        UiBuilder::new().max_rect(body).id_salt("desktop-controls"),
        |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    paint_taskbar_toggle_row(
                        ui,
                        fg,
                        muted,
                        card_bg,
                        accent,
                        "Filtro de desarrollo",
                        "Aplica un tono verde al fondo de pantalla.",
                        &mut next.development_filter,
                        "desktop-development-filter",
                    );
                    paint_taskbar_toggle_row(
                        ui,
                        fg,
                        muted,
                        card_bg,
                        accent,
                        "Cuadrícula",
                        "Al ocultar las líneas, los iconos siguen alineados.",
                        &mut next.grid,
                        "desktop-grid",
                    );
                });
        },
    );
    if next != current {
        ui.ctx()
            .data_mut(|data| data.insert_temp(Id::new("desktop-overlay-change"), next));
    }
}

const SETTINGS_SECTION_RESULT_BASE: usize = 1_000;

fn paint_settings_search_results(
    ui: &mut egui::Ui,
    inner: Rect,
    state: &mut SettingsWindowState,
    fg: Color32,
    muted: Color32,
    card_bg: Color32,
    _system_accent: Color32,
) {
    let terms = fold_settings_text(state.search_query.trim())
        .split_whitespace()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let matches = |text: String| terms.iter().all(|term| text.contains(term.as_str()));

    let personalization = PERSONALIZATION_OPTIONS
        .iter()
        .enumerate()
        .filter(|(_, (title, subtitle, _))| {
            matches(fold_settings_text(&format!(
                "{title} {subtitle} personalizacion"
            )))
        })
        .map(|(index, (title, subtitle, _))| (index, *title, *subtitle))
        .collect::<Vec<_>>();
    let sections = SECTIONS
        .iter()
        .enumerate()
        .filter(|(_, section)| {
            if section.name == "Escritorio"
                && personalization
                    .iter()
                    .any(|(_, title, _)| *title == section.name)
            {
                return false;
            }
            matches(fold_settings_text(&format!(
                "{} {}",
                section.name,
                section_summary(section.name)
            )))
        })
        .map(|(index, section)| {
            (
                SETTINGS_SECTION_RESULT_BASE + index,
                section.name,
                section_summary(section.name),
            )
        })
        .collect::<Vec<_>>();
    let count = personalization.len() + sections.len();

    paint_settings_page_header(
        ui,
        inner,
        "Resultados de busqueda",
        &match count {
            0 => "No hay ajustes con ese nombre.".to_owned(),
            1 => "1 resultado".to_owned(),
            count => format!("{count} resultados"),
        },
        fg,
        muted,
    );
    if count == 0 {
        return;
    }
    let groups = [personalization, sections]
        .into_iter()
        .filter(|group| !group.is_empty())
        .collect::<Vec<_>>();
    let body = Rect::from_min_max(inner.left_top() + vec2(0.0, 68.0), inner.right_bottom());
    let clicked = paint_settings_list_card(
        ui,
        body,
        "Resultados",
        "settings-search-results",
        &groups,
        fg,
        muted,
        card_bg,
    );
    if let Some(id) = clicked {
        if id >= SETTINGS_SECTION_RESULT_BASE {
            state.selected = id - SETTINGS_SECTION_RESULT_BASE;
            state.personalization_panel = None;
        } else {
            state.selected = 0;
            state.personalization_panel = Some(id);
        }
        state.search_query.clear();
    }
}

/// Minusculas sin tildes, para buscar "personalización" o "menú" igual que sin tilde.
fn fold_settings_text(value: &str) -> String {
    value
        .to_lowercase()
        .chars()
        .map(|ch| match ch {
            'á' | 'à' | 'ä' => 'a',
            'é' | 'è' | 'ë' => 'e',
            'í' | 'ì' | 'ï' => 'i',
            'ó' | 'ò' | 'ö' => 'o',
            'ú' | 'ù' | 'ü' => 'u',
            'ñ' => 'n',
            other => other,
        })
        .collect()
}
