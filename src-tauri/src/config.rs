use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::DoomScrollError;

pub const APP_DIR_NAME: &str = "DoomScroll";
pub const CONFIG_FILE_NAME: &str = "config.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AppProfile {
    #[default]
    Reading,
    ShortVideo,
    YouTube,
    MediaPlayer,
    Presentation,
}

impl AppProfile {
    pub fn label(self) -> &'static str {
        match self {
            AppProfile::Reading => "Membaca (hanya scroll)",
            AppProfile::ShortVideo => "Video Pendek (TikTok / Reels / Shorts)",
            AppProfile::YouTube => "YouTube Biasa",
            AppProfile::MediaPlayer => "Pemutar Media",
            AppProfile::Presentation => "Presentasi",
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            AppProfile::Reading => "profile_reading",
            AppProfile::ShortVideo => "profile_short_video",
            AppProfile::YouTube => "profile_youtube",
            AppProfile::MediaPlayer => "profile_media_player",
            AppProfile::Presentation => "profile_presentation",
        }
    }

    pub const ALL: [AppProfile; 5] = [
        AppProfile::Reading,
        AppProfile::ShortVideo,
        AppProfile::YouTube,
        AppProfile::MediaPlayer,
        AppProfile::Presentation,
    ];
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CameraConfig {
    pub device_id: Option<String>,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
}

impl Default for CameraConfig {
    fn default() -> Self {
        Self {
            device_id: None,
            width: 640,
            height: 480,
            fps: 30,
        }
    }
}

/// Versi 8 gesture defaults synced with `phase0-ergo/gesture-engine.js`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GestureThresholds {
    pub ext_up: f32,
    pub other_curled_max: f32,
    pub trigger_freeze_above: f32,
    pub trigger_up: f32,
    pub trigger_diff_min: f32,
    pub scroll_ext_up: f32,
    pub click_debounce_ms: u64,
    pub click_cooldown_ms: u64,
    pub enable_right_click: bool,
    pub dwell_click_enabled: bool,
    pub dwell_ms: u64,
    pub lock_hold_ms: u64,
    pub cursor_deadzone_norm: f32,
    pub cursor_sensitivity: f32,
    pub k_ratio: f32,
    pub min_cutoff: f32,
    pub beta: f32,
}

impl Default for GestureThresholds {
    fn default() -> Self {
        Self {
            ext_up: 1.15,
            other_curled_max: 1.08,
            trigger_freeze_above: 1.06,
            trigger_up: 1.14,
            trigger_diff_min: 0.10,
            scroll_ext_up: 1.14,
            click_debounce_ms: 90,
            click_cooldown_ms: 280,
            enable_right_click: true,
            dwell_click_enabled: false,
            dwell_ms: 550,
            lock_hold_ms: 1000,
            cursor_deadzone_norm: 0.015,
            cursor_sensitivity: 1.35,
            k_ratio: 1.2,
            min_cutoff: 1.0,
            beta: 5.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    pub schema_version: u32,
    pub camera: CameraConfig,
    pub roi: [f32; 4],
    pub profile: AppProfile,
    pub thresholds: GestureThresholds,
    pub hotkey: String,
    pub start_minimized: bool,
    pub hud: bool,
    pub execution_provider: String,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            schema_version: 1,
            camera: CameraConfig::default(),
            roi: [0.0, 0.0, 1.0, 1.0],
            profile: AppProfile::Reading,
            thresholds: GestureThresholds::default(),
            hotkey: "Ctrl+Alt+G".to_string(),
            start_minimized: true,
            hud: true,
            execution_provider: "cpu".to_string(),
        }
    }
}

pub fn app_data_dir() -> PathBuf {
    if let Some(appdata) = std::env::var_os("APPDATA") {
        PathBuf::from(appdata).join(APP_DIR_NAME)
    } else {
        std::env::temp_dir().join(APP_DIR_NAME)
    }
}

pub fn default_config_path() -> PathBuf {
    app_data_dir().join(CONFIG_FILE_NAME)
}

pub fn load_or_create() -> (PathBuf, AppConfig) {
    let path = default_config_path();
    let cfg = load_or_create_at(&path);
    (path, cfg)
}

pub fn load_or_create_at(path: &Path) -> AppConfig {
    if !path.exists() {
        let cfg = AppConfig::default();
        if let Err(err) = save_to(path, &cfg) {
            tracing::warn!(?path, %err, "Gagal membuat config default");
        } else {
            tracing::info!(?path, "Config default dibuat");
        }
        return cfg;
    }

    match fs::read_to_string(path) {
        Ok(raw) => match serde_json::from_str::<AppConfig>(&raw) {
            Ok(cfg) => {
                tracing::info!(?path, "Config berhasil dimuat");
                cfg
            }
            Err(err) => {
                let bak = path.with_extension("json.bak");
                tracing::warn!(?path, ?bak, %err, "Config rusak — mencadangkan dan memakai default");
                if let Err(bk_err) = fs::copy(path, &bak) {
                    tracing::warn!(?bak, %bk_err, "Gagal mencadangkan config rusak");
                }
                let cfg = AppConfig::default();
                if let Err(sv_err) = save_to(path, &cfg) {
                    tracing::warn!(?path, %sv_err, "Gagal menulis ulang config default");
                }
                cfg
            }
        },
        Err(err) => {
            tracing::warn!(?path, %err, "Gagal membaca config — memakai default sementara");
            AppConfig::default()
        }
    }
}

pub fn save_to(path: &Path, cfg: &AppConfig) -> Result<(), DoomScrollError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(cfg)?;
    fs::write(path, json)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        std::env::temp_dir().join(format!("doomscroll_cfg_test_{tag}_{nanos}"))
    }

    #[test]
    fn creates_default_config_when_missing() {
        let dir = temp_dir("create");
        let path = dir.join("config.json");
        let cfg = load_or_create_at(&path);
        assert!(path.exists());
        assert_eq!(cfg.schema_version, 1);
        assert_eq!(cfg.hotkey, "Ctrl+Alt+G");
        assert!((cfg.thresholds.trigger_up - 1.14).abs() < 1e-6);
        assert_eq!(cfg.thresholds.click_debounce_ms, 90);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn round_trips_saved_config() {
        let dir = temp_dir("roundtrip");
        let path = dir.join("config.json");
        let mut cfg = AppConfig::default();
        cfg.profile = AppProfile::ShortVideo;
        cfg.hud = false;
        cfg.thresholds.trigger_up = 1.20;
        save_to(&path, &cfg).expect("save");

        let loaded = load_or_create_at(&path);
        assert_eq!(loaded.profile, AppProfile::ShortVideo);
        assert!(!loaded.hud);
        assert!((loaded.thresholds.trigger_up - 1.20).abs() < 1e-6);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn backs_up_corrupt_json_and_recovers_defaults() {
        let dir = temp_dir("corrupt");
        fs::create_dir_all(&dir).expect("mkdir");
        let path = dir.join("config.json");
        let broken = "{ not valid json !!!";
        fs::write(&path, broken).expect("write corrupt");

        let recovered = load_or_create_at(&path);
        let bak = dir.join("config.json.bak");
        assert!(bak.exists(), "backup file must be created");
        assert_eq!(fs::read_to_string(&bak).expect("read bak"), broken);
        assert_eq!(recovered.profile, AppProfile::Reading);
        assert!(recovered.start_minimized);

        // Reloading should now parse cleanly
        let parsed: AppConfig =
            serde_json::from_str(&fs::read_to_string(&path).expect("read recovered"))
                .expect("valid json");
        assert_eq!(parsed.schema_version, 1);
        let _ = fs::remove_dir_all(dir);
    }
}
