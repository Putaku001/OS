#[cfg(windows)]
mod platform {
    use super::*;
    use std::ffi::OsStr;
    use std::mem::size_of;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    use std::ptr::null_mut;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Once;

    use windows::core::{w, Interface, HSTRING, PCWSTR};
    use windows::Foundation::Size;
    use windows::Media::Control::{
        GlobalSystemMediaTransportControlsSession,
        GlobalSystemMediaTransportControlsSessionManager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus,
    };
    use windows::Storage::Streams::{DataReader, IRandomAccessStreamReference};
    use windows::Win32::Foundation::{BOOL, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC,
        SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
    };
    use windows::Win32::Storage::FileSystem::{
        GetDiskFreeSpaceExW, GetLogicalDrives, GetVolumeInformationW, FILE_FLAGS_AND_ATTRIBUTES,
        WIN32_FIND_DATAW,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, IPersistFile, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED, STGM_READ,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Power::SetSuspendState;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        keybd_event, KEYEVENTF_KEYUP, VK_CONTROL, VK_LCONTROL, VK_LWIN, VK_RCONTROL, VK_RWIN,
        VK_VOLUME_DOWN, VK_VOLUME_UP,
    };
    use windows::Win32::UI::Shell::{
        FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Music,
        FOLDERID_Pictures, FOLDERID_Videos, IShellLinkW, SHGetFileInfoW, SHGetKnownFolderPath,
        ShellExecuteW, ShellLink, KF_FLAG_DEFAULT, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON,
        SLGP_RAWPATH,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, DestroyIcon, DrawIconEx, EnumWindows, GetForegroundWindow, GetMessageW,
        GetWindowLongW, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible, PostMessageW,
        SetWindowsHookExW, DI_NORMAL, GWL_EXSTYLE, HHOOK, KBDLLHOOKSTRUCT, SW_SHOWNORMAL,
        WH_KEYBOARD_LL, WM_CLOSE, WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
        WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    };
    use windows::UI::Notifications::Management::{
        UserNotificationListener, UserNotificationListenerAccessStatus,
    };
    use windows::UI::Notifications::NotificationKinds;

    pub struct SystemShortcut {
        pub name: String,
        pub path: PathBuf,
        pub icon: Option<ColorImage>,
    }

    static START_KEY_HOOK_ONCE: Once = Once::new();
    static START_KEY_PRESSED: AtomicBool = AtomicBool::new(false);
    static START_KEY_HELD: AtomicBool = AtomicBool::new(false);
    static START_KEY_USED: AtomicBool = AtomicBool::new(false);
    thread_local! {
        static CTRL_HELD: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
    }

    unsafe extern "system" fn start_key_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code >= 0 {
            let event = wparam.0 as u32;
            let data = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
            let ctrl = match data.vkCode as u16 {
                key if key == VK_LCONTROL.0 => 1,
                key if key == VK_RCONTROL.0 => 2,
                key if key == VK_CONTROL.0 => 4,
                _ => 0,
            };
            if ctrl != 0 {
                let held = CTRL_HELD.get();
                if event == WM_KEYDOWN || event == WM_SYSKEYDOWN {
                    CTRL_HELD.set(held | ctrl);
                } else if event == WM_KEYUP || event == WM_SYSKEYUP {
                    CTRL_HELD.set(held & !ctrl);
                }
            }
            let is_start_key = data.vkCode == VK_LWIN.0 as u32 || data.vkCode == VK_RWIN.0 as u32;
            if is_start_key {
                let mut foreground_process = 0u32;
                GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut foreground_process));
                let owns_foreground = foreground_process == std::process::id();
                if event == WM_KEYUP || event == WM_SYSKEYUP {
                    let was_held = START_KEY_HELD.swap(false, Ordering::Relaxed);
                    if owns_foreground && was_held && !START_KEY_USED.swap(false, Ordering::Relaxed)
                    {
                        START_KEY_PRESSED.store(true, Ordering::Release);
                    }
                } else if owns_foreground && (event == WM_KEYDOWN || event == WM_SYSKEYDOWN) {
                    if !START_KEY_HELD.swap(true, Ordering::Relaxed) {
                        START_KEY_USED.store(CTRL_HELD.get() != 0, Ordering::Relaxed);
                    }
                }
                if owns_foreground {
                    // Allow earlier observers (Percival) to see Win even when MBS owns Start.
                    let _ = CallNextHookEx(HHOOK::default(), code, wparam, lparam);
                    return LRESULT(1);
                }
            } else if START_KEY_HELD.load(Ordering::Relaxed)
                && (event == WM_KEYDOWN || event == WM_SYSKEYDOWN)
            {
                START_KEY_USED.store(true, Ordering::Relaxed);
            }
        }
        CallNextHookEx(HHOOK::default(), code, wparam, lparam)
    }

    pub fn install_start_key_hook() {
        START_KEY_HOOK_ONCE.call_once(|| {
            std::thread::spawn(|| unsafe {
                let Ok(module) = GetModuleHandleW(None) else {
                    return;
                };
                let Ok(_hook) =
                    SetWindowsHookExW(WH_KEYBOARD_LL, Some(start_key_hook), HINSTANCE(module.0), 0)
                else {
                    return;
                };
                let mut message = Default::default();
                while GetMessageW(&mut message, HWND::default(), 0, 0).as_bool() {}
            });
        });
    }

    pub fn take_start_key_press() -> bool {
        START_KEY_PRESSED.swap(false, Ordering::AcqRel)
    }

    pub fn start_key_held() -> bool {
        START_KEY_HELD.load(Ordering::Relaxed)
    }

    pub fn shut_down() {
        let _ = Command::new("shutdown.exe")
            .args(["/s", "/t", "0"])
            .creation_flags(0x08000000)
            .spawn();
    }

    pub fn restart() {
        let _ = Command::new("shutdown.exe")
            .args(["/r", "/t", "0"])
            .creation_flags(0x08000000)
            .spawn();
    }

    pub fn suspend() {
        unsafe {
            let _ = SetSuspendState(false, false, false);
        }
    }

    pub fn desktop_items() -> Option<Vec<DesktopItemData>> {
        let mut dirs = Vec::new();
        if let Some(desktop) = known_folder_path("desktop") {
            dirs.push(desktop);
        }
        if let Some(userprofile) = std::env::var_os("USERPROFILE") {
            let profile = PathBuf::from(userprofile);
            dirs.push(profile.join("Desktop"));
            dirs.push(profile.join("OneDrive").join("Desktop"));
        }
        if let Some(onedrive) = std::env::var_os("OneDrive") {
            dirs.push(PathBuf::from(onedrive).join("Desktop"));
        }
        if let Some(public) = std::env::var_os("PUBLIC") {
            dirs.push(PathBuf::from(public).join("Desktop"));
        }

        let mut items = Vec::new();
        let mut seen = HashSet::new();
        let mut seen_dirs = HashSet::new();
        let mut readable = false;
        for dir in dirs {
            if !seen_dirs.insert(dir.clone()) {
                continue;
            }
            let entries = match std::fs::read_dir(dir) {
                Ok(entries) => entries,
                Err(error)
                    if matches!(
                        error.kind(),
                        std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
                    ) =>
                {
                    continue
                }
                // An unavailable source is not evidence that its files were
                // deleted. Keep the previous inventory and saved arrangement.
                Err(_) => return None,
            };
            readable = true;
            for entry in entries {
                let entry = entry.ok()?;
                let path = entry.path();
                let file_name = path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or_default();
                if file_name.starts_with('.')
                    || file_name.eq_ignore_ascii_case("desktop.ini")
                    || file_name.ends_with(".tmp")
                {
                    continue;
                }
                let key = path.to_string_lossy().to_ascii_lowercase();
                if !seen.insert(key) {
                    continue;
                }
                let is_direct_directory = entry.file_type().is_ok_and(|kind| kind.is_dir());
                let name = path
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                    .or_else(|| path.file_name().and_then(|name| name.to_str()))
                    .unwrap_or("Item")
                    .to_owned();
                let launch_path = if path
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("lnk"))
                {
                    shortcut_target(&path).unwrap_or_else(|| path.clone())
                } else {
                    path.clone()
                };
                let is_dir = is_direct_directory || launch_path.is_dir();
                let icon = if is_dir {
                    None
                } else {
                    icon_for_path(&launch_path, 64)
                        .or_else(|| icon_for_path(&path, 64))
                        .or_else(|| fallback_desktop_icon(false))
                };
                items.push(DesktopItemData {
                    name,
                    path,
                    launch_path,
                    is_dir,
                    icon,
                });
            }
        }

        items.sort_by(|left, right| {
            right
                .is_dir
                .cmp(&left.is_dir)
                .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
        });
        readable.then_some(items)
    }

    pub fn delete_paths(paths: &[PathBuf]) {
        for path in paths {
            let escaped = path.to_string_lossy().replace('\'', "''");
            let script = format!(
                "Add-Type -AssemblyName Microsoft.VisualBasic; [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteFile('{}','OnlyErrorDialogs','SendToRecycleBin')",
                escaped
            );
            let command = if path.is_dir() {
                format!(
                    "Add-Type -AssemblyName Microsoft.VisualBasic; [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteDirectory('{}','OnlyErrorDialogs','SendToRecycleBin')",
                    escaped
                )
            } else {
                script
            };
            let _ = Command::new("powershell")
                .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &command])
                .creation_flags(0x08000000)
                .spawn();
        }
    }

    #[allow(dead_code)] // Retained for explicit file-management actions, never implicit grouping.
    pub fn move_paths_to_folder(paths: &[PathBuf], folder: &PathBuf) {
        if !folder.is_dir() {
            return;
        }

        for path in paths {
            if path == folder || path.starts_with(folder) {
                continue;
            }
            let Some(file_name) = path.file_name() else {
                continue;
            };
            let destination = unique_destination(folder.join(file_name));
            let _ = std::fs::rename(path, destination);
        }
    }

    pub fn open_with_app(app_path: &PathBuf, paths: &[PathBuf]) {
        if paths.is_empty() {
            return;
        }

        let wide_app = wide(app_path.as_os_str());
        let params = paths
            .iter()
            .map(|path| format!("\"{}\"", path.to_string_lossy().replace('"', "\\\"")))
            .collect::<Vec<_>>()
            .join(" ");
        let wide_params = wide(OsStr::new(&params));

        unsafe {
            ShellExecuteW(
                HWND(null_mut()),
                w!("open"),
                PCWSTR(wide_app.as_ptr()),
                PCWSTR(wide_params.as_ptr()),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            );
        }
    }

    #[allow(dead_code)]
    fn unique_destination(path: PathBuf) -> PathBuf {
        if !path.exists() {
            return path;
        }

        let parent = path
            .parent()
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        let stem = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("archivo")
            .to_owned();
        let extension = path
            .extension()
            .and_then(|extension| extension.to_str())
            .map(|extension| format!(".{extension}"))
            .unwrap_or_default();

        for index in 2..1000 {
            let candidate = parent.join(format!("{stem} ({index}){extension}"));
            if !candidate.exists() {
                return candidate;
            }
        }

        parent.join(format!("{stem} copia{extension}"))
    }

    pub fn taskbar_shortcuts() -> Vec<SystemShortcut> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }

        let Some(appdata) = std::env::var_os("APPDATA") else {
            return Vec::new();
        };

        let taskbar_dir = PathBuf::from(appdata)
            .join("Microsoft")
            .join("Internet Explorer")
            .join("Quick Launch")
            .join("User Pinned")
            .join("TaskBar");

        let Ok(entries) = std::fs::read_dir(taskbar_dir) else {
            return Vec::new();
        };

        entries
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| {
                path.extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("lnk"))
            })
            .map(|path| {
                let name = path
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                    .unwrap_or("App")
                    .to_owned();
                let icon_path = shortcut_target(&path).unwrap_or_else(|| path.clone());
                let icon = icon_for_path(&icon_path, 64).or_else(|| icon_for_path(&path, 64));
                SystemShortcut { name, path, icon }
            })
            .collect()
    }

    pub fn taskbar_signature() -> Vec<PathBuf> {
        let Some(appdata) = std::env::var_os("APPDATA") else {
            return Vec::new();
        };
        let taskbar_dir = PathBuf::from(appdata)
            .join("Microsoft")
            .join("Internet Explorer")
            .join("Quick Launch")
            .join("User Pinned")
            .join("TaskBar");
        let Ok(entries) = std::fs::read_dir(taskbar_dir) else {
            return Vec::new();
        };

        let mut paths = entries
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| {
                path.extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("lnk"))
            })
            .collect::<Vec<_>>();
        paths.sort_by_key(|path| path.to_string_lossy().to_ascii_lowercase());
        paths
    }

    pub fn open_path(path: &PathBuf) {
        let wide_path = wide(path.as_os_str());
        unsafe {
            ShellExecuteW(
                HWND(null_mut()),
                w!("open"),
                PCWSTR(wide_path.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            );
        }
    }

    pub fn wifi_icon() -> Option<system_icons::Wifi> {
        use windows::Networking::Connectivity::{NetworkConnectivityLevel as Level, NetworkInformation};
        use system_icons::Wifi;
        let _runtime = radios::Runtime::worker().ok()?;
        let profiles = NetworkInformation::GetConnectionProfiles().ok()?;
        let mut local = None;
        for profile in profiles {
            if !profile.IsWlanConnectionProfile().unwrap_or(false) { continue; }
            let Ok(connection) = profile.GetNetworkConnectivityLevel() else { continue };
            if connection == Level::None { continue; }
            let level = profile.GetSignalBars().and_then(|n| n.Value()).ok()
                .map(|bars| (bars.min(5) * 3).div_ceil(5)).unwrap_or(3);
            if connection == Level::InternetAccess {
                return Some(Wifi::Connected(level));
            }
            local = Some(Wifi::NoInternet(level));
        }
        local
    }

    pub fn open_bluetooth_settings() {
        let uri = wide(OsStr::new("ms-settings:bluetooth"));
        unsafe {
            ShellExecuteW(
                HWND(null_mut()),
                w!("open"),
                PCWSTR(uri.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            );
        }
    }

    // Let Windows collect credentials for new networks, including enterprise sign-in.
    pub fn open_wifi_flyout() {
        let result = unsafe {
            ShellExecuteW(
                HWND(null_mut()), w!("open"), w!("ms-availablenetworks:"),
                PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL,
            )
        };
        if result.0 as isize <= 32 {
            open_wifi_settings();
        }
    }

    pub fn open_wifi_settings() {
        let uri = wide(OsStr::new("ms-settings:network-wifi"));
        unsafe {
            ShellExecuteW(
                HWND(null_mut()),
                w!("open"),
                PCWSTR(uri.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            );
        }
    }

    pub fn system_notifications() -> NotificationPoll {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }

        let mut database_items = notification_database_items();
        if !database_items.is_empty() {
            database_items.sort_by(|left, right| right.0.cmp(&left.0));
            return NotificationPoll {
                access_allowed: true,
                items: database_items.into_iter().map(|(_, item)| item).collect(),
            };
        }

        let Some(listener) = UserNotificationListener::Current().ok() else {
            return NotificationPoll {
                access_allowed: false,
                items: Vec::new(),
            };
        };
        let mut status = listener
            .GetAccessStatus()
            .unwrap_or(UserNotificationListenerAccessStatus::Denied);
        if status == UserNotificationListenerAccessStatus::Unspecified {
            status = listener
                .RequestAccessAsync()
                .ok()
                .and_then(|operation| operation.get().ok())
                .unwrap_or(UserNotificationListenerAccessStatus::Denied);
        }
        if status != UserNotificationListenerAccessStatus::Allowed {
            return NotificationPoll {
                access_allowed: false,
                items: Vec::new(),
            };
        }

        let Some(view) = listener
            .GetNotificationsAsync(NotificationKinds::Toast)
            .ok()
            .and_then(|operation| operation.get().ok())
        else {
            return NotificationPoll {
                access_allowed: true,
                items: Vec::new(),
            };
        };

        let mut collected = Vec::new();
        let count = view.Size().unwrap_or(0);
        for index in 0..count {
            let Ok(user_notification) = view.GetAt(index) else {
                continue;
            };
            let id = user_notification.Id().unwrap_or(0);
            let created = user_notification
                .CreationTime()
                .map(|value| value.UniversalTime)
                .unwrap_or_default();
            let display_info = user_notification
                .AppInfo()
                .ok()
                .and_then(|app| app.DisplayInfo().ok());
            let target = NotificationTarget {
                app_id: user_notification
                    .AppInfo()
                    .ok()
                    .and_then(|app| app.AppUserModelId().ok())
                    .map(|value| value.to_string())
                    .unwrap_or_default(),
                ..Default::default()
            };
            let app_name = display_info
                .as_ref()
                .and_then(|display| display.DisplayName().ok())
                .map(|value| value.to_string())
                .filter(|value| !value.trim().is_empty())
                .unwrap_or_else(|| "Windows".to_owned());
            let icon = display_info
                .as_ref()
                .and_then(|display| {
                    display
                        .GetLogo(Size {
                            Width: 64.0,
                            Height: 64.0,
                        })
                        .ok()
                })
                .and_then(|reference| reference.cast::<IRandomAccessStreamReference>().ok())
                .and_then(|reference| read_thumbnail(&reference))
                .and_then(|bytes| color_image_from_bytes(&bytes));

            let mut texts = Vec::new();
            if let Some(binding) = user_notification
                .Notification()
                .ok()
                .and_then(|notification| notification.Visual().ok())
                .and_then(|visual| {
                    visual
                        .GetBinding(&HSTRING::from("ToastGeneric"))
                        .ok()
                        .or_else(|| {
                            let bindings = visual.Bindings().ok()?;
                            bindings.GetAt(0).ok()
                        })
                })
            {
                if let Ok(elements) = binding.GetTextElements() {
                    for text_index in 0..elements.Size().unwrap_or(0).min(3) {
                        if let Ok(text) = elements
                            .GetAt(text_index)
                            .and_then(|element| element.Text())
                        {
                            let text = text.to_string();
                            if !text.trim().is_empty() {
                                texts.push(text);
                            }
                        }
                    }
                }
            }
            let message = if texts.is_empty() {
                "Nueva notificación".to_owned()
            } else {
                texts.join(" - ")
            };
            collected.push((
                created,
                SystemNotificationData {
                    id,
                    created,
                    app_name,
                    message,
                    target,
                    icon,
                },
            ));
        }
        collected.sort_by(|left, right| right.0.cmp(&left.0));

        NotificationPoll {
            access_allowed: true,
            items: collected.into_iter().map(|(_, item)| item).collect(),
        }
    }

    pub fn clear_notifications() {
        thread::spawn(|| {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            if let Ok(listener) = UserNotificationListener::Current() {
                let _ = listener.ClearNotifications();
            }
        });
    }

    fn color_image_from_bytes(bytes: &[u8]) -> Option<ColorImage> {
        let image = image::load_from_memory(bytes).ok()?.to_rgba8();
        let size = [image.width() as usize, image.height() as usize];
        Some(ColorImage::from_rgba_unmultiplied(size, image.as_raw()))
    }

    fn notification_database_items() -> Vec<(i64, SystemNotificationData)> {
        use rusqlite::types::ValueRef;
        use rusqlite::{Connection, OpenFlags};

        let Some(local_app_data) = std::env::var_os("LOCALAPPDATA") else {
            return Vec::new();
        };
        let source_database = PathBuf::from(local_app_data)
            .join("Microsoft")
            .join("Windows")
            .join("Notifications")
            .join("wpndatabase.db");
        let temp_database = std::env::temp_dir().join(format!(
            "escritorio-sim-notifications-{}.db",
            std::process::id()
        ));
        if std::fs::copy(&source_database, &temp_database).is_err() {
            return Vec::new();
        }
        let source_wal = source_database.with_file_name("wpndatabase.db-wal");
        let source_shm = source_database.with_file_name("wpndatabase.db-shm");
        let temp_wal = temp_database.with_file_name(format!(
            "{}-wal",
            temp_database
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("escritorio-sim-notifications.db")
        ));
        let temp_shm = temp_database.with_file_name(format!(
            "{}-shm",
            temp_database
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("escritorio-sim-notifications.db")
        ));
        let _ = std::fs::copy(source_wal, temp_wal);
        let _ = std::fs::copy(source_shm, temp_shm);

        let Ok(connection) = Connection::open_with_flags(
            temp_database,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        ) else {
            return Vec::new();
        };
        let _ = connection.pragma_update(None, "query_only", true);
        let Ok(mut statement) = connection.prepare(
            "SELECT n.Id, n.ArrivalTime, h.PrimaryId, n.Payload \
             FROM Notification n \
             JOIN NotificationHandler h ON h.RecordId = n.HandlerId \
             ORDER BY n.[Order] DESC LIMIT 40",
        ) else {
            return Vec::new();
        };
        let Ok(rows) = statement.query_map([], |row| {
            let payload = match row.get_ref(3)? {
                ValueRef::Blob(bytes) | ValueRef::Text(bytes) => bytes.to_vec(),
                _ => Vec::new(),
            };
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, String>(2)?,
                payload,
            ))
        }) else {
            return Vec::new();
        };

        rows.filter_map(Result::ok)
            .filter_map(|(id, arrival, primary_id, payload)| {
                let (message, target) = notification_payload(&payload, &primary_id)?;
                Some((
                    arrival,
                    SystemNotificationData {
                        id: id as u32,
                        created: arrival,
                        app_name: friendly_notification_name(&primary_id),
                        message,
                        target,
                        icon: notification_icon(&primary_id),
                    },
                ))
            })
            .collect()
    }

    pub fn activate_notification(target: NotificationTarget) {
        thread::spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            // Source identity and launch context come from Windows' toast record.
            // Never infer executable paths or commands from notification text.
            if let Some(uri) = target
                .protocol_uri
                .as_deref()
                .and_then(notification_protocol_uri)
            {
                let uri = wide(OsStr::new(&uri));
                let result = unsafe {
                    ShellExecuteW(
                        HWND::default(),
                        w!("open"),
                        PCWSTR(uri.as_ptr()),
                        PCWSTR::null(),
                        PCWSTR::null(),
                        SW_SHOWNORMAL,
                    )
                };
                if result.0 as isize > 32 {
                    return;
                }
            }
            if target.app_id.is_empty() || target.app_id.contains('\0') {
                return;
            }
            use windows::Win32::UI::Shell::{
                ApplicationActivationManager, IApplicationActivationManager, AO_NONE,
            };
            unsafe {
                let app_id = wide(OsStr::new(&target.app_id));
                let arguments = wide(OsStr::new(&target.arguments));
                let manager: windows::core::Result<IApplicationActivationManager> =
                    CoCreateInstance(&ApplicationActivationManager, None, CLSCTX_INPROC_SERVER);
                if manager
                    .and_then(|manager| {
                        manager.ActivateApplication(
                            PCWSTR(app_id.as_ptr()),
                            PCWSTR(arguments.as_ptr()),
                            AO_NONE,
                        )
                    })
                    .is_ok()
                {
                    return;
                }
                let shell_id = wide(OsStr::new(&format!("shell:AppsFolder\\{}", target.app_id)));
                ShellExecuteW(
                    HWND::default(),
                    w!("open"),
                    PCWSTR(shell_id.as_ptr()),
                    PCWSTR::null(),
                    PCWSTR::null(),
                    SW_SHOWNORMAL,
                );
            }
        });
    }

    fn friendly_notification_name(primary_id: &str) -> String {
        let normalized = primary_id.to_ascii_lowercase();
        if normalized.contains("screensketch") {
            return "Herramienta Recortes".to_owned();
        }
        if normalized.contains("immersivecontrolpanel") {
            return "Configuración".to_owned();
        }
        if normalized.contains("windowscommunicationsapps") {
            return "Correo y Calendario".to_owned();
        }
        if normalized.contains("gamingapp") {
            return "Xbox".to_owned();
        }

        primary_id
            .split('!')
            .next()
            .unwrap_or(primary_id)
            .split('_')
            .next()
            .unwrap_or(primary_id)
            .trim_start_matches("Microsoft.")
            .replace('.', " ")
    }

    fn notification_icon(primary_id: &str) -> Option<ColorImage> {
        let normalized = primary_id.to_ascii_lowercase();
        if normalized.contains("screensketch") {
            let path = std::env::var_os("LOCALAPPDATA")
                .map(PathBuf::from)?
                .join("Microsoft")
                .join("WindowsApps")
                .join("SnippingTool.exe");
            return icon_for_path(&path, 64);
        }
        if normalized.contains("immersivecontrolpanel") {
            return icon_for_path(
                &PathBuf::from(r"C:\Windows\ImmersiveControlPanel\SystemSettings.exe"),
                64,
            );
        }
        None
    }

    pub fn background_apps() -> Vec<BackgroundAppData> {
        let script = r#"
            Get-Process -ErrorAction SilentlyContinue |
              Where-Object { $_.Path -and $_.MainWindowHandle -eq 0 } |
              Group-Object ProcessName |
              ForEach-Object {
                $sample = $_.Group | Select-Object -First 1
                "$($sample.ProcessName)`t$($_.Count)`t$($sample.Path)"
              }
        "#;
        let Ok(output) = Command::new("powershell")
            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", script])
            .output()
        else {
            return Vec::new();
        };

        let preferred = [
            "onedrive",
            "discord",
            "steam",
            "epicgameslauncher",
            "razer",
            "nvidia",
            "nvcontainer",
            "securityhealthsystray",
            "powertoys",
            "phoneexperiencehost",
            "translucenttb",
            "everything",
            "sharex",
            "obs",
            "spotify",
            "wallpaper",
        ];
        let ignored = [
            "explorer",
            "searchhost",
            "startmenuexperiencehost",
            "shellexperiencehost",
            "runtimebroker",
            "svchost",
            "conhost",
            "fontdrvhost",
            "dwm",
            "lsass",
            "services",
            "wininit",
            "winlogon",
            "taskhostw",
            "ctfmon",
            "smartscreen",
            "powershell",
            "escritorio_sim",
        ];
        let mut apps = Vec::new();
        for line in String::from_utf8_lossy(&output.stdout).lines() {
            let mut parts = line.splitn(3, '\t');
            let (Some(process_name), Some(process_count), Some(path)) =
                (parts.next(), parts.next(), parts.next())
            else {
                continue;
            };
            let normalized = process_name.to_ascii_lowercase();
            if ignored.iter().any(|name| normalized == *name) {
                continue;
            }
            let is_preferred = preferred.iter().any(|name| normalized.contains(name));
            let is_user_app = path
                .to_ascii_lowercase()
                .contains("\\appdata\\local\\programs\\");
            if !is_preferred && !is_user_app {
                continue;
            }
            let path = PathBuf::from(path.trim());
            let display_name = friendly_process_name(process_name);
            apps.push(BackgroundAppData {
                name: display_name,
                process_name: process_name.trim().to_owned(),
                process_count: process_count.trim().parse().unwrap_or(1),
                icon: icon_for_path(&path, 64),
            });
            if apps.len() >= 10 {
                break;
            }
        }
        apps
    }

    pub fn running_taskbar_apps() -> Vec<RunningTaskbarAppData> {
        let script = r#"
            Get-Process -ErrorAction SilentlyContinue |
              Where-Object { $_.Path } |
              Group-Object ProcessName |
              ForEach-Object {
                $sample = $_.Group | Select-Object -First 1
                "$($sample.ProcessName)`t$($_.Count)`t$($sample.Path)"
              }
        "#;
        let Ok(output) = Command::new("powershell")
            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", script])
            .output()
        else {
            return Vec::new();
        };

        let ignored = [
            "applicationframehost",
            "systemsettings",
            "shellexperiencehost",
            "searchhost",
            "startmenuexperiencehost",
            "taskmgr",
            "escritorio_sim",
            "nvidia",
            "nvcontainer",
            "razer",
            "razerappengine",
            "razercentral",
            "rzsynapse",
        ];
        let mut apps = Vec::new();
        let windows_by_process = visible_windows_by_process();
        for line in String::from_utf8_lossy(&output.stdout).lines() {
            let mut parts = line.splitn(3, '\t');
            let (Some(process_name), Some(_process_count), Some(path)) =
                (parts.next(), parts.next(), parts.next())
            else {
                continue;
            };
            let normalized = process_name.trim().to_ascii_lowercase();
            if ignored
                .iter()
                .any(|name| normalized == *name || normalized.contains(name))
            {
                continue;
            }
            let path = PathBuf::from(path.trim());
            let display_name = friendly_process_name(process_name);
            if is_music_app(&display_name) {
                continue;
            }
            let mut window_titles = windows_by_process
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(process_name.trim()))
                .map(|(_, titles)| titles.clone())
                .unwrap_or_default();
            let detected_visible_windows = !window_titles.is_empty();
            window_titles.retain(|title| !is_music_app(title));
            if detected_visible_windows && window_titles.is_empty() {
                continue;
            }
            if window_titles.is_empty() {
                continue;
            }
            if normalized == "explorer" {
                window_titles.retain(|title| {
                    let title = title.trim().to_ascii_lowercase();
                    !title.is_empty()
                        && title != "program manager"
                        && title != "desktop"
                        && title != "administrador de programas"
                });
                if window_titles.is_empty() {
                    continue;
                }
            }
            let visible_window_count = window_titles.len();
            apps.push(RunningTaskbarAppData {
                name: display_name,
                process_name: process_name.trim().to_owned(),
                process_count: visible_window_count,
                window_titles,
                icon: icon_for_path(&path, 64),
            });
            if apps.len() >= 12 {
                break;
            }
        }

        apps
    }

    pub fn set_brightness(value: f32) {
        let percent = (value.clamp(0.0, 1.0) * 100.0).round() as u32;
        let script = format!(
            "Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightnessMethods -ErrorAction SilentlyContinue | ForEach-Object {{ Invoke-CimMethod -InputObject $_ -MethodName WmiSetBrightness -Arguments @{{ Timeout = 1; Brightness = {percent} }} | Out-Null }}"
        );
        let _ = Command::new("powershell")
            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &script])
            .spawn();
    }

    pub fn set_volume(value: f32) {
        thread::spawn(move || unsafe {
            for _ in 0..50 {
                keybd_event(VK_VOLUME_DOWN.0 as u8, 0, Default::default(), 0);
                keybd_event(VK_VOLUME_DOWN.0 as u8, 0, KEYEVENTF_KEYUP, 0);
            }
            let steps = (value.clamp(0.0, 1.0) * 50.0).round() as usize;
            for _ in 0..steps {
                keybd_event(VK_VOLUME_UP.0 as u8, 0, Default::default(), 0);
                keybd_event(VK_VOLUME_UP.0 as u8, 0, KEYEVENTF_KEYUP, 0);
            }
        });
    }

    pub fn known_folder_path(name: &str) -> Option<PathBuf> {
        let folder = match name {
            "desktop" => &FOLDERID_Desktop,
            "downloads" => &FOLDERID_Downloads,
            "documents" => &FOLDERID_Documents,
            "pictures" => &FOLDERID_Pictures,
            "music" => &FOLDERID_Music,
            "videos" => &FOLDERID_Videos,
            _ => return None,
        };
        unsafe {
            let raw = SHGetKnownFolderPath(folder, KF_FLAG_DEFAULT, HANDLE::default()).ok()?;
            let path = raw.to_string().ok().map(PathBuf::from);
            CoTaskMemFree(Some(raw.0.cast()));
            path.filter(|path| path.exists())
        }
    }

    pub fn system_drives() -> Vec<SystemDriveInfo> {
        let mask = unsafe { GetLogicalDrives() };
        let system_drive = std::env::var("SystemDrive")
            .unwrap_or_else(|_| "C:".to_owned())
            .to_ascii_uppercase();
        let mut drives = Vec::new();
        for index in 0..26u8 {
            if mask & (1u32 << index) == 0 {
                continue;
            }
            let letter = char::from(b'A' + index);
            let root = format!("{letter}:\\");
            let path = PathBuf::from(&root);
            let wide_root = wide(path.as_os_str());
            let mut label_buffer = [0u16; 128];
            let label = unsafe {
                GetVolumeInformationW(
                    PCWSTR(wide_root.as_ptr()),
                    Some(&mut label_buffer),
                    None,
                    None,
                    None,
                    None,
                )
                .ok()
                .and_then(|_| {
                    let length = label_buffer
                        .iter()
                        .position(|value| *value == 0)
                        .unwrap_or(label_buffer.len());
                    (length > 0).then(|| String::from_utf16_lossy(&label_buffer[..length]))
                })
            };
            let mut available = 0u64;
            let mut total = 0u64;
            let _ = unsafe {
                GetDiskFreeSpaceExW(
                    PCWSTR(wide_root.as_ptr()),
                    Some(&mut available),
                    Some(&mut total),
                    None,
                )
            };
            let drive_name = match label {
                Some(label) => format!("{label} ({letter}:)"),
                None => format!("Disco local ({letter}:)"),
            };
            drives.push(SystemDriveInfo {
                path,
                name: drive_name,
                total_bytes: total,
                available_bytes: available,
                is_system: format!("{letter}:").eq_ignore_ascii_case(&system_drive),
            });
        }
        drives
    }

    pub fn battery_status() -> Option<system_icons::Battery> {
        use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
        let mut status = SYSTEM_POWER_STATUS::default();
        unsafe { GetSystemPowerStatus(&mut status).ok()? };
        if status.BatteryFlag & 128 != 0 || status.BatteryLifePercent > 100 {
            return None;
        }
        Some(system_icons::Battery {
            percent: Some(status.BatteryLifePercent),
            charging: status.BatteryFlag & 8 != 0,
            plugged: status.ACLineStatus == 1,
            saver: status.SystemStatusFlag == 1,
        })
    }

    fn friendly_process_name(process_name: &str) -> String {
        let normalized = process_name.to_ascii_lowercase();
        if normalized.contains("securityhealth") {
            "Seguridad de Windows".to_owned()
        } else if normalized.contains("nvcontainer") || normalized.contains("nvidia") {
            "NVIDIA".to_owned()
        } else if normalized.contains("epicgames") {
            "Epic Games".to_owned()
        } else if normalized == "chrome" {
            "Google Chrome".to_owned()
        } else if normalized == "msedge" {
            "Microsoft Edge".to_owned()
        } else if normalized == "code" {
            "Code".to_owned()
        } else if normalized.contains("windowsterminal") || normalized == "wt" {
            "Terminal".to_owned()
        } else if normalized == "explorer" {
            "File Explorer".to_owned()
        } else if normalized.contains("notepad") {
            "Notepad".to_owned()
        } else if normalized.contains("phoneexperience") {
            "Enlace Móvil".to_owned()
        } else if normalized.contains("translucenttb") {
            "TranslucentTB".to_owned()
        } else {
            process_name.trim().to_owned()
        }
    }

    pub fn running_music_app() -> Option<MusicProcess> {
        for title in visible_window_titles() {
            let normalized = title.to_ascii_lowercase();
            let display_name = if normalized.contains("youtube music") {
                Some("YouTube Music")
            } else if normalized.contains("spotify") {
                Some("Spotify")
            } else if normalized.contains("apple music") {
                Some("Apple Music")
            } else if normalized.contains("amazon music") {
                Some("Amazon Music")
            } else if normalized.contains("vlc media player") {
                Some("VLC")
            } else if normalized.contains("musicbee") {
                Some("MusicBee")
            } else if normalized.contains("foobar2000") {
                Some("foobar2000")
            } else if normalized.contains("tidal") {
                Some("TIDAL")
            } else if normalized.contains("deezer") {
                Some("Deezer")
            } else {
                None
            };

            if let Some(display_name) = display_name {
                return Some(MusicProcess {
                    process_name: String::new(),
                    display_name: display_name.to_owned(),
                    window_title: Some(title),
                });
            }
        }

        let output = Command::new("tasklist")
            .args(["/fo", "csv", "/nh"])
            .output()
            .ok()?;
        let text = String::from_utf8_lossy(&output.stdout);

        for line in text.lines() {
            let process_name = line
                .split("\",\"")
                .next()
                .unwrap_or_default()
                .trim_matches('"')
                .trim();
            let normalized = process_name.to_ascii_lowercase();
            let display_name = match normalized.as_str() {
                "spotify.exe" => "Spotify",
                "music.ui.exe" | "wmplayer.exe" | "microsoft.media.player.exe" => "Media Player",
                "youtubemusic.exe" | "youtube music.exe" => "YouTube Music",
                "applemusic.exe" | "itunes.exe" => "Apple Music",
                "amazon music.exe" | "amazonmusic.exe" => "Amazon Music",
                "musicbee.exe" => "MusicBee",
                "foobar2000.exe" => "foobar2000",
                "winamp.exe" => "Winamp",
                "aimp.exe" | "aimp64.exe" => "AIMP",
                "tidal.exe" => "TIDAL",
                "deezer.exe" => "Deezer",
                "vlc.exe" => "VLC",
                _ => continue,
            };

            return Some(MusicProcess {
                process_name: process_name.to_owned(),
                display_name: display_name.to_owned(),
                window_title: None,
            });
        }

        None
    }

    // Desktop-installed browser apps register their exact session AUMID in
    // AppsFolder, but AppInfo only resolves packaged app identities reliably.
    // Resolve that same ID rather than attributing a browser's unrelated audio
    // to a music window that happens to be open.
    fn registered_media_source_name(source_id: &str) -> String {
        type SourceNames = HashMap<String, (Instant, String, bool)>;
        static CACHE: std::sync::OnceLock<std::sync::Mutex<SourceNames>> =
            std::sync::OnceLock::new();
        let cache = CACHE.get_or_init(|| std::sync::Mutex::new(HashMap::new()));
        let previous = cache
            .lock()
            .ok()
            .and_then(|names| names.get(source_id).cloned());
        if let Some((checked, name, resolved)) = &previous {
            let ttl = if *resolved { 60 } else { 10 };
            if checked.elapsed() < Duration::from_secs(ttl) {
                return name.clone();
            }
        }

        let resolved_name =
            windows::ApplicationModel::AppInfo::GetFromAppUserModelId(&HSTRING::from(source_id))
                .and_then(|app| app.DisplayInfo())
                .and_then(|info| info.DisplayName())
                .ok()
                .map(|name| name.to_string())
                .filter(|name| !name.trim().is_empty())
                .or_else(|| apps_folder_source_name(source_id));
        let resolved = resolved_name.is_some();
        // A transient COM failure must not erase an already verified identity.
        // Keep it for this same source ID and retry the lookup in ten seconds.
        let name = resolved_name
            .or_else(|| {
                previous
                    .map(|(_, name, _)| name)
                    .filter(|name| !name.is_empty())
            })
            .unwrap_or_default();
        if let Ok(mut names) = cache.lock() {
            names.insert(
                source_id.to_owned(),
                (Instant::now(), name.clone(), resolved),
            );
        }
        name
    }

    fn apps_folder_source_name(source_id: &str) -> Option<String> {
        use windows::Win32::UI::Shell::{
            FOLDERID_AppsFolder, IShellItem, SHCreateItemInKnownFolder, SIGDN_NORMALDISPLAY,
        };
        if source_id.is_empty() || source_id.contains('\0') {
            return None;
        }
        let source = wide(OsStr::new(source_id));
        unsafe {
            let item: IShellItem = SHCreateItemInKnownFolder(
                &FOLDERID_AppsFolder,
                KF_FLAG_DEFAULT,
                PCWSTR(source.as_ptr()),
            )
            .ok()?;
            let value = item.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?;
            let name = value.to_string().ok();
            CoTaskMemFree(Some(value.0.cast()));
            name.filter(|name| !name.trim().is_empty())
        }
    }

    pub fn media_snapshot() -> Option<MediaSnapshot> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
            .ok()?
            .get()
            .ok()?;
        let current = manager.GetCurrentSession().ok();
        let sessions = manager.GetSessions().ok()?;
        let mut selected = None;
        for index in 0..sessions.Size().ok()? {
            let Ok(session) = sessions.GetAt(index) else {
                continue;
            };
            let Ok(source_id) = session.SourceAppUserModelId() else {
                continue;
            };
            let registered_name = registered_media_source_name(&source_id.to_string());
            let Some((kind, name)) =
                music_source_identity(&source_id.to_string(), &registered_name)
            else {
                // Generic browser sessions can belong to Facebook, news or any tab.
                // Do not infer a music service from a pinned shortcut or window title.
                continue;
            };
            let playback = session.GetPlaybackInfo().ok();
            let status = playback
                .as_ref()
                .and_then(|info| info.PlaybackStatus().ok());
            let playing =
                status == Some(GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing);
            if status == Some(GlobalSystemMediaTransportControlsSessionPlaybackStatus::Closed) {
                continue;
            }
            let Some(properties) = session
                .TryGetMediaPropertiesAsync()
                .ok()
                .and_then(|operation| operation.get().ok())
            else {
                continue;
            };
            let property_type = properties
                .PlaybackType()
                .and_then(|value| value.Value())
                .ok();
            let playback_type = playback
                .as_ref()
                .and_then(|info| info.PlaybackType().and_then(|value| value.Value()).ok());
            if !music_playback_allowed(kind, property_type)
                || !music_playback_allowed(kind, playback_type)
            {
                continue;
            }
            let rank = music_session_rank(true, playing, current.as_ref() == Some(&session))?;
            if selected
                .as_ref()
                .is_none_or(|(_, _, _, _, previous, _)| rank > *previous)
            {
                selected = Some((session, source_id.to_string(), kind, name, rank, properties));
            }
        }
        let (session, source_id, source_kind, source, _, properties) = selected?;
        let timeline = session.GetTimelineProperties().ok()?;
        let playback = session.GetPlaybackInfo().ok()?;
        let thumbnail = properties
            .Thumbnail()
            .ok()
            .and_then(|reference| read_thumbnail(&reference));

        Some(MediaSnapshot {
            title: properties
                .Title()
                .map(|value| value.to_string())
                .unwrap_or_default(),
            source: source.to_owned(),
            source_id,
            source_kind,
            session: Some(session.clone()),
            position: timeline.Position().map(|value| value.Duration).unwrap_or(0),
            start: timeline
                .StartTime()
                .map(|value| value.Duration)
                .unwrap_or(0),
            end: timeline.EndTime().map(|value| value.Duration).unwrap_or(0),
            is_playing: playback.PlaybackStatus().is_ok_and(|status| {
                status == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing
            }),
            thumbnail,
        })
    }

    pub fn seek_media(media: &MediaSnapshot, position: i64) {
        let Some(session) = media.session.clone() else {
            return;
        };
        thread::spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            let _ = session
                .TryChangePlaybackPositionAsync(position)
                .and_then(|operation| operation.get());
        });
    }

    fn read_thumbnail(
        reference: &windows::Storage::Streams::IRandomAccessStreamReference,
    ) -> Option<Vec<u8>> {
        let stream = reference.OpenReadAsync().ok()?.get().ok()?;
        let size = stream.Size().ok()?.min(12 * 1024 * 1024) as u32;
        if size == 0 {
            return None;
        }
        let reader = DataReader::CreateDataReader(&stream).ok()?;
        let loaded = reader.LoadAsync(size).ok()?.get().ok()?;
        let mut bytes = vec![0u8; loaded as usize];
        reader.ReadBytes(&mut bytes).ok()?;
        let _ = reader.Close();
        Some(bytes)
    }

    pub fn activate_media_app(source_id: &str) {
        if source_id.contains('!') || !source_id.to_ascii_lowercase().ends_with(".exe") {
            open_path(&PathBuf::from(format!("shell:AppsFolder\\{source_id}")));
        } else {
            let process = source_id.rsplit(['\\', '/']).next().unwrap_or(source_id);
            activate_process(process);
        }
    }

    fn app_window_style(style: u32) -> bool {
        style & WS_EX_APPWINDOW.0 != 0 || style & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) == 0
    }

    // WebView2's off-screen composition window has WS_VISIBLE and the HTML
    // title. Filter it before grouping by process or interpreting its title.
    fn is_app_window(hwnd: HWND) -> bool {
        unsafe {
            IsWindowVisible(hwnd).as_bool()
                && app_window_style(GetWindowLongW(hwnd, GWL_EXSTYLE) as u32)
        }
    }

    #[test]
    fn wallpaper_helper_is_not_an_edge_window() {
        // Observed GWL_EXSTYLE of the wallpaper's Chrome_WidgetWin_1.
        assert!(!app_window_style(0x0828_0080));
        assert!(!app_window_style(WS_EX_TOOLWINDOW.0));
        assert!(!app_window_style(WS_EX_NOACTIVATE.0));
        // A normal Edge window shares the class but can be activated.
        assert!(app_window_style(0));
        assert!(app_window_style(0x0020_0100));
        assert!(app_window_style(WS_EX_APPWINDOW.0 | WS_EX_NOACTIVATE.0));
    }

    fn visible_window_titles() -> Vec<String> {
        unsafe extern "system" fn collect_title(hwnd: HWND, lparam: LPARAM) -> BOOL {
            if !is_app_window(hwnd) {
                return true.into();
            }

            let mut buffer = [0u16; 512];
            let length = GetWindowTextW(hwnd, &mut buffer);
            if length > 0 {
                let titles = &mut *(lparam.0 as *mut Vec<String>);
                titles.push(String::from_utf16_lossy(&buffer[..length as usize]));
            }
            true.into()
        }

        let mut titles = Vec::new();
        unsafe {
            let _ = EnumWindows(
                Some(collect_title),
                LPARAM(&mut titles as *mut Vec<String> as isize),
            );
        }
        titles
    }

    fn visible_windows_by_process() -> Vec<(String, Vec<String>)> {
        unsafe extern "system" fn collect_window(hwnd: HWND, lparam: LPARAM) -> BOOL {
            if !is_app_window(hwnd) {
                return true.into();
            }

            let mut buffer = [0u16; 512];
            let length = GetWindowTextW(hwnd, &mut buffer);
            if length <= 0 {
                return true.into();
            }

            let mut process_id = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut process_id));
            if process_id != 0 {
                let windows = &mut *(lparam.0 as *mut Vec<(u32, String)>);
                windows.push((
                    process_id,
                    String::from_utf16_lossy(&buffer[..length as usize]),
                ));
            }
            true.into()
        }

        let mut windows = Vec::new();
        unsafe {
            let _ = EnumWindows(
                Some(collect_window),
                LPARAM(&mut windows as *mut Vec<(u32, String)> as isize),
            );
        }

        let script = r#"
            Get-Process -ErrorAction SilentlyContinue |
              ForEach-Object { "$($_.Id)`t$($_.ProcessName)" }
        "#;
        let Ok(output) = Command::new("powershell")
            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", script])
            .output()
        else {
            return Vec::new();
        };

        let process_names: Vec<(u32, String)> = String::from_utf8_lossy(&output.stdout)
            .lines()
            .filter_map(|line| {
                let (id, name) = line.split_once('\t')?;
                Some((id.trim().parse().ok()?, name.trim().to_owned()))
            })
            .collect();

        let mut grouped: Vec<(String, Vec<String>)> = Vec::new();
        for (process_id, title) in windows {
            let Some((_, process_name)) = process_names
                .iter()
                .find(|(candidate_id, _)| *candidate_id == process_id)
            else {
                continue;
            };

            if let Some((_, titles)) = grouped
                .iter_mut()
                .find(|(name, _)| name.eq_ignore_ascii_case(process_name))
            {
                titles.push(title);
            } else {
                grouped.push((process_name.clone(), vec![title]));
            }
        }
        grouped
    }

    pub fn activate_process(process_name: &str) {
        let process = process_name.trim_end_matches(".exe");
        let script = format!(
            "$p = Get-Process -Name '{}' -ErrorAction SilentlyContinue | Select-Object -First 1; if ($p) {{ (New-Object -ComObject WScript.Shell).AppActivate($p.Id) | Out-Null }}",
            process.replace('\'', "''")
        );
        let _ = Command::new("powershell")
            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &script])
            .spawn();
    }

    pub fn activate_window(title: &str) {
        let script = format!(
            "(New-Object -ComObject WScript.Shell).AppActivate('{}') | Out-Null",
            title.replace('\'', "''")
        );
        let _ = Command::new("powershell")
            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &script])
            .spawn();
    }

    pub fn media_previous(media: &MediaSnapshot) {
        control_media(media, |session| {
            let _ = session
                .TrySkipPreviousAsync()
                .and_then(|operation| operation.get());
        });
    }

    pub fn media_play_pause(media: &MediaSnapshot) {
        control_media(media, |session| {
            let _ = session
                .TryTogglePlayPauseAsync()
                .and_then(|operation| operation.get());
        });
    }

    pub fn media_next(media: &MediaSnapshot) {
        control_media(media, |session| {
            let _ = session
                .TrySkipNextAsync()
                .and_then(|operation| operation.get());
        });
    }

    fn control_media(
        media: &MediaSnapshot,
        action: impl FnOnce(GlobalSystemMediaTransportControlsSession) + Send + 'static,
    ) {
        let Some(session) = media.session.clone() else {
            return;
        };
        thread::spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            action(session);
        });
    }

    pub(super) fn application_icon(path: &PathBuf) -> Option<ColorImage> {
        let target = shortcut_target(path).unwrap_or_else(|| path.clone());
        icon_for_path(&target, 64).or_else(|| icon_for_path(path, 64))
    }

    fn icon_for_path(path: &PathBuf, size: i32) -> Option<ColorImage> {
        let wide_path = wide(path.as_os_str());
        let mut info = SHFILEINFOW::default();

        let result = unsafe {
            SHGetFileInfoW(
                PCWSTR(wide_path.as_ptr()),
                FILE_FLAGS_AND_ATTRIBUTES(0),
                Some(&mut info),
                size_of::<SHFILEINFOW>() as u32,
                SHGFI_ICON | SHGFI_LARGEICON,
            )
        };

        if result == 0 || info.hIcon.0.is_null() {
            return None;
        }

        let image = unsafe { hicon_to_color_image(info.hIcon, size) };
        unsafe {
            let _ = DestroyIcon(info.hIcon);
        }
        image.map(|image| shape_shortcut_icon(path, image))
    }

    fn shortcut_target(path: &PathBuf) -> Option<PathBuf> {
        let wide_path = wide(path.as_os_str());
        let mut target = [0u16; 1024];
        let mut find_data = WIN32_FIND_DATAW::default();

        unsafe {
            let link: IShellLinkW =
                CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
            let persist: IPersistFile = link.cast().ok()?;
            persist.Load(PCWSTR(wide_path.as_ptr()), STGM_READ).ok()?;
            link.GetPath(&mut target, &mut find_data, SLGP_RAWPATH.0 as u32)
                .ok()?;
        }

        let len = target
            .iter()
            .position(|value| *value == 0)
            .unwrap_or(target.len());
        if len == 0 {
            return None;
        }

        Some(PathBuf::from(String::from_utf16_lossy(&target[..len])))
    }

    fn fallback_desktop_icon(is_dir: bool) -> Option<ColorImage> {
        if is_dir {
            std::env::var_os("WINDIR")
                .map(PathBuf::from)
                .map(|path| path.join("explorer.exe"))
                .and_then(|path| icon_for_path(&path, 64))
        } else {
            std::env::var_os("WINDIR")
                .map(PathBuf::from)
                .map(|path| path.join("System32").join("shell32.dll"))
                .and_then(|path| icon_for_path(&path, 64))
        }
    }

    unsafe fn hicon_to_color_image(
        icon: windows::Win32::UI::WindowsAndMessaging::HICON,
        size: i32,
    ) -> Option<ColorImage> {
        let screen = GetDC(HWND(null_mut()));
        if screen.0.is_null() {
            return None;
        }

        let mem_dc = CreateCompatibleDC(screen);
        if mem_dc.0.is_null() {
            ReleaseDC(HWND(null_mut()), screen);
            return None;
        }

        let mut bits = null_mut();
        let bitmap_info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size,
                biHeight: -size,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let bitmap = match CreateDIBSection(
            mem_dc,
            &bitmap_info,
            DIB_RGB_COLORS,
            &mut bits,
            HANDLE(null_mut()),
            0,
        ) {
            Ok(bitmap) => bitmap,
            Err(_) => {
                let _ = DeleteDC(mem_dc);
                ReleaseDC(HWND(null_mut()), screen);
                return None;
            }
        };

        let old_object = SelectObject(mem_dc, bitmap);
        let draw_result = DrawIconEx(mem_dc, 0, 0, icon, size, size, 0, None, DI_NORMAL);
        if draw_result.is_err() || bits.is_null() {
            SelectObject(mem_dc, old_object);
            let _ = DeleteObject(bitmap);
            let _ = DeleteDC(mem_dc);
            ReleaseDC(HWND(null_mut()), screen);
            return None;
        }

        let byte_len = (size * size * 4) as usize;
        let bgra = std::slice::from_raw_parts(bits as *const u8, byte_len);
        let mut rgba = Vec::with_capacity(byte_len);
        for pixel in bgra.chunks_exact(4) {
            rgba.extend_from_slice(&[pixel[2], pixel[1], pixel[0], pixel[3]]);
        }

        if rgba.chunks_exact(4).all(|pixel| pixel[3] == 0) {
            for pixel in rgba.chunks_exact_mut(4) {
                if pixel[0] != 0 || pixel[1] != 0 || pixel[2] != 0 {
                    pixel[3] = 255;
                }
            }
        }

        SelectObject(mem_dc, old_object);
        let _ = DeleteObject(bitmap);
        let _ = DeleteDC(mem_dc);
        ReleaseDC(HWND(null_mut()), screen);

        Some(ColorImage::from_rgba_unmultiplied(
            [size as usize, size as usize],
            &rgba,
        ))
    }

    pub fn close_window(title: &str) {
        struct CloseRequest<'a> {
            title: &'a str,
        }

        unsafe extern "system" fn close_matching_window(hwnd: HWND, lparam: LPARAM) -> BOOL {
            if !is_app_window(hwnd) {
                return true.into();
            }
            let request = &*(lparam.0 as *const CloseRequest<'_>);
            let mut buffer = [0u16; 512];
            let length = GetWindowTextW(hwnd, &mut buffer);
            if length > 0 && String::from_utf16_lossy(&buffer[..length as usize]) == request.title {
                let _ = PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
                return false.into();
            }
            true.into()
        }

        let request = CloseRequest { title };
        unsafe {
            let _ = EnumWindows(
                Some(close_matching_window),
                LPARAM(&request as *const CloseRequest<'_> as isize),
            );
        }
    }

    fn wide(value: &OsStr) -> Vec<u16> {
        value.encode_wide().chain(std::iter::once(0)).collect()
    }
}

#[cfg(not(windows))]
mod platform {
    use super::*;

    pub struct SystemShortcut {
        pub name: String,
        pub path: PathBuf,
        pub icon: Option<ColorImage>,
    }

    pub fn taskbar_shortcuts() -> Vec<SystemShortcut> {
        Vec::new()
    }

    pub fn desktop_items() -> Option<Vec<DesktopItemData>> {
        Some(Vec::new())
    }

    pub fn delete_paths(_paths: &[PathBuf]) {}

    pub fn move_paths_to_folder(_paths: &[PathBuf], _folder: &PathBuf) {}

    pub fn open_with_app(_app_path: &PathBuf, _paths: &[PathBuf]) {}

    pub fn taskbar_signature() -> Vec<PathBuf> {
        Vec::new()
    }

    pub fn open_path(_path: &PathBuf) {}

    pub fn known_folder_path(_name: &str) -> Option<PathBuf> {
        None
    }

    pub fn system_drives() -> Vec<SystemDriveInfo> {
        Vec::new()
    }

    pub fn install_start_key_hook() {}
    pub fn start_key_held() -> bool {
        false
    }

    pub fn take_start_key_press() -> bool {
        false
    }

    pub fn shut_down() {}

    pub fn restart() {}

    pub fn suspend() {}

    pub fn wifi_icon() -> Option<system_icons::Wifi> { None }

    pub fn open_wifi_flyout() {}

    pub fn open_wifi_settings() {}

    pub fn open_bluetooth_settings() {}

    pub fn system_notifications() -> NotificationPoll {
        NotificationPoll {
            access_allowed: false,
            items: Vec::new(),
        }
    }

    pub fn clear_notifications() {}

    pub fn activate_notification(_target: NotificationTarget) {}

    pub fn background_apps() -> Vec<BackgroundAppData> {
        Vec::new()
    }

    pub fn running_taskbar_apps() -> Vec<RunningTaskbarAppData> {
        Vec::new()
    }

    pub fn set_brightness(_value: f32) {}

    pub fn set_volume(_value: f32) {}

    pub fn battery_status() -> Option<system_icons::Battery> {
        None
    }

    pub fn running_music_app() -> Option<MusicProcess> {
        None
    }

    pub fn media_snapshot() -> Option<MediaSnapshot> {
        None
    }

    pub fn seek_media(_media: &MediaSnapshot, _position: i64) {}

    pub fn activate_media_app(_source_id: &str) {}

    pub fn activate_process(_process_name: &str) {}

    pub fn activate_window(_title: &str) {}

    pub fn close_window(_title: &str) {}

    pub fn media_previous(_media: &MediaSnapshot) {}

    pub fn media_play_pause(_media: &MediaSnapshot) {}

    pub fn media_next(_media: &MediaSnapshot) {}
}
