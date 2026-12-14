//! La interfaz solo consume el último cambio. El mapa, el evento y las esperas
//! de Win32 pertenecen al lector, incluso si el demonio aún no existe.
use eframe::egui;
use percival_core::{Observer, ObserverControl, Snapshot};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use std::thread::{self, JoinHandle};

#[derive(Default)]
struct Mailbox {
    dirty: AtomicBool,
    latest: Mutex<Option<Snapshot>>,
}

impl Mailbox {
    fn publish(&self, snapshot: Option<Snapshot>) {
        let mut latest = self.latest.lock().unwrap_or_else(|err| err.into_inner());
        *latest = snapshot;
        self.dirty.store(true, Ordering::Release);
    }

    fn apply(&self, visible: &mut Option<Snapshot>) -> bool {
        // En reposo no se toma el mutex ni se llama al sistema operativo.
        if self.dirty.load(Ordering::Acquire) {
            if let Ok(mut latest) = self.latest.try_lock() {
                self.dirty.store(false, Ordering::Release);
                *visible = latest.take();
                return true;
            }
        }
        false
    }
}

pub(super) struct Reader {
    slot: Arc<Mailbox>,
    control: Option<ObserverControl>,
    thread: Option<JoinHandle<()>>,
}

impl Reader {
    pub(super) fn start(ctx: &egui::Context) -> Option<Self> {
        let (observer, control) = Observer::open().ok()?;
        let slot = Arc::new(Mailbox::default());
        let sender = slot.clone();
        let ui = ctx.clone();
        let thread = thread::Builder::new()
            .name("mbs-percival".into())
            .spawn(move || {
                let _owned = super::host::Host::start_if_missing().ok().flatten();
                let result = observer.run_ui(|snapshot| {
                    sender.publish(snapshot);
                    ui.request_repaint();
                });
                if let Err(_error) = result {
                    sender.publish(None);
                    ui.request_repaint();
                    #[cfg(debug_assertions)]
                    eprintln!("Percival no disponible: {_error:#}");
                }
            })
            .ok()?;
        Some(Self {
            slot,
            control: Some(control),
            thread: Some(thread),
        })
    }

    pub(super) fn apply(&self, visible: &mut Option<Snapshot>) -> bool {
        self.slot.apply(visible)
    }

    pub(super) fn set_stellar(&self, enabled: bool) -> bool {
        self.control
            .as_ref()
            .is_some_and(|c| c.set_stellar(enabled).is_ok())
    }

    pub(super) fn pause(&self) {
        if let Some(control) = &self.control {
            let _ = control.pause();
        }
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        drop(self.control.take());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use percival_core::Phase;

    #[test]
    fn pause_supersedes_samples_arriving_while_minimized() {
        let slot = Mailbox::default();
        let mut visible = None;
        let frame = |revision| Snapshot {
            environment: Default::default(),
            stellar_pid: None,
            pid: 7,
            phase: Phase::Active,
            revision,
            sampled_at_ms: None,
            metrics: None,
            error: None,
        };
        slot.publish(Some(frame(1)));
        slot.publish(Some(frame(2)));
        slot.apply(&mut visible);
        slot.apply(&mut visible);
        assert_eq!(visible.as_ref().unwrap().revision, 2);
        slot.publish(Some(frame(3)));
        slot.publish(None);
        slot.apply(&mut visible);
        assert!(visible.is_none());
        assert!(!slot.dirty.load(Ordering::Acquire));
    }
}
