// Buscador del explorador.
//
// La primera pulsacion crea un indice en memoria de todo el arbol bajo la
// carpeta actual, recorrido en paralelo por varios hilos. Cada tecla siguiente
// solo filtra ese indice (sin volver a tocar el disco), y si la consulta nueva
// es mas especifica que la anterior se filtran los resultados ya encontrados.

const SEARCH_MAX_RESULTS: usize = 2_000;
const SEARCH_INDEX_LIMIT: usize = 1_000_000;
const SEARCH_INDEX_TTL: Duration = Duration::from_secs(120);
const SEARCH_FRAME_BUDGET: Duration = Duration::from_millis(5);

struct IndexedItem {
    dir: u32,
    key_start: u32,
    key_len: u32,
    name: Box<str>,
    is_dir: bool,
    size: u64,
    modified: Option<std::time::SystemTime>,
}

/// Las claves de busqueda van todas seguidas en un solo bufer: filtrar un millon de nombres
/// recorre memoria contigua en vez de saltar entre un millon de reservas sueltas.
#[derive(Default)]
struct IndexData {
    items: Vec<IndexedItem>,
    keys: Vec<u8>,
}

impl IndexData {
    fn key(&self, item: &IndexedItem) -> &[u8] {
        let start = item.key_start as usize;
        &self.keys[start..start + item.key_len as usize]
    }
}

#[derive(Default)]
struct CrawlQueue {
    pending: VecDeque<PathBuf>,
    active: usize,
}

#[derive(Default)]
struct SearchIndexShared {
    dirs: RwLock<Vec<PathBuf>>,
    data: RwLock<IndexData>,
    queue: Mutex<CrawlQueue>,
    wake: Condvar,
    cancelled: AtomicBool,
    finished: AtomicBool,
    truncated: AtomicBool,
}

struct SearchIndex {
    roots: Vec<PathBuf>,
    show_hidden: bool,
    started: Instant,
    invalidated: bool,
    shared: Arc<SearchIndexShared>,
}

impl SearchIndex {
    fn start(roots: Vec<PathBuf>, show_hidden: bool, repaint: Option<egui::Context>) -> Self {
        let mut seen = HashSet::new();
        let unique_roots = roots
            .iter()
            .filter(|root| seen.insert(search_path_key(root)))
            .cloned()
            .collect::<Vec<_>>();
        // Con varias raices (Este equipo) unas contienen a otras: no se recorren dos veces.
        let root_keys = if unique_roots.len() > 1 {
            seen
        } else {
            HashSet::new()
        };
        let shared = Arc::new(SearchIndexShared::default());
        lock_unpoisoned(&shared.queue)
            .pending
            .extend(unique_roots.iter().cloned());

        let workers = thread::available_parallelism()
            .map(|count| count.get())
            .unwrap_or(4)
            .clamp(4, 16);
        let crawl_shared = Arc::clone(&shared);
        thread::spawn(move || {
            thread::scope(|scope| {
                for _ in 0..workers {
                    scope.spawn(|| search_crawl_worker(&crawl_shared, &root_keys, show_hidden));
                }
            });
            crawl_shared.finished.store(true, AtomicOrdering::Release);
            if let Some(ctx) = repaint {
                ctx.request_repaint();
            }
        });

        Self {
            roots,
            show_hidden,
            started: Instant::now(),
            invalidated: false,
            shared,
        }
    }

    fn finished(&self) -> bool {
        self.shared.finished.load(AtomicOrdering::Acquire)
    }

    fn truncated(&self) -> bool {
        self.shared.truncated.load(AtomicOrdering::Relaxed)
    }

    fn expired(&self) -> bool {
        self.invalidated || (self.finished() && self.started.elapsed() > SEARCH_INDEX_TTL)
    }

    fn reusable_for(&self, roots: &[PathBuf], show_hidden: bool) -> bool {
        !self.expired() && self.show_hidden == show_hidden && self.roots == roots
    }
}

impl Drop for SearchIndex {
    fn drop(&mut self) {
        let _queue = lock_unpoisoned(&self.shared.queue);
        self.shared.cancelled.store(true, AtomicOrdering::Relaxed);
        self.shared.wake.notify_all();
    }
}

#[derive(Default)]
struct ExplorerSearch {
    index: Option<SearchIndex>,
    applied: String,
    terms: Vec<String>,
    scanned: usize,
    results: Vec<FileManagerEntry>,
    searching: bool,
}

impl ExplorerSearch {
    fn clear_query(&mut self) {
        self.applied.clear();
        self.terms.clear();
        self.results.clear();
        self.scanned = 0;
        self.searching = false;
    }

    /// Descarta el indice tras cambios en disco; si hay una busqueda activa se relanza.
    fn invalidate(&mut self) {
        if let Some(index) = &mut self.index {
            index.invalidated = true;
        }
        self.applied.clear();
    }

    fn capped(&self) -> bool {
        self.results.len() >= SEARCH_MAX_RESULTS
    }

    /// Filtra los elementos nuevos del indice dentro del presupuesto de tiempo del frame.
    fn advance(&mut self, budget: Duration) -> bool {
        let Some(index) = &self.index else {
            self.searching = false;
            return false;
        };
        let deadline = Instant::now() + budget;
        let finished = index.finished();
        let data = read_unpoisoned(&index.shared.data);
        let items = &data.items;
        let dirs = read_unpoisoned(&index.shared.dirs);
        let mut added = false;
        'scan: while self.scanned < items.len() && self.results.len() < SEARCH_MAX_RESULTS {
            let end = (self.scanned + 4_096).min(items.len());
            while self.scanned < end {
                let item = &items[self.scanned];
                self.scanned += 1;
                let key = data.key(item);
                if self
                    .terms
                    .iter()
                    .all(|term| contains_bytes(key, term.as_bytes()))
                {
                    self.results
                        .push(FileManagerEntry::from_index(&dirs[item.dir as usize], item));
                    added = true;
                    if self.results.len() >= SEARCH_MAX_RESULTS {
                        break 'scan;
                    }
                }
            }
            if Instant::now() >= deadline {
                break;
            }
        }
        self.searching = !self.capped() && (!finished || self.scanned < items.len());
        added
    }
}

impl FileManagerState {
    fn update_search(&mut self, ctx: &egui::Context) {
        let query = self.search_query.trim();
        if query.is_empty() {
            if !self.search.applied.is_empty() {
                self.search.clear_query();
            }
            if self.search.index.as_ref().is_some_and(SearchIndex::expired) {
                self.search.index = None;
            }
            return;
        }

        if query != self.search.applied {
            let terms = search_terms(query);
            let fresh = self.search.applied.is_empty();
            let narrowing = !fresh
                && self.search.index.is_some()
                && self.search.terms.iter().all(|old| {
                    terms
                        .iter()
                        .any(|new_term| new_term.contains(old.as_str()))
                });
            self.search.applied = query.to_owned();
            if narrowing {
                // Todo lo que coincide con la consulta nueva ya coincidia con la anterior.
                self.search.results.retain(|entry| {
                    terms
                        .iter()
                        .all(|term| entry.name_key.contains(term.as_str()))
                });
            } else {
                self.search.results.clear();
                self.search.scanned = 0;
            }
            self.search.terms = terms;

            if fresh || self.search.index.is_none() {
                let roots = explorer_search_roots(self.computer_view, &self.current_path);
                let reusable = self
                    .search
                    .index
                    .as_ref()
                    .is_some_and(|index| index.reusable_for(&roots, self.show_hidden));
                if !reusable {
                    self.search.index =
                        Some(SearchIndex::start(roots, self.show_hidden, Some(ctx.clone())));
                    self.search.results.clear();
                    self.search.scanned = 0;
                }
            }
            self.reset_scroll = true;
        }

        if self.search.advance(SEARCH_FRAME_BUDGET) {
            sort_file_manager_entries(
                &mut self.search.results,
                self.sort_column,
                self.sort_ascending,
                self.folders_first,
            );
        }
        if self.search.searching {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
    }
}

fn search_crawl_worker(
    shared: &SearchIndexShared,
    root_keys: &HashSet<String>,
    show_hidden: bool,
) {
    let mut buffer = Vec::with_capacity(512);
    let mut keys = Vec::with_capacity(8 * 1024);
    loop {
        let directory = {
            let mut queue = lock_unpoisoned(&shared.queue);
            loop {
                if shared.cancelled.load(AtomicOrdering::Relaxed) {
                    return;
                }
                if let Some(directory) = queue.pending.pop_front() {
                    queue.active += 1;
                    break directory;
                }
                if queue.active == 0 {
                    shared.wake.notify_all();
                    return;
                }
                queue = shared
                    .wake
                    .wait(queue)
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
            }
        };

        let subdirs =
            search_read_directory(shared, &directory, root_keys, show_hidden, &mut buffer, &mut keys);

        let mut queue = lock_unpoisoned(&shared.queue);
        queue.active -= 1;
        let wake_others = !subdirs.is_empty() || queue.active == 0;
        queue.pending.extend(subdirs);
        if wake_others {
            shared.wake.notify_all();
        }
    }
}

fn search_read_directory(
    shared: &SearchIndexShared,
    directory: &std::path::Path,
    root_keys: &HashSet<String>,
    show_hidden: bool,
    buffer: &mut Vec<IndexedItem>,
    keys: &mut Vec<u8>,
) -> Vec<PathBuf> {
    let mut key = String::new();
    let mut subdirs = Vec::new();
    let Ok(read_dir) = std::fs::read_dir(directory) else {
        return subdirs;
    };
    let dir_index = {
        let mut dirs = write_unpoisoned(&shared.dirs);
        dirs.push(directory.to_path_buf());
        (dirs.len() - 1) as u32
    };
    for item in read_dir.flatten() {
        if shared.cancelled.load(AtomicOrdering::Relaxed) {
            break;
        }
        let Ok(file_type) = item.file_type() else {
            continue;
        };
        // En Windows los metadatos vienen con la enumeracion: no hay llamada extra al disco.
        let Ok(metadata) = item.metadata() else {
            continue;
        };
        let file_name = item.file_name();
        if !show_hidden && file_manager_entry_is_hidden(&file_name, &metadata) {
            continue;
        }
        let name = file_name.to_string_lossy();
        let is_dir = file_type.is_dir();
        if is_dir
            && !file_type.is_symlink()
            && !search_skips_directory(directory, &name, show_hidden)
        {
            let path = item.path();
            if root_keys.is_empty() || !root_keys.contains(&search_path_key(&path)) {
                subdirs.push(path);
            }
        }
        key.clear();
        fold_search_text_into(&name, &mut key);
        buffer.push(IndexedItem {
            dir: dir_index,
            key_start: keys.len() as u32,
            key_len: key.len() as u32,
            name: name.into_owned().into_boxed_str(),
            is_dir,
            size: metadata.len(),
            modified: metadata.modified().ok(),
        });
        keys.extend_from_slice(key.as_bytes());
    }
    if !buffer.is_empty() {
        let mut data = write_unpoisoned(&shared.data);
        if data.items.len() >= SEARCH_INDEX_LIMIT {
            shared.truncated.store(true, AtomicOrdering::Relaxed);
            shared.cancelled.store(true, AtomicOrdering::Relaxed);
        } else {
            let base = data.keys.len() as u32;
            data.keys.extend_from_slice(keys);
            data.items.extend(buffer.drain(..).map(|mut item| {
                item.key_start += base;
                item
            }));
        }
    }
    buffer.clear();
    keys.clear();
    subdirs
}

/// Carpetas enormes que no aportan resultados utiles; se pueden buscar mostrando ocultos.
fn search_skips_directory(parent: &std::path::Path, name: &str, show_hidden: bool) -> bool {
    if show_hidden {
        return false;
    }
    let lower = name.to_ascii_lowercase();
    match lower.as_str() {
        "$recycle.bin" | "system volume information" | "node_modules" | "__pycache__"
        | "$windows.~bt" | "$windows.~ws" | "$winreagent" => true,
        // Cache y datos internos de programas (Windows tambien la excluye de su indice).
        "appdata" => true,
        "windows" => parent.parent().is_none(),
        _ => false,
    }
}

fn search_path_key(path: &std::path::Path) -> String {
    path.to_string_lossy()
        .trim_end_matches(['\\', '/'])
        .to_lowercase()
}

fn search_terms(query: &str) -> Vec<String> {
    fold_search_text(query)
        .split_whitespace()
        .map(str::to_owned)
        .collect()
}

/// Minusculas sin tildes, para que "imagenes" encuentre "Imágenes".
fn fold_search_text(value: &str) -> String {
    let mut folded = String::with_capacity(value.len());
    fold_search_text_into(value, &mut folded);
    folded
}

fn fold_search_text_into(value: &str, folded: &mut String) {
    if value.is_ascii() {
        folded.extend(value.bytes().map(|byte| byte.to_ascii_lowercase() as char));
        return;
    }
    for ch in value.chars() {
        for lower in ch.to_lowercase() {
            folded.push(match lower {
                'á' | 'à' | 'ä' | 'â' | 'ã' | 'å' => 'a',
                'é' | 'è' | 'ë' | 'ê' => 'e',
                'í' | 'ì' | 'ï' | 'î' => 'i',
                'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
                'ú' | 'ù' | 'ü' | 'û' => 'u',
                'ñ' => 'n',
                'ç' => 'c',
                other => other,
            });
        }
    }
}

/// Busqueda de subcadena para nombres cortos: mas rapida que `str::contains`, que prepara un
/// buscador generico en cada llamada.
fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    let Some((&first, rest)) = needle.split_first() else {
        return true;
    };
    if needle.len() > haystack.len() {
        return false;
    }
    let last_start = haystack.len() - needle.len();
    let mut index = 0;
    while index <= last_start {
        if haystack[index] == first && haystack[index + 1..index + needle.len()] == *rest {
            return true;
        }
        index += 1;
    }
    false
}

fn lock_unpoisoned<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn read_unpoisoned<T>(lock: &RwLock<T>) -> std::sync::RwLockReadGuard<'_, T> {
    lock.read().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn write_unpoisoned<T>(lock: &RwLock<T>) -> std::sync::RwLockWriteGuard<'_, T> {
    lock.write().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
fn load_recursive_search_results(
    roots: Vec<PathBuf>,
    query: &str,
    show_hidden: bool,
) -> Vec<FileManagerEntry> {
    let index = SearchIndex::start(roots, show_hidden, None);
    while !index.finished() {
        thread::sleep(Duration::from_millis(2));
    }
    let mut search = ExplorerSearch {
        index: Some(index),
        terms: search_terms(query),
        ..Default::default()
    };
    while search.advance(Duration::from_secs(1)) || search.searching {}
    search.results
}
