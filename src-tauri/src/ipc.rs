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
    let snap = state.set_profile(profile);
    tracing::info!(?profile, "Profil diubah dari Control Center");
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
    tracing::info!(enabled, "Preferensi Mini HUD diubah");
    let _ = app.emit("app-state-changed", &snap);
    refresh_tray_menu(&app);
    snap
}

#[tauri::command]
pub fn update_gesture_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    enable_right_click: bool,
    dwell_click_enabled: bool,
    cursor_sensitivity: f32,
    trigger_up: f32,
) -> AppSnapshot {
    let snap = state.update_gesture_settings(
        enable_right_click,
        dwell_click_enabled,
        cursor_sensitivity,
        trigger_up,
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
