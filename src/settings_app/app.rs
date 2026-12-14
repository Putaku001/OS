pub fn show(
    ctx: &Context,
    instance: u32,
    open: &mut bool,
    preview: SettingsPreview,
    mbs: &mut crate::mbs::MbsManager,
    focused: bool,
) {
    let owner = owner(instance);
    let window_rect_id = settings_rect_id(instance);
    let mut state = load_settings_state(ctx, instance);

    let screen = crate::mbs::work_area(ctx);
    let logically_visible = *open && !state.minimized;
    // Solo la ventana activa (o una que se cierra) suelta el editor de atajos.
    if (focused || !*open)
        && (!logically_visible || state.selected != 6 || !mbs.is_on_current_workspace(owner))
    {
        let mut shortcuts = crate::shortcuts::get(ctx);
        shortcuts.editor = None;
        crate::shortcuts::put(ctx, shortcuts);
    }
    // El MBS puede reacomodar esta ventana cuando otra se suelta en su zona del mosaico.
    if let Some(zone) = crate::mbs::take_zone_reassignment(ctx, owner) {
        state.maximized = false;
        state.mbs_zone = Some(zone);
    }
    if logically_visible {
        if let Some(zone) = state.mbs_zone {
            let target = crate::mbs::target_rect_for_context(ctx, zone, screen);
            state.position = Some(target.min);
            state.size = target.size();
        }
    }
    // El MBS decide los limites de tamano y posicion de la ventana.
    if state.mbs_zone.is_none() {
        state.size = crate::mbs::constrain_window_size(owner, state.size, screen);
    }

    if !logically_visible {
        state.mbs_preview = None;
        ctx.data_mut(|data| data.remove::<Rect>(window_rect_id));
        crate::mbs::paint_preview(ctx, owner, screen, None);
    }

    if !state.maximized && !state.minimized && state.position.is_none() {
        state.position = Some(screen.center() - state.size * 0.5);
        state.restore_position = state.position;
        state.restore_size = Some(state.size);
    }

    state.maximize_progress = if state.maximized { 1.0 } else { 0.0 };
    let animation_t = state.maximize_progress;
    let normal_pos = state
        .position
        .unwrap_or_else(|| screen.center() - state.size * 0.5);
    let normal_pos = if state.mbs_zone.is_some() {
        normal_pos
    } else {
        crate::mbs::constrain_window_position(normal_pos, state.size, screen)
    };
    if !state.maximized && state.mbs_zone.is_none() {
        state.position = Some(normal_pos);
    }
    let target = if state.maximized {
        screen
    } else {
        Rect::from_min_size(normal_pos, state.size)
    };
    let visibility = if *open {
        if state.minimized {
            crate::mbs::MbsWindowVisibility::Minimized
        } else {
            crate::mbs::MbsWindowVisibility::Visible
        }
    } else {
        crate::mbs::MbsWindowVisibility::Closed
    };
    let Some(mbs_frame) = mbs.window_frame(
        ctx,
        screen,
        crate::mbs::MbsWindowRequest {
            owner,
            layer: area_id(instance),
            title: "Ajustes",
            target,
            visibility,
            dragging: state.mbs_dragging,
            resizing: state.mbs_resizing,
            snapped: state.mbs_zone.is_some(),
            zone: state.mbs_zone,
            maximized: state.maximized,
            focused,
        },
    ) else {
        state.mbs_dragging = false;
        store_settings_state(ctx, instance, state);
        return;
    };

    let _response = Area::new(area_id(instance))
        .order(Order::Foreground)
        .movable(false)
        .interactable(mbs_frame.interaction_enabled)
        .fade_in(false)
        .constrain(false)
        .fixed_pos(mbs_frame.rect.min)
        .show(ctx, |ui| {
            ui.set_opacity(mbs_frame.opacity);
            ui.set_clip_rect(mbs_frame.rect.intersect(screen));
            if !logically_visible {
                ui.disable();
            }
            paint_window(
                ctx,
                ui,
                owner,
                open,
                &mut state,
                &preview,
                mbs_frame.rect.size(),
                animation_t,
                mbs_frame.effect_strength,
                mbs_frame.opacity,
                focused,
            );
        });

    if !state.maximized
        && !state.minimized
        && state.maximize_progress <= 0.0001
        && state.mbs_zone.is_none()
    {
        state.restore_position = state.position;
        state.restore_size = Some(state.size);
    }

    crate::mbs::paint_preview(ctx, owner, screen, state.mbs_preview);

    // Los cambios se aplican al instante; el escritorio lee estas preferencias al empezar
    // cada frame, asi que se pide uno nuevo para que el cambio se vea sin mover el raton.
    if state.apply_live_changes() {
        ctx.request_repaint();
    }

    ctx.data_mut(|data| {
        if logically_visible && mbs.is_on_current_workspace(owner) {
            data.insert_temp(window_rect_id, mbs_frame.rect);
        } else {
            data.remove::<Rect>(window_rect_id);
        }
    });
    store_settings_state(ctx, instance, state);
}

fn settings_state_id(instance: u32) -> Id {
    Id::new(("rimios-settings-window-state", instance))
}

fn settings_rect_id(instance: u32) -> Id {
    Id::new(("rimios-settings-window-rect", instance))
}

fn shared_settings_id() -> Id {
    Id::new("rimios-settings-shared-customization")
}

/// Personalizacion del sistema: una sola para todas las ventanas de Ajustes.
#[derive(Clone)]
struct SharedCustomization {
    wallpaper: WallpaperCustomizationState,
    color: ColorCustomizationState,
    taskbar: TaskbarCustomizationState,
    start_menu: StartMenuCustomizationState,
    submenu: SubmenuCustomizationState,
}

impl SharedCustomization {
    fn from_state(state: &SettingsWindowState) -> Self {
        Self {
            wallpaper: state.wallpaper_customization.clone(),
            color: state.color_customization.clone(),
            taskbar: state.taskbar_customization.clone(),
            start_menu: state.start_menu_customization.clone(),
            submenu: state.submenu_customization.clone(),
        }
    }

    fn apply_to(self, state: &mut SettingsWindowState) {
        state.wallpaper_customization = self.wallpaper;
        state.color_customization = self.color;
        state.taskbar_customization = self.taskbar;
        state.start_menu_customization = self.start_menu;
        state.submenu_customization = self.submenu;
    }
}

/// Estado de una ventana de Ajustes (seccion, posicion, tamano...) con la personalizacion
/// compartida ya aplicada.
fn load_settings_state(ctx: &Context, instance: u32) -> SettingsWindowState {
    ctx.data_mut(|data| {
        let mut state = data
            .get_temp::<SettingsWindowState>(settings_state_id(instance))
            .unwrap_or_default();
        if let Some(shared) = data.get_temp::<SharedCustomization>(shared_settings_id()) {
            shared.apply_to(&mut state);
        }
        state
    })
}

fn store_settings_state(ctx: &Context, instance: u32, state: SettingsWindowState) {
    ctx.data_mut(|data| {
        data.insert_temp(
            shared_settings_id(),
            SharedCustomization::from_state(&state),
        );
        data.insert_temp(settings_state_id(instance), state);
    });
}

fn update_settings_state(
    ctx: &Context,
    instance: u32,
    change: impl FnOnce(&mut SettingsWindowState),
) {
    let mut state = load_settings_state(ctx, instance);
    change(&mut state);
    store_settings_state(ctx, instance, state);
}

pub(crate) fn window_rect(ctx: &Context, instance: u32) -> Option<Rect> {
    ctx.data(|data| data.get_temp(settings_rect_id(instance)))
}

pub(crate) fn owner(instance: u32) -> &'static str {
    crate::mbs::instance_owner("settings", instance)
}

pub(crate) fn area_id(instance: u32) -> Id {
    Id::new(("settings-app-design", instance))
}

#[cfg(test)]
pub(crate) fn set_system_theme_for_test(ctx: &Context, dark: bool) {
    update_settings_state(ctx, 0, |state| {
        let mode = if dark {
            SettingsThemeMode::Dark
        } else {
            SettingsThemeMode::Light
        };
        state.color_customization.draft_mode = mode;
        state.color_customization.applied_mode = mode;
    });
}

/// Titulo para la vista previa de la barra de tareas.
pub(crate) fn title(ctx: &Context, instance: u32) -> String {
    let state = load_settings_state(ctx, instance);
    let section = SECTIONS
        .get(state.selected)
        .map_or("Ajustes", |section| section.name);
    format!("Ajustes - {section}")
}

pub(crate) fn execute_shortcut(
    ctx: &Context,
    instance: u32,
    open: &mut bool,
    action: &crate::shortcuts::Action,
) {
    use crate::shortcuts::Action;
    let owner = owner(instance);
    update_settings_state(ctx, instance, |state| match action {
        Action::Close => {
            *open = false;
            state.mbs_dragging = false;
            state.mbs_preview = None;
        }
        Action::Minimize => {
            state.minimized = true;
            state.mbs_dragging = false;
            state.mbs_preview = None;
        }
        Action::Maximize | Action::Float | Action::SnapLeft | Action::SnapRight => {
            if state.mbs_zone.is_none() && !state.maximized {
                state.restore_position = state.position;
                state.restore_size = Some(state.size);
            }
            match action {
                Action::Maximize if !state.maximized => {
                    state.maximized = true;
                    state.mbs_zone = None;
                }
                Action::SnapLeft | Action::SnapRight => {
                    state.maximized = false;
                    let zone = if *action == Action::SnapLeft {
                        crate::mbs::MbsZone::Left
                    } else {
                        crate::mbs::MbsZone::Right
                    };
                    let desktop = crate::mbs::work_area(ctx);
                    let pointer = state
                        .position
                        .map_or(desktop.center(), |position| position + state.size * 0.5);
                    let plan = crate::mbs::plan_snap(ctx, owner, zone, pointer, desktop);
                    crate::mbs::apply_snap_plan(ctx, &plan);
                    state.mbs_zone = Some(plan.zone);
                }
                _ => {
                    state.maximized = false;
                    state.mbs_zone = None;
                    state.position = state.restore_position;
                    state.size = state.restore_size.unwrap_or(DEFAULT_SIZE);
                }
            }
        }
        _ => {}
    });
}

pub(crate) fn is_minimized(ctx: &Context, instance: u32) -> bool {
    ctx.data(|data| {
        data.get_temp::<SettingsWindowState>(settings_state_id(instance))
            .is_some_and(|state| state.minimized)
    })
}

pub(crate) fn close(ctx: &Context, instance: u32) {
    update_settings_state(ctx, instance, |state| {
        state.minimized = false;
        state.mbs_zone = None;
        state.mbs_preview = None;
    });
    ctx.data_mut(|data| data.remove::<Rect>(settings_rect_id(instance)));
    ctx.request_repaint();
}

pub(crate) fn mbs_zone(ctx: &Context, instance: u32) -> Option<crate::mbs::MbsZone> {
    ctx.data(|data| {
        data.get_temp::<SettingsWindowState>(settings_state_id(instance))
            .filter(|state| !state.minimized)
            .and_then(|state| state.mbs_zone)
    })
}

pub(crate) fn restore(ctx: &Context, instance: u32) {
    update_settings_state(ctx, instance, |state| state.minimized = false);
    ctx.request_repaint();
}

#[cfg(debug_assertions)]
pub(crate) fn open_wallpaper_page(ctx: &Context, instance: u32) {
    open_personalization(ctx, instance, true);
}

pub(crate) fn open_personalization(ctx: &Context, instance: u32, wallpaper: bool) {
    let mut state = load_settings_state(ctx, instance);
    state.selected = 0;
    state.personalization_panel = wallpaper.then_some(0);
    state.search_query.clear();
    state.minimized = false;
    store_settings_state(ctx, instance, state);
    ctx.request_repaint();
}

/// Prepara una ventana nueva de Ajustes, desplazada para que no tape a las ya abiertas.
pub(crate) fn prepare_new_window(ctx: &Context, instance: u32, offset: f32) {
    let screen = crate::mbs::work_area(ctx);
    let mut state = SettingsWindowState::default();
    state.position = Some(screen.center() - state.size * 0.5 + vec2(offset, offset));
    ctx.data_mut(|data| data.insert_temp(settings_state_id(instance), state));
}

pub(crate) fn desktop_preferences(ctx: &Context) -> DesktopSettingsPreferences {
    ctx.data(|data| {
        data.get_temp::<SharedCustomization>(shared_settings_id())
            .map(|shared| DesktopSettingsPreferences {
                taskbar_auto_hide: shared.taskbar.applied.auto_hide,
                taskbar: shared.taskbar.applied,
                system_appearance: shared.color.applied_system_appearance(),
                submenu_alternate_layout: shared.submenu.alternate_layout,
                start_menu_scale: shared.start_menu.scale,
                start_menu_show_search: shared.start_menu.show_search,
                start_menu_show_continue: shared.start_menu.show_continue,
                start_menu_show_places: shared.start_menu.show_places,
                start_menu_show_power: shared.start_menu.show_power,
            })
            .unwrap_or_default()
    })
}

pub(crate) fn covers_desktop(ctx: &Context, instance: u32, desktop: Rect) -> bool {
    let state = ctx.data(|data| data.get_temp::<SettingsWindowState>(settings_state_id(instance)));
    let Some(state) = state else {
        return false;
    };
    if state.minimized {
        return false;
    }
    state.maximized
        || window_rect(ctx, instance).is_some_and(|rect| {
            const TOLERANCE: f32 = 8.0;
            rect.left() <= desktop.left() + TOLERANCE
                && rect.top() <= desktop.top() + TOLERANCE
                && rect.right() >= desktop.right() - TOLERANCE
                && rect.bottom() >= desktop.bottom() - TOLERANCE
        })
}

fn paint_window(
    ctx: &Context,
    ui: &mut egui::Ui,
    owner: &'static str,
    open: &mut bool,
    state: &mut SettingsWindowState,
    preview: &SettingsPreview,
    window_size: Vec2,
    animation_t: f32,
    mbs_effect: f32,
    mbs_opacity: f32,
    focused: bool,
) {
    let rect = Rect::from_min_size(ui.min_rect().min, window_size);
    ui.set_min_size(rect.size());
    ui.set_max_size(rect.size());

    let color_options = &state.color_customization;
    let contrast = (color_options.applied_contrast / 100.0).clamp(0.0, 1.0);
    let dark = color_options.applied_mode == SettingsThemeMode::Dark;
    let accent = color_options.applied_accent;
    let (fg, muted, shell_bg, sidebar_bg, content_bg, card_bg, border) = if dark {
        let foreground = (210.0 + contrast * 40.0).round() as u8;
        (
            Color32::from_rgb(foreground, foreground, foreground),
            Color32::from_rgba_unmultiplied(218, 222, 230, (115.0 + contrast * 75.0) as u8),
            Color32::from_gray((40.0 - contrast * 14.0) as u8),
            Color32::from_gray((45.0 - contrast * 14.0) as u8),
            Color32::from_gray((35.0 - contrast * 12.0) as u8),
            Color32::from_gray((54.0 - contrast * 12.0) as u8),
            Color32::from_gray((78.0 + contrast * 16.0) as u8),
        )
    } else {
        let foreground = (52.0 - contrast * 34.0).round() as u8;
        (
            Color32::from_rgb(foreground, foreground, foreground + 4),
            Color32::from_rgba_unmultiplied(61, 62, 68, (132.0 + contrast * 80.0) as u8),
            Color32::from_gray((246.0 - contrast * 8.0) as u8),
            Color32::from_gray((237.0 - contrast * 9.0) as u8),
            Color32::from_gray((248.0 - contrast * 8.0) as u8),
            Color32::from_rgb(255, 255, 253),
            Color32::from_gray((214.0 - contrast * 10.0) as u8),
        )
    };

    let material = crate::mbs::appearance(ctx);
    let fg = crate::mbs::material_text(material, fg, dark, false);
    let muted = crate::mbs::material_text(material, muted, dark, true);
    let shell_bg =
        crate::mbs::surface_color(material, shell_bg, crate::mbs::MaterialSurface::Shell);
    let sidebar_bg =
        crate::mbs::surface_color(material, sidebar_bg, crate::mbs::MaterialSurface::Sidebar);
    let content_bg =
        crate::mbs::surface_color(material, content_bg, crate::mbs::MaterialSurface::Content);
    let card_bg =
        crate::mbs::surface_color(material, card_bg, crate::mbs::MaterialSurface::Control);
    let border = crate::mbs::material_border(material, border, dark);
    let window_radius = crate::mbs::window_rounding(ctx, state.maximized).nw;

    crate::mbs::paint_window_effect(
        ui.painter(),
        rect,
        Rounding::same(window_radius),
        mbs_opacity,
        mbs_effect,
        focused,
    );

    settings_rect(
        ui,
        rect,
        Rounding::same(window_radius),
        shell_bg,
        crate::mbs::MaterialSurface::Shell,
    );

    let border_alpha = (210.0 * (1.0 - animation_t)).round() as u8;
    if border_alpha > 0 {
        ui.painter().rect_stroke(
            rect,
            Rounding::same(window_radius),
            Stroke::new(
                1.0,
                Color32::from_rgba_unmultiplied(border.r(), border.g(), border.b(), border_alpha),
            ),
        );
    }

    let top_h = crate::mbs::TITLE_BAR_HEIGHT;
    let sidebar_w = if rect.width() < 650.0 {
        64.0
    } else {
        (rect.width() * 0.28).clamp(224.0, 260.0)
    };
    let title_bar = Rect::from_min_max(rect.min, pos2(rect.right(), rect.top() + top_h));
    let sidebar = Rect::from_min_max(
        pos2(rect.left(), title_bar.bottom()),
        pos2(rect.left() + sidebar_w, rect.bottom()),
    );
    let content_shell = Rect::from_min_max(
        pos2(sidebar.right() + 10.0, title_bar.bottom() + 10.0),
        rect.right_bottom() - vec2(12.0, 12.0),
    );

    settings_rect(
        ui,
        sidebar,
        Rounding {
            nw: 0.0,
            ne: 0.0,
            sw: window_radius,
            se: 0.0,
        },
        sidebar_bg,
        crate::mbs::MaterialSurface::Sidebar,
    );
    settings_rect(
        ui,
        content_shell,
        Rounding::same(17.0),
        content_bg,
        crate::mbs::MaterialSurface::Content,
    );
    ui.painter().rect_stroke(
        content_shell,
        Rounding::same(17.0),
        Stroke::new(1.0, border),
    );

    paint_title_bar(ctx, ui, owner, title_bar, open, state, fg);
    ui.painter().line_segment(
        [
            pos2(sidebar.right(), sidebar.top()),
            pos2(sidebar.right(), sidebar.bottom() - 12.0),
        ],
        Stroke::new(1.0, border),
    );
    paint_profile(ui, sidebar, state, fg, muted, card_bg, accent);
    paint_sidebar(ctx, ui, sidebar, state, fg, muted, card_bg, accent);
    paint_content(
        ui,
        content_shell,
        state,
        fg,
        muted,
        card_bg,
        preview,
        accent,
    );

    state.mbs_resizing = false;
    if !state.maximized && state.mbs_zone.is_none() {
        let screen = crate::mbs::work_area(ctx);
        if let Some(resized) = crate::mbs::window_resize_edges(ui, "settings", rect, screen) {
            state.position = Some(resized.min);
            state.size = resized.size();
            state.mbs_resizing = true;
        }
    }
}

fn paint_title_bar(
    ctx: &Context,
    ui: &mut egui::Ui,
    owner: &'static str,
    title_bar: Rect,
    open: &mut bool,
    state: &mut SettingsWindowState,
    fg: Color32,
) {
    let app_icon = title_bar.left_center() + vec2(23.0, 0.0);
    crate::app_art::Art::Settings.paint(
        ui.painter(),
        Rect::from_center_size(app_icon, Vec2::splat(24.0)),
        1.0,
    );
    ui.painter().text(
        title_bar.left_center() + vec2(43.0, 0.0),
        Align2::LEFT_CENTER,
        "Ajustes",
        FontId::proportional(16.0),
        fg,
    );

    let controls = crate::mbs::paint_window_controls(
        ui,
        owner,
        title_bar,
        state.maximized,
        state.color_customization.applied_mode == SettingsThemeMode::Dark,
        fg,
    );
    let drag = ui.interact(
        controls.drag_rect,
        ui.id().with("settings-title-drag"),
        egui::Sense::click_and_drag(),
    );
    let screen = crate::mbs::work_area(ctx);
    // Doble clic en la barra de titulo: maximizar / restaurar.
    if drag.double_clicked() {
        if state.maximized || state.mbs_zone.is_some() {
            state.maximized = false;
            state.mbs_zone = None;
            state.position = state.restore_position;
            state.size = crate::mbs::constrain_window_size(
                "settings",
                state.restore_size.unwrap_or(state.size),
                screen,
            );
        } else {
            state.restore_position = state.position;
            state.restore_size = Some(state.size);
            state.maximized = true;
        }
    }

    if drag.drag_started() && (state.maximized || state.mbs_zone.is_some()) {
        state.mbs_dragging = true;
        if let Some(pointer) = drag.interact_pointer_pos() {
            let displayed_rect = if state.maximized {
                screen
            } else {
                Rect::from_min_size(state.position.unwrap_or(screen.min), state.size)
            };
            let restored_size = crate::mbs::constrain_window_size(
                "settings",
                state.restore_size.unwrap_or(DEFAULT_SIZE),
                screen,
            );
            let restored_position =
                crate::mbs::restored_position(pointer, displayed_rect, restored_size, screen);
            state.maximized = false;
            state.maximize_progress = 0.0;
            state.mbs_zone = None;
            state.size = restored_size;
            state.position = Some(restored_position);
        }
    }

    if drag.drag_started() {
        state.mbs_dragging = true;
    }

    if drag.dragged() {
        let delta = ctx.input(|input| input.pointer.delta());
        let current = state
            .position
            .unwrap_or_else(|| screen.center() - state.size * 0.5);
        state.position = Some(crate::mbs::constrain_window_position(
            current + delta,
            state.size,
            screen,
        ));
        state.mbs_preview = drag.interact_pointer_pos().and_then(|pointer| {
            crate::mbs::zone_at(pointer, screen)
                .map(|zone| crate::mbs::plan_snap(ctx, owner, zone, pointer, screen).zone)
        });
        ctx.request_repaint();
    }

    if drag.drag_stopped() {
        state.mbs_dragging = false;
        if let Some(zone) = state.mbs_preview.take() {
            // Reacomoda las demas ventanas del mosaico segun donde se solto esta.
            let pointer = ctx.pointer_latest_pos().unwrap_or(screen.center());
            let plan = crate::mbs::plan_snap(ctx, owner, zone, pointer, screen);
            crate::mbs::apply_snap_plan(ctx, &plan);
            let zone = plan.zone;
            state.restore_position = state.position;
            state.restore_size = Some(state.size);
            if zone == crate::mbs::MbsZone::Top {
                state.maximized = true;
                state.mbs_zone = None;
            } else {
                let target = crate::mbs::target_rect_for_context(ctx, zone, screen);
                state.maximized = false;
                state.maximize_progress = 0.0;
                state.mbs_zone = Some(zone);
                state.position = Some(target.min);
                state.size = target.size();
            }
            ctx.request_repaint();
        }
    }

    if controls.minimize.clicked() {
        state.minimized = true;
        state.mbs_preview = None;
        state.mbs_dragging = false;
    }
    if controls.maximize.clicked() {
        if state.maximized {
            state.maximized = false;
            state.mbs_zone = None;
            if let Some(position) = state.restore_position {
                state.position = Some(position);
            }
            if let Some(size) = state.restore_size {
                state.size = crate::mbs::constrain_window_size("settings", size, screen);
            }
        } else {
            if state.mbs_zone.is_none() {
                state.restore_position = state.position;
                state.restore_size = Some(state.size);
            }
            state.mbs_zone = None;
            state.maximized = true;
        }
    }
    if controls.close.clicked() {
        state.mbs_preview = None;
        state.mbs_dragging = false;
        *open = false;
    }
}

/// Debug-only setup for deterministic captures of the real MBS surfaces.
#[cfg(debug_assertions)]
pub(crate) fn prepare_floating_visual_review(
    ctx: &Context,
    instance: u32,
    position: egui::Pos2,
    size: Vec2,
    dark: bool,
) {
    prepare_visual_review(ctx, instance, crate::mbs::MbsZone::Right, dark, false);
    update_settings_state(ctx, instance, |state| {
        state.position = Some(position);
        state.size = size;
        state.restore_position = Some(position);
        state.restore_size = Some(size);
        state.mbs_zone = None;
        state.maximized = false;
        state.personalization_panel = Some(2);
    });
}

#[cfg(debug_assertions)]
pub(crate) fn prepare_visual_review(
    ctx: &Context,
    instance: u32,
    zone: crate::mbs::MbsZone,
    dark: bool,
    panel: bool,
) {
    let target = crate::mbs::target_rect_for_context(ctx, zone, crate::mbs::work_area(ctx));
    update_settings_state(ctx, instance, |state| {
        state.mbs_zone = Some(zone);
        state.mbs_preview = None;
        state.mbs_dragging = false;
        state.mbs_resizing = false;
        state.maximized = false;
        state.minimized = false;
        state.position = Some(target.min);
        state.size = target.size();
        if std::env::args().any(|arg| arg == "--mbs-review-maximized") {
            state.restore_position = Some(target.min);
            state.restore_size = Some(target.size());
            state.mbs_zone = None;
            state.maximized = true;
        }
        state.selected = 0;
        state.personalization_panel = panel.then_some(10);
        if std::env::args().any(|arg| arg == "--mbs-review-page=home") {
            state.personalization_panel = None;
        } else if std::env::args().any(|arg| arg == "--mbs-review-page=colors") {
            state.personalization_panel = Some(2);
        } else if std::env::args().any(|arg| arg == "--mbs-review-page=desktop") {
            state.selected = 1;
            state.personalization_panel = None;
        } else if std::env::args().any(|arg| arg == "--mbs-review-page=desktop-detail") {
            state.personalization_panel = Some(3);
        }
        state.search_query.clear();
        let mode = if dark {
            SettingsThemeMode::Dark
        } else {
            SettingsThemeMode::Light
        };
        state.color_customization.draft_mode = mode;
        state.color_customization.applied_mode = mode;
    });
}
