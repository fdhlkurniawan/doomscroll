use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

use crate::config::{save_to, AppConfig, AppProfile};
use crate::pipeline::TrackingPipeline;

pub const CONTROL_CENTER_LABEL: &str = "control-center";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SensorStatus {
    Idle,
    Tracking,
    Scrolling,
    Locked,
    CameraError,
}

impl SensorStatus {
    pub fn label(self) -> &'static str {
        match self {
            SensorStatus::Idle => "Idle",
            SensorStatus::Tracking => "Tracking",
            SensorStatus::Scrolling => "Scrolling",
            SensorStatus::Locked => "Terkunci (Kamera Mati)",
            SensorStatus::CameraError => "Kamera Bermasalah",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct AppSnapshot {
    pub status: SensorStatus,
    pub tracking_enabled: bool,
    pub profile: AppProfile,
    pub hud_enabled: bool,
    pub enable_right_click: bool,
    pub dwell_click_enabled: bool,
    pub cursor_sensitivity: f32,
    pub trigger_up: f32,
    pub hotkey: String,
    pub active_hotkey: String,
    pub camera_index: u32,
    pub camera_error: Option<String>,
    pub processing_ms_p50: f32,
    pub config_path: String,
    pub log_dir: String,
}

struct RuntimeData {
    status: SensorStatus,
    tracking_enabled: bool,
    active_hotkey: String,
    camera_index: u32,
    camera_error: Option<String>,
    processing_ms_p50: f32,
}

pub struct AppState {
    config: Mutex<AppConfig>,
    runtime: Mutex<RuntimeData>,
    pipeline: Mutex<TrackingPipeline>,
    exit_requested: AtomicBool,
    config_path: PathBuf,
    log_dir: PathBuf,
}

impl AppState {
    pub fn new(config: AppConfig, config_path: PathBuf, log_dir: PathBuf) -> Self {
        let hotkey = config.hotkey.clone();
        // Safe default on startup: Locked (camera OFF, 0 WebView2, ~12–16 MB RAM)
        Self {
            config: Mutex::new(config),
            runtime: Mutex::new(RuntimeData {
                status: SensorStatus::Locked,
                tracking_enabled: false,
                active_hotkey: hotkey,
                camera_index: 0,
                camera_error: None,
                processing_ms_p50: 0.0,
            }),
            pipeline: Mutex::new(TrackingPipeline::new()),
            exit_requested: AtomicBool::new(false),
            config_path,
            log_dir,
        }
    }

    pub fn config_snapshot(&self) -> AppConfig {
        self.config.lock().expect("config lock").clone()
    }

    pub fn set_active_hotkey(&self, hotkey: String) {
        self.runtime.lock().expect("runtime lock").active_hotkey = hotkey;
    }

    pub fn set_camera_index(&self, index: u32) -> AppSnapshot {
        self.runtime.lock().expect("runtime lock").camera_index = index;
        self.snapshot()
    }

    pub fn update_runtime(
        &self,
        status: SensorStatus,
        camera_error: Option<String>,
        proc_ms: f32,
    ) -> AppSnapshot {
        {
            let mut rt = self.runtime.lock().expect("runtime lock");
            rt.status = status;
            rt.camera_error = camera_error;
            if proc_ms > 0.0 {
                rt.processing_ms_p50 = proc_ms;
            }
            if status == SensorStatus::CameraError {
                rt.tracking_enabled = false;
            }
        }
        self.snapshot()
    }

    pub fn toggle_lock(&self) -> AppSnapshot {
        {
            let mut rt = self.runtime.lock().expect("runtime lock");
            if rt.tracking_enabled {
                rt.tracking_enabled = false;
                rt.status = SensorStatus::Locked;
                rt.camera_error = None;
                rt.processing_ms_p50 = 0.0;
            } else {
                rt.tracking_enabled = true;
                rt.status = SensorStatus::Idle;
                rt.camera_error = None;
            }
        }
        self.snapshot()
    }

    pub fn start_or_stop_pipeline(&self, app: &AppHandle, enable: bool, camera_index: u32) {
        let mut pipe = self.pipeline.lock().expect("pipeline lock");
        if enable {
            pipe.start(app.clone(), camera_index);
        } else {
            pipe.stop();
        }
    }

    pub fn stop_pipeline(&self) {
        self.pipeline.lock().expect("pipeline lock").stop();
    }

    pub fn set_profile(&self, profile: AppProfile) -> AppSnapshot {
        let cfg_clone = {
            let mut cfg = self.config.lock().expect("config lock");
            cfg.profile = profile;
            cfg.clone()
        };
        if let Err(err) = save_to(&self.config_path, &cfg_clone) {
            tracing::warn!(%err, "Gagal menyimpan perubahan profil");
        }
        self.snapshot()
    }

    pub fn set_hud_enabled(&self, enabled: bool) -> AppSnapshot {
        let cfg_clone = {
            let mut cfg = self.config.lock().expect("config lock");
            cfg.hud = enabled;
            cfg.clone()
        };
        if let Err(err) = save_to(&self.config_path, &cfg_clone) {
            tracing::warn!(%err, "Gagal menyimpan perubahan HUD");
        }
        self.snapshot()
    }

    pub fn update_gesture_settings(
        &self,
        enable_right_click: bool,
        dwell_click_enabled: bool,
        cursor_sensitivity: f32,
        trigger_up: f32,
    ) -> AppSnapshot {
        let cfg_clone = {
            let mut cfg = self.config.lock().expect("config lock");
            let sens = cursor_sensitivity.clamp(0.5, 3.0);
            let trig = trigger_up.clamp(1.04, 1.30);
            cfg.thresholds.enable_right_click = enable_right_click;
            cfg.thresholds.dwell_click_enabled = dwell_click_enabled;
            cfg.thresholds.cursor_sensitivity = (sens * 100.0).round() / 100.0;
            cfg.thresholds.trigger_up = (trig * 100.0).round() / 100.0;
            cfg.thresholds.other_curled_max =
                ((cfg.thresholds.trigger_up - 0.06).min(1.10) * 100.0).round() / 100.0;
            cfg.thresholds.trigger_freeze_above =
                ((cfg.thresholds.trigger_up - 0.08) * 100.0).round() / 100.0;
            cfg.clone()
        };
        if let Err(err) = save_to(&self.config_path, &cfg_clone) {
            tracing::warn!(%err, "Gagal menyimpan pengaturan gestur");
        }
        self.snapshot()
    }

    pub fn snapshot(&self) -> AppSnapshot {
        let cfg = self.config.lock().expect("config lock");
        let rt = self.runtime.lock().expect("runtime lock");
        AppSnapshot {
            status: rt.status,
            tracking_enabled: rt.tracking_enabled,
            profile: cfg.profile,
            hud_enabled: cfg.hud,
            enable_right_click: cfg.thresholds.enable_right_click,
            dwell_click_enabled: cfg.thresholds.dwell_click_enabled,
            cursor_sensitivity: cfg.thresholds.cursor_sensitivity,
            trigger_up: cfg.thresholds.trigger_up,
            hotkey: cfg.hotkey.clone(),
            active_hotkey: rt.active_hotkey.clone(),
            camera_index: rt.camera_index,
            camera_error: rt.camera_error.clone(),
            processing_ms_p50: rt.processing_ms_p50,
            config_path: self.config_path.display().to_string(),
            log_dir: self.log_dir.display().to_string(),
        }
    }

    pub fn request_exit(&self) {
        self.exit_requested.store(true, Ordering::SeqCst);
    }

    pub fn is_exit_requested(&self) -> bool {
        self.exit_requested.load(Ordering::SeqCst)
    }
}

pub fn toggle_tracking_and_notify(app: &AppHandle, source: &str) -> AppSnapshot {
    let snap = app.state::<AppState>().toggle_lock();
    app.state::<AppState>().start_or_stop_pipeline(
        app,
        snap.tracking_enabled,
        snap.camera_index,
    );
    let final_snap = app.state::<AppState>().snapshot();
    tracing::info!(
        source,
        tracking = final_snap.tracking_enabled,
        status = ?final_snap.status,
        "Status tracking diubah"
    );
    let _ = app.emit("app-state-changed", &final_snap);
    crate::tray::refresh_tray_menu(app);
    final_snap
}

pub fn open_or_focus_control_center(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(CONTROL_CENTER_LABEL) {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
        return;
    }

    match WebviewWindowBuilder::new(
        app,
        CONTROL_CENTER_LABEL,
        WebviewUrl::App("index.html".into()),
    )
    .title("DoomScroll")
    .inner_size(660.0, 540.0)
    .min_inner_size(540.0, 460.0)
    .resizable(true)
    .center()
    .build()
    {
        Ok(_) => tracing::info!("Control Center dibuka (WebView2 on-demand)"),
        Err(err) => tracing::error!(%err, "Gagal membuka Control Center"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_state() -> AppState {
        let dir = std::env::temp_dir().join("doomscroll_state_test");
        AppState::new(
            AppConfig::default(),
            dir.join("config.json"),
            dir.join("logs"),
        )
    }

    #[test]
    fn toggle_lock_flips_status_from_safe_locked_default() {
        let st = make_state();
        assert_eq!(st.snapshot().status, SensorStatus::Locked);
        assert!(!st.snapshot().tracking_enabled);
        let s1 = st.toggle_lock();
        assert_eq!(s1.status, SensorStatus::Idle);
        assert!(s1.tracking_enabled);
        let s2 = st.toggle_lock();
        assert_eq!(s2.status, SensorStatus::Locked);
        assert!(!s2.tracking_enabled);
    }

    #[test]
    fn set_profile_and_hud_update_snapshot() {
        let st = make_state();
        let s1 = st.set_profile(AppProfile::YouTube);
        assert_eq!(s1.profile, AppProfile::YouTube);
        let s2 = st.set_hud_enabled(false);
        assert!(!s2.hud_enabled);
        assert!(!st.is_exit_requested());
        st.request_exit();
        assert!(st.is_exit_requested());
    }

    #[test]
    fn update_gesture_settings_clamps_and_couples_thresholds() {
        let st = make_state();
        let snap = st.update_gesture_settings(false, true, 9.0, 1.24);
        assert!(!snap.enable_right_click);
        assert!(snap.dwell_click_enabled);
        assert!((snap.cursor_sensitivity - 3.0).abs() < 1e-5);
        assert!((snap.trigger_up - 1.24).abs() < 1e-5);
        let cfg = st.config_snapshot();
        assert!((cfg.thresholds.other_curled_max - 1.10).abs() < 1e-5);
        assert!((cfg.thresholds.trigger_freeze_above - 1.16).abs() < 1e-5);
    }
}
