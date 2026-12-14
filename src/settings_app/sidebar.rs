fn paint_profile(
    ui: &mut egui::Ui,
    sidebar: Rect,
    state: &mut SettingsWindowState,
    fg: Color32,
    muted: Color32,
    card_bg: Color32,
    accent: Color32,
) {
    use egui_phosphor::regular as icons;

    if sidebar.width() < 100.0 {
        let center = sidebar.left_top() + vec2(32.0, 30.0);
        ui.painter()
            .circle_filled(center, 18.0, Color32::from_rgb(101, 105, 111));
        phosphor_icon(ui.painter(), center, icons::USER, 22.0, Color32::WHITE);
        return;
    }

    let search = Rect::from_min_size(
        sidebar.left_top() + vec2(14.0, 10.0),
        vec2(sidebar.width() - 28.0, 34.0),
    );
    let search_id = ui.id().with("settings-search-input");
    let material = crate::mbs::appearance(ui.ctx());
    settings_rect(
        ui,
        search,
        Rounding::same(17.0),
        crate::mbs::surface_color(
            material,
            settings_surface(
                card_bg,
                Color32::from_rgb(226, 224, 218),
                Color32::from_gray(49),
            ),
            crate::mbs::MaterialSurface::Control,
        ),
        crate::mbs::MaterialSurface::Control,
    );
    if material.style == crate::mbs::MbsStyle::Glass {
        ui.painter().rect_stroke(
            search,
            Rounding::same(17.0),
            Stroke::new(
                1.0,
                crate::mbs::material_border(
                    material,
                    settings_border(card_bg),
                    settings_is_dark(card_bg),
                ),
            ),
        );
    }
    phosphor_icon(
        ui.painter(),
        search.left_center() + vec2(18.0, 0.0),
        icons::MAGNIFYING_GLASS,
        15.0,
        muted,
    );
    let mut clear = false;
    let input = Rect::from_min_max(
        search.left_top() + vec2(38.0, 0.0),
        search.right_bottom() - vec2(12.0, 0.0),
    );
    ui.scope_builder(UiBuilder::new().max_rect(input), |ui| {
        ui.visuals_mut().override_text_color = Some(fg);
        ui.visuals_mut().selection.bg_fill = accent;
        let response = ui.add(
            egui::TextEdit::singleline(&mut state.search_query)
                .id(search_id)
                .frame(false)
                .hint_text(egui::RichText::new("Buscar en Ajustes").color(muted))
                .font(FontId::proportional(11.0))
                .margin(egui::Margin::same(0.0))
                .min_size(input.size())
                .vertical_align(egui::Align::Center)
                .desired_width(f32::INFINITY),
        );
        if response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Escape)) {
            clear = true;
        }
    });
    if clear {
        state.search_query.clear();
    }

    let card = Rect::from_min_size(
        sidebar.left_top() + vec2(14.0, 52.0),
        vec2(sidebar.width() - 28.0, 58.0),
    );
    settings_rect(
        ui,
        card,
        Rounding::same(14.0),
        crate::mbs::surface_color(
            material,
            settings_surface(
                card_bg,
                Color32::from_rgb(250, 249, 245),
                Color32::from_gray(44),
            ),
            crate::mbs::MaterialSurface::Control,
        ),
        crate::mbs::MaterialSurface::Control,
    );
    let avatar = card.left_center() + vec2(27.0, 0.0);
    ui.painter()
        .circle_filled(avatar, 19.0, Color32::from_rgb(101, 105, 111));
    phosphor_icon(ui.painter(), avatar, icons::USER, 22.0, Color32::WHITE);
    ui.painter().text(
        card.left_center() + vec2(56.0, -8.0),
        Align2::LEFT_CENTER,
        "Kenneth",
        FontId::proportional(13.0),
        fg,
    );
    ui.painter().text(
        card.left_center() + vec2(56.0, 10.0),
        Align2::LEFT_CENTER,
        "Cuenta local",
        FontId::proportional(10.0),
        muted,
    );
}

fn paint_sidebar(
    ctx: &Context,
    ui: &mut egui::Ui,
    sidebar: Rect,
    state: &mut SettingsWindowState,
    fg: Color32,
    muted: Color32,
    card_bg: Color32,
    system_accent: Color32,
) {
    let accent_colors = [
        system_accent,
        Color32::from_rgb(36, 151, 101),
        Color32::from_rgb(232, 105, 63),
        Color32::from_rgb(108, 76, 202),
        Color32::from_rgb(53, 151, 179),
        Color32::from_rgb(203, 77, 80),
        Color32::from_rgb(76, 124, 196),
        Color32::from_rgb(103, 105, 110),
    ];

    let compact = sidebar.width() < 100.0;
    let start_y = sidebar.top() + if compact { 64.0 } else { 120.0 };
    let row_h = ((sidebar.bottom() - start_y - 8.0) / SECTIONS.len() as f32).clamp(22.0, 43.0);
    for (index, section) in SECTIONS.iter().enumerate() {
        let row = Rect::from_min_size(
            pos2(sidebar.left() + 12.0, start_y + index as f32 * row_h),
            vec2(sidebar.width() - 24.0, row_h - 5.0),
        );
        let response = ui.interact(
            row,
            ui.id().with(("rimios-settings-nav", index)),
            Sense::click(),
        );
        if response.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if response.clicked() {
            state.selected = index;
            state.personalization_panel = None;
            state.search_query.clear();
        }

        let active = index == state.selected && state.search_query.trim().is_empty();
        if active || response.hovered() {
            settings_rect(
                ui,
                row,
                Rounding::same(11.0),
                if active {
                    card_bg
                } else if response.hovered() {
                    settings_surface(
                        card_bg,
                        Color32::from_rgb(232, 230, 224),
                        Color32::from_gray(47),
                    )
                } else {
                    Color32::TRANSPARENT
                },
                crate::mbs::MaterialSurface::Hover,
            );
        }

        let icon_center = row.left_center() + vec2(20.0, 0.0);
        ui.painter()
            .circle_filled(icon_center, 12.5, accent_colors[index]);
        phosphor_icon(
            ui.painter(),
            icon_center,
            section.icon,
            14.5,
            if index == 0 {
                readable_on(accent_colors[index])
            } else {
                Color32::WHITE
            },
        );
        if compact {
            response.on_hover_text(section.name);
            continue;
        }
        ui.painter().text(
            row.left_center() + vec2(42.0, 0.0),
            Align2::LEFT_CENTER,
            section.name,
            FontId::proportional(12.0),
            if active { fg } else { muted },
        );
    }
}
