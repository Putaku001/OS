//! Notificaciones nativas del último estado de la sesión.
use crate::ipc::{Names, owned, pause_name, raw, signal};
use crate::{Client, Snapshot, shared};
use anyhow::{Context, Result, bail};
use std::os::windows::io::OwnedHandle;
use std::sync::Arc;
use windows::Win32::Foundation::{WAIT_FAILED, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows::Win32::System::Threading::{
    CreateEventW, EVENT_MODIFY_STATE, INFINITE, OpenEventW, OpenProcess, PROCESS_SYNCHRONIZE,
    WaitForMultipleObjects,
};

// El primer extremo crea el evento. Así MBS puede arrancar antes que el demonio.
pub(crate) fn change_event(names: &Names) -> Result<OwnedHandle> {
    Ok(owned(unsafe {
        CreateEventW(None, false, false, &names.key("changed"))
    }?))
}

struct Commands {
    cancel: OwnedHandle,
    pause: OwnedHandle,
    launch: OwnedHandle,
    back: OwnedHandle,
}

/// Extremo de la interfaz. Al soltarlo se despierta y termina el lector.
pub struct ObserverControl(Arc<Commands>);

impl ObserverControl {
    pub fn pause(&self) -> Result<()> {
        signal(&self.0.pause)
    }

    pub fn set_stellar(&self, enabled: bool) -> Result<()> {
        signal(if enabled {
            &self.0.launch
        } else {
            &self.0.back
        })
    }
}

impl Drop for ObserverControl {
    fn drop(&mut self) {
        let _ = signal(&self.0.cancel);
    }
}

/// Lector de la interfaz de MBS. Usa un observador por instancia de Percival.
pub struct Observer {
    names: Names,
    commands: Arc<Commands>,
}

impl Observer {
    pub fn open() -> Result<(Self, ObserverControl)> {
        Self::with_names(Names::current()?)
    }

    pub fn for_instance(id: &str) -> Result<(Self, ObserverControl)> {
        Self::with_names(Names::for_instance(id)?)
    }

    fn with_names(names: Names) -> Result<(Self, ObserverControl)> {
        let commands = Arc::new(Commands {
            cancel: owned(unsafe { CreateEventW(None, true, false, None) }?),
            pause: owned(unsafe { CreateEventW(None, false, false, None) }?),
            launch: owned(unsafe { CreateEventW(None, false, false, None) }?),
            back: owned(unsafe { CreateEventW(None, false, false, None) }?),
        });
        let control = ObserverControl(commands.clone());
        Ok((Self { names, commands }, control))
    }

    /// Bloquea el hilo llamador. Nunca espera con el mapa o el mutex de publicación abiertos.
    pub fn run(self, notify: impl FnMut(Option<Snapshot>)) -> Result<()> {
        self.listen(false, notify)
    }

    /// Incluye las transiciones de entorno aun con el muestreo en pausa.
    pub fn run_ui(self, notify: impl FnMut(Option<Snapshot>)) -> Result<()> {
        self.listen(true, notify)
    }

    fn listen(self, modes: bool, mut notify: impl FnMut(Option<Snapshot>)) -> Result<()> {
        let changed = change_event(&self.names)?;
        let mut last = None;
        loop {
            // Leer después de crear el evento también cubre el inicio con Percival activo.
            let snapshot = shared::read(&self.names).ok().filter(|s| {
                if modes {
                    s.phase != crate::Phase::Stopping
                } else {
                    s.phase.overlay_visible()
                }
            });
            let active = snapshot.as_ref().is_some_and(|s| s.phase.overlay_visible());
            let session = snapshot.as_ref().and_then(|s| {
                let process =
                    owned(unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, s.pid) }.ok()?);
                let pause = unsafe {
                    OpenEventW(EVENT_MODIFY_STATE, false, &pause_name(&self.names, s.pid))
                }
                .ok()
                .map(owned);
                Some((process, pause, s.pid))
            });
            let snapshot = snapshot.filter(|_| session.is_some());
            let key = snapshot.as_ref().map(|s| (s.pid, s.revision));
            if last != key {
                last = key;
                notify(snapshot);
            }

            let mut handles = vec![
                raw(&self.commands.cancel),
                raw(&changed),
                raw(&self.commands.pause),
                raw(&self.commands.launch),
                raw(&self.commands.back),
            ];
            let mut timeout = INFINITE;
            if let Some((process, pause, _)) = &session {
                handles.push(raw(process));
                // Compatibilidad con un demonio anterior ya activo y sin evento de cambios.
                if active && pause.is_none() {
                    timeout = 1000;
                }
            }
            let result = unsafe { WaitForMultipleObjects(&handles, false, timeout) };
            match result {
                WAIT_OBJECT_0 => return Ok(()),
                WAIT_TIMEOUT => continue,
                n if n.0 == WAIT_OBJECT_0.0 + 1 => continue,
                n if n.0 == WAIT_OBJECT_0.0 + 2 => {
                    if let Some((_, pause, pid)) = &session {
                        if let Some(event) = pause {
                            signal(event)?;
                        } else {
                            let client = Client {
                                names: self.names.clone(),
                                pid: *pid,
                            };
                            if client.status().is_ok_and(|s| s.phase.overlay_visible()) {
                                let _ = client.toggle();
                            }
                        }
                    }
                }
                n if n.0 == WAIT_OBJECT_0.0 + 3 || n.0 == WAIT_OBJECT_0.0 + 4 => {
                    let launch = n.0 == WAIT_OBJECT_0.0 + 3;
                    let sent = Client::connect_with_names(&self.names)
                        .and_then(|client| client.set_stellar(launch));
                    if sent.is_err() {
                        notify(None);
                    }
                }
                n if n.0 == WAIT_OBJECT_0.0 + 5 => {
                    // Cierre inesperado: el proceso desaparece sin publicar Stopping.
                    notify(None);
                    last = None;
                }
                WAIT_FAILED => {
                    return Err(windows::core::Error::from_thread()).context("Espera de Percival");
                }
                _ => bail!("Resultado inesperado al esperar el estado {result:?}"),
            }
        }
    }
}
