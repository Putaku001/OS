//! Transparent system artwork. The supplied demos define geometry and timing,
//! while MBS owns the surfaces, input, and service state.
use super::*;
use egui::{emath::Rot2, Id, TextureId};

pub(crate) use connectivity::{Bluetooth, Wifi};
pub(crate) use power::Battery;

const UV: Rect = Rect {
    min: Pos2::ZERO,
    max: Pos2::new(1., 1.),
};

macro_rules! png {
    ($name:literal) => {
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/system/",
            $name,
            ".png"
        ))
    };
}

mod connectivity;
mod power;
#[cfg(test)]
mod tests;

fn texture(
    p: &Painter,
    name: &'static str,
    bytes: &[u8],
    mask: Option<fn(f32, f32) -> bool>,
) -> TextureId {
    let ctx = p.ctx();
    let key = Id::new(("system-texture", name));
    if let Some(id) = ctx.data(|d| d.get_temp::<TextureHandle>(key).map(|t| t.id())) {
        return id;
    }
    let raw = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
        .expect("bundled system artwork")
        .into_rgba8();
    let (w, h) = raw.dimensions();
    let pixels = if let Some(include) = mask {
        // Separate layers once, using the artwork's original alpha coverage.
        // This lets glass retain its own luminance-dependent foreground.
        raw.enumerate_pixels()
            .map(|(x, y, c)| {
                let alpha = if include((x as f32 + 0.5) / 4., (y as f32 + 0.5) / 4.) {
                    c.0[3]
                } else {
                    0
                };
                Color32::from_white_alpha(alpha)
            })
            .collect()
    } else {
        ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &raw).pixels
    };
    let image = ColorImage {
        size: [w as usize, h as usize],
        pixels,
    };
    let handle = ctx.load_texture(
        name,
        image,
        TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear)),
    );
    let id = handle.id();
    ctx.data_mut(|data| data.insert_temp(key, handle));
    id
}

fn mask(p: &Painter, name: &'static str, bytes: &[u8]) -> TextureId {
    texture(p, name, bytes, Some(|_, _| true))
}

pub(super) fn moving(p: &Painter) -> bool {
    #[cfg(windows)]
    {
        static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if !*ENABLED.get_or_init(|| {
            use windows::Win32::UI::WindowsAndMessaging::{
                SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION,
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
            };
            let mut enabled = 1i32;
            unsafe {
                let _ = SystemParametersInfoW(
                    SPI_GETCLIENTAREAANIMATION,
                    0,
                    Some(std::ptr::addr_of_mut!(enabled).cast()),
                    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
                );
            }
            enabled != 0
        }) {
            return false;
        }
    }
    p.ctx().style().animation_time > 0.
}

fn color_variant(ink: Color32, light: u32, dark: u32) -> Color32 {
    let rgb = if color_is_dark(ink.to_opaque()) {
        light
    } else {
        dark
    };
    Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
        .gamma_multiply(ink.a() as f32 / 255.)
}

// cubic-bezier(.22,.75,.25,1) from the demo. Invert x to evaluate it in time.
fn curve(t: f32) -> f32 {
    if t <= 0. || t >= 1. {
        return t.clamp(0., 1.);
    }
    let mut u = t;
    for _ in 0..4 {
        let x = ((0.91 * u - 0.57) * u + 0.66) * u;
        u = (u - (x - t) / ((2.73 * u - 1.14) * u + 0.66)).clamp(0., 1.);
    }
    ((0.25 * u - 1.50) * u + 2.25) * u
}

fn keyframes(t: f32, keys: &[(f32, f32)]) -> f32 {
    for pair in keys.windows(2) {
        let [(a, x), (b, y)] = [pair[0], pair[1]];
        if t <= b {
            return egui::lerp(x..=y, curve((t - a) / (b - a)));
        }
    }
    keys.last().unwrap().1
}

fn transition(p: &Painter, id: Id, value: f32, seconds: f32) -> f32 {
    if !moving(p) {
        return value;
    }
    p.ctx().animate_value_with_time(id, value, seconds)
}

// Age since a confirmed state change. A freshly mounted icon starts at rest.
fn age<T: Clone + PartialEq + Send + Sync + 'static>(
    p: &Painter,
    id: Id,
    value: T,
    duration: f32,
) -> f32 {
    if !moving(p) {
        return duration;
    }
    let now = p.ctx().input(|i| i.time);
    let elapsed = p.ctx().data_mut(|d| {
        let last = d.get_temp_mut_or_insert_with(id, || (value.clone(), f64::NEG_INFINITY));
        if last.0 != value {
            *last = (value, now);
        }
        (now - last.1).max(0.) as f32
    });
    if elapsed < duration {
        p.ctx().request_repaint();
    }
    elapsed.min(duration)
}

#[derive(Clone, Copy, Default)]
struct MenuMotion {
    target: bool,
    since: f64,
    from: [f32; 4],
}

impl MenuMotion {
    fn sample(&mut self, now: f64, open: bool) -> [f32; 4] {
        let frames = std::array::from_fn(|i| {
            let order = if self.target { i } else { 3 - i };
            let t = ((now - self.since) as f32 - order as f32 * 0.045) / 0.520;
            egui::lerp(self.from[i]..=u8::from(self.target) as f32, curve(t))
        });
        if self.target != open {
            self.target = open;
            self.since = now;
            self.from = frames;
        }
        frames
    }
}

pub(super) fn home(p: &Painter, rect: Rect, reveal: f32, open: Option<bool>) {
    let appearance = settings_app::desktop_preferences(p.ctx()).system_appearance;
    let glass = appearance.surface_mode == settings_app::SettingsSurfaceMode::Glass;
    let (name, bytes): (_, &[u8]) = match (glass, appearance.dark) {
        (true, false) => ("menu-glass-light", png!("menu-glass-light")),
        (true, true) => ("menu-glass-dark", png!("menu-glass-dark")),
        (false, false) => ("menu-light", png!("menu-light")),
        (false, true) => ("menu-dark", png!("menu-dark")),
    };
    let mut phase = [0.; 4];
    if let Some(open) = open {
        if moving(p) {
            let now = p.ctx().input(|i| i.time);
            phase = p.ctx().data_mut(|d| {
                d.get_temp_mut_or_default::<MenuMotion>(Id::new("home-motion"))
                    .sample(now, open)
            });
            if phase.iter().any(|v| *v != u8::from(open) as f32) {
                p.ctx().request_repaint();
            }
        } else if open {
            phase.fill(1.);
        }
    }

    // The PNG contains four independent leaves with transparent gutters.
    // Rotate each around the center of its *sheet*, not the quadrant center.
    let mut mesh = Mesh::with_texture(texture(p, name, bytes, None));
    let unit = rect.width() / 28.;
    for (i, t) in phase.into_iter().enumerate() {
        let offset = vec2((i % 2) as f32, (i / 2) as f32);
        let dir = 2. * offset - Vec2::splat(1.);
        let pivot = rect.center() + dir * (6.6 + 2. * t) * unit;
        let quad = Rect::from_center_size(pivot + dir * 1.4 * unit, Vec2::splat(16. * unit));
        let first = mesh.vertices.len();
        mesh.add_rect_with_uv(
            quad,
            Rect::from_min_size((offset * 0.5).to_pos2(), Vec2::splat(0.5)),
            Color32::WHITE.gamma_multiply(reveal),
        );
        let rotation = Rot2::from_angle(t * std::f32::consts::FRAC_PI_2);
        for v in &mut mesh.vertices[first..] {
            v.pos = pivot + rotation * (v.pos - pivot);
        }
    }
    p.add(mesh);
}

#[derive(Clone, Copy)]
pub(crate) enum Toggle {
    Airplane,
    Night,
    Accessibility,
    Saver,
    Location,
}

impl Toggle {
    pub(crate) const ALL: [Self; 5] = [
        Self::Airplane,
        Self::Night,
        Self::Accessibility,
        Self::Saver,
        Self::Location,
    ];

    pub(crate) fn draw(self, p: &Painter, center: Pos2, size: f32, ink: Color32, active: bool) {
        if size <= 0.
            || !p
                .clip_rect()
                .intersects(Rect::from_center_size(center, Vec2::splat(size)))
        {
            return;
        }
        let (name, bytes): (_, &[u8]) = match self {
            Self::Airplane => ("plane", png!("modo-avion")),
            Self::Night => ("moon", png!("modo-nocturno")),
            Self::Accessibility => ("accessibility", png!("accesibilidad")),
            Self::Saver => ("leaf", png!("ahorro-energia")),
            Self::Location => ("pin", png!("ubicacion")),
        };
        let id = p.layer_id().id.with(("system-toggle", name));
        let elapsed = age(p, id, active, 0.70);
        let t = if active { elapsed / 0.70 } else { 1. };
        let mut angle = 0.0_f32;
        let mut offset = Vec2::ZERO;
        let mut scale = 1.;
        let mut on = ink;
        let bump =
            |start, overshoot, end| keyframes(t, &[(0., start), (0.55, overshoot), (1., end)]);
        match self {
            Self::Airplane => {
                offset = vec2(1., -1.) * bump(-2., 1.5, 0.);
                scale = bump(0.9, 1., 1.);
            }
            Self::Night => {
                angle = -22. * (1. - curve(t));
                scale = 0.9 + 0.1 * curve(t);
                on = color_variant(ink, 0xa36508, 0xffd34f);
            }
            Self::Accessibility => scale = bump(0.85, 1.09, 1.),
            Self::Saver => {
                angle = bump(-12., 5., 0.);
                scale = bump(0.88, 1.07, 1.);
                on = color_variant(ink, 0x198c48, 0x58df90);
            }
            Self::Location => {
                offset.y = keyframes(t, &[(0., -3.), (0.48, 1.), (0.76, -1.), (1., 0.)])
            }
        }
        let fade = curve(elapsed / 0.18);
        let enabled = if active { fade } else { 1. - fade };
        let color = ink
            .lerp_to_gamma(on, enabled)
            .gamma_multiply(0.42 + 0.58 * enabled);
        let rect = Rect::from_center_size(center + offset * size / 32., Vec2::splat(size * scale));
        let mut mesh = Mesh::with_texture(mask(p, name, bytes));
        if active {
            mesh.add_rect_with_uv(rect, UV, color);
            mesh.rotate(Rot2::from_angle(angle.to_radians()), center);
        } else {
            // Transparent diagonal gap, never paint a backdrop to erase a line.
            let cut = 4.2 / 32.;
            for (a, b, c) in [
                (pos2(cut, 0.), pos2(1., 0.), pos2(1., 1. - cut)),
                (pos2(0., cut), pos2(1. - cut, 1.), pos2(0., 1.)),
            ] {
                let n = mesh.vertices.len() as u32;
                for uv in [a, b, c] {
                    mesh.vertices.push(egui::epaint::Vertex {
                        pos: rect.min + uv.to_vec2() * rect.size(),
                        uv,
                        color,
                    });
                }
                mesh.add_triangle(n, n + 1, n + 2);
            }
        }
        p.add(mesh);
        let line = if active {
            1. - curve(elapsed / 0.30)
        } else {
            curve(elapsed / 0.30)
        };
        if line > 0. {
            let start = center - Vec2::splat(10.5 * size / 32.);
            p.line_segment(
                [start, start + Vec2::splat(21. * line * size / 32.)],
                Stroke::new(2.7 * size / 32., ink.gamma_multiply(0.82 * (1. - enabled))),
            );
        }
    }
}

pub(super) fn bell(
    p: &Painter,
    center: Pos2,
    size: f32,
    ink: Color32,
    pending: bool,
    dnd: bool,
    arrival: Option<Instant>,
) {
    let elapsed = arrival
        .filter(|_| pending && !dnd && moving(p))
        .map_or(1., |start| start.elapsed().as_secs_f32());
    let id = p.layer_id().id.with("mbs-bell");
    let quiet = transition(p, id.with("dnd"), u8::from(dnd) as f32, 0.18);
    let dot = transition(
        p,
        id.with("pending"),
        u8::from(pending && !dnd) as f32,
        0.18,
    );
    let rect = Rect::from_center_size(center, Vec2::splat(size));
    if quiet < 1. {
        let mut mesh = Mesh::with_texture(mask(p, "bell", png!("bell-normal")));
        mesh.add_rect_with_uv(rect, UV, ink.gamma_multiply(1. - quiet));
        if elapsed < 0.7 {
            let angle = keyframes(
                elapsed / 0.7,
                &[
                    (0., 0.),
                    (0.15, -12.),
                    (0.32, 10.),
                    (0.49, -7.),
                    (0.66, 4.),
                    (0.83, -2.),
                    (1., 0.),
                ],
            );
            mesh.rotate(
                Rot2::from_angle(angle.to_radians()),
                center - vec2(0., 10. * size / 32.),
            );
            p.ctx().request_repaint();
        }
        p.add(mesh);
    }
    if quiet > 0. {
        p.image(
            mask(p, "dnd", png!("bell-dnd")),
            rect,
            UV,
            ink.gamma_multiply(quiet),
        );
    }
    if dot > 0. {
        let pop = keyframes(elapsed / 0.30, &[(0., 0.55), (0.65, 1.18), (1., 1.)]);
        p.circle(
            center + vec2(9.7, -9.7) * size / 32.,
            3.4 * pop * size / 32.,
            color_variant(ink, 0x2275d7, 0x65b3ff).gamma_multiply(dot),
            Stroke::new(
                0.85 * size / 32.,
                color_variant(ink, 0x183f70, 0x183f70).gamma_multiply(dot),
            ),
        );
    }
}
