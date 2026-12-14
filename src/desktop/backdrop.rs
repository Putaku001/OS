// Materiales del sistema (Glass, Difuso, Solido) para la barra de tareas y la bandeja.
//
// Se guarda una copia pequena del fondo de pantalla: una cuadricula de luminancia para elegir el
// color del texto segun lo que hay detras de cada pildora, y una version difuminada para que el
// material Difuso sea esmerilado de verdad y no solo transparente.

const BACKDROP_GRID: (u32, u32) = (96, 54);
const BACKDROP_BLUR_SIZE: (u32, u32) = (192, 108);

#[derive(Clone, PartialEq)]
enum WallpaperOrigin {
    Builtin(usize),
    File(PathBuf),
    Animated(PathBuf),
}

struct BackdropData {
    origin: WallpaperOrigin,
    luminance: Vec<f32>,
    blurred: ColorImage,
}

#[derive(Default)]
struct WallpaperBackdrop {
    origin: Option<WallpaperOrigin>,
    luminance: Vec<f32>,
    blurred: Option<TextureHandle>,
    pending: Option<Receiver<Option<BackdropData>>>,
    last_animated_refresh: Option<Instant>,
}

struct DiffuseLayers {
    use_blur: bool,
    veil: Color32,
    opacity: f32,
}

/// Tinta (texto e iconos) que se lee bien sobre un material.
#[derive(Clone, Copy)]
struct MaterialInk {
    fg: Color32,
    muted: Color32,
}

impl WallpaperBackdrop {
    fn sync(&mut self, ctx: &egui::Context, origin: &WallpaperOrigin) {
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(Some(data)) => {
                    self.pending = None;
                    if &data.origin != origin {
                        return;
                    }
                    self.luminance = data.luminance;
                    self.blurred = Some(ctx.load_texture(
                        "wallpaper-backdrop-blur",
                        data.blurred,
                        TextureOptions::LINEAR,
                    ));
                    self.origin = Some(data.origin);
                    self.pending = None;
                }
                Ok(None) | Err(TryRecvError::Disconnected) => {
                    self.luminance.clear();
                    self.blurred = None;
                    self.origin = Some(origin.clone());
                    self.pending = None;
                }
                Err(TryRecvError::Empty) => {}
            }
        }
        if matches!(origin, WallpaperOrigin::Animated(_))
            || self.pending.is_some()
            || self.origin.as_ref() == Some(origin)
        {
            return;
        }
        let origin = origin.clone();
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        let repaint = ctx.clone();
        thread::spawn(move || {
            let _ = tx.send(compute_backdrop(origin));
            repaint.request_repaint();
        });
    }

    fn refresh_animated(
        &mut self,
        ctx: &egui::Context,
        origin: &WallpaperOrigin,
        frame: &std::sync::Arc<ColorImage>,
    ) {
        if self.pending.is_some()
            || (self.origin.as_ref() == Some(origin)
                && self
                    .last_animated_refresh
                    .is_some_and(|time| time.elapsed() < Duration::from_millis(500)))
        {
            return;
        }
        self.last_animated_refresh = Some(Instant::now());
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        let origin = origin.clone();
        let image = std::sync::Arc::clone(frame);
        let repaint = ctx.clone();
        thread::spawn(move || {
            let bytes = image
                .pixels
                .iter()
                .flat_map(|pixel| pixel.to_array())
                .collect::<Vec<_>>();
            let data =
                image::RgbaImage::from_raw(image.size[0] as u32, image.size[1] as u32, bytes).map(
                    |image| compute_backdrop_image(origin, image::DynamicImage::ImageRgba8(image)),
                );
            let _ = tx.send(data);
            repaint.request_repaint();
        });
    }

    /// Luminancia media (0..1) del fondo bajo `area`, que se pinta estirado sobre `screen`.
    fn luminance_in(&self, screen: Rect, area: Rect) -> Option<f32> {
        if self.luminance.is_empty() {
            return None;
        }
        let (width, height) = (BACKDROP_GRID.0 as usize, BACKDROP_GRID.1 as usize);
        let to_cell = |value: f32, start: f32, size: f32, cells: usize| {
            (((value - start) / size.max(1.0)) * cells as f32).clamp(0.0, cells as f32 - 1.0)
                as usize
        };
        let x0 = to_cell(area.left(), screen.left(), screen.width(), width);
        let x1 = to_cell(area.right(), screen.left(), screen.width(), width);
        let y0 = to_cell(area.top(), screen.top(), screen.height(), height);
        let y1 = to_cell(area.bottom(), screen.top(), screen.height(), height);
        let mut total = 0.0;
        let mut count = 0.0;
        for y in y0..=y1 {
            for x in x0..=x1 {
                total += self.luminance[y * width + x];
                count += 1.0;
            }
        }
        (count > 0.0).then(|| total / count)
    }
}

fn compute_backdrop(origin: WallpaperOrigin) -> Option<BackdropData> {
    let image = match &origin {
        WallpaperOrigin::Builtin(index) => {
            image::load_from_memory(crate::settings_app::built_in_wallpaper_bytes(*index)).ok()?
        }
        WallpaperOrigin::File(path) => image::open(path).ok()?,
        WallpaperOrigin::Animated(_) => return None,
    };
    Some(compute_backdrop_image(origin, image))
}

fn compute_backdrop_image(origin: WallpaperOrigin, image: image::DynamicImage) -> BackdropData {
    let filter = image::imageops::FilterType::Triangle;
    let grid = image
        .resize_exact(BACKDROP_GRID.0, BACKDROP_GRID.1, filter)
        .to_rgb8();
    let luminance = grid
        .pixels()
        .map(|pixel| {
            (0.2126 * pixel[0] as f32 + 0.7152 * pixel[1] as f32 + 0.0722 * pixel[2] as f32) / 255.0
        })
        .collect();
    let small = image
        .resize_exact(BACKDROP_BLUR_SIZE.0, BACKDROP_BLUR_SIZE.1, filter)
        .to_rgba8();
    let blurred = image::imageops::blur(&small, 7.0);
    let blurred = ColorImage::from_rgba_unmultiplied(
        [blurred.width() as usize, blurred.height() as usize],
        blurred.as_raw(),
    );
    BackdropData {
        origin,
        luminance,
        blurred,
    }
}

fn material_ink_for_luminance(luminance: f32, reveal: f32) -> MaterialInk {
    let reveal = reveal.clamp(0.0, 1.0);
    if luminance > 0.6 {
        MaterialInk {
            fg: Color32::from_rgba_unmultiplied(18, 24, 34, (236.0 * reveal) as u8),
            muted: Color32::from_rgba_unmultiplied(40, 50, 66, (180.0 * reveal) as u8),
        }
    } else {
        MaterialInk {
            fg: Color32::from_rgba_unmultiplied(255, 255, 255, (244.0 * reveal) as u8),
            muted: Color32::from_rgba_unmultiplied(232, 237, 245, (190.0 * reveal) as u8),
        }
    }
}

impl DesktopApp {
    /// Capas del material Difuso para una pildora. Sobre el fondo de pantalla: fondo difuminado
    /// con un velo ligero. Sobre una ventana (que no se puede difuminar): velo translucido.
    fn diffuse_layers(&self, rect: Rect) -> DiffuseLayers {
        let appearance = &self.system_appearance;
        let amount = (appearance.diffuse_amount / 100.0).clamp(0.0, 1.0);
        let base = if appearance.dark {
            Color32::from_rgb(26, 30, 40)
        } else {
            Color32::from_rgb(242, 245, 250)
        };
        let veil = match appearance.diffuse_tint {
            Some(tint) => mix_system_color(base, tint, 0.55),
            None => base,
        };
        let over_window =
            self.material_over_app || self.window_luminance_at(rect.center()).is_some();
        let use_blur = !over_window && self.wallpaper_backdrop.blurred.is_some();
        let opacity = if use_blur {
            0.08 + amount * 0.27
        } else if over_window {
            0.38 + amount * 0.27
        } else {
            0.5 + amount * 0.25
        };
        DiffuseLayers {
            use_blur,
            veil,
            opacity,
        }
    }

    /// Luminancia de lo que hay detras de una pildora: el fondo de pantalla o, si una app
    /// ocupa toda la pantalla, una aproximacion segun el tema.
    fn backdrop_luminance(&self, rect: Rect) -> f32 {
        let theme_guess = if self.system_appearance.dark {
            0.14
        } else {
            0.9
        };
        if self.material_over_app {
            return theme_guess;
        }
        if let Some(luminance) = self.window_luminance_at(rect.center()) {
            return luminance;
        }
        self.wallpaper_backdrop
            .luminance_in(self.wallpaper_screen_rect, rect)
            .unwrap_or(theme_guess)
    }

    /// Brillo aproximado de la ventana que hay debajo de un punto, si hay alguna.
    fn window_luminance_at(&self, point: Pos2) -> Option<f32> {
        let shade = |dark: bool| if dark { 0.12 } else { 0.94 };
        let explorer = self.file_managers.iter().find(|explorer| {
            explorer
                .window_rect()
                .is_some_and(|window| window.contains(point))
        });
        if explorer.is_some() {
            return Some(shade(self.system_appearance.dark));
        }
        self.settings_window_rects
            .iter()
            .any(|window| window.contains(point))
            .then(|| shade(self.system_appearance.dark))
    }

    fn paint_system_material(
        &self,
        painter: &Painter,
        rect: Rect,
        rounding: Rounding,
        reveal: f32,
        show_border: bool,
    ) {
        use crate::settings_app::SettingsSurfaceMode;
        let reveal = reveal.clamp(0.0, 1.0);
        let alpha = |value: f32| (value * reveal).round().clamp(0.0, 255.0) as u8;
        match self.system_appearance.surface_mode {
            SettingsSurfaceMode::Glass => {
                // Cristal: exactamente el material del boton de musica (casi invisible). El borde
                // de luz solo aparece si se activan los bordes en Ajustes.
                painter.rect_filled(rect, rounding, system_music_glass_color(reveal));
                if show_border {
                    painter.rect_stroke(
                        rect,
                        rounding,
                        Stroke::new(
                            1.0,
                            Color32::from_rgba_unmultiplied(255, 255, 255, alpha(230.0)),
                        ),
                    );
                }
            }
            SettingsSurfaceMode::Diffuse => {
                let layers = self.diffuse_layers(rect);
                if let (true, Some(blurred)) = (layers.use_blur, &self.wallpaper_backdrop.blurred) {
                    // Esmerilado: el fondo de pantalla de detras, difuminado.
                    let screen = self.wallpaper_screen_rect;
                    let uv = Rect::from_min_max(
                        pos2(
                            (rect.left() - screen.left()) / screen.width().max(1.0),
                            (rect.top() - screen.top()) / screen.height().max(1.0),
                        ),
                        pos2(
                            (rect.right() - screen.left()) / screen.width().max(1.0),
                            (rect.bottom() - screen.top()) / screen.height().max(1.0),
                        ),
                    );
                    painter.add(egui::epaint::RectShape {
                        rect,
                        rounding,
                        fill: Color32::from_white_alpha(alpha(255.0)),
                        stroke: Stroke::NONE,
                        blur_width: 0.0,
                        fill_texture_id: blurred.id(),
                        uv,
                    });
                }
                let veil = layers.veil;
                painter.rect_filled(
                    rect,
                    rounding,
                    Color32::from_rgba_unmultiplied(
                        veil.r(),
                        veil.g(),
                        veil.b(),
                        alpha(255.0 * layers.opacity),
                    ),
                );
                if show_border {
                    painter.rect_stroke(
                        rect,
                        rounding,
                        Stroke::new(
                            1.0,
                            Color32::from_rgba_unmultiplied(255, 255, 255, alpha(150.0)),
                        ),
                    );
                }
            }
            SettingsSurfaceMode::Solid => {
                let color = self.system_appearance.solid_color;
                painter.rect_filled(
                    rect,
                    rounding,
                    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha(252.0)),
                );
                if show_border {
                    let line = if color_is_dark(color) { 255 } else { 0 };
                    painter.rect_stroke(
                        rect,
                        rounding,
                        Stroke::new(
                            1.0,
                            Color32::from_rgba_unmultiplied(line, line, line, alpha(60.0)),
                        ),
                    );
                }
            }
        }
    }

    /// Texto e iconos legibles sobre el material en `rect`.
    fn material_ink(&self, rect: Rect, reveal: f32) -> MaterialInk {
        use crate::settings_app::SettingsSurfaceMode;
        let luminance = match self.system_appearance.surface_mode {
            SettingsSurfaceMode::Glass => self.backdrop_luminance(rect),
            SettingsSurfaceMode::Diffuse => {
                let layers = self.diffuse_layers(rect);
                let veil = layers.veil;
                let veil_luminance = (0.2126 * veil.r() as f32
                    + 0.7152 * veil.g() as f32
                    + 0.0722 * veil.b() as f32)
                    / 255.0;
                let behind = self.backdrop_luminance(rect);
                behind * (1.0 - layers.opacity) + veil_luminance * layers.opacity
            }
            SettingsSurfaceMode::Solid => {
                if color_is_dark(self.system_appearance.solid_color) {
                    0.1
                } else {
                    0.9
                }
            }
        };
        material_ink_for_luminance(luminance, reveal)
    }
}
