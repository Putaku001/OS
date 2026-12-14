//! La barra de progreso sólo se completa tras la confirmación del supervisor.
use percival_core::Environment;

#[derive(Default)]
pub(super) struct Mode {
    pub stellar: bool,
    pub failed: bool,
    pub online: bool,
    pub transition: Option<Transition>,
}

pub(super) struct Transition {
    pub destination: bool,
    start: f64,
    confirmed: Option<f64>,
}

impl Transition {
    pub fn progress(&self, now: f64) -> f32 {
        let curve = |time: f64| {
            let speed = if self.destination { 1.7 } else { 4.0 };
            0.91 * (1.0 - (-speed * (time - self.start).max(0.0)).exp()) as f32
        };
        if let Some(at) = self.confirmed {
            let initial = curve(at);
            return initial + (1.0 - initial) * ((now - at) / 0.18).clamp(0.0, 1.0) as f32;
        }
        curve(now)
    }
}

impl Mode {
    pub fn covers_desktop(&self) -> bool {
        self.stellar || self.failed || self.transition.is_some()
    }

    pub fn begin(&mut self, destination: bool, now: f64) {
        self.failed = false;
        self.transition = Some(Transition {
            destination,
            start: now,
            confirmed: None,
        });
    }

    pub fn observe(&mut self, state: Option<Environment>, now: f64) {
        self.online = state.is_some();
        match state {
            Some(Environment::Crashed) => self.fail(),
            None => {
                let interrupted = self
                    .transition
                    .as_ref()
                    .map_or(self.stellar, |t| t.destination);
                self.transition = None;
                self.stellar = false;
                self.failed = interrupted;
            }
            Some(Environment::Starting | Environment::Stopping) => {
                let destination = state == Some(Environment::Starting);
                if self
                    .transition
                    .as_ref()
                    .is_none_or(|t| t.destination != destination)
                {
                    self.begin(destination, now);
                }
            }
            Some(Environment::Stellar | Environment::Percival) => {
                let destination = state == Some(Environment::Stellar);
                if let Some(t) = &mut self.transition {
                    // Puede llegar una muestra del plano anterior mientras viaja la orden.
                    if t.destination == destination && t.confirmed.is_none() {
                        t.confirmed = Some(now);
                    }
                } else {
                    self.stellar = destination;
                    self.failed = false;
                }
            }
        }
    }

    pub fn fail(&mut self) {
        self.transition = None;
        self.failed = true;
    }

    pub fn advance(&mut self, now: f64) {
        if let Some(t) = &self.transition {
            if t.confirmed.is_some_and(|at| now - at >= 0.23) {
                self.stellar = t.destination;
                self.transition = None;
            } else if now - t.start > 12.0 {
                self.fail();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Environment::*;

    #[test]
    fn waits_for_ready_through_samples_then_returns_on_shutdown() {
        let mut mode = Mode::default();
        mode.begin(true, 0.);
        mode.observe(Some(Percival), 0.01);
        mode.observe(Some(Starting), 0.1);
        mode.advance(7.);
        assert!(!mode.stellar && mode.transition.as_ref().unwrap().progress(7.) < 1.);
        mode.observe(Some(Stellar), 7.1);
        mode.observe(Some(Stellar), 7.3);
        mode.advance(7.4);
        assert!(mode.stellar && mode.transition.is_none());
        mode.begin(false, 8.);
        mode.observe(Some(Stopping), 8.1);
        mode.observe(Some(Percival), 8.5);
        mode.advance(9.);
        assert!(!mode.covers_desktop());
    }

    #[test]
    fn watchdog_and_unanswered_requests_can_recover() {
        let mut mode = Mode::default();
        mode.observe(Some(Stellar), 1.);
        mode.observe(Some(Crashed), 2.);
        assert!(mode.failed);
        mode.begin(true, 3.);
        mode.advance(16.);
        assert!(mode.failed);
        mode.begin(true, 17.);
        mode.observe(Some(Stellar), 18.);
        mode.advance(19.);
        assert!(mode.stellar && !mode.failed);
        mode.observe(None, 20.);
        assert!(mode.failed && !mode.online);
        mode.begin(false, 21.);
        mode.observe(None, 21.);
        assert!(!mode.covers_desktop());
    }
}
