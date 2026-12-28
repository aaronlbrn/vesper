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
    .map_err(crate::lang::technical)?
}

fn power_function(action: &str) -> Result<fn() -> Result<(), String>, String> {
    match action {
        "sleep" => Ok(power::sleep),
        "shut_down" => Ok(power::shut_down),
        "restart" => Ok(power::restart),
        _ => Err(crate::lang::technical("Action inconnue")),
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

/// `until`: "minutes" or "night_light" (with `minutes`), "game" or "downloads".
#[tauri::command(async)]
pub(crate) fn set_power_timer(
    action: String,
    until: String,
    minutes: Option<u32>,
    warning: power_timer::Warning,
    app: AppHandle,
) -> Result<(), String> {
    if until == "night_light" {
        pro::require_pro()?;
    }
    power_function(&action)?;
    let until = power_timer::Until::parse(&until, minutes)?;
    power_timer::set(&app, action, until, warning, run_power)
}

/// Nobody for an hour. False when something is going on: the interface asks again later.
#[tauri::command(async)]
pub(crate) fn start_idle_sleep(app: AppHandle) -> Result<bool, String> {
    power_timer::start_idle(&app, run_power)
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
pub(crate) fn pro_status() -> pro::ProStatus {
    pro::status()
}

#[tauri::command(async)]
pub(crate) fn pro_activate(key: String) -> Result<pro::ProStatus, String> {
    pro::activate(&key)
}

#[tauri::command(async)]
pub(crate) fn pro_deactivate() -> Result<(), String> {
    pro::deactivate()
}

/// The report of a problem, for the user to read and send.
#[tauri::command]
pub(crate) async fn problem_report(app: AppHandle) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || report::write(&app.state::<AppState>()))
        .await
        .map_err(crate::lang::technical)
}

#[tauri::command(async)]
pub(crate) fn open_report_page() -> Result<(), String> {
    report::open_page()
}

/// Answers once nothing hides Vesper any more: its launch screen would play unseen.
#[tauri::command]
pub(crate) async fn until_uncovered() {
    let _ = tauri::async_runtime::spawn_blocking(|| {
        while crate::update_screen::is_shown() {
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
    })
    .await;
}

/// Off the main thread: Windows may look for the account on a network.
#[tauri::command(async)]
pub(crate) fn sign_in_state() -> sign_in::SignIn {
    sign_in::state()
}

#[tauri::command(async)]
pub(crate) fn open_sign_in(step: sign_in::Step) -> Result<(), String> {
    sign_in::open(step)
}

/// Off the main thread: Windows waits for an answer.
#[tauri::command(async)]
pub(crate) fn set_asks_on_waking(enabled: bool) -> Result<(), String> {
    sign_in::set_asks_on_waking(enabled)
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
pub(crate) fn set_app_locale(app: AppHandle, locale: String) {
    official::set_language(&locale);
    let language = official::current_language();
    let state = app.state::<AppState>();
    let Ok(mut persisted) = state.persisted.lock() else {
        return;
    };
    if persisted.language == language {
        return;
    }
    persisted.language = language.to_string();
    if let Err(err) = save_state(&persisted) {
        logs::error(format!("Langue non enregistrée : {err}"));
    }
    drop(persisted);
    tray::relabel(&app);
}

#[tauri::command]
pub(crate) fn discord_set_screen(screen: String) {
    discord_rpc::set_screen(&screen);
}

#[tauri::command]
pub(crate) fn overlay_ready() -> Vec<overlay::OverlayNotification> {
    overlay::mark_ready_and_drain()
}

#[tauri::command(async)]
pub(crate) fn test_overlay_notification(app: AppHandle) {
    overlay::notify_overlay_now(
        &app,
        overlay::OverlayNotification::new("trophy", tr!("Premier pas"))
            .body(tr!("Succès rare · 3,4 % des joueurs l’ont (exemple)"))
            .duration_ms(6000),
    );
}

#[tauri::command]
pub(crate) async fn quit_vesper(app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || quit_internal(&app))
        .await
        .map_err(crate::lang::technical)?
}

#[tauri::command(async)]
pub(crate) fn system_battery() -> handheld::SystemBattery {
    handheld::battery()
}

#[tauri::command]
pub(crate) async fn get_brightness() -> Result<handheld::BrightnessState, String> {
    tauri::async_runtime::spawn_blocking(handheld::get_brightness)
        .await
        .map_err(crate::lang::technical)
}

#[tauri::command]
pub(crate) async fn set_brightness(percent: u8) -> Result<handheld::BrightnessState, String> {
    tauri::async_runtime::spawn_blocking(move || handheld::set_brightness(percent))
        .await
        .map_err(crate::lang::technical)?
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
        let state = app.state::<AppState>();
        let on_tv = state.tv_mode_active.load(Ordering::SeqCst);
        let streaming = state.stream_mode_active.load(Ordering::SeqCst);
        // The TV stays on: the new Vesper takes it back as it is
        let reopen = if streaming { "--stream" } else if on_tv { "--tv" } else { "--foreground" };
        if app_update::install_behind_screen(vec![reopen.to_string()], crate::area_of_vesper(&app)) {
            crate::leave_for_update();
        }
        if on_tv {
            restore_desktop_internal(&app, false)?;
        }
        app_update::install_downloaded_and_restart(&app)
    })
    .await
    .map_err(crate::lang::technical)?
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
        // Read before the games: asking again for nothing is harmless, missing the new ones is not
        let library_is_last = state.library_scanned.get().is_none();
        let library = state
            .library
            .lock()
            .map_err(|_| "Library lock poisoned".to_string())?
            .clone();
        if !library_is_last {
            spawn_watched_candidates_scan(&app);
            covers::spawn_artwork_refresh(
                app.clone(),
                Arc::clone(&state.library),
                persisted.global_profile.steamgriddb_api_key.clone(),
                false,
            );
        }

        Ok(BootstrapPayload {
            library,
            library_is_last,
            hardware,
            tv_status: current_tv_status(&state, Vec::new()),
            hotkey_warning: hotkeys::warning(),
            pad_brand: gamepad::current_brand(),
            emulation_systems: emulation_systems(),
            settings_from_backup: SETTINGS_FROM_BACKUP.swap(false, Ordering::SeqCst),
            pro: pro::status(),
            settings: persisted.redacted_for_frontend(),
        })
    })
    .await
    .map_err(crate::lang::technical)?
}

/// The games really installed today, once the search started with Vesper is over.
#[tauri::command]
pub(crate) async fn scanned_library(app: AppHandle) -> Result<LibraryPayload, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        state.library_scanned.wait();
        spawn_watched_candidates_scan(&app);
        let library = state.library.lock().map_err(|_| "Library lock poisoned".to_string())?;
        Ok(library.clone())
    })
    .await
    .map_err(crate::lang::technical)?
}

/// What changes the games found, apart from the disk itself.
fn scan_depends_on(settings: &PersistedState) -> impl PartialEq + '_ {
    (
        &settings.manual_games,
        &settings.hidden_game_ids,
        &settings.emulation,
        &settings.watched_folders,
        &settings.local_last_played,
        &settings.global_profile.custom_playnite_path,
    )
}

/// Looks for the games and puts them in place of those known so far. The home screen is in use meanwhile:
/// a game just hidden or added must not come back as it was, so the search starts again.
pub(crate) fn renew_library(state: &AppState) -> Result<LibraryPayload, String> {
    let settings = || state.persisted.lock().map_err(|_| "State lock poisoned".to_string());
    let mut persisted = settings()?.clone();
    loop {
        let mut found = scan_all_stores(
            &persisted.local_last_played,
            persisted.global_profile.custom_playnite_path.as_deref(),
            &persisted.manual_games,
            &persisted.hidden_game_ids,
            &persisted.emulation,
            &persisted.watched_folders,
        );
        let now = settings()?;
        if scan_depends_on(&now) != scan_depends_on(&persisted) {
            persisted = now.clone();
            continue;
        }
        stores::arrivals::note(&mut found);
        let mut named = found.clone();
        apply_custom_titles(&mut named, &now.custom_titles);
        *state.library.lock().map_err(|_| "Library lock poisoned".to_string())? = named.clone();
        drop(now);
        stores::last::save(&found);
        return Ok(named);
    }
}

/// The same search, quietly: a game may have been installed or removed outside Vesper.
/// Asked every half minute. Pictures and watched folders are only looked at again when the games have changed,
/// or every ten minutes.
#[tauri::command]
pub(crate) async fn look_for_games(app: AppHandle) -> Result<LibraryPayload, String> {
    static LAST_FULL: Mutex<Option<Instant>> = Mutex::new(None);
    const FULL_EVERY: Duration = Duration::from_secs(10 * 60);

    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let ids = |library: &LibraryPayload| library.games.iter().map(|g| g.id.clone()).collect::<std::collections::HashSet<_>>();
        let before = ids(&*state.library.lock().map_err(|_| "Library lock poisoned".to_string())?);
        let library = renew_library(&state)?;
        let mut last_full = LAST_FULL.lock().unwrap_or_else(|e| e.into_inner());
        if ids(&library) == before && last_full.is_some_and(|at| at.elapsed() < FULL_EVERY) {
            return Ok(library);
        }
        *last_full = Some(Instant::now());
        drop(last_full);
        spawn_watched_candidates_scan(&app);
        let key = state
            .persisted
            .lock()
            .map_err(|_| "State lock poisoned".to_string())?
            .global_profile
            .steamgriddb_api_key
            .clone();
        covers::spawn_artwork_refresh(app.clone(), Arc::clone(&state.library), key, false);
        Ok(library)
    })
    .await
    .map_err(crate::lang::technical)?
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

        let library = renew_library(&state)?;
        let hardware = probe_hardware();
        spawn_watched_candidates_scan(&app);

        covers::spawn_artwork_refresh(
            app.clone(),
            Arc::clone(&state.library),
            persisted.global_profile.steamgriddb_api_key.clone(),
            true,
        );

        Ok(BootstrapPayload {
            library,
            library_is_last: false,
            hardware,
            tv_status: current_tv_status(&state, Vec::new()),
            hotkey_warning: hotkeys::warning(),
            pad_brand: gamepad::current_brand(),
            emulation_systems: emulation_systems(),
            settings_from_backup: SETTINGS_FROM_BACKUP.swap(false, Ordering::SeqCst),
            pro: pro::status(),
            settings: persisted.redacted_for_frontend(),
        })
    })
    .await
    .map_err(crate::lang::technical)?
}

/// Screens and sound outputs as they are now, e.g. after the TV was plugged in or turned on.
#[tauri::command]
pub(crate) async fn refresh_hardware() -> Result<HardwareSnapshot, String> {
    tauri::async_runtime::spawn_blocking(probe_hardware)
        .await
        .map_err(crate::lang::technical)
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
    .map_err(crate::lang::technical)?
}

/// Gives the games of last time at once, then looks for the installed ones without delaying the window.
pub(crate) fn spawn_first_scan(app: AppHandle, sgdb_key: Option<String>) {
    /// The interface must never wait forever, even if a store could not be read
    struct Done(Arc<OnceLock<()>>);
    impl Drop for Done {
        fn drop(&mut self) {
            let _ = self.0.set(());
        }
    }

    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        let ready = Done(Arc::clone(&state.library_ready));
        let scanned = Done(Arc::clone(&state.library_scanned));
        let Ok(persisted) = state.persisted.lock().map(|p| p.clone()) else {
            return;
        };
        let last = stores::last::load(&persisted);
        // The very first time, the assistant has its questions to ask meanwhile
        let may_show = last.is_some() || !persisted.global_profile.setup_completed;
        if let (Some(last), Ok(mut library)) = (last, state.library.lock()) {
            *library = last;
        }
        if may_show {
            let _ = state.library_ready.set(());
        }
        if let Err(err) = renew_library(&state) {
            logs::error(format!("Recherche des jeux interrompue : {err}"));
        }
        drop((scanned, ready));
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
        assert!(gives_desk_back("restart", false));
        assert!(gives_desk_back("sleep", true), "nobody sees a virtual screen");
    }
}
