//! El bucle IPC permanece disponible mientras Windows prepara sus contadores.
#[cfg(debug_assertions)]
use std::io::{self, Write};
use std::os::windows::io::OwnedHandle;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::ipc::{ModeRequest, Request, Server, signal};
use crate::stellar::Session;
use crate::telemetry::{SAMPLE_INTERVAL, Sampler};
use crate::{Environment, Phase, Snapshot};
use anyhow::{Result, anyhow};

pub(crate) struct StopOnExit<'a>(pub &'a OwnedHandle);

impl Drop for StopOnExit<'_> {
    fn drop(&mut self) {
        // Despierta al anfitrión también si falla un hilo después de iniciar.
        let _ = signal(self.0);
    }
}

struct Runtime<'a> {
    server: &'a Server,
    state: Mutex<Snapshot>,
    changed: Condvar,
    // La publicación de un cambio de entorno no invalida el muestreo actual.
    generation: AtomicU64,
}

impl Runtime<'_> {
    fn lock(&self) -> Result<MutexGuard<'_, Snapshot>> {
        self.state
            .lock()
            .map_err(|_| anyhow!("Estado de telemetría interrumpido"))
    }

    /// El hilo del hook no escribe en consola. Solo anunciamos cambios publicados
    /// por el demonio, una vez por gesto, aunque el muestreo siga actualizándose.
    fn transition(&self, state: &mut Snapshot, update: impl FnOnce(&mut Snapshot)) -> Result<()> {
        #[cfg(debug_assertions)]
        let was_visible = state.phase.overlay_visible();
        update(state);
        self.generation.fetch_add(1, Ordering::Relaxed);
        state.publish(self.server)?;
        #[cfg(debug_assertions)]
        if state.phase.overlay_visible() != was_visible {
            let message = if state.phase.overlay_visible() {
                "[Percival] Overlay ACTIVADO"
            } else {
                "[Percival] Overlay DESACTIVADO"
            };
            // La pérdida de una consola redirigida no debe interrumpir el IPC.
            let mut out = io::stdout().lock();
            let _ = writeln!(out, "{message}").and_then(|_| out.flush());
        }
        Ok(())
    }

    fn environment(&self, environment: Environment, session: Option<&Session>) -> Result<()> {
        let mut state = self.lock()?;
        if state.phase == Phase::Stopping {
            return Ok(());
        }
        state.environment = environment;
        state.stellar_pid = session.map(Session::pid);
        state.publish(self.server)
    }

    /// La espera de arranque y el cierre del hijo nunca ocupan el mutex de la página.
    fn supervise(&self) -> Result<()> {
        let _exit = StopOnExit(&self.server.stop);
        let mut session: Option<Session> = None;
        let mut ready = false;
        loop {
            match self.server.mode_request(session.is_some())? {
                ModeRequest::Exit => {
                    if let Some(mut child) = session.take() {
                        child.shutdown()?;
                    }
                    return Ok(());
                }
                ModeRequest::Start if session.is_none() => {
                    ready = false;
                    match Session::start() {
                        Ok(child) => {
                            self.environment(Environment::Starting, Some(&child))?;
                            session = Some(child);
                        }
                        Err(_) => self.environment(Environment::Crashed, None)?,
                    }
                }
                ModeRequest::Return => {
                    if let Some(mut child) = session.take() {
                        self.environment(Environment::Stopping, Some(&child))?;
                        if child.shutdown().is_err() {
                            self.environment(Environment::Crashed, None)?;
                            continue;
                        }
                    }
                    self.environment(Environment::Percival, None)?;
                }
                ModeRequest::Start | ModeRequest::Inspect => {
                    let Some(child) = session.as_mut() else {
                        continue;
                    };
                    match child.poll() {
                        Ok(true) if !ready => {
                            ready = true;
                            self.environment(Environment::Stellar, Some(child))?;
                        }
                        Ok(_) => {}
                        Err(_) => {
                            self.environment(Environment::Crashed, None)?;
                            drop(session.take());
                        }
                    }
                }
            }
        }
    }

    fn dispatch(&self) -> Result<()> {
        loop {
            let request = self.server.wait()?;
            if matches!(request, Request::Stop) {
                return Ok(());
            }
            let mut state = self.lock()?;
            // Una X tardía nunca debe reactivar la telemetría tras pulsar el atajo.
            if matches!(request, Request::Pause) && !state.phase.overlay_visible() {
                continue;
            }
            let next = if state.phase.overlay_visible() {
                Phase::Idle
            } else {
                Phase::WarmingUp
            };
            self.transition(&mut state, |s| s.reset(next))?;
            self.changed.notify_one();
        }
    }

    fn sample_loop(&self) -> Result<()> {
        let _exit = StopOnExit(&self.server.stop);
        loop {
            let state = self
                .changed
                .wait_while(self.lock()?, |s| {
                    matches!(s.phase, Phase::Idle | Phase::Fault)
                })
                .map_err(|_| anyhow!("Se interrumpió la espera de activación"))?;
            if state.phase == Phase::Stopping {
                return Ok(());
            }
            let revision = self.generation.load(Ordering::Relaxed);
            drop(state);

            self.sample_session(revision)?;
        }
    }

    fn sample_session(&self, revision: u64) -> Result<()> {
        // El arranque puede tardar. Una pausa recibida mientras tanto invalida la revisión.
        let mut sampler = match Sampler::start() {
            Ok(sampler) => sampler,
            Err(error) => {
                let mut state = self.lock()?;
                if self.generation.load(Ordering::Relaxed) == revision {
                    self.transition(&mut state, |s| s.failure(error))?;
                }
                return Ok(());
            }
        };
        loop {
            let (state, _) = self
                .changed
                .wait_timeout_while(self.lock()?, SAMPLE_INTERVAL, |_| {
                    self.generation.load(Ordering::Relaxed) == revision
                })
                .map_err(|_| anyhow!("Se interrumpió la espera de la muestra"))?;
            if self.generation.load(Ordering::Relaxed) != revision {
                return Ok(());
            }
            drop(state);
            let reading = sampler.sample();
            let mut state = self.lock()?;
            if self.generation.load(Ordering::Relaxed) != revision {
                return Ok(());
            }
            match reading {
                Ok(metrics) => {
                    state.phase = Phase::Active;
                    state.metrics = Some(metrics);
                    state.sampled_at_ms = Some(
                        SystemTime::now()
                            .duration_since(UNIX_EPOCH)?
                            .as_millis()
                            .try_into()?,
                    );
                }
                Err(error) => {
                    return self.transition(&mut state, |s| s.failure(error));
                }
            }
            state.publish(self.server)?;
        }
    }
}

pub(crate) fn serve(server: &Server) -> Result<()> {
    let runtime = Runtime {
        server,
        state: Mutex::new(Snapshot::idle()),
        changed: Condvar::new(),
        generation: AtomicU64::new(0),
    };
    runtime.lock()?.publish(server)?;
    #[cfg(debug_assertions)]
    eprintln!("Percival listo. Telemetría en pausa. Ctrl + C para salir.");
    std::thread::scope(|scope| {
        let _exit = StopOnExit(&server.stop);
        let supervisor = std::thread::Builder::new()
            .name("stellar-supervisor".into())
            .spawn_scoped(scope, || runtime.supervise())?;
        let worker = std::thread::Builder::new()
            .name("percival-sampler".into())
            .spawn_scoped(scope, || runtime.sample_loop())?;
        let result = runtime.dispatch();
        let stop = signal(&server.stop);
        let shutdown = {
            let mut state = runtime.lock()?;
            let result = runtime.transition(&mut state, |s| s.reset(Phase::Stopping));
            runtime.changed.notify_one();
            result
        };
        worker
            .join()
            .map_err(|_| anyhow!("Falló el hilo de telemetría"))??;
        supervisor
            .join()
            .map_err(|_| anyhow!("Falló el supervisor de Stellar"))??;
        result.and(stop).and(shutdown)
    })
}
