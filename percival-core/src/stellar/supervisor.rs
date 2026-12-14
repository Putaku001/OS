use super::{Channel, Endpoint, Page, Pulse};
use crate::ipc::{owned, raw, signal};
use anyhow::{Context, Result, bail, ensure};
use std::os::windows::io::{AsRawHandle, OwnedHandle};
use std::os::windows::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{
    ERROR_ALREADY_EXISTS, GetLastError, HANDLE, INVALID_HANDLE_VALUE, WAIT_FAILED, WAIT_OBJECT_0,
    WAIT_TIMEOUT,
};
use windows::Win32::System::Memory::{CreateFileMappingW, PAGE_READWRITE};
use windows::Win32::System::Threading::{CREATE_NO_WINDOW, CreateEventW, WaitForSingleObject};
use windows::core::GUID;

const BOOT_TIMEOUT: Duration = Duration::from_secs(8);
const PULSE_TIMEOUT: Duration = Duration::from_secs(3);

fn signaled(handle: HANDLE, timeout_ms: u32) -> Result<bool> {
    match unsafe { WaitForSingleObject(handle, timeout_ms) } {
        WAIT_OBJECT_0 => Ok(true),
        WAIT_TIMEOUT => Ok(false),
        WAIT_FAILED => Err(windows::core::Error::from_thread()).context("Espera del simulador"),
        n => bail!("Resultado inesperado al esperar a Stellar: {n:?}"),
    }
}

fn unique(handle: HANDLE) -> Result<OwnedHandle> {
    let exists = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    let handle = owned(handle);
    ensure!(!exists, "El canal de Stellar ya existe");
    Ok(handle)
}

impl Channel {
    fn create(endpoint: &Endpoint) -> Result<(Self, OwnedHandle)> {
        let name = endpoint.name("pulse");
        let file = unique(unsafe {
            CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                None,
                PAGE_READWRITE,
                0,
                size_of::<Pulse>() as u32,
                &name,
            )
        }?)?;
        let changed_name = endpoint.name("changed");
        let stop_name = endpoint.name("stop");
        let channel = Self {
            page: Page::map(&file)?,
            changed: unique(unsafe { CreateEventW(None, false, false, &changed_name) }?)?,
            stop: unique(unsafe { CreateEventW(None, true, false, &stop_name) }?)?,
        };
        Ok((channel, file))
    }
}

struct Watchdog {
    sequence: Option<u32>,
    last: Instant,
}

impl Watchdog {
    fn observe(&mut self, sequence: Option<u32>, now: Instant) -> Result<bool> {
        if let Some(next) = sequence
            && self.sequence != Some(next)
        {
            self.sequence = Some(next);
            self.last = now;
        }
        let elapsed = now.saturating_duration_since(self.last);
        if self.sequence.is_some() {
            ensure!(elapsed < PULSE_TIMEOUT, "Stellar dejó de responder");
            Ok(true)
        } else {
            ensure!(elapsed < BOOT_TIMEOUT, "Stellar no confirmó el arranque");
            Ok(false)
        }
    }
}

/// El supervisor es el único propietario del proceso hijo. Mantiene abiertos
/// los objetos de este lanzamiento hasta que el hijo haya dejado de usarlos.
pub struct Session {
    child: Child,
    channel: Channel,
    _file: OwnedHandle,
    watchdog: Watchdog,
}

impl Session {
    /// Inicia el ejecutable instalado junto al demonio sin esperar a LISTO.
    pub fn start() -> Result<Self> {
        let exe = std::env::current_exe()?.with_file_name("stellar-mock.exe");
        let endpoint = Endpoint {
            owner: std::process::id(),
            launch: GUID::new()?.to_u128(),
        };
        let (channel, file) = Channel::create(&endpoint)?;
        let mut command = Command::new(&exe);
        command
            .arg(endpoint.owner.to_string())
            .arg(endpoint.launch.to_string())
            .creation_flags(CREATE_NO_WINDOW.0)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(debug_assertions)]
        {
            // Cada prueba de congelamiento puede comprobar también la recuperación.
            use std::sync::atomic::AtomicBool;
            static FIRST_LAUNCH: AtomicBool = AtomicBool::new(true);
            if !FIRST_LAUNCH.swap(false, Ordering::Relaxed) {
                command.env_remove("STELLAR_MOCK_FREEZE");
            }
        }
        let child = command
            .spawn()
            .with_context(|| format!("No se pudo iniciar {}", exe.display()))?;
        Ok(Self {
            child,
            channel,
            _file: file,
            watchdog: Watchdog {
                sequence: None,
                last: Instant::now(),
            },
        })
    }

    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    /// Consulta no bloqueante. Devuelve true desde el primer pulso válido.
    pub fn poll(&mut self) -> Result<bool> {
        if let Some(status) = self.child.try_wait()? {
            bail!("Stellar terminó inesperadamente ({status})");
        }
        let sequence = if signaled(raw(&self.channel.changed), 0)? {
            let pulse = self.channel.page.pulse();
            let sequence = pulse.sequence.load(Ordering::Acquire);
            ensure!(
                pulse.pid.load(Ordering::Relaxed) == self.pid(),
                "El latido pertenece a otro proceso"
            );
            Some(sequence)
        } else {
            None
        };
        self.watchdog.observe(sequence, Instant::now())
    }

    /// Espera primero la salida voluntaria. El límite también protege al
    /// supervisor cuando el simulador está suspendido y no procesa el evento.
    pub fn shutdown(&mut self) -> Result<()> {
        if self.child.try_wait()?.is_some() {
            return Ok(());
        }
        let handle = HANDLE(self.child.as_raw_handle());
        if signal(&self.channel.stop).is_ok() && signaled(handle, 1_500)? {
            return Ok(());
        }
        self.child.kill().context("No se pudo cerrar Stellar")?;
        ensure!(signaled(handle, 500)?, "Stellar sigue en ejecución");
        Ok(())
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boot_and_frozen_heartbeat_have_separate_deadlines() {
        let start = Instant::now();
        let mut watch = Watchdog {
            sequence: None,
            last: start,
        };
        assert!(!watch.observe(None, start + PULSE_TIMEOUT).unwrap());
        assert!(watch.observe(None, start + BOOT_TIMEOUT).is_err());
        assert!(watch.observe(Some(1), start).unwrap());
        assert!(watch.observe(Some(1), start + PULSE_TIMEOUT).is_err());
        assert!(watch.observe(Some(2), start + PULSE_TIMEOUT).unwrap());
    }

    #[test]
    fn shared_pulses_coalesce_and_stop_is_latched() {
        let endpoint = Endpoint {
            owner: std::process::id(),
            launch: GUID::new().unwrap().to_u128(),
        };
        let (host, _file) = Channel::create(&endpoint).unwrap();
        assert!(Channel::create(&endpoint).is_err());
        let mock = Channel::connect(&endpoint).unwrap();
        assert!(!signaled(raw(&host.changed), 0).unwrap());
        mock.publish().unwrap();
        mock.publish().unwrap();
        assert!(signaled(raw(&host.changed), 0).unwrap());
        assert!(!signaled(raw(&host.changed), 0).unwrap());
        let pulse = host.page.pulse();
        assert_eq!(pulse.sequence.load(Ordering::Acquire), 2);
        assert_eq!(pulse.pid.load(Ordering::Relaxed), endpoint.owner);
        signal(&host.stop).unwrap();
        assert!(signaled(raw(&mock.stop), 0).unwrap());
        assert!(signaled(raw(&mock.stop), 0).unwrap());
    }
}
