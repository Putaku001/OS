use super::*;

impl DesktopApp {
    pub(in super::super) fn open_desktop_context(
        &mut self,
        ctx: &egui::Context,
        rect: Rect,
        pos: Pos2,
    ) {
        let usable = self.desktop_grid_area(rect);
        let visible = !self.desktop_view.icons_hidden;
        if visible
            && self
                .app_drawers
                .overlay_rect(usable)
                .is_some_and(|r| r.contains(pos))
        {
            // Members have their own hit regions in the expanded drawer.
            return;
        }
        let drawer = visible
            .then(|| {
                self.app_drawers
                    .placements(usable)
                    .into_iter()
                    .find(|p| p.rect.contains(pos))
            })
            .flatten();
        let (anchor, target) = if let Some(placement) = drawer {
            self.selected_desktop_items.clear();
            let drawer = &self.app_drawers.drawers[placement.index];
            (
                app_drawer_card_rect(placement.rect).center(),
                Target::Drawer {
                    id: drawer.id.clone(),
                    large: drawer.large,
                },
            )
        } else if let Some(item) = self.desktop_items.iter().find(|item| {
            visible
                && desktop_item_rect(item.visual_pos).contains(pos)
                && !self.app_drawers.contains_path(&item.path)
        }) {
            if !self.selected_desktop_items.contains(&item.key) {
                self.selected_desktop_items = HashSet::from([item.key.clone()]);
            }
            let Some(target) = self.selected_file_target() else {
                return;
            };
            (desktop_item_rect(item.visual_pos).center(), target)
        } else {
            self.selected_desktop_items.clear();
            (
                pos,
                Target::Background(platform::known_folder_path("desktop").unwrap_or_default()),
            )
        };
        self.desktop_drag = None;
        self.marquee_start = None;
        self.marquee_current = None;
        self.show_radial(ctx, anchor, target);
    }

    fn selected_file_target(&self) -> Option<Target> {
        let mut selection = self
            .desktop_items
            .iter()
            .filter(|i| {
                self.selected_desktop_items.contains(&i.key)
                    && !self.app_drawers.contains_path(&i.path)
            })
            .peekable();
        let first = *selection.peek()?;
        let paths: Vec<_> = selection.map(|i| i.path.clone()).collect();
        let linked = paths.iter().any(|path| {
            self.app_drawers
                .desktop_links
                .iter()
                .any(|e| e.source.as_os_str().eq_ignore_ascii_case(path.as_os_str()))
        });
        let folder = (paths.len() == 1 && first.is_dir).then(|| first.launch_path.clone());
        Some(Target::Files {
            paths,
            folder,
            linked,
            member: false,
        })
    }

    pub(in super::super) fn desktop_file_shortcut(
        &mut self,
        ctx: &egui::Context,
        action: crate::shortcuts::Action,
    ) {
        use crate::shortcuts::Action;
        if self.desktop_context.active()
            || self.app_drawers.open.is_some()
            || self.mbs.overlay_active()
            || self.pending_desktop_drop.is_some()
            || self.start_menu_open
            || ctx.memory(|m| m.any_popup_open())
        {
            return;
        }
        let result = match action {
            Action::Copy | Action::Cut if !self.desktop_view.icons_hidden => {
                let Some(Target::Files { paths, linked, .. }) = self.selected_file_target() else {
                    return;
                };
                if linked && action == Action::Cut {
                    return;
                }
                context_files::copy(&paths, action == Action::Cut)
            }
            Action::Paste | Action::NewFolder => {
                let Some(path) = platform::known_folder_path("desktop") else {
                    return;
                };
                if action == Action::NewFolder {
                    self.desktop_context.edit_anchor = ctx
                        .pointer_latest_pos()
                        .unwrap_or_else(|| ctx.screen_rect().center());
                    self.desktop_context.editor = Some(NameDialog::new(Edit::Folder(path)));
                    return;
                }
                if !context_files::can_paste() {
                    return;
                }
                context_files::paste(&path)
            }
            Action::Undo => self.undo_desktop_action(),
            Action::Refresh => {
                self.refresh_desktop_inventory();
                return;
            }
            Action::SelectAll if !self.desktop_view.icons_hidden => {
                self.selected_desktop_items = self
                    .desktop_items
                    .iter()
                    .filter(|item| !self.app_drawers.contains_path(&item.path))
                    .map(|item| item.key.clone())
                    .collect();
                return;
            }
            Action::Delete if !self.desktop_view.icons_hidden => {
                self.delete_selected_desktop_items();
                return;
            }
            _ => return,
        };
        if let Err(error) = result {
            show_error(error);
        }
    }

    pub(in super::super) fn open_member_context(
        &mut self,
        ctx: &egui::Context,
        anchor: Pos2,
        entry: &AppDrawerEntry,
    ) {
        self.show_radial(
            ctx,
            anchor,
            Target::Files {
                paths: vec![entry.source.clone()],
                folder: entry.directory.then(|| entry.launch.clone()),
                linked: true,
                member: true,
            },
        );
    }

    fn show_radial(&mut self, ctx: &egui::Context, anchor: Pos2, target: Target) {
        self.desktop_context.menu = Some(Menu::new(
            ctx,
            anchor,
            target,
            self.desktop_view,
            self.desktop_context.undo.as_ref(),
        ));
        ctx.request_repaint();
    }

    pub(in super::super) fn paint_context_menu(&mut self, ctx: &egui::Context, rect: Rect) {
        if let Some(editor) = &mut self.desktop_context.editor {
            if let Some(result) = editor.show(ctx) {
                self.desktop_context.editor = None;
                if let Some(change) = result {
                    if let Some(old) = &change.before {
                        self.transfer_desktop_cell(old, &change.after);
                    } else if let Some(usable) = self.desktop_usable_rect {
                        let pos = self.desktop_context.edit_anchor
                            - vec2(DESKTOP_ITEM_WIDTH, DESKTOP_ITEM_HEIGHT) * 0.5;
                        let cell = desktop_cell_at(pos, usable);
                        if !self.desktop_layout.reserved.contains(&cell)
                            && !self.desktop_layout.preferred.values().any(|c| *c == cell)
                        {
                            self.desktop_layout
                                .commit(&change.after.to_string_lossy(), cell);
                        }
                    }
                    self.desktop_context.undo = Some(Undo::File(change));
                    self.refresh_desktop_inventory();
                }
                ctx.request_repaint();
            }
            return;
        }
        let Some(mut menu) = self.desktop_context.menu.take() else {
            return;
        };
        // A press on Percival dismisses the ring without invoking the action underneath.
        if self.percival.layout.is_some_and(|overlay| {
            ctx.input(|i| i.pointer.any_pressed() && i.pointer.latest_pos().is_some_and(|p| {
                overlay.bar.contains(p) || overlay.metrics.contains(p)
            }))
        }) {
            ctx.request_repaint();
            return;
        }
        match menu.show(ctx, rect, system_surface_palette(&self.system_appearance)) {
            interaction::Outcome::Stay => {
                self.desktop_context.menu = Some(menu);
                return;
            }
            interaction::Outcome::Dismiss => {}
            interaction::Outcome::Invoke(command) => {
                if let Err(error) = self.dispatch_radial(ctx, &menu, command) {
                    show_error(error);
                }
            }
        }
        ctx.request_repaint();
    }

    fn transfer_desktop_cell(&mut self, old: &std::path::Path, new: &std::path::Path) {
        if let Some(cell) = self
            .desktop_layout
            .preferred
            .remove(old.to_string_lossy().as_ref())
        {
            self.desktop_layout.commit(&new.to_string_lossy(), cell);
            self.desktop_layout.dirty = true;
            self.persist_desktop_layout();
        }
    }

    fn undo_desktop_action(&mut self) -> Result<(), String> {
        match self.desktop_context.undo.as_ref() {
            Some(Undo::File(change)) => {
                change.undo()?;
                if let Some(old) = change.before.clone() {
                    self.transfer_desktop_cell(&change.after.clone(), &old);
                }
                self.refresh_desktop_inventory();
            }
            Some(Undo::Layout(previous)) => {
                for (key, cell) in previous {
                    if self.desktop_layout.preferred.contains_key(key) {
                        self.desktop_layout.commit(key, *cell);
                    }
                }
                if let Some(usable) = self.desktop_usable_rect {
                    self.reflow_desktop_items(usable);
                }
            }
            None => {}
        }
        self.desktop_context.undo = None;
        Ok(())
    }

    fn dispatch_radial(
        &mut self,
        ctx: &egui::Context,
        menu: &Menu,
        command: Command,
    ) -> Result<(), String> {
        use Command::*;
        let now = ctx.input(|i| i.time);
        match command {
            Size(size) => {
                self.desktop_view.set_size(size.into());
                self.desktop_view.save();
            }
            Grid => {
                self.desktop_view.overlays.grid ^= true;
                self.desktop_view.save();
            }
            Icons => {
                self.desktop_view.icons_hidden ^= true;
                self.desktop_view.save();
                self.selected_desktop_items.clear();
                self.app_drawers.request_close(now);
            }
            Sort(sort) => {
                self.desktop_context.undo =
                    Some(super::Undo::Layout(self.desktop_layout.preferred.clone()));
                self.sort_desktop_items(sort);
            }
            Undo => self.undo_desktop_action()?,
            Refresh => self.refresh_desktop_inventory(),
            NewDrawer => self.create_app_drawer(
                ctx,
                menu.anchor - vec2(DESKTOP_ITEM_WIDTH, DESKTOP_ITEM_HEIGHT) * 0.5,
            ),
            Display => platform::open_path(&PathBuf::from("ms-settings:display")),
            Personalize | Wallpaper => self.show_personalization(ctx, command == Wallpaper),
            Shell(id) => {
                if let Some(shell) = menu.shell.as_ref().filter(|_| id != 0) {
                    shell.invoke(id);
                }
            }
            _ => match &menu.target {
                Target::Background(path) => {
                    if path.as_os_str().is_empty() {
                        return Err("No se encontró la carpeta del escritorio.".into());
                    }
                    match command {
                        NewFolder | NewText => {
                            self.desktop_context.edit_anchor = menu.anchor;
                            self.desktop_context.editor =
                                Some(NameDialog::new(if command == NewFolder {
                                    Edit::Folder(path.clone())
                                } else {
                                    Edit::Text(path.clone())
                                }));
                        }
                        DesktopFolder => self.open_path_in_explorer(ctx, path.clone()),
                        Paste => context_files::paste(path)?,
                        _ => {}
                    }
                }
                Target::Files {
                    paths,
                    folder,
                    linked,
                    member,
                } => {
                    let Some(first) = paths.first() else {
                        return Ok(());
                    };
                    match command {
                        Open => {
                            if *member {
                                self.app_drawers.request_close(now);
                            }
                            if let Some(folder) = folder {
                                self.open_path_in_explorer(ctx, folder.clone());
                            } else {
                                for path in paths {
                                    platform::open_path(path);
                                }
                            }
                        }
                        Copy => context_files::copy(paths, false)?,
                        Cut if !linked && !member => context_files::copy(paths, true)?,
                        Paste => {
                            if let Some(folder) = folder {
                                context_files::paste(folder)?;
                            }
                        }
                        CopyPath => ctx.copy_text(
                            paths
                                .iter()
                                .map(|p| format!("\"{}\"", p.display()))
                                .collect::<Vec<_>>()
                                .join("\n"),
                        ),
                        Properties => context_files::properties(first)?,
                        Location => context_files::show_location(first)?,
                        RunAs => context_files::run_as_admin(first)?,
                        SetWallpaper if crate::wallpapers::can_offer_in_explorer(first) => {
                            crate::wallpapers::add_from_desktop(ctx, first)?;
                        }
                        Rename if !linked && !member => {
                            self.desktop_context.editor =
                                Some(NameDialog::new(Edit::Rename(first.clone())))
                        }
                        Delete if !member => {
                            let selected = self.selected_file_target();
                            if matches!(selected, Some(Target::Files {
                                paths: current, linked: references, ..
                            }) if current == *paths && references == *linked)
                            {
                                self.delete_selected_desktop_items();
                            }
                        }
                        _ => {}
                    }
                }
                Target::Drawer { id, .. } => {
                    let Some(drawer) = self.app_drawers.drawers.iter_mut().find(|d| d.id == *id)
                    else {
                        return Ok(());
                    };
                    match command {
                        EditDrawer => {
                            self.app_drawers.editing_name = drawer.name.clone();
                            self.app_drawers.start_open(id.clone(), now);
                        }
                        ResizeDrawer => {
                            drawer.large ^= true;
                            self.app_drawers.changed();
                        }
                        Ungroup => {
                            self.app_drawers.drawers.retain(|d| d.id != *id);
                            self.app_drawers.changed();
                        }
                        _ => {}
                    }
                }
            },
        }
        Ok(())
    }
}

fn show_error(error: String) {
    thread::spawn(move || {
        rfd::MessageDialog::new()
            .set_title("Escritorio")
            .set_description(error)
            .set_level(rfd::MessageLevel::Error)
            .show();
    });
}
