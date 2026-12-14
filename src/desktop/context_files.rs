//! File actions for the desktop. Cut/copy always refer to the selected files
//! themselves. Only "Open file location" follows a shortcut to its target.
use std::path::{Path, PathBuf};

#[cfg(windows)]
pub(super) use native::{can_paste, copy, paste, properties, run_as_admin, show_location};

#[cfg(windows)]
mod native {
    use super::*;
    use std::{mem, os::windows::ffi::OsStrExt};
    use windows::{
        core::{w, Error, Interface, Owned, HSTRING, PCWSTR},
        Win32::{
            Foundation::{ERROR_CANCELLED, E_FAIL, HANDLE, HGLOBAL},
            System::{
                Com::{
                    CoCreateInstance, CoTaskMemFree, IDataObject, IPersistFile,
                    CLSCTX_INPROC_SERVER, DVASPECT_CONTENT, FORMATETC, STGM_READ, TYMED_HGLOBAL,
                },
                DataExchange::{
                    CloseClipboard, EmptyClipboard, GetClipboardSequenceNumber,
                    IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW,
                    SetClipboardData,
                },
                Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE},
                Ole::{
                    OleGetClipboard, OleInitialize, OleUninitialize, ReleaseStgMedium, CF_HDROP,
                    DROPEFFECT_COPY, DROPEFFECT_MOVE,
                },
            },
            UI::{
                Input::KeyboardAndMouse::GetActiveWindow,
                Shell::{
                    FileOperation, IFileOperation, IShellItem, IShellLinkW,
                    SHCreateItemFromParsingName, SHObjectProperties, SHOpenFolderAndSelectItems,
                    SHParseDisplayName, ShellExecuteW, ShellLink, CFSTR_PREFERREDDROPEFFECT,
                    DROPFILES, FOFX_ADDUNDORECORD, FOFX_PRESERVEFILEEXTENSIONS,
                    FOF_RENAMEONCOLLISION, SHOP_FILEPATH,
                },
                WindowsAndMessaging::SW_SHOWNORMAL,
            },
        },
    };

    // Keep shell extensions, delayed clipboard rendering and file dialogs off
    // the renderer. Every COM object stays in its own worker's STA.
    fn on_shell_thread(
        action: impl FnOnce() -> windows::core::Result<()> + Send + 'static,
    ) -> Result<(), String> {
        std::thread::Builder::new()
            .name("mbs-file-action".into())
            .spawn(move || {
                let result = unsafe {
                    OleInitialize(None).and_then(|()| {
                        let result = action();
                        OleUninitialize();
                        result
                    })
                };
                if let Err(error) = result {
                    if error.code() != ERROR_CANCELLED.to_hresult() {
                        rfd::MessageDialog::new()
                            .set_title("MBS")
                            .set_level(rfd::MessageLevel::Error)
                            .set_description(error.to_string())
                            .show();
                    }
                }
            })
            .map(|_| ())
            .map_err(|error| error.to_string())
    }

    fn file_list(paths: &[PathBuf]) -> Result<Vec<u16>, String> {
        if paths.is_empty()
            || paths
                .iter()
                .any(|p| !p.is_absolute() || p.as_os_str().as_encoded_bytes().contains(&0))
        {
            return Err("Selecciona archivos con rutas válidas.".into());
        }
        // CF_HDROP is a DROPFILES header followed by a double-NUL-terminated
        // list of UTF-16 paths. Preserve all Windows file names losslessly.
        let mut list = vec![0u16; size_of::<DROPFILES>() / 2];
        unsafe {
            list.as_mut_ptr()
                .cast::<DROPFILES>()
                .write_unaligned(DROPFILES {
                    pFiles: size_of::<DROPFILES>() as u32,
                    fWide: true.into(),
                    ..Default::default()
                });
        }
        for path in paths {
            list.extend(path.as_os_str().encode_wide());
            list.push(0);
        }
        list.push(0);
        Ok(list)
    }

    fn block(data: &[u8]) -> windows::core::Result<Owned<HGLOBAL>> {
        unsafe {
            let memory = Owned::new(GlobalAlloc(GMEM_MOVEABLE, data.len())?);
            let ptr = GlobalLock(*memory);
            if ptr.is_null() {
                return Err(Error::from_win32());
            }
            ptr.cast::<u8>()
                .copy_from_nonoverlapping(data.as_ptr(), data.len());
            let _ = GlobalUnlock(*memory);
            Ok(memory)
        }
    }

    pub(in super::super) fn copy(paths: &[PathBuf], cut: bool) -> Result<(), String> {
        let list = file_list(paths)?;
        let effect = if cut {
            DROPEFFECT_MOVE
        } else {
            DROPEFFECT_COPY
        };
        let publish = || unsafe {
            let format = RegisterClipboardFormatW(CFSTR_PREFERREDDROPEFFECT);
            let owner = GetActiveWindow();
            if format == 0 || owner.is_invalid() {
                return Err(Error::new(E_FAIL, "No se pudo acceder al portapapeles."));
            }
            // Prepare both blocks before clearing anything. No retries or
            // waits when some other process has the clipboard locked.
            let files = block(std::slice::from_raw_parts(
                list.as_ptr().cast(),
                size_of_val(list.as_slice()),
            ))?;
            let mode = block(&effect.0.to_ne_bytes())?;
            OpenClipboard(owner)?;
            let result = EmptyClipboard()
                .and_then(|_| SetClipboardData(CF_HDROP.0 as u32, HANDLE(files.0)))
                .and_then(|_| {
                    mem::forget(files); // Windows owns each successful transfer.
                    SetClipboardData(format, HANDLE(mode.0))
                })
                .map(|_| mem::forget(mode));
            let _ = CloseClipboard();
            result
        };
        publish().map_err(|error| error.to_string())
    }

    pub(in super::super) fn can_paste() -> bool {
        unsafe { IsClipboardFormatAvailable(CF_HDROP.0 as u32).is_ok() }
    }

    fn is_cut(data: &IDataObject) -> bool {
        unsafe {
            let format = FORMATETC {
                cfFormat: RegisterClipboardFormatW(CFSTR_PREFERREDDROPEFFECT) as u16,
                dwAspect: DVASPECT_CONTENT.0,
                lindex: -1,
                tymed: TYMED_HGLOBAL.0 as u32,
                ..Default::default()
            };
            let Ok(mut medium) = data.GetData(&format) else {
                return false;
            };
            // Only an unambiguous MOVE requests removal of the source.
            let mut cut = false;
            if medium.tymed == format.tymed {
                let handle = medium.u.hGlobal;
                if GlobalSize(handle) >= size_of::<u32>() {
                    let ptr = GlobalLock(handle);
                    if !ptr.is_null() {
                        cut = ptr.cast::<u32>().read_unaligned() == DROPEFFECT_MOVE.0;
                        let _ = GlobalUnlock(handle);
                    }
                }
            }
            ReleaseStgMedium(&mut medium);
            cut
        }
    }

    pub(in super::super) fn paste(destination: &Path) -> Result<(), String> {
        if !can_paste() {
            return Err("No hay archivos que pegar.".into());
        }
        let sequence = unsafe { GetClipboardSequenceNumber() };
        let destination = HSTRING::from(destination);
        on_shell_thread(move || unsafe {
            let target: IShellItem = SHCreateItemFromParsingName(&destination, None)?;
            let operation: IFileOperation =
                CoCreateInstance(&FileOperation, None, CLSCTX_INPROC_SERVER)?;
            let data = OleGetClipboard()?;
            let cut = is_cut(&data);
            if GetClipboardSequenceNumber() != sequence {
                return Err(Error::new(E_FAIL, "Cambió el contenido del portapapeles."));
            }
            if cut {
                // Keep Explorer's native conflict prompts for moves.
                operation.SetOperationFlags(FOFX_ADDUNDORECORD)?;
                operation.MoveItems(&data, &target)?;
            } else {
                operation.SetOperationFlags(
                    FOFX_ADDUNDORECORD | FOF_RENAMEONCOLLISION | FOFX_PRESERVEFILEEXTENSIONS,
                )?;
                operation.CopyItems(&data, &target)?;
            }
            operation.PerformOperations()?;
            // Do not erase a newer copy while the user is answering a dialog.
            if cut
                && !operation.GetAnyOperationsAborted()?.as_bool()
                && sequence != 0
                && OpenClipboard(None).is_ok()
            {
                if GetClipboardSequenceNumber() == sequence {
                    let _ = EmptyClipboard();
                }
                let _ = CloseClipboard();
            }
            Ok(())
        })
    }

    pub(in super::super) fn properties(path: &Path) -> Result<(), String> {
        let file = HSTRING::from(path);
        on_shell_thread(move || unsafe {
            SHObjectProperties(None, SHOP_FILEPATH, &file, PCWSTR::null()).ok()
        })
    }

    pub(in super::super) fn run_as_admin(path: &Path) -> Result<(), String> {
        let file = HSTRING::from(path);
        on_shell_thread(move || unsafe {
            let result = ShellExecuteW(None, w!("runas"), &file, None, None, SW_SHOWNORMAL);
            if result.0 as isize <= 32 {
                return Err(Error::from_win32());
            }
            Ok(())
        })
    }

    pub(in super::super) fn show_location(path: &Path) -> Result<(), String> {
        let is_link = path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("lnk"));
        let file = HSTRING::from(path);
        on_shell_thread(move || unsafe {
            let mut pidl = std::ptr::null_mut();
            if is_link {
                let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
                let persist: IPersistFile = link.cast()?;
                persist.Load(&file, STGM_READ)?;
                pidl = link.GetIDList()?;
            }
            if pidl.is_null() {
                SHParseDisplayName(&file, None, &mut pidl, 0, None)?;
            }
            let result = SHOpenFolderAndSelectItems(pidl, None, 0);
            CoTaskMemFree(Some(pidl.cast()));
            result
        })
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn desktop_clipboard_preserves_shortcut_paths_and_unicode() {
            let list = file_list(&[r"C:\Apps\Día 2.lnk".into(), r"D:\楽譜.txt".into()]).unwrap();
            let header = unsafe { list.as_ptr().cast::<DROPFILES>().read_unaligned() };
            assert!(header.fWide.as_bool());
            assert_eq!(header.pFiles as usize, size_of::<DROPFILES>());
            let paths = String::from_utf16(&list[size_of::<DROPFILES>() / 2..]).unwrap();
            assert_eq!(paths, "C:\\Apps\\Día 2.lnk\0D:\\楽譜.txt\0\0");
        }

        #[test]
        fn desktop_clipboard_rejects_ambiguous_sources() {
            assert!(file_list(&[]).is_err());
            assert!(file_list(&["relative.lnk".into()]).is_err());
            assert!(file_list(&["C:\\one\0two".into()]).is_err());
        }
    }
}

#[cfg(not(windows))]
pub(super) fn can_paste() -> bool {
    false
}

#[cfg(not(windows))]
pub(super) fn copy(_: &[PathBuf], _: bool) -> Result<(), String> {
    Err("Esta acción requiere Windows.".into())
}

#[cfg(not(windows))]
pub(super) fn paste(_: &Path) -> Result<(), String> {
    Err("Esta acción requiere Windows.".into())
}

#[cfg(not(windows))]
pub(super) use paste as properties;
#[cfg(not(windows))]
pub(super) use paste as run_as_admin;
#[cfg(not(windows))]
pub(super) use paste as show_location;
