// One raster treatment at load time, shared by desktop, drawers and taskbar.
// Native silhouettes remain native; only existing tiles and known flat logos
// receive the rounded-square app shape. Source files are never rewritten.
fn shape_shortcut_icon(path: &std::path::Path, source: ColorImage) -> ColorImage {
    let extension = path.extension().and_then(|s| s.to_str()).unwrap_or("");
    if !["exe", "lnk", "url", "appref-ms"]
        .iter()
        .any(|candidate| extension.eq_ignore_ascii_case(candidate))
    {
        return source;
    }
    let identity = path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .flat_map(char::to_lowercase)
        .collect::<String>();
    if identity.contains("virtualbox") || identity.starts_with("vbox") {
        return source;
    }
    let Some(bounds) = app_icon_visible_bounds(&source) else {
        return source;
    };
    let white_backing = matches!(
        identity.as_str(),
        "brave"
            | "bravebrowser"
            | "chrome"
            | "googlechrome"
            | "chromium"
            | "msedge"
            | "microsoftedge"
            | "edge"
            | "firefox"
            | "mozillafirefox"
            | "opera"
            | "operagx"
            | "vivaldi"
            | "waterfox"
            | "arc"
            | "chatgpt"
    );
    if !white_backing && !app_icon_has_tile(&source, bounds) {
        return source;
    }
    let background = if white_backing {
        Color32::WHITE
    } else {
        app_icon_tile_color(&source, bounds)
    };
    // Existing square artwork fills the tile. Floating browser marks retain
    // breathing room inside the white backing, matching the supplied reference.
    let inset = if white_backing && !app_icon_has_tile(&source, bounds) {
        0.14
    } else {
        0.0
    };
    render_app_icon_tile(&source, bounds, background, inset)
}

fn app_icon_visible_bounds(image: &ColorImage) -> Option<[usize; 4]> {
    let [width, height] = image.size;
    let mut bounds = [width, height, 0, 0];
    for y in 0..height {
        for x in 0..width {
            if image[(x, y)].a() >= 32 {
                bounds[0] = bounds[0].min(x);
                bounds[1] = bounds[1].min(y);
                bounds[2] = bounds[2].max(x + 1);
                bounds[3] = bounds[3].max(y + 1);
            }
        }
    }
    (bounds[2] > bounds[0] && bounds[3] > bounds[1]).then_some(bounds)
}

fn app_icon_has_tile(image: &ColorImage, [left, top, right, bottom]: [usize; 4]) -> bool {
    let width = right - left;
    let height = bottom - top;
    if width < 8 || height < 8 || width.min(height) as f32 / (width.max(height) as f32) < 0.88 {
        return false;
    }
    let opaque = (top..bottom)
        .flat_map(|y| (left..right).map(move |x| (x, y)))
        .filter(|&(x, y)| image[(x, y)].a() >= 220)
        .count();
    if (opaque as f32) < (width * height) as f32 * 0.82 {
        return false;
    }
    // A disk or an irregular character must not be mistaken for a square tile.
    [0.20, 0.50, 0.80].into_iter().all(|fraction| {
        let y = top + ((height - 1) as f32 * fraction) as usize;
        let x = left + ((width - 1) as f32 * fraction) as usize;
        let row = (left..right).filter(|&x| image[(x, y)].a() >= 220).count();
        let col = (top..bottom).filter(|&y| image[(x, y)].a() >= 220).count();
        row as f32 >= width as f32 * 0.90 && col as f32 >= height as f32 * 0.90
    })
}

fn app_icon_tile_color(image: &ColorImage, [left, top, right, bottom]: [usize; 4]) -> Color32 {
    // Median of the tile's outer edges extends its own background into the new
    // corners without replacing brand colors or averaging in the central logo.
    let mut channels: [Vec<u8>; 3] = Default::default();
    for step in 2..=8 {
        let x = left + (right - left - 1) * step / 10;
        let y = top + (bottom - top - 1) * step / 10;
        for (x, y) in [(x, top), (x, bottom - 1), (left, y), (right - 1, y)] {
            let color = image[(x, y)];
            if color.a() >= 220 {
                let rgba = color.to_srgba_unmultiplied();
                for channel in 0..3 {
                    channels[channel].push(rgba[channel]);
                }
            }
        }
    }
    let mut rgb = [255; 3];
    for channel in 0..3 {
        channels[channel].sort_unstable();
        if !channels[channel].is_empty() {
            rgb[channel] = channels[channel][channels[channel].len() / 2];
        }
    }
    Color32::from_rgb(rgb[0], rgb[1], rgb[2])
}

fn render_app_icon_tile(
    source: &ColorImage,
    [left, top, right, bottom]: [usize; 4],
    background: Color32,
    inset: f32,
) -> ColorImage {
    const SIDE: usize = 128;
    let mut output = ColorImage::new([SIDE, SIDE], Color32::TRANSPARENT);
    let width = right - left;
    let height = bottom - top;
    let scale = (SIDE as f32 * (1.0 - 2.0 * inset)) / width.max(height) as f32;
    let origin = [
        (SIDE as f32 - width as f32 * scale) * 0.5,
        (SIDE as f32 - height as f32 * scale) * 0.5,
    ];
    for y in 0..SIDE {
        for x in 0..SIDE {
            // Supersampled superellipse: smoothly changing curvature, rather
            // than a circle or a square with abrupt circular corner joins.
            let mut covered = 0;
            for sy in 0..4 {
                for sx in 0..4 {
                    let nx = ((x as f32 + (sx as f32 + 0.5) / 4.0) / SIDE as f32 * 2.0 - 1.0).abs();
                    let ny = ((y as f32 + (sy as f32 + 0.5) / 4.0) / SIDE as f32 * 2.0 - 1.0).abs();
                    covered += usize::from(nx.powi(4) + ny.powi(4) <= 1.0);
                }
            }
            if covered == 0 {
                continue;
            }
            let point = [x as f32 + 0.5, y as f32 + 0.5];
            let in_artwork = point[0] >= origin[0]
                && point[0] < SIDE as f32 - origin[0]
                && point[1] >= origin[1]
                && point[1] < SIDE as f32 - origin[1];
            let color = if in_artwork {
                let px = ((point[0] - origin[0]) / scale - 0.5).clamp(0.0, (width - 1) as f32);
                let py = ((point[1] - origin[1]) / scale - 0.5).clamp(0.0, (height - 1) as f32);
                let x0 = px.floor() as usize;
                let y0 = py.floor() as usize;
                let tx = px.fract();
                let ty = py.fract();
                let mut rgba = [0.0; 4];
                for (dx, dy, weight) in [
                    (0, 0, (1.0 - tx) * (1.0 - ty)),
                    (1, 0, tx * (1.0 - ty)),
                    (0, 1, (1.0 - tx) * ty),
                    (1, 1, tx * ty),
                ] {
                    let pixel = source[(
                        left + (x0 + dx).min(width - 1),
                        top + (y0 + dy).min(height - 1),
                    )];
                    for channel in 0..4 {
                        rgba[channel] += pixel[channel] as f32 * weight;
                    }
                }
                let alpha = rgba[3] / 255.0;
                Color32::from_rgb(
                    (rgba[0] + background.r() as f32 * (1.0 - alpha))
                        .round()
                        .min(255.0) as u8,
                    (rgba[1] + background.g() as f32 * (1.0 - alpha))
                        .round()
                        .min(255.0) as u8,
                    (rgba[2] + background.b() as f32 * (1.0 - alpha))
                        .round()
                        .min(255.0) as u8,
                )
            } else {
                background
            };
            output[(x, y)] = color.gamma_multiply(covered as f32 / 16.0);
        }
    }
    output
}

#[cfg(test)]
mod app_icon_tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn transparent_silhouettes_and_virtualbox_remain_pixel_identical() {
        let mut silhouette = ColorImage::new([32, 32], Color32::TRANSPARENT);
        for y in 4..28 {
            for x in 10..22 {
                silhouette[(x, y)] = Color32::from_rgb(8, 135, 160);
            }
        }
        for name in ["Character.exe", "Oracle VirtualBox.lnk"] {
            assert_eq!(
                shape_shortcut_icon(Path::new(name), silhouette.clone()),
                silhouette
            );
        }
        let tile = ColorImage::new([32, 32], Color32::RED);
        assert_eq!(
            shape_shortcut_icon(Path::new("VirtualBox.exe"), tile.clone()),
            tile
        );
    }

    #[test]
    fn browser_white_backing_has_transparent_corners_and_preserves_logo() {
        let mut logo = ColorImage::new([32, 32], Color32::TRANSPARENT);
        for y in 4..28 {
            for x in 4..28 {
                if (x as f32 - 15.5).powi(2) + (y as f32 - 15.5).powi(2) < 12.0_f32.powi(2) {
                    logo[(x, y)] = Color32::from_rgb(240, 90, 20);
                }
            }
        }
        for name in ["Brave.exe", "Google Chrome.lnk", "msedge.exe"] {
            let output = shape_shortcut_icon(Path::new(name), logo.clone());
            assert_eq!(output.size, [128, 128]);
            assert_eq!(output[(0, 0)], Color32::TRANSPARENT);
            assert_eq!(output[(64, 3)], Color32::WHITE);
            assert_eq!(output[(64, 64)], Color32::from_rgb(240, 90, 20));
            assert!(output
                .pixels
                .iter()
                .any(|pixel| pixel.a() > 0 && pixel.a() < 255));
        }
    }

    #[test]
    fn existing_colored_tile_uses_own_background_and_keeps_center_art() {
        let mut tile = ColorImage::new([32, 32], Color32::from_rgb(15, 80, 220));
        tile[(16, 16)] = Color32::YELLOW;
        let output = shape_shortcut_icon(Path::new("AnApp.exe"), tile);
        assert_eq!(output[(0, 0)], Color32::TRANSPARENT);
        assert_eq!(output[(64, 3)], Color32::from_rgb(15, 80, 220));
        assert!(output[(66, 66)].r() > 100);
    }

    #[test]
    fn documents_folders_empty_icons_and_unknown_disks_are_unchanged() {
        let tile = ColorImage::new([32, 32], Color32::GREEN);
        for name in ["Brave.html", "Picture.png", "Folder", "Report.pdf"] {
            assert_eq!(shape_shortcut_icon(Path::new(name), tile.clone()), tile);
        }
        let empty = ColorImage::new([0, 0], Color32::TRANSPARENT);
        assert_eq!(
            shape_shortcut_icon(Path::new("Brave.exe"), empty.clone()),
            empty
        );
        let mut disk = ColorImage::new([32, 32], Color32::TRANSPARENT);
        for y in 0..32 {
            for x in 0..32 {
                if (x as f32 - 15.5).powi(2) + (y as f32 - 15.5).powi(2) < 15.5_f32.powi(2) {
                    disk[(x, y)] = Color32::BLUE;
                }
            }
        }
        assert_eq!(
            shape_shortcut_icon(Path::new("Unknown.exe"), disk.clone()),
            disk
        );
    }
}
