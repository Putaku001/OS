// A notification owns only its current bounds: it stays above app/shell layers
// without putting a desktop-sized input shield over the windows below it.
fn show_push_notification_layer<R>(
    ctx: &egui::Context,
    rect: Rect,
    contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    let area = egui::Area::new(egui::Id::new("desktop-push-notification-overlay"))
        .order(egui::Order::Tooltip)
        .fixed_pos(rect.min)
        .movable(false)
        .constrain(false)
        .interactable(true)
        .fade_in(false)
        .sense(Sense::hover());
    let layer = area.layer();
    let result = area.show(ctx, |ui| {
        ui.set_min_size(rect.size());
        ui.set_max_size(rect.size());
        ui.set_clip_rect(ctx.screen_rect());
        contents(ui)
    });
    ctx.move_to_top(layer);
    result.inner
}

// Windows stores toast payloads as UTF-8 or UTF-16, independently of the UI locale.
// Reject malformed input rather than turning it into replacement glyphs.
fn decode_notification_xml(payload: &[u8]) -> Option<String> {
    let (bytes, little_endian) = if let Some(bytes) = payload.strip_prefix(&[0xff, 0xfe]) {
        (bytes, Some(true))
    } else if let Some(bytes) = payload.strip_prefix(&[0xfe, 0xff]) {
        (bytes, Some(false))
    } else if payload.starts_with(&[b'<', 0]) {
        (payload, Some(true))
    } else if payload.starts_with(&[0, b'<']) {
        (payload, Some(false))
    } else {
        (
            payload.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(payload),
            None,
        )
    };
    if let Some(little_endian) = little_endian {
        if bytes.len() % 2 != 0 {
            return None;
        }
        let units = bytes
            .chunks_exact(2)
            .map(|pair| {
                if little_endian {
                    u16::from_le_bytes([pair[0], pair[1]])
                } else {
                    u16::from_be_bytes([pair[0], pair[1]])
                }
            })
            .collect::<Vec<_>>();
        String::from_utf16(&units).ok()
    } else {
        std::str::from_utf8(bytes).ok().map(str::to_owned)
    }
}

#[cfg(test)]
mod notification_tests {
    use super::*;

    #[test]
    fn toast_unicode_survives_utf8_and_both_utf16_encodings() {
        let xml = r#"<toast><visual><binding template="ToastGeneric"><text>スクリーンショット — canción</text><text>中文 العربية 😀</text></binding></visual></toast>"#;
        let expected = "スクリーンショット — canción - 中文 العربية 😀";
        let mut payloads = vec![xml.as_bytes().to_vec()];
        for little_endian in [true, false] {
            let mut bytes = if little_endian {
                vec![0xff, 0xfe]
            } else {
                vec![0xfe, 0xff]
            };
            for unit in xml.encode_utf16() {
                bytes.extend(if little_endian {
                    unit.to_le_bytes()
                } else {
                    unit.to_be_bytes()
                });
            }
            payloads.push(bytes);
        }
        for payload in payloads {
            let (message, target) = notification_payload(&payload, "Source.App!App").unwrap();
            assert_eq!(message, expected);
            assert_eq!(target.app_id, "Source.App!App");
        }
        assert!(decode_notification_xml(&[0xff, 0xfe, 0x00]).is_none());
        assert!(decode_notification_xml(&[0xf0, 0x28, 0x8c, 0x28]).is_none());
    }

    #[test]
    fn toast_keeps_source_and_deep_link_separate_from_body_text() {
        let xml = r#"<toast activationType="protocol" launch="ms-screensketch:edit?capture=123&amp;mode=full"><visual><binding><text>Guardar</text><text>https://irrelevant.example/</text></binding></visual></toast>"#;
        let (_, target) =
            notification_payload(xml.as_bytes(), "Microsoft.ScreenSketch!App").unwrap();
        assert_eq!(
            target.protocol_uri.as_deref(),
            Some("ms-screensketch:edit?capture=123&mode=full")
        );
        assert!(target.arguments.is_empty());
        assert_eq!(target.app_id, "Microsoft.ScreenSketch!App");
        let foreground =
            r#"<toast launch="conversation=42&amp;message=9"><text>Mensaje</text></toast>"#;
        let (_, target) = notification_payload(foreground.as_bytes(), "Chat!App").unwrap();
        assert_eq!(target.arguments, "conversation=42&message=9");
        assert_eq!(target.protocol_uri, None);
        assert!(notification_payload(b"<tile><text>Widget</text></tile>", "Widgets").is_none());
    }

    #[test]
    fn invalid_or_executable_launch_is_not_treated_as_a_protocol() {
        for value in [
            "file:///C:/run.exe",
            "javascript:alert(1)",
            "C:\\run.exe",
            "powershell:run",
            "shell:AppsFolder",
            "data:text/plain,foo",
            "https://example.com\nrun",
        ] {
            assert!(notification_protocol_uri(value).is_none(), "{value:?}");
        }
        assert_eq!(
            notification_protocol_uri("spotify:track:123").as_deref(),
            Some("spotify:track:123")
        );
    }

    #[test]
    fn real_pointer_clicks_route_body_expand_and_dismiss_independently() {
        let rect = Rect::from_min_size(pos2(30.0, 18.0), vec2(410.0, 148.0));
        let [expand, close] = push_notification_control_rects(rect);
        assert!(!expand.intersects(close));
        for (expanded, point, expected) in [
            (true, rect.center(), PushNotificationAction::Open),
            (
                true,
                expand.center(),
                PushNotificationAction::ToggleExpanded,
            ),
            (true, close.center(), PushNotificationAction::Dismiss),
            (false, rect.center(), PushNotificationAction::ToggleExpanded),
        ] {
            let ctx = egui::Context::default();
            let mut clicked = None;
            for frame in 0..3 {
                let mut input = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(600.0, 300.0))),
                    time: Some(frame as f64 / 60.0),
                    ..Default::default()
                };
                if frame > 0 {
                    input.events = vec![
                        egui::Event::PointerMoved(point),
                        egui::Event::PointerButton {
                            pos: point,
                            button: egui::PointerButton::Primary,
                            pressed: frame == 1,
                            modifiers: Default::default(),
                        },
                    ];
                }
                let _ = ctx.run(input, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let (_, action) = interact_push_notification(
                            ui,
                            egui::Id::new("test-toast"),
                            rect,
                            expanded,
                        );
                        clicked = clicked.or(action);
                    });
                });
            }
            assert_eq!(clicked, Some(expected));
        }
    }
}

fn notification_protocol_uri(uri: &str) -> Option<String> {
    if uri.len() > 16_384 || uri.chars().any(char::is_control) {
        return None;
    }
    let (scheme, _) = uri.split_once(':')?;
    if scheme.len() < 2
        || !scheme.starts_with(|ch: char| ch.is_ascii_alphabetic())
        || !scheme
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '+' | '-' | '.'))
    {
        return None;
    }
    // A toast protocol is a registered app/deep link, never a file or script command.
    if matches!(
        scheme.to_ascii_lowercase().as_str(),
        "file"
            | "javascript"
            | "data"
            | "vbscript"
            | "shell"
            | "cmd"
            | "powershell"
            | "ms-appinstaller"
            | "search-ms"
    ) {
        return None;
    }
    Some(uri.to_owned())
}

fn notification_payload(payload: &[u8], app_id: &str) -> Option<(String, NotificationTarget)> {
    let xml = decode_notification_xml(payload)?;
    let document = roxmltree::Document::parse(&xml).ok()?;
    let toast = document.root_element();
    if !toast.has_tag_name("toast") {
        return None;
    }
    let texts = toast
        .descendants()
        .filter(|node| node.has_tag_name("text"))
        .filter_map(|node| node.text())
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .take(3)
        .collect::<Vec<_>>();
    if texts.is_empty() {
        return None;
    }
    let launch = toast.attribute("launch").unwrap_or("");
    let activation_type = toast.attribute("activationType").unwrap_or("foreground");
    let target = NotificationTarget {
        app_id: app_id.to_owned(),
        arguments: if activation_type == "foreground" && !launch.contains('\0') {
            launch.to_owned()
        } else {
            String::new()
        },
        protocol_uri: if activation_type == "protocol" {
            notification_protocol_uri(launch)
        } else {
            None
        },
    };
    Some((texts.join(" - "), target))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PushNotificationAction {
    ToggleExpanded,
    Dismiss,
    Open,
}

fn push_notification_control_rects(rect: Rect) -> [Rect; 2] {
    [64.0, 26.0].map(|offset| {
        Rect::from_center_size(
            pos2(rect.right() - offset, rect.top() + 27.0),
            Vec2::splat(32.0),
        )
    })
}

fn push_notification_hit_action(rect: Rect, expanded: bool, point: Pos2) -> PushNotificationAction {
    let [expand, close] = push_notification_control_rects(rect);
    if close.contains(point) {
        PushNotificationAction::Dismiss
    } else if expand.contains(point) || !expanded {
        PushNotificationAction::ToggleExpanded
    } else {
        PushNotificationAction::Open
    }
}

fn interact_push_notification(
    ui: &mut Ui,
    id: egui::Id,
    rect: Rect,
    expanded: bool,
) -> (egui::Response, Option<PushNotificationAction>) {
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::WidgetType::Button,
            true,
            if expanded {
                "Abrir notificación"
            } else {
                "Expandir notificación"
            },
        )
    });
    let action = response.clicked().then(|| {
        response
            .interact_pointer_pos()
            .map(|point| push_notification_hit_action(rect, expanded, point))
            .unwrap_or(if expanded {
                PushNotificationAction::Open
            } else {
                PushNotificationAction::ToggleExpanded
            })
    });
    (response, action)
}

fn paint_notification_text(
    painter: &Painter,
    position: Pos2,
    text: &str,
    size: f32,
    color: Color32,
    width: f32,
    rows: usize,
) {
    let mut job = egui::text::LayoutJob::simple(
        text.to_owned(),
        FontId::proportional(size),
        color,
        width.max(1.0),
    );
    job.wrap.max_rows = rows;
    job.wrap.break_anywhere = false;
    let galley = painter.layout_job(job);
    painter.galley(position, galley, color);
}

impl DesktopApp {
    fn paint_notification_panel(
        &mut self,
        ctx: &egui::Context,
        ui: &mut Ui,
        desktop_rect: Rect,
        tray_reveal: f32,
    ) {
        let amount = ease_out_cubic(self.notification_panel_reveal);
        let content_amount =
            ease_out_cubic(((self.notification_panel_reveal - 0.12) / 0.88).clamp(0.0, 1.0));
        let rect = self.notification_panel_rect(desktop_rect, tray_reveal, amount);
        let alpha = |value: u8| ((value as f32) * content_amount * tray_reveal) as u8;
        let palette = system_surface_palette(&self.system_appearance);
        let fg = fade_system_color(palette.foreground, content_amount * tray_reveal);
        let muted = fade_system_color(palette.muted, content_amount * tray_reveal);

        ui.painter().rect_filled(
            rect,
            Rounding::same(18.0),
            fade_system_color(palette.shell, amount * tray_reveal),
        );

        let header = Rect::from_min_max(
            rect.min + vec2(14.0, 10.0),
            pos2(rect.right() - 14.0, rect.top() + 48.0),
        );
        ui.painter().text(
            pos2(header.left(), header.center().y),
            Align2::LEFT_CENTER,
            "Notificaciones",
            FontId::proportional(15.0),
            fg,
        );

        let dnd_rect = Rect::from_center_size(
            pos2(header.right() - 17.0, header.center().y),
            Vec2::splat(30.0),
        );
        let clear_rect = Rect::from_min_max(
            pos2(dnd_rect.left() - 88.0, header.top() + 4.0),
            pos2(dnd_rect.left() - 8.0, header.bottom() - 4.0),
        );
        let dnd = ui.interact(dnd_rect, ui.id().with("notifications-dnd"), Sense::click());
        let clear = ui.interact(
            clear_rect,
            ui.id().with("notifications-clear"),
            Sense::click(),
        );
        if dnd.hovered() || clear.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if dnd.clicked() {
            self.notifications_dnd = !self.notifications_dnd;
            self.last_bell = None;
        }
        if clear.clicked() && !self.notifications.is_empty() {
            self.dismissed_notification_ids.extend(
                self.notifications
                    .iter()
                    .map(|notification| notification.id),
            );
            self.notifications.clear();
            self.notification_scroll = 0.0;
            platform::clear_notifications();
        }

        ui.painter().rect_filled(
            dnd_rect,
            Rounding::same(15.0),
            if self.notifications_dnd {
                fade_system_color(palette.accent, content_amount * tray_reveal)
            } else {
                fade_system_color(palette.soft, content_amount * tray_reveal)
            },
        );
        let bell_ink = if self.notifications_dnd {
            fade_system_color(system_accent_foreground(palette.accent), content_amount * tray_reveal)
        } else { fg };
        system_icons::bell(ui.painter(), dnd_rect.center(), 21.0, bell_ink,
            !self.notifications.is_empty(), self.notifications_dnd, self.last_bell);
        ui.painter().text(
            clear_rect.center(),
            Align2::CENTER_CENTER,
            "Borrar todo",
            FontId::proportional(10.5),
            if self.notifications.is_empty() {
                muted
            } else {
                fg
            },
        );

        let list_view = Rect::from_min_max(
            pos2(rect.left() + 12.0, header.bottom() + 4.0),
            rect.right_bottom() - vec2(12.0, 12.0),
        );
        let header_height = 34.0;
        let card_height = 104.0;
        let card_gap = 12.0;
        let mut content_height: f32 = 0.0;
        let mut last_app = "";
        for notification in &self.notifications {
            if notification.app_name != last_app {
                content_height += header_height;
                last_app = &notification.app_name;
            }
            content_height += card_height + card_gap;
        }
        let max_scroll = (content_height - list_view.height()).max(0.0);
        if ctx
            .pointer_latest_pos()
            .is_some_and(|pos| list_view.contains(pos))
        {
            let scroll_y = ctx.input(|input| input.raw_scroll_delta.y);
            self.notification_scroll = (self.notification_scroll - scroll_y).clamp(0.0, max_scroll);
        } else {
            self.notification_scroll = self.notification_scroll.clamp(0.0, max_scroll);
        }

        if self.notification_access_allowed == Some(false) {
            ui.painter().text(
                list_view.center(),
                Align2::CENTER_CENTER,
                "Permite el acceso a notificaciones en Windows",
                FontId::proportional(12.0),
                muted,
            );
            return;
        }
        if self.notifications.is_empty() {
            paint_system_glyph(
                ui.painter(),
                list_view.center() - vec2(0.0, 14.0),
                "\u{E7F4}",
                24.0,
                muted,
            );
            ui.painter().text(
                list_view.center() + vec2(0.0, 15.0),
                Align2::CENTER_CENTER,
                "No hay notificaciones",
                FontId::proportional(12.0),
                muted,
            );
            return;
        }

        let painter = ui.painter().with_clip_rect(list_view);
        let mut y = list_view.top() - self.notification_scroll;
        let mut activation = None;
        let mut last_app = "";
        for notification in &self.notifications {
            if notification.app_name != last_app {
                let header_row = Rect::from_min_size(
                    pos2(list_view.left(), y),
                    vec2(list_view.width(), header_height),
                );
                if header_row.intersects(list_view) {
                    let app_icon = Rect::from_center_size(
                        pos2(header_row.left() + 14.0, header_row.center().y),
                        Vec2::splat(22.0),
                    );
                    if let Some(icon) = &notification.icon {
                        painter.image(
                            icon.id(),
                            app_icon,
                            Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
                            Color32::from_rgba_unmultiplied(255, 255, 255, alpha(255)),
                        );
                    } else {
                        painter.rect_filled(
                            app_icon,
                            Rounding::same(5.0),
                            Color32::from_rgba_unmultiplied(224, 234, 247, alpha(255)),
                        );
                        painter.text(
                            app_icon.center(),
                            Align2::CENTER_CENTER,
                            notification.app_name.chars().next().unwrap_or('?'),
                            FontId::proportional(11.0),
                            fg,
                        );
                    }
                    painter.text(
                        pos2(app_icon.right() + 10.0, header_row.center().y),
                        Align2::LEFT_CENTER,
                        truncate_text(&notification.app_name, 30),
                        FontId::proportional(12.6),
                        fg,
                    );
                }
                y += header_height;
                last_app = &notification.app_name;
            }

            let card = Rect::from_min_size(
                pos2(list_view.left(), y),
                vec2(list_view.width(), card_height),
            );
            if !card.intersects(list_view) {
                y += card_height + card_gap;
                continue;
            }
            let response = ui.interact(
                card.intersect(list_view),
                ui.id().with(("notification-open", notification.id)),
                Sense::click(),
            );
            if response.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if response.clicked() {
                activation = Some(notification.target.clone());
            }
            painter.rect_filled(
                card,
                Rounding::same(12.0),
                fade_system_color(
                    if response.hovered() {
                        palette.soft
                    } else {
                        palette.card
                    },
                    content_amount * tray_reveal,
                ),
            );
            if response.has_focus() {
                painter.rect_stroke(card, Rounding::same(12.0), Stroke::new(1.5, fg));
            }

            let time_label = notification_time_label(notification.created);
            painter.text(
                pos2(card.left() + 10.0, card.top() + 12.0),
                Align2::LEFT_CENTER,
                if time_label.is_empty() {
                    "ahora"
                } else {
                    &time_label
                },
                FontId::proportional(10.3),
                muted,
            );
            paint_system_glyph(
                &painter,
                pos2(card.left() + 58.0, card.top() + 12.0),
                "\u{E70D}",
                10.0,
                muted,
            );

            let text_left = card.left() + 12.0;
            let (title, body) = notification_message_parts(&notification.message);
            paint_notification_text(
                &painter,
                pos2(text_left, card.top() + 34.0),
                title,
                13.2,
                fg,
                card.width() - 24.0,
                1,
            );
            paint_notification_text(
                &painter,
                pos2(text_left, card.top() + 59.0),
                body,
                11.5,
                muted,
                card.width() - 24.0,
                2,
            );
            y += card_height + card_gap;
        }
        if let Some(target) = activation {
            platform::activate_notification(target);
            self.notification_panel_open = false;
        }
    }

    fn paint_push_notification_overlay(&mut self, ctx: &egui::Context, desktop_rect: Rect) {
        self.animate_push_notification(ctx, desktop_rect);
        let Some(notification) = &self.push_notification else {
            return;
        };
        let rect = push_notification_rect(
            desktop_rect,
            notification.reveal,
            notification.pill,
            notification.expanded,
        );
        show_push_notification_layer(ctx, rect, |ui| {
            self.paint_push_notification(ctx, ui, desktop_rect);
        });
    }

    fn animate_push_notification(&mut self, ctx: &egui::Context, desktop_rect: Rect) {
        let Some(notification) = self.push_notification.as_mut() else {
            return;
        };

        let dt = ctx.input(|input| input.unstable_dt).clamp(0.0, 0.04);
        let pointer = ctx.pointer_latest_pos();
        let pointer_on_current = pointer.is_some_and(|pos| {
            push_notification_rect(
                desktop_rect,
                notification.reveal,
                notification.pill,
                notification.expanded,
            )
            .expand(8.0)
            .contains(pos)
        });

        if !notification.expanded_open
            && !notification.closing
            && !pointer_on_current
            && notification.born_at.elapsed() >= Duration::from_secs(6)
        {
            notification.closing = true;
        }
        if self.notifications_dnd {
            notification.closing = true;
        }

        let circle_ready = notification.born_at.elapsed() >= Duration::from_millis(650);
        let pill_target = if notification.closing {
            if notification.expanded > 0.03 {
                1.0
            } else {
                0.0
            }
        } else if circle_ready {
            1.0
        } else {
            0.0
        };
        let expanded_target = if notification.closing {
            0.0
        } else if notification.expanded_open {
            1.0
        } else {
            0.0
        };
        let reveal_target = if notification.closing && notification.pill <= 0.03 {
            0.0
        } else {
            1.0
        };
        animate_level(&mut notification.reveal, reveal_target, dt, 7.5, 8.0);
        animate_level(&mut notification.pill, pill_target, dt, 8.0, 9.0);
        animate_level(&mut notification.expanded, expanded_target, dt, 11.0, 13.0);

        if notification.closing && notification.reveal <= 0.01 {
            self.push_notification = None;
            return;
        }
    }

    fn paint_push_notification(&mut self, ctx: &egui::Context, ui: &mut Ui, desktop_rect: Rect) {
        let Some(notification) = self.push_notification.as_mut() else {
            return;
        };
        let reveal = ease_out_cubic(notification.reveal);
        let pill = ease_out_cubic(notification.pill);
        let expanded = ease_out_cubic(notification.expanded);
        let rect = push_notification_rect(
            desktop_rect,
            notification.reveal,
            notification.pill,
            notification.expanded,
        );
        let height = rect.height();
        let alpha = |value: u8| ((value as f32) * reveal) as u8;
        let palette = system_surface_palette(&self.system_appearance);
        let content_painter = ui.painter().with_clip_rect(rect.shrink(1.5));

        ui.painter().rect_filled(
            rect,
            Rounding::same(if expanded > 0.05 { 20.0 } else { height * 0.5 }),
            fade_system_color(palette.shell, reveal),
        );

        let icon_size = egui::lerp(42.0..=52.0, expanded);
        let pill_width = 410.0_f32.min(desktop_rect.width() - 26.0);
        let pill_left = desktop_rect.center().x - pill_width * 0.5;
        let icon_center_x = egui::lerp(rect.center().x..=pill_left + 27.0, pill);
        let icon_rect = Rect::from_center_size(
            pos2(icon_center_x, rect.top() + 27.0 + expanded * 4.0),
            Vec2::splat(icon_size),
        );
        content_painter.circle_filled(
            icon_rect.center(),
            icon_size * 0.5,
            fade_system_color(palette.soft, reveal),
        );
        if let Some(icon) = &notification.icon {
            content_painter.image(
                icon.id(),
                icon_rect.shrink(7.0),
                Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
                Color32::from_rgba_unmultiplied(255, 255, 255, alpha(255)),
            );
        } else {
            content_painter.text(
                icon_rect.center(),
                Align2::CENTER_CENTER,
                notification.app_name.chars().next().unwrap_or('?'),
                FontId::proportional(16.0),
                fade_system_color(palette.foreground, reveal),
            );
        }

        if pill > 0.08 {
            let fg = fade_system_color(palette.foreground, reveal * pill);
            let muted = fade_system_color(palette.muted, reveal * pill);
            let expanded_fg = fade_system_color(palette.foreground, reveal * pill * expanded);
            let expanded_muted = fade_system_color(palette.muted, reveal * pill * expanded);
            let text_left = icon_rect.right() + 10.0;
            let [expand_rect, close_rect] = push_notification_control_rects(rect);
            let (response, action) = interact_push_notification(
                ui,
                ui.id().with(("push-notification", notification.id)),
                rect,
                notification.expanded_open,
            );
            if response.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if let Some(action) = action {
                match action {
                    PushNotificationAction::ToggleExpanded => {
                        notification.expanded_open = !notification.expanded_open
                    }
                    PushNotificationAction::Dismiss => notification.closing = true,
                    PushNotificationAction::Open => {
                        platform::activate_notification(notification.target.clone());
                        notification.closing = true;
                    }
                }
            }
            if response.has_focus() {
                content_painter.rect_stroke(
                    rect.shrink(2.0),
                    Rounding::same(if expanded > 0.05 { 18.0 } else { height * 0.5 }),
                    Stroke::new(1.5, fg),
                );
            }
            let header_text_width = (expand_rect.left() - text_left - 8.0).max(1.0);
            paint_notification_text(
                &content_painter,
                pos2(text_left, rect.top() + 12.0),
                &notification.app_name,
                12.6,
                fg,
                header_text_width,
                1,
            );
            let (title, body) = notification_message_parts(&notification.message);
            paint_notification_text(
                &content_painter,
                pos2(text_left, rect.top() + 32.0),
                title,
                10.7,
                muted,
                header_text_width,
                1,
            );

            if expanded > 0.08 {
                let content_width = rect.right() - text_left - 16.0;
                paint_notification_text(
                    &content_painter,
                    pos2(text_left, rect.top() + 65.0),
                    title,
                    13.0,
                    expanded_fg,
                    content_width,
                    1,
                );
                paint_notification_text(
                    &content_painter,
                    pos2(text_left, rect.top() + 90.0),
                    body,
                    11.4,
                    expanded_muted,
                    content_width,
                    2,
                );
                let time = notification_time_label(notification.created);
                if !time.is_empty() {
                    content_painter.text(
                        pos2(text_left, rect.bottom() - 19.0),
                        Align2::LEFT_CENTER,
                        time,
                        FontId::proportional(9.8),
                        expanded_muted,
                    );
                }
            }

            for button_rect in [expand_rect, close_rect] {
                let hovered = response
                    .hover_pos()
                    .is_some_and(|point| button_rect.contains(point));
                let button_bg = fade_system_color(
                    if hovered { palette.card } else { palette.soft },
                    reveal * pill,
                );
                content_painter.rect_filled(button_rect, Rounding::same(16.0), button_bg);
            }

            let chevron = if notification.expanded_open {
                "\u{E70E}"
            } else {
                "\u{E70D}"
            };
            paint_system_glyph(&content_painter, expand_rect.center(), chevron, 16.0, fg);
            paint_system_glyph(&content_painter, close_rect.center(), "\u{E711}", 15.0, fg);
        }
    }
}
