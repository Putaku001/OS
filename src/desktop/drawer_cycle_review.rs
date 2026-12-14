// Native egui integration check. Sends RawInput through the same widgets as
// normal use; only the external picker/launcher are intercepted for fixtures.
fn drawer_cycle_review_enabled() -> bool {
    std::env::args().any(|arg| arg == "--mbs-review-drawer-cycle")
        && std::env::args().any(|arg| arg == "--mbs-review-drawers")
}

fn drawer_cycle_review_action(ctx: &egui::Context, action: &str) -> bool {
    if !drawer_cycle_review_enabled() {
        return false;
    }
    let id = egui::Id::new(("drawer-cycle-action", action));
    ctx.data_mut(|data| {
        let count = data.get_temp::<u32>(id).unwrap_or_default();
        data.insert_temp(id, count + 1);
    });
    true
}

impl DesktopApp {
    fn inject_drawer_cycle_review(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        if !drawer_cycle_review_enabled()
            || !ctx
                .data(|data| {
                    data.get_temp::<bool>(egui::Id::new("mbs-app-drawer-review-configured"))
                })
                .unwrap_or(false)
        {
            return;
        }
        let id = egui::Id::new("drawer-cycle-frame");
        let frame = ctx.data(|data| data.get_temp::<u32>(id)).unwrap_or(0);
        ctx.data_mut(|data| data.insert_temp(id, frame + 1));
        raw.time = Some(10.0 + frame as f64 / 60.0);
        raw.focused = true;
        raw.events.clear();
        ctx.request_repaint();
        let cycle = frame / 80;
        let stage = frame % 80;
        let usable = self.desktop_grid_area(ctx.screen_rect());
        let action_count = |name: &str| {
            ctx.data(|data| data.get_temp::<u32>(egui::Id::new(("drawer-cycle-action", name))))
                .unwrap_or(0)
        };
        let require = |condition: bool, message: &str| {
            if !condition {
                eprintln!("MBS_DRAWER_CYCLE failed cycle={cycle} stage={stage}: {message}");
                std::process::exit(2);
            }
        };
        if frame == 0 {
            self.app_drawers.open = None;
        }
        // Reorder inside the open grid, pull the same app out, then drag
        // its desktop icon back to the closed drawer without a menu.
        if cycle == 8 && (20..75).contains(&stage) {
            let source = PathBuf::from("__mbs_drawer_review__/app-0.lnk");
            let entries = &self.app_drawers.drawers[0].entries;
            let (cols, rows, _) = desktop_grid_metrics(usable);
            let target = desktop_grid_cell_rect(cols - 1, rows - 1, usable).center();
            let card = app_drawer_card_rect(self.app_drawers.placements(usable)[0].rect);
            let rect = self.app_drawers.overlay_rect(usable).unwrap_or(card);
            let slot = (rect.width() - 28.0) / 3.0;
            let first = rect.min + vec2(14.0 + slot * 0.5, 72.0);
            let second = first + vec2(slot, 0.0);
            if stage == 29 {
                require(
                    entries.get(1).is_some_and(|e| e.source == source),
                    "reorder failed",
                );
            }
            if stage == 35 {
                require(
                    self.app_drawers.member_drag.is_some(),
                    "member drag lost outside grid",
                );
            }
            if stage == 52 {
                require(
                    self.app_drawers.open.is_none() && entries.len() == 8,
                    "drag out failed",
                );
                require(
                    self.desktop_items.iter().any(|item| {
                        item.path == source
                            && desktop_item_rect(item.pos).contains(target)
                            && self.selected_desktop_items.contains(&item.key)
                    }),
                    "app not selected at desktop drop position",
                );
            }
            if stage == 65 {
                require(
                    entries.len() == 9 && entries.last().unwrap().source == source,
                    "app not added to existing drawer",
                );
                require(
                    self.pending_desktop_drop.is_none() && self.app_drawers.open.is_none(),
                    "existing drawer showed a menu or opened",
                );
            }
            let event = match stage {
                22 => (first, Some(true)),
                23 => (second, None),
                24 => (second, Some(false)),
                32 => (second, Some(true)),
                33 => (second + vec2(0.0, 15.0), None),
                34 => (target, None),
                35 => (target, Some(false)),
                55 => (target, Some(true)),
                56 => (target - vec2(16.0, 0.0), None),
                57 => (card.center(), None),
                58 => (card.center(), Some(false)),
                _ => return,
            };
            raw.events.push(egui::Event::PointerMoved(event.0));
            if let Some(pressed) = event.1 {
                raw.events.push(egui::Event::PointerButton {
                    pos: event.0,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            return;
        }
        if cycle == 9 {
            require(
                action_count("add") == 1,
                "add widget did not respond after reopening",
            );
            require(
                action_count("launch") == 1,
                "app widget did not respond after reopening",
            );
            eprintln!("MBS_DRAWER_CYCLE passed close_cycles=5 add=1 launch=1 outside=1 escape=1 reorder=1 drag_out=1 direct_add=1 video_active={}", self.wallpaper_animated_texture.is_some());
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        if stage == 20 {
            require(self.app_drawers.open.is_some(), "drawer did not open");
        }
        if stage == 50 {
            require(
                self.app_drawers.open.is_some() == (cycle == 5),
                "close/add did not respond",
            );
            if cycle == 5 {
                require(action_count("add") == 1, "add button did not respond");
            }
        }
        if cycle == 5 && stage == 73 {
            require(
                self.app_drawers.open.is_none() && action_count("launch") == 1,
                "entry click did not respond",
            );
        }
        let mut click = None;
        if stage == 2 || stage == 3 {
            let card = app_drawer_card_rect(self.app_drawers.placements(usable)[0].rect);
            click = Some((pos2(card.center().x, card.bottom() - 1.0), stage == 2));
        } else if stage == 30 || stage == 31 {
            let rect = self.app_drawers.overlay_rect(usable).unwrap_or_else(|| {
                // Outside press/Escape dismiss on press, so their release has
                // no overlay. The button cycles must still have one here.
                require(cycle >= 6, "drawer disappeared before the control click");
                usable
            });
            if cycle < 5 {
                click = Some((pos2(rect.right() - 22.0, rect.top() + 24.0), stage == 30));
            } else if cycle == 5 {
                click = Some((pos2(rect.right() - 53.0, rect.top() + 24.0), stage == 30));
            } else if cycle == 6 {
                // Keep clear of the first drawer card: egui expands clickable
                // hit areas slightly, so its outer margin can reopen it.
                click = Some((usable.right_bottom() - vec2(4.0, 4.0), stage == 30));
            } else {
                raw.events.push(egui::Event::Key {
                    key: egui::Key::Escape,
                    physical_key: None,
                    pressed: stage == 30,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                });
            }
        } else if cycle == 5 && (stage == 52 || stage == 53) {
            let rect = self.app_drawers.overlay_rect(usable).unwrap();
            let inset = 14.0;
            click = Some((rect.left_top() + vec2(inset + 24.0, 72.0), stage == 52));
        }
        if let Some((pos, pressed)) = click {
            raw.events.push(egui::Event::PointerMoved(pos));
            raw.events.push(egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
        }
    }
}
