use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

use crate::camera::{self, CameraDeviceInfo};
use crate::config::AppProfile;
use crate::inference::{models_available, resolve_models_dir};
use crate::state::{toggle_tracking_and_notify, AppSnapshot, AppState};
use crate::tray::refresh_tray_menu;

#[derive(Debug, Clone, Serialize)]
pub struct InferenceStatus {
    pub models_dir: String,
    pub models_ready: bool,
    pub loaded: bool,
}

#[tauri::command]
pub fn get_app_snapshot(state: State<'_, AppState>) -> AppSnapshot {
    state.snapshot()
}

#[tauri::command]
pub fn toggle_lock(app: AppHandle) -> AppSnapshot {
    toggle_tracking_and_notify(&app, "control_center")
}

#[tauri::command]
pub fn set_profile(
    app: AppHandle,
    state: State<'_, AppState>,
    profile: AppProfile,
) -> AppSnapshot {
    let (snap, _) = state.set_profile(profile, true);
    tracing::info!(?profile, "Profil diubah dari Control Center");
    let _ = app.emit("app-state-changed", &snap);
    refresh_tray_menu(&app);
    snap
}

#[tauri::command]
pub fn set_auto_profile(
    app: AppHandle,
    state: State<'_, AppState>,
    enabled: bool,
) -> AppSnapshot {
    let snap = state.set_auto_profile(enabled);
    tracing::info!(enabled, "Auto-Profil diubah");
    let _ = app.emit("app-state-changed", &snap);
    refresh_tray_menu(&app);
    snap
}

#[tauri::command]
pub fn set_smart_cruise(
    app: AppHandle,
    state: State<'_, AppState>,
    enabled: bool,
) -> AppSnapshot {
    let snap = state.set_smart_cruise(enabled);
    tracing::info!(enabled, "Smart Cruise diubah");
    let _ = app.emit("app-state-changed", &snap);
    refresh_tray_menu(&app);
    snap
}

#[tauri::command]
pub fn set_hud_enabled(
    app: AppHandle,
    state: State<'_, AppState>,
    enabled: bool,
) -> AppSnapshot {
    let snap = state.set_hud_enabled(enabled);
    tracing::info!(enabled, "Preferensi notifikasi HUD diubah");
    let _ = app.emit("app-state-changed", &snap);
    refresh_tray_menu(&app);
    snap
}

#[tauri::command]
pub fn test_hud_notification(state: State<'_, AppState>) {
    state.test_hud_notification();
}

#[tauri::command]
pub fn set_preview_active(state: State<'_, AppState>, active: bool) {
    state.set_preview_active(active);
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn update_gesture_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    enable_right_click: bool,
    dwell_click_enabled: bool,
    invert_discrete_scroll: bool,
    cursor_sensitivity: f32,
    thumb_click_up: f32,
    smart_cruise_speed: f32,
) -> AppSnapshot {
    let snap = state.update_gesture_settings(
        enable_right_click,
        dwell_click_enabled,
        invert_discrete_scroll,
        cursor_sensitivity,
        thumb_click_up,
        smart_cruise_speed,
    );
    let _ = app.emit("app-state-changed", &snap);
    snap
}

#[tauri::command]
pub fn set_camera_index(app: AppHandle, state: State<'_, AppState>, index: u32) -> AppSnapshot {
    let snap = state.set_camera_index(index);
    tracing::info!(index, "Kamera aktif dipilih");
    let _ = app.emit("app-state-changed", &snap);
    snap
}

#[tauri::command]
pub fn list_cameras() -> Vec<CameraDeviceInfo> {
    camera::list_cameras().unwrap_or_default()
}

#[tauri::command]
pub fn get_inference_status() -> InferenceStatus {
    let dir = resolve_models_dir();
    InferenceStatus {
        models_ready: models_available(&dir),
        models_dir: dir.display().to_string(),
        loaded: false,
    }
}
