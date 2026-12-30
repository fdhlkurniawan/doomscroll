use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

use crate::config::{save_to, AppConfig, AppProfile};

pub const CONTROL_CENTER_LABEL: &str = "control-center";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SensorStatus {
    Idle,
    Locked,
}

impl SensorStatus {
    pub fn label(self) -> &'static str {
        match self {
            SensorStatus::Idle => "Idle",
            SensorStatus::Locked => "Terkunci",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct AppSnapshot {
    pub status: SensorStatus,
    pub profile: AppProfile,
    pub hud_enabled: bool,
    pub hotkey: String,
    pub config_path: String,
    pub log_dir: String,
}

pub struct AppState {
    config: Mutex<AppConfig>,
    status: Mutex<SensorStatus>,
    exit_requested: AtomicBool,
    config_path: PathBuf,
    log_dir: PathBuf,
}

impl AppState {
    pub fn new(config: AppConfig, config_path: PathBuf, log_dir: PathBuf) -> Self {
        Self {
            config: Mutex::new(config),
            status: Mutex::new(SensorStatus::Idle),
            exit_requested: AtomicBool::new(false),
            config_path,
            log_dir,
        }
    }

    pub fn toggle_lock(&self) -> AppSnapshot {
        {
            let mut status = self.status.lock().expect("status lock");
            *status = match *status {
                SensorStatus::Idle => SensorStatus::Locked,
                SensorStatus::Locked => SensorStatus::Idle,
            };
        }
        self.snapshot()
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

    pub fn snapshot(&self) -> AppSnapshot {
        let cfg = self.config.lock().expect("config lock");
        let status = *self.status.lock().expect("status lock");
        AppSnapshot {
            status,
            profile: cfg.profile,
            hud_enabled: cfg.hud,
            hotkey: cfg.hotkey.clone(),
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
    .title("DoomScroll — Control Center")
    .inner_size(760.0, 620.0)
    .min_inner_size(620.0, 480.0)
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
    fn toggle_lock_flips_status() {
        let st = make_state();
        assert_eq!(st.snapshot().status, SensorStatus::Idle);
        assert_eq!(st.toggle_lock().status, SensorStatus::Locked);
        assert_eq!(st.toggle_lock().status, SensorStatus::Idle);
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
}
