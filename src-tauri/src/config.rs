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
            AppProfile::Reading => "Membaca (scroll halus)",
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

    pub fn uses_discrete_scroll(self) -> bool {
        matches!(
            self,
            AppProfile::ShortVideo | AppProfile::Presentation | AppProfile::MediaPlayer
        )
    }

    pub fn hud_summary(self) -> (&'static str, &'static str) {
        match self {
            AppProfile::ShortVideo => ("Mode Video", "1 ayunan per video"),
            AppProfile::Reading => ("Mode Baca", "Scroll halus"),
            AppProfile::YouTube => ("YouTube", "Scroll halus"),
            AppProfile::MediaPlayer => ("Pemutar Media", "1 ayunan per trek"),
            AppProfile::Presentation => ("Presentasi", "1 ayunan per slide"),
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

fn default_true() -> bool {
    true
}
fn default_fist_max() -> f32 {
    1.01
}
fn default_thumb_click_up() -> f32 {
    0.44
}
fn default_thumb_freeze_above() -> f32 {
    0.38
}
fn default_thumb_rest_max() -> f32 {
    0.36
}
fn default_gain_min() -> f32 {
    300.0
}
fn default_gain_max() -> f32 {
    1200.0
}
fn default_speed_ref() -> f32 {
    3.0
}
fn default_smooth_alpha() -> f32 {
    0.18
}
fn default_scroll_stable_ms() -> u64 {
    150
}
fn default_scroll_trigger_ratio() -> f32 {
    0.40
}
fn default_scroll_return_ratio() -> f32 {
    0.15
}
fn default_scroll_stationary_ms() -> u64 {
    250
}
fn default_scroll_cooldown_ms() -> u64 {
    600
}
fn default_cruise_speed() -> f32 {
    1.0
}

/// Gesture thresholds synced with user's final ergonomic preferences:
/// - Fingertip midpoint `(8, 12)` cursor + 125 Hz interpolation
/// - 3-Finger Thumb Left Click (`Index + Middle + Thumb`) & Pinky Right Click
/// - 4-Fingertip midpoint `[8, 12, 16, 20]` discrete/continuous scroll
/// - Fist Clutch & Sign Metal (1.0 s) lock
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GestureThresholds {
    pub ext_up: f32,
    pub other_curled_max: f32,
    #[serde(default = "default_fist_max")]
    pub fist_max: f32,

    #[serde(default = "default_thumb_click_up")]
    pub thumb_click_up: f32,
    #[serde(default = "default_thumb_freeze_above")]
    pub thumb_freeze_above: f32,
    #[serde(default = "default_thumb_rest_max")]
    pub thumb_rest_max: f32,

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
    #[serde(default = "default_gain_min")]
    pub cursor_gain_min: f32,
    #[serde(default = "default_gain_max")]
    pub cursor_gain_max: f32,
    #[serde(default = "default_speed_ref")]
    pub cursor_speed_ref: f32,
    pub cursor_sensitivity: f32,
    #[serde(default = "default_smooth_alpha")]
    pub cursor_smooth_alpha_8ms: f32,

    #[serde(default = "default_scroll_stable_ms")]
    pub scroll_stable_ms: u64,
    #[serde(default = "default_scroll_trigger_ratio")]
    pub scroll_trigger_ratio: f32,
    #[serde(default = "default_scroll_return_ratio")]
    pub scroll_return_ratio: f32,
    #[serde(default = "default_scroll_stationary_ms")]
    pub scroll_stationary_ms: u64,
    #[serde(default = "default_scroll_cooldown_ms")]
    pub scroll_cooldown_ms: u64,
    #[serde(default)]
    pub invert_discrete_scroll: bool,

    pub k_ratio: f32,
    pub min_cutoff: f32,
    pub beta: f32,
}

impl Default for GestureThresholds {
    fn default() -> Self {
        Self {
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
            click_debounce_ms: 75,
            click_cooldown_ms: 280,
            enable_right_click: true,
            dwell_click_enabled: false,
            dwell_ms: 550,
            lock_hold_ms: 1000,
            cursor_deadzone_norm: 0.015,
            cursor_gain_min: 300.0,
            cursor_gain_max: 1200.0,
            cursor_speed_ref: 3.0,
            cursor_sensitivity: 1.0,
            cursor_smooth_alpha_8ms: 0.18,
            scroll_stable_ms: 150,
            scroll_trigger_ratio: 0.40,
            scroll_return_ratio: 0.15,
            scroll_stationary_ms: 250,
            scroll_cooldown_ms: 600,
            invert_discrete_scroll: false,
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
    #[serde(default = "default_true")]
    pub auto_profile: bool,
    #[serde(default)]
    pub smart_cruise_enabled: bool,
    #[serde(default = "default_cruise_speed")]
    pub smart_cruise_speed: f32,
    pub thresholds: GestureThresholds,
    pub hotkey: String,
    pub start_minimized: bool,
    pub hud: bool,
    pub execution_provider: String,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            schema_version: 2,
            camera: CameraConfig::default(),
            roi: [0.0, 0.0, 1.0, 1.0],
            profile: AppProfile::Reading,
            auto_profile: true,
            smart_cruise_enabled: false,
            smart_cruise_speed: 1.0,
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
        assert_eq!(cfg.schema_version, 2);
        assert!(cfg.auto_profile);
        assert!(!cfg.smart_cruise_enabled);
        assert!((cfg.thresholds.thumb_click_up - 0.44).abs() < 1e-6);
        assert!((cfg.thresholds.cursor_gain_min - 300.0).abs() < 1e-6);
        assert!((cfg.thresholds.cursor_gain_max - 1200.0).abs() < 1e-6);
        assert_eq!(cfg.thresholds.click_debounce_ms, 75);
        assert!(AppProfile::ShortVideo.uses_discrete_scroll());
        assert!(!AppProfile::Reading.uses_discrete_scroll());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn upgrades_legacy_v1_config_without_losing_preferences() {
        let dir = temp_dir("v1");
        fs::create_dir_all(&dir).expect("mkdir");
        let path = dir.join("config.json");
        let legacy = r#"{
          "schemaVersion": 1,
          "camera": { "deviceId": null, "width": 640, "height": 480, "fps": 30 },
          "roi": [0.0, 0.0, 1.0, 1.0],
          "profile": "short_video",
          "thresholds": {
            "extUp": 1.15,
            "otherCurledMax": 1.08,
            "triggerFreezeAbove": 1.06,
            "triggerUp": 1.14,
            "triggerDiffMin": 0.10,
            "scrollExtUp": 1.14,
            "clickDebounceMs": 90,
            "clickCooldownMs": 280,
            "enableRightClick": false,
            "dwellClickEnabled": true,
            "dwellMs": 550,
            "lockHoldMs": 1000,
            "cursorDeadzoneNorm": 0.015,
            "cursorSensitivity": 1.25,
            "kRatio": 1.2,
            "minCutoff": 1.0,
            "beta": 5.0
          },
          "hotkey": "Ctrl+Alt+G",
          "startMinimized": true,
          "hud": false,
          "executionProvider": "cpu"
        }"#;
        fs::write(&path, legacy).expect("write v1");
        let loaded = load_or_create_at(&path);
        assert_eq!(loaded.profile, AppProfile::ShortVideo);
        assert!(!loaded.hud);
        assert!(!loaded.thresholds.enable_right_click);
        assert!(loaded.thresholds.dwell_click_enabled);
        assert!(loaded.auto_profile);
        assert!((loaded.thresholds.thumb_click_up - 0.44).abs() < 1e-6);
        assert!(!dir.join("config.json.bak").exists());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn round_trips_saved_config() {
        let dir = temp_dir("roundtrip");
        let path = dir.join("config.json");
        let mut cfg = AppConfig::default();
        cfg.profile = AppProfile::ShortVideo;
        cfg.hud = false;
        cfg.smart_cruise_enabled = true;
        cfg.thresholds.thumb_click_up = 0.50;
        save_to(&path, &cfg).expect("save");

        let loaded = load_or_create_at(&path);
        assert_eq!(loaded.profile, AppProfile::ShortVideo);
        assert!(!loaded.hud);
        assert!(loaded.smart_cruise_enabled);
        assert!((loaded.thresholds.thumb_click_up - 0.50).abs() < 1e-6);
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

        let parsed: AppConfig =
            serde_json::from_str(&fs::read_to_string(&path).expect("read recovered"))
                .expect("valid json");
        assert_eq!(parsed.schema_version, 2);
        let _ = fs::remove_dir_all(dir);
    }
}
