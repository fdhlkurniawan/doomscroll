pub mod camera;
pub mod config;
pub mod context;
pub mod error;
pub mod gesture;
pub mod hud;
pub mod inference;
pub mod input;
mod ipc;
mod logging;
pub mod pipeline;
mod state;
mod tray;

use std::sync::Mutex;

use tauri::{Manager, RunEvent};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

use crate::state::{toggle_tracking_and_notify, AppState};

struct ActiveHotkey(Mutex<Option<Shortcut>>);

fn hotkey_candidates() -> Vec<(&'static str, Shortcut)> {
    vec![
        (
            "Ctrl+Alt+G",
            Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyG),
        ),
        (
            "Ctrl+Alt+Shift+D",
            Shortcut::new(
                Some(Modifiers::CONTROL | Modifiers::ALT | Modifiers::SHIFT),
                Code::KeyD,
            ),
        ),
        (
            "Ctrl+Alt+Shift+S",
            Shortcut::new(
                Some(Modifiers::CONTROL | Modifiers::ALT | Modifiers::SHIFT),
                Code::KeyS,
            ),
        ),
    ]
}

pub fn run() {
    let (log_dir, log_guard) = logging::init_logging();
    let (config_path, cfg) = config::load_or_create();

    tracing::info!(
        hotkey = %cfg.hotkey,
        profile = ?cfg.profile,
        auto_profile = cfg.auto_profile,
        "Memulai DoomScroll v0.1.0 (tray-first, kamera mati saat startup)"
    );

    let app_state = AppState::new(cfg, config_path, log_dir);

    let app = tauri::Builder::default()
        .manage(app_state)
        .manage(ActiveHotkey(Mutex::new(None)))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(move |app, shortcut, event| {
                    if event.state() == ShortcutState::Pressed {
                        let matched = app
                            .state::<ActiveHotkey>()
                            .0
                            .lock()
                            .expect("hotkey lock")
                            .as_ref()
                            .is_some_and(|s| s == shortcut);
                        if matched {
                            let _ = toggle_tracking_and_notify(app, "hotkey");
                        }
                    }
                })
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            ipc::get_app_snapshot,
            ipc::toggle_lock,
            ipc::set_profile,
            ipc::set_auto_profile,
            ipc::set_smart_cruise,
            ipc::set_hud_enabled,
            ipc::test_hud_notification,
            ipc::set_preview_active,
            ipc::update_gesture_settings,
            ipc::set_camera_index,
            ipc::list_cameras,
            ipc::get_inference_status,
        ])
        .setup(move |app| {
            if let Some(guard) = log_guard {
                app.manage(guard);
            }

            let mut chosen: Option<(&'static str, Shortcut)> = None;
            for (label, sc) in hotkey_candidates() {
                match app.global_shortcut().register(sc) {
                    Ok(()) => {
                        tracing::info!(hotkey = label, "Hotkey global terdaftar");
                        chosen = Some((label, sc));
                        break;
                    }
                    Err(err) => {
                        tracing::warn!(hotkey = label, %err, "Hotkey bentrok, mencoba alternatif");
                    }
                }
            }
            if let Some((label, sc)) = chosen {
                *app.state::<ActiveHotkey>().0.lock().expect("hotkey lock") = Some(sc);
                app.state::<AppState>().set_active_hotkey(label.to_string());
            } else {
                app.state::<AppState>()
                    .set_active_hotkey("Tidak tersedia".to_string());
            }

            tray::setup_tray(app.handle())?;
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("Gagal membangun aplikasi DoomScroll");

    app.run(|app_handle, event| {
        if let RunEvent::ExitRequested { api, .. } = event {
            if !app_handle.state::<AppState>().is_exit_requested() {
                api.prevent_exit();
                app_handle.state::<AppState>().set_preview_active(false);
                tracing::info!(
                    "Control Center ditutup — DoomScroll tetap berjalan di latar belakang"
                );
            }
        }
    });
}
