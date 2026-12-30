use tauri::{AppHandle, Emitter, State};

use crate::config::AppProfile;
use crate::state::{AppSnapshot, AppState};
use crate::tray::refresh_tray_menu;

#[tauri::command]
pub fn get_app_snapshot(state: State<'_, AppState>) -> AppSnapshot {
    state.snapshot()
}

#[tauri::command]
pub fn toggle_lock(app: AppHandle, state: State<'_, AppState>) -> AppSnapshot {
    let snap = state.toggle_lock();
    tracing::info!(status = ?snap.status, "Status sensor diubah dari Control Center");
    let _ = app.emit("app-state-changed", &snap);
    refresh_tray_menu(&app);
    snap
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
