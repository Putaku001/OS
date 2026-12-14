fn execution_icon(ui: &mut egui::Ui, glyph: &str, tooltip: &str) -> egui::Response {
    ui.add(
        egui::Button::new(egui::RichText::new(glyph).size(18.0))
            .frame(false)
            .min_size(vec2(32.0, 32.0)),
    )
    .on_hover_text(tooltip)
}

fn execution_switch(ui: &mut egui::Ui, enabled: &mut bool, accent: Color32) -> egui::Response {
    let (rect, mut response) = ui.allocate_exact_size(vec2(42.0, 26.0), Sense::click());
    if response.clicked() {
        *enabled = !*enabled;
        response.mark_changed();
    }
    let t = ui.ctx().animate_bool(response.id, *enabled);
    ui.painter().rect_filled(
        rect,
        Rounding::same(13.0),
        if *enabled {
            accent
        } else {
            if ui.visuals().dark_mode {
                Color32::from_gray(84)
            } else {
                Color32::from_rgb(211, 219, 230)
            }
        },
    );
    ui.painter().circle_filled(
        pos2(
            egui::lerp((rect.left() + 13.0)..=(rect.right() - 13.0), t),
            rect.center().y,
        ),
        9.0,
        Color32::WHITE,
    );
    response.on_hover_text(if *enabled {
        "Desactivar atajo"
    } else {
        "Activar atajo"
    })
}

fn execution_toggle_row(
    ui: &mut egui::Ui,
    title: &str,
    subtitle: &str,
    value: &mut bool,
    fg: Color32,
    muted: Color32,
    card: Color32,
    accent: Color32,
) -> bool {
    let before = *value;
    paint_taskbar_toggle_row(
        ui,
        fg,
        muted,
        card,
        accent,
        title,
        subtitle,
        value,
        "execution-toggle",
    );
    before != *value
}

fn paint_shortcut_action_icon(
    ui: &egui::Ui,
    center: egui::Pos2,
    action: &crate::shortcuts::Action,
    accent: Color32,
) {
    use crate::shortcuts::Action::*;
    use egui_phosphor::regular as icons;
    if matches!(action, Explorer) {
        ui.painter().rect_filled(
            Rect::from_center_size(center, vec2(28.0, 28.0)),
            Rounding::same(6.0),
            Color32::from_rgb(255, 190, 40),
        );
        ui.painter().text(
            center,
            Align2::CENTER_CENTER,
            icons::FOLDER,
            FontId::proportional(20.0),
            Color32::WHITE,
        );
        return;
    }
    if let Launch(path) = action {
        type PendingIcon = std::sync::Arc<std::sync::Mutex<Option<Option<egui::ColorImage>>>>;
        let id = Id::new(("shortcut-app-icon", path));
        if let Some(texture) = ui.ctx().data(|d| d.get_temp::<TextureHandle>(id)) {
            ui.painter().image(
                texture.id(),
                Rect::from_center_size(center, vec2(28.0, 28.0)),
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
            return;
        }
        let pending = ui
            .ctx()
            .data(|d| d.get_temp::<PendingIcon>(id.with("pending")));
        if let Some(pending) = pending {
            if let Some(Some(image)) = pending.lock().ok().and_then(|mut p| p.take()) {
                let texture = ui.ctx().load_texture(
                    format!("shortcut-{}", path.display()),
                    image,
                    egui::TextureOptions::LINEAR,
                );
                ui.ctx().data_mut(|d| d.insert_temp(id, texture));
                ui.ctx().request_repaint();
            }
        } else {
            let pending: PendingIcon = Default::default();
            ui.ctx()
                .data_mut(|d| d.insert_temp(id.with("pending"), pending.clone()));
            let path = path.clone();
            let ctx = ui.ctx().clone();
            std::thread::spawn(move || {
                let image = crate::desktop::application_icon(&path);
                if let Ok(mut slot) = pending.lock() {
                    *slot = Some(image);
                }
                ctx.request_repaint();
            });
        }
    }
    let glyph = match action {
        Settings => icons::GEAR,
        Explorer | NewFolder | Parent => icons::FOLDER_OPEN,
        Start => icons::HOUSE,
        Tray => icons::SLIDERS_HORIZONTAL,
        Copy => icons::COPY,
        Cut => icons::SCISSORS,
        Paste => icons::CLIPBOARD,
        Delete => icons::TRASH,
        Search => icons::MAGNIFYING_GLASS,
        Undo | Back | WorkspaceLeft => icons::ARROW_LEFT,
        Redo | Forward | WorkspaceRight => icons::ARROW_RIGHT,
        _ => icons::APP_WINDOW,
    };
    if matches!(action, Settings) {
        ui.painter().circle_filled(center, 16.0, accent);
        phosphor_icon(ui.painter(), center, glyph, 21.0, Color32::WHITE);
    } else {
        phosphor_icon(
            ui.painter(),
            center,
            glyph,
            24.0,
            if matches!(action, Explorer | NewFolder | Parent) {
                Color32::from_rgb(230, 164, 20)
            } else {
                accent
            },
        );
    }
}

fn paint_shortcut_category(ui: &mut egui::Ui, category: &mut String) {
    egui::ComboBox::from_id_salt("shortcut-category")
        .width(108.0)
        .selected_text(category.as_str())
        .show_ui(ui, |ui| {
            for name in [
                "Todos",
                "Sistema",
                "MBS",
                "Edicion",
                "Archivos",
                "Aplicaciones",
            ] {
                ui.selectable_value(category, name.into(), name);
            }
        });
}

fn shortcut_add_button(ui: &mut egui::Ui, plus_icon: &str, accent: Color32) -> bool {
    ui.add(
        egui::Button::new(
            egui::RichText::new(format!("{plus_icon} Agregar atajo")).color(Color32::WHITE),
        )
        .fill(accent),
    )
    .clicked()
}

fn shortcut_search(
    ui: &mut egui::Ui,
    filter: &mut String,
    search_icon: &str,
    width: f32,
    card: Color32,
) {
    egui::Frame::none()
        .fill(card)
        .rounding(12.0)
        .show(ui, |ui| {
            ui.add(
                egui::TextEdit::singleline(filter)
                    .hint_text(format!("{search_icon}  Buscar atajo"))
                    .margin(vec2(12.0, 10.0))
                    .desired_width(width)
                    .frame(false),
            );
        });
}

fn paint_execution(
    ui: &mut egui::Ui,
    rect: Rect,
    fg: Color32,
    muted: Color32,
    card: Color32,
    accent: Color32,
) {
    use crate::shortcuts::{Action, Binding, Chord, Editor};
    use egui_phosphor::regular as icons;

    let ctx = ui.ctx().clone();
    let mut state = crate::shortcuts::get(&ctx);
    let page_id = Id::new("execution-settings-page");
    let mut page = ctx.data(|d| d.get_temp::<usize>(page_id)).unwrap_or(0);
    let mut changed = false;
    ui.scope_builder(
        UiBuilder::new().max_rect(rect).id_salt("execution-ui"),
        |ui| {
            let mut visuals = if settings_is_dark(card) {
                egui::Visuals::dark()
            } else {
                egui::Visuals::light()
            };
            visuals.override_text_color = Some(fg);
            visuals.selection.bg_fill = accent;
            visuals.widgets.inactive.bg_fill = card;
            visuals.widgets.inactive.weak_bg_fill = card;
            visuals.widgets.inactive.rounding = Rounding::same(8.0);
            visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, settings_border(card));
            visuals.extreme_bg_color = card;
            *ui.visuals_mut() = visuals;
            ui.spacing_mut().interact_size.y = 34.0;
            ui.spacing_mut().button_padding = vec2(12.0, 8.0);
            ui.spacing_mut().item_spacing = vec2(10.0, 10.0);
            ui.set_clip_rect(rect.intersect(ui.clip_rect()));
            ui.set_width(rect.width().max(1.0));
            ui.horizontal(|ui| {
                if page != 0 && execution_icon(ui, icons::ARROW_LEFT, "Volver").clicked() {
                    page = 0;
                    state.editor = None;
                }
                ui.label(
                    egui::RichText::new(match page {
                        1 => "Atajos del teclado",
                        2 => "Servicios internos",
                        3 => "Rendimiento",
                        4 => "Inicio automatico",
                        5 => "Cache",
                        6 => "Procesos",
                        _ => "Ejecucion",
                    })
                    .size(25.0),
                );
            });
            ui.add_space(12.0);
            egui::ScrollArea::vertical()
                .id_salt("execution-content-scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width(ui.available_width().max(1.0));
                    match page {
                        0 => {
                            for (index, title, _glyph, detail) in [
                                (
                                    1,
                                    "Atajos del teclado",
                                    icons::KEYBOARD,
                                    "Combinaciones y acciones",
                                ),
                                (
                                    2,
                                    "Servicios internos",
                                    icons::GEAR,
                                    "Actualizaciones y entrada",
                                ),
                                (3, "Rendimiento", icons::PULSE, "Animacion y frecuencia"),
                                (
                                    4,
                                    "Inicio automatico",
                                    icons::PLAY,
                                    "Aplicaciones al abrir el escritorio",
                                ),
                                (5, "Cache", icons::DATABASE, "Miniaturas de ventanas"),
                                (6, "Procesos", icons::APP_WINDOW, "Aplicaciones detectadas"),
                            ] {
                                if paint_taskbar_navigation_row(
                                    ui, fg, muted, card, accent, title, detail, "", title,
                                ) {
                                    page = index;
                                }
                            }
                        }
                        1 => {
                            let narrow_toolbar = ui.available_width() < 560.0;
                            let mut add_shortcut = false;
                            if narrow_toolbar {
                                shortcut_search(
                                    ui,
                                    &mut state.filter,
                                    icons::MAGNIFYING_GLASS,
                                    ui.available_width(),
                                    card,
                                );
                                ui.add_space(8.0);
                                ui.horizontal_wrapped(|ui| {
                                    paint_shortcut_category(ui, &mut state.category);
                                    add_shortcut = shortcut_add_button(ui, icons::PLUS, accent);
                                });
                            } else {
                                ui.horizontal(|ui| {
                                    let controls_width = 268.0;
                                    shortcut_search(
                                        ui,
                                        &mut state.filter,
                                        icons::MAGNIFYING_GLASS,
                                        (ui.available_width() - controls_width).max(160.0),
                                        card,
                                    );
                                    paint_shortcut_category(ui, &mut state.category);
                                    add_shortcut = shortcut_add_button(ui, icons::PLUS, accent);
                                });
                            }
                            if add_shortcut {
                                let binding = Binding {
                                    id: state.bindings.iter().map(|b| b.id).max().unwrap_or(0) + 1,
                                    name: "Nuevo atajo".into(),
                                    chord: Chord::default(),
                                    action: Action::Settings,
                                    enabled: true,
                                    startup: false,
                                };
                                state.editor = Some(Editor {
                                    binding,
                                    combination: String::new(),
                                    recording: false,
                                    recorded: Chord::default(),
                                    error: None,
                                });
                            }
                            ui.add_space(10.0);
                            if state.editor.is_some() {
                                egui::Frame::none()
                                    .fill(card)
                                    .rounding(8.0)
                                    .inner_margin(18.0)
                                    .stroke(Stroke::new(1.0, settings_border(card)))
                                    .show(ui, |ui| {
                                        ui.set_width((ui.available_width()).max(1.0));
                                        let field = if ui.visuals().dark_mode {
                                            Color32::from_gray(48)
                                        } else {
                                            Color32::from_rgb(242, 245, 250)
                                        };
                                        ui.visuals_mut().extreme_bg_color = field;
                                        ui.visuals_mut().widgets.inactive.bg_fill = field;
                                        ui.visuals_mut().widgets.inactive.weak_bg_fill = field;
                                        ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::new(
                                            1.0,
                                            if ui.visuals().dark_mode {
                                                Color32::from_gray(90)
                                            } else {
                                                Color32::from_rgb(210, 217, 228)
                                            },
                                        );
                                        paint_shortcut_editor(ui, &mut state, &mut changed, accent);
                                    });
                                ui.add_space(12.0);
                            }
                            let mut shown = 0;
                            let mut edit = None;
                            let mut remove = None;
                            let mut enabling = None;
                            for binding in &mut state.bindings {
                                if !binding
                                    .name
                                    .to_lowercase()
                                    .contains(&state.filter.to_lowercase())
                                    && !binding
                                        .chord
                                        .label()
                                        .to_lowercase()
                                        .contains(&state.filter.to_lowercase())
                                {
                                    continue;
                                }
                                if state.category != "Todos"
                                    && state.category != binding.action.category()
                                {
                                    continue;
                                }
                                ui.push_id(binding.id, |ui| {
                                    shown += 1;
                                    let narrow = ui.available_width() < 430.0;
                                    let (row, _) = ui.allocate_exact_size(
                                        vec2(
                                            ui.available_width(),
                                            if narrow { 94.0 } else { 64.0 },
                                        ),
                                        Sense::hover(),
                                    );
                                    ui.painter().rect_filled(row, Rounding::same(8.0), card);
                                    paint_shortcut_action_icon(
                                        ui,
                                        row.left_top()
                                            + vec2(28.0, if narrow { 28.0 } else { 32.0 }),
                                        &binding.action,
                                        accent,
                                    );
                                    let label_rect = Rect::from_min_max(
                                        row.min + vec2(54.0, 8.0),
                                        row.max
                                            - if narrow {
                                                vec2(12.0, 48.0)
                                            } else {
                                                vec2(146.0, 8.0)
                                            },
                                    );
                                    let p = ui
                                        .painter()
                                        .with_clip_rect(label_rect.intersect(ui.clip_rect()));
                                    for (text, size, color, y) in [
                                        (binding.name.clone(), 14.0, fg, label_rect.top() + 3.0),
                                        (
                                            binding.chord.label(),
                                            11.5,
                                            muted,
                                            label_rect.bottom() - 17.0,
                                        ),
                                    ] {
                                        let mut job = egui::text::LayoutJob::simple_singleline(
                                            text,
                                            FontId::proportional(size),
                                            color,
                                        );
                                        job.wrap.max_width = label_rect.width();
                                        job.wrap.max_rows = 1;
                                        job.wrap.break_anywhere = true;
                                        let galley = ui.fonts(|fonts| fonts.layout_job(job));
                                        p.galley(pos2(label_rect.left(), y), galley, color);
                                    }
                                    let controls = Rect::from_min_size(
                                        pos2(
                                            row.right() - 140.0,
                                            if narrow {
                                                row.bottom() - 40.0
                                            } else {
                                                row.center().y - 17.0
                                            },
                                        ),
                                        vec2(132.0, 34.0),
                                    );
                                    ui.scope_builder(UiBuilder::new().max_rect(controls), |ui| {
                                        ui.horizontal(|ui| {
                                            if execution_switch(ui, &mut binding.enabled, accent)
                                                .changed()
                                            {
                                                changed = true;
                                                if binding.enabled {
                                                    enabling = Some(binding.clone());
                                                }
                                            }
                                            if execution_icon(ui, icons::PENCIL_SIMPLE, "Editar")
                                                .clicked()
                                            {
                                                edit = Some(binding.clone());
                                            }
                                            if execution_icon(ui, icons::TRASH, "Eliminar atajo")
                                                .clicked()
                                            {
                                                remove = Some(binding.id);
                                            }
                                        });
                                    });
                                });
                            }
                            if shown == 0 {
                                ui.add_space(20.0);
                                ui.label(
                                    egui::RichText::new("No hay atajos que coincidan").color(muted),
                                );
                            }
                            if let Some(binding) = edit {
                                state.editor = Some(Editor {
                                    combination: binding.chord.label(),
                                    binding,
                                    recording: false,
                                    recorded: Chord::default(),
                                    error: None,
                                });
                            }
                            if let Some(id) = remove {
                                state.bindings.retain(|b| b.id != id);
                                changed = true;
                            }
                            if let Some(binding) = enabling {
                                if let Err(error) = state.validate(&binding) {
                                    if let Some(b) =
                                        state.bindings.iter_mut().find(|b| b.id == binding.id)
                                    {
                                        b.enabled = false;
                                    }
                                    changed = false;
                                    state.status = Some(error);
                                }
                            }
                            ui.add_space(12.0);
                            egui::Frame::none()
                                .fill(card)
                                .rounding(8.0)
                                .inner_margin(14.0)
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    let id = ui.id().with("confirm-reset-shortcuts");
                                    let mut confirm = ui.ctx().data(|d| d.get_temp::<bool>(id).unwrap_or(false));
                                    ui.horizontal(|ui| {
                                        ui.label(egui::RichText::new("Atajos predeterminados").color(fg));
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            if execution_icon(ui, icons::ARROW_COUNTER_CLOCKWISE, "Restablecer atajos").clicked() { confirm = !confirm; }
                                        });
                                    });
                                    if confirm {
                                        ui.label(egui::RichText::new("Se reemplazaran tus combinaciones y atajos personalizados.").color(muted));
                                        ui.horizontal(|ui| {
                                        if ui.button("Restablecer").clicked() {
                                            state.bindings =
                                                crate::shortcuts::ShortcutState::default().bindings;
                                            state.editor = None;
                                            changed = true;
                                            confirm = false;
                                        }
                                        if ui.button("Cancelar").clicked() { confirm = false; }
                                    });
                                    }
                                    ui.ctx().data_mut(|d| d.insert_temp(id, confirm));
                                });
                        }
                        2 => {
                            changed |= execution_toggle_row(
                                ui,
                                "Actualizar estado del sistema",
                                "Redes, bateria y procesos",
                                &mut state.preferences.polling,
                                fg,
                                muted,
                                card,
                                accent,
                            );
                            changed |= execution_toggle_row(
                                ui,
                                "Servicio de atajos",
                                "Combinaciones personalizadas",
                                &mut state.preferences.shortcuts_enabled,
                                fg,
                                muted,
                                card,
                                accent,
                            );
                            ui.separator();
                            ui.label("MBS: activo");
                            ui.label("Motor de ventanas: activo");
                            if let Some(last) = &state.last_action {
                                ui.label(format!("Ultima accion: {last}"));
                            }
                        }
                        3 => {
                            changed |= execution_toggle_row(
                                ui,
                                "Animaciones",
                                "Transiciones de MBS",
                                &mut state.preferences.animations,
                                fg,
                                muted,
                                card,
                                accent,
                            );
                            changed |= ui
                                .add(
                                    egui::Slider::new(&mut state.preferences.speed, 0.5..=2.5)
                                        .text("Velocidad")
                                        .suffix("x"),
                                )
                                .changed();
                            changed |= ui
                                .add(
                                    egui::Slider::new(&mut state.preferences.fps, 30..=144)
                                        .text("Limite de FPS"),
                                )
                                .changed();
                            ui.separator();
                            let dt = ui.input(|i| i.stable_dt).max(0.001);
                            ui.label(format!("Fotograma: {:.1} ms", dt * 1000.0));
                        }
                        4 => {
                            changed |= execution_toggle_row(
                                ui,
                                "Inicio automatico",
                                "Aplicaciones al abrir el escritorio",
                                &mut state.preferences.startup,
                                fg,
                                muted,
                                card,
                                accent,
                            );
                            ui.separator();
                            for binding in &mut state.bindings {
                                if matches!(
                                    binding.action,
                                    Action::Launch(_) | Action::Settings | Action::Explorer
                                ) {
                                    changed |= execution_toggle_row(
                                        ui,
                                        &binding.name,
                                        "",
                                        &mut binding.startup,
                                        fg,
                                        muted,
                                        card,
                                        accent,
                                    );
                                }
                            }
                            if ui
                                .button(format!("{} Agregar aplicacion", icons::PLUS))
                                .clicked()
                            {
                                page = 1;
                                let binding = Binding {
                                    id: state.bindings.iter().map(|b| b.id).max().unwrap_or(0) + 1,
                                    name: "Aplicacion".into(),
                                    chord: Chord::default(),
                                    action: Action::Launch(Default::default()),
                                    enabled: true,
                                    startup: true,
                                };
                                state.editor = Some(Editor {
                                    binding,
                                    combination: String::new(),
                                    recording: false,
                                    recorded: Chord::default(),
                                    error: None,
                                });
                            }
                        }
                        5 => {
                            if ui
                                .button(format!("{} Limpiar miniaturas", icons::TRASH))
                                .clicked()
                            {
                                state.clear_cache = true;
                            }
                            ui.label(
                                egui::RichText::new("Vistas previas guardadas en memoria")
                                    .color(muted),
                            );
                        }
                        6 => {
                            let processes = ctx
                                .data(|d| {
                                    d.get_temp::<Vec<(String, usize)>>(Id::new(
                                        "execution-process-list",
                                    ))
                                })
                                .unwrap_or_default();
                            if processes.is_empty() {
                                ui.label("No hay aplicaciones detectadas.");
                            }
                            for (name, count) in processes {
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(name);
                                    ui.label(format!("{count} procesos"));
                                });
                                ui.separator();
                            }
                        }
                        _ => {}
                    }
                    if let Some(message) = &state.status {
                        ui.add_space(12.0);
                        ui.label(message);
                    }
                });
        },
    );
    if changed {
        state.save();
    }
    ctx.data_mut(|d| d.insert_temp(page_id, page));
    crate::shortcuts::put(&ctx, state);
}

fn paint_shortcut_editor(
    ui: &mut egui::Ui,
    state: &mut crate::shortcuts::ShortcutState,
    changed: &mut bool,
    accent: Color32,
) {
    use crate::shortcuts::{Action, Chord};
    use egui_phosphor::regular as icons;
    let mut editor = state.editor.take().unwrap();
    let mut save = false;
    let mut cancel = false;
    ui.spacing_mut().item_spacing.y = 8.0;
    ui.label(egui::RichText::new("Editar atajo").size(18.0));
    ui.label("Nombre");
    ui.add(
        egui::TextEdit::singleline(&mut editor.binding.name)
            .hint_text("Nombre")
            .margin(vec2(12.0, 10.0))
            .desired_width(f32::INFINITY),
    );
    let selected = match &editor.binding.action {
        Action::Launch(_) => "Abrir programa externo".to_owned(),
        action => Action::catalog()
            .into_iter()
            .find(|(a, _, _)| a == action)
            .unwrap()
            .1
            .to_owned(),
    };
    ui.label("Accion");
    egui::ComboBox::from_id_salt("shortcut-action")
        .width(ui.available_width().min(420.0))
        .selected_text(selected)
        .show_ui(ui, |ui| {
            for (action, label, _) in Action::catalog() {
                ui.selectable_value(&mut editor.binding.action, action, label);
            }
            if ui
                .selectable_label(
                    matches!(editor.binding.action, Action::Launch(_)),
                    "Abrir programa externo",
                )
                .clicked()
            {
                editor.binding.action = Action::Launch(Default::default());
            }
        });
    if let Action::Launch(path) = &mut editor.binding.action {
        ui.horizontal_wrapped(|ui| {
            if ui
                .button(format!("{} Elegir programa", icons::FOLDER_OPEN))
                .clicked()
            {
                if let Some(selected) = rfd::FileDialog::new()
                    .add_filter("Aplicaciones", &["exe", "lnk", "url"])
                    .pick_file()
                {
                    *path = selected;
                }
            }
            ui.label(path.display().to_string());
        });
    }
    ui.label("Combinacion de teclas");
    ui.horizontal_wrapped(|ui| {
        ui.add_enabled(
            !editor.recording,
            egui::TextEdit::singleline(&mut editor.combination)
                .desired_width(220.0)
                .margin(vec2(12.0, 10.0))
                .hint_text("Combinacion"),
        );
        if ui
            .button(if editor.recording {
                "Terminar captura"
            } else {
                "Capturar teclas"
            })
            .clicked()
        {
            editor.recording = !editor.recording;
            if editor.recording {
                editor.recorded = Chord::default();
            }
        }
    });
    if matches!(
        editor.binding.action,
        Action::Settings | Action::Explorer | Action::Launch(_)
    ) {
        ui.horizontal_wrapped(|ui| {
            execution_switch(ui, &mut editor.binding.startup, accent);
            ui.label("Abrir al iniciar el escritorio");
        });
    } else {
        editor.binding.startup = false;
    }
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        save = ui
            .add_enabled(
                !editor.recording,
                egui::Button::new(
                    egui::RichText::new(format!("{} Guardar", icons::CHECK)).color(Color32::WHITE),
                )
                .fill(accent),
            )
            .clicked();
        cancel = ui.button("Cancelar").clicked();
    });
    if save {
        match Chord::parse(&editor.combination).and_then(|chord| {
            editor.binding.chord = chord;
            state.validate(&editor.binding)
        }) {
            Ok(()) => {
                if let Some(binding) = state
                    .bindings
                    .iter_mut()
                    .find(|b| b.id == editor.binding.id)
                {
                    *binding = editor.binding.clone();
                } else {
                    state.bindings.push(editor.binding.clone());
                }
                *changed = true;
                return;
            }
            Err(error) => editor.error = Some(error),
        }
    }
    if let Some(error) = &editor.error {
        ui.colored_label(egui::Color32::from_rgb(205, 72, 70), error);
    }
    if !cancel {
        state.editor = Some(editor);
    }
}

#[cfg(test)]
mod execution_tests {
    use super::*;

    #[test]
    fn settings_pages_render_in_narrow_tiles_in_both_themes() {
        for dark in [false, true] {
            for page in 0..=6 {
                let ctx = Context::default();
                ctx.data_mut(|d| d.insert_temp(Id::new("execution-settings-page"), page));
                let mut state = SettingsWindowState::default();
                state.selected = 6;
                let input = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(360.0, 300.0))),
                    ..Default::default()
                };
                let result = ctx.run(input, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        paint_content(
                            ui,
                            Rect::from_min_size(pos2(64.0, 52.0), vec2(280.0, 236.0)),
                            &mut state,
                            if dark { Color32::WHITE } else { Color32::BLACK },
                            Color32::GRAY,
                            if dark {
                                Color32::from_gray(36)
                            } else {
                                Color32::WHITE
                            },
                            &SettingsPreview::default(),
                            Color32::BLUE,
                        );
                    });
                });
                assert!(!result.shapes.is_empty());
            }
        }
    }
}
