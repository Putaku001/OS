fn settings_is_dark(card_bg: Color32) -> bool {
    let card_bg = card_bg.to_opaque();
    u16::from(card_bg.r()) + u16::from(card_bg.g()) + u16::from(card_bg.b()) < 384
}

fn settings_surface(card_bg: Color32, light: Color32, dark: Color32) -> Color32 {
    if settings_is_dark(card_bg) {
        dark
    } else {
        light
    }
}

fn settings_border(card_bg: Color32) -> Color32 {
    settings_surface(
        card_bg,
        Color32::from_rgb(208, 212, 220),
        Color32::from_rgba_unmultiplied(224, 228, 236, 42),
    )
}

fn readable_on(color: Color32) -> Color32 {
    let luminance =
        u32::from(color.r()) * 299 + u32::from(color.g()) * 587 + u32::from(color.b()) * 114;
    if luminance > 165_000 {
        Color32::from_rgb(24, 25, 28)
    } else {
        Color32::WHITE
    }
}

fn paint_card(ui: &mut egui::Ui, rect: Rect, fill: Color32) {
    settings_rect(
        ui,
        rect,
        Rounding::same(14.0),
        fill,
        crate::mbs::MaterialSurface::Control,
    );
    ui.painter().rect_stroke(
        rect,
        Rounding::same(14.0),
        Stroke::new(
            1.0,
            crate::mbs::material_border(
                crate::mbs::appearance(ui.ctx()),
                settings_border(fill),
                settings_is_dark(fill),
            ),
        ),
    );
}

fn settings_surface_shape(
    ui: &egui::Ui,
    rect: Rect,
    rounding: Rounding,
    original: Color32,
    role: crate::mbs::MaterialSurface,
) -> egui::Shape {
    crate::mbs::material_surface_shape(ui.ctx(), rect, rounding, original, role)
}

fn settings_rect(
    ui: &egui::Ui,
    rect: Rect,
    rounding: Rounding,
    original: Color32,
    role: crate::mbs::MaterialSurface,
) {
    ui.painter()
        .add(settings_surface_shape(ui, rect, rounding, original, role));
}

fn settings_material_widgets(ui: &mut egui::Ui, card_bg: Color32) {
    if crate::mbs::appearance(ui.ctx()).style != crate::mbs::MbsStyle::Glass {
        return;
    }
    let dark = settings_is_dark(card_bg);
    let overlay = |alpha| {
        if dark {
            Color32::from_rgba_unmultiplied(210, 229, 255, alpha)
        } else {
            Color32::from_rgba_unmultiplied(40, 72, 116, alpha)
        }
    };
    let visuals = ui.visuals_mut();
    visuals.widgets.inactive.bg_fill = overlay(18);
    visuals.widgets.inactive.weak_bg_fill = overlay(14);
    visuals.widgets.hovered.bg_fill = overlay(32);
    visuals.widgets.hovered.weak_bg_fill = overlay(32);
    visuals.widgets.active.bg_fill = overlay(48);
    visuals.widgets.active.weak_bg_fill = overlay(48);
    visuals.extreme_bg_color = overlay(22);
}

fn phosphor_icon(
    painter: &egui::Painter,
    center: egui::Pos2,
    icon: &str,
    size: f32,
    color: Color32,
) {
    painter.text(
        center,
        Align2::CENTER_CENTER,
        icon,
        FontId::proportional(size),
        color,
    );
}

fn section_summary(section: &str) -> &'static str {
    match section {
        "Personalizacion" => "Fondos, colores, iconos y estilo de la interfaz.",
        "Panel" => "Taskbar, tray, ajustes rapidos e indicadores.",
        "Notificaciones" => "Banners, historial y modo no molestar.",
        "Escritorio" => "Filtro de desarrollo y cuadrícula",
        "Explorador" => "Archivos, carpetas, busqueda y acciones del sistema.",
        "Seguridad" => "Permisos, proteccion y comportamiento seguro.",
        "Ejecucion" => "Servicios internos, rendimiento y estado del sistema.",
        "Registros" => "Eventos, errores y diagnostico del escritorio.",
        _ => "Configuracion principal del shell de escritorio.",
    }
}

fn cards_for(section: &str) -> [(&'static str, &'static str, &'static str); 4] {
    use egui_phosphor::regular as icons;

    match section {
        "Personalizacion" => [
            ("Tema", "Claro, oscuro y acento", icons::PALETTE),
            ("Fondo", "Imagenes y video", icons::IMAGE),
            ("Efectos", "Difuminado y movimiento", icons::MAGIC_WAND),
            ("Ventanas", "Estilo de la interfaz", icons::APP_WINDOW),
        ],
        "Panel" => [
            ("Barra de tareas", "Apps fijadas y abiertas", icons::SIDEBAR),
            ("Bandeja", "Controles rapidos", icons::SLIDERS),
            ("Musica", "Reproduccion activa", icons::MUSIC_NOTES),
            ("Reloj", "Fecha, hora y calendario", icons::CLOCK),
        ],
        "Notificaciones" => [
            ("Avisos", "Entrada y salida", icons::BELL),
            ("Historial", "Centro de avisos", icons::ARTICLE),
            ("No molestar", "Comportamiento silencioso", icons::MOON),
            ("Aplicaciones", "Reglas por aplicacion", icons::GRID_FOUR),
        ],
        "Explorador" => [
            ("Archivos", "Vista y acciones", icons::FILE_TEXT),
            ("Carpetas", "Ubicaciones y acceso", icons::FOLDER_OPEN),
            ("Busqueda", "Indice y filtros", icons::MAGNIFYING_GLASS),
            ("Abrir con", "Apps predeterminadas", icons::APP_WINDOW),
        ],
        "Seguridad" => [
            ("Permisos", "Acceso del sistema", icons::LOCK),
            ("Proteccion", "Reglas de seguridad", icons::SHIELD_CHECK),
            ("Confianza", "Apps conocidas", icons::CHECK_CIRCLE),
            (
                "Recuperacion",
                "Reparacion del shell",
                icons::ARROW_COUNTER_CLOCKWISE,
            ),
        ],
        "Ejecucion" => [
            ("Servicios", "Estado interno", icons::GEAR),
            ("Rendimiento", "Animacion y FPS", icons::ACTIVITY),
            ("Procesos", "Apps detectadas", icons::APP_WINDOW),
            ("Cache", "Datos temporales", icons::DATABASE),
        ],
        "Registros" => [
            ("Eventos", "Actividad reciente", icons::LIST),
            ("Errores", "Problemas detectados", icons::WARNING),
            ("Depuracion", "Informacion tecnica", icons::BUG),
            ("Exportar", "Guardar diagnostico", icons::EXPORT),
        ],
        _ => [
            ("Estado", "Configuracion actual", icons::INFO),
            ("Comportamiento", "Interaccion base", icons::SLIDERS),
            ("Permisos", "Acceso y seguridad", icons::LOCK),
            ("Avanzado", "Opciones internas", icons::GEAR),
        ],
    }
}
