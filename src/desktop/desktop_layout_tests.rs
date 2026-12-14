#[cfg(test)]
mod persistent_desktop_layout_tests {
    use super::*;

    fn area(cols: usize, rows: usize) -> Rect {
        Rect::from_min_size(
            pos2(17.0, 29.0),
            vec2(
                cols as f32 * DESKTOP_GRID_PITCH + 2.0 * DESKTOP_GRID_MARGIN,
                rows as f32 * DESKTOP_GRID_PITCH + 2.0 * DESKTOP_GRID_MARGIN,
            ),
        )
    }

    #[test]
    fn square_grid_keeps_snap_and_saved_cells_aligned_for_every_shelf_edge() {
        use settings_app::TaskbarEdgePosition::{Bottom, Left, Right, Top};
        for size in [
            vec2(640.0, 480.0),
            vec2(1280.0, 760.0),
            vec2(1533.0, 899.0),
            vec2(1535.0, 960.0),
            vec2(1920.0, 1080.0),
        ] {
            let desktop = Rect::from_min_size(pos2(7.0, 13.0), size);
            for edge in [Bottom, Left, Top, Right] {
                let settings = settings_app::AppliedTaskbarSettings {
                    edge_position: edge,
                    ..Default::default()
                };
                let usable = reserve_taskbar_space(
                    desktop,
                    shelf_layout(desktop, settings, 8, true).bar,
                    edge,
                    8.0,
                );
                let (cols, rows, cell) = desktop_grid_metrics(usable);
                let bounds = desktop_grid_bounds(usable);
                assert_eq!(cell.x, cell.y);
                assert!(usable.contains_rect(bounds));
                assert_eq!(bounds.max, usable.max, "grid leaves an unused edge strip");
                let last = desktop_grid_cell_rect(cols - 1, rows - 1, usable);
                assert!(
                    last.max.distance(bounds.max) < 0.001,
                    "last cells stop before the taskbar/work-area edge"
                );
                let step = desktop_grid_step(usable);
                assert!(step.x + 0.001 >= cell.x && step.y + 0.001 >= cell.y);
                for col in 0..cols {
                    for row in 0..rows {
                        let position = desktop_grid_cell_position(col, row, usable);
                        let expected = DesktopCell { col, row };
                        let slot = desktop_grid_cell_rect(col, row, usable);
                        assert!((slot.width() - slot.height()).abs() < 0.001);
                        assert_eq!(desktop_cell_at(position, usable), expected);
                        assert_eq!(snap_desktop_position(position, usable, &[]), position);
                        assert!(bounds.contains_rect(desktop_item_rect(position)));
                    }
                }
            }
        }
    }

    fn grouped_layout() -> (DesktopLayout, Vec<String>) {
        let mut layout = DesktopLayout::default();
        let mut keys = Vec::new();
        for (prefix, col) in [("folder", 0), ("shortcut", 3)] {
            for row in 0..6 {
                let key = format!("{prefix}-{row}");
                layout.commit(&key, DesktopCell { col, row });
                keys.push(key);
            }
        }
        layout.dirty = false;
        (layout, keys)
    }

    fn keyed(keys: &[String], cells: Vec<DesktopCell>) -> HashMap<String, DesktopCell> {
        keys.iter().cloned().zip(cells).collect()
    }

    fn assert_visible_and_distinct(cells: &[DesktopCell], usable: Rect) {
        let (cols, rows, _) = desktop_grid_metrics(usable);
        assert_eq!(
            cells.iter().copied().collect::<HashSet<_>>().len(),
            cells.len()
        );
        for cell in cells {
            assert!(
                cell.col < cols && cell.row < rows,
                "{cell:?} outside {cols}×{rows}"
            );
            assert!(
                usable.contains_rect(desktop_item_rect(desktop_grid_cell_position(
                    cell.col, cell.row, usable,
                )))
            );
        }
    }

    #[test]
    fn saved_arrangement_survives_empty_startup_frames_before_inventory_arrives() {
        let (layout, keys) = grouped_layout();
        let saved = serialize_desktop_layout(&layout.preferred).unwrap();
        let mut restarted = DesktopLayout {
            preferred: parse_desktop_layout(&saved).unwrap(),
            dirty: false,
            reserved: HashSet::new(),
        };
        // Paint/reflow precedes the asynchronous filesystem result on launch.
        assert!(restarted.arrange(&[], area(8, 3)).is_empty());
        assert!(restarted.arrange(&[], area(10, 7)).is_empty());
        assert!(!restarted.dirty);
        assert_eq!(
            serialize_desktop_layout(&restarted.preferred).unwrap(),
            saved
        );

        let cells = restarted.reconcile(&keys, area(10, 7));
        assert_eq!(keyed(&keys, cells), layout.preferred);
        assert!(!restarted.dirty);
    }

    #[test]
    fn repeated_shelf_edge_changes_preserve_manual_groups_without_drift() {
        use settings_app::TaskbarEdgePosition::{Bottom, Left, Right, Top};
        let (mut layout, keys) = grouped_layout();
        let original = layout.preferred.clone();
        let desktop = Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 760.0));
        for _ in 0..20 {
            for edge in [Bottom, Left, Top, Right] {
                let settings = settings_app::AppliedTaskbarSettings {
                    edge_position: edge,
                    ..Default::default()
                };
                let usable = reserve_taskbar_space(
                    desktop,
                    shelf_layout(desktop, settings, 8, true).bar,
                    edge,
                    8.0,
                );
                let cells = layout.reconcile(&keys, usable);
                assert_visible_and_distinct(&cells, usable);
                assert_eq!(keyed(&keys, cells), original);
                assert_eq!(layout.preferred, original);
                assert!(
                    !layout.dirty,
                    "changing the shelf must not rewrite the arrangement"
                );
            }
        }
    }

    #[test]
    fn temporarily_smaller_desktop_keeps_valid_cells_and_restores_hidden_preferences() {
        let (mut layout, keys) = grouped_layout();
        let original = layout.preferred.clone();
        let small = area(8, 3);
        let projected = keyed(&keys, layout.reconcile(&keys, small));
        assert_visible_and_distinct(&projected.values().copied().collect::<Vec<_>>(), small);
        for (key, cell) in &original {
            if cell.row < 3 {
                assert_eq!(projected[key], *cell, "a valid icon must not be displaced");
            }
        }
        assert_eq!(layout.preferred, original);
        assert!(!layout.dirty);
        let restored = layout.reconcile(&keys, area(10, 7));
        assert_eq!(keyed(&keys, restored), original);
    }

    #[test]
    fn filesystem_reordering_and_new_first_entry_cannot_move_existing_icons() {
        let mut layout = DesktopLayout::default();
        layout.commit("folder", DesktopCell { col: 0, row: 0 });
        layout.commit("shortcut", DesktopCell { col: 3, row: 2 });
        let before = layout.preferred.clone();
        let keys = vec!["new".into(), "shortcut".into(), "folder".into()];
        let cells = keyed(&keys, layout.reconcile(&keys, area(8, 6)));
        for (key, cell) in before {
            assert_eq!(cells[&key], cell);
        }
        assert_eq!(cells["new"], DesktopCell { col: 0, row: 1 });
        let mut reversed = keys.clone();
        reversed.reverse();
        assert_eq!(
            keyed(&reversed, layout.reconcile(&reversed, area(8, 6))),
            cells
        );
    }

    #[test]
    fn manual_gaps_survive_refresh_and_expansion() {
        let mut layout = DesktopLayout::default();
        layout.commit("left", DesktopCell { col: 0, row: 0 });
        layout.commit("right", DesktopCell { col: 5, row: 4 });
        let keys = vec!["right".into(), "left".into()];
        let original = layout.preferred.clone();
        layout.reconcile(&keys, area(6, 5));
        layout.reconcile(&keys, area(12, 8));
        assert_eq!(layout.preferred, original);
        assert_eq!(keyed(&keys, layout.project(&keys, area(12, 8))), original);
    }

    #[test]
    fn manual_move_in_reduced_view_commits_only_the_moved_icon() {
        let (mut layout, keys) = grouped_layout();
        let original = layout.preferred.clone();
        layout.reconcile(&keys, area(8, 3));
        let target = DesktopCell { col: 6, row: 1 };
        layout.commit("folder-5", target);
        let restored = keyed(&keys, layout.reconcile(&keys, area(10, 7)));
        assert_eq!(restored["folder-5"], target);
        for (key, cell) in original {
            if key != "folder-5" {
                assert_eq!(
                    restored[&key], cell,
                    "temporary positions must not become preferred"
                );
            }
        }
    }

    #[test]
    fn removed_file_releases_its_cell_for_the_next_new_icon() {
        let mut layout = DesktopLayout::default();
        layout.commit("removed", DesktopCell { col: 0, row: 0 });
        layout.commit("kept", DesktopCell { col: 2, row: 3 });
        let keys = vec!["new".into(), "kept".into()];
        let cells = keyed(&keys, layout.reconcile(&keys, area(6, 5)));
        assert!(!layout.preferred.contains_key("removed"));
        assert_eq!(cells["new"], DesktopCell { col: 0, row: 0 });
        assert_eq!(cells["kept"], DesktopCell { col: 2, row: 3 });
    }

    #[test]
    fn new_file_in_reduced_view_avoids_temporary_and_preferred_occupied_cells() {
        let (mut layout, mut keys) = grouped_layout();
        let original = layout.preferred.clone();
        let small = area(8, 3);
        let occupied = layout
            .reconcile(&keys, small)
            .into_iter()
            .collect::<HashSet<_>>();
        keys.insert(0, "new".into());
        let cells = keyed(&keys, layout.reconcile(&keys, small));
        let new = layout.preferred["new"];
        assert!(!occupied.contains(&new));
        assert!(!original.values().any(|cell| *cell == new));
        assert_eq!(cells["new"], new);
        assert_visible_and_distinct(&cells.values().copied().collect::<Vec<_>>(), small);
        let restored = keyed(&keys, layout.reconcile(&keys, area(10, 7)));
        for (key, cell) in original {
            assert_eq!(restored[&key], cell);
        }
        assert_eq!(restored["new"], new);
    }
}
