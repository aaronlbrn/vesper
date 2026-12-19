pub mod audio;
pub mod autostart;
pub mod covers;
pub mod displays;
pub mod gamepad;
pub mod hardware;
pub mod playstation;
pub mod settings;
pub mod stores;
pub mod switcher;
pub mod tray;

use covers::{apply_chosen_artwork, list_sgdb_artworks_for_game, CoverReadyEvent, SgdbChoicesPayload};
use hardware::{probe_hardware, HardwareSnapshot};
use serde::Serialize;
use settings::{load_state, save_state, GameTvOverride, GlobalTvProfile, PersistedState};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use stores::{launch_game_target, scan_all_stores, LaunchTarget, LibraryPayload};
use switcher::{
    enter_tv_mode, has_pending_recovery_snapshot, restore_desktop_snapshot, spawn_game_watchdog,
    TvModeStatus,
};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WindowEvent};

pub struct AppState {
    pub persisted: Mutex<PersistedState>,
    pub library: Arc<Mutex<LibraryPayload>>,
    pub tv_mode_active: AtomicBool,
    pub watchdog_active: Arc<AtomicBool>,
}

#[derive(Debug, Serialize)]
pub struct BootstrapPayload {
    pub library: LibraryPayload,
    pub hardware: HardwareSnapshot,
    pub settings: PersistedState,
    pub tv_status: TvModeStatus,
}

fn current_tv_status(state: &AppState, notes: Vec<String>) -> TvModeStatus {
    let active = state.tv_mode_active.load(Ordering::SeqCst);
    let pending = !active && has_pending_recovery_snapshot();
    TvModeStatus {
        tv_mode_active: active,
        pending_crash_recovery: pending,
        active_game_title: None,
        last_actions: notes,
    }
}

/// Shared TV activation routine used by UI button, System Tray menu, and Background Guide/PS button wake.
pub fn activate_tv_mode_internal(app: &AppHandle) -> Result<TvModeStatus, String> {
    let state = app.state::<AppState>();
    let profile = {
        let guard = state
            .persisted
            .lock()
            .map_err(|_| "State lock poisoned".to_string())?;
        guard.global_profile.clone()
    };

    let notes = enter_tv_mode(&profile, None)?;
    state.tv_mode_active.store(true, Ordering::SeqCst);

    if let Some(win) = app.get_webview_window("tv") {
        let _ = win.show();
        let _ = win.unminimize();
        // A fullscreen window does not move: leave fullscreen, go to the TV, then fill it.
        let (x, y) = switcher::tv_position(&profile).unwrap_or((0, 0));
        let _ = win.set_fullscreen(false);
        let _ = win.set_position(tauri::Position::Physical(tauri::PhysicalPosition::new(x, y)));
        let _ = win.set_fullscreen(true);
        let _ = win.set_focus();
    }

    let status = current_tv_status(&state, notes);
    let _ = app.emit("vesper://tv-state", status.clone());
    Ok(status)
}

/// Shared Desktop restore routine used by UI, System Tray menu, and clean exit.
pub fn restore_desktop_internal(
    app: &AppHandle,
    hide_to_tray: bool,
) -> Result<TvModeStatus, String> {
    let state = app.state::<AppState>();
    state.watchdog_active.store(false, Ordering::SeqCst);
    let notes = restore_desktop_snapshot()?;
    state.tv_mode_active.store(false, Ordering::SeqCst);

    if let Some(win) = app.get_webview_window("tv") {
        let _ = win.set_fullscreen(false);
        if hide_to_tray {
            let _ = win.hide();
        }
    }

    let status = current_tv_status(&state, notes);
    let _ = app.emit("vesper://tv-state", status.clone());
    Ok(status)
}

#[tauri::command]
fn get_bootstrap_state(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<BootstrapPayload, String> {
    let mut persisted = state
        .persisted
        .lock()
        .map_err(|_| "State lock poisoned".to_string())?
        .clone();
    persisted.global_profile.start_with_windows = autostart::is_autostart_enabled();

    let library = state
        .library
        .lock()
        .map_err(|_| "Library lock poisoned".to_string())?
        .clone();
    let hardware = probe_hardware();

    covers::spawn_missing_covers_fetcher(
        app,
        Arc::clone(&state.library),
        persisted.global_profile.steamgriddb_api_key.clone(),
        false,
    );

    Ok(BootstrapPayload {
        library,
        hardware,
        tv_status: current_tv_status(&state, Vec::new()),
        settings: persisted,
    })
}

#[tauri::command]
fn rescan_library(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<BootstrapPayload, String> {
    let mut persisted = state
        .persisted
        .lock()
        .map_err(|_| "State lock poisoned".to_string())?
        .clone();
    persisted.global_profile.start_with_windows = autostart::is_autostart_enabled();

    let fresh_lib = scan_all_stores(
        &persisted.local_last_played,
        persisted.global_profile.custom_playnite_path.as_deref(),
    );

    {
        let mut lib_guard = state
            .library
            .lock()
            .map_err(|_| "Library lock poisoned".to_string())?;
        *lib_guard = fresh_lib.clone();
    }

    covers::spawn_missing_covers_fetcher(
        app,
        Arc::clone(&state.library),
        persisted.global_profile.steamgriddb_api_key.clone(),
        false,
    );

    Ok(BootstrapPayload {
        library: fresh_lib,
        hardware: probe_hardware(),
        tv_status: current_tv_status(&state, Vec::new()),
        settings: persisted,
    })
}

#[tauri::command]
fn save_global_profile(
    profile: GlobalTvProfile,
    state: State<'_, AppState>,
) -> Result<PersistedState, String> {
    let mut guard = state
        .persisted
        .lock()
        .map_err(|_| "State lock poisoned".to_string())?;

    if guard.global_profile.start_with_windows != profile.start_with_windows {
        autostart::set_autostart(profile.start_with_windows)?;
    }

    guard.global_profile = profile;
    save_state(&guard)?;
    Ok(guard.clone())
}

#[tauri::command]
fn save_steamgriddb_key(
    api_key: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<PersistedState, String> {
    let trimmed = api_key.trim().to_string();
    let updated = {
        let mut guard = state
            .persisted
            .lock()
            .map_err(|_| "State lock poisoned".to_string())?;
        guard.global_profile.steamgriddb_api_key = if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.clone())
        };
        save_state(&guard)?;
        guard.clone()
    };

    if !trimmed.is_empty() {
        covers::spawn_missing_covers_fetcher(
            app,
            Arc::clone(&state.library),
            Some(trimmed),
            true,
        );
    }

    Ok(updated)
}

#[tauri::command]
fn list_sgdb_artworks(
    game_id: String,
    state: State<'_, AppState>,
) -> Result<SgdbChoicesPayload, String> {
    let api_key = {
        let guard = state
            .persisted
            .lock()
            .map_err(|_| "State lock poisoned".to_string())?;
        guard
            .global_profile
            .steamgriddb_api_key
            .clone()
            .unwrap_or_default()
    };
    let game = {
        let lib = state
            .library
            .lock()
            .map_err(|_| "Library lock poisoned".to_string())?;
        lib.games
            .iter()
            .find(|g| g.id == game_id)
            .cloned()
            .ok_or_else(|| "Jeu introuvable.".to_string())?
    };

    list_sgdb_artworks_for_game(&api_key, &game)
}

#[tauri::command]
fn apply_sgdb_artwork(
    game_id: String,
    kind: String,
    url: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<CoverReadyEvent, String> {
    let ev = apply_chosen_artwork(&game_id, &kind, &url)?;
    if let Ok(mut lib) = state.library.lock() {
        if let Some(target) = lib.games.iter_mut().find(|g| g.id == game_id) {
            if let Some(ref c) = ev.cover_data_url {
                target.cover_data_url = Some(c.clone());
            }
            if let Some(ref h) = ev.hero_data_url {
                target.hero_data_url = Some(h.clone());
            }
        }
    }
    let _ = app.emit("vesper://cover-ready", ev.clone());
    Ok(ev)
}

#[tauri::command]
fn save_game_tv_override(
    game_id: String,
    override_cfg: GameTvOverride,
    state: State<'_, AppState>,
) -> Result<PersistedState, String> {
    let mut guard = state
        .persisted
        .lock()
        .map_err(|_| "State lock poisoned".to_string())?;
    if override_cfg.is_empty() {
        guard.game_overrides.remove(&game_id);
    } else {
        guard.game_overrides.insert(game_id, override_cfg);
    }
    save_state(&guard)?;
    Ok(guard.clone())
}

#[tauri::command]
fn activate_tv_mode(app: AppHandle) -> Result<TvModeStatus, String> {
    activate_tv_mode_internal(&app)
}

#[tauri::command]
fn restore_desktop_now(app: AppHandle) -> Result<TvModeStatus, String> {
    restore_desktop_internal(&app, false)
}

#[tauri::command]
fn hide_to_tray(app: AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    if state.tv_mode_active.load(Ordering::SeqCst) {
        let _ = restore_desktop_internal(&app, true);
    } else if let Some(win) = app.get_webview_window("tv") {
        let _ = win.set_fullscreen(false);
        let _ = win.hide();
    }
    Ok(())
}

#[tauri::command]
fn launch_installed_game(
    game_id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<LibraryPayload, String> {
    let (target, install_dir, title) = {
        let lib = state
            .library
            .lock()
            .map_err(|_| "Library lock poisoned".to_string())?;
        let g = lib
            .games
            .iter()
            .find(|g| g.id == game_id)
            .ok_or_else(|| format!("Game not found in library: {game_id}"))?;
        (
            g.launch_target.clone(),
            g.install_dir.clone(),
            g.title.clone(),
        )
    };

    let (global_profile, game_override) = {
        let persisted = state
            .persisted
            .lock()
            .map_err(|_| "State lock poisoned".to_string())?;
        (
            persisted.global_profile.clone(),
            persisted.game_overrides.get(&game_id).cloned(),
        )
    };

    if state.tv_mode_active.load(Ordering::SeqCst) || game_override.is_some() {
        let _ = enter_tv_mode(&global_profile, game_override.as_ref());
        state.tv_mode_active.store(true, Ordering::SeqCst);
    }

    launch_game_target(&target)?;

    if state.tv_mode_active.load(Ordering::SeqCst) {
        spawn_game_watchdog(
            app.clone(),
            install_dir,
            title,
            global_profile,
            Arc::clone(&state.watchdog_active),
        );
    }

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    {
        let mut persisted = state
            .persisted
            .lock()
            .map_err(|_| "State lock poisoned".to_string())?;
        persisted.local_last_played.insert(game_id.clone(), now);
        let _ = save_state(&persisted);
    }

    let mut lib = state
        .library
        .lock()
        .map_err(|_| "Library lock poisoned".to_string())?;
    if let Some(g) = lib.games.iter_mut().find(|g| g.id == game_id) {
        g.last_played_unix = now;
    }
    lib.games.sort_by(|a, b| {
        b.last_played_unix
            .cmp(&a.last_played_unix)
            .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
    });

    Ok(lib.clone())
}

#[tauri::command]
fn launch_playnite(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let global_profile = {
        let persisted = state
            .persisted
            .lock()
            .map_err(|_| "State lock poisoned".to_string())?;
        persisted.global_profile.clone()
    };

    let exe = stores::playnite::detect_playnite_fullscreen(
        global_profile.custom_playnite_path.as_deref(),
    )
    .ok_or_else(|| "Playnite Fullscreen introuvable sur ce PC.".to_string())?;

    let parent_dir = std::path::Path::new(&exe)
        .parent()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();

    if state.tv_mode_active.load(Ordering::SeqCst) {
        let _ = enter_tv_mode(&global_profile, None);
    }

    launch_game_target(&LaunchTarget::Executable {
        path: exe,
        args: Vec::new(),
        working_dir: None,
    })?;

    if state.tv_mode_active.load(Ordering::SeqCst) {
        spawn_game_watchdog(
            app,
            parent_dir,
            "Playnite Fullscreen".to_string(),
            global_profile,
            Arc::clone(&state.watchdog_active),
        );
    }

    Ok(())
}

pub fn run() {
    let start_in_tray = std::env::args().any(|a| a == "--tray");
    let mut persisted = load_state();
    if settings::migrate_profile(&mut persisted.global_profile, hardware::find_display_by_gdi_name) {
        let _ = save_state(&persisted);
    }
    persisted.global_profile.start_with_windows = autostart::is_autostart_enabled();

    let initial_library = scan_all_stores(
        &persisted.local_last_played,
        persisted.global_profile.custom_playnite_path.as_deref(),
    );
    let sgdb_key = persisted.global_profile.steamgriddb_api_key.clone();

    let app = tauri::Builder::default()
        .manage(AppState {
            persisted: Mutex::new(persisted),
            library: Arc::new(Mutex::new(initial_library)),
            tv_mode_active: AtomicBool::new(false),
            watchdog_active: Arc::new(AtomicBool::new(false)),
        })
        .setup(move |app| {
            let _ = tray::setup_tray(app.handle());
            if start_in_tray {
                if let Some(win) = app.get_webview_window("tv") {
                    let _ = win.hide();
                }
            }
            gamepad::spawn_gamepad_listener(app.handle().clone());
            let state = app.state::<AppState>();
            covers::spawn_missing_covers_fetcher(
                app.handle().clone(),
                Arc::clone(&state.library),
                sgdb_key.clone(),
                false,
            );
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.set_fullscreen(false);
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_bootstrap_state,
            rescan_library,
            save_global_profile,
            save_steamgriddb_key,
            list_sgdb_artworks,
            apply_sgdb_artwork,
            save_game_tv_override,
            activate_tv_mode,
            restore_desktop_now,
            hide_to_tray,
            launch_installed_game,
            launch_playnite,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Vesper");

    app.run(|app_handle, event| {
        if let RunEvent::Exit = event {
            let state = app_handle.state::<AppState>();
            if state.tv_mode_active.load(Ordering::SeqCst) {
                let _ = restore_desktop_snapshot();
            }
        }
    });
}
