use std::collections::HashMap;

use eframe::egui::{
    self, emath::TSTransform, pos2, vec2, Align2, Color32, FontId, Id, LayerId, Order, Pos2, Rect,
    Rounding, Sense, Stroke, Vec2,
};

mod appearance;
pub(crate) use appearance::*;
mod chrome;
pub(crate) use chrome::*;

/// El mosaico conserva sus celdas lógicas para el arrastre y los límites mínimos.
/// La separación es solo presentación y se comparte con la previsualización.
fn presentation_rect(ctx: &egui::Context, rect: Rect, snapped: bool, maximized: bool) -> Rect {
    if snapped && !maximized {
        rect.shrink((appearance(ctx).gap * 0.5).min(rect.width().min(rect.height()) * 0.1))
    } else {
        rect
    }
}

/// Fondo ya difuminado del escritorio, publicado por el compositor una vez por frame.
pub(crate) fn set_window_backdrop(
    ctx: &egui::Context,
    texture: Option<egui::TextureId>,
    screen: Rect,
) {
    ctx.data_mut(|data| data.insert_temp(Id::new("mbs-window-backdrop"), (texture, screen)));
}

const DEFAULT_SPLIT: f32 = 0.5;
const MIN_SPLIT_PANE: f32 = 360.0;
const WORKSPACE_COUNT: usize = 8;

pub(crate) fn work_area(ctx: &egui::Context) -> Rect {
    ctx.data(|d| d.get_temp::<Rect>(Id::new("mbs-work-area")))
        .unwrap_or_else(|| ctx.screen_rect())
}

#[derive(Clone, Copy)]
struct PreviewAnimation {
    rect: Rect,
    opacity: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MbsZone {
    Top,
    Left,
    Right,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MbsWindowVisibility {
    Visible,
    Minimized,
    Closed,
}

#[derive(Clone, Copy)]
pub(crate) struct MbsWindowRequest {
    pub owner: &'static str,
    /// Id del `Area` de la ventana: el MBS anima su capa (escala y movimiento).
    pub layer: Id,
    pub title: &'static str,
    pub target: Rect,
    pub visibility: MbsWindowVisibility,
    pub dragging: bool,
    pub resizing: bool,
    pub snapped: bool,
    /// Zona de mosaico que ocupa la ventana (si esta en mosaico).
    pub zone: Option<MbsZone>,
    pub maximized: bool,
    pub focused: bool,
}

#[derive(Clone, Copy)]
pub(crate) struct MbsWindowFrame {
    pub rect: Rect,
    pub opacity: f32,
    pub interaction_enabled: bool,
    pub effect_strength: f32,
}

#[derive(Clone, Copy)]
pub(crate) enum MbsDesktopAction {
    Activate(&'static str),
}

/// Nombre unico de una ventana: "explorer" para la principal, "explorer#2" para la segunda, etc.
/// Se guarda una sola vez por instancia porque el gestor indexa las ventanas por `&'static str`.
pub(crate) fn instance_owner(base: &'static str, instance: u32) -> &'static str {
    if instance == 0 {
        return base;
    }
    static OWNERS: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<(&'static str, u32), &'static str>>,
    > = std::sync::OnceLock::new();
    let mut owners = OWNERS
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    owners
        .entry((base, instance))
        .or_insert_with(|| Box::leak(format!("{base}#{}", instance + 1).into_boxed_str()))
}

/// Aplicacion a la que pertenece una ventana ("explorer#2" -> "explorer").
pub(crate) fn owner_app(owner: &str) -> &str {
    owner.split('#').next().unwrap_or(owner)
}

/// Duraciones de las animaciones de ventana (segundos, antes del multiplicador de velocidad).
const OPEN_DURATION: f32 = 0.22;
const CLOSE_DURATION: f32 = 0.16;
const MINIMIZE_DURATION: f32 = 0.30;
const LAYOUT_DURATION: f32 = 0.24;

/// Parte de la ventana que siempre queda dentro de la pantalla para poder volver a agarrarla.
const VISIBLE_GRIP_WIDTH: f32 = 140.0;
const VISIBLE_GRIP_HEIGHT: f32 = 44.0;
const RESIZE_EDGE: f32 = 6.0;
const RESIZE_CORNER: f32 = 16.0;

/// Limites de tamano que el MBS impone a cada app.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct MbsWindowLimits {
    pub min: Vec2,
    pub snapped_min: Vec2,
    pub default: Vec2,
}

pub(crate) fn window_limits(owner: &str) -> MbsWindowLimits {
    match owner_app(owner) {
        "settings" => MbsWindowLimits {
            min: vec2(560.0, 400.0),
            snapped_min: vec2(MIN_SPLIT_PANE, 300.0),
            default: vec2(920.0, 560.0),
        },
        "explorer" => MbsWindowLimits {
            min: vec2(520.0, 360.0),
            snapped_min: vec2(MIN_SPLIT_PANE, 300.0),
            default: vec2(980.0, 620.0),
        },
        _ => MbsWindowLimits {
            min: vec2(420.0, 300.0),
            snapped_min: vec2(MIN_SPLIT_PANE, 300.0),
            default: vec2(860.0, 540.0),
        },
    }
}

/// Tamano valido para una ventana flotante: entre su minimo y el area de trabajo.
pub(crate) fn constrain_window_size(owner: &str, size: Vec2, desktop: Rect) -> Vec2 {
    let limits = window_limits(owner);
    size.max(limits.min)
        .min(desktop.size().max(limits.snapped_min))
}

/// Posicion valida para una ventana flotante. Puede salir en parte de la pantalla (como en
/// cualquier escritorio), pero la barra de titulo nunca queda por encima del borde superior y
/// siempre queda un trozo visible para volver a moverla.
pub(crate) fn constrain_window_position(position: Pos2, size: Vec2, desktop: Rect) -> Pos2 {
    let grip_x = VISIBLE_GRIP_WIDTH.min(size.x);
    pos2(
        position.x.clamp(
            desktop.left() - size.x + grip_x,
            (desktop.right() - grip_x).max(desktop.left()),
        ),
        position.y.clamp(
            desktop.top(),
            (desktop.bottom() - VISIBLE_GRIP_HEIGHT).max(desktop.top()),
        ),
    )
}

/// Bordes y esquinas para redimensionar una ventana flotante. Devuelve el rectangulo nuevo
/// mientras se arrastra (respetando los limites del MBS).
pub(crate) fn window_resize_edges(
    ui: &mut egui::Ui,
    owner: &str,
    rect: Rect,
    desktop: Rect,
) -> Option<Rect> {
    use egui::CursorIcon;
    let limits = window_limits(owner);
    let (left, right, top, bottom) = (rect.left(), rect.right(), rect.top(), rect.bottom());
    let edge = RESIZE_EDGE;
    let corner = RESIZE_CORNER;
    // (id, zona, mueve izquierda, mueve derecha, mueve arriba, mueve abajo, cursor)
    let zones = [
        (
            "nw",
            Rect::from_min_max(pos2(left, top), pos2(left + corner, top + corner)),
            true,
            false,
            true,
            false,
            CursorIcon::ResizeNwSe,
        ),
        (
            "ne",
            Rect::from_min_max(pos2(right - corner, top), pos2(right, top + corner)),
            false,
            true,
            true,
            false,
            CursorIcon::ResizeNeSw,
        ),
        (
            "sw",
            Rect::from_min_max(pos2(left, bottom - corner), pos2(left + corner, bottom)),
            true,
            false,
            false,
            true,
            CursorIcon::ResizeNeSw,
        ),
        (
            "se",
            Rect::from_min_max(pos2(right - corner, bottom - corner), pos2(right, bottom)),
            false,
            true,
            false,
            true,
            CursorIcon::ResizeNwSe,
        ),
        (
            "n",
            Rect::from_min_max(pos2(left + corner, top), pos2(right - corner, top + edge)),
            false,
            false,
            true,
            false,
            CursorIcon::ResizeVertical,
        ),
        (
            "s",
            Rect::from_min_max(
                pos2(left + corner, bottom - edge),
                pos2(right - corner, bottom),
            ),
            false,
            false,
            false,
            true,
            CursorIcon::ResizeVertical,
        ),
        (
            "w",
            Rect::from_min_max(pos2(left, top + corner), pos2(left + edge, bottom - corner)),
            true,
            false,
            false,
            false,
            CursorIcon::ResizeHorizontal,
        ),
        (
            "e",
            Rect::from_min_max(
                pos2(right - edge, top + corner),
                pos2(right, bottom - corner),
            ),
            false,
            true,
            false,
            false,
            CursorIcon::ResizeHorizontal,
        ),
    ];
    let max_size = desktop.size().max(limits.min);
    let mut resized = None;
    for (id, zone, move_left, move_right, move_top, move_bottom, cursor) in zones {
        let response = ui.interact(zone, ui.id().with(("mbs-resize", owner, id)), Sense::drag());
        if response.hovered() || response.dragged() {
            ui.ctx().set_cursor_icon(cursor);
        }
        if !response.dragged() {
            continue;
        }
        let Some(pointer) = response.interact_pointer_pos() else {
            continue;
        };
        let pointer = pointer.clamp(desktop.min, desktop.max);
        let mut next = rect;
        if move_left {
            next.min.x = pointer
                .x
                .clamp(rect.right() - max_size.x, rect.right() - limits.min.x);
        }
        if move_right {
            next.max.x = pointer
                .x
                .clamp(rect.left() + limits.min.x, rect.left() + max_size.x);
        }
        if move_top {
            next.min.y = pointer
                .y
                .clamp(rect.bottom() - max_size.y, rect.bottom() - limits.min.y)
                .max(desktop.top());
        }
        if move_bottom {
            next.max.y = pointer
                .y
                .clamp(rect.top() + limits.min.y, rect.top() + max_size.y);
        }
        resized = Some(next);
    }
    if resized.is_some() {
        ui.ctx().request_repaint();
    }
    resized
}

/// Interpolacion de geometria con duracion fija: termina exactamente, sin colas largas.
#[derive(Clone, Copy)]
struct GeometryTween {
    from: Rect,
    to: Rect,
    progress: f32,
}

impl GeometryTween {
    fn new(rect: Rect) -> Self {
        Self {
            from: rect,
            to: rect,
            progress: 1.0,
        }
    }

    fn current(&self) -> Rect {
        lerp_rect(self.from, self.to, ease_out_cubic(self.progress))
    }

    fn snap_to(&mut self, rect: Rect) {
        *self = Self::new(rect);
    }

    fn retarget(&mut self, rect: Rect) {
        if rect_distance(self.to, rect) > 0.75 {
            self.from = self.current();
            self.to = rect;
            self.progress = 0.0;
        }
    }

    fn advance(&mut self, dt: f32, duration: f32) {
        self.progress = (self.progress + dt / duration.max(0.001)).min(1.0);
    }
}

#[derive(Clone)]
struct ManagedWindow {
    title: &'static str,
    rect: Rect,
    layout: GeometryTween,
    /// 0 = cerrada, 1 = abierta (animacion de apertura y cierre).
    presence: f32,
    /// 0 = normal, 1 = minimizada en su icono de la barra de tareas.
    minimize: f32,
    effect: f32,
    workspace: usize,
    visibility: MbsWindowVisibility,
    was_visible: bool,
    focused: bool,
    snapped: bool,
    zone: Option<MbsZone>,
    maximized: bool,
}

impl ManagedWindow {
    fn new(request: &MbsWindowRequest, workspace: usize) -> Self {
        Self {
            title: request.title,
            rect: request.target,
            layout: GeometryTween::new(request.target),
            presence: 0.0,
            minimize: 0.0,
            effect: 0.0,
            workspace,
            visibility: request.visibility,
            was_visible: false,
            focused: request.focused,
            snapped: request.snapped,
            zone: request.zone,
            maximized: request.maximized,
        }
    }
}

pub(crate) struct MbsManager {
    windows: HashMap<&'static str, ManagedWindow>,
    dock_anchors: HashMap<&'static str, Pos2>,
    active_workspace: usize,
    previous_workspace: Option<usize>,
    workspace_direction: f32,
    workspace_progress: f32,
    workspace_from: f32,
    overview_open: bool,
    overview_reveal: f32,
    dt: f32,
}

impl Default for MbsManager {
    fn default() -> Self {
        Self {
            windows: HashMap::new(),
            dock_anchors: HashMap::new(),
            active_workspace: 0,
            previous_workspace: None,
            workspace_direction: 1.0,
            workspace_progress: 1.0,
            workspace_from: 0.0,
            overview_open: false,
            overview_reveal: 0.0,
            dt: 1.0 / 60.0,
        }
    }
}

impl MbsManager {
    pub(crate) fn begin_frame(&mut self, ctx: &egui::Context) {
        let config = crate::shortcuts::get(ctx);
        self.dt = if config.preferences.animations {
            ctx.input(|input| input.unstable_dt).clamp(0.0, 0.05) * config.preferences.speed
        } else {
            2.0
        };
        let escape = config.editor.is_none() && ctx.input(|i| i.key_pressed(egui::Key::Escape));
        if escape {
            self.overview_open = false;
        }

        let slide_dt = if config.preferences.animations {
            ctx.input(|input| input.unstable_dt).max(0.0) * config.preferences.speed
        } else {
            1.0
        };
        if self.workspace_progress == 0.0 {
            ctx.memory_mut(|memory| {
                if let Some(id) = memory.focused() {
                    memory.surrender_focus(id);
                }
            });
        }
        self.advance_workspace(slide_dt);
        self.overview_reveal = approach(
            self.overview_reveal,
            if self.overview_open { 1.0 } else { 0.0 },
            self.dt,
            12.0,
        );
        if self.workspace_progress < 0.999
            || (self.overview_reveal - self.overview_open as u8 as f32).abs() > 0.001
        {
            ctx.request_repaint();
        }
    }

    pub(crate) fn switch_workspace(&mut self, workspace: usize) {
        let workspace = workspace.min(WORKSPACE_COUNT - 1);
        if workspace == self.active_workspace {
            return;
        }
        self.workspace_from = self.workspace_position();
        self.previous_workspace = Some(self.active_workspace);
        self.workspace_direction = if workspace > self.active_workspace {
            1.0
        } else {
            -1.0
        };
        self.active_workspace = workspace;
        self.workspace_progress = 0.0;
        self.overview_open = false;
    }

    fn workspace_position(&self) -> f32 {
        egui::lerp(
            self.workspace_from..=self.active_workspace as f32,
            ease_out_cubic(self.workspace_progress),
        )
    }

    fn advance_workspace(&mut self, dt: f32) {
        // One finite timeline; retargeting starts at the currently displayed position.
        self.workspace_progress = (self.workspace_progress + dt / 0.28).min(1.0);
        if self.workspace_progress >= 1.0 - f32::EPSILON * 4.0 {
            self.workspace_progress = 1.0;
            self.previous_workspace = None;
        }
    }

    pub(crate) fn bring_to_current_workspace(&mut self, owner: &'static str) {
        if let Some(window) = self.windows.get_mut(owner) {
            window.workspace = self.active_workspace;
        }
    }

    pub(crate) fn toggle_overview(&mut self) {
        self.overview_open = !self.overview_open;
    }

    pub(crate) fn overlay_active(&self) -> bool {
        self.overview_open || self.overview_reveal > 0.01 || self.workspace_progress < 1.0
    }

    pub(crate) fn step_workspace(&mut self, step: i32) {
        self.switch_workspace(
            (self.active_workspace as i32 + step).clamp(0, WORKSPACE_COUNT as i32 - 1) as usize,
        );
    }

    pub(crate) fn is_on_current_workspace(&self, owner: &str) -> bool {
        self.windows
            .get(owner)
            .is_some_and(|w| w.workspace == self.active_workspace)
    }

    pub(crate) fn window_frame(
        &mut self,
        ctx: &egui::Context,
        desktop: Rect,
        request: MbsWindowRequest,
    ) -> Option<MbsWindowFrame> {
        let logically_visible = request.visibility == MbsWindowVisibility::Visible;
        if !self.windows.contains_key(request.owner) && !logically_visible {
            return None;
        }

        let active_workspace = self.active_workspace;
        let workspace_position = self.workspace_position();
        let dt = self.dt;
        let dock_anchor = self
            .dock_anchors
            .get(owner_app(request.owner))
            .copied()
            .unwrap_or_else(|| pos2(desktop.center().x, desktop.bottom() - 28.0));
        let window = self
            .windows
            .entry(request.owner)
            .or_insert_with(|| ManagedWindow::new(&request, active_workspace));

        // Reaparece tras cerrarse del todo: la animacion de apertura empieza de cero.
        if logically_visible && !window.was_visible && window.presence <= 0.001 {
            window.workspace = active_workspace;
            window.layout.snap_to(request.target);
            window.minimize = 0.0;
        } else if logically_visible && !window.was_visible {
            window.workspace = active_workspace;
        }

        // Geometria (maximizar, mosaico, restaurar): transicion con duracion fija. Al arrastrar
        // o redimensionar la ventana sigue al puntero sin retraso.
        let pointer_down = ctx.input(|input| input.pointer.primary_down());
        if request.dragging || request.resizing || (request.snapped && pointer_down) {
            window.layout.snap_to(request.target);
        } else {
            window.layout.retarget(request.target);
        }
        let interactive_change = request.dragging || request.resizing;
        window.layout.advance(dt, LAYOUT_DURATION);

        let presence_target = if request.visibility == MbsWindowVisibility::Closed {
            0.0
        } else {
            1.0
        };
        window.presence = step_towards(
            window.presence,
            presence_target,
            dt / if presence_target > window.presence {
                OPEN_DURATION
            } else {
                CLOSE_DURATION
            },
        );
        let minimize_target = if request.visibility == MbsWindowVisibility::Minimized {
            1.0
        } else {
            0.0
        };
        window.minimize = step_towards(window.minimize, minimize_target, dt / MINIMIZE_DURATION);

        window.title = request.title;
        window.visibility = request.visibility;
        window.was_visible = logically_visible;
        window.focused = request.focused;
        window.snapped = request.snapped;
        window.zone = request.zone;
        window.maximized = request.maximized;
        window.effect = step_towards(
            window.effect,
            if interactive_change { 1.0 } else { 0.0 },
            dt / 0.18,
        );

        let workspace_delta = window.workspace as f32 - workspace_position;
        let workspace_visible = workspace_delta.abs() < 1.0;
        let presence = ease_out_cubic(window.presence);
        let minimize = ease_in_out_cubic(window.minimize);
        let painting = workspace_visible && window.presence > 0.001 && window.minimize < 0.999;

        let rect = window
            .layout
            .current()
            .translate(vec2(workspace_delta * desktop.width(), 0.0));
        window.rect = window.layout.current();

        // Apertura/cierre: escala 94% -> 100% y sube un poco. Minimizar: se encoge hacia su
        // icono en la barra de tareas. Se aplica como transformacion de capa (sin re-maquetar).
        let open_scale = 0.94 + 0.06 * presence;
        let minimize_scale = 1.0 - 0.88 * minimize;
        let scale = open_scale * minimize_scale;
        let center = rect.center();
        let destination =
            center + (dock_anchor - center) * minimize + vec2(0.0, (1.0 - presence) * 14.0);
        let transform = TSTransform::new(destination.to_vec2() - center.to_vec2() * scale, scale);
        ctx.set_transform_layer(
            LayerId::new(Order::Foreground, request.layer),
            if painting {
                transform
            } else {
                TSTransform::IDENTITY
            },
        );

        self.publish_occupancy(ctx);
        let window = self
            .windows
            .get(request.owner)
            .expect("la ventana se acaba de registrar");
        let animating = window.layout.progress < 1.0
            || (window.presence - presence_target).abs() > 0.0001
            || (window.minimize - minimize_target).abs() > 0.0001
            || window.effect > 0.001;
        if animating && (painting || window.presence > 0.0) {
            ctx.request_repaint();
        }

        painting.then_some(MbsWindowFrame {
            rect: presentation_rect(ctx, rect, request.snapped, request.maximized),
            opacity: presence * (1.0 - minimize * minimize),
            interaction_enabled: logically_visible
                && window.presence >= 0.999
                && window.minimize <= 0.001
                && window.workspace == active_workspace
                && self.workspace_progress == 1.0
                && !self.overview_open,
            effect_strength: (window.effect + if request.focused { 0.08 } else { 0.0 }).min(1.0),
        })
    }

    /// Publica que zonas de mosaico estan ocupadas en el escritorio actual.
    fn publish_occupancy(&self, ctx: &egui::Context) {
        let occupied: Vec<(&'static str, MbsZone)> = self
            .windows
            .iter()
            .filter(|(_, window)| {
                window.visibility == MbsWindowVisibility::Visible
                    && window.workspace == self.active_workspace
            })
            .filter_map(|(owner, window)| {
                window
                    .zone
                    .filter(|zone| *zone != MbsZone::Top)
                    .map(|zone| (*owner, zone))
            })
            .collect();
        ctx.data_mut(|data| data.insert_temp(Id::new("mbs-occupied-zones"), occupied));
    }

    /// Posicion del icono de una app en la barra de tareas: destino de la animacion de minimizar.
    pub(crate) fn set_dock_anchor(&mut self, app: &'static str, position: Pos2) {
        self.dock_anchors.insert(app, position);
    }

    pub(crate) fn paint_workspace_transition(&self, ctx: &egui::Context, desktop: Rect) {
        if self.workspace_progress >= 0.999 || self.previous_workspace.is_none() {
            return;
        }
        let progress = ease_out_cubic(self.workspace_progress);
        let edge_x = if self.workspace_direction > 0.0 {
            desktop.right() - 5.0
        } else {
            desktop.left() + 5.0
        };
        let painter = ctx.layer_painter(LayerId::new(
            Order::Foreground,
            Id::new("mbs-workspace-transition"),
        ));
        painter.line_segment(
            [
                pos2(edge_x, desktop.center().y - 54.0 * (1.0 - progress)),
                pos2(edge_x, desktop.center().y + 54.0 * (1.0 - progress)),
            ],
            Stroke::new(
                3.0,
                Color32::from_rgba_unmultiplied(104, 145, 246, (210.0 * (1.0 - progress)) as u8),
            ),
        );
        self.paint_workspace_indicator(ctx, desktop, 1.0 - progress * 0.35);
    }

    pub(crate) fn paint_overview(
        &mut self,
        ctx: &egui::Context,
        desktop: Rect,
    ) -> Option<MbsDesktopAction> {
        if self.overview_reveal <= 0.01 {
            return None;
        }
        let reveal = ease_out_cubic(self.overview_reveal);
        let painter =
            ctx.layer_painter(LayerId::new(Order::Foreground, Id::new("mbs-overview-bg")));
        painter.rect_filled(
            desktop,
            Rounding::ZERO,
            Color32::from_rgba_unmultiplied(13, 17, 24, (176.0 * reveal) as u8),
        );

        let mut windows: Vec<_> = self
            .windows
            .iter()
            .filter(|(_, window)| {
                window.visibility != MbsWindowVisibility::Closed
                    && window.workspace == self.active_workspace
            })
            .map(|(owner, window)| (*owner, window.clone()))
            .collect();
        windows.sort_by_key(|(_, window)| !window.focused);
        let count = windows.len().max(1);
        let columns = if count <= 2 { count } else { 2 };
        let rows = count.div_ceil(columns);
        let gap = 24.0;
        let available = desktop.shrink2(vec2(desktop.width() * 0.12, desktop.height() * 0.12));
        let card_size = vec2(
            ((available.width() - gap * (columns.saturating_sub(1)) as f32) / columns as f32)
                .min(520.0),
            ((available.height() - gap * (rows.saturating_sub(1)) as f32) / rows as f32).min(330.0),
        );
        let grid_size = vec2(
            card_size.x * columns as f32 + gap * columns.saturating_sub(1) as f32,
            card_size.y * rows as f32 + gap * rows.saturating_sub(1) as f32,
        );
        let origin = desktop.center() - grid_size * 0.5;
        let mut action = None;

        egui::Area::new(Id::new("mbs-overview-interaction"))
            .order(Order::Tooltip)
            .fixed_pos(desktop.min)
            .show(ctx, |ui| {
                ui.set_min_size(desktop.size());
                for (index, (owner, window)) in windows.iter().enumerate() {
                    let col = index % columns;
                    let row = index / columns;
                    let base = Rect::from_min_size(
                        origin
                            + vec2(
                                col as f32 * (card_size.x + gap),
                                row as f32 * (card_size.y + gap),
                            ),
                        card_size,
                    );
                    let card = scale_rect(
                        base.translate(vec2(0.0, (1.0 - reveal) * 34.0)),
                        0.94 + reveal * 0.06,
                    );
                    let response = ui.interact(
                        card,
                        ui.id().with(("overview-window", owner)),
                        Sense::click(),
                    );
                    let fill = if response.hovered() {
                        Color32::from_rgba_unmultiplied(246, 248, 252, 238)
                    } else {
                        Color32::from_rgba_unmultiplied(235, 239, 247, 220)
                    };
                    ui.painter().rect_filled(card, Rounding::same(10.0), fill);
                    ui.painter().rect_stroke(
                        card,
                        Rounding::same(10.0),
                        Stroke::new(1.5, Color32::from_rgba_unmultiplied(255, 255, 255, 190)),
                    );
                    let preview = card.shrink2(vec2(13.0, 42.0));
                    ui.painter().rect_filled(
                        preview,
                        Rounding::same(6.0),
                        if window.maximized || window.snapped {
                            Color32::from_rgb(215, 225, 247)
                        } else {
                            Color32::from_rgb(224, 229, 238)
                        },
                    );
                    let source_ratio =
                        (window.rect.width() / window.rect.height().max(1.0)).clamp(0.6, 2.4);
                    let inner = fit_ratio(preview.shrink(12.0), source_ratio);
                    ui.painter().rect_filled(
                        inner,
                        Rounding::same(4.0),
                        Color32::from_rgb(250, 250, 249),
                    );
                    ui.painter().text(
                        card.left_top() + vec2(16.0, 17.0),
                        Align2::LEFT_CENTER,
                        window.title,
                        FontId::proportional(16.0),
                        Color32::from_rgb(35, 38, 45),
                    );
                    if response.hovered() {
                        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if response.clicked() {
                        self.overview_open = false;
                        action = Some(MbsDesktopAction::Activate(owner));
                    }
                }
            });

        self.paint_workspace_indicator(ctx, desktop, reveal);
        action
    }

    fn paint_workspace_indicator(&self, ctx: &egui::Context, desktop: Rect, reveal: f32) {
        let width = 230.0;
        let rect = Rect::from_center_size(
            pos2(desktop.center().x, desktop.bottom() - 34.0),
            vec2(width, 26.0),
        );
        let painter = ctx.layer_painter(LayerId::new(Order::Tooltip, Id::new("mbs-workspaces")));
        painter.rect_filled(
            rect,
            Rounding::same(13.0),
            Color32::from_rgba_unmultiplied(26, 31, 42, (220.0 * reveal) as u8),
        );
        for index in 0..WORKSPACE_COUNT {
            let center = pos2(rect.left() + 24.0 + index as f32 * 26.0, rect.center().y);
            painter.circle_filled(
                center,
                if index == self.active_workspace {
                    5.0
                } else {
                    3.0
                },
                if index == self.active_workspace {
                    Color32::from_rgb(103, 143, 244)
                } else {
                    Color32::from_rgba_unmultiplied(224, 230, 241, 150)
                },
            );
        }
    }
}

pub(crate) fn paint_window_effect(
    painter: &egui::Painter,
    rect: Rect,
    rounding: Rounding,
    opacity: f32,
    strength: f32,
    focused: bool,
) {
    let settings = appearance(painter.ctx());
    let opacity = opacity.clamp(0.0, 1.0);
    let desktop = work_area(painter.ctx());
    let mut exterior = painter.clone();
    exterior.set_clip_rect(desktop);
    let depth = settings.depth / 100.0;
    if depth > 0.0 && rect != desktop {
        exterior.add(
            egui::epaint::Shadow {
                offset: vec2(0.0, 4.0 + depth * 8.0),
                blur: 12.0 + depth * 24.0,
                spread: 0.0,
                color: Color32::from_black_alpha(
                    ((if focused { 74.0 } else { 42.0 }) * depth * opacity) as u8,
                ),
            }
            .as_shape(rect, rounding),
        );
    }
    if settings.style == MbsStyle::Glass {
        let backdrop = painter.ctx().data(|data| {
            data.get_temp::<(Option<egui::TextureId>, Rect)>(Id::new("mbs-window-backdrop"))
        });
        if let Some((Some(texture), screen)) = backdrop {
            let uv = Rect::from_min_max(
                pos2(
                    (rect.left() - screen.left()) / screen.width(),
                    (rect.top() - screen.top()) / screen.height(),
                ),
                pos2(
                    (rect.right() - screen.left()) / screen.width(),
                    (rect.bottom() - screen.top()) / screen.height(),
                ),
            );
            let mut backdrop = egui::epaint::RectShape::filled(rect, rounding, Color32::WHITE);
            backdrop.fill_texture_id = texture;
            backdrop.uv = uv;
            painter.add(backdrop);
        }
    }
    let near_resize_edge = painter
        .ctx()
        .pointer_latest_pos()
        .is_some_and(|p| rect.expand(5.0).contains(p) && !rect.shrink(5.0).contains(p));
    let accent = crate::settings_app::desktop_preferences(painter.ctx())
        .system_appearance
        .accent;
    let border_color = if near_resize_edge || strength > 0.2 {
        Color32::from_rgba_unmultiplied(
            accent.r(),
            accent.g(),
            accent.b(),
            ((110.0 + strength * 80.0) * opacity) as u8,
        )
    } else {
        Color32::from_black_alpha(((if focused { 68.0 } else { 32.0 }) * opacity) as u8)
    };
    // Se dibuja fuera del relleno, que las aplicaciones pintan a continuación.
    exterior.rect_stroke(rect.expand(0.5), rounding, Stroke::new(1.0, border_color));
}

pub(crate) fn zone_at(pointer: egui::Pos2, desktop: Rect) -> Option<MbsZone> {
    const EDGE: f32 = 18.0;
    let corner_span = (desktop.width().min(desktop.height()) * 0.18).clamp(92.0, 180.0);
    let at_left = pointer.x <= desktop.left() + EDGE;
    let at_right = pointer.x >= desktop.right() - EDGE;
    let at_top = pointer.y <= desktop.top() + EDGE;
    let at_bottom = pointer.y >= desktop.bottom() - EDGE;
    let near_top = pointer.y <= desktop.top() + corner_span;
    let near_bottom = pointer.y >= desktop.bottom() - corner_span;

    if at_left && near_top {
        Some(MbsZone::TopLeft)
    } else if at_right && near_top {
        Some(MbsZone::TopRight)
    } else if at_left && near_bottom {
        Some(MbsZone::BottomLeft)
    } else if at_right && near_bottom {
        Some(MbsZone::BottomRight)
    } else if at_top {
        Some(MbsZone::Top)
    } else if at_left {
        Some(MbsZone::Left)
    } else if at_right {
        Some(MbsZone::Right)
    } else if at_bottom {
        None
    } else {
        None
    }
}

/// Celdas (2x2) que ocupa una zona de mosaico: 1 arriba-izq, 2 arriba-der, 4 abajo-izq, 8 abajo-der.
fn zone_cells(zone: MbsZone) -> u8 {
    match zone {
        MbsZone::Top => 0b1111,
        MbsZone::Left => 0b0101,
        MbsZone::Right => 0b1010,
        MbsZone::TopLeft => 0b0001,
        MbsZone::TopRight => 0b0010,
        MbsZone::BottomLeft => 0b0100,
        MbsZone::BottomRight => 0b1000,
    }
}

fn zone_from_cells(cells: u8) -> Option<MbsZone> {
    match cells {
        0b0001 => Some(MbsZone::TopLeft),
        0b0010 => Some(MbsZone::TopRight),
        0b0100 => Some(MbsZone::BottomLeft),
        0b1000 => Some(MbsZone::BottomRight),
        0b0101 => Some(MbsZone::Left),
        0b1010 => Some(MbsZone::Right),
        _ => None,
    }
}

/// Resultado de soltar una ventana en una zona: donde queda ella y como se reacomodan las demas.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SnapPlan {
    pub zone: MbsZone,
    moves: Vec<(&'static str, MbsZone)>,
}

fn occupied_zones(ctx: &egui::Context, owner: &str) -> Vec<(&'static str, MbsZone)> {
    ctx.data(|data| data.get_temp::<Vec<(&'static str, MbsZone)>>(Id::new("mbs-occupied-zones")))
        .unwrap_or_default()
        .into_iter()
        .filter(|(other, _)| *other != owner)
        .collect()
}

/// Planifica el mosaico al soltar una ventana en `zone` con el puntero en `pointer`.
/// La ventana siempre queda donde se suelta; si ahi ya hay otra app, ese espacio se reparte
/// segun la posicion del puntero (arriba/abajo) y la otra pasa al hueco que queda.
pub(crate) fn plan_snap(
    ctx: &egui::Context,
    owner: &str,
    zone: MbsZone,
    pointer: Pos2,
    desktop: Rect,
) -> SnapPlan {
    let upper = pointer.y < desktop.top() + desktop.height() * vertical_split_ratio(ctx);
    plan_snap_with(zone, upper, &occupied_zones(ctx, owner))
}

fn plan_snap_with(zone: MbsZone, upper: bool, others: &[(&'static str, MbsZone)]) -> SnapPlan {
    use MbsZone::*;
    let occupied = others
        .iter()
        .fold(0u8, |cells, (_, zone)| cells | zone_cells(*zone));
    if zone == Top || zone_cells(zone) & occupied == 0 {
        return SnapPlan {
            zone,
            moves: Vec::new(),
        };
    }
    // Un lado ocupado se divide: arriba o abajo segun donde se suelta.
    let target = match (zone, upper) {
        (Left, true) => TopLeft,
        (Left, false) => BottomLeft,
        (Right, true) => TopRight,
        (Right, false) => BottomRight,
        (quadrant, _) => quadrant,
    };
    let target_cells = zone_cells(target);
    let mut taken = target_cells
        | others
            .iter()
            .filter(|(_, other)| zone_cells(*other) & target_cells == 0)
            .fold(0u8, |cells, (_, zone)| cells | zone_cells(*zone));
    let mut moves = Vec::new();
    for (other, other_zone) in others {
        let cells = zone_cells(*other_zone);
        if cells & target_cells == 0 {
            continue;
        }
        let remaining = cells & !target_cells;
        let destination = zone_from_cells(remaining).or_else(|| {
            // Esquina sobre esquina: la anterior pasa a la esquina libre vecina.
            let neighbours: &[MbsZone] = match target {
                TopLeft => &[BottomLeft, TopRight, BottomRight],
                TopRight => &[BottomRight, TopLeft, BottomLeft],
                BottomLeft => &[TopLeft, BottomRight, TopRight],
                BottomRight => &[TopRight, BottomLeft, TopLeft],
                _ => &[],
            };
            neighbours
                .iter()
                .copied()
                .find(|candidate| zone_cells(*candidate) & taken == 0)
        });
        if let Some(destination) = destination {
            taken |= zone_cells(destination);
            moves.push((*other, destination));
        }
    }
    SnapPlan {
        zone: target,
        moves,
    }
}

/// Aplica el plan: las demas ventanas reciben su nueva zona en su proximo frame.
pub(crate) fn apply_snap_plan(ctx: &egui::Context, plan: &SnapPlan) {
    if plan.moves.is_empty() {
        return;
    }
    ctx.data_mut(|data| {
        let pending = data.get_temp_mut_or_default::<Vec<(&'static str, MbsZone)>>(Id::new(
            "mbs-zone-reassignments",
        ));
        pending.retain(|(owner, _)| !plan.moves.iter().any(|(moved, _)| moved == owner));
        pending.extend(plan.moves.iter().copied());
    });
    ctx.request_repaint();
}

/// Zona nueva que el MBS asigno a esta ventana al reacomodar el mosaico (si hay alguna).
pub(crate) fn take_zone_reassignment(ctx: &egui::Context, owner: &str) -> Option<MbsZone> {
    ctx.data_mut(|data| {
        let pending = data.get_temp_mut_or_default::<Vec<(&'static str, MbsZone)>>(Id::new(
            "mbs-zone-reassignments",
        ));
        let index = pending.iter().position(|(other, _)| *other == owner)?;
        Some(pending.remove(index).1)
    })
}

pub(crate) fn target_rect_for_context(ctx: &egui::Context, zone: MbsZone, desktop: Rect) -> Rect {
    target_rect_for_axes(zone, desktop, split_ratio(ctx), vertical_split_ratio(ctx))
}

#[cfg(test)]
fn target_rect_for_split(zone: MbsZone, desktop: Rect, split: f32) -> Rect {
    target_rect_for_axes(zone, desktop, split, 0.5)
}

fn target_rect_for_axes(zone: MbsZone, desktop: Rect, split: f32, vertical: f32) -> Rect {
    let split_x = desktop.left() + desktop.width() * split.clamp(0.0, 1.0);
    let center_y = desktop.top() + desktop.height() * vertical.clamp(0.0, 1.0);
    match zone {
        MbsZone::Top => desktop,
        MbsZone::Left => Rect::from_min_max(desktop.min, pos2(split_x, desktop.bottom())),
        MbsZone::Right => Rect::from_min_max(pos2(split_x, desktop.top()), desktop.max),
        MbsZone::TopLeft => Rect::from_min_max(desktop.min, pos2(split_x, center_y)),
        MbsZone::TopRight => Rect::from_min_max(
            pos2(split_x, desktop.top()),
            pos2(desktop.right(), center_y),
        ),
        MbsZone::BottomLeft => Rect::from_min_max(
            pos2(desktop.left(), center_y),
            pos2(split_x, desktop.bottom()),
        ),
        MbsZone::BottomRight => Rect::from_min_max(pos2(split_x, center_y), desktop.max),
    }
}

pub(crate) fn restored_position(
    pointer: egui::Pos2,
    snapped_rect: Rect,
    restored_size: egui::Vec2,
    desktop: Rect,
) -> egui::Pos2 {
    let ratio = if snapped_rect.width() > 1.0 {
        ((pointer.x - snapped_rect.left()) / snapped_rect.width()).clamp(0.12, 0.88)
    } else {
        0.5
    };
    constrain_window_position(
        pos2(pointer.x - restored_size.x * ratio, pointer.y - 24.0),
        restored_size,
        desktop,
    )
}

pub(crate) fn paint_preview(
    ctx: &egui::Context,
    owner: &'static str,
    desktop: Rect,
    zone: Option<MbsZone>,
) {
    let id = Id::new(("mbs-preview-animation", owner));
    let dt = ctx.input(|input| input.unstable_dt).clamp(0.0, 0.05);
    let target = zone.map(|zone| {
        presentation_rect(
            ctx,
            target_rect_for_context(ctx, zone, desktop),
            true,
            zone == MbsZone::Top,
        )
    });
    let animation = ctx.data_mut(|data| data.get_temp::<PreviewAnimation>(id));
    if animation.is_none() && target.is_none() {
        return;
    }

    let mut animation = animation.unwrap_or_else(|| {
        let target = target.expect("a new MBS preview always has a target");
        PreviewAnimation {
            rect: target.shrink(20.0),
            opacity: 0.0,
        }
    });

    if let Some(target) = target {
        let movement = 1.0 - (-18.0 * dt).exp();
        animation.rect = lerp_rect(animation.rect, target, movement);
        animation.opacity = (animation.opacity + dt / 0.12).min(1.0);
    } else {
        animation.opacity = (animation.opacity - dt / 0.11).max(0.0);
    }

    if animation.opacity <= 0.001 && target.is_none() {
        ctx.data_mut(|data| data.remove::<PreviewAnimation>(id));
        return;
    }

    let painted_rect = animation.rect.shrink((1.0 - animation.opacity) * 10.0);
    let fill_alpha = (54.0 * animation.opacity).round() as u8;
    let stroke_alpha = (210.0 * animation.opacity).round() as u8;
    let painter = ctx.layer_painter(LayerId::new(Order::Middle, Id::new(("mbs-preview", owner))));
    painter.rect_filled(
        painted_rect,
        window_rounding(ctx, zone == Some(MbsZone::Top)),
        Color32::from_rgba_unmultiplied(92, 132, 235, fill_alpha),
    );
    painter.rect_stroke(
        painted_rect,
        window_rounding(ctx, zone == Some(MbsZone::Top)),
        Stroke::new(
            2.0,
            Color32::from_rgba_unmultiplied(92, 132, 235, stroke_alpha),
        ),
    );

    ctx.data_mut(|data| data.insert_temp(id, animation));
    if target.is_none() || animation.opacity < 0.999 {
        ctx.request_repaint();
    }
}

pub(crate) fn paint_split_control(
    ctx: &egui::Context,
    desktop: Rect,
    zones: [Option<MbsZone>; 2],
    occluders: &[Rect],
    blocked: bool,
) {
    if blocked {
        return;
    }
    let split_x = desktop.left() + desktop.width() * split_ratio(ctx);
    let split_y = desktop.top() + desktop.height() * vertical_split_ratio(ctx);
    let (vertical, horizontal) = split_control_spans(ctx, desktop, zones);
    if let Some((top, bottom)) = vertical {
        let strip = Rect::from_min_max(pos2(split_x - 8.0, top), pos2(split_x + 8.0, bottom));
        for (segment, rect) in visible_split_handle_segments(strip, occluders, false)
            .into_iter()
            .enumerate()
        {
            paint_resize_handle(ctx, desktop, rect, false, segment);
        }
    }
    if let Some((left, right)) = horizontal {
        let strip = Rect::from_min_max(pos2(left, split_y - 8.0), pos2(right, split_y + 8.0));
        for (segment, rect) in visible_split_handle_segments(strip, occluders, true)
            .into_iter()
            .enumerate()
        {
            paint_resize_handle(ctx, desktop, rect, true, segment);
        }
    }
}

// Paint and hit-test exactly the same exposed pieces. A clipped drawing alone
// would still leave an invisible resize Area stealing clicks from the app above.
fn visible_split_handle_segments(strip: Rect, occluders: &[Rect], horizontal: bool) -> Vec<Rect> {
    let mut segments = vec![strip];
    for occluder in occluders.iter().map(|rect| rect.expand(1.0)) {
        segments = segments
            .into_iter()
            .flat_map(|segment| {
                if !segment.intersects(occluder) {
                    return vec![segment];
                }
                let mut remaining = Vec::with_capacity(2);
                if horizontal {
                    if occluder.left() > segment.left() {
                        remaining.push(Rect::from_min_max(
                            segment.min,
                            pos2(occluder.left(), segment.bottom()),
                        ));
                    }
                    if occluder.right() < segment.right() {
                        remaining.push(Rect::from_min_max(
                            pos2(occluder.right(), segment.top()),
                            segment.max,
                        ));
                    }
                } else {
                    if occluder.top() > segment.top() {
                        remaining.push(Rect::from_min_max(
                            segment.min,
                            pos2(segment.right(), occluder.top()),
                        ));
                    }
                    if occluder.bottom() < segment.bottom() {
                        remaining.push(Rect::from_min_max(
                            pos2(segment.left(), occluder.bottom()),
                            segment.max,
                        ));
                    }
                }
                remaining
            })
            .collect();
    }
    segments.retain(|rect| rect.width() > 0.0 && rect.height() > 0.0);
    segments
}

fn paint_resize_handle(
    ctx: &egui::Context,
    desktop: Rect,
    hit_rect: Rect,
    horizontal: bool,
    segment: usize,
) {
    let area_id = Id::new(("mbs-split-control", horizontal, segment));
    egui::Area::new(area_id)
        .order(Order::Foreground)
        .fixed_pos(hit_rect.min)
        .movable(false)
        .fade_in(false)
        .constrain(false)
        .show(ctx, |ui| {
            ui.set_min_size(hit_rect.size());
            ui.set_max_size(hit_rect.size());
            let local = Rect::from_min_size(ui.min_rect().min, hit_rect.size());
            ui.set_clip_rect(ui.clip_rect().intersect(local));
            let response = ui.interact(local, ui.id().with("drag"), Sense::drag());
            if response.hovered() || response.dragged() {
                ctx.set_cursor_icon(if horizontal {
                    egui::CursorIcon::ResizeVertical
                } else {
                    egui::CursorIcon::ResizeHorizontal
                });
            }
            if response.dragged() {
                if let Some(pointer) = response.interact_pointer_pos() {
                    if horizontal {
                        let minimum = (300.0 / desktop.height().max(1.0)).min(0.5);
                        let ratio = ((pointer.y - desktop.top()) / desktop.height())
                            .clamp(minimum, 1.0 - minimum);
                        ctx.data_mut(|data| {
                            data.insert_temp(Id::new("mbs-vertical-split-ratio"), ratio)
                        });
                    } else {
                        let minimum = (MIN_SPLIT_PANE / desktop.width().max(1.0)).min(0.5);
                        set_split_ratio(
                            ctx,
                            ((pointer.x - desktop.left()) / desktop.width())
                                .clamp(minimum, 1.0 - minimum),
                        );
                    }
                    ctx.request_repaint();
                }
            }

            let active = response.hovered() || response.dragged();
            #[cfg(debug_assertions)]
            let active = active
                || (std::env::args().any(|arg| arg == "--mbs-review=layers")
                    && std::env::args().any(|arg| arg == "--mbs-review-split-hover"));
            let reveal = ctx.animate_bool_with_time(area_id.with("reveal"), active, 0.12);
            if reveal <= 0.0 {
                return;
            }
            let accent = Color32::from_rgb(92, 128, 232);
            let fade = |alpha: f32| (alpha * reveal).round() as u8;
            // Linea fina a lo largo de la union entre ventanas.
            let seam = if horizontal {
                Rect::from_center_size(local.center(), vec2(local.width(), 2.0))
            } else {
                Rect::from_center_size(local.center(), vec2(2.0, local.height()))
            };
            ui.painter().rect_filled(
                seam,
                Rounding::same(1.0),
                Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), fade(150.0)),
            );
            // The pill stays inside this exposed piece, including short fragments
            // beside an overlapping window.
            let span = if horizontal {
                local.width()
            } else {
                local.height()
            };
            let length = (46.0 + 10.0 * reveal).min((span - 4.0).max(0.0));
            if length <= 0.0 {
                return;
            }
            let inset = length * 0.5 + 2.0;
            let pill = Rect::from_center_size(
                ui.ctx()
                    .pointer_latest_pos()
                    .filter(|_| response.dragged() || response.hovered())
                    .map(|pointer| {
                        if horizontal {
                            pos2(
                                pointer.x.clamp(local.left() + inset, local.right() - inset),
                                local.center().y,
                            )
                        } else {
                            pos2(
                                local.center().x,
                                pointer.y.clamp(local.top() + inset, local.bottom() - inset),
                            )
                        }
                    })
                    .unwrap_or(local.center()),
                if horizontal {
                    vec2(length, 6.0)
                } else {
                    vec2(6.0, length)
                },
            );
            ui.painter().rect_filled(
                pill.expand(2.0),
                Rounding::same(5.0),
                Color32::from_rgba_unmultiplied(255, 255, 255, fade(200.0)),
            );
            ui.painter().rect_filled(
                pill,
                Rounding::same(3.0),
                Color32::from_rgba_unmultiplied(
                    accent.r(),
                    accent.g(),
                    accent.b(),
                    fade(if response.dragged() { 255.0 } else { 235.0 }),
                ),
            );
        });
    // Only exposed pieces have a foreground Area; covered windows own their input.
    ctx.move_to_top(LayerId::new(Order::Foreground, area_id));
}

fn split_control_spans(
    ctx: &egui::Context,
    desktop: Rect,
    zones: [Option<MbsZone>; 2],
) -> (Option<(f32, f32)>, Option<(f32, f32)>) {
    let mut vertical: Option<(f32, f32)> = None;
    let mut horizontal: Option<(f32, f32)> = None;
    for zone in zones
        .into_iter()
        .flatten()
        .filter(|zone| *zone != MbsZone::Top)
    {
        let rect = target_rect_for_context(ctx, zone, desktop);
        vertical = Some(vertical.map_or((rect.top(), rect.bottom()), |(a, b)| {
            (a.min(rect.top()), b.max(rect.bottom()))
        }));
        if !matches!(zone, MbsZone::Left | MbsZone::Right) {
            horizontal = Some(horizontal.map_or((rect.left(), rect.right()), |(a, b)| {
                (a.min(rect.left()), b.max(rect.right()))
            }));
        }
    }
    (vertical, horizontal)
}

fn vertical_split_ratio(ctx: &egui::Context) -> f32 {
    ctx.data(|data| {
        data.get_temp::<f32>(Id::new("mbs-vertical-split-ratio"))
            .unwrap_or(DEFAULT_SPLIT)
    })
}

fn split_ratio(ctx: &egui::Context) -> f32 {
    ctx.data(|data| {
        data.get_temp::<f32>(Id::new("mbs-split-ratio"))
            .unwrap_or(DEFAULT_SPLIT)
    })
}

fn set_split_ratio(ctx: &egui::Context, ratio: f32) {
    ctx.data_mut(|data| data.insert_temp(Id::new("mbs-split-ratio"), ratio));
}

fn lerp_rect(from: Rect, to: Rect, amount: f32) -> Rect {
    Rect::from_min_max(
        pos2(
            from.left() + (to.left() - from.left()) * amount,
            from.top() + (to.top() - from.top()) * amount,
        ),
        pos2(
            from.right() + (to.right() - from.right()) * amount,
            from.bottom() + (to.bottom() - from.bottom()) * amount,
        ),
    )
}

fn approach(current: f32, target: f32, dt: f32, speed: f32) -> f32 {
    current + (target - current) * (1.0 - (-speed * dt).exp())
}

fn ease_out_cubic(value: f32) -> f32 {
    1.0 - (1.0 - value.clamp(0.0, 1.0)).powi(3)
}

fn rect_distance(first: Rect, second: Rect) -> f32 {
    (first.min - second.min).length() + (first.max - second.max).length()
}

fn scale_rect(rect: Rect, scale: f32) -> Rect {
    Rect::from_center_size(rect.center(), rect.size() * scale.max(0.01))
}

fn fit_ratio(rect: Rect, ratio: f32) -> Rect {
    let ratio = ratio.max(0.01);
    let size = if rect.width() / rect.height().max(1.0) > ratio {
        vec2(rect.height() * ratio, rect.height())
    } else {
        vec2(rect.width(), rect.width() / ratio)
    };
    Rect::from_center_size(rect.center(), size)
}

/// Avanza linealmente hacia `target` como mucho `step` (animaciones con duracion fija).
fn step_towards(current: f32, target: f32, step: f32) -> f32 {
    if current < target {
        (current + step).min(target)
    } else {
        (current - step).max(target)
    }
}

fn ease_in_out_cubic(value: f32) -> f32 {
    let value = value.clamp(0.0, 1.0);
    if value < 0.5 {
        4.0 * value * value * value
    } else {
        1.0 - (-2.0 * value + 2.0).powi(3) * 0.5
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_edges_and_corners() {
        let desktop = Rect::from_min_max(pos2(0.0, 0.0), pos2(1200.0, 800.0));
        assert_eq!(zone_at(pos2(600.0, 0.0), desktop), Some(MbsZone::Top));
        assert_eq!(zone_at(pos2(0.0, 400.0), desktop), Some(MbsZone::Left));
        assert_eq!(
            zone_at(pos2(1199.0, 799.0), desktop),
            Some(MbsZone::BottomRight)
        );
        assert_eq!(zone_at(pos2(600.0, 799.0), desktop), None);
    }

    #[test]
    fn target_rects_tile_the_desktop() {
        let desktop = Rect::from_min_max(pos2(20.0, 30.0), pos2(1220.0, 830.0));
        let left = target_rect_for_split(MbsZone::Left, desktop, DEFAULT_SPLIT);
        let top_right = target_rect_for_split(MbsZone::TopRight, desktop, DEFAULT_SPLIT);
        assert_eq!(left.left(), desktop.left());
        assert_eq!(left.right(), desktop.center().x);
        assert_eq!(top_right.min, pos2(desktop.center().x, desktop.top()));
        assert_eq!(top_right.max, pos2(desktop.right(), desktop.center().y));
    }

    #[test]
    fn custom_split_keeps_opposite_windows_joined() {
        let desktop = Rect::from_min_max(pos2(0.0, 0.0), pos2(1600.0, 900.0));
        let left = target_rect_for_split(MbsZone::Left, desktop, 0.62);
        let right = target_rect_for_split(MbsZone::Right, desktop, 0.62);
        assert_eq!(left.right(), right.left());
        assert_eq!(left.width(), 992.0);
        assert_eq!(right.width(), 608.0);
    }

    #[test]
    fn single_snapped_window_has_resize_handles_on_its_free_edges() {
        let ctx = egui::Context::default();
        let desktop = Rect::from_min_max(pos2(0.0, 0.0), pos2(1200.0, 800.0));
        assert_eq!(
            split_control_spans(&ctx, desktop, [Some(MbsZone::Left), None]),
            (Some((0.0, 800.0)), None)
        );
        assert_eq!(
            split_control_spans(&ctx, desktop, [Some(MbsZone::TopLeft), None]),
            (Some((0.0, 400.0)), Some((0.0, 600.0)))
        );
        assert_eq!(
            split_control_spans(&ctx, desktop, [None, None]),
            (None, None)
        );
    }

    #[test]
    fn workspace_switch_tracks_direction_and_previous_space() {
        let mut manager = MbsManager::default();
        manager.switch_workspace(2);

        assert_eq!(manager.active_workspace, 2);
        assert_eq!(manager.previous_workspace, Some(0));
        assert_eq!(manager.workspace_direction, 1.0);
        assert_eq!(manager.workspace_progress, 0.0);

        manager.switch_workspace(1);
        assert_eq!(manager.active_workspace, 1);
        assert_eq!(manager.previous_workspace, Some(2));
        assert_eq!(manager.workspace_direction, -1.0);
    }

    #[test]
    fn workspaces_stop_at_eight_and_do_not_change_with_scroll() {
        let ctx = egui::Context::default();
        let mut manager = MbsManager::default();
        manager.step_workspace(100);
        assert_eq!(manager.active_workspace, 7);
        manager.step_workspace(1);
        assert_eq!(manager.active_workspace, 7);
        manager.step_workspace(-100);
        assert_eq!(manager.active_workspace, 0);
        let _ = ctx.run(
            egui::RawInput {
                modifiers: egui::Modifiers {
                    ctrl: true,
                    alt: true,
                    ..Default::default()
                },
                events: vec![egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(-100.0, 0.0),
                    modifiers: egui::Modifiers::CTRL,
                }],
                ..Default::default()
            },
            |ctx| manager.begin_frame(ctx),
        );
        assert_eq!(manager.active_workspace, 0);
    }

    #[test]
    fn outgoing_workspace_never_returns_after_slide() {
        let ctx = egui::Context::default();
        let desktop = Rect::from_min_size(pos2(0.0, 0.0), vec2(1200.0, 800.0));
        let target = desktop.shrink(100.0);
        let request = MbsWindowRequest {
            owner: "settings",
            layer: Id::new("test-settings-layer"),
            title: "Ajustes",
            target,
            visibility: MbsWindowVisibility::Visible,
            dragging: false,
            resizing: false,
            snapped: false,
            zone: None,
            maximized: false,
            focused: true,
        };
        let mut manager = MbsManager::default();
        manager.dt = 2.0;
        manager.window_frame(&ctx, desktop, request);
        manager.switch_workspace(1);
        let mut previous_x = target.left();
        for progress in [0.0, 0.2, 0.5, 0.8, 0.99] {
            manager.workspace_progress = progress;
            let frame = manager.window_frame(&ctx, desktop, request).unwrap();
            assert!(frame.rect.left() <= previous_x + 0.01);
            previous_x = frame.rect.left();
            assert!(rect_distance(manager.windows["settings"].rect, target) < 0.01);
        }
        manager.advance_workspace(0.28);
        for _ in 0..5 {
            assert!(manager.window_frame(&ctx, desktop, request).is_none());
        }
    }

    #[test]
    fn workspace_reversal_is_continuous_and_finishes_on_time() {
        let mut manager = MbsManager::default();
        manager.switch_workspace(1);
        manager.advance_workspace(0.08);
        let before = manager.workspace_position();
        assert!(before > 0.0 && before < 1.0);
        manager.switch_workspace(0);
        assert_eq!(before, manager.workspace_position());
        let mut previous = before;
        for _ in 0..28 {
            manager.advance_workspace(0.01);
            assert!(manager.workspace_position() <= previous);
            previous = manager.workspace_position();
        }
        assert_eq!(manager.workspace_position(), 0.0);
        assert_eq!(manager.previous_workspace, None);
    }

    #[test]
    fn corner_resize_preserves_shared_horizontal_boundary() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(egui::Pos2::ZERO, vec2(1200.0, 900.0));
        ctx.data_mut(|data| data.insert_temp(Id::new("mbs-vertical-split-ratio"), 0.6_f32));
        let top = target_rect_for_context(&ctx, MbsZone::TopLeft, screen);
        let bottom = target_rect_for_context(&ctx, MbsZone::BottomLeft, screen);
        assert_eq!(top.bottom(), bottom.top());
        assert_eq!(top.height(), 540.0);
        assert_eq!(
            split_control_spans(&ctx, screen, [Some(MbsZone::TopLeft), None]).0,
            Some((0.0, 540.0))
        );
    }

    #[test]
    fn split_control_is_not_painted_under_a_system_menu() {
        let ctx = egui::Context::default();
        let desktop = Rect::from_min_size(pos2(0.0, 0.0), vec2(1200.0, 800.0));
        let result = ctx.run(
            egui::RawInput {
                screen_rect: Some(desktop),
                ..Default::default()
            },
            |ctx| {
                paint_split_control(
                    ctx,
                    desktop,
                    [Some(MbsZone::Left), Some(MbsZone::Right)],
                    &[],
                    true,
                );
            },
        );
        assert!(result.shapes.is_empty());
    }

    #[test]
    fn overlapping_windows_cut_both_split_directions_and_can_cover_them_entirely() {
        let vertical = Rect::from_min_max(pos2(592.0, 0.0), pos2(608.0, 800.0));
        let cover = Rect::from_min_max(pos2(500.0, 180.0), pos2(850.0, 600.0));
        let pieces = visible_split_handle_segments(vertical, &[cover], false);
        assert_eq!(pieces.len(), 2);
        assert_eq!(pieces[0].bottom(), 179.0);
        assert_eq!(pieces[1].top(), 601.0);
        assert!(pieces.iter().all(|piece| !piece.intersects(cover)));

        let horizontal = Rect::from_min_max(pos2(0.0, 392.0), pos2(1200.0, 408.0));
        let pieces = visible_split_handle_segments(horizontal, &[cover], true);
        assert_eq!(pieces.len(), 2);
        assert_eq!(pieces[0].right(), 499.0);
        assert_eq!(pieces[1].left(), 851.0);
        assert!(pieces.iter().all(|piece| !piece.intersects(cover)));
        assert!(
            visible_split_handle_segments(vertical, &[vertical.expand(10.0)], false).is_empty()
        );
    }

    #[test]
    fn split_drawing_stays_outside_covering_windows_even_for_short_exposed_fragments() {
        let ctx = egui::Context::default();
        let desktop = Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0));
        // This leaves a ten-pixel fragment: the old full-length pill/clamp would
        // either draw over the app or panic because min > max.
        let cover = Rect::from_min_max(pos2(450.0, 11.0), pos2(950.0, 600.0));
        let mut result = None;
        for frame in 0..8 {
            result = Some(ctx.run(
                egui::RawInput {
                    screen_rect: Some(desktop),
                    time: Some(frame as f64 * 0.04),
                    events: vec![egui::Event::PointerMoved(pos2(600.0, 5.0))],
                    ..Default::default()
                },
                |ctx| {
                    paint_split_control(ctx, desktop, [Some(MbsZone::Left), None], &[cover], false);
                },
            ));
        }
        let painted = result
            .unwrap()
            .shapes
            .into_iter()
            .filter_map(|clipped| {
                if let egui::Shape::Rect(shape) = clipped.shape {
                    (shape.fill.a() > 0).then_some(shape.rect.intersect(clipped.clip_rect))
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        assert!(!painted.is_empty());
        assert!(
            painted.iter().all(|rect| !rect.intersects(cover)),
            "{painted:?}"
        );
    }

    #[test]
    fn covered_split_cannot_steal_app_drag_but_exposed_piece_still_resizes() {
        let ctx = egui::Context::default();
        let desktop = Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0));
        let cover = Rect::from_min_max(pos2(450.0, 180.0), pos2(950.0, 600.0));
        let mut app_dragged = false;
        let mut time = 0.0;
        let mut frame = |events| {
            time += 0.04;
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(desktop),
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::Area::new(Id::new("covering-app"))
                        .order(Order::Foreground)
                        .fixed_pos(cover.min)
                        .movable(false)
                        .fade_in(false)
                        .show(ctx, |ui| {
                            ui.set_min_size(cover.size());
                            let response =
                                ui.interact(cover, Id::new("covering-app-body"), Sense::drag());
                            app_dragged |= response.dragged();
                        });
                    paint_split_control(ctx, desktop, [Some(MbsZone::Left), None], &[cover], false);
                },
            );
        };
        for _ in 0..3 {
            frame(vec![]);
        }
        let pointer = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        for (start, end, covered) in [
            (pos2(600.0, 300.0), pos2(800.0, 300.0), true),
            (pos2(600.0, 100.0), pos2(720.0, 100.0), false),
        ] {
            frame(vec![egui::Event::PointerMoved(start)]);
            frame(vec![egui::Event::PointerMoved(start)]);
            frame(vec![pointer(start, true)]);
            frame(vec![egui::Event::PointerMoved(end)]);
            frame(vec![pointer(end, false)]);
            if covered {
                assert_eq!(split_ratio(&ctx), 0.5);
            }
        }
        assert!(app_dragged);
        assert!((split_ratio(&ctx) - 0.6).abs() < 0.001);
    }

    #[test]
    fn lone_corner_handles_resize_with_pointer_drag() {
        let ctx = egui::Context::default();
        let desktop = Rect::from_min_size(egui::Pos2::ZERO, vec2(1200.0, 800.0));
        let frame = |events| {
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(desktop),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    paint_split_control(ctx, desktop, [Some(MbsZone::TopLeft), None], &[], false);
                },
            );
        };
        for _ in 0..3 {
            frame(vec![]);
        }
        for (start, end) in [
            (pos2(600.0, 200.0), pos2(800.0, 200.0)),
            (pos2(400.0, 400.0), pos2(400.0, 480.0)),
        ] {
            frame(vec![egui::Event::PointerMoved(start)]);
            frame(vec![egui::Event::PointerMoved(start)]);
            frame(vec![egui::Event::PointerButton {
                pos: start,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            }]);
            frame(vec![egui::Event::PointerMoved(end)]);
            frame(vec![egui::Event::PointerButton {
                pos: end,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }]);
        }
        let rect = target_rect_for_context(&ctx, MbsZone::TopLeft, desktop);
        assert!((rect.width() - 800.0).abs() < 0.01);
        assert!((rect.height() - 480.0).abs() < 0.01);
    }

    #[test]
    fn native_windows_can_tile_at_360_pixels_without_expanding_the_split() {
        let ctx = egui::Context::default();
        ctx.data_mut(|data| {
            data.insert_temp(Id::new("mbs-window-appearance"), MbsAppearance::default())
        });
        let mut prefs = crate::shortcuts::ShortcutState::default();
        prefs.preferences.animations = false;
        crate::shortcuts::put(&ctx, prefs);
        let desktop = Rect::from_min_size(pos2(0.0, 0.0), vec2(1600.0, 900.0));
        let mut manager = MbsManager::default();
        let mut explorer = crate::file_manager::FileManagerState::new();
        explorer.activate();
        let mut settings_open = true;
        for frame in 0..8 {
            let input = egui::RawInput {
                screen_rect: Some(desktop),
                time: Some(frame as f64 / 60.0),
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                manager.begin_frame(ctx);
                if frame == 2 {
                    explorer.execute_shortcut(ctx, &crate::shortcuts::Action::SnapLeft);
                    crate::settings_app::execute_shortcut(
                        ctx,
                        0,
                        &mut settings_open,
                        &crate::shortcuts::Action::SnapRight,
                    );
                    set_split_ratio(ctx, 360.0 / 1600.0);
                }
                crate::file_manager::show(ctx, desktop, &mut explorer, &mut manager, true);
                crate::settings_app::show(
                    ctx,
                    0,
                    &mut settings_open,
                    Default::default(),
                    &mut manager,
                    false,
                );
            });
        }
        let explorer_rect = explorer.window_rect().unwrap();
        let settings_rect = crate::settings_app::window_rect(&ctx, 0).unwrap();
        assert!(
            (explorer_rect.width() - (360.0 - appearance(&ctx).gap)).abs() < 1.0,
            "{explorer_rect:?}"
        );
        assert!((settings_rect.left() - explorer_rect.right() - appearance(&ctx).gap).abs() < 1.0);
        assert_eq!(
            target_rect_for_context(&ctx, MbsZone::Left, desktop).width(),
            360.0
        );
        set_split_ratio(&ctx, 1.0 - 360.0 / 1600.0);
        for frame in 8..12 {
            let input = egui::RawInput {
                screen_rect: Some(desktop),
                time: Some(frame as f64 / 60.0),
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                manager.begin_frame(ctx);
                crate::file_manager::show(ctx, desktop, &mut explorer, &mut manager, true);
                crate::settings_app::show(
                    ctx,
                    0,
                    &mut settings_open,
                    Default::default(),
                    &mut manager,
                    false,
                );
            });
        }
        assert!(
            (crate::settings_app::window_rect(&ctx, 0).unwrap().width()
                - (360.0 - appearance(&ctx).gap))
                .abs()
                < 1.0
        );
    }

    #[test]
    fn presentation_gaps_leave_maximized_and_floating_geometry_unchanged() {
        let ctx = egui::Context::default();
        let desktop = Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0));
        for gap in [0.0, 8.0, 20.0] {
            ctx.data_mut(|data| {
                data.insert_temp(
                    Id::new("mbs-window-appearance"),
                    MbsAppearance {
                        gap,
                        ..Default::default()
                    },
                )
            });
            let left = presentation_rect(
                &ctx,
                target_rect_for_axes(MbsZone::Left, desktop, 0.5, 0.5),
                true,
                false,
            );
            let right = presentation_rect(
                &ctx,
                target_rect_for_axes(MbsZone::Right, desktop, 0.5, 0.5),
                true,
                false,
            );
            assert_eq!(right.left() - left.right(), gap);
            assert_eq!(presentation_rect(&ctx, desktop, true, true), desktop);
            assert_eq!(presentation_rect(&ctx, desktop, false, false), desktop);
        }
    }

    #[test]
    fn animations_finish_in_fixed_time_and_minimize_toward_the_dock() {
        let ctx = egui::Context::default();
        let desktop = Rect::from_min_size(pos2(0.0, 0.0), vec2(1600.0, 900.0));
        let target = Rect::from_min_size(pos2(200.0, 120.0), vec2(900.0, 600.0));
        let mut request = MbsWindowRequest {
            owner: "explorer",
            layer: Id::new("test-explorer-layer"),
            title: "Explorador",
            target,
            visibility: MbsWindowVisibility::Visible,
            dragging: false,
            resizing: false,
            snapped: false,
            zone: None,
            maximized: false,
            focused: true,
        };
        let mut manager = MbsManager::default();
        manager.set_dock_anchor("explorer", pos2(820.0, 880.0));
        manager.dt = OPEN_DURATION / 4.0;
        let first = manager.window_frame(&ctx, desktop, request).unwrap();
        assert!(first.opacity < 1.0 && !first.interaction_enabled);
        for _ in 0..4 {
            manager.window_frame(&ctx, desktop, request);
        }
        let open = manager.window_frame(&ctx, desktop, request).unwrap();
        assert_eq!(open.opacity, 1.0);
        assert!(open.interaction_enabled);

        request.visibility = MbsWindowVisibility::Minimized;
        manager.dt = MINIMIZE_DURATION / 2.0;
        let halfway = manager.window_frame(&ctx, desktop, request).unwrap();
        assert!(halfway.opacity < 1.0 && !halfway.interaction_enabled);
        manager.window_frame(&ctx, desktop, request);
        assert!(manager.window_frame(&ctx, desktop, request).is_none());
    }

    #[test]
    fn dropping_on_an_occupied_side_splits_it_where_you_drop() {
        use MbsZone::*;
        let left = [("a", Left)];
        let plan = plan_snap_with(Left, true, &left);
        assert_eq!(plan.zone, TopLeft);
        assert_eq!(plan.moves, vec![("a", BottomLeft)]);
        let plan = plan_snap_with(Left, false, &left);
        assert_eq!(plan.zone, BottomLeft);
        assert_eq!(plan.moves, vec![("a", TopLeft)]);

        // Nunca se manda al lado contrario: el lado libre se usa tal cual.
        let plan = plan_snap_with(Right, true, &left);
        assert_eq!(plan.zone, Right);
        assert!(plan.moves.is_empty());

        // Esquina sobre una mitad: la mitad se encoge a la otra esquina.
        let plan = plan_snap_with(BottomRight, true, &[("b", Right)]);
        assert_eq!(plan.zone, BottomRight);
        assert_eq!(plan.moves, vec![("b", TopRight)]);

        // Esquina sobre esquina: la anterior pasa a la esquina libre vecina.
        let plan = plan_snap_with(TopLeft, true, &[("c", TopLeft)]);
        assert_eq!(plan.moves, vec![("c", BottomLeft)]);
    }

    #[test]
    fn windows_may_leave_the_screen_but_keep_a_grip_visible() {
        let desktop = Rect::from_min_size(pos2(0.0, 0.0), vec2(1600.0, 900.0));
        let size = vec2(900.0, 600.0);
        let left = constrain_window_position(pos2(-2000.0, 300.0), size, desktop);
        assert_eq!(left.x, -size.x + VISIBLE_GRIP_WIDTH);
        let low = constrain_window_position(pos2(100.0, 5000.0), size, desktop);
        assert_eq!(low.y, desktop.bottom() - VISIBLE_GRIP_HEIGHT);
        let high = constrain_window_position(pos2(100.0, -300.0), size, desktop);
        assert_eq!(high.y, desktop.top());
        let limits = window_limits("explorer#2");
        assert_eq!(
            constrain_window_size("explorer#2", vec2(10.0, 10.0), desktop),
            limits.min
        );
        assert_eq!(
            constrain_window_size("explorer", vec2(5000.0, 5000.0), desktop),
            desktop.size()
        );
    }
}
