// Before the others: they use its macros
#[macro_use]
pub mod lang;
pub mod achievements;
pub mod admin_games;
pub(crate) mod app_keyboard;
pub mod app_update;
pub(crate) mod art_copies;
pub mod artwork_protocol;
pub mod audio;
pub mod autostart;
pub mod bluetooth;
mod bluetooth_le;
mod capture_gesture;
mod clipboard;
pub mod clips;
pub mod commands;
pub mod covers;
pub mod discord_rpc;
pub mod displays;
pub mod durations;
mod ea_account;
pub mod emulation;
mod exe_icon;
mod free_games;
pub mod game_exit;
pub mod gamepad;
pub mod gamepass;
pub mod handheld;
pub mod gfn;
pub mod haptics;
pub mod hardware;
pub mod hotkeys;
pub mod http;
pub mod launch;
pub mod logs;
pub mod luna;
pub mod lyrics;
pub mod media;
pub mod media_apps;
pub mod music_apps;
pub mod mixer;
pub mod moments;
pub mod official;
mod outside_game;
pub mod over_game;
pub mod overlay;
pub(crate) mod pad_arrival;
pub(crate) mod pad_test;
pub mod password_lock;
pub mod play;
pub mod pictures;
pub mod player_code;
mod planets;
pub mod playtime_sources;
pub mod playstation;
pub mod pointer;
pub mod power;
pub mod game_launch;
pub mod page_store;
pub mod power_timer;
pub mod pro;
pub(crate) mod quiet_windows;
mod processes;
pub mod running_game;
pub mod report;
pub mod rest;
mod roblox;
pub mod secrets;
pub mod settings;
mod site_icon;
mod share_button;
pub mod sign_in;
pub mod spotify;
pub mod storage;
pub mod stores;
pub mod switcher;
pub mod themes;
pub mod transfer;
pub mod tray;
pub mod deal_prices;
pub mod deals;
pub mod desk_watch;
pub mod tv_check;
pub mod tv_page;
pub mod tv_watch;
pub mod update_screen;
pub mod updates;
pub mod volume;
pub mod xcloud;

use commands::clips::{capture_in_game, record_game, stop_recording, CaptureKey};
use covers::{
    apply_chosen_artwork, list_sgdb_artworks_for_game, ArtKind, CoverReadyEvent, SgdbChoicesPayload,
};
use hardware::{probe_hardware, HardwareSnapshot};
use serde::Serialize;
use settings::{
    load_state, save_state, GameTvOverride, GlobalTvProfile, ManualGameEntry, PersistedState,
};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use stores::manual::{
    choose_watch_target, find_watched_candidates, generate_manual_game_id, is_lnk_path, manual_entry_to_detected_game,
    resolve_lnk_shortcut, scan_folder_for_candidates, suggest_title_from_path,
    validate_manual_game_input, validate_watched_folder, FolderScanResult, ManualGameInput,
    PickedGameFile,
};
use stores::{
    apply_hidden_ids, populate_game_covers, recompute_store_summaries,
    apply_custom_titles, refresh_emulated,
    scan_all_stores, sort_games_in_place, LibraryPayload,
};
use switcher::{
    enter_tv_mode, has_pending_recovery_snapshot, normalize_windows_path, restore_desktop_snapshot,
    spawn_game_watchdog, TvModeStatus, WatchTarget, WatchdogPhase, WatchdogState,
};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WindowEvent};
use tauri_plugin_dialog::DialogExt;

#[derive(Debug, Clone)]
pub struct ExternalGame {
    pub title: String,
    pub target: WatchTarget,
    pub hwnd: isize,
    /// Opened from the Multimedia tab
    pub media: bool,
}

pub struct AppState {
    pub persisted: Mutex<PersistedState>,
    pub library: Arc<Mutex<LibraryPayload>>,
    /// Set as soon as there is something to show: the games of last time, or those found
    pub library_ready: Arc<OnceLock<()>>,
    /// Set once the games have been looked for, in the background, at startup
    pub library_scanned: Arc<OnceLock<()>>,
    pub tv_mode_active: AtomicBool,
    pub stream_mode_active: AtomicBool,
    pub transition_in_progress: AtomicBool,
    pub active_game_title: Mutex<Option<String>>,
    /// Fullscreen game in front when the PS/Guide button was pressed (even if launched outside Vesper)
    pub external_game: Mutex<Option<ExternalGame>>,
    /// Media apps opened by Vesper, the last one at the end: opening another leaves them open behind
    pub open_media: Mutex<Vec<(String, WatchTarget)>>,
    /// Window of the game left with the Guide / PS button, to go back to it
    pub game_window: AtomicIsize,
    /// Held while a game is being started
    pub launching: AtomicBool,
    pub last_launch: Mutex<Option<(String, Instant)>>,
    /// What identifies the last game started
    pub launch_target: Mutex<Option<WatchTarget>>,
    pub watchdog: Arc<WatchdogState>,
}

#[derive(Debug, Serialize)]
pub struct BootstrapPayload {
    pub library: LibraryPayload,
    /// Still the games of last time: `scanned_library` gives those found today
    pub library_is_last: bool,
    pub hardware: HardwareSnapshot,
    pub settings: PersistedState,
    pub tv_status: TvModeStatus,
    pub hotkey_warning: Option<String>,
    pub pad_brand: Option<&'static str>,
    pub emulation_systems: Vec<EmulationSystem>,
    /// The settings file was damaged: an earlier copy is in use
    pub settings_from_backup: bool,
    pub pro: pro::ProStatus,
}

/// Set at startup when the settings had to come from their copy
static SETTINGS_FROM_BACKUP: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Serialize)]
pub struct EmulationSystem {
    id: &'static str,
    name: &'static str,
}

fn emulation_systems() -> Vec<EmulationSystem> {
    emulation::systems()
        .iter()
        .map(|(id, name)| EmulationSystem { id, name: lang::text(name) })
        .collect()
}

#[derive(Debug, Serialize)]
pub struct LibrarySettingsUpdate {
    pub library: LibraryPayload,
    pub settings: PersistedState,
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
    ActivateTvAndLaunch,
    KeepCurrentTv,
    ApplyGameOverride,
}

/// Pure decision rule for TV switching when launching a game.
/// - When TV mode is already active: never ask; keep current TV or apply per-game override.
/// - When on Desktop: switch to TV only if explicitly requested, otherwise stay on Desktop.
pub fn decide_launch_tv_action(
    tv_mode_active: bool,
    requested_tv: bool,
    has_override: bool,
) -> LaunchTvAction {
    if tv_mode_active {
        if has_override {
            LaunchTvAction::ApplyGameOverride
        } else {
            LaunchTvAction::KeepCurrentTv
        }
    } else if requested_tv {
        LaunchTvAction::ActivateTvAndLaunch
    } else {
        LaunchTvAction::KeepDesktop
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CliAction {
    Focus,
    Foreground,
    Tray,
    Stream,
    Desktop,
    /// Opened with Windows, on the TV
    Tv,
    /// Opened with Windows after a power cut in TV mode
    DeskBack,
}

impl CliAction {
    /// Windows opens both at the start of a session, in no sure order: the desk must not take the TV back.
    fn at_session_start(self, autostart: impl FnOnce() -> autostart::AutostartMode) -> Self {
        match self {
            Self::DeskBack if autostart() == autostart::AutostartMode::Tv => Self::Tv,
            Self::DeskBack => Self::Desktop,
            other => other,
        }
    }
}

/// Parses CLI flags used at startup or forwarded from a second instance (e.g. Sunshine Do/Undo).
pub fn parse_cli_action(args: &[String]) -> CliAction {
    if args.iter().any(|a| a == "--stream" || a == "--moonlight") {
        CliAction::Stream
    } else if args.iter().any(|a| a == "--desktop") {
        CliAction::Desktop
    } else if args.iter().any(|a| a == autostart::DESK_BACK) {
        CliAction::DeskBack
    } else if args.iter().any(|a| a == "--tv") {
        CliAction::Tv
    } else if args.iter().any(|a| a == "--tray") {
        CliAction::Tray
    } else if args.iter().any(|a| a == "--foreground") {
        CliAction::Foreground
    } else {
        CliAction::Focus
    }
}

/// Decides whether a second launch should surface/focus the existing window.
pub fn should_focus_on_second_instance(args: &[String]) -> bool {
    matches!(
        parse_cli_action(args),
        CliAction::Focus | CliAction::Foreground | CliAction::Tv
    )
}

pub(crate) fn sync_autostart_fields(profile: &mut GlobalTvProfile) {
    let mode = autostart::current_mode();
    profile.start_with_windows = mode != autostart::AutostartMode::Disabled;
    if mode != autostart::AutostartMode::Disabled {
        profile.start_in_foreground = mode != autostart::AutostartMode::Tray;
        profile.start_on_tv = mode == autostart::AutostartMode::Tv;
    }
}

/// Shows the main Vesper window in fullscreen and brings it into focus.
pub(crate) fn show_vesper_fullscreen(app: &AppHandle, force_foreground: bool) {
    let Some(win) = app.get_webview_window("tv") else {
        return;
    };
    let _ = win.set_fullscreen(true);
    let _ = win.show();
    let _ = win.unminimize();
    let _ = win.set_focus();
    if force_foreground {
        bring_vesper_to_front(app);
    }
}

/// The desk and its taskbar are there. Opened by its task, Vesper can come before them.
fn is_desk_there() -> bool {
    #[cfg(windows)]
    {
        use windows::core::{w, PCWSTR};
        use windows::Win32::UI::WindowsAndMessaging::FindWindowW;
        unsafe { FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) }.is_ok()
    }
    #[cfg(not(windows))]
    true
}

/// Some PCs have no taskbar at all: Vesper does not wait for it any longer
const DESK_PATIENCE: Duration = Duration::from_secs(10);

/// The other applications of the session open after Vesper, sometimes over it, where a controller is of no use.
/// Vesper comes back in front, until someone does something or a minute has passed.
fn stay_in_front_while_the_session_opens(app: &AppHandle) {
    const WHILE: Duration = Duration::from_secs(60);
    /// An application that insists wins
    const RETURNS: u8 = 6;
    let since = std::time::Instant::now();
    let mut input = gamepad::last_other_input();
    let mut returns = 0;
    while since.elapsed() < WHILE && returns < RETURNS {
        std::thread::sleep(Duration::from_secs(1));
        let shown = app
            .get_webview_window("tv")
            .is_some_and(|w| w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(true));
        let used = gamepad::last_other_input() != input || gamepad::pad_used_within(since.elapsed());
        if !shown || used || play::is_playing() {
            return;
        }
        let busy = app.state::<AppState>().transition_in_progress.load(Ordering::SeqCst);
        // 0: Windows is asking something itself, or nothing is in front yet
        if busy || foreground::current() == 0 || gamepad::is_vesper_foreground() {
            continue;
        }
        returns += 1;
        bring_vesper_to_front(app);
        // Coming to the front takes a few tries, which Windows may count as a key press
        std::thread::sleep(Duration::from_millis(800));
        input = gamepad::last_other_input();
    }
}

static OPENING: AtomicBool = AtomicBool::new(false);

/// Opened with Windows: Vesper covers the desk at once, then goes to the TV as soon as Windows sees it.
fn open_on_tv(app: AppHandle) {
    /// A TV that is still waking up is not listed yet
    const PATIENCE: Duration = Duration::from_secs(20);

    // Windows can open Vesper a second time, late (`autostart::DESK_BACK`): a game may already be there
    if play::is_playing() || OPENING.swap(true, Ordering::SeqCst) {
        return;
    }
    show_vesper_fullscreen(&app, true);
    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        let visible = || {
            app.get_webview_window("tv")
                .and_then(|w| w.is_visible().ok())
                .unwrap_or(false)
        };
        let profile = state.persisted.lock().map(|p| p.global_profile.clone()).unwrap_or_default();
        let since = std::time::Instant::now();
        let waiting = || {
            state.transition_in_progress.load(Ordering::SeqCst)
                || (since.elapsed() < DESK_PATIENCE && !is_desk_there())
                || (!profile.desktop_only
                    && !profile.handheld_mode
                    && switcher::tv_sight(&profile) == switcher::TvSight::Gone)
        };
        while since.elapsed() < PATIENCE && visible() && waiting() {
            std::thread::sleep(Duration::from_millis(500));
        }
        // Closed or already playing meanwhile: the user has chosen something else
        if visible() && !play::is_playing() {
            if !state.tv_mode_active.load(Ordering::SeqCst) {
                wake_tv(&app);
            }
            // Explorer and the other applications of the session can take the front for a moment
            std::thread::sleep(Duration::from_millis(900));
            if visible() && !play::is_playing() {
                bring_vesper_to_front(&app);
            }
        }
        OPENING.store(false, Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(800));
        stay_in_front_while_the_session_opens(&app);
    });
}

static PAGE_LOADED: AtomicBool = AtomicBool::new(false);

/// Opened by an update or with Windows: the screen above leaves once Vesper is behind it, on the right display.
fn relieve_update_screen(app: AppHandle) {
    /// A TV can take long to wake up: Vesper is then shown where it is
    const PATIENCE: Duration = Duration::from_secs(8);
    if !update_screen::is_shown() {
        return;
    }
    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        let since = std::time::Instant::now();
        while !PAGE_LOADED.load(Ordering::SeqCst)
            || (OPENING.load(Ordering::SeqCst) && since.elapsed() < PATIENCE)
            || state.transition_in_progress.load(Ordering::SeqCst)
        {
            std::thread::sleep(Duration::from_millis(50));
        }
        // The time for the page to be painted
        std::thread::sleep(Duration::from_millis(200));
        update_screen::dismiss();
    });
}

/// The display Vesper is on.
pub(crate) fn area_of_vesper(app: &AppHandle) -> Option<update_screen::Area> {
    let monitor = app.get_webview_window("tv")?.current_monitor().ok()??;
    let (at, size) = (monitor.position(), monitor.size());
    Some(update_screen::Area { x: at.x, y: at.y, width: size.width as i32, height: size.height as i32 })
}

/// Leaves at once, and not through the usual exit, which would give the desk back.
pub(crate) fn leave_for_update() -> ! {
    haptics::reset_dualsense_effects();
    discord_rpc::shutdown();
    std::thread::sleep(Duration::from_millis(100));
    logs::info("Vesper se ferme pour se mettre à jour");
    std::process::exit(0)
}

struct TransitionGuard<'a> {
    flag: &'a AtomicBool,
    app: AppHandle,
    /// Nothing is said on screen
    quiet: bool,
}

impl<'a> TransitionGuard<'a> {
    fn try_acquire(flag: &'a AtomicBool, app: &AppHandle, message: &str) -> Result<Self, String> {
        let mut guard = Self::try_acquire_quietly(flag, app, message)?;
        let _ = app.emit(
            "vesper://tv-busy",
            TvBusyEvent {
                busy: true,
                message: message.to_string(),
            },
        );
        guard.quiet = false;
        Ok(guard)
    }

    fn try_acquire_quietly(flag: &'a AtomicBool, app: &AppHandle, message: &str) -> Result<Self, String> {
        if flag
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Err(tr!("Un changement d’écran est déjà en cours…"));
        }
        logs::info(format!("Écran : {message}"));
        Ok(Self {
            flag,
            app: app.clone(),
            quiet: true,
        })
    }
}

impl Drop for TransitionGuard<'_> {
    fn drop(&mut self) {
        self.flag.store(false, Ordering::SeqCst);
        if self.quiet {
            return;
        }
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
    let stream = active && state.stream_mode_active.load(Ordering::SeqCst);
    let pending = !active && has_pending_recovery_snapshot();
    let active_game_title = followed_title(state);
    TvModeStatus {
        tv_mode_active: active,
        stream_mode_active: stream,
        pending_crash_recovery: pending,
        active_game_title,
        last_actions: notes,
    }
}

/// The game a launch from Vesper opened, in every mode. On the TV, the watchdog is the first to know it closed.
pub(crate) fn followed_title(state: &AppState) -> Option<String> {
    let watched = state.active_game_title.lock().ok().and_then(|t| t.clone());
    let playing = || play::now_playing().map(|game| game.title);
    title_to_resume(watched, state.tv_mode_active.load(Ordering::SeqCst), playing)
}

fn title_to_resume(watched: Option<String>, on_tv: bool, playing: impl FnOnce() -> Option<String>) -> Option<String> {
    watched.or_else(|| if on_tv { None } else { playing() })
}

/// Tells the interface what runs now.
pub(crate) fn tell_tv_status(app: &AppHandle) {
    let _ = app.emit("vesper://tv-state", current_tv_status(&app.state::<AppState>(), Vec::new()));
}

pub(crate) fn clear_active_game_title(app: &AppHandle) {
    let state = app.state::<AppState>();
    if let Ok(mut guard) = state.active_game_title.lock() {
        *guard = None;
    };
}

/// The game is no longer followed; the interface is told.
pub(crate) fn forget_active_game(app: &AppHandle) {
    clear_active_game_title(app);
    tell_tv_status(app);
}

pub(crate) fn emit_tv_error(app: &AppHandle, message: &str) {
    logs::error(format!("Télé : {message}"));
    let _ = app.emit(
        "vesper://tv-error",
        TvErrorEvent {
            message: message.to_string(),
        },
    );
    if !gamepad::is_vesper_foreground() {
        overlay::notify(
            app,
            overlay::OverlayNotification::new("error", tr!("Mode Télé")).body(message),
        );
    }
}

/// A sound output chosen in the quick menu wins over the one of the settings.
fn keep_chosen_output(profile: &mut GlobalTvProfile) {
    if mixer::manual_choice().is_some() {
        profile.audio_device_id = "keep".to_string();
    }
}

fn position_window_on_tv(app: &AppHandle, profile: &GlobalTvProfile) {
    if let Some(win) = app.get_webview_window("tv") {
        let _ = win.show();
        let _ = win.unminimize();
        // A fullscreen window does not move: leave fullscreen, go to the TV, then fill it.
        let (x, y) = switcher::tv_position(profile).unwrap_or((0, 0));
        let _ = win.set_fullscreen(false);
        let _ = win.set_position(tauri::Position::Physical(tauri::PhysicalPosition::new(x, y)));
        let _ = win.set_fullscreen(true);
        let _ = win.set_focus();
    }
}

/// Shared TV activation routine used by UI button, System Tray menu, and Background Guide/PS button wake.
pub fn activate_tv_mode_internal(app: &AppHandle) -> Result<TvModeStatus, String> {
    let state = app.state::<AppState>();
    let _guard =
        TransitionGuard::try_acquire(&state.transition_in_progress, app, &tr!("Passage sur la Télé…"))?;
    over_game::clear_desktop_overlay(app);
    mixer::clear_manual_choice();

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
    state.stream_mode_active.store(false, Ordering::SeqCst);
    position_window_on_tv(app, &profile);
    logs::info(format!("Mode Télé actif : {notes}"));

    let status = current_tv_status(&state, notes.told());
    let _ = app.emit("vesper://tv-state", status.clone());
    tv_check::begin(app, &profile, None);
    Ok(status)
}

/// Switches to the virtual display configured for Sunshine / Moonlight streaming.
pub fn activate_stream_mode_internal(app: &AppHandle) -> Result<TvModeStatus, String> {
    let state = app.state::<AppState>();
    let _guard = TransitionGuard::try_acquire(
        &state.transition_in_progress,
        app,
        &tr!("Passage en mode Streaming (Moonlight)…"),
    )?;
    over_game::clear_desktop_overlay(app);
    mixer::clear_manual_choice();

    let base_profile = {
        let guard = state
            .persisted
            .lock()
            .map_err(|_| "State lock poisoned".to_string())?;
        guard.global_profile.clone()
    };

    let stream_profile = match base_profile.for_stream() {
        Ok(p) => p,
        Err(err) => {
            let status = current_tv_status(&state, Vec::new());
            let _ = app.emit("vesper://tv-state", status);
            emit_tv_error(app, &err);
            return Err(err);
        }
    };

    let notes = match enter_tv_mode(&stream_profile, None) {
        Ok(n) => n,
        Err(err) => {
            let status = current_tv_status(&state, Vec::new());
            let _ = app.emit("vesper://tv-state", status);
            emit_tv_error(app, &err);
            return Err(err);
        }
    };

    state.tv_mode_active.store(true, Ordering::SeqCst);
    state.stream_mode_active.store(true, Ordering::SeqCst);
    position_window_on_tv(app, &stream_profile);
    tv_check::cancel(app);
    logs::info(format!("Mode Streaming actif : {notes}"));

    let status = current_tv_status(&state, notes.told());
    let _ = app.emit("vesper://tv-state", status.clone());
    Ok(status)
}

/// TV mode asked from the controller, a shortcut or the tray, with Vesper hidden: a failure must be heard
/// and seen, since the message is written in the window.
pub(crate) fn wake_tv(app: &AppHandle) {
    let state = app.state::<AppState>();
    if state.transition_in_progress.load(Ordering::SeqCst) {
        return;
    }
    if state
        .persisted
        .lock()
        .map(|p| p.global_profile.desktop_only || p.global_profile.handheld_mode)
        .unwrap_or(false)
    {
        bring_vesper_to_front(app);
        return;
    }
    if activate_tv_mode_internal(app).is_err() {
        volume::notify(false);
        bring_vesper_to_front(app);
        // The controller only vibrates once Vesper is in front
        std::thread::sleep(Duration::from_millis(400));
        haptics::play(haptics::Haptic::Error);
    }
}

/// Gives the desk back, then leaves. If that fails Vesper stays open, so that it can be tried again.
pub(crate) fn quit_internal(app: &AppHandle) -> Result<(), String> {
    if app.state::<AppState>().tv_mode_active.load(Ordering::SeqCst) {
        restore_desktop_internal(app, false)?;
    }
    haptics::reset_dualsense_effects();
    std::thread::sleep(Duration::from_millis(100));
    app.exit(0);
    Ok(())
}

/// Shared Desktop restore routine used by UI, System Tray menu, close handler, watchdog, and clean exit.
pub fn restore_desktop_internal(
    app: &AppHandle,
    hide_to_tray: bool,
) -> Result<TvModeStatus, String> {
    let state = app.state::<AppState>();
    let _guard =
        TransitionGuard::try_acquire(&state.transition_in_progress, app, &tr!("Retour au Bureau…"))?;
    over_game::clear_desktop_overlay(app);

    state.watchdog.cancel();
    launch::cancel();
    mixer::clear_manual_choice();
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
    state.stream_mode_active.store(false, Ordering::SeqCst);
    tv_check::cancel(app);

    if let Some(win) = app.get_webview_window("tv") {
        let _ = win.set_fullscreen(false);
        if hide_to_tray {
            let _ = win.hide();
        }
    }
    logs::info(format!("Bureau rendu : {notes}"));

    let status = current_tv_status(&state, notes.told());
    let _ = app.emit("vesper://tv-state", status.clone());
    Ok(status)
}

/// Re-applies the global TV profile and refocuses Vesper after a game closes in TV mode.
/// When the TV is gone, the desk is given back instead.
/// Without note, the home screen is already there: the TV is only checked, and nothing is said.
pub fn return_to_tv_home_internal(app: &AppHandle, note: Option<switcher::Notes>) -> Result<TvModeStatus, String> {
    let state = app.state::<AppState>();
    clear_active_game_title(app);

    let quiet = note.is_none();
    let acquire = if quiet {
        TransitionGuard::try_acquire_quietly
    } else {
        TransitionGuard::try_acquire
    };
    let guard = acquire(&state.transition_in_progress, app, &tr!("Retour à l’accueil Télé…"))?;

    // Checked under the guard: the user may just have gone back to the desk.
    if !state.tv_mode_active.load(Ordering::SeqCst) {
        let status = current_tv_status(&state, Vec::new());
        let _ = app.emit("vesper://tv-state", status.clone());
        return Ok(status);
    }

    let mut global_profile = {
        let guard = state
            .persisted
            .lock()
            .map_err(|_| "State lock poisoned".to_string())?;
        guard.global_profile.clone()
    };
    keep_chosen_output(&mut global_profile);

    let result = enter_tv_mode(&global_profile, None);

    if let Some(win) = app.get_webview_window("tv").filter(|_| !quiet) {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
    }

    match result {
        Ok(notes) => {
            let notes = notes.after(note.unwrap_or_default());
            logs::info(format!("Accueil Télé : {notes}"));
            let status = current_tv_status(&state, if quiet { Vec::new() } else { notes.told() });
            let _ = app.emit("vesper://tv-state", status.clone());
            tv_check::begin(app, &global_profile, None);
            Ok(status)
        }
        Err(err) => {
            drop(guard);
            let restored = restore_desktop_internal(app, false);
            emit_tv_error(app, &err);
            restored
        }
    }
}

/// Windows went back to the desk screens by itself: the TV is lit again, and the running game goes on there.
pub(crate) fn relight_tv(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    let _guard = TransitionGuard::try_acquire_quietly(
        &state.transition_in_progress,
        app,
        "La Télé n’affiche plus rien, elle est rallumée…",
    )?;
    if !state.tv_mode_active.load(Ordering::SeqCst) {
        return Ok(());
    }
    let mut profile = state
        .persisted
        .lock()
        .map_err(|_| "State lock poisoned".to_string())?
        .global_profile
        .clone();
    keep_chosen_output(&mut profile);
    let notes = switcher::reenter_tv_mode(&profile)?;
    logs::info(format!("Télé rallumée : {notes}"));
    position_window_on_tv(app, &profile);
    commands::game::bring_game_back(app);
    Ok(())
}

/// The game has just gone: the home screen comes at once, before knowing whether the game restarts.
/// Returns false when something else has the screen.
pub(crate) fn welcome_back(app: &AppHandle) -> bool {
    let state = app.state::<AppState>();
    if !state.tv_mode_active.load(Ordering::SeqCst)
        || state.transition_in_progress.load(Ordering::SeqCst)
        || launch::is_hiding_launchers()
        || !launch::screen_is_free()
    {
        return false;
    }
    over_game::stop();
    over_game::unpin_on_top(app);
    let _ = app.emit_to("tv", "vesper://over-game", false);
    if !gamepad::is_vesper_foreground() {
        bring_vesper_to_front(app);
    }
    true
}

#[derive(Debug, Clone, Serialize)]
struct GuideEvent {
    /// Game that can be resumed
    title: Option<String>,
    /// The game or desktop stays visible behind the menu
    over_game: bool,
    /// Opened as a floating overlay on the desktop (not in TV mode)
    desktop_overlay: bool,
    /// Page to open at once: `"switcher"`
    page: Option<&'static str>,
}

/// Title of the game of the library this program belongs to.
pub(crate) fn library_title_of(state: &AppState, exe_path: &str) -> Option<String> {
    let library = state.library.lock().ok()?;
    let game = library.games.iter().find(|g| switcher::process_path_matches_folder(exe_path, &g.install_dir))?;
    Some(game.title.clone())
}

/// Guide / PS button: Vesper comes to the front with its quick menu, over a running game or the desktop.
pub(crate) fn open_quick_menu(app: &AppHandle, page: Option<&'static str>) {
    let state = app.state::<AppState>();
    if state.transition_in_progress.load(Ordering::SeqCst) {
        return;
    }
    // The user wants Vesper: a game still starting stays behind
    launch::cancel();
    let prev_fg = if !gamepad::is_vesper_foreground() {
        let fg = foreground::current();
        state.game_window.store(fg, Ordering::SeqCst);
        let detected_ext = running_game::foreground_game().map(|(hwnd, exe_path, fallback_title)| {
            ExternalGame {
                title: library_title_of(&state, &exe_path).unwrap_or(fallback_title),
                target: WatchTarget::ExactExe(exe_path),
                hwnd,
                media: false,
            }
        });
        if let Ok(mut ext) = state.external_game.lock() {
            // A media app never looks like a game: it stays known while it is open
            let media_is_open = ext.as_ref().is_some_and(|e| {
                e.media && !switcher::find_game_pids(&e.target).is_empty()
            });
            if detected_ext.is_some() || !media_is_open {
                *ext = detected_ext;
            }
        }
        fg
    } else {
        0
    };
    let tv_active = state.tv_mode_active.load(Ordering::SeqCst);
    let desktop_overlay = !tv_active;
    let active_game = commands::game::active_game_info(&state);
    let game = active_game.as_ref().map_or(0, |(_, _, hwnd)| *hwnd);
    let over_game = if desktop_overlay {
        true
    } else {
        over_game::can_show_behind(app, game)
    };
    let title = active_game.map(|(title, _, _)| title);
    over_game::prepare(app);
    let _ = app.emit(
        "vesper://guide-over-game",
        GuideEvent {
            title,
            over_game,
            desktop_overlay,
            page,
        },
    );
    if over_game {
        over_game::wait_for_interface();
    }
    if desktop_overlay {
        over_game::stop();
        over_game::enter_desktop_overlay(app, prev_fg);
    } else if over_game {
        over_game::pin_on_top(app);
        over_game::watch(app, game);
        bring_vesper_to_front_pinned(app);
    } else {
        over_game::stop();
        over_game::unpin_on_top(app);
        bring_vesper_to_front(app);
    }
}

/// Brings Vesper to the front and gives it keyboard/gamepad focus, working around Windows's
/// background foreground lock. When `keep_topmost` is true, Vesper stays `HWND_TOPMOST`
/// while the quick menu is pinned over a running game or the desktop.
fn bring_vesper_to_front_mode(app: &AppHandle, keep_topmost: bool) {
    let Some(win) = app.get_webview_window("tv") else {
        return;
    };
    let _ = win.show();
    let _ = win.unminimize();
    if keep_topmost {
        let _ = win.set_always_on_top(true);
    }
    if let Ok(hwnd) = win.hwnd() {
        let ok = foreground::force_to_front(hwnd.0 as isize, keep_topmost);
        logs::info(format!(
            "Premier plan (topmost={keep_topmost}) : ok={ok}"
        ));
    } else {
        let _ = win.set_focus();
    }

    let pin_gen = over_game::pin_gen();
    let app = app.clone();
    std::thread::spawn(move || {
        for delay_ms in [120u64, 300u64] {
            std::thread::sleep(Duration::from_millis(delay_ms));
            if keep_topmost && (!over_game::is_pinned() || over_game::pin_gen() != pin_gen) {
                return;
            }
            if gamepad::is_vesper_foreground() {
                return;
            }
            if let Some(win) = app.get_webview_window("tv") {
                if let Ok(hwnd) = win.hwnd() {
                    let _ = foreground::force_to_front(hwnd.0 as isize, keep_topmost);
                } else {
                    if keep_topmost {
                        let _ = win.set_always_on_top(true);
                    }
                    let _ = win.set_focus();
                }
            }
        }
    });
}

pub(crate) fn bring_vesper_to_front(app: &AppHandle) {
    bring_vesper_to_front_mode(app, false);
}

pub(crate) fn bring_vesper_to_front_pinned(app: &AppHandle) {
    bring_vesper_to_front_mode(app, true);
}

#[cfg(windows)]
pub(crate) mod foreground {
    use std::mem::size_of;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
        KEYEVENTF_KEYUP, VK_MENU,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, GetForegroundWindow, GetWindowThreadProcessId, IsIconic, IsWindow,
        SetForegroundWindow, SetWindowPos, ShowWindow, HWND_NOTOPMOST, HWND_TOP, HWND_TOPMOST, SWP_NOMOVE,
        SWP_NOSIZE, SWP_SHOWWINDOW, SW_RESTORE, SW_SHOW,
    };

    fn hwnd(handle: isize) -> HWND {
        HWND(handle as *mut _)
    }

    pub fn current() -> isize {
        unsafe { GetForegroundWindow() }.0 as isize
    }

    pub fn exists(handle: isize) -> bool {
        handle != 0 && unsafe { IsWindow(Some(hwnd(handle))) }.as_bool()
    }

    pub fn bring_back(handle: isize) -> bool {
        if !exists(handle) {
            return false;
        }
        unsafe {
            let target = hwnd(handle);
            if IsIconic(target).as_bool() {
                let _ = ShowWindow(target, SW_RESTORE);
            }
            let _ = BringWindowToTop(target);
            SetForegroundWindow(target).as_bool()
        }
    }

    /// Reliably brings `handle` to the foreground over fullscreen/borderless games.
    /// When `keep_topmost` is true, keeps the window in the `HWND_TOPMOST` Z-order band
    /// so borderless/topmost games cannot cover it while the quick menu is open.
    pub fn force_to_front(handle: isize, keep_topmost: bool) -> bool {
        if !exists(handle) {
            return false;
        }
        let target = hwnd(handle);
        unsafe {
            if IsIconic(target).as_bool() {
                let _ = ShowWindow(target, SW_RESTORE);
            } else {
                let _ = ShowWindow(target, SW_SHOW);
            }

            // The update screen stays above until Vesper is ready: passing over it would flash
            let above = if crate::update_screen::is_shown() { HWND_TOP } else { HWND_TOPMOST };
            let _ = SetWindowPos(
                target,
                Some(above),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
            );

            let _ = BringWindowToTop(target);
            let _ = SetForegroundWindow(target);

            if GetForegroundWindow() != target {
                try_attach_foreground(target);
            }

            if GetForegroundWindow() != target {
                try_alt_unlock_foreground(target);
            }

            if keep_topmost {
                let _ = SetWindowPos(
                    target,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
                );
            } else {
                let _ = SetWindowPos(
                    target,
                    Some(HWND_NOTOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE,
                );
            }

            GetForegroundWindow() == target
        }
    }

    unsafe fn try_attach_foreground(target: HWND) {
        let fg = GetForegroundWindow();
        let cur_tid = GetCurrentThreadId();
        let fg_tid = if fg.0.is_null() {
            0
        } else {
            GetWindowThreadProcessId(fg, None)
        };
        let win_tid = GetWindowThreadProcessId(target, None);

        let attached_cur = fg_tid != 0
            && fg_tid != cur_tid
            && AttachThreadInput(cur_tid, fg_tid, true).as_bool();
        let attached_win = fg_tid != 0
            && win_tid != 0
            && win_tid != cur_tid
            && win_tid != fg_tid
            && AttachThreadInput(win_tid, fg_tid, true).as_bool();

        let _ = BringWindowToTop(target);
        let _ = SetForegroundWindow(target);

        if attached_win {
            let _ = AttachThreadInput(win_tid, fg_tid, false);
        }
        if attached_cur {
            let _ = AttachThreadInput(cur_tid, fg_tid, false);
        }
    }

    /// Windows unlocks `SetForegroundWindow` from a background process (such as a gamepad thread)
    /// while `VK_MENU` (Alt) is pressed; we immediately release it so no key stays stuck.
    unsafe fn try_alt_unlock_foreground(target: HWND) {
        let down = INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VK_MENU,
                    dwFlags: KEYEVENTF_EXTENDEDKEY,
                    ..Default::default()
                },
            },
        };
        let up = INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VK_MENU,
                    dwFlags: KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP,
                    ..Default::default()
                },
            },
        };
        let _ = SendInput(&[down], size_of::<INPUT>() as i32);
        let _ = BringWindowToTop(target);
        let _ = SetForegroundWindow(target);
        let _ = SendInput(&[up], size_of::<INPUT>() as i32);
    }
}

#[cfg(not(windows))]
pub(crate) mod foreground {
    pub fn current() -> isize {
        0
    }
    pub fn exists(_handle: isize) -> bool {
        false
    }
    pub fn bring_back(_handle: isize) -> bool {
        false
    }
    pub fn force_to_front(_handle: isize, _keep_topmost: bool) -> bool {
        false
    }
}

/// Given by the uninstaller (installer-hooks.nsh), which cannot remove what needs administrator rights.
const UNINSTALL: &str = "--uninstall";
/// The same without anyone in front of the screen: only what Windows removes without asking.
const UNINSTALL_QUIET: &str = "--uninstall-quiet";

/// Removes what Vesper left in Windows outside its own folder. Its entry in `Run` is known to the uninstaller.
fn leave_this_pc() {
    let _ = autostart::give_desk_back_at_next_start(false);
    autostart::forget();
    quiet_windows::give_back_now();
    if let Err(err) = admin_games::forget_all() {
        logs::error(format!("Autorisations des jeux non retirées : {err}"));
    }
}

pub fn run() {
    logs::record_panics();
    let cli_args: Vec<String> = std::env::args().collect();
    if update_screen::run_if_asked(&cli_args) {
        return;
    }
    if cli_args.iter().any(|arg| arg == UNINSTALL) {
        leave_this_pc();
        return;
    }
    if cli_args.iter().any(|arg| arg == UNINSTALL_QUIET) {
        autostart::forget();
        return;
    }
    let initial_cli = parse_cli_action(&cli_args).at_session_start(autostart::current_mode);
    if matches!(initial_cli, CliAction::Tv | CliAction::Foreground) {
        update_screen::cover_the_opening();
    }
    let start_in_tray = matches!(initial_cli, CliAction::Tray | CliAction::Desktop);
    let (mut persisted, loaded_from) = load_state();
    official::set_language(match persisted.language.as_str() {
        "" => lang::of_windows(),
        chosen => chosen,
    });
    SETTINGS_FROM_BACKUP.store(
        loaded_from == settings::LoadedFrom::Backup,
        Ordering::SeqCst,
    );
    logs::info(format!("Vesper {} démarre", env!("CARGO_PKG_VERSION")));
    if loaded_from == settings::LoadedFrom::Backup {
        logs::error("Réglages illisibles : la copie de secours est utilisée");
    }
    if settings::migrate_profile(&mut persisted.global_profile, hardware::find_display_by_gdi_name) {
        let _ = save_state(&persisted);
    }
    sync_autostart_fields(&mut persisted.global_profile);

    let sgdb_key = persisted.global_profile.steamgriddb_api_key.clone();
    haptics::set_enabled(persisted.global_profile.menu_vibrations);
    haptics::set_dualsense_effects_enabled(persisted.global_profile.dualsense_effects);
    discord_rpc::configure(&persisted.global_profile);
    let at_start = persisted.global_profile.clone();

    let app = tauri::Builder::default()
        .register_asynchronous_uri_scheme_protocol(
            artwork_protocol::SCHEME,
            artwork_protocol::handle_protocol_request,
        )
        .register_asynchronous_uri_scheme_protocol(clips::SCHEME, clips::handle_clip_protocol)
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            match parse_cli_action(&args).at_session_start(autostart::current_mode) {
                CliAction::Stream => {
                    let app_handle = app.clone();
                    tauri::async_runtime::spawn_blocking(move || {
                        let _ = activate_stream_mode_internal(&app_handle);
                    });
                }
                CliAction::Desktop | CliAction::DeskBack => {
                    let app_handle = app.clone();
                    tauri::async_runtime::spawn_blocking(move || {
                        let _ = restore_desktop_internal(&app_handle, true);
                    });
                }
                CliAction::Tray => {}
                CliAction::Focus => {
                    show_vesper_fullscreen(app, false);
                }
                CliAction::Foreground => {
                    show_vesper_fullscreen(app, true);
                }
                CliAction::Tv => open_on_tv(app.clone()),
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(page_store::init(&persisted.page))
        .on_page_load(|webview, page| {
            if webview.label() == "tv" && page.event() == tauri::webview::PageLoadEvent::Finished {
                PAGE_LOADED.store(true, Ordering::SeqCst);
            }
        });
    let app = if app_update::is_configured() {
        app.plugin(tauri_plugin_updater::Builder::new().build())
    } else {
        app
    };
    let app = app
        .manage(AppState {
            persisted: Mutex::new(persisted),
            library: Arc::new(Mutex::new(LibraryPayload {
                games: Vec::new(),
                stores: Vec::new(),
                playnite_installed: false,
                playnite_path: None,
                arrivals: Default::default(),
            })),
            library_ready: Arc::new(OnceLock::new()),
            library_scanned: Arc::new(OnceLock::new()),
            tv_mode_active: AtomicBool::new(false),
            stream_mode_active: AtomicBool::new(false),
            transition_in_progress: AtomicBool::new(false),
            active_game_title: Mutex::new(None),
            external_game: Mutex::new(None),
            open_media: Mutex::new(Vec::new()),
            game_window: AtomicIsize::new(0),
            launching: AtomicBool::new(false),
            last_launch: Mutex::new(None),
            launch_target: Mutex::new(None),
            watchdog: Arc::new(WatchdogState::new()),
        })
        .setup(move |app| {
            // Here and not earlier: a second Vesper has already left, the first one must not be replaced
            if !matches!(initial_cli, CliAction::Stream) && app_update::install_kept_at_start(!start_in_tray) {
                std::process::exit(0);
            }
            // What a crash on the TV may have left behind
            quiet_windows::follow(false);
            let _ = tray::setup_tray(app.handle());
            if let Some(win) = app.get_webview_window("tv") {
                rest::follow(&win);
            }
            discord_rpc::start(app.handle());
            if start_in_tray {
                if let Some(win) = app.get_webview_window("tv") {
                    let _ = win.hide();
                }
            } else if matches!(initial_cli, CliAction::Tv) {
                open_on_tv(app.handle().clone());
            } else {
                let start_foreground = matches!(initial_cli, CliAction::Foreground);
                show_vesper_fullscreen(app.handle(), start_foreground);
                if start_foreground {
                    // During Windows login, Explorer and other startup apps can briefly steal focus.
                    let fg_app = app.handle().clone();
                    OPENING.store(true, Ordering::SeqCst);
                    std::thread::spawn(move || {
                        let since = std::time::Instant::now();
                        while since.elapsed() < DESK_PATIENCE && !is_desk_there() {
                            std::thread::sleep(Duration::from_millis(100));
                        }
                        for delay_ms in [350u64, 900u64] {
                            std::thread::sleep(Duration::from_millis(delay_ms));
                            if play::is_playing() {
                                break;
                            }
                            let visible = fg_app
                                .get_webview_window("tv")
                                .and_then(|w| w.is_visible().ok())
                                .unwrap_or(false);
                            if !visible {
                                break;
                            }
                            show_vesper_fullscreen(&fg_app, true);
                        }
                        OPENING.store(false, Ordering::SeqCst);
                        std::thread::sleep(Duration::from_millis(800));
                        stay_in_front_while_the_session_opens(&fg_app);
                    });
                }
            }
            if matches!(initial_cli, CliAction::Stream) {
                let app_handle = app.handle().clone();
                tauri::async_runtime::spawn_blocking(move || {
                    let _ = activate_stream_mode_internal(&app_handle);
                });
            } else if matches!(initial_cli, CliAction::Desktop) {
                let app_handle = app.handle().clone();
                tauri::async_runtime::spawn_blocking(move || {
                    let _ = restore_desktop_internal(&app_handle, true);
                });
            }
            std::thread::spawn(autostart::leave_the_queue);
            relieve_update_screen(app.handle().clone());
            gamepad::spawn_gamepad_listener(app.handle().clone());
            hotkeys::start(app.handle().clone(), &at_start);
            let audio_app = app.handle().clone();
            audio::on_late_switch(move |late| {
                if late.ok {
                    logs::info(format!("Son : {}", late.message));
                } else {
                    logs::error(format!("Son : {}", late.message));
                }
                if !gamepad::is_vesper_foreground() {
                    overlay::notify(
                        &audio_app,
                        overlay::OverlayNotification::new(
                            if late.ok { "audio" } else { "error" },
                            tr!("Sortie audio"),
                        )
                        .body(&late.message),
                    );
                }
                let _ = audio_app.emit("vesper://tv-audio", late);
            });
            overlay::prewarm(app.handle().clone());
            overlay::start_monitors(app.handle().clone());
            outside_game::start(app.handle().clone());
            tv_watch::start(app.handle().clone());
            desk_watch::start(app.handle().clone());
            updates::start(app.handle().clone());
            commands::clips::configure_clips(app.handle());
            commands::system::spawn_first_scan(app.handle().clone(), sgdb_key.clone());
            covers::start_auto_refresh(app.handle().clone());
            app_update::start_background_check(app.handle().clone());
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() != "tv" {
                return;
            }
            match event {
                WindowEvent::CloseRequested { api, .. } => {
                    api.prevent_close();
                    let app_handle = window.app_handle().clone();
                    let state = app_handle.state::<AppState>();
                    if state.tv_mode_active.load(Ordering::SeqCst) {
                        tauri::async_runtime::spawn_blocking(move || {
                            let _ = restore_desktop_internal(&app_handle, true);
                        });
                    } else if !state.transition_in_progress.load(Ordering::SeqCst) {
                        over_game::clear_desktop_overlay(&app_handle);
                        let _ = window.set_fullscreen(false);
                        let _ = window.hide();
                    }
                }
                WindowEvent::Focused(false) => {
                    let app_handle = window.app_handle();
                    let state = app_handle.state::<AppState>();
                    if !state.tv_mode_active.load(Ordering::SeqCst)
                        && !state.transition_in_progress.load(Ordering::SeqCst)
                        && over_game::desktop_overlay_ready_to_blur()
                    {
                        over_game::stop();
                        if over_game::dismiss_desktop_overlay(app_handle) {
                            let _ = app_handle.emit_to("tv", "vesper://desktop-overlay-dismissed", ());
                        }
                    }
                }
                _ => {}
            }
        })
        .invoke_handler(guard_overlay_ipc(tauri::generate_handler![
            commands::system::get_bootstrap_state,
            commands::system::scanned_library,
            commands::system::rescan_library,
            commands::system::look_for_games,
            commands::system::refresh_hardware,
            commands::system::system_battery,
            commands::system::get_brightness,
            commands::system::set_brightness,
            commands::system::app_update_status,
            commands::system::check_app_update,
            commands::system::install_app_update,
            commands::tv::save_global_profile,
            commands::artwork::save_steamgriddb_key,
            commands::artwork::open_steamgriddb_page,
            commands::artwork::paste_steamgriddb_key,
            commands::artwork::list_sgdb_artworks,
            commands::artwork::apply_sgdb_artwork,
            commands::artwork::pick_local_artwork,
            commands::artwork::want_square_covers,
            commands::artwork::take_missing_covers,
            commands::pictures::pick_picture,
            commands::pictures::save_avatar_picture,
            commands::pictures::save_banner_picture,
            commands::pictures::save_wallpaper_picture,
            commands::themes::theme_catalog,
            commands::themes::refresh_theme_catalog,
            commands::themes::bring_wallpaper,
            commands::transfer::save_page,
            commands::transfer::export_settings,
            commands::transfer::pick_settings_file,
            commands::transfer::import_settings,
            commands::artwork::reset_game_artwork,
            commands::artwork::game_theme_audio,
            commands::artwork::pick_game_theme_audio,
            commands::game::game_launch,
            commands::game::set_game_arguments,
            commands::game::pick_game_program,
            commands::game::clear_game_program,
            commands::game::resumable_game,
            commands::media_apps::open_media_apps,
            commands::game::pc_has_slept,
            commands::game::resume_game,
            commands::game::leave_launch,
            commands::game::over_game_state,
            commands::game::dismiss_desktop_overlay,
            commands::game::show_launcher,
            commands::game::close_game,
            commands::game::pad_battery,
            commands::game::pad_levels,
            commands::game::pad_conflicts,
            commands::game::pad_test,
            commands::game::game_trailer,
            commands::game::game_media,
            commands::game::active_session_info,
            commands::game::pad_haptic,
            commands::game::pad_dualsense_lightbar,
            commands::game::storage_overview,
            commands::game::drive_space,
            commands::game::game_disk_size,
            commands::game::open_game_folder,
            commands::game::game_moments,
            commands::game::forget_moments,
            commands::game::open_launcher,
            commands::game::open_own_launcher,
            commands::game::installed_launchers,
            commands::game::open_download_page,
            commands::game::uninstall_game,
            commands::game::open_pcgamingwiki,
            commands::game::save_year_review_png,
            commands::game::set_pointer,
            commands::clips::clips_status,
            commands::clips::clips_list,
            commands::clips::clips_place,
            commands::clips::clips_choose_folder,
            commands::clips::clips_default_folder,
            commands::clips::clip_save,
            commands::clips::clip_screenshot,
            commands::clips::clip_delete,
            commands::clips::clip_trim,
            commands::clips::clip_reveal,
            commands::game::play_time,
            commands::game::pad_turn_off,
            commands::durations::durations_known,
            commands::durations::game_duration,
            commands::durations::save_igdb_account,
            commands::durations::open_howlongtobeat,
            commands::durations::save_collections,
            commands::players::save_player,
            commands::players::switch_player,
            commands::players::open_player,
            commands::players::set_player_code,
            commands::players::forget_player_code,
            commands::players::remove_player,
            commands::players::save_layout,
            commands::players::save_game_meta,
            commands::players::import_game_meta,
            commands::sound::get_volume,
            commands::sound::change_volume,
            commands::sound::toggle_mute,
            commands::sound::sound_mixer,
            commands::sound::sound_app_volume,
            commands::sound::sound_app_mute,
            commands::sound::sound_select_output,
            commands::game::game_updates,
            commands::game::open_store_downloads,
            commands::music::music_state,
            commands::music::music_open,
            commands::music::music_control,
            commands::music::music_volume,
            commands::music::music_lyrics,
            commands::music::spotify_account,
            commands::music::spotify_set_client_id,
            commands::music::spotify_connect,
            commands::music::spotify_cancel,
            commands::music::spotify_disconnect,
            commands::music::spotify_playlists,
            commands::music::spotify_play,
            commands::emulation::emulation_search,
            commands::emulation::save_emulation,
            commands::emulation::pick_emulator,
            commands::system::power_action,
            commands::system::power_timer,
            commands::system::set_power_timer,
            commands::system::start_idle_sleep,
            commands::system::cancel_power_timer,
            commands::system::quit_vesper,
            commands::system::open_logs,
            commands::system::pro_status,
            commands::system::pro_activate,
            commands::system::pro_deactivate,
            commands::system::problem_report,
            commands::system::open_report_page,
            commands::system::until_uncovered,
            commands::system::sign_in_state,
            commands::system::open_sign_in,
            commands::system::set_opens_at_once,
            commands::system::set_asks_on_waking,
            commands::system::log_frontend_error,
            commands::system::set_app_locale,
            commands::system::discord_set_screen,
            commands::bluetooth::bluetooth_list,
            commands::bluetooth::bluetooth_scan,
            commands::bluetooth::bluetooth_connect,
            commands::bluetooth::bluetooth_disconnect,
            commands::bluetooth::bluetooth_pair,
            commands::bluetooth::bluetooth_remove,
            commands::bluetooth::open_bluetooth_settings,
            commands::media_apps::media_apps_list,
            commands::media_apps::launch_media_app,
            commands::media_apps::save_media_app_url,
            commands::media_apps::save_media_site,
            commands::media_apps::remove_media_site,
            commands::system::overlay_ready,
            commands::media_apps::app_keyboard_ready,
            commands::media_apps::app_keyboard_input,
            commands::system::test_overlay_notification,
            commands::tv::save_game_tv_override,
            commands::tv::activate_tv_mode,
            commands::tv::keep_tv_settings,
            commands::tv::activate_stream_mode,
            commands::tv::stream_sunshine_commands,
            commands::tv::restore_desktop_now,
            commands::system::hide_to_tray,
            commands::game::launch_installed_game,
            commands::game::admin_access,
            commands::game::set_admin_access,
            commands::library::owned_games,
            commands::library::install_owned_game,
            commands::library::game_pass_plan,
            commands::library::game_pass_games,
            commands::library::open_game_pass_page,
            commands::library::free_games,
            commands::library::open_free_game_page,
            commands::library::deals,
            commands::library::deal_logos,
            commands::library::deal_prices,
            commands::library::open_deal_page,
            commands::gfn::gfn_installed,
            commands::gfn::gfn_games,
            commands::gfn::launch_gfn_game,
            commands::luna::luna_games,
            commands::luna::launch_luna_game,
            commands::xcloud::xcloud_games,
            commands::xcloud::launch_xcloud_game,
            commands::library::pick_game_file,
            commands::library::pick_cover_image,
            commands::library::pick_watched_folder,
            commands::library::add_manual_game,
            commands::library::add_manual_games_batch,
            commands::library::update_manual_game,
            commands::library::remove_manual_game,
            commands::library::set_game_hidden,
            commands::library::set_game_favorite,
            commands::library::set_game_title,
            commands::game::game_screen_rate,
            commands::achievements::achievements_overview,
            commands::achievements::game_achievements,
            commands::achievements::save_retro_account,
            commands::achievements::save_xbox_account,
            commands::achievements::save_epic_account,
            commands::achievements::ea_sign_in,
            commands::achievements::ea_sign_out,
            commands::library::unhide_all_games,
            commands::library::add_watched_folder,
            commands::library::remove_watched_folder,
            commands::library::scan_watched_folder,
        ]))
        .build(tauri::generate_context!())
        .expect("error while building Vesper");

    app.run(|app_handle, event| {
        if let RunEvent::Exit = event {
            discord_rpc::shutdown();
            let state = app_handle.state::<AppState>();
            if state.tv_mode_active.load(Ordering::SeqCst) {
                if let Err(e) = restore_desktop_snapshot() {
                    logs::error(format!("Bureau non rendu en quittant : {e}"));
                }
            }
            quiet_windows::give_back_now();
            logs::info("Vesper se ferme");
            app_update::apply_pending_on_exit();
        }
    });
}

/// Security boundary: the windows shown over other apps can only call their own few commands.
fn may_call(window: &str, command: &str) -> bool {
    match window {
        overlay::OVERLAY_LABEL => matches!(command, "overlay_ready" | "log_frontend_error"),
        app_keyboard::LABEL => matches!(
            command,
            "app_keyboard_ready" | "app_keyboard_input" | "log_frontend_error"
        ),
        _ => true,
    }
}

fn guard_overlay_ipc<R: tauri::Runtime>(
    handler: impl Fn(tauri::ipc::Invoke<R>) -> bool + Send + Sync + 'static,
) -> impl Fn(tauri::ipc::Invoke<R>) -> bool + Send + Sync + 'static {
    move |invoke| {
        if !may_call(invoke.message.webview().label(), invoke.message.command()) {
            invoke
                .resolver
                .reject(lang::technical("Commande non autorisée depuis cette fenêtre."));
            return true;
        }
        handler(invoke)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_game_to_resume_is_known_in_every_mode() {
        let game = || Some("Jeu".to_string());
        assert_eq!(title_to_resume(None, false, game), game());
        assert_eq!(title_to_resume(Some("Autre".into()), false, game), Some("Autre".into()));
        // On the TV, the home screen is back before the session is over
        assert_eq!(title_to_resume(None, true, game), None);
    }

    /// Read by `openMenuFromGame` in quick-menu.js.
    #[test]
    fn holding_ps_tells_the_menu_which_page_to_open() {
        let event = |page| {
            let event = GuideEvent { title: Some("Jeu".into()), over_game: true, desktop_overlay: false, page };
            serde_json::to_value(event).unwrap()
        };
        assert_eq!(
            event(Some("switcher")),
            serde_json::json!({ "title": "Jeu", "over_game": true, "desktop_overlay": false, "page": "switcher" })
        );
        assert!(event(None)["page"].is_null());
    }

    #[test]
    fn windows_over_other_apps_can_only_call_their_own_commands() {
        assert!(may_call("tv", "launch_installed_game"));
        assert!(may_call("overlay", "overlay_ready") && may_call("keyboard", "app_keyboard_input"));
        assert!(may_call("keyboard", "app_keyboard_ready") && may_call("keyboard", "log_frontend_error"));
        for (window, command) in [
            ("overlay", "app_keyboard_input"),
            ("overlay", "launch_installed_game"),
            ("keyboard", "launch_installed_game"),
        ] {
            assert!(!may_call(window, command), "{window} {command}");
        }
    }

    #[test]
    fn launch_tv_action_respects_tv_state_requested_mode_and_overrides() {
        // On Desktop: stay on desktop unless TV launch is explicitly requested
        assert_eq!(
            decide_launch_tv_action(false, false, false),
            LaunchTvAction::KeepDesktop
        );
        assert_eq!(
            decide_launch_tv_action(false, false, true),
            LaunchTvAction::KeepDesktop
        );
        assert_eq!(
            decide_launch_tv_action(false, true, false),
            LaunchTvAction::ActivateTvAndLaunch
        );
        assert_eq!(
            decide_launch_tv_action(false, true, true),
            LaunchTvAction::ActivateTvAndLaunch
        );

        // Already in TV mode: never re-activate, apply override only when present
        assert_eq!(
            decide_launch_tv_action(true, false, false),
            LaunchTvAction::KeepCurrentTv
        );
        assert_eq!(
            decide_launch_tv_action(true, true, false),
            LaunchTvAction::KeepCurrentTv
        );
        assert_eq!(
            decide_launch_tv_action(true, false, true),
            LaunchTvAction::ApplyGameOverride
        );
        assert_eq!(
            decide_launch_tv_action(true, true, true),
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

    #[test]
    fn cli_action_parses_stream_moonlight_and_desktop_flags() {
        assert_eq!(
            parse_cli_action(&["vesper.exe".to_string(), "--stream".to_string()]),
            CliAction::Stream
        );
        assert_eq!(
            parse_cli_action(&["vesper.exe".to_string(), "--moonlight".to_string()]),
            CliAction::Stream
        );
        assert_eq!(
            parse_cli_action(&["vesper.exe".to_string(), "--desktop".to_string()]),
            CliAction::Desktop
        );
        assert_eq!(
            parse_cli_action(&["vesper.exe".to_string(), "--tray".to_string()]),
            CliAction::Tray
        );
        assert_eq!(
            parse_cli_action(&["vesper.exe".to_string(), "--foreground".to_string()]),
            CliAction::Foreground
        );
        assert!(should_focus_on_second_instance(&[
            "vesper.exe".to_string(),
            "--foreground".to_string()
        ]));
        assert_eq!(
            parse_cli_action(&["vesper.exe".to_string()]),
            CliAction::Focus
        );
    }

    #[test]
    fn at_the_start_of_a_session_the_tv_wins_over_the_desk() {
        use autostart::AutostartMode;
        let args = |flag: &str| parse_cli_action(&["vesper.exe".to_string(), flag.to_string()]);
        assert_eq!(args("--tv"), CliAction::Tv);
        assert_eq!(args(autostart::DESK_BACK).at_session_start(|| AutostartMode::Tv), CliAction::Tv);
        for mode in [AutostartMode::Disabled, AutostartMode::Tray, AutostartMode::Foreground] {
            assert_eq!(args(autostart::DESK_BACK).at_session_start(|| mode), CliAction::Desktop);
        }
        // Sunshine asks for the desk: that is not the start of a session
        assert_eq!(args("--desktop").at_session_start(|| AutostartMode::Tv), CliAction::Desktop);
    }

    #[test]
    fn stream_profile_builds_effective_profile_and_desktop_exclusion() {
        let mut gp = GlobalTvProfile::default();
        assert!(gp.for_stream().is_err());
        assert_eq!(gp.excluded_desktop_display(), None);

        gp.stream_profile.target_display = r"\\?\DISPLAY#VDD0001#1".to_string();
        gp.stream_profile.resolution = "2560x1440".to_string();
        gp.stream_profile.refresh_hz = 120;
        gp.stream_profile.hdr_mode = "on".to_string();
        gp.stream_profile.turn_off_desk_screens = true;
        gp.stream_profile.exclude_from_desktop = true;

        assert_eq!(
            gp.excluded_desktop_display(),
            Some(r"\\?\DISPLAY#VDD0001#1")
        );
        let eff = gp.for_stream().expect("configured stream display");
        assert_eq!(eff.target_display, r"\\?\DISPLAY#VDD0001#1");
        assert!(eff.is_stream() && !gp.is_stream());
        assert_eq!(eff.multi_monitor_mode, "tv_only");
        assert_eq!(eff.resolution, "2560x1440");
        assert_eq!(eff.refresh_hz, 120);
        assert_eq!(eff.hdr_mode, "on");

        gp.stream_profile.exclude_from_desktop = false;
        assert_eq!(gp.excluded_desktop_display(), None);
    }
}
