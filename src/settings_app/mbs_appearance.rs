#[derive(Clone, Default)]
struct MbsAppearanceEditor {
    error: Option<String>,
}

fn paint_mbs_customization_detail(
    ui: &mut egui::Ui,
    inner: Rect,
    fg: Color32,
    _muted: Color32,
    card_bg: Color32,
    active_panel: &mut Option<usize>,
    accent: Color32,
    preview: &SettingsPreview,
) {
    use crate::mbs::{MbsAppearance, MbsStyle};
    use egui_phosphor::regular as icons;

    // This form owns its secondary ink: Native's translucent app captions are
    // too faint for small control descriptions on a light surface.
    let muted = if settings_is_dark(card_bg) {
        Color32::from_rgb(223, 232, 245)
    } else {
        Color32::from_rgb(45, 58, 78)
    };

    // Read the compositor each frame, including while a slider is dragged.
    let mut value = crate::mbs::appearance(ui.ctx());
    let editor_id = ui.id().with("mbs-appearance-editor");
    let mut editor = ui.ctx().data_mut(|data| {
        data.get_temp::<MbsAppearanceEditor>(editor_id)
            .unwrap_or_default()
    });
    let back = Rect::from_min_size(inner.min, vec2(32.0, 36.0));
    let response = ui.interact(back, ui.id().with("mbs-back"), Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Volver a Personalización")
    });
    mbs_button_surface(ui, back, &response, card_bg, accent);
    phosphor_icon(ui.painter(), back.center(), icons::ARROW_LEFT, 18.0, fg);
    if response.clicked() {
        *active_panel = None;
        return;
    }
    ui.painter().text(
        inner.min + vec2(44.0, 0.0),
        Align2::LEFT_TOP,
        "MBS",
        FontId::proportional(25.0),
        fg,
    );
    let subtitle = ui.painter().layout(
        "Apariencia y distribución de ventanas".into(),
        FontId::proportional(12.0),
        muted,
        (inner.width() - 44.0).max(1.0),
    );
    let header_height = 34.0 + subtitle.size().y;
    ui.painter()
        .galley(inner.min + vec2(44.0, 34.0), subtitle, muted);
    let body = Rect::from_min_max(inner.min + vec2(0.0, header_height + 20.0), inner.max);
    let mut commit = false;
    let mut adjusting = false;
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(body)
            .id_salt("mbs-appearance-controls"),
        |ui| {
            // Style controls locally; all other Settings pages keep their own theme.
            *ui.visuals_mut() = if settings_is_dark(card_bg) {
                egui::Visuals::dark()
            } else {
                egui::Visuals::light()
            };
            let visuals = ui.visuals_mut();
            visuals.override_text_color = Some(fg);
            visuals.selection.bg_fill = accent;
            visuals.selection.stroke = Stroke::new(1.0, readable_on(accent));
            visuals.widgets.inactive.bg_fill = crate::mbs::surface_color(
                value,
                settings_surface(
                    card_bg,
                    Color32::from_rgb(215, 216, 219),
                    Color32::from_rgb(83, 85, 91),
                ),
                crate::mbs::MaterialSurface::Control,
            );
            visuals.widgets.hovered.fg_stroke = Stroke::new(1.5, fg);
            visuals.widgets.active.fg_stroke = Stroke::new(1.5, fg);
            visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, mbs_panel_border(card_bg));
            visuals.widgets.hovered.bg_stroke = Stroke::new(1.5, accent);
            visuals.widgets.active.bg_stroke = Stroke::new(1.5, accent);
            visuals.widgets.inactive.rounding = Rounding::same(8.0);
            visuals.widgets.hovered.rounding = Rounding::same(8.0);
            visuals.widgets.active.rounding = Rounding::same(8.0);
            settings_material_widgets(ui, card_bg);
            ui.style_mut()
                .text_styles
                .insert(egui::TextStyle::Body, FontId::proportional(13.0));
            ui.style_mut()
                .text_styles
                .insert(egui::TextStyle::Button, FontId::proportional(13.0));
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            ui.spacing_mut().interact_size.y = 32.0;
            ui.spacing_mut().scroll.floating = false;
            ui.spacing_mut().scroll.bar_width = 6.0;
            let scroll = egui::ScrollArea::vertical();
            #[cfg(debug_assertions)]
            let scroll = if std::env::args().any(|arg| arg == "--mbs-review-bottom")
                && !ui.ctx().data_mut(|data| {
                    let id = Id::new("mbs-review-bottom-positioned");
                    let positioned = data.get_temp::<bool>(id).unwrap_or(false);
                    data.insert_temp(id, true);
                    positioned
                })
            {
                scroll.vertical_scroll_offset(10000.0)
            } else {
                scroll
            };
            scroll
                .id_salt("mbs-appearance-scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let width = ui.available_width();
                    ui.set_min_width(width);
                    ui.label(
                        egui::RichText::new("Acabado de las ventanas")
                            .size(13.0)
                            .color(fg)
                            .strong(),
                    );
                    let (chooser, _) = ui.allocate_exact_size(vec2(width, 38.0), Sense::hover());
                    let segment_width = (chooser.width() - 8.0) * 0.5;
                    for (index, style, title, glyph, id) in [
                        (
                            0,
                            MbsStyle::Native,
                            "Nativo",
                            icons::SQUARE,
                            "mbs-style-native",
                        ),
                        (1, MbsStyle::Glass, "Glass", icons::DROP, "mbs-style-glass"),
                    ] {
                        let rect = Rect::from_min_size(
                            chooser.min + vec2(index as f32 * (segment_width + 8.0), 0.0),
                            vec2(segment_width, chooser.height()),
                        );
                        let response = ui.interact(rect, ui.id().with(id), Sense::click());
                        let selected = value.style == style;
                        response.widget_info(|| {
                            egui::WidgetInfo::selected(
                                egui::WidgetType::RadioButton,
                                true,
                                selected,
                                title,
                            )
                        });
                        let fill = if selected {
                            settings_surface(
                                card_bg,
                                Color32::from_rgb(234, 237, 243),
                                Color32::from_rgb(50, 53, 62),
                            )
                        } else {
                            card_bg
                        };
                        settings_rect(
                            ui,
                            rect,
                            Rounding::same(8.0),
                            fill,
                            if selected {
                                crate::mbs::MaterialSurface::Hover
                            } else {
                                crate::mbs::MaterialSurface::Control
                            },
                        );
                        ui.painter().rect_stroke(
                            rect,
                            Rounding::same(8.0),
                            Stroke::new(
                                if selected { 1.5 } else { 1.0 },
                                if selected {
                                    accent
                                } else {
                                    mbs_panel_border(card_bg)
                                },
                            ),
                        );
                        mbs_button_surface(ui, rect, &response, card_bg, accent);
                        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
                        phosphor_icon(
                            &painter,
                            rect.left_center() + vec2(17.0, 0.0),
                            glyph,
                            16.0,
                            fg,
                        );
                        painter.text(
                            rect.left_center() + vec2(31.0, 0.0),
                            Align2::LEFT_CENTER,
                            title,
                            FontId::proportional(13.0),
                            fg,
                        );
                        if selected && rect.width() > 100.0 {
                            phosphor_icon(
                                &painter,
                                rect.right_center() - vec2(15.0, 0.0),
                                icons::CHECK,
                                14.0,
                                accent,
                            );
                        }
                        if response.clicked() {
                            value.style = style;
                            crate::mbs::preview_appearance(ui.ctx(), value);
                            commit = true;
                        }
                    }
                    ui.label(
                        egui::RichText::new(if value.style == MbsStyle::Glass {
                            "Glass con el fondo del escritorio difuminado."
                        } else {
                            "Superficies sólidas con el aspecto original."
                        })
                        .size(12.0)
                        .color(muted),
                    );
                    ui.add_space(4.0);
                    let preview_height = (width * 0.42).clamp(128.0, 176.0);
                    let (preview_rect, response) =
                        ui.allocate_exact_size(vec2(width, preview_height), Sense::hover());
                    response.widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::WidgetType::Label,
                            true,
                            "Vista previa del mosaico con cuatro ventanas",
                        )
                    });
                    paint_mbs_layout_preview(ui, preview_rect, value, card_bg, accent, preview);
                    ui.label(
                        egui::RichText::new("Vista previa · los cambios se aplican al instante")
                            .size(11.0)
                            .color(muted),
                    );
                    ui.add_space(12.0);
                    ui.label(
                        egui::RichText::new("Distribución y relieve")
                            .size(13.0)
                            .color(fg)
                            .strong(),
                    );
                    for (id, label, help, field, range, suffix) in [
                        (
                            "mbs-gap",
                            "Separación del mosaico",
                            "Espacio entre ventanas.",
                            &mut value.gap,
                            0.0..=20.0,
                            " px",
                        ),
                        (
                            "mbs-radius",
                            "Esquinas",
                            "Radio de las ventanas.",
                            &mut value.radius,
                            0.0..=20.0,
                            " px",
                        ),
                        (
                            "mbs-depth",
                            "Profundidad",
                            "Intensidad de las sombras.",
                            &mut value.depth,
                            0.0..=100.0,
                            "%",
                        ),
                        (
                            "mbs-opacity",
                            "Opacidad de Glass",
                            "Más opacidad, menos fondo visible.",
                            &mut value.opacity,
                            70.0..=98.0,
                            "%",
                        ),
                    ] {
                        if id == "mbs-opacity" && value.style != MbsStyle::Glass {
                            continue;
                        }
                        let response = paint_settings_slider_row(
                            ui, fg, muted, card_bg, accent, label, help, suffix, range, field, id,
                            true,
                        );
                        adjusting |= response.dragged();
                        commit |=
                            response.drag_stopped() || (response.changed() && !response.dragged());
                    }
                    if value != crate::mbs::appearance(ui.ctx()) {
                        crate::mbs::preview_appearance(ui.ctx(), value);
                    }
                    mbs_fullscreen_row(ui, fg, muted, card_bg, accent);
                    ui.add_space(12.0);
                    let (footer, _) = ui.allocate_exact_size(vec2(width, 36.0), Sense::hover());
                    let reset = Rect::from_min_size(footer.min, vec2(158.0_f32.min(width), 36.0));
                    let response = ui.interact(reset, ui.id().with("mbs-reset"), Sense::click());
                    response.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Restablecer MBS")
                    });
                    settings_rect(
                        ui,
                        reset,
                        Rounding::same(8.0),
                        card_bg,
                        crate::mbs::MaterialSurface::Control,
                    );
                    ui.painter().rect_stroke(
                        reset,
                        Rounding::same(8.0),
                        Stroke::new(1.0, mbs_panel_border(card_bg)),
                    );
                    mbs_button_surface(ui, reset, &response, card_bg, accent);
                    phosphor_icon(
                        ui.painter(),
                        reset.left_center() + vec2(17.0, 0.0),
                        icons::ARROW_COUNTER_CLOCKWISE,
                        15.0,
                        fg,
                    );
                    ui.painter().text(
                        reset.left_center() + vec2(31.0, 0.0),
                        Align2::LEFT_CENTER,
                        "Restablecer MBS",
                        FontId::proportional(12.0),
                        fg,
                    );
                    if response.clicked() {
                        value = MbsAppearance::default();
                        crate::mbs::preview_appearance(ui.ctx(), value);
                        commit = true;
                    }
                    // Persist before rendering feedback, including failures and retries.
                    if commit {
                        editor.error = crate::mbs::set_appearance(ui.ctx(), value).err();
                    }
                    if let Some(error) = &editor.error {
                        ui.add_space(4.0);
                        let error_color = settings_surface(
                            card_bg,
                            Color32::from_rgb(161, 39, 48),
                            Color32::from_rgb(255, 160, 166),
                        );
                        ui.label(
                            egui::RichText::new("Aplicado. No se pudo guardar.")
                                .size(12.0)
                                .color(error_color),
                        );
                        ui.label(egui::RichText::new(error).size(11.0).color(muted));
                        let (retry, response) =
                            ui.allocate_exact_size(vec2(104.0, 32.0), Sense::click());
                        response.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Reintentar")
                        });
                        settings_rect(
                            ui,
                            retry,
                            Rounding::same(8.0),
                            card_bg,
                            crate::mbs::MaterialSurface::Control,
                        );
                        mbs_button_surface(ui, retry, &response, card_bg, accent);
                        ui.painter().rect_stroke(
                            retry,
                            Rounding::same(8.0),
                            Stroke::new(1.0, mbs_panel_border(card_bg)),
                        );
                        ui.painter().text(
                            retry.center(),
                            Align2::CENTER_CENTER,
                            "Reintentar",
                            FontId::proportional(13.0),
                            fg,
                        );
                        if response.clicked() {
                            editor.error = crate::mbs::set_appearance(ui.ctx(), value).err();
                        }
                    } else {
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            let (icon, _) =
                                ui.allocate_exact_size(vec2(14.0, 18.0), Sense::hover());
                            phosphor_icon(
                                ui.painter(),
                                icon.center(),
                                if adjusting {
                                    icons::SLIDERS_HORIZONTAL
                                } else {
                                    icons::CHECK_CIRCLE
                                },
                                14.0,
                                muted,
                            );
                            ui.label(
                                egui::RichText::new(if adjusting {
                                    "Ajustando…"
                                } else {
                                    "Cambios aplicados"
                                })
                                .size(12.0)
                                .color(muted),
                            );
                        });
                    }
                    ui.add_space(12.0);
                });
        },
    );
    ui.ctx()
        .data_mut(|data| data.insert_temp(editor_id, editor));
}

fn mbs_button_surface(
    ui: &egui::Ui,
    rect: Rect,
    response: &egui::Response,
    card_bg: Color32,
    accent: Color32,
) {
    if response.hovered() || response.is_pointer_button_down_on() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        let original = if crate::mbs::appearance(ui.ctx()).style == crate::mbs::MbsStyle::Glass {
            card_bg
        } else if response.is_pointer_button_down_on() {
            Color32::from_black_alpha(22)
        } else {
            settings_surface(
                card_bg,
                Color32::from_black_alpha(10),
                Color32::from_white_alpha(14),
            )
        };
        settings_rect(
            ui,
            rect.shrink(2.0),
            Rounding::same(6.0),
            original,
            crate::mbs::MaterialSurface::Hover,
        );
    }
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect.shrink(2.0),
            Rounding::same(6.0),
            Stroke::new(2.0, accent),
        );
    }
}

fn mbs_panel_border(card_bg: Color32) -> Color32 {
    if settings_is_dark(card_bg) {
        Color32::from_rgb(124, 143, 169)
    } else {
        Color32::from_rgb(113, 132, 157)
    }
}

fn mbs_fullscreen_row(
    ui: &mut egui::Ui,
    fg: Color32,
    muted: Color32,
    card_bg: Color32,
    accent: Color32,
) {
    let current = ui.input(|input| input.viewport().fullscreen.unwrap_or(false));
    let mut fullscreen = current;
    paint_taskbar_toggle_row(
        ui,
        fg,
        muted,
        card_bg,
        accent,
        "Pantalla completa",
        "F11 para entrar o salir",
        &mut fullscreen,
        "mbs-fullscreen",
    );
    if fullscreen != current {
        ui.ctx()
            .send_viewport_cmd(egui::ViewportCommand::Fullscreen(fullscreen));
    }
}

fn paint_mbs_layout_preview(
    ui: &mut egui::Ui,
    rect: Rect,
    appearance: crate::mbs::MbsAppearance,
    card_bg: Color32,
    accent: Color32,
    preview: &SettingsPreview,
) {
    let dark = settings_is_dark(card_bg);
    ui.painter().rect_filled(
        rect,
        Rounding::same(10.0),
        settings_surface(card_bg, Color32::from_gray(226), Color32::from_gray(24)),
    );
    let screen = rect.shrink(5.0);
    if let Some(texture) = &preview.wallpaper {
        ui.painter().image(
            texture.id(),
            screen,
            wallpaper_cover_uv(texture, screen),
            Color32::WHITE,
        );
    } else {
        paint_preview_wallpaper(ui, screen);
    }
    let work = screen.shrink2(vec2(10.0, 9.0));
    // The same four-cell presentation as the compositor, scaled to this viewport.
    let gap = appearance.gap * 0.4;
    for index in 0..4 {
        let column = index % 2;
        let row = index / 2;
        let cell = Rect::from_min_max(
            pos2(
                work.left() + column as f32 * work.width() * 0.5,
                work.top() + row as f32 * work.height() * 0.5,
            ),
            pos2(
                work.left() + (column + 1) as f32 * work.width() * 0.5,
                work.top() + (row + 1) as f32 * work.height() * 0.5,
            ),
        );
        paint_mbs_preview_window(ui, cell.shrink(gap * 0.5), appearance, dark, accent, index);
    }
}

fn paint_mbs_preview_window(
    ui: &egui::Ui,
    rect: Rect,
    appearance: crate::mbs::MbsAppearance,
    dark: bool,
    accent: Color32,
    index: usize,
) {
    use crate::mbs::{surface_color, MaterialSurface};
    use egui_phosphor::regular as icons;
    let settings = index == 0 || index == 3;
    let base = if dark {
        Color32::from_gray(33)
    } else {
        Color32::from_gray(242)
    };
    let fg = if dark {
        Color32::from_gray(235)
    } else {
        Color32::from_gray(39)
    };
    let muted = if dark {
        Color32::from_gray(188)
    } else {
        Color32::from_gray(91)
    };
    let surface = surface_color(appearance, base, MaterialSurface::Shell);
    let sidebar = surface_color(
        appearance,
        if dark {
            Color32::from_gray(38)
        } else {
            Color32::from_gray(232)
        },
        MaterialSurface::Sidebar,
    );
    let content = surface_color(
        appearance,
        if dark {
            Color32::from_gray(39)
        } else {
            Color32::from_gray(250)
        },
        MaterialSurface::Content,
    );
    let rounding = Rounding::same((appearance.radius * 0.4).min(rect.height() * 0.15));
    let painter = ui
        .painter()
        .with_clip_rect(rect.expand(8.0).intersect(ui.clip_rect()));
    painter.add(
        egui::epaint::Shadow {
            offset: vec2(0.0, 2.0),
            blur: 5.0 + appearance.depth * 0.04,
            spread: 0.0,
            color: Color32::from_black_alpha((appearance.depth * 0.55) as u8),
        }
        .as_shape(rect, rounding),
    );
    painter.rect_filled(rect, rounding, surface);
    let painter = painter.with_clip_rect(rect.shrink(1.0).intersect(ui.clip_rect()));
    let font = if rect.width() < 120.0 { 8.0 } else { 9.0 };
    let title_height = 19.0;
    phosphor_icon(
        &painter,
        rect.min + vec2(10.0, 10.0),
        if settings {
            icons::GEAR_SIX
        } else {
            icons::FOLDER
        },
        10.0,
        if settings {
            accent
        } else {
            Color32::from_rgb(189, 135, 40)
        },
    );
    let title_clip = Rect::from_min_max(
        rect.min,
        pos2(rect.right() - 52.0, rect.top() + title_height),
    );
    painter
        .with_clip_rect(title_clip.intersect(ui.clip_rect()))
        .text(
            rect.min + vec2(19.0, 10.0),
            Align2::LEFT_CENTER,
            if settings { "Ajustes" } else { "Explorador" },
            FontId::proportional(font),
            fg,
        );
    crate::mbs::paint_window_controls_preview(
        &painter,
        Rect::from_center_size(
            pos2(rect.right() - 26.0, rect.top() + 10.0),
            vec2(46.0, 12.0),
        ),
        dark,
        fg,
    );
    let body = Rect::from_min_max(
        rect.min + vec2(2.0, title_height),
        rect.max - vec2(2.0, 2.0),
    );
    painter.rect_filled(
        body,
        Rounding {
            nw: 0.0,
            ne: 0.0,
            sw: rounding.sw,
            se: rounding.se,
        },
        content,
    );
    let side_width = if rect.width() > 150.0 { 48.0 } else { 23.0 };
    let side = Rect::from_min_max(body.min, pos2(body.left() + side_width, body.bottom()));
    painter.rect_filled(
        side,
        Rounding {
            nw: 0.0,
            ne: 0.0,
            sw: rounding.sw,
            se: 0.0,
        },
        sidebar,
    );
    for (i, glyph) in [
        icons::HOUSE,
        if settings {
            icons::PALETTE
        } else {
            icons::DOWNLOAD_SIMPLE
        },
        if settings {
            icons::MONITOR
        } else {
            icons::FOLDER
        },
    ]
    .iter()
    .enumerate()
    {
        let y = side.top() + 10.0 + i as f32 * 15.0;
        phosphor_icon(
            &painter,
            pos2(side.left() + 10.0, y),
            glyph,
            9.0,
            if i == 1 { accent } else { muted },
        );
        if side_width > 30.0 {
            painter.with_clip_rect(side.intersect(ui.clip_rect())).text(
                pos2(side.left() + 19.0, y),
                Align2::LEFT_CENTER,
                if settings {
                    ["Inicio", "Colores", "MBS"][i]
                } else {
                    ["Inicio", "Descargas", "Este equipo"][i]
                },
                FontId::proportional(7.0),
                muted,
            );
        }
    }
    let main = Rect::from_min_max(
        pos2(side.right() + 6.0, body.top() + 5.0),
        body.max - vec2(5.0, 2.0),
    );
    let painter = painter.with_clip_rect(main.intersect(ui.clip_rect()));
    painter.text(
        main.min,
        Align2::LEFT_TOP,
        if settings {
            "Personalización"
        } else if index == 1 {
            "Este equipo"
        } else {
            "Acceso rápido"
        },
        FontId::proportional(font),
        fg,
    );
    for (i, (glyph, name)) in if settings {
        [
            (icons::IMAGE, "Fondo"),
            (icons::PALETTE, "Colores"),
            (icons::MONITOR, "MBS"),
        ]
    } else {
        [
            (icons::DESKTOP, "Escritorio"),
            (icons::FILE_TEXT, "Documentos"),
            (icons::DOWNLOAD_SIMPLE, "Descargas"),
        ]
    }
    .into_iter()
    .enumerate()
    {
        let y = main.top() + 20.0 + i as f32 * 15.0;
        let item = Rect::from_min_size(pos2(main.left(), y - 6.0), vec2(main.width(), 13.0));
        if settings && i == 2 {
            painter.rect_filled(
                item,
                Rounding::same(3.0),
                surface_color(
                    appearance,
                    if dark {
                        Color32::from_gray(58)
                    } else {
                        Color32::from_gray(235)
                    },
                    MaterialSurface::Control,
                ),
            );
        }
        phosphor_icon(
            &painter,
            pos2(main.left() + 5.0, y),
            glyph,
            9.0,
            if settings {
                accent
            } else {
                Color32::from_rgb(189, 135, 40)
            },
        );
        painter.text(
            pos2(main.left() + 14.0, y),
            Align2::LEFT_CENTER,
            name,
            FontId::proportional(font),
            fg,
        );
    }
}
