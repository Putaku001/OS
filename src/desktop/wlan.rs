//! Blocking WLAN operations for the desktop's background workers.

use super::WifiNetworkData;

#[cfg(not(windows))]
pub(super) fn list() -> Result<Vec<WifiNetworkData>, String> {
    Err("La gestión de Wi-Fi solo está disponible en Windows.".into())
}

#[cfg(not(windows))]
pub(super) fn connect(_ssid: &str) -> Result<(), String> {
    Err("La gestión de Wi-Fi solo está disponible en Windows.".into())
}

#[cfg(not(windows))]
pub(super) fn disconnect(_ssid: &str) -> Result<(), String> {
    Err("La gestión de Wi-Fi solo está disponible en Windows.".into())
}

#[cfg(windows)]
pub(super) use native::{connect, disconnect, list};

#[cfg(windows)]
mod native {
    use super::WifiNetworkData;
    use std::collections::HashMap;
    use std::mem::size_of;
    use std::ptr::{addr_of, null_mut};
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    use windows::core::{GUID, PCWSTR};
    use windows::Win32::Foundation::{
        ERROR_ACCESS_DENIED, ERROR_INVALID_STATE, ERROR_NDIS_DOT11_POWER_STATE_INVALID,
        ERROR_SERVICE_NOT_ACTIVE, HANDLE, WIN32_ERROR,
    };
    use windows::Win32::NetworkManagement::WiFi::*;

    fn check(status: u32) -> Result<(), String> {
        match WIN32_ERROR(status) {
            WIN32_ERROR(0) => Ok(()),
            ERROR_ACCESS_DENIED => {
                Err("Windows denegó el acceso al Wi-Fi. Revisa los permisos de ubicación.".into())
            }
            ERROR_NDIS_DOT11_POWER_STATE_INVALID => Err("El Wi-Fi está apagado.".into()),
            ERROR_SERVICE_NOT_ACTIVE => Err("El servicio Wi-Fi de Windows está detenido.".into()),
            _ => Err(format!("Error de Wi-Fi en Windows ({status}).")),
        }
    }

    struct Client(HANDLE);

    impl Drop for Client {
        fn drop(&mut self) {
            unsafe {
                let _ = WlanCloseHandle(self.0, None);
            }
        }
    }

    // Native WLAN owns the allocation until the caller releases it with WlanFreeMemory.
    struct Buffer<T>(*mut T);

    impl<T> Buffer<T> {
        unsafe fn take(ptr: *mut T) -> Result<Self, String> {
            if ptr.is_null() {
                return Err("Windows no devolvió datos de Wi-Fi.".into());
            }
            Ok(Self(ptr))
        }
    }

    impl<T> Drop for Buffer<T> {
        fn drop(&mut self) {
            unsafe {
                WlanFreeMemory(self.0.cast());
            }
        }
    }

    impl Client {
        fn open() -> Result<Self, String> {
            let mut version = 0;
            let mut handle = HANDLE::default();
            check(unsafe {
                WlanOpenHandle(WLAN_API_VERSION_2_0, None, &mut version, &mut handle)
            })?;
            Ok(Self(handle))
        }

        fn interfaces(&self) -> Result<Vec<WLAN_INTERFACE_INFO>, String> {
            unsafe {
                let mut raw = null_mut();
                check(WlanEnumInterfaces(self.0, None, &mut raw))?;
                let list = Buffer::take(raw)?;
                let count = (*list.0).dwNumberOfItems as usize;
                if count == 0 {
                    return Err("Windows no detectó ningún adaptador Wi-Fi.".into());
                }
                // The bindings declare a one-element array for a variable-size native tail.
                let items = addr_of!((*list.0).InterfaceInfo).cast::<WLAN_INTERFACE_INFO>();
                Ok(std::slice::from_raw_parts(items, count).to_vec())
            }
        }

        fn available(&self, guid: &GUID) -> Result<Vec<WLAN_AVAILABLE_NETWORK>, String> {
            unsafe {
                let mut raw = null_mut();
                check(WlanGetAvailableNetworkList(self.0, guid, 0, None, &mut raw))?;
                let list = Buffer::take(raw)?;
                let count = (*list.0).dwNumberOfItems as usize;
                if count == 0 {
                    return Ok(Vec::new());
                }
                let items = addr_of!((*list.0).Network).cast::<WLAN_AVAILABLE_NETWORK>();
                Ok(std::slice::from_raw_parts(items, count).to_vec())
            }
        }

        fn networks(&self, refresh: bool) -> Result<HashMap<String, Candidate>, String> {
            let interfaces = self.interfaces()?;
            let mut best = HashMap::<String, Candidate>::new();
            let mut success = false;
            let mut error = None;
            for interface in &interfaces {
                let guid = interface.InterfaceGuid;
                let networks = match self.available(&guid) {
                    Ok(networks) => networks,
                    Err(err) => {
                        error = Some(err);
                        continue;
                    }
                };
                success = true;
                for network in networks {
                    let Some(name) = ssid(&network.dot11Ssid) else {
                        continue;
                    };
                    let candidate = Candidate {
                        guid,
                        idle: interface.isState == wlan_interface_state_disconnected,
                        network,
                    };
                    if best
                        .get(name)
                        .is_some_and(|current| current.rank() >= candidate.rank())
                    {
                        continue;
                    }
                    best.insert(name.to_owned(), candidate);
                }
            }
            if !success {
                return Err(
                    error.unwrap_or_else(|| "No se pudieron consultar las redes Wi-Fi.".into())
                );
            }
            // WlanScan is asynchronous and can flush the cache. Show the current
            // snapshot first and pick up the new results on the next panel poll.
            if refresh && scan_due() {
                for interface in interfaces {
                    unsafe {
                        let _ = WlanScan(self.0, &interface.InterfaceGuid, None, None, None);
                    }
                }
            }
            Ok(best)
        }

        fn connected_to(&self, guid: &GUID, name: &str) -> Result<bool, String> {
            unsafe {
                let mut size = 0;
                let mut raw = null_mut();
                let status = WlanQueryInterface(
                    self.0,
                    guid,
                    wlan_intf_opcode_current_connection,
                    None,
                    &mut size,
                    &mut raw,
                    None,
                );
                if status == ERROR_INVALID_STATE.0 {
                    return Ok(false);
                }
                check(status)?;
                let data = Buffer::take(raw)?;
                if (size as usize) < size_of::<WLAN_CONNECTION_ATTRIBUTES>() {
                    return Err("Windows devolvió datos de conexión incompletos.".into());
                }
                let connection = &*data.0.cast::<WLAN_CONNECTION_ATTRIBUTES>();
                Ok(connection.isState == wlan_interface_state_connected
                    && ssid(&connection.wlanAssociationAttributes.dot11Ssid) == Some(name))
            }
        }

        // WlanConnect and WlanDisconnect only acknowledge the request.
        fn wait_for(&self, guid: &GUID, name: &str, connected: bool) -> Result<(), String> {
            let timeout = Duration::from_secs(if connected { 12 } else { 5 });
            let start = Instant::now();
            loop {
                if self.connected_to(guid, name)? == connected {
                    return Ok(());
                }
                if start.elapsed() >= timeout {
                    return Err(if connected {
                        "Windows no confirmó la conexión a esta red."
                    } else {
                        "Windows no confirmó la desconexión."
                    }
                    .into());
                }
                std::thread::sleep(Duration::from_millis(250));
            }
        }
    }

    fn scan_due() -> bool {
        static LAST_SCAN: Mutex<Option<Instant>> = Mutex::new(None);
        let mut last = LAST_SCAN.lock().unwrap_or_else(|err| err.into_inner());
        if last.is_some_and(|time| time.elapsed() < Duration::from_secs(12)) {
            return false;
        }
        *last = Some(Instant::now());
        true
    }

    fn ssid(id: &DOT11_SSID) -> Option<&str> {
        // SSIDs are byte strings. Lossy decoding, trimming and case folding can
        // identify a different network when an action comes back from the UI.
        let bytes = id.ucSSID.get(..id.uSSIDLength as usize)?;
        let name = std::str::from_utf8(bytes).ok()?;
        (!name.is_empty() && !name.chars().any(char::is_control)).then_some(name)
    }

    struct Candidate {
        guid: GUID,
        idle: bool,
        network: WLAN_AVAILABLE_NETWORK,
    }

    impl Candidate {
        fn connected(&self) -> bool {
            self.network.dwFlags & WLAN_AVAILABLE_NETWORK_CONNECTED != 0
        }

        fn profile(&self) -> Option<&[u16]> {
            let profile = &self.network.strProfileName;
            if self.network.dwFlags & WLAN_AVAILABLE_NETWORK_HAS_PROFILE == 0 || profile[0] == 0 {
                return None;
            }
            let end = profile.iter().position(|&unit| unit == 0)?;
            Some(&profile[..=end])
        }

        // Prefer the active adapter, then a usable profile on a free adapter.
        fn rank(&self) -> (bool, bool, bool, bool, u32) {
            let saved = self.profile().is_some();
            (
                self.connected(),
                saved && self.network.bNetworkConnectable.as_bool(),
                saved,
                saved && self.idle,
                self.network.wlanSignalQuality,
            )
        }

        fn security(&self) -> &'static str {
            if !self.network.bSecurityEnabled.as_bool() {
                return "Red abierta";
            }
            match self.network.dot11DefaultAuthAlgorithm {
                DOT11_AUTH_ALGO_WPA3_SAE => "WPA3",
                DOT11_AUTH_ALGO_WPA3_ENT | DOT11_AUTH_ALGO_WPA3_ENT_192 => "WPA3 Enterprise",
                DOT11_AUTH_ALGO_RSNA_PSK => "WPA2",
                DOT11_AUTH_ALGO_RSNA => "WPA2 Enterprise",
                DOT11_AUTH_ALGO_WPA_PSK => "WPA",
                DOT11_AUTH_ALGO_WPA => "WPA Enterprise",
                DOT11_AUTH_ALGO_OWE => "OWE",
                _ => "Red protegida",
            }
        }
    }

    pub(in super::super) fn list() -> Result<Vec<WifiNetworkData>, String> {
        let mut networks: Vec<_> = Client::open()?
            .networks(true)?
            .into_iter()
            .map(|(ssid, item)| WifiNetworkData {
                ssid,
                signal: item.network.wlanSignalQuality.min(100) as u8,
                security: item.security().into(),
                connected: item.connected(),
                saved: item.profile().is_some(),
            })
            .collect();
        networks.sort_by(|a, b| {
            b.connected
                .cmp(&a.connected)
                .then(b.signal.cmp(&a.signal))
                .then(a.ssid.cmp(&b.ssid))
        });
        Ok(networks)
    }

    pub(in super::super) fn connect(ssid: &str) -> Result<(), String> {
        let client = Client::open()?;
        let candidate = client
            .networks(false)?
            .remove(ssid)
            .ok_or("La red ya no está disponible.")?;
        if client.connected_to(&candidate.guid, ssid)? {
            return Ok(());
        }
        let profile = candidate
            .profile()
            .ok_or("Windows no tiene un perfil guardado para esta red.")?;
        if !candidate.network.bNetworkConnectable.as_bool() {
            return Err("Windows no puede conectarse a esta red.".into());
        }
        // A profile can have a different name and cover more than one SSID.
        let mut target = candidate.network.dot11Ssid;
        let parameters = WLAN_CONNECTION_PARAMETERS {
            wlanConnectionMode: wlan_connection_mode_profile,
            strProfile: PCWSTR(profile.as_ptr()),
            pDot11Ssid: &mut target,
            dot11BssType: candidate.network.dot11BssType,
            ..Default::default()
        };
        check(unsafe { WlanConnect(client.0, &candidate.guid, &parameters, None) })?;
        client.wait_for(&candidate.guid, ssid, true)
    }

    pub(in super::super) fn disconnect(ssid: &str) -> Result<(), String> {
        let client = Client::open()?;
        let mut query_error = None;
        for interface in client.interfaces()? {
            let guid = interface.InterfaceGuid;
            match client.connected_to(&guid, ssid) {
                Ok(true) => {
                    check(unsafe { WlanDisconnect(client.0, &guid, None) })?;
                    return client.wait_for(&guid, ssid, false);
                }
                Ok(false) => {}
                Err(err) => query_error = Some(err),
            }
        }
        Err(query_error.unwrap_or_else(|| "Esta red ya no está conectada.".into()))
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn ssids_preserve_case_and_spaces_and_reject_lossy_matches() {
            let mut id = DOT11_SSID {
                uSSIDLength: 5,
                ..Default::default()
            };
            id.ucSSID[..5].copy_from_slice(b" AbC ");
            assert_eq!(ssid(&id), Some(" AbC "));
            id.ucSSID[1] = 0xff;
            assert_eq!(ssid(&id), None);
            id.uSSIDLength = 33;
            assert_eq!(ssid(&id), None);
        }

        #[test]
        fn adapter_selection_keeps_an_actual_profile_and_prefers_idle_hardware() {
            let mut item = Candidate {
                guid: GUID::default(),
                idle: false,
                network: Default::default(),
            };
            item.network.wlanSignalQuality = 100;
            let strongest = item.rank();
            item.network.dwFlags = WLAN_AVAILABLE_NETWORK_HAS_PROFILE;
            assert!(item.profile().is_none());
            item.network.strProfileName[..5].copy_from_slice(&[72, 111, 109, 101, 0]);
            item.network.bNetworkConnectable = true.into();
            item.network.wlanSignalQuality = 45;
            assert_eq!(item.profile().unwrap(), &[72, 111, 109, 101, 0]);
            let saved = item.rank();
            assert!(saved > strongest);
            item.idle = true;
            let idle = item.rank();
            assert!(idle > saved);
            item.idle = false;
            item.network.dwFlags = WLAN_AVAILABLE_NETWORK_CONNECTED;
            assert!(item.rank() > idle);
        }

        #[test]
        #[ignore = "Consulta redes Wi-Fi reales sin cambiar la conexión"]
        fn list_available_networks() {
            let networks = list().expect("No se pudieron consultar las redes Wi-Fi");
            let mut names = std::collections::HashSet::new();
            for network in networks {
                assert!(network.signal <= 100);
                assert!(!network.ssid.is_empty());
                assert!(names.insert(network.ssid));
            }
        }
    }
}
