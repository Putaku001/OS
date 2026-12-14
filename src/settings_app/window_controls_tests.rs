#[cfg(test)]
mod window_controls_integration_tests {
    use super::*;
    use crate::mbs::{MbsAppearance, MbsManager, MbsStyle};

    struct WindowHarness {
        ctx: Context,
        manager: MbsManager,
        open: bool,
        frame_number: u64,
        desktop: Rect,
    }

    impl WindowHarness {
        fn new(style: MbsStyle) -> Self {
            let ctx = Context::default();
            crate::mbs::preview_appearance(
                &ctx,
                MbsAppearance {
                    style,
                    ..Default::default()
                },
            );
            let position = pos2(140.0, 110.0);
            let size = vec2(900.0, 640.0);
            update_settings_state(&ctx, 0, |state| {
                state.position = Some(position);
                state.size = size;
                state.restore_position = Some(position);
                state.restore_size = Some(size);
                state.maximized = false;
                state.minimized = false;
                state.mbs_zone = None;
            });
            let mut harness = Self {
                ctx,
                manager: MbsManager::default(),
                open: true,
                frame_number: 0,
                desktop: Rect::from_min_size(egui::Pos2::ZERO, vec2(1200.0, 900.0)),
            };
            harness.settle();
            harness
        }

        fn frame(&mut self, events: Vec<egui::Event>) {
            self.frame_number += 1;
            let ctx = self.ctx.clone();
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(self.desktop),
                    time: Some(self.frame_number as f64 / 60.0),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    self.manager.begin_frame(ctx);
                    show(
                        ctx,
                        0,
                        &mut self.open,
                        SettingsPreview::default(),
                        &mut self.manager,
                        true,
                    );
                },
            );
        }

        fn settle(&mut self) {
            for _ in 0..30 {
                self.frame(Vec::new());
            }
        }

        fn click_control(&mut self, index: usize) {
            let window = window_rect(&self.ctx, 0).expect("the real Settings window is visible");
            let title = Rect::from_min_size(
                window.min,
                vec2(window.width(), crate::mbs::TITLE_BAR_HEIGHT),
            );
            let point = crate::mbs::window_controls_layout(title).buttons[index].center();
            self.frame(vec![egui::Event::PointerMoved(point)]);
            for pressed in [true, false] {
                self.frame(vec![egui::Event::PointerButton {
                    pos: point,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                }]);
            }
        }

        fn assert_not_dragging_or_resizing(&self) {
            let state = load_settings_state(&self.ctx, 0);
            assert!(
                !state.mbs_dragging,
                "a control click must not drag Settings"
            );
            assert!(
                !state.mbs_resizing,
                "a control click must not resize Settings"
            );
        }
    }

    #[test]
    fn shared_controls_manage_a_real_floating_settings_window() {
        for style in [MbsStyle::Native, MbsStyle::Glass] {
            let mut minimized = WindowHarness::new(style);
            minimized.click_control(0);
            assert!(load_settings_state(&minimized.ctx, 0).minimized);
            assert!(minimized.open, "minimizing must preserve the open window");
            minimized.assert_not_dragging_or_resizing();

            let mut window = WindowHarness::new(style);
            let original = window_rect(&window.ctx, 0).unwrap();
            window.click_control(1);
            assert!(load_settings_state(&window.ctx, 0).maximized);
            window.assert_not_dragging_or_resizing();
            window.settle();
            assert_eq!(window_rect(&window.ctx, 0), Some(window.desktop));

            window.click_control(1);
            assert!(!load_settings_state(&window.ctx, 0).maximized);
            window.settle();
            assert_eq!(window_rect(&window.ctx, 0), Some(original));
            let restored = load_settings_state(&window.ctx, 0);
            assert_eq!(restored.position, Some(original.min));
            assert_eq!(restored.size, original.size());
            assert!(restored.mbs_zone.is_none());
            window.assert_not_dragging_or_resizing();

            window.click_control(2);
            assert!(!window.open, "the shared close control must close Settings");
            window.assert_not_dragging_or_resizing();
        }
    }
}
