use serde::{Deserialize, Serialize};

use crate::config::GestureThresholds;
use crate::gesture::filter::LandmarkFilter21;
use crate::inference::landmark::Point3D;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CursorMapping {
    Relative,
    Absolute,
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
    PinkyRaise,
    RingRaise,
    Dwell,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorStatus {
    Idle,
    Active,
    Freeze,
    Scroll,
    Clutch,
    Metal,
    Transition,
    Locked,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GestureEvent {
    CursorMoveRelative {
        dx_norm: f32,
        dy_norm: f32,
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
    ScrollStart,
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
    pub roi: [f32; 4],
    pub k_ratio: f32,
    pub ext_up: f32,
    pub other_curled_max: f32,
    pub trigger_freeze_above: f32,
    pub trigger_up: f32,
    pub trigger_diff_min: f32,
    pub scroll_ext_up: f32,
    pub click_debounce_ms: f64,
    pub click_cooldown_ms: f64,
    pub enable_right_click: bool,
    pub dwell_click_enabled: bool,
    pub dwell_ms: f64,
    pub dwell_radius: f32,
    pub require_thumb_tucked_for_scroll: bool,
    pub lock_hold_ms: f64,
    pub metal_extend_ratio: f32,
    pub metal_thumb_spread_min: f32,
    pub cursor_deadzone_norm: f32,
    pub cursor_sensitivity: f32,
    pub cursor_accel_min: f32,
    pub cursor_accel_slope: f32,
    pub cursor_accel_max: f32,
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
            roi: [0.35, 0.25, 0.85, 0.78],
            k_ratio: 1.2,
            ext_up: 1.15,
            other_curled_max: 1.08,
            trigger_freeze_above: 1.06,
            trigger_up: 1.14,
            trigger_diff_min: 0.10,
            scroll_ext_up: 1.14,
            click_debounce_ms: 90.0,
            click_cooldown_ms: 280.0,
            enable_right_click: true,
            dwell_click_enabled: false,
            dwell_ms: 550.0,
            dwell_radius: 0.025,
            require_thumb_tucked_for_scroll: false,
            lock_hold_ms: 1000.0,
            metal_extend_ratio: 1.12,
            metal_thumb_spread_min: 0.38,
            cursor_deadzone_norm: 0.015,
            cursor_sensitivity: 1.35,
            cursor_accel_min: 0.45,
            cursor_accel_slope: 6.5,
            cursor_accel_max: 2.4,
            idle_timeout_ms: 2000.0,
            min_cutoff: 1.0,
            beta: 5.0,
            d_cutoff: 1.0,
        }
    }
}

impl GestureConfig {
    pub fn from_thresholds(t: &GestureThresholds, roi: [f32; 4]) -> Self {
        Self {
            roi,
            k_ratio: t.k_ratio,
            ext_up: t.ext_up,
            other_curled_max: t.other_curled_max,
            trigger_freeze_above: t.trigger_freeze_above,
            trigger_up: t.trigger_up,
            trigger_diff_min: t.trigger_diff_min,
            scroll_ext_up: t.scroll_ext_up,
            click_debounce_ms: t.click_debounce_ms as f64,
            click_cooldown_ms: t.click_cooldown_ms as f64,
            enable_right_click: t.enable_right_click,
            dwell_click_enabled: t.dwell_click_enabled,
            dwell_ms: t.dwell_ms as f64,
            lock_hold_ms: t.lock_hold_ms as f64,
            cursor_deadzone_norm: t.cursor_deadzone_norm,
            cursor_sensitivity: t.cursor_sensitivity,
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
    pub click_armed: bool,
    pub lock_hold_progress: f32,
    pub dwell_progress: f32,
}

#[inline]
fn dist2d(a: Point3D, b: Point3D) -> f32 {
    (a.x - b.x).hypot(a.y - b.y)
}

#[inline]
fn clamp01(v: f32) -> f32 {
    v.clamp(0.0, 1.0)
}

pub fn palm_scale(pts: &[Point3D; 21], k_ratio: f32) -> f32 {
    dist2d(pts[0], pts[9])
        .max(k_ratio * dist2d(pts[5], pts[17]))
        .max(1.0)
}

pub fn two_finger_midpoint(pts: &[Point3D; 21]) -> (f32, f32) {
    ((pts[8].x + pts[12].x) * 0.5, (pts[8].y + pts[12].y) * 0.5)
}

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

pub fn is_thumb_extended(pts: &[Point3D; 21], scale: f32, thumb_spread_min: f32) -> bool {
    let s = scale.max(1.0);
    dist2d(pts[4], pts[9]) > dist2d(pts[3], pts[9]) * 1.05
        && dist2d(pts[4], pts[5]) / s > thumb_spread_min
}

pub fn detect_fist(ext: &FingerExtensions) -> bool {
    ext.index < 1.02 && ext.middle < 1.02 && ext.ring < 1.02 && ext.pinky < 1.02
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

pub fn compute_relative_cursor_delta(
    dx_px: f32,
    dy_px: f32,
    scale: f32,
    cfg: &GestureConfig,
) -> (f32, f32) {
    let s = scale.max(1.0);
    let dx = if cfg.mirror_x { -dx_px } else { dx_px };
    let dy = dy_px;
    let d_norm = dx.hypot(dy) / s;
    let dz = cfg.cursor_deadzone_norm;
    if d_norm <= dz {
        return (0.0, 0.0);
    }
    let eff = d_norm - dz;
    let scale_dir = eff / d_norm;
    let accel = (cfg.cursor_accel_min + eff * cfg.cursor_accel_slope).min(cfg.cursor_accel_max);
    let step_x = ((dx * scale_dir) / s) * accel * cfg.cursor_sensitivity * 0.42;
    let step_y = ((dy * scale_dir) / s) * accel * cfg.cursor_sensitivity * 0.42;
    (step_x, step_y)
}

/// Exact Rust port of DoomScroll Versi 8 `phase0-ergo/gesture-engine.js`:
/// - `[1, 1, 0, 0]` (Index + Middle midpoint `(8, 12)`): cursor control
/// - `[1, 1, 0, 1]` (+ Pinky raise, 90 ms debounce): Left Click
/// - `[1, 1, 1, 0]` (+ Ring raise, 90 ms debounce, optional): Right Click
/// - `[1, 1, 1, 1]` (4 fingers centroid `[8, 12, 16, 20]`): Scroll
/// - `[0, 0, 0, 0]` (Fist): Clutch (zero jump, never locks)
/// - `[1, 0, 0, 1]` + Thumb (Sign Metal, 1.0 s): Lock / Unlock
pub struct GestureEngine {
    pub config: GestureConfig,
    filter: LandmarkFilter21,
    pub state: GestureState,
    last_hand_seen_ms: Option<f64>,

    pub cursor_pos: (f32, f32),
    prev_anchor_px: Option<(f32, f32)>,
    clutch_cooldown_frames: u8,

    click_armed: bool,
    click_candidate: Option<ClickButton>,
    click_start_ms: Option<f64>,
    cooldown_until_ms: f64,

    dwell_anchor: Option<(f32, f32)>,
    dwell_start_ms: Option<f64>,
    dwell_fired_here: bool,

    last_scroll_y: Option<f32>,

    lock_hold_start_ms: Option<f64>,
    unlock_armed: bool,
}

impl GestureEngine {
    pub fn new(config: GestureConfig) -> Self {
        let filter = LandmarkFilter21::new(config.min_cutoff, config.beta, config.d_cutoff);
        Self {
            config,
            filter,
            state: GestureState::Idle,
            last_hand_seen_ms: None,
            cursor_pos: (0.5, 0.5),
            prev_anchor_px: None,
            clutch_cooldown_frames: 0,
            click_armed: false,
            click_candidate: None,
            click_start_ms: None,
            cooldown_until_ms: 0.0,
            dwell_anchor: None,
            dwell_start_ms: None,
            dwell_fired_here: false,
            last_scroll_y: None,
            lock_hold_start_ms: None,
            unlock_armed: false,
        }
    }

    pub fn update_config(&mut self, config: GestureConfig) {
        self.config = config;
        self.filter
            .set_params(config.min_cutoff, config.beta, config.d_cutoff);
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
        self.prev_anchor_px = None;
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
            self.filter.reset();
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
        pts: &[Point3D; 21],
        frame_w: f32,
        frame_h: f32,
        scale: f32,
        frozen: bool,
        events: &mut Vec<GestureEvent>,
    ) {
        let anchor = two_finger_midpoint(pts);
        if self.config.cursor_mapping == CursorMapping::Absolute {
            self.prev_anchor_px = Some(anchor);
            if !frozen {
                let pos = self.map_cursor_absolute(anchor, frame_w, frame_h);
                self.cursor_pos = pos;
                events.push(GestureEvent::CursorMoveAbsolute { x: pos.0, y: pos.1 });
            }
            return;
        }

        let Some(prev) = self.prev_anchor_px else {
            self.prev_anchor_px = Some(anchor);
            return;
        };
        let dx_px = anchor.0 - prev.0;
        let dy_px = anchor.1 - prev.1;
        self.prev_anchor_px = Some(anchor);
        if frozen {
            return;
        }
        if self.clutch_cooldown_frames > 0 {
            self.clutch_cooldown_frames -= 1;
            return;
        }

        let (step_x, step_y) = compute_relative_cursor_delta(dx_px, dy_px, scale, &self.config);
        if step_x != 0.0 || step_y != 0.0 {
            self.cursor_pos = (
                clamp01(self.cursor_pos.0 + step_x),
                clamp01(self.cursor_pos.1 + step_y),
            );
            events.push(GestureEvent::CursorMoveRelative {
                dx_norm: step_x,
                dy_norm: step_y,
            });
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
            self.prev_anchor_px = None;
            self.clutch_cooldown_frames = 0;
            self.reset_click_candidate();
            self.reset_dwell();

            if self.state == GestureState::Scrolling {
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
                    self.filter.reset();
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
                click_armed: self.click_armed,
                lock_hold_progress: 0.0,
                dwell_progress: 0.0,
            };
        };

        self.last_hand_seen_ms = Some(timestamp_ms);
        let pts = self.filter.filter(raw_px, frame_h, timestamp_ms);
        let s = palm_scale(&pts, self.config.k_ratio);
        let ext = compute_finger_extensions(&pts);
        let is_fist = detect_fist(&ext);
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
                    self.prev_anchor_px = None;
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
                click_armed: false,
                lock_hold_progress,
                dwell_progress: 0.0,
            };
        }

        // 2. Fist = Clutch & Neutral Rest (never locks)
        if is_fist {
            self.lock_hold_start_ms = None;
            self.click_armed = false;
            self.reset_click_candidate();
            self.reset_dwell();
            self.clutch_cooldown_frames = 1;
            self.update_cursor(&pts, frame_w, frame_h, s, true, &mut events);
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
                click_armed: false,
                lock_hold_progress: 0.0,
                dwell_progress: 0.0,
            };
        }

        // 3. Sign Metal holds 1.0 s to Lock sensor
        if is_metal {
            self.click_armed = false;
            self.reset_click_candidate();
            self.reset_dwell();
            self.clutch_cooldown_frames = 1;
            self.update_cursor(&pts, frame_w, frame_h, s, true, &mut events);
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
                click_armed: false,
                lock_hold_progress,
                dwell_progress: 0.0,
            };
        }
        self.lock_hold_start_ms = None;

        // 4. 4-Finger Scroll (average of fingertips 8, 12, 16, 20)
        if is_scroll {
            self.click_armed = false;
            self.reset_click_candidate();
            self.reset_dwell();
            self.clutch_cooldown_frames = 1;
            self.update_cursor(&pts, frame_w, frame_h, s, true, &mut events);
            let (_, scroll_y) = four_finger_midpoint(&pts);

            if self.state != GestureState::Scrolling {
                self.state = GestureState::Scrolling;
                self.last_scroll_y = Some(scroll_y);
                events.push(GestureEvent::ScrollStart);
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

            return GestureOutput {
                state: self.state,
                events,
                cursor_pos: self.cursor_pos,
                cursor_status: CursorStatus::Scroll,
                cursor_frozen: true,
                click_armed: false,
                lock_hold_progress: 0.0,
                dwell_progress: 0.0,
            };
        }

        if self.state == GestureState::Scrolling {
            events.push(GestureEvent::ScrollEnd);
            self.last_scroll_y = None;
            self.state = GestureState::Tracking;
        }

        // 5. 2-Finger Cursor & 3-Finger Raise Click ([1,1,0,1] Left, [1,1,1,0] Right)
        let index_up = ext.index > self.config.ext_up;
        let middle_up = ext.middle > self.config.ext_up;
        if !index_up || !middle_up {
            self.click_armed = false;
            self.reset_click_candidate();
            self.reset_dwell();
            self.clutch_cooldown_frames = 1;
            self.update_cursor(&pts, frame_w, frame_h, s, true, &mut events);
            return GestureOutput {
                state: self.state,
                events,
                cursor_pos: self.cursor_pos,
                cursor_status: CursorStatus::Transition,
                cursor_frozen: true,
                click_armed: false,
                lock_hold_progress: 0.0,
                dwell_progress: 0.0,
            };
        }

        let ring_down = ext.ring < self.config.other_curled_max;
        let pinky_down = ext.pinky < self.config.other_curled_max;
        let clean_two = ring_down && pinky_down;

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
        let mut cursor_status = CursorStatus::Active;
        if self.click_armed
            && (ext.pinky > self.config.trigger_freeze_above
                || ext.ring > self.config.trigger_freeze_above)
        {
            cursor_frozen = true;
            cursor_status = CursorStatus::Freeze;
        }

        if self.click_armed
            && self.state == GestureState::Tracking
            && timestamp_ms >= self.cooldown_until_ms
        {
            let mut cand = None;
            if ext.pinky > self.config.trigger_up
                && ring_down
                && (ext.pinky - ext.ring) >= self.config.trigger_diff_min
            {
                cand = Some(ClickButton::Left);
            } else if self.config.enable_right_click
                && ext.ring > self.config.trigger_up
                && pinky_down
                && (ext.ring - ext.pinky) >= self.config.trigger_diff_min
            {
                cand = Some(ClickButton::Right);
            }

            if let Some(btn) = cand {
                cursor_frozen = true;
                cursor_status = CursorStatus::Freeze;
                if self.click_candidate == Some(btn) {
                    let start = self.click_start_ms.unwrap_or(timestamp_ms);
                    if timestamp_ms - start >= self.config.click_debounce_ms {
                        let source = match btn {
                            ClickButton::Left => ClickSource::PinkyRaise,
                            ClickButton::Right => ClickSource::RingRaise,
                        };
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
            cursor_status = CursorStatus::Freeze;
        }

        if cursor_frozen {
            self.clutch_cooldown_frames = 1;
        }

        self.update_cursor(&pts, frame_w, frame_h, s, cursor_frozen, &mut events);

        // Optional Dwell Click in clean [1, 1, 0, 0]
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
            click_armed: self.click_armed,
            lock_hold_progress: 0.0,
            dwell_progress,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: f32 = 640.0;
    const H: f32 = 480.0;

    fn make_hand(
        origin_x: f32,
        origin_y: f32,
        index_up: bool,
        middle_up: bool,
        ring_up: bool,
        pinky_up: bool,
        thumb_out: bool,
    ) -> [Point3D; 21] {
        let scale = 100.0f32;
        let palm_w = 80.0f32;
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
            Point3D { x: origin_x - palm_w * 0.25, y: origin_y - scale * 0.72, z: 0.0 }
        };

        let set_tip = |px: &mut [Point3D; 21], tip: usize, pip: usize, mcp_x: f32, up: bool| {
            px[tip] = if up {
                Point3D { x: mcp_x, y: px[pip].y - 45.0, z: 0.0 }
            } else {
                Point3D { x: mcp_x, y: origin_y - scale * 0.75, z: 0.0 }
            };
        };
        let (x5, x9, x13, x17) = (px[5].x, px[9].x, px[13].x, px[17].x);
        set_tip(&mut px, 8, 6, x5, index_up);
        set_tip(&mut px, 12, 10, x9, middle_up);
        set_tip(&mut px, 16, 14, x13, ring_up);
        set_tip(&mut px, 20, 18, x17, pinky_up);
        px
    }

    fn make_engine() -> GestureEngine {
        GestureEngine::new(GestureConfig {
            min_cutoff: 50.0,
            beta: 5.0,
            d_cutoff: 5.0,
            ..GestureConfig::default()
        })
    }

    #[test]
    fn three_finger_left_and_right_click_and_asymmetric_scroll_transitions() {
        let mut eng = make_engine();
        let two_up = make_hand(320.0, 320.0, true, true, false, false, true);
        let left_pose = make_hand(320.0, 320.0, true, true, false, true, true);
        let right_pose = make_hand(320.0, 320.0, true, true, true, false, true);
        let four_scroll = make_hand(320.0, 320.0, true, true, true, true, false);
        let fist = make_hand(320.0, 320.0, false, false, false, false, true);

        let r0 = eng.update(Some(&two_up), W, H, 0.0);
        assert!(r0.click_armed);
        let pos_armed = r0.cursor_pos;

        // Pinky raise debounce 90 ms
        let r1 = eng.update(Some(&left_pose), W, H, 33.0);
        assert!(r1.cursor_frozen);
        assert!(r1.events.is_empty());
        assert!(eng.update(Some(&left_pose), W, H, 100.0).events.is_empty());
        let r2 = eng.update(Some(&left_pose), W, H, 130.0);
        assert!(matches!(
            r2.events.as_slice(),
            [GestureEvent::Click {
                button: ClickButton::Left,
                source: ClickSource::PinkyRaise,
                ..
            }]
        ));
        assert_eq!(r2.cursor_pos, pos_armed);

        // Must not repeat while held
        assert!(eng.update(Some(&left_pose), W, H, 500.0).events.is_empty());

        // Return to [1,1,0,0] past cooldown -> re-arm & Ring raise = Right Click
        let r3 = eng.update(Some(&two_up), W, H, 533.0);
        assert_eq!(r3.cursor_pos, pos_armed);
        assert!(r3.click_armed);
        eng.update(Some(&right_pose), W, H, 566.0);
        let r4 = eng.update(Some(&right_pose), W, H, 670.0);
        assert!(matches!(
            r4.events.as_slice(),
            [GestureEvent::Click {
                button: ClickButton::Right,
                source: ClickSource::RingRaise,
                ..
            }]
        ));

        // Fist clutch never clicks
        eng.update(Some(&two_up), W, H, 1000.0);
        let rf = eng.update(Some(&fist), W, H, 1033.0);
        assert_eq!(rf.cursor_status, CursorStatus::Clutch);
        assert!(rf.events.is_empty());

        // Asymmetric enter & exit scroll must NEVER false-click
        eng.update(Some(&two_up), W, H, 1200.0);
        eng.update(Some(&left_pose), W, H, 1233.0);
        assert!(eng.update(Some(&left_pose), W, H, 1278.0).events.is_empty());
        let rs = eng.update(Some(&four_scroll), W, H, 1300.0);
        assert_eq!(rs.state, GestureState::Scrolling);
        assert!(!rs.events.iter().any(|e| matches!(e, GestureEvent::Click { .. })));

        // Exit scroll through [1,1,0,1] held 200 ms -> ZERO false clicks
        assert!(!eng.update(Some(&left_pose), W, H, 1350.0).events.iter().any(|e| matches!(e, GestureEvent::Click { .. })));
        assert!(!eng.update(Some(&left_pose), W, H, 1550.0).events.iter().any(|e| matches!(e, GestureEvent::Click { .. })));
        assert!(eng.update(Some(&two_up), W, H, 1600.0).click_armed);
    }

    #[test]
    fn dwell_click_and_scroll_and_clutch_and_metal_lock() {
        let mut eng = make_engine();
        eng.config.dwell_click_enabled = true;
        eng.config.dwell_ms = 550.0;

        let two_up = make_hand(320.0, 320.0, true, true, false, false, true);
        eng.update(Some(&two_up), W, H, 0.0);
        let r_mid = eng.update(Some(&two_up), W, H, 300.0);
        assert!(r_mid.dwell_progress > 0.4 && r_mid.dwell_progress < 0.7);
        let r_dwell = eng.update(Some(&two_up), W, H, 560.0);
        assert!(r_dwell.events.iter().any(|e| matches!(
            e,
            GestureEvent::Click {
                source: ClickSource::Dwell,
                ..
            }
        )));

        // Two-finger midpoint cursor & Fist clutch zero-jump
        eng.config.dwell_click_enabled = false;
        let mut tips_left = two_up;
        tips_left[8].x -= 30.0;
        tips_left[12].x -= 30.0;
        let rm = eng.update(Some(&tips_left), W, H, 600.0);
        assert!(rm.cursor_pos.0 > 0.5);
        let pos_after = rm.cursor_pos;

        let fist_shifted = make_hand(430.0, 320.0, false, false, false, false, true);
        let two_shifted = make_hand(430.0, 320.0, true, true, false, false, true);
        eng.update(Some(&fist_shifted), W, H, 633.0);
        let r_rel = eng.update(Some(&two_shifted), W, H, 666.0);
        assert_eq!(r_rel.cursor_pos, pos_after);

        // Four-finger scroll emits delta & keeps cursor frozen
        let four1 = make_hand(430.0, 320.0, true, true, true, true, false);
        let four2 = make_hand(430.0, 350.0, true, true, true, true, false);
        assert_eq!(eng.update(Some(&four1), W, H, 700.0).state, GestureState::Scrolling);
        let r_sc = eng.update(Some(&four2), W, H, 733.0);
        assert!(r_sc.events.iter().any(|e| matches!(e, GestureEvent::Scroll { dy_px, .. } if *dy_px > 0.0)));
        assert_eq!(r_sc.cursor_pos, pos_after);

        // Sign Metal locks after 1000 ms and requires release before unlocking
        let metal = make_hand(430.0, 350.0, true, false, false, true, true);
        eng.update(Some(&metal), W, H, 1000.0);
        let r_lk = eng.update(Some(&metal), W, H, 2050.0);
        assert_eq!(r_lk.state, GestureState::Locked);
        assert!(r_lk.events.contains(&GestureEvent::Locked));
        assert_eq!(eng.update(Some(&metal), W, H, 3500.0).state, GestureState::Locked);

        eng.update(Some(&two_shifted), W, H, 3600.0);
        eng.update(Some(&metal), W, H, 3700.0);
        let r_un = eng.update(Some(&metal), W, H, 4750.0);
        assert_eq!(r_un.state, GestureState::Tracking);
        assert!(r_un.events.contains(&GestureEvent::Unlocked));
    }
}
