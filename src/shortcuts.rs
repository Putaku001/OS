use std::path::PathBuf;

use eframe::egui::{Context, Event, Id, Key, Modifiers};
use rusqlite::{params, Connection};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    Settings,
    Explorer,
    Start,
    Tray,
    Overview,
    WorkspaceLeft,
    WorkspaceRight,
    Minimize,
    Maximize,
    Close,
    Float,
    SnapLeft,
    SnapRight,
    Copy,
    Cut,
    Paste,
    SelectAll,
    Undo,
    Redo,
    Back,
    Forward,
    Parent,
    Refresh,
    NewFolder,
    Delete,
    Address,
    Search,
    Launch(PathBuf),
}

impl Action {
    pub(crate) fn catalog() -> Vec<(Self, &'static str, &'static str)> {
        use Action::*;
        vec![
            (Settings, "Abrir Ajustes", "Sistema"),
            (Explorer, "Abrir Explorador", "Sistema"),
            (Start, "Menu principal", "Sistema"),
            (Tray, "Centro de control", "Sistema"),
            (Overview, "Vista de ventanas", "MBS"),
            (WorkspaceLeft, "Workspace anterior", "MBS"),
            (WorkspaceRight, "Workspace siguiente", "MBS"),
            (Minimize, "Minimizar ventana", "MBS"),
            (Maximize, "Maximizar / restaurar", "MBS"),
            (Close, "Cerrar ventana", "MBS"),
            (Float, "Ventana flotante", "MBS"),
            (SnapLeft, "Ajustar a la izquierda", "MBS"),
            (SnapRight, "Ajustar a la derecha", "MBS"),
            (Copy, "Copiar", "Edicion"),
            (Cut, "Cortar", "Edicion"),
            (Paste, "Pegar", "Edicion"),
            (SelectAll, "Seleccionar todo el texto", "Edicion"),
            (Undo, "Deshacer texto", "Edicion"),
            (Redo, "Rehacer texto", "Edicion"),
            (Back, "Atras", "Archivos"),
            (Forward, "Adelante", "Archivos"),
            (Parent, "Carpeta superior", "Archivos"),
            (Refresh, "Actualizar carpeta", "Archivos"),
            (NewFolder, "Nueva carpeta", "Archivos"),
            (Delete, "Enviar a la papelera", "Archivos"),
            (Address, "Editar ruta", "Archivos"),
            (Search, "Buscar archivos", "Archivos"),
        ]
    }

    fn encode(&self) -> String {
        match self {
            Self::Launch(path) => format!("launch:{}", path.display()),
            _ => format!("{self:?}"),
        }
    }

    fn decode(value: &str) -> Option<Self> {
        if let Some(path) = value.strip_prefix("launch:") {
            return Some(Self::Launch(PathBuf::from(path)));
        }
        Self::catalog()
            .into_iter()
            .map(|(action, _, _)| action)
            .find(|action| action.encode() == value)
    }

    pub(crate) fn category(&self) -> &'static str {
        Self::catalog()
            .into_iter()
            .find(|(action, _, _)| action == self)
            .map(|(_, _, category)| category)
            .unwrap_or("Aplicaciones")
    }

    fn text_action(&self) -> bool {
        matches!(
            self,
            Self::Copy | Self::Cut | Self::Paste | Self::SelectAll | Self::Undo | Self::Redo
        )
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Chord {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    pub keys: Vec<Key>,
}

impl Chord {
    fn overlaps(&self, other: &Self) -> bool {
        if self.ctrl != other.ctrl
            || self.alt != other.alt
            || self.shift != other.shift
            || self.win != other.win
        {
            return false;
        }
        if self.keys.is_empty() || other.keys.is_empty() {
            return self.keys == other.keys;
        }
        self.keys.iter().all(|k| other.keys.contains(k))
            || other.keys.iter().all(|k| self.keys.contains(k))
    }
    pub(crate) fn parse(text: &str) -> Result<Self, String> {
        let mut chord = Self::default();
        for part in text
            .split('+')
            .map(str::trim)
            .filter(|part| !part.is_empty())
        {
            match part.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => chord.ctrl = true,
                "alt" => chord.alt = true,
                "shift" => chord.shift = true,
                "win" | "super" => chord.win = true,
                _ => {
                    let key = Key::from_name(part)
                        .or_else(|| Key::from_name(&part.to_uppercase()))
                        .ok_or_else(|| format!("Tecla desconocida: {part}"))?;
                    if !chord.keys.contains(&key) {
                        chord.keys.push(key);
                    }
                }
            }
        }
        chord.keys.sort();
        if chord.keys.is_empty() && !(chord.win && !chord.ctrl && !chord.alt && !chord.shift) {
            return Err("Agrega al menos una tecla ademas de los modificadores.".into());
        }
        Ok(chord)
    }

    pub(crate) fn label(&self) -> String {
        let mut names = Vec::new();
        if self.ctrl {
            names.push("Ctrl");
        }
        if self.alt {
            names.push("Alt");
        }
        if self.shift {
            names.push("Shift");
        }
        if self.win {
            names.push("Win");
        }
        names.extend(self.keys.iter().map(|key| key.name()));
        names.join(" + ")
    }

    fn modifiers_match(&self, modifiers: Modifiers) -> bool {
        self.ctrl == modifiers.ctrl
            && self.alt == modifiers.alt
            && self.shift == modifiers.shift
            && self.win == modifiers.mac_cmd
    }

    fn matches(&self, modifiers: Modifiers, down: &[Key]) -> bool {
        self.modifiers_match(modifiers)
            && self.keys.len() == down.len()
            && self.keys.iter().all(|key| down.contains(key))
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Binding {
    pub id: u64,
    pub name: String,
    pub chord: Chord,
    pub action: Action,
    pub enabled: bool,
    pub startup: bool,
}

#[derive(Clone)]
pub(crate) struct Preferences {
    pub animations: bool,
    pub speed: f32,
    pub fps: u32,
    pub polling: bool,
    pub shortcuts_enabled: bool,
    pub gestures: bool,
    pub startup: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            animations: true,
            speed: 1.0,
            fps: 60,
            polling: true,
            shortcuts_enabled: true,
            gestures: true,
            startup: true,
        }
    }
}

#[derive(Clone)]
pub(crate) struct Editor {
    pub binding: Binding,
    pub combination: String,
    pub recording: bool,
    pub recorded: Chord,
    pub error: Option<String>,
}

#[derive(Clone)]
pub(crate) struct ShortcutState {
    pub bindings: Vec<Binding>,
    pub preferences: Preferences,
    pub editor: Option<Editor>,
    pub filter: String,
    pub category: String,
    pub status: Option<String>,
    pub clear_cache: bool,
    pub last_action: Option<String>,
    startup_done: bool,
    held_latch: bool,
}

impl Default for ShortcutState {
    fn default() -> Self {
        use Action::*;
        let defaults = [
            (Settings, "Ctrl+Alt+S"),
            (Explorer, "Ctrl+Alt+E"),
            (Start, "Home"),
            (Tray, "Ctrl+Alt+A"),
            (Overview, "Ctrl+Alt+O"),
            (Overview, "Ctrl+Alt+Tab"),
            (WorkspaceLeft, "Ctrl+Alt+ArrowUp"),
            (WorkspaceLeft, "Ctrl+Alt+ArrowLeft"),
            (WorkspaceRight, "Ctrl+Alt+ArrowRight"),
            (Minimize, "Ctrl+Alt+M"),
            (Maximize, "Ctrl+Alt+Return"),
            (Close, "Ctrl+Alt+Q"),
            (Float, "Ctrl+Alt+F"),
            (SnapLeft, "Ctrl+Alt+Shift+ArrowLeft"),
            (SnapRight, "Ctrl+Alt+Shift+ArrowRight"),
            (Copy, "Ctrl+C"),
            (Cut, "Ctrl+X"),
            (Paste, "Ctrl+V"),
            (SelectAll, "Ctrl+A"),
            (Undo, "Ctrl+Z"),
            (Redo, "Ctrl+Y"),
            (Redo, "Ctrl+Shift+Z"),
            (Back, "Alt+ArrowLeft"),
            (Forward, "Alt+ArrowRight"),
            (Parent, "Alt+ArrowUp"),
            (Refresh, "F5"),
            (NewFolder, "Ctrl+Shift+N"),
            (Delete, "Delete"),
            (Address, "Ctrl+L"),
            (Search, "Ctrl+F"),
            (Start, "Win"),
            (WorkspaceRight, "Ctrl+Alt+ArrowDown"),
        ];
        Self {
            bindings: defaults
                .into_iter()
                .enumerate()
                .map(|(index, (action, keys))| Binding {
                    id: index as u64 + 1,
                    name: Action::catalog()
                        .into_iter()
                        .find(|(a, _, _)| a == &action)
                        .unwrap()
                        .1
                        .into(),
                    chord: Chord::parse(keys).expect("valid default shortcut"),
                    action,
                    enabled: true,
                    startup: false,
                })
                .collect(),
            preferences: Preferences::default(),
            editor: None,
            filter: String::new(),
            category: "Todos".into(),
            status: None,
            clear_cache: false,
            last_action: None,
            startup_done: false,
            held_latch: false,
        }
    }
}

fn state_id() -> Id {
    Id::new("system-keyboard-shortcuts")
}

pub(crate) fn get(ctx: &Context) -> ShortcutState {
    ctx.data(|data| data.get_temp(state_id()))
        .unwrap_or_default()
}

pub(crate) fn put(ctx: &Context, state: ShortcutState) {
    ctx.data_mut(|data| data.insert_temp(state_id(), state));
}

pub(crate) fn initialize(ctx: &Context) {
    let mut state = ShortcutState::default();
    match database().and_then(|connection| state.load(&connection)) {
        Ok(()) => {}
        Err(error) => state.status = Some(format!("No se pudo leer la configuracion: {error}")),
    }
    put(ctx, state);
}

fn database() -> Result<Connection, String> {
    let root = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("HOME"))
        .ok_or("No existe una carpeta de configuracion de usuario")?;
    let folder = PathBuf::from(root).join("Rimios");
    std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    let db = Connection::open(folder.join("execution.sqlite3")).map_err(|e| e.to_string())?;
    db.execute_batch("CREATE TABLE IF NOT EXISTS shortcuts(id INTEGER PRIMARY KEY,name TEXT NOT NULL,chord TEXT NOT NULL,action TEXT NOT NULL,enabled INTEGER NOT NULL,startup INTEGER NOT NULL);
        CREATE TABLE IF NOT EXISTS preferences(key TEXT PRIMARY KEY,value TEXT NOT NULL);").map_err(|e|e.to_string())?;
    Ok(db)
}

impl ShortcutState {
    fn load(&mut self, connection: &Connection) -> Result<(), String> {
        let mut statement = connection
            .prepare("SELECT id,name,chord,action,enabled,startup FROM shortcuts ORDER BY id")
            .map_err(|e| e.to_string())?;
        let rows = statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, u64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, bool>(4)?,
                    row.get::<_, bool>(5)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        let mut bindings = Vec::new();
        for row in rows {
            let (id, name, chord, action, enabled, startup) = row.map_err(|e| e.to_string())?;
            bindings.push(Binding {
                id,
                name,
                chord: Chord::parse(&chord)?,
                action: Action::decode(&action).ok_or("Accion desconocida")?,
                enabled,
                startup,
            });
        }
        let initialized = connection
            .query_row(
                "SELECT value FROM preferences WHERE key='initialized'",
                [],
                |row| row.get::<_, String>(0),
            )
            .is_ok();
        if initialized {
            self.bindings = bindings;
        }
        let read = |key: &str| {
            connection
                .query_row("SELECT value FROM preferences WHERE key=?1", [key], |row| {
                    row.get::<_, String>(0)
                })
                .ok()
        };
        if read("workspace-bindings-v2").is_none() && initialized {
            let up = Chord::parse("Ctrl+Alt+ArrowUp")?;
            for binding in &mut self.bindings {
                if binding.action == Action::Overview && binding.chord == up {
                    binding.action = Action::WorkspaceLeft;
                    binding.name = "Workspace anterior".into();
                }
            }
            let down = Chord::parse("Ctrl+Alt+ArrowDown")?;
            if !self.bindings.iter().any(|b| b.chord.overlaps(&down)) {
                self.bindings.push(Binding {
                    id: self.bindings.iter().map(|b| b.id).max().unwrap_or(0) + 1,
                    name: "Workspace siguiente".into(),
                    chord: down,
                    action: Action::WorkspaceRight,
                    enabled: true,
                    startup: false,
                });
            }
        }
        if let Some(v) = read("animations") {
            self.preferences.animations = v == "true";
        }
        if let Some(v) = read("polling") {
            self.preferences.polling = v == "true";
        }
        if let Some(v) = read("shortcuts") {
            self.preferences.shortcuts_enabled = v == "true";
        }
        if let Some(v) = read("gestures") {
            self.preferences.gestures = v == "true";
        }
        if let Some(v) = read("startup") {
            self.preferences.startup = v == "true";
        }
        if let Some(v) = read("speed")
            .and_then(|v| v.parse::<f32>().ok())
            .filter(|v| v.is_finite())
        {
            self.preferences.speed = v.clamp(0.5, 2.5);
        }
        if let Some(v) = read("fps").and_then(|v| v.parse::<u32>().ok()) {
            self.preferences.fps = v.clamp(30, 144);
        }
        Ok(())
    }

    fn save_to(&self, db: &mut Connection) -> Result<(), String> {
        let tx = db.transaction().map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM shortcuts", [])
            .map_err(|e| e.to_string())?;
        for b in &self.bindings {
            tx.execute(
                "INSERT INTO shortcuts VALUES(?1,?2,?3,?4,?5,?6)",
                params![
                    b.id,
                    b.name,
                    b.chord.label(),
                    b.action.encode(),
                    b.enabled,
                    b.startup
                ],
            )
            .map_err(|e| e.to_string())?;
        }
        let p = &self.preferences;
        for (key, value) in [
            ("initialized", "true".into()),
            ("workspace-bindings-v2", "true".into()),
            ("animations", p.animations.to_string()),
            ("polling", p.polling.to_string()),
            ("shortcuts", p.shortcuts_enabled.to_string()),
            ("gestures", p.gestures.to_string()),
            ("startup", p.startup.to_string()),
            ("speed", p.speed.to_string()),
            ("fps", p.fps.to_string()),
        ] {
            tx.execute(
                "INSERT OR REPLACE INTO preferences VALUES(?1,?2)",
                params![key, value],
            )
            .map_err(|e| e.to_string())?;
        }
        tx.commit().map_err(|e| e.to_string())
    }

    pub(crate) fn save(&mut self) {
        self.status = Some(match database().and_then(|mut db| self.save_to(&mut db)) {
            Ok(()) => "Cambios guardados".into(),
            Err(e) => format!("Error al guardar: {e}"),
        });
    }

    pub(crate) fn validate(&self, binding: &Binding) -> Result<(), String> {
        if binding.name.trim().is_empty() {
            return Err("Escribe un nombre.".into());
        }
        if binding.chord.keys.is_empty() && !binding.chord.win {
            return Err("Selecciona una combinacion.".into());
        }
        if let Some(other) = self.bindings.iter().find(|other| {
            other.id != binding.id
                && other.enabled
                && binding.enabled
                && other.chord.overlaps(&binding.chord)
        }) {
            return Err(format!("Esta combinacion ya pertenece a: {}", other.name));
        }
        if let Action::Launch(path) = &binding.action {
            if !path.is_file() {
                return Err("Selecciona un programa o acceso directo existente.".into());
            }
        }
        Ok(())
    }
}

// Input is resolved before any app paints so remapped editing keys do not fire twice.
pub(crate) fn dispatch(ctx: &Context) -> Vec<Action> {
    let win_released = crate::desktop::take_system_start_key_press();
    let mut state = get(ctx);
    let mut actions = Vec::new();
    if !state.startup_done {
        state.startup_done = true;
        if state.preferences.startup {
            actions.extend(
                state
                    .bindings
                    .iter()
                    .filter(|b| b.enabled && b.startup)
                    .filter(|b| {
                        matches!(
                            b.action,
                            Action::Launch(_) | Action::Settings | Action::Explorer
                        )
                    })
                    .map(|b| b.action.clone()),
            );
        }
    }
    if let Some(editor) = &mut state.editor {
        if editor.recording {
            ctx.input_mut(|input| {
                let mut modifiers = input.modifiers;
                modifiers.mac_cmd |= crate::desktop::system_start_key_held() || win_released;
                let mut keys: Vec<_> = input.keys_down.iter().copied().collect();
                for event in &input.events {
                    let key = match event {
                        Event::Copy => Some(Key::C),
                        Event::Cut => Some(Key::X),
                        Event::Paste(_) => Some(Key::V),
                        Event::Key {
                            key,
                            pressed: true,
                            repeat: false,
                            ..
                        } => Some(*key),
                        _ => None,
                    };
                    if let Some(key) = key {
                        if !keys.contains(&key) {
                            keys.push(key);
                        }
                    }
                }
                if !keys.is_empty() || modifiers.mac_cmd {
                    editor.recorded.ctrl |= modifiers.ctrl;
                    editor.recorded.alt |= modifiers.alt;
                    editor.recorded.shift |= modifiers.shift;
                    editor.recorded.win |= modifiers.mac_cmd;
                    for key in keys {
                        if !editor.recorded.keys.contains(&key) {
                            editor.recorded.keys.push(key);
                        }
                    }
                    editor.recorded.keys.sort();
                    editor.combination = editor.recorded.label();
                }
                input.events.retain(|event| {
                    !matches!(
                        event,
                        Event::Key { .. }
                            | Event::Text(_)
                            | Event::Copy
                            | Event::Cut
                            | Event::Paste(_)
                    )
                });
            });
        }
        put(ctx, state);
        return actions;
    }
    let text_focus = ctx.wants_keyboard_input();
    let (mut modifiers, mut down, events) = ctx.input(|i| {
        (
            i.modifiers,
            i.keys_down.iter().copied().collect::<Vec<_>>(),
            i.events.clone(),
        )
    });
    modifiers.mac_cmd |= crate::desktop::system_start_key_held() || win_released;
    // Winit emits clipboard events in place of Key(C/X/V) on Windows.
    let clipboard_key = events.iter().find_map(|e| match e {
        Event::Copy => Some(Key::C),
        Event::Cut => Some(Key::X),
        Event::Paste(_) => Some(Key::V),
        _ => None,
    });
    if let Some(key) = clipboard_key {
        if !down.contains(&key) {
            down.push(key);
        }
    }
    let pressed = win_released
        || clipboard_key.is_some()
        || events.iter().any(|e| {
            matches!(
                e,
                Event::Key {
                    pressed: true,
                    repeat: false,
                    ..
                }
            )
        });
    if down.is_empty() {
        state.held_latch = false;
    }
    let matched = state
        .preferences
        .shortcuts_enabled
        .then(|| {
            state
                .bindings
                .iter()
                .find(|b| b.enabled && b.chord.matches(modifiers, &down))
        })
        .flatten()
        .cloned();
    if pressed && !state.held_latch {
        if let Some(binding) = matched {
            if !text_focus || binding.action.text_action() || binding.chord.alt || binding.chord.win
            {
                state.held_latch = true;
                ctx.input_mut(|input| {
                    input.events.retain(|e| {
                        !matches!(
                            e,
                            Event::Key { pressed: true, .. }
                                | Event::Text(_)
                                | Event::Copy
                                | Event::Cut
                                | Event::Paste(_)
                        )
                    })
                });
                if text_focus && binding.action.text_action() {
                    inject_edit_event(ctx, &binding.action, &events);
                } else {
                    actions.push(binding.action.clone());
                }
                state.last_action = Some(binding.name);
            }
        } else if text_focus && state.preferences.shortcuts_enabled {
            // Suppress old editing bindings after remapping them.
            let defaults = ShortcutState::default();
            if defaults
                .bindings
                .iter()
                .any(|b| b.action.text_action() && b.chord.matches(modifiers, &down))
            {
                ctx.input_mut(|input| {
                    input.events.retain(|e| {
                        !matches!(
                            e,
                            Event::Key { pressed: true, .. }
                                | Event::Copy
                                | Event::Cut
                                | Event::Paste(_)
                        )
                    })
                });
            }
        }
    }
    put(ctx, state);
    actions
}

fn inject_edit_event(ctx: &Context, action: &Action, original: &[Event]) {
    let event = match action {
        Action::Copy => Event::Copy,
        Action::Cut => Event::Cut,
        Action::Paste => {
            let text = original
                .iter()
                .find_map(|e| {
                    if let Event::Paste(text) = e {
                        Some(text.clone())
                    } else {
                        None
                    }
                })
                .or_else(|| arboard::Clipboard::new().ok()?.get_text().ok());
            let Some(text) = text else {
                return;
            };
            Event::Paste(text)
        }
        _ => Event::Key {
            key: match action {
                Action::SelectAll => Key::A,
                Action::Undo => Key::Z,
                _ => Key::Y,
            },
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::CTRL,
        },
    };
    ctx.input_mut(|i| i.events.push(event));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chords_accept_multiple_keys_and_ignore_order() {
        let chord = Chord::parse("Shift+Ctrl+K+J+Alt").unwrap();
        assert_eq!(chord, Chord::parse("Ctrl+Alt+Shift+J+K").unwrap());
        assert!(chord.matches(
            Modifiers {
                ctrl: true,
                alt: true,
                shift: true,
                ..Modifiers::default()
            },
            &[Key::J, Key::K]
        ));
        assert!(!chord.matches(Modifiers::CTRL, &[Key::J, Key::K]));
        assert!(Chord::parse("Ctrl+NoSuchKey").is_err());
    }

    #[test]
    fn conflicting_enabled_shortcuts_are_rejected() {
        let state = ShortcutState::default();
        let mut binding = state.bindings[0].clone();
        binding.id = 900;
        assert!(state.validate(&binding).is_err());
        binding.enabled = false;
        assert!(state.validate(&binding).is_ok());
    }

    #[test]
    fn edits_and_preferences_survive_database_reload() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE shortcuts(id INTEGER PRIMARY KEY,name TEXT,chord TEXT,action TEXT,enabled INTEGER,startup INTEGER); CREATE TABLE preferences(key TEXT PRIMARY KEY,value TEXT);").unwrap();
        let mut state = ShortcutState::default();
        state.bindings[0].chord = Chord::parse("Ctrl+Alt+Shift+S+K").unwrap();
        state.preferences.fps = 120;
        state.save_to(&mut db).unwrap();
        let mut restored = ShortcutState::default();
        restored.load(&db).unwrap();
        assert_eq!(restored.bindings[0].chord, state.bindings[0].chord);
        assert_eq!(restored.preferences.fps, 120);
    }

    #[test]
    fn dispatches_multi_key_launch_once_and_suppresses_it_during_recording() {
        let ctx = Context::default();
        let mut state = ShortcutState::default();
        state.bindings[0].chord = Chord::parse("Ctrl+Alt+J+K").unwrap();
        put(&ctx, state);
        let mods = Modifiers {
            ctrl: true,
            alt: true,
            ..Modifiers::default()
        };
        let event = |key| Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: mods,
        };
        let mut actions = Vec::new();
        let _ = ctx.run(
            eframe::egui::RawInput {
                modifiers: mods,
                events: vec![event(Key::J)],
                ..Default::default()
            },
            |ctx| actions = dispatch(ctx),
        );
        assert!(actions.is_empty());
        let _ = ctx.run(
            eframe::egui::RawInput {
                modifiers: mods,
                events: vec![event(Key::K)],
                ..Default::default()
            },
            |ctx| actions = dispatch(ctx),
        );
        assert_eq!(actions, vec![Action::Settings]);
        let _ = ctx.run(Default::default(), |ctx| actions = dispatch(ctx));
        assert!(actions.is_empty());
        let mut state = get(&ctx);
        state.editor = Some(Editor {
            binding: state.bindings[0].clone(),
            combination: String::new(),
            recording: true,
            recorded: Chord::default(),
            error: None,
        });
        put(&ctx, state);
        let _ = ctx.run(
            eframe::egui::RawInput {
                modifiers: mods,
                events: vec![event(Key::S)],
                ..Default::default()
            },
            |ctx| actions = dispatch(ctx),
        );
        assert!(actions.is_empty());
        assert!(get(&ctx).editor.unwrap().recorded.keys.contains(&Key::S));
    }
}
