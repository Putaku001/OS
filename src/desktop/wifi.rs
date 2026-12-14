impl DesktopApp {
    fn paint_wifi_panel(&mut self, ui: &mut Ui, desktop_rect: Rect, tray_reveal: f32) {
        let amount = ease_out_cubic(self.wifi_panel_reveal) * tray_reveal;
        let content_amount =
            ease_out_cubic(((self.wifi_panel_reveal - 0.10) / 0.90).clamp(0.0, 1.0)) * tray_reveal;
        let detail_q = ease_out_cubic(self.wifi_detail_reveal);
        let rect = self.wifi_panel_rect(desktop_rect, tray_reveal, self.wifi_panel_reveal);
        let palette = system_surface_palette(&self.system_appearance);
        let fg = fade_system_color(palette.foreground, content_amount);
        let muted = fade_system_color(palette.muted, content_amount);
        let filter = fade_system_color(palette.shell, amount);
        let tile = fade_system_color(palette.card, content_amount);
        let tile_soft = fade_system_color(palette.soft, content_amount);

        ui.painter().rect_filled(rect, Rounding::same(22.0), filter);
        ui.painter().rect_stroke(
            rect,
            Rounding::same(22.0),
            Stroke::new(1.0, fade_system_color(palette.border, amount)),
        );
        let painter = ui.painter().with_clip_rect(rect.shrink(1.5));
        let inner = rect.shrink2(vec2(14.0, 13.0));

        let selected_network = self
            .wifi_detail_ssid
            .as_ref()
            .and_then(|ssid| {
                self.wifi_networks
                    .iter()
                    .find(|network| &network.ssid == ssid)
            })
            .cloned()
            .or_else(|| {
                self.wifi_networks
                    .iter()
                    .find(|network| network.connected)
                    .cloned()
            });

        let detail_visible = self.wifi_detail_ssid.is_some() || detail_q > 0.05;
        let title = selected_network
            .as_ref()
            .map(|network| network.ssid.as_str())
            .unwrap_or(if self.radio_busy(0) {
                "Wi-Fi"
            } else if self.quick_toggles[0] {
                "Wi-Fi activado"
            } else {
                "Wi-Fi desactivado"
            });
        let connected_subtitle = selected_network
            .as_ref()
            .filter(|_| !self.radio_busy(0))
            .map(|network| {
                if network.connected && matches!(self.wifi_icon, system_icons::Wifi::NoInternet(_))
                {
                    format!("Sin Internet · {}%", network.signal)
                } else if network.connected {
                    format!("Conectado · {}%", network.signal)
                } else {
                    format!("Disponible - {}%", network.signal)
                }
            })
            .unwrap_or_else(|| {
                if self.radio_busy(0) {
                    self.radio_caption(0)
                } else if !self.quick_toggles[0] {
                    "Toca para activar"
                } else if self.wifi_connected {
                    "Conectado"
                } else {
                    "Sin conexión"
                }
                .to_owned()
            });
        let list_header = Rect::from_min_size(inner.min, vec2(inner.width(), 32.0));
        let list_hero = Rect::from_min_size(
            pos2(inner.left(), list_header.bottom() + 8.0),
            vec2(inner.width(), 76.0),
        );

        if detail_visible {
            let detail_rect = lerp_rect(
                list_hero,
                Rect::from_min_max(inner.min, inner.right_bottom()),
                detail_q,
            );
            painter.rect_filled(detail_rect, Rounding::same(18.0), tile_soft);
            let detail_content =
                ease_out_cubic(((self.wifi_detail_reveal - 0.22) / 0.78).clamp(0.0, 1.0));
            let d_fg = fade_system_color(palette.foreground, content_amount * detail_content);
            let d_muted = fade_system_color(palette.muted, content_amount * detail_content);
            let d_tile = fade_system_color(palette.card, content_amount * detail_content);
            let detail_painter = painter.with_clip_rect(detail_rect.shrink(2.0));

            let back_rect = Rect::from_center_size(
                pos2(detail_rect.left() + 26.0, detail_rect.top() + 26.0),
                Vec2::splat(32.0),
            );
            let back = ui.interact(back_rect, ui.id().with("wifi-detail-back"), Sense::click());
            if back.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if back.clicked() {
                self.wifi_detail_ssid = None;
            }
            paint_arrow_left(&detail_painter, back_rect.center(), d_fg);

            if let Some(network) = selected_network {
                let network_top = detail_rect.top() + 40.0;
                let icon_rect = Rect::from_center_size(
                    pos2(detail_rect.left() + 66.0, network_top + 34.0),
                    Vec2::splat(58.0),
                );
                detail_painter.rect_filled(icon_rect, Rounding::same(16.0), d_tile);
                system_icons::Wifi::signal(network.signal).draw(
                    &detail_painter,
                    icon_rect.center(),
                    28.0,
                    d_fg,
                    false,
                );

                let text_left = icon_rect.right() + 18.0;
                paint_connectivity_label(
                    &detail_painter,
                    pos2(text_left, network_top + 19.0),
                    detail_rect.right() - text_left - 12.0,
                    &network.ssid,
                    17.0,
                    d_fg,
                );
                detail_painter.text(
                    pos2(text_left, network_top + 44.0),
                    Align2::LEFT_CENTER,
                    if network.connected {
                        "Conectado ahora"
                    } else {
                        "Disponible"
                    },
                    FontId::proportional(11.8),
                    d_muted,
                );
                paint_wifi_strength_bars(
                    &detail_painter,
                    pos2(text_left, network_top + 68.0),
                    network.signal,
                    d_fg,
                );

                let info_top = network_top + 86.0;
                let info_lines = [
                    ("Seguridad", network.security.clone()),
                    ("Señal", format!("{}%", network.signal)),
                ];
                let action = Rect::from_min_size(
                    pos2(detail_rect.left() + 16.0, detail_rect.bottom() - 48.0),
                    vec2(detail_rect.width() - 32.0, 34.0),
                );
                let step = ((action.top() - info_top - 6.0) / 2.0).clamp(20.0, 42.0);
                let busy = self.radio_busy(0);
                if self.wifi_detail_ssid.is_some() && detail_q > 0.9 && !busy {
                    let response = ui
                        .interact(
                            action,
                            ui.id()
                                .with(("wifi-action", &network.ssid, network.connected)),
                            Sense::click(),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    if response.clicked() {
                        self.use_network(ui.ctx(), &network);
                    }
                }
                let alpha = content_amount * detail_content;
                detail_painter.rect_filled(
                    action,
                    Rounding::same(12.0),
                    fade_system_color(palette.accent, alpha),
                );
                detail_painter.text(
                    action.center(),
                    Align2::CENTER_CENTER,
                    if busy {
                        self.radio_caption(0)
                    } else {
                        network.action_label()
                    },
                    FontId::proportional(12.5),
                    fade_system_color(system_accent_foreground(palette.accent), alpha),
                );
                for (index, (label, value)) in info_lines.into_iter().enumerate() {
                    let row = Rect::from_min_size(
                        pos2(detail_rect.left() + 16.0, info_top + index as f32 * step),
                        vec2(detail_rect.width() - 32.0, step - 4.0),
                    );
                    detail_painter.rect_filled(row, Rounding::same(10.0), d_tile);
                    detail_painter.text(
                        pos2(row.left() + 12.0, row.center().y),
                        Align2::LEFT_CENTER,
                        label,
                        FontId::proportional(10.5),
                        d_muted,
                    );
                    detail_painter.text(
                        pos2(row.right() - 12.0, row.center().y),
                        Align2::RIGHT_CENTER,
                        value,
                        FontId::proportional(11.5),
                        d_fg,
                    );
                }
            }
            return;
        }

        painter.text(
            pos2(list_header.left() + 4.0, list_header.center().y),
            Align2::LEFT_CENTER,
            self.radio_caption(0),
            FontId::proportional(18.0),
            fg,
        );
        self.radio_switch(
            ui,
            &painter,
            list_header.right_center() - vec2(61.0, 0.0),
            0,
            content_amount,
        );
        let settings_rect = Rect::from_center_size(
            pos2(list_header.right() - 17.0, list_header.center().y),
            Vec2::splat(30.0),
        );
        let settings = ui.interact(
            settings_rect,
            ui.id().with("wifi-panel-settings"),
            Sense::click(),
        );
        if settings.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            painter.circle_filled(settings_rect.center(), 14.0, tile);
        }
        if settings.clicked() {
            platform::open_wifi_settings();
        }
        paint_phosphor_glyph(
            &painter,
            settings_rect.center(),
            egui_phosphor::regular::GEAR_SIX,
            15.0,
            fg,
        );

        let hero = list_hero;
        painter.rect_filled(hero, Rounding::same(18.0), tile_soft);
        let hero_response = ui.interact(hero, ui.id().with("wifi-connected-card"), Sense::click());
        if hero_response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if hero_response.clicked() && !self.radio_busy(0) {
            if let Some(network) = &selected_network {
                self.wifi_detail_ssid = Some(network.ssid.clone());
            } else if !self.quick_toggles[0] {
                self.toggle_radio(ui.ctx(), 0);
            } else {
                platform::open_wifi_flyout();
            }
        }
        let hero_icon =
            Rect::from_center_size(pos2(hero.left() + 48.0, hero.center().y), Vec2::splat(54.0));
        painter.rect_filled(hero_icon, Rounding::same(16.0), tile);
        self.wifi_symbol()
            .draw(&painter, hero_icon.center(), 28.0, fg, true);
        paint_connectivity_label(
            &painter,
            pos2(hero.left() + 88.0, hero.center().y - 10.0),
            (hero.width() - 126.0).max(0.0),
            title,
            16.5,
            fg,
        );
        painter.text(
            pos2(hero.left() + 88.0, hero.center().y + 14.0),
            Align2::LEFT_CENTER,
            connected_subtitle,
            FontId::proportional(11.2),
            muted,
        );
        if let Some(network) = &selected_network {
            paint_wifi_strength_bars(
                &painter,
                pos2(hero.right() - 30.0, hero.center().y + 17.0),
                network.signal,
                fg,
            );
        }

        let list = Rect::from_min_max(
            pos2(inner.left(), (hero.bottom() + 30.0).min(inner.bottom())),
            inner.right_bottom(),
        );
        painter.text(
            pos2(inner.left() + 2.0, hero.bottom() + 18.0),
            Align2::LEFT_CENTER,
            "Redes disponibles",
            FontId::proportional(11.2),
            muted,
        );
        let available_networks: Vec<_> = self
            .wifi_networks
            .iter()
            .filter(|network| !network.connected)
            .cloned()
            .collect();
        let row_height = 44.0;
        let row_step = row_height + 7.0;
        let content_height = connectivity_list_content_height(available_networks.len());
        let max_scroll = (content_height - list.height()).max(0.0);
        self.wifi_scroll = self.wifi_scroll.clamp(0.0, max_scroll);
        if ui.rect_contains_pointer(list) {
            let scroll_y = ui.input(|input| input.smooth_scroll_delta.y);
            self.wifi_scroll = (self.wifi_scroll - scroll_y).clamp(0.0, max_scroll);
        }

        let list_painter = painter.with_clip_rect(painter.clip_rect().intersect(list));
        if available_networks.is_empty() {
            self.paint_empty_connections(&list_painter, list, 0, muted);
            return;
        }

        let row_width = list.width() - if max_scroll > 0.0 { 12.0 } else { 0.0 };
        for (index, network) in available_networks.into_iter().enumerate() {
            let row = Rect::from_min_size(
                pos2(
                    list.left(),
                    list.top() + index as f32 * row_step - self.wifi_scroll,
                ),
                vec2(row_width, row_height),
            );
            if row.bottom() < list.top() || row.top() > list.bottom() {
                continue;
            }
            let response = ui.interact(
                row.intersect(list),
                ui.id().with(("wifi-network-row", &network.ssid)),
                Sense::click(),
            );
            if response.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if response.clicked() {
                self.wifi_detail_ssid = Some(network.ssid.clone());
            }

            let fill = if network.connected { tile_soft } else { tile };
            list_painter.rect_filled(row, Rounding::same(14.0), fill);
            let icon_box =
                Rect::from_center_size(pos2(row.left() + 30.0, row.center().y), Vec2::splat(36.0));
            list_painter.rect_filled(icon_box, Rounding::same(9.0), tile_soft);
            system_icons::Wifi::signal(network.signal).draw(
                &list_painter,
                icon_box.center(),
                22.0,
                fg,
                false,
            );
            paint_connectivity_label(
                &list_painter,
                pos2(row.left() + 58.0, row.center().y - 8.0),
                (row.width() - 96.0).max(0.0),
                &network.ssid,
                13.2,
                fg,
            );
            list_painter.text(
                pos2(row.left() + 58.0, row.center().y + 11.0),
                Align2::LEFT_CENTER,
                if network.connected {
                    "Conectado".to_owned()
                } else {
                    network.security.clone()
                },
                FontId::proportional(10.2),
                muted,
            );
            paint_wifi_strength_bars(
                &list_painter,
                pos2(row.right() - 24.0, row.center().y + 8.0),
                network.signal,
                if network.connected { fg } else { muted },
            );
        }
        paint_vertical_list_scrollbar(
            ui,
            ui.id().with("wifi-panel-scrollbar"),
            list,
            content_height,
            &mut self.wifi_scroll,
            muted,
        );
    }
}

fn connectivity_list_content_height(count: usize) -> f32 {
    // The last row has no trailing gutter; this keeps its bottom aligned when
    // scrolling to the end instead of leaving an extra partial-card step.
    if count == 0 {
        0.0
    } else {
        count as f32 * 51.0 - 7.0
    }
}

fn paint_connectivity_label(
    painter: &Painter,
    center_left: Pos2,
    width: f32,
    text: &str,
    size: f32,
    color: Color32,
) {
    if width <= 0.0 {
        return;
    }
    let mut job =
        egui::text::LayoutJob::simple(text.to_owned(), FontId::proportional(size), color, width);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('…');
    let galley = painter.layout_job(job);
    painter.galley(
        center_left - vec2(0.0, galley.size().y * 0.5),
        galley,
        color,
    );
}

#[cfg(test)]
mod connectivity_panel_tests {
    use super::*;

    #[test]
    fn compact_lists_end_on_the_last_card_without_a_trailing_scroll_gutter() {
        // The normal 318px panel leaves 146px after its header and hero, so
        // three readable 44px rows fit both before and after scrolling.
        let viewport_height = 318.0 - 26.0 - 32.0 - 8.0 - 76.0 - 30.0;
        assert_eq!(connectivity_list_content_height(0), 0.0);
        assert_eq!(connectivity_list_content_height(3), viewport_height);
        for count in 3..=12 {
            let content_height = connectivity_list_content_height(count);
            let bottom_scroll = content_height - viewport_height;
            let last_top = (count - 1) as f32 * 51.0 - bottom_scroll;
            assert_eq!(last_top + 44.0, viewport_height);
            assert_eq!(bottom_scroll % 51.0, 0.0);
        }
    }

    #[test]
    fn device_names_keep_a_single_line_inside_the_space_before_row_actions() {
        let ctx = egui::Context::default();
        let width = 90.0;
        let output = ctx.run(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(280.0, 100.0))),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    paint_connectivity_label(
                        ui.painter(),
                        pos2(20.0, 30.0),
                        width,
                        "Enumerador de Bluetooth LE WWWWW — dispositivo inalámbrico",
                        12.5,
                        Color32::WHITE,
                    );
                });
            },
        );
        let text = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                Shape::Text(text) => Some(text),
                _ => None,
            })
            .expect("device label was painted");
        assert_eq!(text.galley.rows.len(), 1);
        assert!(text.galley.size().x <= width + 0.5);
        assert!(text.galley.elided);
    }
}
