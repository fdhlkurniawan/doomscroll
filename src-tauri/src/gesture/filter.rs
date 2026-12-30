use std::f32::consts::PI;

use crate::inference::landmark::Point3D;

#[derive(Debug, Clone, Copy)]
pub struct LowPassFilter {
    initialized: bool,
    hat_x: f32,
}

impl Default for LowPassFilter {
    fn default() -> Self {
        Self::new()
    }
}

impl LowPassFilter {
    pub fn new() -> Self {
        Self {
            initialized: false,
            hat_x: 0.0,
        }
    }

    pub fn filter(&mut self, x: f32, alpha: f32) -> f32 {
        if !self.initialized {
            self.initialized = true;
            self.hat_x = x;
            return x;
        }
        self.hat_x = alpha * x + (1.0 - alpha) * self.hat_x;
        self.hat_x
    }

    pub fn reset(&mut self) {
        self.initialized = false;
        self.hat_x = 0.0;
    }
}

pub fn smoothing_factor(cutoff_hz: f32, dt_sec: f32) -> f32 {
    let r = 2.0 * PI * cutoff_hz * dt_sec;
    1.0 / (1.0 + 1.0 / r.max(1e-6))
}

#[derive(Debug, Clone, Copy)]
pub struct OneEuroFilter {
    pub min_cutoff: f32,
    pub beta: f32,
    pub d_cutoff: f32,
    x_filter: LowPassFilter,
    dx_filter: LowPassFilter,
    last_timestamp_ms: Option<f64>,
    last_raw: f32,
}

impl OneEuroFilter {
    pub fn new(min_cutoff: f32, beta: f32, d_cutoff: f32) -> Self {
        Self {
            min_cutoff,
            beta,
            d_cutoff,
            x_filter: LowPassFilter::new(),
            dx_filter: LowPassFilter::new(),
            last_timestamp_ms: None,
            last_raw: 0.0,
        }
    }

    pub fn set_params(&mut self, min_cutoff: f32, beta: f32, d_cutoff: f32) {
        self.min_cutoff = min_cutoff;
        self.beta = beta;
        self.d_cutoff = d_cutoff;
    }

    pub fn filter(&mut self, x: f32, timestamp_ms: f64) -> f32 {
        let Some(prev_ms) = self.last_timestamp_ms else {
            self.last_timestamp_ms = Some(timestamp_ms);
            self.last_raw = x;
            self.dx_filter.filter(0.0, 1.0);
            return self.x_filter.filter(x, 1.0);
        };

        let dt_sec = (((timestamp_ms - prev_ms) / 1000.0) as f32).max(1e-4);
        self.last_timestamp_ms = Some(timestamp_ms);

        let dx = (x - self.last_raw) / dt_sec;
        self.last_raw = x;

        let alpha_d = smoothing_factor(self.d_cutoff, dt_sec);
        let edx = self.dx_filter.filter(dx, alpha_d);

        let cutoff = self.min_cutoff + self.beta * edx.abs();
        let alpha = smoothing_factor(cutoff, dt_sec);
        self.x_filter.filter(x, alpha)
    }

    pub fn reset(&mut self) {
        self.x_filter.reset();
        self.dx_filter.reset();
        self.last_timestamp_ms = None;
        self.last_raw = 0.0;
    }
}

/// Filters 21 pixel-space landmarks matching Section 4.5 of `BLUEPRINTrevCLAUDE.md`:
/// divides `(x, y)` by `frame_height` for 1:1 aspect ratio, applies One Euro Filter,
/// then multiplies back by `frame_height` so downstream distances stay in pixels.
pub struct LandmarkFilter21 {
    filters: Vec<(OneEuroFilter, OneEuroFilter)>,
}

impl LandmarkFilter21 {
    pub fn new(min_cutoff: f32, beta: f32, d_cutoff: f32) -> Self {
        let filters = (0..21)
            .map(|_| {
                (
                    OneEuroFilter::new(min_cutoff, beta, d_cutoff),
                    OneEuroFilter::new(min_cutoff, beta, d_cutoff),
                )
            })
            .collect();
        Self { filters }
    }

    pub fn set_params(&mut self, min_cutoff: f32, beta: f32, d_cutoff: f32) {
        for (fx, fy) in &mut self.filters {
            fx.set_params(min_cutoff, beta, d_cutoff);
            fy.set_params(min_cutoff, beta, d_cutoff);
        }
    }

    pub fn filter(
        &mut self,
        pixel_landmarks: &[Point3D; 21],
        frame_height: f32,
        timestamp_ms: f64,
    ) -> [Point3D; 21] {
        let scale = frame_height.max(1.0);
        let mut out = [Point3D {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        }; 21];
        for i in 0..21 {
            let pt = pixel_landmarks[i];
            let fx = self.filters[i].0.filter(pt.x / scale, timestamp_ms) * scale;
            let fy = self.filters[i].1.filter(pt.y / scale, timestamp_ms) * scale;
            out[i] = Point3D {
                x: fx,
                y: fy,
                z: pt.z,
            };
        }
        out
    }

    pub fn reset(&mut self) {
        for (fx, fy) in &mut self.filters {
            fx.reset();
            fy.reset();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attenuates_small_jitter_more_than_fast_jump() {
        let mut f_jitter = OneEuroFilter::new(1.0, 5.0, 1.0);
        let mut f_jump = OneEuroFilter::new(1.0, 5.0, 1.0);

        let base = 0.5f32;
        f_jitter.filter(base, 0.0);
        f_jump.filter(base, 0.0);

        let jitter_delta = 0.004f32;
        let jump_delta = 0.25f32;

        let jitter_out = f_jitter.filter(base + jitter_delta, 33.3);
        let jump_out = f_jump.filter(base + jump_delta, 33.3);

        let jitter_gain = (jitter_out - base) / jitter_delta;
        let jump_gain = (jump_out - base) / jump_delta;
        assert!(
            jump_gain > jitter_gain * 2.0,
            "fast jump gain ({jump_gain:.3}) must significantly exceed jitter gain ({jitter_gain:.3})"
        );
    }

    #[test]
    fn landmark_filter_preserves_initial_frame_and_resets() {
        let mut lf = LandmarkFilter21::new(1.0, 5.0, 1.0);
        let hand = [Point3D {
            x: 320.0,
            y: 240.0,
            z: 0.1,
        }; 21];
        let out = lf.filter(&hand, 480.0, 0.0);
        assert!((out[0].x - 320.0).abs() < 1e-4);
        assert!((out[0].y - 240.0).abs() < 1e-4);
        lf.reset();
        let moved = [Point3D {
            x: 100.0,
            y: 120.0,
            z: 0.0,
        }; 21];
        let out2 = lf.filter(&moved, 480.0, 500.0);
        assert!((out2[0].x - 100.0).abs() < 1e-4);
    }
}
