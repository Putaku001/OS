//! Native Media Foundation video and composited WebView2 GIF/HTML wallpaper.
//! The desktop receives only the latest decoded frame, never a queue of frames.

use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};

use crate::wallpapers::WallpaperKind;
use eframe::egui::{ColorImage, Context};

type Frame = Result<ColorImage, String>;

#[cfg(windows)]
#[path = "native_video.rs"]
mod native_video;
#[cfg(windows)]
#[path = "web_surface.rs"]
mod web_surface;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum WallpaperInput {
    Move([f32; 2]),
    Button {
        position: [f32; 2],
        button: u8,
        pressed: bool,
    },
    Wheel {
        position: [f32; 2],
        delta: [f32; 2],
    },
    Leave,
}

#[derive(Clone, Copy)]
struct Controls {
    size: [u32; 2],
    paused: bool,
}

struct Shared {
    frame: Mutex<Option<Frame>>,
    controls: Mutex<Controls>,
    stopped: AtomicBool,
    finished: AtomicBool,
    input: Mutex<Vec<WallpaperInput>>,
    preview_size: Option<[u32; 2]>,
}

pub(crate) struct WallpaperPlayer {
    shared: Arc<Shared>,
    interactive: bool,
}

impl WallpaperPlayer {
    pub fn start(path: PathBuf, kind: WallpaperKind, size: [u32; 2], ctx: Context) -> Self {
        Self::start_with_preview(path, kind, size, ctx, false)
    }

    pub fn start_preview(path: PathBuf, kind: WallpaperKind, size: [u32; 2], ctx: Context) -> Self {
        Self::start_with_preview(path, kind, size, ctx, true)
    }

    fn start_with_preview(
        path: PathBuf,
        kind: WallpaperKind,
        size: [u32; 2],
        ctx: Context,
        preview: bool,
    ) -> Self {
        let shared = Arc::new(Shared {
            frame: Mutex::new(None),
            controls: Mutex::new(Controls {
                size: bounded_size(size),
                paused: false,
            }),
            stopped: AtomicBool::new(false),
            finished: AtomicBool::new(false),
            input: Mutex::new(Vec::new()),
            preview_size: preview.then_some(bounded_size(size)),
        });
        let worker = shared.clone();
        if let Err(error) = std::thread::Builder::new()
            .name("MBS wallpaper".into())
            .spawn(move || {
                #[cfg(windows)]
                let result = if kind == WallpaperKind::Video {
                    native_video::run(&path, &worker, &ctx)
                } else {
                    windows_player::run(&path, kind, &worker, &ctx)
                };
                #[cfg(not(windows))]
                let result: Result<(), String> = {
                    let _ = (path, kind);
                    Err("Este reproductor de fondos necesita Windows.".into())
                };
                if let Err(error) = result {
                    if !worker.stopped.load(Ordering::Acquire) {
                        publish(&worker, &ctx, Err(error));
                    }
                }
                worker.finished.store(true, Ordering::Release);
            })
        {
            *shared.frame.lock().unwrap_or_else(|e| e.into_inner()) =
                Some(Err(format!("No se pudo iniciar el fondo: {error}")));
            shared.finished.store(true, Ordering::Release);
        }
        Self {
            shared,
            interactive: kind == WallpaperKind::Web,
        }
    }

    pub fn follows_display_refresh(&self) -> bool {
        !self.shared.finished.load(Ordering::Acquire)
    }

    pub fn is_interactive(&self) -> bool {
        self.interactive
    }

    pub fn send_input(&self, input: WallpaperInput) {
        if !self.interactive {
            return;
        }
        let mut events = self
            .shared
            .input
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if matches!(input, WallpaperInput::Move(_))
            && events
                .last()
                .is_some_and(|event| matches!(event, WallpaperInput::Move(_)))
        {
            *events.last_mut().unwrap() = input;
        } else if events.len() < 256 {
            events.push(input);
        }
    }

    pub fn take_frame(&mut self) -> Option<Frame> {
        self.shared
            .frame
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take()
    }

    pub fn resize(&mut self, size: [u32; 2]) {
        self.shared
            .controls
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .size = bounded_size(size);
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.shared
            .controls
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .paused = paused;
    }
}

impl Drop for WallpaperPlayer {
    fn drop(&mut self) {
        // Never join a browser COM call from the egui thread. The worker checks
        // cancellation while pumping and closes its own controller/window.
        self.shared.stopped.store(true, Ordering::Release);
    }
}

fn bounded_size([width, height]: [u32; 2]) -> [u32; 2] {
    let width = width.max(1);
    let height = height.max(1);
    let scale = (1920.0 / width as f64).min(1080.0 / height as f64).min(1.0);
    [
        (width as f64 * scale).round().max(1.0) as u32,
        (height as f64 * scale).round().max(1.0) as u32,
    ]
}

fn publish(shared: &Shared, ctx: &Context, frame: Frame) {
    *shared
        .frame
        .lock()
        .unwrap_or_else(|error| error.into_inner()) = Some(frame);
    ctx.request_repaint();
}

fn encoded_filename(path: &Path) -> Result<String, String> {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| "El nombre del fondo no se puede representar como URL.".to_owned())?;
    let mut encoded = String::new();
    for byte in name.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            encoded.push(byte as char);
        } else {
            use std::fmt::Write;
            let _ = write!(encoded, "%{byte:02X}");
        }
    }
    Ok(encoded)
}

fn media_document(kind: WallpaperKind, source: &str) -> String {
    let element = if kind == WallpaperKind::Video {
        format!(r#"<video autoplay loop muted playsinline preload="auto" src="{source}"></video>"#)
    } else {
        format!(r#"<img src="{source}">"#)
    };
    format!(
        r#"<!doctype html><html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><style>html,body{{margin:0;width:100%;height:100%;overflow:hidden;background:#101722}}img,video{{display:block;width:100%;height:100%;object-fit:cover;pointer-events:none}}</style></head><body>{element}</body></html>"#
    )
}

#[cfg(windows)]
mod windows_player {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::hash::{DefaultHasher, Hash, Hasher};
    use std::rc::Rc;
    use std::result::Result;
    use std::time::{Duration, Instant};

    use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
    use windows::{
        core::{w, Interface, PCWSTR},
        Win32::{
            Foundation::{BOOL, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
            System::{
                Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED},
                LibraryLoader::GetModuleHandleW,
                WinRT::EventRegistrationToken,
            },
            UI::WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, PeekMessageW,
                RegisterClassW, SetWindowPos, TranslateMessage, MSG, PM_REMOVE, SWP_NOACTIVATE,
                SWP_NOZORDER, WNDCLASSW, WS_DISABLED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
            },
        },
    };

    type Pending<T> = Rc<RefCell<Option<Result<T, String>>>>;

    struct Apartment;

    impl Drop for Apartment {
        fn drop(&mut self) {
            unsafe { CoUninitialize() };
        }
    }

    struct HostWindow(HWND);

    impl Drop for HostWindow {
        fn drop(&mut self) {
            let _ = unsafe { DestroyWindow(self.0) };
        }
    }

    struct Controller(ICoreWebView2Controller, ICoreWebView2CompositionController);

    impl Drop for Controller {
        fn drop(&mut self) {
            let _ = unsafe { self.0.Close() };
        }
    }

    unsafe extern "system" fn window_proc(
        window: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        DefWindowProcW(window, message, wparam, lparam)
    }

    fn wide(value: &str) -> Vec<u16> {
        value.encode_utf16().chain(Some(0)).collect()
    }

    fn pump() {
        let mut message = MSG::default();
        unsafe {
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }

    fn wait<T>(pending: &Pending<T>, shared: &Shared, timeout: Duration) -> Result<T, String> {
        let deadline = Instant::now() + timeout;
        loop {
            if shared.stopped.load(Ordering::Acquire) {
                return Err("Fondo detenido.".into());
            }
            if let Some(value) = pending.borrow_mut().take() {
                return value;
            }
            if Instant::now() >= deadline {
                return Err("El motor del fondo no respondió a tiempo.".into());
            }
            pump();
            std::thread::sleep(Duration::from_millis(4));
        }
    }

    fn create_host(size: [u32; 2]) -> Result<HostWindow, String> {
        unsafe {
            let instance = GetModuleHandleW(None).map_err(|error| error.to_string())?;
            let class = WNDCLASSW {
                lpfnWndProc: Some(window_proc),
                hInstance: instance.into(),
                lpszClassName: w!("MBSWallpaperSurface"),
                ..Default::default()
            };
            // RegisterClassW returning zero is expected for a subsequent player
            // in the same process; the class keeps its static window procedure.
            RegisterClassW(&class);
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                w!("MBSWallpaperSurface"),
                w!("MBS wallpaper renderer"),
                // Only the composition visual is rendered. The Win32 host
                // stays hidden and never takes focus or a taskbar slot.
                WS_POPUP | WS_DISABLED,
                -32000,
                -32000,
                size[0] as i32,
                size[1] as i32,
                None,
                None,
                instance,
                None,
            )
            .map(HostWindow)
            .map_err(|error| error.to_string())
        }
    }

    fn environment(shared: &Shared) -> Result<ICoreWebView2Environment, String> {
        let directory = crate::wallpapers::config_directory()?.join("webview-wallpapers");
        std::fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
        let folder = wide(&directory.to_string_lossy());
        let options = CoreWebView2EnvironmentOptions::default();
        unsafe {
            options.set_additional_browser_arguments(
                "--autoplay-policy=no-user-gesture-required --mute-audio --disable-background-timer-throttling --disable-renderer-backgrounding --disable-backgrounding-occluded-windows --disable-features=CalculateNativeWinOcclusion".into(),
            );
        }
        let options: ICoreWebView2EnvironmentOptions = options.into();
        let pending: Pending<ICoreWebView2Environment> = Rc::new(RefCell::new(None));
        let callback = pending.clone();
        unsafe {
            CreateCoreWebView2EnvironmentWithOptions(
                PCWSTR::null(),
                PCWSTR(folder.as_ptr()),
                &options,
                &CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(
                    move |result, env| {
                        *callback.borrow_mut() =
                            Some(result.map_err(|error| error.to_string()).and_then(|_| {
                                env.ok_or_else(|| "WebView2 no devolvió un entorno.".into())
                            }));
                        Ok(())
                    },
                )),
            )
            .map_err(|error| format!("No se pudo iniciar WebView2: {error}"))?;
        }
        wait(&pending, shared, Duration::from_secs(20))
    }

    fn controller(
        environment: &ICoreWebView2Environment,
        host: HWND,
        shared: &Shared,
    ) -> Result<Controller, String> {
        let pending: Pending<ICoreWebView2CompositionController> = Rc::new(RefCell::new(None));
        let callback = pending.clone();
        let handler = CreateCoreWebView2CompositionControllerCompletedHandler::create(Box::new(
            move |result, controller| {
                *callback.borrow_mut() =
                    Some(result.map_err(|error| error.to_string()).and_then(|_| {
                        controller.ok_or_else(|| "WebView2 no devolvió un controlador.".into())
                    }));
                Ok(())
            },
        ));
        unsafe {
            let modern: ICoreWebView2Environment10 =
                environment.cast().map_err(|error| error.to_string())?;
            let options = modern
                .CreateCoreWebView2ControllerOptions()
                .map_err(|error| error.to_string())?;
            options
                .SetIsInPrivateModeEnabled(true)
                .map_err(|error| error.to_string())?;
            modern
                .CreateCoreWebView2CompositionControllerWithOptions(host, &options, &handler)
                .map_err(|error| error.to_string())?;
        }
        let composition = wait(&pending, shared, Duration::from_secs(20))?;
        let controller = composition.cast().map_err(|error| error.to_string())?;
        Ok(Controller(controller, composition))
    }

    fn configure(
        webview: &ICoreWebView2,
        host_name: &str,
        generated_media: bool,
    ) -> Result<(), String> {
        unsafe {
            let settings = webview.Settings().map_err(|error| error.to_string())?;
            settings
                .SetAreDefaultContextMenusEnabled(false)
                .map_err(|error| error.to_string())?;
            settings
                .SetAreDevToolsEnabled(false)
                .map_err(|error| error.to_string())?;
            settings
                .SetAreHostObjectsAllowed(false)
                .map_err(|error| error.to_string())?;
            settings
                .SetIsWebMessageEnabled(false)
                .map_err(|error| error.to_string())?;
            settings
                .SetIsStatusBarEnabled(false)
                .map_err(|error| error.to_string())?;
            if let Ok(sound) = webview.cast::<ICoreWebView2_8>() {
                let _ = sound.SetIsMuted(true);
            }
            let mut token = EventRegistrationToken::default();
            webview
                .add_NewWindowRequested(
                    &NewWindowRequestedEventHandler::create(Box::new(|_, args| {
                        if let Some(args) = args {
                            args.SetHandled(true)?;
                        }
                        Ok(())
                    })),
                    &mut token,
                )
                .map_err(|error| error.to_string())?;
            webview
                .add_PermissionRequested(
                    &PermissionRequestedEventHandler::create(Box::new(|_, args| {
                        if let Some(args) = args {
                            args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY)?;
                        }
                        Ok(())
                    })),
                    &mut token,
                )
                .map_err(|error| error.to_string())?;
            if let Ok(downloads) = webview.cast::<ICoreWebView2_4>() {
                downloads
                    .add_DownloadStarting(
                        &DownloadStartingEventHandler::create(Box::new(|_, args| {
                            if let Some(args) = args {
                                args.SetCancel(true)?;
                                args.SetHandled(true)?;
                            }
                            Ok(())
                        })),
                        &mut token,
                    )
                    .map_err(|error| error.to_string())?;
            }
            let allowed = format!("https://{host_name}/");
            webview
                .add_NavigationStarting(
                    &NavigationStartingEventHandler::create(Box::new(move |_, args| {
                        if let Some(args) = args {
                            let mut uri = windows::core::PWSTR::null();
                            args.Uri(&mut uri)?;
                            let uri = CoTaskMemPWSTR::from(uri).to_string();
                            #[cfg(debug_assertions)]
                            if std::env::args().any(|arg| arg.starts_with("--mbs-wallpaper-check="))
                            {
                                eprintln!(
                                    "MBS_WALLPAPER_NAV starting={:?}",
                                    uri.chars().take(160).collect::<String>()
                                );
                            }
                            let own_document = generated_media
                                && uri.starts_with("data:text/html;charset=utf-8;base64,");
                            if uri != "about:blank" && !uri.starts_with(&allowed) && !own_document {
                                args.SetCancel(true)?;
                            }
                        }
                        Ok(())
                    })),
                    &mut token,
                )
                .map_err(|error| error.to_string())?;
        }
        Ok(())
    }

    fn resize(controller: &Controller, host: HWND, size: [u32; 2]) -> Result<(), String> {
        unsafe {
            SetWindowPos(
                host,
                None,
                -32000,
                -32000,
                size[0] as i32,
                size[1] as i32,
                SWP_NOACTIVATE | SWP_NOZORDER,
            )
            .map_err(|error| error.to_string())?;
            controller
                .0
                .SetBounds(RECT {
                    left: 0,
                    top: 0,
                    right: size[0] as i32,
                    bottom: size[1] as i32,
                })
                .map_err(|error| error.to_string())?;
            if let Ok(dpi) = controller.0.cast::<ICoreWebView2Controller3>() {
                let _ = dpi.SetShouldDetectMonitorScaleChanges(false);
                let _ = dpi.SetRasterizationScale(1.0);
            }
        }
        Ok(())
    }

    fn send_mouse(
        controller: &ICoreWebView2CompositionController,
        input: WallpaperInput,
        size: [u32; 2],
        buttons: &mut i32,
    ) -> Result<(), String> {
        let (kind, position, data) = match input {
            WallpaperInput::Move(position) => (COREWEBVIEW2_MOUSE_EVENT_KIND_MOVE, position, 0),
            WallpaperInput::Leave => (COREWEBVIEW2_MOUSE_EVENT_KIND_LEAVE, [0.0, 0.0], 0),
            WallpaperInput::Wheel { position, delta } => {
                let (kind, amount) = if delta[1] != 0.0 {
                    (COREWEBVIEW2_MOUSE_EVENT_KIND_WHEEL, delta[1])
                } else {
                    (COREWEBVIEW2_MOUSE_EVENT_KIND_HORIZONTAL_WHEEL, delta[0])
                };
                (kind, position, amount.round() as i32 as u32)
            }
            WallpaperInput::Button {
                position,
                button,
                pressed,
            } => {
                let (down, up, mask) = match button {
                    1 => (
                        COREWEBVIEW2_MOUSE_EVENT_KIND_RIGHT_BUTTON_DOWN,
                        COREWEBVIEW2_MOUSE_EVENT_KIND_RIGHT_BUTTON_UP,
                        COREWEBVIEW2_MOUSE_EVENT_VIRTUAL_KEYS_RIGHT_BUTTON.0,
                    ),
                    2 => (
                        COREWEBVIEW2_MOUSE_EVENT_KIND_MIDDLE_BUTTON_DOWN,
                        COREWEBVIEW2_MOUSE_EVENT_KIND_MIDDLE_BUTTON_UP,
                        COREWEBVIEW2_MOUSE_EVENT_VIRTUAL_KEYS_MIDDLE_BUTTON.0,
                    ),
                    _ => (
                        COREWEBVIEW2_MOUSE_EVENT_KIND_LEFT_BUTTON_DOWN,
                        COREWEBVIEW2_MOUSE_EVENT_KIND_LEFT_BUTTON_UP,
                        COREWEBVIEW2_MOUSE_EVENT_VIRTUAL_KEYS_LEFT_BUTTON.0,
                    ),
                };
                if pressed {
                    *buttons |= mask;
                } else {
                    *buttons &= !mask;
                }
                (if pressed { down } else { up }, position, 0)
            }
        };
        unsafe {
            controller.SendMouseInput(
                kind,
                COREWEBVIEW2_MOUSE_EVENT_VIRTUAL_KEYS(*buttons),
                data,
                POINT {
                    x: (position[0] * size[0] as f32).round() as i32,
                    y: (position[1] * size[1] as f32).round() as i32,
                },
            )
        }
        .map_err(|error| error.to_string())
    }

    pub(super) fn run(
        path: &Path,
        kind: WallpaperKind,
        shared: &Shared,
        ctx: &Context,
    ) -> Result<(), String> {
        if !path.is_file() {
            return Err("No se encontró el archivo del fondo.".into());
        }
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED)
                .ok()
                .map_err(|error| error.to_string())?;
        }
        let _apartment = Apartment;
        let mut controls = *shared
            .controls
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        // The newly created controller starts visible. Apply a pause requested
        // during initialization as a real transition in the first pump cycle.
        controls.paused = false;
        let host = create_host(controls.size)?;
        let mut surface = web_surface::WebSurface::new(controls.size)
            .map_err(|error| format!("No se pudo crear la superficie HTML: {error}"))?;
        let environment = environment(shared)?;
        let controller = controller(&environment, host.0, shared)?;
        unsafe {
            let root: windows::core::IUnknown =
                surface.root.cast().map_err(|error| error.to_string())?;
            controller
                .1
                .SetRootVisualTarget(&root)
                .map_err(|error| error.to_string())?;
        }
        resize(&controller, host.0, controls.size)?;
        unsafe {
            controller
                .0
                .SetIsVisible(true)
                .map_err(|error| error.to_string())?;
        }
        let webview = unsafe {
            controller
                .0
                .CoreWebView2()
                .map_err(|error| error.to_string())?
        };
        let parent = path
            .parent()
            .ok_or_else(|| "La ruta del fondo no tiene carpeta.".to_owned())?;
        let mut hash = DefaultHasher::new();
        parent.hash(&mut hash);
        let host_name = format!("mbs-wallpaper-{:016x}.invalid", hash.finish());
        configure(&webview, &host_name, kind != WallpaperKind::Web)?;
        let mapping: ICoreWebView2_3 = webview.cast().map_err(|error| error.to_string())?;
        let host_string = wide(&host_name);
        let folder = wide(&parent.to_string_lossy());
        unsafe {
            mapping
                .SetVirtualHostNameToFolderMapping(
                    PCWSTR(host_string.as_ptr()),
                    PCWSTR(folder.as_ptr()),
                    COREWEBVIEW2_HOST_RESOURCE_ACCESS_KIND_DENY_CORS,
                )
                .map_err(|error| error.to_string())?;
        }
        let loaded = Rc::new(Cell::new(false));
        let navigation_error = Rc::new(RefCell::new(None::<String>));
        let loaded_callback = loaded.clone();
        let error_callback = navigation_error.clone();
        unsafe {
            let mut token = EventRegistrationToken::default();
            webview
                .add_NavigationCompleted(
                    &NavigationCompletedEventHandler::create(Box::new(move |_, args| {
                        if let Some(args) = args {
                            let mut success = BOOL::default();
                            args.IsSuccess(&mut success)?;
                            if success.as_bool() {
                                loaded_callback.set(true);
                            } else {
                                let mut status = COREWEBVIEW2_WEB_ERROR_STATUS::default();
                                let _ = args.WebErrorStatus(&mut status);
                                *error_callback.borrow_mut() = Some(
                                    format!("No se pudo cargar el archivo del fondo en WebView2 ({status:?})."),
                                );
                            }
                        }
                        Ok(())
                    })),
                    &mut token,
                )
                .map_err(|error| error.to_string())?;
            let source = format!("https://{host_name}/{}", encoded_filename(path)?);
            let document = if kind == WallpaperKind::Web {
                source
            } else {
                media_document(kind, &source)
            };
            let document = wide(&document);
            if kind == WallpaperKind::Web {
                webview
                    .Navigate(PCWSTR(document.as_ptr()))
                    .map_err(|error| error.to_string())?;
            } else {
                webview
                    .NavigateToString(PCWSTR(document.as_ptr()))
                    .map_err(|error| error.to_string())?;
            }
        }
        let started = Instant::now();
        let mut ready_at = None;
        let mut mouse_buttons = 0;
        while !shared.stopped.load(Ordering::Acquire) {
            pump();
            if let Some(error) = navigation_error.borrow_mut().take() {
                return Err(error);
            }
            if !loaded.get() && started.elapsed() > Duration::from_secs(20) {
                return Err("El archivo del fondo no terminó de cargar.".into());
            }
            let requested = *shared
                .controls
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            if requested.size != controls.size {
                resize(&controller, host.0, requested.size)?;
                surface
                    .resize(requested.size)
                    .map_err(|error| error.to_string())?;
                controls.size = requested.size;
            }
            if requested.paused != controls.paused {
                unsafe {
                    if requested.paused {
                        let script =
                            wide("document.querySelectorAll('video,audio').forEach(v=>v.pause())");
                        let _ = webview.ExecuteScript(
                            PCWSTR(script.as_ptr()),
                            &ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(()))),
                        );
                        let _ = controller.0.SetIsVisible(false);
                        let _ = mapping.TrySuspend(&TrySuspendCompletedHandler::create(Box::new(
                            |_, _| Ok(()),
                        )));
                    } else {
                        let _ = mapping.Resume();
                        let _ = controller.0.SetIsVisible(true);
                        let script = wide("document.querySelectorAll('video').forEach(v=>{v.muted=true;v.play().catch(()=>{})})");
                        let _ = webview.ExecuteScript(
                            PCWSTR(script.as_ptr()),
                            &ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(()))),
                        );
                    }
                }
                controls.paused = requested.paused;
            }
            if loaded.get() {
                let ready = ready_at.get_or_insert_with(Instant::now);
                let events = std::mem::take(
                    &mut *shared
                        .input
                        .lock()
                        .unwrap_or_else(|error| error.into_inner()),
                );
                for event in events {
                    send_mouse(&controller.1, event, controls.size, &mut mouse_buttons)?;
                }
                if !controls.paused && ready.elapsed() >= Duration::from_millis(150) {
                    if let Some(frame) = surface
                        .take_frame()
                        .map_err(|error| format!("No se pudo leer el fondo HTML: {error}"))?
                    {
                        publish(shared, ctx, Ok(frame));
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(if controls.paused { 16 } else { 4 }));
        }
        Ok(())
    }
}

#[cfg(debug_assertions)]
pub(crate) fn run_diagnostics_if_requested() -> bool {
    let Some(path) = std::env::args().find_map(|arg| {
        arg.strip_prefix("--mbs-wallpaper-check=")
            .map(PathBuf::from)
    }) else {
        return false;
    };
    let output = std::env::args()
        .find_map(|arg| {
            arg.strip_prefix("--mbs-wallpaper-check-output=")
                .map(PathBuf::from)
        })
        .unwrap_or_else(|| std::env::temp_dir().join("mbs-wallpaper-check"));
    if let Err(error) = run_diagnostic(&path, &output) {
        eprintln!("MBS_WALLPAPER_CHECK error={error}");
        std::process::exit(2);
    }
    true
}

#[cfg(debug_assertions)]
fn run_diagnostic(path: &Path, output: &Path) -> Result<(), String> {
    use std::collections::HashSet;
    use std::hash::{DefaultHasher, Hash, Hasher};
    use std::time::{Duration, Instant};
    let kind =
        crate::wallpapers::classify(path).ok_or_else(|| "Formato no compatible.".to_owned())?;
    let size = std::env::args()
        .find_map(|arg| {
            let (width, height) = arg
                .strip_prefix("--mbs-wallpaper-check-size=")?
                .split_once('x')?;
            Some([width.parse().ok()?, height.parse().ok()?])
        })
        .unwrap_or([640, 360]);
    let preview = std::env::args().any(|arg| arg == "--mbs-wallpaper-check-preview");
    let mut player = if preview {
        WallpaperPlayer::start_preview(path.to_path_buf(), kind, size, Context::default())
    } else {
        WallpaperPlayer::start(path.to_path_buf(), kind, size, Context::default())
    };
    let check_input = std::env::args().any(|arg| arg == "--mbs-wallpaper-check-input");
    let mut input_sent = false;
    let mut click_verified = false;
    let started = Instant::now();
    let mut warmup = None;
    let mut first = None;
    let mut last = None;
    let mut hashes = HashSet::new();
    let mut frames = 0;
    let performance = std::env::args().any(|arg| arg == "--mbs-wallpaper-fps");
    let mut measurement = None;
    while started.elapsed() < Duration::from_secs(20) {
        if let Some(frame) = player.take_frame() {
            let frame = frame?;
            let warmup = warmup.get_or_insert_with(Instant::now);
            if warmup.elapsed() < Duration::from_millis(500) {
                continue;
            }
            let mut hasher = DefaultHasher::new();
            if performance {
                for pixel in frame.pixels.iter().step_by(1024) {
                    pixel.hash(&mut hasher);
                }
            } else {
                frame.pixels.hash(&mut hasher);
            }
            hashes.insert(hasher.finish());
            frames += 1;
            if check_input {
                if !input_sent {
                    player.send_input(WallpaperInput::Move([0.5, 0.5]));
                    player.send_input(WallpaperInput::Button {
                        position: [0.5, 0.5],
                        button: 0,
                        pressed: true,
                    });
                    player.send_input(WallpaperInput::Button {
                        position: [0.5, 0.5],
                        button: 0,
                        pressed: false,
                    });
                    input_sent = true;
                }
                let center = frame[(frame.size[0] / 2, frame.size[1] / 2)];
                click_verified |= center.g() > 150 && center.r() < 80 && center.b() < 130;
            }
            measurement.get_or_insert_with(Instant::now);
            if first.is_none() {
                first = Some(frame.clone());
            }
            last = Some(frame);
            if performance
                && measurement.is_some_and(|time: Instant| time.elapsed() >= Duration::from_secs(4))
            {
                break;
            }
            if !performance
                && frames >= 10
                && hashes.len() >= 3
                && started.elapsed() >= Duration::from_secs(2)
            {
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(if performance { 1 } else { 30 }));
    }
    let done = player.shared.clone();
    if performance {
        eprintln!(
            "MBS_WALLPAPER_FPS received_fps={:.2} frames={frames}",
            (frames - 1) as f64
                / measurement
                    .map(|time: Instant| time.elapsed().as_secs_f64())
                    .unwrap_or(1.0)
        );
    }
    drop(player);
    let shutdown = Instant::now();
    while !done.finished.load(Ordering::Acquire) && shutdown.elapsed() < Duration::from_secs(2) {
        std::thread::sleep(Duration::from_millis(10));
    }
    std::fs::create_dir_all(output).map_err(|error| error.to_string())?;
    for (name, frame) in [("first.png", first), ("last.png", last)] {
        if let Some(frame) = frame {
            let bytes = frame
                .pixels
                .into_iter()
                .flat_map(|color| color.to_array())
                .collect::<Vec<_>>();
            image::save_buffer(
                output.join(name),
                &bytes,
                frame.size[0] as u32,
                frame.size[1] as u32,
                image::ColorType::Rgba8,
            )
            .map_err(|error| error.to_string())?;
        }
    }
    eprintln!(
        "MBS_WALLPAPER_CHECK frames={frames} distinct={} changed={} stopped={}",
        hashes.len(),
        hashes.len() >= 3,
        done.finished.load(Ordering::Acquire)
    );
    if check_input {
        eprintln!("MBS_WALLPAPER_INPUT trusted_click_verified={click_verified}");
        if !click_verified {
            return Err("El HTML no recibió el clic de prueba.".into());
        }
    }
    if frames == 0 {
        return Err("El motor no produjo fotogramas.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_media_filenames_cannot_escape_the_virtual_project_host() {
        let encoded = encoded_filename(Path::new("fondo #1&\"日本語.mp4")).unwrap();
        assert!(encoded.starts_with("fondo%20%231%26%22"));
        assert!(encoded.ends_with(".mp4"));
        assert!(!encoded.contains(['#', '&', '"', ' ']));
        assert!(encoded.contains("%E6%97%A5"));
    }

    #[test]
    fn media_document_loops_video_muted_and_keeps_gif_animation_native() {
        let video = media_document(WallpaperKind::Video, "https://mbs.invalid/video.mp4");
        assert!(video.contains("autoplay loop muted playsinline"));
        assert!(video.contains("object-fit:cover"));
        let gif = media_document(WallpaperKind::Gif, "https://mbs.invalid/image.gif");
        assert!(gif.contains("<img src=\"https://mbs.invalid/image.gif\">"));
        assert!(!gif.contains("<video"));
    }

    #[test]
    fn render_bounds_keep_aspect_ratio_without_allocating_full_8k_frames() {
        assert_eq!(bounded_size([7680, 4320]), [1920, 1080]);
        assert_eq!(bounded_size([640, 360]), [640, 360]);
        assert_eq!(bounded_size([0, 0]), [1, 1]);
        assert_eq!(bounded_size([1080, 1920]), [608, 1080]);
    }
}
