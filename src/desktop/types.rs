const TASKBAR_HEIGHT: f32 = 56.0;
const TASKBAR_RADIUS: f32 = 28.0;
const ICON_SLOT: f32 = 48.0;
const ICON_SIZE: f32 = 28.0;
const DESKTOP_ICON_SIZE: f32 = ICON_SIZE + 10.0;
const DESKTOP_ITEM_WIDTH: f32 = 80.0;
const DESKTOP_ITEM_HEIGHT: f32 = 80.0;
const DESKTOP_GRID_PITCH: f32 = 96.0;
const DESKTOP_GRID_MARGIN: f32 = 12.0;
const TASKBAR_PREVIEW_DELAY: Duration = Duration::from_millis(500);
const SHOW_INTERNAL_WALLPAPER: bool = true;
const ENABLE_WINDOWS_DESKTOP_ITEMS: bool = true;

struct DesktopApp {
    mbs: crate::mbs::MbsManager,
    percival: percival::Overlay,
    wallpaper: TextureHandle,
    previous_wallpaper: Option<TextureHandle>,
    wallpaper_transition: f32,
    wallpaper_selection: Option<crate::wallpapers::WallpaperSelection>,
    wallpaper_catalog_revision: u64,
    wallpaper_player: Option<crate::wallpaper_player::WallpaperPlayer>,
    pending_web: Option<(PathBuf, crate::wallpaper_player::WallpaperPlayer)>,
    wallpaper_animated_texture: Option<TextureHandle>,
    wallpaper_load_rx: Option<Receiver<Result<ColorImage, String>>>,
    wallpaper_origin: WallpaperOrigin,
    wallpaper_backdrop: WallpaperBackdrop,
    wallpaper_screen_rect: Rect,
    material_over_app: bool,
    desktop_items: Vec<DesktopItem>,
    desktop_layout: DesktopLayout,
    app_drawers: AppDrawers,
    desktop_drawer_revision: u64,
    desktop_items_rx: Option<Receiver<Option<Vec<DesktopItemData>>>>,
    last_desktop_items_refresh: Instant,
    selected_desktop_items: HashSet<String>,
    marquee_start: Option<Pos2>,
    marquee_current: Option<Pos2>,
    desktop_drag: Option<DesktopDrag>,
    pending_desktop_drop: Option<PendingDesktopDrop>,
    desktop_usable_rect: Option<Rect>,
    focused_window: AppWindow,
    taskbar_items: Vec<TaskbarItem>,
    taskbar_visual_cache: Vec<TaskbarVisualItem>,
    taskbar_scroll: f32,
    taskbar_reveal: f32,
    system_tray_reveal: f32,
    assistant_tray_reveal: f32,
    taskbar_auto_hide: bool,
    taskbar_settings: crate::settings_app::AppliedTaskbarSettings,
    system_appearance: crate::settings_app::SystemAppearance,
    submenu_alternate_layout: bool,
    start_menu_scale: f32,
    start_menu_show_search: bool,
    start_menu_show_continue: bool,
    start_menu_show_places: bool,
    start_menu_show_power: bool,
    start_menu_open: bool,
    start_menu_reveal: f32,
    start_menu_rect: Option<Rect>,
    start_menu_search: String,
    start_menu_focus_search: bool,
    start_menu_all_apps: bool,
    press_levels: Vec<f32>,
    hover_levels: Vec<f32>,
    taskbar_order: Vec<String>,
    taskbar_dragging: Option<String>,
    taskbar_layout_x: Vec<(String, f32)>,
    taskbar_preview_key: Option<String>,
    taskbar_preview_hover_key: Option<String>,
    taskbar_preview_hover_started: Instant,
    taskbar_preview_reveal: f32,
    taskbar_preview_rect: Option<Rect>,
    window_preview_cache: HashMap<AppWindow, NativeWindowPreview>,
    settings_titles: HashMap<u32, String>,
    settings_window_rects: Vec<Rect>,
    tray_press_levels: [f32; 4],
    assistant_press_levels: [f32; 2],
    hover_x: f32,
    hover_strength: f32,
    pointer_seen: bool,
    desktop_context: radial_menu::DesktopContext,
    desktop_view: DesktopViewOptions,
    connectivity: connectivity::Connectivity,
    wifi_connected: bool,
    wifi_networks: Vec<WifiNetworkData>,
    wifi_icon: system_icons::Wifi,
    wifi_refresh_rx: Option<Receiver<WifiStatus>>,
    last_wifi_refresh: Instant,
    wifi_panel_open: bool,
    wifi_panel_reveal: f32,
    wifi_detail_ssid: Option<String>,
    wifi_detail_reveal: f32,
    wifi_scroll: f32,
    bluetooth_changed: Option<(Instant, system_icons::Bluetooth)>,
    bluetooth_devices: Vec<BluetoothDeviceData>,
    bluetooth_refresh_rx: Option<Receiver<BluetoothPollData>>,
    last_bluetooth_refresh: Instant,
    bluetooth_panel_open: bool,
    bluetooth_panel_reveal: f32,
    bluetooth_scroll: f32,
    pinned_music_item: Option<TaskbarItem>,
    running_music: Option<MusicProcess>,
    music_process_rx: Option<Receiver<Option<MusicProcess>>>,
    last_music_refresh: Instant,
    taskbar_signature: Vec<PathBuf>,
    taskbar_signature_rx: Option<Receiver<Option<TaskbarRefresh>>>,
    last_taskbar_refresh: Instant,
    running_taskbar_apps: Vec<RunningTaskbarApp>,
    running_taskbar_apps_rx: Option<Receiver<Vec<RunningTaskbarAppData>>>,
    last_running_taskbar_refresh: Instant,
    music_menu_reveal: f32,
    music_button_press: f32,
    music_control_press: [f32; 3],
    media_snapshot: Option<MediaSnapshot>,
    media_art: Option<TextureHandle>,
    media_art_track: Option<String>,
    media_art_signature: Option<u64>,
    media_refresh_rx: Option<Receiver<Option<MediaSnapshot>>>,
    last_media_refresh: Instant,
    media_fast_refresh_until: Instant,
    media_snapshot_received_at: Instant,
    music_seek_preview: Option<i64>,
    tray_menu_open: bool,
    tray_menu_reveal: f32,
    notification_panel_open: bool,
    notification_panel_reveal: f32,
    date_panel_open: bool,
    date_panel_reveal: f32,
    notifications: Vec<SystemNotification>,
    notification_scroll: f32,
    notifications_rx: Option<Receiver<NotificationPoll>>,
    notification_access_allowed: Option<bool>,
    last_notification_refresh: Instant,
    notifications_dnd: bool,
    last_bell: Option<Instant>,
    dismissed_notification_ids: HashSet<u32>,
    seen_notification_ids: HashSet<u32>,
    notifications_seen_ready: bool,
    push_notification: Option<PushNotification>,
    quick_settings_expanded: bool,
    quick_settings_reveal: f32,
    background_apps_expanded: bool,
    background_apps_reveal: f32,
    detailed_connectivity_expanded: Option<usize>,
    detailed_connectivity_page: usize,
    detailed_connectivity_reveal: f32,
    background_apps: Vec<BackgroundApp>,
    background_apps_scroll: f32,
    background_apps_rx: Option<Receiver<Vec<BackgroundAppData>>>,
    last_background_apps_refresh: Instant,
    battery: system_icons::Battery,
    battery_rx: Option<Receiver<Option<system_icons::Battery>>>,
    last_battery_refresh: Instant,
    // Wi-Fi and Bluetooth are followed by the six independent quick actions.
    quick_toggles: [bool; 8],
    brightness: f32,
    volume: f32,
    settings_windows: Vec<SettingsWindowSlot>,
    file_managers: Vec<FileManagerState>,
}

#[derive(Clone)]
struct MusicProcess {
    process_name: String,
    display_name: String,
    window_title: Option<String>,
}

#[derive(Clone)]
struct MediaSnapshot {
    title: String,
    source: String,
    source_id: String,
    source_kind: MediaSourceKind,
    // Keep the exact session whose metadata is displayed. The OS current session can
    // change to another browser tab between a refresh and a control click.
    #[cfg(windows)]
    session: Option<windows::Media::Control::GlobalSystemMediaTransportControlsSession>,
    position: i64,
    start: i64,
    end: i64,
    is_playing: bool,
    thumbnail: Option<Vec<u8>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MediaSourceKind {
    YouTubeMusic,
    Spotify,
    Native,
    Other,
}

struct BackgroundAppData {
    name: String,
    process_name: String,
    process_count: usize,
    icon: Option<ColorImage>,
}

#[derive(Clone)]
struct WifiNetworkData {
    ssid: String,
    signal: u8,
    security: String,
    connected: bool,
    saved: bool,
}

struct WifiStatus {
    enabled: Option<bool>,
    icon: Option<system_icons::Wifi>,
    networks: Option<Result<Vec<WifiNetworkData>, String>>,
}

struct TaskbarRefresh {
    signature: Vec<PathBuf>,
    shortcuts: Vec<platform::SystemShortcut>,
}

struct BackgroundApp {
    name: String,
    process_name: String,
    process_count: usize,
    icon: Option<TextureHandle>,
}

struct DesktopItemData {
    name: String,
    path: PathBuf,
    launch_path: PathBuf,
    is_dir: bool,
    icon: Option<ColorImage>,
}

struct DesktopItem {
    key: String,
    name: String,
    path: PathBuf,
    launch_path: PathBuf,
    is_dir: bool,
    icon: Option<TextureHandle>,
    pos: Pos2,
    visual_pos: Pos2,
}

struct BluetoothPollData {
    enabled: Option<bool>,
    devices: Option<Result<Vec<BluetoothDeviceData>, String>>,
}

#[derive(Clone)]
struct BluetoothDeviceData {
    id: String,
    paired: bool,
    name: String,
    connected: bool,
    kind: BluetoothDeviceKind,
}

#[derive(Clone, Copy)]
enum BluetoothDeviceKind {
    Audio,
    Mouse,
    Keyboard,
    Controller,
    Phone,
    Other,
}

struct DesktopDrag {
    start_pointer: Pos2,
    start_positions: Vec<(String, Pos2)>,
    floating_positions: Vec<(String, Pos2)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DesktopDropKind {
    MoveToFolder,
    OpenWithApp,
    Copy,
}

struct DesktopDropTarget {
    name: String,
    path: PathBuf,
    rect: Rect,
    kind: DesktopDropKind,
}

struct RunningTaskbarAppData {
    name: String,
    process_name: String,
    process_count: usize,
    window_titles: Vec<String>,
    icon: Option<ColorImage>,
}

struct RunningTaskbarApp {
    name: String,
    process_name: String,
    process_count: usize,
    window_titles: Vec<String>,
    icon: Option<TextureHandle>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct NotificationTarget {
    app_id: String,
    arguments: String,
    protocol_uri: Option<String>,
}

struct SystemNotificationData {
    id: u32,
    created: i64,
    app_name: String,
    message: String,
    target: NotificationTarget,
    icon: Option<ColorImage>,
}

#[derive(Clone)]
struct SystemNotification {
    id: u32,
    created: i64,
    app_name: String,
    message: String,
    target: NotificationTarget,
    icon: Option<TextureHandle>,
}

struct NotificationPoll {
    access_allowed: bool,
    items: Vec<SystemNotificationData>,
}

#[derive(Clone)]
struct PushNotification {
    id: u32,
    created: i64,
    app_name: String,
    message: String,
    target: NotificationTarget,
    icon: Option<TextureHandle>,
    born_at: Instant,
    reveal: f32,
    pill: f32,
    expanded: f32,
    expanded_open: bool,
    closing: bool,
}

struct TaskbarItem {
    name: String,
    path: Option<PathBuf>,
    icon: Option<TextureHandle>,
    kind: TaskbarItemKind,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TaskbarItemKind {
    Start,
    Shortcut,
}

#[derive(Clone)]
enum StartMenuAction {
    Settings,
    Explorer,
    Taskbar(TaskbarVisualItem),
    OpenPath(PathBuf),
    Power(PowerAction),
}

#[derive(Clone, Copy)]
enum PowerAction {
    ShutDown,
    Restart,
    Suspend,
}

#[derive(Clone)]
struct TaskbarVisualItem {
    key: String,
    name: String,
    path: Option<PathBuf>,
    icon: Option<TextureHandle>,
    kind: TaskbarItemKind,
    running_process: Option<String>,
    open_count: usize,
    window_titles: Vec<String>,
}
