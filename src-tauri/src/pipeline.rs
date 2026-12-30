use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager};

use crate::camera::{CameraWorker, FormatBenchmarkConfig, MotionGate};
use crate::gesture::fsm::{GestureConfig, GestureEngine, GestureEvent, GestureState};
use crate::inference::{resolve_models_dir, HandTracker};
use crate::input::{InputInjector, Win32InputInjector};
use crate::state::{AppState, SensorStatus};
use crate::tray::refresh_tray_menu;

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

fn emit_status_update(app: &AppHandle, status: SensorStatus, camera_error: Option<String>, proc_ms: f32) {
    let snap = app
        .state::<AppState>()
        .update_runtime(status, camera_error, proc_ms);
    let _ = app.emit("app-state-changed", &snap);
    refresh_tray_menu(app);
}

fn run_pipeline_loop(app: AppHandle, camera_index: u32, stop_flag: Arc<AtomicBool>) {
    let cfg = app.state::<AppState>().config_snapshot();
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

    let gcfg = GestureConfig::from_thresholds(&cfg.thresholds, cfg.roi);
    let mut fsm = GestureEngine::new(gcfg);
    let mut injector = Win32InputInjector::new();
    let mut motion_gate = MotionGate::new(4.0);

    let mut frame_buf = Vec::new();
    let mut last_seq = 0u64;
    let mut last_tick = Instant::now();
    let mut last_infer = Instant::now() - Duration::from_secs(1);
    let epoch = Instant::now();
    let mut last_reported = SensorStatus::Idle;
    let mut recent_ms: Vec<f32> = Vec::with_capacity(32);

    emit_status_update(&app, SensorStatus::Idle, None, 0.0);

    while !stop_flag.load(Ordering::Acquire) {
        let now = Instant::now();
        let dt_sec = now.duration_since(last_tick).as_secs_f32().min(0.05);
        last_tick = now;

        // Smooth inertial scroll decay tick at ~60 Hz
        injector.tick_scroll_inertia(dt_sec);

        // Adaptive inference interval:
        // - Tracking / Scrolling: up to 30 FPS (~33 ms)
        // - Idle (no hand): ~7 FPS (~140 ms) + MotionGate
        // - Locked (via Sign Metal): ~10 FPS (~100 ms)
        let min_interval = match fsm.state {
            GestureState::Idle => Duration::from_millis(140),
            GestureState::Locked => Duration::from_millis(100),
            _ => Duration::from_millis(33),
        };

        let Some((seq, fw, fh, _decode_ms, _ts)) =
            worker
                .slot
                .take_newer(last_seq, Duration::from_millis(16), &mut frame_buf)
        else {
            continue;
        };
        last_seq = seq;

        if now.duration_since(last_infer) < min_interval {
            continue;
        }

        if fsm.state == GestureState::Idle {
            let (has_motion, _) = motion_gate.update(&frame_buf, fw, fh, [0.0, 0.0, 1.0, 1.0]);
            if !has_motion {
                continue;
            }
        }

        last_infer = now;
        let t_proc = Instant::now();
        let landmarks = match tracker.track(&frame_buf, fw, fh) {
            Ok(Some(res)) => Some(res.landmarks),
            Ok(None) => None,
            Err(err) => {
                tracing::warn!(%err, "Inferensi frame gagal");
                None
            }
        };

        let ts_ms = epoch.elapsed().as_secs_f64() * 1000.0;
        let out = fsm.update(landmarks.as_ref(), fw as f32, fh as f32, ts_ms);

        for ev in out.events {
            match ev {
                GestureEvent::CursorMoveRelative { dx_norm, dy_norm } => {
                    injector.move_relative(dx_norm, dy_norm);
                }
                GestureEvent::CursorMoveAbsolute { x, y } => {
                    injector.move_absolute(x, y);
                }
                GestureEvent::Click { button, .. } => {
                    injector.click(button);
                }
                GestureEvent::Scroll { dy_px, .. } => {
                    injector.scroll_delta(dy_px);
                }
                GestureEvent::ScrollStart | GestureEvent::ScrollEnd => {}
                GestureEvent::Locked => {
                    injector.reset_inertia();
                    tracing::info!("Sensor terkunci lewat Sign Metal");
                }
                GestureEvent::Unlocked => {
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

    injector.reset_inertia();
    worker.stop();
    tracker.unload();
    emit_status_update(&app, SensorStatus::Locked, None, 0.0);
    tracing::info!("Pipeline tracking berhenti bersih (kamera mati, ONNX di-drop)");
}
