#[derive(Clone, Default)]
struct WallpaperPointerRoute {
    last: Option<[f32; 2]>,
    pressed: [bool; 2],
    primary_origin: Option<Pos2>,
}

impl DesktopApp {
    fn forward_wallpaper_input(&self, ctx: &egui::Context) {
        let id = egui::Id::new("interactive-wallpaper-pointer");
        let Some(player) = self
            .wallpaper_player
            .as_ref()
            .filter(|player| player.is_interactive())
        else {
            ctx.data_mut(|data| data.remove::<WallpaperPointerRoute>(id));
            return;
        };
        let mut route = ctx
            .data(|data| data.get_temp::<WallpaperPointerRoute>(id))
            .unwrap_or_default();
        let (mut events, pointer, focused) = ctx.input(|input| {
            (
                input.events.clone(),
                input.pointer.latest_pos(),
                input.viewport().focused.unwrap_or(true),
            )
        });
        if focused {
            if let Some(pointer) = pointer {
                events.push(egui::Event::PointerMoved(pointer));
            }
        } else {
            events.push(egui::Event::PointerGone);
        }
        let primary_owner_blocked = ctx
            .data(|data| {
                data.get_temp::<DesktopPointerOwner>(egui::Id::new((
                    "desktop-pointer-owner",
                    egui::PointerButton::Primary as usize,
                )))
            })
            .is_some_and(|owner| owner.blocked);
        let output = route_wallpaper_pointer(
            &mut route,
            &events,
            self.wallpaper_screen_rect,
            |position| {
                !focused
                    || primary_owner_blocked
                    || self.desktop_drag.is_some()
                    || self.desktop_surface_at_pointer(
                        ctx,
                        self.wallpaper_screen_rect,
                        Some(position),
                    )
                    || (!self.desktop_view.icons_hidden
                        && self.desktop_items.iter().any(|item| {
                            !self.app_drawers.contains_path(&item.path)
                                && desktop_item_rect(item.visual_pos).contains(position)
                        }))
            },
        );
        for event in output {
            player.send_input(event);
        }
        ctx.data_mut(|data| data.insert_temp(id, route));
    }
}

fn route_wallpaper_pointer(
    route: &mut WallpaperPointerRoute,
    events: &[egui::Event],
    desktop: Rect,
    blocked: impl Fn(Pos2) -> bool,
) -> Vec<crate::wallpaper_player::WallpaperInput> {
    use crate::wallpaper_player::WallpaperInput;
    let mut output = Vec::new();
    let normalize = |position: Pos2| {
        [
            (position.x - desktop.left()) / desktop.width(),
            (position.y - desktop.top()) / desktop.height(),
        ]
    };
    let allowed = |position| desktop.contains(position) && !blocked(position);
    for event in events {
        match *event {
            egui::Event::PointerMoved(position) if allowed(position) => {
                if route.pressed[0]
                    && route
                        .primary_origin
                        .is_some_and(|origin| origin.distance(position) > 6.0)
                {
                    // Primary down is deferred until we know this is a click.
                    // A marquee never sends a press/release pair to the page.
                    route.pressed[0] = false;
                    route.primary_origin = None;
                }
                let point = normalize(position);
                if route.last != Some(point) {
                    output.push(WallpaperInput::Move(point));
                    route.last = Some(point);
                }
            }
            egui::Event::PointerMoved(_) | egui::Event::PointerGone => {
                route.primary_origin = None;
                for (index, button) in [0, 2].into_iter().enumerate() {
                    if std::mem::take(&mut route.pressed[index]) && index != 0 {
                        output.push(WallpaperInput::Button {
                            position: [-1.0, -1.0],
                            button,
                            pressed: false,
                        });
                    }
                }
                if route.last.take().is_some() {
                    output.push(WallpaperInput::Leave);
                }
            }
            egui::Event::PointerButton {
                pos,
                button,
                pressed,
                ..
            } if matches!(
                button,
                egui::PointerButton::Primary | egui::PointerButton::Middle
            ) =>
            {
                let index = usize::from(button == egui::PointerButton::Middle);
                if pressed {
                    route.pressed[index] = allowed(pos);
                    if index == 0 {
                        route.primary_origin = route.pressed[0].then_some(pos);
                    }
                    if route.pressed[index] {
                        let position = normalize(pos);
                        output.push(WallpaperInput::Move(position));
                        if index != 0 {
                            output.push(WallpaperInput::Button {
                                position,
                                button: 2,
                                pressed: true,
                            });
                        }
                        route.last = Some(position);
                    }
                } else {
                    let origin = if index == 0 {
                        route.primary_origin.take()
                    } else {
                        None
                    };
                    let dragged = origin.is_some_and(|origin| origin.distance(pos) > 6.0);
                    if std::mem::take(&mut route.pressed[index]) {
                        if index == 0 {
                            if let Some(origin) = origin.filter(|_| allowed(pos) && !dragged) {
                                output.push(WallpaperInput::Button {
                                    position: normalize(origin),
                                    button: 0,
                                    pressed: true,
                                });
                                output.push(WallpaperInput::Button {
                                    position: normalize(pos),
                                    button: 0,
                                    pressed: false,
                                });
                            }
                            continue;
                        }
                        output.push(WallpaperInput::Button {
                            position: if allowed(pos) && !dragged {
                                normalize(pos)
                            } else {
                                [-1.0, -1.0]
                            },
                            button: if index == 0 { 0 } else { 2 },
                            pressed: false,
                        });
                    }
                }
            }
            egui::Event::MouseWheel { delta, unit, .. } => {
                if let Some(position) = route.last {
                    let scale = match unit {
                        egui::MouseWheelUnit::Point => 1.0,
                        egui::MouseWheelUnit::Line => 40.0,
                        egui::MouseWheelUnit::Page => desktop.height(),
                    };
                    output.push(WallpaperInput::Wheel {
                        position,
                        delta: [delta.x * scale, delta.y * scale],
                    });
                }
            }
            _ => {}
        }
    }
    output
}

#[cfg(test)]
mod wallpaper_input_tests {
    use super::*;
    use crate::wallpaper_player::WallpaperInput;

    fn button(position: Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos: position,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
    }

    #[test]
    fn clicks_map_to_web_coordinates_and_ui_clicks_never_leak() {
        let desktop = Rect::from_min_size(pos2(10.0, 20.0), vec2(1000.0, 500.0));
        let mut route = WallpaperPointerRoute::default();
        let pos = desktop.center();
        let events = [button(pos, true), button(pos, false)];
        let delivered = route_wallpaper_pointer(&mut route, &events, desktop, |_| false);
        assert_eq!(
            delivered[1],
            WallpaperInput::Button {
                position: [0.5, 0.5],
                button: 0,
                pressed: true
            }
        );
        assert_eq!(
            delivered[2],
            WallpaperInput::Button {
                position: [0.5, 0.5],
                button: 0,
                pressed: false
            }
        );
        assert!(route_wallpaper_pointer(&mut route, &events, desktop, |_| true).is_empty());
    }

    #[test]
    fn dragging_from_ui_cannot_start_html_click_and_leaving_cancels_press() {
        let desktop = Rect::from_min_size(Pos2::ZERO, vec2(100.0, 100.0));
        let mut route = WallpaperPointerRoute::default();
        let events = [
            button(pos2(10.0, 10.0), true),
            button(pos2(80.0, 80.0), false),
        ];
        let output = route_wallpaper_pointer(&mut route, &events, desktop, |p| p.x < 20.0);
        assert!(output.is_empty());
        let events = [button(pos2(80.0, 80.0), true), egui::Event::PointerGone];
        let output = route_wallpaper_pointer(&mut route, &events, desktop, |_| false);
        assert!(!output
            .iter()
            .any(|event| matches!(event, WallpaperInput::Button { button: 0, .. })));
        assert!(!route.pressed[0]);
    }

    #[test]
    fn desktop_drag_cancels_html_click_while_small_click_motion_stays_interactive() {
        let desktop = Rect::from_min_size(Pos2::ZERO, vec2(200.0, 200.0));
        let mut route = WallpaperPointerRoute::default();
        route_wallpaper_pointer(
            &mut route,
            &[button(pos2(20.0, 20.0), true)],
            desktop,
            |_| false,
        );
        let drag = route_wallpaper_pointer(
            &mut route,
            &[
                egui::Event::PointerMoved(pos2(150.0, 150.0)),
                button(pos2(150.0, 150.0), false),
            ],
            desktop,
            |_| false,
        );
        assert!(drag.contains(&WallpaperInput::Move([0.75, 0.75])));
        assert!(!drag
            .iter()
            .any(|event| matches!(event, WallpaperInput::Button { button: 0, .. })));
        assert!(!drag.contains(&WallpaperInput::Button {
            position: [0.75, 0.75],
            button: 0,
            pressed: false
        }));
        let click = route_wallpaper_pointer(
            &mut route,
            &[
                button(pos2(20.0, 20.0), true),
                button(pos2(23.0, 22.0), false),
            ],
            desktop,
            |_| false,
        );
        assert!(click.contains(&WallpaperInput::Button {
            position: [0.115, 0.11],
            button: 0,
            pressed: false
        }));
    }
}
