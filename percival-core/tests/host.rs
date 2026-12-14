#![cfg(all(windows, feature = "daemon"))]

use std::io::{BufRead, BufReader, Read};
use std::process::{Child, Command, Output, Stdio};
use std::sync::mpsc;
use std::thread::sleep;
use std::time::{Duration, Instant};

use percival_core::{Phase, Snapshot};

struct Host {
    instance: String,
    child: Child,
}

fn command(instance: &str, role: &str) -> Command {
    let mut process = Command::new(env!("CARGO_BIN_EXE_percival-core"));
    process
        .arg(role)
        .env("PERCIVAL_INSTANCE", instance)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    process
}

fn check(result: Output) -> Vec<u8> {
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    result.stdout
}

impl Host {
    fn start(mode: &str) -> Self {
        let instance = format!("test-{}-{mode}", std::process::id());
        let child = command(&instance, mode).spawn().unwrap();
        let mut host = Self { instance, child };
        host.wait_for(Phase::Idle, 1);
        host
    }

    fn request(&self, op: &str) -> Output {
        command(&self.instance, op).output().unwrap()
    }

    fn await_exit(&mut self) {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(code) = self.child.try_wait().unwrap() {
                assert!(code.success(), "Cierre fallido {code}");
                return;
            }
            assert!(Instant::now() < deadline, "El proceso no terminó");
            sleep(Duration::from_millis(30));
        }
    }

    fn wait_for(&mut self, phase: Phase, revision: u64) -> Snapshot {
        let deadline = Instant::now() + Duration::from_secs(12);
        loop {
            if self.child.try_wait().unwrap().is_some() {
                let mut error = String::new();
                self.child
                    .stderr
                    .take()
                    .unwrap()
                    .read_to_string(&mut error)
                    .unwrap();
                panic!("Salida prematura del host {error}");
            }
            let status = self.request("status");
            if status.status.success() {
                let state: Snapshot = serde_json::from_slice(&status.stdout).unwrap();
                assert_ne!(state.phase, Phase::Fault, "{state:?}");
                if state.phase == phase && state.revision >= revision {
                    return state;
                }
            }
            assert!(
                Instant::now() < deadline,
                "Falta estado {phase:?} revisión {revision} en {status:?}"
            );
            sleep(Duration::from_millis(70));
        }
    }

    fn stop(&mut self) {
        check(self.request("stop"));
        self.await_exit();
        assert!(!self.request("status").status.success());
        assert!(!self.request("toggle").status.success());
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        if self.child.try_wait().ok().flatten().is_none() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

#[test]
fn separate_processes_toggle_real_samples_pause_and_shutdown() {
    let mut host = Host::start("daemon");
    let stdout = host.child.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    let log_reader = std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            if tx.send(line.unwrap()).is_err() {
                break;
            }
        }
    });
    let activated = "[Percival] Overlay ACTIVADO";
    let deactivated = "[Percival] Overlay DESACTIVADO";
    let expect_log = |expected| {
        if cfg!(debug_assertions) {
            assert_eq!(rx.recv_timeout(Duration::from_secs(3)).unwrap(), expected);
        }
    };
    assert!(!host.request("daemon").status.success());
    let idle = host.wait_for(Phase::Idle, 1);
    assert_eq!(idle.pid, host.child.id());
    assert!(idle.metrics.is_none());
    check(host.request("toggle"));
    expect_log(activated);
    let first = host.wait_for(Phase::Active, 3);
    let metrics = first.metrics.unwrap();
    assert!(metrics.logical_cpus > 0 && metrics.total_memory_bytes > 0);
    assert!((0.0..=100.0).contains(&metrics.cpu_percent));
    let next = host.wait_for(Phase::Active, first.revision + 1);
    assert!(next.sampled_at_ms > first.sampled_at_ms);
    check(host.request("toggle"));
    expect_log(deactivated);
    let idle = host.wait_for(Phase::Idle, next.revision + 1);
    assert!(idle.sampled_at_ms.is_none() && idle.metrics.is_none());
    sleep(Duration::from_millis(1150));
    assert_eq!(
        host.wait_for(Phase::Idle, idle.revision).revision,
        idle.revision
    );
    // Dos peticiones mientras se inicializan los contadores deben dejar el host en pausa.
    check(host.request("toggle"));
    check(host.request("toggle"));
    host.wait_for(Phase::Idle, idle.revision + 2);
    expect_log(activated);
    expect_log(deactivated);
    // Detener el demonio con el overlay visible también lo desactiva una sola vez.
    check(host.request("toggle"));
    expect_log(activated);
    host.stop();
    log_reader.join().unwrap();
    expect_log(deactivated);
    assert!(rx.try_recv().is_err());
}

#[test]
#[ignore = "Instala el atajo global durante la prueba en el escritorio interactivo"]
fn combined_host_registers_one_hook_and_releases_it() {
    for _ in 0..2 {
        let mut host = Host::start("run");
        let duplicate = host.request("hook");
        assert!(!duplicate.status.success());
        assert!(String::from_utf8_lossy(&duplicate.stderr).contains("instancia de hook"));
        host.stop();
    }
}
