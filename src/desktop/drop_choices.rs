#[derive(Clone)]
struct PendingDesktopDrop {
    keys: Vec<String>,
    target_key: Option<String>,
    target_path: PathBuf,
    name: String,
    app: bool,
    position: Pos2,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DesktopDropChoice {
    Open,
    Create,
    Cancel,
}

fn desktop_drop_options(pending: &PendingDesktopDrop) -> [(DesktopDropChoice, String); 3] {
    [
        (
            DesktopDropChoice::Open,
            if pending.app {
                format!("Abrir con {}", truncate_label(&pending.name, 24))
            } else {
                "Abrir".into()
            },
        ),
        (DesktopDropChoice::Create, "Crear cajón".into()),
        (DesktopDropChoice::Cancel, "Cancelar".into()),
    ]
}

impl DesktopApp {
    fn paint_desktop_drop_choices(&mut self, ctx: &egui::Context, screen: Rect) {
        let Some(pending) = self.pending_desktop_drop.clone() else {
            return;
        };
        let size = vec2(260.0_f32.min(screen.width()), 126.0);
        let position = pos2(
            pending
                .position
                .x
                .clamp(screen.left(), (screen.right() - size.x).max(screen.left())),
            pending
                .position
                .y
                .clamp(screen.top(), (screen.bottom() - size.y).max(screen.top())),
        );
        let bounds = Rect::from_min_size(position, size);
        let mut action = None;
        if ctx.input(|input| {
            input.key_pressed(egui::Key::Escape)
                || (input.pointer.primary_pressed()
                    && input
                        .pointer
                        .latest_pos()
                        .is_some_and(|point| !bounds.contains(point)))
        }) {
            action = Some(DesktopDropChoice::Cancel);
        }
        let layer = egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("desktop-drop-choices"),
        );
        egui::Area::new(layer.id)
            .order(layer.order)
            .fixed_pos(position)
            .movable(false)
            .show(ctx, |ui| {
                self.paint_app_drawer_glass(ui.painter(), bounds, 12.0, true);
                egui::Frame::none()
                    .rounding(12.0)
                    .inner_margin(8.0)
                    .show(ui, |ui| {
                        for (choice, label) in desktop_drop_options(&pending) {
                            if ui
                                .add_sized(
                                    vec2(size.x - 16.0, 30.0),
                                    egui::Button::new(
                                        egui::RichText::new(label)
                                            .color(self.app_drawer_ink(bounds)),
                                    )
                                    .frame(false),
                                )
                                .clicked()
                            {
                                action = Some(choice);
                            }
                        }
                    });
            });
        ctx.move_to_top(layer);
        if let Some(action) = action {
            self.pending_desktop_drop = None;
            let mut selected = pending.keys.iter().cloned().collect::<HashSet<_>>();
            match action {
                DesktopDropChoice::Create => {
                    if let Some(key) = pending.target_key {
                        selected.insert(key);
                    }
                    self.selected_desktop_items = selected;
                    self.create_app_drawer(ctx, pending.position);
                }
                DesktopDropChoice::Open => {
                    if pending.app {
                        let paths = self
                            .desktop_items
                            .iter()
                            .filter(|item| selected.contains(&item.key))
                            .map(|item| item.path.clone())
                            .collect::<Vec<_>>();
                        platform::open_with_app(&pending.target_path, &paths);
                    } else {
                        platform::open_path(&pending.target_path);
                    }
                }
                DesktopDropChoice::Cancel => {}
            }
        }
    }
}

#[cfg(test)]
mod desktop_drop_choice_tests {
    use super::*;
    #[test]
    fn files_and_apps_offer_only_open_create_and_cancel() {
        let mut pending = PendingDesktopDrop {
            keys: vec!["a".into()],
            target_key: Some("b".into()),
            target_path: PathBuf::from("b"),
            name: "Warp".into(),
            app: false,
            position: Pos2::ZERO,
        };
        for (app, label) in [(false, "Abrir"), (true, "Abrir con Warp")] {
            pending.app = app;
            assert_eq!(
                desktop_drop_options(&pending),
                [
                    (DesktopDropChoice::Open, label.into()),
                    (DesktopDropChoice::Create, "Crear cajón".into()),
                    (DesktopDropChoice::Cancel, "Cancelar".into()),
                ]
            );
        }
    }
}
