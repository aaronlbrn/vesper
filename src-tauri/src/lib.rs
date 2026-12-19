pub mod autostart;
pub mod covers;
pub mod gamepad;
pub mod hardware;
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
    TvModeStatus, WatchTarget, WatchdogState,
};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WindowEvent};

pub struct AppState {
    pub persisted: Mutex<PersistedState>,
    pub library: Arc<Mutex<LibraryPayload>>,
    pub tv_mode_active: AtomicBool,
    pub transition_in_progress: AtomicBool,
    pub active_game_title: Mutex<Option<String>>,
    pub watchdog: Arc<WatchdogState>,
}

#[derive(Debug, Serialize)]
pub struct BootstrapPayload {
    pub library: LibraryPayload,
    pub hardware: HardwareSnapshot,
    pub settings: PersistedState,
    pub tv_status: TvModeStatus,
}

#[derive(Debug, Clone, Serialize)]
pub struct TvBusyEvent {
    pub busy: bool,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct TvErrorEvent {
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaunchTvAction {
    KeepDesktop,
    KeepCurrentTv,
    ApplyGameOverride,
}

/// Pure decision rule for TV switching when launching a game.
/// Per-game overrides only apply when TV mode is already active.
pub fn decide_launch_tv_action(tv_mode_active: bool, has_override: bool) -> LaunchTvAction {
    if !tv_mode_active {
        LaunchTvAction::KeepDesktop
    } else if has_override {
        LaunchTvAction::ApplyGameOverride
    } else {
        LaunchTvAction::KeepCurrentTv
    }
}

/// Decides whether a second launch should surface/focus the existing window.
pub fn should_focus_on_second_instance(args: &[String]) -> bool {
    !args.iter().any(|a| a == "--tray")
}

struct TransitionGuard<'a> {
    flag: &'a AtomicBool,
    app: AppHandle,
}

impl<'a> TransitionGuard<'a> {
    fn try_acquire(flag: &'a AtomicBool, app: &AppHandle, message: &str) -> Result<Self, String> {
        if flag
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Err("Un changement d’écran est déjà en cours…".to_string());
        }
        let _ = app.emit(
            "vesper://tv-busy",
            TvBusyEvent {
                busy: true,
                message: message.to_string(),
            },
        );
        Ok(Self {
            flag,
            app: app.clone(),
        })
    }
}

impl Drop for TransitionGuard<'_> {
    fn drop(&mut self) {
        self.flag.store(false, Ordering::SeqCst);
        let _ = self.app.emit(
            "vesper://tv-busy",
            TvBusyEvent {
                busy: false,
                message: String::new(),
            },
        );
    }
}

fn current_tv_status(state: &AppState, notes: Vec<String>) -> TvModeStatus {
    let active = state.tv_mode_active.load(Ordering::SeqCst);
    let pending = !active && has_pending_recovery_snapshot();
    let active_game_title = state
        .active_game_title
        .lock()
        .ok()
        .and_then(|g| g.clone());
    TvModeStatus {
        tv_mode_active: active,
        pending_crash_recovery: pending,
        active_game_title,
        last_actions: notes,
    }
}

pub(crate) fn clear_active_game_title(app: &AppHandle) {
    let state = app.state::<AppState>();
    if let Ok(mut guard) = state.active_game_title.lock() {
        *guard = None;
    };
}

fn emit_tv_error(app: &AppHandle, message: &str) {
    let _ = app.emit(
        "vesper://tv-error",
        TvErrorEvent {
            message: message.to_string(),
        },
    );
}

/// Shared TV activation routine used by UI button, System Tray menu, and Background Guide/PS button wake.
pub fn activate_tv_mode_internal(app: &AppHandle) -> Result<TvModeStatus, String> {
    let state = app.state::<AppState>();
    let _guard =
        TransitionGuard::try_acquire(&state.transition_in_progress, app, "Passage sur la Télé…")?;

    let profile = {
        let guard = state
            .persisted
            .lock()
            .map_err(|_| "State lock poisoned".to_string())?;
        guard.global_profile.clone()
    };

    let notes = match enter_tv_mode(&profile, None) {
        Ok(n) => n,
        Err(err) => {
            let status = current_tv_status(&state, Vec::new());
            let _ = app.emit("vesper://tv-state", status);
            emit_tv_error(app, &err);
            return Err(err);
        }
    };

    state.tv_mode_active.store(true, Ordering::SeqCst);

    if let Some(win) = app.get_webview_window("tv") {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_position(tauri::Position::Physical(tauri::PhysicalPosition::new(0, 0)));
        let _ = win.set_fullscreen(true);
        let _ = win.set_focus();
    }

    let status = current_tv_status(&state, notes);
    let _ = app.emit("vesper://tv-state", status.clone());
    Ok(status)
}

/// Shared Desktop restore routine used by UI, System Tray menu, close handler, watchdog, and clean exit.
pub fn restore_desktop_internal(
    app: &AppHandle,
    hide_to_tray: bool,
) -> Result<TvModeStatus, String> {
    let state = app.state::<AppState>();
    let _guard =
        TransitionGuard::try_acquire(&state.transition_in_progress, app, "Retour au Bureau…")?;

    state.watchdog.cancel();
    clear_active_game_title(app);

    let notes = match restore_desktop_snapshot() {
        Ok(n) => n,
        Err(err) => {
            if let Some(win) = app.get_webview_window("tv") {
                let _ = win.show();
                let _ = win.unminimize();
                let _ = win.set_focus();
            }
            let status = current_tv_status(&state, Vec::new());
            let _ = app.emit("vesper://tv-state", status);
            emit_tv_error(app, &err);
            return Err(err);
        }
    };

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

/// Re-applies the global TV profile and refocuses Vesper after a game closes in TV mode.
pub fn return_to_tv_home_internal(app: &AppHandle, game_title: &str) -> Result<TvModeStatus, String> {
    let state = app.state::<AppState>();
    clear_active_game_title(app);

    if !state.tv_mode_active.load(Ordering::SeqCst) {
        let status = current_tv_status(&state, Vec::new());
        let _ = app.emit("vesper://tv-state", status.clone());
        return Ok(status);
    }

    let _guard = TransitionGuard::try_acquire(
        &state.transition_in_progress,
        app,
        "Retour à l’accueil Télé…",
    )?;

    let global_profile = {
        let guard = state
            .persisted
            .lock()
            .map_err(|_| "State lock poisoned".to_string())?;
        guard.global_profile.clone()
    };

    let result = enter_tv_mode(&global_profile, None);

    if let Some(win) = app.get_webview_window("tv") {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
    }

    match result {
        Ok(mut notes) => {
            notes.insert(0, format!("{game_title} fermé — retour à l’accueil Télé"));
            let status = current_tv_status(&state, notes);
            let _ = app.emit("vesper://tv-state", status.clone());
            Ok(status)
        }
        Err(err) => {
            let status = current_tv_status(&state, Vec::new());
            let _ = app.emit("vesper://tv-state", status);
            emit_tv_error(app, &err);
            Err(err)
        }
    }
}

#[tauri::command]
async fn get_bootstrap_state(app: AppHandle) -> Result<BootstrapPayload, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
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
            app.clone(),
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
    })
    .await
    .map_err(|e| format!("Erreur tâche interne : {e}"))?
}

#[tauri::command]
async fn rescan_library(app: AppHandle) -> Result<BootstrapPayload, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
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

        let hardware = probe_hardware();

        covers::spawn_missing_covers_fetcher(
            app.clone(),
            Arc::clone(&state.library),
            persisted.global_profile.steamgriddb_api_key.clone(),
            false,
        );

        Ok(BootstrapPayload {
            library: fresh_lib,
            hardware,
            tv_status: current_tv_status(&state, Vec::new()),
            settings: persisted,
        })
    })
    .await
    .map_err(|e| format!("Erreur tâche interne : {e}"))?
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
async fn list_sgdb_artworks(game_id: String, app: AppHandle) -> Result<SgdbChoicesPayload, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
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
    })
    .await
    .map_err(|e| format!("Erreur tâche interne : {e}"))?
}

#[tauri::command]
async fn apply_sgdb_artwork(
    game_id: String,
    kind: String,
    url: String,
    app: AppHandle,
) -> Result<CoverReadyEvent, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let ev = apply_chosen_artwork(&game_id, &kind, &url)?;
        let state = app.state::<AppState>();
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
    })
    .await
    .map_err(|e| format!("Erreur tâche interne : {e}"))?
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
async fn activate_tv_mode(app: AppHandle) -> Result<TvModeStatus, String> {
    tauri::async_runtime::spawn_blocking(move || activate_tv_mode_internal(&app))
        .await
        .map_err(|e| format!("Erreur tâche interne : {e}"))?
}

#[tauri::command]
async fn restore_desktop_now(app: AppHandle) -> Result<TvModeStatus, String> {
    tauri::async_runtime::spawn_blocking(move || restore_desktop_internal(&app, false))
        .await
        .map_err(|e| format!("Erreur tâche interne : {e}"))?
}

#[tauri::command]
async fn hide_to_tray(app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        if state.tv_mode_active.load(Ordering::SeqCst) {
            restore_desktop_internal(&app, true)?;
        } else if !state.transition_in_progress.load(Ordering::SeqCst) {
            if let Some(win) = app.get_webview_window("tv") {
                let _ = win.set_fullscreen(false);
                let _ = win.hide();
            }
        }
        Ok(())
    })
    .await
    .map_err(|e| format!("Erreur tâche interne : {e}"))?
}

#[tauri::command]
async fn launch_installed_game(game_id: String, app: AppHandle) -> Result<LibraryPayload, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();

        let (target, install_dir, title) = {
            let lib = state
                .library
                .lock()
                .map_err(|_| "Library lock poisoned".to_string())?;
            let g = lib
                .games
                .iter()
                .find(|g| g.id == game_id)
                .ok_or_else(|| format!("Jeu introuvable dans la bibliothèque : {game_id}"))?;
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

        let tv_active = state.tv_mode_active.load(Ordering::SeqCst);
        let action = decide_launch_tv_action(tv_active, game_override.is_some());

        if action == LaunchTvAction::ApplyGameOverride {
            let _guard = TransitionGuard::try_acquire(
                &state.transition_in_progress,
                &app,
                "Application du profil Télé du jeu…",
            )?;
            if let Err(err) = enter_tv_mode(&global_profile, game_override.as_ref()) {
                emit_tv_error(&app, &err);
                return Err(err);
            }
        }

        if let Err(launch_err) = launch_game_target(&target) {
            if action == LaunchTvAction::ApplyGameOverride {
                let _ = enter_tv_mode(&global_profile, None);
                if let Some(win) = app.get_webview_window("tv") {
                    let _ = win.show();
                    let _ = win.unminimize();
                    let _ = win.set_focus();
                }
            }
            return Err(launch_err);
        }

        if state.tv_mode_active.load(Ordering::SeqCst) {
            if let Ok(mut guard) = state.active_game_title.lock() {
                *guard = Some(title.clone());
            }
            spawn_game_watchdog(
                app.clone(),
                WatchTarget::Folder(install_dir),
                title,
                global_profile,
                Arc::clone(&state.watchdog),
            );
            let _ = app.emit("vesper://tv-state", current_tv_status(&state, Vec::new()));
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
    })
    .await
    .map_err(|e| format!("Erreur tâche interne : {e}"))?
}

#[tauri::command]
async fn launch_playnite(app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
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

        launch_game_target(&LaunchTarget::Executable {
            path: exe,
            args: Vec::new(),
            working_dir: None,
        })?;

        if state.tv_mode_active.load(Ordering::SeqCst) {
            if let Ok(mut guard) = state.active_game_title.lock() {
                *guard = Some("Playnite Fullscreen".to_string());
            }
            spawn_game_watchdog(
                app.clone(),
                WatchTarget::Folder(parent_dir),
                "Playnite Fullscreen".to_string(),
                global_profile,
                Arc::clone(&state.watchdog),
            );
            let _ = app.emit("vesper://tv-state", current_tv_status(&state, Vec::new()));
        }

        Ok(())
    })
    .await
    .map_err(|e| format!("Erreur tâche interne : {e}"))?
}

pub fn run() {
    let start_in_tray = std::env::args().any(|a| a == "--tray");
    let mut persisted = load_state();
    persisted.global_profile.start_with_windows = autostart::is_autostart_enabled();

    let initial_library = scan_all_stores(
        &persisted.local_last_played,
        persisted.global_profile.custom_playnite_path.as_deref(),
    );
    let sgdb_key = persisted.global_profile.steamgriddb_api_key.clone();

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if should_focus_on_second_instance(&args) {
                if let Some(win) = app.get_webview_window("tv") {
                    let _ = win.show();
                    let _ = win.unminimize();
                    let _ = win.set_focus();
                }
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState {
            persisted: Mutex::new(persisted),
            library: Arc::new(Mutex::new(initial_library)),
            tv_mode_active: AtomicBool::new(false),
            transition_in_progress: AtomicBool::new(false),
            active_game_title: Mutex::new(None),
            watchdog: Arc::new(WatchdogState::new()),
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
                let app_handle = window.app_handle().clone();
                let state = app_handle.state::<AppState>();
                if state.tv_mode_active.load(Ordering::SeqCst) {
                    tauri::async_runtime::spawn_blocking(move || {
                        let _ = restore_desktop_internal(&app_handle, true);
                    });
                } else if !state.transition_in_progress.load(Ordering::SeqCst) {
                    let _ = window.set_fullscreen(false);
                    let _ = window.hide();
                }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launch_tv_action_only_applies_override_when_tv_is_already_active() {
        assert_eq!(decide_launch_tv_action(false, false), LaunchTvAction::KeepDesktop);
        assert_eq!(decide_launch_tv_action(false, true), LaunchTvAction::KeepDesktop);
        assert_eq!(decide_launch_tv_action(true, false), LaunchTvAction::KeepCurrentTv);
        assert_eq!(
            decide_launch_tv_action(true, true),
            LaunchTvAction::ApplyGameOverride
        );
    }

    #[test]
    fn second_instance_respects_tray_flag() {
        assert!(should_focus_on_second_instance(&["vesper.exe".to_string()]));
        assert!(!should_focus_on_second_instance(&[
            "vesper.exe".to_string(),
            "--tray".to_string()
        ]));
    }
}
