use serde::{Deserialize, Serialize};

use crate::config::GestureThresholds;
use crate::gesture::filter::{LandmarkFilter21, OneEuroFilter};
use crate::inference::landmark::Point3D;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CursorMapping {
    Relative,
    Absolute,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScrollMode {
    Discrete,
    Continuous,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrollDirection {
    Up,
    Down,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GestureState {
    Idle,
    Tracking,
    Scrolling,
    Cooldown,
    Locked,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClickButton {
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClickSource {
    ThumbRaise,
    PinkyRaise,
    Dwell,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorStatus {
    Idle,
    Active,
    Freeze,
    ScrollArming,
    Scroll,
    Clutch,
    Metal,
    Transition,
    Locked,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GestureEvent {
    CursorDeltaPx {
        dx_px: f32,
        dy_px: f32,
    },
    CursorMoveAbsolute {
        x: f32,
        y: f32,
    },
    Click {
        button: ClickButton,
        source: ClickSource,
        x: f32,
        y: f32,
    },
    ScrollStart {
        mode: ScrollMode,
    },
    ScrollStep {
        direction: ScrollDirection,
        dy: f32,
    },
    Scroll {
        dy_px: f32,
        dy_norm: f32,
    },
    ScrollEnd,
    Locked,
    Unlocked,
}

#[derive(Debug, Clone, Copy)]
pub struct GestureConfig {
    pub mirror_x: bool,
    pub cursor_mapping: CursorMapping,
    pub scroll_mode: ScrollMode,
    pub roi: [f32; 4],
    pub k_ratio: f32,

    // Natural relaxed finger thresholds
    pub ext_up: f32,
    pub other_curled_max: f32,
    pub fist_max: f32,

    // 3-Finger Thumb Left Click ([Thumb + Index + Middle])
    pub thumb_click_up: f32,
    pub thumb_freeze_above: f32,
    pub thumb_rest_max: f32,

    // 3-Finger Pinky Right Click ([Index + Middle + Pinky], thumb resting)
    pub trigger_freeze_above: f32,
    pub trigger_up: f32,
    pub trigger_diff_min: f32,

    pub scroll_ext_up: f32,
    pub scroll_stable_ms: f64,
    pub scroll_trigger_ratio: f32,
    pub scroll_return_ratio: f32,
    pub scroll_stationary_ms: f64,
    pub scroll_stationary_tol: f32,
    pub scroll_cooldown_ms: f64,
    pub invert_discrete_scroll: bool,
    pub require_thumb_tucked_for_scroll: bool,

    pub click_debounce_ms: f64,
    pub right_click_debounce_ms: f64,
    pub click_cooldown_ms: f64,
    pub enable_right_click: bool,
    pub dwell_click_enabled: bool,
    pub dwell_ms: f64,
    pub dwell_radius: f32,

    pub lock_hold_ms: f64,
    pub metal_extend_ratio: f32,
    pub metal_thumb_spread_min: f32,

    // Velocity-based relative cursor & 125 Hz smoothing
    pub cursor_deadzone_norm: f32,
    pub cursor_gain_min: f32,
    pub cursor_gain_max: f32,
    pub cursor_speed_ref: f32,
    pub cursor_sensitivity: f32,
    pub cursor_smooth_alpha_8ms: f32,
    pub ref_screen_width: f32,
    pub ref_screen_height: f32,

    pub idle_timeout_ms: f64,
    pub min_cutoff: f32,
    pub beta: f32,
    pub d_cutoff: f32,
}

impl Default for GestureConfig {
    fn default() -> Self {
        Self {
            mirror_x: true,
            cursor_mapping: CursorMapping::Relative,
            scroll_mode: ScrollMode::Continuous,
            roi: [0.35, 0.25, 0.85, 0.78],
            k_ratio: 1.2,
            ext_up: 1.08,
            other_curled_max: 1.05,
            fist_max: 1.01,
            thumb_click_up: 0.44,
            thumb_freeze_above: 0.38,
            thumb_rest_max: 0.36,
            trigger_freeze_above: 1.05,
            trigger_up: 1.12,
            trigger_diff_min: 0.09,
            scroll_ext_up: 1.07,
            scroll_stable_ms: 150.0,
            scroll_trigger_ratio: 0.40,
            scroll_return_ratio: 0.15,
            scroll_stationary_ms: 250.0,
            scroll_stationary_tol: 0.045,
            scroll_cooldown_ms: 600.0,
            invert_discrete_scroll: false,
            require_thumb_tucked_for_scroll: false,
            click_debounce_ms: 75.0,
            right_click_debounce_ms: 90.0,
            click_cooldown_ms: 280.0,
            enable_right_click: true,
            dwell_click_enabled: false,
            dwell_ms: 550.0,
            dwell_radius: 0.025,
            lock_hold_ms: 1000.0,
            metal_extend_ratio: 1.10,
            metal_thumb_spread_min: 0.38,
            cursor_deadzone_norm: 0.015,
            cursor_gain_min: 300.0,
            cursor_gain_max: 1200.0,
            cursor_speed_ref: 3.0,
            cursor_sensitivity: 1.0,
            cursor_smooth_alpha_8ms: 0.18,
            ref_screen_width: 1920.0,
            ref_screen_height: 1080.0,
            idle_timeout_ms: 2000.0,
            min_cutoff: 1.0,
            beta: 5.0,
            d_cutoff: 1.0,
        }
    }
}

impl GestureConfig {
    pub fn from_thresholds(t: &GestureThresholds, roi: [f32; 4], scroll_mode: ScrollMode) -> Self {
        Self {
            roi,
            scroll_mode,
            k_ratio: t.k_ratio,
            ext_up: t.ext_up,
            other_curled_max: t.other_curled_max,
            fist_max: t.fist_max,
            thumb_click_up: t.thumb_click_up,
            thumb_freeze_above: t.thumb_freeze_above,
            thumb_rest_max: t.thumb_rest_max,
            trigger_freeze_above: t.trigger_freeze_above,
            trigger_up: t.trigger_up,
            trigger_diff_min: t.trigger_diff_min,
            scroll_ext_up: t.scroll_ext_up,
            scroll_stable_ms: t.scroll_stable_ms as f64,
            scroll_trigger_ratio: t.scroll_trigger_ratio,
            scroll_return_ratio: t.scroll_return_ratio,
            scroll_stationary_ms: t.scroll_stationary_ms as f64,
            scroll_cooldown_ms: t.scroll_cooldown_ms as f64,
            invert_discrete_scroll: t.invert_discrete_scroll,
            click_debounce_ms: t.click_debounce_ms as f64,
            click_cooldown_ms: t.click_cooldown_ms as f64,
            enable_right_click: t.enable_right_click,
            dwell_click_enabled: t.dwell_click_enabled,
            dwell_ms: t.dwell_ms as f64,
            lock_hold_ms: t.lock_hold_ms as f64,
            cursor_deadzone_norm: t.cursor_deadzone_norm,
            cursor_gain_min: t.cursor_gain_min,
            cursor_gain_max: t.cursor_gain_max,
            cursor_speed_ref: t.cursor_speed_ref,
            cursor_sensitivity: t.cursor_sensitivity,
            cursor_smooth_alpha_8ms: t.cursor_smooth_alpha_8ms,
            min_cutoff: t.min_cutoff,
            beta: t.beta,
            ..Self::default()
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct FingerExtensions {
    pub index: f32,
    pub middle: f32,
    pub ring: f32,
    pub pinky: f32,
}

#[derive(Debug, Clone)]
pub struct GestureOutput {
    pub state: GestureState,
    pub events: Vec<GestureEvent>,
    pub cursor_pos: (f32, f32),
    pub cursor_status: CursorStatus,
    pub cursor_frozen: bool,
    pub reset_cursor_residual: bool,
    pub click_armed: bool,
    pub lock_hold_progress: f32,
    pub dwell_progress: f32,
    pub filtered_landmarks: Option<[Point3D; 21]>,
}

#[inline]
fn dist2d(a: Point3D, b: Point3D) -> f32 {
    (a.x - b.x).hypot(a.y - b.y)
}

#[inline]
fn clamp01(v: f32) -> f32 {
    v.clamp(0.0, 1.0)
}

#[inline]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

pub fn palm_scale(pts: &[Point3D; 21], k_ratio: f32) -> f32 {
    dist2d(pts[0], pts[9])
        .max(k_ratio * dist2d(pts[5], pts[17]))
        .max(1.0)
}

/// Cursor focus: midpoint of Index & Middle fingertips `(8, 12)`.
pub fn two_finger_midpoint(pts: &[Point3D; 21]) -> (f32, f32) {
    ((pts[8].x + pts[12].x) * 0.5, (pts[8].y + pts[12].y) * 0.5)
}

/// 4-finger scroll focus: midpoint of the 4 fingertips `[8, 12, 16, 20]`.
pub fn four_finger_midpoint(pts: &[Point3D; 21]) -> (f32, f32) {
    let sx = pts[8].x + pts[12].x + pts[16].x + pts[20].x;
    let sy = pts[8].y + pts[12].y + pts[16].y + pts[20].y;
    (sx * 0.25, sy * 0.25)
}

pub fn compute_finger_extensions(pts: &[Point3D; 21]) -> FingerExtensions {
    let wrist = pts[0];
    let ext = |tip: usize, pip: usize| dist2d(pts[tip], wrist) / dist2d(pts[pip], wrist).max(1.0);
    FingerExtensions {
        index: ext(8, 6),
        middle: ext(12, 10),
        ring: ext(16, 14),
        pinky: ext(20, 18),
    }
}

pub fn thumb_spread_ratio(pts: &[Point3D; 21], scale: f32) -> f32 {
    dist2d(pts[4], pts[5]) / scale.max(1.0)
}

pub fn is_thumb_pointing_out(pts: &[Point3D; 21]) -> bool {
    dist2d(pts[4], pts[9]) > dist2d(pts[3], pts[9]) * 1.05
}

pub fn is_thumb_extended(pts: &[Point3D; 21], scale: f32, thumb_spread_min: f32) -> bool {
    is_thumb_pointing_out(pts) && thumb_spread_ratio(pts, scale) > thumb_spread_min
}

pub fn detect_fist(ext: &FingerExtensions, fist_max: f32) -> bool {
    ext.index < fist_max && ext.middle < fist_max && ext.ring < fist_max && ext.pinky < fist_max
}

pub fn detect_metal(
    pts: &[Point3D; 21],
    ext: &FingerExtensions,
    scale: f32,
    extend_ratio: f32,
    thumb_spread_min: f32,
) -> bool {
    is_thumb_extended(pts, scale, thumb_spread_min)
        && ext.index > extend_ratio
        && ext.middle < 1.02
        && ext.ring < 1.02
        && ext.pinky > extend_ratio
}

pub fn detect_four_finger_scroll(
    pts: &[Point3D; 21],
    ext: &FingerExtensions,
    scale: f32,
    ext_up: f32,
    require_thumb_tucked: bool,
    thumb_spread_min: f32,
) -> bool {
    let four_up =
        ext.index > ext_up && ext.middle > ext_up && ext.ring > ext_up && ext.pinky > ext_up;
    four_up && (!require_thumb_tucked || !is_thumb_extended(pts, scale, thumb_spread_min))
}

/// Velocity-based relative cursor delta in virtual desktop pixels:
/// `gain = lerp(300, 1200, clamp((n / dt) / 3, 0, 1)) * sensitivity`.
pub fn compute_velocity_cursor_delta_px(
    dx_px: f32,
    dy_px: f32,
    scale: f32,
    dt_sec: f32,
    cfg: &GestureConfig,
) -> (f32, f32) {
    let s = scale.max(1.0);
    let dt = dt_sec.clamp(0.008, 0.12);
    let dx = if cfg.mirror_x { -dx_px } else { dx_px };
    let dy = dy_px;
    let d_norm_x = dx / s;
    let d_norm_y = dy / s;
    let n = d_norm_x.hypot(d_norm_y);
    let dz = cfg.cursor_deadzone_norm;
    if n <= dz {
        return (0.0, 0.0);
    }
    let eff_scale = (n - dz) / n;
    let speed = n / dt;
    let t = clamp01(speed / cfg.cursor_speed_ref.max(0.1));
    let gain = lerp(cfg.cursor_gain_min, cfg.cursor_gain_max, t) * cfg.cursor_sensitivity;
    (d_norm_x * eff_scale * gain, d_norm_y * eff_scale * gain)
}

/// Frame-rate-independent 125 Hz (8 ms) cursor interpolator with fractional sub-pixel preservation.
pub struct CursorInterpolator125Hz {
    alpha_8ms: f32,
    snap_epsilon: f32,
    pub sisa_x: f32,
    pub sisa_y: f32,
    frac_x: f32,
    frac_y: f32,
    last_tick_ms: Option<f64>,
}

impl Default for CursorInterpolator125Hz {
    fn default() -> Self {
        Self::new(0.18, 0.05)
    }
}

impl CursorInterpolator125Hz {
    pub fn new(alpha_8ms: f32, snap_epsilon: f32) -> Self {
        Self {
            alpha_8ms: alpha_8ms.clamp(0.04, 0.60),
            snap_epsilon,
            sisa_x: 0.0,
            sisa_y: 0.0,
            frac_x: 0.0,
            frac_y: 0.0,
            last_tick_ms: None,
        }
    }

    pub fn set_alpha_8ms(&mut self, alpha: f32) {
        self.alpha_8ms = alpha.clamp(0.04, 0.60);
    }

    pub fn add_delta(&mut self, dx_px: f32, dy_px: f32) {
        self.sisa_x += dx_px;
        self.sisa_y += dy_px;
    }

    pub fn clear_residual(&mut self) {
        self.sisa_x = 0.0;
        self.sisa_y = 0.0;
        self.frac_x = 0.0;
        self.frac_y = 0.0;
    }

    pub fn reset_clock(&mut self) {
        self.last_tick_ms = None;
    }

    /// Advances interpolation and returns integer pixel step `(int_x, int_y)` ready for `SendInput`.
    pub fn step(&mut self, now_ms: f64) -> (i32, i32) {
        let dt_ms = match self.last_tick_ms {
            None => 8.0,
            Some(prev) => ((now_ms - prev) as f32).clamp(1.0, 50.0),
        };
        self.last_tick_ms = Some(now_ms);

        let factor = if (dt_ms - 8.0).abs() < 1e-4 {
            self.alpha_8ms
        } else {
            1.0 - (1.0 - self.alpha_8ms).powf(dt_ms / 8.0)
        };

        let mut step_x = self.sisa_x * factor;
        let mut step_y = self.sisa_y * factor;
        self.sisa_x -= step_x;
        self.sisa_y -= step_y;

        if self.sisa_x.hypot(self.sisa_y) < self.snap_epsilon {
            step_x += self.sisa_x;
            step_y += self.sisa_y;
            self.sisa_x = 0.0;
            self.sisa_y = 0.0;
        }

        self.frac_x += step_x;
        self.frac_y += step_y;
        let int_x = (self.frac_x + self.frac_x.signum() * 1e-5).trunc() as i32;
        let int_y = (self.frac_y + self.frac_y.signum() * 1e-5).trunc() as i32;
        self.frac_x -= int_x as f32;
        self.frac_y -= int_y as f32;
        if self.frac_x.abs() < 1e-5 {
            self.frac_x = 0.0;
        }
        if self.frac_y.abs() < 1e-5 {
            self.frac_y = 0.0;
        }
        (int_x, int_y)
    }
}

/// DoomScroll Final Gesture FSM:
/// - `[Index + Middle]` fingertip midpoint `(8, 12)`: relative cursor with 125 Hz smoothing
/// - `[Thumb + Index + Middle]` (3 fingers with Thumb, 75 ms debounce): Left Click
/// - `[Index + Middle + Pinky]` (optional, Thumb resting, 90 ms debounce): Right Click
/// - `[Index + Middle + Ring + Pinky]` fingertip midpoint `[8, 12, 16, 20]`: Discrete or Continuous Scroll
/// - Fist `[0, 0, 0, 0]`: Clutch (zero jump, never locks)
/// - Sign Metal (1.0 s): Lock / Unlock
pub struct GestureEngine {
    pub config: GestureConfig,
    pose_filter: LandmarkFilter21,
    anchor_filter_x: OneEuroFilter,
    anchor_filter_y: OneEuroFilter,
    pub state: GestureState,
    last_hand_seen_ms: Option<f64>,
    last_frame_timestamp_ms: Option<f64>,
    smoothed_palm_scale: Option<f32>,

    pub cursor_pos: (f32, f32),
    prev_anchor_px: Option<(f32, f32)>,
    prev_cursor_ts_ms: Option<f64>,
    clutch_cooldown_frames: u8,

    click_armed: bool,
    click_candidate: Option<ClickButton>,
    click_start_ms: Option<f64>,
    cooldown_until_ms: f64,

    dwell_anchor: Option<(f32, f32)>,
    dwell_start_ms: Option<f64>,
    dwell_fired_here: bool,

    // Continuous 4-finger scroll
    last_scroll_y: Option<f32>,

    // Discrete 4-finger scroll (ShortVideo / Presentation / MediaPlayer)
    scroll_pose_start_ms: Option<f64>,
    discrete_anchor_y: Option<f32>,
    discrete_ready: bool,
    discrete_cooldown_until_ms: f64,
    discrete_stationary_ref_y: Option<f32>,
    discrete_stationary_since_ms: Option<f64>,

    lock_hold_start_ms: Option<f64>,
    unlock_armed: bool,
}

impl GestureEngine {
    pub fn new(config: GestureConfig) -> Self {
        let pose_filter = LandmarkFilter21::new(
            config.min_cutoff.max(1.5),
            config.beta.max(8.0),
            config.d_cutoff.max(1.0),
        );
        let anchor_filter_x = OneEuroFilter::new(config.min_cutoff, config.beta, config.d_cutoff);
        let anchor_filter_y = OneEuroFilter::new(config.min_cutoff, config.beta, config.d_cutoff);
        Self {
            config,
            pose_filter,
            anchor_filter_x,
            anchor_filter_y,
            state: GestureState::Idle,
            last_hand_seen_ms: None,
            last_frame_timestamp_ms: None,
            smoothed_palm_scale: None,
            cursor_pos: (0.5, 0.5),
            prev_anchor_px: None,
            prev_cursor_ts_ms: None,
            clutch_cooldown_frames: 0,
            click_armed: false,
            click_candidate: None,
            click_start_ms: None,
            cooldown_until_ms: 0.0,
            dwell_anchor: None,
            dwell_start_ms: None,
            dwell_fired_here: false,
            last_scroll_y: None,
            scroll_pose_start_ms: None,
            discrete_anchor_y: None,
            discrete_ready: false,
            discrete_cooldown_until_ms: 0.0,
            discrete_stationary_ref_y: None,
            discrete_stationary_since_ms: None,
            lock_hold_start_ms: None,
            unlock_armed: false,
        }
    }

    pub fn update_config(&mut self, config: GestureConfig) {
        let scroll_mode_changed = config.scroll_mode != self.config.scroll_mode;
        self.config = config;
        self.anchor_filter_x
            .set_params(config.min_cutoff, config.beta, config.d_cutoff);
        self.anchor_filter_y
            .set_params(config.min_cutoff, config.beta, config.d_cutoff);
        self.pose_filter.set_params(
            config.min_cutoff.max(1.5),
            config.beta.max(8.0),
            config.d_cutoff.max(1.0),
        );
        if scroll_mode_changed {
            self.reset_discrete_scroll();
            self.last_scroll_y = None;
            if self.state == GestureState::Scrolling {
                self.state = GestureState::Tracking;
            }
        }
    }

    pub fn set_scroll_mode(&mut self, mode: ScrollMode) {
        if self.config.scroll_mode != mode {
            self.config.scroll_mode = mode;
            self.reset_discrete_scroll();
            self.last_scroll_y = None;
            if self.state == GestureState::Scrolling {
                self.state = GestureState::Tracking;
            }
        }
    }

    fn reset_anchor_filter(&mut self) {
        self.anchor_filter_x.reset();
        self.anchor_filter_y.reset();
        self.prev_anchor_px = None;
        self.prev_cursor_ts_ms = None;
    }

    fn reset_discrete_scroll(&mut self) {
        self.scroll_pose_start_ms = None;
        self.discrete_anchor_y = None;
        self.discrete_ready = false;
        self.discrete_stationary_ref_y = None;
        self.discrete_stationary_since_ms = None;
    }

    fn reset_dwell(&mut self) {
        self.dwell_anchor = None;
        self.dwell_start_ms = None;
    }

    fn reset_click_candidate(&mut self) {
        self.click_candidate = None;
        self.click_start_ms = None;
    }

    fn clear_all_transient(&mut self) {
        self.click_armed = false;
        self.reset_click_candidate();
        self.reset_dwell();
        self.dwell_fired_here = false;
        self.last_scroll_y = None;
        self.reset_discrete_scroll();
        self.reset_anchor_filter();
        self.clutch_cooldown_frames = 0;
    }

    pub fn set_locked(&mut self, locked: bool) {
        self.lock_hold_start_ms = None;
        self.clear_all_transient();
        if locked {
            self.state = GestureState::Locked;
            self.unlock_armed = false;
        } else {
            self.state = GestureState::Idle;
            self.unlock_armed = false;
            self.last_hand_seen_ms = None;
            self.smoothed_palm_scale = None;
            self.last_frame_timestamp_ms = None;
            self.pose_filter.reset();
        }
    }

    fn map_cursor_absolute(&self, anchor: (f32, f32), frame_w: f32, frame_h: f32) -> (f32, f32) {
        let nx = anchor.0 / frame_w.max(1.0);
        let ny = anchor.1 / frame_h.max(1.0);
        let [x1, y1, x2, y2] = self.config.roi;
        let u = clamp01((nx - x1) / (x2 - x1).max(0.05));
        let v = clamp01((ny - y1) / (y2 - y1).max(0.05));
        let mx = if self.config.mirror_x { 1.0 - u } else { u };
        (mx, v)
    }

    fn update_cursor(
        &mut self,
        filtered_anchor: (f32, f32),
        frame_w: f32,
        frame_h: f32,
        scale: f32,
        timestamp_ms: f64,
        frozen: bool,
        events: &mut Vec<GestureEvent>,
    ) {
        if self.config.cursor_mapping == CursorMapping::Absolute {
            self.prev_anchor_px = Some(filtered_anchor);
            self.prev_cursor_ts_ms = Some(timestamp_ms);
            if !frozen {
                let pos = self.map_cursor_absolute(filtered_anchor, frame_w, frame_h);
                self.cursor_pos = pos;
                events.push(GestureEvent::CursorMoveAbsolute { x: pos.0, y: pos.1 });
            }
            return;
        }

        let (Some(prev), Some(prev_ts)) = (self.prev_anchor_px, self.prev_cursor_ts_ms) else {
            self.prev_anchor_px = Some(filtered_anchor);
            self.prev_cursor_ts_ms = Some(timestamp_ms);
            return;
        };
        let dx_raw = filtered_anchor.0 - prev.0;
        let dy_raw = filtered_anchor.1 - prev.1;
        let dt_sec = (((timestamp_ms - prev_ts) / 1000.0) as f32).clamp(0.008, 0.12);
        self.prev_anchor_px = Some(filtered_anchor);
        self.prev_cursor_ts_ms = Some(timestamp_ms);

        if frozen {
            return;
        }
        if self.clutch_cooldown_frames > 0 {
            self.clutch_cooldown_frames -= 1;
            return;
        }

        let (dx_px, dy_px) =
            compute_velocity_cursor_delta_px(dx_raw, dy_raw, scale, dt_sec, &self.config);
        if dx_px != 0.0 || dy_px != 0.0 {
            self.cursor_pos = (
                clamp01(self.cursor_pos.0 + dx_px / self.config.ref_screen_width.max(1.0)),
                clamp01(self.cursor_pos.1 + dy_px / self.config.ref_screen_height.max(1.0)),
            );
            events.push(GestureEvent::CursorDeltaPx { dx_px, dy_px });
        }
    }

    pub fn update(
        &mut self,
        raw_landmarks_px: Option<&[Point3D; 21]>,
        frame_w: f32,
        frame_h: f32,
        timestamp_ms: f64,
    ) -> GestureOutput {
        let mut events = Vec::new();

        let Some(raw_px) = raw_landmarks_px else {
            self.lock_hold_start_ms = None;
            self.clutch_cooldown_frames = 0;
            self.smoothed_palm_scale = None;
            self.last_frame_timestamp_ms = None;
            self.reset_anchor_filter();
            self.reset_click_candidate();
            self.reset_dwell();

            let was_scrolling = self.state == GestureState::Scrolling;
            self.reset_discrete_scroll();
            if was_scrolling {
                events.push(GestureEvent::ScrollEnd);
                self.last_scroll_y = None;
                self.state = GestureState::Tracking;
            }

            if self.state == GestureState::Locked {
                self.unlock_armed = true;
            } else if let Some(last_ms) = self.last_hand_seen_ms {
                if timestamp_ms - last_ms >= self.config.idle_timeout_ms
                    && self.state != GestureState::Idle
                {
                    self.state = GestureState::Idle;
                    self.clear_all_transient();
                    self.pose_filter.reset();
                }
            }

            let status = if self.state == GestureState::Locked {
                CursorStatus::Locked
            } else {
                CursorStatus::Idle
            };
            return GestureOutput {
                state: self.state,
                events,
                cursor_pos: self.cursor_pos,
                cursor_status: status,
                cursor_frozen: self.state == GestureState::Locked,
                reset_cursor_residual: true,
                click_armed: self.click_armed,
                lock_hold_progress: 0.0,
                dwell_progress: 0.0,
                filtered_landmarks: None,
            };
        };

        let frame_dt_sec = match self.last_frame_timestamp_ms {
            None => 0.033,
            Some(prev) => (((timestamp_ms - prev) / 1000.0) as f32).clamp(0.008, 0.12),
        };
        self.last_frame_timestamp_ms = Some(timestamp_ms);
        self.last_hand_seen_ms = Some(timestamp_ms);

        // 1. Pose filter (crisp finger states)
        let pts = self.pose_filter.filter(raw_px, frame_h, timestamp_ms);

        // 2. Cursor anchor filter at fingertips (8, 12)
        let raw_anchor = two_finger_midpoint(raw_px);
        let norm_h = frame_h.max(1.0);
        let filtered_anchor = (
            self.anchor_filter_x.filter(raw_anchor.0 / norm_h, timestamp_ms) * norm_h,
            self.anchor_filter_y.filter(raw_anchor.1 / norm_h, timestamp_ms) * norm_h,
        );

        // 3. Smoothed palm scale s
        let s_raw = palm_scale(&pts, self.config.k_ratio);
        let s = match self.smoothed_palm_scale {
            None => {
                self.smoothed_palm_scale = Some(s_raw);
                s_raw
            }
            Some(_) if self.config.min_cutoff >= 20.0 => {
                self.smoothed_palm_scale = Some(s_raw);
                s_raw
            }
            Some(prev_s) => {
                let alpha_s = 1.0 - (-frame_dt_sec / 0.12).exp();
                let next_s = (prev_s + (s_raw - prev_s) * alpha_s).max(1.0);
                self.smoothed_palm_scale = Some(next_s);
                next_s
            }
        };

        let ext = compute_finger_extensions(&pts);
        let thumb_spread = thumb_spread_ratio(&pts, s);
        let thumb_out = is_thumb_pointing_out(&pts);
        let is_fist = detect_fist(&ext, self.config.fist_max);
        let is_metal = detect_metal(
            &pts,
            &ext,
            s,
            self.config.metal_extend_ratio,
            self.config.metal_thumb_spread_min,
        );
        let is_scroll = detect_four_finger_scroll(
            &pts,
            &ext,
            s,
            self.config.scroll_ext_up,
            self.config.require_thumb_tucked_for_scroll,
            self.config.metal_thumb_spread_min,
        );

        if self.state == GestureState::Idle {
            self.state = GestureState::Tracking;
        }

        let lock_ms = self.config.lock_hold_ms.max(1.0);
        let mut lock_hold_progress = 0.0f32;
        let mut dwell_progress = 0.0f32;

        // 1. Locked state: only listens for Sign Metal unlock (release required first)
        if self.state == GestureState::Locked {
            self.reset_discrete_scroll();
            if !is_metal {
                self.unlock_armed = true;
                self.lock_hold_start_ms = None;
            } else if self.unlock_armed {
                let start = *self.lock_hold_start_ms.get_or_insert(timestamp_ms);
                let held = timestamp_ms - start;
                lock_hold_progress = ((held / lock_ms) as f32).clamp(0.0, 1.0);
                if held >= lock_ms {
                    self.state = GestureState::Tracking;
                    self.lock_hold_start_ms = None;
                    self.unlock_armed = false;
                    self.reset_anchor_filter();
                    self.smoothed_palm_scale = Some(s_raw);
                    self.clutch_cooldown_frames = 1;
                    events.push(GestureEvent::Unlocked);
                }
            }
            return GestureOutput {
                state: self.state,
                events,
                cursor_pos: self.cursor_pos,
                cursor_status: CursorStatus::Locked,
                cursor_frozen: true,
                reset_cursor_residual: true,
                click_armed: false,
                lock_hold_progress,
                dwell_progress: 0.0,
                filtered_landmarks: Some(pts),
            };
        }

        // 2. Fist = Clutch & Neutral Rest (never locks)
        if is_fist {
            self.lock_hold_start_ms = None;
            self.click_armed = false;
            self.reset_click_candidate();
            self.reset_dwell();
            self.reset_discrete_scroll();
            self.clutch_cooldown_frames = 1;
            self.update_cursor(
                filtered_anchor,
                frame_w,
                frame_h,
                s,
                timestamp_ms,
                true,
                &mut events,
            );
            if self.state == GestureState::Scrolling {
                events.push(GestureEvent::ScrollEnd);
                self.last_scroll_y = None;
                self.state = GestureState::Tracking;
            }
            return GestureOutput {
                state: self.state,
                events,
                cursor_pos: self.cursor_pos,
                cursor_status: CursorStatus::Clutch,
                cursor_frozen: true,
                reset_cursor_residual: true,
                click_armed: false,
                lock_hold_progress: 0.0,
                dwell_progress: 0.0,
                filtered_landmarks: Some(pts),
            };
        }

        // 3. Sign Metal holds 1.0 s to Lock sensor
        if is_metal {
            self.click_armed = false;
            self.reset_click_candidate();
            self.reset_dwell();
            self.reset_discrete_scroll();
            self.clutch_cooldown_frames = 1;
            self.update_cursor(
                filtered_anchor,
                frame_w,
                frame_h,
                s,
                timestamp_ms,
                true,
                &mut events,
            );
            if self.state == GestureState::Scrolling {
                events.push(GestureEvent::ScrollEnd);
                self.last_scroll_y = None;
                self.state = GestureState::Tracking;
            }
            let start = *self.lock_hold_start_ms.get_or_insert(timestamp_ms);
            let held = timestamp_ms - start;
            lock_hold_progress = ((held / lock_ms) as f32).clamp(0.0, 1.0);
            if held >= lock_ms {
                self.state = GestureState::Locked;
                self.lock_hold_start_ms = None;
                self.unlock_armed = false;
                self.clear_all_transient();
                events.push(GestureEvent::Locked);
            }
            return GestureOutput {
                state: self.state,
                events,
                cursor_pos: self.cursor_pos,
                cursor_status: CursorStatus::Metal,
                cursor_frozen: true,
                reset_cursor_residual: true,
                click_armed: false,
                lock_hold_progress,
                dwell_progress: 0.0,
                filtered_landmarks: Some(pts),
            };
        }
        self.lock_hold_start_ms = None;

        // 4. 4-Finger Scroll anchored at 4-fingertip midpoint [8, 12, 16, 20]
        if is_scroll {
            self.click_armed = false;
            self.reset_click_candidate();
            self.reset_dwell();
            self.clutch_cooldown_frames = 1;
            self.update_cursor(
                filtered_anchor,
                frame_w,
                frame_h,
                s,
                timestamp_ms,
                true,
                &mut events,
            );
            let (_, scroll_y) = four_finger_midpoint(&pts);

            if self.config.scroll_mode == ScrollMode::Discrete {
                let start_ms = *self.scroll_pose_start_ms.get_or_insert(timestamp_ms);
                let held_ms = timestamp_ms - start_ms;

                if self.discrete_anchor_y.is_none() {
                    if held_ms < self.config.scroll_stable_ms {
                        return GestureOutput {
                            state: self.state,
                            events,
                            cursor_pos: self.cursor_pos,
                            cursor_status: CursorStatus::ScrollArming,
                            cursor_frozen: true,
                            reset_cursor_residual: true,
                            click_armed: false,
                            lock_hold_progress: 0.0,
                            dwell_progress: 0.0,
                            filtered_landmarks: Some(pts),
                        };
                    }
                    self.discrete_anchor_y = Some(scroll_y);
                    self.discrete_ready = true;
                    self.discrete_stationary_ref_y = None;
                    self.discrete_stationary_since_ms = None;
                    self.state = GestureState::Scrolling;
                    events.push(GestureEvent::ScrollStart {
                        mode: ScrollMode::Discrete,
                    });
                }

                let anchor_y = self.discrete_anchor_y.unwrap_or(scroll_y);
                let dy = (scroll_y - anchor_y) / s;
                if self.discrete_ready
                    && dy.abs() > self.config.scroll_trigger_ratio
                    && timestamp_ms >= self.discrete_cooldown_until_ms
                {
                    let mut direction = if dy > 0.0 {
                        ScrollDirection::Down
                    } else {
                        ScrollDirection::Up
                    };
                    if self.config.invert_discrete_scroll {
                        direction = match direction {
                            ScrollDirection::Down => ScrollDirection::Up,
                            ScrollDirection::Up => ScrollDirection::Down,
                        };
                    }
                    events.push(GestureEvent::ScrollStep { direction, dy });
                    self.discrete_ready = false;
                    self.discrete_cooldown_until_ms = timestamp_ms + self.config.scroll_cooldown_ms;
                    self.discrete_stationary_ref_y = None;
                    self.discrete_stationary_since_ms = None;
                } else if !self.discrete_ready {
                    if dy.abs() < self.config.scroll_return_ratio {
                        match self.discrete_stationary_ref_y {
                            None => {
                                self.discrete_stationary_ref_y = Some(scroll_y);
                                self.discrete_stationary_since_ms = Some(timestamp_ms);
                            }
                            Some(ref_y)
                                if (scroll_y - ref_y).abs() / s
                                    > self.config.scroll_stationary_tol =>
                            {
                                self.discrete_stationary_ref_y = Some(scroll_y);
                                self.discrete_stationary_since_ms = Some(timestamp_ms);
                            }
                            _ => {}
                        }
                        let st_elapsed =
                            timestamp_ms - self.discrete_stationary_since_ms.unwrap_or(timestamp_ms);
                        if st_elapsed >= self.config.scroll_stationary_ms
                            && timestamp_ms >= self.discrete_cooldown_until_ms
                        {
                            self.discrete_ready = true;
                            self.discrete_stationary_ref_y = None;
                            self.discrete_stationary_since_ms = None;
                        }
                    } else {
                        self.discrete_stationary_ref_y = None;
                        self.discrete_stationary_since_ms = None;
                    }
                }
            } else {
                // Continuous inertial scroll
                self.reset_discrete_scroll();
                if self.state != GestureState::Scrolling {
                    self.state = GestureState::Scrolling;
                    self.last_scroll_y = Some(scroll_y);
                    events.push(GestureEvent::ScrollStart {
                        mode: ScrollMode::Continuous,
                    });
                } else {
                    let prev_y = self.last_scroll_y.unwrap_or(scroll_y);
                    let dy_px = scroll_y - prev_y;
                    self.last_scroll_y = Some(scroll_y);
                    if dy_px.abs() > 0.5 {
                        events.push(GestureEvent::Scroll {
                            dy_px,
                            dy_norm: dy_px / s,
                        });
                    }
                }
            }

            return GestureOutput {
                state: self.state,
                events,
                cursor_pos: self.cursor_pos,
                cursor_status: CursorStatus::Scroll,
                cursor_frozen: true,
                reset_cursor_residual: true,
                click_armed: false,
                lock_hold_progress: 0.0,
                dwell_progress: 0.0,
                filtered_landmarks: Some(pts),
            };
        }

        // Exiting 4-finger pose cleanly clears discrete anchor
        self.reset_discrete_scroll();
        if self.state == GestureState::Scrolling {
            events.push(GestureEvent::ScrollEnd);
            self.last_scroll_y = None;
            self.state = GestureState::Tracking;
        }

        // 5. 2-Finger Cursor (8, 12) & 3-Finger Click (+Thumb = Left, +Pinky = Right)
        let index_up = ext.index > self.config.ext_up;
        let middle_up = ext.middle > self.config.ext_up;
        if !index_up || !middle_up {
            self.click_armed = false;
            self.reset_click_candidate();
            self.reset_dwell();
            self.clutch_cooldown_frames = 1;
            self.update_cursor(
                filtered_anchor,
                frame_w,
                frame_h,
                s,
                timestamp_ms,
                true,
                &mut events,
            );
            return GestureOutput {
                state: self.state,
                events,
                cursor_pos: self.cursor_pos,
                cursor_status: CursorStatus::Transition,
                cursor_frozen: true,
                reset_cursor_residual: true,
                click_armed: false,
                lock_hold_progress: 0.0,
                dwell_progress: 0.0,
                filtered_landmarks: Some(pts),
            };
        }

        let ring_down = ext.ring < self.config.other_curled_max;
        let pinky_down = ext.pinky < self.config.other_curled_max;
        let thumb_rest = thumb_spread <= self.config.thumb_rest_max;
        let clean_two = ring_down && pinky_down && thumb_rest;

        if self.state == GestureState::Cooldown
            && timestamp_ms >= self.cooldown_until_ms
            && clean_two
        {
            self.state = GestureState::Tracking;
        }

        if clean_two && self.state == GestureState::Tracking {
            self.click_armed = true;
            self.reset_click_candidate();
        }

        let mut cursor_frozen = false;
        let mut reset_cursor_residual = false;
        let mut cursor_status = CursorStatus::Active;

        let thumb_opening = thumb_spread > self.config.thumb_freeze_above && ring_down && pinky_down;
        let pinky_opening = self.config.enable_right_click
            && ext.pinky > self.config.trigger_freeze_above
            && ring_down
            && thumb_rest;

        if self.click_armed && (thumb_opening || pinky_opening) {
            cursor_frozen = true;
            reset_cursor_residual = true;
            cursor_status = CursorStatus::Freeze;
        }

        if self.click_armed
            && self.state == GestureState::Tracking
            && timestamp_ms >= self.cooldown_until_ms
        {
            let mut cand: Option<(ClickButton, ClickSource, f64)> = None;
            if thumb_out && thumb_spread > self.config.thumb_click_up && ring_down && pinky_down {
                cand = Some((
                    ClickButton::Left,
                    ClickSource::ThumbRaise,
                    self.config.click_debounce_ms,
                ));
            } else if self.config.enable_right_click
                && ext.pinky > self.config.trigger_up
                && ring_down
                && (ext.pinky - ext.ring) >= self.config.trigger_diff_min
                && thumb_rest
            {
                cand = Some((
                    ClickButton::Right,
                    ClickSource::PinkyRaise,
                    self.config.right_click_debounce_ms,
                ));
            }

            if let Some((btn, source, debounce_ms)) = cand {
                cursor_frozen = true;
                reset_cursor_residual = true;
                cursor_status = CursorStatus::Freeze;
                if self.click_candidate == Some(btn) {
                    let start = self.click_start_ms.unwrap_or(timestamp_ms);
                    if timestamp_ms - start >= debounce_ms {
                        events.push(GestureEvent::Click {
                            button: btn,
                            source,
                            x: self.cursor_pos.0,
                            y: self.cursor_pos.1,
                        });
                        self.click_armed = false;
                        self.reset_click_candidate();
                        self.reset_dwell();
                        self.dwell_fired_here = true;
                        self.state = GestureState::Cooldown;
                        self.cooldown_until_ms = timestamp_ms + self.config.click_cooldown_ms;
                    }
                } else {
                    self.click_candidate = Some(btn);
                    self.click_start_ms = Some(timestamp_ms);
                }
            } else {
                self.reset_click_candidate();
            }
        } else if self.state == GestureState::Cooldown && !clean_two {
            cursor_frozen = true;
            reset_cursor_residual = true;
            cursor_status = CursorStatus::Freeze;
        }

        if cursor_frozen {
            self.clutch_cooldown_frames = 1;
        }

        self.update_cursor(
            filtered_anchor,
            frame_w,
            frame_h,
            s,
            timestamp_ms,
            cursor_frozen,
            &mut events,
        );

        // Optional Dwell Click in clean [Thumb rest, Index UP, Middle UP, Ring DOWN, Pinky DOWN]
        if self.config.dwell_click_enabled
            && self.state == GestureState::Tracking
            && !cursor_frozen
            && clean_two
        {
            match self.dwell_anchor {
                None => {
                    self.dwell_anchor = Some(self.cursor_pos);
                    self.dwell_start_ms = Some(timestamp_ms);
                }
                Some(anchor) => {
                    let d = (self.cursor_pos.0 - anchor.0).hypot(self.cursor_pos.1 - anchor.1);
                    if d > self.config.dwell_radius {
                        self.dwell_anchor = Some(self.cursor_pos);
                        self.dwell_start_ms = Some(timestamp_ms);
                        if d > self.config.dwell_radius * 1.4 {
                            self.dwell_fired_here = false;
                        }
                    } else if !self.dwell_fired_here {
                        let elapsed = timestamp_ms - self.dwell_start_ms.unwrap_or(timestamp_ms);
                        dwell_progress =
                            ((elapsed / self.config.dwell_ms.max(1.0)) as f32).clamp(0.0, 1.0);
                        if elapsed >= self.config.dwell_ms {
                            events.push(GestureEvent::Click {
                                button: ClickButton::Left,
                                source: ClickSource::Dwell,
                                x: self.cursor_pos.0,
                                y: self.cursor_pos.1,
                            });
                            self.dwell_fired_here = true;
                            dwell_progress = 0.0;
                        }
                    }
                }
            }
        } else {
            self.reset_dwell();
        }

        GestureOutput {
            state: self.state,
            events,
            cursor_pos: self.cursor_pos,
            cursor_status,
            cursor_frozen,
            reset_cursor_residual,
            click_armed: self.click_armed,
            lock_hold_progress,
            dwell_progress,
            filtered_landmarks: Some(pts),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_hand(
        origin_x: f32,
        origin_y: f32,
        index_up: bool,
        middle_up: bool,
        ring_up: bool,
        pinky_up: bool,
        thumb_out: bool,
    ) -> [Point3D; 21] {
        let scale = 100.0;
        let palm_w = 80.0;
        let mut px = [Point3D {
            x: origin_x,
            y: origin_y,
            z: 0.0,
        }; 21];
        px[0] = Point3D { x: origin_x, y: origin_y, z: 0.0 };
        px[5] = Point3D { x: origin_x - palm_w * 0.4, y: origin_y - scale * 0.9, z: 0.0 };
        px[9] = Point3D { x: origin_x, y: origin_y - scale, z: 0.0 };
        px[13] = Point3D { x: origin_x + palm_w * 0.25, y: origin_y - scale * 0.92, z: 0.0 };
        px[17] = Point3D { x: origin_x + palm_w * 0.45, y: origin_y - scale * 0.8, z: 0.0 };

        px[6] = Point3D { x: px[5].x, y: px[5].y - 30.0, z: 0.0 };
        px[10] = Point3D { x: px[9].x, y: px[9].y - 32.0, z: 0.0 };
        px[14] = Point3D { x: px[13].x, y: px[13].y - 30.0, z: 0.0 };
        px[18] = Point3D { x: px[17].x, y: px[17].y - 26.0, z: 0.0 };

        px[3] = Point3D { x: origin_x - palm_w * 0.6, y: origin_y - scale * 0.55, z: 0.0 };
        px[4] = if thumb_out {
            Point3D { x: origin_x - palm_w * 1.15, y: origin_y - scale * 0.55, z: 0.0 }
        } else {
            Point3D { x: origin_x - palm_w * 0.35, y: origin_y - scale * 0.68, z: 0.0 }
        };

        let (x5, x9, x13, x17) = (px[5].x, px[9].x, px[13].x, px[17].x);
        let mut set_tip = |tip: usize, pip: usize, mcp_x: f32, up: bool| {
            let pip_y = px[pip].y;
            px[tip] = if up {
                Point3D { x: mcp_x, y: pip_y - 45.0, z: 0.0 }
            } else {
                Point3D { x: mcp_x, y: origin_y - scale * 0.75, z: 0.0 }
            };
        };
        set_tip(8, 6, x5, index_up);
        set_tip(12, 10, x9, middle_up);
        set_tip(16, 14, x13, ring_up);
        set_tip(20, 18, x17, pinky_up);
        px
    }

    fn make_engine(scroll_mode: ScrollMode) -> GestureEngine {
        GestureEngine::new(GestureConfig {
            min_cutoff: 50.0,
            beta: 5.0,
            d_cutoff: 5.0,
            scroll_mode,
            ..GestureConfig::default()
        })
    }

    #[test]
    fn velocity_gain_and_125hz_interpolator_preserve_total_delta() {
        let cfg = GestureConfig::default();
        let (dx0, dy0) = compute_velocity_cursor_delta_px(1.0, 0.5, 100.0, 0.033, &cfg);
        assert_eq!((dx0, dy0), (0.0, 0.0));

        // -10 px mirrored -> +10 px, s=100, dt=0.1 -> n=0.10, speed=1.0, gain=600
        let (dx_m, _) = compute_velocity_cursor_delta_px(-10.0, 0.0, 100.0, 0.1, &cfg);
        assert!((dx_m - (0.10 - 0.015) * 600.0).abs() < 1e-3);

        let mut interp = CursorInterpolator125Hz::new(0.18, 0.05);
        interp.add_delta(100.0, 0.0);
        let first = interp.step(0.0);
        assert_eq!(first.0, 18);
        let mut sum = first.0;
        for i in 1..=80 {
            sum += interp.step((i * 8) as f64).0;
        }
        assert_eq!(sum, 100);
        assert_eq!(interp.sisa_x, 0.0);

        interp.add_delta(200.0, -50.0);
        interp.clear_residual();
        assert_eq!(interp.step(1000.0), (0, 0));
    }

    #[test]
    fn cursor_tracks_fingertips_8_12_and_thumb_click_fires_left_pinky_fires_right() {
        let mut eng = make_engine(ScrollMode::Continuous);
        let two_rest = make_hand(320.0, 320.0, true, true, false, false, false);
        let thumb_left = make_hand(320.0, 320.0, true, true, false, false, true);
        let pinky_right = make_hand(320.0, 320.0, true, true, false, true, false);
        let fist = make_hand(320.0, 320.0, false, false, false, false, false);

        // Moving fingertips (8, 12) moves cursor even if wrist/palm stay fixed
        eng.update(Some(&two_rest), 640.0, 480.0, 0.0);
        let pos0 = eng.cursor_pos;
        let mut tips_left = two_rest;
        tips_left[8].x -= 24.0;
        tips_left[12].x -= 24.0;
        let moved = eng.update(Some(&tips_left), 640.0, 480.0, 33.0);
        assert!(moved.cursor_pos.0 > pos0.0);

        // Re-settle cleanly, arm, then open Thumb -> Left Click (ThumbRaise)
        let armed = eng.update(Some(&two_rest), 640.0, 480.0, 100.0);
        assert!(armed.click_armed);
        let pos_armed = armed.cursor_pos;

        let freezing = eng.update(Some(&thumb_left), 640.0, 480.0, 133.0);
        assert!(freezing.cursor_frozen);
        assert!(freezing.reset_cursor_residual);
        assert!(freezing.events.is_empty());

        let clicked = eng.update(Some(&thumb_left), 640.0, 480.0, 220.0);
        assert!(matches!(
            clicked.events.as_slice(),
            [GestureEvent::Click {
                button: ClickButton::Left,
                source: ClickSource::ThumbRaise,
                ..
            }]
        ));
        assert_eq!(clicked.cursor_pos, pos_armed);

        // Holding thumb out does NOT repeat click
        assert!(eng.update(Some(&thumb_left), 640.0, 480.0, 600.0).events.is_empty());

        // Return thumb to rest past cooldown -> re-arms with zero jump; raise Pinky -> Right Click
        let back = eng.update(Some(&two_rest), 640.0, 480.0, 650.0);
        assert_eq!(back.cursor_pos, pos_armed);
        assert!(back.click_armed);

        eng.update(Some(&pinky_right), 640.0, 480.0, 683.0);
        let rclick = eng.update(Some(&pinky_right), 640.0, 480.0, 790.0);
        assert!(matches!(
            rclick.events.as_slice(),
            [GestureEvent::Click {
                button: ClickButton::Right,
                source: ClickSource::PinkyRaise,
                ..
            }]
        ));

        // Fist never clicks
        eng.update(Some(&two_rest), 640.0, 480.0, 1200.0);
        let clutch = eng.update(Some(&fist), 640.0, 480.0, 1233.0);
        assert_eq!(clutch.cursor_status, CursorStatus::Clutch);
        assert!(clutch.events.is_empty());
    }

    #[test]
    fn discrete_four_finger_scroll_arms_fires_once_and_rearms() {
        let mut eng = make_engine(ScrollMode::Discrete);
        let four0 = make_hand(320.0, 320.0, true, true, true, true, false);
        let four_down = make_hand(320.0, 370.0, true, true, true, true, false);
        let four_back = make_hand(320.0, 325.0, true, true, true, true, false);
        let four_up = make_hand(320.0, 270.0, true, true, true, true, false);
        let two_rest = make_hand(320.0, 320.0, true, true, false, false, false);

        // < 150 ms stays arming
        let a0 = eng.update(Some(&four0), 640.0, 480.0, 0.0);
        assert_eq!(a0.cursor_status, CursorStatus::ScrollArming);
        assert!(a0.events.is_empty());

        // >= 150 ms locks anchor
        let a1 = eng.update(Some(&four0), 640.0, 480.0, 160.0);
        assert_eq!(a1.state, GestureState::Scrolling);
        assert!(matches!(a1.events.first(), Some(GestureEvent::ScrollStart { mode: ScrollMode::Discrete })));

        // Swing down by +50 px (dy = +0.50 > 0.40) -> exact 1 Down
        let s1 = eng.update(Some(&four_down), 640.0, 480.0, 200.0);
        assert!(matches!(
            s1.events.as_slice(),
            [GestureEvent::ScrollStep { direction: ScrollDirection::Down, .. }]
        ));

        // Holding never double-fires
        assert!(eng.update(Some(&four_down), 640.0, 480.0, 1000.0).events.is_empty());

        // Return near anchor + stationary 250 ms + cooldown >= 600 ms -> re-arms
        eng.update(Some(&four_back), 640.0, 480.0, 1050.0);
        eng.update(Some(&four_back), 640.0, 480.0, 1320.0);
        let s2 = eng.update(Some(&four_up), 640.0, 480.0, 1360.0);
        assert!(matches!(
            s2.events.as_slice(),
            [GestureEvent::ScrollStep { direction: ScrollDirection::Up, .. }]
        ));

        // Leaving 4-finger pose emits ScrollEnd & resets anchor
        let end = eng.update(Some(&two_rest), 640.0, 480.0, 1400.0);
        assert!(matches!(end.events.as_slice(), [GestureEvent::ScrollEnd]));
        assert!(eng.discrete_anchor_y.is_none());
    }

    #[test]
    fn sign_metal_locks_and_unlocks_after_1s_release_required() {
        let mut eng = make_engine(ScrollMode::Continuous);
        let metal = make_hand(320.0, 320.0, true, false, false, true, true);
        let two_rest = make_hand(320.0, 320.0, true, true, false, false, false);

        eng.update(Some(&metal), 640.0, 480.0, 0.0);
        let locked = eng.update(Some(&metal), 640.0, 480.0, 1020.0);
        assert_eq!(locked.state, GestureState::Locked);
        assert!(matches!(locked.events.as_slice(), [GestureEvent::Locked]));

        // Keeping metal held stays locked
        assert_eq!(eng.update(Some(&metal), 640.0, 480.0, 2500.0).state, GestureState::Locked);

        // Release then hold 1 s -> unlocks
        eng.update(Some(&two_rest), 640.0, 480.0, 2600.0);
        eng.update(Some(&metal), 640.0, 480.0, 2700.0);
        let unlocked = eng.update(Some(&metal), 640.0, 480.0, 3720.0);
        assert_eq!(unlocked.state, GestureState::Tracking);
        assert!(matches!(unlocked.events.as_slice(), [GestureEvent::Unlocked]));
    }
}
