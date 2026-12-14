#![cfg(all(windows, feature = "daemon"))]

use percival_core::{Environment, Observer, ObserverControl, Phase, Snapshot};
use std::ffi::OsString;
use std::fs;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{
    CREATE_NO_WINDOW, GetExitCodeProcess, OpenProcess, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
    QueryFullProcessImageNameW, TerminateProcess, WaitForSingleObject,
};
use windows::core::{GUID, PWSTR};

const CORE: &str = env!("CARGO_BIN_EXE_percival-core");
const MOCK: &str = "stellar-mock.exe";
const TIMEOUT: Duration = Duration::from_secs(15);

/// Mantener abierto el handle verificado descarta una reutilización del PID
/// entre la lectura de la memoria compartida y la simulación de caída.
struct Simulator {
    process: OwnedHandle,
    pid: u32,
}

impl Simulator {
    fn verify(pid: u32, directory: &Path) -> Self {
        let rights = PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE;
        let process = unsafe { OpenProcess(rights, false, pid) }.unwrap();
        let process = unsafe { OwnedHandle::from_raw_handle(process.0) };
        let mut image = vec![0u16; 32_768];
        let mut len = image.len() as u32;
        unsafe {
            QueryFullProcessImageNameW(
                HANDLE(process.as_raw_handle()),
                PROCESS_NAME_WIN32,
                PWSTR(image.as_mut_ptr()),
                &mut len,
            )
        }
        .unwrap();
        let actual = PathBuf::from(OsString::from_wide(&image[..len as usize]));
        assert_eq!(
            actual.canonicalize().unwrap(),
            directory.join(MOCK).canonicalize().unwrap()
        );
        Self { process, pid }
    }

    fn crash(&self) {
        unsafe { TerminateProcess(HANDLE(self.process.as_raw_handle()), 73) }.unwrap();
        self.expect_exit(73);
    }

    fn expect_exit(&self, expected: u32) {
        let handle = HANDLE(self.process.as_raw_handle());
        assert_eq!(unsafe { WaitForSingleObject(handle, 5_000) }, WAIT_OBJECT_0);
        let mut code = 0;
        unsafe { GetExitCodeProcess(handle, &mut code) }.unwrap();
        assert_eq!(code, expected);
    }
}

struct Scenario {
    id: String,
    dir: PathBuf,
    daemon: Child,
    updates: mpsc::Receiver<Option<Snapshot>>,
}

impl Scenario {
    fn start(freeze: bool) -> (Self, ObserverControl, thread::JoinHandle<()>) {
        let mock = Path::new(CORE).with_file_name(MOCK);
        assert!(mock.is_file(), "Ejecuta cargo build --workspace primero");
        let id = format!("mode-{:032x}", GUID::new().unwrap().to_u128());
        let dir = std::env::temp_dir().join(&id);
        fs::create_dir(&dir).unwrap();
        let core = dir.join("percival-core.exe");
        fs::copy(CORE, &core).unwrap();
        fs::copy(mock, dir.join(MOCK)).unwrap();
        let (observer, control) = Observer::for_instance(&id).unwrap();
        let (tx, updates) = mpsc::channel();
        let reader = thread::spawn(move || {
            observer
                .run_ui(|state| {
                    let _ = tx.send(state);
                })
                .unwrap();
        });
        let daemon = Command::new(core)
            .arg("daemon")
            .creation_flags(CREATE_NO_WINDOW.0)
            .env("PERCIVAL_INSTANCE", &id)
            .env("STELLAR_MOCK_FREEZE", if freeze { "1" } else { "0" })
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let scenario = Self {
            id,
            dir,
            daemon,
            updates,
        };
        let initial = scenario.await_state(|s| s.environment == Environment::Percival);
        assert_eq!(initial.phase, Phase::Idle);
        assert!(initial.stellar_pid.is_none());
        (scenario, control, reader)
    }

    fn await_state(&self, ready: impl Fn(&Snapshot) -> bool) -> Snapshot {
        let deadline = Instant::now() + TIMEOUT;
        loop {
            let state = self
                .updates
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .expect("Sin respuesta del observador")
                .expect("Se perdió la conexión con Percival");
            assert_eq!(state.pid, self.daemon.id());
            if ready(&state) {
                return state;
            }
            assert_ne!(state.environment, Environment::Crashed, "{state:?}");
            assert_ne!(state.phase, Phase::Fault, "{state:?}");
            assert!(Instant::now() < deadline, "{state:?}");
        }
    }

    fn command(&self, command: &str) {
        let status = Command::new(CORE)
            .arg(command)
            .creation_flags(CREATE_NO_WINDOW.0)
            .env("PERCIVAL_INSTANCE", &self.id)
            .status()
            .unwrap();
        assert!(status.success());
    }

    fn launch(&self, control: &ObserverControl) -> Simulator {
        control.set_stellar(true).unwrap();
        let starting = self.await_state(|s| s.environment == Environment::Starting);
        let ready = self.await_state(|s| s.environment == Environment::Stellar);
        assert_eq!(ready.stellar_pid, starting.stellar_pid);
        assert!(ready.revision > starting.revision);
        Simulator::verify(ready.stellar_pid.unwrap(), &self.dir)
    }

    fn return_to_desktop(&self, control: &ObserverControl, child: Simulator) {
        control.set_stellar(false).unwrap();
        let desktop = self.await_state(|s| s.environment == Environment::Percival);
        assert!(desktop.stellar_pid.is_none());
        child.expect_exit(0);
    }

    fn stop(mut self, control: ObserverControl, reader: thread::JoinHandle<()>) {
        self.command("stop");
        assert!(self.updates.recv_timeout(TIMEOUT).unwrap().is_none());
        let deadline = Instant::now() + TIMEOUT;
        drop(control);
        while !reader.is_finished() || self.daemon.try_wait().unwrap().is_none() {
            assert!(Instant::now() < deadline, "Cierre incompleto");
            thread::sleep(Duration::from_millis(25));
        }
        reader.join().unwrap();
        assert!(self.daemon.wait().unwrap().success());
    }
}

impl Drop for Scenario {
    fn drop(&mut self) {
        if let Ok(None) = self.daemon.try_wait() {
            let _ = self.daemon.kill();
            let _ = self.daemon.wait();
        }
        // El hijo observa la salida del supervisor también si una aserción falla.
        for _ in 0..40 {
            let _ = fs::remove_file(self.dir.join(MOCK));
            let _ = fs::remove_file(self.dir.join("percival-core.exe"));
            if fs::remove_dir(&self.dir).is_ok() {
                return;
            }
            thread::sleep(Duration::from_millis(25));
        }
    }
}

#[test]
#[ignore = "requiere cargo build --workspace"]
fn switching_and_recovering_does_not_require_telemetry() {
    let (scenario, control, reader) = Scenario::start(false);
    let first = scenario.launch(&control);
    scenario.command("toggle");
    let active = scenario.await_state(|s| s.phase == Phase::Active);
    assert_eq!(active.environment, Environment::Stellar);
    assert_eq!(active.stellar_pid, Some(first.pid));
    assert!(active.metrics.is_some());
    control.pause().unwrap();
    let paused = scenario.await_state(|s| s.phase == Phase::Idle);
    assert_eq!(paused.environment, Environment::Stellar);
    assert!(paused.metrics.is_none());
    first.crash();
    let crashed = scenario.await_state(|s| s.environment == Environment::Crashed);
    assert!(crashed.stellar_pid.is_none());
    assert_eq!(crashed.phase, Phase::Idle);
    let second = scenario.launch(&control);
    assert_ne!(first.pid, second.pid);
    scenario.return_to_desktop(&control, second);
    scenario.stop(control, reader);
}

#[cfg(debug_assertions)]
#[test]
#[ignore = "requiere cargo build --workspace"]
fn silent_heartbeat_triggers_watchdog_and_allows_restart() {
    let (scenario, control, reader) = Scenario::start(true);
    let frozen = scenario.launch(&control);
    let crashed = scenario.await_state(|s| s.environment == Environment::Crashed);
    assert!(crashed.stellar_pid.is_none());
    frozen.expect_exit(0);
    let healthy = scenario.launch(&control);
    assert_ne!(frozen.pid, healthy.pid);
    // Supera el umbral de tres segundos. Los latidos de un hijo sano no
    // publican muestras de telemetría ni repintados en la interfaz.
    assert!(matches!(
        scenario.updates.recv_timeout(Duration::from_millis(3_500)),
        Err(mpsc::RecvTimeoutError::Timeout)
    ));
    scenario.return_to_desktop(&control, healthy);
    scenario.stop(control, reader);
}
