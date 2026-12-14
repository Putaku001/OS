//! Dos superficies acotadas al escritorio. No cambian la cuadrícula ni el área de trabajo.
mod host;
mod mode;
mod plane;
mod reader;
mod selector;
#[cfg(test)]
mod tests;

use super::*;
use egui_phosphor::regular as icon;
use percival_core::{Metrics, Phase, Snapshot};
use reader::Reader;

pub(super) struct Overlay {
    mode: mode::Mode,
    sky: Option<TextureHandle>,
    fade_started: Option<f64>,
    selector: selector::Selector,
    ring: Option<Rect>,
    reader: Option<Reader>,
    visible: Option<Snapshot>,
    corner: u8,
    pub(super) layout: Option<Layout>,
}

impl Overlay {
    pub(super) fn connect(ctx: &egui::Context) -> Self {
        Self {
            mode: Default::default(),
            sky: None,
            fade_started: None,
            selector: Default::default(),
            ring: None,
            reader: Reader::start(ctx),
            visible: None,
            corner: 0,
            layout: None,
        }
    }

    pub(super) fn menu_open(&self) -> bool {
        self.selector.is_present()
    }

    pub(super) fn search_extent(&self) -> f32 {
        self.selector.search_extent()
    }

    // Prueba visual aislada. Usa el mismo recorrido egui del botón y de los dos arcos.
    #[cfg(debug_assertions)]
    pub(super) fn review_selector(&self, ctx: &egui::Context, input: &mut egui::RawInput) {
        let Some(action) = std::env::args()
            .find_map(|arg| arg.strip_prefix("--mbs-review-switch=").map(str::to_owned))
        else {
            return;
        };
        if !std::env::var("PERCIVAL_INSTANCE").is_ok_and(|s| s.starts_with("rime-ui-")) {
            return;
        }
        let Some(ring) = self.ring else { return };
        let id = egui::Id::new("rime-review-sequence");
        let frame = ctx.data_mut(|d| {
            let n = d.get_temp::<u32>(id).unwrap_or(0);
            d.insert_temp(id, n + 1);
            n
        });
        let (pos, tick) = match frame {
            3..=5 => (ring.center(), frame - 3),
            16..=18 if action == "close" => (ring.center(), frame - 16),
            25..=27 if action == "right" || action == "upper" => {
                let Some(arcs) = self.selector.regions(ctx.screen_rect(), ring) else {
                    return;
                };
                (arcs[usize::from(action == "right")].center(), frame - 25)
            }
            _ => return,
        };
        input.focused = true;
        input
            .events
            .retain(|e| !matches!(e, egui::Event::PointerGone));
        input.events.push(egui::Event::PointerMoved(pos));
        if tick != 0 {
            input.events.push(egui::Event::PointerButton {
                pos,
                pressed: tick == 1,
                button: egui::PointerButton::Primary,
                modifiers: egui::Modifiers::NONE,
            });
        }
    }

    pub(super) fn menu_regions(&self, screen: Rect) -> Option<[Rect; 2]> {
        self.selector.regions(screen, self.ring?)
    }

    pub(super) fn ring_button(&mut self, ring: Rect, clicked: bool) {
        self.ring = Some(ring);
        if clicked {
            self.selector.toggle();
        }
    }

    pub(super) fn covers_desktop(&self) -> bool {
        self.mode.covers_desktop()
    }

    fn select(&mut self, destination: bool, now: f64) {
        if !self.mode.failed && destination == self.mode.stellar {
            return;
        }
        self.selector.close();
        self.mode.begin(destination, now);
        if !destination && !self.mode.online {
            self.mode.observe(None, now);
        } else if !self
            .reader
            .as_ref()
            .is_some_and(|r| r.set_stellar(destination))
        {
            self.mode.fail();
        }
    }

    pub(super) fn sync(&mut self, ctx: &egui::Context) {
        let (now, dt) = ctx.input(|i| (i.time, i.stable_dt.min(0.05)));
        // Update before desktop hit testing so input and painting share the same bounds.
        self.selector.advance(dt);
        if self
            .reader
            .as_ref()
            .is_some_and(|r| r.apply(&mut self.visible))
        {
            self.mode
                .observe(self.visible.as_ref().map(|s| s.environment), now);
        }
        let transitioning = self.mode.transition.is_some();
        self.mode.advance(now);
        if transitioning && self.mode.transition.is_none() {
            self.fade_started = Some(now);
        }
        if self.mode.transition.is_some() || self.mode.failed {
            self.selector.close();
        }
    }

    pub(super) fn show_menu(
        &mut self,
        ctx: &egui::Context,
        screen: Rect,
        palette: SystemSurfacePalette,
    ) {
        let Some(ring) = self.ring else {
            return;
        };
        if let Some(stellar) = self
            .selector
            .show(ctx, screen, ring, self.mode.stellar, palette)
        {
            self.select(stellar, ctx.input(|i| i.time));
            ctx.request_repaint();
        }
    }

    pub(super) fn fade(&mut self, ctx: &egui::Context) {
        if let Some(start) = self.fade_started {
            let alpha = 1.0
                - ease_out_cubic(((ctx.input(|i| i.time) - start) as f32 / 0.42).clamp(0.0, 1.0));
            if alpha <= 0.0 {
                self.fade_started = None;
            } else {
                ctx.layer_painter(egui::LayerId::new(
                    egui::Order::Tooltip,
                    egui::Id::new("mode-fade"),
                ))
                .rect_filled(
                    ctx.screen_rect(),
                    0.0,
                    Color32::from_rgb(12, 17, 38).gamma_multiply(alpha),
                );
                ctx.request_repaint();
            }
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Layout {
    pub(super) bar: Rect,
    pub(super) metrics: Rect,
}

impl Layout {
    fn new(usable: Rect, corner: u8) -> Self {
        let area = usable.shrink(12.0);
        let size = vec2(area.width().min(284.0), 48.0);
        let bar = Rect::from_center_size(area.center_bottom() - vec2(0.0, 24.0), size);
        let panel_size = vec2(area.width().min(202.0), 128.0);
        let align = match corner {
            1 => Align2::LEFT_TOP,
            2 => Align2::LEFT_BOTTOM,
            3 => Align2::RIGHT_BOTTOM,
            _ => Align2::RIGHT_TOP,
        };
        let mut metrics = align.align_size_within_rect(panel_size, area);
        if metrics.intersects(bar.expand(8.0)) {
            metrics = metrics.translate(vec2(0.0, bar.top() - 8.0 - metrics.bottom()));
        }
        Self { bar, metrics }
    }
}

impl DesktopApp {
    pub(super) fn update_percival(&mut self, desktop: Rect) {
        let overlay = &mut self.percival;
        if !overlay
            .visible
            .as_ref()
            .is_some_and(|s| s.phase.overlay_visible())
        {
            overlay.layout = None;
            return;
        }
        let usable = self.desktop_grid_area(desktop);
        let bounds = if usable.width() < 232.0 || usable.height() < 208.0 {
            desktop
        } else {
            usable
        };
        self.percival.layout = Some(Layout::new(bounds, self.percival.corner));
    }

    pub(super) fn paint_percival(&mut self, ctx: &egui::Context) {
        let (Some(layout), Some(snapshot)) = (self.percival.layout, &self.percival.visible) else {
            return;
        };
        let palette = system_surface_palette(&self.system_appearance);
        let warming = snapshot.phase == Phase::WarmingUp;
        surface(ctx, "percival-metrics", layout.metrics, |ui| {
            self.percival_background(ui.painter(), layout.metrics, 18.0, palette);
            draw_metrics(ui.painter(), layout.metrics, palette, snapshot.metrics);
        });
        let action = surface(ctx, "percival-bar", layout.bar, |ui| {
            self.percival_background(ui.painter(), layout.bar, 24.0, palette);
            draw_bar(ui, layout.bar, palette, warming)
        });
        match action {
            Some(Action::Move) => {
                self.percival.corner = (self.percival.corner + 1) % 4;
                ctx.request_repaint();
            }
            Some(Action::Pause) => {
                if let Some(reader) = &self.percival.reader {
                    reader.pause();
                }
            }
            None => {}
        }
    }

    fn percival_background(
        &self,
        painter: &Painter,
        rect: Rect,
        radius: f32,
        palette: SystemSurfacePalette,
    ) {
        let rounding = Rounding::same(radius);
        self.paint_app_drawer_glass(painter, rect, radius, true);
        painter.rect_filled(rect, rounding, palette.card.gamma_multiply(0.92));
        painter.rect_stroke(rect, rounding, Stroke::new(1.0, palette.border));
    }
}

fn surface<R>(ctx: &egui::Context, id: &str, rect: Rect, contents: impl FnOnce(&mut Ui) -> R) -> R {
    let area = egui::Area::new(egui::Id::new(id))
        .order(egui::Order::Tooltip)
        .fixed_pos(rect.min)
        .movable(false)
        .constrain(false)
        .fade_in(false)
        .sense(Sense::hover());
    let layer = area.layer();
    let output = area.show(ctx, |ui| {
        ui.set_min_size(rect.size());
        ui.set_max_size(rect.size());
        ui.set_clip_rect(ctx.screen_rect());
        ui.interact(rect, ui.id().with("shield"), Sense::click_and_drag());
        contents(ui)
    });
    ctx.move_to_top(layer);
    output.inner
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Action {
    Move,
    Pause,
}

fn draw_bar(ui: &mut Ui, rect: Rect, theme: SystemSurfacePalette, warming: bool) -> Option<Action> {
    let painter = ui.painter();
    let at = |x| rect.left_center() + vec2(x, 0.0);
    let badge = at(25.0);
    painter.circle_filled(badge, 16.0, theme.accent);
    painter.text(
        badge,
        Align2::CENTER_CENTER,
        icon::PULSE,
        FontId::proportional(21.0),
        system_accent_foreground(theme.accent),
    );
    painter.text(
        at(50.0),
        Align2::LEFT_CENTER,
        "Sistema",
        FontId::proportional(16.0),
        theme.foreground,
    );
    let led = if warming {
        Color32::from_rgb(222, 151, 34)
    } else {
        Color32::from_rgb(28, 183, 126)
    };
    painter.circle_filled(at(121.0), 3.5, led);
    if rect.width() >= 264.0 {
        painter.text(
            at(131.0),
            Align2::LEFT_CENTER,
            if warming { "Iniciando" } else { "En vivo" },
            FontId::proportional(12.5),
            theme.muted,
        );
    }
    let divider = rect.right_center() - vec2(86.0, 0.0);
    painter.vline(
        divider.x,
        divider.y - 10.0..=divider.y + 10.0,
        Stroke::new(1.0, theme.border),
    );
    for (offset, action, glyph, hint) in [
        (61.0, Action::Move, icon::CORNERS_OUT, "Cambiar de esquina"),
        (
            25.0,
            Action::Pause,
            icon::X,
            "Ocultar y pausar (Win + Ctrl)",
        ),
    ] {
        let center = rect.right_center() - vec2(offset, 0.0);
        let hit = Rect::from_center_size(center, Vec2::splat(34.0));
        let response = ui
            .interact(hit, ui.id().with(hint), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(hint);
        let mut ink = theme.foreground;
        if response.hovered() || response.is_pointer_button_down_on() {
            let color = if action == Action::Pause {
                ink = Color32::WHITE;
                Color32::from_rgb(183, 65, 74)
            } else {
                theme.foreground.gamma_multiply(0.11)
            };
            ui.painter().circle_filled(center, 16.0, color);
        }
        ui.painter().text(
            center,
            Align2::CENTER_CENTER,
            glyph,
            FontId::proportional(19.0),
            ink,
        );
        if response.clicked() {
            return Some(action);
        }
    }
    None
}

fn percent(value: Option<f32>) -> String {
    value
        .filter(|p| (0.0..=100.0).contains(p))
        .map_or_else(|| "—".into(), |p| format!("{p:.0}%"))
}

fn ram(metrics: Option<Metrics>) -> (String, f32) {
    let Some(m) =
        metrics.filter(|m| m.total_memory_bytes > 0 && m.used_memory_bytes <= m.total_memory_bytes)
    else {
        return ("—".into(), 0.0);
    };
    let gib = 1024.0_f64.powi(3);
    (
        format!(
            "{:.1} / {:.1} GiB",
            m.used_memory_bytes as f64 / gib,
            m.total_memory_bytes as f64 / gib
        ),
        m.used_memory_bytes as f32 / m.total_memory_bytes as f32,
    )
}

fn draw_metrics(p: &Painter, rect: Rect, theme: SystemSurfacePalette, metrics: Option<Metrics>) {
    let left = rect.left() + 15.0;
    let right = rect.right() - 15.0;
    let cpu = metrics.map(|m| m.cpu_percent);
    let (memory, ratio) = ram(metrics);
    let cpu_color = theme.accent;
    let ram_color = if color_is_dark(theme.foreground) {
        Color32::from_rgb(15, 153, 144)
    } else {
        Color32::from_rgb(72, 218, 192)
    };
    for (y, glyph, title, label, amount, color) in [
        (
            20.0,
            icon::CPU,
            "CPU",
            percent(cpu),
            cpu.unwrap_or_default() / 100.0,
            cpu_color,
        ),
        (59.0, icon::MEMORY, "RAM", memory, ratio, ram_color),
    ] {
        let y = rect.top() + y;
        p.text(
            pos2(left + 8.0, y),
            Align2::CENTER_CENTER,
            glyph,
            FontId::proportional(16.0),
            theme.foreground,
        );
        p.text(
            pos2(left + 21.0, y),
            Align2::LEFT_CENTER,
            title,
            FontId::proportional(12.5),
            theme.foreground,
        );
        p.text(
            pos2(right, y),
            Align2::RIGHT_CENTER,
            label,
            FontId::proportional(13.0),
            theme.foreground,
        );
        let track = Rect::from_min_max(pos2(left, y + 14.0), pos2(right, y + 18.0));
        p.rect_filled(track, 2.0, theme.foreground.gamma_multiply(0.12));
        if amount > 0.0 {
            let width = (track.width() * amount.min(1.0)).max(3.0);
            p.rect_filled(
                Rect::from_min_size(track.min, vec2(width, track.height())),
                2.0,
                color,
            );
        }
    }
    let y = rect.top() + 105.0;
    let mid = rect.center().x;
    let divider = Stroke::new(1.0, theme.foreground.gamma_multiply(0.12));
    p.hline(left..=right, y - 16.0, divider);
    p.vline(mid, y - 6.0..=y + 6.0, divider);
    let (rate_label, rate) = frame_rate(metrics);
    for (x, end, label, value) in [
        (
            left,
            mid - 12.0,
            "GPU",
            percent(metrics.and_then(|m| m.gpu_percent)),
        ),
        (mid + 12.0, right, rate_label, rate),
    ] {
        p.text(
            pos2(x, y),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(12.0),
            theme.muted,
        );
        p.text(
            pos2(end, y),
            Align2::RIGHT_CENTER,
            value,
            FontId::proportional(13.0),
            theme.foreground,
        );
    }
}

fn frame_rate(metrics: Option<Metrics>) -> (&'static str, String) {
    if let Some(fps) = metrics
        .and_then(|m| m.fps)
        .filter(|v| v.is_finite() && *v >= 0.0)
    {
        return ("FPS", format!("{fps:.0}"));
    }
    let hz = metrics
        .and_then(|m| m.refresh_hz)
        .filter(|v| v.is_finite() && *v > 0.0);
    ("Hz", hz.map_or_else(|| "—".into(), |v| format!("{v:.0}")))
}
