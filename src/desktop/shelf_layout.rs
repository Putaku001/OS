// One coordinate system for all shelf components and the surfaces they open.
#[derive(Clone, Copy)]
struct ShelfLayout {
    bar: Rect,
    apps: Rect,
    assistant: Rect,
    tray: Rect,
    music: Option<Rect>,
    slot: f32,
}

fn shelf_is_vertical(edge: settings_app::TaskbarEdgePosition) -> bool {
    matches!(
        edge,
        settings_app::TaskbarEdgePosition::Left | settings_app::TaskbarEdgePosition::Right
    )
}

fn shelf_thickness(desktop: Rect, settings: settings_app::AppliedTaskbarSettings) -> f32 {
    let vertical = shelf_is_vertical(settings.edge_position);
    let (axis, cross) = if vertical {
        (desktop.height(), desktop.width())
    } else {
        (desktop.width(), desktop.height())
    };
    (TASKBAR_HEIGHT * settings.size / 100.0)
        .clamp(42.0, 76.0)
        .min(axis / 10.0)
        .min(cross * 0.4)
        .max(1.0)
}

fn shelf_layout(
    desktop: Rect,
    settings: settings_app::AppliedTaskbarSettings,
    count: usize,
    music: bool,
) -> ShelfLayout {
    let vertical = shelf_is_vertical(settings.edge_position);
    let height = shelf_thickness(desktop, settings);
    let scale = height / TASKBAR_HEIGHT;
    let slot = (ICON_SLOT * settings.icon_scale / 100.0).clamp(height * 0.70, height * 1.08);
    let margin = if settings.floating { 14.0 * scale } else { 0.0 };
    let gap = 8.0 * scale;
    let (begin, end) = if vertical {
        (desktop.top() + margin, desktop.bottom() - margin)
    } else {
        (desktop.left() + margin, desktop.right() - margin)
    };
    let length = (end - begin).max(1.0);
    let music_length = if music { height + gap } else { 0.0 };
    let assistant_length = if vertical { 104.0 } else { 192.0 } * scale;
    let tray_length = if vertical { 178.0 } else { 252.0 } * scale;
    let app_padding = height * 0.64;
    let app_min = (slot * count.clamp(1, 2) as f32 + app_padding).min(length * 0.4);
    let fit = ((length - app_min - music_length - gap * 2.0) / (assistant_length + tray_length))
        .clamp(0.0, 1.0);
    let assistant_end = begin + assistant_length * fit;
    let tray_begin = end - tray_length * fit;
    let music_begin = tray_begin - music_length;
    let apps_begin = assistant_end + gap;
    let apps_end = (music_begin - gap).max(apps_begin + 1.0);
    let visible_items = (((apps_end - apps_begin - app_padding) / slot) + 0.0001)
        .floor()
        .max(1.0);
    let app_length = (count.max(1) as f32).min(visible_items) * slot + app_padding;
    let axis_center = if vertical {
        desktop.center().y
    } else {
        desktop.center().x
    };
    let center_min = apps_begin + app_length * 0.5;
    let app_center = axis_center.clamp(center_min, (apps_end - app_length * 0.5).max(center_min));
    let cross = match settings.edge_position {
        settings_app::TaskbarEdgePosition::Top => desktop.top() + margin + height * 0.5,
        settings_app::TaskbarEdgePosition::Bottom => desktop.bottom() - margin - height * 0.5,
        settings_app::TaskbarEdgePosition::Left => desktop.left() + margin + height * 0.5,
        settings_app::TaskbarEdgePosition::Right => desktop.right() - margin - height * 0.5,
    };
    let rect = |start: f32, finish: f32| {
        if vertical {
            Rect::from_center_size(
                pos2(cross, (start + finish) * 0.5),
                vec2(height, (finish - start).max(1.0)),
            )
            .intersect(desktop)
        } else {
            Rect::from_center_size(
                pos2((start + finish) * 0.5, cross),
                vec2((finish - start).max(1.0), height),
            )
            .intersect(desktop)
        }
    };
    let apps = rect(app_center - app_length * 0.5, app_center + app_length * 0.5);
    ShelfLayout {
        bar: if settings.mode == settings_app::TaskbarMode::FullBar {
            rect(begin, end)
        } else {
            apps
        },
        apps,
        assistant: rect(begin, assistant_end),
        tray: rect(tray_begin, end),
        music: music.then(|| rect(music_begin, music_begin + height)),
        slot,
    }
}

fn reveal_from_edge(
    rect: Rect,
    desktop: Rect,
    edge: settings_app::TaskbarEdgePosition,
    reveal: f32,
) -> Rect {
    let offset = match edge {
        settings_app::TaskbarEdgePosition::Top => vec2(0.0, desktop.top() - rect.bottom() - 6.0),
        settings_app::TaskbarEdgePosition::Bottom => vec2(0.0, desktop.bottom() - rect.top() + 6.0),
        settings_app::TaskbarEdgePosition::Left => vec2(desktop.left() - rect.right() - 6.0, 0.0),
        settings_app::TaskbarEdgePosition::Right => vec2(desktop.right() - rect.left() + 6.0, 0.0),
    };
    rect.translate(offset * (1.0 - reveal.clamp(0.0, 1.0)))
}

fn edge_popup_rect(
    desktop: Rect,
    anchor: Rect,
    edge: settings_app::TaskbarEdgePosition,
    requested: Vec2,
    reveal: f32,
) -> Rect {
    let gap = 10.0;
    let available = reserve_taskbar_space(desktop.shrink(10.0), anchor, edge, gap);
    let size = requested.min(available.size()).max(Vec2::splat(1.0));
    let center_min = available.min + size * 0.5;
    let center_max = (available.max - size * 0.5).max(center_min);
    let center = anchor.center().clamp(center_min, center_max);
    let start = match edge {
        settings_app::TaskbarEdgePosition::Top => pos2(center.x - size.x * 0.5, available.top()),
        settings_app::TaskbarEdgePosition::Bottom => {
            pos2(center.x - size.x * 0.5, available.bottom() - size.y)
        }
        settings_app::TaskbarEdgePosition::Left => pos2(available.left(), center.y - size.y * 0.5),
        settings_app::TaskbarEdgePosition::Right => {
            pos2(available.right() - size.x, center.y - size.y * 0.5)
        }
    };
    let motion = match edge {
        settings_app::TaskbarEdgePosition::Top => vec2(0.0, -8.0),
        settings_app::TaskbarEdgePosition::Bottom => vec2(0.0, 8.0),
        settings_app::TaskbarEdgePosition::Left => vec2(-8.0, 0.0),
        settings_app::TaskbarEdgePosition::Right => vec2(8.0, 0.0),
    } * (1.0 - reveal.clamp(0.0, 1.0));
    let position = (start + motion).clamp(available.min, (available.max - size).max(available.min));
    Rect::from_min_max(position, (position + size).min(available.max))
}

impl DesktopApp {
    fn shelf_layout(&self, desktop: Rect) -> ShelfLayout {
        shelf_layout(
            desktop,
            self.taskbar_settings,
            self.taskbar_visual_count(),
            self.music_available(),
        )
    }

    fn desktop_grid_area(&self, desktop: Rect) -> Rect {
        // Icons keep clear of the chosen edge even while the shelf auto-hides.
        reserve_taskbar_space(
            desktop,
            self.shelf_layout(desktop).bar,
            self.taskbar_settings.edge_position,
            8.0,
        )
    }
}

fn shelf_edge_zone(
    desktop: Rect,
    pointer: Pos2,
    edge: settings_app::TaskbarEdgePosition,
) -> Option<FullscreenEdgeZone> {
    if !taskbar_edge_hit(desktop, pointer, edge) {
        return None;
    }
    let fraction = if shelf_is_vertical(edge) {
        (pointer.y - desktop.top()) / desktop.height().max(1.0)
    } else {
        (pointer.x - desktop.left()) / desktop.width().max(1.0)
    };
    Some(if fraction < 0.30 {
        FullscreenEdgeZone::Assistant
    } else if fraction > 0.70 {
        FullscreenEdgeZone::Tray
    } else {
        FullscreenEdgeZone::Taskbar
    })
}

fn desktop_repaint_interval(fps: u32, active: bool, media: bool) -> Duration {
    if active {
        Duration::from_secs_f64(1.0 / fps.max(1) as f64)
    } else if media {
        Duration::from_secs_f64(1.0 / fps.clamp(1, 30) as f64)
    } else {
        Duration::from_millis(250)
    }
}

fn dock_axis_start(viewport: Rect, vertical: bool, length: f32, slot: f32, scroll: f32) -> f32 {
    let (begin, end) = if vertical {
        (viewport.top(), viewport.bottom())
    } else {
        (viewport.left(), viewport.right())
    };
    let max_scroll = (length - (end - begin)).max(0.0);
    if max_scroll > 0.0 {
        begin + slot * 0.5 - scroll.clamp(0.0, max_scroll)
    } else {
        (begin + end - length + slot) * 0.5
    }
}

#[cfg(test)]
mod shelf_layout_tests {
    use super::*;
    use settings_app::TaskbarEdgePosition::*;

    #[test]
    fn overflowing_docks_reach_first_and_last_apps_without_smaller_icon_targets() {
        for vertical in [false, true] {
            let viewport = Rect::from_min_size(
                pos2(40.0, 80.0),
                if vertical {
                    vec2(56.0, 180.0)
                } else {
                    vec2(180.0, 56.0)
                },
            );
            let slot = 48.0;
            let count = 40;
            let length = count as f32 * slot;
            let available = if vertical {
                viewport.height()
            } else {
                viewport.width()
            };
            let begin = if vertical {
                viewport.top()
            } else {
                viewport.left()
            };
            let end = if vertical {
                viewport.bottom()
            } else {
                viewport.right()
            };
            let first = dock_axis_start(viewport, vertical, length, slot, 0.0);
            let last = dock_axis_start(viewport, vertical, length, slot, length - available)
                + (count - 1) as f32 * slot;
            assert_eq!(first - slot * 0.5, begin);
            assert_eq!(last + slot * 0.5, end);
        }
    }

    #[test]
    fn all_shelf_components_fit_the_selected_edge_without_overlap_at_each_scale() {
        for size in [
            vec2(320.0, 240.0),
            vec2(640.0, 480.0),
            vec2(960.0, 540.0),
            vec2(1536.0, 918.0),
            vec2(2560.0, 1440.0),
        ] {
            let desktop = Rect::from_min_size(pos2(40.0, 30.0), size);
            for edge in [Top, Left, Bottom, Right] {
                for mode in [
                    settings_app::TaskbarMode::Pills,
                    settings_app::TaskbarMode::FullBar,
                    settings_app::TaskbarMode::Bubbles,
                ] {
                    for count in [1, 8, 40] {
                        for bar_size in [75.0, 130.0] {
                            let settings = settings_app::AppliedTaskbarSettings {
                                edge_position: edge,
                                mode,
                                size: bar_size,
                                ..Default::default()
                            };
                            let layout = shelf_layout(desktop, settings, count, true);
                            let components = [
                                layout.apps,
                                layout.assistant,
                                layout.tray,
                                layout.music.unwrap(),
                            ];
                            assert!(desktop.contains_rect(layout.bar));
                            for (index, component) in components.iter().enumerate() {
                                assert!(
                                    component.is_positive() && desktop.contains_rect(*component),
                                    "{size:?}: {component:?}"
                                );
                                for other in &components[..index] {
                                    assert!(!component.intersects(*other));
                                }
                            }
                            let icons = reserve_taskbar_space(desktop, layout.bar, edge, 8.0);
                            for component in components {
                                assert!(!icons.intersects(component));
                            }
                            for reveal in [0.0, 0.5, 1.0] {
                                let popup = edge_popup_rect(
                                    desktop,
                                    layout.bar,
                                    edge,
                                    vec2(820.0, 520.0),
                                    reveal,
                                );
                                assert!(desktop.contains_rect(popup));
                                assert!(!popup.intersects(layout.bar));
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn popups_and_fullscreen_activation_follow_all_four_edges() {
        let desktop = Rect::from_min_size(pos2(10.0, 20.0), vec2(1280.0, 760.0));
        for edge in [Top, Left, Bottom, Right] {
            let settings = settings_app::AppliedTaskbarSettings {
                edge_position: edge,
                ..Default::default()
            };
            let shelf = shelf_layout(desktop, settings, 8, true);
            let menu = edge_popup_rect(desktop, shelf.bar, edge, vec2(680.0, 500.0), 1.0);
            match edge {
                Top => assert!(menu.top() > shelf.bar.bottom()),
                Bottom => assert!(menu.bottom() < shelf.bar.top()),
                Left => assert!(menu.left() > shelf.bar.right()),
                Right => assert!(menu.right() < shelf.bar.left()),
            }
            for (fraction, target) in [
                (0.1, FullscreenEdgeZone::Assistant),
                (0.5, FullscreenEdgeZone::Taskbar),
                (0.9, FullscreenEdgeZone::Tray),
            ] {
                let point = match edge {
                    Top => pos2(
                        desktop.left() + fraction * desktop.width(),
                        desktop.top() + 1.0,
                    ),
                    Bottom => pos2(
                        desktop.left() + fraction * desktop.width(),
                        desktop.bottom() - 1.0,
                    ),
                    Left => pos2(
                        desktop.left() + 1.0,
                        desktop.top() + fraction * desktop.height(),
                    ),
                    Right => pos2(
                        desktop.right() - 1.0,
                        desktop.top() + fraction * desktop.height(),
                    ),
                };
                assert_eq!(shelf_edge_zone(desktop, point, edge), Some(target));
            }
            assert!(shelf_edge_zone(desktop, desktop.center(), edge).is_none());
        }
    }

    #[test]
    fn idle_frames_slow_down_while_interaction_and_music_stay_smooth() {
        assert_eq!(
            desktop_repaint_interval(120, false, false),
            Duration::from_millis(250)
        );
        assert!(desktop_repaint_interval(120, true, false) < Duration::from_millis(9));
        assert!(desktop_repaint_interval(120, false, true) >= Duration::from_millis(33));
        assert_eq!(
            desktop_repaint_interval(1, true, false),
            Duration::from_secs(1)
        );
    }
}
