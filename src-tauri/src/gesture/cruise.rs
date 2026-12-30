/// Gentle auto-scroll assistant for reading long articles or PDFs hands-free.
/// Automatically yields whenever the user moves/clicks/scrolls manually.
#[derive(Debug, Clone)]
pub struct SmartCruise {
    pub enabled: bool,
    pub speed: f32,
    acc: f32,
    paused_until_ms: f64,
    manual_pause_ms: f64,
}

impl Default for SmartCruise {
    fn default() -> Self {
        Self::new(false, 1.0)
    }
}

impl SmartCruise {
    pub fn new(enabled: bool, speed: f32) -> Self {
        Self {
            enabled,
            speed: speed.clamp(0.3, 3.0),
            acc: 0.0,
            paused_until_ms: 0.0,
            manual_pause_ms: 1200.0,
        }
    }

    pub fn configure(&mut self, enabled: bool, speed: f32) {
        self.enabled = enabled;
        self.speed = speed.clamp(0.3, 3.0);
        if !enabled {
            self.acc = 0.0;
        }
    }

    pub fn notify_manual_activity(&mut self, now_ms: f64) {
        self.acc = 0.0;
        self.paused_until_ms = now_ms + self.manual_pause_ms;
    }

    pub fn reset(&mut self) {
        self.acc = 0.0;
        self.paused_until_ms = 0.0;
    }

    /// Returns a negative Win32 `WHEEL_DELTA` integer (scroll down) when ready, or `0`.
    pub fn tick(&mut self, dt_sec: f32, allowed_now: bool, now_ms: f64) -> i32 {
        if !self.enabled || !allowed_now || now_ms < self.paused_until_ms {
            return 0;
        }
        let dt = dt_sec.clamp(0.0, 0.1);
        // ~36 wheel units/sec at speed 1.0 (~0.3 notches/sec — gentle reading pace)
        self.acc += 36.0 * self.speed * dt;
        let whole = self.acc.trunc() as i32;
        if whole == 0 {
            return 0;
        }
        self.acc -= whole as f32;
        -whole
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emits_gentle_downward_wheel_and_yields_to_manual_activity() {
        let mut sc = SmartCruise::new(true, 1.0);
        let mut total = 0;
        for _ in 0..10 {
            total += sc.tick(0.1, true, 1000.0);
        }
        assert!(total < -30 && total > -42, "got {total}");

        // Manual gesture pauses cruise for 1200 ms
        sc.notify_manual_activity(2000.0);
        assert_eq!(sc.tick(0.1, true, 2500.0), 0);
        assert!(sc.tick(0.1, true, 3300.0) < 0);

        // Disallowed mode (e.g. ShortVideo or Locked) emits 0
        assert_eq!(sc.tick(0.1, false, 4000.0), 0);
    }
}
