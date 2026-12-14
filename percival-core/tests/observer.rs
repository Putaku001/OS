#![cfg(all(windows, feature = "daemon"))]

use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use percival_core::{Observer, Phase, Snapshot};

const TIMEOUT: Duration = Duration::from_secs(10);
type Updates = Receiver<Option<Snapshot>>;

// Solo se conservan handles de procesos iniciados por esta prueba.
struct Process(Child);

impl Process {
    fn spawn(instance: &str, role: &str) -> Self {
        Self(
            Command::new(env!("CARGO_BIN_EXE_percival-core"))
                .arg(role)
                .env("PERCIVAL_INSTANCE", instance)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap(),
        )
    }

    fn wait(&mut self) -> ExitStatus {
        let deadline = Instant::now() + TIMEOUT;
        loop {
            if let Some(status) = self.0.try_wait().unwrap() {
                return status;
            }
            assert!(
                Instant::now() < deadline,
                "Tiempo agotado para PID {}",
                self.0.id()
            );
            thread::sleep(Duration::from_millis(15));
        }
    }

    fn daemon(instance: &str) -> Self {
        let mut host = Self::spawn(instance, "daemon");
        let deadline = Instant::now() + TIMEOUT;
        while !Self::spawn(instance, "status").wait().success() {
            assert!(
                host.0.try_wait().unwrap().is_none(),
                "Salida prematura del demonio"
            );
            assert!(Instant::now() < deadline, "No se publicó el estado inicial");
            thread::sleep(Duration::from_millis(50));
        }
        host
    }

    fn activate(&self, instance: &str, updates: &Updates) {
        assert!(Self::spawn(instance, "toggle").wait().success());
        let deadline = Instant::now() + TIMEOUT;
        loop {
            let snapshot = updates
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .unwrap()
                .expect("El overlay se ocultó durante el arranque");
            assert_eq!(snapshot.pid, self.0.id());
            assert!(snapshot.phase.overlay_visible());
            if snapshot.phase == Phase::Active {
                let sample = snapshot.metrics.unwrap();
                assert!((0.0..=100.0).contains(&sample.cpu_percent));
                assert!(sample.total_memory_bytes > 0);
                assert!(sample.used_memory_bytes <= sample.total_memory_bytes);
                return;
            }
            assert!(Instant::now() < deadline, "Muestreo sin primera lectura");
        }
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        if let Ok(None) = self.0.try_wait() {
            let _ = self.0.kill();
        }
    }
}

fn expect_hidden(updates: &Updates) {
    let deadline = Instant::now() + TIMEOUT;
    // Una última muestra puede estar en tránsito cuando se solicita la pausa.
    while updates
        .recv_timeout(deadline.saturating_duration_since(Instant::now()))
        .unwrap()
        .is_some()
    {
        assert!(Instant::now() < deadline);
    }
}

fn expect_quiet(updates: &Updates, millis: u64) {
    assert!(matches!(
        updates.recv_timeout(Duration::from_millis(millis)),
        Err(RecvTimeoutError::Timeout)
    ));
}

#[test]
fn observer_handles_pause_exit_and_restart_without_polling_the_ui() {
    let id = format!("observer-test-{}", std::process::id());
    let (observer, control) = Observer::for_instance(&id).unwrap();
    let (tx, updates) = mpsc::channel();
    let worker = thread::spawn(move || {
        observer.run(|value| {
            let _ = tx.send(value);
        })
    });
    expect_quiet(&updates, 100);

    let mut host = Process::daemon(&id);
    expect_quiet(&updates, 100);
    host.activate(&id, &updates);
    control.pause().unwrap();
    expect_hidden(&updates);
    control.pause().unwrap();
    expect_quiet(&updates, 1200);

    host.activate(&id, &updates);
    host.0.kill().unwrap();
    assert!(!host.wait().success());
    expect_hidden(&updates);
    drop(host);

    let mut restarted = Process::daemon(&id);
    restarted.activate(&id, &updates);
    assert!(Process::spawn(&id, "stop").wait().success());
    assert!(restarted.wait().success());
    expect_hidden(&updates);
    expect_quiet(&updates, 100);

    // Ya no existe demonio ni llegará otro evento de publicación.
    drop(control);
    let deadline = Instant::now() + Duration::from_secs(3);
    while !worker.is_finished() {
        assert!(
            Instant::now() < deadline,
            "El lector no respondió a la cancelación"
        );
        thread::sleep(Duration::from_millis(10));
    }
    worker.join().unwrap().unwrap();
}
