#[cfg(test)]
mod window_controls_integration_tests {
    use super::*;
    use crate::mbs::{MbsAppearance, MbsManager, MbsStyle};

    struct WindowHarness {
        ctx: egui::Context,
        manager: MbsManager,
        explorer: FileManagerState,
        frame_number: u64,
        desktop: Rect,
    }

    impl WindowHarness {
        fn new(style: MbsStyle) -> Self {
            let ctx = egui::Context::default();
            crate::mbs::preview_appearance(
                &ctx,
                MbsAppearance {
                    style,
                    ..Default::default()
                },
            );
            let position = pos2(140.0, 110.0);
            let size = vec2(900.0, 640.0);
            let mut explorer = FileManagerState::new();
            explorer.open = true;
            explorer.position = Some(position);
            explorer.size = size;
            explorer.restore_position = Some(position);
            explorer.restore_size = size;
            // The test exercises the live window and its resize interactions;
            // directory loading is independent of its window controls.
            explorer.load_rx = None;
            explorer.loading = false;
            let mut harness = Self {
                ctx,
                manager: MbsManager::default(),
                explorer,
                frame_number: 0,
                desktop: Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 900.0)),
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
                        self.desktop,
                        &mut self.explorer,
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
            let window = self
                .explorer
                .window_rect()
                .expect("the real Explorer window is visible");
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
            assert!(
                !self.explorer.mbs_dragging,
                "a control click must not drag Explorer"
            );
            assert!(
                !self.explorer.mbs_resizing,
                "a control click must not resize Explorer"
            );
        }
    }

    #[test]
    fn shared_controls_manage_a_real_floating_explorer_window() {
        for style in [MbsStyle::Native, MbsStyle::Glass] {
            let mut minimized = WindowHarness::new(style);
            minimized.click_control(0);
            assert!(minimized.explorer.minimized);
            assert!(
                minimized.explorer.open,
                "minimizing must preserve the open window"
            );
            minimized.assert_not_dragging_or_resizing();

            let mut window = WindowHarness::new(style);
            let original = window.explorer.window_rect().unwrap();
            window.click_control(1);
            assert!(window.explorer.maximized);
            window.assert_not_dragging_or_resizing();
            window.settle();
            assert_eq!(window.explorer.window_rect(), Some(window.desktop));

            window.click_control(1);
            assert!(!window.explorer.maximized);
            window.settle();
            assert_eq!(window.explorer.window_rect(), Some(original));
            assert_eq!(window.explorer.position, Some(original.min));
            assert_eq!(window.explorer.size, original.size());
            assert!(window.explorer.mbs_zone.is_none());
            window.assert_not_dragging_or_resizing();

            window.click_control(2);
            assert!(
                !window.explorer.open,
                "the shared close control must close Explorer"
            );
            window.assert_not_dragging_or_resizing();
        }
    }
}
