use eframe::egui::{self, pos2, vec2, Color32, Rect, Rounding, Sense, Stroke};

/// Shared by every MBS application, including its drag and content geometry.
pub(crate) const TITLE_BAR_HEIGHT: f32 = 40.0;

#[derive(Clone, Copy, Debug)]
pub(crate) struct WindowControlsLayout {
    pub capsule: Rect,
    pub buttons: [Rect; 3],
    pub drag: Rect,
}

pub(crate) fn window_controls_layout(title: Rect) -> WindowControlsLayout {
    let capsule = Rect::from_center_size(
        pos2(title.right() - 69.0, title.center().y),
        vec2(114.0, 30.0),
    );
    let inside = capsule.shrink2(vec2(4.0, 1.0));
    let width = inside.width() / 3.0;
    let buttons = std::array::from_fn(|index| {
        Rect::from_min_max(
            inside.min + vec2(index as f32 * width, 0.0),
            pos2(
                if index == 2 {
                    inside.right()
                } else {
                    inside.left() + (index + 1) as f32 * width
                },
                inside.bottom(),
            ),
        )
    });
    WindowControlsLayout {
        capsule,
        buttons,
        drag: Rect::from_min_max(
            title.min,
            pos2((capsule.left() - 6.0).max(title.left()), title.bottom()),
        ),
    }
}

pub(crate) struct WindowControlsResponse {
    pub minimize: egui::Response,
    pub maximize: egui::Response,
    pub close: egui::Response,
    pub drag_rect: Rect,
}

fn capsule_color(dark: bool) -> Color32 {
    if dark {
        Color32::from_rgb(46, 51, 62)
    } else {
        Color32::WHITE
    }
}

fn paint_capsule(painter: &egui::Painter, rect: Rect, dark: bool) {
    painter.add(super::material_surface_shape(
        painter.ctx(),
        rect,
        Rounding::same(rect.height() * 0.5),
        capsule_color(dark),
        super::MaterialSurface::Control,
    ));
    painter.rect_stroke(
        rect,
        Rounding::same(rect.height() * 0.5),
        Stroke::new(
            0.7,
            if dark {
                Color32::from_white_alpha(28)
            } else {
                Color32::from_black_alpha(10)
            },
        ),
    );
}

/// The glyph geometry is shared by the live windows and miniature previews.
fn paint_control_glyph(
    painter: &egui::Painter,
    center: egui::Pos2,
    index: usize,
    maximized: bool,
    ink: Color32,
    backing: Color32,
    scale: f32,
) {
    match index {
        0 => {
            painter.rect_filled(
                Rect::from_center_size(center, vec2(12.0, 2.8) * scale),
                Rounding::same(1.4 * scale),
                ink,
            );
        }
        1 if maximized => {
            let back =
                Rect::from_center_size(center + vec2(-2.0, 2.0) * scale, vec2(10.5, 10.5) * scale);
            painter.rect_filled(
                back,
                Rounding::same(2.5 * scale),
                Color32::from_rgba_unmultiplied(ink.r(), ink.g(), ink.b(), 68),
            );
            let front =
                Rect::from_center_size(center + vec2(1.8, -1.8) * scale, vec2(10.5, 10.5) * scale);
            painter.rect_stroke(
                front.expand(0.7 * scale),
                Rounding::same(3.0 * scale),
                Stroke::new(2.0 * scale, backing),
            );
            painter.rect_filled(front, Rounding::same(2.5 * scale), ink);
        }
        1 => {
            painter.rect_filled(
                Rect::from_center_size(center, vec2(11.0, 11.0) * scale),
                Rounding::same(2.7 * scale),
                ink,
            );
        }
        _ => {
            let offset = 5.3 * scale;
            let thickness = 2.5 * scale;
            for (a, b) in [
                (vec2(-offset, -offset), vec2(offset, offset)),
                (vec2(-offset, offset), vec2(offset, -offset)),
            ] {
                let points = [center + a, center + b];
                painter.line_segment(points, Stroke::new(thickness, ink));
                for point in points {
                    painter.circle_filled(point, thickness * 0.5, ink);
                }
            }
        }
    }
}

pub(crate) fn paint_window_controls(
    ui: &mut egui::Ui,
    owner: &str,
    title: Rect,
    maximized: bool,
    dark: bool,
    ink: Color32,
) -> WindowControlsResponse {
    let layout = window_controls_layout(title);
    paint_capsule(ui.painter(), layout.capsule, dark);
    let [minimize, maximize, close] = std::array::from_fn(|index| {
        let rect = layout.buttons[index];
        let response = ui.interact(
            rect,
            ui.id().with(("mbs-window-control", owner, index)),
            Sense::click(),
        );
        let label = match index {
            0 => "Minimizar",
            1 if maximized => "Restaurar",
            1 => "Maximizar",
            _ => "Cerrar",
        };
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
        if response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let hovered = response.hovered() || response.is_pointer_button_down_on();
        let mut glyph_ink = ink;
        let mut backing = capsule_color(dark);
        if hovered {
            if index == 2 {
                backing = Color32::from_rgb(195, 44, 59);
                ui.painter()
                    .rect_filled(rect.shrink(1.0), Rounding::same(13.0), backing);
                glyph_ink = Color32::WHITE;
            } else {
                backing = if dark {
                    Color32::from_rgb(65, 73, 89)
                } else {
                    Color32::from_rgb(232, 237, 245)
                };
                ui.painter().add(super::material_surface_shape(
                    ui.ctx(),
                    rect.shrink(1.0),
                    Rounding::same(13.0),
                    backing,
                    super::MaterialSurface::Hover,
                ));
            }
        }
        if response.has_focus() {
            let accent = crate::settings_app::desktop_preferences(ui.ctx())
                .system_appearance
                .accent;
            ui.painter().rect_stroke(
                rect.shrink(1.0),
                Rounding::same(13.0),
                Stroke::new(1.5, accent),
            );
        }
        paint_control_glyph(
            ui.painter(),
            rect.center(),
            index,
            maximized,
            glyph_ink,
            backing,
            1.0,
        );
        response.on_hover_text(label)
    });
    WindowControlsResponse {
        minimize,
        maximize,
        close,
        drag_rect: layout.drag,
    }
}

pub(crate) fn paint_window_controls_preview(
    painter: &egui::Painter,
    rect: Rect,
    dark: bool,
    ink: Color32,
) {
    paint_capsule(painter, rect, dark);
    let width = rect.width() / 3.0;
    for index in 0..3 {
        paint_control_glyph(
            painter,
            pos2(rect.left() + (index as f32 + 0.5) * width, rect.center().y),
            index,
            false,
            ink,
            capsule_color(dark),
            rect.height() / 30.0,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_chrome_keeps_controls_inside_compact_headers_and_outside_drag() {
        for width in [352.0, 360.0, 560.0, 1280.0] {
            let title = Rect::from_min_size(pos2(20.0, 30.0), vec2(width, TITLE_BAR_HEIGHT));
            let layout = window_controls_layout(title);
            assert!(title.contains_rect(layout.capsule));
            assert!(layout.drag.width() >= 220.0);
            for (index, button) in layout.buttons.iter().enumerate() {
                assert!(layout.capsule.contains_rect(*button));
                assert!(!layout.drag.intersects(*button));
                assert!(
                    button.right() <= title.right() - 16.0,
                    "resize corner must not overlap the buttons"
                );
                if index > 0 {
                    assert!(layout.buttons[index - 1].right() <= button.left());
                }
            }
        }
    }

    #[test]
    fn each_shared_control_reports_only_its_own_click() {
        for maximized in [false, true] {
            for index in 0..3 {
                let ctx = egui::Context::default();
                super::super::preview_appearance(&ctx, Default::default());
                let title = Rect::from_min_size(egui::Pos2::ZERO, vec2(560.0, TITLE_BAR_HEIGHT));
                let point = window_controls_layout(title).buttons[index].center();
                let mut clicks = [false; 3];
                for (frame, events) in [
                    vec![egui::Event::PointerMoved(point)],
                    vec![egui::Event::PointerButton {
                        pos: point,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: Default::default(),
                    }],
                    vec![egui::Event::PointerButton {
                        pos: point,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers: Default::default(),
                    }],
                ]
                .into_iter()
                .enumerate()
                {
                    let _ = ctx.run(
                        egui::RawInput {
                            screen_rect: Some(Rect::from_min_size(
                                egui::Pos2::ZERO,
                                vec2(600.0, 300.0),
                            )),
                            events,
                            time: Some(frame as f64 / 60.0),
                            ..Default::default()
                        },
                        |ctx| {
                            egui::CentralPanel::default()
                                .frame(egui::Frame::none())
                                .show(ctx, |ui| {
                                    let controls = paint_window_controls(
                                        ui,
                                        "test",
                                        title,
                                        maximized,
                                        false,
                                        Color32::BLACK,
                                    );
                                    clicks = [
                                        controls.minimize.clicked(),
                                        controls.maximize.clicked(),
                                        controls.close.clicked(),
                                    ];
                                });
                        },
                    );
                }
                assert_eq!(clicks, std::array::from_fn(|i| i == index));
            }
        }
    }
}
