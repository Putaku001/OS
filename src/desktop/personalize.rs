impl DesktopApp {
    fn handle_dropped_wallpaper(&mut self, ctx: &egui::Context) {
        let paths = ctx.input(|input| {
            input
                .raw
                .dropped_files
                .iter()
                .filter_map(|file| file.path.clone())
                .collect::<Vec<_>>()
        });
        for path in paths {
            // HTML is admitted exclusively by the gallery's permanent Add tile.
            if !crate::wallpapers::can_offer_in_explorer(&path) {
                continue;
            }
            if let Err(error) = crate::wallpapers::add_from_desktop(ctx, &path) {
                self.report_wallpaper_error(ctx, error);
            }
            break;
        }
    }
}
