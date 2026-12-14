use eframe::egui::{
    self, pos2, vec2, Align2, Area, Color32, Context, FontId, Id, Order, Rect, Rounding, Sense,
    Shape, Stroke, TextureHandle, UiBuilder, Vec2,
};
use egui::scroll_area::ScrollBarVisibility;

include!("types.rs");
include!("app.rs");
include!("sidebar.rs");
include!("generic_panels.rs");
include!("execution.rs");
include!("appearance.rs");
include!("wallpaper_previews.rs");
include!("mbs_appearance.rs");
include!("helpers.rs");
#[cfg(test)]
include!("mbs_interaction_tests.rs");
#[cfg(test)]
include!("window_controls_tests.rs");

#[cfg(test)]
mod appearance_regression_tests {
    use super::*;

    #[test]
    fn narrow_personalization_cards_fit_the_actual_window_width() {
        for width in [360.0, 480.0, 640.0] {
            for dark in [false, true] {
                let ctx = Context::default();
                crate::mbs::preview_appearance(&ctx, Default::default());
                let mut state = SettingsWindowState::default();
                state.color_customization.applied_mode = if dark {
                    SettingsThemeMode::Dark
                } else {
                    SettingsThemeMode::Light
                };
                let output = ctx.run(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(
                            egui::Pos2::ZERO,
                            vec2(900.0, 700.0),
                        )),
                        ..Default::default()
                    },
                    |ctx| {
                        egui::CentralPanel::default()
                            .frame(egui::Frame::none())
                            .show(ctx, |ui| {
                                paint_window(
                                    ctx,
                                    ui,
                                    "settings",
                                    &mut true,
                                    &mut state,
                                    &SettingsPreview::default(),
                                    vec2(width, 600.0),
                                    0.0,
                                    0.45,
                                    1.0,
                                    true,
                                );
                            });
                    },
                );
                let group_fill = if dark {
                    Color32::from_gray(43)
                } else {
                    Color32::from_rgb(247, 248, 250)
                };
                let groups = output
                    .shapes
                    .iter()
                    .filter_map(|shape| match &shape.shape {
                        Shape::Rect(rect)
                            if rect.fill == group_fill && rect.rounding == Rounding::same(8.0) =>
                        {
                            Some(rect.rect)
                        }
                        _ => None,
                    })
                    .collect::<Vec<_>>();
                assert!(!groups.is_empty(), "personalization groups were rendered");
                assert!(
                    groups.iter().all(|rect| rect.right() <= width),
                    "cards overflow window width {width}: {groups:?}"
                );
            }
        }
    }

    #[test]
    fn mbs_material_changes_preserve_settings_native_appearance() {
        use crate::mbs::{MaterialSurface, MbsAppearance, MbsStyle};

        fn filled_rect(shape: &Shape, target: Rect) -> Option<Color32> {
            match shape {
                Shape::Rect(rect) if rect.rect == target && rect.fill != Color32::TRANSPARENT => {
                    Some(rect.fill)
                }
                Shape::Vec(shapes) => shapes
                    .iter()
                    .rev()
                    .find_map(|shape| filled_rect(shape, target)),
                _ => None,
            }
        }

        for (mode, shell, sidebar, content) in [
            (
                SettingsThemeMode::Light,
                Color32::from_gray(242),
                Color32::from_gray(232),
                Color32::from_gray(244),
            ),
            (
                SettingsThemeMode::Dark,
                Color32::from_gray(33),
                Color32::from_gray(38),
                Color32::from_gray(29),
            ),
        ] {
            let ctx = Context::default();
            let mut state = SettingsWindowState::default();
            state.color_customization.applied_mode = mode;
            let size = vec2(900.0, 640.0);
            let mut native_fills = None;
            for (frame, style) in [MbsStyle::Native, MbsStyle::Glass, MbsStyle::Native]
                .into_iter()
                .enumerate()
            {
                let material = MbsAppearance {
                    style,
                    ..Default::default()
                };
                crate::mbs::preview_appearance(&ctx, material);
                let mut window_rect = Rect::NOTHING;
                let mut sidebar_rect = Rect::NOTHING;
                let mut content_rect = Rect::NOTHING;
                let output = ctx.run(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1200.0, 900.0))),
                        time: Some(frame as f64 / 60.0),
                        ..Default::default()
                    },
                    |ctx| {
                        egui::CentralPanel::default()
                            .frame(egui::Frame::none())
                            .show(ctx, |ui| {
                                window_rect = Rect::from_min_size(ui.min_rect().min, size);
                                sidebar_rect = Rect::from_min_max(
                                    window_rect.min + vec2(0.0, crate::mbs::TITLE_BAR_HEIGHT),
                                    pos2(window_rect.left() + 252.0, window_rect.bottom()),
                                );
                                content_rect = Rect::from_min_max(
                                    window_rect.min
                                        + vec2(262.0, crate::mbs::TITLE_BAR_HEIGHT + 10.0),
                                    window_rect.max - vec2(12.0, 12.0),
                                );
                                paint_window(
                                    ctx,
                                    ui,
                                    "settings",
                                    &mut true,
                                    &mut state,
                                    &SettingsPreview::default(),
                                    size,
                                    0.0,
                                    0.45,
                                    0.86,
                                    true,
                                );
                            });
                    },
                );
                let fills = [
                    (window_rect, shell, MaterialSurface::Shell),
                    (sidebar_rect, sidebar, MaterialSurface::Sidebar),
                    (content_rect, content, MaterialSurface::Content),
                ]
                .map(|(rect, original, role)| {
                    let fill = output
                        .shapes
                        .iter()
                        .rev()
                        .find_map(|shape| filled_rect(&shape.shape, rect))
                        .expect("the app paints each material region");
                    let expected = crate::mbs::surface_color(material, original, role);
                    assert_eq!(fill, expected, "{style:?} must paint the selected material");
                    fill
                });
                if style == MbsStyle::Native {
                    assert_eq!(
                        fills,
                        [shell, sidebar, content],
                        "Native keeps the original Settings colors"
                    );
                    if let Some(first) = native_fills {
                        assert_eq!(
                            fills, first,
                            "Native is restored in the same open Settings instance"
                        );
                    } else {
                        native_fills = Some(fills);
                    }
                } else {
                    assert!(fills[0].a() < 255, "Glass shell reveals its backdrop");
                    assert!(
                        fills[1].a() >= 214 && fills[1].a() < 255,
                        "Glass sidebar has a readable translucent tint"
                    );
                    assert_ne!(
                        fills[0].to_opaque(),
                        fills[1].to_opaque(),
                        "the sidebar remains visually distinct"
                    );
                    assert!(fills[2].a() < 255, "Glass work surface remains translucent");
                }
            }
        }
    }
}

#[cfg(test)]
mod live_settings_tests {
    use super::*;

    #[test]
    fn changes_apply_immediately_without_an_apply_button() {
        let mut state = SettingsWindowState::default();
        assert!(!state.apply_live_changes());

        state.color_customization.draft_mode = SettingsThemeMode::Dark;
        state.color_customization.draft_accent = Color32::from_rgb(200, 40, 90);
        state.wallpaper_customization.selected = 1;
        state.taskbar_customization.auto_hide = false;

        assert!(state.apply_live_changes());
        assert!(state.color_customization.applied_system_appearance().dark);
        assert_eq!(
            state.color_customization.applied_accent,
            Color32::from_rgb(200, 40, 90)
        );
        assert_eq!(state.wallpaper_customization.applied_selected, 1);
        assert!(!state.taskbar_customization.applied.auto_hide);
        assert!(!state.apply_live_changes());
    }

    #[test]
    fn settings_search_ignores_accents_and_case() {
        assert_eq!(
            fold_settings_text("Personalización MENÚ"),
            "personalizacion menu"
        );
    }

    #[test]
    fn desktop_switches_edit_only_the_requested_overlay_from_both_pages() {
        for (section, panel, width) in [(1, None, 520.), (0, Some(3), 280.)] {
            let ctx = Context::default();
            let mut state = SettingsWindowState {
                selected: section,
                personalization_panel: panel,
                ..Default::default()
            };
            let mut frame = |overlays, events| {
                ctx.run(
                    egui::RawInput {
                        events,
                        screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(width, 390.))),
                        ..Default::default()
                    },
                    |ctx| {
                        egui::CentralPanel::default()
                            .frame(egui::Frame::none())
                            .show(ctx, |ui| {
                                paint_content(
                                    ui,
                                    ui.max_rect(),
                                    &mut state,
                                    Color32::BLACK,
                                    Color32::DARK_GRAY,
                                    Color32::WHITE,
                                    &SettingsPreview {
                                        overlays,
                                        ..Default::default()
                                    },
                                    Color32::BLUE,
                                );
                            });
                    },
                )
            };
            let mut overlays = DesktopOverlays::default();
            for filter in [true, false, true, false] {
                let output = frame(overlays, vec![]);
                assert_eq!(take_desktop_overlay_change(&ctx), None);
                let knobs = output
                    .shapes
                    .iter()
                    .filter_map(|clipped| match &clipped.shape {
                        Shape::Circle(c) if c.fill == Color32::WHITE && c.radius >= 9.5 => {
                            Some(c.center)
                        }
                        _ => None,
                    })
                    .collect::<Vec<_>>();
                assert_eq!(knobs.len(), 2);
                let pos = knobs[usize::from(!filter)];
                for pressed in [true, false] {
                    frame(
                        overlays,
                        vec![
                            egui::Event::PointerMoved(pos),
                            egui::Event::PointerButton {
                                pos,
                                pressed,
                                button: egui::PointerButton::Primary,
                                modifiers: Default::default(),
                            },
                        ],
                    );
                }
                if filter {
                    overlays.development_filter ^= true;
                } else {
                    overlays.grid ^= true;
                }
                assert_eq!(take_desktop_overlay_change(&ctx), Some(overlays));
            }
        }
    }

    #[test]
    fn builtin_wallpapers_decode_in_the_background() {
        let ctx = Context::default();
        let started = std::time::Instant::now();
        assert!(builtin_wallpaper_texture(&ctx, 0).is_none());
        assert!(started.elapsed() < std::time::Duration::from_millis(50));
        let mut texture = None;
        while texture.is_none() && started.elapsed() < std::time::Duration::from_secs(20) {
            std::thread::sleep(std::time::Duration::from_millis(10));
            texture = builtin_wallpaper_texture(&ctx, 0);
        }
        assert!(texture.is_some());
    }
}

#[cfg(test)]
mod multi_window_tests {
    use super::*;

    #[test]
    fn settings_windows_share_customization_but_not_window_state() {
        let ctx = Context::default();
        let mut first = load_settings_state(&ctx, 0);
        first.selected = 3;
        first.color_customization.draft_mode = SettingsThemeMode::Dark;
        first.apply_live_changes();
        store_settings_state(&ctx, 0, first);

        let second = load_settings_state(&ctx, 1);
        assert_eq!(
            second.selected, 0,
            "cada ventana conserva su propia seccion"
        );
        assert!(second.color_customization.applied_system_appearance().dark);
        assert!(desktop_preferences(&ctx).system_appearance.dark);
        assert_ne!(owner(0), owner(1));
        assert_ne!(area_id(0), area_id(1));
    }
}
