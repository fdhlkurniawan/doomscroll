use tauri::image::Image;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager};

use crate::config::AppProfile;
use crate::error::DoomScrollError;
use crate::state::{open_or_focus_control_center, toggle_tracking_and_notify, AppState};

pub const TRAY_ID: &str = "main-tray";

const ID_STATUS: &str = "status";
const ID_TOGGLE_LOCK: &str = "toggle_lock";
const ID_AUTO_PROFILE: &str = "auto_profile";
const ID_SMART_CRUISE: &str = "smart_cruise";
const ID_OPEN_CONTROL_CENTER: &str = "open_control_center";
const ID_QUIT: &str = "quit";

fn build_tray_menu(app: &AppHandle) -> Result<Menu<tauri::Wry>, tauri::Error> {
    let snapshot = app.state::<AppState>().snapshot();
    let status_text = format!("Status: {}", snapshot.status.label());
    let lock_text = if snapshot.tracking_enabled {
        format!("Kunci & Matikan Kamera ({})", snapshot.active_hotkey)
    } else {
        format!("Aktifkan Tracking ({})", snapshot.active_hotkey)
    };

    let status_item = MenuItem::with_id(app, ID_STATUS, status_text, false, None::<&str>)?;
    let lock_item = MenuItem::with_id(app, ID_TOGGLE_LOCK, lock_text, true, None::<&str>)?;

    let profile_menu = Submenu::with_id(app, "profiles", "Profil Aktif", true)?;
    for profile in AppProfile::ALL {
        let checked = profile == snapshot.profile;
        let item = CheckMenuItem::with_id(
            app,
            profile.id(),
            profile.label(),
            true,
            checked,
            None::<&str>,
        )?;
        profile_menu.append(&item)?;
    }

    let auto_prof_item = CheckMenuItem::with_id(
        app,
        ID_AUTO_PROFILE,
        "Auto-Profil",
        true,
        snapshot.auto_profile,
        None::<&str>,
    )?;
    let cruise_item = CheckMenuItem::with_id(
        app,
        ID_SMART_CRUISE,
        "Smart Cruise (Scroll Otomatis)",
        true,
        snapshot.smart_cruise_enabled,
        None::<&str>,
    )?;

    let open_cc_item = MenuItem::with_id(
        app,
        ID_OPEN_CONTROL_CENTER,
        "Buka Control Center",
        true,
        None::<&str>,
    )?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let quit_item = MenuItem::with_id(app, ID_QUIT, "Keluar", true, None::<&str>)?;

    Menu::with_items(
        app,
        &[
            &status_item,
            &sep1,
            &lock_item,
            &profile_menu,
            &auto_prof_item,
            &cruise_item,
            &open_cc_item,
            &sep2,
            &quit_item,
        ],
    )
}

pub fn refresh_tray_menu(app: &AppHandle) {
    let snapshot = app.state::<AppState>().snapshot();
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        if let Ok(menu) = build_tray_menu(app) {
            let _ = tray.set_menu(Some(menu));
        }
        let tooltip = format!("DoomScroll ({})", snapshot.status.label());
        let _ = tray.set_tooltip(Some(tooltip));
    }
}

pub fn setup_tray(app: &AppHandle) -> Result<(), DoomScrollError> {
    let menu = build_tray_menu(app)?;
    let icon = Image::from_bytes(include_bytes!("../icons/32x32.png"))?;

    TrayIconBuilder::with_id(TRAY_ID)
        .icon(icon)
        .tooltip("DoomScroll (Terkunci)")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            let id = event.id().as_ref();
            if id == ID_OPEN_CONTROL_CENTER {
                open_or_focus_control_center(app);
            } else if id == ID_TOGGLE_LOCK {
                let _ = toggle_tracking_and_notify(app, "tray");
            } else if id == ID_AUTO_PROFILE {
                let cur = app.state::<AppState>().snapshot().auto_profile;
                let snap = app.state::<AppState>().set_auto_profile(!cur);
                let _ = app.emit("app-state-changed", &snap);
                refresh_tray_menu(app);
            } else if id == ID_SMART_CRUISE {
                let cur = app.state::<AppState>().snapshot().smart_cruise_enabled;
                let snap = app.state::<AppState>().set_smart_cruise(!cur);
                let _ = app.emit("app-state-changed", &snap);
                refresh_tray_menu(app);
            } else if id == ID_QUIT {
                tracing::info!("Keluar diminta dari System Tray");
                app.state::<AppState>().stop_pipeline();
                app.state::<AppState>().shutdown_hud();
                app.state::<AppState>().request_exit();
                app.exit(0);
            } else if let Some(profile) = AppProfile::ALL.into_iter().find(|p| p.id() == id) {
                let (snap, _) = app.state::<AppState>().set_profile(profile, true);
                tracing::info!(?profile, "Profil diubah dari tray");
                let _ = app.emit("app-state-changed", &snap);
                refresh_tray_menu(app);
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                open_or_focus_control_center(tray.app_handle());
            }
        })
        .build(app)?;

    tracing::info!("System Tray DoomScroll siap (0 WebView2 saat startup)");
    Ok(())
}
