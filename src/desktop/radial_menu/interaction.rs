use super::*;
mod motion;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Hit {
    outer: bool,
    slot: usize,
}

#[derive(Default)]
pub(super) struct Navigation {
    // Indices into the original tree remain stable while paging. Only two
    // rings are drawn, even for deeply nested Windows extension commands.
    branch: Vec<(usize, usize)>,
    hover: Option<Hit>,
    since: f64,
    pressed: Option<Hit>,
    keyboard: Option<Hit>,
    motion: motion::Motion,
}

impl Navigation {
    fn back(&mut self) -> bool {
        self.keyboard = None;
        self.hover = None;
        self.branch.pop().is_some()
    }

    fn open(&mut self, hit: Hit, index: usize, cmd: Command) {
        match cmd {
            Command::Back => {
                self.back();
            }
            Command::Previous | Command::Next => {
                if let Some((_, page)) = self.branch.last_mut() {
                    if cmd == Command::Next {
                        *page += 1;
                    } else {
                        *page = page.saturating_sub(1);
                    }
                }
            }
            _ => {
                if !hit.outer {
                    self.branch.clear();
                }
                self.branch.push((index, 0));
            }
        }
        self.hover = None;
        self.keyboard = None;
    }
}

pub(super) fn rings(
    anchor: Pos2,
    screen: Rect,
    half: bool,
    count: usize,
    outer_count: usize,
) -> (Ring, Ring) {
    // Reserve the second band up front so opening it never shifts the first.
    let scale = (screen.height().min(screen.width()) / 314.0).min(1.0);
    let margin = 155.0 * scale;
    let left = half && anchor.x + margin > screen.right();
    let y = anchor
        .y
        .clamp(screen.top() + margin, screen.bottom() - margin);
    let back = 25.0 * scale;
    let offset = if half {
        ((anchor.y - y).abs() - 36.0 * scale).clamp(0.0, 40.0 * scale)
    } else {
        0.0
    };
    let x = if !half {
        anchor
            .x
            .clamp(screen.left() + margin, screen.right() - margin)
    } else if left {
        (anchor.x - offset).clamp(screen.left() + margin, screen.right() - back)
    } else {
        (anchor.x + offset).clamp(screen.left() + back, screen.right() - margin)
    };
    let inner = Ring {
        center: pos2(x, y),
        radius: 80.0 * scale,
        width: 41.0 * scale,
        count,
        half,
        left,
    };
    (
        inner,
        Ring {
            radius: 129.0 * scale,
            width: 40.0 * scale,
            count: outer_count,
            ..inner
        },
    )
}

struct Slot<'a> {
    index: usize,
    item: &'a Item,
}

fn page_slots<'a>(
    root: &'a [Item],
    branch: &[(usize, usize)],
    half: bool,
    nav: &'a [Item; 3],
) -> Vec<Slot<'a>> {
    let mut entries = root;
    for &(index, _) in branch {
        let Some(next) = entries.get(index) else {
            return vec![];
        };
        entries = &next.children;
    }
    let Some(&(_, page)) = branch.last() else {
        return vec![];
    };
    let mut slots = Vec::new();
    let limit = if half { 10 } else { 18 };
    let nested = usize::from(branch.len() > 1);
    let per_page = if entries.len() + nested > limit {
        limit - nested - 2
    } else {
        limit - nested
    };
    let start = page * per_page;
    if nested == 1 {
        slots.push(Slot {
            index: 0,
            item: &nav[0],
        });
    }
    if start > 0 {
        slots.push(Slot {
            index: 0,
            item: &nav[1],
        });
    }
    slots.extend(
        entries
            .iter()
            .enumerate()
            .skip(start)
            .take(per_page)
            .map(|(index, item)| Slot { index, item }),
    );
    if start + per_page < entries.len() {
        slots.push(Slot {
            index: 0,
            item: &nav[2],
        });
    }
    slots
}

pub(super) enum Outcome {
    Stay,
    Dismiss,
    Invoke(Command),
}

impl Menu {
    pub(super) fn show(
        &mut self,
        ctx: &egui::Context,
        screen: Rect,
        palette: SystemSurfacePalette,
    ) -> Outcome {
        let (pointer, down, release, now, focused) = ctx.input(|i| {
            (
                i.pointer.latest_pos(),
                i.pointer.primary_down(),
                i.pointer.primary_released(),
                i.time,
                i.focused,
            )
        });
        if !focused {
            return Outcome::Dismiss;
        }
        if !down && !release {
            if let Some(entries) = self.shell.as_mut().and_then(ShellMenu::poll) {
                self.attach_shell_entries(ctx, entries);
            }
        }
        let nav = &mut self.navigation;
        let fresh = nav.motion.is_new();
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            return Outcome::Dismiss;
        }
        if !fresh && ctx.input(|i| i.pointer.secondary_clicked()) {
            return Outcome::Dismiss;
        }
        let half = !matches!(self.target, Target::Background(_));
        let pagination = [
            Item::new(Command::Back, icon::ARROW_U_UP_LEFT, "Volver"),
            Item::new(Command::Previous, icon::CARET_LEFT, "Página anterior"),
            Item::new(Command::Next, icon::CARET_RIGHT, "Página siguiente"),
        ];
        if ctx.input(|i| i.pointer.delta() != Vec2::ZERO || i.pointer.any_pressed()) {
            nav.keyboard = None;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
            if let Some(&(index, _)) = nav.branch.last() {
                nav.back();
                if nav.branch.is_empty() {
                    nav.keyboard = Some(Hit {
                        outer: false,
                        slot: index,
                    });
                }
            }
        }
        let slots = page_slots(&self.root, &nav.branch, half, &pagination);
        let (inner, outer) = rings(self.anchor, screen, half, self.root.len(), slots.len());
        let get = |hit: Hit| -> Option<(usize, &Item)> {
            if hit.outer {
                slots.get(hit.slot).map(|s| (s.index, s.item))
            } else {
                self.root.get(hit.slot).map(|item| (hit.slot, item))
            }
        };
        let mouse = pointer.and_then(|pos| {
            outer
                .hit(pos)
                .map(|slot| Hit { outer: true, slot })
                .or_else(|| inner.hit(pos).map(|slot| Hit { outer: false, slot }))
        });
        let step = ctx.input(|i| {
            if i.key_pressed(egui::Key::ArrowUp) || i.raw_scroll_delta.y > 0.0 {
                -1
            } else if i.key_pressed(egui::Key::ArrowDown)
                || i.key_pressed(egui::Key::Tab)
                || i.raw_scroll_delta.y < 0.0
            {
                1
            } else {
                0
            }
        });
        if step != 0 {
            let count = if slots.is_empty() {
                inner.count
            } else {
                outer.count
            };
            let current = nav
                .keyboard
                .or(mouse)
                .filter(|h| h.outer == !slots.is_empty());
            let start = current.map_or(if step > 0 { -1 } else { 0 }, |hit| hit.slot as i32);
            let slot = (start + step).rem_euclid(count as i32) as usize;
            nav.keyboard = Some(Hit {
                outer: !slots.is_empty(),
                slot,
            });
        }
        let hit = nav.keyboard.or(mouse);
        if nav.hover != hit {
            nav.since = now;
            nav.hover = hit;
        }
        if ctx.input(|i| i.pointer.primary_pressed()) {
            nav.pressed = mouse;
            if mouse.is_none() {
                return Outcome::Dismiss;
            }
        }
        let click = release
            && nav.pressed.take().is_some_and(|p| Some(p) == mouse)
            && ctx.input(|i| i.pointer.primary_clicked());
        let enter =
            ctx.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Space));
        let right = ctx.input(|i| i.key_pressed(egui::Key::ArrowRight));
        let layer = egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("desktop-context-menu"));
        // A transparent input layer protects the wallpaper, the shelf and
        // neighboring icons even when a primary click dismisses the menu.
        egui::Area::new(layer.id)
            .order(layer.order)
            .movable(false)
            .fade_in(false)
            .constrain(false)
            .interactable(true)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                ui.allocate_exact_size(screen.size(), Sense::click_and_drag());
            });
        ctx.move_to_top(layer);
        let painter = ctx.layer_painter(layer);
        let parent = nav.branch.first().map(|(index, _)| *index);
        let inner_hover = hit.filter(|h| !h.outer).map(|h| h.slot).or(parent);
        let outer_hover = hit.filter(|h| h.outer).map(|h| h.slot);
        // Animation changes the paint only. Hit testing and click ownership
        // always use the current command tree and the final geometry above.
        let frame = nav.motion.frame(&painter, palette, now);
        nav.motion.rings(
            &frame,
            inner,
            outer,
            &self.root,
            &slots,
            [inner_hover, outer_hover],
        );
        let tooltip = hit.and_then(|h| {
            let (_, item) = get(h)?;
            let ring = if h.outer { outer } else { inner };
            let label = if self.loading && item.command == Command::Apps {
                "Buscando aplicaciones…"
            } else {
                &item.label
            };
            Some((ring.pos(h.slot), label, !item.children.is_empty()))
        });
        nav.motion.label(
            &frame,
            screen,
            if slots.is_empty() { inner } else { outer },
            tooltip,
        );
        let Some(hit) = hit else { return Outcome::Stay };
        let Some((index, item)) = get(hit) else {
            return Outcome::Stay;
        };
        // Leave the outer band available while crossing a neighboring wedge.
        // Resting on a leaf retracts the previous submenu.
        let dwell = !hit.outer && nav.keyboard.is_none() && parent != Some(index) && !down;
        let opens = item.enabled && !item.children.is_empty();
        if dwell && (opens || parent.is_some()) {
            let remaining = 0.16 - (now - nav.since).max(0.0);
            if remaining > 0.0 {
                ctx.request_repaint_after(Duration::from_secs_f64(remaining));
            } else if !opens {
                nav.branch.clear();
                ctx.request_repaint();
            }
        }
        if !item.enabled {
            return Outcome::Stay;
        }
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        if !item.children.is_empty() {
            if click || enter || right || (dwell && now - nav.since >= 0.16) {
                nav.open(hit, index, item.command);
                if enter || right {
                    nav.keyboard = Some(Hit {
                        outer: true,
                        slot: 0,
                    });
                }
                ctx.request_repaint();
            }
        } else if click || enter {
            match item.command {
                Command::Back | Command::Next | Command::Previous => {
                    nav.open(hit, index, item.command);
                    ctx.request_repaint();
                }
                cmd => return Outcome::Invoke(cmd),
            }
        }
        Outcome::Stay
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_pages_preserve_indices_in_nested_submenus() {
        let controls =
            [Command::Back, Command::Previous, Command::Next].map(|cmd| Item::new(cmd, "", ""));
        let commands: Vec<_> = (1..=39)
            .map(|id| Item::new(Command::Shell(id), "", ""))
            .collect();
        let nested = Item::new(Command::Apps, "", "").with(commands);
        let root = [Item::new(Command::More, "", "").with(vec![nested])];
        for half in [true, false] {
            let mut nav = Navigation::default();
            nav.open(
                Hit {
                    outer: false,
                    slot: 0,
                },
                0,
                Command::More,
            );
            let outer = Hit {
                outer: true,
                slot: 0,
            };
            nav.open(outer, 0, Command::Apps);
            let mut ids = Vec::new();
            loop {
                let page = page_slots(&root, &nav.branch, half, &controls);
                assert!(page.len() <= if half { 10 } else { 18 });
                assert_eq!(page[0].item.command, Command::Back);
                for slot in &page {
                    if let Command::Shell(id) = slot.item.command {
                        assert_eq!(slot.index as u32 + 1, id);
                        ids.push(id);
                    }
                }
                if page.last().unwrap().item.command != Command::Next {
                    break;
                }
                nav.open(outer, 0, Command::Next);
            }
            assert_eq!(ids, (1..=39).collect::<Vec<_>>());
            nav.open(outer, 0, Command::Previous);
            nav.open(outer, 0, Command::Back);
            assert_eq!(nav.branch, vec![(0, 0)]);
        }
    }
}
