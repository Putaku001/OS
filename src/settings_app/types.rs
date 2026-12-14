const DEFAULT_SIZE: Vec2 = Vec2::new(920.0, 560.0);

const SECTIONS: [SettingsSection; 8] = [
    SettingsSection::new("Personalizacion", egui_phosphor::regular::PALETTE),
    SettingsSection::new("Escritorio", egui_phosphor::regular::DESKTOP),
    SettingsSection::new("Panel", egui_phosphor::regular::SIDEBAR),
    SettingsSection::new("Notificaciones", egui_phosphor::regular::BELL),
    SettingsSection::new("Explorador", egui_phosphor::regular::FOLDER_OPEN),
    SettingsSection::new("Seguridad", egui_phosphor::regular::SHIELD_CHECK),
    SettingsSection::new("Ejecucion", egui_phosphor::regular::ACTIVITY),
    SettingsSection::new("Registros", egui_phosphor::regular::FILE_TEXT),
];

const PERSONALIZATION_OPTIONS: [(&str, &str, &str); 11] = [
    (
        "Fondo",
        "Imagen, video y ajuste de pantalla",
        egui_phosphor::regular::IMAGE,
    ),
    (
        "Barra de tareas",
        "Iconos, posicion y comportamiento",
        egui_phosphor::regular::SIDEBAR,
    ),
    (
        "Colores",
        "Acento y contraste del sistema",
        egui_phosphor::regular::PALETTE,
    ),
    (
        "Escritorio",
        "Filtro de desarrollo y cuadrícula",
        egui_phosphor::regular::DESKTOP,
    ),
    (
        "Pantalla de bloqueo",
        "Imagen y estado rapido",
        egui_phosphor::regular::LOCK,
    ),
    (
        "Ventanas",
        "Bordes, previews y animacion",
        egui_phosphor::regular::APP_WINDOW,
    ),
    (
        "Entrada de texto",
        "Teclado, cursor y escritura",
        egui_phosphor::regular::KEYBOARD,
    ),
    (
        "Iluminacion dinamica",
        "Color y brillo de dispositivos",
        egui_phosphor::regular::LIGHTBULB,
    ),
    (
        "Menu principal",
        "Launcher, busqueda y apps fijadas",
        egui_phosphor::regular::ROCKET_LAUNCH,
    ),
    (
        "Submenu",
        "Bandeja, conectividad y controles rapidos",
        egui_phosphor::regular::SLIDERS_HORIZONTAL,
    ),
    (
        "MBS",
        "Estilo, mosaico y profundidad de las ventanas",
        egui_phosphor::regular::APP_WINDOW,
    ),
];

const BUILT_IN_WALLPAPERS: [(&str, &[u8]); 7] = [
    ("Autumn Drop", include_bytes!("../../fondo/autumn drop.png")),
    (
        "Citis Raindrop",
        include_bytes!("../../fondo/citis raindrop.png"),
    ),
    (
        "Flowers in Spring",
        include_bytes!("../../fondo/flowers in spring.png"),
    ),
    (
        "Predeterminado",
        include_bytes!("../../fondo/fondopreliminar.png"),
    ),
    (
        "Linking World",
        include_bytes!("../../fondo/linkingWorld.png"),
    ),
    (
        "Summer Shell",
        include_bytes!("../../fondo/summer shell.png"),
    ),
    (
        "Winter Splinter",
        include_bytes!("../../fondo/winter splinter.png"),
    ),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DesktopOverlays {
    pub development_filter: bool,
    pub grid: bool,
}

impl Default for DesktopOverlays {
    fn default() -> Self {
        Self {
            development_filter: cfg!(debug_assertions),
            grid: cfg!(debug_assertions),
        }
    }
}

#[derive(Clone, Default)]
pub struct SettingsPreview {
    pub wallpaper: Option<TextureHandle>,
    pub taskbar_icons: Vec<TextureHandle>,
    pub wifi_connected: bool,
    pub(crate) overlays: DesktopOverlays,
}

#[derive(Clone, Copy)]
struct SettingsSection {
    name: &'static str,
    icon: &'static str,
}

impl SettingsSection {
    const fn new(name: &'static str, icon: &'static str) -> Self {
        Self { name, icon }
    }
}

#[derive(Clone)]
struct SettingsWindowState {
    selected: usize,
    size: Vec2,
    position: Option<egui::Pos2>,
    restore_position: Option<egui::Pos2>,
    restore_size: Option<Vec2>,
    maximize_progress: f32,
    minimized: bool,
    maximized: bool,
    mbs_zone: Option<crate::mbs::MbsZone>,
    mbs_preview: Option<crate::mbs::MbsZone>,
    mbs_dragging: bool,
    mbs_resizing: bool,
    personalization_panel: Option<usize>,
    search_query: String,
    wallpaper_customization: WallpaperCustomizationState,
    color_customization: ColorCustomizationState,
    taskbar_customization: TaskbarCustomizationState,
    start_menu_customization: StartMenuCustomizationState,
    submenu_customization: SubmenuCustomizationState,
}

impl Default for SettingsWindowState {
    fn default() -> Self {
        Self {
            selected: 0,
            size: DEFAULT_SIZE,
            position: None,
            restore_position: None,
            restore_size: None,
            maximize_progress: 0.0,
            minimized: false,
            maximized: false,
            mbs_zone: None,
            mbs_preview: None,
            mbs_dragging: false,
            mbs_resizing: false,
            personalization_panel: None,
            search_query: String::new(),
            wallpaper_customization: WallpaperCustomizationState::default(),
            color_customization: ColorCustomizationState::default(),
            taskbar_customization: TaskbarCustomizationState::default(),
            start_menu_customization: StartMenuCustomizationState::default(),
            submenu_customization: SubmenuCustomizationState::default(),
        }
    }
}

impl SettingsWindowState {
    /// Aplica en el momento lo que se cambia en Ajustes. Devuelve si algo cambio.
    fn apply_live_changes(&mut self) -> bool {
        let mut changed = false;
        if self.color_customization.has_pending_changes() {
            self.color_customization.apply();
            changed = true;
        }
        if self.wallpaper_customization.has_pending_changes() {
            self.wallpaper_customization.apply();
            changed = true;
        }
        if self.taskbar_customization.has_pending_changes() {
            self.taskbar_customization.apply();
            changed = true;
        }
        changed
    }
}

#[derive(Clone)]
struct StartMenuCustomizationState {
    scale: f32,
    show_search: bool,
    show_continue: bool,
    show_places: bool,
    show_power: bool,
}

impl Default for StartMenuCustomizationState {
    fn default() -> Self {
        Self {
            scale: 100.0,
            show_search: true,
            show_continue: true,
            show_places: true,
            show_power: true,
        }
    }
}

#[derive(Clone)]
struct SubmenuCustomizationState {
    alternate_layout: bool,
    show_background_apps: bool,
    show_connectivity: bool,
    show_quick_actions: bool,
    show_system_sliders: bool,
}

impl Default for SubmenuCustomizationState {
    fn default() -> Self {
        Self {
            alternate_layout: false,
            show_background_apps: true,
            show_connectivity: true,
            show_quick_actions: true,
            show_system_sliders: true,
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct DesktopSettingsPreferences {
    pub taskbar_auto_hide: bool,
    pub taskbar: AppliedTaskbarSettings,
    pub system_appearance: SystemAppearance,
    pub submenu_alternate_layout: bool,
    pub start_menu_scale: f32,
    pub start_menu_show_search: bool,
    pub start_menu_show_continue: bool,
    pub start_menu_show_places: bool,
    pub start_menu_show_power: bool,
}

impl Default for DesktopSettingsPreferences {
    fn default() -> Self {
        Self {
            taskbar_auto_hide: true,
            taskbar: AppliedTaskbarSettings::default(),
            system_appearance: SystemAppearance::default(),
            submenu_alternate_layout: false,
            start_menu_scale: 100.0,
            start_menu_show_search: true,
            start_menu_show_continue: true,
            start_menu_show_places: true,
            start_menu_show_power: true,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SettingsThemeMode {
    Light,
    Dark,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SettingsSurfaceMode {
    Glass,
    Diffuse,
    Solid,
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct SystemAppearance {
    pub dark: bool,
    pub accent: Color32,
    pub surface_mode: SettingsSurfaceMode,
    pub diffuse_amount: f32,
    pub diffuse_tint: Option<Color32>,
    pub solid_color: Color32,
}

impl Default for SystemAppearance {
    fn default() -> Self {
        Self {
            dark: false,
            accent: Color32::from_rgb(69, 104, 210),
            surface_mode: SettingsSurfaceMode::Glass,
            diffuse_amount: 55.0,
            diffuse_tint: None,
            solid_color: Color32::from_rgb(238, 240, 244),
        }
    }
}

#[derive(Clone)]
struct ColorCustomizationState {
    draft_accent: Color32,
    applied_accent: Color32,
    draft_mode: SettingsThemeMode,
    applied_mode: SettingsThemeMode,
    draft_contrast: f32,
    applied_contrast: f32,
    draft_surface_mode: SettingsSurfaceMode,
    applied_surface_mode: SettingsSurfaceMode,
    draft_blur: f32,
    applied_blur: f32,
    draft_diffuse_tint_enabled: bool,
    applied_diffuse_tint_enabled: bool,
    draft_diffuse_tint: Color32,
    applied_diffuse_tint: Color32,
    draft_solid_color: Color32,
    applied_solid_color: Color32,
}

impl Default for ColorCustomizationState {
    fn default() -> Self {
        let accent = Color32::from_rgb(69, 104, 210);
        Self {
            draft_accent: accent,
            applied_accent: accent,
            draft_mode: SettingsThemeMode::Light,
            applied_mode: SettingsThemeMode::Light,
            draft_contrast: 50.0,
            applied_contrast: 50.0,
            draft_surface_mode: SettingsSurfaceMode::Glass,
            applied_surface_mode: SettingsSurfaceMode::Glass,
            draft_blur: 55.0,
            applied_blur: 55.0,
            draft_diffuse_tint_enabled: false,
            applied_diffuse_tint_enabled: false,
            draft_diffuse_tint: Color32::from_rgb(142, 174, 224),
            applied_diffuse_tint: Color32::from_rgb(142, 174, 224),
            draft_solid_color: Color32::from_rgb(238, 240, 244),
            applied_solid_color: Color32::from_rgb(238, 240, 244),
        }
    }
}

impl ColorCustomizationState {
    fn applied_system_appearance(&self) -> SystemAppearance {
        SystemAppearance {
            dark: self.applied_mode == SettingsThemeMode::Dark,
            accent: self.applied_accent,
            surface_mode: self.applied_surface_mode,
            diffuse_amount: self.applied_blur,
            diffuse_tint: self
                .applied_diffuse_tint_enabled
                .then_some(self.applied_diffuse_tint),
            solid_color: self.applied_solid_color,
        }
    }

    fn has_pending_changes(&self) -> bool {
        self.draft_accent != self.applied_accent
            || self.draft_mode != self.applied_mode
            || (self.draft_contrast - self.applied_contrast).abs() > f32::EPSILON
            || self.draft_surface_mode != self.applied_surface_mode
            || (self.draft_blur - self.applied_blur).abs() > f32::EPSILON
            || self.draft_diffuse_tint_enabled != self.applied_diffuse_tint_enabled
            || self.draft_diffuse_tint != self.applied_diffuse_tint
            || self.draft_solid_color != self.applied_solid_color
    }

    fn apply(&mut self) {
        self.applied_accent = self.draft_accent;
        self.applied_mode = self.draft_mode;
        self.applied_contrast = self.draft_contrast;
        self.applied_surface_mode = self.draft_surface_mode;
        self.applied_blur = self.draft_blur;
        self.applied_diffuse_tint_enabled = self.draft_diffuse_tint_enabled;
        self.applied_diffuse_tint = self.draft_diffuse_tint;
        self.applied_solid_color = self.draft_solid_color;
    }
}

#[derive(Clone)]
struct WallpaperCustomizationState {
    selected: usize,
    applied_selected: usize,
}

impl Default for WallpaperCustomizationState {
    fn default() -> Self {
        Self {
            selected: 3,
            applied_selected: 3,
        }
    }
}

impl WallpaperCustomizationState {
    fn has_pending_changes(&self) -> bool {
        self.selected != self.applied_selected
    }

    fn apply(&mut self) {
        self.applied_selected = self.selected;
    }
}

#[allow(dead_code)]
#[derive(Clone)]
struct TaskbarCustomizationState {
    style: usize,
    position: usize,
    alignment: usize,
    size: f32,
    length: f32,
    opacity: f32,
    radius: f32,
    icon_scale: f32,
    spacing: f32,
    auto_hide: bool,
    hover_zoom: bool,
    active_indicator: bool,
    mode: TaskbarMode,
    mode_page_open: bool,
    pills_style: TaskbarModeStyle,
    bubbles_style: TaskbarModeStyle,
    full_bar_style: TaskbarModeStyle,
    show_labels: bool,
    compact_mode: bool,
    applied: AppliedTaskbarSettings,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum TaskbarMode {
    Pills,
    Bubbles,
    FullBar,
}

#[derive(Clone, PartialEq)]
struct TaskbarModeStyle {
    edge_position: TaskbarEdgePosition,
    floating: bool,
    show_borders: bool,
    corner_radius: f32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum TaskbarEdgePosition {
    Top,
    Left,
    Bottom,
    Right,
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct AppliedTaskbarSettings {
    pub size: f32,
    pub icon_scale: f32,
    pub auto_hide: bool,
    pub mode: TaskbarMode,
    pub edge_position: TaskbarEdgePosition,
    pub floating: bool,
    pub show_borders: bool,
    pub corner_radius: f32,
}

impl Default for AppliedTaskbarSettings {
    fn default() -> Self {
        Self {
            size: 100.0,
            icon_scale: 100.0,
            auto_hide: true,
            mode: TaskbarMode::Pills,
            edge_position: TaskbarEdgePosition::Bottom,
            floating: true,
            show_borders: false,
            corner_radius: 100.0,
        }
    }
}

impl Default for TaskbarModeStyle {
    fn default() -> Self {
        Self {
            edge_position: TaskbarEdgePosition::Bottom,
            floating: true,
            show_borders: false,
            corner_radius: 100.0,
        }
    }
}

impl TaskbarMode {
    fn label(self) -> &'static str {
        match self {
            Self::Pills => "Pildoras",
            Self::Bubbles => "Burbujas",
            Self::FullBar => "Barra completa",
        }
    }
}

impl TaskbarCustomizationState {
    fn settings_snapshot(&self) -> AppliedTaskbarSettings {
        let style = self.selected_mode_style();
        AppliedTaskbarSettings {
            size: self.size,
            icon_scale: self.icon_scale,
            auto_hide: self.auto_hide,
            mode: self.mode,
            edge_position: style.edge_position,
            floating: style.floating,
            show_borders: style.show_borders,
            corner_radius: style.corner_radius,
        }
    }

    fn has_pending_changes(&self) -> bool {
        self.settings_snapshot() != self.applied
    }

    fn apply(&mut self) {
        self.applied = self.settings_snapshot();
    }

    fn selected_mode_style(&self) -> &TaskbarModeStyle {
        match self.mode {
            TaskbarMode::Pills => &self.pills_style,
            TaskbarMode::Bubbles => &self.bubbles_style,
            TaskbarMode::FullBar => &self.full_bar_style,
        }
    }

    fn selected_mode_style_mut(&mut self) -> &mut TaskbarModeStyle {
        match self.mode {
            TaskbarMode::Pills => &mut self.pills_style,
            TaskbarMode::Bubbles => &mut self.bubbles_style,
            TaskbarMode::FullBar => &mut self.full_bar_style,
        }
    }
}

impl Default for TaskbarCustomizationState {
    fn default() -> Self {
        Self {
            style: 0,
            position: 0,
            alignment: 1,
            size: 100.0,
            length: 58.0,
            opacity: 18.0,
            radius: 100.0,
            icon_scale: 100.0,
            spacing: 100.0,
            auto_hide: true,
            hover_zoom: true,
            active_indicator: true,
            mode: TaskbarMode::Pills,
            mode_page_open: false,
            pills_style: TaskbarModeStyle::default(),
            bubbles_style: TaskbarModeStyle::default(),
            full_bar_style: TaskbarModeStyle::default(),
            show_labels: false,
            compact_mode: false,
            applied: AppliedTaskbarSettings::default(),
        }
    }
}

/// Fondos integrados decodificados en segundo plano y compartidos entre Ajustes y el
/// escritorio: cada imagen se decodifica una sola vez y nunca bloquea la interfaz.
#[derive(Clone, Default)]
struct WallpaperTextureCache(std::sync::Arc<std::sync::Mutex<WallpaperCacheSlots>>);

#[derive(Default)]
struct WallpaperCacheSlots {
    textures: Vec<Option<TextureHandle>>,
    decoded: Vec<Option<egui::ColorImage>>,
    requested: Vec<bool>,
}

/// Devuelve la textura del fondo si ya esta lista; si no, empieza a decodificarla y
/// pide un repintado cuando termine.
pub(crate) fn builtin_wallpaper_texture(ctx: &Context, index: usize) -> Option<TextureHandle> {
    let index = if index < BUILT_IN_WALLPAPERS.len() {
        index
    } else {
        3
    };
    let cache = ctx.data_mut(|data| {
        data.get_temp_mut_or_default::<WallpaperTextureCache>(Id::new("builtin-wallpaper-cache"))
            .clone()
    });
    let mut slots = cache
        .0
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if slots.textures.is_empty() {
        let count = BUILT_IN_WALLPAPERS.len();
        slots.textures = vec![None; count];
        slots.decoded = (0..count).map(|_| None).collect();
        slots.requested = vec![false; count];
    }
    if let Some(texture) = &slots.textures[index] {
        return Some(texture.clone());
    }
    if let Some(image) = slots.decoded[index].take() {
        let texture = ctx.load_texture(
            format!("system-wallpaper-{index}"),
            image,
            egui::TextureOptions::LINEAR,
        );
        slots.textures[index] = Some(texture.clone());
        return Some(texture);
    }
    if !slots.requested[index] {
        slots.requested[index] = true;
        let shared = std::sync::Arc::clone(&cache.0);
        let repaint = ctx.clone();
        std::thread::spawn(move || {
            let Ok(image) = image::load_from_memory(BUILT_IN_WALLPAPERS[index].1) else {
                return;
            };
            let image = image.to_rgba8();
            let size = [image.width() as usize, image.height() as usize];
            let color_image = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
            shared
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .decoded[index] = Some(color_image);
            repaint.request_repaint();
        });
    }
    None
}

pub(crate) fn built_in_wallpaper_bytes(index: usize) -> &'static [u8] {
    BUILT_IN_WALLPAPERS
        .get(index)
        .unwrap_or(&BUILT_IN_WALLPAPERS[3])
        .1
}
