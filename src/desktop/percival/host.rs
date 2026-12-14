//! Propiedad del proceso limitada al hijo creado desde esta instancia de MBS.
use percival_core::Client;
use std::os::windows::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

pub(super) struct Host(Child);

impl Host {
    pub(super) fn start_if_missing() -> std::io::Result<Option<Self>> {
        if Client::connect().is_ok() {
            return Ok(None);
        }
        let bin = std::env::current_exe()?.with_file_name("percival-core.exe");
        // El mutex del demonio resuelve la carrera de dos arranques simultáneos.
        let child = Command::new(bin)
            .arg("host")
            .env("PERCIVAL_HOST_PID", std::process::id().to_string())
            .creation_flags(CREATE_NO_WINDOW.0)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        Ok(Some(Self(child)))
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        // También cubre cerrar MBS antes de publicarse la primera página IPC.
        // El demonio espera además el handle del host ante una salida inesperada.
        let until = Instant::now() + Duration::from_secs(4);
        let mut stopping = false;
        while Instant::now() < until && matches!(self.0.try_wait(), Ok(None)) {
            if !stopping {
                if let Ok(client) = Client::connect() {
                    if client.status().is_ok_and(|state| state.pid == self.0.id()) {
                        stopping = client.stop().is_ok();
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    }
}
