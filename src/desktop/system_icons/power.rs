use super::*;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(crate) struct Battery {
    pub percent: Option<u8>,
    pub charging: bool,
    pub plugged: bool,
    pub saver: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Badge {
    None,
    Bolt,
    Leaf,
    Missing,
}

impl Battery {
    pub(crate) fn preview() -> Self {
        Self {
            percent: Some(78),
            ..Self::default()
        }
    }

    fn badge(self) -> Badge {
        if self.percent.is_none() {
            Badge::Missing
        } else if self.saver {
            Badge::Leaf
        } else if self.plugged || self.charging {
            Badge::Bolt
        } else {
            Badge::None
        }
    }
    fn shine(self) -> bool {
        self.badge() == Badge::Bolt && self.charging && self.percent.is_some_and(|n| n < 100)
    }

    pub(crate) fn draw(self, p: &Painter, center: Pos2, width: f32, ink: Color32) {
        let id = p.layer_id().id.with("system-battery");
        let badge = self.badge();
        let scale = width / 40.;
        let rect = Rect::from_center_size(center, vec2(width, 32. * scale));
        let pt = |x, y| rect.min + vec2(x, y) * scale;
        let alpha = if badge == Badge::Missing { 0.40 } else { 1. };
        let pct = self.percent.unwrap_or(0).min(100) as f32 / 100.;
        let level = transition(p, id.with("level"), pct, 0.30);
        let green = color_variant(ink, 0x198c48, 0x58df90);
        let yellow = color_variant(ink, 0xe9b526, 0xffd34f);
        let blue = color_variant(ink, 0x2275d7, 0x65b3ff);
        let red = color_variant(ink, 0xd52f42, 0xff5968);
        let low = pct <= 0.2 && badge == Badge::None;
        let fill = ink
            .lerp_to_gamma(red, transition(p, id.with("low"), low as u8 as f32, 0.18))
            .lerp_to_gamma(
                green,
                transition(p, id.with("save"), self.saver as u8 as f32, 0.18),
            )
            .lerp_to_gamma(
                yellow,
                transition(p, id.with("charge"), self.shine() as u8 as f32, 0.18),
            )
            .lerp_to_gamma(
                blue,
                transition(
                    p,
                    id.with("paused"),
                    (badge == Badge::Bolt && !self.charging && pct < 1.) as u8 as f32,
                    0.18,
                ),
            );
        // Keep the supplied case, but never its example percentage.
        let without_fill = |x: f32, y: f32| !(3.8..30.2).contains(&x) || !(9.0..23.0).contains(&y);
        let case = texture(p, "battery-case", png!("battery"), Some(without_fill));
        let cut = texture(
            p,
            "battery-case-cut",
            png!("battery"),
            Some(|x, y| {
                (!(3.8..30.2).contains(&x) || !(9.0..23.0).contains(&y))
                    && vec2(x - 33.4, y - 24.2).length() > 7.
            }),
        );
        let cut_amount = transition(p, id.with("cut"), (badge != Badge::None) as u8 as f32, 0.18);
        if cut_amount < 1. {
            p.image(
                case,
                rect,
                UV,
                ink.gamma_multiply(alpha * (1. - cut_amount)),
            );
        }
        if cut_amount > 0. {
            p.image(cut, rect, UV, ink.gamma_multiply(alpha * cut_amount));
        }
        if level > 0. && self.percent.is_some() {
            let bar = Rect::from_min_max(pt(4.6, 10.), pt(4.6 + 24.8 * level, 22.));
            p.rect_filled(bar, 1.65 * scale, fill);
            if self.shine() && moving(p) {
                let time = p.ctx().input(|i| (i.time / 1.05).fract() as f32);
                let x = -7. + 40. * (0.5 - 0.5 * (time * std::f32::consts::PI).cos());
                let fade = (time / 0.24).min(1.).min((1. - time) / 0.20);
                let mut mesh = Mesh::default();
                for (i, v) in [0., 1., 0.].into_iter().enumerate() {
                    let color = Color32::from_white_alpha((ink.a() as f32 * 0.32 * fade * v) as u8);
                    for y in [10., 22.] {
                        mesh.colored_vertex(pt(x + 4.5 * i as f32, y), color);
                    }
                }
                mesh.indices
                    .extend_from_slice(&[0, 1, 2, 2, 1, 3, 2, 3, 4, 4, 3, 5]);
                p.with_clip_rect(bar).add(mesh);
                p.ctx().request_repaint();
            }
        }
        for mark in [Badge::Missing, Badge::Bolt, Badge::Leaf] {
            let a = transition(p, id.with(mark as u8), (badge == mark) as u8 as f32, 0.18);
            if a <= 0. {
                continue;
            }
            let line = |w: f32, c: Color32| Stroke::new(w * scale, c.gamma_multiply(a));
            let edge = color_variant(ink, 0xf3f6fa, 0x182232);
            match mark {
                Badge::Bolt => {
                    let border = if self.shine() {
                        color_variant(ink, 0x554019, 0x70521c)
                    } else if pct < 1. {
                        color_variant(ink, 0x173d6b, 0x183f70)
                    } else {
                        edge
                    };
                    let bolt = [
                        pt(34.5, 17.4),
                        pt(28.7, 24.7),
                        pt(32.5, 24.7),
                        pt(31.5, 31.),
                        pt(38.1, 22.6),
                        pt(34.2, 22.6),
                    ];
                    let mut mesh = Mesh::default();
                    for v in bolt {
                        mesh.colored_vertex(v, fill.gamma_multiply(a));
                    }
                    mesh.indices
                        .extend_from_slice(&[0, 1, 2, 0, 2, 5, 2, 4, 5, 2, 3, 4]);
                    p.add(mesh);
                    p.add(Shape::closed_line(bolt.to_vec(), line(1., border)));
                }
                Badge::Leaf => {
                    let edge = color_variant(ink, 0x12472a, 0x17482d);
                    let mut leaf = Vec::new();
                    for [a, b, c, d] in [
                        [
                            pt(39., 18.4),
                            pt(31.2, 18.2),
                            pt(27.7, 21.3),
                            pt(28.5, 25.7),
                        ],
                        [
                            pt(28.5, 25.7),
                            pt(29., 28.7),
                            pt(32.4, 29.4),
                            pt(35.1, 27.5),
                        ],
                        [
                            pt(35.1, 27.5),
                            pt(38.4, 25.1),
                            pt(38.7, 21.5),
                            pt(39., 18.4),
                        ],
                    ] {
                        for i in 0..8 {
                            let t = i as f32 / 8.;
                            let s = 1. - t;
                            leaf.push(
                                a + (b - a) * (3. * s * s * t)
                                    + (c - a) * (3. * s * t * t)
                                    + (d - a) * (t * t * t),
                            );
                        }
                    }
                    leaf.reverse();
                    p.add(Shape::convex_polygon(
                        leaf,
                        green.gamma_multiply(a),
                        line(1., edge),
                    ));
                    p.add(Shape::line(
                        vec![pt(27.5, 30.2), pt(30.4, 25.8), pt(35.8, 21.3)],
                        line(0.9, edge),
                    ));
                }
                Badge::Missing => {
                    for stroke in [line(3.6, edge), line(2.2, ink)] {
                        p.line_segment([pt(30., 20.5), pt(37., 27.5)], stroke);
                        p.line_segment([pt(37., 20.5), pt(30., 27.5)], stroke);
                    }
                }
                Badge::None => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn charge_effect_only_runs_during_real_charging() {
        let mut b = Battery::preview();
        b.plugged = true;
        assert!(!b.shine());
        b.charging = true;
        assert!(b.shine());
        b.saver = true;
        assert_eq!(b.badge(), Badge::Leaf);
        assert!(!b.shine());
        b.saver = false;
        b.percent = Some(100);
        assert!(!b.shine());
        b.percent = None;
        assert_eq!(b.badge(), Badge::Missing);
    }
}
