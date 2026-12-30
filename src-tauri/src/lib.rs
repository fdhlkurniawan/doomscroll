pub mod camera;
pub mod config;
pub mod error;
pub mod inference;
mod ipc;
mod logging;
mod state;
mod tray;

use tauri::{Emitter, Manager, RunEvent};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

use crate::state::AppState;

pub fn run() {
    let (log_dir, log_guard) = logging::init_logging();
    let (config_path, cfg) = config::load_or_create();
    let lock_shortcut = Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyG);

    tracing::info!(
        hotkey = %cfg.hotkey,
        profile = ?cfg.profile,
        "Memulai DoomScroll v0.1.0 (tray-first)"
    );

    let app_state = AppState::new(cfg, config_path, log_dir);

    let app = tauri::Builder::default()
        .manage(app_state)
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(move |app, shortcut, event| {
                    if event.state() == ShortcutState::Pressed && shortcut == &lock_shortcut {
                        let snap = app.state::<AppState>().toggle_lock();
                        tracing::info!(status = ?snap.status, "Status sensor diubah lewat hotkey Ctrl+Alt+G");
                        let _ = app.emit("app-state-changed", &snap);
                        tray::refresh_tray_menu(app);
                    }
                })
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            ipc::get_app_snapshot,
            ipc::toggle_lock,
            ipc::set_profile,
            ipc::set_hud_enabled,
            ipc::list_cameras,
            ipc::get_inference_status,
        ])
        .setup(move |app| {
            if let Some(guard) = log_guard {
                app.manage(guard);
            }
            tray::setup_tray(app.handle())?;

            if let Err(err) = app.global_shortcut().register(lock_shortcut) {
                tracing::warn!(%err, "Gagal mendaftarkan hotkey global Ctrl+Alt+G (mungkin sedang dipakai aplikasi lain)");
            } else {
                tracing::info!("Hotkey global Ctrl+Alt+G terdaftar");
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("Gagal membangun aplikasi DoomScroll");

    app.run(|app_handle, event| {
        if let RunEvent::ExitRequested { api, .. } = event {
            if !app_handle.state::<AppState>().is_exit_requested() {
                api.prevent_exit();
                tracing::info!("Control Center ditutup — WebView2 dihancurkan, DoomScroll tetap berjalan di tray");
            }
        }
    });
}
