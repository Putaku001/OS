//! Input checks and screenshots of the real desktop. Requires a review fixture.
use super::*;

impl DesktopApp {
    pub(in super::super) fn inject_radial_review(
        &mut self,
        ctx: &egui::Context,
        raw: &mut egui::RawInput,
    ) {
        use egui::PointerButton::{Primary, Secondary};
        let Some(mode) = std::env::args()
            .find_map(|s| s.strip_prefix("--mbs-review-radial=").map(str::to_owned))
        else {
            return;
        };
        if !std::env::args().any(|a| a == "--mbs-review=system")
            || std::env::var_os("MBS_CONFIG_DIR").is_none()
        {
            return;
        }
        let key = egui::Id::new("mbs-radial-review-frame");
        let frame = ctx.data(|d| d.get_temp::<u32>(key)).unwrap_or_default();
        ctx.data_mut(|d| d.insert_temp(key, frame + 1));
        raw.focused = true;
        raw.events
            .retain(|e| matches!(e, egui::Event::Screenshot { .. }));
        raw.time = Some(10.0 + frame as f64 / 60.);
        if frame < 5 {
            return;
        }
        let screen = ctx.screen_rect();
        let blank = screen.center() + vec2(180., -35.);
        let app = self
            .desktop_items
            .iter()
            .filter(|i| !i.is_dir)
            .nth(2)
            .map(|item| desktop_item_rect(item.visual_pos).center())
            .unwrap_or(blank);
        let mut pointer = |pos, button: Option<(egui::PointerButton, bool)>| {
            raw.events.push(egui::Event::PointerMoved(pos));
            if let Some((button, pressed)) = button {
                raw.events.push(egui::Event::PointerButton {
                    pos,
                    button,
                    pressed,
                    modifiers: Default::default(),
                });
            }
        };
        let menu = self.desktop_context.menu.as_ref();
        let slot = |command| {
            let menu = menu.expect("expected radial menu");
            let half = !matches!(menu.target, Target::Background(_));
            let (inner, outer) = interaction::rings(menu.anchor, screen, half, menu.root.len(), 5);
            if command == Command::Grid {
                return outer.pos(3);
            }
            inner.pos(
                menu.root
                    .iter()
                    .position(|item| item.command == command)
                    .unwrap(),
            )
        };
        if mode == "drawer" && std::env::args().any(|a| a == "--mbs-review-drawers") {
            ctx.request_repaint();
            let usable = self.desktop_grid_area(screen);
            let placement = self.app_drawers.placements(usable)[0];
            let card = app_drawer_card_rect(placement.rect);
            match frame {
                5 | 6 | 15 | 16 => {
                    pointer(card.center(), Some((Secondary, frame == 5 || frame == 15)))
                }
                9 | 10 => pointer(slot(Command::ResizeDrawer), Some((Primary, frame == 9))),
                13 => assert!(!self.app_drawers.drawers[0].large),
                19 | 20 => pointer(slot(Command::EditDrawer), Some((Primary, frame == 19))),
                40 | 41 => {
                    let panel = self
                        .app_drawers
                        .overlay_rect(usable)
                        .expect("drawer should be expanded");
                    pointer(
                        panel.left_top() + vec2(38., 72.),
                        Some((Secondary, frame == 40)),
                    );
                }
                44 => {
                    assert!(matches!(
                        menu.unwrap().target,
                        Target::Files { member: true, .. }
                    ));
                    pointer(slot(Command::More), None);
                }
                59 | 60 => escape(raw, frame == 59),
                63 => {
                    assert!(!self.desktop_context.active());
                    assert!(self.app_drawers.open.is_some() && !self.app_drawers.closing);
                    eprintln!("MBS_RADIAL passed drawer resize, edit, member menu, Escape");
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                _ => {}
            }
        } else if mode == "motion" {
            // Exercise the seam, a submenu swap, a leaf, and a reversal in
            // flight. No command is dispatched, even over the live desktop.
            ctx.request_repaint();
            match frame {
                5 | 6 => pointer(blank, Some((Secondary, frame == 5))),
                7..=28 => pointer(slot(Command::More), None),
                29..=50 => pointer(slot(Command::View), None),
                51..=60 => pointer(slot(Command::Grid), None),
                61..=82 => pointer(slot(Command::SortBy), None),
                83..=104 => pointer(slot(Command::Refresh), None),
                105..=110 => pointer(slot(Command::New), None),
                111..=113 => pointer(slot(Command::Display), None),
                114..=140 => pointer(slot(Command::New), None),
                141 | 142 => escape(raw, frame == 141),
                145 => {
                    assert!(!self.desktop_context.active());
                    eprintln!("MBS_RADIAL passed ring navigation and dismissal");
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                _ => {}
            }
        } else if mode == "cycle" {
            ctx.request_repaint();
            let before = ctx.data_mut(|d| {
                *d.get_temp_mut_or_insert_with(key.with("grid"), || self.desktop_view.overlays.grid)
            });
            match frame {
                5 | 6 | 18 | 19 => pointer(blank, Some((Secondary, frame == 5 || frame == 18))),
                9 | 10 | 22 | 23 => pointer(
                    slot(Command::View),
                    Some((Primary, frame == 9 || frame == 22)),
                ),
                12 | 13 | 25 | 26 => {
                    assert!(matches!(menu.unwrap().target, Target::Background(_)));
                    pointer(
                        slot(Command::Grid),
                        Some((Primary, frame == 12 || frame == 25)),
                    );
                }
                15 | 28 => {
                    assert!(!self.desktop_context.active());
                    assert_eq!(
                        self.desktop_view.overlays.grid,
                        if frame == 15 { !before } else { before }
                    );
                }
                30 | 31 => pointer(app, Some((Secondary, frame == 30))),
                34 => {
                    assert!(matches!(menu.unwrap().target, Target::Files { .. }));
                    assert_eq!(self.selected_desktop_items.len(), 1);
                    pointer(slot(Command::More), None);
                }
                48 | 49 => pointer(blank, Some((Primary, frame == 48))),
                52 => {
                    assert!(!self.desktop_context.active());
                    assert_eq!(self.selected_desktop_items.len(), 1);
                    assert!(self.marquee_start.is_none());
                }
                54 | 55 => pointer(app, Some((Secondary, frame == 54))),
                58 | 59 => pointer(slot(Command::Rename), Some((Primary, frame == 58))),
                63 | 64 => {
                    if frame == 63 {
                        assert!(self.desktop_context.editor.is_some());
                    }
                    escape(raw, frame == 63);
                }
                66 => {
                    assert!(!self.desktop_context.active());
                    eprintln!("MBS_RADIAL passed desktop, submenu, grid toggle and restore, file, outside dismissal, rename and cancel");
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                _ => {}
            }
        } else if frame <= 6 {
            let pos = match mode.as_str() {
                "file" | "more" | "extensions" => app,
                "edge" => screen.right_top() + vec2(-4., 4.),
                _ => blank,
            };
            pointer(pos, Some((Secondary, frame == 5)));
        } else if frame >= 10 && menu.is_some() {
            let command = match mode.as_str() {
                "apps" | "extensions" => Command::Apps,
                "more" => Command::More,
                "new" => Command::New,
                "view" | "edge" => Command::View,
                _ => return,
            };
            pointer(slot(command), None);
        }
    }
}

fn escape(raw: &mut egui::RawInput, pressed: bool) {
    raw.events.push(egui::Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Default::default(),
    });
}
