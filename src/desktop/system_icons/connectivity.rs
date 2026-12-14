use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Wifi {
    Off,
    Disconnected,
    Connecting,
    Switching,
    Connected(u8),
    NoInternet(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Bluetooth {
    Off,
    Idle,
    Scanning,
    Connecting,
    Connected,
    Switching,
    Error,
}

fn pulse(t: f32, delay: f32) -> f32 {
    if t < delay {
        return 0.20;
    }
    keyframes(
        ((t - delay) / 1.05).fract(),
        &[(0., 0.20), (0.35, 1.), (0.55, 1.), (1., 0.20)],
    )
}

fn wave_time(p: &Painter, id: Id, active: bool, scanning: bool) -> Option<f32> {
    let now = p.ctx().input(|i| i.time);
    if !active || !moving(p) {
        p.ctx().data_mut(|d| d.remove::<(bool, f64)>(id));
        return None;
    }
    let since = p.ctx().data_mut(|d| {
        let wave = d.get_temp_mut_or_insert_with(id, || (scanning, now));
        if wave.0 != scanning {
            *wave = (scanning, now);
        }
        wave.1
    });
    p.ctx().request_repaint();
    Some((now - since).max(0.) as f32)
}

fn warning(p: &Painter, rect: Rect, color: Color32) {
    let pt = |y| rect.min + vec2(28., y) * rect.width() / 32.;
    p.line_segment(
        [pt(19.), pt(23.6)],
        Stroke::new(2.4 * rect.width() / 32., color),
    );
    p.circle_filled(pt(27.), 1.35 * rect.width() / 32., color);
}

impl Wifi {
    pub(crate) fn signal(percent: u8) -> Self {
        Self::Connected(match percent {
            0 => 0,
            1..=33 => 1,
            34..=66 => 2,
            _ => 3,
        })
    }

    pub(crate) fn connected(self) -> bool {
        matches!(self, Self::Connected(_) | Self::NoInternet(_))
    }

    pub(crate) fn draw(self, p: &Painter, center: Pos2, size: f32, ink: Color32, live: bool) {
        let id = p.layer_id().id.with("wifi-status");
        let fade = |index: u8, v: f32| {
            if live {
                transition(p, id.with(index), v, 0.18)
            } else {
                v
            }
        };
        let mut rect = Rect::from_center_size(center, Vec2::splat(size));
        let searching = matches!(self, Self::Switching | Self::Connecting);
        let time = if live {
            wave_time(p, id, searching, false)
        } else {
            None
        };
        let entry = if self == Self::Switching {
            curve(time.unwrap_or(1.) / 0.24)
        } else {
            1.
        };
        rect = rect.translate(vec2(0., 1. - entry) * size / 32.);
        let off = fade(4, u8::from(self == Self::Off) as f32);
        if off > 0. {
            p.image(
                mask(p, "wifi-off", png!("wifi-off")),
                rect,
                UV,
                ink.gamma_multiply(off),
            );
        }
        let level = match self {
            Self::Connected(n) | Self::NoInternet(n) => Some(n),
            _ => None,
        };
        // Split the supplied 128px PNG in the transparent space between
        // concentric arcs, keeping all antialiased edge pixels intact.
        fn band(x: f32, y: f32) -> u8 {
            let r = vec2(x - 16., y - 25.).length();
            if r < 3.7 {
                0
            } else if r < 9.0 {
                1
            } else if r < 15.6 {
                2
            } else {
                3
            }
        }
        let layers: [(&str, fn(f32, f32) -> bool); 4] = [
            ("wifi-dot", |x, y| band(x, y) == 0),
            ("wifi-1", |x, y| band(x, y) == 1),
            ("wifi-2", |x, y| band(x, y) == 2),
            ("wifi-3", |x, y| band(x, y) == 3),
        ];
        for (i, (name, test)) in layers.into_iter().enumerate() {
            let visibility = fade(
                i as u8,
                if level.is_some_and(|n| n >= i as u8) {
                    1.
                } else if self == Self::Disconnected {
                    if i == 0 {
                        1.
                    } else {
                        0.62
                    }
                } else {
                    0.20
                },
            );
            let v = if searching {
                time.map_or(0.55, |s| pulse(s, 0.12 * i as f32))
            } else {
                visibility
            };
            if off < 1. {
                p.image(
                    texture(p, name, png!("wifi"), Some(test)),
                    rect,
                    UV,
                    ink.gamma_multiply((1. - off) * v * entry),
                );
            }
        }
        let warn = fade(5, u8::from(matches!(self, Self::NoInternet(_))) as f32);
        if warn > 0. {
            warning(p, rect, ink.gamma_multiply(warn));
        }
    }
}

impl Bluetooth {
    pub(crate) fn draw(self, p: &Painter, center: Pos2, size: f32, ink: Color32, live: bool) {
        let id = p.layer_id().id.with("bluetooth-status");
        let fade = |index: u8, v: f32| {
            if live {
                transition(p, id.with(index), v, 0.18)
            } else {
                v
            }
        };
        let active = matches!(self, Self::Scanning | Self::Connecting | Self::Switching);
        let time = if live {
            wave_time(p, id, active, self == Self::Scanning)
        } else {
            None
        };
        let entry = if self == Self::Switching {
            curve(time.unwrap_or(1.) / 0.24)
        } else {
            1.
        };
        let rect = Rect::from_center_size(
            center - vec2(1. - entry, 0.) * size / 32.,
            Vec2::splat(size),
        );
        let off = fade(0, u8::from(self == Self::Off) as f32);
        if off > 0. {
            p.image(
                mask(p, "bt-off", png!("bluetooth-off")),
                rect,
                UV,
                ink.gamma_multiply(off),
            );
        }
        let alpha = fade(
            1,
            match self {
                Self::Connected => 1.,
                Self::Scanning => 0.80,
                _ => 0.68,
            },
        );
        let dots = fade(2, u8::from(self == Self::Connected) as f32);
        if off < 1. {
            let layers: [(&str, fn(f32, f32) -> bool); 5] = [
                ("bt-left", |x, _| x < 7.),
                ("bt-right", |x, _| x > 25.),
                ("bt-stem", |x, _| (x - 16.).abs() <= 1.5),
                ("bt-upper", |x, y| {
                    (7.0..=25.).contains(&x) && (x - 16.).abs() > 1.5 && (x > 16.) == (y < 16.)
                }),
                ("bt-lower", |x, y| {
                    (7.0..=25.).contains(&x) && (x - 16.).abs() > 1.5 && (x > 16.) != (y < 16.)
                }),
            ];
            for (i, (name, test)) in layers.into_iter().enumerate() {
                let v = match self {
                    Self::Scanning if i < 2 => time.map_or(0.55, |s| pulse(s, 0.36 * i as f32)),
                    Self::Switching | Self::Connecting => time.map_or(0.55, |s| {
                        pulse(s, if i < 2 { 0.36 } else { 0.12 * (i - 2) as f32 })
                    }),
                    _ if i < 2 => dots,
                    _ => alpha,
                };
                if v > 0. {
                    p.image(
                        texture(p, name, png!("bluetooth"), Some(test)),
                        rect,
                        UV,
                        ink.gamma_multiply((1. - off) * v * entry),
                    );
                }
            }
        }
        let warn = fade(3, u8::from(self == Self::Error) as f32);
        if warn > 0. {
            warning(p, rect, ink.gamma_multiply(warn));
        }
    }
}
