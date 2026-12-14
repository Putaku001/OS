#[derive(Clone, Copy)]
struct DetailedSubmenuLayout {
    battery: Rect,
    content: Rect,
    apps: Rect,
    connectivity: Rect,
    actions: Rect,
    sliders: Rect,
    stacked: bool,
}

fn detailed_submenu_layout(inner: Rect) -> DetailedSubmenuLayout {
    let battery_height = (inner.height() * 0.055).min(18.0);
    let battery = Rect::from_min_size(inner.min, vec2(inner.width(), battery_height));
    let content = Rect::from_min_max(
        pos2(inner.left(), battery.bottom() + 4.0),
        inner.right_bottom(),
    );
    // A narrow live panel becomes a vertical list. Miniature design previews
    // retain the compact composition instead of turning into a clipped list.
    let stacked = inner.width() < 280.0 && inner.height() > 400.0;
    let gap = (content.height() * 0.025).min(8.0);
    let top_height = content.height() * if stacked { 0.49 } else { 0.38 };
    let actions_height = content.height() * if stacked { 0.23 } else { 0.22 };
    let top = Rect::from_min_size(content.min, vec2(content.width(), top_height));
    let actions = Rect::from_min_size(
        pos2(content.left(), top.bottom() + gap),
        vec2(content.width(), actions_height),
    );
    let sliders = Rect::from_min_max(
        pos2(content.left(), actions.bottom() + gap),
        content.right_bottom(),
    );
    let (apps, connectivity) = if stacked {
        let apps = Rect::from_min_size(top.min, vec2(top.width(), (top.height() - gap) * 0.5));
        let connectivity =
            Rect::from_min_max(pos2(top.left(), apps.bottom() + gap), top.right_bottom());
        (apps, connectivity)
    } else {
        let apps = Rect::from_min_size(top.min, vec2((top.width() - gap) * 0.44, top.height()));
        let connectivity =
            Rect::from_min_max(pos2(apps.right() + gap, top.top()), top.right_bottom());
        (apps, connectivity)
    };
    DetailedSubmenuLayout {
        battery,
        content,
        apps,
        connectivity,
        actions,
        sliders,
        stacked,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DetailedSubmenuPage {
    Overview,
    BackgroundApps,
    Connectivity,
}

fn detailed_submenu_page(
    apps_open: bool,
    apps_reveal: f32,
    connectivity_open: bool,
    connectivity_reveal: f32,
) -> DetailedSubmenuPage {
    if apps_open || apps_reveal > 0.001 {
        DetailedSubmenuPage::BackgroundApps
    } else if connectivity_open || connectivity_reveal > 0.001 {
        DetailedSubmenuPage::Connectivity
    } else {
        DetailedSubmenuPage::Overview
    }
}

fn detailed_submenu_content_height(width: f32, available_height: f32) -> f32 {
    available_height.max(if width < 280.0 { 480.0 } else { 330.0 })
}

fn detailed_quick_action_rect(layout: DetailedSubmenuLayout, index: usize) -> Rect {
    let inner = layout.actions.shrink2(vec2(10.0, 8.0));
    let columns = if layout.stacked { 3 } else { 6 };
    let rows = if layout.stacked { 2 } else { 1 };
    let slot = vec2(inner.width() / columns as f32, inner.height() / rows as f32);
    let size = (slot.x - 6.0).min(slot.y - 4.0).min(44.0).max(1.0);
    Rect::from_center_size(
        inner.min
            + vec2(
                slot.x * ((index % columns) as f32 + 0.5),
                slot.y * ((index / columns) as f32 + 0.5),
            ),
        Vec2::splat(size),
    )
}

fn expanded_quick_action_rect(content: Rect, index: usize) -> Rect {
    // Reserve the back-button row and a real bottom inset. Width alone used to
    // put the second row beneath the expanding card's rounded lower edge.
    let grid = Rect::from_min_max(
        content.min + vec2(14.0, 40.0),
        content.max - vec2(14.0, 12.0),
    );
    let gap = 8.0_f32
        .min(grid.width().max(0.0) / 5.0)
        .min(grid.height().max(0.0) / 3.0);
    let size = ((grid.width() - gap * 2.0) / 3.0)
        .min((grid.height() - gap) * 0.5)
        .min(82.0)
        .max(0.0);
    let origin = pos2(grid.center().x - (size * 3.0 + gap * 2.0) * 0.5, grid.top());
    Rect::from_min_size(
        origin
            + vec2(
                (index % 3) as f32 * (size + gap),
                (index / 3) as f32 * (size + gap),
            ),
        Vec2::splat(size),
    )
}

fn connected_network_card_fill(palette: SystemSurfacePalette) -> Color32 {
    let strength = if color_is_dark(palette.card.to_opaque()) {
        0.12
    } else {
        0.20
    };
    let tint = mix_system_color(
        palette.card.to_opaque(),
        palette.accent.to_opaque(),
        strength,
    );
    Color32::from_rgba_unmultiplied(tint.r(), tint.g(), tint.b(), palette.card.a())
}

fn whole_row_list_viewport(available: Rect, row_height: f32, row_gap: f32) -> Rect {
    let rows = ((available.height() + row_gap) / (row_height + row_gap)).floor();
    if rows < 1.0 {
        // Very short viewports still scroll; never invent height outside the panel.
        return available;
    }
    Rect::from_min_size(
        available.min,
        vec2(available.width(), rows * (row_height + row_gap) - row_gap),
    )
}

fn system_list_content_height(rows: usize, row_height: f32, row_gap: f32) -> f32 {
    rows as f32 * row_height + rows.saturating_sub(1) as f32 * row_gap
}

fn bounded_system_panel_rect(
    desktop: Rect,
    tray: Rect,
    edge: crate::settings_app::TaskbarEdgePosition,
    requested: Vec2,
    slide: f32,
) -> Rect {
    use crate::settings_app::TaskbarEdgePosition::*;
    let margin = (desktop.width().min(desktop.height()) * 0.025).clamp(2.0, 12.0);
    let mut available = desktop.shrink(margin);
    match edge {
        Top => {
            available.min.y =
                (tray.bottom() + margin).clamp(available.top(), available.bottom() - 1.0)
        }
        Bottom => {
            available.max.y = (tray.top() - margin).clamp(available.top() + 1.0, available.bottom())
        }
        Left => {
            available.min.x =
                (tray.right() + margin).clamp(available.left(), available.right() - 1.0)
        }
        Right => {
            available.max.x =
                (tray.left() - margin).clamp(available.left() + 1.0, available.right())
        }
    }
    let size = requested.max(Vec2::splat(1.0)).min(available.size());
    let desired = match edge {
        Top => pos2(tray.right() - size.x, available.top() + slide),
        Bottom => pos2(tray.right() - size.x, available.bottom() - size.y + slide),
        Left => pos2(available.left() + slide, tray.center().y - size.y * 0.5),
        Right => pos2(
            available.right() - size.x - slide,
            tray.center().y - size.y * 0.5,
        ),
    };
    let min = pos2(
        desired
            .x
            .clamp(available.left(), available.right() - size.x),
        desired
            .y
            .clamp(available.top(), available.bottom() - size.y),
    );
    Rect::from_min_size(min, size)
}

#[cfg(test)]
mod responsive_submenu_tests {
    use super::*;

    #[test]
    fn expanded_submenu_pages_exclude_overview_through_opening_and_closing() {
        for reveal in [0.0, 0.01, 0.1, 0.5, 1.0] {
            assert_eq!(
                detailed_submenu_page(true, reveal, false, 0.0),
                DetailedSubmenuPage::BackgroundApps
            );
            assert_eq!(
                detailed_submenu_page(false, 0.0, true, reveal),
                DetailedSubmenuPage::Connectivity
            );
            if reveal > 0.0 {
                // The close button clears the open flag before the expansion
                // animation ends. Overview must remain absent during that tail.
                assert_eq!(
                    detailed_submenu_page(false, reveal, false, 0.0),
                    DetailedSubmenuPage::BackgroundApps
                );
                assert_eq!(
                    detailed_submenu_page(false, 0.0, false, reveal),
                    DetailedSubmenuPage::Connectivity
                );
            }
        }
        assert_eq!(
            detailed_submenu_page(false, 0.0, false, 0.0),
            DetailedSubmenuPage::Overview
        );
    }

    #[test]
    fn expanded_quick_grid_fits_both_axes_with_header_and_bottom_padding() {
        for width in [220.0, 270.0, 308.0] {
            for height in [130.0, 185.0, 224.0, 270.0] {
                let content = Rect::from_min_size(pos2(35.0, 18.0), vec2(width, height));
                for index in 0..6 {
                    let card = expanded_quick_action_rect(content, index);
                    assert!(content.contains_rect(card));
                    assert!(card.top() >= content.top() + 40.0);
                    assert!(card.bottom() <= content.bottom() - 12.0);
                    assert!(card.width() <= 82.0);
                    assert!(card.width() >= 30.0);
                    for previous in 0..index {
                        assert!(!card.intersects(expanded_quick_action_rect(content, previous)));
                    }
                }
            }
        }
    }

    #[test]
    fn expanded_lists_show_whole_rows_at_both_scroll_limits() {
        for (row_height, row_gap) in [(44.0, 8.0), (43.0, 7.0), (49.0, 7.0)] {
            let step = row_height + row_gap;
            for height in [49.0, 140.0, 163.0, 286.0, 324.0] {
                let available = Rect::from_min_size(pos2(20.0, 30.0), vec2(260.0, height));
                let list = whole_row_list_viewport(available, row_height, row_gap);
                assert!(available.contains_rect(list));
                let capacity = ((list.height() + row_gap) / step).round() as usize;
                assert!(
                    (system_list_content_height(capacity, row_height, row_gap) - list.height())
                        .abs()
                        < 0.01
                );
                for count in [0, 1, 3, 9] {
                    let content_height = system_list_content_height(count, row_height, row_gap);
                    assert!(content_height >= 0.0);
                    let max_scroll = (content_height - list.height()).max(0.0);
                    assert!((max_scroll / step - (max_scroll / step).round()).abs() < 0.01);
                    for offset in [0.0, max_scroll] {
                        for index in 0..count {
                            let row = Rect::from_min_size(
                                list.min + vec2(0.0, index as f32 * step - offset),
                                vec2(list.width(), row_height),
                            );
                            if row.intersects(list) {
                                assert!(
                                    list.contains_rect(row),
                                    "no idle row slivers: {row:?} in {list:?}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn expanded_panel_colors_follow_theme_and_custom_accent_contrast() {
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
        let contrast = |first: Color32, second: Color32| {
            let first = luminance(first);
            let second = luminance(second);
            (first.max(second) + 0.05) / (first.min(second) + 0.05)
        };
        for dark in [false, true] {
            for accent in [
                Color32::from_rgb(69, 104, 210),
                Color32::from_rgb(255, 242, 153),
                Color32::from_rgb(190, 237, 87),
            ] {
                let appearance = crate::settings_app::SystemAppearance {
                    dark,
                    accent,
                    ..Default::default()
                };
                let palette = system_surface_palette(&appearance);
                let selected = connected_network_card_fill(palette);
                assert_eq!(selected.a(), palette.card.a(), "keep the chosen material");
                assert_eq!(color_is_dark(selected.to_opaque()), dark);
                for ink in [palette.foreground, palette.muted] {
                    assert!(
                        contrast(ink, selected.to_opaque()) >= 4.5,
                        "selected Wi-Fi must retain readable text"
                    );
                    assert!(
                        contrast(ink, palette.card.to_opaque()) >= 4.5,
                        "expanded app rows follow the same theme"
                    );
                }
                assert!(
                    contrast(system_accent_foreground(accent), accent) >= 4.5,
                    "active tiles choose their own ink"
                );
            }
        }
    }

    #[test]
    fn panels_fit_the_free_area_at_every_resolution_dpi_and_shelf_edge() {
        use crate::settings_app::TaskbarEdgePosition::*;
        // Physical pixels divided by the OS scale become the logical viewport.
        for (pixels, dpi) in [
            (vec2(800.0, 600.0), 1.0),
            (vec2(1366.0, 768.0), 1.0),
            (vec2(1920.0, 1080.0), 1.5),
            (vec2(3072.0, 1920.0), 2.0),
            (vec2(3840.0, 2160.0), 2.5),
            (vec2(640.0, 480.0), 2.0),
        ] {
            let viewport = Rect::from_min_size(pos2(40.0, 20.0), pixels / dpi);
            for edge in [Top, Bottom, Left, Right] {
                let tray = match edge {
                    Top => Rect::from_min_size(
                        viewport.right_top() + vec2(-262.0, 10.0),
                        vec2(252.0, 56.0),
                    ),
                    Bottom => Rect::from_min_size(
                        viewport.right_bottom() - vec2(262.0, 66.0),
                        vec2(252.0, 56.0),
                    ),
                    Left => Rect::from_min_size(
                        viewport.left_bottom() + vec2(10.0, -188.0),
                        vec2(56.0, 178.0),
                    ),
                    Right => Rect::from_min_size(
                        viewport.right_bottom() - vec2(66.0, 188.0),
                        vec2(56.0, 178.0),
                    ),
                };
                for slide in [0.0, 9.0, 18.0] {
                    let panel =
                        bounded_system_panel_rect(viewport, tray, edge, vec2(368.0, 380.0), slide);
                    assert!(viewport.contains_rect(panel), "{pixels:?}/{dpi}: {panel:?}");
                    assert!(!panel.intersects(tray));
                    assert!(panel.width() > 0.0 && panel.height() > 0.0);
                    assert!(panel.width() <= 368.0 && panel.height() <= 380.0);
                }
            }
        }
    }

    #[test]
    fn narrow_panels_reflow_and_short_panels_keep_controls_reachable_by_scrolling() {
        for width in [180.0, 240.0, 279.0, 280.0, 320.0, 344.0] {
            for viewport_height in [130.0, 250.0, 358.0] {
                let height = detailed_submenu_content_height(width, viewport_height);
                let inner = Rect::from_min_size(pos2(14.0, 12.0), vec2(width, height));
                let layout = detailed_submenu_layout(inner);
                assert_eq!(layout.stacked, width < 280.0);
                let sections = [
                    layout.battery,
                    layout.apps,
                    layout.connectivity,
                    layout.actions,
                    layout.sliders,
                ];
                for (index, section) in sections.iter().enumerate() {
                    assert!(inner.contains_rect(*section));
                    assert!(section.width() > 0.0 && section.height() > 0.0);
                    for other in &sections[..index] {
                        assert!(!section.intersects(*other));
                    }
                }
                let max_scroll = height - viewport_height;
                let last = detailed_quick_action_rect(layout, 5);
                assert!(
                    last.translate(vec2(0.0, -max_scroll)).bottom()
                        <= inner.top() + viewport_height
                );
                for index in 0..6 {
                    let action = detailed_quick_action_rect(layout, index);
                    assert!(layout.actions.contains_rect(action));
                    assert!(
                        action.width() >= 32.0,
                        "readable hit area: {width}, {action:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn responsive_quick_actions_receive_the_correct_real_pointer_click() {
        for width in [220.0, 344.0] {
            let height = detailed_submenu_content_height(width, 358.0);
            let layout =
                detailed_submenu_layout(Rect::from_min_size(pos2(12.0, 12.0), vec2(width, height)));
            for target in 0..6 {
                let ctx = egui::Context::default();
                let point = detailed_quick_action_rect(layout, target).center();
                let mut toggles = [false; 6];
                for (frame, events) in [
                    vec![egui::Event::PointerMoved(point)],
                    vec![egui::Event::PointerButton {
                        pos: point,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: Default::default(),
                    }],
                    vec![egui::Event::PointerButton {
                        pos: point,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers: Default::default(),
                    }],
                ]
                .into_iter()
                .enumerate()
                {
                    let _ = ctx.run(
                        egui::RawInput {
                            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(500.0, 600.0))),
                            events,
                            time: Some(frame as f64 / 60.0),
                            ..Default::default()
                        },
                        |ctx| {
                            egui::CentralPanel::default()
                                .frame(egui::Frame::none())
                                .show(ctx, |ui| {
                                    paint_detailed_quick_actions(
                                        ctx,
                                        ui,
                                        layout,
                                        1.0,
                                        Color32::WHITE,
                                        Color32::GRAY,
                                        Color32::BLUE,
                                        &mut toggles,
                                    );
                                });
                        },
                    );
                }
                assert_eq!(toggles, std::array::from_fn(|i| i == target));
            }
        }
    }
}

fn paint_detailed_background_text(
    painter: &Painter,
    rect: Rect,
    app: &BackgroundApp,
    fg: Color32,
    muted: Color32,
) {
    let left = rect.left() + 46.0;
    paint_background_app_line(
        painter,
        rect,
        pos2(left, rect.center().y - 14.0),
        Align2::LEFT_TOP,
        &app.name,
        10.5,
        fg,
    );
    paint_background_app_line(
        painter,
        rect,
        pos2(left, rect.center().y + 2.0),
        Align2::LEFT_TOP,
        &app.process_label(),
        8.5,
        muted,
    );
}

fn paint_detailed_quick_actions(
    ctx: &egui::Context,
    ui: &mut Ui,
    layout: DetailedSubmenuLayout,
    amount: f32,
    fg: Color32,
    item: Color32,
    accent: Color32,
    toggles: &mut [bool],
) {
    use egui_phosphor::regular as icons;
    for index in 0..6 {
        let action = detailed_quick_action_rect(layout, index);
        let action_size = action.width();
        let enabled = toggles[index];
        ui.painter().circle_filled(
            action.center(),
            action_size * 0.5,
            if enabled { accent } else { item },
        );
        let ink = if enabled {
            fade_system_color(system_accent_foreground(accent.to_opaque()), amount)
        } else { fg };
        let size = (action_size * 0.48).clamp(19.0, 26.0);
        if let Some(toggle) = system_icons::Toggle::ALL.get(index) {
            toggle.draw(ui.painter(), action.center(), size, ink, enabled);
        } else {
            paint_phosphor_glyph(ui.painter(), action.center(), icons::SHIELD_CHECK, size, ink);
        }
        let response = ui.interact(
            action,
            ui.id().with(("detailed-quick-action", index)),
            Sense::click(),
        );
        if response.clicked() {
            toggles[index] = !toggles[index];
        }
        if response.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
    }
}

pub(crate) fn paint_detailed_submenu_design_preview(
    painter: &Painter,
    rect: Rect,
    dark: bool,
    accent: Color32,
) {
    use egui_phosphor::regular as icons;

    let shell = if dark {
        Color32::from_rgb(47, 47, 49)
    } else {
        Color32::from_rgb(225, 233, 242)
    };
    let card = if dark {
        Color32::from_rgb(61, 61, 64)
    } else {
        Color32::from_rgb(174, 189, 207)
    };
    let item = if dark {
        Color32::from_rgb(78, 78, 82)
    } else {
        Color32::from_rgb(250, 251, 253)
    };
    let fg = if dark {
        Color32::from_rgb(238, 239, 242)
    } else {
        Color32::from_rgb(24, 29, 39)
    };
    let muted = if dark {
        Color32::from_rgb(180, 183, 191)
    } else {
        Color32::from_rgb(38, 46, 59)
    };
    let border = if dark {
        Color32::from_rgba_unmultiplied(230, 232, 238, 38)
    } else {
        Color32::from_rgba_unmultiplied(255, 255, 255, 176)
    };

    painter.rect_filled(rect, Rounding::same(22.0), shell);
    painter.rect_stroke(rect, Rounding::same(22.0), Stroke::new(1.0, border));
    let layout = detailed_submenu_layout(rect.shrink2(vec2(14.0, 12.0)));
    for section in [
        layout.apps,
        layout.connectivity,
        layout.actions,
        layout.sliders,
    ] {
        painter.rect_filled(section, Rounding::same(16.0), card);
        painter.rect_stroke(section, Rounding::same(16.0), Stroke::new(1.0, border));
    }

    let battery_text = "78%";
    painter.text(
        layout.battery.right_center() - vec2(4.0, 0.0),
        Align2::RIGHT_CENTER,
        battery_text,
        FontId::proportional(9.5),
        muted,
    );
    system_icons::Battery::preview().draw(
        painter, layout.battery.right_center() - vec2(39.0, 0.0), 19.0, muted,
    );

    let app_inner = layout.apps.shrink2(vec2(8.0, 8.0));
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
        painter.rect_filled(row, Rounding::same(10.0), item);
        paint_phosphor_glyph(
            painter,
            row.left_center() + vec2(19.0, 0.0),
            glyph,
            16.0,
            if index == 0 { accent } else { fg },
        );
        painter.text(
            row.left_center() + vec2(38.0, -6.0),
            Align2::LEFT_CENTER,
            name,
            FontId::proportional(9.5),
            fg,
        );
        painter.text(
            row.left_center() + vec2(38.0, 7.0),
            Align2::LEFT_CENTER,
            detail,
            FontId::proportional(7.2),
            muted,
        );
    }

    let connection_inner = layout.connectivity.shrink2(vec2(9.0, 9.0));
    let connection_gap = 8.0;
    let connection_height = (connection_inner.height() - connection_gap) * 0.5;
    for (index, label) in ["Wi-Fi", "Bluetooth"]
        .into_iter()
        .enumerate()
    {
        let connection = Rect::from_min_size(
            pos2(
                connection_inner.left(),
                connection_inner.top() + index as f32 * (connection_height + connection_gap),
            ),
            vec2(connection_inner.width(), connection_height),
        );
        let active = index == 0;
        painter.rect_filled(
            connection,
            Rounding::same(13.0),
            if active { accent } else { item },
        );
        let center = connection.left_center() + vec2(25.0, 0.0);
        if active {
            system_icons::Wifi::Connected(3).draw(painter, center, 23.0, Color32::WHITE, false);
        } else {
            system_icons::Bluetooth::Off.draw(painter, center, 23.0, fg, false);
        }
        painter.text(
            connection.left_center() + vec2(51.0, 0.0),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(11.5),
            if active { Color32::WHITE } else { fg },
        );
    }

    for index in 0..6 {
        let action = detailed_quick_action_rect(layout, index);
        let center = action.center();
        let action_size = action.width();
        painter.circle_filled(
            center,
            action_size * 0.5,
            if index == 1 { accent } else { item },
        );
        let size = (action_size * 0.48).clamp(18.0, 25.0);
        if let Some(toggle) = system_icons::Toggle::ALL.get(index) {
            toggle.draw(painter, center, size, if index == 1 { Color32::WHITE } else { fg }, index == 1);
        } else {
            paint_phosphor_glyph(painter, center, icons::SHIELD_CHECK, size, fg);
        }
    }

    let slider_inner = layout.sliders.shrink2(vec2(15.0, 11.0));
    let slider_gap = 9.0;
    let slider_height = (slider_inner.height() - slider_gap) * 0.5;
    for (index, (glyph, value)) in [(icons::SUN, 0.68), (icons::SPEAKER_HIGH, 0.52)]
        .into_iter()
        .enumerate()
    {
        let row = Rect::from_min_size(
            pos2(
                slider_inner.left(),
                slider_inner.top() + index as f32 * (slider_height + slider_gap),
            ),
            vec2(slider_inner.width(), slider_height),
        );
        paint_phosphor_glyph(
            painter,
            row.left_center() + vec2(12.0, 0.0),
            glyph,
            18.0,
            fg,
        );
        let track = Rect::from_center_size(
            row.center() + vec2(15.0, 0.0),
            vec2((row.width() - 52.0).max(30.0), row.height().min(27.0)),
        );
        painter.rect_filled(
            track,
            Rounding::same(track.height() * 0.5),
            Color32::from_rgba_unmultiplied(42, 48, 64, 42),
        );
        let filled = Rect::from_min_max(
            track.min,
            pos2(track.left() + track.width() * value, track.bottom()),
        );
        painter.with_clip_rect(filled).rect_filled(
            track,
            Rounding::same(track.height() * 0.5),
            if dark {
                Color32::from_gray(225)
            } else {
                Color32::WHITE
            },
        );
    }
}

pub(crate) fn paint_taskbar_design_preview(
    painter: &Painter,
    rect: Rect,
    icons: &[TextureHandle],
    wifi_connected: bool,
    bar_size: f32,
    icon_scale: f32,
    mode: crate::settings_app::TaskbarMode,
    position_top: bool,
    position_left: bool,
    position_bottom: bool,
    position_right: bool,
    floating: bool,
    show_borders: bool,
    corner_radius: f32,
    taskbar_reveal: f32,
    assistant_reveal: f32,
    tray_reveal: f32,
) {
    let scale = (rect.width() / 1120.0).clamp(0.46, 1.08);
    let taskbar_reveal = taskbar_reveal.clamp(0.0, 1.0);
    let mut assistant_reveal = assistant_reveal.clamp(0.0, 1.0);
    let mut tray_reveal = tray_reveal.clamp(0.0, 1.0);
    let bar_height = TASKBAR_HEIGHT * (bar_size.clamp(75.0, 130.0) / 100.0) * scale;
    let layout_slot = if mode == crate::settings_app::TaskbarMode::Bubbles {
        bar_height + 8.0 * scale
    } else {
        ICON_SLOT * scale
    };
    let painted_slot =
        (layout_slot * (icon_scale.clamp(80.0, 125.0) / 100.0)).min(bar_height * 0.94);
    let preview_icon_scale = icon_scale.clamp(80.0, 125.0) / 100.0;
    let horizontal_padding = 36.0 * scale;
    let edge_padding = 22.0 * scale;
    let tray_width = 252.0 * scale;
    let assistant_width = 192.0 * scale;
    let edge_customization = mode != crate::settings_app::TaskbarMode::Bubbles;
    let position_top = edge_customization && position_top;
    let position_left = edge_customization && position_left;
    let position_right = edge_customization && position_right;
    let position_bottom = !edge_customization || position_bottom;
    let floating = !edge_customization || floating;
    if mode == crate::settings_app::TaskbarMode::FullBar {
        assistant_reveal = taskbar_reveal;
        tray_reveal = taskbar_reveal;
    }
    if position_left || position_right {
        paint_vertical_taskbar_design_preview(
            painter,
            rect,
            icons,
            wifi_connected,
            bar_size,
            icon_scale,
            mode,
            position_right,
            floating,
            show_borders,
            corner_radius,
            taskbar_reveal.max(assistant_reveal).max(tray_reveal),
        );
        return;
    }
    let edge_margin = if floating { 14.0 * scale } else { 0.0 };
    let visible_y = if position_top {
        rect.top() + edge_margin + bar_height * 0.5
    } else {
        rect.bottom() - edge_margin - bar_height * 0.5
    };
    let hidden_y = if position_top {
        rect.top() - bar_height * 0.5 - 6.0 * scale
    } else {
        rect.bottom() + bar_height * 0.5 + 6.0 * scale
    };
    let center_y = egui::lerp(hidden_y..=visible_y, taskbar_reveal);

    let icon_count = icons.len().min(5);
    let slot_count = icon_count + 1;
    let taskbar_width = slot_count as f32 * layout_slot + horizontal_padding;
    let taskbar_rect = Rect::from_center_size(
        pos2(rect.center().x, center_y),
        vec2(taskbar_width, bar_height),
    );

    let tray_visible_x = rect.right() - edge_padding - tray_width * 0.5;
    let tray_hidden_x = rect.right() + tray_width * 0.5 + 6.0 * scale;
    let assistant_visible_x = rect.left() + edge_padding + assistant_width * 0.5;
    let assistant_hidden_x = rect.left() - assistant_width * 0.5 - 6.0 * scale;
    let component_y = if mode == crate::settings_app::TaskbarMode::FullBar {
        center_y
    } else {
        visible_y
    };
    let tray_slide = if mode == crate::settings_app::TaskbarMode::FullBar {
        1.0
    } else {
        tray_reveal
    };
    let assistant_slide = if mode == crate::settings_app::TaskbarMode::FullBar {
        1.0
    } else {
        assistant_reveal
    };
    let mut tray_rect = Rect::from_center_size(
        pos2(
            egui::lerp(tray_hidden_x..=tray_visible_x, tray_slide),
            component_y,
        ),
        vec2(tray_width, bar_height),
    );
    let mut assistant_rect = Rect::from_center_size(
        pos2(
            egui::lerp(assistant_hidden_x..=assistant_visible_x, assistant_slide),
            component_y,
        ),
        vec2(assistant_width, bar_height),
    );
    if !floating && (position_top || position_bottom) {
        assistant_rect.min.x = rect.left();
        tray_rect.max.x = rect.right();
    }
    let unified_rect = if mode == crate::settings_app::TaskbarMode::FullBar {
        Some(Rect::from_min_max(
            pos2(assistant_rect.left(), center_y - bar_height * 0.5),
            pos2(tray_rect.right(), center_y + bar_height * 0.5),
        ))
    } else {
        None
    };

    let glass_radius =
        TASKBAR_RADIUS * (bar_height / TASKBAR_HEIGHT) * (corner_radius.clamp(0.0, 100.0) / 100.0);
    let glass_rounding = Rounding::same(glass_radius);
    if mode != crate::settings_app::TaskbarMode::Bubbles {
        let main_glass_rect = unified_rect.unwrap_or(taskbar_rect);
        let main_rounding = preview_surface_rounding(
            glass_radius,
            !floating && position_top,
            !floating && position_bottom,
        );
        paint_taskbar_preview_surface(
            painter,
            main_glass_rect,
            main_rounding,
            taskbar_reveal,
            show_borders,
        );
    }
    let start_x =
        taskbar_rect.center().x - slot_count as f32 * layout_slot * 0.5 + layout_slot * 0.5;
    let start_item = TaskbarVisualItem {
        key: "settings-preview-start".to_owned(),
        name: "Menú".to_owned(),
        path: None,
        icon: None,
        kind: TaskbarItemKind::Start,
        running_process: None,
        open_count: 0,
        window_titles: Vec::new(),
    };
    let start_slot = Rect::from_center_size(
        pos2(start_x, taskbar_rect.center().y),
        Vec2::splat(painted_slot),
    );
    if mode == crate::settings_app::TaskbarMode::Bubbles {
        let bubble = Rect::from_center_size(start_slot.center(), Vec2::splat(bar_height));
        paint_taskbar_preview_surface(
            painter,
            bubble,
            glass_rounding,
            taskbar_reveal,
            show_borders,
        );
    }
    paint_taskbar_item(
        painter,
        start_slot,
        false,
        0.0,
        &start_item,
        taskbar_reveal,
        0.0,
    );

    for (index, icon) in icons.iter().take(icon_count).enumerate() {
        let item = TaskbarVisualItem {
            key: format!("settings-preview-{index}"),
            name: String::new(),
            path: None,
            icon: Some(icon.clone()),
            kind: TaskbarItemKind::Shortcut,
            running_process: None,
            open_count: 0,
            window_titles: Vec::new(),
        };
        let slot = Rect::from_center_size(
            pos2(
                start_x + (index + 1) as f32 * layout_slot,
                taskbar_rect.center().y,
            ),
            Vec2::splat(painted_slot),
        );
        if mode == crate::settings_app::TaskbarMode::Bubbles {
            let bubble = Rect::from_center_size(slot.center(), Vec2::splat(bar_height));
            paint_taskbar_preview_surface(
                painter,
                bubble,
                glass_rounding,
                taskbar_reveal,
                show_borders,
            );
        }
        paint_taskbar_item(painter, slot, false, 0.0, &item, taskbar_reveal, 0.0);
    }

    if mode != crate::settings_app::TaskbarMode::FullBar {
        paint_taskbar_preview_surface(
            painter,
            assistant_rect,
            preview_surface_rounding(
                glass_radius,
                !floating && position_top,
                !floating && position_bottom,
            ),
            assistant_reveal,
            show_borders,
        );
    }
    paint_assistant_tray_visual(
        painter,
        assistant_rect,
        assistant_reveal,
        scale,
        preview_icon_scale,
        Color32::from_rgba_unmultiplied(248, 250, 255, (235.0 * assistant_reveal) as u8),
        [0.0; 2],
        1.0,
    );

    if mode != crate::settings_app::TaskbarMode::FullBar {
        paint_taskbar_preview_surface(
            painter,
            tray_rect,
            preview_surface_rounding(
                glass_radius,
                !floating && position_top,
                !floating && position_bottom,
            ),
            tray_reveal,
            show_borders,
        );
    }

    let fg = Color32::from_rgba_unmultiplied(248, 250, 255, (235.0 * tray_reveal) as u8);
    let muted = Color32::from_rgba_unmultiplied(248, 250, 255, (150.0 * tray_reveal) as u8);
    let arrow_center = pos2(tray_rect.left() + 32.0 * scale, tray_rect.center().y);
    let wifi_center = pos2(tray_rect.left() + 74.0 * scale, tray_rect.center().y);
    let bell_center = pos2(tray_rect.right() - 32.0 * scale, tray_rect.center().y);
    let time_x = (wifi_center.x + bell_center.x) * 0.5 + 4.0 * scale;
    let now = chrono::Local::now();

    let tray_icon_scale = scale * preview_icon_scale;
    paint_chevron_up_scaled(painter, arrow_center, fg, tray_icon_scale);
    paint_wifi_icon_scaled(
        painter,
        wifi_center,
        wifi_connected,
        if wifi_connected { fg } else { muted },
        tray_icon_scale,
    );
    painter.text(
        pos2(time_x, tray_rect.center().y - 4.0 * scale),
        Align2::CENTER_BOTTOM,
        now.format("%I:%M %p").to_string(),
        FontId::proportional(12.6 * scale),
        fg,
    );
    painter.text(
        pos2(time_x, tray_rect.center().y + 4.0 * scale),
        Align2::CENTER_TOP,
        now.format("%d / %m / %Y").to_string(),
        FontId::proportional(11.8 * scale),
        fg,
    );
    paint_bell_icon_scaled(painter, bell_center, fg, tray_icon_scale);
}

#[allow(clippy::too_many_arguments)]
fn paint_vertical_taskbar_design_preview(
    painter: &Painter,
    rect: Rect,
    icons: &[TextureHandle],
    wifi_connected: bool,
    bar_size: f32,
    icon_scale: f32,
    mode: crate::settings_app::TaskbarMode,
    right_edge: bool,
    floating: bool,
    show_borders: bool,
    corner_radius: f32,
    reveal: f32,
) {
    let scale = (rect.height() / 640.0).clamp(0.46, 1.08);
    let bar_width = TASKBAR_HEIGHT * (bar_size.clamp(75.0, 130.0) / 100.0) * scale;
    let edge_margin = if floating { 14.0 * scale } else { 0.0 };
    let visible_x = if right_edge {
        rect.right() - edge_margin - bar_width * 0.5
    } else {
        rect.left() + edge_margin + bar_width * 0.5
    };
    let hidden_x = if right_edge {
        rect.right() + bar_width * 0.5 + 6.0 * scale
    } else {
        rect.left() - bar_width * 0.5 - 6.0 * scale
    };
    let center_x = egui::lerp(hidden_x..=visible_x, reveal);
    let radius =
        TASKBAR_RADIUS * (bar_width / TASKBAR_HEIGHT) * (corner_radius.clamp(0.0, 100.0) / 100.0);
    let gap = 14.0 * scale;
    let assistant_height = (104.0 * scale).max(bar_width * 1.8);
    let tray_height = (178.0 * scale).max(bar_width * 3.2);

    let assistant_rect = Rect::from_min_max(
        pos2(center_x - bar_width * 0.5, rect.top() + edge_margin),
        pos2(
            center_x + bar_width * 0.5,
            rect.top() + edge_margin + assistant_height,
        ),
    );
    let tray_rect = Rect::from_min_max(
        pos2(
            center_x - bar_width * 0.5,
            rect.bottom() - edge_margin - tray_height,
        ),
        pos2(center_x + bar_width * 0.5, rect.bottom() - edge_margin),
    );
    let icon_count = icons.len().min(5);
    let slot_count = icon_count + 1;
    let main_top = assistant_rect.bottom() + gap;
    let main_bottom = tray_rect.top() - gap;
    let available_main_height = (main_bottom - main_top).max(bar_width);
    let layout_slot = (ICON_SLOT * scale)
        .min(available_main_height / slot_count as f32)
        .max(bar_width * 0.72);
    let main_height = (slot_count as f32 * layout_slot + 20.0 * scale).min(available_main_height);
    let main_rect = Rect::from_center_size(
        pos2(center_x, (main_top + main_bottom) * 0.5),
        vec2(bar_width, main_height),
    );
    let painted_slot =
        (layout_slot * (icon_scale.clamp(80.0, 125.0) / 100.0)).min(bar_width * 0.94);
    let preview_icon_scale = icon_scale.clamp(80.0, 125.0) / 100.0;
    let tray_icon_scale = scale * preview_icon_scale;

    if mode == crate::settings_app::TaskbarMode::FullBar {
        let full_rect = Rect::from_min_max(
            pos2(center_x - bar_width * 0.5, assistant_rect.top()),
            pos2(center_x + bar_width * 0.5, tray_rect.bottom()),
        );
        paint_taskbar_preview_surface(
            painter,
            full_rect,
            vertical_surface_rounding(radius, right_edge, !floating, !floating, !floating),
            reveal,
            show_borders,
        );
    } else {
        paint_taskbar_preview_surface(
            painter,
            assistant_rect,
            vertical_surface_rounding(radius, right_edge, !floating, !floating, false),
            reveal,
            show_borders,
        );
        paint_taskbar_preview_surface(
            painter,
            main_rect,
            vertical_surface_rounding(radius, right_edge, !floating, false, false),
            reveal,
            show_borders,
        );
        paint_taskbar_preview_surface(
            painter,
            tray_rect,
            vertical_surface_rounding(radius, right_edge, !floating, false, !floating),
            reveal,
            show_borders,
        );
    }

    let fg = Color32::from_rgba_unmultiplied(248, 250, 255, (235.0 * reveal) as u8);
    let muted = Color32::from_rgba_unmultiplied(248, 250, 255, (150.0 * reveal) as u8);
    let assistant_y = assistant_rect.top() + assistant_rect.height() * 0.3;
    let search_y = assistant_rect.top() + assistant_rect.height() * 0.7;
    painter.text(
        pos2(center_x, assistant_y),
        Align2::CENTER_CENTER,
        egui_phosphor::regular::CIRCLE_NOTCH,
        FontId::proportional(25.0 * tray_icon_scale),
        fg,
    );
    painter.line_segment(
        [
            pos2(
                assistant_rect.left() + 12.0 * scale,
                assistant_rect.center().y,
            ),
            pos2(
                assistant_rect.right() - 12.0 * scale,
                assistant_rect.center().y,
            ),
        ],
        Stroke::new(
            1.0,
            Color32::from_rgba_unmultiplied(255, 255, 255, (35.0 * reveal) as u8),
        ),
    );
    painter.text(
        pos2(center_x, search_y),
        Align2::CENTER_CENTER,
        egui_phosphor::regular::MAGNIFYING_GLASS,
        FontId::proportional(18.0 * tray_icon_scale),
        fg,
    );

    let start_item = TaskbarVisualItem {
        key: "settings-preview-vertical-start".to_owned(),
        name: "Menú".to_owned(),
        path: None,
        icon: None,
        kind: TaskbarItemKind::Start,
        running_process: None,
        open_count: 0,
        window_titles: Vec::new(),
    };
    let slots_top = main_rect.center().y - slot_count as f32 * layout_slot * 0.5;
    let start_slot = Rect::from_center_size(
        pos2(center_x, slots_top + layout_slot * 0.5),
        Vec2::splat(painted_slot),
    );
    paint_taskbar_item(painter, start_slot, false, 0.0, &start_item, reveal, 0.0);
    for (index, icon) in icons.iter().take(icon_count).enumerate() {
        let item = TaskbarVisualItem {
            key: format!("settings-preview-vertical-{index}"),
            name: String::new(),
            path: None,
            icon: Some(icon.clone()),
            kind: TaskbarItemKind::Shortcut,
            running_process: None,
            open_count: 0,
            window_titles: Vec::new(),
        };
        let slot = Rect::from_center_size(
            pos2(center_x, slots_top + (index as f32 + 1.5) * layout_slot),
            Vec2::splat(painted_slot),
        );
        paint_taskbar_item(painter, slot, false, 0.0, &item, reveal, 0.0);
    }

    let now = chrono::Local::now();
    let tray_step = tray_rect.height() / 5.0;
    paint_chevron_up_scaled(
        painter,
        pos2(center_x, tray_rect.top() + tray_step * 0.6),
        fg,
        tray_icon_scale,
    );
    paint_wifi_icon_scaled(
        painter,
        pos2(center_x, tray_rect.top() + tray_step * 1.55),
        wifi_connected,
        if wifi_connected { fg } else { muted },
        tray_icon_scale,
    );
    painter.text(
        pos2(center_x, tray_rect.top() + tray_step * 2.65),
        Align2::CENTER_CENTER,
        now.format("%H:%M").to_string(),
        FontId::proportional(10.5 * scale),
        fg,
    );
    painter.text(
        pos2(center_x, tray_rect.top() + tray_step * 3.35),
        Align2::CENTER_CENTER,
        now.format("%d/%m").to_string(),
        FontId::proportional(9.5 * scale),
        fg,
    );
    paint_bell_icon_scaled(
        painter,
        pos2(center_x, tray_rect.top() + tray_step * 4.35),
        fg,
        tray_icon_scale,
    );
}

fn vertical_surface_rounding(
    radius: f32,
    right_edge: bool,
    attached_to_side: bool,
    touches_top: bool,
    touches_bottom: bool,
) -> Rounding {
    if !attached_to_side {
        return Rounding::same(radius);
    }
    if right_edge {
        Rounding {
            nw: if touches_top { 0.0 } else { radius },
            ne: 0.0,
            sw: if touches_bottom { 0.0 } else { radius },
            se: 0.0,
        }
    } else {
        Rounding {
            nw: 0.0,
            ne: if touches_top { 0.0 } else { radius },
            sw: 0.0,
            se: if touches_bottom { 0.0 } else { radius },
        }
    }
}

fn paint_taskbar_preview_surface(
    painter: &Painter,
    rect: Rect,
    rounding: Rounding,
    reveal: f32,
    show_border: bool,
) {
    painter.rect_filled(
        rect,
        rounding,
        Color32::from_rgba_unmultiplied(8, 11, 19, (154.0 * reveal) as u8),
    );
    if show_border {
        painter.rect_stroke(
            rect,
            rounding,
            Stroke::new(
                1.0,
                Color32::from_rgba_unmultiplied(255, 255, 255, (86.0 * reveal) as u8),
            ),
        );
    }
    painter.rect_filled(
        rect,
        rounding,
        Color32::from_rgba_unmultiplied(150, 158, 170, (4.0 * reveal) as u8),
    );
}

fn preview_surface_rounding(radius: f32, attached_top: bool, attached_bottom: bool) -> Rounding {
    Rounding {
        nw: if attached_top { 0.0 } else { radius },
        ne: if attached_top { 0.0 } else { radius },
        sw: if attached_bottom { 0.0 } else { radius },
        se: if attached_bottom { 0.0 } else { radius },
    }
}

#[derive(Clone, Copy)]
struct AssistantTray {
    scale: f32,
    ring: Rect,
    search: Rect,
    surface: Rect,
}

impl AssistantTray {
    fn new(rect: Rect, vertical: bool, scale: f32, extent: f32) -> Self {
        // Measure the controls against the original shelf, never the animated pill.
        let (ring, search) = if vertical {
            (
                Rect::from_center_size(
                    pos2(rect.center().x, rect.top() + rect.height() * 0.30),
                    vec2(rect.width() - 8.0, rect.height() * 0.38),
                ),
                Rect::from_center_size(
                    pos2(rect.center().x, rect.top() + rect.height() * 0.72),
                    vec2(rect.width() - 8.0, rect.height() * 0.34),
                ),
            )
        } else {
            (
                Rect::from_center_size(
                    pos2(rect.left() + 34.0 * scale, rect.center().y),
                    vec2(58.0 * scale, rect.height() - 12.0 * scale),
                ),
                Rect::from_min_max(
                    pos2(rect.left() + 68.0 * scale, rect.top() + 6.0 * scale),
                    pos2(rect.right() - 7.0 * scale, rect.bottom() - 6.0 * scale),
                ),
            )
        };
        let compact = Rect::from_center_size(ring.center(), Vec2::splat(48.0 * scale));
        let surface = Rect::from_min_max(
            compact.min.lerp(rect.min, extent),
            compact.max.lerp(rect.max, extent),
        );
        Self { scale, ring, search, surface }
    }
}

#[test]
fn assistant_tray_contracts_around_a_fixed_ring_on_both_axes() {
    for (vertical, size) in [(true, vec2(56., 104.)), (false, vec2(192., 56.))] {
        for scale in [0.75, 1.0, 1.25] {
            let rect = Rect::from_min_size(pos2(12., 14.), size * scale);
            let full = AssistantTray::new(rect, vertical, scale, 1.);
            assert_eq!(full.surface, rect);
            let compact = AssistantTray::new(rect, vertical, scale, 0.);
            assert!(compact.surface.center().distance(full.ring.center()) < 0.001);
            assert!((compact.surface.size() - Vec2::splat(48. * scale)).length() < 0.001);
            assert!(!compact.surface.contains(full.search.center()));
            for extent in [0.0, 0.25, 0.5, 0.75] {
                let layout = AssistantTray::new(rect, vertical, scale, extent);
                assert_eq!(layout.ring, full.ring);
                assert!(rect.contains_rect(layout.surface));
            }
        }
    }
}

fn paint_assistant_tray_visual(
    painter: &Painter,
    rect: Rect,
    reveal: f32,
    scale: f32,
    icon_scale: f32,
    fg: Color32,
    [assistant_press, search_press]: [f32; 2],
    search_alpha: f32,
) {
    let assistant_center = tray_pressed_center(
        pos2(rect.left() + 34.0 * scale, rect.center().y),
        assistant_press,
    );
    let divider_x = rect.left() + 67.0 * scale;
    let search_icon_center = tray_pressed_center(
        pos2(rect.left() + 91.0 * scale, rect.center().y),
        search_press,
    );
    let search_text_pos = tray_pressed_center(
        pos2(rect.left() + 112.0 * scale, rect.center().y),
        search_press,
    );

    painter.text(
        assistant_center,
        Align2::CENTER_CENTER,
        egui_phosphor::regular::CIRCLE_NOTCH,
        FontId::proportional(27.0 * scale * icon_scale),
        fg,
    );
    if search_alpha <= 0.0 {
        return;
    }
    let fg = fg.gamma_multiply(search_alpha);
    painter.line_segment(
        [
            pos2(divider_x, rect.top() + 13.0 * scale),
            pos2(divider_x, rect.bottom() - 13.0 * scale),
        ],
        Stroke::new(
            1.0,
            Color32::from_rgba_unmultiplied(255, 255, 255, (35.0 * reveal * search_alpha) as u8),
        ),
    );
    painter.text(
        search_icon_center,
        Align2::CENTER_CENTER,
        egui_phosphor::regular::MAGNIFYING_GLASS,
        FontId::proportional(18.0 * scale * icon_scale),
        fg,
    );
    painter.text(
        search_text_pos,
        Align2::LEFT_CENTER,
        "Buscar",
        FontId::proportional(13.0 * scale),
        fg,
    );
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FullscreenEdgeZone {
    Assistant,
    Taskbar,
    Tray,
}

#[cfg(test)]
fn fullscreen_edge_zone(desktop_rect: Rect, pointer: Pos2) -> Option<FullscreenEdgeZone> {
    shelf_edge_zone(
        desktop_rect,
        pointer,
        settings_app::TaskbarEdgePosition::Bottom,
    )
}

#[cfg(debug_assertions)]
static TASKBAR_VISUAL_BUILDS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

impl DesktopApp {
    fn paint_taskbar(
        &mut self,
        ctx: &egui::Context,
        ui: &mut Ui,
        desktop_rect: Rect,
        app_covers_desktop: bool,
    ) {
        let pointer = ctx.pointer_latest_pos();
        self.material_over_app = app_covers_desktop;
        self.pointer_seen |= pointer.is_some();
        let taskbar_hotspot = self
            .taskbar_rect(desktop_rect, 1.0)
            .expand2(vec2(42.0, 22.0));
        let tray_hotspot = self
            .system_tray_rect(desktop_rect, 1.0)
            .expand2(vec2(38.0, 22.0));
        let assistant_hotspot = self
            .assistant_tray_rect(desktop_rect, 1.0)
            .expand2(vec2(38.0, 22.0));
        let music_available = self.music_available();
        let music_button_hotspot = self
            .music_button_rect(desktop_rect, 1.0)
            .expand2(vec2(14.0, 20.0));
        let music_panel_hotspot = self
            .music_panel_rect(desktop_rect, 1.0, self.music_menu_reveal)
            .expand(10.0);
        let tray_menu_hotspot = self
            .tray_menu_rect(desktop_rect, 1.0, self.tray_menu_reveal)
            .expand(10.0);
        let notification_hotspot = self
            .notification_panel_rect(desktop_rect, 1.0, self.notification_panel_reveal)
            .expand(10.0);
        let date_hotspot = self
            .date_panel_rect(desktop_rect, 1.0, self.date_panel_reveal)
            .expand(10.0);
        let wifi_panel_hotspot = self
            .wifi_panel_rect(desktop_rect, 1.0, self.wifi_panel_reveal)
            .expand(10.0);
        let bluetooth_panel_hotspot = self
            .bluetooth_panel_rect(desktop_rect, 1.0, self.bluetooth_panel_reveal)
            .expand(10.0);
        let edge_zone = pointer.and_then(|pos| {
            shelf_edge_zone(desktop_rect, pos, self.taskbar_settings.edge_position)
        });
        let pointer_near_taskbar = pointer.is_some_and(|pos| {
            if self.taskbar_is_full_bar() {
                if app_covers_desktop {
                    taskbar_edge_hit(desktop_rect, pos, self.taskbar_settings.edge_position)
                } else {
                    taskbar_hotspot.contains(pos)
                }
            } else if app_covers_desktop {
                edge_zone == Some(FullscreenEdgeZone::Taskbar)
            } else {
                taskbar_hotspot.contains(pos)
            }
        });
        let pointer_near_assistant = pointer.is_some_and(|pos| {
            if self.taskbar_is_full_bar() {
                false
            } else if app_covers_desktop {
                edge_zone == Some(FullscreenEdgeZone::Assistant)
            } else {
                assistant_hotspot.contains(pos)
            }
        });
        let pointer_near_tray = pointer.is_some_and(|pos| {
            let activation_hit = if self.taskbar_is_full_bar() {
                false
            } else if app_covers_desktop {
                edge_zone == Some(FullscreenEdgeZone::Tray)
            } else {
                tray_hotspot.contains(pos)
                    || (music_available && music_button_hotspot.contains(pos))
            };
            activation_hit
                || (music_available
                    && self.music_menu_reveal > 0.0
                    && music_panel_hotspot.contains(pos))
                || (self.tray_menu_open && tray_menu_hotspot.contains(pos))
                || (self.notification_panel_open && notification_hotspot.contains(pos))
                || (self.date_panel_open && date_hotspot.contains(pos))
                || (self.wifi_panel_open && wifi_panel_hotspot.contains(pos))
                || (self.bluetooth_panel_open && bluetooth_panel_hotspot.contains(pos))
        });
        let current_bar_rect = self.taskbar_rect(desktop_rect, ease_out_cubic(self.taskbar_reveal));
        let current_tray_rect =
            self.system_tray_rect(desktop_rect, ease_out_cubic(self.system_tray_reveal));
        let current_assistant_rect = self
            .assistant_layout(self.assistant_tray_rect(desktop_rect, ease_out_cubic(self.assistant_tray_reveal)))
            .surface;
        let pointer_on_bar = pointer.is_some_and(|pos| current_bar_rect.expand(8.0).contains(pos));
        let pointer_on_taskbar_preview = self
            .taskbar_preview_rect
            .is_some_and(|rect| pointer.is_some_and(|pos| rect.expand(10.0).contains(pos)));
        // El boton de musica va pegado a la bandeja pero fuera de su rectangulo: tambien cuenta
        // como "estar sobre la bandeja", si no se ocultaria al ir hacia el (apps a pantalla completa).
        let current_music_rect =
            self.music_button_rect(desktop_rect, ease_out_cubic(self.system_tray_reveal));
        let pointer_on_tray = pointer.is_some_and(|pos| {
            current_tray_rect.expand(8.0).contains(pos)
                || (music_available
                    && self.system_tray_reveal > 0.0
                    && current_music_rect
                        .union(current_tray_rect)
                        .expand(8.0)
                        .contains(pos))
        });
        let pointer_on_assistant =
            pointer.is_some_and(|pos| current_assistant_rect.expand(8.0).contains(pos));
        if self.tray_menu_open && ctx.input(|input| input.pointer.primary_clicked()) {
            let clicked_inside = pointer.is_some_and(|pos| {
                tray_menu_hotspot.contains(pos) || current_tray_rect.expand(8.0).contains(pos)
            });
            if !clicked_inside {
                self.tray_menu_open = false;
                self.quick_settings_expanded = false;
                self.background_apps_expanded = false;
                self.detailed_connectivity_expanded = None;
                self.background_apps_scroll = 0.0;
            }
        }
        if self.notification_panel_open && ctx.input(|input| input.pointer.primary_clicked()) {
            let clicked_inside = pointer.is_some_and(|pos| {
                notification_hotspot.contains(pos) || current_tray_rect.expand(8.0).contains(pos)
            });
            if !clicked_inside {
                self.notification_panel_open = false;
            }
        }
        if self.date_panel_open && ctx.input(|input| input.pointer.primary_clicked()) {
            let clicked_inside = pointer.is_some_and(|pos| {
                date_hotspot.contains(pos) || current_tray_rect.expand(8.0).contains(pos)
            });
            if !clicked_inside {
                self.date_panel_open = false;
            }
        }
        if self.wifi_panel_open && ctx.input(|input| input.pointer.primary_clicked()) {
            let clicked_inside = pointer.is_some_and(|pos| {
                wifi_panel_hotspot.contains(pos) || current_tray_rect.expand(8.0).contains(pos)
            });
            if !clicked_inside {
                self.wifi_panel_open = false;
                self.wifi_detail_ssid = None;
            }
        }
        if self.bluetooth_panel_open && ctx.input(|input| input.pointer.primary_clicked()) {
            let clicked_inside = pointer.is_some_and(|pos| {
                bluetooth_panel_hotspot.contains(pos) || current_tray_rect.expand(8.0).contains(pos)
            });
            if !clicked_inside {
                self.bluetooth_panel_open = false;
            }
        }

        let components_always_visible = !self.taskbar_auto_hide;
        let tray_target = if components_always_visible
            || self.tray_menu_open
            || self.notification_panel_open
            || self.date_panel_open
            || self.wifi_panel_open
            || self.bluetooth_panel_open
            || pointer_near_tray
            || pointer_on_tray
        {
            1.0
        } else {
            0.0
        };
        let assistant_target =
            if components_always_visible || pointer_near_assistant || pointer_on_assistant || self.percival.menu_open() {
                1.0
            } else {
                0.0
            };
        let taskbar_activation = if app_covers_desktop {
            pointer_near_taskbar
                || pointer_on_bar
                || pointer_on_taskbar_preview
                || self.taskbar_preview_reveal > 0.04
        } else {
            !self.taskbar_auto_hide
                || !self.pointer_seen
                || pointer_near_taskbar
                || pointer_on_bar
                || pointer_on_taskbar_preview
                || self.taskbar_preview_reveal > 0.04
        };
        let full_bar = self.taskbar_is_full_bar();
        let taskbar_target = if components_always_visible || self.start_menu_open {
            1.0
        } else if full_bar {
            if taskbar_activation
                || tray_target > 0.0
                || assistant_target > 0.0
                || self.start_menu_open
            {
                1.0
            } else {
                0.0
            }
        } else if tray_target <= 0.0 && assistant_target <= 0.0 && taskbar_activation {
            1.0
        } else {
            0.0
        };
        let dt = ctx.input(|input| input.unstable_dt).clamp(0.0, 0.04);
        (
            self.taskbar_reveal,
            self.system_tray_reveal,
            self.assistant_tray_reveal,
        ) = taskbar_reveal_levels(
            (
                self.taskbar_reveal,
                self.system_tray_reveal,
                self.assistant_tray_reveal,
            ),
            (taskbar_target, tray_target, assistant_target),
            dt,
            full_bar,
        );
        animate_level(
            &mut self.tray_menu_reveal,
            if self.tray_menu_open { 1.0 } else { 0.0 },
            dt,
            15.0,
            12.0,
        );
        animate_level(
            &mut self.notification_panel_reveal,
            if self.notification_panel_open {
                1.0
            } else {
                0.0
            },
            dt,
            15.0,
            12.0,
        );
        animate_level(
            &mut self.date_panel_reveal,
            if self.date_panel_open { 1.0 } else { 0.0 },
            dt,
            15.0,
            12.0,
        );
        animate_level(
            &mut self.wifi_panel_reveal,
            if self.wifi_panel_open { 1.0 } else { 0.0 },
            dt,
            15.0,
            12.0,
        );
        animate_level(
            &mut self.bluetooth_panel_reveal,
            if self.bluetooth_panel_open { 1.0 } else { 0.0 },
            dt,
            15.0,
            12.0,
        );
        animate_level(
            &mut self.wifi_detail_reveal,
            if self.wifi_detail_ssid.is_some() {
                1.0
            } else {
                0.0
            },
            dt,
            16.0,
            13.0,
        );
        animate_level(
            &mut self.quick_settings_reveal,
            if self.quick_settings_expanded {
                1.0
            } else {
                0.0
            },
            dt,
            13.0,
            11.0,
        );
        animate_level(
            &mut self.background_apps_reveal,
            if self.background_apps_expanded {
                1.0
            } else {
                0.0
            },
            dt,
            13.0,
            11.0,
        );
        animate_level(
            &mut self.detailed_connectivity_reveal,
            if self.detailed_connectivity_expanded.is_some() {
                1.0
            } else {
                0.0
            },
            dt,
            13.0,
            11.0,
        );

        if self.taskbar_reveal <= 0.0
            && self.system_tray_reveal <= 0.0
            && self.assistant_tray_reveal <= 0.0
        {
            return;
        }

        let draw_tray = full_bar
            || tray_target > 0.0
            || (self.system_tray_reveal > 0.0 && taskbar_target <= 0.0);
        let draw_assistant = full_bar
            || assistant_target > 0.0
            || (self.assistant_tray_reveal > 0.0 && taskbar_target <= 0.0 && tray_target <= 0.0);

        if full_bar {
            let shared_reveal = self
                .taskbar_reveal
                .max(self.system_tray_reveal)
                .max(self.assistant_tray_reveal);
            if shared_reveal > 0.0 {
                self.paint_center_taskbar(ui, desktop_rect, ease_out_cubic(shared_reveal), dt);
            }
        } else if (components_always_visible || (!draw_tray && !draw_assistant))
            && self.taskbar_reveal > 0.0
        {
            self.paint_center_taskbar(ui, desktop_rect, ease_out_cubic(self.taskbar_reveal), dt);
        }

        if draw_tray && self.system_tray_reveal > 0.0 {
            let reveal = ease_out_cubic(self.system_tray_reveal);
            self.paint_system_tray(ctx, ui, desktop_rect, reveal, dt, !full_bar);
        }

        if draw_assistant && self.assistant_tray_reveal > 0.0 {
            let reveal = ease_out_cubic(self.assistant_tray_reveal);
            self.paint_assistant_tray(ui, desktop_rect, reveal, dt, !full_bar);
        }
    }

    fn paint_center_taskbar(&mut self, ui: &mut Ui, desktop_rect: Rect, reveal: f32, dt: f32) {
        let visual_items = self.ordered_taskbar_visual_items();
        let bar_rect = self.taskbar_rect(desktop_rect, reveal);
        let vertical = self.taskbar_is_vertical();
        let shelf = self.shelf_layout(desktop_rect);
        let layout_slot = shelf.slot;
        let viewport = reveal_from_edge(
            shelf.apps,
            desktop_rect,
            self.taskbar_settings.edge_position,
            reveal,
        )
        .shrink2(if vertical {
            vec2(1.0, self.taskbar_height() * 0.32)
        } else {
            vec2(self.taskbar_height() * 0.32, 1.0)
        });
        let surface_painter = ui.painter().clone();
        if self.taskbar_settings.mode != settings_app::TaskbarMode::Bubbles {
            self.paint_system_material(
                &surface_painter,
                bar_rect,
                self.taskbar_surface_rounding(bar_rect),
                reveal,
                self.taskbar_settings.show_borders,
            );
        }
        let parent_ui = ui;
        let mut dock_ui = parent_ui.new_child(
            egui::UiBuilder::new()
                .id_salt("taskbar-app-viewport")
                .max_rect(viewport),
        );
        dock_ui.set_clip_rect(parent_ui.clip_rect().intersect(viewport));
        let ui = &mut dock_ui;

        if self.press_levels.len() != visual_items.len() {
            self.press_levels.resize(visual_items.len(), 0.0);
        }
        if self.hover_levels.len() != visual_items.len() {
            self.hover_levels.resize(visual_items.len(), 0.0);
        }

        let item_count = visual_items.len().max(1) as f32;
        let total_length = item_count * layout_slot;
        let viewport_length = if vertical {
            viewport.height()
        } else {
            viewport.width()
        };
        let max_scroll = (total_length - viewport_length).max(0.0);
        if ui.rect_contains_pointer(viewport) {
            let delta = ui.input(|input| input.smooth_scroll_delta);
            let previous = self.taskbar_scroll;
            self.taskbar_scroll = (self.taskbar_scroll - delta.y - delta.x).clamp(0.0, max_scroll);
            if previous != self.taskbar_scroll {
                self.taskbar_layout_x.clear();
            }
        }
        self.taskbar_scroll = self.taskbar_scroll.clamp(0.0, max_scroll);
        if max_scroll > 0.01 {
            let previous = self.taskbar_scroll;
            let ink = self.material_ink(bar_rect, reveal);
            let apps = reveal_from_edge(
                shelf.apps,
                desktop_rect,
                self.taskbar_settings.edge_position,
                reveal,
            );
            for (forward, enabled) in [
                (false, self.taskbar_scroll > 0.5),
                (true, self.taskbar_scroll < max_scroll - 0.5),
            ] {
                let center = if vertical {
                    pos2(
                        viewport.center().x,
                        if forward {
                            (viewport.bottom() + apps.bottom()) * 0.5
                        } else {
                            (viewport.top() + apps.top()) * 0.5
                        },
                    )
                } else {
                    pos2(
                        if forward {
                            (viewport.right() + apps.right()) * 0.5
                        } else {
                            (viewport.left() + apps.left()) * 0.5
                        },
                        viewport.center().y,
                    )
                };
                let hit = Rect::from_center_size(
                    center,
                    if vertical {
                        vec2(self.taskbar_height(), self.taskbar_height() * 0.32)
                    } else {
                        vec2(self.taskbar_height() * 0.32, self.taskbar_height())
                    },
                );
                let response = parent_ui
                    .interact(
                        hit,
                        parent_ui.id().with(("dock-page", forward)),
                        if enabled {
                            Sense::click()
                        } else {
                            Sense::hover()
                        },
                    )
                    .on_hover_text(if forward {
                        "Más aplicaciones"
                    } else {
                        "Aplicaciones anteriores"
                    });
                if response.clicked() {
                    self.taskbar_scroll = (self.taskbar_scroll
                        + viewport_length * if forward { 1.0 } else { -1.0 })
                    .clamp(0.0, max_scroll);
                }
                let glyph = match (vertical, forward) {
                    (true, false) => egui_phosphor::regular::CARET_UP,
                    (true, true) => egui_phosphor::regular::CARET_DOWN,
                    (false, false) => egui_phosphor::regular::CARET_LEFT,
                    (false, true) => egui_phosphor::regular::CARET_RIGHT,
                };
                paint_phosphor_glyph(
                    &surface_painter,
                    center,
                    glyph,
                    12.0,
                    if enabled { ink.fg } else { ink.muted },
                );
            }
            if previous != self.taskbar_scroll {
                self.taskbar_layout_x.clear();
            }
        }
        let start = dock_axis_start(
            viewport,
            vertical,
            total_length,
            layout_slot,
            self.taskbar_scroll,
        );

        let mut action = None;
        let mut new_window_action = None;
        let mut hovered_axis = None;
        let mut hovered_preview = None;
        let mut item_states = Vec::with_capacity(visual_items.len());
        let pointer_pos = ui.ctx().pointer_latest_pos();
        let primary_down = ui.ctx().input(|input| input.pointer.primary_down());

        for index in 0..visual_items.len() {
            let item = &visual_items[index];
            let coordinate = start + index as f32 * layout_slot;
            let center = if vertical {
                pos2(bar_rect.center().x, coordinate)
            } else {
                pos2(coordinate, bar_rect.center().y)
            };
            let slot = Rect::from_center_size(center, Vec2::splat(layout_slot));
            let response = ui.interact(
                slot,
                ui.id().with(("taskbar-item", &item.key)),
                Sense::click_and_drag(),
            );
            let hovered = response.hovered();
            animate_level(
                &mut self.hover_levels[index],
                if hovered { 1.0 } else { 0.0 },
                dt,
                16.0,
                13.0,
            );
            let held = response.is_pointer_button_down_on();
            let press_target = if held { 1.0 } else { 0.0 };
            let press_speed = if held { 22.0 } else { 13.0 };
            self.press_levels[index] +=
                (press_target - self.press_levels[index]) * (1.0 - (-press_speed * dt).exp());

            if item.kind != TaskbarItemKind::Start
                && response.drag_started()
                && self.taskbar_dragging.is_none()
            {
                self.taskbar_dragging = Some(item.key.clone());
            }

            if !primary_down || response.drag_stopped() {
                self.taskbar_dragging = None;
            }

            // Clic central o Mayus+clic: ventana nueva del Explorador o de Ajustes.
            let shift = ui.input(|input| input.modifiers.shift);
            if response.middle_clicked() || (response.clicked() && shift) {
                self.press_levels[index] = 1.0;
                new_window_action = Some(index);
            } else if response.clicked() {
                self.press_levels[index] = 1.0;
                action = Some(index);
            }

            if hovered {
                hovered_axis = Some(if vertical { center.y } else { center.x });
                if item.open_count > 0 && item.kind != TaskbarItemKind::Start {
                    hovered_preview = Some((item.key.clone(), slot));
                }
            }

            // Destino de la animacion de minimizar de cada app del sistema.
            if item.key == "system:settings" {
                self.mbs
                    .set_dock_anchor("settings", slot.center().clamp(viewport.min, viewport.max));
            } else if crate::file_manager::is_file_manager_item(&item.name, item.path.as_ref()) {
                self.mbs
                    .set_dock_anchor("explorer", slot.center().clamp(viewport.min, viewport.max));
            }
            item_states.push((slot, hovered, self.hover_levels[index], item.key.clone()));
        }

        if primary_down && visual_items.len() > 1 {
            if let (Some(dragging), Some(pos)) = (self.taskbar_dragging.clone(), pointer_pos) {
                if let Some(from_index) = visual_items.iter().position(|item| item.key == dragging)
                {
                    let pointer_axis = if vertical { pos.y } else { pos.x };
                    let mut target_index = ((pointer_axis - (start - layout_slot * 0.5))
                        / layout_slot)
                        .floor() as isize;
                    target_index = target_index.clamp(1, visual_items.len() as isize - 1);
                    let target_index = target_index as usize;
                    if target_index != from_index {
                        if let Some(target) = visual_items.get(target_index) {
                            let insert_after = target_index > from_index;
                            self.move_taskbar_item(&dragging, &target.key, insert_after);
                        }
                    }
                }
            }
        } else {
            self.taskbar_dragging = None;
        }

        let hover_target = if hovered_axis.is_some() { 1.0 } else { 0.0 };
        if let Some(axis) = hovered_axis {
            if self.hover_strength <= 0.01 {
                self.hover_x = axis;
            } else {
                self.hover_x += (axis - self.hover_x) * (1.0 - (-18.0 * dt).exp());
            }
        }
        self.hover_strength += (hover_target - self.hover_strength) * (1.0 - (-14.0 * dt).exp());

        if !vertical {
            self.sync_taskbar_layout_positions(&visual_items, &item_states, pointer_pos, dt);
        } else {
            self.taskbar_layout_x.clear();
        }

        for (index, (slot, _, hover_amount, key)) in item_states.iter().enumerate() {
            let item = &visual_items[index];
            let mut paint_slot = *slot;
            if !vertical {
                if let Some(x) = self.taskbar_layout_x_for(key) {
                    paint_slot = Rect::from_center_size(pos2(x, slot.center().y), slot.size());
                }
            }
            if self.taskbar_settings.mode == crate::settings_app::TaskbarMode::Bubbles {
                let bubble =
                    Rect::from_center_size(paint_slot.center(), Vec2::splat(self.taskbar_height()));
                self.paint_system_material(
                    ui.painter(),
                    bubble,
                    Rounding::same(
                        TASKBAR_RADIUS
                            * (self.taskbar_height() / TASKBAR_HEIGHT)
                            * (self.taskbar_settings.corner_radius / 100.0),
                    ),
                    reveal,
                    self.taskbar_settings.show_borders,
                );
            }
            paint_taskbar_item(
                ui.painter(),
                paint_slot,
                self.start_menu_open,
                *hover_amount,
                item,
                reveal,
                self.press_levels[index],
            );
        }

        {
            self.paint_taskbar_preview(
                parent_ui,
                desktop_rect,
                reveal,
                dt,
                &visual_items,
                &item_states,
                hovered_preview,
            );
        }

        if let Some(index) = new_window_action {
            let item = &visual_items[index];
            if item.key == "system:settings" {
                self.new_settings_window(ui.ctx());
            } else if crate::file_manager::is_file_manager_item(&item.name, item.path.as_ref()) {
                self.new_explorer_window(ui.ctx(), None);
            } else {
                action = Some(index);
            }
        }

        if let Some(index) = action {
            let item = visual_items[index].clone();
            if item.kind == TaskbarItemKind::Start {
                self.toggle_start_menu();
            } else if item.key == "system:settings" {
                self.open_or_focus_settings(ui.ctx());
            } else {
                self.activate_start_menu_action(ui.ctx(), StartMenuAction::Taskbar(item));
            }
        }
    }

    fn taskbar_height(&self) -> f32 {
        shelf_thickness(self.wallpaper_screen_rect, self.taskbar_settings)
    }

    fn taskbar_is_vertical(&self) -> bool {
        matches!(
            self.taskbar_settings.edge_position,
            crate::settings_app::TaskbarEdgePosition::Left
                | crate::settings_app::TaskbarEdgePosition::Right
        )
    }

    fn taskbar_is_full_bar(&self) -> bool {
        self.taskbar_settings.mode == crate::settings_app::TaskbarMode::FullBar
    }

    fn taskbar_surface_rounding(&self, rect: Rect) -> Rounding {
        let radius = (TASKBAR_RADIUS
            * (self.taskbar_height() / TASKBAR_HEIGHT)
            * (self.taskbar_settings.corner_radius / 100.0))
            .min(rect.width() * 0.5)
            .min(rect.height() * 0.5);
        if self.taskbar_settings.floating {
            return Rounding::same(radius);
        }
        match self.taskbar_settings.edge_position {
            crate::settings_app::TaskbarEdgePosition::Top => Rounding {
                nw: 0.0,
                ne: 0.0,
                sw: radius,
                se: radius,
            },
            crate::settings_app::TaskbarEdgePosition::Bottom => Rounding {
                nw: radius,
                ne: radius,
                sw: 0.0,
                se: 0.0,
            },
            crate::settings_app::TaskbarEdgePosition::Left => Rounding {
                nw: 0.0,
                ne: radius,
                sw: 0.0,
                se: radius,
            },
            crate::settings_app::TaskbarEdgePosition::Right => Rounding {
                nw: radius,
                ne: 0.0,
                sw: radius,
                se: 0.0,
            },
        }
    }

    fn taskbar_rect(&self, desktop_rect: Rect, reveal: f32) -> Rect {
        reveal_from_edge(
            self.shelf_layout(desktop_rect).bar,
            desktop_rect,
            self.taskbar_settings.edge_position,
            reveal,
        )
    }

    fn taskbar_visual_count(&self) -> usize {
        self.taskbar_visual_cache.len()
    }

    fn ordered_taskbar_visual_items(&mut self) -> Vec<TaskbarVisualItem> {
        let mut items = self.taskbar_visual_items();
        self.sync_taskbar_order(&items);
        items.sort_by_key(|item| {
            self.taskbar_order
                .iter()
                .position(|key| key == &item.key)
                .unwrap_or(usize::MAX)
        });
        items
    }

    fn sync_taskbar_order(&mut self, items: &[TaskbarVisualItem]) {
        self.taskbar_order
            .retain(|key| items.iter().any(|item| &item.key == key));
        for item in items {
            if !self.taskbar_order.iter().any(|key| key == &item.key) {
                self.taskbar_order.push(item.key.clone());
            }
        }
    }

    fn move_taskbar_item(&mut self, dragging: &str, target: &str, insert_after: bool) {
        if dragging == target {
            return;
        }
        let Some(from) = self.taskbar_order.iter().position(|key| key == dragging) else {
            return;
        };
        let key = self.taskbar_order.remove(from);
        let Some(mut to) = self.taskbar_order.iter().position(|item| item == target) else {
            self.taskbar_order.push(key);
            return;
        };
        if insert_after {
            to += 1;
        }
        self.taskbar_order
            .insert(to.min(self.taskbar_order.len()), key);
    }

    fn sync_taskbar_layout_positions(
        &mut self,
        items: &[TaskbarVisualItem],
        states: &[(Rect, bool, f32, String)],
        pointer_pos: Option<Pos2>,
        dt: f32,
    ) {
        self.taskbar_layout_x
            .retain(|(key, _)| items.iter().any(|item| &item.key == key));

        for (slot, _, _, key) in states {
            let target_x = if self.taskbar_dragging.as_deref() == Some(key.as_str()) {
                pointer_pos.map(|pos| pos.x).unwrap_or(slot.center().x)
            } else {
                slot.center().x
            };

            if let Some((_, current_x)) = self.taskbar_layout_x.iter_mut().find(|(id, _)| id == key)
            {
                let speed = if self.taskbar_dragging.as_deref() == Some(key.as_str()) {
                    34.0
                } else {
                    22.0
                };
                *current_x += (target_x - *current_x) * (1.0 - (-speed * dt).exp());
            } else {
                self.taskbar_layout_x.push((key.clone(), target_x));
            }
        }
    }

    fn taskbar_layout_x_for(&self, key: &str) -> Option<f32> {
        self.taskbar_layout_x
            .iter()
            .find(|(id, _)| id == key)
            .map(|(_, x)| *x)
    }

    fn taskbar_visual_items(&self) -> Vec<TaskbarVisualItem> {
        self.taskbar_visual_cache.clone()
    }

    fn build_taskbar_visual_items(&self) -> Vec<TaskbarVisualItem> {
        #[cfg(debug_assertions)]
        TASKBAR_VISUAL_BUILDS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let mut used_running = vec![false; self.running_taskbar_apps.len()];
        let mut items =
            Vec::with_capacity(self.taskbar_items.len() + self.running_taskbar_apps.len());

        for item in &self.taskbar_items {
            let mut open_count = 0;
            let mut running_process = None;
            let mut window_titles = Vec::new();
            if item.kind != TaskbarItemKind::Start {
                if let Some((index, app)) = self
                    .running_taskbar_apps
                    .iter()
                    .enumerate()
                    .find(|(_, app)| taskbar_app_matches_item(app, item))
                {
                    used_running[index] = true;
                    open_count = app.process_count;
                    running_process = Some(app.process_name.clone());
                    window_titles = app.window_titles.clone();
                }
            }
            if crate::file_manager::is_file_manager_item(&item.name, item.path.as_ref())
                && self.any_explorer_open()
            {
                let windows = self.system_windows_for(false);
                open_count = windows.len();
                running_process = None;
                window_titles = windows.into_iter().map(|(_, title)| title).collect();
            }
            items.push(TaskbarVisualItem {
                key: taskbar_item_key(item),
                name: item.name.clone(),
                path: item.path.clone(),
                icon: item.icon.clone(),
                kind: item.kind,
                running_process,
                open_count,
                window_titles,
            });
        }

        if self.any_settings_open() {
            let windows = self.system_windows_for(true);
            items.push(TaskbarVisualItem {
                key: "system:settings".to_owned(),
                name: "Ajustes".to_owned(),
                path: None,
                icon: None,
                kind: TaskbarItemKind::Shortcut,
                running_process: None,
                open_count: windows.len(),
                window_titles: windows.into_iter().map(|(_, title)| title).collect(),
            });
        }

        for (index, app) in self.running_taskbar_apps.iter().enumerate() {
            if used_running.get(index).copied().unwrap_or(false) || is_music_app(&app.name) {
                continue;
            }
            items.push(TaskbarVisualItem {
                key: format!("running:{}", normalize_taskbar_name(&app.process_name)),
                name: app.name.clone(),
                path: None,
                icon: app.icon.clone(),
                kind: TaskbarItemKind::Shortcut,
                running_process: Some(app.process_name.clone()),
                open_count: app.process_count,
                window_titles: app.window_titles.clone(),
            });
        }

        items
    }

    fn paint_taskbar_preview(
        &mut self,
        ui: &mut Ui,
        desktop_rect: Rect,
        reveal: f32,
        dt: f32,
        visual_items: &[TaskbarVisualItem],
        item_states: &[(Rect, bool, f32, String)],
        hovered_preview: Option<(String, Rect)>,
    ) {
        let pointer = ui.ctx().pointer_latest_pos();
        let pointer_on_preview = self
            .taskbar_preview_rect
            .is_some_and(|rect| pointer.is_some_and(|pos| rect.expand(8.0).contains(pos)));
        let pointer_in_preview_bridge = pointer.is_some_and(|pos| {
            let Some(rect) = self.taskbar_preview_rect else {
                return false;
            };
            let Some(key) = &self.taskbar_preview_key else {
                return false;
            };
            let Some((anchor, _, _, _)) = item_states
                .iter()
                .find(|(_, _, _, item_key)| item_key == key)
            else {
                return false;
            };
            rect.union(*anchor).expand(8.0).contains(pos)
        });

        if let Some((key, _)) = &hovered_preview {
            if self.taskbar_preview_hover_key.as_deref() != Some(key.as_str()) {
                self.taskbar_preview_hover_key = Some(key.clone());
                self.taskbar_preview_hover_started = Instant::now();
                if self.taskbar_preview_reveal > 0.55 || self.taskbar_preview_key.is_some() {
                    self.taskbar_preview_key = Some(key.clone());
                } else {
                    self.taskbar_preview_key = None;
                }
            } else if self.taskbar_preview_hover_started.elapsed() >= TASKBAR_PREVIEW_DELAY {
                self.taskbar_preview_key = Some(key.clone());
            }
        } else if !pointer_on_preview && !pointer_in_preview_bridge {
            self.taskbar_preview_hover_key = None;
            self.taskbar_preview_key = None;
        }

        #[cfg(debug_assertions)]
        if std::env::args().any(|arg| arg == "--mbs-review-overlap") {
            if let Some(item) = visual_items.iter().find(|item| {
                crate::file_manager::is_file_manager_item(&item.name, item.path.as_ref())
            }) {
                self.taskbar_preview_key = Some(item.key.clone());
                self.taskbar_preview_hover_key = Some(item.key.clone());
                self.taskbar_preview_reveal = 1.0;
            }
        }

        let target = if self.taskbar_preview_key.is_some() {
            1.0
        } else {
            0.0
        };
        animate_level(&mut self.taskbar_preview_reveal, target, dt, 14.0, 13.0);

        if self.taskbar_preview_reveal <= 0.01 {
            self.taskbar_preview_rect = None;
            return;
        }

        let Some(key) = self.taskbar_preview_key.clone() else {
            return;
        };
        let Some(item) = visual_items.iter().find(|item| item.key == key) else {
            return;
        };
        if item.open_count == 0 {
            return;
        }

        let Some((anchor, _, _, _)) = item_states
            .iter()
            .find(|(_, _, _, item_key)| item_key == &key)
        else {
            return;
        };

        // Ventanas propias (Explorador / Ajustes): una tarjeta por ventana abierta.
        let system_windows = if item.key == "system:settings" {
            self.system_windows_for(true)
        } else if crate::file_manager::is_file_manager_item(&item.name, item.path.as_ref()) {
            self.system_windows_for(false)
        } else {
            Vec::new()
        };
        let titles = if system_windows.is_empty() {
            preview_window_titles(item)
        } else {
            system_windows
                .iter()
                .take(3)
                .map(|(_, title)| title.clone())
                .collect()
        };
        let count = titles.len().clamp(1, 3);
        let card_width = 184.0;
        let gap = 8.0;
        let width = (count as f32 * card_width + (count.saturating_sub(1)) as f32 * gap)
            .min(desktop_rect.width() - 32.0);
        let height = 112.0;
        let amount = ease_out_cubic(self.taskbar_preview_reveal);
        let rect = edge_popup_rect(
            desktop_rect,
            *anchor,
            self.taskbar_settings.edge_position,
            vec2(width, height),
            amount,
        );
        self.taskbar_preview_rect = Some(rect);

        let start_x = rect.left();
        let card_width = (rect.width() - gap * (count.saturating_sub(1)) as f32) / count as f32;
        for index in 0..count {
            let card = Rect::from_min_size(
                pos2(start_x + index as f32 * (card_width + gap), rect.top()),
                vec2(card_width.min(rect.width()), rect.height()),
            );
            let response = ui.interact(
                card,
                ui.id().with(("taskbar-preview-card", &key, index)),
                Sense::click(),
            );
            let close_rect = taskbar_preview_close_rect(card);
            let close_response = ui
                .interact(
                    close_rect,
                    ui.id().with(("taskbar-preview-close", &key, index)),
                    Sense::click(),
                )
                .on_hover_text("Cerrar");
            if response.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            let system_window = system_windows.get(index).map(|(window, _)| *window);
            if response.clicked() && !close_response.hovered() {
                if let Some(window) = system_window {
                    self.focus_app_window(ui.ctx(), window);
                } else if let Some(title) = titles.get(index).filter(|title| !title.is_empty()) {
                    platform::activate_window(title);
                } else if let Some(process) = &item.running_process {
                    platform::activate_process(process);
                }
            }
            paint_taskbar_preview_card(
                ui.painter(),
                card,
                item,
                &titles[index],
                response.hovered(),
                close_response.hovered(),
                amount * reveal,
                system_window.and_then(|window| self.window_preview_cache.get(&window)),
            );
            if close_response.clicked() {
                if let Some(window) = system_window {
                    self.close_app_window(ui.ctx(), window);
                } else if let Some(title) = titles.get(index).filter(|title| !title.is_empty()) {
                    platform::close_window(title);
                }
                if let Some(window) = system_window {
                    self.window_preview_cache.remove(&window);
                }
                self.taskbar_preview_key = None;
                self.taskbar_preview_hover_key = None;
                self.taskbar_preview_rect = None;
                return;
            }
        }
    }

    fn system_tray_rect(&self, desktop_rect: Rect, reveal: f32) -> Rect {
        reveal_from_edge(
            self.shelf_layout(desktop_rect).tray,
            desktop_rect,
            self.taskbar_settings.edge_position,
            reveal,
        )
    }

    fn assistant_tray_rect(&self, desktop_rect: Rect, reveal: f32) -> Rect {
        reveal_from_edge(
            self.shelf_layout(desktop_rect).assistant,
            desktop_rect,
            self.taskbar_settings.edge_position,
            reveal,
        )
    }

    fn assistant_layout(&self, rect: Rect) -> AssistantTray {
        let vertical = self.taskbar_is_vertical();
        let scale = (self.taskbar_height() / TASKBAR_HEIGHT).min(if vertical {
            rect.height() / 104.0
        } else {
            rect.width() / 192.0
        });
        AssistantTray::new(rect, vertical, scale, self.percival.search_extent())
    }

    fn paint_assistant_tray(
        &mut self,
        ui: &mut Ui,
        desktop_rect: Rect,
        reveal: f32,
        dt: f32,
        paint_surface: bool,
    ) {
        let rect = self.assistant_tray_rect(desktop_rect, reveal);
        let AssistantTray { scale, ring, search, surface } = self.assistant_layout(rect);
        let extent = self.percival.search_extent();
        let assistant = ui.interact(
            ring.intersect(surface),
            ui.id().with("assistant-tray-button"),
            Sense::click(),
        );
        self.percival.ring_button(ring, assistant.clicked());
        let search_button = (!self.percival.menu_open()).then(|| {
            ui.interact(search, ui.id().with("assistant-tray-search"), Sense::click())
        });
        for (level, button) in self.assistant_press_levels.iter_mut()
            .zip([Some(&assistant), search_button.as_ref()])
        {
            if button.is_some_and(|b| b.hovered()) {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            let pressed = button.is_some_and(|b| b.is_pointer_button_down_on());
            animate_level(level, if pressed { 1.0 } else { 0.0 }, dt, 24.0, 15.0);
        }

        if paint_surface {
            let mut rounding = self.taskbar_surface_rounding(surface);
            let radius = 24.0 * scale;
            for corner in [&mut rounding.nw, &mut rounding.ne, &mut rounding.sw, &mut rounding.se] {
                *corner = egui::lerp(radius..=*corner, extent);
            }
            self.paint_system_material(
                ui.painter(),
                surface,
                rounding,
                reveal,
                self.taskbar_settings.show_borders,
            );
        }
        // The ring keeps its own glass button even on a shared, full-width shelf.
        if extent < 1.0 {
            let strength = (1.0 - extent) * reveal;
            let radius = 24.0 * scale;
            ui.painter().circle_filled(
                ring.center(), radius, Color32::WHITE.gamma_multiply(0.12 * strength),
            );
            if !paint_surface || !self.taskbar_settings.show_borders {
                ui.painter().circle_stroke(
                    ring.center(), radius,
                    Stroke::new(0.8, Color32::WHITE.gamma_multiply(0.38 * strength)),
                );
            }
        }

        let icon_scale = self.taskbar_settings.icon_scale / 100.0;
        // Sample the same background throughout the motion to avoid an ink-color flash.
        let fg = self.material_ink(rect, reveal).fg;
        let search_alpha = egui::remap_clamp(extent, 0.82..=1.0, 0.0..=1.0);
        if self.taskbar_is_vertical() {
            ui.painter().text(
                tray_pressed_center(ring.center(), self.assistant_press_levels[0]),
                Align2::CENTER_CENTER,
                egui_phosphor::regular::CIRCLE_NOTCH,
                FontId::proportional(25.0 * scale * icon_scale),
                fg,
            );
            if search_alpha > 0.0 {
                ui.painter().text(
                    tray_pressed_center(search.center(), self.assistant_press_levels[1]),
                    Align2::CENTER_CENTER,
                    egui_phosphor::regular::MAGNIFYING_GLASS,
                    FontId::proportional(18.0 * scale * icon_scale),
                    fg.gamma_multiply(search_alpha),
                );
            }
        } else {
            paint_assistant_tray_visual(
                ui.painter(),
                rect,
                reveal,
                scale,
                icon_scale,
                fg,
                self.assistant_press_levels,
                search_alpha,
            );
        }
    }

    fn music_button_rect(&self, desktop_rect: Rect, reveal: f32) -> Rect {
        let shelf = self.shelf_layout(desktop_rect);
        reveal_from_edge(
            shelf.music.unwrap_or(shelf.tray),
            desktop_rect,
            self.taskbar_settings.edge_position,
            reveal,
        )
    }

    fn music_panel_rect(&self, desktop_rect: Rect, tray_reveal: f32, menu_reveal: f32) -> Rect {
        let width = 336.0_f32.min((desktop_rect.width() - 32.0).max(270.0));
        let height = 196.0;
        self.system_panel_rect(desktop_rect, tray_reveal, menu_reveal, width, height)
    }

    fn tray_menu_rect(&self, desktop_rect: Rect, tray_reveal: f32, menu_reveal: f32) -> Rect {
        let (width, height) = if self.submenu_alternate_layout {
            (
                368.0_f32.min((desktop_rect.width() - 24.0).max(1.0)),
                380.0_f32.min((desktop_rect.height() - 96.0).max(1.0)),
            )
        } else {
            let width = 336.0_f32.min((desktop_rect.width() - 30.0).max(286.0));
            let extra = self.quick_settings_reveal.max(self.background_apps_reveal);
            let height = egui::lerp(304.0..=392.0, ease_out_cubic(extra));
            (width, height)
        };
        self.system_panel_rect(desktop_rect, tray_reveal, menu_reveal, width, height)
    }

    fn notification_panel_rect(
        &self,
        desktop_rect: Rect,
        tray_reveal: f32,
        menu_reveal: f32,
    ) -> Rect {
        let width = 336.0_f32.min((desktop_rect.width() - 30.0).max(286.0));
        let height = 350.0_f32.min((desktop_rect.height() - 120.0).max(230.0));
        self.system_panel_rect(desktop_rect, tray_reveal, menu_reveal, width, height)
    }

    fn date_panel_rect(&self, desktop_rect: Rect, tray_reveal: f32, menu_reveal: f32) -> Rect {
        let width = 336.0_f32.min((desktop_rect.width() - 30.0).max(286.0));
        let height = 350.0_f32.min((desktop_rect.height() - 120.0).max(260.0));
        self.system_panel_rect(desktop_rect, tray_reveal, menu_reveal, width, height)
    }

    fn wifi_panel_rect(&self, desktop_rect: Rect, tray_reveal: f32, menu_reveal: f32) -> Rect {
        let width = 336.0_f32.min((desktop_rect.width() - 30.0).max(286.0));
        let height = 318.0_f32.min((desktop_rect.height() - 120.0).max(250.0));
        self.system_panel_rect(desktop_rect, tray_reveal, menu_reveal, width, height)
    }

    fn bluetooth_panel_rect(&self, desktop_rect: Rect, tray_reveal: f32, menu_reveal: f32) -> Rect {
        let width = 336.0_f32.min((desktop_rect.width() - 30.0).max(286.0));
        let height = 318.0_f32.min((desktop_rect.height() - 120.0).max(250.0));
        self.system_panel_rect(desktop_rect, tray_reveal, menu_reveal, width, height)
    }

    fn system_panel_rect(
        &self,
        desktop_rect: Rect,
        tray_reveal: f32,
        menu_reveal: f32,
        width: f32,
        height: f32,
    ) -> Rect {
        // Place panels inside the actual free area beside the shelf. A minimum
        // size larger than that area used to push panels off small/high-DPI screens.
        let tray = self.system_tray_rect(desktop_rect, tray_reveal);
        let slide = (1.0 - ease_out_cubic(menu_reveal)) * 18.0;
        bounded_system_panel_rect(
            desktop_rect,
            tray,
            self.taskbar_settings.edge_position,
            vec2(width, height),
            slide,
        )
    }

    fn paint_system_tray(
        &mut self,
        ctx: &egui::Context,
        ui: &mut Ui,
        desktop_rect: Rect,
        reveal: f32,
        dt: f32,
        paint_surface: bool,
    ) {
        if self.taskbar_is_vertical() {
            self.paint_vertical_system_tray(ctx, ui, desktop_rect, reveal, dt, paint_surface);
            return;
        }
        let rect = self.system_tray_rect(desktop_rect, reveal);

        if self.music_available() {
            self.paint_music_system(ctx, ui, desktop_rect, reveal, dt);
        } else {
            self.music_menu_reveal = 0.0;
            self.music_button_press = 0.0;
        }

        if paint_surface {
            self.paint_system_material(
                ui.painter(),
                rect,
                self.taskbar_surface_rounding(rect),
                reveal,
                self.taskbar_settings.show_borders,
            );
        }

        let now = chrono::Local::now();
        let time_text = now.format("%I:%M %p").to_string();
        let date_text = now.format("%d / %m / %Y").to_string();
        let ink = self.material_ink(rect, reveal);
        let fg = ink.fg;
        let scale = (self.taskbar_height() / TASKBAR_HEIGHT).min(rect.width() / 220.0);

        let compact = rect.width() < 232.0 * scale;
        let arrow_center = pos2(
            rect.left() + if compact { 26.0 * scale } else { 32.0 * scale },
            rect.center().y,
        );
        let wifi_center = pos2(
            rect.left() + if compact { 64.0 * scale } else { 74.0 * scale },
            rect.center().y,
        );
        let bell_center = pos2(
            rect.right() - if compact { 27.0 * scale } else { 32.0 * scale },
            rect.center().y,
        );
        let time_x =
            (wifi_center.x + bell_center.x) * 0.5 + if compact { 3.0 * scale } else { 4.0 * scale };
        let time_center = pos2(time_x, rect.center().y);

        let arrow = self.tray_item(ui, rect, arrow_center, 0, dt);
        let wifi = self.tray_item(ui, rect, wifi_center, 1, dt);
        let time = self.tray_item(ui, rect, time_center, 2, dt);
        let bell = self.tray_item(ui, rect, bell_center, 3, dt);

        if arrow.hovered() || wifi.hovered() || time.hovered() || bell.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }

        if arrow.clicked() {
            self.tray_menu_open = !self.tray_menu_open;
            if self.tray_menu_open {
                self.music_menu_reveal = 0.0;
                self.notification_panel_open = false;
                self.date_panel_open = false;
                self.wifi_panel_open = false;
                self.bluetooth_panel_open = false;
                self.wifi_detail_ssid = None;
            } else {
                self.quick_settings_expanded = false;
                self.background_apps_expanded = false;
                self.background_apps_scroll = 0.0;
            }
        }

        if wifi.clicked() {
            self.wifi_panel_open = !self.wifi_panel_open;
            if self.wifi_panel_open {
                self.tray_menu_open = false;
                self.notification_panel_open = false;
                self.date_panel_open = false;
                self.bluetooth_panel_open = false;
                self.quick_settings_expanded = false;
                self.background_apps_expanded = false;
                self.music_menu_reveal = 0.0;
                self.last_wifi_refresh = Instant::now() - Duration::from_secs(10);
                self.wifi_scroll = 0.0;
            } else {
                self.wifi_detail_ssid = None;
            }
        }

        if time.clicked() {
            self.date_panel_open = !self.date_panel_open;
            if self.date_panel_open {
                self.tray_menu_open = false;
                self.notification_panel_open = false;
                self.wifi_panel_open = false;
                self.bluetooth_panel_open = false;
                self.wifi_detail_ssid = None;
                self.quick_settings_expanded = false;
                self.background_apps_expanded = false;
                self.music_menu_reveal = 0.0;
            }
        }

        if bell.clicked() {
            self.notification_panel_open = !self.notification_panel_open;
            if self.notification_panel_open {
                self.tray_menu_open = false;
                self.date_panel_open = false;
                self.wifi_panel_open = false;
                self.bluetooth_panel_open = false;
                self.wifi_detail_ssid = None;
                self.quick_settings_expanded = false;
                self.background_apps_expanded = false;
                self.music_menu_reveal = 0.0;
            }
        }

        if self.tray_menu_reveal > 0.0
            && !self.notification_panel_open
            && !self.date_panel_open
            && !self.wifi_panel_open
            && !self.bluetooth_panel_open
        {
            self.paint_tray_submenu(ctx, ui, desktop_rect, reveal, dt);
        }
        if self.notification_panel_reveal > 0.0
            && !self.tray_menu_open
            && !self.date_panel_open
            && !self.wifi_panel_open
            && !self.bluetooth_panel_open
        {
            self.paint_notification_panel(ctx, ui, desktop_rect, reveal);
        }
        if self.date_panel_reveal > 0.0
            && !self.tray_menu_open
            && !self.notification_panel_open
            && !self.wifi_panel_open
            && !self.bluetooth_panel_open
        {
            self.paint_date_panel(ui, desktop_rect, reveal);
        }
        if self.wifi_panel_reveal > 0.0
            && !self.tray_menu_open
            && !self.notification_panel_open
            && !self.date_panel_open
            && !self.bluetooth_panel_open
        {
            self.paint_wifi_panel(ui, desktop_rect, reveal);
        }
        if self.bluetooth_panel_reveal > 0.0
            && !self.tray_menu_open
            && !self.notification_panel_open
            && !self.date_panel_open
            && !self.wifi_panel_open
        {
            self.paint_bluetooth_panel(ui, desktop_rect, reveal);
        }

        paint_chevron_up(
            ui.painter(),
            tray_pressed_center(arrow_center, self.tray_press_levels[0]),
            fg,
        );
        self.wifi_symbol().draw(
            ui.painter(), tray_pressed_center(wifi_center, self.tray_press_levels[1]),
            20.0 * scale, fg, true,
        );
        system_icons::bell(
            ui.painter(), tray_pressed_center(bell_center, self.tray_press_levels[3]),
            21.0 * scale, fg, !self.notifications.is_empty(), self.notifications_dnd, self.last_bell,
        );

        ui.painter().text(
            tray_pressed_center(
                pos2(time_x, rect.center().y - 4.0),
                self.tray_press_levels[2],
            ),
            Align2::CENTER_BOTTOM,
            time_text,
            FontId::proportional(if compact { 10.8 * scale } else { 12.6 * scale }),
            fg,
        );
        ui.painter().text(
            tray_pressed_center(
                pos2(time_x, rect.center().y + 4.0),
                self.tray_press_levels[2],
            ),
            Align2::CENTER_TOP,
            date_text,
            FontId::proportional(if compact { 10.0 * scale } else { 11.8 * scale }),
            fg,
        );
    }

    fn paint_vertical_system_tray(
        &mut self,
        ctx: &egui::Context,
        ui: &mut Ui,
        desktop_rect: Rect,
        reveal: f32,
        dt: f32,
        paint_surface: bool,
    ) {
        let rect = self.system_tray_rect(desktop_rect, reveal);
        if paint_surface {
            self.paint_system_material(
                ui.painter(),
                rect,
                self.taskbar_surface_rounding(rect),
                reveal,
                self.taskbar_settings.show_borders,
            );
        }
        if self.music_available() {
            self.paint_music_system(ctx, ui, desktop_rect, reveal, dt);
        } else {
            self.music_menu_reveal = 0.0;
            self.music_button_press = 0.0;
        }

        let ink = self.material_ink(rect, reveal);
        let fg = ink.fg;
        let muted = ink.muted;
        let scale = (self.taskbar_height() / TASKBAR_HEIGHT).min(rect.height() / 178.0);
        let arrow_center = pos2(rect.center().x, rect.top() + rect.height() * 0.12);
        let wifi_center = pos2(rect.center().x, rect.top() + rect.height() * 0.32);
        let time_center = pos2(rect.center().x, rect.top() + rect.height() * 0.58);
        let bell_center = pos2(rect.center().x, rect.top() + rect.height() * 0.84);
        let arrow = self.vertical_tray_item(ui, rect, arrow_center, 0, dt);
        let wifi = self.vertical_tray_item(ui, rect, wifi_center, 1, dt);
        let time = self.vertical_tray_item(ui, rect, time_center, 2, dt);
        let bell = self.vertical_tray_item(ui, rect, bell_center, 3, dt);

        if arrow.hovered() || wifi.hovered() || time.hovered() || bell.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if arrow.clicked() {
            self.tray_menu_open = !self.tray_menu_open;
            if self.tray_menu_open {
                self.notification_panel_open = false;
                self.date_panel_open = false;
                self.wifi_panel_open = false;
                self.bluetooth_panel_open = false;
                self.wifi_detail_ssid = None;
            } else {
                self.quick_settings_expanded = false;
                self.background_apps_expanded = false;
                self.background_apps_scroll = 0.0;
            }
        }
        if wifi.clicked() {
            self.wifi_panel_open = !self.wifi_panel_open;
            if self.wifi_panel_open {
                self.tray_menu_open = false;
                self.notification_panel_open = false;
                self.date_panel_open = false;
                self.bluetooth_panel_open = false;
                self.quick_settings_expanded = false;
                self.background_apps_expanded = false;
                self.last_wifi_refresh = Instant::now() - Duration::from_secs(10);
                self.wifi_scroll = 0.0;
            } else {
                self.wifi_detail_ssid = None;
            }
        }
        if time.clicked() {
            self.date_panel_open = !self.date_panel_open;
            if self.date_panel_open {
                self.tray_menu_open = false;
                self.notification_panel_open = false;
                self.wifi_panel_open = false;
                self.bluetooth_panel_open = false;
                self.wifi_detail_ssid = None;
                self.quick_settings_expanded = false;
                self.background_apps_expanded = false;
            }
        }
        if bell.clicked() {
            self.notification_panel_open = !self.notification_panel_open;
            if self.notification_panel_open {
                self.tray_menu_open = false;
                self.date_panel_open = false;
                self.wifi_panel_open = false;
                self.bluetooth_panel_open = false;
                self.wifi_detail_ssid = None;
                self.quick_settings_expanded = false;
                self.background_apps_expanded = false;
            }
        }

        if self.tray_menu_reveal > 0.0
            && !self.notification_panel_open
            && !self.date_panel_open
            && !self.wifi_panel_open
            && !self.bluetooth_panel_open
        {
            self.paint_tray_submenu(ctx, ui, desktop_rect, reveal, dt);
        }
        if self.notification_panel_reveal > 0.0
            && !self.tray_menu_open
            && !self.date_panel_open
            && !self.wifi_panel_open
            && !self.bluetooth_panel_open
        {
            self.paint_notification_panel(ctx, ui, desktop_rect, reveal);
        }
        if self.date_panel_reveal > 0.0
            && !self.tray_menu_open
            && !self.notification_panel_open
            && !self.wifi_panel_open
            && !self.bluetooth_panel_open
        {
            self.paint_date_panel(ui, desktop_rect, reveal);
        }
        if self.wifi_panel_reveal > 0.0
            && !self.tray_menu_open
            && !self.notification_panel_open
            && !self.date_panel_open
            && !self.bluetooth_panel_open
        {
            self.paint_wifi_panel(ui, desktop_rect, reveal);
        }
        if self.bluetooth_panel_reveal > 0.0
            && !self.tray_menu_open
            && !self.notification_panel_open
            && !self.date_panel_open
            && !self.wifi_panel_open
        {
            self.paint_bluetooth_panel(ui, desktop_rect, reveal);
        }

        paint_chevron_up(
            ui.painter(),
            tray_pressed_center(arrow_center, self.tray_press_levels[0]),
            fg,
        );
        self.wifi_symbol().draw(
            ui.painter(), tray_pressed_center(wifi_center, self.tray_press_levels[1]),
            20.0 * scale, fg, true,
        );
        system_icons::bell(
            ui.painter(), tray_pressed_center(bell_center, self.tray_press_levels[3]),
            21.0 * scale, fg, !self.notifications.is_empty(), self.notifications_dnd, self.last_bell,
        );
        let now = chrono::Local::now();
        ui.painter().text(
            tray_pressed_center(
                time_center - vec2(0.0, 5.0 * scale),
                self.tray_press_levels[2],
            ),
            Align2::CENTER_BOTTOM,
            now.format("%H:%M").to_string(),
            FontId::proportional(10.5 * scale),
            fg,
        );
        ui.painter().text(
            tray_pressed_center(
                time_center + vec2(0.0, 5.0 * scale),
                self.tray_press_levels[2],
            ),
            Align2::CENTER_TOP,
            now.format("%d/%m").to_string(),
            FontId::proportional(9.4 * scale),
            muted,
        );
    }

    fn vertical_tray_item(
        &mut self,
        ui: &mut Ui,
        tray_rect: Rect,
        center: Pos2,
        index: usize,
        dt: f32,
    ) -> egui::Response {
        let scale = tray_rect.width() / TASKBAR_HEIGHT;
        let size = if index == 2 {
            vec2(tray_rect.width() - 8.0 * scale, 37.0 * scale)
        } else {
            Vec2::splat((tray_rect.width() - 12.0 * scale).max(18.0))
        };
        let response = ui.interact(
            Rect::from_center_size(center, size),
            ui.id().with(("system-tray-item", index)),
            Sense::click(),
        );
        animate_level(
            &mut self.tray_press_levels[index],
            if response.is_pointer_button_down_on() {
                1.0
            } else {
                0.0
            },
            dt,
            24.0,
            15.0,
        );
        response
    }

    fn tray_item(
        &mut self,
        ui: &mut Ui,
        tray_rect: Rect,
        center: Pos2,
        index: usize,
        dt: f32,
    ) -> egui::Response {
        let scale = tray_rect.height() / TASKBAR_HEIGHT;
        let size = if index == 2 {
            vec2(82.0 * scale, tray_rect.height() - 12.0 * scale)
        } else {
            vec2(25.0 * scale, tray_rect.height() - 14.0 * scale)
        };
        let rect = Rect::from_center_size(center, size);
        let response = ui.interact(
            rect,
            ui.id().with(("system-tray-item", index)),
            Sense::click(),
        );
        let target = if response.is_pointer_button_down_on() {
            1.0
        } else {
            0.0
        };
        animate_level(&mut self.tray_press_levels[index], target, dt, 24.0, 15.0);
        response
    }

    fn paint_date_panel(&self, ui: &mut Ui, desktop_rect: Rect, tray_reveal: f32) {
        let amount = ease_out_cubic(self.date_panel_reveal);
        let content_amount =
            ease_out_cubic(((self.date_panel_reveal - 0.12) / 0.88).clamp(0.0, 1.0));
        let rect = self.date_panel_rect(desktop_rect, tray_reveal, amount);
        let alpha = |value: u8| ((value as f32) * content_amount * tray_reveal) as u8;
        let palette = system_surface_palette(&self.system_appearance);
        let panel_amount = amount * tray_reveal;
        let fg = fade_system_color(palette.foreground, content_amount * tray_reveal);
        let muted = fade_system_color(palette.muted, content_amount * tray_reveal);
        let tile = fade_system_color(palette.card, content_amount * tray_reveal);
        let soft = fade_system_color(palette.soft, content_amount * tray_reveal);
        let filter = fade_system_color(palette.shell, panel_amount);
        let accent = fade_system_color(palette.accent, content_amount * tray_reveal);

        ui.painter().rect_filled(rect, Rounding::same(22.0), filter);
        ui.painter().rect_stroke(
            rect,
            Rounding::same(22.0),
            Stroke::new(1.0, fade_system_color(palette.border, panel_amount)),
        );

        let painter = ui.painter().with_clip_rect(rect.shrink(1.5));
        let inner = rect.shrink2(vec2(15.0, 14.0));
        let now = chrono::Local::now();
        let date = now.date_naive();
        let month = date.month();
        let year = date.year();
        let month_names = [
            "Enero",
            "Febrero",
            "Marzo",
            "Abril",
            "Mayo",
            "Junio",
            "Julio",
            "Agosto",
            "Septiembre",
            "Octubre",
            "Noviembre",
            "Diciembre",
        ];

        let calendar_rect =
            Rect::from_min_max(inner.min, pos2(inner.right(), inner.bottom() - 78.0));
        painter.rect_filled(calendar_rect, Rounding::same(15.0), tile);

        let header_y = calendar_rect.top() + 22.0;
        painter.text(
            pos2(calendar_rect.left() + 17.0, header_y),
            Align2::LEFT_CENTER,
            format!("{} {}", month_names[(month - 1) as usize], year),
            FontId::proportional(13.5),
            fg,
        );
        painter.text(
            pos2(calendar_rect.right() - 17.0, header_y),
            Align2::RIGHT_CENTER,
            date.format("%d / %m / %Y").to_string(),
            FontId::proportional(10.0),
            muted,
        );

        let week_top = calendar_rect.top() + 47.0;
        let grid_left = calendar_rect.left() + 14.0;
        let grid_right = calendar_rect.right() - 14.0;
        let col_w = (grid_right - grid_left) / 7.0;
        let weekdays = ["L", "M", "M", "J", "V", "S", "D"];
        for (index, label) in weekdays.into_iter().enumerate() {
            painter.text(
                pos2(grid_left + col_w * (index as f32 + 0.5), week_top),
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(9.6),
                muted,
            );
        }

        let first_day = chrono::NaiveDate::from_ymd_opt(year, month, 1).unwrap_or(date);
        let start_offset = first_day.weekday().num_days_from_monday() as i32;
        let days = days_in_month(year, month) as i32;
        let grid_top = week_top + 19.0;
        let row_h = ((calendar_rect.bottom() - grid_top - 10.0) / 6.0).max(20.0);
        for day in 1..=days {
            let index = start_offset + day - 1;
            let col = index % 7;
            let row = index / 7;
            let center = pos2(
                grid_left + col_w * (col as f32 + 0.5),
                grid_top + row_h * (row as f32 + 0.5),
            );
            let is_today = day as u32 == date.day();
            if is_today {
                painter.circle_filled(center, 10.5, accent);
            }
            painter.text(
                center,
                Align2::CENTER_CENTER,
                day.to_string(),
                FontId::proportional(10.4),
                if is_today {
                    Color32::from_rgba_unmultiplied(255, 255, 255, alpha(245))
                } else {
                    fg
                },
            );
        }

        let time_shell = Rect::from_min_max(
            pos2(inner.left(), calendar_rect.bottom() + 14.0),
            inner.right_bottom(),
        );
        painter.rect_filled(time_shell, Rounding::same(14.0), soft);
        let time_box = time_shell.shrink2(vec2(16.0, 10.0));
        painter.rect_filled(
            time_box,
            Rounding::same(11.0),
            fade_system_color(palette.shell, content_amount * tray_reveal),
        );
        painter.text(
            time_box.center(),
            Align2::CENTER_CENTER,
            now.format("%I:%M %p").to_string(),
            FontId::proportional(18.0),
            Color32::from_rgba_unmultiplied(255, 255, 255, alpha(238)),
        );
    }
}

impl DesktopApp {
    fn paint_tray_submenu(
        &mut self,
        ctx: &egui::Context,
        ui: &mut Ui,
        desktop_rect: Rect,
        tray_reveal: f32,
        _dt: f32,
    ) {
        if self.submenu_alternate_layout {
            self.paint_detailed_tray_submenu(ctx, ui, desktop_rect, tray_reveal);
            return;
        }

        let amount = ease_out_cubic(self.tray_menu_reveal) * tray_reveal;
        let rect = self.tray_menu_rect(desktop_rect, tray_reveal, self.tray_menu_reveal);
        let palette = system_surface_palette(&self.system_appearance);
        let fg = fade_system_color(palette.foreground, amount);
        let muted = fade_system_color(palette.muted, amount);
        let glass = fade_system_color(palette.shell, amount);
        let filter = fade_system_color(palette.soft, amount);
        let tile = fade_system_color(palette.card, amount);
        let accent = fade_system_color(palette.accent, amount);
        let active_fg = fade_system_color(system_accent_foreground(palette.accent), amount);

        ui.painter().rect_filled(rect, Rounding::same(22.0), glass);
        ui.painter().rect_stroke(
            rect,
            Rounding::same(22.0),
            Stroke::new(1.0, fade_system_color(palette.border, amount)),
        );

        let inner = rect.shrink2(vec2(14.0, 13.0));
        let row_gap = 10.0;
        let expanding = self.quick_settings_reveal.max(self.background_apps_reveal);
        let (content, controls) = if expanding > 0.02 {
            let controls = Rect::from_min_max(
                pos2(inner.left(), inner.bottom() - 132.0),
                pos2(inner.right(), inner.bottom()),
            );
            (
                Rect::from_min_max(inner.min, pos2(inner.right(), controls.top() - row_gap)),
                controls,
            )
        } else {
            let row_height = ((inner.height() - row_gap) * 0.5).min(138.0);
            (
                Rect::from_min_size(inner.min, vec2(inner.width(), row_height)),
                Rect::from_min_size(
                    pos2(inner.left(), inner.top() + row_height + row_gap),
                    vec2(inner.width(), row_height),
                ),
            )
        };
        let gap = 10.0;
        let block_width = (content.width() - gap) * 0.5;
        let compact_left = Rect::from_min_size(content.min, vec2(block_width, content.height()));
        let compact_right = Rect::from_min_max(
            pos2(compact_left.right() + gap, content.top()),
            content.right_bottom(),
        );
        let control_gap = 10.0;
        let (bars_card, tiles_card) = if self.submenu_alternate_layout {
            let quick_height = ((controls.height() - control_gap) * 0.43).max(48.0);
            let quick = Rect::from_min_size(
                controls.min,
                vec2(controls.width(), quick_height.min(controls.height())),
            );
            let bars = Rect::from_min_max(
                pos2(controls.left(), quick.bottom() + control_gap),
                controls.right_bottom(),
            );
            (bars, quick)
        } else {
            let control_block_width = (controls.width() - control_gap) * 0.5;
            let bars = Rect::from_min_size(
                controls.left_top(),
                vec2(control_block_width, controls.height()),
            );
            let tiles = Rect::from_min_max(
                pos2(bars.right() + control_gap, controls.top()),
                controls.right_bottom(),
            );
            (bars, tiles)
        };
        let tile_area = tiles_card.shrink2(vec2(13.0, 12.0));
        let tile_gap = 7.0;
        let (tile_size, tile_origin) = if self.submenu_alternate_layout {
            let size = ((tile_area.width() - tile_gap * 3.0) * 0.25).min(tile_area.height());
            let width = size * 4.0 + tile_gap * 3.0;
            (size, tile_area.center() - vec2(width, size) * 0.5)
        } else {
            let size =
                ((tile_area.width() - tile_gap) * 0.5).min((tile_area.height() - tile_gap) * 0.5);
            let grid = vec2(size * 2.0 + tile_gap, size * 2.0 + tile_gap);
            (size, tile_area.center() - grid * 0.5)
        };
        let classic_gap = 7.0;
        let classic_size = ((compact_left.width() - 20.0 - classic_gap) * 0.5)
            .min((compact_left.height() - 20.0 - classic_gap) * 0.5);
        let classic_origin = compact_left.center()
            - vec2(
                classic_size * 2.0 + classic_gap,
                classic_size * 2.0 + classic_gap,
            ) * 0.5;
        let quick_start = if self.submenu_alternate_layout {
            tiles_card
        } else {
            compact_left
        };
        let apps_start = if self.submenu_alternate_layout {
            compact_left
        } else {
            compact_right
        };
        let (quick_origin, quick_size, quick_gap) = if self.submenu_alternate_layout {
            (tile_origin, tile_size, tile_gap)
        } else {
            (classic_origin, classic_size, classic_gap)
        };

        let quick_q = ease_out_cubic(self.quick_settings_reveal);
        if quick_q > 0.001 {
            ui.painter().rect_filled(
                lerp_rect(quick_start, content, quick_q),
                Rounding::same(15.0),
                filter,
            );
        }
        let apps_q = ease_out_cubic(self.background_apps_reveal);
        if apps_q > 0.001 {
            ui.painter().rect_filled(
                lerp_rect(apps_start, content, apps_q),
                Rounding::same(15.0),
                filter,
            );
        }

        if !self.quick_settings_expanded
            && !self.background_apps_expanded
            && quick_q <= 0.02
            && apps_q <= 0.02
        {
            ui.painter()
                .rect_filled(compact_left, Rounding::same(14.0), filter);
            ui.painter()
                .rect_filled(compact_right, Rounding::same(14.0), filter);

            if self.submenu_alternate_layout {
                let compact_app_count = self.background_apps.len().min(3);
                let compact_row_height = 34.0;
                let compact_row_gap = 5.0;
                let compact_rows_height = compact_app_count as f32 * compact_row_height
                    + compact_app_count.saturating_sub(1) as f32 * compact_row_gap;
                let compact_rows_top = compact_left.top()
                    + (compact_left.height() - compact_rows_height).max(0.0) * 0.5;

                for index in 0..compact_app_count {
                    let row = Rect::from_min_size(
                        pos2(
                            compact_left.left() + 9.0,
                            compact_rows_top
                                + index as f32 * (compact_row_height + compact_row_gap),
                        ),
                        vec2(compact_left.width() - 18.0, compact_row_height),
                    );
                    ui.painter().rect_filled(row, Rounding::same(9.0), tile);
                    paint_background_icon(
                        ui.painter(),
                        self.background_apps.get(index),
                        Rect::from_center_size(
                            pos2(row.left() + 22.0, row.center().y),
                            Vec2::splat(23.0),
                        ),
                        amount,
                        muted,
                    );
                    if let Some(app) = self.background_apps.get(index) {
                        paint_background_app_text(ui.painter(), row, app, fg, muted);
                    }
                    let response = ui.interact(
                        row,
                        ui.id().with(("background-app-compact-v2", index)),
                        Sense::hover(),
                    );
                    if response.hovered() {
                        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                }
                if self.background_apps.is_empty() {
                    paint_system_glyph(
                        ui.painter(),
                        compact_left.center(),
                        "\u{E712}",
                        24.0,
                        muted,
                    );
                }

                let apps_response = ui.interact(
                    compact_left,
                    ui.id().with("background-apps-expand-v3"),
                    Sense::click(),
                );
                if apps_response.clicked() {
                    self.background_apps_expanded = true;
                    self.background_apps_scroll = 0.0;
                }
                if apps_response.hovered() {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }

                let connection_inner = compact_right.shrink2(vec2(9.0, 10.0));
                let connection_gap = 7.0;
                let connection_height = (connection_inner.height() - connection_gap) * 0.5;
                for index in 0..2 {
                    let connection = Rect::from_min_size(
                        pos2(
                            connection_inner.left(),
                            connection_inner.top()
                                + index as f32 * (connection_height + connection_gap),
                        ),
                        vec2(connection_inner.width(), connection_height),
                    );
                    self.radio_tile(ui, ui.painter(), connection, index, amount, true);
                }
            } else {
                for index in 0..4 {
                    let mini = Rect::from_min_size(
                        classic_origin
                            + vec2(
                                (index % 2) as f32 * (classic_size + classic_gap),
                                (index / 2) as f32 * (classic_size + classic_gap),
                            ),
                        Vec2::splat(classic_size),
                    );
                    let enabled = if index < 2 {
                        self.radio_target(index)
                    } else {
                        self.quick_toggles[index]
                    };
                    ui.painter().rect_filled(
                        mini,
                        Rounding::same(11.0),
                        if enabled { accent } else { tile },
                    );
                    self.paint_system_setting_glyph(
                        ui.painter(),
                        mini.center(),
                        index,
                        22.0,
                        if enabled { active_fg } else { fg },
                    );
                }

                let compact_app_count = self.background_apps.len().min(3);
                let compact_row_height = 34.0;
                let compact_row_gap = 5.0;
                let compact_rows_height = compact_app_count as f32 * compact_row_height
                    + compact_app_count.saturating_sub(1) as f32 * compact_row_gap;
                let compact_rows_top = compact_right.top()
                    + (compact_right.height() - compact_rows_height).max(0.0) * 0.5;
                for index in 0..compact_app_count {
                    let row = Rect::from_min_size(
                        pos2(
                            compact_right.left() + 9.0,
                            compact_rows_top
                                + index as f32 * (compact_row_height + compact_row_gap),
                        ),
                        vec2(compact_right.width() - 18.0, compact_row_height),
                    );
                    ui.painter().rect_filled(row, Rounding::same(9.0), tile);
                    paint_background_icon(
                        ui.painter(),
                        self.background_apps.get(index),
                        Rect::from_center_size(
                            pos2(row.left() + 22.0, row.center().y),
                            Vec2::splat(23.0),
                        ),
                        amount,
                        muted,
                    );
                    if let Some(app) = self.background_apps.get(index) {
                        paint_background_app_text(ui.painter(), row, app, fg, muted);
                    }
                }
                if self.background_apps.is_empty() {
                    paint_system_glyph(
                        ui.painter(),
                        compact_right.center(),
                        "\u{E712}",
                        24.0,
                        muted,
                    );
                }

                let quick_response = ui.interact(
                    compact_left,
                    ui.id().with("quick-settings-expand-v4"),
                    Sense::click(),
                );
                let apps_response = ui.interact(
                    compact_right,
                    ui.id().with("background-apps-expand-v4"),
                    Sense::click(),
                );
                if quick_response.clicked() {
                    self.quick_settings_expanded = true;
                }
                if apps_response.clicked() {
                    self.background_apps_expanded = true;
                    self.background_apps_scroll = 0.0;
                }
                if quick_response.hovered() || apps_response.hovered() {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
            }
        }

        let quick_content_q = submenu_content_amount(quick_q, self.quick_settings_expanded);
        if quick_content_q > 0.001 {
            let clip = lerp_rect(quick_start, content, quick_q).shrink(3.0);
            let painter = ui.painter().with_clip_rect(clip);
            let back =
                Rect::from_center_size(content.left_top() + vec2(22.0, 21.0), Vec2::splat(30.0));
            let response =
                ui.interact(back, ui.id().with("quick-settings-back-v2"), Sense::click());
            if response.clicked() {
                self.quick_settings_expanded = false;
            }
            if response.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            paint_system_glyph(
                &painter,
                back.center(),
                "\u{E72B}",
                18.0,
                fade_system_color(fg, quick_content_q),
            );

            let labels = [
                "Wi-Fi",
                "Bluetooth",
                "Avión",
                "Luz nocturna",
                "Accesibilidad",
                "Ahorro",
            ];
            for index in 0..6 {
                let expanded_card = expanded_quick_action_rect(content, index);
                let compact_index = index.min(3);
                let compact_offset = if self.submenu_alternate_layout {
                    vec2(compact_index as f32 * (quick_size + quick_gap), 0.0)
                } else {
                    vec2(
                        (compact_index % 2) as f32 * (quick_size + quick_gap),
                        (compact_index / 2) as f32 * (quick_size + quick_gap),
                    )
                };
                let compact_card =
                    Rect::from_min_size(quick_origin + compact_offset, Vec2::splat(quick_size));
                let mut card = lerp_rect(compact_card, expanded_card, quick_content_q);
                if index >= 4 {
                    let fade_scale = quick_content_q.clamp(0.0, 1.0);
                    card = shrink_rect_around_center(card, fade_scale);
                }
                let item_alpha = quick_content_q;
                if index < 2 {
                    self.radio_tile(ui, &painter, card, index, item_alpha * amount, false);
                    continue;
                }
                let response = ui.interact(
                    expanded_card,
                    ui.id().with(("quick-toggle-expanded-v2", index)),
                    Sense::click(),
                );
                if response.clicked() {
                    self.quick_toggles[index] = !self.quick_toggles[index];
                }
                if response.hovered() {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                let enabled = self.quick_toggles[index];
                let card_fg = fade_system_color(if enabled { active_fg } else { fg }, item_alpha);
                painter.rect_filled(
                    card,
                    Rounding::same(11.0),
                    fade_system_color(if enabled { accent } else { tile }, item_alpha),
                );
                self.paint_system_setting_glyph(
                    &painter,
                    card.center() - vec2(0.0, (card.height() * 0.12).min(9.0)),
                    index,
                    egui::lerp(22.0..=25.0, quick_content_q).min(card.height() * 0.40),
                    card_fg,
                );
                if quick_content_q > 0.35 {
                    painter.text(
                        card.center() + vec2(0.0, (card.height() * 0.28).min(23.0)),
                        Align2::CENTER_CENTER,
                        labels[index],
                        FontId::proportional(9.0),
                        card_fg,
                    );
                }
            }
        }

        let apps_content_q = submenu_content_amount(apps_q, self.background_apps_expanded);
        if apps_content_q > 0.001 {
            let clip = lerp_rect(apps_start, content, apps_q).shrink(3.0);
            let painter = ui.painter().with_clip_rect(clip);
            let back =
                Rect::from_center_size(content.left_top() + vec2(22.0, 21.0), Vec2::splat(30.0));
            let response = ui.interact(
                back,
                ui.id().with("background-apps-back-v2"),
                Sense::click(),
            );
            if response.clicked() {
                self.background_apps_expanded = false;
            }
            if response.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            paint_system_glyph(
                &painter,
                back.center(),
                "\u{E72B}",
                18.0,
                fade_system_color(fg, apps_content_q),
            );

            let list_view = Rect::from_min_max(
                content.min + vec2(18.0, 52.0),
                content.right_bottom() - vec2(18.0, 9.0),
            );
            let row_height = 44.0;
            let row_gap = 8.0;
            let row_step = row_height + row_gap;
            let list_view = whole_row_list_viewport(list_view, row_height, row_gap);
            let list_height =
                system_list_content_height(self.background_apps.len(), row_height, row_gap);
            let max_scroll = (list_height - list_view.height()).max(0.0);
            if ctx
                .pointer_latest_pos()
                .is_some_and(|pos| list_view.contains(pos))
            {
                let scroll_y = ctx.input(|input| input.smooth_scroll_delta.y);
                self.background_apps_scroll =
                    (self.background_apps_scroll - scroll_y).clamp(0.0, max_scroll);
            } else {
                self.background_apps_scroll = self.background_apps_scroll.clamp(0.0, max_scroll);
            }
            let list_painter = painter.with_clip_rect(list_view);
            for index in 0..self.background_apps.len() {
                let expanded_row = Rect::from_min_size(
                    pos2(
                        list_view.left(),
                        list_view.top() + index as f32 * row_step - self.background_apps_scroll,
                    ),
                    vec2(
                        list_view.width() - if max_scroll > 0.0 { 7.0 } else { 0.0 },
                        row_height,
                    ),
                );
                if !expanded_row.intersects(list_view) && apps_content_q > 0.25 {
                    continue;
                }
                let response = ui.interact(
                    expanded_row.intersect(list_view),
                    ui.id().with(("background-app-expanded-v2", index)),
                    Sense::click(),
                );
                if response.clicked() {
                    if let Some(app) = self.background_apps.get(index) {
                        platform::activate_process(&app.process_name);
                    }
                }
                if response.hovered() {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                let compact_index = index.min(2);
                let compact_app_count = self.background_apps.len().min(3);
                let compact_row_height = 34.0;
                let compact_row_gap = 5.0;
                let compact_rows_height = compact_app_count as f32 * compact_row_height
                    + compact_app_count.saturating_sub(1) as f32 * compact_row_gap;
                let compact_rows_top =
                    apps_start.top() + (apps_start.height() - compact_rows_height).max(0.0) * 0.5;
                let compact_row = Rect::from_min_size(
                    pos2(
                        apps_start.left() + 9.0,
                        compact_rows_top
                            + compact_index as f32 * (compact_row_height + compact_row_gap),
                    ),
                    vec2(apps_start.width() - 18.0, compact_row_height),
                );
                let mut row = lerp_rect(compact_row, expanded_row, apps_content_q);
                if index >= 3 {
                    row = shrink_rect_around_center(row, apps_content_q);
                }
                if row.width() <= 1.0 || row.height() <= 1.0 {
                    continue;
                }
                let item_alpha = apps_content_q;
                list_painter.rect_filled(
                    row,
                    Rounding::same(11.0),
                    fade_system_color(tile, item_alpha),
                );
                paint_background_icon(
                    &list_painter,
                    self.background_apps.get(index),
                    Rect::from_center_size(
                        pos2(
                            row.left() + egui::lerp(23.0..=31.0, apps_content_q),
                            row.center().y,
                        ),
                        Vec2::splat(egui::lerp(25.0..=34.0, apps_content_q)),
                    ),
                    amount * item_alpha,
                    fade_system_color(muted, item_alpha),
                );
                if let Some(app) = self.background_apps.get(index) {
                    paint_background_app_text(
                        &list_painter,
                        row,
                        app,
                        fade_system_color(fg, item_alpha),
                        fade_system_color(muted, item_alpha),
                    );
                }
            }
            if max_scroll > 0.0 {
                let track = Rect::from_min_max(
                    pos2(list_view.right() - 3.0, list_view.top()),
                    pos2(list_view.right(), list_view.bottom()),
                );
                painter.rect_filled(track, Rounding::same(2.0), fade_system_color(muted, 0.18));
                let thumb_height =
                    (list_view.height() * list_view.height() / list_height).max(22.0);
                let thumb_y = list_view.top()
                    + (list_view.height() - thumb_height)
                        * (self.background_apps_scroll / max_scroll);
                painter.rect_filled(
                    Rect::from_min_size(
                        pos2(track.left(), thumb_y),
                        vec2(track.width(), thumb_height),
                    ),
                    Rounding::same(2.0),
                    fade_system_color(muted, 0.65),
                );
            }
        }

        ui.painter()
            .rect_filled(bars_card, Rounding::same(15.0), filter);
        ui.painter()
            .rect_filled(tiles_card, Rounding::same(15.0), filter);

        if self.submenu_alternate_layout {
            let control_inner = bars_card.shrink2(vec2(14.0, 13.0));
            let slider_gap = 12.0;
            let slider_row_height = (control_inner.height() - slider_gap) * 0.5;
            let brightness_row = Rect::from_min_size(
                control_inner.min,
                vec2(control_inner.width(), slider_row_height),
            );
            let volume_row = Rect::from_min_max(
                pos2(control_inner.left(), brightness_row.bottom() + slider_gap),
                control_inner.right_bottom(),
            );
            let brightness_rect = Rect::from_min_max(
                brightness_row.left_center() + vec2(30.0, -10.0),
                brightness_row.right_center() + vec2(-4.0, 10.0),
            );
            let volume_rect = Rect::from_min_max(
                volume_row.left_center() + vec2(30.0, -10.0),
                volume_row.right_center() + vec2(-4.0, 10.0),
            );
            if let Some(value) = paint_system_slider(
                ui,
                ui.id().with("brightness-horizontal-slider-v3"),
                brightness_rect,
                self.brightness,
                amount,
            ) {
                self.brightness = value;
                if ctx.input(|input| input.pointer.any_released()) {
                    platform::set_brightness(value);
                }
            }
            if let Some(value) = paint_system_slider(
                ui,
                ui.id().with("volume-horizontal-slider-v3"),
                volume_rect,
                self.volume,
                amount,
            ) {
                self.volume = value;
                if ctx.input(|input| input.pointer.any_released()) {
                    platform::set_volume(value);
                }
            }
            use egui_phosphor::regular as icons;
            paint_phosphor_glyph(
                ui.painter(),
                brightness_row.left_center() + vec2(10.0, 0.0),
                icons::SUN,
                18.0,
                fg,
            );
            paint_phosphor_glyph(
                ui.painter(),
                volume_row.left_center() + vec2(10.0, 0.0),
                icons::SPEAKER_HIGH,
                18.0,
                fg,
            );
        } else {
            use egui_phosphor::regular as icons;
            let control_inner = bars_card.shrink2(vec2(14.0, 11.0));
            let slider_h = control_inner.height() - 23.0;
            let half_w = control_inner.width() * 0.5;
            let bar_w = 44.0_f32.min(half_w - 8.0);
            let brightness_rect = Rect::from_center_size(
                pos2(
                    control_inner.left() + half_w * 0.5,
                    control_inner.top() + slider_h * 0.5,
                ),
                vec2(bar_w, slider_h),
            );
            let volume_rect = Rect::from_center_size(
                pos2(
                    control_inner.left() + half_w * 1.5,
                    control_inner.top() + slider_h * 0.5,
                ),
                vec2(bar_w, slider_h),
            );
            if let Some(value) = paint_vertical_system_slider(
                ui,
                ui.id().with("brightness-vertical-slider-v4"),
                brightness_rect,
                self.brightness,
                amount,
            ) {
                self.brightness = value;
                if ctx.input(|input| input.pointer.any_released()) {
                    platform::set_brightness(value);
                }
            }
            if let Some(value) = paint_vertical_system_slider(
                ui,
                ui.id().with("volume-vertical-slider-v4"),
                volume_rect,
                self.volume,
                amount,
            ) {
                self.volume = value;
                if ctx.input(|input| input.pointer.any_released()) {
                    platform::set_volume(value);
                }
            }
            paint_phosphor_glyph(
                ui.painter(),
                pos2(brightness_rect.center().x, control_inner.bottom() - 4.0),
                icons::SUN,
                18.0,
                fg,
            );
            paint_phosphor_glyph(
                ui.painter(),
                pos2(volume_rect.center().x, control_inner.bottom() - 4.0),
                icons::SPEAKER_HIGH,
                18.0,
                fg,
            );
        }

        use egui_phosphor::regular as icons;
        for index in 0..4 {
            let offset = if self.submenu_alternate_layout {
                vec2(index as f32 * (tile_size + tile_gap), 0.0)
            } else {
                vec2(
                    (index % 2) as f32 * (tile_size + tile_gap),
                    (index / 2) as f32 * (tile_size + tile_gap),
                )
            };
            let tile_rect = Rect::from_min_size(tile_origin + offset, Vec2::splat(tile_size));
            if index == 0 {
                let response = ui.interact(
                    tile_rect,
                    ui.id().with("quick-location"),
                    Sense::click(),
                );
                if response.clicked() {
                    self.quick_toggles[6] = !self.quick_toggles[6];
                }
                if response.hovered() {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
            }
            let active = index == 0 && self.quick_toggles[6];
            ui.painter().rect_filled(
                tile_rect,
                Rounding::same(9.0),
                if active { accent } else { tile },
            );
            match index {
                0 => system_icons::Toggle::Location.draw(
                    ui.painter(),
                    tile_rect.center(),
                    25.0,
                    if active { active_fg } else { fg },
                    active,
                ),
                1 => paint_phosphor_glyph(
                    ui.painter(),
                    tile_rect.center(),
                    icons::SHIELD_CHECK,
                    25.0,
                    fg,
                ),
                2 => self.battery.draw(ui.painter(), tile_rect.center(), 29.0, fg),
                _ => {
                    ui.painter().text(
                        tile_rect.center(),
                        Align2::CENTER_CENTER,
                        "ES",
                        FontId::proportional(13.0),
                        fg,
                    );
                }
            }
        }
        if self.submenu_alternate_layout
            && !self.quick_settings_expanded
            && !self.background_apps_expanded
            && quick_q <= 0.02
            && apps_q <= 0.02
        {
            let response = ui.interact(
                tiles_card,
                ui.id().with("quick-settings-expand-v3"),
                Sense::click(),
            );
            if response.clicked() {
                self.quick_settings_expanded = true;
            }
            if response.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
        }
    }

    fn paint_detailed_tray_submenu(
        &mut self,
        ctx: &egui::Context,
        ui: &mut Ui,
        desktop_rect: Rect,
        tray_reveal: f32,
    ) {
        let amount = ease_out_cubic(self.tray_menu_reveal) * tray_reveal;
        let rect = self.tray_menu_rect(desktop_rect, tray_reveal, self.tray_menu_reveal);
        let palette = system_surface_palette(&self.system_appearance);
        let shell = fade_system_color(palette.shell, amount);
        let border = fade_system_color(palette.border, amount);

        ui.painter().rect_filled(rect, Rounding::same(24.0), shell);
        ui.painter()
            .rect_stroke(rect, Rounding::same(24.0), Stroke::new(1.0, border));

        let inner = rect.shrink2(vec2(12.0, 11.0));
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(inner)
                .id_salt("detailed-submenu-ui"),
            |ui| {
                ui.set_clip_rect(ui.clip_rect().intersect(inner));
                #[allow(unused_mut)]
                let mut scroll = egui::ScrollArea::vertical()
                    .id_salt("detailed-submenu-viewport")
                    .auto_shrink([false, false])
                    .scroll_bar_visibility(
                        egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded,
                    )
                    .max_height(inner.height());
                #[cfg(debug_assertions)]
                if std::env::args().any(|arg| arg == "--mbs-review=system")
                    && std::env::args().any(|arg| arg == "--mbs-review-scroll-bottom")
                {
                    let id = ui.id().with("review-detailed-scroll-positioned");
                    if !ctx.data(|data| data.get_temp::<bool>(id)).unwrap_or(false) {
                        scroll = scroll.vertical_scroll_offset(10_000.0);
                        ctx.data_mut(|data| data.insert_temp(id, true));
                    }
                }
                scroll.show(ui, |ui| {
                    let width = ui.available_width();
                    let browsing = self.background_apps_reveal > 0.01
                        || self.detailed_connectivity_reveal > 0.01;
                    let height = if browsing {
                        inner.height()
                    } else {
                        detailed_submenu_content_height(width, inner.height())
                    };
                    let (content, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
                    self.paint_detailed_tray_content(ctx, ui, content, amount);
                });
            },
        );
    }

    fn paint_detailed_tray_content(
        &mut self,
        ctx: &egui::Context,
        ui: &mut Ui,
        inner: Rect,
        amount: f32,
    ) {
        use egui_phosphor::regular as icons;
        let palette = system_surface_palette(&self.system_appearance);
        let fg = fade_system_color(palette.foreground, amount);
        let muted = fade_system_color(palette.muted, amount);
        let card = fade_system_color(palette.soft, amount);
        let item = fade_system_color(palette.card, amount);
        let accent = fade_system_color(palette.accent, amount);
        let border = fade_system_color(palette.border, amount);
        let layout = detailed_submenu_layout(inner);
        let battery_percent = self
            .battery.percent
            .map(|value| format!("{value}%"))
            .unwrap_or_else(|| "--%".to_owned());
        self.battery.draw(
            ui.painter(), layout.battery.right_center() - vec2(43.0, 0.0), 21.0, fg,
        );
        ui.painter().text(
            layout.battery.right_center() - vec2(4.0, 0.0),
            Align2::RIGHT_CENTER,
            battery_percent,
            FontId::proportional(10.0),
            muted,
        );

        // Glass reveals the wallpaper, never controls from a different page.
        // Decide the page before registering any overview interactions or shapes,
        // including the first/last frames of its expanding-card transition.
        let page = detailed_submenu_page(
            self.background_apps_expanded,
            self.background_apps_reveal,
            self.detailed_connectivity_expanded.is_some(),
            self.detailed_connectivity_reveal,
        );
        let apps_q = ease_out_cubic(self.background_apps_reveal);
        if page == DetailedSubmenuPage::BackgroundApps {
            let expanded = lerp_rect(layout.apps, layout.content, apps_q);
            ui.painter()
                .rect_filled(expanded, Rounding::same(17.0), card);
            ui.painter()
                .rect_stroke(expanded, Rounding::same(17.0), Stroke::new(1.0, border));
            let clip = expanded.shrink(3.0);
            let painter = ui.painter().with_clip_rect(clip);
            let back =
                Rect::from_center_size(expanded.left_top() + vec2(23.0, 22.0), Vec2::splat(31.0));
            let back_response = ui.interact(
                back,
                ui.id().with("detailed-background-apps-back"),
                Sense::click(),
            );
            if back_response.clicked() {
                self.background_apps_expanded = false;
            }
            if back_response.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            paint_phosphor_glyph(&painter, back.center(), icons::ARROW_LEFT, 18.0, fg);

            let list = Rect::from_min_max(
                expanded.left_top() + vec2(13.0, 45.0),
                expanded.right_bottom() - vec2(13.0, 11.0),
            );
            let row_height = 43.0;
            let row_gap = 7.0;
            let row_step = row_height + row_gap;
            let list = whole_row_list_viewport(list, row_height, row_gap);
            let list_height =
                system_list_content_height(self.background_apps.len(), row_height, row_gap);
            let max_scroll = (list_height - list.height()).max(0.0);
            if ctx
                .pointer_latest_pos()
                .is_some_and(|pos| list.contains(pos))
            {
                let scroll_y = ctx.input(|input| input.raw_scroll_delta.y);
                self.background_apps_scroll =
                    (self.background_apps_scroll - scroll_y).clamp(0.0, max_scroll);
            } else {
                self.background_apps_scroll = self.background_apps_scroll.clamp(0.0, max_scroll);
            }
            let list_painter = painter.with_clip_rect(list);
            for index in 0..self.background_apps.len() {
                let row = Rect::from_min_size(
                    pos2(
                        list.left(),
                        list.top() + index as f32 * row_step - self.background_apps_scroll,
                    ),
                    vec2(
                        list.width() - if max_scroll > 0.0 { 12.0 } else { 0.0 },
                        row_height,
                    ),
                );
                if !row.intersects(list) {
                    continue;
                }
                list_painter.rect_filled(row, Rounding::same(11.0), item);
                paint_background_icon(
                    &list_painter,
                    self.background_apps.get(index),
                    Rect::from_center_size(
                        pos2(row.left() + 24.0, row.center().y),
                        Vec2::splat(28.0),
                    ),
                    amount,
                    muted,
                );
                if let Some(app) = self.background_apps.get(index) {
                    paint_detailed_background_text(&list_painter, row, app, fg, muted);
                }
                let response = ui.interact(
                    row.intersect(list),
                    ui.id().with(("detailed-background-app", index)),
                    Sense::click(),
                );
                if response.clicked() {
                    if let Some(app) = self.background_apps.get(index) {
                        platform::activate_process(&app.process_name);
                    }
                }
                if response.hovered() {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
            }
            paint_vertical_list_scrollbar(
                ui,
                ui.id().with("detailed-background-apps-scrollbar"),
                list,
                list_height,
                &mut self.background_apps_scroll,
                muted,
            );
            return;
        }

        let connectivity_q = ease_out_cubic(self.detailed_connectivity_reveal);
        if page == DetailedSubmenuPage::Connectivity {
            let expanded = lerp_rect(layout.connectivity, layout.content, connectivity_q);
            ui.painter()
                .rect_filled(expanded, Rounding::same(17.0), card);
            ui.painter()
                .rect_stroke(expanded, Rounding::same(17.0), Stroke::new(1.0, border));
            let clip = expanded.shrink(3.0);
            let painter = ui.painter().with_clip_rect(clip);
            let back =
                Rect::from_center_size(expanded.left_top() + vec2(23.0, 22.0), Vec2::splat(31.0));
            let back_response = ui.interact(
                back,
                ui.id().with("detailed-connectivity-back"),
                Sense::click(),
            );
            if back_response.clicked() {
                self.detailed_connectivity_expanded = None;
            }
            if back_response.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            paint_phosphor_glyph(&painter, back.center(), icons::ARROW_LEFT, 18.0, fg);

            if connectivity_q > 0.18 {
                if self.detailed_connectivity_page == 1 {
                    self.paint_detailed_bluetooth_content(
                        ctx, ui, expanded, amount, fg, muted, item,
                    );
                } else {
                    self.paint_detailed_wifi_content(ctx, ui, expanded, amount, fg, muted, item);
                }
            }
            return;
        }

        for section in [
            layout.apps,
            layout.connectivity,
            layout.actions,
            layout.sliders,
        ] {
            ui.painter()
                .rect_filled(section, Rounding::same(17.0), card);
            ui.painter()
                .rect_stroke(section, Rounding::same(17.0), Stroke::new(1.0, border));
        }

        let apps_inner = layout.apps.shrink2(vec2(8.0, 8.0));
        let app_gap = 6.0;
        let app_height = ((apps_inner.height() - app_gap) * 0.5).max(31.0);
        for index in 0..self.background_apps.len().min(2) {
            let row = Rect::from_min_size(
                pos2(
                    apps_inner.left(),
                    apps_inner.top() + index as f32 * (app_height + app_gap),
                ),
                vec2(apps_inner.width(), app_height),
            );
            ui.painter().rect_filled(row, Rounding::same(11.0), item);
            paint_background_icon(
                ui.painter(),
                self.background_apps.get(index),
                Rect::from_center_size(pos2(row.left() + 21.0, row.center().y), Vec2::splat(25.0)),
                amount,
                muted,
            );
            if let Some(app) = self.background_apps.get(index) {
                paint_detailed_background_text(ui.painter(), row, app, fg, muted);
            }
        }
        if self.background_apps.is_empty() {
            ui.painter().text(
                apps_inner.center(),
                Align2::CENTER_CENTER,
                "Sin apps activas",
                FontId::proportional(10.0),
                muted,
            );
        }

        let apps_response = ui.interact(
            layout.apps,
            ui.id().with("detailed-background-apps-expand"),
            Sense::click(),
        );
        if apps_response.clicked() {
            self.background_apps_expanded = true;
            self.background_apps_scroll = 0.0;
        }
        if apps_response.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }

        let connection_inner = layout.connectivity.shrink2(vec2(10.0, 10.0));
        let connection_gap = 8.0;
        let connection_height = (connection_inner.height() - connection_gap) * 0.5;
        for index in 0..2 {
            let connection = Rect::from_min_size(
                pos2(
                    connection_inner.left(),
                    connection_inner.top() + index as f32 * (connection_height + connection_gap),
                ),
                vec2(connection_inner.width(), connection_height),
            );
            self.radio_tile(ui, ui.painter(), connection, index, amount, true);
        }

        paint_detailed_quick_actions(
            ctx,
            ui,
            layout,
            amount,
            fg,
            item,
            accent,
            &mut self.quick_toggles[2..],
        );

        let slider_inner = layout.sliders.shrink2(vec2(15.0, 11.0));
        let slider_gap = 9.0;
        let slider_height = (slider_inner.height() - slider_gap) * 0.5;
        for index in 0..2 {
            let row = Rect::from_min_size(
                pos2(
                    slider_inner.left(),
                    slider_inner.top() + index as f32 * (slider_height + slider_gap),
                ),
                vec2(slider_inner.width(), slider_height),
            );
            let slider_rect = Rect::from_center_size(
                row.center() + vec2(15.0, 0.0),
                vec2((row.width() - 52.0).max(30.0), row.height().min(30.0)),
            );
            let current = if index == 0 {
                self.brightness
            } else {
                self.volume
            };
            if let Some(value) = paint_horizontal_system_slider(
                ui,
                ui.id().with(("detailed-system-slider", index)),
                slider_rect,
                current,
                amount,
            ) {
                if index == 0 {
                    self.brightness = value;
                    if ctx.input(|input| input.pointer.any_released()) {
                        platform::set_brightness(value);
                    }
                } else {
                    self.volume = value;
                    if ctx.input(|input| input.pointer.any_released()) {
                        platform::set_volume(value);
                    }
                }
            }
            paint_phosphor_glyph(
                ui.painter(),
                row.left_center() + vec2(11.0, 0.0),
                if index == 0 {
                    icons::SUN
                } else {
                    icons::SPEAKER_HIGH
                },
                18.0,
                fg,
            );
        }
    }

    fn paint_detailed_wifi_content(
        &mut self,
        ctx: &egui::Context,
        ui: &mut Ui,
        rect: Rect,
        amount: f32,
        fg: Color32,
        muted: Color32,
        item: Color32,
    ) {
        let selected = fade_system_color(
            connected_network_card_fill(system_surface_palette(&self.system_appearance)),
            amount,
        );
        let painter = ui.painter().with_clip_rect(rect.shrink(3.0));
        painter.text(
            rect.left_top() + vec2(45.0, 22.0),
            Align2::LEFT_CENTER,
            self.radio_caption(0),
            FontId::proportional(15.0),
            fg,
        );
        self.radio_switch(ui, &painter, rect.right_top() + vec2(-33.0, 22.0), 0, amount);

        let list = Rect::from_min_max(
            rect.left_top() + vec2(12.0, 44.0),
            rect.right_bottom() - vec2(12.0, 11.0),
        );
        let row_height = 49.0;
        let row_gap = 7.0;
        let row_step = row_height + row_gap;
        let list = whole_row_list_viewport(list, row_height, row_gap);
        let list_height = system_list_content_height(self.wifi_networks.len(), row_height, row_gap);
        let max_scroll = (list_height - list.height()).max(0.0);
        if ctx
            .pointer_latest_pos()
            .is_some_and(|pos| list.contains(pos))
        {
            let scroll_y = ctx.input(|input| input.smooth_scroll_delta.y);
            self.wifi_scroll = (self.wifi_scroll - scroll_y).clamp(0.0, max_scroll);
        } else {
            self.wifi_scroll = self.wifi_scroll.clamp(0.0, max_scroll);
        }
        let list_painter = painter.with_clip_rect(list);
        if self.wifi_networks.is_empty() {
            self.paint_empty_connections(&list_painter, list, 0, muted);
            return;
        }

        let row_width = list.width() - if max_scroll > 0.0 { 12.0 } else { 0.0 };
        for index in 0..self.wifi_networks.len() {
            let network = self.wifi_networks[index].clone();
            let row = Rect::from_min_size(
                pos2(
                    list.left(),
                    list.top() + index as f32 * row_step - self.wifi_scroll,
                ),
                vec2(row_width, row_height),
            );
            if !row.intersects(list) {
                continue;
            }
            let action = network.action_label();
            let action_width = if network.connected {
                78.0
            } else if network.saved {
                63.0
            } else {
                114.0
            };
            // A click on the connected SSID must not drop the connection by accident.
            let mut target = row.intersect(list);
            if network.connected {
                target.min.x = (row.right() - action_width).max(target.left());
            }
            let response = ui.interact(
                target,
                ui.id().with(("detailed-wifi-network", &network.ssid, network.connected)),
                Sense::click(),
            );
            if response.clicked() {
                self.use_network(ctx, &network);
            }
            if response.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            list_painter.rect_filled(
                row,
                Rounding::same(12.0),
                if network.connected { selected } else { item },
            );
            system_icons::Wifi::signal(network.signal).draw(
                &list_painter, row.left_center() + vec2(24.0, 0.0), 21.0, fg, false,
            );
            paint_connectivity_label(
                &list_painter, row.left_center() + vec2(48.0, -7.0),
                row.width() - 55.0 - action_width, &network.ssid, 11.5, fg,
            );
            list_painter.text(
                row.left_center() + vec2(48.0, 9.0),
                Align2::LEFT_CENTER,
                if network.connected && matches!(self.wifi_icon, system_icons::Wifi::NoInternet(_)) {
                    format!("Sin Internet · {}%", network.signal)
                } else if network.connected {
                    format!("Conectado - {}%", network.signal)
                } else if network.security.trim().is_empty() {
                    format!("Disponible - {}%", network.signal)
                } else {
                    format!("{} - {}%", network.security, network.signal)
                },
                FontId::proportional(8.8),
                muted,
            );
            list_painter.text(
                row.right_center() - vec2(12.0, 0.0),
                Align2::RIGHT_CENTER,
                action,
                FontId::proportional(9.8),
                if response.hovered() { muted } else { fg },
            );
        }
        paint_vertical_list_scrollbar(
            ui,
            ui.id().with("detailed-wifi-scrollbar"),
            list,
            list_height,
            &mut self.wifi_scroll,
            muted,
        );
    }

    fn paint_detailed_bluetooth_content(
        &mut self,
        ctx: &egui::Context,
        ui: &mut Ui,
        rect: Rect,
        amount: f32,
        fg: Color32,
        muted: Color32,
        item: Color32,
    ) {
        use egui_phosphor::regular as icons;

        let painter = ui.painter().with_clip_rect(rect.shrink(3.0));
        painter.text(
            rect.left_top() + vec2(45.0, 22.0),
            Align2::LEFT_CENTER,
            self.radio_caption(1),
            FontId::proportional(15.0),
            fg,
        );
        self.radio_switch(ui, &painter, rect.right_top() + vec2(-33.0, 22.0), 1, amount);

        let list = Rect::from_min_max(
            rect.left_top() + vec2(12.0, 44.0),
            rect.right_bottom() - vec2(12.0, 11.0),
        );
        let row_height = 49.0;
        let row_gap = 7.0;
        let row_step = row_height + row_gap;
        let list = whole_row_list_viewport(list, row_height, row_gap);
        let list_height =
            system_list_content_height(self.bluetooth_devices.len(), row_height, row_gap);
        let max_scroll = (list_height - list.height()).max(0.0);
        if ctx
            .pointer_latest_pos()
            .is_some_and(|pos| list.contains(pos))
        {
            let scroll_y = ctx.input(|input| input.smooth_scroll_delta.y);
            self.bluetooth_scroll = (self.bluetooth_scroll - scroll_y).clamp(0.0, max_scroll);
        } else {
            self.bluetooth_scroll = self.bluetooth_scroll.clamp(0.0, max_scroll);
        }
        let list_painter = painter.with_clip_rect(list);
        if self.bluetooth_devices.is_empty() {
            self.paint_empty_connections(&list_painter, list, 1, muted);
            return;
        }

        for index in 0..self.bluetooth_devices.len() {
            let device = self.bluetooth_devices[index].clone();
            let row = Rect::from_min_size(
                pos2(
                    list.left(),
                    list.top() + index as f32 * row_step - self.bluetooth_scroll,
                ),
                vec2(
                    list.width() - if max_scroll > 0.0 { 12.0 } else { 0.0 },
                    row_height,
                ),
            );
            if !row.intersects(list) {
                continue;
            }
            let response = ui.interact(
                row.intersect(list),
                ui.id().with(("detailed-bluetooth-device", &device.id)),
                Sense::click(),
            );
            if response.clicked() {
                self.use_bluetooth_device(ctx, &device);
            }
            if response.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            list_painter.rect_filled(row, Rounding::same(12.0), item);
            paint_phosphor_glyph(
                &list_painter,
                row.left_center() + vec2(24.0, 0.0),
                bluetooth_device_glyph(device.kind),
                20.0,
                fg,
            );
            paint_connectivity_label(
                &list_painter, row.left_center() + vec2(48.0, -7.0),
                row.width() - 76.0, &device.name, 11.5, fg,
            );
            list_painter.text(
                row.left_center() + vec2(48.0, 9.0),
                Align2::LEFT_CENTER,
                device.status(),
                FontId::proportional(8.8),
                muted,
            );
            paint_phosphor_glyph(
                &list_painter,
                row.right_center() - vec2(15.0, 0.0),
                icons::CARET_RIGHT,
                12.0,
                muted,
            );
        }
        paint_vertical_list_scrollbar(
            ui,
            ui.id().with("detailed-bluetooth-scrollbar"),
            list,
            list_height,
            &mut self.bluetooth_scroll,
            muted,
        );
    }

    #[allow(dead_code)]
    fn paint_tray_submenu_previous(
        &mut self,
        ctx: &egui::Context,
        ui: &mut Ui,
        desktop_rect: Rect,
        tray_reveal: f32,
        _dt: f32,
    ) {
        let amount = ease_out_cubic(self.tray_menu_reveal) * tray_reveal;
        let rect = self.tray_menu_rect(desktop_rect, tray_reveal, self.tray_menu_reveal);
        let alpha = |value: u8| ((value as f32) * amount) as u8;
        let fg = Color32::from_rgba_unmultiplied(20, 23, 31, alpha(232));
        let muted = Color32::from_rgba_unmultiplied(35, 41, 54, alpha(145));
        let glass = Color32::from_rgba_unmultiplied(150, 158, 170, alpha(4));
        let filter = Color32::from_rgba_unmultiplied(42, 53, 72, alpha(112));
        let tile = Color32::from_rgba_unmultiplied(229, 235, 246, alpha(96));
        let active = Color32::from_rgba_unmultiplied(110, 142, 226, alpha(178));

        ui.painter().rect_filled(rect, Rounding::same(22.0), glass);

        let inner = rect.shrink2(vec2(14.0, 13.0));
        let expand_amount =
            ease_out_cubic(self.quick_settings_reveal.max(self.background_apps_reveal));
        let content = Rect::from_min_max(inner.min, pos2(inner.right(), rect.bottom() - 72.0));
        ui.painter()
            .rect_filled(content, Rounding::same(15.0), filter);

        let compact_alpha = (1.0 - expand_amount).clamp(0.0, 1.0);
        if compact_alpha > 0.01 {
            let gap = 10.0;
            let block_width = (content.width() - gap) * 0.5;
            let left = Rect::from_min_size(content.min, vec2(block_width, content.height()));
            let right = Rect::from_min_max(
                pos2(left.right() + gap, content.top()),
                content.right_bottom(),
            );
            let compact_tile =
                Color32::from_rgba_unmultiplied(229, 235, 246, alpha((92.0 * compact_alpha) as u8));
            ui.painter()
                .rect_filled(left, Rounding::same(12.0), compact_tile);
            ui.painter()
                .rect_filled(right, Rounding::same(12.0), compact_tile);

            let left_response =
                ui.interact(left, ui.id().with("quick-settings-expand"), Sense::click());
            let right_response = ui.interact(
                right,
                ui.id().with("background-apps-expand"),
                Sense::click(),
            );
            if left_response.clicked() {
                self.quick_settings_expanded = true;
                self.background_apps_expanded = false;
            }
            if right_response.clicked() {
                self.background_apps_expanded = true;
                self.quick_settings_expanded = false;
            }
            if left_response.hovered() || right_response.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }

            for index in 0..4 {
                let col = index % 2;
                let row = index / 2;
                let center = pos2(
                    left.left() + left.width() * (0.28 + col as f32 * 0.44),
                    left.top() + left.height() * (0.28 + row as f32 * 0.44),
                );
                self.paint_system_setting_glyph(
                    ui.painter(),
                    center,
                    index,
                    21.0,
                    Color32::from_rgba_unmultiplied(
                        20,
                        23,
                        31,
                        alpha((235.0 * compact_alpha) as u8),
                    ),
                );
            }

            let visible = self.background_apps.len().min(4);
            for index in 0..visible {
                let col = index % 2;
                let row = index / 2;
                let icon_rect = Rect::from_center_size(
                    pos2(
                        right.left() + right.width() * (0.28 + col as f32 * 0.44),
                        right.top() + right.height() * (0.28 + row as f32 * 0.44),
                    ),
                    Vec2::splat(29.0),
                );
                paint_background_icon(
                    ui.painter(),
                    self.background_apps.get(index),
                    icon_rect,
                    amount * compact_alpha,
                    muted,
                );
            }
            if visible == 0 {
                paint_system_glyph(ui.painter(), right.center(), "\u{E712}", 25.0, muted);
            }
        }

        if self.quick_settings_reveal > 0.01 {
            let q = ease_out_cubic(self.quick_settings_reveal);
            let expanded = content.translate(vec2((1.0 - q) * -54.0, 0.0));
            let back =
                Rect::from_center_size(expanded.left_top() + vec2(22.0, 21.0), Vec2::splat(30.0));
            let response = ui.interact(back, ui.id().with("quick-settings-back"), Sense::click());
            if response.clicked() {
                self.quick_settings_expanded = false;
            }
            if response.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            paint_system_glyph(ui.painter(), back.center(), "\u{E72B}", 18.0, fg);

            let labels = [
                "Wi-Fi",
                "Bluetooth",
                "Avión",
                "Nocturna",
                "Acceso",
                "Ahorro",
            ];
            let gap = 8.0;
            let tile_width = (expanded.width() - 20.0 - gap * 2.0) / 3.0;
            let tile_height = 66.0;
            for index in 0..6 {
                let col = index % 3;
                let row = index / 3;
                let tile_rect = Rect::from_min_size(
                    pos2(
                        expanded.left() + 10.0 + col as f32 * (tile_width + gap),
                        expanded.top() + 42.0 + row as f32 * (tile_height + gap),
                    ),
                    vec2(tile_width, tile_height),
                );
                let response = ui.interact(
                    tile_rect,
                    ui.id().with(("quick-toggle-expanded", index)),
                    Sense::click(),
                );
                if response.clicked() {
                    if index == 0 {
                        self.wifi_panel_open = true;
                        self.tray_menu_open = false;
                        self.quick_settings_expanded = false;
                        self.background_apps_expanded = false;
                        self.wifi_detail_ssid = None;
                        self.last_wifi_refresh = Instant::now() - Duration::from_secs(10);
                        self.wifi_scroll = 0.0;
                    } else {
                        self.quick_toggles[index] = !self.quick_toggles[index];
                    }
                }
                if response.hovered() {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                ui.painter().rect_filled(
                    tile_rect,
                    Rounding::same(10.0),
                    if self.quick_toggles[index] {
                        active
                    } else {
                        tile
                    },
                );
                self.paint_system_setting_glyph(
                    ui.painter(),
                    tile_rect.center() - vec2(0.0, 7.0),
                    index,
                    24.0,
                    fg,
                );
                ui.painter().text(
                    tile_rect.center() + vec2(0.0, 18.0),
                    Align2::CENTER_CENTER,
                    labels[index],
                    FontId::proportional(8.5),
                    fg,
                );
            }
        }

        if self.background_apps_reveal > 0.01 {
            let q = ease_out_cubic(self.background_apps_reveal);
            let expanded = content.translate(vec2((1.0 - q) * 54.0, 0.0));
            let back =
                Rect::from_center_size(expanded.right_top() + vec2(-22.0, 21.0), Vec2::splat(30.0));
            let response = ui.interact(back, ui.id().with("background-apps-back"), Sense::click());
            if response.clicked() {
                self.background_apps_expanded = false;
            }
            if response.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            paint_system_glyph(ui.painter(), back.center(), "\u{E72B}", 18.0, fg);

            let columns = 5;
            let gap = 10.0;
            let size = ((expanded.width() - 24.0 - gap * 4.0) / 5.0).min(52.0);
            for index in 0..self.background_apps.len().min(10) {
                let col = index % columns;
                let row = index / columns;
                let tile_rect = Rect::from_min_size(
                    pos2(
                        expanded.left() + 12.0 + col as f32 * (size + gap),
                        expanded.top() + 48.0 + row as f32 * (size + gap),
                    ),
                    Vec2::splat(size),
                );
                let response = ui.interact(
                    tile_rect,
                    ui.id().with(("background-app-expanded", index)),
                    Sense::click(),
                );
                if response.clicked() {
                    if let Some(app) = self.background_apps.get(index) {
                        platform::activate_process(&app.process_name);
                    }
                }
                if response.hovered() {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                    if let Some(app) = self.background_apps.get(index) {
                        response.on_hover_text(&app.name);
                    }
                }
                ui.painter()
                    .rect_filled(tile_rect, Rounding::same(10.0), tile);
                paint_background_icon(
                    ui.painter(),
                    self.background_apps.get(index),
                    tile_rect.shrink(11.0),
                    amount * q,
                    muted,
                );
            }
        }

        let slider_left = inner.left() + 34.0;
        let slider_right = inner.right() - 5.0;
        let brightness_y = rect.bottom() - 48.0;
        let volume_y = rect.bottom() - 19.0;
        paint_system_glyph(
            ui.painter(),
            pos2(inner.left() + 11.0, brightness_y),
            "\u{E706}",
            18.0,
            fg,
        );
        paint_system_glyph(
            ui.painter(),
            pos2(inner.left() + 11.0, volume_y),
            "\u{E767}",
            18.0,
            fg,
        );
        if let Some(value) = paint_system_slider(
            ui,
            ui.id().with("brightness-slider-new"),
            Rect::from_min_max(
                pos2(slider_left, brightness_y - 7.0),
                pos2(slider_right, brightness_y + 7.0),
            ),
            self.brightness,
            amount,
        ) {
            self.brightness = value;
            if ctx.input(|input| input.pointer.any_released()) {
                platform::set_brightness(value);
            }
        }
        if let Some(value) = paint_system_slider(
            ui,
            ui.id().with("volume-slider-new"),
            Rect::from_min_max(
                pos2(slider_left, volume_y - 7.0),
                pos2(slider_right, volume_y + 7.0),
            ),
            self.volume,
            amount,
        ) {
            self.volume = value;
            if ctx.input(|input| input.pointer.any_released()) {
                platform::set_volume(value);
            }
        }
    }

    #[allow(dead_code)]
    fn paint_tray_submenu_legacy(
        &mut self,
        ctx: &egui::Context,
        ui: &mut Ui,
        desktop_rect: Rect,
        tray_reveal: f32,
        _dt: f32,
    ) {
        let amount = ease_out_cubic(self.tray_menu_reveal) * tray_reveal;
        let rect = self.tray_menu_rect(desktop_rect, tray_reveal, self.tray_menu_reveal);
        let alpha = |value: u8| ((value as f32) * amount) as u8;
        let fg = Color32::from_rgba_unmultiplied(14, 16, 24, alpha(225));
        let muted = Color32::from_rgba_unmultiplied(34, 38, 52, alpha(145));
        let panel = Color32::from_rgba_unmultiplied(150, 158, 170, alpha(18));
        let tile = Color32::from_rgba_unmultiplied(224, 229, 242, alpha(62));
        let active = Color32::from_rgba_unmultiplied(117, 151, 235, alpha(118));

        ui.painter().rect_filled(rect, Rounding::same(22.0), panel);

        let inner = rect.shrink2(vec2(14.0, 13.0));
        let top_height = 118.0;
        let quick_rect = Rect::from_min_size(inner.min, vec2(142.0, top_height));
        let apps_rect = Rect::from_min_max(
            pos2(quick_rect.right() + 10.0, inner.top()),
            pos2(inner.right(), inner.top() + top_height),
        );

        ui.painter()
            .rect_filled(quick_rect, Rounding::same(12.0), panel);
        let quick_header = Rect::from_min_max(
            quick_rect.min,
            pos2(quick_rect.right(), quick_rect.top() + 25.0),
        );
        let quick_header_response = ui.interact(
            quick_header,
            ui.id().with("quick-settings-expand"),
            Sense::click(),
        );
        if quick_header_response.clicked() {
            self.quick_settings_expanded = !self.quick_settings_expanded;
            if self.quick_settings_expanded {
                self.background_apps_expanded = false;
            }
        }
        if quick_header_response.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        ui.painter().text(
            quick_header.left_center() + vec2(9.0, 0.0),
            Align2::LEFT_CENTER,
            "Ajustes",
            FontId::proportional(11.0),
            fg,
        );
        paint_small_chevron(
            ui.painter(),
            quick_header.right_center() - vec2(10.0, 0.0),
            self.quick_settings_expanded,
            muted,
        );

        let quick_names = ["Wi-Fi", "Bluetooth", "Avión", "Luz nocturna"];
        for index in 0..4 {
            let col = index % 2;
            let row = index / 2;
            let tile_rect = Rect::from_min_size(
                pos2(
                    quick_rect.left() + 7.0 + col as f32 * 66.0,
                    quick_rect.top() + 29.0 + row as f32 * 41.0,
                ),
                vec2(61.0, 36.0),
            );
            let response = ui.interact(
                tile_rect,
                ui.id().with(("quick-toggle", index)),
                Sense::click(),
            );
            if response.clicked() {
                if index == 0 {
                    self.wifi_panel_open = true;
                    self.tray_menu_open = false;
                    self.quick_settings_expanded = false;
                    self.background_apps_expanded = false;
                    self.wifi_detail_ssid = None;
                    self.last_wifi_refresh = Instant::now() - Duration::from_secs(10);
                    self.wifi_scroll = 0.0;
                } else {
                    self.quick_toggles[index] = !self.quick_toggles[index];
                }
            }
            if response.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            let fill = if self.quick_toggles[index] {
                active
            } else {
                tile
            };
            ui.painter()
                .rect_filled(tile_rect, Rounding::same(8.0), fill);
            self.paint_system_setting_glyph(ui.painter(), tile_rect.center(), index, 22.0, fg);
            if response.hovered() {
                response.on_hover_text(quick_names[index]);
            }
        }

        ui.painter()
            .rect_filled(apps_rect, Rounding::same(12.0), panel);
        ui.painter().text(
            apps_rect.left_top() + vec2(9.0, 12.0),
            Align2::LEFT_CENTER,
            "En segundo plano",
            FontId::proportional(10.5),
            fg,
        );

        let compact_count = self.background_apps.len().min(2);
        for index in 0..compact_count {
            let row = Rect::from_min_size(
                pos2(
                    apps_rect.left() + 7.0,
                    apps_rect.top() + 26.0 + index as f32 * 32.0,
                ),
                vec2(apps_rect.width() - 14.0, 27.0),
            );
            self.paint_background_app_row(ctx, ui, row, index, amount, tile, fg, muted);
        }
        if compact_count == 0 {
            ui.painter().text(
                apps_rect.center() - vec2(0.0, 4.0),
                Align2::CENTER_CENTER,
                "Sin aplicaciones",
                FontId::proportional(10.0),
                muted,
            );
        }

        let more_rect = Rect::from_min_size(
            pos2(apps_rect.left() + 7.0, apps_rect.bottom() - 25.0),
            vec2(apps_rect.width() - 14.0, 19.0),
        );
        let more = ui.interact(
            more_rect,
            ui.id().with("background-apps-more"),
            Sense::click(),
        );
        if more.clicked() {
            self.background_apps_expanded = !self.background_apps_expanded;
            if self.background_apps_expanded {
                self.quick_settings_expanded = false;
            }
        }
        if more.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        ui.painter()
            .rect_filled(more_rect, Rounding::same(7.0), tile);
        ui.painter().text(
            more_rect.center(),
            Align2::CENTER_CENTER,
            if self.background_apps_expanded {
                "Ver menos"
            } else {
                "Ver más"
            },
            FontId::proportional(9.5),
            fg,
        );

        let expand_amount =
            ease_out_cubic(self.quick_settings_reveal.max(self.background_apps_reveal));
        if expand_amount > 0.01 {
            let expanded = Rect::from_min_max(
                pos2(inner.left(), quick_rect.bottom() + 9.0),
                pos2(inner.right(), rect.bottom() - 74.0),
            );
            ui.painter().rect_filled(
                expanded,
                Rounding::same(12.0),
                Color32::from_rgba_unmultiplied(178, 186, 205, alpha((25.0 * expand_amount) as u8)),
            );

            if self.quick_settings_reveal >= self.background_apps_reveal {
                let labels = ["Accesibilidad", "Ahorro de energía"];
                for offset in 0..2 {
                    let index = offset + 4;
                    let tile_rect = Rect::from_min_size(
                        pos2(
                            expanded.left() + 10.0 + offset as f32 * (expanded.width() * 0.5),
                            expanded.top() + 12.0,
                        ),
                        vec2(expanded.width() * 0.5 - 15.0, expanded.height() - 24.0),
                    );
                    let response = ui.interact(
                        tile_rect,
                        ui.id().with(("quick-toggle", index)),
                        Sense::click(),
                    );
                    if response.clicked() {
                        self.quick_toggles[index] = !self.quick_toggles[index];
                    }
                    if response.hovered() {
                        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    ui.painter().rect_filled(
                        tile_rect,
                        Rounding::same(9.0),
                        if self.quick_toggles[index] {
                            active
                        } else {
                            tile
                        },
                    );
                    self.paint_system_setting_glyph(
                        ui.painter(),
                        tile_rect.center() - vec2(0.0, 8.0),
                        index,
                        22.0,
                        fg,
                    );
                    ui.painter().text(
                        tile_rect.center() + vec2(0.0, 12.0),
                        Align2::CENTER_CENTER,
                        labels[offset],
                        FontId::proportional(9.5),
                        fg,
                    );
                }
            } else {
                let visible = self.background_apps.len().min(6);
                for index in 0..visible {
                    let col = index % 2;
                    let row_index = index / 2;
                    let row = Rect::from_min_size(
                        pos2(
                            expanded.left() + 7.0 + col as f32 * (expanded.width() * 0.5),
                            expanded.top() + 7.0 + row_index as f32 * 34.0,
                        ),
                        vec2(expanded.width() * 0.5 - 11.0, 29.0),
                    );
                    self.paint_background_app_row(ctx, ui, row, index, amount, tile, fg, muted);
                }
            }
        }

        let slider_left = inner.left() + 34.0;
        let slider_right = inner.right() - 5.0;
        let brightness_y = rect.bottom() - 48.0;
        let volume_y = rect.bottom() - 19.0;
        paint_sun_icon(ui.painter(), pos2(inner.left() + 11.0, brightness_y), fg);
        paint_volume_icon(ui.painter(), pos2(inner.left() + 11.0, volume_y), fg);
        if let Some(value) = paint_system_slider(
            ui,
            ui.id().with("brightness-slider"),
            Rect::from_min_max(
                pos2(slider_left, brightness_y - 7.0),
                pos2(slider_right, brightness_y + 7.0),
            ),
            self.brightness,
            amount,
        ) {
            self.brightness = value;
            if ctx.input(|input| input.pointer.any_released()) {
                platform::set_brightness(value);
            }
        }
        if let Some(value) = paint_system_slider(
            ui,
            ui.id().with("volume-slider"),
            Rect::from_min_max(
                pos2(slider_left, volume_y - 7.0),
                pos2(slider_right, volume_y + 7.0),
            ),
            self.volume,
            amount,
        ) {
            self.volume = value;
            if ctx.input(|input| input.pointer.any_released()) {
                platform::set_volume(value);
            }
        }
    }

    fn paint_background_app_row(
        &self,
        ctx: &egui::Context,
        ui: &mut Ui,
        rect: Rect,
        index: usize,
        reveal: f32,
        fill: Color32,
        fg: Color32,
        muted: Color32,
    ) {
        let Some(app) = self.background_apps.get(index) else {
            return;
        };
        let response = ui.interact(
            rect,
            ui.id().with(("background-app", index)),
            Sense::click(),
        );
        if response.clicked() {
            platform::activate_process(&app.process_name);
        }
        if response.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        ui.painter().rect_filled(rect, Rounding::same(7.0), fill);
        let icon_rect =
            Rect::from_center_size(pos2(rect.left() + 14.0, rect.center().y), Vec2::splat(18.0));
        if let Some(icon) = &app.icon {
            ui.painter().image(
                icon.id(),
                icon_rect,
                Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
                Color32::from_rgba_unmultiplied(255, 255, 255, (255.0 * reveal) as u8),
            );
        } else {
            ui.painter().circle_filled(icon_rect.center(), 7.0, muted);
        }
        paint_background_app_line(
            ui.painter(),
            rect,
            pos2(icon_rect.right() + 7.0, rect.center().y),
            Align2::LEFT_CENTER,
            &app.name,
            9.5,
            fg,
        );
    }
}
