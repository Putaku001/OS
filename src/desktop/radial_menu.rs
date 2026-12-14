//! Contextual rings for the MBS desktop. Each open menu owns its Shell
//! session so extension command IDs never outlive the selection they came from.
use super::*;
use desktop_names::{Change, Edit, NameDialog};
use egui_phosphor::regular as icon;
use radial_geometry::Ring;
use shell_verbs::{ShellEntry, ShellMenu};

mod actions;
mod interaction;
#[cfg(debug_assertions)]
mod review;
#[cfg(test)]
mod tests;

#[derive(Default)]
pub(super) struct DesktopContext {
    menu: Option<Menu>,
    editor: Option<NameDialog>,
    edit_anchor: Pos2,
    undo: Option<Undo>,
}

impl DesktopContext {
    pub(super) fn active(&self) -> bool {
        self.menu.is_some() || self.editor.is_some()
    }

    pub(super) fn dismiss(&mut self) {
        self.menu = None;
    }
}

enum Undo {
    File(Change),
    Layout(HashMap<String, DesktopCell>),
}

impl Undo {
    fn label(&self) -> &'static str {
        match self {
            Self::File(change) => change.undo_label(),
            Self::Layout(_) => "Deshacer ordenación",
        }
    }
}

enum Target {
    Background(PathBuf),
    Files {
        paths: Vec<PathBuf>,
        folder: Option<PathBuf>,
        linked: bool,
        member: bool,
    },
    Drawer {
        id: String,
        large: bool,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Command {
    View,
    Size(u8),
    Grid,
    Icons,
    SortBy,
    Sort(DesktopSort),
    Refresh,
    Paste,
    Undo,
    New,
    NewFolder,
    NewText,
    NewDrawer,
    Display,
    Personalize,
    Wallpaper,
    DesktopFolder,
    Open,
    Copy,
    Cut,
    Rename,
    Delete,
    CopyPath,
    Properties,
    Location,
    RunAs,
    SetWallpaper,
    EditDrawer,
    ResizeDrawer,
    Ungroup,
    Apps,
    More,
    Shell(u32),
    Back,
    Previous,
    Next,
}

#[derive(Clone)]
struct Item {
    command: Command,
    label: String,
    glyph: &'static str,
    texture: Option<TextureHandle>,
    children: Vec<Item>,
    enabled: bool,
    checked: bool,
}

impl Item {
    fn new(command: Command, glyph: &'static str, label: impl Into<String>) -> Self {
        Self {
            command,
            glyph,
            label: label.into(),
            texture: None,
            children: Vec::new(),
            enabled: true,
            checked: false,
        }
    }

    fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    fn with(mut self, children: Vec<Self>) -> Self {
        self.children = children;
        self
    }
}

struct Menu {
    anchor: Pos2,
    target: Target,
    root: Vec<Item>,
    shell: Option<ShellMenu>,
    loading: bool,
    navigation: interaction::Navigation,
}

fn system_options(view: DesktopViewOptions, undo: Option<&Undo>, paste: bool) -> Vec<Item> {
    use Command::*;
    let visible = !view.icons_hidden;
    let sizes = vec![
        Item::new(Size(48), icon::SQUARE, "Iconos grandes").checked(view.size() == 48.0),
        Item::new(Size(38), icon::GRID_FOUR, "Iconos medianos").checked(view.size() == 38.0),
        Item::new(Size(30), icon::GRID_NINE, "Iconos pequeños").checked(view.size() == 30.0),
        Item::new(Grid, icon::DOTS_NINE, "Mostrar cuadrícula").checked(view.overlays.grid),
        Item::new(Icons, icon::EYE, "Mostrar iconos del escritorio").checked(visible),
    ];
    let sort = vec![
        Item::new(Sort(DesktopSort::Name), icon::SORT_ASCENDING, "Nombre"),
        Item::new(Sort(DesktopSort::Size), icon::ARROWS_OUT_SIMPLE, "Tamaño"),
        Item::new(Sort(DesktopSort::Kind), icon::FILES, "Tipo de elemento"),
        Item::new(
            Sort(DesktopSort::Modified),
            icon::CLOCK,
            "Fecha de modificación",
        ),
    ];
    vec![
        Item::new(View, icon::SQUARES_FOUR, "Ver").with(sizes),
        Item::new(SortBy, icon::ARROWS_DOWN_UP, "Ordenar por")
            .with(sort)
            .enabled(visible),
        Item::new(Refresh, icon::ARROW_CLOCKWISE, "Actualizar"),
        Item::new(Paste, icon::CLIPBOARD, "Pegar").enabled(paste),
        Item::new(
            Undo,
            icon::ARROW_U_UP_LEFT,
            undo.map_or("Deshacer", |u| u.label()),
        )
        .enabled(undo.is_some()),
        Item::new(New, icon::PLUS_CIRCLE, "Nuevo").with(vec![
            Item::new(NewFolder, icon::FOLDER_PLUS, "Carpeta"),
            Item::new(NewText, icon::FILE_TEXT, "Documento de texto"),
            Item::new(NewDrawer, icon::STACK_PLUS, "Cajón").enabled(visible),
        ]),
        Item::new(Display, icon::MONITOR, "Configuración de pantalla"),
        Item::new(Personalize, icon::PAINT_BRUSH, "Personalizar"),
        Item::new(Apps, icon::CIRCLES_FOUR, "Aplicaciones").enabled(false),
        Item::new(More, icon::DOTS_THREE, "Mostrar más opciones").with(vec![
            Item::new(
                DesktopFolder,
                icon::FOLDER_OPEN,
                "Abrir escritorio en el Explorador",
            ),
            Item::new(Wallpaper, icon::IMAGE, "Cambiar fondo"),
        ]),
    ]
}

fn file_options(
    paths: &[PathBuf],
    folder: bool,
    linked: bool,
    member: bool,
    paste: bool,
) -> Vec<Item> {
    use Command::*;
    let single = paths.len() == 1;
    let mut main = vec![
        Item::new(Open, icon::ARROW_SQUARE_OUT, "Abrir"),
        Item::new(Copy, icon::COPY, "Copiar"),
    ];
    if folder {
        main.push(Item::new(Paste, icon::CLIPBOARD, "Pegar").enabled(paste));
    }
    if !linked && !member {
        main.push(Item::new(Cut, icon::SCISSORS, "Cortar"));
        if single {
            main.push(Item::new(Rename, icon::CURSOR_TEXT, "Cambiar nombre"));
        }
    }
    if !member {
        main.push(Item::new(
            Delete,
            icon::TRASH,
            if linked && single {
                "Quitar del escritorio"
            } else {
                "Eliminar"
            },
        ));
    }
    let mut more = Vec::new();
    if single {
        let path = &paths[0];
        if path.extension().is_some_and(|ext| {
            ["exe", "lnk", "bat", "cmd", "msc"]
                .iter()
                .any(|s| ext.eq_ignore_ascii_case(s))
        }) && !folder
        {
            more.push(Item::new(
                RunAs,
                icon::SHIELD_CHECK,
                "Ejecutar como administrador",
            ));
        }
        more.push(Item::new(
            Location,
            icon::FOLDER_OPEN,
            "Abrir la ubicación del archivo",
        ));
        if !folder && crate::wallpapers::can_offer_in_explorer(path) {
            more.push(Item::new(
                SetWallpaper,
                icon::IMAGE_SQUARE,
                "Establecer como fondo de escritorio",
            ));
        }
    }
    more.push(Item::new(
        CopyPath,
        icon::LINK_SIMPLE,
        "Copiar como ruta de acceso",
    ));
    if single {
        more.push(Item::new(Properties, icon::INFO, "Propiedades"));
    }
    main.push(Item::new(Apps, icon::CIRCLES_FOUR, "Aplicaciones").enabled(false));
    main.push(Item::new(More, icon::DOTS_THREE, "Mostrar más opciones").with(more));
    main
}

impl Menu {
    fn new(
        ctx: &egui::Context,
        anchor: Pos2,
        target: Target,
        view: DesktopViewOptions,
        undo: Option<&Undo>,
    ) -> Self {
        use Command::*;
        let (root, shell) = match &target {
            Target::Background(path) => (
                system_options(view, undo, context_files::can_paste()),
                Some(ShellMenu::query(vec![path.clone()], true, ctx.clone())),
            ),
            Target::Files {
                paths,
                folder,
                linked,
                member,
            } => (
                file_options(
                    paths,
                    folder.is_some(),
                    *linked,
                    *member,
                    context_files::can_paste(),
                ),
                paths
                    .iter()
                    .all(|path| path.is_absolute())
                    .then(|| ShellMenu::query(paths.clone(), false, ctx.clone())),
            ),
            Target::Drawer { large, .. } => (
                vec![
                    Item::new(EditDrawer, icon::STACK, "Editar cajón"),
                    Item::new(
                        ResizeDrawer,
                        if *large {
                            icon::CORNERS_IN
                        } else {
                            icon::CORNERS_OUT
                        },
                        if *large {
                            "Reducir cajón"
                        } else {
                            "Ampliar cajón"
                        },
                    ),
                    Item::new(Ungroup, icon::STACK_MINUS, "Desagrupar"),
                ],
                None,
            ),
        };
        Self {
            anchor,
            target,
            root,
            loading: shell.is_some(),
            shell,
            navigation: Default::default(),
        }
    }

    fn attach_shell_entries(&mut self, ctx: &egui::Context, entries: Vec<ShellEntry>) {
        use Command::*;
        let background = matches!(self.target, Target::Background(_));
        let single = matches!(&self.target,Target::Files{paths,..} if paths.len()==1);
        let mut apps = Vec::new();
        let mut extra = Vec::new();
        for mut entry in entries {
            // Shell extensions can also put these actions inside cascades.
            if !retain_shell_entry(&mut entry, single) {
                continue;
            }
            let verb = entry.verb.as_str();
            if background
                && entry
                    .children
                    .iter()
                    .any(|e| e.verb == "newfolder" || e.verb == "newlink")
            {
                if let Some(new) = self.root.iter_mut().find(|i| i.command == New) {
                    new.children.extend(
                        entry
                            .children
                            .into_iter()
                            .filter(|e| !matches!(e.verb.as_str(), "newfolder" | ".txt"))
                            .map(|e| shell_item(ctx, e)),
                    );
                }
                continue;
            }
            let system = matches!(
                verb,
                "link"
                    | "properties"
                    | "pintohomefile"
                    | "pintostartscreen"
                    | "unpinfromstart"
                    | "taskbarpin"
                    | "taskbarunpin"
                    | "troubleshoot"
                    | "previousversions"
                    | "windows.modernshare"
                    | "sendto"
                    | "openas"
                    | "openwith"
                    | "pastelink"
                    | "restorepreviousversions"
            ) || matches!(
                entry.label.to_lowercase().as_str(),
                "enviar a" | "send to" | "dar acceso a" | "give access to"
            );
            let item = shell_item(ctx, entry);
            if system {
                extra.push(item);
            } else {
                apps.push(item);
            }
        }
        if let Some(node) = self.root.iter_mut().find(|i| i.command == Apps) {
            node.enabled = !apps.is_empty();
            node.children = apps.clone();
        }
        if let Some(node) = self.root.iter_mut().find(|i| i.command == More) {
            node.children.extend(extra);
            node.children.extend(apps);
        }
        self.loading = false;
    }
}

// MBS owns desktop edits. Never let a nested Shell command cut, delete
// or rename the executable behind a virtual link.
fn retain_shell_entry(entry: &mut ShellEntry, single: bool) -> bool {
    if !entry.children.is_empty() {
        entry
            .children
            .retain_mut(|child| retain_shell_entry(child, single));
        return !entry.children.is_empty();
    }
    let verb = entry.verb.as_str();
    entry.id != 0
        && !matches!(
            verb,
            "open"
                | "opencontaining"
                | "runas"
                | "copy"
                | "cut"
                | "paste"
                | "delete"
                | "rename"
                | "copyaspath"
                | "display"
                | "personalize"
                | "refresh"
                | "view"
                | "arrange"
                | "sortby"
                | "undo"
                | "setdesktopwallpaper"
        )
        && !(verb == "properties" && single)
}

fn shell_item(ctx: &egui::Context, entry: ShellEntry) -> Item {
    let glyph = match entry.verb.as_str() {
        "properties" => icon::INFO,
        "windows.modernshare" | "sendto" => icon::SHARE,
        "link" | "newlink" | "pastelink" => icon::LINK,
        "pintohomefile" | "pintostartscreen" | "taskbarpin" => icon::PUSH_PIN,
        "unpinfromstart" | "taskbarunpin" => icon::PUSH_PIN_SLASH,
        "troubleshoot" => icon::GEAR,
        "previousversions" => icon::CLOCK_COUNTER_CLOCKWISE,
        "powershell" | "wsl" => icon::TERMINAL_WINDOW,
        v if v.starts_with('.') => icon::FILE_PLUS,
        _ if !entry.children.is_empty() => icon::STACK_SIMPLE,
        _ => icon::APP_WINDOW,
    };
    let mut item = Item::new(Command::Shell(entry.id), glyph, entry.label);
    item.texture = entry.icon.map(|bitmap| {
        ctx.load_texture(
            format!("shell-menu-{}", entry.id),
            bitmap,
            TextureOptions::LINEAR,
        )
    });
    item.children = entry
        .children
        .into_iter()
        .map(|e| shell_item(ctx, e))
        .collect();
    item
}
