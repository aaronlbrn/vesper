//! Startup, shutdown and journal.

use crate::*;

/// Sleep or shutdown, see `gives_desk_back`.
#[tauri::command]
pub(crate) async fn power_action(action: String, app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        power_timer::cancel(&app);
        run_power(&app, &action)
    })
    .await
    .map_err(|e| format!("Erreur tâche interne : {e}"))?
}

fn power_function(action: &str) -> Result<fn() -> Result<(), String>, String> {
    match action {
        "sleep" => Ok(power::sleep),
        "shut_down" => Ok(power::shut_down),
        _ => Err("Action inconnue".to_string()),
    }
}

/// The PC sleeps and wakes up on the TV, as a console does. Turned off, it starts again at the desk.
/// The virtual screen of a stream is seen by nobody in the room: waking up on it would show nothing.
fn gives_desk_back(action: &str, in_stream: bool) -> bool {
    action != "sleep" || in_stream
}

fn run_power(app: &AppHandle, action: &str) -> Result<(), String> {
    let run = power_function(action)?;
    let state = app.state::<AppState>();
    let in_stream = state.stream_mode_active.load(Ordering::SeqCst);
    if state.tv_mode_active.load(Ordering::SeqCst) && gives_desk_back(action, in_stream) {
        restore_desktop_internal(app, false)?;
    }
    // Left alone, it would stay lit looking for the PC
    playstation::turn_off();
    run()
}

#[tauri::command(async)]
pub(crate) fn power_timer() -> Option<power_timer::PowerTimer> {
    power_timer::current()
}

/// `until`: "minutes" (with `minutes`), "game" or "downloads".
#[tauri::command(async)]
pub(crate) fn set_power_timer(
    action: String,
    until: String,
    minutes: Option<u32>,
    warning: power_timer::Warning,
    app: AppHandle,
) -> Result<(), String> {
    power_function(&action)?;
    let until = power_timer::Until::parse(&until, minutes)?;
    power_timer::set(&app, action, until, warning, run_power)
}

#[tauri::command(async)]
pub(crate) fn cancel_power_timer(app: AppHandle) {
    power_timer::cancel(&app);
}

#[tauri::command(async)]
pub(crate) fn open_logs() -> Result<(), String> {
    logs::reveal()
}

#[tauri::command]
pub(crate) fn sign_in_state() -> sign_in::SignIn {
    sign_in::state()
}

#[tauri::command(async)]
pub(crate) fn open_sign_in(step: sign_in::Step) -> Result<(), String> {
    sign_in::open(step)
}

#[tauri::command]
pub(crate) fn set_opens_at_once(enabled: bool) -> Result<(), String> {
    autostart::set_opens_at_once(enabled)
}

/// Errors seen by the interface, which has no journal of its own.
#[tauri::command(async)]
pub(crate) fn log_frontend_error(message: String) {
    logs::error(format!("Interface : {message}"));
}

#[tauri::command]
pub(crate) fn set_app_locale(locale: String) {
    official::set_language(&locale);
}

#[tauri::command(async)]
pub(crate) fn discord_set_screen(screen: String, state: State<'_, AppState>) {
    let tv_mode = state.tv_mode_active.load(Ordering::SeqCst);
    let handheld = state
        .persisted
        .lock()
        .map(|p| p.global_profile.handheld_mode)
        .unwrap_or(false);
    discord_rpc::set_screen(&screen, tv_mode, handheld);
}

#[tauri::command]
pub(crate) fn overlay_ready() -> Vec<overlay::OverlayNotification> {
    overlay::mark_ready_and_drain()
}

#[tauri::command(async)]
pub(crate) fn test_overlay_notification(app: AppHandle) {
    overlay::notify_overlay_now(
        &app,
        overlay::OverlayNotification::new("trophy", "Premier pas")
            .body("Succès rare · 3,4 % des joueurs l’ont (exemple)")
            .duration_ms(6000),
    );
}

#[tauri::command]
pub(crate) async fn quit_vesper(app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || quit_internal(&app))
        .await
        .map_err(|e| format!("Erreur tâche interne : {e}"))?
}

#[tauri::command(async)]
pub(crate) fn system_battery() -> handheld::SystemBattery {
    handheld::battery()
}

#[tauri::command]
pub(crate) async fn get_brightness() -> Result<handheld::BrightnessState, String> {
    tauri::async_runtime::spawn_blocking(handheld::get_brightness)
        .await
        .map_err(|e| format!("Erreur tâche interne : {e}"))
}

#[tauri::command]
pub(crate) async fn set_brightness(percent: u8) -> Result<handheld::BrightnessState, String> {
    tauri::async_runtime::spawn_blocking(move || handheld::set_brightness(percent))
        .await
        .map_err(|e| format!("Erreur tâche interne : {e}"))?
}

#[tauri::command(async)]
pub(crate) fn app_update_status() -> app_update::AppUpdateStatus {
    app_update::current_status()
}

#[tauri::command]
pub(crate) async fn check_app_update(app: AppHandle) -> Result<app_update::AppUpdateStatus, String> {
    app_update::check_and_download(&app, false).await
}

#[tauri::command]
pub(crate) async fn install_app_update(app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        if app.state::<AppState>().tv_mode_active.load(Ordering::SeqCst) {
            restore_desktop_internal(&app, false)?;
        }
        app_update::install_downloaded_and_restart(&app)
    })
    .await
    .map_err(|e| format!("Erreur tâche interne : {e}"))?
}

/// Looks for new games in the watched folders, without delaying the caller, and tells the interface.
pub(crate) fn spawn_watched_candidates_scan(app: &AppHandle) {
    /// Only the latest scan is reported: an older one may not know the games added since.
    static LATEST: AtomicU64 = AtomicU64::new(0);

    let scan = LATEST.fetch_add(1, Ordering::SeqCst) + 1;
    let app = app.clone();
    std::thread::spawn(move || {
        lower_thread_priority();
        let state = app.state::<AppState>();
        let folders = match state.persisted.lock() {
            Ok(persisted) => persisted.watched_folders.clone(),
            Err(_) => return,
        };
        let known_games = match state.library.lock() {
            Ok(library) => library.games.clone(),
            Err(_) => return,
        };
        let found = find_watched_candidates(&folders, &known_games);
        if LATEST.load(Ordering::SeqCst) == scan {
            let _ = app.emit("vesper://watched-candidates", found);
        }
    });
}

/// Disk and processor are given to everything else first.
pub(crate) fn lower_thread_priority() {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::Threading::{
            GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN,
        };
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN);
    }
}

#[tauri::command]
pub(crate) async fn get_bootstrap_state(app: AppHandle) -> Result<BootstrapPayload, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let mut persisted = state
            .persisted
            .lock()
            .map_err(|_| "State lock poisoned".to_string())?
            .clone();
        sync_autostart_fields(&mut persisted.global_profile);

        let hardware = probe_hardware();
        state.library_ready.wait();
        let library = state
            .library
            .lock()
            .map_err(|_| "Library lock poisoned".to_string())?
            .clone();
        spawn_watched_candidates_scan(&app);

        covers::spawn_artwork_refresh(
            app.clone(),
            Arc::clone(&state.library),
            persisted.global_profile.steamgriddb_api_key.clone(),
            false,
        );

        Ok(BootstrapPayload {
            library,
            hardware,
            tv_status: current_tv_status(&state, Vec::new()),
            hotkey_warning: hotkeys::warning(),
            pad_brand: gamepad::current_brand(),
            emulation_systems: emulation_systems(),
            settings_from_backup: SETTINGS_FROM_BACKUP.swap(false, Ordering::SeqCst),
            settings: persisted.redacted_for_frontend(),
        })
    })
    .await
    .map_err(|e| format!("Erreur tâche interne : {e}"))?
}

#[tauri::command]
pub(crate) async fn rescan_library(app: AppHandle) -> Result<BootstrapPayload, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let mut persisted = state
            .persisted
            .lock()
            .map_err(|_| "State lock poisoned".to_string())?
            .clone();
        sync_autostart_fields(&mut persisted.global_profile);

        let mut fresh_lib = scan_all_stores(
            &persisted.local_last_played,
            persisted.global_profile.custom_playnite_path.as_deref(),
            &persisted.manual_games,
            &persisted.hidden_game_ids,
            &persisted.emulation,
        );
        apply_custom_titles(&mut fresh_lib, &persisted.custom_titles);

        {
            let mut lib_guard = state
                .library
                .lock()
                .map_err(|_| "Library lock poisoned".to_string())?;
            *lib_guard = fresh_lib.clone();
        }

        let hardware = probe_hardware();
        spawn_watched_candidates_scan(&app);

        covers::spawn_artwork_refresh(
            app.clone(),
            Arc::clone(&state.library),
            persisted.global_profile.steamgriddb_api_key.clone(),
            true,
        );

        Ok(BootstrapPayload {
            library: fresh_lib,
            hardware,
            tv_status: current_tv_status(&state, Vec::new()),
            hotkey_warning: hotkeys::warning(),
            pad_brand: gamepad::current_brand(),
            emulation_systems: emulation_systems(),
            settings_from_backup: SETTINGS_FROM_BACKUP.swap(false, Ordering::SeqCst),
            settings: persisted.redacted_for_frontend(),
        })
    })
    .await
    .map_err(|e| format!("Erreur tâche interne : {e}"))?
}

/// Screens and sound outputs as they are now, e.g. after the TV was plugged in or turned on.
#[tauri::command]
pub(crate) async fn refresh_hardware() -> Result<HardwareSnapshot, String> {
    tauri::async_runtime::spawn_blocking(probe_hardware)
        .await
        .map_err(|e| format!("Erreur tâche interne : {e}"))
}

#[tauri::command]
pub(crate) async fn hide_to_tray(app: AppHandle) -> Result<(), String> {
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

/// Looks for the installed games without delaying the window; `get_bootstrap_state` waits for the result.
pub(crate) fn spawn_first_scan(app: AppHandle, sgdb_key: Option<String>) {
    /// The interface must never wait forever, even if a store could not be read
    struct Ready(Arc<OnceLock<()>>);
    impl Drop for Ready {
        fn drop(&mut self) {
            let _ = self.0.set(());
        }
    }

    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        let ready = Ready(Arc::clone(&state.library_ready));
        let Ok(persisted) = state.persisted.lock().map(|p| p.clone()) else {
            return;
        };
        let mut found = scan_all_stores(
            &persisted.local_last_played,
            persisted.global_profile.custom_playnite_path.as_deref(),
            &persisted.manual_games,
            &persisted.hidden_game_ids,
            &persisted.emulation,
        );
        apply_custom_titles(&mut found, &persisted.custom_titles);
        if let Ok(mut library) = state.library.lock() {
            *library = found;
        }
        drop(ready);
        covers::spawn_artwork_refresh(app.clone(), Arc::clone(&state.library), sgdb_key, false);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_turning_the_pc_off_gives_the_desk_back() {
        assert!(!gives_desk_back("sleep", false), "the PC wakes up on the TV, as a console does");
        assert!(gives_desk_back("shut_down", false));
        assert!(gives_desk_back("sleep", true), "nobody sees a virtual screen");
    }
}
