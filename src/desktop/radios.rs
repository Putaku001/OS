#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Wifi,
    Bluetooth,
}

#[cfg(windows)]
pub(super) use native::{change, complete, read, Runtime};

#[cfg(not(windows))]
pub(super) fn read(_kind: Kind) -> Option<bool> {
    None
}

#[cfg(not(windows))]
pub(super) fn change(_kind: Kind, _enabled: bool) -> Result<bool, &'static str> {
    Err("Control disponible solo en Windows.")
}

#[cfg(windows)]
mod native {
    use super::Kind;
    use std::{
        sync::atomic::{AtomicBool, Ordering},
        sync::mpsc,
        time::{Duration, Instant},
    };
    use windows::{
        core::RuntimeType,
        Devices::Radios::{Radio, RadioAccessStatus, RadioKind, RadioState},
        Foundation::{AsyncOperationCompletedHandler, IAsyncOperation, TypedEventHandler},
        System::{DispatcherQueueController, DispatcherQueueHandler},
        Win32::{
            Foundation::RPC_E_CHANGED_MODE,
            System::WinRT::{
                RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED, RO_INIT_SINGLETHREADED,
                RO_INIT_TYPE,
            },
        },
    };

    static ACCESS_GRANTED: AtomicBool = AtomicBool::new(false);
    const IO_TIMEOUT: Duration = Duration::from_secs(5);

    pub(in super::super) struct Runtime(std::marker::PhantomData<*const ()>);

    impl Runtime {
        pub(in super::super) fn worker() -> Result<Self, &'static str> {
            Self::init(RO_INIT_MULTITHREADED)
        }

        fn init(mode: RO_INIT_TYPE) -> Result<Self, &'static str> {
            // Preserve an existing COM apartment, e.g. eframe's drag-and-drop STA.
            unsafe {
                RoInitialize(mode).or_else(|err| {
                    if err.code() != RPC_E_CHANGED_MODE {
                        return Err(err);
                    }
                    RoInitialize(if mode == RO_INIT_SINGLETHREADED {
                        RO_INIT_MULTITHREADED
                    } else {
                        RO_INIT_SINGLETHREADED
                    })
                })
            }
            .map(|()| Self(std::marker::PhantomData))
            .map_err(|_| "No se pudo iniciar el servicio de Windows.")
        }
    }

    impl Drop for Runtime {
        fn drop(&mut self) {
            // Balance each successful RoInitialize on the same thread.
            unsafe { RoUninitialize() }
        }
    }

    // Only called on workers. Bound the wait even if a driver never responds.
    pub(in super::super) fn complete<T: RuntimeType + 'static>(
        op: IAsyncOperation<T>,
        timeout: Duration,
        failure: &'static str,
    ) -> Result<T, &'static str> {
        let (tx, rx) = mpsc::channel();
        op.SetCompleted(&AsyncOperationCompletedHandler::new(move |_, _| {
            let _ = tx.send(());
            Ok(())
        }))
        .map_err(|_| failure)?;
        if rx.recv_timeout(timeout).is_err() {
            let _ = op.Cancel();
            return Err("Windows tardó demasiado en responder.");
        }
        op.GetResults().map_err(|_| failure)
    }

    fn devices(kind: Kind) -> Result<Vec<Radio>, &'static str> {
        let wanted = match kind {
            Kind::Wifi => RadioKind::WiFi,
            Kind::Bluetooth => RadioKind::Bluetooth,
        };
        let failure = "No se pudieron consultar los adaptadores.";
        let op = Radio::GetRadiosAsync().map_err(|_| failure)?;
        let radios = complete(op, IO_TIMEOUT, failure)?;
        let mut matches = Vec::new();
        for index in 0..radios.Size().map_err(|_| failure)? {
            let radio = radios.GetAt(index).map_err(|_| failure)?;
            if radio.Kind().map_err(|_| failure)? == wanted {
                matches.push(radio);
            }
        }
        if matches.is_empty() {
            return Err(match kind {
                Kind::Wifi => "No se encontró un adaptador Wi-Fi.",
                Kind::Bluetooth => "No se encontró un adaptador Bluetooth.",
            });
        }
        Ok(matches)
    }

    fn state(states: impl IntoIterator<Item = RadioState>) -> Option<bool> {
        let mut off = false;
        let mut unknown = false;
        for state in states {
            match state {
                RadioState::On => return Some(true),
                RadioState::Off | RadioState::Disabled => off = true,
                _ => unknown = true,
            }
        }
        (off && !unknown).then_some(false)
    }

    fn current(radios: &[Radio]) -> Option<bool> {
        state(
            radios
                .iter()
                .map(|r| r.State().unwrap_or(RadioState::Unknown)),
        )
    }

    /// Read from the status worker. Enumeration does not prompt for permission.
    pub(crate) fn read(kind: Kind) -> Option<bool> {
        let _runtime = Runtime::worker().ok()?;
        current(&devices(kind).ok()?)
    }

    fn check_access(status: RadioAccessStatus) -> Result<(), &'static str> {
        ACCESS_GRANTED.store(status == RadioAccessStatus::Allowed, Ordering::Relaxed);
        match status {
            RadioAccessStatus::Allowed => Ok(()),
            RadioAccessStatus::DeniedByUser => Err("Falta permiso para hacer el cambio."),
            RadioAccessStatus::DeniedBySystem => Err("Windows bloqueó el cambio."),
            _ => Err("Windows no confirmó el permiso."),
        }
    }

    pub(in super::super) fn change(kind: Kind, enabled: bool) -> Result<bool, &'static str> {
        let _runtime = Runtime::worker()?;
        let radios = devices(kind)?;
        if current(&radios) == Some(enabled) {
            return Ok(enabled);
        }
        if !ACCESS_GRANTED.load(Ordering::Relaxed) {
            check_access(on_dispatcher(Radio::RequestAccessAsync)?)?;
        }
        let target = if enabled {
            RadioState::On
        } else {
            RadioState::Off
        };
        let mut requested = false;
        for radio in &radios {
            match radio.State() {
                Ok(RadioState::Disabled) => continue,
                Ok(s) if s == target => continue,
                _ => {}
            }
            let failure = "No se pudo cambiar el estado del adaptador.";
            let status = radio
                .SetStateAsync(target)
                .map_err(|_| failure)
                .and_then(|op| complete(op, IO_TIMEOUT, failure))
                .inspect_err(|_| ACCESS_GRANTED.store(false, Ordering::Relaxed))?;
            check_access(status)?;
            requested = true;
        }
        if current(&radios) == Some(enabled) {
            return Ok(enabled);
        }
        if !requested {
            return Err("El adaptador está bloqueado.");
        }

        // Allowed only acknowledges the request. The hardware may still refuse it.
        let (tx, rx) = mpsc::channel();
        let handler = TypedEventHandler::<Radio, windows::core::IInspectable>::new(move |_, _| {
            let _ = tx.send(());
            Ok(())
        });
        let subscriptions: Vec<_> = radios
            .iter()
            .filter_map(|r| r.StateChanged(&handler).ok().map(|token| (r, token)))
            .collect();
        let deadline = Instant::now() + Duration::from_secs(4);
        // Re-read after subscribing in case the transition beat registration.
        while current(&radios) != Some(enabled) {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() || rx.recv_timeout(remaining).is_err() {
                break;
            }
        }
        for (radio, token) in subscriptions {
            let _ = radio.RemoveStateChanged(token);
        }
        current(&radios)
            .filter(|&actual| actual == enabled)
            .ok_or("Windows no confirmó el cambio.")
    }

    // The first permission request can display consent UI. Keep a Windows
    // message pump alive for it without initializing WinRT on the egui thread.
    fn on_dispatcher<T: RuntimeType + 'static>(
        begin: fn() -> windows::core::Result<IAsyncOperation<T>>,
    ) -> Result<T, &'static str> {
        let failure = "No se pudo solicitar permiso a Windows.";
        let controller =
            DispatcherQueueController::CreateOnDedicatedThread().map_err(|_| failure)?;
        let result = (|| {
            let queue = controller.DispatcherQueue().map_err(|_| failure)?;
            let (tx, rx) = mpsc::channel();
            let callback = DispatcherQueueHandler::new(move || {
                let _ = tx.send(begin());
                Ok(())
            });
            if !queue.TryEnqueue(&callback).map_err(|_| failure)? {
                return Err(failure);
            }
            let op = rx
                .recv_timeout(IO_TIMEOUT)
                .map_err(|_| failure)?
                .map_err(|_| failure)?;
            complete(op, Duration::from_secs(60), failure)
        })();
        let _ = controller.ShutdownQueueAsync();
        result
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        #[ignore = "Exercises the Windows dispatcher with a read-only radio query"]
        fn dispatcher_can_query_radios_without_requesting_changes() {
            let _runtime = Runtime::worker().unwrap();
            let devices = on_dispatcher(Radio::GetRadiosAsync).unwrap();
            assert!(devices.Size().is_ok());
        }

        #[test]
        fn reads_multiple_adapters_without_guessing_unknown_states() {
            assert_eq!(state([]), None);
            assert_eq!(state([RadioState::Off, RadioState::Unknown]), None);
            assert_eq!(state([RadioState::Disabled, RadioState::Off]), Some(false));
            assert_eq!(state([RadioState::Unknown, RadioState::On]), Some(true));
        }

        #[test]
        #[ignore = "Read-only inspection of the local Windows radio states"]
        fn read_windows_radio_states() {
            for kind in [Kind::Wifi, Kind::Bluetooth] {
                eprintln!("{kind:?}: {:?}", read(kind));
            }
        }
    }
}
