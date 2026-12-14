use std::path::{Path, PathBuf};

use eframe::egui::{self, Color32, Id, Rounding};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MbsStyle {
    Native,
    Glass,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum MaterialSurface {
    Shell,
    Sidebar,
    Content,
    Control,
    Hover,
}

/// Native is an exact passthrough. Glass uses translucent, tinted layers with
/// opaque text; each painted surface samples the backdrop independently.
pub(crate) fn surface_color(
    value: MbsAppearance,
    original: Color32,
    role: MaterialSurface,
) -> Color32 {
    if value.style == MbsStyle::Native || original.a() == 0 {
        return original;
    }
    let original = original.to_opaque();
    let dark = u16::from(original.r()) + u16::from(original.g()) + u16::from(original.b()) < 384;
    let density = ((value.opacity - 70.0) / 28.0).clamp(0.0, 1.0);
    let (rgb, alpha) = match role {
        MaterialSurface::Shell => (
            if dark { [25, 34, 49] } else { [229, 235, 244] },
            value.opacity,
        ),
        MaterialSurface::Sidebar => (
            if dark { [31, 41, 57] } else { [217, 225, 237] },
            84.0 + density * 12.0,
        ),
        MaterialSurface::Content => (
            if dark { [20, 26, 36] } else { [240, 246, 255] },
            82.0 + density * 12.0,
        ),
        MaterialSurface::Control => (
            if dark { [38, 47, 62] } else { [255, 255, 255] },
            80.0 + density * 12.0,
        ),
        MaterialSurface::Hover => (
            if dark { [35, 48, 68] } else { [220, 233, 255] },
            82.0 + density * 12.0,
        ),
    };
    Color32::from_rgba_unmultiplied(
        rgb[0],
        rgb[1],
        rgb[2],
        (alpha.clamp(0.0, 100.0) * 2.55).round() as u8,
    )
}

pub(crate) fn material_text(
    value: MbsAppearance,
    original: Color32,
    dark: bool,
    secondary: bool,
) -> Color32 {
    if value.style == MbsStyle::Native {
        return original;
    }
    match (dark, secondary) {
        (false, false) => Color32::from_rgb(24, 32, 45),
        (false, true) => Color32::from_rgb(45, 58, 78),
        (true, false) => Color32::from_rgb(243, 246, 252),
        (true, true) => Color32::from_rgb(223, 232, 245),
    }
}

pub(crate) fn material_border(value: MbsAppearance, original: Color32, dark: bool) -> Color32 {
    if value.style == MbsStyle::Native {
        original
    } else if dark {
        Color32::from_rgba_unmultiplied(167, 191, 222, 112)
    } else {
        Color32::from_rgba_unmultiplied(75, 102, 142, 112)
    }
}

pub(crate) fn material_surface_shape(
    ctx: &egui::Context,
    rect: egui::Rect,
    rounding: Rounding,
    original: Color32,
    role: MaterialSurface,
) -> egui::Shape {
    let value = appearance(ctx);
    let tint = egui::Shape::rect_filled(rect, rounding, surface_color(value, original, role));
    if value.style == MbsStyle::Native || original.a() == 0 {
        return tint;
    }
    let backdrop = ctx.data(|data| {
        data.get_temp::<(Option<egui::TextureId>, egui::Rect)>(Id::new("mbs-window-backdrop"))
    });
    let Some((Some(texture), screen)) = backdrop else {
        return tint;
    };
    let uv = egui::Rect::from_min_max(
        egui::pos2(
            (rect.left() - screen.left()) / screen.width(),
            (rect.top() - screen.top()) / screen.height(),
        ),
        egui::pos2(
            (rect.right() - screen.left()) / screen.width(),
            (rect.bottom() - screen.top()) / screen.height(),
        ),
    );
    let mut backdrop = egui::epaint::RectShape::filled(rect, rounding, Color32::WHITE);
    backdrop.fill_texture_id = texture;
    backdrop.uv = uv;
    egui::Shape::Vec(vec![egui::Shape::Rect(backdrop), tint])
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct MbsAppearance {
    pub style: MbsStyle,
    pub gap: f32,
    pub radius: f32,
    pub depth: f32,
    pub opacity: f32,
}

impl Default for MbsAppearance {
    fn default() -> Self {
        Self {
            style: MbsStyle::Native,
            gap: 8.0,
            radius: 10.0,
            depth: 45.0,
            opacity: 86.0,
        }
    }
}

impl MbsAppearance {
    fn normalized(self) -> Self {
        let defaults = Self::default();
        let bounded = |value: f32, min: f32, max: f32, fallback: f32| {
            if value.is_finite() {
                value.clamp(min, max)
            } else {
                fallback
            }
        };
        Self {
            style: self.style,
            gap: bounded(self.gap, 0.0, 20.0, defaults.gap),
            radius: bounded(self.radius, 0.0, 20.0, defaults.radius),
            depth: bounded(self.depth, 0.0, 100.0, defaults.depth),
            opacity: bounded(self.opacity, 70.0, 98.0, defaults.opacity),
        }
    }

    fn parse(contents: &str) -> Self {
        let mut appearance = Self::default();
        for line in contents.lines() {
            let line = line.trim().trim_start_matches('\u{feff}');
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim();
            if key.trim() == "style" {
                if value.eq_ignore_ascii_case("native") {
                    appearance.style = MbsStyle::Native;
                } else if value.eq_ignore_ascii_case("glass") {
                    appearance.style = MbsStyle::Glass;
                }
                continue;
            }
            let Ok(value) = value.parse::<f32>() else {
                continue;
            };
            if !value.is_finite() {
                continue;
            }
            match key.trim() {
                "gap" => appearance.gap = value,
                "radius" => appearance.radius = value,
                "depth" => appearance.depth = value,
                "opacity" => appearance.opacity = value,
                _ => {}
            }
        }
        appearance.normalized()
    }

    fn serialize(self) -> String {
        let appearance = self.normalized();
        let style = match appearance.style {
            MbsStyle::Native => "native",
            MbsStyle::Glass => "glass",
        };
        format!(
            "# Apariencia de las ventanas MBS\nstyle={style}\ngap={}\nradius={}\ndepth={}\nopacity={}\n",
            appearance.gap, appearance.radius, appearance.depth, appearance.opacity
        )
    }
}

fn appearance_id() -> Id {
    Id::new("mbs-window-appearance")
}

fn config_path() -> Result<PathBuf, String> {
    if let Some(directory) = std::env::var_os("MBS_CONFIG_DIR").filter(|value| !value.is_empty()) {
        return Ok(PathBuf::from(directory).join("appearance.conf"));
    }
    let directory = std::env::var_os("LOCALAPPDATA")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("USERPROFILE")
                .filter(|value| !value.is_empty())
                .map(|profile| PathBuf::from(profile).join("AppData").join("Local"))
        })
        .ok_or_else(|| {
            "No se encontró la carpeta local para guardar la apariencia MBS.".to_owned()
        })?;
    Ok(directory.join("MBS").join("appearance.conf"))
}

fn load_from(path: &Path) -> MbsAppearance {
    std::fs::read_to_string(path)
        .map(|contents| MbsAppearance::parse(&contents))
        .unwrap_or_default()
}

fn save_to(path: &Path, appearance: MbsAppearance) -> Result<(), String> {
    let save = || -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
        std::fs::write(&temporary, appearance.serialize())?;
        if let Err(error) = std::fs::rename(&temporary, path) {
            let _ = std::fs::remove_file(&temporary);
            return Err(error);
        }
        Ok(())
    };
    save().map_err(|error| {
        format!(
            "La apariencia se aplicó, pero no pudo guardarse en {}: {error}",
            path.display()
        )
    })
}

/// Reads the local preference once per egui context, then uses its cached value.
pub(crate) fn appearance(ctx: &egui::Context) -> MbsAppearance {
    if let Some(value) = ctx.data(|data| data.get_temp::<MbsAppearance>(appearance_id())) {
        return value;
    }
    let value = context_config_path(ctx)
        .map(|path| load_from(&path))
        .unwrap_or_default();
    ctx.data_mut(|data| data.insert_temp(appearance_id(), value));
    value
}

pub(crate) fn preview_appearance(ctx: &egui::Context, value: MbsAppearance) {
    ctx.data_mut(|data| data.insert_temp(appearance_id(), value.normalized()));
    ctx.request_repaint();
}

fn context_config_path(ctx: &egui::Context) -> Result<PathBuf, String> {
    #[cfg(test)]
    if let Some(path) = ctx.data(|data| data.get_temp::<PathBuf>(Id::new("mbs-test-config-path"))) {
        return Ok(path);
    }
    let _ = ctx;
    config_path()
}

#[cfg(test)]
pub(crate) fn appearance_test_path(ctx: &egui::Context, path: PathBuf) {
    ctx.data_mut(|data| data.insert_temp(Id::new("mbs-test-config-path"), path));
}

/// Applies immediately, including when a disk error prevents persistence.
pub(crate) fn set_appearance(ctx: &egui::Context, value: MbsAppearance) -> Result<(), String> {
    let value = value.normalized();
    preview_appearance(ctx, value);
    save_to(&context_config_path(ctx)?, value)
}

pub(crate) fn window_rounding(ctx: &egui::Context, maximized: bool) -> Rounding {
    Rounding::same(if maximized {
        0.0
    } else {
        appearance(ctx).radius
    })
}

#[cfg(test)]
fn window_surface(ctx: &egui::Context, color: Color32) -> Color32 {
    let appearance = appearance(ctx);
    let color = color.to_opaque();
    match appearance.style {
        MbsStyle::Native => color,
        MbsStyle::Glass => Color32::from_rgba_unmultiplied(
            color.r(),
            color.g(),
            color.b(),
            (appearance.opacity * 2.55).round() as u8,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glass_cards_sample_the_backdrop_without_accumulating_parent_tints() {
        let ctx = egui::Context::default();
        let rect = egui::Rect::from_min_max(egui::pos2(10.0, 20.0), egui::pos2(90.0, 70.0));
        let screen = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(100.0, 100.0));
        let texture = egui::TextureId::Managed(42);
        ctx.data_mut(|data| {
            data.insert_temp(Id::new("mbs-window-backdrop"), (Some(texture), screen))
        });
        preview_appearance(
            &ctx,
            MbsAppearance {
                style: MbsStyle::Glass,
                opacity: 70.0,
                ..Default::default()
            },
        );
        let egui::Shape::Vec(layers) = material_surface_shape(
            &ctx,
            rect,
            Rounding::same(12.0),
            Color32::WHITE,
            MaterialSurface::Control,
        ) else {
            panic!("a Glass card must own its backdrop and tint");
        };
        assert_eq!(layers.len(), 2);
        let egui::Shape::Rect(backdrop) = &layers[0] else {
            panic!("missing backdrop");
        };
        assert_eq!(backdrop.fill_texture_id, texture);
        assert_eq!(
            backdrop.uv,
            egui::Rect::from_min_max(egui::pos2(0.1, 0.2), egui::pos2(0.9, 0.7))
        );
        let egui::Shape::Rect(tint) = &layers[1] else {
            panic!("missing tint");
        };
        assert!(tint.fill.a() < 255);
        let egui::Shape::Rect(idle) = material_surface_shape(
            &ctx,
            rect,
            Rounding::same(12.0),
            Color32::TRANSPARENT,
            MaterialSurface::Hover,
        ) else {
            panic!("an idle transparent row must not paint a material");
        };
        assert_eq!(idle.fill, Color32::TRANSPARENT);
        preview_appearance(&ctx, MbsAppearance::default());
        let original = Color32::from_rgba_unmultiplied(42, 80, 130, 177);
        let egui::Shape::Rect(native) = material_surface_shape(
            &ctx,
            rect,
            Rounding::same(12.0),
            original,
            MaterialSurface::Control,
        ) else {
            panic!("Native must not retain the Glass backdrop");
        };
        assert_eq!(native.fill, original);
    }

    #[test]
    fn invalid_config_keeps_defaults_and_valid_fields() {
        let appearance = MbsAppearance::parse(
            "\u{feff}# MBS\r\nstyle=GLASS\r\ngap=12\ngap=NaN\nradius=oops\nunknown=3\nopacity=inf\nbroken line",
        );
        assert_eq!(appearance.style, MbsStyle::Glass);
        assert_eq!(appearance.gap, 12.0);
        assert_eq!(appearance.radius, 10.0);
        assert_eq!(appearance.depth, 45.0);
        assert_eq!(appearance.opacity, 86.0);
        assert_eq!(
            MbsAppearance::parse("style=unknown"),
            MbsAppearance::default()
        );
    }

    #[test]
    fn configuration_bounds_include_finite_and_nonfinite_inputs() {
        let appearance = MbsAppearance::parse("gap=-9\nradius=55\ndepth=190\nopacity=15");
        assert_eq!(appearance.gap, 0.0);
        assert_eq!(appearance.radius, 20.0);
        assert_eq!(appearance.depth, 100.0);
        assert_eq!(appearance.opacity, 70.0);
        let nonfinite = MbsAppearance {
            gap: f32::NAN,
            radius: f32::INFINITY,
            depth: f32::NEG_INFINITY,
            opacity: f32::NAN,
            ..MbsAppearance::default()
        };
        assert_eq!(nonfinite.normalized(), MbsAppearance::default());
    }

    #[test]
    fn local_config_roundtrips_and_missing_file_uses_defaults() {
        static NEXT_DIRECTORY: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let sequence = NEXT_DIRECTORY.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "mbs-appearance-test-{}-{stamp}-{sequence}",
            std::process::id()
        ));
        let path = directory.join("appearance.conf");
        assert_eq!(load_from(&path), MbsAppearance::default());
        let appearance = MbsAppearance {
            style: MbsStyle::Glass,
            gap: 5.5,
            radius: 14.0,
            depth: 60.0,
            opacity: 92.0,
        };
        save_to(&path, appearance).unwrap();
        assert_eq!(load_from(&path), appearance);
        // Exercise replacing an existing preference on Windows as well.
        save_to(&path, MbsAppearance::default()).unwrap();
        assert_eq!(load_from(&path), MbsAppearance::default());
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(directory).unwrap();
    }

    #[test]
    fn native_is_opaque_and_glass_respects_cached_preferences() {
        let ctx = egui::Context::default();
        let value = MbsAppearance::default();
        ctx.data_mut(|data| data.insert_temp(appearance_id(), value));
        let color = Color32::from_rgb(40, 60, 80);
        assert_eq!(window_surface(&ctx, color), color);
        assert_eq!(window_rounding(&ctx, false), Rounding::same(10.0));
        assert_eq!(window_rounding(&ctx, true), Rounding::ZERO);
        ctx.data_mut(|data| {
            data.insert_temp(
                appearance_id(),
                MbsAppearance {
                    style: MbsStyle::Glass,
                    ..value
                },
            );
        });
        assert_eq!(window_surface(&ctx, color).a(), 219);
    }
}
