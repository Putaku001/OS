//! The cursor is the final, non-interactive layer of the MBS viewport.
//! Artwork is 2x. Hotspots and animation pivots use the pack's 32-unit canvas.
use super::{DesktopApp, Duration};
use eframe::egui::{
    self, pos2, vec2, Color32, CursorIcon as Icon, Mesh, Pos2, Rect, Stroke, TextureHandle,
    TextureId, TextureOptions, Vec2,
};
use std::f32::consts::{PI, TAU};

const CURSOR_SCALE: f32 = 24. / 32.;

struct Art {
    name: &'static str,
    bytes: &'static [u8],
    hotspot: Vec2,
}

fn art(icon: Icon, down: bool, dark: bool) -> Option<Art> {
    use Icon::*;
    macro_rules! png {
        ($name:literal, $x:literal, $y:literal) => {
            Art {
                name: $name,
                bytes: if dark {
                    include_bytes!(concat!("../../assets/cursors/blanco/", $name, ".png"))
                } else {
                    include_bytes!(concat!("../../assets/cursors/negro/", $name, ".png"))
                },
                hotspot: vec2($x, $y),
            }
        };
        ($name:literal) => {
            png!($name, 16., 16.)
        };
    }
    Some(match icon {
        None => return Option::None,
        Default if down => png!("pressed", 4., 3.),
        Default => png!("default", 4., 3.),
        PointingHand if down => png!("pointer-pressed", 13., 4.),
        PointingHand => png!("pointer", 13., 4.),
        ContextMenu => png!("context-menu", 4., 3.),
        Alias => png!("alias", 4., 3.),
        Copy => png!("copy", 4., 3.),
        Help => png!("help", 4., 3.),
        Progress => png!("progress", 4., 3.),
        NoDrop => png!("no-drop", 4., 3.),
        ZoomIn => png!("zoom-in", 13., 13.),
        ZoomOut => png!("zoom-out", 13., 13.),
        Wait => png!("wait"),
        Text => png!("text"),
        VerticalText => png!("vertical-text"),
        Grab if down => png!("grabbing"),
        Grab => png!("grab"),
        Grabbing => png!("grabbing"),
        NotAllowed => png!("not-allowed"),
        Cell => png!("cell"),
        Move => png!("move"),
        Crosshair => png!("crosshair"),
        AllScroll => png!("all-scroll"),
        ResizeHorizontal => png!("ew-resize"),
        ResizeVertical => png!("ns-resize"),
        ResizeNeSw => png!("nesw-resize"),
        ResizeNwSe => png!("nwse-resize"),
        ResizeColumn => png!("col-resize"),
        ResizeRow => png!("row-resize"),
        ResizeEast => png!("e-resize"),
        ResizeNorth => png!("n-resize"),
        ResizeSouth => png!("s-resize"),
        ResizeWest => png!("w-resize"),
        ResizeNorthEast => png!("ne-resize"),
        ResizeNorthWest => png!("nw-resize"),
        ResizeSouthEast => png!("se-resize"),
        ResizeSouthWest => png!("sw-resize"),
    })
}

impl Art {
    fn rect(&self, pos: Pos2, animation_scale: f32) -> Rect {
        let scale = CURSOR_SCALE * animation_scale;
        Rect::from_min_size(pos - self.hotspot * scale, Vec2::splat(32. * scale))
    }

    fn texture(&self, ctx: &egui::Context, dark: bool) -> Option<TextureId> {
        let key = egui::Id::new(("mbs-cursor", self.name, dark));
        if let Some(id) = ctx.data(|d| d.get_temp::<TextureHandle>(key).map(|t| t.id())) {
            return Some(id);
        }
        let rgba = image::load_from_memory(self.bytes).ok()?.into_rgba8();
        let pixels = egui::ColorImage::from_rgba_unmultiplied([64, 64], &rgba);
        let texture = ctx.load_texture(self.name, pixels, TextureOptions::LINEAR);
        let id = texture.id();
        ctx.data_mut(|d| d.insert_temp(key, texture));
        Some(id)
    }
}

#[derive(Clone, Copy)]
struct Cue {
    icon: Icon,
    since: f64,
    pressed: Option<f64>,
    released: Option<f64>,
}

impl Cue {
    fn new(icon: Icon, now: f64) -> Self {
        Self {
            icon,
            since: now,
            pressed: None,
            released: None,
        }
    }

    fn track(&mut self, now: f64, down: bool, pressed: bool, moved: bool) {
        if pressed || (down && (self.pressed.is_none() || self.released.is_some())) {
            self.pressed = Some(now);
            self.released = None;
            self.since = now;
        }
        if !down && self.pressed.is_some() && self.released.is_none() {
            self.released = Some(now);
        }
        if moved && matches!(self.icon, Icon::Text | Icon::VerticalText) {
            self.since = now;
        }
    }

    // Finish the short contraction even when the button went down and up
    // within one frame. Both bitmaps keep the same tip under the pointer.
    fn click_scale(self, now: f64, down: bool) -> (f32, bool) {
        let Some(start) = self.pressed else {
            return (1., false);
        };
        let hand = self.icon == Icon::PointingHand;
        let held = if hand { 0.86 } else { 0.84 };
        let duration = if hand { 0.117 } else { 0.098 };
        let t = ((now - start) / duration).clamp(0., 1.) as f32;
        let (scale, active) = if t < 1. {
            (held + (1. - held) * (1. - t).powi(3), true)
        } else if let Some(end) = self.released {
            let u = ((now - end.max(start + duration)) / 0.18).clamp(0., 1.) as f32;
            let overshoot = if hand { 0.02 } else { 0.05 };
            (
                1. - (1. - held) * (1. - u).powi(4) + overshoot * (PI * u).sin(),
                u < 1.,
            )
        } else {
            (held, false)
        };
        (if down { scale / held } else { scale }, active)
    }
}

pub(super) fn paint(app: &DesktopApp, ctx: &egui::Context) {
    let Some((pos, now, down, pressed, secondary, moved)) = ctx.input(|i| {
        let pos = i.pointer.hover_pos()?;
        (i.focused && i.screen_rect().contains(pos)).then_some((
            pos,
            i.time,
            i.pointer.primary_down(),
            i.pointer.primary_pressed(),
            i.pointer.secondary_down(),
            i.pointer.delta() != Vec2::ZERO,
        ))
    }) else {
        return;
    };
    let requested = ctx.output(|o| o.cursor_icon);
    let icon = match requested {
        Icon::Default | Icon::PointingHand
            if down && (app.desktop_drag.is_some() || app.taskbar_dragging.is_some()) =>
        {
            Icon::Grabbing
        }
        Icon::Default if down && app.marquee_start.is_some_and(|p| p.distance(pos) > 4.) => {
            Icon::Crosshair
        }
        Icon::Default if secondary => Icon::ContextMenu,
        Icon::Default if app.wallpaper_load_rx.is_some() => Icon::Progress,
        _ => requested,
    };
    let dark = app.system_appearance.dark;
    let Some(art) = art(icon, down, dark) else {
        return;
    };
    let Some(id) = art.texture(ctx, dark) else {
        return;
    };
    ctx.set_cursor_icon(Icon::None);
    let painter = ctx.debug_painter();
    let unit = Rect::from_min_max(Pos2::ZERO, pos2(1., 1.));
    if !super::system_icons::moving(&painter) {
        painter.image(id, art.rect(pos, 1.), unit, Color32::WHITE);
        return;
    }
    let cue = ctx.data_mut(|data| {
        let cue = data
            .get_temp_mut_or_insert_with(egui::Id::new("mbs-cursor-cue"), || Cue::new(icon, now));
        if cue.icon != icon {
            *cue = Cue::new(icon, now);
        }
        cue.track(now, down, pressed, moved);
        *cue
    });
    let mut mesh = Mesh::with_texture(id);
    let age = (now - cue.since).max(0.) as f32;
    let ink = if dark { Color32::WHITE } else { Color32::BLACK };
    let mut tint = Color32::WHITE;
    let mut scale = 1.;
    let mut offset = Vec2::ZERO;
    let pulse = |duration: f32| {
        if age >= duration {
            return 0.;
        }
        ctx.request_repaint();
        (PI * age / duration).sin()
    };
    match icon {
        Icon::Default | Icon::PointingHand => {
            let (size, active) = cue.click_scale(now, down);
            scale = size;
            if active {
                ctx.request_repaint();
            }
            if icon == Icon::Default && cue.pressed.is_some() && age < 0.32 {
                let fade = (1. - age / 0.32).powi(2);
                painter.circle_stroke(
                    pos,
                    (9. - 7. * fade) * CURSOR_SCALE,
                    Stroke::new(CURSOR_SCALE, ink.gamma_multiply(0.55 * fade)),
                );
                ctx.request_repaint();
            }
        }
        Icon::Text | Icon::VerticalText if !down => {
            // Dim the idle caret without losing it while selecting text.
            let phase = age % 1.;
            if phase >= 0.5 {
                tint = tint.gamma_multiply(0.25);
            }
            ctx.request_repaint_after(Duration::from_secs_f32(0.5 - phase % 0.5));
        }
        Icon::Progress | Icon::Copy | Icon::ContextMenu | Icon::Help | Icon::Alias
            if icon == Icon::Progress || age < 0.28 =>
        {
            // In these sprites only the bottom-right quadrant is the badge.
            // Transform it independently so the arrow never wobbles.
            let origin = art.rect(pos, 1.).min;
            let badge = origin + vec2(24., 24.) * CURSOR_SCALE;
            let t = (age / 0.28).min(1.);
            let spin = icon == Icon::Progress;
            let pop = if spin {
                1.
            } else if t < 0.7 {
                0.55 + 0.57 * (1. - (1. - t / 0.7).powi(2))
            } else {
                1.12 - (t - 0.7) * 0.4
            };
            mesh.add_rect_with_uv(
                Rect::from_center_size(badge, Vec2::splat(16. * CURSOR_SCALE * pop)),
                Rect::from_min_max(pos2(0.5, 0.5), pos2(1., 1.)),
                if spin {
                    tint
                } else {
                    tint.gamma_multiply((t / 0.7).min(1.))
                },
            );
            if spin {
                mesh.rotate(egui::emath::Rot2::from_angle(age * TAU), badge);
            }
            for (offset, size) in [
                (Vec2::ZERO, vec2(32., 16.)),
                (vec2(0., 16.), vec2(16., 16.)),
            ] {
                mesh.add_rect_with_uv(
                    Rect::from_min_size(origin + offset * CURSOR_SCALE, size * CURSOR_SCALE),
                    Rect::from_min_size((offset / 32.).to_pos2(), size / 32.),
                    tint,
                );
            }
            painter.add(mesh);
            ctx.request_repaint();
            return;
        }
        Icon::Grab | Icon::Grabbing => scale -= 0.10 * pulse(0.28),
        Icon::ZoomIn | Icon::ZoomOut | Icon::Cell => scale += 0.12 * pulse(0.28),
        Icon::NotAllowed | Icon::NoDrop => offset.x = -1.6 * pulse(0.34) * (TAU * age / 0.34).sin(),
        Icon::Move | Icon::AllScroll | Icon::Crosshair if age < 0.28 => {
            painter.circle_stroke(
                pos,
                (2. + age * 27.) * CURSOR_SCALE,
                Stroke::new(1.3 * CURSOR_SCALE, ink.gamma_multiply(pulse(0.28) * 0.75)),
            );
        }
        _ => {}
    }
    mesh.add_rect_with_uv(art.rect(pos + offset * CURSOR_SCALE, scale), unit, tint);
    if icon == Icon::Wait {
        mesh.rotate(egui::emath::Rot2::from_angle(age * TAU), pos);
        ctx.request_repaint();
    } else if let Some(axis) = resize_axis(icon) {
        let stretch = 0.08 * pulse(0.28);
        for v in &mut mesh.vertices {
            let d = v.pos - pos;
            v.pos += (axis * (2. * d.dot(axis)) - d) * stretch;
        }
    }
    painter.add(mesh);
}

fn resize_axis(icon: Icon) -> Option<Vec2> {
    use Icon::*;
    Some(match icon {
        ResizeEast | ResizeWest | ResizeHorizontal | ResizeColumn => Vec2::X,
        ResizeSouth | ResizeNorth | ResizeVertical | ResizeRow => Vec2::Y,
        ResizeNeSw | ResizeNorthEast | ResizeSouthWest => vec2(1., -1.).normalized(),
        ResizeNwSe | ResizeNorthWest | ResizeSouthEast => vec2(1., 1.).normalized(),
        _ => return Option::None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cursor_pack_covers_every_visible_state_at_double_resolution() {
        for dark in [false, true] {
            let mut names = std::collections::HashSet::new();
            for role in Icon::ALL {
                for down in [false, true] {
                    let Some(sprite) = art(role, down, dark) else {
                        assert_eq!(role, Icon::None);
                        continue;
                    };
                    assert_eq!(sprite.hotspot, art(role, false, dark).unwrap().hotspot);
                    if names.insert(sprite.name) {
                        let image = image::load_from_memory(sprite.bytes).unwrap().into_rgba8();
                        assert_eq!(image.dimensions(), (64, 64));
                        assert_eq!(image.get_pixel(0, 0)[3], 0);
                    }
                }
            }
            assert_eq!(names.len(), 36);
        }
    }

    #[test]
    fn smaller_cursors_keep_the_tip_at_the_pointer_during_clicks() {
        let pos = pos2(128., 96.);
        for role in [Icon::Default, Icon::PointingHand] {
            for down in [false, true] {
                let sprite = art(role, down, false).unwrap();
                for scale in [0.875, 1., 1.125] {
                    let rect = sprite.rect(pos, scale);
                    assert_eq!(rect.size(), Vec2::splat(24. * scale));
                    assert_eq!(rect.min + sprite.hotspot * (rect.width() / 32.), pos);
                }
            }
        }
    }

    #[test]
    fn held_and_quick_clicks_return_to_idle() {
        for role in [Icon::Default, Icon::PointingHand] {
            let mut cue = Cue::new(role, 0.);
            cue.track(0., true, true, false);
            assert!(cue.click_scale(0., true).0 > 1.);
            assert_eq!(cue.click_scale(2., true), (1., false));
            cue.track(2., false, false, false);
            assert!(cue.click_scale(2., false).0 < 1.);
            assert_eq!(cue.click_scale(3., false), (1., false));
            cue.track(4., false, true, false);
            assert!(cue.click_scale(4.08, false).0 < 1.);
            assert_eq!(cue.click_scale(4.5, false), (1., false));
        }
    }
}
