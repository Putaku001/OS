#[cfg(not(windows))]
use super::BluetoothDeviceData;

#[cfg(not(windows))]
pub(super) fn list(_discover: bool) -> Result<Vec<BluetoothDeviceData>, String> {
    Err("Bluetooth no está disponible en este sistema.".into())
}

#[cfg(not(windows))]
pub(super) fn pair(_id: &str) -> Result<(), String> {
    Err("Bluetooth no está disponible en este sistema.".into())
}

#[cfg(windows)]
pub(super) use native::{list, pair};

#[cfg(windows)]
mod native {
    use super::super::radios::{complete, Runtime};
    use super::super::{BluetoothDeviceData, BluetoothDeviceKind as Kind};
    use std::collections::HashMap;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};
    use windows::core::{Interface, Result as WinResult, HSTRING};
    use windows::Devices::Bluetooth::{BluetoothDevice, BluetoothLEDevice};
    use windows::Devices::Enumeration::{
        DeviceInformation, DeviceInformationKind, DeviceInformationUpdate,
        DevicePairingResultStatus as Status, DeviceWatcher,
    };
    use windows::Foundation::{Collections::IIterable, IPropertyValue, TypedEventHandler};

    const CONNECTED: &str = "System.Devices.Aep.IsConnected";
    const ADDRESS: &str = "System.Devices.Aep.DeviceAddress";
    const MAJOR: &str = "System.Devices.Aep.Bluetooth.Cod.Major";
    const MINOR: &str = "System.Devices.Aep.Bluetooth.Cod.Minor";
    const APPEARANCE: &str = "System.Devices.Aep.Bluetooth.Le.Appearance";
    const ENDPOINT: DeviceInformationKind = DeviceInformationKind::AssociationEndpoint;

    const QUERY_TIMEOUT: Duration = Duration::from_secs(5);

    pub(in super::super) fn list(discover: bool) -> Result<Vec<BluetoothDeviceData>, String> {
        let _apartment = Runtime::worker()?;
        let properties = IIterable::<HSTRING>::try_from(
            [CONNECTED, ADDRESS, MAJOR, MINOR, APPEARANCE]
                .map(HSTRING::from)
                .to_vec(),
        )
        .map_err(|_| "No se pudieron consultar las propiedades de Bluetooth.")?;

        let mut endpoints = Vec::new();
        if discover {
            endpoints.extend(nearby(&properties));
        }

        // Paired endpoints are cached by Windows. Reading them never starts an inquiry.
        let mut queried = false;
        for selector in [
            BluetoothDevice::GetDeviceSelectorFromPairingState(true),
            BluetoothLEDevice::GetDeviceSelectorFromPairingState(true),
        ] {
            let result = selector
                .and_then(|filter| {
                    DeviceInformation::FindAllAsyncWithKindAqsFilterAndAdditionalProperties(
                        &filter,
                        &properties,
                        ENDPOINT,
                    )
                })
                .map_err(|_| "No se pudo iniciar la consulta Bluetooth.")
                .and_then(|query| {
                    complete(query, QUERY_TIMEOUT, "No se pudo consultar Bluetooth.")
                });
            if let Ok(devices) = result {
                queried = true;
                endpoints.extend(devices);
            }
        }
        if !queried && endpoints.is_empty() {
            return Err("No se pudieron consultar los dispositivos Bluetooth.".into());
        }

        Ok(merge_endpoints(endpoints.iter().filter_map(read_endpoint)))
    }

    fn merge_endpoints(
        endpoints: impl Iterator<Item = (String, BluetoothDeviceData)>,
    ) -> Vec<BluetoothDeviceData> {
        let mut devices: HashMap<String, BluetoothDeviceData> = HashMap::new();
        for (key, mut device) in endpoints {
            // Dual-mode devices can expose both Classic and LE under the same address.
            // Keep the paired endpoint's ID and count a connection on either transport.
            devices
                .entry(key)
                .and_modify(|current| {
                    if (!device.paired, &device.id) < (!current.paired, &current.id) {
                        std::mem::swap(current, &mut device);
                    }
                    current.connected |= device.connected;
                    if matches!(current.kind, Kind::Other) {
                        current.kind = device.kind;
                    }
                })
                .or_insert(device);
        }
        let mut devices: Vec<_> = devices.into_values().collect();
        devices
            .sort_by_cached_key(|d| (!d.connected, !d.paired, d.name.to_lowercase(), d.id.clone()));
        devices
    }

    enum Change {
        Add(DeviceInformation),
        Update(DeviceInformationUpdate),
        Remove(DeviceInformationUpdate),
    }

    fn watch(
        filter: &HSTRING,
        properties: &IIterable<HSTRING>,
        tx: mpsc::Sender<Change>,
    ) -> WinResult<DeviceWatcher> {
        let watcher = DeviceInformation::CreateWatcherWithKindAqsFilterAndAdditionalProperties(
            filter, properties, ENDPOINT,
        )?;
        let added = tx.clone();
        watcher.Added(&TypedEventHandler::<DeviceWatcher, DeviceInformation>::new(
            move |_, info| {
                if let Some(info) = info {
                    let _ = added.send(Change::Add(info.clone()));
                }
                Ok(())
            },
        ))?;
        let updated = tx.clone();
        watcher.Updated(
            &TypedEventHandler::<DeviceWatcher, DeviceInformationUpdate>::new(move |_, info| {
                if let Some(info) = info {
                    let _ = updated.send(Change::Update(info.clone()));
                }
                Ok(())
            }),
        )?;
        watcher.Removed(
            &TypedEventHandler::<DeviceWatcher, DeviceInformationUpdate>::new(move |_, info| {
                if let Some(info) = info {
                    let _ = tx.send(Change::Remove(info.clone()));
                }
                Ok(())
            }),
        )?;
        watcher.Start()?;
        Ok(watcher)
    }

    fn nearby(properties: &IIterable<HSTRING>) -> Vec<DeviceInformation> {
        let (tx, rx) = mpsc::channel();
        let watchers = [
            BluetoothDevice::GetDeviceSelectorFromPairingState(false),
            BluetoothLEDevice::GetDeviceSelectorFromPairingState(false),
        ]
        .into_iter()
        .filter_map(|selector| watch(&selector.ok()?, properties, tx.clone()).ok())
        .collect::<Vec<_>>();
        drop(tx);

        // BLE names and capabilities often arrive after the first advertisement.
        let deadline = Instant::now() + Duration::from_secs(3);
        let mut devices = HashMap::new();
        while let Some(remaining) = deadline.checked_duration_since(Instant::now()) {
            match rx.recv_timeout(remaining) {
                Ok(Change::Add(info)) => {
                    if let Ok(id) = info.Id() {
                        devices.insert(id, info);
                    }
                }
                Ok(Change::Update(update)) => {
                    if let Some(device) = update.Id().ok().and_then(|id| devices.get(&id)) {
                        let _ = device.Update(&update);
                    }
                }
                Ok(Change::Remove(update)) => {
                    if let Ok(id) = update.Id() {
                        devices.remove(&id);
                    }
                }
                Err(_) => break,
            }
        }
        for watcher in watchers {
            let _ = watcher.Stop();
        }
        devices.into_values().collect()
    }

    fn read_endpoint(info: &DeviceInformation) -> Option<(String, BluetoothDeviceData)> {
        let id = info.Id().ok()?.to_string_lossy();
        let pairing = info.Pairing().ok()?;
        let paired = pairing.IsPaired().ok()?;
        let properties = info.Properties().ok()?;
        let property = |key: &str| {
            properties
                .Lookup(&HSTRING::from(key))
                .ok()?
                .cast::<IPropertyValue>()
                .ok()
        };
        let connected = property(CONNECTED)
            .and_then(|p| p.GetBoolean().ok())
            .unwrap_or(false);
        if !paired && !connected && !pairing.CanPair().unwrap_or(false) {
            return None;
        }
        let address = property(ADDRESS)
            .and_then(|p| p.GetString().ok())
            .unwrap_or_default()
            .to_string_lossy();
        let mut name = info
            .Name()
            .unwrap_or_default()
            .to_string_lossy()
            .trim()
            .to_owned();
        if name.is_empty() {
            if !paired && !connected {
                return None;
            }
            name = if address.is_empty() {
                "Dispositivo Bluetooth".into()
            } else {
                address.clone()
            };
        }
        let number = |key| {
            property(key)
                .and_then(|p| p.GetUInt16().ok())
                .unwrap_or_default()
        };
        let kind = device_kind(number(MAJOR), number(MINOR), number(APPEARANCE), &name);
        let key = if address.is_empty() {
            id.clone()
        } else {
            address.replace([':', '-'], "").to_ascii_lowercase()
        };
        Some((
            key,
            BluetoothDeviceData {
                id,
                name,
                connected,
                kind,
                paired,
            },
        ))
    }

    fn device_kind(major: u16, minor: u16, appearance: u16, name: &str) -> Kind {
        // Classic class of device and LE GAP appearance, as assigned by the Bluetooth SIG.
        match (major, minor, appearance) {
            (2, _, _) | (_, _, 0x0040..=0x007f) => Kind::Phone,
            (4, _, _) | (_, _, 0x0840..=0x08bf | 0x0940..=0x097f | 0x0a40..=0x0a7f) => Kind::Audio,
            (5, 1 | 2, _) | (_, _, 0x03c3 | 0x03c4) => Kind::Controller,
            (5, 0x10..=0x1f, _) | (_, _, 0x03c1) => Kind::Keyboard,
            (5, 0x20..=0x2f, _) | (_, _, 0x03c2) => Kind::Mouse,
            _ => {
                let name = name.to_lowercase();
                let has = |words: &[&str]| words.iter().any(|word| name.contains(word));
                if has(&[
                    "headphone",
                    "headset",
                    "buds",
                    "airpods",
                    "audio",
                    "speaker",
                    "auricular",
                ]) {
                    Kind::Audio
                } else if has(&["mouse", "ratón"]) {
                    Kind::Mouse
                } else if has(&["keyboard", "teclado"]) {
                    Kind::Keyboard
                } else if has(&["controller", "gamepad", "mando"]) {
                    Kind::Controller
                } else if has(&["phone", "teléfono", "mobile"]) {
                    Kind::Phone
                } else {
                    Kind::Other
                }
            }
        }
    }

    pub(in super::super) fn pair(id: &str) -> Result<(), String> {
        let _apartment = Runtime::worker()?;
        let unavailable = "El dispositivo ya no está disponible. Vuelve a buscarlo.";
        let query = DeviceInformation::CreateFromIdAsyncWithKindAndAdditionalProperties(
            &HSTRING::from(id),
            None,
            ENDPOINT,
        )
        .map_err(|_| unavailable)?;
        let pairing = complete(query, QUERY_TIMEOUT, unavailable)?
            .Pairing()
            .map_err(|_| unavailable)?;
        if pairing.IsPaired().unwrap_or(false) {
            return Ok(());
        }
        if !pairing.CanPair().unwrap_or(false) {
            return Err(
                "Pon el dispositivo en modo de emparejamiento e inténtalo de nuevo.".into(),
            );
        }
        // Basic pairing leaves all PIN and consent prompts to Windows.
        let failed = "Windows no pudo emparejar el dispositivo.";
        let op = pairing.PairAsync().map_err(|_| failed)?;
        let status = complete(op, Duration::from_secs(90), failed)?
            .Status()
            .map_err(|_| failed)?;
        let message = match status {
            Status::Paired | Status::AlreadyPaired => return Ok(()),
            Status::PairingCanceled => "Se canceló el emparejamiento.",
            Status::AuthenticationTimeout => "Se agotó el tiempo de espera. Vuelve a intentarlo.",
            Status::AuthenticationFailure => "No se pudo verificar el código de emparejamiento.",
            Status::AccessDenied => "Windows denegó el permiso para emparejar.",
            Status::ConnectionRejected => "El dispositivo rechazó la conexión.",
            Status::OperationAlreadyInProgress => "Ya hay un emparejamiento en curso.",
            Status::NoSupportedProfiles => "El dispositivo no es compatible con este equipo.",
            _ => "No se pudo emparejar. Comprueba que el dispositivo esté cerca y en modo de emparejamiento.",
        };
        Err(message.into())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn dual_mode_device_keeps_paired_id_and_either_connection_in_any_order() {
            let endpoint = |address: &str, id: &str, paired, connected, kind| {
                (
                    address.to_owned(),
                    BluetoothDeviceData {
                        id: id.into(),
                        name: "Auriculares".into(),
                        paired,
                        connected,
                        kind,
                    },
                )
            };
            let mut endpoints = [
                endpoint("aa", "LE", false, true, Kind::Audio),
                endpoint("aa", "classic", true, false, Kind::Other),
                endpoint("bb", "other", true, false, Kind::Audio),
            ];
            for _ in 0..2 {
                let devices = merge_endpoints(endpoints.iter().cloned());
                assert_eq!(devices.len(), 2);
                assert_eq!(devices[0].id, "classic");
                assert!(devices[0].connected && devices[0].paired);
                assert!(matches!(devices[0].kind, Kind::Audio));
                assert_eq!(devices[1].id, "other");
                endpoints.reverse();
            }
        }

        #[test]
        fn bluetooth_classes_take_precedence_over_device_names() {
            assert!(matches!(device_kind(5, 0x20, 0, "X"), Kind::Mouse));
            assert!(matches!(device_kind(0, 0, 0x03c1, "Phone"), Kind::Keyboard));
            assert!(matches!(device_kind(0, 0, 0x03c4, "X"), Kind::Controller));
            assert!(matches!(device_kind(0, 0, 0, "X"), Kind::Other));
        }

        #[test]
        #[ignore = "requires a Windows Bluetooth adapter"]
        fn reads_paired_devices_without_discovery() {
            let devices = list(false).unwrap();
            assert!(devices
                .iter()
                .all(|d| d.paired && !d.id.is_empty() && !d.name.is_empty()));
        }
    }
}
