// Preferred cells belong to the user's arrangement, not to a temporary viewport.
const DESKTOP_LAYOUT_HEADER: &[u8] = b"MBS-DESKTOP-LAYOUT\0\x01";
const DESKTOP_LAYOUT_MAX_ENTRIES: usize = 16_384;
const DESKTOP_LAYOUT_MAX_CELL: usize = 16_383;
const DESKTOP_LAYOUT_MAX_KEY_BYTES: usize = 131_072;
const DESKTOP_LAYOUT_MAX_BYTES: u64 = 16 * 1024 * 1024;

fn desktop_layout_config_path() -> std::io::Result<PathBuf> {
    if let Some(directory) = std::env::var_os("MBS_CONFIG_DIR").filter(|value| !value.is_empty()) {
        return Ok(PathBuf::from(directory).join("desktop-layout.bin"));
    }
    let directory = std::env::var_os("LOCALAPPDATA")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("USERPROFILE")
                .filter(|value| !value.is_empty())
                .map(|profile| PathBuf::from(profile).join("AppData").join("Local"))
        })
        .ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "No se encontró la carpeta local de MBS.",
            )
        })?;
    Ok(directory.join("MBS").join("desktop-layout.bin"))
}

fn load_desktop_layout() -> HashMap<String, DesktopCell> {
    desktop_layout_config_path()
        .map(|path| load_desktop_layout_from(&path))
        .unwrap_or_default()
}

fn save_desktop_layout(cells: &HashMap<String, DesktopCell>) -> std::io::Result<()> {
    save_desktop_layout_to(&desktop_layout_config_path()?, cells)
}

fn load_desktop_layout_from(path: &std::path::Path) -> HashMap<String, DesktopCell> {
    let read = || -> Option<HashMap<String, DesktopCell>> {
        use std::io::Read;
        // Bound the read itself, including if another process grows the file.
        let mut file = std::fs::File::open(path)
            .ok()?
            .take(DESKTOP_LAYOUT_MAX_BYTES + 1);
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).ok()?;
        if bytes.len() as u64 > DESKTOP_LAYOUT_MAX_BYTES {
            return None;
        }
        parse_desktop_layout(&bytes)
    };
    read().unwrap_or_default()
}

fn parse_desktop_layout(bytes: &[u8]) -> Option<HashMap<String, DesktopCell>> {
    fn read_u32(bytes: &mut &[u8]) -> Option<usize> {
        let (value, remaining) = bytes.split_at_checked(4)?;
        *bytes = remaining;
        Some(u32::from_le_bytes(value.try_into().ok()?) as usize)
    }

    let mut bytes = bytes.strip_prefix(DESKTOP_LAYOUT_HEADER)?;
    let count = read_u32(&mut bytes)?;
    if count > DESKTOP_LAYOUT_MAX_ENTRIES {
        return None;
    }
    let mut cells = HashMap::with_capacity(count);
    for _ in 0..count {
        let col = read_u32(&mut bytes)?;
        let row = read_u32(&mut bytes)?;
        let key_length = read_u32(&mut bytes)?;
        if col > DESKTOP_LAYOUT_MAX_CELL
            || row > DESKTOP_LAYOUT_MAX_CELL
            || key_length == 0
            || key_length > DESKTOP_LAYOUT_MAX_KEY_BYTES
        {
            return None;
        }
        let (key, remaining) = bytes.split_at_checked(key_length)?;
        bytes = remaining;
        let key = std::str::from_utf8(key).ok()?.to_owned();
        if cells.insert(key, DesktopCell { col, row }).is_some() {
            return None;
        }
    }
    bytes.is_empty().then_some(cells)
}

fn serialize_desktop_layout(cells: &HashMap<String, DesktopCell>) -> std::io::Result<Vec<u8>> {
    let invalid = || {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "La distribución del escritorio contiene casillas no válidas.",
        )
    };
    if cells.len() > DESKTOP_LAYOUT_MAX_ENTRIES {
        return Err(invalid());
    }
    let mut entries = cells.iter().collect::<Vec<_>>();
    entries.sort_unstable_by(|left, right| left.0.cmp(right.0));
    let mut bytes = DESKTOP_LAYOUT_HEADER.to_vec();
    bytes.extend_from_slice(&(entries.len() as u32).to_le_bytes());
    for (key, cell) in entries {
        if cell.col > DESKTOP_LAYOUT_MAX_CELL
            || cell.row > DESKTOP_LAYOUT_MAX_CELL
            || key.is_empty()
            || key.len() > DESKTOP_LAYOUT_MAX_KEY_BYTES
        {
            return Err(invalid());
        }
        bytes.extend_from_slice(&(cell.col as u32).to_le_bytes());
        bytes.extend_from_slice(&(cell.row as u32).to_le_bytes());
        bytes.extend_from_slice(&(key.len() as u32).to_le_bytes());
        bytes.extend_from_slice(key.as_bytes());
        if bytes.len() as u64 > DESKTOP_LAYOUT_MAX_BYTES {
            return Err(invalid());
        }
    }
    Ok(bytes)
}

fn save_desktop_layout_to(
    path: &std::path::Path,
    cells: &HashMap<String, DesktopCell>,
) -> std::io::Result<()> {
    use std::io::Write;
    static NEXT_WRITE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

    let bytes = serialize_desktop_layout(cells)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let sequence = NEXT_WRITE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let temporary = path.with_extension(format!("{}.{}.tmp", std::process::id(), sequence));
    // Never remove the old layout to make a save succeed. A failed replacement
    // leaves the last complete arrangement available for the next launch.
    let write = || -> std::io::Result<()> {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&temporary, path)
    };
    let result = write();
    if result.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    result
}

#[cfg(test)]
mod desktop_layout_storage_tests {
    use super::*;

    fn arrangement() -> HashMap<String, DesktopCell> {
        HashMap::from([
            (
                "C:\\Escritorio\\carpetas\\diseño\n日本語".to_owned(),
                DesktopCell { col: 0, row: 3 },
            ),
            (
                "C:\\Escritorio\\accesos\\Música 🎵.lnk".to_owned(),
                DesktopCell { col: 9, row: 1 },
            ),
        ])
    }

    #[test]
    fn desktop_layout_storage_retains_unicode_paths_and_separated_groups() {
        let cells = arrangement();
        let bytes = serialize_desktop_layout(&cells).unwrap();
        assert_eq!(parse_desktop_layout(&bytes), Some(cells));
    }

    #[test]
    fn desktop_layout_storage_is_deterministic_and_rejects_corruption() {
        let cells = arrangement();
        let bytes = serialize_desktop_layout(&cells).unwrap();
        let mut entries = cells.into_iter().collect::<Vec<_>>();
        entries.reverse();
        let reversed = entries.into_iter().collect::<HashMap<_, _>>();
        assert_eq!(serialize_desktop_layout(&reversed).unwrap(), bytes);
        for length in 0..bytes.len() {
            assert!(parse_desktop_layout(&bytes[..length]).is_none());
        }
        let mut future_version = bytes.clone();
        future_version[DESKTOP_LAYOUT_HEADER.len() - 1] = 2;
        assert!(parse_desktop_layout(&future_version).is_none());
        let mut excessive_count = DESKTOP_LAYOUT_HEADER.to_vec();
        excessive_count.extend_from_slice(&u32::MAX.to_le_bytes());
        assert!(parse_desktop_layout(&excessive_count).is_none());
        let invalid_cell = HashMap::from([(
            "file".to_owned(),
            DesktopCell {
                col: usize::MAX,
                row: 0,
            },
        )]);
        assert!(serialize_desktop_layout(&invalid_cell).is_err());
    }

    #[test]
    fn desktop_layout_storage_replaces_existing_save_and_keeps_it_on_invalid_write() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "mbs-desktop-layout-{}-{unique}",
            std::process::id()
        ));
        let path = directory.join("desktop-layout.bin");
        assert!(load_desktop_layout_from(&path).is_empty());
        let mut cells = arrangement();
        save_desktop_layout_to(&path, &cells).unwrap();
        cells
            .get_mut("C:\\Escritorio\\accesos\\Música 🎵.lnk")
            .unwrap()
            .col = 5;
        save_desktop_layout_to(&path, &cells).unwrap();
        assert_eq!(load_desktop_layout_from(&path), cells);
        let invalid = HashMap::from([("".to_owned(), DesktopCell { col: 0, row: 0 })]);
        assert!(save_desktop_layout_to(&path, &invalid).is_err());
        assert_eq!(load_desktop_layout_from(&path), cells);
        assert_eq!(std::fs::read_dir(&directory).unwrap().count(), 1);
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(directory).unwrap();
    }
}
