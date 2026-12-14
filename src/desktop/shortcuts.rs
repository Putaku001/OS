impl DesktopApp {
    fn execute_shortcut(&mut self, ctx: &egui::Context, action: crate::shortcuts::Action) {
        use crate::shortcuts::Action;
        match action {
            Action::Settings => self.activate_start_menu_action(ctx, StartMenuAction::Settings),
            Action::Explorer => self.activate_start_menu_action(ctx, StartMenuAction::Explorer),
            Action::Start => self.toggle_start_menu(),
            Action::Tray => self.tray_menu_open = !self.tray_menu_open,
            Action::Overview => self.mbs.toggle_overview(),
            Action::WorkspaceLeft => self.mbs.step_workspace(-1),
            Action::WorkspaceRight => self.mbs.step_workspace(1),
            Action::Launch(path) => {
                if path.is_file() {
                    platform::open_path(&path);
                } else {
                    let mut state = crate::shortcuts::get(ctx);
                    state.status = Some(format!("No se encontro el programa: {}", path.display()));
                    crate::shortcuts::put(ctx, state);
                }
            }
            Action::Close
            | Action::Minimize
            | Action::Maximize
            | Action::Float
            | Action::SnapLeft
            | Action::SnapRight => {
                if let Some(window) = self.keyboard_target_window(ctx) {
                    self.execute_window_shortcut(ctx, window, &action);
                }
            }
            _ => {
                let target = self.keyboard_target_window(ctx);
                if let Some(AppWindow::Explorer(instance)) = target {
                    if let Some(index) = self.explorer_index(instance) {
                        self.file_managers[index].execute_shortcut(ctx, &action);
                    }
                } else if target.is_none() && !ctx.wants_keyboard_input() {
                    self.desktop_file_shortcut(ctx, action);
                }
            }
        }
    }
}

impl DesktopApp {
    /// Ventana que recibe los atajos: la enfocada si esta visible en el workspace actual; si no,
    /// cualquier explorador visible.
    fn keyboard_target_window(&self, ctx: &egui::Context) -> Option<AppWindow> {
        let visible = |window: AppWindow| match window {
            AppWindow::Explorer(instance) => self.explorer_index(instance).is_some_and(|index| {
                let explorer = &self.file_managers[index];
                explorer.window_rect().is_some()
                    && self.mbs.is_on_current_workspace(explorer.owner())
            }),
            AppWindow::Settings(instance) => {
                self.settings_windows
                    .iter()
                    .any(|slot| slot.instance == instance && slot.open)
                    && !settings_app::is_minimized(ctx, instance)
                    && self
                        .mbs
                        .is_on_current_workspace(settings_app::owner(instance))
            }
        };
        if visible(self.focused_window) {
            return Some(self.focused_window);
        }
        self.file_managers
            .iter()
            .map(|explorer| AppWindow::Explorer(explorer.instance()))
            .find(|window| visible(*window))
    }

    fn execute_window_shortcut(
        &mut self,
        ctx: &egui::Context,
        window: AppWindow,
        action: &crate::shortcuts::Action,
    ) {
        match window {
            AppWindow::Explorer(instance) => {
                if let Some(index) = self.explorer_index(instance) {
                    self.file_managers[index].execute_shortcut(ctx, action);
                }
            }
            AppWindow::Settings(instance) => {
                if let Some(slot) = self
                    .settings_windows
                    .iter_mut()
                    .find(|slot| slot.instance == instance)
                {
                    settings_app::execute_shortcut(ctx, instance, &mut slot.open, action);
                }
            }
        }
    }
}
