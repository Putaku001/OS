//! Two short, round-ended sectors around the existing open ring next to Buscar.
use super::*;
use std::f32::consts::{FRAC_PI_2, PI};

#[derive(Default)]
pub(super) struct Selector {
    open: bool,
    reveal: f32,
    pressed: Option<bool>,
}

impl Selector {
    // One reversible timeline. The search pill owns the first 70 ms of the
    // opening animation, then the arcs can use the space it vacated.
    const HANDOFF: f32 = 0.07 / 0.22;

    pub(super) fn is_open(&self) -> bool {
        self.open
    }

    pub(super) fn is_present(&self) -> bool {
        self.is_open() || self.reveal > 0.0
    }

    pub(super) fn advance(&mut self, dt: f32) {
        let delta = if self.open { dt / 0.22 } else { -dt / 0.18 };
        self.reveal = (self.reveal + delta).clamp(0.0, 1.0);
    }

    pub(super) fn search_extent(&self) -> f32 {
        let t = (self.reveal / Self::HANDOFF).min(1.0);
        1.0 - t * t * (3.0 - 2.0 * t)
    }

    fn arc_progress(&self) -> f32 {
        ease_out_cubic(((self.reveal - Self::HANDOFF) / (1.0 - Self::HANDOFF)).max(0.0))
    }

    pub(super) fn toggle(&mut self) {
        self.open = !self.open;
        self.pressed = None;
    }

    pub(super) fn close(&mut self) {
        self.open = false;
        self.pressed = None;
        // A transition suspends menu rendering. Never resume an old exit
        // animation on top of the newly confirmed environment.
        self.reveal = 0.0;
    }

    pub(super) fn regions(&self, screen: Rect, ring: Rect) -> Option<[Rect; 2]> {
        let progress = self.arc_progress();
        (progress > 0.0).then(|| sectors(screen, ring, progress).map(|sector| sector.bounds()))
    }

    /// The upper sector returns false and the right sector returns true.
    pub(super) fn show(
        &mut self,
        ctx: &egui::Context,
        screen: Rect,
        ring: Rect,
        stellar: bool,
        theme: SystemSurfacePalette,
    ) -> Option<bool> {
        if !self.is_present() {
            return None;
        }
        let target = if self.open { 1.0 } else { 0.0 };
        if self.reveal != target {
            ctx.request_repaint();
        }
        let progress = self.arc_progress();
        let arcs = sectors(screen, ring, progress);
        let pointer = ctx.input(|i| i.pointer.interact_pos());
        let hover = pointer
            .filter(|_| progress > 0.0)
            .and_then(|p| arcs.iter().position(|arc| arc.contains(p)).map(|i| i == 1));
        let mut selection = None;
        if self.open {
            let (outside, down, up) = ctx.input(|i| {
                let p = &i.pointer;
                let outside = p.any_pressed()
                    && hover.is_none()
                    && !pointer.is_some_and(|pos| ring.contains(pos));
                (
                    outside || p.secondary_pressed(),
                    p.primary_pressed(),
                    p.primary_released(),
                )
            });
            if outside || ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
            {
                self.toggle();
            } else {
                if down {
                    self.pressed = hover;
                }
                if up && self.pressed.take().is_some_and(|p| Some(p) == hover) {
                    selection = hover;
                    self.toggle();
                }
            }
            if !self.open {
                ctx.request_repaint();
            } else if hover.is_some() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
        }
        if progress == 0.0 {
            return None;
        }
        for (right, arc, id) in [
            (false, arcs[0], "rime-upper-arc"),
            (true, arcs[1], "rime-right-arc"),
        ] {
            let over = self.open && hover == Some(right);
            let hot = ctx.animate_bool_with_time(egui::Id::new(id).with("hot"), over, 0.13);
            let pressed = over && self.pressed == Some(right);
            surface(ctx, id, arc.bounds(), |ui| {
                let p = ui.painter();
                let selected = stellar == right;
                let wash = (if selected { 0.12 } else { 0.0 }) + 0.18 * hot;
                let tint = theme.card.lerp_to_gamma(theme.accent, wash);
                arc.paint(p, tint, theme.border, progress);
                let base = if selected {
                    theme.accent
                } else {
                    theme.card.to_opaque()
                };
                let ink = if selected {
                    system_accent_foreground(base)
                } else {
                    theme.foreground
                };
                let center = arc.point(arc.axis);
                let radius = arc.half * if pressed { 0.68 } else { 0.77 + 0.08 * hot };
                p.circle_filled(center, radius, base.gamma_multiply(progress));
                p.circle_stroke(
                    center,
                    radius,
                    Stroke::new(0.8, ink.gamma_multiply(0.15 * progress)),
                );
                p.text(
                    center,
                    Align2::CENTER_CENTER,
                    if right { icon::PLANET } else { icon::PULSE },
                    FontId::proportional(radius * 1.31),
                    ink.gamma_multiply(progress),
                );
            });
        }
        selection
    }
}

#[derive(Clone, Copy)]
struct Sector {
    origin: Pos2,
    axis: f32,
    radius: f32,
    start: f32,
    end: f32,
    half: f32,
}

fn sectors(screen: Rect, ring: Rect, reveal: f32) -> [Sector; 2] {
    // The horizontal tray has a 58 × 44 button. Its magnifier sits 57 points
    // from the ring. The vertical button has four points of padding per side.
    let scale = if ring.width() > ring.height() * 1.29 {
        ring.width() / 58.0
    } else {
        (ring.width() + 8.0) / 56.0
    };
    let scale = scale
        .clamp(0.75, 1.36)
        .min(screen.width().min(screen.height()) / 170.0)
        .max(0.01);
    let radius = 57.0 * scale;
    let half = 14.0 * scale;
    let sweep = 27.5_f32.to_radians();
    let margin = half + 3.0 * scale;
    let far = radius + margin;
    let mut anchor = ring.center();
    // On a top/right shelf, shift the pair inward together, keeping both
    // directions intact and the original button free for a second click.
    if anchor.y - screen.top() < far {
        anchor.y = ring.bottom() + far;
    }
    if screen.right() - anchor.x < far {
        anchor.x = ring.left() - far;
    }
    let min = screen.min + vec2(margin, far);
    let max = screen.max - vec2(far, margin);
    let target = anchor.clamp(min, max.max(min));
    let origin = ring.center().lerp(target, reveal);
    // An attached shelf may have less space for one cap. Trim that end only,
    // keeping the badges anchored to the ring and the search label clear.
    let fit = |space: f32| ((space - margin) / radius).clamp(0.0, sweep.sin()).asin();
    let left = fit(target.x - screen.left());
    let bottom = fit(screen.bottom() - target.y);
    let expand = 0.25 + 0.75 * reveal;
    [(-FRAC_PI_2, left, sweep), (0.0, sweep, bottom)].map(|(axis, before, after)| Sector {
        origin,
        axis,
        radius: radius * (0.52 + 0.48 * reveal),
        start: axis - before * expand,
        end: axis + after * expand,
        half: half * (0.64 + 0.36 * reveal),
    })
}

impl Sector {
    fn point(self, angle: f32) -> Pos2 {
        self.origin + self.radius * Vec2::angled(angle)
    }

    fn bounds(self) -> Rect {
        let mut rect = Rect::from_two_pos(self.point(self.start), self.point(self.end));
        rect.extend_with(self.point(self.axis));
        rect.expand(self.half)
    }

    /// Distance to the nearest point on the centerline includes both caps.
    fn contains(self, p: Pos2) -> bool {
        let angle = (p - self.origin).angle().clamp(self.start, self.end);
        self.point(angle).distance(p) <= self.half
    }

    fn paint(self, painter: &Painter, tint: Color32, border: Color32, alpha: f32) {
        // Sweep the same gradient around both semicircular caps and both edges.
        // Shared vertices keep the glass even where translucent surfaces meet.
        let mut mesh = Mesh::default();
        let aa = (0.55 / painter.ctx().pixels_per_point()).min(self.half / 4.0);
        let fill = tint.gamma_multiply(0.56 * alpha);
        let mut strip = |mid: Pos2, normal: Vec2| {
            let light = (0.5 - normal.y * 0.42 - normal.x * 0.08).clamp(0.0, 1.0);
            let glint = border.lerp_to_gamma(Color32::WHITE, light * 0.58);
            let shade = Color32::from_black_alpha(44).gamma_multiply(alpha * (1.0 - light));
            let h = self.half;
            let profile = [
                (0.0, fill),
                (h * 0.78, fill),
                (
                    h - aa,
                    fill.lerp_to_gamma(glint.gamma_multiply(alpha), 0.32 * light),
                ),
                (h, glint.gamma_multiply(alpha)),
                (h + aa, shade),
                (h + 6.0, Color32::TRANSPARENT),
            ];
            let base = mesh.vertices.len() as u32;
            let stride = profile.len() as u32;
            for (offset, color) in profile {
                mesh.colored_vertex(mid + offset * normal, color);
            }
            if base > 0 {
                for i in base..base + stride - 1 {
                    mesh.add_triangle(i - stride, i, i + 1);
                    mesh.add_triangle(i - stride, i + 1, i + 1 - stride);
                }
            }
        };
        for (sign, start, end) in [(1.0, self.start, self.end), (-1.0, self.end, self.start)] {
            for i in 0..=24 {
                let angle = egui::lerp(start..=end, i as f32 / 24.0);
                strip(self.point(angle), sign * Vec2::angled(angle));
            }
            for i in 1..=24 {
                strip(
                    self.point(end),
                    sign * Vec2::angled(end + PI * i as f32 / 24.0),
                );
            }
        }
        painter.add(mesh);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_contracts_before_arcs_and_recovers_after_a_reversal() {
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(860., 545.));
        let ring = Rect::from_center_size(pos2(48., 503.), vec2(58., 44.));
        let mut menu = Selector::default();
        for _ in 0..2 {
            menu.toggle();
            menu.advance(0.04);
            assert!(menu.search_extent() > 0.0 && menu.search_extent() < 1.0);
            assert!(menu.regions(screen, ring).is_none());
            for _ in 0..20 {
                menu.advance(0.01);
                assert!(menu.search_extent() == 0.0 || menu.regions(screen, ring).is_none());
            }
            assert_eq!(menu.arc_progress(), 1.0);
            menu.toggle();
            menu.advance(0.05);
            assert!(menu.is_present() && menu.regions(screen, ring).is_some());
            let progress = menu.arc_progress();
            menu.toggle();
            assert_eq!(menu.arc_progress(), progress);
            menu.advance(0.01);
            assert!(menu.arc_progress() > progress);
            menu.toggle();
            for _ in 0..20 {
                menu.advance(0.01);
                assert!(menu.search_extent() == 0.0 || menu.regions(screen, ring).is_none());
            }
            assert!(!menu.is_present());
            assert_eq!(menu.search_extent(), 1.0);
        }
    }

    #[test]
    fn both_sectors_stay_on_screen_and_leave_the_button_free() {
        for size in [vec2(320., 240.), vec2(1280., 720.)] {
            let screen = Rect::from_min_size(pos2(20., 30.), size);
            for x in [screen.left() + 34., screen.right() - 34.] {
                for y in [screen.top() + 34., screen.bottom() - 34.] {
                    let ring = Rect::from_center_size(pos2(x, y), vec2(58., 44.));
                    let [upper, right] = sectors(screen, ring, 1.);
                    for arc in [upper, right] {
                        assert!(screen.contains_rect(arc.bounds()));
                        assert!(!arc.bounds().intersects(ring));
                        assert!(arc.contains(arc.point(arc.axis)));
                        assert!(!arc.contains(arc.bounds().left_top()));
                        for (sign, end) in [(1., arc.end), (-1., arc.start)] {
                            let tangent = Vec2::angled(end + sign * FRAC_PI_2);
                            assert!(arc.contains(arc.point(end) + tangent * (arc.half - 1.)));
                            assert!(!arc.contains(arc.point(end) + tangent * (arc.half + 1.)));
                        }
                    }
                    let gap = upper.point(upper.end).distance(right.point(right.start));
                    assert!(gap > upper.half + right.half);
                }
            }
        }
    }

    #[test]
    fn right_badge_stays_aligned_with_the_ring_at_all_shelf_scales() {
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(860., 545.));
        for scale in [0.75, 1.0, 76.0 / 56.0] {
            for margin in [0., 14.] {
                let origin = pos2(
                    (margin + 34.) * scale,
                    screen.bottom() - (margin + 28.) * scale,
                );
                let ring = Rect::from_center_size(origin, vec2(58., 44.) * scale);
                let [up, right] = sectors(screen, ring, 1.);
                assert!(screen.contains_rect(up.bounds()));
                assert!(screen.contains_rect(right.bounds()));
                assert!(
                    right
                        .point(right.axis)
                        .distance(origin + vec2(57. * scale, 0.))
                        < 0.01
                );
                assert!(right.bounds().right() < (margin + 112.) * scale);
            }
        }
    }

    #[test]
    fn press_and_release_select_one_mode_and_escape_dismisses() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(800., 600.));
        let ring = Rect::from_center_size(pos2(46., 558.), vec2(58., 44.));
        let [up, right] = sectors(screen, ring, 1.).map(|arc| arc.point(arc.axis));
        let palette = system_surface_palette(&Default::default());
        let mut menu = Selector::default();
        let frame = |menu: &mut Selector, event| {
            let mut result = None;
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events: vec![event],
                    ..Default::default()
                },
                |ctx| result = menu.show(ctx, screen, ring, false, palette),
            );
            result
        };
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            pressed,
            button: egui::PointerButton::Primary,
            modifiers: egui::Modifiers::NONE,
        };
        for (pos, target) in [(up, false), (right, true)] {
            menu.toggle();
            menu.reveal = 1.;
            assert_eq!(frame(&mut menu, button(pos, true)), None);
            assert_eq!(frame(&mut menu, button(pos, false)), Some(target));
            assert!(!menu.is_open());
        }
        menu.toggle();
        assert_eq!(frame(&mut menu, button(up, true)), None);
        assert_eq!(frame(&mut menu, button(right, false)), None);
        assert!(menu.is_open());
        let escape = egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        assert_eq!(frame(&mut menu, escape), None);
        assert!(!menu.is_open());
        menu.toggle();
        assert_eq!(frame(&mut menu, button(screen.center(), true)), None);
        assert!(!menu.is_open());
    }
}
