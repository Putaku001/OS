//! Paint-only motion. The logical sectors stay still, including while reversing
//! direction, opening another submenu or paging through Shell commands.
use super::*;

#[derive(Default)]
pub(super) struct Motion {
    started: Option<f64>,
    last: f64,
    inner: Selection,
    current: Band,
    outgoing: Option<Band>,
    label: Label,
}

pub(super) struct Frame<'a> {
    painter: &'a Painter,
    palette: SystemSurfacePalette,
    now: f64,
    dt: f32,
    reveal: f32,
}

impl Frame<'_> {
    fn repaint(&self) {
        self.painter.ctx().request_repaint();
    }

    fn progress(&self, start: f64, duration: f32) -> f32 {
        let t = ((self.now - start) as f32 / duration).clamp(0., 1.);
        if t < 1. {
            self.repaint();
        }
        ease_out_cubic(t)
    }
}

// Analytic critically damped spring. Keep the velocity when the pointer
// changes direction, and settle exactly so the idle desktop can sleep.
#[derive(Default)]
struct Spring {
    value: f32,
    velocity: f32,
}

impl Spring {
    fn snap(&mut self, value: f32) {
        self.value = value;
        self.velocity = 0.;
    }

    fn advance(&mut self, target: f32, dt: f32, rate: f32) -> bool {
        let distance = self.value - target;
        let c = self.velocity + rate * distance;
        let decay = (-rate * dt).exp();
        self.value = target + (distance + c * dt) * decay;
        self.velocity = (self.velocity - rate * c * dt) * decay;
        if (self.value - target).abs() < 0.001 && self.velocity.abs() < 0.04 {
            self.snap(target);
            false
        } else {
            true
        }
    }

    fn follow(&mut self, frame: &Frame<'_>, target: f32, rate: f32) -> f32 {
        if self.advance(target, frame.dt, rate) {
            frame.repaint();
        }
        self.value
    }
}

fn distance(ring: Ring, from: f32, to: f32) -> f32 {
    let delta = to - from;
    if ring.half {
        return delta;
    }
    let n = ring.count.max(1) as f32;
    delta - n * (delta / n).round()
}

#[derive(Default)]
struct Selection {
    position: Spring,
    strength: Spring,
}

impl Selection {
    fn update(&mut self, frame: &Frame<'_>, ring: Ring, target: Option<usize>) {
        if let Some(index) = target {
            if self.strength.value == 0. {
                self.position.snap(index as f32);
            }
            let current = self.position.value;
            let next = current + distance(ring, current, index as f32);
            self.position.follow(frame, next, 43.);
        } else {
            self.position.velocity = 0.;
        }
        self.strength
            .follow(frame, if target.is_some() { 1. } else { 0. }, 49.);
    }

    fn proximity(&self, ring: Ring, index: usize) -> f32 {
        let d = distance(ring, self.position.value, index as f32).abs();
        (1. - d).max(0.) * self.strength.value
    }
}

// Cache only paint data for the outgoing page. No callbacks, subtrees or
// platform resources are kept alive after a command can no longer be hit.
#[derive(PartialEq, Clone, Copy)]
struct Face {
    command: Command,
    glyph: &'static str,
    texture: Option<egui::TextureId>,
    enabled: bool,
    checked: bool,
    submenu: bool,
}

impl From<&Item> for Face {
    fn from(item: &Item) -> Self {
        Self {
            command: item.command,
            glyph: item.glyph,
            texture: item.texture.as_ref().map(|t| t.id()),
            enabled: item.enabled,
            checked: item.checked,
            submenu: !item.children.is_empty(),
        }
    }
}

#[derive(Default)]
struct Band {
    faces: Vec<Face>,
    started: f64,
    selection: Selection,
}

impl Motion {
    pub(super) fn is_new(&self) -> bool {
        self.started.is_none()
    }

    pub(super) fn frame<'a>(
        &mut self,
        painter: &'a Painter,
        palette: SystemSurfacePalette,
        now: f64,
    ) -> Frame<'a> {
        let started = *self.started.get_or_insert(now);
        // Don't count a long idle interval as part of a new hover.
        let dt = (now - self.last).clamp(0., 0.05) as f32;
        self.last = now;
        let mut frame = Frame {
            painter,
            palette,
            now,
            dt,
            reveal: 0.,
        };
        frame.reveal = frame.progress(started, 0.15);
        frame
    }

    pub(super) fn rings(
        &mut self,
        frame: &Frame<'_>,
        inner: Ring,
        outer: Ring,
        root: &[Item],
        slots: &[Slot<'_>],
        targets: [Option<usize>; 2],
    ) {
        self.inner.update(frame, inner, targets[0]);
        draw_ring(
            frame,
            inner,
            root.iter().map(Face::from),
            &self.inner,
            frame.reveal,
        );

        let faces = || slots.iter().map(|s| Face::from(s.item));
        if self.current.faces.iter().copied().ne(faces()) {
            let next = Band {
                faces: faces().collect(),
                started: frame.now,
                ..Default::default()
            };
            let old = std::mem::replace(&mut self.current, next);
            self.outgoing = (!old.faces.is_empty()).then_some(old);
        }
        if let Some(old) = &self.outgoing {
            let fade = 1. - frame.progress(self.current.started, 0.105);
            if fade > 0. {
                let old_ring = Ring {
                    count: old.faces.len(),
                    ..outer
                };
                let reveal = fade
                    * ease_out_cubic(
                        ((self.current.started - old.started) as f32 / 0.155).clamp(0., 1.),
                    );
                draw_ring(
                    frame,
                    old_ring,
                    old.faces.iter().copied(),
                    &old.selection,
                    reveal,
                );
            } else {
                self.outgoing = None;
            }
        }
        if !slots.is_empty() {
            let reveal = frame.progress(self.current.started, 0.155);
            self.current.selection.update(frame, outer, targets[1]);
            draw_ring(
                frame,
                outer,
                self.current.faces.iter().copied(),
                &self.current.selection,
                reveal,
            );
        }
    }
}

fn draw_ring(
    frame: &Frame<'_>,
    mut ring: Ring,
    items: impl Iterator<Item = Face>,
    selection: &Selection,
    reveal: f32,
) {
    if ring.count == 0 || reveal <= 0. {
        return;
    }
    let painter = frame.painter;
    let palette = frame.palette;
    let alpha = |c: Color32| c.gamma_multiply(reveal);
    let dark = !color_is_dark(palette.foreground);
    let edge = palette
        .foreground
        .gamma_multiply(if dark { 0.30 } else { 0.22 });
    let detail = mix_system_color(palette.foreground, palette.accent, 0.55);
    // Keep the icons readable as the colored wedge passes underneath them,
    // including when a custom accent is close to the surface color.
    let tint = mix_system_color(palette.accent, palette.foreground, 0.24);
    let strength = selection.strength.value;
    ring.radius *= 0.925 + 0.075 * reveal;
    ring.width *= 0.85 + 0.15 * reveal;
    ring.paint(
        painter,
        alpha(palette.card),
        alpha(edge),
        alpha(tint.gamma_multiply(strength * if dark { 0.47 } else { 0.29 })),
        (strength > 0.).then_some(selection.position.value),
    );
    let scale = (ring.width / 40.).min(1.);
    for (i, item) in items.enumerate() {
        let center = ring.pos(i);
        let emphasis = if item.enabled {
            selection.proximity(ring, i)
        } else {
            0.
        };
        let icon_scale = scale * (1. + 0.115 * emphasis);
        let ink = alpha(if !item.enabled {
            palette.muted.gamma_multiply(0.60)
        } else if item.command == Command::Delete {
            if dark {
                Color32::from_rgb(255, 169, 169)
            } else {
                Color32::from_rgb(165, 41, 52)
            }
        } else {
            palette.foreground
        });
        if let Some(tex) = item.texture {
            painter.image(
                tex,
                Rect::from_center_size(center, Vec2::splat(19. * icon_scale)),
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                alpha(Color32::WHITE),
            );
        } else {
            painter.text(
                center,
                Align2::CENTER_CENTER,
                item.glyph,
                FontId::proportional((42. * icon_scale).round() * 0.5),
                ink,
            );
        }
        if item.checked {
            painter.circle_filled(center + vec2(10., 9.) * scale, 3. * scale, alpha(detail));
        }
        if item.submenu && item.enabled {
            let dir = (center - ring.center).normalized();
            let normal = vec2(-dir.y, dir.x) * 2. * scale;
            let tip = center + dir * (16. + emphasis) * scale;
            let base = tip - dir * 1.85 * scale;
            painter.add(Shape::line(
                vec![base - normal, tip, base + normal],
                Stroke::new(1.1, alpha(detail)),
            ));
        }
    }
}

#[derive(Default)]
struct Label {
    text: String,
    previous: Option<String>,
    changed: f64,
    last_pos: Pos2,
    x: Spring,
    y: Spring,
    width: Spring,
    strength: Spring,
}

impl Motion {
    pub(super) fn label(
        &mut self,
        frame: &Frame<'_>,
        screen: Rect,
        ring: Ring,
        hovered: Option<(Pos2, &str, bool)>,
    ) {
        let label = &mut self.label;
        let painter = frame.painter;
        let palette = frame.palette;
        let fresh = label.strength.value == 0.;
        if let Some((pos, name, submenu)) = hovered {
            let text = if submenu {
                format!("{name}  {}", icon::CARET_RIGHT)
            } else {
                name.to_owned()
            };
            if text != label.text {
                let old = std::mem::replace(&mut label.text, text);
                label.previous = (!fresh).then_some(old);
                label.changed = frame.now;
            }
            label.last_pos = pos;
        }
        let opacity = label
            .strength
            .follow(frame, if hovered.is_some() { 1. } else { 0. }, 58.)
            * frame.reveal;
        if opacity <= 0. {
            return;
        }
        let text_reveal = frame.progress(label.changed, 0.115);
        let layout = |text: &str| {
            painter.layout(
                text.to_owned(),
                FontId::proportional(12.5),
                palette.foreground,
                (screen.width() - 34.).clamp(64., 280.),
            )
        };
        let galley = layout(&label.text);
        let size = galley.size() + vec2(21., 13.);
        let pos = label.last_pos;
        let radius = ring.radius + ring.width * 0.5;
        let right = ring.center.x
            + if ring.half && ring.left {
                ring.width * 0.5
            } else {
                radius
            };
        let left = ring.center.x
            - if ring.half && !ring.left {
                ring.width * 0.5
            } else {
                radius
            };
        let (x, y) = if right + size.x + 14.0 <= screen.right() {
            (right + 8.0, pos.y - size.y * 0.5)
        } else if left - size.x - 14.0 >= screen.left() {
            (left - size.x - 8.0, pos.y - size.y * 0.5)
        } else {
            (
                pos.x - size.x * 0.5,
                if pos.y < screen.center().y {
                    pos.y + 26.0
                } else {
                    pos.y - 26.0 - size.y
                },
            )
        };

        // If the label flips sides at a screen edge, never sweep it over
        // the commands. On the same side, track both the icon and band size.
        let flip = (x - ring.center.x).signum() != (label.x.value - ring.center.x).signum();
        if fresh || flip {
            label.x.snap(x);
            label.y.snap(y);
            label.width.snap(size.x);
        }
        let width = label.width.follow(frame, size.x, 61.);
        let x = label.x.follow(frame, x, 48.);
        let y = label.y.follow(frame, y, 42.);
        let top_left = pos2(
            x.clamp(
                screen.left() + 4.,
                (screen.right() - width - 4.).max(screen.left() + 4.),
            ),
            y.clamp(
                screen.top() + 4.,
                (screen.bottom() - size.y - 4.).max(screen.top() + 4.),
            ),
        );
        let rect = Rect::from_min_size(top_left, vec2(width, size.y));
        painter.rect_filled(rect, 9., palette.card.gamma_multiply(opacity));
        painter.rect_stroke(
            rect,
            9.,
            Stroke::new(0.8, palette.foreground.gamma_multiply(0.24 * opacity)),
        );
        let clip = painter.with_clip_rect(rect.shrink(3.));
        let origin = top_left + vec2(10.5, 6.5);
        let ink = |alpha: f32| palette.foreground.gamma_multiply(opacity * alpha);
        if let Some(old) = &label.previous {
            let fade = 1. - text_reveal * 1.6;
            if fade > 0. {
                clip.galley_with_override_text_color(
                    origin - vec2(0., 5. * text_reveal),
                    layout(old),
                    ink(fade),
                );
            } else {
                label.previous = None;
            }
        }
        clip.galley_with_override_text_color(
            origin + vec2(0., 4. * (1. - text_reveal)),
            galley,
            ink(text_reveal),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_closed_rings_take_the_shortcut_across_twelve() {
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(800., 600.));
        let (ring, _) = rings(screen.center(), screen, false, 10, 0);
        assert_eq!(distance(ring, 9., 0.), 1.);
        assert_eq!(distance(ring, 0., 9.), -1.);
        assert_eq!(distance(ring, -0.5, 8.), -1.5);
        for left in [true, false] {
            let half = Ring {
                half: true,
                left,
                ..ring
            };
            assert_eq!(distance(half, 9., 0.), -9.);
        }
    }

    #[test]
    fn motion_is_time_based_and_can_reverse_before_settling() {
        let mut values = vec![];
        for hz in [30, 60, 120] {
            let mut spring = Spring::default();
            for _ in 0..hz / 10 {
                spring.advance(1., 1. / hz as f32, 43.);
            }
            assert!((0.90..0.99).contains(&spring.value));
            values.push(spring.value);
            assert!(spring.advance(0., 1. / hz as f32, 43.));
            assert!(spring.value > 0. && spring.velocity < 0.);
            assert!(!(0..hz).all(|_| spring.advance(0., 1. / hz as f32, 43.)));
            assert_eq!((spring.value, spring.velocity), (0., 0.));
        }
        assert!(values.windows(2).all(|v| (v[0] - v[1]).abs() < 1e-5));
    }

    #[test]
    fn pointer_can_switch_submenus_then_click_while_highlight_is_moving() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(900., 600.));
        let mut menu = Menu {
            anchor: screen.center(),
            target: Target::Background(PathBuf::new()),
            root: system_options(Default::default(), None, false),
            shell: None,
            loading: false,
            navigation: Default::default(),
        };
        let (ring, _) = rings(menu.anchor, screen, false, menu.root.len(), 0);
        let palette = system_surface_palette(&Default::default());
        let draw = |menu: &mut Menu, frame: usize, slot: usize, press: Option<bool>| {
            let pos = ring.pos(slot);
            let mut input = egui::RawInput {
                time: Some(1. + frame as f64 / 60.),
                screen_rect: Some(screen),
                ..Default::default()
            };
            input.events.push(egui::Event::PointerMoved(pos));
            if let Some(pressed) = press {
                input.events.push(egui::Event::PointerButton {
                    pos,
                    pressed,
                    button: egui::PointerButton::Primary,
                    modifiers: Default::default(),
                });
            }
            let mut outcome = Outcome::Stay;
            let _ = ctx.run(input, |ctx| outcome = menu.show(ctx, screen, palette));
            outcome
        };
        for frame in 0..24 {
            draw(&mut menu, frame, 0, None);
        }
        assert_eq!(menu.navigation.motion.current.faces.len(), 5);
        draw(&mut menu, 24, 1, None);
        let motion = &menu.navigation.motion;
        assert!(motion.inner.position.value > 0. && motion.inner.position.value < 1.);
        assert!(motion.label.previous.is_some());
        for frame in 25..=36 {
            draw(&mut menu, frame, 1, None);
        }
        let motion = &menu.navigation.motion;
        assert_eq!(motion.current.faces.len(), 4);
        assert_eq!(motion.outgoing.as_ref().unwrap().faces.len(), 5);
        for frame in 37..=50 {
            draw(&mut menu, frame, 1, None);
        }
        assert!(menu.navigation.motion.outgoing.is_none());
        draw(&mut menu, 51, 2, Some(true));
        let outcome = draw(&mut menu, 52, 2, Some(false));
        assert!(menu.navigation.motion.inner.position.value < 2.);
        assert!(matches!(outcome, Outcome::Invoke(Command::Refresh)));
    }
}
