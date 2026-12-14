use super::*;

#[test]
fn panels_stay_inside_the_available_area_and_do_not_overlap() {
    for size in [vec2(232., 208.), vec2(640., 380.), vec2(1536., 912.)] {
        let work = Rect::from_min_size(pos2(85., 26.), size);
        for corner in 0..4 {
            let layout = Layout::new(work, corner);
            assert!(work.contains_rect(layout.bar));
            assert!(work.contains_rect(layout.metrics));
            assert!(!layout.bar.intersects(layout.metrics));
        }
    }
}

#[test]
fn absent_counters_are_different_from_real_zero() {
    assert_eq!(percent(None), "—");
    assert_eq!(percent(Some(0.)), "0%");
    assert_eq!(percent(Some(f32::NAN)), "—");
    assert_eq!(ram(None), ("—".into(), 0.));
    let metrics = Metrics {
        cpu_percent: 22.0,
        used_memory_bytes: 8 << 30,
        total_memory_bytes: 32 << 30,
        logical_cpus: 8,
        gpu_percent: None,
        fps: None,
        refresh_hz: None,
    };
    assert_eq!(ram(Some(metrics)), ("8.0 / 32.0 GiB".into(), 0.25));
    let screen = Metrics {
        refresh_hz: Some(119.98),
        ..metrics
    };
    assert_eq!(frame_rate(Some(screen)), ("Hz", "120".into()));
    assert_eq!(
        frame_rate(Some(Metrics {
            fps: Some(72.),
            ..screen
        })),
        ("FPS", "72".into())
    );
}

#[test]
fn recovery_buttons_choose_distinct_destinations() {
    let ctx = egui::Context::default();
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(840., 560.));
    let theme = system_surface_palette(&Default::default());
    let mut answers = Vec::new();
    let mut frame = |events| {
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    answers.extend(super::plane::recovery(ui, screen, true, theme));
                });
            },
        );
    };
    frame(vec![]);
    for offset in [38., 91., -125.] {
        let pos = screen.center() + vec2(0., offset);
        frame(vec![egui::Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            frame(vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            }]);
        }
    }
    assert_eq!(answers, vec![true, false]);
}

#[test]
fn buttons_consume_the_click_but_the_rest_of_the_desktop_stays_interactive() {
    let ctx = egui::Context::default();
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(850., 540.));
    let layout = Layout::new(screen, 0);
    let theme = system_surface_palette(&Default::default());
    let mut actions = Vec::new();
    let mut underlying_clicks = 0;
    let mut frame = |events| {
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    if ui
                        .interact(screen, ui.id().with("below"), Sense::click())
                        .clicked()
                    {
                        underlying_clicks += 1;
                    }
                });
                surface(ctx, "percival-metrics", layout.metrics, |ui| {
                    draw_metrics(ui.painter(), layout.metrics, theme, None)
                });
                let action = surface(ctx, "percival-bar", layout.bar, |ui| {
                    draw_bar(ui, layout.bar, theme, false)
                });
                actions.extend(action);
            },
        );
    };
    frame(vec![]);
    frame(vec![]);
    for pos in [
        layout.bar.right_center() - vec2(61., 0.),
        layout.bar.right_center() - vec2(25., 0.),
        layout.bar.center(),
        layout.metrics.center(),
        screen.center(),
    ] {
        frame(vec![egui::Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            frame(vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            }]);
        }
    }
    assert_eq!(actions, vec![Action::Move, Action::Pause]);
    assert_eq!(underlying_clicks, 1);
}
