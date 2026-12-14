//! El segundo plano tiene su propia superficie y foco. El escritorio conserva sus ventanas.
use super::*;
use eframe::egui::{CentralPanel, Frame, TextureOptions};

impl DesktopApp {
    pub(in crate::desktop) fn paint_environment(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        CentralPanel::default()
            .frame(Frame::none())
            .show(ctx, |ui| {
                let screen = ui.max_rect();
                self.wallpaper_screen_rect = screen;
                #[cfg(debug_assertions)]
                self.prepare_visual_review(ctx);
                let sky = self.percival.sky.get_or_insert_with(|| {
                    ctx.load_texture("rime-sky", horizon(), TextureOptions::LINEAR)
                });
                let p = ui.painter();
                p.image(
                    sky.id(),
                    screen,
                    Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                    Color32::WHITE,
                );
                stars(p, screen);
                let palette = system_surface_palette(&self.system_appearance);
                if self.percival.mode.failed {
                    p.rect_filled(screen, 0., Color32::from_black_alpha(104));
                    if let Some(retry) = recovery(ui, screen, self.percival.mode.online, palette) {
                        self.percival.select(retry, now);
                        ctx.request_repaint();
                    }
                } else if let Some(t) = &self.percival.mode.transition {
                    p.rect_filled(
                        screen,
                        0.,
                        Color32::from_rgb(12, 17, 38).gamma_multiply(0.84),
                    );
                    loading(p, screen, t, now);
                    ctx.request_repaint();
                } else {
                    clock(p, screen);
                    // Mantener el disparador en la posición configurada incluso con barra lateral.
                    let tray = self.assistant_tray_rect(screen, 1.0);
                    let center = self.assistant_layout(tray).ring.center();
                    let center = screen.shrink(30.).clamp(center);
                    let ring = Rect::from_center_size(center, Vec2::splat(48.));
                    let button = ui
                        .interact(ring, ui.id().with("rime-switch"), Sense::click())
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    self.percival.ring_button(ring, button.clicked());
                    let hot = ctx.animate_bool_with_time(
                        button.id,
                        button.hovered() || self.percival.menu_open(),
                        0.16,
                    );
                    p.circle_filled(
                        center,
                        24.,
                        Color32::from_white_alpha((22. + hot * 25.) as u8),
                    );
                    p.circle_stroke(center, 24., Stroke::new(1., Color32::from_white_alpha(60)));
                    p.text(
                        center,
                        Align2::CENTER_CENTER,
                        icon::CIRCLE_NOTCH,
                        FontId::proportional(27.),
                        Color32::WHITE,
                    );
                    self.update_percival(screen);
                    self.paint_percival(ctx);
                    self.percival.show_menu(ctx, screen, palette);
                    self.percival.fade(ctx);
                    ctx.request_repaint_after(Duration::from_secs(1));
                }
            });
    }
}

// Textura de luminancia estática. Se crea una vez y se conserva al alternar los planos.
fn horizon() -> ColorImage {
    let [w, h] = [768, 480];
    let mut image = ColorImage::new([w, h], Color32::BLACK);
    for (index, pixel) in image.pixels.iter_mut().enumerate() {
        let x = (index % w) as f32 / w as f32 - 0.5;
        let y = (index / w) as f32 / h as f32;
        let d = y - 0.62 - (x + 0.06).powi(2) * 0.77;
        let glow = (-d.abs() * 10.0 - (x - 0.15).powi(2) * 4.0).exp();
        let rim = (-d.abs() * 196.).exp();
        let haze = (-(x + 0.32 + 0.46 * (y - 0.5)).powi(2) * 16.0 - (y - 0.52).powi(2) * 14.).exp();
        let shade = if d > 0. { (-d * 45.).exp() } else { 1. };
        let channel = |base, a, b, c| (base + (a * glow + b * haze) * shade + c * rim) as u8;
        *pixel = Color32::from_rgb(
            channel(6., 55., 46., 157.),
            channel(11., 102., 23., 140.),
            channel(29., 182., 80., 100.),
        );
    }
    image
}

fn stars(p: &Painter, screen: Rect) {
    let mut seed = 43_u32;
    let mut random = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        seed as f32 / u32::MAX as f32
    };
    for _ in 0..300 {
        let x = random();
        let y = random() * 0.82;
        let light = random().powi(4);
        let near_clock = (x - 0.5).abs() < 0.13 && (y - 0.34).abs() < 0.135;
        if !near_clock && y < 0.615 + (x - 0.44).powi(2) * 0.77 {
            p.circle_filled(
                screen.min + screen.size() * vec2(x, y),
                0.35 + light * 0.85,
                Color32::from_white_alpha((65. + 165. * light) as u8),
            );
        }
    }
}

fn clock(p: &Painter, screen: Rect) {
    let now = chrono::Local::now();
    let scale = (screen.height() / 700.).clamp(0.65, 1.45);
    let at = screen.center() - vec2(0., screen.height() * 0.16);
    p.text(
        at - vec2(0., 70. * scale),
        Align2::CENTER_CENTER,
        icon::PLANET,
        FontId::proportional(30. * scale),
        Color32::from_rgb(176, 213, 255),
    );
    p.text(
        at,
        Align2::CENTER_CENTER,
        now.format("%H:%M").to_string(),
        FontId::proportional(78. * scale),
        Color32::WHITE,
    );
    let weekdays = [
        "Domingo",
        "Lunes",
        "Martes",
        "Miércoles",
        "Jueves",
        "Viernes",
        "Sábado",
    ];
    let months = [
        "enero",
        "febrero",
        "marzo",
        "abril",
        "mayo",
        "junio",
        "julio",
        "agosto",
        "septiembre",
        "octubre",
        "noviembre",
        "diciembre",
    ];
    let day = weekdays[now.weekday().num_days_from_sunday() as usize];
    let date = format!("{day}, {} de {}", now.day(), months[now.month0() as usize]);
    p.text(
        at + vec2(0., 56. * scale),
        Align2::CENTER_CENTER,
        date,
        FontId::proportional(16. * scale),
        Color32::from_white_alpha(200),
    );
}

fn loading(p: &Painter, screen: Rect, transition: &mode::Transition, now: f64) {
    let center = screen.center();
    let pos = center - vec2(0., 20.);
    let progress = transition.progress(now);
    let glyph = if transition.destination {
        icon::PLANET
    } else {
        icon::PULSE
    };
    let ink = Color32::from_rgb(155, 210, 255);
    for i in 0..12 {
        p.circle_filled(pos, 33. + 2. * i as f32, ink.gamma_multiply(0.013));
    }
    p.circle_stroke(pos, 33., Stroke::new(1., ink.gamma_multiply(0.5)));
    p.text(
        pos,
        Align2::CENTER_CENTER,
        glyph,
        FontId::proportional(34.),
        Color32::WHITE,
    );
    let track = Rect::from_center_size(
        center + vec2(0., 49.),
        vec2(232.0_f32.min(screen.width() * 0.6), 5.),
    );
    p.rect_filled(track, 3., Color32::from_white_alpha(38));
    let mut filled = track;
    filled.max.x = track.left() + track.width() * progress;
    p.rect_filled(filled, 3., ink);
    p.circle_filled(filled.right_center() - vec2(2., 0.), 2., Color32::WHITE);
}

pub(super) fn recovery(
    ui: &Ui,
    screen: Rect,
    online: bool,
    theme: SystemSurfacePalette,
) -> Option<bool> {
    let p = ui.painter();
    let dialog = Rect::from_center_size(
        screen.center(),
        vec2((screen.width() - 24.).min(394.), 283.),
    );
    let center = dialog.center_top();
    for i in 1..=14 {
        p.rect_filled(
            dialog.expand(i as f32).translate(vec2(0., 6.)),
            22. + i as f32,
            Color32::from_black_alpha(6),
        );
    }
    p.rect_filled(dialog, 22., theme.card.to_opaque().gamma_multiply(0.96));
    p.rect_stroke(dialog, 22., Stroke::new(1., theme.border));
    let warn = Color32::from_rgb(216, 119, 42);
    let badge = center + vec2(0., 42.);
    p.circle_filled(badge, 25., warn.gamma_multiply(0.16));
    p.text(
        badge,
        Align2::CENTER_CENTER,
        icon::WARNING,
        FontId::proportional(28.),
        warn,
    );
    let title = if online {
        "El entorno dejó de responder"
    } else {
        "Se perdió la conexión"
    };
    p.text(
        center + vec2(0., 94.),
        Align2::CENTER_CENTER,
        title,
        FontId::proportional((dialog.width() / 17.).min(20.)),
        theme.foreground,
    );
    p.text(
        center + vec2(0., 122.),
        Align2::CENTER_CENTER,
        "Tu escritorio se conserva.",
        FontId::proportional(14.),
        theme.muted,
    );
    for (restart, offset, glyph, label) in [
        (true, 179., icon::ARROW_CLOCKWISE, "Reiniciar Stellar"),
        (false, 232., icon::POWER, "Apagar / Volver a Percival"),
    ] {
        let rect =
            Rect::from_center_size(center + vec2(0., offset), vec2(dialog.width() - 44., 44.));
        let button = ui
            .interact(
                rect,
                ui.id().with(("rime-recovery", restart)),
                Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let hot = ui
            .ctx()
            .animate_bool_with_time(button.id, button.hovered(), 0.12);
        let fill = if restart {
            theme.accent
        } else {
            theme.foreground.gamma_multiply(0.08)
        };
        let ink = if restart {
            system_accent_foreground(theme.accent)
        } else {
            theme.foreground
        };
        p.rect_filled(rect, 13., fill.lerp_to_gamma(ink, hot * 0.10));
        p.text(
            rect.left_center() + vec2(24., 0.),
            Align2::CENTER_CENTER,
            glyph,
            FontId::proportional(18.),
            ink,
        );
        p.text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional((rect.width() / 18.).min(14.5)),
            ink,
        );
        if button.clicked() {
            return Some(restart);
        }
    }
    None
}
