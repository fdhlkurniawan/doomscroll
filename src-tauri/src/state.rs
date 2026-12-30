use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};

use crate::config::{save_to, AppConfig, AppProfile};
use crate::hud::{HudAccent, TopCenterHud};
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
    pub auto_profile: bool,
    pub smart_cruise_enabled: bool,
    pub smart_cruise_speed: f32,
    pub hud_enabled: bool,
    pub enable_right_click: bool,
    pub dwell_click_enabled: bool,
    pub invert_discrete_scroll: bool,
    pub cursor_sensitivity: f32,
    pub thumb_click_up: f32,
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
    hud: Mutex<TopCenterHud>,
    manual_override_pending: AtomicBool,
    preview_active: AtomicBool,
    config_version: AtomicU64,
    exit_requested: AtomicBool,
    config_path: PathBuf,
    log_dir: PathBuf,
}

impl AppState {
    pub fn new(config: AppConfig, config_path: PathBuf, log_dir: PathBuf) -> Self {
        Self::new_with_hud(config, config_path, log_dir, TopCenterHud::new())
    }

    fn new_with_hud(
        config: AppConfig,
        config_path: PathBuf,
        log_dir: PathBuf,
        hud: TopCenterHud,
    ) -> Self {
        let hotkey = config.hotkey.clone();
        // Safe default on startup: Locked (camera OFF, 0 WebView2)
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
            hud: Mutex::new(hud),
            manual_override_pending: AtomicBool::new(false),
            preview_active: AtomicBool::new(false),
            config_version: AtomicU64::new(1),
            exit_requested: AtomicBool::new(false),
            config_path,
            log_dir,
        }
    }

    pub fn config_snapshot(&self) -> AppConfig {
        self.config.lock().expect("config lock").clone()
    }

    pub fn config_version(&self) -> u64 {
        self.config_version.load(Ordering::Acquire)
    }

    fn bump_config_version(&self) {
        self.config_version.fetch_add(1, Ordering::Release);
    }

    pub fn set_preview_active(&self, active: bool) {
        self.preview_active.store(active, Ordering::Release);
    }

    pub fn is_preview_active(&self) -> bool {
        self.preview_active.load(Ordering::Acquire)
    }

    pub fn take_manual_override_pending(&self) -> bool {
        self.manual_override_pending.swap(false, Ordering::AcqRel)
    }

    pub fn notify_hud_status(&self, title: &str, subtitle: &str, accent: HudAccent) {
        if self.config.lock().expect("config lock").hud {
            self.hud.lock().expect("hud lock").show(title, subtitle, accent);
        }
    }

    pub fn notify_hud_profile(&self, profile: AppProfile) {
        if self.config.lock().expect("config lock").hud {
            self.hud.lock().expect("hud lock").notify_profile(profile);
        }
    }

    pub fn test_hud_notification(&self) {
        self.hud
            .lock()
            .expect("hud lock")
            .notify_profile(AppProfile::ShortVideo);
    }

    pub fn shutdown_hud(&self) {
        self.hud.lock().expect("hud lock").shutdown();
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

    pub fn set_profile(&self, profile: AppProfile, manual: bool) -> (AppSnapshot, bool) {
        let (cfg_clone, changed) = {
            let mut cfg = self.config.lock().expect("config lock");
            let changed = cfg.profile != profile;
            cfg.profile = profile;
            (cfg.clone(), changed)
        };
        if manual {
            self.manual_override_pending.store(true, Ordering::Release);
        }
        if changed {
            self.bump_config_version();
            if let Err(err) = save_to(&self.config_path, &cfg_clone) {
                tracing::warn!(%err, "Gagal menyimpan perubahan profil");
            }
            self.notify_hud_profile(profile);
        }
        (self.snapshot(), changed)
    }

    pub fn set_auto_profile(&self, enabled: bool) -> AppSnapshot {
        let cfg_clone = {
            let mut cfg = self.config.lock().expect("config lock");
            cfg.auto_profile = enabled;
            cfg.clone()
        };
        self.bump_config_version();
        if let Err(err) = save_to(&self.config_path, &cfg_clone) {
            tracing::warn!(%err, "Gagal menyimpan preferensi auto-profil");
        }
        self.snapshot()
    }

    pub fn set_smart_cruise(&self, enabled: bool) -> AppSnapshot {
        let (cfg_clone, changed) = {
            let mut cfg = self.config.lock().expect("config lock");
            let changed = cfg.smart_cruise_enabled != enabled;
            cfg.smart_cruise_enabled = enabled;
            (cfg.clone(), changed)
        };
        self.bump_config_version();
        if let Err(err) = save_to(&self.config_path, &cfg_clone) {
            tracing::warn!(%err, "Gagal menyimpan preferensi Smart Cruise");
        }
        if changed {
            if enabled {
                self.notify_hud_status("Smart Cruise", "Scroll otomatis aktif", HudAccent::Blue);
            } else {
                self.notify_hud_status("Smart Cruise", "Nonaktif", HudAccent::Amber);
            }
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
        if !enabled {
            self.hud.lock().expect("hud lock").hide();
        }
        self.snapshot()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_gesture_settings(
        &self,
        enable_right_click: bool,
        dwell_click_enabled: bool,
        invert_discrete_scroll: bool,
        cursor_sensitivity: f32,
        thumb_click_up: f32,
        smart_cruise_speed: f32,
    ) -> AppSnapshot {
        let cfg_clone = {
            let mut cfg = self.config.lock().expect("config lock");
            let sens = cursor_sensitivity.clamp(0.5, 2.5);
            let thumb = thumb_click_up.clamp(0.32, 0.62);
            let cspeed = smart_cruise_speed.clamp(0.3, 3.0);

            cfg.thresholds.enable_right_click = enable_right_click;
            cfg.thresholds.dwell_click_enabled = dwell_click_enabled;
            cfg.thresholds.invert_discrete_scroll = invert_discrete_scroll;
            cfg.thresholds.cursor_sensitivity = (sens * 100.0).round() / 100.0;
            cfg.thresholds.thumb_click_up = (thumb * 100.0).round() / 100.0;
            cfg.thresholds.thumb_freeze_above = ((thumb - 0.06).max(0.28) * 100.0).round() / 100.0;
            cfg.thresholds.thumb_rest_max = ((thumb - 0.08).max(0.26) * 100.0).round() / 100.0;
            cfg.smart_cruise_speed = (cspeed * 10.0).round() / 10.0;
            cfg.clone()
        };
        self.bump_config_version();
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
            auto_profile: cfg.auto_profile,
            smart_cruise_enabled: cfg.smart_cruise_enabled,
            smart_cruise_speed: cfg.smart_cruise_speed,
            hud_enabled: cfg.hud,
            enable_right_click: cfg.thresholds.enable_right_click,
            dwell_click_enabled: cfg.thresholds.dwell_click_enabled,
            invert_discrete_scroll: cfg.thresholds.invert_discrete_scroll,
            cursor_sensitivity: cfg.thresholds.cursor_sensitivity,
            thumb_click_up: cfg.thresholds.thumb_click_up,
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
    if final_snap.tracking_enabled {
        app.state::<AppState>().notify_hud_status(
            "Sensor Aktif",
            "Siap melacak",
            HudAccent::Emerald,
        );
    } else {
        app.state::<AppState>().notify_hud_status(
            "Sensor Terkunci",
            "Kamera mati",
            HudAccent::Red,
        );
    }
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

    let app_handle = app.clone();
    match WebviewWindowBuilder::new(
        app,
        CONTROL_CENTER_LABEL,
        WebviewUrl::App("index.html".into()),
    )
    .title("DoomScroll")
    .inner_size(680.0, 580.0)
    .min_inner_size(540.0, 480.0)
    .resizable(true)
    .center()
    .build()
    {
        Ok(win) => {
            win.on_window_event(move |event| {
                if matches!(event, WindowEvent::Destroyed | WindowEvent::CloseRequested { .. }) {
                    app_handle.state::<AppState>().set_preview_active(false);
                }
            });
            tracing::info!("Control Center dibuka (on-demand)");
        }
        Err(err) => tracing::error!(%err, "Gagal membuka Control Center"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_state() -> AppState {
        let dir = std::env::temp_dir().join("doomscroll_state_test");
        AppState::new_with_hud(
            AppConfig::default(),
            dir.join("config.json"),
            dir.join("logs"),
            TopCenterHud::disabled(),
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
    fn set_profile_auto_profile_and_cruise_update_snapshot() {
        let st = make_state();
        let (s1, changed) = st.set_profile(AppProfile::YouTube, true);
        assert!(changed);
        assert_eq!(s1.profile, AppProfile::YouTube);
        assert!(st.take_manual_override_pending());

        let (_, changed_again) = st.set_profile(AppProfile::YouTube, false);
        assert!(!changed_again);

        let s2 = st.set_auto_profile(false);
        assert!(!s2.auto_profile);

        let s3 = st.set_smart_cruise(true);
        assert!(s3.smart_cruise_enabled);

        let s4 = st.set_hud_enabled(false);
        assert!(!s4.hud_enabled);

        st.set_preview_active(true);
        assert!(st.is_preview_active());
        st.set_preview_active(false);
        assert!(!st.is_preview_active());
    }

    #[test]
    fn update_gesture_settings_clamps_and_couples_thumb_thresholds() {
        let st = make_state();
        let snap = st.update_gesture_settings(false, true, true, 9.0, 0.50, 5.0);
        assert!(!snap.enable_right_click);
        assert!(snap.dwell_click_enabled);
        assert!(snap.invert_discrete_scroll);
        assert!((snap.cursor_sensitivity - 2.5).abs() < 1e-5);
        assert!((snap.thumb_click_up - 0.50).abs() < 1e-5);
        assert!((snap.smart_cruise_speed - 3.0).abs() < 1e-5);
        let cfg = st.config_snapshot();
        assert!((cfg.thresholds.thumb_freeze_above - 0.44).abs() < 1e-5);
        assert!((cfg.thresholds.thumb_rest_max - 0.42).abs() < 1e-5);
    }
}
