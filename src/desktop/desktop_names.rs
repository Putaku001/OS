//! Single-component desktop edits. An undo entry belongs to the actual item,
//! not to whatever happens to have its name later.
use eframe::egui::{self, vec2, Color32, Key, RichText};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub(super) enum Edit {
    Rename(PathBuf),
    Folder(PathBuf),
    Text(PathBuf),
}

#[derive(Clone, Debug)]
pub(super) struct Change {
    pub(super) before: Option<PathBuf>,
    pub(super) after: PathBuf,
    stamp: Option<native::Stamp>,
}

impl Change {
    pub(super) fn undo_label(&self) -> &'static str {
        if self.before.is_some() {
            "Deshacer cambio de nombre"
        } else {
            "Deshacer creación"
        }
    }

    pub(super) fn undo(&self) -> Result<(), String> {
        let stamp = self
            .stamp
            .as_ref()
            .ok_or("No se pudo verificar el elemento original.")?;
        native::undo(&self.after, self.before.as_deref(), stamp)
    }
}

fn validate(name: &str) -> Result<(), &'static str> {
    if name.trim().is_empty() || name.ends_with([' ', '.']) {
        return Err("Escribe un nombre que no termine en un espacio ni en un punto.");
    }
    if name
        .chars()
        .any(|c| c.is_control() || r#"<>:"/\|?*"#.contains(c))
    {
        return Err(r#"Evita estos caracteres  < > : " / \ | ? *"#);
    }
    if name.encode_utf16().count() > 255 {
        return Err("El nombre es demasiado largo.");
    }
    let base = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    if matches!(
        base.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || base
        .strip_prefix("COM")
        .or_else(|| base.strip_prefix("LPT"))
        .is_some_and(|n| n.chars().count() == 1 && "123456789¹²³".contains(n))
    {
        return Err("Windows reserva este nombre. Elige otro.");
    }
    Ok(())
}

fn shortcut_suffix(path: &Path) -> Option<&str> {
    let ext = path.extension()?.to_str()?;
    (["lnk", "url", "appref-ms"]
        .iter()
        .any(|item| ext.eq_ignore_ascii_case(item))
        && !path.is_dir())
    .then_some(ext)
}

impl Edit {
    fn apply(&self, value: &str) -> Result<Option<Change>, String> {
        validate(value)?;
        let (parent, before, suffix) = match self {
            Self::Folder(parent) => (parent.as_path(), None, None),
            Self::Text(parent) => (parent.as_path(), None, Some("txt")),
            Self::Rename(source) => {
                let name = source
                    .file_name()
                    .and_then(|s| s.to_str())
                    .ok_or("El nombre original no es válido.")?;
                validate(name)?;
                (
                    source.parent().ok_or("No se puede cambiar este nombre.")?,
                    Some(source.clone()),
                    shortcut_suffix(source),
                )
            }
        };
        let mut name = value.to_owned();
        if let Some(ext) = suffix {
            if !Path::new(value)
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case(ext))
            {
                name.push('.');
                name.push_str(ext);
            }
        }
        validate(&name)?;
        let after = parent.join(name);
        if before.as_ref() == Some(&after) {
            return Ok(None);
        }
        // These operations all fail on collision, including if another process
        // creates the destination after the user started typing.
        let stamp = match self {
            Self::Rename(source) => native::rename(source, &after)?,
            Self::Folder(_) => {
                fs::create_dir(&after).map_err(|e| e.to_string())?;
                native::stamp(&after)
            }
            Self::Text(_) => {
                fs::File::create_new(&after).map_err(|e| e.to_string())?;
                native::stamp(&after)
            }
        };
        Ok(Some(Change {
            before,
            after,
            stamp,
        }))
    }
}

#[cfg(windows)]
mod native {
    use super::*;
    use std::os::windows::{ffi::OsStrExt, fs::OpenOptionsExt, io::AsRawHandle};
    use windows::Win32::{
        Foundation::{BOOLEAN, FILETIME, HANDLE},
        Storage::FileSystem::{
            FileDispositionInfo, FileRenameInfo, GetFileInformationByHandle,
            SetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION, DELETE,
            FILE_ATTRIBUTE_DIRECTORY, FILE_DISPOSITION_INFO, FILE_FLAG_BACKUP_SEMANTICS,
            FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES, FILE_RENAME_INFO,
            FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
        },
    };

    #[derive(Clone, Debug, PartialEq)]
    pub(super) struct Stamp {
        identity: (u32, u32, u32, FILETIME),
        modified: FILETIME,
        directory: bool,
        empty: bool,
    }

    enum Access {
        Inspect,
        Rename,
        Delete,
    }

    fn open(path: &Path, access: Access) -> Result<fs::File, String> {
        let (extra, sharing) = match access {
            Access::Inspect => (0, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE),
            Access::Rename => (DELETE.0, FILE_SHARE_READ | FILE_SHARE_WRITE),
            Access::Delete => (DELETE.0, FILE_SHARE_READ),
        };
        fs::OpenOptions::new()
            .access_mode(FILE_READ_ATTRIBUTES.0 | extra)
            .share_mode(sharing.0)
            .custom_flags((FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT).0)
            .open(path)
            .map_err(|e| e.to_string())
    }

    fn inspect(file: &fs::File) -> Result<Stamp, String> {
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        unsafe { GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut info) }
            .map_err(|e| e.to_string())?;
        let stamp = Stamp {
            identity: (
                info.dwVolumeSerialNumber,
                info.nFileIndexHigh,
                info.nFileIndexLow,
                info.ftCreationTime,
            ),
            modified: info.ftLastWriteTime,
            directory: info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0,
            empty: info.nFileSizeHigh == 0 && info.nFileSizeLow == 0,
        };
        Ok(stamp)
    }

    pub(super) fn stamp(path: &Path) -> Option<Stamp> {
        inspect(&open(path, Access::Inspect).ok()?).ok()
    }

    fn rename_handle(file: &fs::File, to: &Path) -> Result<(), String> {
        let path = std::path::absolute(to).map_err(|e| e.to_string())?;
        let name: Vec<u16> = path.as_os_str().encode_wide().collect();
        let name_bytes = std::mem::size_of_val(name.as_slice());
        let bytes = size_of::<FILE_RENAME_INFO>() + name_bytes;
        // FILE_RENAME_INFO ends in a variable-length UTF-16 name. The zeroed,
        // pointer-aligned allocation leaves ReplaceIfExists false.
        let mut buffer = vec![0usize; bytes.div_ceil(size_of::<usize>())];
        let info = buffer.as_mut_ptr().cast::<FILE_RENAME_INFO>();
        unsafe {
            (*info).FileNameLength = name_bytes as u32;
            std::ptr::copy_nonoverlapping(
                name.as_ptr(),
                (&raw mut (*info).FileName).cast::<u16>(),
                name.len(),
            );
            SetFileInformationByHandle(
                HANDLE(file.as_raw_handle()),
                FileRenameInfo,
                info.cast(),
                bytes as u32,
            )
        }
        .map_err(|e| e.to_string())
    }

    pub(super) fn rename(from: &Path, to: &Path) -> Result<Option<Stamp>, String> {
        let file = open(from, Access::Rename)?;
        rename_handle(&file, to)?;
        // NTFS can give the renamed file the creation time of a recently
        // deleted destination. Sample the same handle *after* renaming.
        Ok(inspect(&file).ok())
    }

    pub(super) fn undo(path: &Path, before: Option<&Path>, original: &Stamp) -> Result<(), String> {
        let file = open(
            path,
            if before.is_some() {
                Access::Rename
            } else {
                Access::Delete
            },
        )?;
        let current = inspect(&file)?;
        if current.identity != original.identity {
            return Err("El elemento original fue reemplazado.".into());
        }
        if let Some(before) = before {
            return rename_handle(&file, before);
        }
        if current != *original || !current.directory && !current.empty {
            return Err("El elemento ha cambiado. Se conservará.".into());
        }
        // Delete through the verified handle, opened without write/delete
        // sharing. Windows refuses nonempty directories, even on a racing add.
        let disposition = FILE_DISPOSITION_INFO {
            DeleteFile: BOOLEAN(1),
        };
        unsafe {
            SetFileInformationByHandle(
                HANDLE(file.as_raw_handle()),
                FileDispositionInfo,
                std::ptr::from_ref(&disposition).cast(),
                size_of::<FILE_DISPOSITION_INFO>() as u32,
            )
        }
        .map_err(|e| e.to_string())
    }
}

#[cfg(not(windows))]
mod native {
    use super::*;
    pub(super) type Stamp = ();
    pub(super) fn stamp(_: &Path) -> Option<Stamp> {
        None
    }
    pub(super) fn rename(_: &Path, _: &Path) -> Result<Option<Stamp>, String> {
        Err("Se requiere Windows.".into())
    }
    pub(super) fn undo(_: &Path, _: Option<&Path>, _: &Stamp) -> Result<(), String> {
        Err("Se requiere Windows.".into())
    }
}

pub(super) struct NameDialog {
    edit: Edit,
    value: String,
    focus: bool,
    error: Option<String>,
}

impl NameDialog {
    pub(super) fn new(edit: Edit) -> Self {
        let value = match &edit {
            Edit::Rename(source) => {
                let name = if shortcut_suffix(source).is_some() {
                    source.file_stem()
                } else {
                    source.file_name()
                };
                name.unwrap_or_default().to_string_lossy().into_owned()
            }
            Edit::Folder(_) => "Nueva carpeta".into(),
            Edit::Text(_) => "Nuevo documento de texto.txt".into(),
        };
        Self {
            edit,
            value,
            focus: true,
            error: None,
        }
    }

    pub(super) fn show(&mut self, ctx: &egui::Context) -> Option<Option<Change>> {
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            return Some(None);
        }
        let (title, action) = match self.edit {
            Edit::Rename(_) => ("Cambiar nombre", "Guardar"),
            Edit::Folder(_) => ("Nueva carpeta", "Crear"),
            Edit::Text(_) => ("Nuevo documento de texto", "Crear"),
        };
        let mut cancel = false;
        let mut submit = false;
        let area = egui::Area::new("desktop-name-dialog".into())
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .movable(false)
            .show(ctx, |ui| {
                let (fill, edge) = if ui.visuals().dark_mode {
                    (
                        Color32::from_rgba_unmultiplied(24, 32, 47, 230),
                        Color32::from_white_alpha(55),
                    )
                } else {
                    (
                        Color32::from_rgba_unmultiplied(239, 245, 255, 234),
                        Color32::from_white_alpha(212),
                    )
                };
                egui::Frame::window(ui.style())
                    .fill(fill)
                    .stroke((1.0, edge))
                    .rounding(19.0)
                    .inner_margin(18.0)
                    .show(ui, |ui| {
                        ui.set_width((ctx.screen_rect().width() - 48.0).clamp(180.0, 312.0));
                        ui.label(RichText::new(title).size(17.0).strong());
                        ui.add_space(9.0);
                        let mut out = egui::TextEdit::singleline(&mut self.value)
                            .id_salt("name")
                            .margin(vec2(8.0, 7.0))
                            .desired_width(f32::INFINITY)
                            .show(ui);
                        if std::mem::take(&mut self.focus) {
                            use egui::text::{CCursor, CCursorRange};
                            out.response.request_focus();
                            let mut selection = self.value.as_str();
                            let select_stem = match &self.edit {
                                Edit::Rename(path) => {
                                    !path.is_dir() && shortcut_suffix(path).is_none()
                                }
                                Edit::Text(_) => true,
                                Edit::Folder(_) => false,
                            };
                            if select_stem {
                                selection = Path::new(selection)
                                    .file_stem()
                                    .and_then(|s| s.to_str())
                                    .unwrap_or(selection);
                            }
                            out.state.cursor.set_char_range(Some(CCursorRange::two(
                                CCursor::new(0),
                                CCursor::new(selection.chars().count()),
                            )));
                            out.state.store(ui.ctx(), out.response.id);
                        }
                        submit =
                            out.response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                        if out.response.changed() {
                            self.error = None;
                        }
                        if let Some(error) = &self.error {
                            ui.colored_label(ui.visuals().error_fg_color, error);
                        }
                        ui.add_space(11.0);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let size = vec2(84.0, 30.0);
                            let primary =
                                egui::Button::new(RichText::new(action).color(Color32::WHITE))
                                    .fill(Color32::from_rgb(61, 97, 206))
                                    .rounding(10.0);
                            submit |= ui.add_sized(size, primary).clicked();
                            cancel = ui
                                .add_sized(size, egui::Button::new("Cancelar").rounding(10.0))
                                .clicked();
                        });
                    });
            });
        ctx.move_to_top(area.response.layer_id);
        if cancel {
            return Some(None);
        }
        if submit {
            match self.edit.apply(&self.value) {
                Ok(change) => return Some(change),
                Err(error) => {
                    self.error = Some(error);
                    self.focus = true;
                    ctx.request_repaint();
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_valid_windows_component() {
        for invalid in [
            "",
            " ",
            ".",
            "..",
            r"..\x",
            "a/b",
            "a:b",
            "a?",
            "a*",
            "a\0b",
            "a.",
            "a ",
            "NUL",
            "CON .txt",
            "com1.lnk",
            "Lpt².exe",
        ] {
            assert!(validate(invalid).is_err(), "{invalid:?}");
        }
        for name in ["Dibujo nº 2", "Lpt10", "cómic.jpg", ".config", "😀"] {
            validate(name).unwrap();
        }
        assert!(validate(&"😀".repeat(128)).is_err());
    }

    #[cfg(windows)]
    fn scratch(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "mbs-names-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&path).unwrap();
        path
    }

    #[cfg(windows)]
    #[test]
    fn dialog_selects_the_stem_and_respects_enter_and_escape() {
        let root = scratch("keyboard");
        let ctx = egui::Context::default();
        let frame = |dialog: &mut NameDialog, events| {
            let mut result = None;
            let _ = ctx.run(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    result = dialog.show(ctx);
                },
            );
            result
        };
        let press = |key| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        let mut dialog = NameDialog::new(Edit::Text(root.clone()));
        assert!(frame(&mut dialog, vec![]).is_none());
        assert!(frame(&mut dialog, vec![egui::Event::Text("Árbol".into())]).is_none());
        assert_eq!(dialog.value, "Árbol.txt");
        let new = frame(&mut dialog, vec![press(Key::Enter)])
            .unwrap()
            .unwrap();
        assert_eq!(new.after, root.join("Árbol.txt"));
        new.undo().unwrap();
        let mut dialog = NameDialog::new(Edit::Folder(root.clone()));
        assert!(frame(&mut dialog, vec![]).is_none());
        assert!(matches!(
            frame(&mut dialog, vec![press(Key::Escape)]),
            Some(None)
        ));
        fs::remove_dir(root).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn rename_and_undo_preserve_shortcuts_and_never_overwrite() {
        let root = scratch("rename");
        let src = root.join("Enlace.LNK");
        let dst = root.join("Prueba.LNK");
        fs::write(&src, b"one").unwrap();
        fs::write(&dst, b"two").unwrap();
        let edit = Edit::Rename(src.clone());
        assert!(edit.apply("Enlace").unwrap().is_none());
        assert!(edit.apply("Prueba").is_err());
        assert_eq!(fs::read(&dst).unwrap(), b"two");
        fs::remove_file(&dst).unwrap();
        let change = edit.apply("Prueba").unwrap().unwrap();
        assert_eq!(change.after, dst);
        fs::write(&src, b"three").unwrap();
        assert!(change.undo().is_err());
        assert_eq!(fs::read(&src).unwrap(), b"three");
        fs::remove_file(&src).unwrap();
        change.undo().unwrap();
        assert_eq!(fs::read(&src).unwrap(), b"one");
        fs::remove_file(src).unwrap();
        fs::remove_dir(root).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn undo_rename_rejects_replacement_at_the_same_path() {
        let root = scratch("replace");
        let original = root.join("Primero.txt");
        let moved = root.join("Otro.txt");
        fs::write(&original, b"1").unwrap();
        let change = Edit::Rename(original.clone())
            .apply("Segundo.txt")
            .unwrap()
            .unwrap();
        fs::rename(&change.after, &moved).unwrap();
        fs::write(&change.after, b"2").unwrap();
        assert!(change.undo().is_err());
        assert!(!original.exists());
        assert_eq!(fs::read(&change.after).unwrap(), b"2");
        assert_eq!(fs::read(&moved).unwrap(), b"1");
        fs::remove_file(moved).unwrap();
        fs::remove_file(change.after).unwrap();
        fs::remove_dir(root).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn creation_undo_rejects_modified_replaced_or_nonempty_items() {
        let root = scratch("create");
        let edit = Edit::Text(root.clone());
        let folder = Edit::Folder(root.clone());
        for edit in [&edit, &folder] {
            let new = edit.apply("Vacío").unwrap().unwrap();
            assert!(new.after.exists());
            new.undo().unwrap();
            assert!(!new.after.exists());
        }
        let text = edit.apply("Notas.txt").unwrap().unwrap();
        assert_eq!(text.after, root.join("Notas.txt"));
        fs::write(&text.after, b"data").unwrap();
        assert!(edit.apply("Notas").is_err());
        assert!(text.undo().is_err());
        assert_eq!(fs::read(&text.after).unwrap(), b"data");
        let dir = folder.apply("Directorio").unwrap().unwrap();
        let moved = dir.after.join("Notas.txt");
        fs::rename(&text.after, &moved).unwrap();
        fs::File::create_new(&text.after).unwrap();
        assert!(text.undo().is_err());
        assert!(text.after.exists());
        assert!(dir.undo().is_err());
        assert_eq!(fs::read(&moved).unwrap(), b"data");
        fs::remove_file(moved).unwrap();
        fs::remove_file(text.after).unwrap();
        fs::remove_dir(dir.after).unwrap();
        fs::remove_dir(root).unwrap();
    }
}
