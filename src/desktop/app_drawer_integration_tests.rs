#[cfg(test)]
mod app_drawer_layout_integration_tests {
    use super::*;

    fn desktop_area(cols: usize, rows: usize) -> Rect {
        Rect::from_min_size(
            pos2(11.0, 17.0),
            vec2(
                cols as f32 * DESKTOP_GRID_PITCH + 2.0 * DESKTOP_GRID_MARGIN,
                rows as f32 * DESKTOP_GRID_PITCH + 2.0 * DESKTOP_GRID_MARGIN,
            ),
        )
    }

    fn app(name: &str) -> AppDrawerEntry {
        AppDrawerEntry {
            source: format!("{name}.lnk").into(),
            launch: format!("{name}.exe").into(),
            name: name.to_owned(),
            directory: false,
            icon: None,
        }
    }

    #[test]
    fn pulling_a_shortcut_out_reuses_its_icon_and_saves_the_new_cell() {
        let area = desktop_area(8, 6);
        let mut library = AppDrawers::default();
        let mut layout = DesktopLayout::default();
        let mut items = vec![
            app("a").desktop_link(desktop_grid_cell_position(2, 0, area)),
            app("b").desktop_link(desktop_grid_cell_position(5, 4, area)),
        ];
        for item in &items {
            layout.commit(&item.key, desktop_cell_at(item.pos, area));
        }
        let id = library.create(
            "Apps",
            DesktopCell { col: 0, row: 0 },
            vec![app("a"), app("c")],
        );
        let target = desktop_grid_cell_rect(6, 4, area).center();
        let key = library
            .extract_to_desktop(&id, 0, target, area, &mut items, &mut layout)
            .unwrap();
        assert_eq!(key, items[0].key);
        assert_eq!(items.len(), 2);
        assert!(library.desktop_links.is_empty());
        assert!(!library.contains_path(&items[0].path));
        assert_eq!(library.drawers[0].entries[0].name, "c");
        assert_eq!(layout.preferred[&key], DesktopCell { col: 6, row: 4 });
        assert_eq!(items[0].visual_pos, desktop_grid_cell_position(6, 4, area));
        assert_eq!(
            layout.preferred[&items[1].key],
            DesktopCell { col: 5, row: 4 }
        );

        // Drop the other member right on the occupied cell.
        let key = library
            .extract_to_desktop(&id, 0, target, area, &mut items, &mut layout)
            .unwrap();
        let cell = layout.preferred[&key];
        assert_eq!(cell.col.abs_diff(6) + cell.row.abs_diff(4), 1);
        assert_ne!(cell, DesktopCell { col: 5, row: 4 });
        assert_eq!(library.desktop_links.len(), 1);
        assert_eq!(items.len(), 3);
    }

    #[test]
    fn full_grid_and_releases_outside_the_desktop_keep_the_app_in_its_drawer() {
        let mut library = AppDrawers::default();
        let id = library.create("Apps", DesktopCell { col: 0, row: 0 }, vec![app("a")]);
        let mut layout = DesktopLayout::default();
        let mut items = Vec::new();
        let full = desktop_area(2, 2);
        let revision = library.revision;
        for (area, point) in [(full, full.center()), (desktop_area(8, 6), Pos2::ZERO)] {
            assert!(library
                .extract_to_desktop(&id, 0, point, area, &mut items, &mut layout)
                .is_none());
        }
        assert_eq!(library.revision, revision);
        assert_eq!(library.drawers[0].entries.len(), 1);
        assert!(items.is_empty() && !layout.dirty);
    }

    #[test]
    fn reopened_drawer_controls_stay_above_shell_pointer_shield() {
        let ctx = egui::Context::default();
        let screen = desktop_area(10, 8);
        let rect = Rect::from_min_size(pos2(200.0, 100.0), vec2(500.0, 400.0));
        let button = Rect::from_center_size(
            pos2(rect.right() - 30.0, rect.top() + 36.0),
            Vec2::splat(30.0),
        );
        let mut clicks = 0;
        for frame in 0..60 {
            let stage = frame % 12;
            let visible = stage < 7;
            let events = if stage == 4 || stage == 5 {
                vec![
                    egui::Event::PointerMoved(button.center()),
                    egui::Event::PointerButton {
                        pos: button.center(),
                        button: egui::PointerButton::Primary,
                        pressed: stage == 4,
                        modifiers: egui::Modifiers::NONE,
                    },
                ]
            } else {
                Vec::new()
            };
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(frame as f64 / 60.0),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    let shell = egui::Area::new(egui::Id::new("desktop-system-overlay"))
                        .order(egui::Order::Foreground)
                        .fixed_pos(screen.min)
                        .movable(false)
                        .fade_in(false)
                        .sense(Sense::hover());
                    let shell_layer = shell.layer();
                    shell.show(ctx, |ui| {
                        ui.set_min_size(screen.size());
                        if visible {
                            interact_shell_pointer_regions(ui, &[("app-drawer-overlay", rect)]);
                        }
                    });
                    ctx.move_to_top(shell_layer);
                    if visible {
                        let layer = app_drawer_overlay_layer(ctx);
                        egui::Area::new(layer.id)
                            .order(layer.order)
                            .fixed_pos(rect.min)
                            .movable(false)
                            .fade_in(false)
                            .show(ctx, |ui| {
                                ui.set_min_size(rect.size());
                                ui.interact(rect, ui.id().with("shell"), Sense::click_and_drag());
                                if ui
                                    .interact(button, ui.id().with("close"), Sense::click())
                                    .clicked()
                                {
                                    clicks += 1;
                                }
                            });
                    }
                },
            );
        }
        assert_eq!(
            clicks, 5,
            "reopened drawer was covered by the shell input shield"
        );
    }

    #[test]
    fn primary_press_on_close_finishes_without_reentering_context_lock() {
        // Run with a deadline: the old nested Context access never returned.
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let ctx = egui::Context::default();
            let rect = Rect::from_min_size(pos2(100.0, 80.0), vec2(500.0, 400.0));
            let close = pos2(rect.right() - 30.0, rect.top() + 36.0);
            for cycle in 0..5 {
                for pressed in [true, false] {
                    let _ = ctx.run(
                        egui::RawInput {
                            screen_rect: Some(desktop_area(10, 8)),
                            time: Some(2.0 + cycle as f64 + if pressed { 0.0 } else { 0.1 }),
                            events: vec![
                                egui::Event::PointerMoved(close),
                                egui::Event::PointerButton {
                                    pos: close,
                                    button: egui::PointerButton::Primary,
                                    pressed,
                                    modifiers: egui::Modifiers::NONE,
                                },
                            ],
                            ..Default::default()
                        },
                        |ctx| {
                            // The close widget must receive the gesture; the outside
                            // dismissal check must finish and leave it untouched.
                            assert!(!app_drawer_dismiss_requested(ctx, rect, 0.0));
                        },
                    );
                }
            }
            tx.send(()).unwrap();
        });
        rx.recv_timeout(Duration::from_secs(5))
            .expect("drawer press blocked the egui context");
    }

    #[test]
    fn drawer_dismissal_preserves_popup_and_opening_gesture_rules() {
        let ctx = egui::Context::default();
        let rect = Rect::from_min_size(pos2(100.0, 80.0), vec2(500.0, 400.0));
        let point = pos2(20.0, 20.0);
        for (number, pressed, popup, opened_at, escape, expected) in [
            (0, true, false, 2.0, false, false),
            (1, false, false, 0.0, false, false),
            (2, true, true, 0.0, false, false),
            (3, false, false, 0.0, false, false),
            (4, true, false, 0.0, false, true),
            (5, false, true, 0.0, true, true),
        ] {
            let mut events = vec![
                egui::Event::PointerMoved(point),
                egui::Event::PointerButton {
                    pos: point,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ];
            if escape {
                events.push(egui::Event::Key {
                    key: egui::Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(desktop_area(10, 8)),
                    time: Some(2.0 + number as f64),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    ctx.memory_mut(|memory| {
                        if popup {
                            memory.open_popup(egui::Id::new("drawer-test-popup"));
                        } else {
                            memory.close_popup();
                        }
                    });
                    assert_eq!(app_drawer_dismiss_requested(ctx, rect, opened_at), expected);
                },
            );
        }
    }

    #[test]
    fn grouping_reserves_its_footprint_without_erasing_hidden_icon_homes() {
        let all = vec![
            "grouped".to_owned(),
            "displaced".to_owned(),
            "kept".to_owned(),
        ];
        let visible = all[1..].to_vec();
        let mut layout = DesktopLayout::default();
        layout.commit("grouped", DesktopCell { col: 5, row: 1 });
        layout.commit("displaced", DesktopCell { col: 1, row: 0 });
        layout.commit("kept", DesktopCell { col: 3, row: 2 });
        layout.dirty = false;
        let saved = serialize_desktop_layout(&layout.preferred).unwrap();
        let library = AppDrawers {
            drawers: vec![AppDrawer {
                id: "group".to_owned(),
                name: "Grupo".to_owned(),
                cell: DesktopCell { col: 0, row: 0 },
                large: true,
                entries: Vec::new(),
            }],
            ..Default::default()
        };
        for area in [desktop_area(8, 6), desktop_area(4, 4), desktop_area(8, 6)] {
            layout.retain_inventory(&all);
            layout.reserved = library.reserved_cells(area);
            let positions = visible
                .iter()
                .cloned()
                .zip(layout.arrange(&visible, area))
                .collect::<HashMap<_, _>>();
            assert!(!positions
                .values()
                .any(|cell| layout.reserved.contains(cell)));
            assert_eq!(positions["kept"], DesktopCell { col: 3, row: 2 });
            assert_eq!(serialize_desktop_layout(&layout.preferred).unwrap(), saved);
            assert!(!layout.dirty);
        }
        layout.reserved.clear();
        let positions = all
            .iter()
            .cloned()
            .zip(layout.arrange(&all, desktop_area(8, 6)))
            .collect::<HashMap<_, _>>();
        assert_eq!(positions, layout.preferred);
    }

    #[test]
    fn a_new_file_avoids_drawer_cells_and_preserved_hidden_manual_homes() {
        let mut layout = DesktopLayout::default();
        layout.commit("hidden", DesktopCell { col: 0, row: 2 });
        layout.commit("existing", DesktopCell { col: 3, row: 0 });
        let area = desktop_area(8, 6);
        let library = AppDrawers {
            drawers: vec![AppDrawer {
                id: "group".to_owned(),
                name: "Grupo".to_owned(),
                cell: DesktopCell { col: 0, row: 0 },
                large: true,
                entries: Vec::new(),
            }],
            ..Default::default()
        };
        layout.reserved = library.reserved_cells(area);
        layout.retain_inventory(&["hidden".into(), "existing".into(), "new".into()]);
        let keys = vec!["new".to_owned(), "existing".to_owned()];
        let positions = keys
            .iter()
            .cloned()
            .zip(layout.arrange(&keys, area))
            .collect::<HashMap<_, _>>();
        assert_eq!(positions["new"], DesktopCell { col: 0, row: 3 });
        assert_eq!(positions["existing"], DesktopCell { col: 3, row: 0 });
        assert_eq!(layout.preferred["hidden"], DesktopCell { col: 0, row: 2 });
        assert!(!layout.reserved.contains(&positions["new"]));
        layout.reserved.clear();
        let all = vec!["hidden".to_owned(), "existing".to_owned(), "new".to_owned()];
        let restored = layout.arrange(&all, area);
        assert_eq!(restored[0], DesktopCell { col: 0, row: 2 });
        assert_eq!(restored[2], DesktopCell { col: 0, row: 3 });
    }
}
