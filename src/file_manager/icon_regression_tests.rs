#[cfg(test)]
mod icon_regression_tests {
    use super::*;

    #[test]
    fn semantic_icons_keep_contrast_on_opaque_chips_in_both_themes() {
        let colors = explorer_locations()
            .into_iter()
            .map(|location| location.color)
            .chain([
                Color32::WHITE,
                Color32::BLACK,
                Color32::RED,
                Color32::GREEN,
                Color32::BLUE,
            ]);
        for semantic in colors {
            for dark in [false, true] {
                let (background, ink) = explorer_semantic_icon_palette(semantic, dark);
                assert_eq!(background.a(), 255);
                assert_eq!(ink.a(), 255);
                assert!(explorer_icon_contrast(ink, background) >= 4.5, "icon contrast: semantic={semantic:?}, dark={dark}, ink={ink:?}, background={background:?}");
            }
        }
    }

    #[test]
    fn quick_access_cards_never_repaint_the_desktop_texture() {
        use crate::mbs::{MaterialSurface, MbsAppearance, MbsStyle};
        fn inspect(shape: &egui::Shape, cards: &mut usize, chips: &mut usize) {
            match shape {
                egui::Shape::Rect(rect) => {
                    assert_eq!(
                        rect.fill_texture_id,
                        egui::TextureId::default(),
                        "quick access must not expose the wallpaper directly"
                    );
                    if rect.rect.height() == 68.0 && rect.fill != Color32::TRANSPARENT {
                        *cards += 1;
                        assert_eq!(rect.fill.a(), 255);
                    }
                    if rect.rect.size() == vec2(40.0, 40.0) && rect.fill != Color32::TRANSPARENT {
                        *chips += 1;
                        assert_eq!(rect.fill.a(), 255);
                    }
                }
                egui::Shape::Vec(shapes) => {
                    for shape in shapes {
                        inspect(shape, cards, chips);
                    }
                }
                _ => {}
            }
        }
        for style in [MbsStyle::Native, MbsStyle::Glass] {
            for dark in [false, true] {
                let ctx = egui::Context::default();
                let material = MbsAppearance {
                    style,
                    opacity: 70.0,
                    ..Default::default()
                };
                crate::mbs::preview_appearance(&ctx, material);
                let screen = Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 500.0));
                crate::mbs::set_window_backdrop(&ctx, Some(egui::TextureId::Managed(512)), screen);
                let mut state = FileManagerState::new();
                state.load_rx = None;
                let palette = ExplorerPalette {
                    dark,
                    fg: if dark { Color32::WHITE } else { Color32::BLACK },
                    muted: if dark {
                        Color32::LIGHT_GRAY
                    } else {
                        Color32::DARK_GRAY
                    },
                    accent: Color32::BLUE,
                    card_bg: crate::mbs::surface_color(
                        material,
                        if dark {
                            Color32::from_rgb(24, 25, 28)
                        } else {
                            Color32::from_rgb(255, 255, 253)
                        },
                        MaterialSurface::Content,
                    ),
                };
                let output = ctx.run(
                    egui::RawInput {
                        screen_rect: Some(screen),
                        ..Default::default()
                    },
                    |ctx| {
                        egui::CentralPanel::default()
                            .frame(egui::Frame::none())
                            .show(ctx, |ui| {
                                paint_explorer_quick_access(
                                    ui,
                                    800.0,
                                    &state,
                                    palette,
                                    &mut ExplorerContentActions::default(),
                                );
                            });
                    },
                );
                let (mut cards, mut chips) = (0, 0);
                for shape in output.shapes {
                    inspect(&shape.shape, &mut cards, &mut chips);
                }
                assert!(cards >= 6, "all quick access folders are rendered");
                assert_eq!(cards, chips);
                for hovered in [false, true] {
                    assert_eq!(
                        explorer_quick_card_fill(palette, material, hovered).a(),
                        255
                    );
                }
            }
        }
    }
}
