//! Canal privado por lanzamiento entre Percival y el simulador de Stellar.
//! El primer pulso publica LISTO. Los siguientes renuevan el mismo contador.
//! El evento puede agrupar pulsos. La secuencia compartida es la fuente de verdad.

#[cfg(feature = "daemon")]
mod supervisor;
#[cfg(feature = "daemon")]
pub use supervisor::Session;

use crate::ipc::{owned, raw, signal};
use anyhow::{Context, Result, bail, ensure};
use std::os::windows::io::OwnedHandle;
use std::sync::atomic::{AtomicU32, Ordering};
use windows::Win32::Foundation::{WAIT_FAILED, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows::Win32::System::Memory::{
    FILE_MAP_WRITE, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile, OpenFileMappingW, UnmapViewOfFile,
};
use windows::Win32::System::Threading::{
    EVENT_MODIFY_STATE, OpenEventW, OpenProcess, PROCESS_SYNCHRONIZE, SYNCHRONIZATION_SYNCHRONIZE,
    WaitForMultipleObjects,
};
use windows::core::HSTRING;

const BOOT_MS: u32 = 1_050;
const PULSE_MS: u32 = 500;
const STOP_MS: u64 = 300;

/// El identificador distingue lanzamientos aunque Windows reutilice un PID.
struct Endpoint {
    owner: u32,
    launch: u128,
}

impl Endpoint {
    fn name(&self, suffix: &str) -> HSTRING {
        HSTRING::from(format!(
            r"Local\Percival.Stellar.v1.{}.{:032x}.{suffix}",
            self.owner, self.launch
        ))
    }
}

/// La página recién creada está a cero. Hay un único escritor, el simulador.
#[repr(C)]
struct Pulse {
    pid: AtomicU32,
    sequence: AtomicU32,
}

struct Page(MEMORY_MAPPED_VIEW_ADDRESS);

impl Page {
    fn map(mapping: &OwnedHandle) -> Result<Self> {
        let view = unsafe { MapViewOfFile(raw(mapping), FILE_MAP_WRITE, 0, 0, size_of::<Pulse>()) };
        if view.Value.is_null() {
            return Err(windows::core::Error::from_thread()).context("Mapa de latidos de Stellar");
        }
        Ok(Self(view))
    }

    fn pulse(&self) -> &Pulse {
        // SAFETY: la vista de Windows tiene alineación de página, mide al menos
        // size_of::<Pulse>() y solo contiene enteros atómicos. La referencia
        // queda ligada a la vista y nunca se usa después de UnmapViewOfFile.
        unsafe { &*self.0.Value.cast::<Pulse>() }
    }
}

impl Drop for Page {
    fn drop(&mut self) {
        let _ = unsafe { UnmapViewOfFile(self.0) };
    }
}

struct Channel {
    page: Page,
    changed: OwnedHandle,
    stop: OwnedHandle,
}

impl Channel {
    fn connect(endpoint: &Endpoint) -> Result<Self> {
        let file =
            owned(unsafe { OpenFileMappingW(FILE_MAP_WRITE.0, false, &endpoint.name("pulse")) }?);
        let changed =
            owned(unsafe { OpenEventW(EVENT_MODIFY_STATE, false, &endpoint.name("changed")) }?);
        let stop = owned(unsafe {
            OpenEventW(SYNCHRONIZATION_SYNCHRONIZE, false, &endpoint.name("stop"))
        }?);
        Ok(Self {
            page: Page::map(&file)?,
            changed,
            stop,
        })
    }

    fn publish(&self) -> Result<()> {
        let pulse = self.page.pulse();
        pulse.pid.store(std::process::id(), Ordering::Relaxed);
        pulse.sequence.fetch_add(1, Ordering::Release);
        signal(&self.changed)
    }
}

/// Punto de entrada del ejecutable stellar-mock. Percival suministra el PID
/// del supervisor y un identificador único junto con los objetos ya creados.
pub fn run_mock() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let endpoint = Endpoint {
        owner: args
            .next()
            .and_then(|id| id.to_str()?.parse().ok())
            .context("Percival debe iniciar el simulador con el PID del supervisor")?,
        launch: args
            .next()
            .and_then(|id| id.to_str()?.parse().ok())
            .context("Falta el identificador de inicio de Stellar")?,
    };
    ensure!(args.next().is_none(), "Argumentos inesperados");
    let supervisor = owned(
        unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, endpoint.owner) }
            .context("No se pudo observar el proceso de Percival")?,
    );
    let channel = Channel::connect(&endpoint).context("No se pudo conectar con Percival")?;
    let handles = [raw(&supervisor), raw(&channel.stop)];
    let mut timeout = BOOT_MS;
    loop {
        // El arranque también es cancelable. Si Percival desaparece se libera
        // el canal sin tener que esperar un nuevo latido o el fin del arranque.
        match unsafe { WaitForMultipleObjects(&handles, false, timeout) } {
            WAIT_OBJECT_0 => return Ok(()),
            n if n.0 == WAIT_OBJECT_0.0 + 1 => {
                std::thread::sleep(std::time::Duration::from_millis(STOP_MS));
                return Ok(());
            }
            WAIT_TIMEOUT => {
                channel.publish()?;
                timeout = PULSE_MS;
                #[cfg(debug_assertions)]
                if std::env::var_os("STELLAR_MOCK_FREEZE").as_deref() == Some("1".as_ref()) {
                    // Simula pérdida de latidos tras LISTO sin dejar procesos huérfanos.
                    timeout = windows::Win32::System::Threading::INFINITE;
                }
            }
            WAIT_FAILED => {
                return Err(windows::core::Error::from_thread()).context("Espera de Stellar");
            }
            n => bail!("Resultado inesperado al esperar a Percival: {n:?}"),
        }
    }
}
