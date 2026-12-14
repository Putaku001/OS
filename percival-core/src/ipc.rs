//! Objetos locales a la sesión interactiva. Ningún comando contiene pulsaciones.
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};

use anyhow::{Context, Result, ensure};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Threading::{
    EVENT_MODIFY_STATE, OpenEventW, OpenSemaphoreW, ReleaseSemaphore, SEMAPHORE_MODIFY_STATE,
    SetEvent,
};
#[cfg(feature = "daemon")]
use windows::Win32::{
    Foundation::{ERROR_ALREADY_EXISTS, GetLastError},
    System::Threading::{CreateMutexW, SYNCHRONIZATION_SYNCHRONIZE},
};
use windows::core::HSTRING;

use crate::{Snapshot, shared};

#[derive(Clone)]
pub(crate) struct Names(String);

impl Names {
    pub(crate) fn current() -> Result<Self> {
        let id = std::env::var_os("PERCIVAL_INSTANCE").unwrap_or_else(|| "main".into());
        let id = id.to_str().context("Nombre de instancia no válido")?;
        Self::for_instance(id)
    }

    pub(crate) fn for_instance(id: &str) -> Result<Self> {
        ensure!(
            (1..=48).contains(&id.len())
                && id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b)),
            "PERCIVAL_INSTANCE admite de 1 a 48 letras ASCII, números, guiones o guiones bajos"
        );
        Ok(Self(format!(r"Local\Percival.v1.{id}")))
    }

    pub(crate) fn key(&self, suffix: &str) -> HSTRING {
        HSTRING::from(format!("{}.{suffix}", self.0))
    }

    #[cfg(feature = "daemon")]
    pub(crate) fn instance_lock(&self, role: &str) -> Result<OwnedHandle> {
        let name = self.key(role);
        // El nombre permanece reservado hasta que se cierre el único handle.
        let handle = unsafe { CreateMutexW(None, false, &name) }?;
        let exists = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        let handle = owned(handle);
        ensure!(!exists, "Ya hay una instancia de {role} para esta sesión");
        Ok(handle)
    }
}

// Solo para resultados válidos de Create*/Open*. No admite pseudo-handles.
pub(crate) fn owned(handle: HANDLE) -> OwnedHandle {
    // SAFETY: cada resultado de Win32 se transfiere una sola vez a OwnedHandle.
    unsafe { OwnedHandle::from_raw_handle(handle.0) }
}

pub(crate) fn raw(handle: &OwnedHandle) -> HANDLE {
    HANDLE(handle.as_raw_handle())
}

pub(crate) fn signal(event: &OwnedHandle) -> Result<()> {
    unsafe { SetEvent(raw(event)) }.context("No se pudo notificar el evento de Percival")
}

pub(crate) fn enqueue(toggle: &OwnedHandle) -> Result<()> {
    unsafe { ReleaseSemaphore(raw(toggle), 1, None) }
        .context("No se pudo encolar el cambio de estado")
}

fn stop_name(names: &Names, pid: u32) -> HSTRING {
    names.key(&format!("stop.{pid}"))
}

fn toggle_name(names: &Names, pid: u32) -> HSTRING {
    names.key(&format!("toggle.{pid}"))
}

pub(crate) fn pause_name(names: &Names, pid: u32) -> HSTRING {
    names.key(&format!("pause.{pid}"))
}

fn environment_name(names: &Names, pid: u32, stellar: bool) -> HSTRING {
    let target = if stellar { "stellar" } else { "percival" };
    names.key(&format!("{target}.{pid}"))
}

#[cfg(feature = "daemon")]
pub(crate) use server::{ModeRequest, Request, Server};

#[cfg(feature = "daemon")]
mod server {
    use super::*;
    use anyhow::bail;
    use std::sync::Arc;
    use windows::Win32::Foundation::{WAIT_FAILED, WAIT_OBJECT_0, WAIT_TIMEOUT};
    use windows::Win32::System::Threading::{
        CreateEventW, CreateSemaphoreW, INFINITE, WaitForMultipleObjects,
    };

    pub(crate) enum Request {
        Stop,
        Toggle,
        Pause,
    }

    pub(crate) enum ModeRequest {
        Start,
        Return,
        Inspect,
        Exit,
    }

    pub(crate) struct Server {
        pub(crate) stop: Arc<OwnedHandle>,
        toggle: OwnedHandle,
        pause: OwnedHandle,
        changed: OwnedHandle,
        launch: OwnedHandle,
        back: OwnedHandle,
        owner: Option<OwnedHandle>,
        data: shared::Publisher,
        // Se destruye al final, una vez retirados los canales.
        _instance: OwnedHandle,
    }

    impl Server {
        pub(crate) fn bind(names: &Names, owner: Option<OwnedHandle>) -> Result<Self> {
            let instance = names.instance_lock("daemon")?;
            let pid = std::process::id();
            let stop = owned(unsafe { CreateEventW(None, true, false, &stop_name(names, pid)) }?);
            // El semáforo cuenta solicitudes incluso si llegan dos antes de que despierte el demonio.
            let toggle = owned(unsafe { CreateSemaphoreW(None, 0, 64, &toggle_name(names, pid)) }?);
            Ok(Self {
                stop: Arc::new(stop),
                toggle,
                pause: owned(unsafe { CreateEventW(None, false, false, &pause_name(names, pid)) }?),
                changed: crate::updates::change_event(names)?,
                launch: owned(unsafe {
                    CreateEventW(None, false, false, &environment_name(names, pid, true))
                }?),
                back: owned(unsafe {
                    CreateEventW(None, false, false, &environment_name(names, pid, false))
                }?),
                owner,
                data: shared::Publisher::create(names)?,
                _instance: instance,
            })
        }

        pub(crate) fn publish(&self, state: &Snapshot) -> Result<()> {
            self.data.write(state)?;
            // El lector solo despierta cuando la página completa ya está disponible.
            signal(&self.changed)
        }

        pub(crate) fn wait(&self) -> Result<Request> {
            let mut events = vec![raw(&self.stop), raw(&self.toggle), raw(&self.pause)];
            if let Some(owner) = &self.owner {
                events.push(raw(owner));
            }
            match unsafe { WaitForMultipleObjects(&events, false, INFINITE) } {
                WAIT_OBJECT_0 => Ok(Request::Stop),
                n if n.0 == WAIT_OBJECT_0.0 + 1 => Ok(Request::Toggle),
                n if n.0 == WAIT_OBJECT_0.0 + 2 => Ok(Request::Pause),
                n if n.0 == WAIT_OBJECT_0.0 + 3 => Ok(Request::Stop),
                WAIT_FAILED => Err(windows::core::Error::from_thread()).context("Espera de IPC"),
                n => bail!("Resultado de espera desconocido {n:?}"),
            }
        }

        pub(crate) fn mode_request(&self, running: bool) -> Result<ModeRequest> {
            let events = [raw(&self.stop), raw(&self.back), raw(&self.launch)];
            let timeout = if running { 200 } else { INFINITE };
            match unsafe { WaitForMultipleObjects(&events, false, timeout) } {
                WAIT_OBJECT_0 => Ok(ModeRequest::Exit),
                n if n.0 == WAIT_OBJECT_0.0 + 1 => Ok(ModeRequest::Return),
                n if n.0 == WAIT_OBJECT_0.0 + 2 => Ok(ModeRequest::Start),
                WAIT_TIMEOUT => Ok(ModeRequest::Inspect),
                WAIT_FAILED => {
                    Err(windows::core::Error::from_thread()).context("Espera del entorno")
                }
                n => bail!("Resultado de entorno desconocido {n:?}"),
            }
        }
    }
}

/// Cliente de la sesión actual. No conserva vistas ni mantiene vivo al demonio.
pub struct Client {
    pub(crate) names: Names,
    pub(crate) pid: u32,
}

impl Client {
    pub fn connect() -> Result<Self> {
        Self::connect_with_names(&Names::current()?)
    }

    pub(crate) fn connect_with_names(names: &Names) -> Result<Self> {
        let pid = shared::read(names)
            .context("No hay un demonio Percival disponible")?
            .pid;
        Ok(Self {
            names: names.clone(),
            pid,
        })
    }

    pub fn status(&self) -> Result<Snapshot> {
        let state = shared::read(&self.names)?;
        ensure!(
            state.pid == self.pid,
            "Percival se reinició. Vuelve a conectar"
        );
        Ok(state)
    }

    pub(crate) fn sender(&self) -> Result<OwnedHandle> {
        let name = toggle_name(&self.names, self.pid);
        let handle = unsafe { OpenSemaphoreW(SEMAPHORE_MODIFY_STATE, false, &name) }?;
        Ok(owned(handle))
    }

    #[cfg(feature = "daemon")]
    pub(crate) fn shutdown_event(&self) -> Result<OwnedHandle> {
        let name = stop_name(&self.names, self.pid);
        let handle = unsafe { OpenEventW(SYNCHRONIZATION_SYNCHRONIZE, false, &name) }?;
        Ok(owned(handle))
    }

    /// Encola exactamente un cambio. La publicación del estado es asíncrona.
    pub fn toggle(&self) -> Result<()> {
        enqueue(&self.sender()?)
    }

    /// Solicita el destino de forma idempotente. El cambio se confirma en la instantánea.
    pub fn set_stellar(&self, stellar: bool) -> Result<()> {
        let name = environment_name(&self.names, self.pid, stellar);
        let event = owned(unsafe { OpenEventW(EVENT_MODIFY_STATE, false, &name) }?);
        signal(&event)
    }

    pub fn stop(&self) -> Result<()> {
        let name = stop_name(&self.names, self.pid);
        let event = owned(unsafe { OpenEventW(EVENT_MODIFY_STATE, false, &name) }?);
        signal(&event)
    }
}
