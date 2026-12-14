use eframe::egui::{vec2, Color32, Mesh, Painter, Pos2, Stroke, Vec2};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

/// Radius goes through the icon centers. Angles start at twelve o'clock.
#[derive(Clone, Copy, Debug)]
pub(super) struct Ring {
    pub(super) center: Pos2,
    pub(super) radius: f32,
    pub(super) width: f32,
    pub(super) count: usize,
    pub(super) half: bool,
    pub(super) left: bool,
}

impl Ring {
    fn sign(&self) -> f32 {
        if self.half && self.left {
            -1.0
        } else {
            1.0
        }
    }

    fn direction(&self, angle: f32) -> Vec2 {
        vec2(self.sign() * angle.sin(), -angle.cos())
    }

    fn step(&self) -> f32 {
        if self.half {
            PI / self.count.saturating_sub(1).max(1) as f32
        } else {
            TAU / self.count.max(1) as f32
        }
    }

    fn angle(&self, index: usize) -> f32 {
        if self.half && self.count == 1 {
            FRAC_PI_2
        } else {
            self.step() * index as f32
        }
    }

    pub(super) fn pos(&self, index: usize) -> Pos2 {
        self.center + self.radius * self.direction(self.angle(index))
    }

    pub(super) fn hit(&self, pointer: Pos2) -> Option<usize> {
        if self.count == 0 || self.width <= 0.0 || !pointer.is_finite() {
            return None;
        }
        let d = pointer - self.center;
        let x = d.x * self.sign();
        let half_width = self.width * 0.5;
        // The only interactive parts behind the diameter are the two end caps.
        if self.half && (x < 0.0 || self.count == 1) {
            let index = if d.y < 0.0 { 0 } else { self.count - 1 };
            return (pointer.distance(self.pos(index)) <= half_width).then_some(index);
        }
        if (d.length() - self.radius).abs() > half_width {
            return None;
        }
        let angle = x.atan2(-d.y).rem_euclid(TAU);
        Some((angle / self.step()).round() as usize % self.count)
    }

    /// Bounds of the moving sector and the fraction of each end cap it covers.
    fn highlight_span(&self, position: f32) -> (f32, f32, [f32; 2]) {
        let step = self.step();
        if !self.half {
            // Wrap the center only. The sweep can continue past either side
            // of twelve o'clock without splitting the sector at the seam.
            let mid = position.rem_euclid(self.count as f32) * step;
            return (mid - step * 0.5, mid + step * 0.5, [0.0; 2]);
        }
        let last = (self.count - 1) as f32;
        let center = position.clamp(0.0, last);
        let start = center - 0.5;
        let end = center + 0.5;
        let origin = self.angle(0);
        (
            origin + start.max(0.0) * step,
            origin + end.min(last) * step,
            [(-2.0 * start).max(0.0), (2.0 * (end - last)).max(0.0)],
        )
    }

    pub(super) fn paint(
        &self,
        painter: &Painter,
        fill: Color32,
        edge: Color32,
        highlight: Color32,
        hovered: Option<f32>,
    ) {
        if self.count == 0 || self.width <= 0.0 {
            return;
        }
        let h = self.width * 0.5;
        let aa = (0.5 / painter.ctx().pixels_per_point()).min(h * 0.25);
        let (start, stop) = if self.half {
            (self.angle(0), self.angle(self.count - 1))
        } else {
            (0.0, TAU)
        };
        let mut mesh = Mesh::default();
        let mut band =
            |a: f32, b: f32, caps: [f32; 2], offset: Vec2, profile: &[(f32, Color32)]| {
                let steps = ((b - a) * (self.radius + h) / 4.0).ceil() as usize;
                for side in [-1.0, 1.0] {
                    // Draw a continuous strip across all sectors, leaving the center
                    // transparent even over moving wallpapers.
                    sweep(&mut mesh, profile, steps, |t| {
                        let normal = self.direction(a + (b - a) * t);
                        (self.center + offset + self.radius * normal, normal * side)
                    });
                }
                if self.half {
                    for (angle, sign, coverage) in [(start, -1.0, caps[0]), (stop, 1.0, caps[1])] {
                        if coverage > 0.0 {
                            let center = self.center + offset + self.radius * self.direction(angle);
                            sweep(&mut mesh, profile, 24, |t| {
                                // At both ends the tangent is horizontal. Grow
                                // just that axis so the cap stays flush with the band.
                                let mut normal = self.direction(angle + sign * PI * t);
                                normal.x *= coverage;
                                (center, normal)
                            });
                        }
                    }
                }
            };
        let clear = Color32::TRANSPARENT;
        let shade = Color32::from_black_alpha(44).gamma_multiply(fill.a() as f32 / 255.0);
        band(
            start,
            stop,
            [1.0; 2],
            vec2(0.0, 2.5),
            &[
                (0.0, shade),
                (h - 1.0, shade),
                (h + 3.0, shade.gamma_multiply(0.42)),
                (h + 8.0, clear),
            ],
        );
        band(
            start,
            stop,
            [1.0; 2],
            Vec2::ZERO,
            &[(0.0, fill), (h - aa, fill), (h + aa, clear)],
        );
        if let Some(position) = hovered.filter(|index| index.is_finite()) {
            let (a, b, caps) = self.highlight_span(position);
            band(
                a,
                b,
                caps,
                Vec2::ZERO,
                &[(0.0, highlight), (h - aa, highlight), (h + aa, clear)],
            );
        }
        let rim = aa + 0.35;
        band(
            start,
            stop,
            [1.0; 2],
            Vec2::ZERO,
            &[(h - rim, clear), (h, edge), (h + rim, clear)],
        );
        painter.add(mesh);
        if self.count > 1 {
            let separators = self.count - usize::from(self.half);
            let line = Stroke::new(0.85, edge.gamma_multiply(0.8));
            for i in 0..separators {
                let dir = self.direction((i as f32 + 0.5) * self.step());
                let mid = self.center + self.radius * dir;
                let arm = dir * (h - 3.0).max(0.0);
                painter.line_segment([mid - arm, mid + arm], line);
            }
        }
    }
}

/// Sweep a radial color profile along the band or around an end cap. Adjacent
/// triangles share vertices so translucent edges never darken at each step.
fn sweep(
    mesh: &mut Mesh,
    profile: &[(f32, Color32)],
    steps: usize,
    frame: impl Fn(f32) -> (Pos2, Vec2),
) {
    if steps == 0 {
        return;
    }
    let stride = profile.len() as u32;
    for i in 0..=steps {
        let (origin, normal) = frame(i as f32 / steps as f32);
        let base = mesh.vertices.len() as u32;
        for &(distance, color) in profile {
            mesh.colored_vertex(origin + normal * distance, color);
        }
        if i > 0 {
            for j in 0..stride - 1 {
                let index = base + j;
                mesh.add_triangle(index - stride, index, index + 1);
                mesh.add_triangle(index - stride, index + 1, index + 1 - stride);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ring(half: bool, left: bool, count: usize) -> Ring {
        Ring {
            center: Pos2::new(240.0, 180.0),
            radius: 84.0,
            width: 41.0,
            count,
            half,
            left,
        }
    }

    #[test]
    fn highlight_crosses_the_seam_as_one_continuous_sector() {
        let r = ring(false, false, 8);
        for position in [-0.25, 0.0, 0.25] {
            let (a, b, _) = r.highlight_span(position);
            assert!((b - a - r.step()).abs() < 1e-6);
            assert!(
                (r.direction((a + b) * 0.5) - r.direction(position * r.step())).length() < 1e-6
            );
            assert_eq!(r.highlight_span(position), r.highlight_span(position + 8.0));
        }
    }

    #[test]
    fn highlight_clamps_at_each_cap_and_extends_it_gradually() {
        for left in [false, true] {
            let r = ring(true, left, 7);
            assert_eq!(r.highlight_span(-0.2), r.highlight_span(0.0));
            assert_eq!(r.highlight_span(6.2), r.highlight_span(6.0));
            for (index, coverage) in [(0.0, 1.0), (0.25, 0.5), (0.5, 0.0)] {
                let (a, b, caps) = r.highlight_span(index);
                assert_eq!(a, 0.0);
                assert_eq!(b, (index + 0.5) * r.step());
                assert_eq!(caps, [coverage, 0.0]);
                let (_, end, caps) = r.highlight_span(6.0 - index);
                assert_eq!(end, r.angle(6));
                assert_eq!(caps, [0.0, coverage]);
            }
            // A single item is a disk formed by two complete caps.
            assert_eq!(
                ring(true, left, 1).highlight_span(0.4),
                (FRAC_PI_2, FRAC_PI_2, [1.0; 2])
            );
        }
    }

    #[test]
    fn every_icon_and_both_sides_of_the_top_seam_are_clickable() {
        for (half, count) in [(false, 10), (true, 6), (true, 1), (true, 2), (false, 0)] {
            for left in [false, true] {
                let r = ring(half, left, count);
                assert_eq!(r.hit(r.center), None);
                for index in 0..count {
                    assert_eq!(r.hit(r.pos(index)), Some(index));
                }
            }
        }
        let r = ring(false, false, 8);
        assert_eq!(r.hit(r.center + vec2(-3.0, -84.0)), Some(0));
        assert_eq!(r.hit(r.center + vec2(84.0, 0.0)), Some(2));
        assert_eq!(r.hit(r.center + vec2(0.0, 107.0)), None);
    }

    #[test]
    fn mirrored_half_rings_respect_the_caps_and_leave_the_other_side_free() {
        for left in [false, true] {
            let r = ring(true, left, 5);
            let behind = vec2(-r.sign(), 0.0);
            assert_eq!(r.hit(r.pos(0) + behind * 18.0), Some(0));
            assert_eq!(r.hit(r.pos(4) + behind * 18.0), Some(4));
            assert_eq!(r.hit(r.pos(0) + behind * 24.0), None);
            assert_eq!(r.hit(r.center + behind * 84.0), None);
            assert_eq!(r.hit(r.center - behind * 84.0), Some(2));
        }
    }
}
