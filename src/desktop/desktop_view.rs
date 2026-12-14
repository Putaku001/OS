impl DesktopViewOptions {
    fn paint_development_filter(&self, painter: &Painter, rect: Rect, rounding: Rounding) {
        if self.overlays.development_filter {
            painter.rect_filled(
                rect,
                rounding,
                Color32::from_rgba_unmultiplied(62, 188, 116, 28),
            );
        }
    }

    fn paint_overlays(&self, painter: &Painter, desktop: Rect, grid_area: Rect) {
        self.paint_development_filter(painter, desktop, Rounding::ZERO);
        if !self.overlays.grid {
            return;
        }
        let (cols, rows, _) = desktop_grid_metrics(grid_area);
        for col in 0..cols {
            for row in 0..rows {
                painter.rect_stroke(
                    desktop_grid_cell_rect(col, row, grid_area),
                    Rounding::ZERO,
                    Stroke::new(0.7, Color32::from_rgba_unmultiplied(210, 255, 226, 20)),
                );
            }
        }
    }
}

// Raw desktop gestures run before the shell is painted. Keep the surface that
// received the press as owner until release, even when the pointer leaves it.
#[derive(Clone, Copy)]
struct DesktopPointerOwner {
    pressed_at: f64,
    blocked: bool,
}

fn desktop_pointer_is_blocked(
    ctx: &egui::Context,
    button: egui::PointerButton,
    surface_under_pointer: bool,
) -> bool {
    let id = egui::Id::new(("desktop-pointer-owner", button as usize));
    let (pressed, down, released, time) = ctx.input(|input| {
        (
            input.pointer.button_pressed(button),
            input.pointer.button_down(button),
            input.pointer.button_released(button),
            input.time,
        )
    });
    ctx.data_mut(|data| {
        let previous = data.get_temp::<DesktopPointerOwner>(id);
        let owner = if pressed {
            // A context-menu click can dismiss its surface between the context
            // and desktop-item passes within this frame. The first hit wins.
            previous
                .filter(|owner| owner.pressed_at == time)
                .or(Some(DesktopPointerOwner {
                    pressed_at: time,
                    blocked: surface_under_pointer,
                }))
        } else if down || released {
            previous
        } else {
            None
        };
        if let Some(owner) = owner {
            data.insert_temp(id, owner);
        } else {
            data.remove::<DesktopPointerOwner>(id);
        }
        owner.map_or(surface_under_pointer, |owner| owner.blocked)
    })
}

fn interact_shell_pointer_regions(ui: &mut Ui, regions: &[(&str, Rect)]) {
    for (name, rect) in regions {
        ui.interact(
            *rect,
            ui.id().with(("shell-surface-pointer-shield", name)),
            Sense::click_and_drag(),
        );
    }
}

impl DesktopApp {
    fn shell_pointer_regions(&self, desktop_rect: Rect) -> Vec<(&'static str, Rect)> {
        let mut regions = Vec::with_capacity(13);
        if let Some([upper, right]) = self.percival.menu_regions(desktop_rect) {
            regions.push(("environment-upper", upper));
            regions.push(("environment-right", right));
        }
        if let Some(layout) = self.percival.layout {
            regions.push(("percival-bar", layout.bar));
            regions.push(("percival-metrics", layout.metrics));
        }
        if self.taskbar_reveal > 0.01 {
            regions.push((
                "taskbar",
                self.taskbar_rect(desktop_rect, ease_out_cubic(self.taskbar_reveal)),
            ));
        }
        let tray = if self.taskbar_is_full_bar() {
            ease_out_cubic(self.taskbar_reveal)
        } else {
            ease_out_cubic(self.system_tray_reveal)
        };
        let assistant = if self.taskbar_is_full_bar() {
            ease_out_cubic(self.taskbar_reveal)
        } else {
            ease_out_cubic(self.assistant_tray_reveal)
        };
        if tray > 0.01 {
            regions.push(("system-tray", self.system_tray_rect(desktop_rect, tray)));
            if self.music_available() {
                regions.push(("music-button", self.music_button_rect(desktop_rect, tray)));
            }
        }
        if assistant > 0.01 {
            regions.push((
                "assistant-tray",
                self.assistant_layout(self.assistant_tray_rect(desktop_rect, assistant)).surface,
            ));
        }
        for (name, reveal, rect) in [
            (
                "submenu",
                self.tray_menu_reveal,
                self.tray_menu_rect(desktop_rect, tray, self.tray_menu_reveal),
            ),
            (
                "notifications",
                self.notification_panel_reveal,
                self.notification_panel_rect(desktop_rect, tray, self.notification_panel_reveal),
            ),
            (
                "calendar",
                self.date_panel_reveal,
                self.date_panel_rect(desktop_rect, tray, self.date_panel_reveal),
            ),
            (
                "wifi",
                self.wifi_panel_reveal,
                self.wifi_panel_rect(desktop_rect, tray, self.wifi_panel_reveal),
            ),
            (
                "bluetooth",
                self.bluetooth_panel_reveal,
                self.bluetooth_panel_rect(desktop_rect, tray, self.bluetooth_panel_reveal),
            ),
            (
                "music",
                self.music_menu_reveal,
                self.music_panel_rect(desktop_rect, tray, self.music_menu_reveal),
            ),
        ] {
            if reveal > 0.01 {
                regions.push((name, rect));
            }
        }
        if self.start_menu_reveal > 0.01 {
            if let Some(rect) = self.start_menu_rect {
                regions.push(("start-menu", rect));
            }
        }
        if self.taskbar_preview_reveal > 0.01 {
            if let Some(rect) = self.taskbar_preview_rect {
                regions.push(("taskbar-preview", rect));
            }
        }
        if let Some(notification) = &self.push_notification {
            if notification.reveal > 0.01 {
                regions.push((
                    "push-notification",
                    push_notification_rect(
                        desktop_rect,
                        notification.reveal,
                        notification.pill,
                        notification.expanded,
                    ),
                ));
            }
        }
        if let Some(rect) = self
            .app_drawers
            .overlay_rect(self.desktop_grid_area(desktop_rect))
        {
            regions.push(("app-drawer-overlay", rect));
        }
        regions
    }

    fn desktop_surface_under_pointer(&self, ctx: &egui::Context, desktop_rect: Rect) -> bool {
        self.desktop_surface_at_pointer(ctx, desktop_rect, ctx.pointer_latest_pos())
    }

    fn desktop_surface_at_pointer(
        &self,
        ctx: &egui::Context,
        desktop_rect: Rect,
        pointer: Option<Pos2>,
    ) -> bool {
        self.desktop_drop_blocked(ctx, desktop_rect, pointer)
            || !self.desktop_view.icons_hidden
                && pointer.is_some_and(|pos| {
                    self.app_drawers
                        .drop_target(pos, self.desktop_grid_area(desktop_rect))
                        .is_some()
                })
    }

    // Drawers accept drops but still shield the desktop and HTML from clicks.
    // Windows and other shell controls must never add items to a hidden drawer.
    fn desktop_drop_blocked(
        &self,
        ctx: &egui::Context,
        desktop_rect: Rect,
        pointer: Option<Pos2>,
    ) -> bool {
        self.percival.covers_desktop()
            || self.mbs.overlay_active()
            || self.desktop_context.active()
            || self.pending_desktop_drop.is_some()
            || ctx.memory(|memory| memory.any_popup_open())
            || self.pointer_over_app_window(ctx, pointer)
            || pointer.is_some_and(|pos| {
                self.shell_pointer_regions(desktop_rect)
                    .iter()
                    .any(|(name, rect)| *name != "app-drawer-overlay" && rect.contains(pos))
            })
    }

    fn register_shell_pointer_blockers(&self, ui: &mut Ui, desktop_rect: Rect) {
        interact_shell_pointer_regions(ui, &self.shell_pointer_regions(desktop_rect));
    }

    fn handle_desktop_context_menu(&mut self, ctx: &egui::Context, desktop_rect: Rect) {
        let surface_under_pointer = self.desktop_surface_under_pointer(ctx, desktop_rect);
        let blocked = self.desktop_drop_blocked(ctx, desktop_rect, ctx.pointer_latest_pos());
        let context_blocked =
            desktop_pointer_is_blocked(ctx, egui::PointerButton::Secondary, blocked);
        // Keep primary ownership through the frame that dismisses the ring.
        desktop_pointer_is_blocked(ctx, egui::PointerButton::Primary, surface_under_pointer);
        if !context_blocked && ctx.input(|input| input.pointer.secondary_clicked()) {
            if let Some(pos) = ctx
                .pointer_latest_pos()
                .filter(|p| desktop_rect.contains(*p))
            {
                self.open_desktop_context(ctx, desktop_rect, pos);
            }
        }
    }

    fn paint_desktop_background(&self, _ctx: &egui::Context, ui: &Ui, rect: Rect) {
        if !SHOW_INTERNAL_WALLPAPER {
            return;
        }
        let transition = 1.0 - (1.0 - self.wallpaper_transition).powi(3);
        if let Some(previous) = &self.previous_wallpaper {
            paint_wallpaper_tinted(
                ui.painter(),
                rect,
                previous,
                Color32::from_white_alpha(((1.0 - transition) * 255.0) as u8),
            );
        }
        paint_wallpaper_tinted(
            ui.painter(),
            rect,
            &self.wallpaper,
            Color32::from_white_alpha((transition * 255.0) as u8),
        );
        paint_wallpaper_depth(ui.painter(), rect);
    }

    fn paint_custom_desktop_grid(&mut self, ui: &mut Ui, desktop_rect: Rect) {
        // Layout and snapping stay active even when both overlays are hidden.
        let grid_area = self.desktop_grid_area(desktop_rect);
        let area_changed = self.desktop_usable_rect != Some(grid_area)
            || self.desktop_drawer_revision != self.app_drawers.revision;
        if area_changed {
            self.reflow_desktop_items(grid_area);
        }
        self.desktop_usable_rect = Some(grid_area);
        self.desktop_view.paint_overlays(ui.painter(), desktop_rect, grid_area);
    }

    fn paint_desktop_items(&mut self, ctx: &egui::Context, ui: &mut Ui, desktop_rect: Rect) {
        let usable = self.desktop_grid_area(desktop_rect);
        self.desktop_usable_rect = Some(usable);
        if self.desktop_view.icons_hidden {
            self.selected_desktop_items.clear();
            self.desktop_drag = None;
            self.marquee_start = None;
            self.marquee_current = None;
            // A hidden item must not keep the desktop animation timer active.
            for item in &mut self.desktop_items {
                item.visual_pos = item.pos;
            }
            return;
        }
        let mut visible = self
            .desktop_items
            .iter()
            .filter(|item| !self.app_drawers.contains_path(&item.path))
            .map(|item| item.key.clone())
            .collect::<HashSet<_>>();
        let pointer = ctx.pointer_latest_pos();
        let pointer_blocked = desktop_pointer_is_blocked(
            ctx,
            egui::PointerButton::Primary,
            self.desktop_surface_under_pointer(ctx, desktop_rect),
        );

        if pointer_blocked {
            self.marquee_start = None;
            self.marquee_current = None;
            self.desktop_drag = None;

            let dt = ctx.input(|input| input.unstable_dt).clamp(0.0, 0.04);
            let follow = 1.0 - (-18.0 * dt).exp();
            for item in &mut self.desktop_items {
                item.visual_pos += (item.pos - item.visual_pos) * follow;
            }
            for item in &self.desktop_items {
                if !visible.contains(&item.key) {
                    continue;
                }
                paint_desktop_item(
                    ui.painter(),
                    item,
                    self.selected_desktop_items.contains(&item.key),
                    self.desktop_view.size(),
                );
            }
            return;
        }

        let primary_pressed = ctx.input(|input| input.pointer.primary_pressed());
        let primary_down = ctx.input(|input| input.pointer.primary_down());
        let primary_released = ctx.input(|input| input.pointer.primary_released());
        let ctrl = ctx.input(|input| input.modifiers.ctrl);
        let dt = ctx.input(|input| input.unstable_dt).clamp(0.0, 0.04);

        let pointer_on_icon = pointer.is_some_and(|pos| {
            self.desktop_items.iter().any(|item| {
                visible.contains(&item.key) && desktop_item_rect(item.visual_pos).contains(pos)
            })
        });

        if primary_pressed
            && pointer.is_some_and(|pos| usable.contains(pos))
            && !pointer_on_icon
            && !self.desktop_context.active()
        {
            self.marquee_start = pointer;
            self.marquee_current = pointer;
            self.selected_desktop_items.clear();
            self.desktop_drag = None;
        }

        if primary_down {
            if let (Some(start), Some(pos)) = (self.marquee_start, pointer) {
                self.marquee_current = Some(pos);
                let selection = Rect::from_two_pos(start, pos);
                self.selected_desktop_items = self
                    .desktop_items
                    .iter()
                    .filter(|item| {
                        visible.contains(&item.key)
                            && selection.intersects(desktop_item_rect(item.pos).shrink(4.0))
                    })
                    .map(|item| item.key.clone())
                    .collect();
            }
        } else if primary_released {
            self.marquee_start = None;
            self.marquee_current = None;
        }

        let mut open_path = None;
        for index in 0..self.desktop_items.len() {
            if !visible.contains(&self.desktop_items[index].key) {
                continue;
            }
            let item_rect = desktop_item_rect(self.desktop_items[index].visual_pos);
            let key = self.desktop_items[index].key.clone();
            let selected = self.selected_desktop_items.contains(&key);
            let response = ui.interact(
                item_rect,
                ui.id().with(("desktop-item", &key)),
                Sense::click_and_drag(),
            );

            if response.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if response.double_clicked() {
                open_path = Some(self.desktop_items[index].path.clone());
            } else if response.clicked() {
                if ctrl {
                    if selected {
                        self.selected_desktop_items.remove(&key);
                    } else {
                        self.selected_desktop_items.insert(key.clone());
                    }
                } else {
                    self.selected_desktop_items.clear();
                    self.selected_desktop_items.insert(key.clone());
                }
            }
            if response.drag_started() {
                if !self.selected_desktop_items.contains(&key) {
                    self.selected_desktop_items.clear();
                    self.selected_desktop_items.insert(key.clone());
                }
                if let Some(pos) = response.interact_pointer_pos() {
                    let start_positions = self
                        .desktop_items
                        .iter()
                        .filter(|item| {
                            visible.contains(&item.key)
                                && self.selected_desktop_items.contains(&item.key)
                        })
                        .map(|item| (item.key.clone(), item.pos))
                        .collect::<Vec<_>>();
                    self.desktop_drag = Some(DesktopDrag {
                        start_pointer: pos,
                        floating_positions: start_positions.clone(),
                        start_positions,
                    });
                }
            }
        }

        if let (Some(drag), Some(pos)) = (&mut self.desktop_drag, pointer) {
            let delta = pos - drag.start_pointer;
            drag.floating_positions = drag
                .start_positions
                .iter()
                .map(|(key, start_pos)| {
                    let mut next = *start_pos + delta;
                    next.x = next.x.clamp(
                        usable.left(),
                        (usable.right() - DESKTOP_ITEM_WIDTH).max(usable.left()),
                    );
                    next.y = next.y.clamp(
                        usable.top(),
                        (usable.bottom() - DESKTOP_ITEM_HEIGHT).max(usable.top()),
                    );
                    (key.clone(), next)
                })
                .collect();
            for (key, next) in &drag.floating_positions {
                if let Some(item) = self.desktop_items.iter_mut().find(|item| &item.key == key) {
                    item.visual_pos = *next;
                }
            }
        }

        let dragging_keys = self
            .desktop_drag
            .as_ref()
            .map(|drag| {
                drag.start_positions
                    .iter()
                    .map(|(key, _)| key.clone())
                    .collect::<HashSet<_>>()
            })
            .unwrap_or_default();
        let follow = 1.0 - (-18.0 * dt).exp();
        for item in &mut self.desktop_items {
            if dragging_keys.contains(&item.key) {
                continue;
            }
            item.visual_pos += (item.pos - item.visual_pos) * follow;
        }

        let selected = self.selected_desktop_items.clone();
        let drag_pointer = pointer.filter(|pos| {
            self.desktop_drag.is_some()
                && usable.contains(*pos)
                && !self.desktop_drop_blocked(ctx, desktop_rect, pointer)
        });
        let drawer_target = drag_pointer.and_then(|pos| self.app_drawers.drop_target(pos, usable));
        let drop_target = drag_pointer
            .filter(|_| drawer_target.is_none())
            .and_then(|pos| desktop_drop_target(&self.desktop_items, &selected, &visible, pos));

        if primary_released && self.desktop_drag.is_some() {
            let drag_release_positions = self
                .desktop_drag
                .as_ref()
                .map(|drag| drag.floating_positions.clone())
                .unwrap_or_default();
            let released_inside_desktop = drag_pointer.is_some();
            if let Some(id) = drawer_target.map(str::to_owned) {
                if self.add_selection_to_app_drawer(ctx, &id, &dragging_keys) {
                    visible.retain(|key| !dragging_keys.contains(key));
                }
            } else if let Some(target) = &drop_target {
                self.pending_desktop_drop = Some(PendingDesktopDrop {
                    keys: selected.iter().cloned().collect(),
                    target_key: self
                        .desktop_items
                        .iter()
                        .find(|item| item.path == target.path)
                        .map(|item| item.key.clone()),
                    target_path: target.path.clone(),
                    name: target.name.clone(),
                    app: target.kind == DesktopDropKind::OpenWithApp,
                    position: pointer.unwrap_or(usable.center()),
                });
            } else {
                let mut occupied = self
                    .desktop_items
                    .iter()
                    .filter(|item| visible.contains(&item.key) && !selected.contains(&item.key))
                    .map(|item| item.pos)
                    .collect::<Vec<_>>();
                occupied.extend(
                    self.desktop_layout
                        .reserved
                        .iter()
                        .map(|cell| desktop_grid_cell_position(cell.col, cell.row, usable)),
                );
                for item in self
                    .desktop_items
                    .iter_mut()
                    .filter(|item| visible.contains(&item.key) && selected.contains(&item.key))
                {
                    let release_pos = drag_release_positions
                        .iter()
                        .find(|(key, _)| key == &item.key)
                        .map(|(_, pos)| *pos)
                        .unwrap_or(item.pos);
                    if released_inside_desktop {
                        item.pos = snap_desktop_position(release_pos, usable, &occupied);
                        self.desktop_layout
                            .commit(&item.key, desktop_cell_at(item.pos, usable));
                    }
                    occupied.push(item.pos);
                }
            }
            self.desktop_drag = None;
            self.persist_desktop_layout();
        }

        for item in &self.desktop_items {
            if !visible.contains(&item.key) {
                continue;
            }
            paint_desktop_item(
                ui.painter(),
                item,
                self.selected_desktop_items.contains(&item.key),
                self.desktop_view.size(),
            );
        }

        if let (Some(target), Some(pos)) = (&drop_target, pointer) {
            paint_desktop_drop_target(ui.painter(), target);
            paint_desktop_drop_hint(ui.painter(), pos + vec2(14.0, 12.0), target);
        }

        if let (Some(start), Some(current)) = (self.marquee_start, self.marquee_current) {
            paint_selection_rect(ui.painter(), Rect::from_two_pos(start, current));
        }

        if let Some(path) = open_path {
            if let Some(item) = self.desktop_items.iter().find(|item| item.path == path) {
                if item.is_dir {
                    let path = item.launch_path.clone();
                    self.open_path_in_explorer(ctx, path);
                } else {
                    platform::open_path(&item.launch_path);
                }
            } else {
                platform::open_path(&path);
            }
        }
    }
}

#[cfg(test)]
mod shell_pointer_isolation_tests {
    use super::*;

    fn screen() -> Rect {
        Rect::from_min_size(Pos2::ZERO, vec2(800.0, 500.0))
    }

    fn panel() -> Rect {
        Rect::from_min_size(pos2(420.0, 90.0), vec2(300.0, 300.0))
    }

    fn pointer_event(point: Pos2, button: egui::PointerButton, pressed: bool) -> Vec<egui::Event> {
        vec![
            egui::Event::PointerMoved(point),
            egui::Event::PointerButton {
                pos: point,
                button,
                pressed,
                modifiers: egui::Modifiers::NONE,
            },
        ]
    }

    fn ownership_frame(
        ctx: &egui::Context,
        events: Vec<egui::Event>,
        button: egui::PointerButton,
    ) -> bool {
        let mut blocked = false;
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(screen()),
                events,
                ..Default::default()
            },
            |ctx| {
                let covered = ctx
                    .pointer_latest_pos()
                    .is_some_and(|pos| panel().contains(pos));
                blocked = desktop_pointer_is_blocked(ctx, button, covered);
                // The real context-menu and item passes query ownership separately.
                assert_eq!(desktop_pointer_is_blocked(ctx, button, covered), blocked);
            },
        );
        blocked
    }

    #[test]
    fn shell_origin_gestures_never_become_desktop_selection_or_context_clicks() {
        for button in [egui::PointerButton::Primary, egui::PointerButton::Secondary] {
            let ctx = egui::Context::default();
            let inside = panel().center();
            let outside = pos2(100.0, 100.0);
            assert!(ownership_frame(
                &ctx,
                pointer_event(inside, button, true),
                button
            ));
            assert!(ownership_frame(
                &ctx,
                vec![egui::Event::PointerMoved(outside)],
                button
            ));
            assert!(ownership_frame(
                &ctx,
                pointer_event(outside, button, false),
                button
            ));
            // Releasing the shell gesture must not leave the desktop disabled.
            assert!(!ownership_frame(&ctx, vec![], button));
            assert!(!ownership_frame(
                &ctx,
                pointer_event(outside, button, true),
                button
            ));
            assert!(!ownership_frame(
                &ctx,
                pointer_event(outside, button, false),
                button
            ));
        }
    }

    #[test]
    fn desktop_origin_drag_keeps_ownership_when_crossing_a_shell_panel() {
        let ctx = egui::Context::default();
        let primary = egui::PointerButton::Primary;
        let outside = pos2(100.0, 100.0);
        let inside = panel().center();
        assert!(!ownership_frame(
            &ctx,
            pointer_event(outside, primary, true),
            primary
        ));
        assert!(!ownership_frame(
            &ctx,
            vec![egui::Event::PointerMoved(inside)],
            primary
        ));
        assert!(!ownership_frame(
            &ctx,
            pointer_event(inside, primary, false),
            primary
        ));
        // A new press over the same panel belongs to that panel instead.
        assert!(ownership_frame(
            &ctx,
            pointer_event(inside, primary, true),
            primary
        ));
    }

    #[test]
    fn dismissing_a_surface_in_the_same_frame_does_not_transfer_its_press() {
        let ctx = egui::Context::default();
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(screen()),
                events: pointer_event(panel().center(), egui::PointerButton::Primary, true),
                ..Default::default()
            },
            |ctx| {
                assert!(desktop_pointer_is_blocked(
                    ctx,
                    egui::PointerButton::Primary,
                    true
                ));
                assert!(desktop_pointer_is_blocked(
                    ctx,
                    egui::PointerButton::Primary,
                    false
                ));
            },
        );
    }

    #[test]
    fn shell_padding_blocks_app_clicks_but_controls_and_exterior_stay_usable() {
        for (point, expected_app, expected_shell) in [
            (panel().left_top() + vec2(12.0, 12.0), 0, 0),
            (panel().center(), 0, 1),
            (pos2(100.0, 250.0), 1, 0),
        ] {
            let ctx = egui::Context::default();
            let mut app_clicks = 0;
            let mut shell_clicks = 0;
            for number in 0..6 {
                let events = match number {
                    4 => pointer_event(point, egui::PointerButton::Primary, true),
                    5 => pointer_event(point, egui::PointerButton::Primary, false),
                    _ => Vec::new(),
                };
                let _ = ctx.run(
                    egui::RawInput {
                        screen_rect: Some(screen()),
                        time: Some(number as f64 / 60.0),
                        events,
                        ..Default::default()
                    },
                    |ctx| {
                        egui::Area::new(egui::Id::new("shell-input-test-app"))
                            .order(egui::Order::Foreground)
                            .fixed_pos(Pos2::ZERO)
                            .movable(false)
                            .fade_in(false)
                            .constrain(false)
                            .show(ctx, |ui| {
                                ui.set_min_size(screen().size());
                                if ui
                                    .interact(screen(), ui.id().with("app-click"), Sense::click())
                                    .clicked()
                                {
                                    app_clicks += 1;
                                }
                            });
                        let overlay = egui::Area::new(egui::Id::new("shell-input-test-overlay"))
                            .order(egui::Order::Foreground)
                            .fixed_pos(Pos2::ZERO)
                            .movable(false)
                            .fade_in(false)
                            .constrain(false)
                            .sense(Sense::hover());
                        let layer = overlay.layer();
                        overlay.show(ctx, |ui| {
                            interact_shell_pointer_regions(ui, &[("panel", panel())]);
                            let control =
                                Rect::from_center_size(panel().center(), vec2(120.0, 40.0));
                            if ui
                                .interact(control, ui.id().with("shell-control"), Sense::click())
                                .clicked()
                            {
                                shell_clicks += 1;
                            }
                        });
                        ctx.move_to_top(layer);
                    },
                );
            }
            assert_eq!(
                app_clicks, expected_app,
                "covered app received a shell click"
            );
            assert_eq!(
                shell_clicks, expected_shell,
                "shield blocked its own child control"
            );
        }
    }
}
