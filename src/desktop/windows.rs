// Multitarea: varias ventanas del Explorador y de Ajustes a la vez.
//
// La ventana 0 de cada app es la principal. Abrir una nueva reutiliza una ventana cerrada o
// crea otra; el foco decide a cual van los atajos de teclado y cual se dibuja como activa.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum AppWindow {
    Explorer(u32),
    Settings(u32),
}

#[derive(Clone, Copy)]
struct SettingsWindowSlot {
    instance: u32,
    open: bool,
}

/// Desplazamiento de cada ventana nueva para que no quede justo encima de la anterior.
const NEW_WINDOW_OFFSET: f32 = 34.0;

fn foreground_split_occluders(
    windows: &[(egui::LayerId, Option<crate::mbs::MbsZone>, Rect)],
    layers: &[egui::LayerId],
) -> Vec<Rect> {
    // egui supplies the actual back-to-front order; app insertion order and
    // keyboard focus alone cannot tell whether a floating app covers a tile.
    let rank = |layer: &egui::LayerId| layers.iter().position(|candidate| candidate == layer);
    let participates = |zone: Option<crate::mbs::MbsZone>| {
        zone.is_some_and(|zone| zone != crate::mbs::MbsZone::Top)
    };
    let Some(back_tile) = windows
        .iter()
        .filter(|(_, zone, _)| participates(*zone))
        .filter_map(|(layer, _, _)| rank(layer))
        .min()
    else {
        return Vec::new();
    };
    windows
        .iter()
        .filter(|(layer, zone, _)| {
            !participates(*zone) && rank(layer).is_some_and(|position| position > back_tile)
        })
        .map(|(_, _, rect)| *rect)
        .collect()
}

impl DesktopApp {
    fn explorer_index(&self, instance: u32) -> Option<usize> {
        self.file_managers
            .iter()
            .position(|explorer| explorer.instance() == instance)
    }

    fn any_explorer_open(&self) -> bool {
        self.file_managers.iter().any(FileManagerState::is_open)
    }

    fn any_settings_open(&self) -> bool {
        self.settings_windows.iter().any(|slot| slot.open)
    }

    /// Explorador que debe recibir una accion: el enfocado si esta abierto, si no el primero abierto.
    fn preferred_explorer(&self) -> Option<u32> {
        if let AppWindow::Explorer(instance) = self.focused_window {
            if self
                .explorer_index(instance)
                .is_some_and(|index| self.file_managers[index].is_open())
            {
                return Some(instance);
            }
        }
        self.file_managers
            .iter()
            .find(|explorer| explorer.is_open())
            .map(FileManagerState::instance)
    }

    fn preferred_settings(&self) -> Option<u32> {
        if let AppWindow::Settings(instance) = self.focused_window {
            if self
                .settings_windows
                .iter()
                .any(|slot| slot.instance == instance && slot.open)
            {
                return Some(instance);
            }
        }
        self.settings_windows
            .iter()
            .find(|slot| slot.open)
            .map(|slot| slot.instance)
    }

    fn focus_explorer(&mut self, ctx: &egui::Context, instance: u32) {
        let Some(index) = self.explorer_index(instance) else {
            return;
        };
        let explorer = &mut self.file_managers[index];
        explorer.activate();
        self.mbs.bring_to_current_workspace(explorer.owner());
        ctx.move_to_top(egui::LayerId::new(
            egui::Order::Foreground,
            explorer.area_id(),
        ));
        self.focused_window = AppWindow::Explorer(instance);
    }

    fn focus_settings(&mut self, ctx: &egui::Context, instance: u32) {
        let Some(slot) = self
            .settings_windows
            .iter_mut()
            .find(|slot| slot.instance == instance)
        else {
            return;
        };
        slot.open = true;
        self.mbs
            .bring_to_current_workspace(settings_app::owner(instance));
        settings_app::restore(ctx, instance);
        ctx.move_to_top(egui::LayerId::new(
            egui::Order::Foreground,
            settings_app::area_id(instance),
        ));
        self.focused_window = AppWindow::Settings(instance);
    }

    /// Clic normal en el icono: trae la ventana existente o abre la principal.
    fn open_or_focus_explorer(&mut self, ctx: &egui::Context) {
        let instance = self.preferred_explorer().unwrap_or(0);
        self.focus_explorer(ctx, instance);
    }

    fn open_or_focus_settings(&mut self, ctx: &egui::Context) {
        let instance = self.preferred_settings().unwrap_or(0);
        self.focus_settings(ctx, instance);
    }

    /// Abre una ventana nueva del Explorador (o la principal si no habia ninguna abierta).
    fn new_explorer_window(&mut self, ctx: &egui::Context, path: Option<PathBuf>) {
        let instance = if !self.any_explorer_open() {
            0
        } else if let Some(closed) = self
            .file_managers
            .iter()
            .find(|explorer| !explorer.is_open())
        {
            closed.instance()
        } else {
            let instance = self
                .file_managers
                .iter()
                .map(FileManagerState::instance)
                .max()
                .unwrap_or(0)
                + 1;
            let mut explorer = FileManagerState::new_instance(instance);
            let open_count = self.file_managers.iter().filter(|e| e.is_open()).count();
            explorer.offset_new_window(ctx, NEW_WINDOW_OFFSET * open_count as f32);
            self.file_managers.push(explorer);
            instance
        };
        self.focus_explorer(ctx, instance);
        if let (Some(path), Some(index)) = (path, self.explorer_index(instance)) {
            self.file_managers[index].open_path(path);
        }
    }

    /// Abre una carpeta en el explorador activo (o en el principal si no habia ninguno).
    fn open_path_in_explorer(&mut self, ctx: &egui::Context, path: PathBuf) {
        let instance = self.preferred_explorer().unwrap_or(0);
        self.focus_explorer(ctx, instance);
        if let Some(index) = self.explorer_index(instance) {
            self.file_managers[index].open_path(path);
        }
    }

    fn new_settings_window(&mut self, ctx: &egui::Context) {
        let instance = if !self.any_settings_open() {
            0
        } else if let Some(closed) = self.settings_windows.iter().find(|slot| !slot.open) {
            closed.instance
        } else {
            let instance = self
                .settings_windows
                .iter()
                .map(|slot| slot.instance)
                .max()
                .unwrap_or(0)
                + 1;
            let open_count = self
                .settings_windows
                .iter()
                .filter(|slot| slot.open)
                .count();
            settings_app::prepare_new_window(ctx, instance, NEW_WINDOW_OFFSET * open_count as f32);
            self.settings_windows.push(SettingsWindowSlot {
                instance,
                open: false,
            });
            instance
        };
        self.focus_settings(ctx, instance);
    }

    /// Dibuja todas las ventanas; la enfocada se marca como activa.
    fn paint_app_windows(
        &mut self,
        ctx: &egui::Context,
        work_rect: Rect,
        mut preview: crate::settings_app::SettingsPreview,
    ) {
        let focused = self.focused_window;
        for explorer in &mut self.file_managers {
            let is_focused = focused == AppWindow::Explorer(explorer.instance());
            crate::file_manager::show(ctx, work_rect, explorer, &mut self.mbs, is_focused);
        }
        for slot in &self.settings_windows {
            if slot.open {
                self.settings_titles
                    .insert(slot.instance, settings_app::title(ctx, slot.instance));
            }
        }
        for slot in &mut self.settings_windows {
            let is_focused = focused == AppWindow::Settings(slot.instance);
            settings_app::show(
                ctx,
                slot.instance,
                &mut slot.open,
                preview.clone(),
                &mut self.mbs,
                is_focused,
            );
            if let Some(overlays) = settings_app::take_desktop_overlay_change(ctx) {
                self.desktop_view.overlays = overlays;
                self.desktop_view.save();
                preview.overlays = overlays;
                ctx.request_repaint();
            }
        }
        self.settings_window_rects = self
            .settings_windows
            .iter()
            .filter(|slot| slot.open)
            .filter_map(|slot| settings_app::window_rect(ctx, slot.instance))
            .collect();
        // Retain each app's own draw list before the desktop and taskbar are composed.
        // Its preview must never contain a different app painted over its rectangle.
        self.cache_native_app_previews(ctx, &preview);
    }

    /// Al hacer clic, la ventana que esta arriba en ese punto pasa a ser la enfocada.
    fn update_native_window_focus(&mut self, ctx: &egui::Context) {
        if !ctx.input(|input| input.pointer.primary_pressed()) {
            return;
        }
        let Some(pointer) = ctx.pointer_latest_pos() else {
            return;
        };
        let Some(layer) = ctx.layer_id_at(pointer) else {
            return;
        };
        if let Some(explorer) = self
            .file_managers
            .iter()
            .find(|explorer| explorer.area_id() == layer.id && explorer.window_rect().is_some())
        {
            self.focused_window = AppWindow::Explorer(explorer.instance());
            return;
        }
        if let Some(slot) = self.settings_windows.iter().find(|slot| {
            slot.open
                && settings_app::area_id(slot.instance) == layer.id
                && settings_app::window_rect(ctx, slot.instance).is_some()
        }) {
            self.focused_window = AppWindow::Settings(slot.instance);
        }
    }

    /// Zonas MBS (mosaico) de las ventanas visibles en el workspace actual.
    fn visible_window_zones(&self, ctx: &egui::Context) -> Vec<crate::mbs::MbsZone> {
        let mut zones = Vec::new();
        for explorer in &self.file_managers {
            if self.mbs.is_on_current_workspace(explorer.owner()) {
                zones.extend(explorer.mbs_zone());
            }
        }
        for slot in &self.settings_windows {
            if slot.open
                && self
                    .mbs
                    .is_on_current_workspace(settings_app::owner(slot.instance))
            {
                zones.extend(settings_app::mbs_zone(ctx, slot.instance));
            }
        }
        zones
    }

    /// Only floating/maximized apps above a tile cover its seam and input strip.
    fn split_control_occluders(&self, ctx: &egui::Context) -> Vec<Rect> {
        let mut windows = Vec::new();
        let projected_rect = |layer, rect| {
            ctx.memory(|memory| memory.layer_transforms.get(&layer).copied())
                .map_or(rect, |transform| transform.mul_rect(rect))
        };
        for explorer in &self.file_managers {
            if self.mbs.is_on_current_workspace(explorer.owner()) {
                if let Some(rect) = explorer.window_rect() {
                    let layer = egui::LayerId::new(egui::Order::Foreground, explorer.area_id());
                    windows.push((layer, explorer.mbs_zone(), projected_rect(layer, rect)));
                }
            }
        }
        for slot in &self.settings_windows {
            if slot.open
                && self
                    .mbs
                    .is_on_current_workspace(settings_app::owner(slot.instance))
                && !settings_app::is_minimized(ctx, slot.instance)
            {
                if let Some(rect) = settings_app::window_rect(ctx, slot.instance) {
                    let layer = egui::LayerId::new(
                        egui::Order::Foreground,
                        settings_app::area_id(slot.instance),
                    );
                    windows.push((
                        layer,
                        settings_app::mbs_zone(ctx, slot.instance),
                        projected_rect(layer, rect),
                    ));
                }
            }
        }
        let layers = ctx.memory(|memory| memory.layer_ids().collect::<Vec<_>>());
        foreground_split_occluders(&windows, &layers)
    }

    /// Hay alguna app ocupando toda la pantalla (o en mosaico) en el workspace actual.
    fn app_covers_desktop(&self, ctx: &egui::Context, work_rect: Rect) -> bool {
        let explorer_covers = self.file_managers.iter().any(|explorer| {
            self.mbs.is_on_current_workspace(explorer.owner())
                && (explorer.covers_desktop(work_rect) || explorer.mbs_zone().is_some())
        });
        explorer_covers
            || self.settings_windows.iter().any(|slot| {
                slot.open
                    && self
                        .mbs
                        .is_on_current_workspace(settings_app::owner(slot.instance))
                    && (settings_app::covers_desktop(ctx, slot.instance, work_rect)
                        || settings_app::mbs_zone(ctx, slot.instance).is_some())
            })
    }

    fn pointer_over_app_window(&self, ctx: &egui::Context, pointer: Option<Pos2>) -> bool {
        self.file_managers
            .iter()
            .any(|explorer| explorer.blocks_pointer(pointer))
            || self.settings_windows.iter().any(|slot| {
                slot.open
                    && settings_app::window_rect(ctx, slot.instance)
                        .is_some_and(|rect| pointer.is_some_and(|pos| rect.contains(pos)))
            })
    }

    /// Ventanas abiertas de una app del sistema, para la vista previa de la barra de tareas.
    fn system_windows_for(&self, settings: bool) -> Vec<(AppWindow, String)> {
        if settings {
            self.settings_windows
                .iter()
                .filter(|slot| slot.open)
                .map(|slot| {
                    (
                        AppWindow::Settings(slot.instance),
                        self.settings_titles
                            .get(&slot.instance)
                            .cloned()
                            .unwrap_or_else(|| "Ajustes".to_owned()),
                    )
                })
                .collect()
        } else {
            self.file_managers
                .iter()
                .filter(|explorer| explorer.is_open())
                .map(|explorer| (AppWindow::Explorer(explorer.instance()), explorer.title()))
                .collect()
        }
    }

    fn focus_app_window(&mut self, ctx: &egui::Context, window: AppWindow) {
        match window {
            AppWindow::Explorer(instance) => self.focus_explorer(ctx, instance),
            AppWindow::Settings(instance) => self.focus_settings(ctx, instance),
        }
    }

    fn close_app_window(&mut self, ctx: &egui::Context, window: AppWindow) {
        match window {
            AppWindow::Explorer(instance) => {
                if let Some(index) = self.explorer_index(instance) {
                    self.file_managers[index].close();
                }
            }
            AppWindow::Settings(instance) => {
                if let Some(slot) = self
                    .settings_windows
                    .iter_mut()
                    .find(|slot| slot.instance == instance)
                {
                    slot.open = false;
                }
                settings_app::close(ctx, instance);
            }
        }
    }
}

#[cfg(test)]
mod split_occluder_order_tests {
    use super::*;

    #[test]
    fn real_area_order_excludes_background_apps_and_tracks_a_raise() {
        let ctx = egui::Context::default();
        let desktop = Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0));
        let layer = |name| egui::LayerId::new(egui::Order::Foreground, egui::Id::new(name));
        let background = layer("background-fullscreen");
        let left = layer("left-tile");
        let right = layer("right-tile");
        let partial = layer("foreground-partial");
        let partial_rect = Rect::from_min_size(pos2(450.0, 180.0), vec2(500.0, 360.0));
        let tiles = [
            (
                left,
                Some(crate::mbs::MbsZone::Left),
                Rect::from_min_size(Pos2::ZERO, vec2(600.0, 800.0)),
            ),
            (
                right,
                Some(crate::mbs::MbsZone::Right),
                Rect::from_min_size(pos2(600.0, 0.0), vec2(600.0, 800.0)),
            ),
        ];
        let paint_stack = |include_partial: bool, raise_background: bool| {
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(desktop),
                    ..Default::default()
                },
                |ctx| {
                    let mut areas = vec![
                        (background, desktop),
                        (left, tiles[0].2),
                        (right, tiles[1].2),
                    ];
                    if include_partial {
                        areas.push((partial, partial_rect));
                    }
                    for (layer, rect) in areas {
                        egui::Area::new(layer.id)
                            .order(layer.order)
                            .fixed_pos(rect.min)
                            .movable(false)
                            .fade_in(false)
                            .show(ctx, |ui| {
                                ui.set_min_size(rect.size());
                            });
                    }
                    if raise_background {
                        ctx.move_to_top(background);
                    }
                },
            );
        };
        let snapshot = |windows: &[(egui::LayerId, Option<crate::mbs::MbsZone>, Rect)]| {
            let order = ctx.memory(|memory| memory.layer_ids().collect::<Vec<_>>());
            foreground_split_occluders(windows, &order)
        };
        let mut windows = vec![(background, None, desktop), tiles[0], tiles[1]];
        paint_stack(false, false);
        assert!(
            snapshot(&windows).is_empty(),
            "fullscreen app is behind both tiles"
        );
        assert!(
            snapshot(&tiles).is_empty(),
            "tiles never mask their own divider"
        );
        paint_stack(true, false);
        windows.push((partial, None, partial_rect));
        assert_eq!(snapshot(&windows), vec![partial_rect]);
        paint_stack(true, true);
        assert_eq!(
            snapshot(&windows),
            vec![desktop, partial_rect],
            "raised fullscreen now covers divider"
        );
    }

    #[test]
    fn a_floating_app_between_two_tiles_can_cover_the_lower_tile_boundary() {
        let layer = |name| egui::LayerId::new(egui::Order::Foreground, egui::Id::new(name));
        let left = layer("lower-tile");
        let floating = layer("middle-floating");
        let right = layer("upper-tile");
        let rect = Rect::from_min_size(pos2(500.0, 100.0), vec2(200.0, 500.0));
        let windows = [
            (left, Some(crate::mbs::MbsZone::Left), rect),
            (floating, None, rect),
            (right, Some(crate::mbs::MbsZone::Right), rect),
        ];
        assert_eq!(
            foreground_split_occluders(&windows, &[left, floating, right]),
            vec![rect]
        );
        assert!(foreground_split_occluders(&windows, &[floating, left, right]).is_empty());
    }
}
