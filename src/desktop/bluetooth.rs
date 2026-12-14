impl DesktopApp {
    fn paint_bluetooth_panel(&mut self, ui: &mut Ui, desktop_rect: Rect, tray_reveal: f32) {
        use egui_phosphor::regular as icons;

        let amount = ease_out_cubic(self.bluetooth_panel_reveal) * tray_reveal;
        let content_amount =
            ease_out_cubic(((self.bluetooth_panel_reveal - 0.10) / 0.90).clamp(0.0, 1.0))
                * tray_reveal;
        let rect =
            self.bluetooth_panel_rect(desktop_rect, tray_reveal, self.bluetooth_panel_reveal);
        let palette = system_surface_palette(&self.system_appearance);
        let fg = fade_system_color(palette.foreground, content_amount);
        let muted = fade_system_color(palette.muted, content_amount);
        let panel = fade_system_color(palette.shell, amount);
        let tile = fade_system_color(palette.card, content_amount);
        let soft = fade_system_color(palette.soft, content_amount);

        ui.painter().rect_filled(rect, Rounding::same(22.0), panel);
        ui.painter().rect_stroke(
            rect,
            Rounding::same(22.0),
            Stroke::new(1.0, fade_system_color(palette.border, amount)),
        );
        let painter = ui.painter().with_clip_rect(rect.shrink(1.5));
        let inner = rect.shrink2(vec2(14.0, 13.0));
        let header = Rect::from_min_size(inner.min, vec2(inner.width(), 32.0));

        painter.text(
            header.left_center() + vec2(4.0, 0.0),
            Align2::LEFT_CENTER,
            "Bluetooth",
            FontId::proportional(18.0),
            fg,
        );
        self.radio_switch(
            ui,
            &painter,
            header.right_center() - vec2(61.0, 0.0),
            1,
            content_amount,
        );
        let settings_rect = Rect::from_center_size(
            pos2(header.right() - 17.0, header.center().y),
            Vec2::splat(30.0),
        );
        let settings = ui.interact(
            settings_rect,
            ui.id().with("bluetooth-panel-settings"),
            Sense::click(),
        );
        if settings.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            painter.circle_filled(settings_rect.center(), 14.0, tile);
        }
        if settings.clicked() {
            platform::open_bluetooth_settings();
        }
        paint_bluetooth_glyph(&painter, settings_rect.center(), icons::GEAR_SIX, 15.0, fg);

        let hero = Rect::from_min_size(
            pos2(inner.left(), header.bottom() + 8.0),
            vec2(inner.width(), 76.0),
        );
        if ui
            .interact(hero, ui.id().with("bluetooth-hero"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
            && !self.radio_busy(1)
        {
            if self.quick_toggles[1] {
                platform::open_bluetooth_settings();
            } else {
                self.toggle_radio(ui.ctx(), 1);
            }
        }
        painter.rect_filled(hero, Rounding::same(18.0), soft);
        let icon_box =
            Rect::from_center_size(pos2(hero.left() + 45.0, hero.center().y), Vec2::splat(52.0));
        let (hero_fill, hero_ink) = bluetooth_icon_palette(palette, self.radio_target(1));
        painter.rect_filled(
            icon_box,
            Rounding::same(16.0),
            fade_system_color(hero_fill, content_amount),
        );
        self.bluetooth_icon().draw(
            &painter,
            icon_box.center(),
            28.0,
            fade_system_color(hero_ink, content_amount),
            true,
        );
        let connected_count = self
            .bluetooth_devices
            .iter()
            .filter(|device| device.connected)
            .count();
        paint_connectivity_label(
            &painter,
            pos2(hero.left() + 82.0, hero.center().y - 10.0),
            (hero.width() - 94.0).max(0.0),
            if self.radio_busy(1) {
                "Bluetooth"
            } else if self.quick_toggles[1] {
                "Bluetooth activado"
            } else {
                "Bluetooth desactivado"
            },
            15.0,
            fg,
        );
        painter.text(
            pos2(hero.left() + 82.0, hero.center().y + 13.0),
            Align2::LEFT_CENTER,
            if self.radio_busy(1) {
                self.radio_caption(1).to_owned()
            } else if !self.quick_toggles[1] {
                "Toca para activar".to_owned()
            } else if connected_count == 1 {
                "1 dispositivo conectado".to_owned()
            } else {
                format!("{connected_count} dispositivos conectados")
            },
            FontId::proportional(10.8),
            muted,
        );

        let list_label_y = hero.bottom() + 18.0;
        painter.text(
            pos2(inner.left() + 2.0, list_label_y),
            Align2::LEFT_CENTER,
            "Dispositivos",
            FontId::proportional(11.2),
            muted,
        );
        let list = Rect::from_min_max(
            pos2(inner.left(), (hero.bottom() + 30.0).min(inner.bottom())),
            inner.right_bottom(),
        );
        let row_height = 44.0;
        let row_step = row_height + 7.0;
        let content_height = connectivity_list_content_height(self.bluetooth_devices.len());
        let max_scroll = (content_height - list.height()).max(0.0);
        if ui.rect_contains_pointer(list) {
            let scroll_y = ui.input(|input| input.smooth_scroll_delta.y);
            self.bluetooth_scroll = (self.bluetooth_scroll - scroll_y).clamp(0.0, max_scroll);
        } else {
            self.bluetooth_scroll = self.bluetooth_scroll.clamp(0.0, max_scroll);
        }

        let list_painter = painter.with_clip_rect(painter.clip_rect().intersect(list));
        if self.bluetooth_devices.is_empty() {
            self.paint_empty_connections(&list_painter, list, 1, muted);
            return;
        }

        let row_width = list.width() - if max_scroll > 0.0 { 12.0 } else { 0.0 };
        for index in 0..self.bluetooth_devices.len() {
            let row = Rect::from_min_size(
                pos2(
                    list.left(),
                    list.top() + index as f32 * row_step - self.bluetooth_scroll,
                ),
                vec2(row_width, row_height),
            );
            if row.bottom() < list.top() || row.top() > list.bottom() {
                continue;
            }
            let device = self.bluetooth_devices[index].clone();
            let response = ui.interact(
                row.intersect(list),
                ui.id().with(("bluetooth-device", &device.id)),
                Sense::click(),
            );
            if response.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if response.clicked() {
                self.use_bluetooth_device(ui.ctx(), &device);
            }
            list_painter.rect_filled(
                row,
                Rounding::same(14.0),
                if device.connected { soft } else { tile },
            );
            let device_icon =
                Rect::from_center_size(pos2(row.left() + 29.0, row.center().y), Vec2::splat(36.0));
            let (icon_fill, icon_ink) = bluetooth_icon_palette(palette, device.connected);
            list_painter.rect_filled(
                device_icon,
                Rounding::same(10.0),
                fade_system_color(icon_fill, content_amount),
            );
            paint_bluetooth_glyph(
                &list_painter,
                device_icon.center(),
                bluetooth_device_glyph(device.kind),
                19.0,
                fade_system_color(icon_ink, content_amount),
            );
            paint_connectivity_label(
                &list_painter,
                pos2(row.left() + 56.0, row.center().y - 8.0),
                (row.width() - 86.0).max(0.0),
                &device.name,
                12.5,
                fg,
            );
            list_painter.text(
                pos2(row.left() + 56.0, row.center().y + 11.0),
                Align2::LEFT_CENTER,
                device.status(),
                FontId::proportional(9.8),
                muted,
            );
            paint_bluetooth_glyph(
                &list_painter,
                row.right_center() - vec2(17.0, 0.0),
                icons::CARET_RIGHT,
                12.0,
                muted,
            );
        }
        paint_vertical_list_scrollbar(
            ui,
            ui.id().with("bluetooth-panel-scrollbar"),
            list,
            content_height,
            &mut self.bluetooth_scroll,
            muted,
        );
    }
}

fn bluetooth_icon_palette(palette: SystemSurfacePalette, active: bool) -> (Color32, Color32) {
    if active {
        (palette.accent, system_accent_foreground(palette.accent))
    } else {
        (palette.card, palette.foreground)
    }
}

#[cfg(test)]
mod bluetooth_icon_contrast_tests {
    use super::*;

    #[test]
    fn connected_device_chip_pairs_custom_accent_with_legible_ink_in_both_themes() {
        let luminance = |color: Color32| {
            let linear = |value: u8| {
                let value = value as f32 / 255.0;
                if value <= 0.04045 {
                    value / 12.92
                } else {
                    ((value + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * linear(color.r()) + 0.7152 * linear(color.g()) + 0.0722 * linear(color.b())
        };
        for dark in [false, true] {
            for accent in [
                Color32::from_rgb(255, 245, 190),
                Color32::WHITE,
                Color32::from_rgb(70, 102, 213),
                Color32::from_rgb(14, 26, 40),
            ] {
                let palette = system_surface_palette(&settings_app::SystemAppearance {
                    dark,
                    accent,
                    ..Default::default()
                });
                let (fill, ink) = bluetooth_icon_palette(palette, true);
                assert_eq!(
                    fill, accent,
                    "connected chip must use the paired accent surface"
                );
                let high = luminance(fill).max(luminance(ink));
                let low = luminance(fill).min(luminance(ink));
                assert!((high + 0.05) / (low + 0.05) >= 4.5);
            }
        }
    }
}

fn bluetooth_device_glyph(kind: BluetoothDeviceKind) -> &'static str {
    use egui_phosphor::regular as icons;
    match kind {
        BluetoothDeviceKind::Audio => icons::HEADPHONES,
        BluetoothDeviceKind::Mouse => icons::MOUSE,
        BluetoothDeviceKind::Keyboard => icons::KEYBOARD,
        BluetoothDeviceKind::Controller => icons::GAME_CONTROLLER,
        BluetoothDeviceKind::Phone => icons::DEVICE_MOBILE,
        BluetoothDeviceKind::Other => icons::BLUETOOTH,
    }
}

fn paint_bluetooth_glyph(painter: &Painter, center: Pos2, glyph: &str, size: f32, color: Color32) {
    painter.text(
        center,
        Align2::CENTER_CENTER,
        glyph,
        FontId::proportional(size),
        color,
    );
}
