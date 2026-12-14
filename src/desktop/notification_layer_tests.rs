#[cfg(test)]
mod notification_layer_regression_tests {
    use super::*;

    fn screen() -> Rect {
        Rect::from_min_size(Pos2::ZERO, vec2(800.0, 500.0))
    }

    fn toast_rect() -> Rect {
        Rect::from_min_size(pos2(180.0, 30.0), vec2(410.0, 148.0))
    }

    fn frame(
        ctx: &egui::Context,
        number: usize,
        events: Vec<egui::Event>,
        add_shell_overlay: bool,
        actions: &mut Vec<PushNotificationAction>,
        app_clicks: &mut usize,
    ) -> (egui::FullOutput, egui::LayerId) {
        let app_rect = Rect::from_min_size(pos2(20.0, 10.0), vec2(700.0, 450.0));
        let app_id = egui::Id::new("notification-test-covering-app");
        let app_layer = egui::LayerId::new(egui::Order::Foreground, app_id);
        let mut toast_layer = None;
        let output = ctx.run(
            egui::RawInput {
                screen_rect: Some(screen()),
                time: Some(number as f64 / 60.0),
                events,
                ..Default::default()
            },
            |ctx| {
                egui::Area::new(app_id)
                    .order(egui::Order::Foreground)
                    .fixed_pos(app_rect.min)
                    .movable(false)
                    .fade_in(false)
                    .constrain(false)
                    .show(ctx, |ui| {
                        ui.set_min_size(app_rect.size());
                        ui.set_max_size(app_rect.size());
                        ui.painter().rect_filled(app_rect, 0.0, Color32::RED);
                        if ui
                            .interact(app_rect, ui.id().with("app-action"), Sense::click())
                            .clicked()
                        {
                            *app_clicks += 1;
                        }
                    });
                if add_shell_overlay {
                    egui::Area::new(egui::Id::new("notification-test-shell-overlay"))
                        .order(egui::Order::Tooltip)
                        .fixed_pos(screen().min)
                        .movable(false)
                        .fade_in(false)
                        .constrain(false)
                        .show(ctx, |ui| {
                            ui.set_min_size(screen().size());
                            ui.painter().rect_filled(screen(), 0.0, Color32::BLUE);
                        });
                }
                show_push_notification_layer(ctx, toast_rect(), |ui| {
                    toast_layer = Some(ui.layer_id());
                    ui.painter().rect_filled(toast_rect(), 0.0, Color32::GREEN);
                    let (_, action) = interact_push_notification(
                        ui,
                        ui.id().with("notification-test-body"),
                        toast_rect(),
                        true,
                    );
                    actions.extend(action);
                });
                // Simulate a native app being focused/raised after notification
                // submission. Its category must still remain below the toast.
                ctx.move_to_top(app_layer);
            },
        );
        (output, toast_layer.expect("notification layer submitted"))
    }

    fn click_events(point: Pos2, pressed: bool) -> Vec<egui::Event> {
        vec![
            egui::Event::PointerMoved(point),
            egui::Event::PointerButton {
                pos: point,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            },
        ]
    }

    #[test]
    fn notification_body_and_controls_receive_clicks_above_a_covering_app() {
        let [expand, close] = push_notification_control_rects(toast_rect());
        for (point, expected) in [
            (toast_rect().center(), PushNotificationAction::Open),
            (expand.center(), PushNotificationAction::ToggleExpanded),
            (close.center(), PushNotificationAction::Dismiss),
        ] {
            let ctx = egui::Context::default();
            let mut actions = Vec::new();
            let mut app_clicks = 0;
            for number in 0..4 {
                let (_, layer) = frame(&ctx, number, vec![], false, &mut actions, &mut app_clicks);
                assert_eq!(ctx.layer_id_at(point), Some(layer));
            }
            frame(
                &ctx,
                4,
                click_events(point, true),
                false,
                &mut actions,
                &mut app_clicks,
            );
            frame(
                &ctx,
                5,
                click_events(point, false),
                false,
                &mut actions,
                &mut app_clicks,
            );
            assert_eq!(actions, [expected]);
            assert_eq!(
                app_clicks, 0,
                "notification click leaked into the covered app"
            );
        }
    }

    #[test]
    fn notification_layer_does_not_block_app_controls_outside_its_bounds() {
        for point in [
            pos2(80.0, 250.0),
            pos2(toast_rect().left() - 6.0, toast_rect().center().y),
            pos2(toast_rect().right() + 6.0, toast_rect().center().y),
        ] {
            let ctx = egui::Context::default();
            let mut actions = Vec::new();
            let mut app_clicks = 0;
            for number in 0..4 {
                let (_, toast_layer) =
                    frame(&ctx, number, vec![], false, &mut actions, &mut app_clicks);
                assert_ne!(ctx.layer_id_at(point), Some(toast_layer));
            }
            frame(
                &ctx,
                4,
                click_events(point, true),
                false,
                &mut actions,
                &mut app_clicks,
            );
            frame(
                &ctx,
                5,
                click_events(point, false),
                false,
                &mut actions,
                &mut app_clicks,
            );
            assert!(actions.is_empty());
            assert_eq!(app_clicks, 1, "toast area swallowed an unrelated app click");
        }
    }

    #[test]
    fn notification_paints_above_apps_and_shell_overlays_after_app_focus_changes() {
        let ctx = egui::Context::default();
        let mut actions = Vec::new();
        let mut app_clicks = 0;
        let mut last_output = None;
        for number in 0..4 {
            let (output, layer) = frame(&ctx, number, vec![], true, &mut actions, &mut app_clicks);
            assert_eq!(ctx.layer_id_at(toast_rect().center()), Some(layer));
            last_output = Some(output);
        }
        let shapes = last_output.unwrap().shapes;
        let last_index_for = |color| {
            shapes
                .iter()
                .rposition(|entry| matches!(&entry.shape, Shape::Rect(rect) if rect.fill == color))
                .expect("fixture color painted")
        };
        assert!(last_index_for(Color32::RED) < last_index_for(Color32::GREEN));
        assert!(last_index_for(Color32::BLUE) < last_index_for(Color32::GREEN));
    }
}
