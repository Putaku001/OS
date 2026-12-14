use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, Condvar, Mutex, RwLock};
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, pos2, vec2, Align2, Color32, FontId, Painter, Pos2, Rect, Rounding, Sense, Stroke, Ui,
    Vec2,
};

#[derive(Clone)]
struct FileManagerEntry {
    path: PathBuf,
    name: String,
    /// Nombre en minusculas y sin tildes: clave de orden y de busqueda.
    name_key: String,
    is_dir: bool,
    size: u64,
    modified: Option<std::time::SystemTime>,
    available_size: Option<u64>,
    system_drive: bool,
    // Textos ya formateados para no recalcularlos en cada frame.
    kind: String,
    detail: String,
    size_text: String,
    location: Option<String>,
    icon: &'static str,
    icon_color: Color32,
}

struct FileManagerLoadResult {
    cache_key: Option<PathBuf>,
    entries: Vec<FileManagerEntry>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FileSortColumn {
    Name,
    Modified,
    Kind,
    Size,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FileClipboardMode {
    Copy,
    Cut,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FileManagerMenu {
    Sort,
    View,
    Settings,
}

#[derive(Clone)]
struct FileClipboard {
    path: PathBuf,
    mode: FileClipboardMode,
}

pub(crate) struct FileManagerState {
    /// Numero de ventana: 0 es la principal; cada ventana extra tiene el suyo.
    instance: u32,
    owner: &'static str,
    open: bool,
    minimized: bool,
    maximized: bool,
    size: Vec2,
    position: Option<Pos2>,
    restore_size: Vec2,
    restore_position: Option<Pos2>,
    maximize_progress: f32,
    mbs_zone: Option<crate::mbs::MbsZone>,
    mbs_preview: Option<crate::mbs::MbsZone>,
    mbs_dragging: bool,
    mbs_resizing: bool,
    window_rect: Option<Rect>,
    current_path: PathBuf,
    home_view: bool,
    computer_view: bool,
    history: Vec<(PathBuf, bool, bool)>,
    history_index: usize,
    entries: Vec<FileManagerEntry>,
    selected: Option<PathBuf>,
    address_query: String,
    search_query: String,
    search: ExplorerSearch,
    grid_view: bool,
    grid_columns: usize,
    sort_column: FileSortColumn,
    sort_ascending: bool,
    clipboard: Option<FileClipboard>,
    operation_rx: Option<Receiver<()>>,
    operation_in_progress: bool,
    toolbar_menu: Option<FileManagerMenu>,
    last_menu: FileManagerMenu,
    toolbar_menu_anchor: Pos2,
    menu_buttons: [(FileManagerMenu, Rect); 3],
    show_hidden: bool,
    folders_first: bool,
    loading: bool,
    load_rx: Option<Receiver<FileManagerLoadResult>>,
    locations: Vec<ExplorerLocation>,
    dir_cache: HashMap<PathBuf, Vec<FileManagerEntry>>,
    dir_cache_order: VecDeque<PathBuf>,
    repaint: Option<egui::Context>,
    reset_scroll: bool,
    scroll_to_selected: bool,
}

include!("app.rs");
include!("search.rs");
#[cfg(test)]
include!("window_controls_tests.rs");
#[cfg(test)]
include!("icon_regression_tests.rs");

#[cfg(test)]
mod appearance_regression_tests {
    use super::*;

    #[test]
    fn existing_explorer_windows_follow_settings_theme_in_both_materials() {
        use crate::mbs::{MaterialSurface, MbsAppearance, MbsStyle};

        fn fill_at(shape: &egui::Shape, target: Rect) -> Option<Color32> {
            match shape {
                egui::Shape::Rect(rect)
                    if rect.rect == target && rect.fill != Color32::TRANSPARENT =>
                {
                    Some(rect.fill)
                }
                egui::Shape::Vec(shapes) => {
                    shapes.iter().rev().find_map(|shape| fill_at(shape, target))
                }
                _ => None,
            }
        }

        let ctx = egui::Context::default();
        let mut windows = [
            FileManagerState::new_instance(0),
            FileManagerState::new_instance(1),
        ];
        let desktop = Rect::from_min_size(Pos2::ZERO, vec2(1900.0, 800.0));
        let rects = [
            Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 640.0)),
            Rect::from_min_size(pos2(950.0, 0.0), vec2(900.0, 640.0)),
        ];
        let mut frame = 0;
        for style in [MbsStyle::Native, MbsStyle::Glass] {
            let appearance = MbsAppearance {
                style,
                ..Default::default()
            };
            crate::mbs::preview_appearance(&ctx, appearance);
            for dark in [false, true, false] {
                crate::settings_app::set_system_theme_for_test(&ctx, dark);
                let output = ctx.run(
                    egui::RawInput {
                        screen_rect: Some(desktop),
                        time: Some(frame as f64 / 60.0),
                        ..Default::default()
                    },
                    |ctx| {
                        egui::CentralPanel::default()
                            .frame(egui::Frame::none())
                            .show(ctx, |ui| {
                                for (index, (window, rect)) in
                                    windows.iter_mut().zip(rects).enumerate()
                                {
                                    let mut child = ui.new_child(
                                        egui::UiBuilder::new()
                                            .max_rect(rect)
                                            .id_salt(("shared-explorer-theme", index)),
                                    );
                                    paint_file_explorer_window(
                                        ctx,
                                        &mut child,
                                        window,
                                        desktop,
                                        rect.size(),
                                        0.0,
                                    );
                                }
                            });
                    },
                );
                frame += 1;
                let original = if dark {
                    Color32::from_rgb(30, 31, 35)
                } else {
                    Color32::from_rgb(245, 244, 240)
                };
                let expected =
                    crate::mbs::surface_color(appearance, original, MaterialSurface::Shell);
                for rect in rects {
                    let fill = output
                        .shapes
                        .iter()
                        .rev()
                        .find_map(|shape| fill_at(&shape.shape, rect));
                    assert_eq!(fill, Some(expected), "every already-open Explorer follows Settings immediately: dark={dark}, material={style:?}");
                }
            }
        }
    }

    #[test]
    fn explorer_settings_menu_has_no_independent_theme_switch() {
        fn collect_labels<'a>(shape: &'a egui::Shape, labels: &mut Vec<&'a str>) {
            match shape {
                egui::Shape::Text(text) => labels.push(&text.galley.job.text),
                egui::Shape::Vec(shapes) => {
                    for shape in shapes {
                        collect_labels(shape, labels);
                    }
                }
                _ => {}
            }
        }
        let ctx = egui::Context::default();
        crate::mbs::preview_appearance(&ctx, Default::default());
        let state = FileManagerState::new();
        let palette = ExplorerPalette {
            fg: Color32::BLACK,
            muted: Color32::GRAY,
            card_bg: Color32::WHITE,
            accent: Color32::BLUE,
            dark: false,
        };
        let output = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let popup = Rect::from_min_size(
                    ui.min_rect().min,
                    explorer_menu_size(FileManagerMenu::Settings),
                );
                paint_explorer_settings_menu(ui, popup, &state, palette);
            });
        });
        let mut labels = Vec::new();
        for shape in &output.shapes {
            collect_labels(&shape.shape, &mut labels);
        }
        assert!(labels.contains(&"Mostrar archivos ocultos"));
        assert!(labels.contains(&"Carpetas primero"));
        assert!(!labels.contains(&"Modo oscuro"));
        assert_eq!(explorer_menu_size(FileManagerMenu::Settings).y, 124.0);
    }

    #[test]
    fn glass_text_stays_readable_over_light_and_dark_backdrops() {
        use crate::mbs::{MaterialSurface, MbsAppearance, MbsStyle};

        fn luminance(color: Color32, backdrop: Color32) -> f32 {
            let [r, g, b, a] = color.to_srgba_unmultiplied();
            let alpha = a as f32 / 255.0;
            [r, g, b]
                .into_iter()
                .zip([backdrop.r(), backdrop.g(), backdrop.b()])
                .zip([0.2126, 0.7152, 0.0722])
                .map(|((foreground, background), weight)| {
                    let channel =
                        (foreground as f32 * alpha + background as f32 * (1.0 - alpha)) / 255.0;
                    let linear = if channel <= 0.04045 {
                        channel / 12.92
                    } else {
                        ((channel + 0.055) / 1.055).powf(2.4)
                    };
                    weight * linear
                })
                .sum()
        }

        for opacity in [70.0, 86.0, 98.0] {
            for role in [
                MaterialSurface::Shell,
                MaterialSurface::Sidebar,
                MaterialSurface::Content,
                MaterialSurface::Control,
                MaterialSurface::Hover,
            ] {
                let glass = MbsAppearance {
                    opacity,
                    style: MbsStyle::Glass,
                    ..Default::default()
                };
                for (dark, original_sidebar) in [
                    (false, Color32::from_gray(232)),
                    (true, Color32::from_gray(38)),
                ] {
                    let sidebar = crate::mbs::surface_color(glass, original_sidebar, role);
                    for secondary in [false, true] {
                        let text = crate::mbs::material_text(glass, Color32::GRAY, dark, secondary);
                        for backdrop in [Color32::BLACK, Color32::WHITE] {
                            let text_luminance = luminance(text, backdrop);
                            let background_luminance = luminance(sidebar, backdrop);
                            let contrast = (text_luminance.max(background_luminance) + 0.05)
                                / (text_luminance.min(background_luminance) + 0.05);
                            assert!(contrast >= 4.5, "Glass text must remain readable: dark={dark}, secondary={secondary}, contrast={contrast}, opacity={opacity}, role={role:?}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn mbs_material_changes_preserve_explorer_native_appearance() {
        use crate::mbs::{MaterialSurface, MbsAppearance, MbsStyle};

        fn filled_rect(shape: &egui::Shape, target: Rect) -> Option<Color32> {
            match shape {
                egui::Shape::Rect(rect)
                    if rect.rect == target && rect.fill != Color32::TRANSPARENT =>
                {
                    Some(rect.fill)
                }
                egui::Shape::Vec(shapes) => shapes
                    .iter()
                    .rev()
                    .find_map(|shape| filled_rect(shape, target)),
                _ => None,
            }
        }

        for (dark, shell, sidebar, content) in [
            (
                false,
                Color32::from_rgb(245, 244, 240),
                Color32::from_rgb(239, 238, 234),
                Color32::from_rgb(255, 255, 253),
            ),
            (
                true,
                Color32::from_rgb(30, 31, 35),
                Color32::from_rgb(35, 36, 40),
                Color32::from_rgb(24, 25, 28),
            ),
        ] {
            let ctx = egui::Context::default();
            let mut state = FileManagerState::new();
            crate::settings_app::set_system_theme_for_test(&ctx, dark);
            let size = vec2(900.0, 640.0);
            let desktop = Rect::from_min_size(pos2(0.0, 0.0), vec2(1200.0, 900.0));
            let mut native_fills = None;
            for (frame, style) in [MbsStyle::Native, MbsStyle::Glass, MbsStyle::Native]
                .into_iter()
                .enumerate()
            {
                let material = MbsAppearance {
                    style,
                    ..Default::default()
                };
                crate::mbs::preview_appearance(&ctx, material);
                let mut window_rect = Rect::NOTHING;
                let mut sidebar_rect = Rect::NOTHING;
                let mut content_rect = Rect::NOTHING;
                let output = ctx.run(
                    egui::RawInput {
                        screen_rect: Some(desktop),
                        time: Some(frame as f64 / 60.0),
                        ..Default::default()
                    },
                    |ctx| {
                        egui::CentralPanel::default()
                            .frame(egui::Frame::none())
                            .show(ctx, |ui| {
                                window_rect = Rect::from_min_size(ui.min_rect().min, size);
                                sidebar_rect = Rect::from_min_max(
                                    window_rect.min
                                        + vec2(0.0, crate::mbs::TITLE_BAR_HEIGHT + 48.0),
                                    pos2(window_rect.left() + 206.0, window_rect.bottom()),
                                );
                                content_rect = Rect::from_min_max(
                                    window_rect.min
                                        + vec2(206.0, crate::mbs::TITLE_BAR_HEIGHT + 90.0),
                                    window_rect.max,
                                );
                                paint_file_explorer_window(ctx, ui, &mut state, desktop, size, 0.0);
                            });
                    },
                );
                let fills = [
                    (window_rect, shell, MaterialSurface::Shell),
                    (sidebar_rect, sidebar, MaterialSurface::Sidebar),
                    (content_rect, content, MaterialSurface::Content),
                ]
                .map(|(rect, original, role)| {
                    let fill = output
                        .shapes
                        .iter()
                        .rev()
                        .find_map(|shape| filled_rect(&shape.shape, rect))
                        .expect("the app paints each material region");
                    let expected = crate::mbs::surface_color(material, original, role);
                    assert_eq!(fill, expected, "{style:?} must paint the selected material");
                    fill
                });
                if style == MbsStyle::Native {
                    assert_eq!(
                        fills,
                        [shell, sidebar, content],
                        "Native keeps the original Explorer colors"
                    );
                    if let Some(first) = native_fills {
                        assert_eq!(
                            fills, first,
                            "Native is restored in the same open Explorer instance"
                        );
                    } else {
                        native_fills = Some(fills);
                    }
                } else {
                    assert!(fills[0].a() < 255, "Glass shell reveals its backdrop");
                    assert!(
                        fills[1].a() >= 214 && fills[1].a() < 255,
                        "Glass sidebar has a readable translucent tint"
                    );
                    assert_ne!(
                        fills[0].to_opaque(),
                        fills[1].to_opaque(),
                        "the sidebar remains visually distinct"
                    );
                    assert!(fills[2].a() < 255, "Glass work surface remains translucent");
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_directories_and_chooses_a_unique_destination() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("system time")
            .as_nanos();
        let root = std::env::temp_dir().join(format!("rimios-file-manager-{nonce}"));
        let source = root.join("origen");
        let destination = root.join("destino");
        std::fs::create_dir_all(source.join("interior")).expect("create source");
        std::fs::write(source.join("interior").join("archivo.txt"), b"contenido")
            .expect("write source file");

        copy_file_manager_path(&source, &destination).expect("copy directory");
        assert_eq!(
            std::fs::read(destination.join("interior").join("archivo.txt"))
                .expect("read copied file"),
            b"contenido"
        );
        assert_eq!(
            unique_file_destination(destination.clone()),
            root.join("destino - copia")
        );

        std::fs::remove_dir_all(root).expect("remove test directory");
    }

    #[test]
    fn search_finds_matching_files_inside_nested_folders() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("system time")
            .as_nanos();
        let root = std::env::temp_dir().join(format!("rimios-search-{nonce}"));
        let nested = root.join("curso").join("semana-4");
        std::fs::create_dir_all(&nested).expect("create nested directory");
        std::fs::write(nested.join("Ejercicios ETL.txt"), b"contenido")
            .expect("write matching file");
        std::fs::write(nested.join("Fotografía Árbol.png"), b"contenido")
            .expect("write accented file");
        std::fs::write(root.join("notas.txt"), b"contenido").expect("write other file");

        let results = load_recursive_search_results(vec![root.clone()], "ejercicios etl", false);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].name, "Ejercicios ETL.txt");
        assert_eq!(
            results[0].location.as_deref(),
            Some(nested.to_string_lossy().as_ref())
        );

        let accented = load_recursive_search_results(vec![root.clone()], "fotografia arbol", false);
        assert_eq!(accented.len(), 1);
        assert_eq!(accented[0].name, "Fotografía Árbol.png");

        std::fs::remove_dir_all(root).expect("remove search test directory");
    }

    #[test]
    fn overlapping_search_roots_are_indexed_once() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("system time")
            .as_nanos();
        let root = std::env::temp_dir().join(format!("rimios-roots-{nonce}"));
        let inner = root.join("interior");
        std::fs::create_dir_all(&inner).expect("create directories");
        std::fs::write(inner.join("unico.txt"), b"x").expect("write file");

        let results = load_recursive_search_results(vec![inner, root.clone()], "unico", false);
        assert_eq!(results.len(), 1);
        std::fs::remove_dir_all(root).expect("remove roots test directory");
    }

    #[test]
    fn narrowing_query_keeps_only_matching_results() {
        let mut manager = FileManagerState::new();
        manager.search.applied = "ejer".to_owned();
        manager.search.terms = search_terms("ejer");
        manager.search.index = Some(SearchIndex::start(Vec::new(), false, None));
        manager.search.results = vec![
            FileManagerEntry::new(
                PathBuf::from("a/Ejercicio 1.txt"),
                "Ejercicio 1.txt".into(),
                false,
                1,
                None,
            ),
            FileManagerEntry::new(
                PathBuf::from("a/Ejemplo.txt"),
                "Ejemplo.txt".into(),
                false,
                1,
                None,
            ),
        ];
        manager.search_query = "ejerc".to_owned();
        manager.update_search(&egui::Context::default());
        assert_eq!(manager.search.results.len(), 1);
        assert_eq!(manager.search.results[0].name, "Ejercicio 1.txt");
    }

    struct ExplorerHarness {
        ctx: egui::Context,
        manager: crate::mbs::MbsManager,
        explorer: FileManagerState,
        frame: u32,
    }

    impl ExplorerHarness {
        const DESKTOP: Rect = Rect {
            min: Pos2::new(0.0, 0.0),
            max: Pos2::new(1600.0, 900.0),
        };

        fn new() -> Self {
            let ctx = egui::Context::default();
            let mut prefs = crate::shortcuts::ShortcutState::default();
            prefs.preferences.animations = false;
            crate::shortcuts::put(&ctx, prefs);
            let mut explorer = FileManagerState::new();
            explorer.activate();
            let mut harness = Self {
                ctx,
                manager: crate::mbs::MbsManager::default(),
                explorer,
                frame: 0,
            };
            harness.run(Vec::new());
            harness.run(Vec::new());
            harness
        }

        fn run(&mut self, events: Vec<egui::Event>) {
            let input = egui::RawInput {
                screen_rect: Some(Self::DESKTOP),
                time: Some(self.frame as f64 / 60.0),
                events,
                ..Default::default()
            };
            self.frame += 1;
            let (manager, explorer) = (&mut self.manager, &mut self.explorer);
            let _ = self.ctx.run(input, |ctx| {
                manager.begin_frame(ctx);
                show(ctx, Self::DESKTOP, explorer, manager, true);
            });
        }

        fn click(&mut self, pos: Pos2) {
            let button = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            self.run(vec![egui::Event::PointerMoved(pos)]);
            self.run(vec![button(true)]);
            self.run(vec![button(false)]);
            self.run(Vec::new());
        }

        fn key(&mut self, key: egui::Key) {
            let event = |pressed| egui::Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            };
            self.run(vec![event(true)]);
            self.run(vec![event(false)]);
        }

        fn button(&self, menu: FileManagerMenu) -> Pos2 {
            self.explorer
                .menu_buttons
                .iter()
                .find(|(candidate, _)| *candidate == menu)
                .map(|(_, rect)| rect.center())
                .expect("menu button")
        }
    }

    #[test]
    fn toolbar_menus_close_on_outside_click_escape_and_toggle() {
        let mut harness = ExplorerHarness::new();
        let window = harness.explorer.window_rect().expect("explorer visible");
        let gear = harness.button(FileManagerMenu::Settings);

        harness.click(gear);
        assert!(harness.explorer.toolbar_menu == Some(FileManagerMenu::Settings));
        // Clic dentro de la ventana pero fuera del menu.
        harness.click(window.left_bottom() + vec2(300.0, -40.0));
        assert!(harness.explorer.toolbar_menu.is_none());

        harness.click(gear);
        assert!(harness.explorer.toolbar_menu.is_some());
        // Clic en el escritorio, fuera de la ventana.
        harness.click(pos2(4.0, 4.0));
        assert!(harness.explorer.toolbar_menu.is_none());

        harness.click(gear);
        assert!(harness.explorer.toolbar_menu.is_some());
        harness.key(egui::Key::Escape);
        assert!(harness.explorer.toolbar_menu.is_none());

        // El mismo boton alterna; otro boton cambia de menu directamente.
        harness.click(gear);
        harness.click(gear);
        assert!(harness.explorer.toolbar_menu.is_none());
        harness.click(gear);
        harness.click(harness.button(FileManagerMenu::Sort));
        assert!(harness.explorer.toolbar_menu == Some(FileManagerMenu::Sort));
    }

    #[test]
    fn settings_toggle_keeps_menu_open_but_sort_choice_closes_it() {
        let mut harness = ExplorerHarness::new();
        harness.click(harness.button(FileManagerMenu::Settings));
        let folders_first_before = harness.explorer.folders_first;
        let popup = explorer_anchored_menu_rect(
            harness.explorer.window_rect().unwrap(),
            harness.explorer.toolbar_menu_anchor,
            explorer_menu_size(FileManagerMenu::Settings),
        );
        harness.click(popup.left_top() + vec2(60.0, 36.0 + 38.0 + 18.0));
        assert_ne!(harness.explorer.folders_first, folders_first_before);
        assert!(harness.explorer.toolbar_menu.is_some());

        harness.key(egui::Key::Escape);
        harness.click(harness.button(FileManagerMenu::Sort));
        let popup = explorer_anchored_menu_rect(
            harness.explorer.window_rect().unwrap(),
            harness.explorer.toolbar_menu_anchor,
            explorer_menu_size(FileManagerMenu::Sort),
        );
        harness.click(popup.left_top() + vec2(60.0, 36.0 + 3.0 * 32.0 + 15.0));
        assert!(harness.explorer.sort_column == FileSortColumn::Size);
        assert!(harness.explorer.toolbar_menu.is_none());
    }

    #[test]
    fn folds_accents_for_search() {
        assert_eq!(fold_search_text("Imágenes Ñandú"), "imagenes nandu");
        assert_eq!(fold_search_text("README.md"), "readme.md");
    }

    #[test]
    fn borderless_window_covering_the_desktop_uses_fullscreen_behavior() {
        let desktop = Rect::from_min_max(pos2(0.0, 0.0), pos2(1280.0, 760.0));
        let mut manager = FileManagerState::new();
        manager.open = true;
        manager.maximized = false;
        manager.window_rect = Some(desktop);

        assert!(manager.covers_desktop(desktop));

        manager.window_rect = Some(desktop.shrink(24.0));
        assert!(!manager.covers_desktop(desktop));
    }
}

#[cfg(test)]
mod multi_window_tests {
    use super::*;

    #[test]
    fn explorer_windows_have_independent_identity() {
        let first = FileManagerState::new();
        let second = FileManagerState::new_instance(1);
        assert_eq!(first.owner(), "explorer");
        assert_eq!(second.owner(), "explorer#2");
        assert_ne!(first.area_id(), second.area_id());
        assert_ne!(
            first.widget_id("explorer-search-input"),
            second.widget_id("explorer-search-input")
        );
        assert_eq!(crate::mbs::owner_app(second.owner()), "explorer");
    }
}
