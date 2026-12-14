//! Bundled MBS artwork. All windows in the same desktop share four textures.
use eframe::egui::{
    Color32, ColorImage, Context, Id, Painter, Pos2, Rect, TextureFilter, TextureHandle,
    TextureOptions,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{sync_channel, SyncSender};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub(crate) enum Art {
    Settings,
    Explorer,
    EmptyFolder,
    Folder,
}

impl Art {
    fn image(self) -> ColorImage {
        // The supplied PNGs have different amounts of transparent padding.
        // Keep the same baseline for both folders and the manager's soft edge.
        let (bytes, inset): (&[u8], u32) = match self {
            Self::Settings => (include_bytes!("../assets/apps/ajustes.png"), 30),
            Self::Explorer => (include_bytes!("../assets/apps/Gestor de Archivos.png"), 72),
            Self::EmptyFolder => (include_bytes!("../assets/apps/carpeta-vacia.png"), 30),
            Self::Folder => (
                include_bytes!("../assets/apps/carpeta-con-archivos.png"),
                30,
            ),
        };
        let mut rgba = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
            .expect("bundled MBS icon")
            .into_rgba8();
        // Filter premultiplied pixels to prevent a dark fringe at small sizes.
        for pixel in rgba.pixels_mut() {
            let [r, g, b, a] = pixel.0;
            if a != 255 {
                pixel.0 = Color32::from_rgba_unmultiplied(r, g, b, a).to_array();
            }
        }
        let edge = rgba.width() - 2 * inset;
        let artwork = image::imageops::crop_imm(&rgba, inset, inset, edge, edge);
        let small = image::imageops::thumbnail(&*artwork, 128, 128);
        ColorImage::from_rgba_premultiplied([128, 128], small.as_raw())
    }

    pub(crate) fn texture(self, ctx: &Context) -> TextureHandle {
        let id = Id::new(("mbs-app-art", self));
        if let Some(handle) = ctx.data(|data| data.get_temp::<TextureHandle>(id)) {
            return handle;
        }
        let handle = ctx.load_texture(
            format!("mbs-{self:?}"),
            self.image(),
            TextureOptions::LINEAR.with_mipmap_mode(Some(TextureFilter::Linear)),
        );
        ctx.data_mut(|data| data.insert_temp(id, handle.clone()));
        handle
    }

    pub(crate) fn paint(self, painter: &Painter, rect: Rect, opacity: f32) {
        if opacity <= 0.0 || !rect.intersects(painter.clip_rect()) {
            return;
        }
        painter.image(
            self.texture(painter.ctx()).id(),
            rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE.gamma_multiply(opacity),
        );
    }

    pub(crate) fn folder(ctx: &Context, path: &Path) -> Self {
        // Demo folders are relative paths. Do not probe the working directory.
        if !path.is_absolute() {
            return Self::EmptyFolder;
        }
        ctx.data_mut(|data| {
            let cache = data.get_temp_mut_or_default::<Folders>(Id::new("mbs-folder-icons"));
            cache.lookup(ctx, path)
        })
    }
}

// Desktop, drawers and Explorer can all display the same path. Only queue
// visible folders and never wait for disk, cloud or network I/O in a frame.
#[derive(Clone)]
struct Folders {
    worker: SyncSender<(PathBuf, Context)>,
    // None marks a pending request. Keep the last icon during refresh.
    entries: HashMap<PathBuf, (Art, Option<Instant>)>,
}

impl Default for Folders {
    fn default() -> Self {
        let (worker, requests) = sync_channel::<(PathBuf, Context)>(192);
        std::thread::spawn(move || {
            for (path, ctx) in requests {
                let result = folder_art(&path);
                let changed = ctx.data_mut(|data| {
                    let cache =
                        data.get_temp_mut_or_default::<Folders>(Id::new("mbs-folder-icons"));
                    let Some((art, checked)) = cache.entries.get_mut(&path) else {
                        return false;
                    };
                    *checked = Some(Instant::now());
                    let old = *art;
                    *art = result.unwrap_or(old);
                    *art != old
                });
                if changed {
                    ctx.request_repaint();
                }
            }
        });
        Self {
            worker,
            entries: HashMap::new(),
        }
    }
}

impl Folders {
    fn lookup(&mut self, ctx: &Context, path: &Path) -> Art {
        const REFRESH: Duration = Duration::from_secs(5);
        let last = match self.entries.get(path) {
            Some((art, Some(checked))) if checked.elapsed() >= REFRESH => *art,
            Some((art, _)) => return *art,
            None => Art::EmptyFolder,
        };
        if self.entries.len() >= 1024 {
            self.entries
                .retain(|_, (_, checked)| checked.is_none_or(|t| t.elapsed() < REFRESH));
        }
        if self.entries.len() < 1024 && self.worker.try_send((path.to_owned(), ctx.clone())).is_ok()
        {
            self.entries.insert(path.to_owned(), (last, None));
        }
        last
    }
}

fn folder_art(path: &Path) -> std::io::Result<Art> {
    for entry in std::fs::read_dir(path)? {
        let name = entry?.file_name();
        if !name.eq_ignore_ascii_case("desktop.ini") && !name.eq_ignore_ascii_case("thumbs.db") {
            return Ok(Art::Folder);
        }
    }
    Ok(Art::EmptyFolder)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_art_has_transparent_corners_and_one_texture_per_variant() {
        let ctx = Context::default();
        let mut ids = std::collections::HashSet::new();
        for icon in [Art::Settings, Art::Explorer, Art::EmptyFolder, Art::Folder] {
            let image = icon.image();
            assert_eq!(image.pixels[0].a(), 0);
            // Some of the source art is slightly translucent at its center.
            assert!(image[(64, 64)].a() >= 240, "{icon:?}");
            let id = icon.texture(&ctx).id();
            assert_eq!(icon.texture(&ctx).id(), id);
            assert!(ids.insert(id));
        }
    }

    #[test]
    fn folder_tracks_real_contents_and_ignores_windows_metadata() {
        let root = std::env::temp_dir().join(format!("mbs-folder-art-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let ini = root.join("Desktop.ini");
        std::fs::write(&ini, []).unwrap();
        assert_eq!(folder_art(&root).unwrap(), Art::EmptyFolder);
        let child = root.join("subfolder");
        std::fs::create_dir(&child).unwrap();
        assert_eq!(folder_art(&root).unwrap(), Art::Folder);
        std::fs::remove_dir(child).unwrap();
        std::fs::remove_file(ini).unwrap();
        std::fs::remove_dir(root).unwrap();
    }
}
