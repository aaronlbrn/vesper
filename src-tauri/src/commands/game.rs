//! Starting a game, coming back to it, closing it.

use crate::*;

/// Refresh rate the running game has lowered the TV to, if it did.
#[tauri::command]
pub(crate) fn game_screen_rate(state: State<'_, AppState>) -> Option<u32> {
    state.watchdog.lowered_hz()
}

/// Currently active game (TV watchdog, Desktop Vesper launch, or external fullscreen game):
/// `(title, watch_target, main_window_handle)`.
pub(crate) fn active_game_info(state: &AppState) -> Option<(String, WatchTarget, isize)> {
    if let Some(target) = state.watchdog.running_target() {
        let hwnd = match running_game::window(&target) {
            0 => Some(state.game_window.load(Ordering::SeqCst))
                .filter(|w| foreground::exists(*w))
                .unwrap_or(0),
            found => found,
        };
        if hwnd != 0 {
            if let Some(title) = state.active_game_title.lock().ok().and_then(|t| t.clone()) {
                return Some((title, target, hwnd));
            }
        }
    }

    if let Some((title, target)) = play::current_game() {
        let hwnd = match running_game::window(&target) {
            0 => Some(state.game_window.load(Ordering::SeqCst))
                .filter(|w| foreground::exists(*w))
                .unwrap_or(0),
            found => found,
        };
        if hwnd != 0 || !switcher::find_game_pids(&target).is_empty() {
            return Some((title, target, hwnd));
        }
    }

    if let Some(ext) = state.external_game.lock().ok().and_then(|g| g.clone()) {
        if !switcher::find_game_pids(&ext.target).is_empty() {
            let hwnd = match running_game::window(&ext.target) {
                0 if foreground::exists(ext.hwnd) => ext.hwnd,
                found => found,
            };
            if hwnd != 0 {
                return Some((ext.title, ext.target, hwnd));
            }
        } else if let Ok(mut guard) = state.external_game.lock() {
            *guard = None;
        }
    }

    // The last media app was closed: the one opened before it may still be there
    commands::media_apps::open_media(state).pop()
}

/// Window of the running game, 0 when there is none to go back to.
pub(crate) fn running_game_window(state: &AppState) -> isize {
    active_game_info(state).map_or(0, |(_, _, hwnd)| hwnd)
}

pub(crate) fn bring_game_back(app: &AppHandle) -> bool {
    let window = running_game_window(&app.state::<AppState>());
    if !foreground::exists(window) {
        return false;
    }
    pointer::resume_media(app);
    over_game::stop();
    over_game::unpin_on_top(app);
    if let Some(hwnd) = app.get_webview_window("tv").and_then(|w| w.hwnd().ok()) {
        running_game::put_behind(hwnd.0 as isize, window);
    }
    if !foreground::bring_back(window) {
        return false;
    }
    // Behind a game that fills the screen, Vesper stays ready: no coming back from the taskbar
    if !running_game::covers_screen(window) {
        if let Some(win) = app.get_webview_window("tv") {
            let _ = win.minimize();
        }
    }
    true
}

/// The menu is drawn without its background, or has it back.
#[tauri::command]
pub(crate) fn over_game_state(shown: bool, app: AppHandle) {
    if shown {
        over_game::interface_is_ready();
    } else {
        over_game::stop();
        over_game::unpin_on_top(&app);
        over_game::promote_desktop_overlay(&app);
    }
}

/// Closes the floating quick menu opened on the desktop and restores the previous window and focus.
#[tauri::command]
pub(crate) fn dismiss_desktop_overlay(app: AppHandle) -> bool {
    over_game::stop();
    over_game::dismiss_desktop_overlay(&app)
}

/// Title of the game that `resume_game` / `close_game` can act on.
#[tauri::command]
pub(crate) fn resumable_game(state: State<'_, AppState>) -> Option<String> {
    active_game_info(&state).map(|(title, _, _)| title)
}

/// The interface also stops behind a game, see `rest.rs`: it cannot tell by itself that the PC slept.
#[tauri::command]
pub(crate) fn pc_has_slept() -> bool {
    tv_watch::has_slept()
}

#[tauri::command]
pub(crate) fn resume_game(app: AppHandle) -> Result<(), String> {
    if bring_game_back(&app) {
        Ok(())
    } else {
        Err(tr!("Impossible de revenir au jeu : il a peut-être été fermé."))
    }
}

/// The launch screen was left: the game goes on starting, without coming in front by itself.
#[tauri::command]
pub(crate) fn leave_launch(app: AppHandle) {
    // A launcher hidden by the launch screen may have the focus
    if launch::cancel() {
        bring_vesper_to_front(&app);
    }
}

/// Shows the game or the launcher that waits for an answer. True when the buttons of the mouse are already told.
#[tauri::command(async)]
pub(crate) fn show_launcher(app: AppHandle, state: State<'_, AppState>) -> Result<bool, String> {
    let target = state.launch_target.lock().ok().and_then(|t| t.clone());
    if target.as_ref().is_some_and(pointer::is_stream) && bring_game_back(&app) {
        return pointer::drive_stream(&app).map(|_| true);
    }
    if launch::show_what_waits(target) {
        // Refused when it is the game itself
        let _ = pointer::set_active(&app, true);
        Ok(false)
    } else {
        Err(tr!("Aucune fenêtre à afficher pour le moment."))
    }
}

fn game_of(game_id: &str, state: &AppState) -> Result<stores::DetectedGame, String> {
    let lib = state.library.lock().map_err(|_| "Library lock poisoned".to_string())?;
    lib.games.iter().find(|g| g.id == game_id).cloned().ok_or_else(|| tr!("Jeu introuvable."))
}

fn launch_of(game_id: &str, state: &AppState) -> Result<game_launch::GameLaunch, String> {
    let persisted = state.persisted.lock().map_err(|_| "State lock poisoned".to_string())?;
    Ok(persisted.game_launch.get(game_id).cloned().unwrap_or_default())
}

fn launch_info(game_id: &str, state: &AppState) -> Result<game_launch::GameLaunchInfo, String> {
    Ok(game_launch::GameLaunchInfo {
        launch: launch_of(game_id, state)?,
        takes_arguments: game_launch::takes_arguments(&game_of(game_id, state)?),
    })
}

fn change_launch(
    game_id: &str,
    state: &AppState,
    change: impl FnOnce(&mut game_launch::GameLaunch),
) -> Result<game_launch::GameLaunchInfo, String> {
    {
        let mut persisted = state.persisted.lock().map_err(|_| "State lock poisoned".to_string())?;
        change(persisted.game_launch.entry(game_id.to_string()).or_default());
        persisted.game_launch.retain(|_, launch| !launch.is_empty());
        save_state(&persisted)?;
    }
    launch_info(game_id, state)
}

#[tauri::command(async)]
pub(crate) fn game_launch(game_id: String, state: State<'_, AppState>) -> Result<game_launch::GameLaunchInfo, String> {
    launch_info(&game_id, &state)
}

#[tauri::command(async)]
pub(crate) fn set_game_arguments(
    game_id: String,
    arguments: String,
    state: State<'_, AppState>,
) -> Result<game_launch::GameLaunchInfo, String> {
    let arguments: String = arguments.trim().chars().take(1000).collect();
    if !arguments.is_empty() {
        pro::require_pro()?;
    }
    change_launch(&game_id, &state, |launch| launch.arguments = arguments)
}

/// Only the window of Windows chooses what runs: the interface never gives a path. `None` when it is closed.
#[tauri::command]
pub(crate) async fn pick_game_program(
    game_id: String,
    after: bool,
    app: AppHandle,
) -> Result<Option<game_launch::GameLaunchInfo>, String> {
    pro::require_pro()?;
    tauri::async_runtime::spawn_blocking(move || {
        let _ptr_guard = crate::pointer::DialogPointerGuard::enter(&app);
        let picked = app
            .dialog()
            .file()
            .set_title(if after { tr!("Programme à ouvrir après le jeu") } else { tr!("Programme à ouvrir avant le jeu") })
            .add_filter(tr!("Programmes et scripts"), &["exe", "bat", "cmd"])
            .blocking_pick_file();
        let Some(file) = picked else {
            return Ok(None);
        };
        let path = file.into_path().map_err(|_| crate::lang::technical("Chemin de fichier non valide."))?;
        if !game_launch::is_program(&path) {
            return Err(tr!("Choisissez un programme (.exe) ou un script (.bat, .cmd)."));
        }
        let path = path.to_string_lossy().into_owned();
        change_launch(&game_id, &app.state::<AppState>(), |launch| {
            *if after { &mut launch.after } else { &mut launch.before } = path;
        })
        .map(Some)
    })
    .await
    .map_err(crate::lang::technical)?
}

#[tauri::command(async)]
pub(crate) fn clear_game_program(
    game_id: String,
    after: bool,
    state: State<'_, AppState>,
) -> Result<game_launch::GameLaunchInfo, String> {
    change_launch(&game_id, &state, |launch| {
        if after { &mut launch.after } else { &mut launch.before }.clear();
    })
}

fn direct_launch(game_id: &str, state: &AppState) -> Result<Option<(String, stores::ExecutableLaunch)>, String> {
    let game = game_of(game_id, state)?;
    let (title, target) = (game.title.clone(), game_launch::target_of(&game, Some(&launch_of(game_id, state)?)));
    match target {
        stores::LaunchTarget::Executable { path, args, working_dir } => {
            stores::resolve_executable(&path, &args, working_dir.as_deref()).map(|launch| Some((title, launch)))
        }
        // Its store starts it, and answers to Windows
        stores::LaunchTarget::ProtocolUri { .. } => Ok(None),
    }
}

/// Will Windows ask for permission before this game, and was it given once for all?
#[tauri::command(async)]
pub(crate) fn admin_access(game_id: String, state: State<'_, AppState>) -> Result<admin_games::AdminAccess, String> {
    let through_launcher = stores::own_launcher::through_launcher(&game_of(&game_id, &state)?);
    Ok(match direct_launch(&game_id, &state)? {
        Some((_, launch)) if through_launcher => admin_games::access_of_launcher(&launch),
        Some((_, launch)) => admin_games::access(&game_id, &launch),
        None => admin_games::AdminAccess::default(),
    })
}

/// Windows asks here, and no more when the game starts. Not allowed: it asks again each time.
#[tauri::command]
pub(crate) async fn set_admin_access(game_id: String, allowed: bool, app: AppHandle) -> Result<admin_games::AdminAccess, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let through_launcher = stores::own_launcher::through_launcher(&game_of(&game_id, &state)?);
        let Some((title, launch)) = direct_launch(&game_id, &state)?.filter(|_| !through_launcher) else {
            return Err(tr!("Ce jeu est lancé par sa boutique : c’est elle qui demande les droits."));
        };
        if allowed {
            admin_games::allow(&game_id, &title, &launch)?;
        } else {
            admin_games::forget(&game_id)?;
        }
        logs::info(format!("Droits administrateur de {title} : {allowed}"));
        Ok(admin_games::access(&game_id, &launch))
    })
    .await
    .map_err(crate::lang::technical)?
}

/// Returns false when the game is still there, e.g. because it asks whether to save.
#[tauri::command]
pub(crate) async fn close_game(force: bool, title: Option<String>, app: AppHandle) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        // `title`: a media app, which may be behind the game or the application in front
        if let Some(title) = title {
            let Some((_, target, _)) = commands::media_apps::open_media(&state).into_iter().rev().find(|(t, _, _)| *t == title) else {
                return Ok(true);
            };
            // A followed game is never closed in its place, even one whose window is not found
            let active = state.watchdog.running_target().or_else(|| active_game_info(&state).map(|(_, active, _)| active));
            if active.as_ref() != Some(&target) {
                return close_target(&target, force);
            }
        }
        if state.watchdog.running_target().is_some() {
            return close_running(&state.watchdog, force);
        }
        let Some((_, target, _)) = active_game_info(&state) else {
            return Ok(true);
        };
        let closed = close_target(&target, force);
        if closed == Ok(true) {
            if let Ok(mut ext) = state.external_game.lock() {
                *ext = None;
            }
            if !state.tv_mode_active.load(Ordering::SeqCst) {
                over_game::restore_window_after_close(&app);
            }
        }
        closed
    })
    .await
    .map_err(crate::lang::technical)?
}

fn close_target(target: &WatchTarget, force: bool) -> Result<bool, String> {
    if force {
        running_game::kill(target).map(|_| true)
    } else {
        Ok(running_game::close(target))
    }
}

fn close_running(watchdog: &switcher::WatchdogState, force: bool) -> Result<bool, String> {
    let Some(target) = watchdog.running_target() else {
        return Ok(true);
    };
    watchdog.set_closing(true);
    let closed = close_target(&target, force);
    if closed != Ok(true) {
        watchdog.set_closing(false);
    }
    closed
}

/// The running game makes way for the next one. Given up when no launch follows: the home screen is back.
pub(crate) struct Replacing<'a> {
    app: &'a AppHandle,
    pub(crate) done: bool,
}

impl<'a> Replacing<'a> {
    pub(crate) fn close(app: &'a AppHandle) -> Result<Self, String> {
        let state = app.state::<AppState>();
        let title = state.active_game_title.lock().ok().and_then(|t| t.clone());
        state.watchdog.set_replaced(true);
        if close_running(&state.watchdog, false)? {
            return Ok(Self { app, done: false });
        }
        state.watchdog.set_replaced(false);
        Err(still_open(title.as_deref().unwrap_or(lang::text(fr!("Le jeu")))))
    }
}

pub(crate) fn still_open(title: &str) -> String {
    tr!("{title} est toujours ouvert : il attend peut-être une réponse de votre part.", title)
}

/// Same for a game or an application that the TV does not follow: on the desktop, or opened without Vesper.
pub(crate) fn close_unfollowed(state: &AppState) -> Result<(), String> {
    let Some((title, target, _)) = active_game_info(state) else {
        return Ok(());
    };
    if !running_game::close(&target) {
        return Err(still_open(&title));
    }
    if let Ok(mut ext) = state.external_game.lock() {
        *ext = None;
    }
    Ok(())
}

impl Drop for Replacing<'_> {
    fn drop(&mut self) {
        if !self.done {
            self.app.state::<AppState>().watchdog.cancel();
            forget_active_game(self.app);
        }
    }
}

#[tauri::command]
pub(crate) fn pad_battery() -> Option<playstation::PadBattery> {
    gamepad::battery()
}

/// Every connected controller, each with its own battery
#[tauri::command(async)]
pub(crate) fn pad_levels() -> Vec<gamepad::PadLevel> {
    gamepad::pad_levels()
}

/// Asked again every second while the controller test, or the choice of a gesture, is on screen.
#[tauri::command]
pub(crate) fn pad_test(on: bool, gesture: Option<bool>) {
    crate::pad_test::ask(on, gesture.unwrap_or(false));
}

#[tauri::command(async)]
pub(crate) fn pad_conflicts() -> Vec<gamepad::PadConflict> {
    gamepad::detect_pad_conflicts()
}

#[tauri::command(async)]
pub(crate) fn game_trailer(game_id: String, state: State<'_, AppState>) -> Option<String> {
    let game = state
        .library
        .lock()
        .ok()?
        .games
        .iter()
        .find(|g| g.id == game_id)
        .cloned()?;
    official::fetch_game_trailer(&game)
}

#[tauri::command(async)]
pub(crate) fn game_media(game_id: String, state: State<'_, AppState>) -> official::GameMedia {
    let Some(game) = state
        .library
        .lock()
        .ok()
        .and_then(|lib| lib.games.iter().find(|g| g.id == game_id).cloned())
    else {
        return official::GameMedia::default();
    };
    official::fetch_game_media(&game)
}

#[tauri::command]
pub(crate) fn active_session_info() -> Option<play::ActiveSessionInfo> {
    play::active_session()
}

/// Returns how many controllers were turned off.
#[tauri::command(async)]
pub(crate) fn pad_turn_off() -> Result<usize, String> {
    match playstation::turn_off() {
        0 => Err(tr!("Aucune manette PlayStation en Bluetooth : branchée en USB, elle reste allumée. Pour une manette Xbox, gardez le bouton Xbox appuyé.")),
        n => Ok(n),
    }
}

/// Small vibration of the menus.
#[tauri::command]
pub(crate) fn pad_haptic(kind: String) {
    if let Some(kind) = haptics::Haptic::from_name(&kind) {
        haptics::play(kind);
    }
}

#[tauri::command]
pub(crate) fn pad_dualsense_lightbar(
    r: u8,
    g: u8,
    b: u8,
    low_battery: Option<bool>,
    player_slot: Option<u8>,
    mute_led: Option<u8>,
) {
    haptics::set_dualsense_lightbar(
        r,
        g,
        b,
        low_battery.unwrap_or(false),
        player_slot,
        mute_led,
    );
}

#[tauri::command(async)]
pub(crate) fn drive_space(state: State<'_, AppState>) -> Vec<storage::DriveSpace> {
    let games = state.library.lock().map(|library| library.games.clone()).unwrap_or_default();
    storage::drive_space(&games)
}

#[tauri::command]
pub(crate) async fn storage_overview(app: AppHandle) -> Result<storage::StorageOverview, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let games = app
            .state::<AppState>()
            .library
            .lock()
            .map_err(|_| "Library lock poisoned".to_string())?
            .games
            .clone();
        Ok(storage::compute_storage_overview(&games))
    })
    .await
    .map_err(crate::lang::technical)?
}

#[tauri::command]
pub(crate) async fn game_disk_size(game_id: String, app: AppHandle) -> Result<u64, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let install_dir = app
            .state::<AppState>()
            .library
            .lock()
            .ok()
            .and_then(|lib| {
                lib.games
                    .iter()
                    .find(|g| g.id == game_id)
                    .map(|g| g.install_dir.clone())
            })
            .unwrap_or_default();
        Ok(storage::game_disk_size(&install_dir))
    })
    .await
    .map_err(crate::lang::technical)?
}

#[tauri::command(async)]
pub(crate) fn open_game_folder(install_dir: String) -> Result<(), String> {
    storage::open_game_folder(&install_dir)
}

#[tauri::command(async)]
pub(crate) fn open_pcgamingwiki(title: String) -> Result<(), String> {
    stores::open_uri(&storage::pcgamingwiki_url(&title))
}

#[tauri::command]
pub(crate) async fn save_year_review_png(year: u32, data_url: String) -> Result<String, String> {
    pro::require_pro()?;
    tauri::async_runtime::spawn_blocking(move || storage::save_year_review_png(year, &data_url))
        .await
        .map_err(crate::lang::technical)?
}

#[tauri::command(async)]
pub(crate) fn play_time(state: State<'_, AppState>) -> play::PlayTime {
    let games = state
        .library
        .lock()
        .map(|lib| lib.games.clone())
        .unwrap_or_default();
    play::play_time(&games)
}

/// The controller moves the mouse in the windows of the launchers, until Vesper or a game is back.
#[tauri::command(async)]
pub(crate) fn set_pointer(on: bool, app: AppHandle) -> Result<bool, String> {
    pointer::set_active(&app, on)?;
    Ok(pointer::is_active())
}

#[tauri::command]
pub(crate) fn game_updates() -> Vec<updates::GameUpdate> {
    updates::current()
}

/// Last picture of each game, for whoever plays now.
#[tauri::command(async)]
pub(crate) fn game_moments(state: State<'_, AppState>) -> Result<Vec<moments::Moment>, String> {
    let player = {
        let persisted = state.persisted.lock().map_err(|_| "State lock poisoned".to_string())?;
        if !persisted.global_profile.moments_enabled {
            return Ok(Vec::new());
        }
        persisted.active_player().to_string()
    };
    let ids: Vec<String> = {
        let library = state.library.lock().map_err(|_| "Library lock poisoned".to_string())?;
        library.games.iter().map(|g| g.id.clone()).collect()
    };
    Ok(moments::list(&player, ids.into_iter()))
}

#[tauri::command(async)]
pub(crate) fn forget_moments() -> Result<(), String> {
    moments::forget_all()
}

/// Opens the launcher of a store, when a game does not start.
#[tauri::command(async)]
pub(crate) fn open_launcher(store: String) -> Result<(), String> {
    updates::open_launcher(&store)
}

/// The same for a game whose launcher is its own.
#[tauri::command(async)]
pub(crate) fn open_own_launcher(game_id: String) -> Result<(), String> {
    stores::own_launcher::open_launcher(&game_id)
}

#[tauri::command(async)]
pub(crate) fn installed_launchers() -> Vec<&'static str> {
    updates::installed_launchers()
}

#[tauri::command(async)]
pub(crate) fn open_download_page(program: String) -> Result<(), String> {
    updates::open_download_page(&program)
}

/// Opens what removes this game from the PC, or removes it directly when Windows allows it.
#[tauri::command]
pub(crate) async fn uninstall_game(game_id: String, app: AppHandle) -> Result<stores::uninstall::Opened, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let game = state
            .library
            .lock()
            .map_err(crate::lang::technical)?
            .games
            .iter()
            .find(|g| g.id == game_id)
            .cloned()
            .ok_or_else(|| tr!("Le dossier du jeu est introuvable."))?;
        if followed_title(&state).as_deref() == Some(game.title.as_str()) {
            return Err(tr!("Fermez d’abord {title} avant de le désinstaller.", title = game.title));
        }
        stores::uninstall::open(&game)
    })
    .await
    .map_err(crate::lang::technical)?
}

#[tauri::command(async)]
pub(crate) fn open_store_downloads(store: String) -> Result<(), String> {
    updates::open_downloads(&store)
}

/// Impatient presses on the button must not start the game twice.
pub(crate) const SAME_LAUNCH_DELAY: Duration = Duration::from_secs(8);

/// Marks a refusal that is not a failure: the game is on its way (read by launch.ts)
const BUSY: &str = "busy:";

pub(crate) struct LaunchGuard<'a>(&'a AtomicBool);

impl<'a> LaunchGuard<'a> {
    fn try_acquire(flag: &'a AtomicBool) -> Result<Self, String> {
        if flag.swap(true, Ordering::SeqCst) {
            Err(format!("{BUSY}{}", tr!("Un jeu est déjà en train de démarrer…")))
        } else {
            Ok(Self(flag))
        }
    }
}

impl Drop for LaunchGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

pub(crate) fn just_launched(last: Option<&(String, Instant)>, id: &str, now: Instant) -> bool {
    last.is_some_and(|(last_id, at)| last_id == id && now - *at < SAME_LAUNCH_DELAY)
}

#[tauri::command]
pub(crate) async fn launch_installed_game(
    game_id: String,
    target_mode: Option<String>,
    close_running: Option<bool>,
    app: AppHandle,
) -> Result<LibraryPayload, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();

        let added = launch_of(&game_id, &state)?;
        let (target, install_dir, title, store_name, is_manual, is_emulated, is_minecraft, play_there) = {
            let lib = state
                .library
                .lock()
                .map_err(|_| "Library lock poisoned".to_string())?;
            let g = lib
                .games
                .iter()
                .find(|g| g.id == game_id)
                .ok_or_else(|| tr!("Jeu introuvable."))?;
            (
                game_launch::target_of(g, Some(&added)),
                g.install_dir.clone(),
                g.title.clone(),
                g.store_name.clone(),
                g.store_id == "manual",
                emulation::is_emulated(&g.store_id),
                g.store_id == "prism",
                stores::own_launcher::through_launcher(g),
            )
        };

        let (mut global_profile, game_override, explicit_manual_install_dir, watched_folders) = {
            let persisted = state
                .persisted
                .lock()
                .map_err(|_| "State lock poisoned".to_string())?;
            let manual_dir = if is_manual {
                persisted
                    .manual_games
                    .iter()
                    .find(|m| m.id == game_id)
                    .and_then(|m| m.install_dir.clone())
            } else {
                Some(install_dir.clone())
            };
            (
                persisted.global_profile.clone(),
                persisted.game_overrides.get(&game_id).cloned(),
                manual_dir,
                persisted.watched_folders.clone(),
            )
        };

        let _launch = LaunchGuard::try_acquire(&state.launching)?;
        let is_recent = state
            .last_launch
            .lock()
            .is_ok_and(|last| just_launched(last.as_ref(), &game_id, Instant::now()));
        if is_recent {
            return Err(format!("{BUSY}{}", tr!("{title} est déjà en train de démarrer…", title)));
        }
        let is_active = followed_title(&state).as_deref() == Some(title.as_str());
        if is_active && bring_game_back(&app) {
            launch::already_in_front(&app, &game_id);
            return state
                .library
                .lock()
                .map(|lib| lib.clone())
                .map_err(|_| "Library lock poisoned".to_string());
        }

        let mut replacing = match close_running {
            Some(true) if state.watchdog.is_game_running() => Some(Replacing::close(&app)?),
            Some(true) => {
                close_unfollowed(&state)?;
                None
            }
            _ => None,
        };

        let requested_tv = target_mode.as_deref() == Some("tv");
        let tv_active = state.tv_mode_active.load(Ordering::SeqCst);
        // Another game may have left its own settings on the TV
        let must_apply =
            game_override.is_some() || state.watchdog.phase() != WatchdogPhase::Idle;
        let action = decide_launch_tv_action(tv_active, requested_tv, must_apply);

        match action {
            LaunchTvAction::ActivateTvAndLaunch => {
                mixer::clear_manual_choice();
                let _guard = TransitionGuard::try_acquire(
                    &state.transition_in_progress,
                    &app,
                    &tr!("Passage sur la Télé…"),
                )?;
                let notes = match enter_tv_mode(&global_profile, game_override.as_ref()) {
                    Ok(n) => n,
                    Err(err) => {
                        let status = current_tv_status(&state, Vec::new());
                        let _ = app.emit("vesper://tv-state", status);
                        emit_tv_error(&app, &err);
                        return Err(err);
                    }
                };
                state.tv_mode_active.store(true, Ordering::SeqCst);
                position_window_on_tv(&app, &global_profile);
                let _ = app.emit("vesper://tv-state", current_tv_status(&state, notes.told()));
                tv_check::begin(&app, &global_profile, game_override.as_ref());
            }
            LaunchTvAction::ApplyGameOverride => {
                let _guard = TransitionGuard::try_acquire(
                    &state.transition_in_progress,
                    &app,
                    &tr!("Application du profil Télé du jeu…"),
                )?;
                if !state.tv_mode_active.load(Ordering::SeqCst) {
                    return Err(
                        tr!("Le PC vient de repasser sur le Bureau : relancez le jeu."),
                    );
                }
                keep_chosen_output(&mut global_profile);
                if let Err(err) = enter_tv_mode(&global_profile, game_override.as_ref()) {
                    emit_tv_error(&app, &err);
                    return Err(err);
                }
                tv_check::begin(&app, &global_profile, game_override.as_ref());
            }
            LaunchTvAction::KeepCurrentTv | LaunchTvAction::KeepDesktop => {}
        }
        tv_check::wait()?;

        haptics::reset_dualsense_effects();
        logs::info(format!("Lancement de {title} ({game_id}), {action:?}"));
        over_game::note_window_before_launch(&app);
        // Without it, the game still starts
        if let Err(err) = game_launch::run_before(&added.before) {
            emit_tv_error(&app, &err);
        }
        roblox::open_in_full_screen(&game_id);
        let (resolved_exe, exit) = match game_launch::start(&target, &game_id, &added) {
            Ok(Some(started)) => (Some(started.exe), started.exit),
            Ok(None) => (None, None),
            Err(launch_err) => {
                logs::error(format!("Lancement de {title} impossible : {launch_err}"));
                // It may undo what the one before did
                if let Err(err) = game_launch::run_after(&added.after) {
                    logs::error(err);
                }
                let applied_override = action == LaunchTvAction::ApplyGameOverride
                    || (action == LaunchTvAction::ActivateTvAndLaunch && game_override.is_some());
                if applied_override {
                    let _ = enter_tv_mode(&global_profile, None);
                    if let Some(win) = app.get_webview_window("tv") {
                        let _ = win.show();
                        let _ = win.unminimize();
                        let _ = win.set_focus();
                    }
                }
                return Err(launch_err);
            }
        };
        if let Ok(mut last) = state.last_launch.lock() {
            *last = Some((game_id.clone(), Instant::now()));
        }

        let watch_target = match resolved_exe {
            // The launcher was started, and is not the game
            Some(_) if play_there => WatchTarget::Folder(install_dir),
            // The game is a file of another folder: only the emulator can be followed
            Some(exe_path) if is_emulated => WatchTarget::ExactExe(exe_path),
            Some(exe_path) if is_minecraft => WatchTarget::JavaOf(exe_path),
            Some(ref exe_path) => choose_watch_target(
                exe_path,
                explicit_manual_install_dir.as_deref(),
                &watched_folders,
            ),
            None => WatchTarget::Folder(install_dir),
        };
        if let Ok(mut last) = state.launch_target.lock() {
            *last = Some(watch_target.clone());
        }
        launch::follow(&app, game_id.clone(), title.clone(), watch_target.clone(), exit, play_there);
        if play_there {
            // Waits for the launcher to be in front, and stops with the game
            if let Err(err) = pointer::set_active(&app, true) {
                logs::error(err);
            }
        }
        play::follow(&app, game_id.clone(), title.clone(), watch_target.clone(), is_emulated.then_some(store_name), added.after);

        if state.tv_mode_active.load(Ordering::SeqCst) {
            if let Ok(mut guard) = state.active_game_title.lock() {
                *guard = Some(title.clone());
            }
            spawn_game_watchdog(
                app.clone(),
                watch_target,
                title,
                global_profile,
                game_override.is_some(),
                Arc::clone(&state.watchdog),
            );
            if let Some(replacing) = replacing.as_mut() {
                replacing.done = true;
            }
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
        stores::arrivals::launched(&game_id);

        let mut lib = state
            .library
            .lock()
            .map_err(|_| "Library lock poisoned".to_string())?;
        lib.arrivals.remove(&game_id);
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
    .map_err(crate::lang::technical)?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_game_is_not_started_twice_in_a_row() {
        let t = Instant::now();
        let last = ("steam:1".to_string(), t);
        assert!(just_launched(Some(&last), "steam:1", t + Duration::from_secs(3)));
        assert!(!just_launched(Some(&last), "steam:1", t + Duration::from_secs(9)));
        assert!(!just_launched(Some(&last), "steam:2", t));
        assert!(!just_launched(None, "steam:1", t));

        let flag = AtomicBool::new(false);
        let guard = LaunchGuard::try_acquire(&flag).ok();
        assert!(LaunchGuard::try_acquire(&flag).is_err());
        drop(guard);
        assert!(LaunchGuard::try_acquire(&flag).is_ok());
    }
}
