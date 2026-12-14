#[cfg(test)]
mod mbs_interaction_tests {
    use super::*;
    use crate::mbs::{MbsAppearance, MbsStyle};
    use std::path::PathBuf;

    fn shell(ctx: &Context, color: Color32) -> Color32 {
        crate::mbs::surface_color(
            crate::mbs::appearance(ctx),
            color,
            crate::mbs::MaterialSurface::Shell,
        )
    }

    struct TestStorage {
        directory: PathBuf,
        file: PathBuf,
    }

    impl TestStorage {
        fn new() -> Self {
            static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let sequence = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let directory = std::env::temp_dir().join(format!(
                "mbs-panel-interaction-{}-{stamp}-{sequence}",
                std::process::id()
            ));
            std::fs::create_dir(&directory).unwrap();
            let file = directory.join("appearance.conf");
            Self { directory, file }
        }

        fn context(&self) -> Context {
            let ctx = Context::default();
            crate::mbs::appearance_test_path(&ctx, self.file.clone());
            ctx
        }
    }

    impl Drop for TestStorage {
        fn drop(&mut self) {
            // Remove only the test's own file and its unique, now-empty directory.
            let _ = std::fs::remove_file(&self.file);
            let _ = std::fs::remove_dir(&self.directory);
        }
    }

    fn shape_text_rect(shape: &Shape, label: &str) -> Option<Rect> {
        match shape {
            Shape::Text(text) if text.galley.job.text == label => {
                Some(Rect::from_min_size(text.pos, text.galley.size()))
            }
            Shape::Vec(shapes) => shapes
                .iter()
                .find_map(|shape| shape_text_rect(shape, label)),
            _ => None,
        }
    }

    fn text_rect(output: &egui::FullOutput, label: &str) -> Option<Rect> {
        output.shapes.iter().find_map(|clipped| {
            shape_text_rect(&clipped.shape, label)
                .map(|rect| rect.intersect(clipped.clip_rect))
                .filter(|rect| rect.is_positive())
        })
    }

    struct PanelHarness {
        ctx: Context,
        frame_number: u64,
    }

    impl PanelHarness {
        fn new(ctx: Context) -> Self {
            Self {
                ctx,
                frame_number: 0,
            }
        }

        fn frame(&mut self, instance: u32, events: Vec<egui::Event>) -> egui::FullOutput {
            self.frame_number += 1;
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1100.0, 1200.0))),
                time: Some(self.frame_number as f64 / 60.0),
                events,
                ..Default::default()
            };
            self.ctx.run(input, |ctx| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::none())
                    .show(ctx, |ui| {
                        ui.push_id(("mbs-interaction-instance", instance), |ui| {
                            let inner = ui.available_rect_before_wrap().shrink(24.0);
                            paint_mbs_customization_detail(
                                ui,
                                inner,
                                Color32::from_gray(24),
                                Color32::from_gray(80),
                                Color32::WHITE,
                                &mut Some(10),
                                Color32::from_rgb(69, 104, 210),
                                &SettingsPreview::default(),
                            );
                        });
                    });
            })
        }

        fn click(&mut self, instance: u32, label: &str) -> egui::FullOutput {
            let output = self.frame(instance, Vec::new());
            let pointer = text_rect(&output, label)
                .unwrap_or_else(|| panic!("visible MBS control missing: {label}"))
                .center();
            self.click_at(instance, pointer)
        }

        fn click_at(&mut self, instance: u32, pointer: egui::Pos2) -> egui::FullOutput {
            self.frame(instance, vec![egui::Event::PointerMoved(pointer)]);
            self.frame(
                instance,
                vec![egui::Event::PointerButton {
                    pos: pointer,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::default(),
                }],
            );
            self.frame(
                instance,
                vec![egui::Event::PointerButton {
                    pos: pointer,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::default(),
                }],
            );
            self.frame(instance, Vec::new())
        }

        fn assert_style(&self, expected: MbsStyle) {
            assert_eq!(crate::mbs::appearance(&self.ctx).style, expected);
        }
    }

    #[test]
    fn clicking_glass_then_native_restores_an_opaque_surface() {
        let storage = TestStorage::new();
        let mut panel = PanelHarness::new(storage.context());
        panel.assert_style(MbsStyle::Native);

        panel.click(0, "Glass");
        panel.assert_style(MbsStyle::Glass);
        let original = Color32::from_rgb(90, 120, 150);
        assert!(shell(&panel.ctx, original).a() < 255);

        let output = panel.click(0, "Nativo");
        panel.assert_style(MbsStyle::Native);
        assert_eq!(shell(&panel.ctx, original), original);
        assert!(text_rect(&output, "Opacidad de Glass").is_none());

        // A second round must remain reversible without closing the editor.
        panel.click(0, "Glass");
        panel.assert_style(MbsStyle::Glass);
        panel.click(0, "Nativo");
        panel.assert_style(MbsStyle::Native);
    }

    #[test]
    fn two_panel_instances_follow_the_latest_shared_appearance() {
        let storage = TestStorage::new();
        let mut panel = PanelHarness::new(storage.context());
        panel.frame(0, Vec::new());
        panel.frame(1, Vec::new());

        panel.click(0, "Glass");
        panel.assert_style(MbsStyle::Glass);
        let second = panel.frame(1, Vec::new());
        assert!(text_rect(&second, "Opacidad de Glass").is_some());

        panel.click(1, "Nativo");
        panel.assert_style(MbsStyle::Native);
        let first = panel.frame(0, Vec::new());
        assert!(text_rect(&first, "Opacidad de Glass").is_none());

        // A compositor/external update must replace any previously rendered draft.
        let current = crate::mbs::appearance(&panel.ctx);
        crate::mbs::preview_appearance(
            &panel.ctx,
            MbsAppearance {
                style: MbsStyle::Glass,
                ..current
            },
        );
        let second = panel.frame(1, Vec::new());
        assert!(text_rect(&second, "Opacidad de Glass").is_some());
        panel.click(1, "Nativo");
        panel.assert_style(MbsStyle::Native);
    }

    #[test]
    fn mbs_rails_keep_solid_thumbs_and_commit_the_displayed_range() {
        let storage = TestStorage::new();
        let mut panel = PanelHarness::new(storage.context());
        let output = panel.click(0, "Glass");
        for value in ["8 px", "10 px", "45%", "86%"] {
            let center = text_rect(&output, value).unwrap().center();
            assert!(output.shapes.iter().any(|s| matches!(&s.shape,
                Shape::Circle(c) if c.fill == Color32::WHITE && c.radius == 7.0
                    && (c.center.y - center.y).abs() < 2.0
            )));
        }
        let opacity = text_rect(&output, "86%").unwrap().center();
        let track = output
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                Shape::Rect(r)
                    if r.rect.height() == 4.0
                        && r.rect.width() >= 170.0
                        && (r.rect.center().y - opacity.y).abs() < 2.0 =>
                {
                    Some(r.rect)
                }
                _ => None,
            })
            .unwrap();
        let min = panel.click_at(0, track.left_center());
        assert!(text_rect(&min, "70%").is_some());
        let max = panel.click_at(0, track.right_center());
        assert!(text_rect(&max, "98%").is_some());
        assert_eq!(crate::mbs::appearance(&storage.context()).opacity, 98.0);
    }

    #[test]
    fn mbs_value_can_still_be_typed_and_saved() {
        let storage = TestStorage::new();
        let mut panel = PanelHarness::new(storage.context());
        panel.click(0, "45%");
        panel.frame(0, vec![egui::Event::Text("62".into())]);
        assert_eq!(crate::mbs::appearance(&panel.ctx).depth, 62.0);
        assert_eq!(crate::mbs::appearance(&storage.context()).depth, 62.0);
    }

    #[test]
    fn native_selection_is_loaded_by_a_new_context() {
        let storage = TestStorage::new();
        {
            let mut panel = PanelHarness::new(storage.context());
            panel.click(0, "Glass");
            panel.assert_style(MbsStyle::Glass);
            panel.click(0, "Nativo");
            panel.assert_style(MbsStyle::Native);
        }

        let saved = std::fs::read_to_string(&storage.file).unwrap();
        assert!(saved.lines().any(|line| line == "style=native"));
        let mut reopened = PanelHarness::new(storage.context());
        reopened.assert_style(MbsStyle::Native);
        let output = reopened.frame(0, Vec::new());
        assert!(text_rect(&output, "Nativo").is_some());
        assert!(text_rect(&output, "Opacidad de Glass").is_none());
        assert_eq!(shell(&reopened.ctx, Color32::from_rgb(40, 60, 80)).a(), 255);
    }
}
