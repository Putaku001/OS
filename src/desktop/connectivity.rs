use super::*;
use radios::Kind;
use system_icons::{Bluetooth, Wifi};

const WIFI: usize = 0;
const BT: usize = 1;
const POWER_TRANSITION: Duration = Duration::from_millis(180);

#[derive(Default)]
pub(super) struct Connectivity {
    #[cfg(debug_assertions)]
    pub(super) review: bool,
    power: Worker,
    queries: [Worker; 2],
    refresh_pending: [bool; 2],
    pending: [Option<Pending>; 2],
    transition_started: Option<Instant>,
    pulse: [Option<Instant>; 2],
    list_error: [Option<String>; 2],
    notice: Option<(Instant, String)>,
    last_panel: Option<usize>,
    tray_open: bool,
    initialized: bool,
}

struct Pending {
    result: Receiver<Result<bool, String>>,
    action: Action,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Action {
    Power(bool),
    Connect,
    Disconnect,
    Pair,
}

impl Connectivity {
    fn action(&self, index: usize) -> Option<Action> {
        self.pending[index].as_ref().map(|p| p.action)
    }

    fn take_result(&mut self, index: usize) -> Option<Result<bool, String>> {
        let result = match self.pending[index].as_ref()?.result.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err("Windows no respondió.".into()),
        };
        if result.is_err() && matches!(self.action(index), Some(Action::Power(_))) {
            self.transition_started = Some(Instant::now());
        }
        self.pending[index] = None;
        if result != Ok(true) {
            self.pulse[index] = None;
        }
        Some(result)
    }

    fn begin(&mut self, index: usize, action: Action, result: Receiver<Result<bool, String>>) {
        if matches!(action, Action::Power(_)) {
            self.transition_started = Some(Instant::now());
        }
        self.pulse[index] = (action == Action::Power(true)).then(Instant::now);
        self.notice = None;
        self.pending[index] = Some(Pending { action, result });
    }

    // Keep the frame budget for the switch animation, never for the entire
    // driver/permission wait (which can last seconds).
    pub(super) fn power_transition_active(&self) -> bool {
        self.transition_started
            .is_some_and(|start| start.elapsed() < POWER_TRANSITION)
    }

    fn visual_target(&self, index: usize, confirmed: bool) -> bool {
        match self.action(index) {
            Some(Action::Power(target)) => target,
            _ => confirmed,
        }
    }

    fn animating(&self, index: usize) -> bool {
        match self.action(index) {
            Some(Action::Power(false)) => false,
            Some(_) => true,
            None => {
                self.pulse[index].is_some_and(|start| start.elapsed() < Duration::from_millis(720))
            }
        }
    }
}

fn read_wifi(show_list: bool, confirmed: Option<bool>) -> WifiStatus {
    let enabled = confirmed.or_else(|| radios::read(Kind::Wifi));
    let icon = if enabled == Some(false) {
        None
    } else {
        platform::wifi_icon()
    };
    let networks = (show_list && enabled != Some(false)).then(wlan::list);
    WifiStatus {
        enabled,
        icon,
        networks,
    }
}

fn read_bluetooth(
    show_list: bool,
    tray_visible: bool,
    confirmed: Option<bool>,
) -> BluetoothPollData {
    let enabled = confirmed.or_else(|| radios::read(Kind::Bluetooth));
    let devices =
        (enabled == Some(true) && (show_list || tray_visible)).then(|| bt_devices::list(show_list));
    BluetoothPollData { enabled, devices }
}

fn wifi_state(status: &WifiStatus) -> Wifi {
    if status.enabled == Some(false) {
        return Wifi::Off;
    }
    let current = status
        .networks
        .as_ref()
        .and_then(|r| r.as_ref().ok())
        .and_then(|rows| rows.iter().find(|n| n.connected));
    match (status.icon, current) {
        (Some(icon @ Wifi::NoInternet(_)), _) => icon,
        (_, Some(network)) => Wifi::signal(network.signal),
        (Some(icon), _) => icon,
        _ if status.enabled == Some(true) => Wifi::Disconnected,
        _ => Wifi::Off,
    }
}

// A power request must not wait behind a Bluetooth discovery scan. Keep
// three independent queues alive, with all Windows initialization off-frame.
struct Worker(mpsc::Sender<Box<dyn FnOnce() + Send>>);

impl Default for Worker {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel::<Box<dyn FnOnce() + Send>>();
        thread::spawn(move || {
            #[cfg(windows)]
            let _runtime = radios::Runtime::worker();
            for task in rx {
                task();
            }
        });
        Self(tx)
    }
}

impl Worker {
    fn submit<T: Send + 'static>(
        &self,
        ctx: &egui::Context,
        run: impl FnOnce() -> T + Send + 'static,
    ) -> Receiver<T> {
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        let _ = self.0.send(Box::new(move || {
            if tx.send(run()).is_ok() {
                ctx.request_repaint();
            }
        }));
        rx
    }
}

impl DesktopApp {
    // Used only by the isolated desktop interaction check. Exercise the real
    // power queue and rendering path without touching either physical radio.
    #[cfg(debug_assertions)]
    pub(super) fn review_delayed_switches(&mut self, ctx: &egui::Context) {
        assert!(self.connectivity.review);
        for index in [WIFI, BT] {
            let result = self.connectivity.power.submit(ctx, || {
                thread::sleep(Duration::from_secs(1));
                Ok(false)
            });
            self.start_radio_action(index, Action::Power(false), result);
        }
    }

    fn invalidate_connectivity_poll(&mut self, index: usize) {
        if index == WIFI {
            self.wifi_refresh_rx = None;
        } else {
            self.bluetooth_refresh_rx = None;
        }
    }

    fn start_radio_action(
        &mut self,
        index: usize,
        action: Action,
        result: Receiver<Result<bool, String>>,
    ) {
        self.invalidate_connectivity_poll(index);
        self.connectivity.begin(index, action, result);
    }

    pub(super) fn toggle_radio(&mut self, ctx: &egui::Context, index: usize) {
        #[cfg(debug_assertions)]
        if self.connectivity.review {
            return;
        }
        if self.connectivity.pending[index].is_some() {
            return;
        }
        let kind = if index == WIFI {
            Kind::Wifi
        } else {
            Kind::Bluetooth
        };
        let target = !self.quick_toggles[index];
        let result = self.connectivity.power.submit(ctx, move || {
            radios::change(kind, target).map_err(String::from)
        });
        self.start_radio_action(index, Action::Power(target), result);
        ctx.request_repaint();
    }

    pub(super) fn use_network(&mut self, ctx: &egui::Context, network: &WifiNetworkData) {
        #[cfg(debug_assertions)]
        if self.connectivity.review {
            return;
        }
        if self.radio_busy(WIFI) || !self.quick_toggles[WIFI] {
            return;
        }
        if !network.connected && !network.saved {
            platform::open_wifi_flyout();
            return;
        }
        let ssid = network.ssid.clone();
        let action = if network.connected {
            Action::Disconnect
        } else {
            Action::Connect
        };
        let result = self.connectivity.queries[WIFI].submit(ctx, move || {
            let result = if action == Action::Disconnect {
                wlan::disconnect(&ssid)
            } else {
                wlan::connect(&ssid)
            };
            result.map(|()| true)
        });
        self.start_radio_action(WIFI, action, result);
    }

    pub(super) fn use_bluetooth_device(
        &mut self,
        ctx: &egui::Context,
        device: &BluetoothDeviceData,
    ) {
        #[cfg(debug_assertions)]
        if self.connectivity.review {
            return;
        }
        if self.radio_busy(BT) || !self.quick_toggles[BT] {
            return;
        }
        if device.paired || device.connected {
            platform::open_bluetooth_settings();
            return;
        }
        let id = device.id.clone();
        let result =
            self.connectivity.queries[BT].submit(ctx, move || bt_devices::pair(&id).map(|()| true));
        self.start_radio_action(BT, Action::Pair, result);
    }

    fn radio_state(&mut self, index: usize, on: bool) {
        self.quick_toggles[index] = on;
        if on {
            return;
        }
        self.connectivity.pulse[index] = None;
        self.connectivity.list_error[index] = None;
        if index == WIFI {
            self.wifi_connected = false;
            self.wifi_icon = Wifi::Off;
            self.wifi_networks.clear();
            self.wifi_detail_ssid = None;
            self.wifi_scroll = 0.0;
        } else {
            self.bluetooth_changed = None;
            self.bluetooth_devices.clear();
            self.bluetooth_scroll = 0.0;
        }
    }

    fn receive_wifi(&mut self, status: WifiStatus) {
        let icon = wifi_state(&status);
        self.radio_state(WIFI, icon != Wifi::Off);
        self.wifi_icon = icon;
        self.wifi_connected = icon.connected();
        if let Some(result) = status.networks {
            self.connectivity.list_error[WIFI] = result.as_ref().err().cloned();
            self.wifi_networks = result.unwrap_or_default();
            if self.wifi_detail_ssid.as_ref().is_some_and(|ssid| {
                !self
                    .wifi_networks
                    .iter()
                    .any(|network| network.ssid == *ssid)
            }) {
                self.wifi_detail_ssid = None;
            }
        }
    }

    fn receive_bluetooth(&mut self, status: BluetoothPollData) {
        let was_on = self.quick_toggles[BT];
        self.radio_state(BT, status.enabled.unwrap_or(false));
        if let Some(result) = status.devices {
            self.connectivity.list_error[BT] = result.as_ref().err().cloned();
            let devices = result.unwrap_or_default();
            if was_on
                && devices.iter().any(|new| {
                    new.connected
                        && !self
                            .bluetooth_devices
                            .iter()
                            .any(|old| old.connected && old.id == new.id)
                })
            {
                let motion = if self.bluetooth_devices.iter().any(|d| d.connected) {
                    Bluetooth::Switching
                } else {
                    Bluetooth::Connecting
                };
                self.bluetooth_changed = Some((Instant::now(), motion));
            }
            self.bluetooth_devices = devices;
        }
    }

    pub(super) fn update_connectivity(&mut self, ctx: &egui::Context, polling: bool) {
        #[cfg(debug_assertions)]
        if self.connectivity.review {
            for index in [WIFI, BT] {
                if let Some(Ok(on)) = self.connectivity.take_result(index) {
                    self.radio_state(index, on);
                }
            }
            return;
        }
        let panel = if self.wifi_panel_open {
            Some(WIFI)
        } else if self.bluetooth_panel_open {
            Some(BT)
        } else if self.tray_menu_open && self.submenu_alternate_layout {
            self.detailed_connectivity_expanded
        } else {
            None
        };
        let opening = self.tray_menu_open && !self.connectivity.tray_open;
        let initial = !self.connectivity.initialized;
        self.connectivity.initialized = true;
        self.connectivity.tray_open = self.tray_menu_open;
        let previous_panel = self.connectivity.last_panel;
        self.connectivity.last_panel = panel;
        // Merge requests while a scan is running. Reopening a panel must not
        // leave a backlog of discarded discovery jobs ahead of the next click.
        let mut refresh = std::mem::take(&mut self.connectivity.refresh_pending);
        if initial || opening {
            refresh.fill(true);
        }
        if let Some(index) = panel.filter(|_| panel != previous_panel) {
            refresh[index] = true;
        }
        let mut confirmed = [None; 2];
        for (index, refresh) in refresh.iter_mut().enumerate() {
            let action = self.connectivity.action(index);
            if let Some(outcome) = self.connectivity.take_result(index) {
                *refresh = true;
                match outcome {
                    Ok(on) => {
                        self.radio_state(index, on);
                        if matches!(action, Some(Action::Power(_))) {
                            // change() already waited for the actual hardware state.
                            // Only fetch connection details when powered on.
                            confirmed[index] = Some(on);
                            *refresh = on;
                            if index == WIFI {
                                self.last_wifi_refresh = Instant::now();
                            } else {
                                self.last_bluetooth_refresh = Instant::now();
                            }
                        }
                        if index == WIFI
                            && on
                            && (action == Some(Action::Power(true))
                                || action == Some(Action::Disconnect))
                        {
                            self.wifi_icon = Wifi::Disconnected;
                            self.wifi_connected = false;
                        }
                        if index == WIFI {
                            self.wifi_detail_ssid = None;
                        }
                    }
                    Err(message) => {
                        let name = if index == WIFI { "Wi-Fi" } else { "Bluetooth" };
                        self.connectivity.notice =
                            Some((Instant::now(), format!("{name} · {message}")));
                    }
                }
            }
        }

        if let Some(result) = self.wifi_refresh_rx.as_ref().map(Receiver::try_recv) {
            if !matches!(result, Err(TryRecvError::Empty)) {
                self.wifi_refresh_rx = None;
                if let Ok(status) = result {
                    self.receive_wifi(status);
                }
            }
        }
        if let Some(result) = self.bluetooth_refresh_rx.as_ref().map(Receiver::try_recv) {
            if !matches!(result, Err(TryRecvError::Empty)) {
                self.bluetooth_refresh_rx = None;
                if let Ok(status) = result {
                    self.receive_bluetooth(status);
                }
            }
        }
        self.connectivity.refresh_pending = [
            refresh[WIFI] && self.wifi_refresh_rx.is_some(),
            refresh[BT] && self.bluetooth_refresh_rx.is_some(),
        ];
        if !self.radio_busy(WIFI)
            && self.wifi_refresh_rx.is_none()
            && (refresh[WIFI]
                || polling && self.last_wifi_refresh.elapsed() >= Duration::from_secs(5))
        {
            self.last_wifi_refresh = Instant::now();
            self.wifi_refresh_rx = Some(
                self.connectivity.queries[WIFI]
                    .submit(ctx, move || read_wifi(panel == Some(WIFI), confirmed[WIFI])),
            );
        }
        let bt_interval = if panel == Some(BT) || self.tray_menu_open {
            5
        } else {
            20
        };
        if !self.radio_busy(BT)
            && self.bluetooth_refresh_rx.is_none()
            && (refresh[BT]
                || polling
                    && self.last_bluetooth_refresh.elapsed() >= Duration::from_secs(bt_interval))
        {
            self.last_bluetooth_refresh = Instant::now();
            let tray_visible = self.tray_menu_open;
            self.bluetooth_refresh_rx =
                Some(self.connectivity.queries[BT].submit(ctx, move || {
                    read_bluetooth(panel == Some(BT), tray_visible, confirmed[BT])
                }));
        }
    }

    pub(super) fn radio_busy(&self, index: usize) -> bool {
        self.connectivity.pending[index].is_some()
    }

    pub(super) fn radio_target(&self, index: usize) -> bool {
        self.connectivity
            .visual_target(index, self.quick_toggles[index])
    }

    pub(super) fn wifi_symbol(&self) -> Wifi {
        if !self.radio_target(WIFI) {
            Wifi::Off
        } else if self.connectivity.animating(WIFI) {
            if self.wifi_connected {
                Wifi::Switching
            } else {
                Wifi::Connecting
            }
        } else {
            self.wifi_icon
        }
    }

    pub(super) fn bluetooth_icon(&self) -> Bluetooth {
        if !self.radio_target(BT) {
            Bluetooth::Off
        } else if self.connectivity.animating(BT) {
            Bluetooth::Switching
        } else if let Some((_, motion)) = self
            .bluetooth_changed
            .filter(|(t, _)| t.elapsed() < Duration::from_millis(1050))
        {
            motion
        } else if self.bluetooth_refresh_rx.is_some()
            && (self.bluetooth_panel_open || self.detailed_connectivity_expanded == Some(BT))
        {
            Bluetooth::Scanning
        } else if self.connectivity.list_error[BT].is_some() {
            Bluetooth::Error
        } else if self.bluetooth_devices.iter().any(|d| d.connected) {
            Bluetooth::Connected
        } else {
            Bluetooth::Idle
        }
    }

    pub(super) fn radio_caption(&self, index: usize) -> &'static str {
        match self.connectivity.action(index) {
            Some(Action::Power(true)) => "Activando…",
            Some(Action::Power(false)) => "Desactivando…",
            Some(Action::Connect) => "Conectando…",
            Some(Action::Disconnect) => "Desconectando…",
            Some(Action::Pair) => "Vinculando…",
            None if index == WIFI => "Wi-Fi",
            None => "Bluetooth",
        }
    }

    pub(super) fn paint_empty_connections(
        &self,
        painter: &Painter,
        rect: Rect,
        index: usize,
        ink: Color32,
    ) {
        let text = if index == WIFI && !self.wifi_networks.is_empty() {
            "No hay otras redes disponibles"
        } else {
            self.empty_connections(index)
        };
        let mut job = egui::text::LayoutJob::simple(
            text.into(),
            FontId::proportional(12.),
            ink,
            (rect.width() - 20.).max(1.),
        );
        job.halign = egui::Align::Center;
        let galley = painter.layout_job(job);
        painter.galley(rect.center() - vec2(0., galley.size().y * 0.5), galley, ink);
    }

    fn empty_connections(&self, index: usize) -> &str {
        if self.radio_busy(index) {
            return self.radio_caption(index);
        }
        if let Some(message) = &self.connectivity.list_error[index] {
            return message;
        }
        if !self.quick_toggles[index] {
            return if index == WIFI {
                "Wi-Fi desactivado"
            } else {
                "Bluetooth desactivado"
            };
        }
        if index == BT {
            if self.bluetooth_refresh_rx.is_some() {
                "Buscando dispositivos…"
            } else {
                "No se encontraron dispositivos"
            }
        } else if self.wifi_refresh_rx.is_some() {
            "Buscando redes Wi-Fi…"
        } else {
            "No se encontraron redes"
        }
    }

    pub(super) fn paint_connectivity_notice(&mut self, ctx: &egui::Context, screen: Rect) {
        let Some((start, text)) = &self.connectivity.notice else {
            return;
        };
        let elapsed = start.elapsed().as_secs_f32();
        if elapsed >= 5.0 {
            self.connectivity.notice = None;
            return;
        }
        let palette = system_surface_palette(&self.system_appearance);
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Tooltip,
            egui::Id::new("connectivity-notice"),
        ));
        let alpha = ((5.0 - elapsed) * 4.0).min(1.0);
        let galley = painter.layout(
            text.clone(),
            FontId::proportional(13.0),
            fade_system_color(palette.foreground, alpha),
            (screen.width() - 56.).clamp(120., 385.),
        );
        let size = galley.size() + vec2(32., 22.);
        let rect = Rect::from_center_size(screen.center_top() + vec2(0., 18. + size.y * 0.5), size);
        painter.rect_filled(
            rect,
            16.,
            fade_system_color(palette.shell.to_opaque(), alpha),
        );
        painter.rect_stroke(
            rect,
            16.,
            Stroke::new(1., fade_system_color(palette.border, alpha)),
        );
        painter.galley(rect.min + vec2(16., 11.), galley, palette.foreground);
        ctx.request_repaint_after(Duration::from_millis(if elapsed > 4.7 { 16 } else { 200 }));
    }

    pub(super) fn radio_switch(
        &mut self,
        ui: &Ui,
        painter: &Painter,
        center: Pos2,
        index: usize,
        amount: f32,
    ) {
        let palette = system_surface_palette(&self.system_appearance);
        let rect = Rect::from_center_size(center, vec2(36., 20.));
        let response = ui.interact(
            rect.expand(4.),
            ui.id().with(("radio-switch", index)),
            Sense::click(),
        );
        if response.clicked() {
            self.toggle_radio(ui.ctx(), index);
        }
        let response = self.radio_hint(response, index);
        let level = self.radio_level(painter, index);
        let background = mix_system_color(palette.muted.to_opaque(), palette.accent, level);
        let hover = if response.hovered() { 0.08 } else { 0.0 };
        painter.rect_filled(
            rect,
            10.,
            fade_system_color(background, amount * (0.50 + 0.5 * level + hover).min(1.0)),
        );
        let ink = mix_system_color(
            Color32::WHITE,
            system_accent_foreground(palette.accent),
            level,
        );
        painter.circle_filled(
            pos2(rect.left() + 10. + 16. * level, center.y),
            7.5,
            fade_system_color(ink, amount),
        );
    }

    fn radio_level(&self, painter: &Painter, index: usize) -> f32 {
        let active = u8::from(self.radio_target(index)) as f32;
        if !system_icons::moving(painter) {
            return active;
        }
        painter.ctx().animate_value_with_time(
            egui::Id::new(("radio-power", index)),
            active,
            POWER_TRANSITION.as_secs_f32(),
        )
    }

    fn radio_hint(&self, response: egui::Response, index: usize) -> egui::Response {
        if self.radio_busy(index) {
            return response
                .on_hover_cursor(egui::CursorIcon::Progress)
                .on_hover_text(self.radio_caption(index));
        }
        let verb = if self.quick_toggles[index] {
            "Desactivar"
        } else {
            "Activar"
        };
        response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(format!("{verb} {}", self.radio_caption(index)))
    }

    // The main target controls the radio. Only the chevron navigates to a list.
    pub(super) fn radio_tile(
        &mut self,
        ui: &Ui,
        painter: &Painter,
        rect: Rect,
        index: usize,
        amount: f32,
        detailed: bool,
    ) {
        let arrow = radio_arrow(rect, detailed);
        let (power, expand) = radio_targets(ui, rect, index, detailed);
        if expand.clicked() {
            self.wifi_detail_ssid = None;
            if index == WIFI {
                self.wifi_scroll = 0.0;
            } else {
                self.bluetooth_scroll = 0.0;
            }
            if detailed {
                self.detailed_connectivity_page = index;
                self.detailed_connectivity_expanded = Some(index);
            } else {
                self.wifi_panel_open = index == WIFI;
                self.bluetooth_panel_open = index == BT;
                self.tray_menu_open = false;
                self.quick_settings_expanded = false;
                self.background_apps_expanded = false;
            }
        } else if power.clicked() {
            self.toggle_radio(ui.ctx(), index);
        }
        let power = self.radio_hint(power, index);
        let palette = system_surface_palette(&self.system_appearance);
        let level = self.radio_level(painter, index);
        // The expanded classic grid applies its own card tint under the content fade.
        let idle = if detailed {
            palette.card
        } else {
            fade_system_color(palette.card, 1.0)
        };
        let fill: Color32 = egui::lerp(
            egui::Rgba::from(idle)..=egui::Rgba::from(palette.accent),
            level,
        )
        .into();
        let ink = if level > 0.48 {
            system_accent_foreground(palette.accent)
        } else {
            palette.foreground
        };
        let ink = fade_system_color(ink, amount);
        painter.rect_filled(
            rect,
            if detailed { 13. } else { 11. },
            fade_system_color(fill, amount),
        );
        let icon = if detailed {
            rect.left_center() + vec2(22., 0.)
        } else {
            rect.center() - vec2(0., 9.)
        };
        let press = if power.is_pointer_button_down_on() {
            0.90
        } else {
            1.0
        };
        self.paint_system_setting_glyph(
            painter,
            icon,
            index,
            press * 25.0_f32.min(rect.height() * 0.62),
            ink,
        );
        if amount < 0.30 {
            return;
        }
        let label = self.radio_caption(index);
        if detailed {
            paint_connectivity_label(
                painter,
                rect.left_center() + vec2(42., 0.),
                (rect.width() - 76.).max(0.),
                label,
                12.,
                ink,
            );
            painter.vline(
                arrow.left(),
                rect.y_range().shrink(11.),
                Stroke::new(1., ink.gamma_multiply(0.22)),
            );
        } else {
            painter.text(
                rect.center() + vec2(0., (rect.height() * 0.28).min(23.)),
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(9.),
                ink,
            );
        }
        if expand.hovered() {
            painter.circle_filled(arrow.center(), 10., ink.gamma_multiply(0.15));
        }
        paint_phosphor_glyph(
            painter,
            arrow.center(),
            egui_phosphor::regular::CARET_RIGHT,
            if detailed { 13. } else { 11. },
            ink,
        );
    }
}

fn radio_targets(
    ui: &Ui,
    rect: Rect,
    index: usize,
    detailed: bool,
) -> (egui::Response, egui::Response) {
    let power = ui.interact(
        rect,
        ui.id().with(("radio-power-button", index)),
        Sense::click(),
    );
    let expand = ui
        .interact(
            radio_arrow(rect, detailed),
            ui.id().with(("radio-list-button", index)),
            Sense::click(),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(if index == WIFI {
            "Ver redes Wi-Fi"
        } else {
            "Ver dispositivos Bluetooth"
        });
    (power, expand)
}

fn radio_arrow(rect: Rect, detailed: bool) -> Rect {
    if detailed {
        Rect::from_min_size(rect.right_top() - vec2(32., 0.), vec2(32., rect.height()))
    } else {
        Rect::from_min_size(rect.right_top() - vec2(26., 0.), Vec2::splat(26.))
    }
}

impl BluetoothDeviceData {
    pub(super) fn status(&self) -> &'static str {
        if self.connected {
            "Conectado"
        } else if self.paired {
            "Emparejado"
        } else {
            "Vincular"
        }
    }
}

impl WifiNetworkData {
    pub(super) fn action_label(&self) -> &'static str {
        if self.connected {
            "Desconectar"
        } else if self.saved {
            "Conectar"
        } else {
            "Conectar en Windows"
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    #[ignore = "Read-only check of Windows Wi-Fi power and connection state"]
    fn windows_wifi_snapshot() {
        let snapshot = read_wifi(false, None);
        assert!(
            snapshot.networks.is_none(),
            "The tray must not scan networks"
        );
        let icon = wifi_state(&snapshot);
        eprintln!("Wi-Fi power {:?}, tray icon {icon:?}", snapshot.enabled);
        if let Some(enabled) = snapshot.enabled {
            assert_eq!(icon != Wifi::Off, enabled);
        }
    }

    #[test]
    fn connected_network_is_not_the_power_switch() {
        let mut status = WifiStatus {
            enabled: Some(true),
            networks: Some(Ok(vec![])),
            icon: None,
        };
        assert_eq!(wifi_state(&status), Wifi::Disconnected);
        status.networks = Some(Ok(vec![WifiNetworkData {
            ssid: "Test".into(),
            connected: true,
            signal: 90,
            security: "WPA2".into(),
            saved: true,
        }]));
        assert_eq!(wifi_state(&status), Wifi::Connected(3));
        status.icon = Some(Wifi::NoInternet(2));
        assert_eq!(wifi_state(&status), Wifi::NoInternet(2));
        status.enabled = Some(false);
        assert_eq!(wifi_state(&status), Wifi::Off);
    }

    #[test]
    fn ui_can_keep_rendering_during_a_scan_and_a_slow_power_change() {
        let ctx = egui::Context::default();
        let mut state = Connectivity::default();
        let timeout = Duration::from_secs(5);
        let (end_scan, wait_scan) = mpsc::channel();
        let (scanning, started) = mpsc::channel();
        let scan = state.queries[BT].submit(&ctx, move || {
            scanning.send(()).unwrap();
            wait_scan.recv_timeout(timeout).unwrap();
        });
        started.recv_timeout(timeout).unwrap();

        let (finish, wait_driver) = mpsc::channel();
        let (changing, worker) = mpsc::channel();
        let result = state.power.submit(&ctx, move || {
            changing.send(thread::current().id()).unwrap();
            wait_driver.recv_timeout(timeout).unwrap();
            Ok(true)
        });
        state.begin(BT, Action::Power(true), result);
        assert_ne!(
            worker.recv_timeout(timeout).unwrap(),
            thread::current().id()
        );
        for _ in 0..3 {
            let _ = ctx.run(Default::default(), |_| {
                assert!(state.take_result(BT).is_none());
                assert!(state.visual_target(BT, false));
                assert!(matches!(scan.try_recv(), Err(TryRecvError::Empty)));
            });
        }
        state.pulse[BT] = Some(Instant::now() - Duration::from_secs(2));
        state.transition_started = state.pulse[BT];
        assert!(!state.power_transition_active());
        finish.send(()).unwrap();
        // The queue is serial: this barrier guarantees the reply has arrived.
        state
            .power
            .submit(&ctx, || ())
            .recv_timeout(timeout)
            .unwrap();
        assert_eq!(state.take_result(BT), Some(Ok(true)));
        assert!(!state.animating(BT));
        end_scan.send(()).unwrap();
        scan.recv_timeout(timeout).unwrap();
    }

    #[test]
    fn failed_power_changes_revert_to_the_last_confirmed_state() {
        let mut state = Connectivity::default();
        for (index, target) in [(WIFI, false), (BT, true)] {
            let (tx, rx) = mpsc::channel();
            state.begin(index, Action::Power(target), rx);
            assert_eq!(state.visual_target(index, !target), target);
            tx.send(Err("Bloqueado".into())).unwrap();
            assert!(matches!(state.take_result(index), Some(Err(_))));
            assert_eq!(state.visual_target(index, !target), !target);
            assert!(!state.animating(index));
        }
    }

    #[test]
    fn each_radio_waits_for_its_own_confirmation_and_animates_once() {
        let mut state = Connectivity::default();
        let (wifi_tx, wifi_rx) = mpsc::channel();
        let (bt_tx, bt_rx) = mpsc::channel();
        state.begin(WIFI, Action::Power(true), wifi_rx);
        state.begin(BT, Action::Power(true), bt_rx);
        assert!(state.take_result(WIFI).is_none());
        assert!(state.animating(WIFI));
        bt_tx.send(Err("Bloqueado".into())).unwrap();
        assert!(matches!(state.take_result(BT), Some(Err(_))));
        assert!(!state.animating(BT));
        assert_eq!(state.action(WIFI), Some(Action::Power(true)));
        wifi_tx.send(Ok(true)).unwrap();
        assert_eq!(state.take_result(WIFI), Some(Ok(true)));
        assert!(state.action(WIFI).is_none() && state.animating(WIFI));
        state.pulse[WIFI] = Some(Instant::now() - Duration::from_secs(2));
        assert!(!state.animating(WIFI));
    }

    #[test]
    fn lost_worker_unlocks_control() {
        let mut state = Connectivity::default();
        let (tx, rx) = mpsc::channel();
        state.pending[BT] = Some(Pending {
            action: Action::Pair,
            result: rx,
        });
        drop(tx);
        assert!(matches!(state.take_result(BT), Some(Err(_))));
        assert!(state.action(BT).is_none());
    }

    #[test]
    fn chevron_and_power_receive_separate_clicks_in_both_layouts() {
        for detailed in [false, true] {
            let size = if detailed {
                vec2(168., 50.)
            } else {
                Vec2::splat(82.)
            };
            let rect = Rect::from_min_size(pos2(28., 28.), size);
            for index in [WIFI, BT] {
                for (pos, expect) in [
                    (rect.center(), (true, false)),
                    (radio_arrow(rect, detailed).center(), (false, true)),
                ] {
                    let ctx = egui::Context::default();
                    let mut clicks = Vec::new();
                    for pressed in [None, None, Some(true), Some(false)] {
                        let mut events = vec![egui::Event::PointerMoved(pos)];
                        if let Some(pressed) = pressed {
                            events.push(egui::Event::PointerButton {
                                pos,
                                pressed,
                                button: egui::PointerButton::Primary,
                                modifiers: egui::Modifiers::NONE,
                            });
                        }
                        let input = egui::RawInput {
                            events,
                            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(270., 200.))),
                            ..Default::default()
                        };
                        let _ = ctx.run(input, |ctx| {
                            egui::CentralPanel::default().show(ctx, |ui| {
                                let (power, arrow) = radio_targets(ui, rect, index, detailed);
                                if power.clicked() || arrow.clicked() {
                                    clicks.push((power.clicked(), arrow.clicked()));
                                }
                            });
                        });
                    }
                    assert_eq!(
                        clicks,
                        [expect],
                        "detailed={detailed} index={index} pos={pos:?}"
                    );
                }
            }
        }
    }
}
