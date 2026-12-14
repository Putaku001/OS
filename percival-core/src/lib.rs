//! API local de Percival para hosts de Windows. El cliente solo solicita
//! operaciones de telemetría y copia el último estado publicado.
#![cfg(windows)]

#[cfg(feature = "daemon")]
mod chord;
#[cfg(feature = "daemon")]
mod hook;
mod ipc;
#[cfg(feature = "daemon")]
mod runtime;
mod shared;
pub mod stellar;
#[cfg(feature = "daemon")]
mod telemetry;
mod updates;

pub use ipc::Client;
pub use updates::{Observer, ObserverControl};

#[cfg(feature = "daemon")]
use std::os::windows::io::OwnedHandle;
#[cfg(feature = "daemon")]
use std::sync::{Arc, mpsc};

#[cfg(feature = "daemon")]
use anyhow::{Context, Result, anyhow};
#[cfg(feature = "daemon")]
use ipc::{Names, Server, owned, signal};
#[cfg(feature = "daemon")]
use runtime::{StopOnExit, serve};
use serde::{Deserialize, Serialize};
#[cfg(feature = "daemon")]
use windows::Win32::System::Threading::CreateEventW;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Idle,
    WarmingUp,
    Active,
    Fault,
    Stopping,
}

impl Phase {
    pub fn overlay_visible(self) -> bool {
        matches!(self, Self::WarmingUp | Self::Active)
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Metrics {
    pub cpu_percent: f32,
    pub used_memory_bytes: u64,
    pub total_memory_bytes: u64,
    pub logical_cpus: u32,
    #[serde(default)]
    pub gpu_percent: Option<f32>,
    #[serde(default)]
    pub fps: Option<f32>,
    #[serde(default)]
    pub refresh_hz: Option<f32>,
}

#[derive(Default, Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Environment {
    #[default]
    Percival,
    Starting,
    Stellar,
    Stopping,
    Crashed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snapshot {
    #[serde(default)]
    pub environment: Environment,
    #[serde(default)]
    pub stellar_pid: Option<u32>,
    pub pid: u32,
    pub phase: Phase,
    pub revision: u64,
    pub sampled_at_ms: Option<u64>,
    pub metrics: Option<Metrics>,
    pub error: Option<String>,
}

#[cfg(feature = "daemon")]
impl Snapshot {
    fn idle() -> Self {
        Self {
            environment: Environment::Percival,
            stellar_pid: None,
            pid: std::process::id(),
            phase: Phase::Idle,
            revision: 0,
            sampled_at_ms: None,
            metrics: None,
            error: None,
        }
    }

    fn reset(&mut self, phase: Phase) {
        self.phase = phase;
        self.sampled_at_ms = None;
        self.metrics = None;
        self.error = None;
    }

    fn publish(&mut self, server: &Server) -> Result<()> {
        self.revision = self.revision.wrapping_add(1);
        server.publish(self)
    }

    fn failure(&mut self, error: anyhow::Error) {
        self.reset(Phase::Fault);
        self.error = Some(format!("{error:#}").chars().take(400).collect());
    }
}

#[cfg(feature = "daemon")]
fn console_stop(event: &Arc<OwnedHandle>) -> Result<()> {
    let stop = Arc::downgrade(event);
    ctrlc::set_handler(move || {
        if let Some(stop) = stop.upgrade() {
            let _ = signal(&stop);
        }
    })
    .context("No se pudo registrar la salida por Ctrl + C")
}

/// Punto de entrada de consola. Ejecutar una sola vez por proceso.
#[cfg(feature = "daemon")]
pub fn run_daemon(with_hook: bool) -> Result<()> {
    run(with_hook, None)
}

/// El host conserva la propiedad del demonio que lanzó, incluso si termina abruptamente.
#[cfg(feature = "daemon")]
pub fn run_for_host(pid: u32) -> Result<()> {
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE};
    let owner = owned(unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) }?);
    run(true, Some(owner))
}

#[cfg(feature = "daemon")]
fn run(with_hook: bool, owner: Option<OwnedHandle>) -> Result<()> {
    let names = Names::current()?;
    let server = Server::bind(&names, owner)?;
    console_stop(&server.stop)?;
    if !with_hook {
        return serve(&server);
    }

    let stop = Arc::clone(&server.stop);
    let client = Client {
        names,
        pid: std::process::id(),
    };
    let (tx, rx) = mpsc::sync_channel(1);
    let worker = std::thread::Builder::new()
        .name("percival-hotkey".into())
        .spawn(move || {
            let _exit = StopOnExit(&stop);
            hook::listen(client, &stop, || {
                let _ = tx.send(());
            })
        })?;
    let result = rx
        .recv()
        .context("No se inició el atajo")
        .and_then(|()| serve(&server));
    signal(&server.stop)?;
    worker
        .join()
        .map_err(|_| anyhow!("Falló el hilo del atajo"))??;
    result
}

/// Puente independiente. Ctrl + C aquí solo retira el atajo.
#[cfg(feature = "daemon")]
pub fn run_hook() -> Result<()> {
    let client = Client::connect()?;
    let cancel = Arc::new(owned(unsafe { CreateEventW(None, true, false, None) }?));
    console_stop(&cancel)?;
    hook::listen(client, &cancel, || {
        #[cfg(debug_assertions)]
        eprintln!("Win + Ctrl conectado. Ctrl + C para salir.")
    })
}
