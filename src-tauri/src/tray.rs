use crate::{activate_tv_mode_internal, restore_desktop_internal, AppState};
use std::sync::atomic::Ordering;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager};

pub fn setup_tray(app: &AppHandle) -> Result<(), String> {
    let item_tv = MenuItem::with_id(app, "switch_tv", "Passer sur la Télé", true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let item_open = MenuItem::with_id(app, "open_window", "Ouvrir Vesper", true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let item_desk = MenuItem::with_id(
        app,
        "restore_desktop",
        "Rendre le PC au Bureau",
        true,
        None::<&str>,
    )
    .map_err(|e| e.to_string())?;
    let sep = PredefinedMenuItem::separator(app).map_err(|e| e.to_string())?;
    let item_quit = MenuItem::with_id(app, "quit", "Quitter Vesper", true, None::<&str>)
        .map_err(|e| e.to_string())?;

    let menu = Menu::with_items(app, &[&item_tv, &item_open, &item_desk, &sep, &item_quit])
        .map_err(|e| e.to_string())?;

    let mut builder = TrayIconBuilder::with_id("vesper-tray")
        .menu(&menu)
        .tooltip("Vesper — Veille Bureau ↔ Télé (Bouton Guide / PS)")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "switch_tv" => {
                let app_handle = app.clone();
                tauri::async_runtime::spawn_blocking(move || {
                    let _ = activate_tv_mode_internal(&app_handle);
                });
            }
            "open_window" => {
                if let Some(win) = app.get_webview_window("tv") {
                    let _ = win.show();
                    let _ = win.unminimize();
                    let _ = win.set_focus();
                }
            }
            "restore_desktop" => {
                let app_handle = app.clone();
                tauri::async_runtime::spawn_blocking(move || {
                    let _ = restore_desktop_internal(&app_handle, true);
                });
            }
            "quit" => {
                let app_handle = app.clone();
                let need_restore = app
                    .state::<AppState>()
                    .tv_mode_active
                    .load(Ordering::SeqCst);
                if need_restore {
                    tauri::async_runtime::spawn_blocking(move || {
                        let _ = restore_desktop_internal(&app_handle, false);
                        app_handle.exit(0);
                    });
                } else {
                    app.exit(0);
                }
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                if let Some(win) = app.get_webview_window("tv") {
                    let _ = win.show();
                    let _ = win.unminimize();
                    let _ = win.set_focus();
                }
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    builder.build(app).map_err(|e| e.to_string())?;
    Ok(())
}
