//! The shared wallpaper gallery stores references to source files. Importing a
//! web wallpaper never duplicates its HTML, CSS, JavaScript, or relative assets.

use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Mutex};

use eframe::egui::{Context, Id};
use rusqlite::{params, Connection, OptionalExtension};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WallpaperKind {
    Image,
    Gif,
    Video,
    Web,
}

impl WallpaperKind {
    fn code(self) -> &'static str {
        match self {
            Self::Image => "image",
            Self::Gif => "gif",
            Self::Video => "video",
            Self::Web => "web",
        }
    }

    fn from_code(code: &str) -> Option<Self> {
        match code {
            "image" => Some(Self::Image),
            "gif" => Some(Self::Gif),
            "video" => Some(Self::Video),
            "web" => Some(Self::Web),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct WallpaperEntry {
    pub id: i64,
    pub path: PathBuf,
    pub name: String,
    pub kind: WallpaperKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WallpaperSelection {
    Builtin(usize),
    Imported(i64),
}

#[derive(Clone, Debug)]
pub(crate) struct WallpaperCatalog {
    pub entries: Vec<WallpaperEntry>,
    pub selected: WallpaperSelection,
    pub revision: u64,
}

impl Default for WallpaperCatalog {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            selected: WallpaperSelection::Builtin(3),
            revision: 0,
        }
    }
}

/// Only an HTML entry point is registered. CSS and JavaScript remain relative
/// files in its project and are loaded by the wallpaper browser at that path.
pub(crate) fn classify(path: &Path) -> Option<WallpaperKind> {
    match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" | "png" | "bmp" | "webp" => Some(WallpaperKind::Image),
        "gif" => Some(WallpaperKind::Gif),
        "mp4" | "m4v" | "webm" => Some(WallpaperKind::Video),
        "html" | "htm" => Some(WallpaperKind::Web),
        _ => None,
    }
}

/// Development pages must never acquire a "set as wallpaper" action just
/// because their extension happens to be HTML.
pub(crate) fn can_offer_in_explorer(path: &Path) -> bool {
    classify(path).is_some_and(|kind| kind != WallpaperKind::Web)
}

pub(crate) fn config_directory() -> Result<PathBuf, String> {
    if let Some(directory) = std::env::var_os("MBS_CONFIG_DIR").filter(|value| !value.is_empty()) {
        return Ok(PathBuf::from(directory));
    }
    std::env::var_os("LOCALAPPDATA")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("USERPROFILE")
                .filter(|value| !value.is_empty())
                .map(|directory| PathBuf::from(directory).join("AppData").join("Local"))
        })
        .map(|directory| directory.join("MBS"))
        .ok_or_else(|| "No se encontró la carpeta local de MBS.".to_owned())
}

fn catalog_id() -> Id {
    Id::new("mbs-wallpaper-catalog-v1")
}

fn database_path(ctx: &Context) -> Result<PathBuf, String> {
    #[cfg(test)]
    if let Some(path) =
        ctx.data(|data| data.get_temp::<PathBuf>(Id::new("wallpaper-test-database")))
    {
        return Ok(path);
    }
    let _ = ctx;
    Ok(config_directory()?.join("wallpapers.sqlite3"))
}

pub(crate) fn catalog(ctx: &Context) -> WallpaperCatalog {
    if let Some(catalog) = ctx.data(|data| data.get_temp::<WallpaperCatalog>(catalog_id())) {
        return catalog;
    }
    let loaded = database_path(ctx).and_then(|path| load_from(&path));
    let catalog = match loaded {
        Ok(catalog) => catalog,
        Err(error) => {
            eprintln!("No se pudo leer la galería de fondos: {error}");
            WallpaperCatalog::default()
        }
    };
    ctx.data_mut(|data| data.insert_temp(catalog_id(), catalog.clone()));
    catalog
}

pub(crate) fn selected_entry(ctx: &Context) -> Option<WallpaperEntry> {
    let catalog = catalog(ctx);
    let WallpaperSelection::Imported(id) = catalog.selected else {
        return None;
    };
    catalog.entries.into_iter().find(|entry| entry.id == id)
}

// Synchronous fixture setup only. Interactive changes always use the writer.
#[cfg(any(test, debug_assertions))]
pub(crate) fn add_from_gallery(ctx: &Context, path: &Path) -> Result<WallpaperEntry, String> {
    let (catalog, entry) = add_to(&database_path(ctx)?, path, true)?;
    ctx.data_mut(|data| data.insert_temp(catalog_id(), catalog));
    ctx.request_repaint();
    Ok(entry)
}

enum GalleryEdit {
    Select(WallpaperSelection),
    Add { path: PathBuf, from_gallery: bool },
}

struct GalleryWriter {
    edits: mpsc::Sender<(GalleryEdit, Context)>,
    replies: mpsc::Receiver<Result<WallpaperCatalog, String>>,
    pending: usize,
    committed: Option<WallpaperCatalog>,
}

// Only the UI holds this state. The writer owns the opposite channel ends and
// never holds this lock (or an egui lock) during file access or SQLite commits.
type WriterHandle = Arc<Mutex<GalleryWriter>>;

fn writer(ctx: &Context) -> Option<WriterHandle> {
    ctx.data(|data| data.get_temp::<WriterHandle>(catalog_id()))
}

pub(crate) fn gallery_edit_pending(ctx: &Context) -> bool {
    writer(ctx).is_some_and(|w| w.lock().unwrap_or_else(|e| e.into_inner()).pending > 0)
}

fn queue(ctx: &Context, edit: GalleryEdit) -> Result<(), String> {
    let handle = if let Some(writer) = writer(ctx) {
        writer
    } else {
        let db = database_path(ctx)?;
        let (edits, jobs) = mpsc::channel::<(GalleryEdit, Context)>();
        let (results, replies) = mpsc::channel();
        std::thread::Builder::new()
            .name("MBS wallpaper catalog".into())
            .spawn(move || {
                for (edit, repaint) in jobs {
                    let result = match edit {
                        GalleryEdit::Select(choice) => select_in(&db, choice),
                        GalleryEdit::Add { path, from_gallery } => {
                            add_to(&db, &path, from_gallery).map(|(catalog, _)| catalog)
                        }
                    };
                    if results.send(result).is_err() {
                        break;
                    }
                    repaint.request_repaint();
                }
            })
            .map_err(|error| error.to_string())?;
        let handle = Arc::new(Mutex::new(GalleryWriter {
            edits,
            replies,
            pending: 0,
            committed: None,
        }));
        ctx.data_mut(|data| data.insert_temp(catalog_id(), handle.clone()));
        handle
    };
    let mut state = handle.lock().unwrap_or_else(|e| e.into_inner());
    state
        .edits
        .send((edit, ctx.clone()))
        .map_err(|_| "No se pudo guardar el cambio de fondo.".to_owned())?;
    state.pending += 1;
    Ok(())
}

pub(crate) fn poll_gallery(ctx: &Context) {
    let Some(handle) = writer(ctx) else { return };
    let mut state = handle.lock().unwrap_or_else(|e| e.into_inner());
    if state.pending == 0 {
        return;
    }
    // Keep intermediate commits for recovery, but never start a player for an
    // obsolete choice while a newer edit is in flight.
    let error = loop {
        let result = match state.replies.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => {
                state.pending = 0;
                break Some("Se interrumpió el guardado del fondo.".to_owned());
            }
        };
        state.pending -= 1;
        let error = match result {
            Ok(catalog) => {
                state.committed = Some(catalog);
                None
            }
            Err(error) => Some(error),
        };
        if state.pending == 0 {
            break error;
        }
    };
    let committed = state.committed.take();
    drop(state);
    ctx.data_mut(|data| {
        let id = Id::new("wallpaper-gallery-error");
        if let Some(error) = error {
            data.insert_temp(id, error);
        } else {
            data.remove::<String>(id);
        }
        if let Some(catalog) = committed {
            data.insert_temp(catalog_id(), catalog);
        }
    });
    ctx.request_repaint();
}

pub(crate) fn queue_gallery_add(ctx: &Context, path: PathBuf) -> Result<(), String> {
    queue(
        ctx,
        GalleryEdit::Add {
            path,
            from_gallery: true,
        },
    )
}

pub(crate) fn add_from_desktop(ctx: &Context, path: &Path) -> Result<(), String> {
    if !can_offer_in_explorer(path) {
        return Err("Este archivo no se puede aplicar desde el escritorio.".into());
    }
    queue(
        ctx,
        GalleryEdit::Add {
            path: path.to_owned(),
            from_gallery: false,
        },
    )
}

pub(crate) fn select(ctx: &Context, selected: WallpaperSelection) -> Result<(), String> {
    let mut current = catalog(ctx);
    if !gallery_edit_pending(ctx) && current.selected == selected {
        if matches!(selected, WallpaperSelection::Imported(_)) {
            // An explicit click is also Retry/Reload after editing or restoring
            // a linked source file. This generation belongs only to the current
            // renderer; its durable selection and source route already exist.
            current.revision = current.revision.wrapping_add(1);
            ctx.data_mut(|data| data.insert_temp(catalog_id(), current));
            ctx.request_repaint();
        }
        return Ok(());
    }
    queue(ctx, GalleryEdit::Select(selected))
}

fn open(path: &Path) -> Result<Connection, String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let connection = Connection::open(path).map_err(|error| error.to_string())?;
    connection
        .busy_timeout(std::time::Duration::from_millis(250))
        .map_err(|error| error.to_string())?;
    let version: i64 = connection
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(|error| error.to_string())?;
    if version > 1 {
        return Err("La galería de fondos pertenece a una versión más reciente de MBS.".to_owned());
    }
    connection
        .execute_batch(
            "PRAGMA foreign_keys=ON;
             CREATE TABLE IF NOT EXISTS wallpaper_entries (
                id INTEGER PRIMARY KEY,
                source_key TEXT NOT NULL UNIQUE,
                source_path TEXT NOT NULL,
                name TEXT NOT NULL,
                kind TEXT NOT NULL CHECK(kind IN ('image','gif','video','web'))
             );
             CREATE TABLE IF NOT EXISTS wallpaper_state (
                singleton INTEGER PRIMARY KEY CHECK(singleton=1),
                selection_kind TEXT NOT NULL CHECK(selection_kind IN ('builtin','imported')),
                selection_value INTEGER NOT NULL,
                revision INTEGER NOT NULL DEFAULT 0
             );
             INSERT OR IGNORE INTO wallpaper_state(singleton,selection_kind,selection_value,revision)
                VALUES(1,'builtin',3,0);",
        )
        .map_err(|error| error.to_string())?;
    if version == 0 {
        connection
            .execute_batch("PRAGMA user_version=1;")
            .map_err(|error| error.to_string())?;
    }
    Ok(connection)
}

fn load_from(path: &Path) -> Result<WallpaperCatalog, String> {
    let connection = open(path)?;
    read(&connection)
}

fn read(connection: &Connection) -> Result<WallpaperCatalog, String> {
    let mut statement = connection
        .prepare("SELECT id,source_path,name,kind FROM wallpaper_entries ORDER BY id LIMIT 4096")
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
            ))
        })
        .map_err(|error| error.to_string())?;
    let mut entries = Vec::new();
    for row in rows {
        let (id, path, name, kind) = row.map_err(|error| error.to_string())?;
        if let Some(kind) = WallpaperKind::from_code(&kind) {
            entries.push(WallpaperEntry {
                id,
                path: PathBuf::from(path),
                name,
                kind,
            });
        }
    }
    let (kind, value, revision) = connection
        .query_row(
            "SELECT selection_kind,selection_value,revision FROM wallpaper_state WHERE singleton=1",
            [],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, u64>(2)?,
                ))
            },
        )
        .map_err(|error| error.to_string())?;
    let selected = if kind == "imported" && entries.iter().any(|entry| entry.id == value) {
        WallpaperSelection::Imported(value)
    } else if kind == "builtin" && value >= 0 {
        WallpaperSelection::Builtin(value as usize)
    } else {
        WallpaperSelection::Builtin(3)
    };
    Ok(WallpaperCatalog {
        entries,
        selected,
        revision,
    })
}

fn source_key(path: &Path) -> String {
    let value = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let key = value.to_string_lossy().replace('/', "\\");
    #[cfg(windows)]
    let key = key.to_lowercase();
    key
}

fn validate_source(path: &Path, from_gallery: bool) -> Result<(PathBuf, WallpaperKind), String> {
    let kind = classify(path)
        .ok_or_else(|| "Selecciona una imagen, GIF, vídeo MP4 o un archivo HTML.".to_owned())?;
    if kind == WallpaperKind::Web && !from_gallery {
        return Err("Los fondos HTML se agregan desde Agregar en Fondo.".to_owned());
    }
    let path = std::path::absolute(path).map_err(|error| error.to_string())?;
    if !path.is_file() {
        return Err("No se encontró el archivo del fondo.".to_owned());
    }
    if path.as_os_str().len() > 32_767 {
        return Err("La ruta del fondo es demasiado larga.".to_owned());
    }
    Ok((path, kind))
}

fn add_to(
    database: &Path,
    source: &Path,
    from_gallery: bool,
) -> Result<(WallpaperCatalog, WallpaperEntry), String> {
    let (path, kind) = validate_source(source, from_gallery)?;
    let key = source_key(&path);
    let name = path
        .file_stem()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut connection = open(database)?;
    let transaction = connection
        .transaction()
        .map_err(|error| error.to_string())?;
    let id = transaction
        .query_row(
            "SELECT id FROM wallpaper_entries WHERE source_key=?1",
            [&key],
            |row| row.get::<_, i64>(0),
        )
        .optional()
        .map_err(|error| error.to_string())?;
    let (id, inserted) = if let Some(id) = id {
        (id, false)
    } else {
        let count: usize = transaction
            .query_row("SELECT COUNT(*) FROM wallpaper_entries", [], |row| {
                row.get(0)
            })
            .map_err(|error| error.to_string())?;
        if count >= 4096 {
            return Err("La galería de fondos está llena.".to_owned());
        }
        transaction
            .execute(
                "INSERT INTO wallpaper_entries(source_key,source_path,name,kind) VALUES(?1,?2,?3,?4)",
                params![key, path.to_string_lossy(), name, kind.code()],
            )
            .map_err(|error| error.to_string())?;
        (transaction.last_insert_rowid(), true)
    };
    transaction
        .execute(
            "UPDATE wallpaper_state SET selection_kind='imported',selection_value=?1,revision=revision+1
             WHERE singleton=1 AND (?2 OR selection_kind!='imported' OR selection_value!=?1)",
            params![id, inserted],
        )
        .map_err(|error| error.to_string())?;
    transaction.commit().map_err(|error| error.to_string())?;
    let catalog = read(&connection)?;
    let entry = catalog
        .entries
        .iter()
        .find(|entry| entry.id == id)
        .cloned()
        .ok_or_else(|| "No se pudo registrar el fondo.".to_owned())?;
    Ok((catalog, entry))
}

fn select_in(database: &Path, selected: WallpaperSelection) -> Result<WallpaperCatalog, String> {
    let mut connection = open(database)?;
    let transaction = connection
        .transaction()
        .map_err(|error| error.to_string())?;
    let (kind, value) = match selected {
        WallpaperSelection::Builtin(index) => (
            "builtin",
            i64::try_from(index).map_err(|_| "Fondo integrado no válido.".to_owned())?,
        ),
        WallpaperSelection::Imported(id) => {
            let exists = transaction
                .query_row("SELECT 1 FROM wallpaper_entries WHERE id=?1", [id], |_| {
                    Ok(())
                })
                .optional()
                .map_err(|error| error.to_string())?
                .is_some();
            if !exists {
                return Err("No se encontró ese fondo en la galería.".to_owned());
            }
            ("imported", id)
        }
    };
    transaction
        .execute(
            "UPDATE wallpaper_state SET selection_kind=?1,selection_value=?2,revision=revision+1
             WHERE singleton=1 AND (selection_kind!=?1 OR selection_value!=?2)",
            params![kind, value],
        )
        .map_err(|error| error.to_string())?;
    transaction.commit().map_err(|error| error.to_string())?;
    read(&connection)
}

#[cfg(test)]
pub(crate) fn wait_for_gallery(ctx: &Context) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while writer(ctx).is_some_and(|w| w.lock().unwrap().pending > 0) {
        assert!(
            std::time::Instant::now() < deadline,
            "gallery writer stalled"
        );
        poll_gallery(ctx);
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct TestDirectory(PathBuf);

    impl TestDirectory {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!(
                "mbs-wallpaper-catalog-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed),
            ));
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn database(&self) -> PathBuf {
            self.0.join("config").join("wallpapers.sqlite3")
        }

        fn file(&self, name: &str) -> PathBuf {
            let path = self.0.join(name);
            std::fs::write(&path, b"fixture source bytes").unwrap();
            path
        }
    }

    impl Drop for TestDirectory {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn media_classification_keeps_html_explicit_and_requires_an_html_entry_point() {
        for (name, kind) in [
            ("photo.JPG", WallpaperKind::Image),
            ("photo.JPEG", WallpaperKind::Image),
            ("photo.png", WallpaperKind::Image),
            ("motion.GIF", WallpaperKind::Gif),
            ("motion.MP4", WallpaperKind::Video),
            ("index.HTML", WallpaperKind::Web),
        ] {
            assert_eq!(classify(Path::new(name)), Some(kind));
            assert_eq!(
                can_offer_in_explorer(Path::new(name)),
                kind != WallpaperKind::Web
            );
        }
        for name in ["theme.css", "script.js", "page.html.txt", "app.exe"] {
            assert_eq!(classify(Path::new(name)), None);
            assert!(!can_offer_in_explorer(Path::new(name)));
        }
    }

    #[test]
    fn catalog_persists_original_media_routes_without_copying_project_or_media_files() {
        let directory = TestDirectory::new();
        let database = directory.database();
        let html = directory.file("diseño 日本語.html");
        let css = directory.file("theme.css");
        let script = directory.file("script.js");
        let gif = directory.file("motion.gif");
        let video = directory.file("motion.mp4");
        let image = directory.file("photo.jpeg");
        let mut expected = Vec::new();
        for path in [&html, &gif, &video, &image] {
            let (_, entry) = add_to(&database, path, true).unwrap();
            assert_eq!(entry.path, *path);
            expected.push(entry);
        }
        let restored = load_from(&database).unwrap();
        assert_eq!(restored.entries, expected);
        assert_eq!(
            restored.selected,
            WallpaperSelection::Imported(expected[3].id)
        );
        assert_eq!(restored.revision, 4);
        assert!(css.is_file() && script.is_file());
        let config_files = std::fs::read_dir(database.parent().unwrap())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect::<Vec<_>>();
        assert_eq!(
            config_files,
            vec![std::ffi::OsString::from("wallpapers.sqlite3")]
        );
        for path in [&html, &gif, &video, &image, &css, &script] {
            assert_eq!(std::fs::read(path).unwrap(), b"fixture source bytes");
        }
    }

    #[test]
    fn duplicate_imports_reselect_one_entry_and_builtin_selection_survives_reload() {
        let directory = TestDirectory::new();
        let database = directory.database();
        let video = directory.file("motion.mp4");
        let (_, first) = add_to(&database, &video, true).unwrap();
        let initial = load_from(&database).unwrap();
        let (_, repeated) = add_to(&database, &video, true).unwrap();
        assert_eq!(repeated, first);
        assert_eq!(load_from(&database).unwrap().revision, initial.revision);
        let builtin = select_in(&database, WallpaperSelection::Builtin(4)).unwrap();
        assert_eq!(builtin.revision, initial.revision + 1);
        assert_eq!(
            load_from(&database).unwrap().selected,
            WallpaperSelection::Builtin(4)
        );
        let (reselected, _) = add_to(&database, &video, true).unwrap();
        assert_eq!(reselected.entries.len(), 1);
        assert_eq!(reselected.revision, builtin.revision + 1);
        assert_eq!(reselected.selected, WallpaperSelection::Imported(first.id));
        let before_invalid = std::fs::read(&database).unwrap();
        assert!(select_in(&database, WallpaperSelection::Imported(first.id + 100)).is_err());
        assert_eq!(std::fs::read(&database).unwrap(), before_invalid);
    }

    #[test]
    fn html_cannot_be_imported_from_desktop_or_file_context_actions() {
        let directory = TestDirectory::new();
        let database = directory.database();
        let html = directory.file("index.html");
        assert!(add_to(&database, &html, false).is_err());
        assert!(
            !database.exists(),
            "a rejected HTML action must not create a catalog"
        );
        let (_, entry) = add_to(&database, &html, true).unwrap();
        assert_eq!(entry.kind, WallpaperKind::Web);
        assert!(add_to(&database, &directory.0.join("missing.mp4"), true).is_err());
        assert_eq!(load_from(&database).unwrap().entries.len(), 1);
    }

    #[test]
    fn one_context_shares_selection_and_does_not_reload_every_gallery_frame() {
        let directory = TestDirectory::new();
        let database = directory.database();
        let ctx = Context::default();
        ctx.data_mut(|data| data.insert_temp(Id::new("wallpaper-test-database"), database.clone()));
        assert_eq!(catalog(&ctx).selected, WallpaperSelection::Builtin(3));
        let entry = add_from_gallery(&ctx, &directory.file("motion.gif")).unwrap();
        assert_eq!(selected_entry(&ctx), Some(entry.clone()));
        let revision = catalog(&ctx).revision;
        let _ = catalog(&ctx);
        assert_eq!(catalog(&ctx).revision, revision);
        // A new context represents the next launch and reads durable selection.
        let restarted = Context::default();
        restarted.data_mut(|data| data.insert_temp(Id::new("wallpaper-test-database"), database));
        assert_eq!(selected_entry(&restarted), Some(entry));
        assert_eq!(catalog(&restarted).revision, revision);
    }

    #[test]
    fn gallery_writes_do_not_block_frames_or_publish_superseded_selections() {
        let directory = TestDirectory::new();
        let database = directory.database();
        let ctx = Context::default();
        ctx.data_mut(|data| data.insert_temp(Id::new("wallpaper-test-database"), database.clone()));
        let first = add_from_gallery(&ctx, &directory.file("first.html")).unwrap();
        let selected = WallpaperSelection::Imported(first.id);
        let second = directory.file("second.html");
        let lock = Connection::open(&database).unwrap();
        lock.execute_batch("BEGIN EXCLUSIVE").unwrap();
        queue_gallery_add(&ctx, second).unwrap();
        select(&ctx, WallpaperSelection::Builtin(0)).unwrap();
        // The last choice matches the visible selection, but must still follow
        // both outstanding edits in the durable database.
        select(&ctx, selected).unwrap();
        for _ in 0..3 {
            poll_gallery(&ctx);
            assert_eq!(catalog(&ctx).selected, selected);
        }
        assert_eq!(writer(&ctx).unwrap().lock().unwrap().pending, 3);
        lock.execute_batch("ROLLBACK").unwrap();
        wait_for_gallery(&ctx);
        assert_eq!(catalog(&ctx).entries.len(), 2);
        assert_eq!(catalog(&ctx).selected, selected);
        assert_eq!(load_from(&database).unwrap().selected, selected);
        queue_gallery_add(&ctx, directory.0.join("missing.html")).unwrap();
        wait_for_gallery(&ctx);
        assert_eq!(catalog(&ctx).selected, selected);
        assert!(ctx.data(|data| data
            .get_temp::<String>(Id::new("wallpaper-gallery-error"))
            .is_some()));
    }

    #[test]
    fn reselecting_linked_wallpaper_requests_reload_without_rewriting_its_catalog() {
        let directory = TestDirectory::new();
        let database = directory.database();
        let ctx = Context::default();
        ctx.data_mut(|data| data.insert_temp(Id::new("wallpaper-test-database"), database.clone()));
        let entry = add_from_gallery(&ctx, &directory.file("index.html")).unwrap();
        let before = catalog(&ctx);
        let durable_bytes = std::fs::read(&database).unwrap();
        // The same route can point to newly fixed HTML/CSS/JS. Reselecting it
        // must restart rendering while retaining the one existing gallery row.
        std::fs::write(&entry.path, b"<html><body>restored source</body></html>").unwrap();
        select(&ctx, WallpaperSelection::Imported(entry.id)).unwrap();
        let after = catalog(&ctx);
        assert_eq!(after.revision, before.revision + 1);
        assert_eq!(after.entries, vec![entry.clone()]);
        assert_eq!(selected_entry(&ctx), Some(entry));
        assert_eq!(std::fs::read(&database).unwrap(), durable_bytes);
        assert_eq!(load_from(&database).unwrap().revision, before.revision);
    }
}
