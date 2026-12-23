use crate::{
    activate_stream_mode_internal, quit_internal, restore_desktop_internal, volume, wake_tv,
};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Wry};

const TRAY: &str = "vesper-tray";

fn menu(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let item = |id: &str, text: String| MenuItem::with_id(app, id, text, true, None::<&str>);
    Menu::with_items(
        app,
        &[
            &item("switch_tv", tr!("Passer sur la Télé"))?,
            &item("switch_stream", tr!("Passer en Streaming (Moonlight)"))?,
            &item("open_window", tr!("Ouvrir Vesper"))?,
            &item("restore_desktop", tr!("Rendre le PC au Bureau"))?,
            &PredefinedMenuItem::separator(app)?,
            &item("quit", tr!("Quitter Vesper"))?,
        ],
    )
}

fn tooltip() -> String {
    tr!("Vesper — la télé d’un bouton (Guide ou PS)")
}

/// The language has changed.
pub fn relabel(app: &AppHandle) {
    if let (Some(tray), Ok(menu)) = (app.tray_by_id(TRAY), menu(app)) {
        let _ = tray.set_menu(Some(menu));
        let _ = tray.set_tooltip(Some(tooltip()));
    }
}

pub fn setup_tray(app: &AppHandle) -> Result<(), String> {
    let menu = menu(app).map_err(|e| e.to_string())?;
    let mut builder = TrayIconBuilder::with_id(TRAY)
        .menu(&menu)
        .tooltip(tooltip())
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "switch_tv" => {
                let app_handle = app.clone();
                tauri::async_runtime::spawn_blocking(move || {
                    wake_tv(&app_handle);
                });
            }
            "switch_stream" => {
                let app_handle = app.clone();
                tauri::async_runtime::spawn_blocking(move || {
                    if activate_stream_mode_internal(&app_handle).is_err() {
                        volume::notify(false);
                    }
                });
            }
            "open_window" => {
                crate::show_vesper_fullscreen(app, false);
            }
            "restore_desktop" => {
                let app_handle = app.clone();
                tauri::async_runtime::spawn_blocking(move || {
                    let _ = restore_desktop_internal(&app_handle, true);
                });
            }
            "quit" => {
                let app_handle = app.clone();
                tauri::async_runtime::spawn_blocking(move || {
                    if quit_internal(&app_handle).is_err() {
                        volume::notify(false);
                    }
                });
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
                crate::show_vesper_fullscreen(app, false);
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    builder.build(app).map_err(|e| e.to_string())?;
    Ok(())
}
