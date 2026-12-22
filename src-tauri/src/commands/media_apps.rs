//! Tauri commands for the PS5-style Multimedia tab.

use crate::media_apps::{launch_media_app_process, list_media_apps, sanitize_media_url, MediaAppItem};
use crate::pointer::PointerProfile;
use crate::switcher::WatchTarget;
use crate::{discord_rpc, logs, settings, AppState, ExternalGame};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use tauri::{AppHandle, State};

#[tauri::command]
pub fn media_apps_list(state: State<'_, AppState>) -> Result<Vec<MediaAppItem>, String> {
    let urls = state
        .persisted
        .lock()
        .map_err(|_| "Verrou des réglages indisponible.".to_string())?
        .media_app_urls
        .clone();
    Ok(list_media_apps(&urls))
}

#[tauri::command]
pub fn save_media_app_url(
    app_id: String,
    url: String,
    state: State<'_, AppState>,
) -> Result<Vec<MediaAppItem>, String> {
    let clean = sanitize_media_url(&url)?;
    let mut persisted = state
        .persisted
        .lock()
        .map_err(|_| "Verrou des réglages indisponible.".to_string())?;
    if clean.is_empty() {
        persisted.media_app_urls.remove(&app_id);
    } else {
        persisted.media_app_urls.insert(app_id, clean);
    }
    settings::save_state(&persisted)?;
    Ok(list_media_apps(&persisted.media_app_urls))
}

#[tauri::command]
pub async fn launch_media_app(
    app_id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let (urls, global_profile) = {
        let p = state
            .persisted
            .lock()
            .map_err(|_| "Verrou des réglages indisponible.".to_string())?;
        (p.media_app_urls.clone(), p.global_profile.clone())
    };

    crate::over_game::note_window_before_launch(&app);
    let launched = tauri::async_runtime::spawn_blocking(move || {
        launch_media_app_process(&app_id, &urls)
    })
    .await
    .map_err(|e| format!("Lancement multimédia interrompu : {e}"))??;

    // The browser may also be the one used every day: only the process just opened is followed and closed
    let target = if launched.in_browser {
        WatchTarget::Process {
            pid: launched.pid,
            exe: launched.exe_path.clone(),
        }
    } else {
        WatchTarget::ExactExe(launched.exe_path.clone())
    };

    if let Ok(mut guard) = state.active_game_title.lock() {
        *guard = Some(launched.name.clone());
    }
    if let Ok(mut guard) = state.launch_target.lock() {
        *guard = Some(target.clone());
    }
    if let Ok(mut guard) = state.external_game.lock() {
        *guard = Some(ExternalGame {
            title: launched.name.clone(),
            target: target.clone(),
            hwnd: 0,
            media: true,
        });
    }

    // Track in TV watchdog when TV mode is active so closing the media app brings Vesper back.
    if state.tv_mode_active.load(Ordering::SeqCst) {
        crate::switcher::spawn_game_watchdog(
            app.clone(),
            target,
            launched.name.clone(),
            global_profile,
            false,
            Arc::clone(&state.watchdog),
        );
    }

    if launched.pad_profile == Some(PointerProfile::AppRemote) {
        crate::pointer::make_fullscreen(launched.pid);
    }
    if let Some(profile) = launched.pad_profile {
        if let Err(err) = crate::pointer::drive_media(&app, launched.pid, profile) {
            logs::error(format!("Télécommande média : {err}"));
        } else if crate::gamepad::poll_all_controllers().connected {
            crate::overlay::notify(
                &app,
                crate::overlay::OverlayNotification::new(
                    "pad",
                    format!("Télécommande média active — {}", launched.name),
                )
                .body(match profile {
                    PointerProfile::TvRemote => "Flèches ou stick G : choisir · Croix/A : valider · Rond/B : retour · Carré/X : pause · R3 : clavier · L2/R2 : volume",
                    PointerProfile::AppRemote if !crate::playstation::poll_missed_by_browsers().connected => "Cette manette est lue par l’application : activez « prise en charge de la manette de jeu » dans ses réglages",
                    PointerProfile::AppRemote => "Stick D : curseur · Croix : clic · Stick G : défiler · Rond : retour · Carré : pause · Triangle : plein écran · R3 : clavier · L2/R2 : volume",
                    _ => "Stick G : curseur · Valider : clic · Carré/X : pause · Triangle/Y : plein écran · Retour : page préc. · R3 : clavier · L2/R2 : volume",
                })
                .duration_ms(7500),
            );
        }
    }

    if launched.already_open {
        crate::commands::game::bring_game_back(&app);
    }

    discord_rpc::set_media(&launched.name);
    logs::info(format!(
        "Multimédia : {} lancé (PID {}, manette={})",
        launched.name, launched.pid, launched.control
    ));
    Ok(launched.name)
}

/// The page of the keyboard shown over media apps is loaded.
#[tauri::command]
pub(crate) fn app_keyboard_ready(app: AppHandle) -> Option<crate::app_keyboard::View> {
    crate::app_keyboard::ready(&app)
}

/// What the keyboard shown over a media app types in it.
#[tauri::command]
pub(crate) fn app_keyboard_input(input: crate::app_keyboard::Input, app: AppHandle) {
    crate::app_keyboard::input(&app, input);
}
