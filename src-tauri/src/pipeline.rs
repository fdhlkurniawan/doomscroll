use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use image::codecs::jpeg::JpegEncoder;
use image::ExtendedColorType;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::camera::{CameraWorker, FormatBenchmarkConfig, MotionGate};
use crate::config::AppProfile;
use crate::context::{query_foreground_window, ProfileAutoDetector};
use crate::gesture::cruise::SmartCruise;
use crate::gesture::fsm::{
    CursorInterpolator125Hz, GestureConfig, GestureEngine, GestureEvent, GestureState,
    ScrollDirection, ScrollMode,
};
use crate::hud::HudAccent;
use crate::inference::landmark::Point3D;
use crate::inference::{resolve_models_dir, HandTracker};
use crate::input::{InputInjector, KeyAction, Win32InputInjector};
use crate::state::{AppState, SensorStatus};
use crate::tray::refresh_tray_menu;

const PREVIEW_W: usize = 320;
const PREVIEW_H: usize = 240;
const LAZY_DROP_IDLE_SECS: f64 = 300.0;

#[derive(Debug, Clone, Serialize)]
pub struct PreviewFramePayload {
    #[serde(rename = "imageDataUrl")]
    pub image_data_url: String,
    pub landmarks: Option<Vec<[f32; 2]>>,
    pub status: SensorStatus,
}

fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(((input.len() + 2) / 3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

fn downsample_rgb(src: &[u8], src_w: u32, src_h: u32, dst: &mut Vec<u8>) {
    let needed = PREVIEW_W * PREVIEW_H * 3;
    if dst.len() != needed {
        dst.resize(needed, 0);
    }
    let sw = src_w as usize;
    let sh = src_h as usize;
    if sw == 0 || sh == 0 || src.len() < sw * sh * 3 {
        return;
    }
    for y in 0..PREVIEW_H {
        let sy = (y * sh) / PREVIEW_H;
        for x in 0..PREVIEW_W {
            let sx = (x * sw) / PREVIEW_W;
            let si = (sy * sw + sx) * 3;
            let di = (y * PREVIEW_W + x) * 3;
            dst[di] = src[si];
            dst[di + 1] = src[si + 1];
            dst[di + 2] = src[si + 2];
        }
    }
}

pub struct TrackingPipeline {
    stop_flag: Option<Arc<AtomicBool>>,
    join_handle: Option<JoinHandle<()>>,
}

impl Default for TrackingPipeline {
    fn default() -> Self {
        Self::new()
    }
}

impl TrackingPipeline {
    pub fn new() -> Self {
        Self {
            stop_flag: None,
            join_handle: None,
        }
    }

    pub fn is_running(&self) -> bool {
        self.join_handle
            .as_ref()
            .is_some_and(|h| !h.is_finished())
    }

    pub fn start(&mut self, app: AppHandle, camera_index: u32) {
        self.stop();

        let stop_flag = Arc::new(AtomicBool::new(false));
        let thread_stop = Arc::clone(&stop_flag);
        self.stop_flag = Some(stop_flag);

        let handle = thread::Builder::new()
            .name("doomscroll-pipeline".into())
            .spawn(move || {
                run_pipeline_loop(app, camera_index, thread_stop);
            });

        match handle {
            Ok(h) => self.join_handle = Some(h),
            Err(err) => {
                tracing::error!(%err, "Gagal memulai thread pipeline tracking");
            }
        }
    }

    pub fn stop(&mut self) {
        if let Some(flag) = self.stop_flag.take() {
            flag.store(true, Ordering::Release);
        }
        if let Some(handle) = self.join_handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for TrackingPipeline {
    fn drop(&mut self) {
        self.stop();
    }
}

fn emit_status_update(
    app: &AppHandle,
    status: SensorStatus,
    camera_error: Option<String>,
    proc_ms: f32,
) {
    let snap = app
        .state::<AppState>()
        .update_runtime(status, camera_error, proc_ms);
    let _ = app.emit("app-state-changed", &snap);
    refresh_tray_menu(app);
}

fn map_discrete_key(profile: AppProfile, direction: ScrollDirection) -> KeyAction {
    match (profile, direction) {
        (AppProfile::Presentation, ScrollDirection::Down) => KeyAction::Right,
        (AppProfile::Presentation, ScrollDirection::Up) => KeyAction::Left,
        (AppProfile::MediaPlayer, ScrollDirection::Down) => KeyAction::MediaNext,
        (AppProfile::MediaPlayer, ScrollDirection::Up) => KeyAction::MediaPrev,
        (_, ScrollDirection::Down) => KeyAction::Down,
        (_, ScrollDirection::Up) => KeyAction::Up,
    }
}

fn run_pipeline_loop(app: AppHandle, camera_index: u32, stop_flag: Arc<AtomicBool>) {
    let mut cfg = app.state::<AppState>().config_snapshot();
    let mut last_cfg_ver = app.state::<AppState>().config_version();

    let cam_cfg = FormatBenchmarkConfig {
        width: cfg.camera.width,
        height: cfg.camera.height,
        fps: cfg.camera.fps,
        preferred_format: None,
    };

    let mut worker = match CameraWorker::start(camera_index, cam_cfg) {
        Ok(w) => w,
        Err(err) => {
            let msg = err.to_string();
            tracing::error!(error = %msg, "Kamera gagal dibuka");
            emit_status_update(&app, SensorStatus::CameraError, Some(msg), 0.0);
            return;
        }
    };

    let models_dir = resolve_models_dir();
    let mut tracker = HandTracker::new(models_dir);
    if let Err(err) = tracker.ensure_loaded() {
        let msg = err.to_string();
        tracing::error!(error = %msg, "Model ONNX gagal dimuat");
        worker.stop();
        emit_status_update(&app, SensorStatus::CameraError, Some(msg), 0.0);
        return;
    }

    let initial_scroll_mode = if cfg.profile.uses_discrete_scroll() {
        ScrollMode::Discrete
    } else {
        ScrollMode::Continuous
    };
    let mut fsm = GestureEngine::new(GestureConfig::from_thresholds(
        &cfg.thresholds,
        cfg.roi,
        initial_scroll_mode,
    ));
    let mut interpolator =
        CursorInterpolator125Hz::new(cfg.thresholds.cursor_smooth_alpha_8ms, 0.05);
    let mut smart_cruise = SmartCruise::new(cfg.smart_cruise_enabled, cfg.smart_cruise_speed);
    let mut auto_detector = ProfileAutoDetector::new(400.0);
    let mut injector = Win32InputInjector::new();
    let mut motion_gate = MotionGate::new(4.0);

    let mut frame_buf = Vec::new();
    let mut preview_rgb = Vec::new();
    let mut preview_jpeg = Vec::new();
    let mut last_seq = 0u64;
    let mut last_fw = cfg.camera.width;
    let mut last_fh = cfg.camera.height;
    let mut last_landmarks: Option<[Point3D; 21]> = None;

    let epoch = Instant::now();
    let mut last_tick = Instant::now();
    let mut last_infer = Instant::now() - Duration::from_secs(1);
    let mut last_context_poll = Instant::now() - Duration::from_secs(1);
    let mut last_preview_emit = Instant::now() - Duration::from_secs(1);
    let mut idle_since: Option<Instant> = Some(Instant::now());
    let mut models_unloaded_idle = false;
    let mut last_reported = SensorStatus::Idle;
    let mut recent_ms: Vec<f32> = Vec::with_capacity(32);

    emit_status_update(&app, SensorStatus::Idle, None, 0.0);

    while !stop_flag.load(Ordering::Acquire) {
        let now = Instant::now();
        let now_ms = epoch.elapsed().as_secs_f64() * 1000.0;
        let dt_sec = now.duration_since(last_tick).as_secs_f32().min(0.05);
        last_tick = now;

        // 1. Live config sync (profile, thresholds, Smart Cruise, Auto-Profile)
        let cur_ver = app.state::<AppState>().config_version();
        if cur_ver != last_cfg_ver {
            last_cfg_ver = cur_ver;
            cfg = app.state::<AppState>().config_snapshot();
            let sm = if cfg.profile.uses_discrete_scroll() {
                ScrollMode::Discrete
            } else {
                ScrollMode::Continuous
            };
            fsm.update_config(GestureConfig::from_thresholds(&cfg.thresholds, cfg.roi, sm));
            interpolator.set_alpha_8ms(cfg.thresholds.cursor_smooth_alpha_8ms);
            smart_cruise.configure(cfg.smart_cruise_enabled, cfg.smart_cruise_speed);
        }

        if app.state::<AppState>().take_manual_override_pending() {
            let fg = query_foreground_window();
            auto_detector.mark_manual_override(fg.as_ref().map(|f| f.hwnd_raw));
        }

        // 2. Auto-Profile foreground window poll every 250 ms
        if cfg.auto_profile && now.duration_since(last_context_poll) >= Duration::from_millis(250) {
            last_context_poll = now;
            let fg = query_foreground_window();
            if let Some(new_profile) = auto_detector.update(fg.as_ref(), cfg.profile, now_ms) {
                let (snap, changed) = app.state::<AppState>().set_profile(new_profile, false);
                if changed {
                    cfg.profile = new_profile;
                    let sm = if new_profile.uses_discrete_scroll() {
                        ScrollMode::Discrete
                    } else {
                        ScrollMode::Continuous
                    };
                    fsm.set_scroll_mode(sm);
                    let _ = app.emit("app-state-changed", &snap);
                    refresh_tray_menu(&app);
                    tracing::info!(?new_profile, "Auto-Profil berpindah");
                }
            }
        }

        // 3. 125 Hz (8 ms) cursor interpolation, inertial scroll, & Smart Cruise tick
        let (ix, iy) = interpolator.step(now_ms);
        if ix != 0 || iy != 0 {
            injector.move_relative_px(ix, iy);
        }
        injector.tick_scroll_inertia(dt_sec);

        let cruise_allowed = !cfg.profile.uses_discrete_scroll()
            && !matches!(fsm.state, GestureState::Locked | GestureState::Scrolling);
        let cruise_wheel = smart_cruise.tick(dt_sec, cruise_allowed, now_ms);
        if cruise_wheel != 0 {
            injector.scroll_wheel_raw(cruise_wheel);
        }

        // 4. Wait up to 8 ms for a fresher camera frame (maintains 125 Hz loop cadence)
        let got_frame =
            if let Some((seq, fw, fh, _decode_ms, _ts)) =
                worker
                    .slot
                    .take_newer(last_seq, Duration::from_millis(8), &mut frame_buf)
            {
                last_seq = seq;
                last_fw = fw;
                last_fh = fh;
                true
            } else {
                false
            };

        if !got_frame {
            continue;
        }

        // 5. Optional on-demand Control Center preview (~12 FPS); free buffers immediately when closed
        let preview_on = app.state::<AppState>().is_preview_active();
        if preview_on {
            if now.duration_since(last_preview_emit) >= Duration::from_millis(80) {
                last_preview_emit = now;
                downsample_rgb(&frame_buf, last_fw, last_fh, &mut preview_rgb);
                preview_jpeg.clear();
                let mut encoder = JpegEncoder::new_with_quality(&mut preview_jpeg, 65);
                if encoder
                    .encode(
                        &preview_rgb,
                        PREVIEW_W as u32,
                        PREVIEW_H as u32,
                        ExtendedColorType::Rgb8,
                    )
                    .is_ok()
                {
                    let data_url =
                        format!("data:image/jpeg;base64,{}", encode_base64(&preview_jpeg));
                    let norm_pts = last_landmarks.map(|pts| {
                        pts.iter()
                            .map(|p| [p.x / last_fw.max(1) as f32, p.y / last_fh.max(1) as f32])
                            .collect::<Vec<_>>()
                    });
                    let _ = app.emit(
                        "camera-preview-frame",
                        PreviewFramePayload {
                            image_data_url: data_url,
                            landmarks: norm_pts,
                            status: last_reported,
                        },
                    );
                }
            }
        } else if !preview_rgb.is_empty() || !preview_jpeg.is_empty() {
            preview_rgb.clear();
            preview_rgb.shrink_to_fit();
            preview_jpeg.clear();
            preview_jpeg.shrink_to_fit();
        }

        // 6. Adaptive inference interval & MotionGate
        let min_interval = match fsm.state {
            GestureState::Idle => Duration::from_millis(140),
            GestureState::Locked => Duration::from_millis(100),
            _ => Duration::from_millis(33),
        };
        if now.duration_since(last_infer) < min_interval {
            continue;
        }

        if fsm.state == GestureState::Idle {
            let (has_motion, _) = motion_gate.update(&frame_buf, last_fw, last_fh, [0.0, 0.0, 1.0, 1.0]);
            if !has_motion {
                if let Some(since) = idle_since {
                    if !models_unloaded_idle && since.elapsed().as_secs_f64() >= LAZY_DROP_IDLE_SECS
                    {
                        tracker.unload();
                        models_unloaded_idle = true;
                        tracing::info!("Idle > 5 menit — sesi ONNX dilepas sementara");
                    }
                }
                continue;
            }
            if models_unloaded_idle {
                if let Err(err) = tracker.ensure_loaded() {
                    tracing::warn!(%err, "Gagal memuat ulang model ONNX dari lazy idle");
                    continue;
                }
                models_unloaded_idle = false;
                tracing::info!("Gerakan terdeteksi — sesi ONNX dimuat ulang");
            }
        }

        last_infer = now;
        let t_proc = Instant::now();
        let landmarks = match tracker.track(&frame_buf, last_fw, last_fh) {
            Ok(Some(res)) => Some(res.landmarks),
            Ok(None) => None,
            Err(err) => {
                tracing::warn!(%err, "Inferensi frame gagal");
                None
            }
        };

        let out = fsm.update(landmarks.as_ref(), last_fw as f32, last_fh as f32, now_ms);
        last_landmarks = out.filtered_landmarks;

        if out.state == GestureState::Idle {
            if idle_since.is_none() {
                idle_since = Some(now);
            }
        } else {
            idle_since = None;
        }

        if out.reset_cursor_residual {
            interpolator.clear_residual();
        }

        for ev in out.events {
            match ev {
                GestureEvent::CursorDeltaPx { dx_px, dy_px } => {
                    interpolator.add_delta(dx_px, dy_px);
                }
                GestureEvent::CursorMoveAbsolute { x, y } => {
                    injector.move_absolute(x, y);
                }
                GestureEvent::Click { button, .. } => {
                    smart_cruise.notify_manual_activity(now_ms);
                    injector.click(button);
                }
                GestureEvent::ScrollStep { direction, .. } => {
                    smart_cruise.notify_manual_activity(now_ms);
                    injector.send_key(map_discrete_key(cfg.profile, direction));
                }
                GestureEvent::Scroll { dy_px, .. } => {
                    smart_cruise.notify_manual_activity(now_ms);
                    injector.scroll_delta(dy_px);
                }
                GestureEvent::ScrollStart { .. } | GestureEvent::ScrollEnd => {}
                GestureEvent::Locked => {
                    interpolator.clear_residual();
                    injector.reset_inertia();
                    smart_cruise.reset();
                    app.state::<AppState>().notify_hud_status(
                        "Sensor Terkunci",
                        "Sign Metal",
                        HudAccent::Red,
                    );
                    tracing::info!("Sensor terkunci lewat Sign Metal");
                }
                GestureEvent::Unlocked => {
                    interpolator.clear_residual();
                    app.state::<AppState>().notify_hud_status(
                        "Sensor Aktif",
                        "Sign Metal",
                        HudAccent::Emerald,
                    );
                    tracing::info!("Sensor aktif kembali lewat Sign Metal");
                }
            }
        }

        let proc_ms = t_proc.elapsed().as_secs_f32() * 1000.0;
        if recent_ms.len() >= 31 {
            recent_ms.remove(0);
        }
        recent_ms.push(proc_ms);

        let next_status = match out.state {
            GestureState::Idle => SensorStatus::Idle,
            GestureState::Tracking | GestureState::Cooldown => SensorStatus::Tracking,
            GestureState::Scrolling => SensorStatus::Scrolling,
            GestureState::Locked => SensorStatus::Locked,
        };

        if next_status != last_reported {
            last_reported = next_status;
            let mut sorted = recent_ms.clone();
            sorted.sort_by(f32::total_cmp);
            let p50 = sorted.get(sorted.len() / 2).copied().unwrap_or(proc_ms);
            emit_status_update(&app, next_status, worker.last_error(), p50);
        }
    }

    interpolator.clear_residual();
    injector.reset_inertia();
    worker.stop();
    tracker.unload();
    emit_status_update(&app, SensorStatus::Locked, None, 0.0);
    tracing::info!("Pipeline tracking berhenti bersih (kamera mati, ONNX di-drop)");
}
