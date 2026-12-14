//! A Shell command ID is local to a particular IContextMenu and apartment.
//! Keep both alive until this radial menu is dismissed or a command is chosen.
use eframe::egui;
use std::{path::PathBuf, sync::mpsc};

#[derive(Clone, Debug)]
pub(super) struct ShellEntry {
    pub(super) id: u32,
    pub(super) label: String,
    pub(super) verb: String,
    pub(super) icon: Option<egui::ColorImage>,
    pub(super) children: Vec<ShellEntry>,
}

#[derive(Debug)]
pub(super) struct ShellMenu {
    entries: Option<mpsc::Receiver<Vec<ShellEntry>>>,
    choice: mpsc::Sender<u32>,
}

impl ShellMenu {
    pub(super) fn query(paths: Vec<PathBuf>, background: bool, ctx: egui::Context) -> Self {
        let (ready, entries) = mpsc::channel();
        let (choice, selection) = mpsc::channel();
        #[cfg(windows)]
        if !paths.is_empty() {
            let _ = std::thread::Builder::new()
                .name("mbs-shell-menu".into())
                .spawn(move || {
                    let result = native::serve(&paths, background, &ready, selection, &ctx);
                    if let Err(err) = result {
                        let _ = ready.send(Vec::new());
                        ctx.request_repaint();
                        eprintln!("Menú de Windows: {err}");
                    }
                });
        }
        #[cfg(not(windows))]
        let _ = (paths, background, ctx, ready, selection);
        Self {
            entries: Some(entries),
            choice,
        }
    }

    pub(super) fn poll(&mut self) -> Option<Vec<ShellEntry>> {
        let entries = match self.entries.as_ref()?.try_recv() {
            Ok(entries) => entries,
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(mpsc::TryRecvError::Disconnected) => Vec::new(),
        };
        self.entries = None;
        Some(entries)
    }

    pub(super) fn invoke(&self, id: u32) {
        let _ = self.choice.send(id);
    }
}

// Strip Windows menu accelerators while preserving escaped literal ampersands.
#[cfg(any(windows, test))]
fn menu_label(text: &str) -> String {
    let text = text.split('\t').next().unwrap_or_default().trim();
    let text = text
        .rsplit_once("(&")
        .filter(|(_, tail)| tail.ends_with(')') && tail.chars().count() == 2)
        .map_or(text, |(name, _)| name.trim_end());
    let mut chars = text.chars().peekable();
    let mut label = String::new();
    while let Some(c) = chars.next() {
        if c == '&' {
            if chars.peek() != Some(&'&') {
                continue;
            }
            chars.next();
        }
        label.push(c);
    }
    label
}

#[cfg(windows)]
mod native {
    use super::*;
    use std::{mem::size_of, time::Duration};
    use windows::{
        core::{Interface, Result, HSTRING, PCSTR, PCWSTR, PSTR, PWSTR},
        Win32::{
            Foundation::{ERROR_CANCELLED, HWND, LPARAM, WPARAM},
            Graphics::Gdi::{
                GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO, BITMAPINFOHEADER,
                BI_RGB, DIB_RGB_COLORS, HBITMAP,
            },
            System::{
                Com::CoTaskMemFree,
                Ole::{OleInitialize, OleUninitialize},
            },
            UI::{
                Shell::{
                    BHID_SFObject, BHID_SFUIObject, Common::ITEMIDLIST, IContextMenu,
                    IContextMenu2, IShellFolder, IShellItem, SHCreateItemFromParsingName,
                    SHCreateShellItemArrayFromIDLists, SHGetDesktopFolder, SHParseDisplayName,
                    CMF_EXTENDEDVERBS, CMF_SYNCCASCADEMENU, CMINVOKECOMMANDINFO,
                    CMINVOKECOMMANDINFOEX, GCS_VERBW, SEE_MASK_NOASYNC, SEE_MASK_UNICODE,
                },
                WindowsAndMessaging::{
                    CreatePopupMenu, DestroyMenu, DispatchMessageW, GetMenuItemCount,
                    GetMenuItemInfoW, PeekMessageW, TranslateMessage, HMENU, MENUITEMINFOW,
                    MFS_DISABLED, MFT_SEPARATOR, MIIM_BITMAP, MIIM_FTYPE, MIIM_ID, MIIM_STATE,
                    MIIM_STRING, MIIM_SUBMENU, MSG, PM_REMOVE, SW_SHOWNORMAL, WM_INITMENUPOPUP,
                    WM_QUIT,
                },
            },
        },
    };

    const FIRST: u32 = 1;
    const LAST: u32 = 0x7fff;

    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            unsafe { OleUninitialize() }
        }
    }

    struct Menu(HMENU);
    impl Drop for Menu {
        fn drop(&mut self) {
            // DestroyMenu also owns the submenus, but the bitmaps are borrowed.
            unsafe {
                let _ = DestroyMenu(self.0);
            }
        }
    }

    struct Pidl(*mut ITEMIDLIST);
    impl Drop for Pidl {
        fn drop(&mut self) {
            unsafe { CoTaskMemFree(Some(self.0.cast())) }
        }
    }

    unsafe fn context(paths: &[PathBuf], background: bool) -> Result<IContextMenu> {
        if background {
            // The desktop itself can have different handlers from a directory.
            if let Ok(menu) = SHGetDesktopFolder()?.CreateViewObject(HWND::default()) {
                return Ok(menu);
            }
            let item: IShellItem =
                SHCreateItemFromParsingName(&HSTRING::from(paths[0].as_path()), None)?;
            let folder: IShellFolder = item.BindToHandler(None, &BHID_SFObject)?;
            return folder.CreateViewObject(HWND::default());
        }
        let mut pidls = Vec::with_capacity(paths.len());
        for path in paths {
            let mut pidl = Pidl(std::ptr::null_mut());
            SHParseDisplayName(&HSTRING::from(path.as_path()), None, &mut pidl.0, 0, None)?;
            pidls.push(pidl);
        }
        let refs: Vec<_> = pidls.iter().map(|item| item.0.cast_const()).collect();
        let items = SHCreateShellItemArrayFromIDLists(&refs)?;
        items.BindToHandler(None, &BHID_SFUIObject)
    }

    unsafe fn bitmap(handle: HBITMAP) -> Option<egui::ColorImage> {
        // Reserved HBMMENU_* values are sentinels, not real bitmaps.
        if handle.is_invalid() || (handle.0 as usize) < 0x10000 {
            return None;
        }
        let mut bm = BITMAP::default();
        if GetObjectW(
            handle,
            size_of::<BITMAP>() as i32,
            Some((&raw mut bm).cast()),
        ) == 0
            || !(1..=256).contains(&bm.bmWidth)
            || !(1..=256).contains(&bm.bmHeight)
        {
            return None;
        }
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: bm.bmWidth,
                biHeight: -bm.bmHeight,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let size = [bm.bmWidth as usize, bm.bmHeight as usize];
        let mut pixels = vec![0u8; size[0] * size[1] * 4];
        let dc = GetDC(HWND::default());
        if dc.is_invalid() {
            return None;
        }
        let lines = GetDIBits(
            dc,
            handle,
            0,
            size[1] as u32,
            Some(pixels.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        );
        let _ = ReleaseDC(HWND::default(), dc);
        if lines != bm.bmHeight {
            return None;
        }
        let opaque = pixels.chunks_exact(4).all(|px| px[3] == 0);
        for pixel in pixels.chunks_exact_mut(4) {
            pixel.swap(0, 2);
            if opaque {
                pixel[3] = 255;
            }
        }
        Some(egui::ColorImage::from_rgba_premultiplied(size, &pixels))
    }

    unsafe fn read_menu(
        menu: HMENU,
        context: &IContextMenu,
        messages: Option<&IContextMenu2>,
        depth: usize,
        commands: &mut Vec<u32>,
    ) -> Vec<ShellEntry> {
        let mut entries = Vec::new();
        for index in 0..GetMenuItemCount(menu).clamp(0, 256) {
            // A handler can expose large directory trees through a cascade.
            if commands.len() >= 512 {
                break;
            }
            let mut text = [0u16; 1024];
            let mut item = MENUITEMINFOW {
                cbSize: size_of::<MENUITEMINFOW>() as u32,
                fMask: MIIM_BITMAP | MIIM_FTYPE | MIIM_ID | MIIM_STATE | MIIM_STRING | MIIM_SUBMENU,
                dwTypeData: PWSTR(text.as_mut_ptr()),
                cch: text.len() as u32,
                ..Default::default()
            };
            if GetMenuItemInfoW(menu, index as u32, true, &mut item).is_err()
                || item.fType.contains(MFT_SEPARATOR)
                || item.fState.0 & MFS_DISABLED.0 != 0
            {
                continue;
            }
            let label = menu_label(&String::from_utf16_lossy(
                &text[..(item.cch as usize).min(text.len())],
            ));
            if label.is_empty() {
                continue;
            }
            let mut children = Vec::new();
            let mut verb = String::new();
            if !item.hSubMenu.is_invalid() {
                if depth >= 3 {
                    continue;
                }
                if let Some(handler) = messages {
                    let _ = handler.HandleMenuMsg(
                        WM_INITMENUPOPUP,
                        WPARAM(item.hSubMenu.0 as usize),
                        LPARAM(index as isize),
                    );
                }
                children = read_menu(item.hSubMenu, context, messages, depth + 1, commands);
                if children.is_empty() {
                    continue;
                }
            } else if (FIRST..=LAST).contains(&item.wID) {
                let mut buffer = [0u16; 512];
                if context
                    .GetCommandString(
                        (item.wID - FIRST) as usize,
                        GCS_VERBW,
                        None,
                        PSTR(buffer.as_mut_ptr().cast()),
                        buffer.len() as u32,
                    )
                    .is_ok()
                {
                    let len = buffer.iter().position(|c| *c == 0).unwrap_or(buffer.len());
                    verb = String::from_utf16_lossy(&buffer[..len]).to_ascii_lowercase();
                }
                commands.push(item.wID);
            } else {
                continue;
            }
            entries.push(ShellEntry {
                id: if children.is_empty() { item.wID } else { 0 },
                label,
                verb,
                icon: bitmap(item.hbmpItem),
                children,
            });
        }
        entries
    }

    pub(super) fn serve(
        paths: &[PathBuf],
        background: bool,
        ready: &mpsc::Sender<Vec<ShellEntry>>,
        selection: mpsc::Receiver<u32>,
        ctx: &egui::Context,
    ) -> Result<()> {
        // COM and borrowed HMENU handles must never cross the thread boundary.
        unsafe {
            OleInitialize(None)?;
            let _apartment = Apartment;
            let context = context(paths, background)?;
            let menu = Menu(CreatePopupMenu()?);
            context.QueryContextMenu(
                menu.0,
                0,
                FIRST,
                LAST,
                CMF_SYNCCASCADEMENU | if background { CMF_EXTENDEDVERBS } else { 0 },
            )?;
            // An extension may still be initializing after the user has
            // dismissed the menu. Avoid opening cascades in that case.
            if matches!(selection.try_recv(), Err(mpsc::TryRecvError::Disconnected)) {
                return Ok(());
            }
            let messages = context.cast::<IContextMenu2>().ok();
            let mut commands = Vec::new();
            let entries = read_menu(menu.0, &context, messages.as_ref(), 0, &mut commands);
            if ready.send(entries).is_err() {
                return Ok(());
            }
            ctx.request_repaint();
            loop {
                match selection.recv_timeout(Duration::from_millis(20)) {
                    Ok(id) => {
                        if commands.contains(&id) {
                            // A terminal or editor opened here should inherit the desktop
                            // location, even if MBS was started in the project directory.
                            let path = paths[0].as_path();
                            let directory = HSTRING::from(if background {
                                path
                            } else {
                                path.parent().unwrap_or(path)
                            });
                            let command = CMINVOKECOMMANDINFOEX {
                                cbSize: size_of::<CMINVOKECOMMANDINFOEX>() as u32,
                                fMask: SEE_MASK_NOASYNC | SEE_MASK_UNICODE,
                                lpVerb: PCSTR((id - FIRST) as usize as *const u8),
                                lpVerbW: PCWSTR((id - FIRST) as usize as *const u16),
                                lpDirectoryW: PCWSTR(directory.as_ptr()),
                                nShow: SW_SHOWNORMAL.0,
                                ..Default::default()
                            };
                            if let Err(error) = context.InvokeCommand(
                                std::ptr::from_ref(&command).cast::<CMINVOKECOMMANDINFO>(),
                            ) {
                                if error.code() != ERROR_CANCELLED.to_hresult() {
                                    rfd::MessageDialog::new()
                                        .set_title("MBS")
                                        .set_level(rfd::MessageLevel::Error)
                                        .set_description(error.to_string())
                                        .show();
                                }
                            }
                        }
                        return Ok(());
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        let mut msg = MSG::default();
                        // Also check the channel under sustained message traffic.
                        for _ in 0..64 {
                            if !PeekMessageW(&mut msg, HWND::default(), 0, 0, PM_REMOVE).as_bool() {
                                break;
                            }
                            if msg.message == WM_QUIT {
                                return Ok(());
                            }
                            let _ = TranslateMessage(&msg);
                            DispatchMessageW(&msg);
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_shortcuts_and_preserves_escaped_ampersands() {
        assert_eq!(menu_label("&Abrir\tIntro"), "Abrir");
        assert_eq!(menu_label("A && B"), "A & B");
        assert_eq!(menu_label("開く(&O)"), "開く");
    }

    #[test]
    fn polling_a_closed_query_finishes_once_and_never_blocks() {
        let mut menu = ShellMenu::query(Vec::new(), false, egui::Context::default());
        assert!(menu.poll().unwrap().is_empty());
        assert!(menu.poll().is_none());
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "Reads installed Shell extensions without invoking any command"]
    fn discover_native_menus() {
        let root = std::env::current_dir().unwrap();
        for (paths, background) in [
            (vec![root.clone()], true),
            (vec![root.join("Cargo.toml")], false),
            (
                vec![root.join("Cargo.toml"), root.join("Cargo.lock")],
                false,
            ),
        ] {
            let mut menu = ShellMenu::query(paths, background, egui::Context::default());
            let receiver = menu.entries.take().unwrap();
            let entries = receiver
                .recv_timeout(std::time::Duration::from_secs(15))
                .unwrap();
            for item in &entries {
                eprintln!(
                    "{} {} {:?} icon={} children={}",
                    item.id,
                    item.label,
                    item.verb,
                    item.icon.is_some(),
                    item.children.len()
                );
            }
            assert!(!entries.is_empty());
            assert!(entries.iter().all(|e| (e.id != 0) == e.children.is_empty()));
            drop(menu);
            assert!(matches!(
                receiver.recv_timeout(std::time::Duration::from_secs(5)),
                Err(mpsc::RecvTimeoutError::Disconnected)
            ));
        }
    }
}
