/// A retained paint list for one MBS window, captured before desktop composition.
/// It intentionally contains neither screen pixels nor any other window's layer.
#[derive(Clone)]
struct NativeWindowPreview {
    source: Rect,
    shapes: std::sync::Arc<[egui::epaint::ClippedShape]>,
    // Keep material and image textures valid while this window is minimized.
    _textures: Vec<TextureHandle>,
}

impl NativeWindowPreview {
    fn capture(
        ctx: &egui::Context,
        layer: egui::LayerId,
        source: Rect,
        textures: &[TextureHandle],
    ) -> Option<Self> {
        if !source.is_finite() || !source.is_positive() {
            return None;
        }
        let shapes = ctx.graphics(|graphics| {
            graphics.get(layer).map(|list| {
                list.all_entries()
                    .filter_map(|entry| {
                        let clip_rect = entry.clip_rect.intersect(source);
                        (clip_rect.is_positive() && !matches!(entry.shape, Shape::Noop)).then(
                            || egui::epaint::ClippedShape {
                                clip_rect,
                                shape: entry.shape.clone(),
                            },
                        )
                    })
                    .collect::<Vec<_>>()
            })
        })?;
        if shapes.is_empty() {
            return None;
        }
        Some(Self {
            source,
            shapes: shapes.into(),
            _textures: textures.to_vec(),
        })
    }

    fn transform_into(&self, target: Rect) -> Option<(Rect, egui::emath::TSTransform)> {
        if !target.is_finite() || !target.is_positive() {
            return None;
        }
        // Fit the whole window, including its title and sidebar, without cropping.
        let scale =
            (target.width() / self.source.width()).min(target.height() / self.source.height());
        let fitted = Rect::from_center_size(target.center(), self.source.size() * scale);
        let transform = egui::emath::TSTransform {
            scaling: scale,
            translation: fitted.min.to_vec2() - self.source.min.to_vec2() * scale,
        };
        Some((fitted, transform))
    }

    fn paint(&self, painter: &Painter, target: Rect, amount: f32) {
        let Some((fitted, transform)) = self.transform_into(target) else {
            return;
        };
        let mut painter = painter.with_clip_rect(target.intersect(painter.clip_rect()));
        painter.multiply_opacity(amount.clamp(0.0, 1.0));
        painter.rect_filled(target, Rounding::same(5.0), Color32::from_rgb(23, 27, 35));
        for entry in self.shapes.iter() {
            let clip = transform
                .mul_rect(entry.clip_rect)
                .intersect(fitted)
                .intersect(painter.clip_rect());
            if clip.is_positive() {
                let mut shape = entry.shape.clone();
                shape.transform(transform);
                painter.with_clip_rect(clip).add(shape);
            }
        }
    }
}

/// Refresh only a visible, unminimized app. Its last complete draw list remains
/// available after minimizing or switching workspaces, until the app is closed.
fn update_native_window_preview(
    cache: &mut HashMap<AppWindow, NativeWindowPreview>,
    ctx: &egui::Context,
    window: AppWindow,
    layer: egui::LayerId,
    source: Option<Rect>,
    open: bool,
    minimized: bool,
    textures: &[TextureHandle],
) {
    if !open {
        cache.remove(&window);
    } else if !minimized {
        if let Some(preview) =
            source.and_then(|rect| NativeWindowPreview::capture(ctx, layer, rect, textures))
        {
            cache.insert(window, preview);
        }
    }
}

impl DesktopApp {
    fn cache_native_app_previews(
        &mut self,
        ctx: &egui::Context,
        preview: &settings_app::SettingsPreview,
    ) {
        let mut textures = preview.taskbar_icons.clone();
        textures.extend(preview.wallpaper.iter().cloned());
        textures.extend(self.wallpaper_backdrop.blurred.iter().cloned());
        textures.push(self.wallpaper.clone());
        for explorer in &self.file_managers {
            update_native_window_preview(
                &mut self.window_preview_cache,
                ctx,
                AppWindow::Explorer(explorer.instance()),
                egui::LayerId::new(egui::Order::Foreground, explorer.area_id()),
                explorer.window_rect(),
                explorer.is_open(),
                explorer.is_minimized(),
                &textures,
            );
        }
        for slot in &self.settings_windows {
            update_native_window_preview(
                &mut self.window_preview_cache,
                ctx,
                AppWindow::Settings(slot.instance),
                egui::LayerId::new(
                    egui::Order::Foreground,
                    settings_app::area_id(slot.instance),
                ),
                settings_app::window_rect(ctx, slot.instance),
                slot.open,
                settings_app::is_minimized(ctx, slot.instance),
                &textures,
            );
        }
    }
}

#[cfg(test)]
mod isolated_window_preview_tests {
    use super::*;

    fn layer(name: &str) -> egui::LayerId {
        egui::LayerId::new(egui::Order::Foreground, egui::Id::new(name))
    }

    fn labels(preview: &NativeWindowPreview) -> Vec<&str> {
        preview
            .shapes
            .iter()
            .filter_map(|entry| match &entry.shape {
                Shape::Text(text) => Some(text.galley.job.text.as_str()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn obscuring_window_never_enters_the_target_preview() {
        let ctx = egui::Context::default();
        let source = Rect::from_min_size(pos2(100.0, 100.0), vec2(500.0, 300.0));
        let mut snapshot = None;
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            let target = ctx.layer_painter(layer("explorer"));
            target.rect_filled(source, Rounding::ZERO, Color32::BLUE);
            target.text(
                source.center(),
                Align2::CENTER_CENTER,
                "Explorer content",
                FontId::proportional(14.0),
                Color32::WHITE,
            );
            let cover = ctx.layer_painter(layer("settings-cover"));
            cover.rect_filled(source, Rounding::ZERO, Color32::RED);
            cover.text(
                source.center(),
                Align2::CENTER_CENTER,
                "Other app content",
                FontId::proportional(14.0),
                Color32::WHITE,
            );
            snapshot = NativeWindowPreview::capture(ctx, target.layer_id(), source, &[]);
        });
        let snapshot = snapshot.unwrap();
        assert_eq!(labels(&snapshot), ["Explorer content"]);
        assert!(snapshot
            .shapes
            .iter()
            .all(|entry| !matches!(&entry.shape, Shape::Rect(rect) if rect.fill == Color32::RED)));
    }

    #[test]
    fn minimizing_retains_last_own_content_and_instances_stay_separate() {
        let ctx = egui::Context::default();
        let source = Rect::from_min_size(pos2(20.0, 30.0), vec2(400.0, 250.0));
        let first = AppWindow::Explorer(0);
        let second = AppWindow::Explorer(1);
        let mut cache = HashMap::new();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            for (window, name, label) in [
                (first, "first", "First directory"),
                (second, "second", "Second directory"),
            ] {
                let painter = ctx.layer_painter(layer(name));
                painter.text(
                    source.center(),
                    Align2::CENTER_CENTER,
                    label,
                    FontId::proportional(14.0),
                    Color32::WHITE,
                );
                update_native_window_preview(
                    &mut cache,
                    ctx,
                    window,
                    painter.layer_id(),
                    Some(source),
                    true,
                    false,
                    &[],
                );
            }
        });
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            let cover = ctx.layer_painter(layer("first"));
            cover.text(
                source.center(),
                Align2::CENTER_CENTER,
                "minimize animation",
                FontId::proportional(14.0),
                Color32::RED,
            );
            update_native_window_preview(
                &mut cache,
                ctx,
                first,
                cover.layer_id(),
                None,
                true,
                true,
                &[],
            );
        });
        assert_eq!(labels(&cache[&first]), ["First directory"]);
        assert_eq!(labels(&cache[&second]), ["Second directory"]);
        update_native_window_preview(
            &mut cache,
            &ctx,
            first,
            layer("first"),
            None,
            false,
            false,
            &[],
        );
        assert!(!cache.contains_key(&first));
        assert!(cache.contains_key(&second));
    }

    #[test]
    fn replay_preserves_aspect_ratio_and_nested_content_clipping() {
        let ctx = egui::Context::default();
        let source = Rect::from_min_size(pos2(100.0, 200.0), vec2(200.0, 100.0));
        let nested_clip = Rect::from_min_max(pos2(120.0, 220.0), pos2(160.0, 240.0));
        let target = Rect::from_min_size(Pos2::ZERO, vec2(100.0, 80.0));
        let mut snapshot = None;
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            let painter = ctx
                .layer_painter(layer("scroll-content"))
                .with_clip_rect(nested_clip);
            painter.rect_filled(source, Rounding::ZERO, Color32::GREEN);
            snapshot = NativeWindowPreview::capture(ctx, painter.layer_id(), source, &[]);
        });
        let snapshot = snapshot.unwrap();
        let (fitted, transform) = snapshot.transform_into(target).unwrap();
        assert_eq!(
            fitted,
            Rect::from_min_max(pos2(0.0, 15.0), pos2(100.0, 65.0))
        );
        assert_eq!(
            transform.mul_rect(snapshot.shapes[0].clip_rect),
            Rect::from_min_max(pos2(10.0, 25.0), pos2(30.0, 35.0))
        );
        let output = ctx.run(egui::RawInput::default(), |ctx| {
            snapshot.paint(&ctx.layer_painter(layer("thumbnail")), target, 1.0);
        });
        let content = output
            .shapes
            .iter()
            .find(|entry| matches!(&entry.shape, Shape::Rect(rect) if rect.fill == Color32::GREEN))
            .unwrap();
        assert_eq!(
            content.clip_rect,
            Rect::from_min_max(pos2(10.0, 25.0), pos2(30.0, 35.0))
        );
        assert!(target.contains_rect(content.clip_rect));
    }
}
