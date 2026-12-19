pub mod achievements;
pub mod artwork_protocol;
pub mod audio;
pub mod autostart;
pub mod clips;
pub mod covers;
pub mod displays;
pub mod emulation;
pub mod gamepad;
pub mod haptics;
pub mod hardware;
pub mod hotkeys;
pub mod launch;
pub mod lyrics;
pub mod media;
pub mod mixer;
pub mod official;
pub mod play;
pub mod playstation;
pub mod pointer;
pub mod power;
pub mod running_game;
pub mod settings;
pub mod spotify;
pub mod stores;
pub mod switcher;
pub mod tray;
pub mod tv_watch;
pub mod updates;
pub mod volume;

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
    apply_hidden_ids, launch_game_target, populate_game_covers, recompute_store_summaries,
    apply_custom_titles, refresh_emulated,
    scan_all_stores, sort_games_in_place, LibraryPayload,
};
use switcher::{
    enter_tv_mode, has_pending_recovery_snapshot, normalize_windows_path, restore_desktop_snapshot,
    spawn_game_watchdog, TvModeStatus, WatchTarget, WatchdogPhase, WatchdogState,
};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WindowEvent};
use tauri_plugin_dialog::DialogExt;

pub struct AppState {
    pub persisted: Mutex<PersistedState>,
    pub library: Arc<Mutex<LibraryPayload>>,
    /// Set once the games have been looked for, in the background, at startup
    pub library_ready: Arc<OnceLock<()>>,
    pub tv_mode_active: AtomicBool,
    pub transition_in_progress: AtomicBool,
    pub active_game_title: Mutex<Option<String>>,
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
    pub hardware: HardwareSnapshot,
    pub settings: PersistedState,
    pub tv_status: TvModeStatus,
    pub hotkey_warning: Option<String>,
    pub pad_brand: Option<&'static str>,
    pub emulation_systems: Vec<EmulationSystem>,
    /// The settings file was damaged: an earlier copy is in use
    pub settings_from_backup: bool,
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
        .map(|(id, name)| EmulationSystem { id, name })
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

/// The game is no longer followed; the interface is told.
pub(crate) fn forget_active_game(app: &AppHandle) {
    clear_active_game_title(app);
    let status = current_tv_status(&app.state::<AppState>(), Vec::new());
    let _ = app.emit("vesper://tv-state", status);
}

pub(crate) fn emit_tv_error(app: &AppHandle, message: &str) {
    let _ = app.emit(
        "vesper://tv-error",
        TvErrorEvent {
            message: message.to_string(),
        },
    );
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
        TransitionGuard::try_acquire(&state.transition_in_progress, app, "Passage sur la Télé…")?;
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
    position_window_on_tv(app, &profile);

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
/// When the TV is gone, the desk is given back instead.
pub fn return_to_tv_home_internal(app: &AppHandle, note: String) -> Result<TvModeStatus, String> {
    let state = app.state::<AppState>();
    clear_active_game_title(app);

    let guard = TransitionGuard::try_acquire(
        &state.transition_in_progress,
        app,
        "Retour à l’accueil Télé…",
    )?;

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

    if let Some(win) = app.get_webview_window("tv") {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
    }

    match result {
        Ok(mut notes) => {
            notes.insert(0, note);
            let status = current_tv_status(&state, notes);
            let _ = app.emit("vesper://tv-state", status.clone());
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

/// Guide / PS button in TV mode: Vesper comes to the front with its quick menu, a running game keeps running.
pub(crate) fn open_quick_menu(app: &AppHandle) {
    let state = app.state::<AppState>();
    if state.transition_in_progress.load(Ordering::SeqCst) {
        return;
    }
    // The user wants Vesper: a game still starting stays behind
    launch::cancel();
    if !gamepad::is_vesper_foreground() {
        state
            .game_window
            .store(foreground::current(), Ordering::SeqCst);
    }
    bring_vesper_to_front(app);
    let _ = app.emit("vesper://guide-over-game", ());
}

/// Windows may refuse the focus to an application in the background: being on top for a moment gives it.
fn bring_vesper_to_front(app: &AppHandle) {
    let Some(win) = app.get_webview_window("tv") else {
        return;
    };
    let _ = win.show();
    let _ = win.unminimize();
    let _ = win.set_focus();
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(150));
        if gamepad::is_vesper_foreground() {
            return;
        }
        if let Some(win) = app.get_webview_window("tv") {
            let _ = win.set_always_on_top(true);
            let _ = win.set_focus();
            std::thread::sleep(Duration::from_millis(100));
            let _ = win.set_always_on_top(false);
        }
    });
}

/// Refresh rate the running game has lowered the TV to, if it did.
#[tauri::command]
fn game_screen_rate(state: State<'_, AppState>) -> Option<u32> {
    state.watchdog.lowered_hz()
}

/// Window of the running game, 0 when there is none to go back to.
fn running_game_window(state: &AppState) -> isize {
    let Some(target) = state.watchdog.running_target() else {
        return 0;
    };
    match running_game::window(&target) {
        // Not listed among its processes: the window that was in front when Vesper was called
        0 => Some(state.game_window.load(Ordering::SeqCst))
            .filter(|w| foreground::exists(*w))
            .unwrap_or(0),
        found => found,
    }
}

fn bring_game_back(app: &AppHandle) -> bool {
    if !foreground::bring_back(running_game_window(&app.state::<AppState>())) {
        return false;
    }
    if let Some(win) = app.get_webview_window("tv") {
        let _ = win.minimize();
    }
    true
}

/// Title of the game that `resume_game` can bring back.
#[tauri::command]
fn resumable_game(state: State<'_, AppState>) -> Option<String> {
    if running_game_window(&state) == 0 {
        return None;
    }
    state.active_game_title.lock().ok()?.clone()
}

#[tauri::command]
fn resume_game(app: AppHandle) -> Result<(), String> {
    if bring_game_back(&app) {
        Ok(())
    } else {
        Err("Impossible de revenir au jeu : il a peut-être été fermé.".to_string())
    }
}

/// The launch screen was left: the game goes on starting, without coming in front by itself.
#[tauri::command]
fn leave_launch() {
    launch::cancel();
}

/// Shows the game or the launcher that waits for an answer.
#[tauri::command(async)]
fn show_launcher(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let target = state.launch_target.lock().ok().and_then(|t| t.clone());
    if launch::show_what_waits(target) {
        // Refused when it is the game itself
        let _ = pointer::set_active(&app, true);
        Ok(())
    } else {
        Err("Aucune fenêtre à afficher pour le moment.".to_string())
    }
}

/// Returns false when the game is still there, e.g. because it asks whether to save.
#[tauri::command]
async fn close_game(force: bool, app: AppHandle) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let watchdog = Arc::clone(&app.state::<AppState>().watchdog);
        let Some(target) = watchdog.running_target() else {
            return Ok(true);
        };
        watchdog.set_closing(true);
        let closed = if force {
            running_game::kill(&target).map(|_| true)
        } else {
            Ok(running_game::close(&target))
        };
        if closed != Ok(true) {
            watchdog.set_closing(false);
        }
        closed
    })
    .await
    .map_err(|e| format!("Erreur tâche interne : {e}"))?
}

#[tauri::command]
fn pad_battery() -> Option<playstation::PadBattery> {
    playstation::battery()
}

/// Small vibration of the menus.
#[tauri::command]
fn pad_haptic(kind: String) {
    if let Some(kind) = haptics::Haptic::from_name(&kind) {
        haptics::play(kind);
    }
}

/// Game whose last seconds are kept, to save them as a clip. The first one shown keeps its place.
static RECORDED: Mutex<Option<String>> = Mutex::new(None);

pub(crate) fn record_game(app: &AppHandle, title: &str, monitor: isize) {
    let mut recorded = RECORDED.lock().unwrap_or_else(|e| e.into_inner());
    if recorded.as_deref().is_some_and(|t| t != title) {
        return;
    }
    if recorded.is_none() {
        // The game is there: the controller belongs to it
        let _ = pointer::set_active(app, false);
    }
    *recorded = Some(title.to_string());
    clips::set_active(true, Some(title.to_string()), Some(monitor));
}

pub(crate) fn stop_recording(title: &str) {
    let mut recorded = RECORDED.lock().unwrap_or_else(|e| e.into_inner());
    if recorded.as_deref() == Some(title) {
        *recorded = None;
        clips::set_active(false, None, None);
    }
}

/// Starting and stopping the recording takes a moment: never on the thread of the interface.
fn configure_clips(app: &AppHandle) {
    static ORDER: Mutex<()> = Mutex::new(());
    let app = app.clone();
    std::thread::spawn(move || {
        let _order = ORDER.lock().unwrap_or_else(|e| e.into_inner());
        let Ok(profile) = app
            .state::<AppState>()
            .persisted
            .lock()
            .map(|p| p.global_profile.clone())
        else {
            return;
        };
        clips::configure(clips::ClipOptions {
            enabled: profile.clips_enabled,
            seconds: profile.clips_seconds,
            height: profile.clips_height,
            folder: clips_folder(&app),
            ..Default::default()
        });
    });
}

fn clips_folder(app: &AppHandle) -> std::path::PathBuf {
    app.path()
        .video_dir()
        .map(|videos| videos.join("Vesper"))
        .unwrap_or_else(|_| clips::ClipOptions::default().folder)
}

/// Create held during a game. Nothing is drawn over the game: a sound tells how it went.
pub(crate) fn save_clip_in_game(app: &AppHandle) {
    let app = app.clone();
    // Waits for a recording that is starting: not on the thread that reads the controller
    std::thread::spawn(move || {
        let recording = RECORDED.lock().is_ok_and(|recorded| recorded.is_some());
        let enabled = app
            .state::<AppState>()
            .persisted
            .lock()
            .is_ok_and(|p| p.global_profile.clips_enabled);
        if !recording || !enabled {
            return;
        }
        let saved = clips::save_clip();
        volume::notify(saved.is_ok());
        let _ = app.emit("vesper://clip", saved);
    });
}

#[tauri::command(async)]
fn clips_status() -> clips::ClipStatus {
    clips::status()
}

#[tauri::command(async)]
fn clips_list(app: AppHandle) -> Vec<clips::Clip> {
    clips::list(&clips_folder(&app))
}

#[tauri::command(async)]
fn clip_save() -> Result<clips::Clip, String> {
    clips::save_clip()
}

/// The game has to be back on screen first: the picture is the one of the whole screen.
#[tauri::command(async)]
fn clip_screenshot(app: AppHandle) -> Result<clips::Clip, String> {
    if !bring_game_back(&app) {
        return Err("Impossible de revenir au jeu : il a peut-être été fermé.".to_string());
    }
    std::thread::sleep(Duration::from_millis(900));
    if gamepad::is_vesper_foreground() {
        return Err("Le jeu n’est pas revenu à l’écran : rien n’a été enregistré.".to_string());
    }
    let saved = clips::screenshot();
    volume::notify(saved.is_ok());
    saved
}

#[tauri::command(async)]
fn clip_delete(id: String, app: AppHandle) -> Result<(), String> {
    clips::delete(&clips_folder(&app), &id)
}

#[tauri::command(async)]
fn clip_reveal(id: String, app: AppHandle) -> Result<(), String> {
    clips::reveal(&clips_folder(&app), &id)
}

#[tauri::command(async)]
fn play_time() -> play::PlayTime {
    play::play_time()
}

/// The controller moves the mouse in the windows of the launchers, until Vesper or a game is back.
#[tauri::command(async)]
fn set_pointer(on: bool, app: AppHandle) -> Result<bool, String> {
    pointer::set_active(&app, on)?;
    Ok(pointer::is_active())
}

#[derive(Serialize)]
struct MusicState {
    installed: bool,
    now: Option<media::NowPlaying>,
    volume: Option<u32>,
}

impl MusicState {
    fn read() -> Self {
        Self {
            installed: media::is_installed(),
            now: media::now_playing(),
            volume: media::app_volume(),
        }
    }

    /// Spotify takes a moment to report what it was just asked.
    fn read_soon() -> Self {
        std::thread::sleep(Duration::from_millis(250));
        Self::read()
    }
}

/// Starts Spotify behind Vesper, which stays in front of the window that appears.
fn open_spotify(app: &AppHandle) -> Result<(), String> {
    media::open()?;
    let app = app.clone();
    std::thread::spawn(move || {
        for _ in 0..40 {
            std::thread::sleep(Duration::from_millis(200));
            if media::is_spotify_window(foreground::current()) {
                focus_vesper(&app);
            }
        }
    });
    Ok(())
}

fn focus_vesper(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("tv") {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
    }
}

#[tauri::command(async)]
fn music_state() -> MusicState {
    MusicState::read()
}

#[tauri::command(async)]
fn music_open(app: AppHandle) -> Result<MusicState, String> {
    open_spotify(&app)?;
    Ok(MusicState::read_soon())
}

#[tauri::command(async)]
fn music_control(action: String) -> Result<MusicState, String> {
    media::control(&action)?;
    Ok(MusicState::read_soon())
}

#[tauri::command(async)]
fn music_volume(delta: i32) -> Result<MusicState, String> {
    media::change_app_volume(delta)?;
    Ok(MusicState::read())
}

#[tauri::command]
async fn music_lyrics(
    title: String,
    artist: String,
    album: String,
    duration_ms: u64,
) -> Result<lyrics::LyricsResult, String> {
    tauri::async_runtime::spawn_blocking(move || lyrics::fetch(&title, &artist, &album, duration_ms))
        .await
        .map_err(|e| format!("Erreur tâche interne : {e}"))
}

#[derive(Serialize)]
struct SpotifyAccount {
    #[serde(flatten)]
    account: spotify::Account,
    redirect_uri: &'static str,
}

impl From<spotify::Account> for SpotifyAccount {
    fn from(account: spotify::Account) -> Self {
        Self {
            account,
            redirect_uri: spotify::REDIRECT_URI,
        }
    }
}

#[tauri::command(async)]
fn spotify_account() -> SpotifyAccount {
    spotify::account().into()
}

#[tauri::command(async)]
fn spotify_set_client_id(id: String) -> Result<SpotifyAccount, String> {
    spotify::set_client_id(&id).map(Into::into)
}

/// Waits for the user in the browser, for a few minutes at most.
#[tauri::command]
async fn spotify_connect(app: AppHandle) -> Result<SpotifyAccount, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let account = spotify::connect()?;
        focus_vesper(&app);
        Ok(account.into())
    })
    .await
    .map_err(|e| format!("Erreur tâche interne : {e}"))?
}

#[tauri::command]
fn spotify_cancel() {
    spotify::cancel_connect();
}

#[tauri::command(async)]
fn spotify_disconnect() -> SpotifyAccount {
    spotify::disconnect().into()
}

#[tauri::command]
async fn spotify_playlists() -> Result<Vec<spotify::Playlist>, String> {
    tauri::async_runtime::spawn_blocking(spotify::playlists)
        .await
        .map_err(|e| format!("Erreur tâche interne : {e}"))?
}

#[tauri::command]
async fn spotify_play(uri: String, app: AppHandle) -> Result<MusicState, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if media::now_playing().is_none() {
            open_spotify(&app)?;
        }
        spotify::play(&uri)?;
        Ok(MusicState::read_soon())
    })
    .await
    .map_err(|e| format!("Erreur tâche interne : {e}"))?
}

#[tauri::command(async)]
fn get_volume() -> Result<volume::VolumeState, String> {
    volume::current()
}

#[tauri::command(async)]
fn change_volume(delta: i32) -> Result<volume::VolumeState, String> {
    volume::change(delta)
}

#[tauri::command(async)]
fn toggle_mute() -> Result<volume::VolumeState, String> {
    volume::toggle_mute()
}

#[derive(Serialize)]
struct SoundMixer {
    sessions: Vec<mixer::AppSound>,
    outputs: Vec<mixer::SoundOutput>,
}

/// Volume of each application, and the outputs that can be chosen.
#[tauri::command(async)]
fn sound_mixer(state: State<'_, AppState>) -> Result<SoundMixer, String> {
    let game = state
        .watchdog
        .running_target()
        .and_then(|target| switcher::find_game_pids(&target).first().copied());
    Ok(SoundMixer {
        sessions: mixer::sessions(game)?,
        outputs: mixer::outputs()?,
    })
}

#[tauri::command(async)]
fn sound_app_volume(id: String, delta: i32) -> Result<mixer::AppSound, String> {
    mixer::change(&id, delta)
}

#[tauri::command(async)]
fn sound_app_mute(id: String) -> Result<mixer::AppSound, String> {
    mixer::toggle_mute(&id)
}

/// Until the next change of screen, this output is kept, even when a game closes.
#[tauri::command(async)]
fn sound_select_output(id: String) -> Result<mixer::SoundOutput, String> {
    mixer::select_output(&id)
}

#[tauri::command]
fn game_updates() -> Vec<updates::GameUpdate> {
    updates::current()
}

#[tauri::command(async)]
fn open_store_downloads(store: String) -> Result<(), String> {
    updates::open_downloads(&store)
}

/// Sleep or shutdown. The desk is given back first, so that the PC wakes up on its own screens.
#[tauri::command]
async fn power_action(action: String, app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let run = match action.as_str() {
            "sleep" => power::sleep,
            "shut_down" => power::shut_down,
            _ => return Err("Action inconnue".to_string()),
        };
        if app.state::<AppState>().tv_mode_active.load(Ordering::SeqCst) {
            restore_desktop_internal(&app, false)?;
        }
        run()
    })
    .await
    .map_err(|e| format!("Erreur tâche interne : {e}"))?
}

/// The desk is given back first; if that fails Vesper stays open, so that it can be tried again.
#[tauri::command]
async fn quit_vesper(app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        if app.state::<AppState>().tv_mode_active.load(Ordering::SeqCst) {
            restore_desktop_internal(&app, false)?;
        }
        app.exit(0);
        Ok(())
    })
    .await
    .map_err(|e| format!("Erreur tâche interne : {e}"))?
}

#[cfg(windows)]
mod foreground {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, IsIconic, IsWindow, SetForegroundWindow, ShowWindow, SW_RESTORE,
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
            if IsIconic(hwnd(handle)).as_bool() {
                let _ = ShowWindow(hwnd(handle), SW_RESTORE);
            }
            SetForegroundWindow(hwnd(handle)).as_bool()
        }
    }
}

#[cfg(not(windows))]
mod foreground {
    pub fn current() -> isize {
        0
    }
    pub fn exists(_handle: isize) -> bool {
        false
    }
    pub fn bring_back(_handle: isize) -> bool {
        false
    }
}

/// Looks for new games in the watched folders, without delaying the caller, and tells the interface.
fn spawn_watched_candidates_scan(app: &AppHandle) {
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
fn lower_thread_priority() {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::Threading::{
            GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN,
        };
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN);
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
            settings: persisted,
        })
    })
    .await
    .map_err(|e| format!("Erreur tâche interne : {e}"))?
}

/// Screens and sound outputs as they are now, e.g. after the TV was plugged in or turned on.
#[tauri::command]
async fn refresh_hardware() -> Result<HardwareSnapshot, String> {
    tauri::async_runtime::spawn_blocking(probe_hardware)
        .await
        .map_err(|e| format!("Erreur tâche interne : {e}"))
}

/// What a change of settings must do to a TV that is already on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct TvChange {
    sound: bool,
    /// Resolution, refresh rate, HDR, scaling
    picture: bool,
    /// Which screens are on
    screens: bool,
}

impl TvChange {
    fn between(old: &GlobalTvProfile, new: &GlobalTvProfile) -> Self {
        Self {
            sound: old.audio_device_id != new.audio_device_id,
            picture: (&old.resolution, old.refresh_hz, &old.hdr_mode, old.dpi_scale)
                != (&new.resolution, new.refresh_hz, &new.hdr_mode, new.dpi_scale),
            screens: (&old.target_display, &old.multi_monitor_mode)
                != (&new.target_display, &new.multi_monitor_mode),
        }
    }

    fn merge(self, other: Self) -> Self {
        Self {
            sound: self.sound || other.sound,
            picture: self.picture || other.picture,
            screens: self.screens || other.screens,
        }
    }
}

/// Applies changed settings to the TV, once the user has stopped going through the values.
fn schedule_tv_change(app: &AppHandle, change: TvChange) {
    static PENDING: Mutex<(u64, TvChange)> = Mutex::new((0, TvChange {
        sound: false,
        picture: false,
        screens: false,
    }));

    if change == TvChange::default() || !app.state::<AppState>().tv_mode_active.load(Ordering::SeqCst) {
        return;
    }
    let turn = {
        let mut pending = PENDING.lock().unwrap_or_else(|e| e.into_inner());
        pending.0 += 1;
        pending.1 = pending.1.merge(change);
        pending.0
    };
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(800));
        // Another switch may be going on
        for _ in 0..40 {
            if !app.state::<AppState>().transition_in_progress.load(Ordering::SeqCst) {
                break;
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        let change = {
            let mut pending = PENDING.lock().unwrap_or_else(|e| e.into_inner());
            if pending.0 != turn {
                return;
            }
            std::mem::take(&mut pending.1)
        };
        apply_tv_change(&app, change);
    });
}

fn apply_tv_change(app: &AppHandle, change: TvChange) {
    let state = app.state::<AppState>();
    let Ok(profile) = state.persisted.lock().map(|p| p.global_profile.clone()) else {
        return;
    };
    let tell = |notes| {
        let _ = app.emit("vesper://tv-state", current_tv_status(&state, notes));
    };
    let game_running = state.watchdog.phase() != WatchdogPhase::Idle;

    if game_running || !(change.picture || change.screens) {
        let mut notes = Vec::new();
        if change.sound && state.tv_mode_active.load(Ordering::SeqCst) {
            notes.extend(switcher::apply_tv_audio(&profile));
        }
        if change.picture || change.screens {
            // A game does not like its screen changing under it
            notes.insert(0, "L’image changera à la fermeture du jeu".to_string());
        }
        tell(notes);
        return;
    }

    let Ok(_guard) =
        TransitionGuard::try_acquire(&state.transition_in_progress, app, "Réglage de la Télé…")
    else {
        return;
    };
    if !state.tv_mode_active.load(Ordering::SeqCst) {
        return;
    }
    // Turning desk screens on again, or changing TV, starts from the desk
    let result = if change.screens {
        restore_desktop_snapshot().and_then(|_| {
            state.tv_mode_active.store(false, Ordering::SeqCst);
            enter_tv_mode(&profile, None)
        })
    } else {
        enter_tv_mode(&profile, None)
    };
    match result {
        Ok(notes) => {
            state.tv_mode_active.store(true, Ordering::SeqCst);
            position_window_on_tv(app, &profile);
            tell(notes);
        }
        Err(err) => {
            if !state.tv_mode_active.load(Ordering::SeqCst) {
                if let Some(win) = app.get_webview_window("tv") {
                    let _ = win.set_fullscreen(false);
                }
            }
            tell(Vec::new());
            emit_tv_error(app, &err);
        }
    }
}

#[tauri::command]
fn save_global_profile(
    profile: GlobalTvProfile,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<PersistedState, String> {
    let mut guard = state
        .persisted
        .lock()
        .map_err(|_| "State lock poisoned".to_string())?;

    if guard.global_profile.start_with_windows != profile.start_with_windows {
        autostart::set_autostart(profile.start_with_windows)?;
    }

    let change = TvChange::between(&guard.global_profile, &profile);
    if change.sound {
        mixer::clear_manual_choice();
    }
    guard.global_profile = profile;
    save_state(&guard)?;
    haptics::set_enabled(guard.global_profile.menu_vibrations);
    hotkeys::set_enabled(guard.global_profile.global_hotkeys_enabled);
    configure_clips(&app);
    schedule_tv_change(&app, change);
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
        covers::spawn_artwork_refresh(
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
        let kind = ArtKind::parse(&kind).ok_or_else(|| "Type d'image inconnu.".to_string())?;
        let ev = apply_chosen_artwork(&game_id, kind, &url)?;
        let state = app.state::<AppState>();
        if let Ok(mut lib) = state.library.lock() {
            if let Some(target) = lib.games.iter_mut().find(|g| g.id == game_id) {
                ev.apply_to(target);
                if kind == ArtKind::Poster && target.store_id == "manual" {
                    target.cover_path = None;
                }
            }
        }
        if kind == ArtKind::Poster {
            if let Ok(mut persisted) = state.persisted.lock() {
                if let Some(entry) = persisted.manual_games.iter_mut().find(|m| m.id == game_id) {
                    if entry.cover_path.is_some() {
                        entry.cover_path = None;
                        let _ = save_state(&persisted);
                    }
                }
            }
        }
        let _ = app.emit("vesper://cover-ready", ev.clone());
        Ok(ev)
    })
    .await
    .map_err(|e| format!("Erreur tâche interne : {e}"))?
}

/// Forgets the pictures chosen by hand: the official ones come back, and follow their updates again.
#[tauri::command]
fn reset_game_artwork(app: AppHandle, state: State<'_, AppState>, game_id: String) -> Result<(), String> {
    let key = state
        .persisted
        .lock()
        .map_err(|_| "State lock poisoned".to_string())?
        .global_profile
        .steamgriddb_api_key
        .clone();
    covers::unpin_artwork(&game_id);
    covers::spawn_artwork_refresh(app.clone(), Arc::clone(&state.library), key, false);
    Ok(())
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

/// Impatient presses on the button must not start the game twice.
const SAME_LAUNCH_DELAY: Duration = Duration::from_secs(8);

struct LaunchGuard<'a>(&'a AtomicBool);

impl<'a> LaunchGuard<'a> {
    fn try_acquire(flag: &'a AtomicBool) -> Result<Self, String> {
        if flag.swap(true, Ordering::SeqCst) {
            Err("Un jeu est déjà en train de démarrer…".to_string())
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

fn just_launched(last: Option<&(String, Instant)>, id: &str, now: Instant) -> bool {
    last.is_some_and(|(last_id, at)| last_id == id && now - *at < SAME_LAUNCH_DELAY)
}

#[tauri::command]
async fn launch_installed_game(
    game_id: String,
    target_mode: Option<String>,
    app: AppHandle,
) -> Result<LibraryPayload, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();

        let (target, install_dir, title, is_manual, is_emulated) = {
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
                g.store_id == "manual",
                emulation::is_emulated(&g.store_id),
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
            return Err(format!("{title} est déjà en train de démarrer…"));
        }
        let is_active = state
            .active_game_title
            .lock()
            .is_ok_and(|active| active.as_deref() == Some(title.as_str()));
        if is_active && bring_game_back(&app) {
            launch::already_in_front(&app, &game_id);
            return state
                .library
                .lock()
                .map(|lib| lib.clone())
                .map_err(|_| "Library lock poisoned".to_string());
        }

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
                    "Passage sur la Télé…",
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
                let _ = app.emit("vesper://tv-state", current_tv_status(&state, notes));
            }
            LaunchTvAction::ApplyGameOverride => {
                let _guard = TransitionGuard::try_acquire(
                    &state.transition_in_progress,
                    &app,
                    "Application du profil Télé du jeu…",
                )?;
                if !state.tv_mode_active.load(Ordering::SeqCst) {
                    return Err(
                        "Le PC vient de repasser sur le Bureau : relancez le jeu.".to_string(),
                    );
                }
                keep_chosen_output(&mut global_profile);
                if let Err(err) = enter_tv_mode(&global_profile, game_override.as_ref()) {
                    emit_tv_error(&app, &err);
                    return Err(err);
                }
            }
            LaunchTvAction::KeepCurrentTv | LaunchTvAction::KeepDesktop => {}
        }

        let resolved_exe = match launch_game_target(&target) {
            Ok(exe) => exe,
            Err(launch_err) => {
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
            // The game is a file of another folder: only the emulator can be followed
            Some(exe_path) if is_emulated => WatchTarget::ExactExe(exe_path),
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
        launch::follow(&app, game_id.clone(), title.clone(), watch_target.clone());
        play::follow(&app, game_id.clone(), title.clone(), watch_target.clone());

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
async fn pick_game_file(app: AppHandle) -> Result<Option<PickedGameFile>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let picked = app
            .dialog()
            .file()
            .set_title("Choisir un jeu (.exe ou .lnk)")
            .add_filter("Jeux et raccourcis", &["exe", "lnk"])
            .blocking_pick_file();

        let Some(file_path) = picked else {
            return Ok(None);
        };
        let path_buf = file_path
            .into_path()
            .map_err(|_| "Chemin de fichier non valide.".to_string())?;

        let suggested_title = suggest_title_from_path(&path_buf);
        let (suggested_arguments, suggested_working_dir) = if is_lnk_path(&path_buf) {
            match resolve_lnk_shortcut(&path_buf) {
                Ok(resolved) => (resolved.arguments, resolved.working_dir),
                Err(_) => (None, None),
            }
        } else {
            (None, None)
        };

        Ok(Some(PickedGameFile {
            path: path_buf.to_string_lossy().to_string(),
            suggested_title,
            suggested_arguments,
            suggested_working_dir,
        }))
    })
    .await
    .map_err(|e| format!("Erreur tâche interne : {e}"))?
}

#[tauri::command]
async fn pick_cover_image(app: AppHandle) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let picked = app
            .dialog()
            .file()
            .set_title("Choisir une image de jaquette")
            .add_filter("Images", &["png", "jpg", "jpeg", "webp", "bmp"])
            .blocking_pick_file();

        let Some(file_path) = picked else {
            return Ok(None);
        };
        let path_buf = file_path
            .into_path()
            .map_err(|_| "Chemin d’image non valide.".to_string())?;
        Ok(Some(path_buf.to_string_lossy().to_string()))
    })
    .await
    .map_err(|e| format!("Erreur tâche interne : {e}"))?
}

#[tauri::command]
async fn pick_watched_folder(app: AppHandle) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let picked = app
            .dialog()
            .file()
            .set_title("Choisir un dossier de jeux à analyser")
            .blocking_pick_folder();

        let Some(folder_path) = picked else {
            return Ok(None);
        };
        let path_buf = folder_path
            .into_path()
            .map_err(|_| "Chemin de dossier non valide.".to_string())?;
        Ok(Some(path_buf.to_string_lossy().to_string()))
    })
    .await
    .map_err(|e| format!("Erreur tâche interne : {e}"))?
}

#[tauri::command]
async fn add_manual_game(
    input: ManualGameInput,
    app: AppHandle,
) -> Result<LibrarySettingsUpdate, String> {
    add_manual_games_batch(vec![input], app).await
}

#[tauri::command]
async fn add_manual_games_batch(
    inputs: Vec<ManualGameInput>,
    app: AppHandle,
) -> Result<LibrarySettingsUpdate, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if inputs.is_empty() {
            return Err("Aucun jeu sélectionné.".to_string());
        }

        let mut validated = Vec::with_capacity(inputs.len());
        for raw in &inputs {
            validated.push(validate_manual_game_input(raw)?);
        }

        let state = app.state::<AppState>();
        let mut new_entries = Vec::with_capacity(validated.len());

        let (updated_settings, sgdb_key) = {
            let mut persisted = state
                .persisted
                .lock()
                .map_err(|_| "State lock poisoned".to_string())?;

            for item in validated {
                let existing_ids: Vec<String> = persisted
                    .manual_games
                    .iter()
                    .map(|g| g.id.clone())
                    .collect();
                let id = generate_manual_game_id(&item.title, &existing_ids);
                let entry = ManualGameEntry {
                    id,
                    title: item.title,
                    exe_path: item.exe_path,
                    arguments: item.arguments,
                    working_dir: item.working_dir,
                    cover_path: item.cover_path,
                    install_dir: item.install_dir,
                };
                persisted.manual_games.push(entry.clone());
                new_entries.push(entry);
            }

            save_state(&persisted)?;
            let key = persisted.global_profile.steamgriddb_api_key.clone();
            (persisted.clone(), key)
        };

        let updated_library = {
            let mut lib = state
                .library
                .lock()
                .map_err(|_| "Library lock poisoned".to_string())?;
            for entry in &new_entries {
                let mut detected = manual_entry_to_detected_game(entry);
                populate_game_covers(&mut detected);
                lib.games.push(detected);
            }
            sort_games_in_place(&mut lib.games);
            recompute_store_summaries(&mut lib);
            lib.clone()
        };
        spawn_watched_candidates_scan(&app);

        covers::spawn_artwork_refresh(
            app.clone(),
            Arc::clone(&state.library),
            sgdb_key,
            false,
        );

        Ok(LibrarySettingsUpdate {
            library: updated_library,
            settings: updated_settings,
        })
    })
    .await
    .map_err(|e| format!("Erreur tâche interne : {e}"))?
}

#[tauri::command]
async fn update_manual_game(
    id: String,
    input: ManualGameInput,
    app: AppHandle,
) -> Result<LibrarySettingsUpdate, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let valid = validate_manual_game_input(&input)?;
        let state = app.state::<AppState>();

        let (updated_entry, updated_settings, sgdb_key) = {
            let mut persisted = state
                .persisted
                .lock()
                .map_err(|_| "State lock poisoned".to_string())?;
            let entry = persisted
                .manual_games
                .iter_mut()
                .find(|m| m.id == id)
                .ok_or_else(|| "Jeu manuel introuvable.".to_string())?;
            // The form does not show the install folder: keep it as long as the game is the same file.
            let same_file = normalize_windows_path(&entry.exe_path)
                == normalize_windows_path(&valid.exe_path);
            entry.install_dir = match valid.install_dir {
                None if same_file => entry.install_dir.take(),
                dir => dir,
            };
            entry.title = valid.title;
            entry.exe_path = valid.exe_path;
            entry.arguments = valid.arguments;
            entry.working_dir = valid.working_dir;
            entry.cover_path = valid.cover_path;
            let cloned_entry = entry.clone();
            save_state(&persisted)?;
            let key = persisted.global_profile.steamgriddb_api_key.clone();
            (cloned_entry, persisted.clone(), key)
        };

        let updated_library = {
            let mut lib = state
                .library
                .lock()
                .map_err(|_| "Library lock poisoned".to_string())?;
            covers::recheck_artwork(&updated_entry.id);
            let mut rebuilt = manual_entry_to_detected_game(&updated_entry);
            if let Some(&ts) = updated_settings.local_last_played.get(&updated_entry.id) {
                rebuilt.last_played_unix = ts;
            }
            rebuilt.hidden = updated_settings.hidden_game_ids.contains(&updated_entry.id);
            populate_game_covers(&mut rebuilt);

            if let Some(existing) = lib.games.iter_mut().find(|g| g.id == updated_entry.id) {
                *existing = rebuilt;
            } else {
                lib.games.push(rebuilt);
            }
            sort_games_in_place(&mut lib.games);
            recompute_store_summaries(&mut lib);
            lib.clone()
        };
        spawn_watched_candidates_scan(&app);

        covers::spawn_artwork_refresh(
            app.clone(),
            Arc::clone(&state.library),
            sgdb_key,
            false,
        );

        Ok(LibrarySettingsUpdate {
            library: updated_library,
            settings: updated_settings,
        })
    })
    .await
    .map_err(|e| format!("Erreur tâche interne : {e}"))?
}

#[tauri::command]
async fn remove_manual_game(
    id: String,
    app: AppHandle,
) -> Result<LibrarySettingsUpdate, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();

        let updated_settings = {
            let mut persisted = state
                .persisted
                .lock()
                .map_err(|_| "State lock poisoned".to_string())?;
            let before = persisted.manual_games.len();
            persisted.manual_games.retain(|m| m.id != id);
            if persisted.manual_games.len() == before {
                return Err("Jeu manuel introuvable.".to_string());
            }
            persisted.game_overrides.remove(&id);
            persisted.hidden_game_ids.retain(|hid| hid != &id);
            persisted.set_favorite(&id, false);
            persisted.local_last_played.remove(&id);
            save_state(&persisted)?;
            persisted.clone()
        };

        let updated_library = {
            let mut lib = state
                .library
                .lock()
                .map_err(|_| "Library lock poisoned".to_string())?;
            lib.games.retain(|g| g.id != id);
            recompute_store_summaries(&mut lib);
            lib.clone()
        };
        spawn_watched_candidates_scan(&app);

        Ok(LibrarySettingsUpdate {
            library: updated_library,
            settings: updated_settings,
        })
    })
    .await
    .map_err(|e| format!("Erreur tâche interne : {e}"))?
}

#[tauri::command]
async fn set_game_hidden(
    game_id: String,
    hidden: bool,
    app: AppHandle,
) -> Result<LibrarySettingsUpdate, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();

        let updated_settings = {
            let mut persisted = state
                .persisted
                .lock()
                .map_err(|_| "State lock poisoned".to_string())?;
            if hidden {
                if !persisted.hidden_game_ids.contains(&game_id) {
                    persisted.hidden_game_ids.push(game_id.clone());
                }
            } else {
                persisted.hidden_game_ids.retain(|id| id != &game_id);
            }
            save_state(&persisted)?;
            persisted.clone()
        };

        let updated_library = {
            let mut lib = state
                .library
                .lock()
                .map_err(|_| "Library lock poisoned".to_string())?;
            apply_hidden_ids(&mut lib, &updated_settings.hidden_game_ids);
            lib.clone()
        };

        Ok(LibrarySettingsUpdate {
            library: updated_library,
            settings: updated_settings,
        })
    })
    .await
    .map_err(|e| format!("Erreur tâche interne : {e}"))?
}

#[tauri::command]
fn set_game_favorite(
    game_id: String,
    favorite: bool,
    state: State<'_, AppState>,
) -> Result<PersistedState, String> {
    let mut guard = state
        .persisted
        .lock()
        .map_err(|_| "State lock poisoned".to_string())?;
    guard.set_favorite(&game_id, favorite);
    save_state(&guard)?;
    Ok(guard.clone())
}

/// Name shown instead of the one found, also used to look for pictures. Empty: back to the one found.
#[tauri::command]
async fn set_game_title(
    game_id: String,
    title: String,
    app: AppHandle,
) -> Result<LibrarySettingsUpdate, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let title: String = title.trim().chars().take(100).collect();
        let settings = {
            let mut persisted = state
                .persisted
                .lock()
                .map_err(|_| "State lock poisoned".to_string())?;
            if title.is_empty() {
                persisted.custom_titles.remove(&game_id);
            } else {
                persisted.custom_titles.insert(game_id.clone(), title);
            }
            save_state(&persisted)?;
            persisted.clone()
        };
        let library = {
            let mut lib = state
                .library
                .lock()
                .map_err(|_| "Library lock poisoned".to_string())?;
            apply_custom_titles(&mut lib, &settings.custom_titles);
            lib.clone()
        };
        covers::recheck_artwork(&game_id);
        covers::spawn_artwork_refresh(
            app.clone(),
            Arc::clone(&state.library),
            settings.global_profile.steamgriddb_api_key.clone(),
            false,
        );
        Ok(LibrarySettingsUpdate { library, settings })
    })
    .await
    .map_err(|e| format!("Erreur tâche interne : {e}"))?
}

fn retro_account(state: &AppState) -> Result<settings::RetroAccount, String> {
    let guard = state
        .persisted
        .lock()
        .map_err(|_| "State lock poisoned".to_string())?;
    Ok(guard.retro_account.clone())
}

#[tauri::command]
async fn achievements_overview(
    online: bool,
    app: AppHandle,
) -> Result<achievements::Overview, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let retro = retro_account(&state)?;
        let games = state
            .library
            .lock()
            .map_err(|_| "Library lock poisoned".to_string())?
            .games
            .clone();
        Ok(achievements::overview(&games, &retro, online))
    })
    .await
    .map_err(|e| format!("Erreur tâche interne : {e}"))?
}

#[tauri::command]
async fn game_achievements(
    key: String,
    app: AppHandle,
) -> Result<Vec<achievements::Achievement>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let retro = retro_account(&app.state::<AppState>())?;
        achievements::game_achievements(&key, &retro)
    })
    .await
    .map_err(|e| format!("Erreur tâche interne : {e}"))?
}

/// Saved only once RetroAchievements accepts the pair. An incomplete account is kept as is.
#[tauri::command]
async fn save_retro_account(
    user: String,
    api_key: String,
    app: AppHandle,
) -> Result<settings::RetroAccount, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut account = settings::RetroAccount {
            user: user.trim().to_string(),
            api_key: api_key.trim().to_string(),
        };
        if account.is_complete() {
            account.user = achievements::check_retro_account(&account)?;
        }
        let state = app.state::<AppState>();
        let mut guard = state
            .persisted
            .lock()
            .map_err(|_| "State lock poisoned".to_string())?;
        guard.retro_account = account.clone();
        save_state(&guard)?;
        Ok(account)
    })
    .await
    .map_err(|e| format!("Erreur tâche interne : {e}"))?
}

#[tauri::command]
async fn unhide_all_games(app: AppHandle) -> Result<LibrarySettingsUpdate, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let updated_settings = {
            let mut persisted = state
                .persisted
                .lock()
                .map_err(|_| "State lock poisoned".to_string())?;
            persisted.hidden_game_ids.clear();
            save_state(&persisted)?;
            persisted.clone()
        };

        let updated_library = {
            let mut lib = state
                .library
                .lock()
                .map_err(|_| "Library lock poisoned".to_string())?;
            apply_hidden_ids(&mut lib, &[]);
            lib.clone()
        };

        Ok(LibrarySettingsUpdate {
            library: updated_library,
            settings: updated_settings,
        })
    })
    .await
    .map_err(|e| format!("Erreur tâche interne : {e}"))?
}

#[tauri::command]
async fn add_watched_folder(folder: String, app: AppHandle) -> Result<PersistedState, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let valid_folder = validate_watched_folder(&folder)?;
        let norm_new = normalize_windows_path(&valid_folder);
        let state = app.state::<AppState>();

        let mut persisted = state
            .persisted
            .lock()
            .map_err(|_| "State lock poisoned".to_string())?;
        let exists = persisted
            .watched_folders
            .iter()
            .any(|f| normalize_windows_path(f) == norm_new);
        if !exists {
            persisted.watched_folders.push(valid_folder);
            save_state(&persisted)?;
            spawn_watched_candidates_scan(&app);
        }
        Ok(persisted.clone())
    })
    .await
    .map_err(|e| format!("Erreur tâche interne : {e}"))?
}

#[tauri::command]
async fn remove_watched_folder(folder: String, app: AppHandle) -> Result<PersistedState, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let norm_target = normalize_windows_path(&folder);
        let state = app.state::<AppState>();

        let mut persisted = state
            .persisted
            .lock()
            .map_err(|_| "State lock poisoned".to_string())?;
        persisted
            .watched_folders
            .retain(|f| normalize_windows_path(f) != norm_target);
        save_state(&persisted)?;
        spawn_watched_candidates_scan(&app);
        Ok(persisted.clone())
    })
    .await
    .map_err(|e| format!("Erreur tâche interne : {e}"))?
}

#[tauri::command]
async fn scan_watched_folder(
    folder: String,
    app: AppHandle,
) -> Result<FolderScanResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let valid_folder = validate_watched_folder(&folder)?;
        let state = app.state::<AppState>();

        let known_games = {
            let lib = state
                .library
                .lock()
                .map_err(|_| "Library lock poisoned".to_string())?;
            lib.games.clone()
        };
        let watched_folders = {
            let persisted = state
                .persisted
                .lock()
                .map_err(|_| "State lock poisoned".to_string())?;
            persisted.watched_folders.clone()
        };

        scan_folder_for_candidates(Path::new(&valid_folder), &known_games, &watched_folders)
    })
    .await
    .map_err(|e| format!("Erreur tâche interne : {e}"))?
}

/// Saves the emulation settings and looks for the games they give.
fn apply_emulation(
    app: &AppHandle,
    change: impl FnOnce(&mut PersistedState),
) -> Result<LibrarySettingsUpdate, String> {
    let state = app.state::<AppState>();
    let settings = {
        let mut persisted = state
            .persisted
            .lock()
            .map_err(|_| "State lock poisoned".to_string())?;
        change(&mut persisted);
        save_state(&persisted)?;
        persisted.clone()
    };
    let library = {
        let mut lib = state
            .library
            .lock()
            .map_err(|_| "Library lock poisoned".to_string())?;
        refresh_emulated(&mut lib, &settings);
        lib.clone()
    };
    covers::spawn_artwork_refresh(
        app.clone(),
        Arc::clone(&state.library),
        settings.global_profile.steamgriddb_api_key.clone(),
        false,
    );
    Ok(LibrarySettingsUpdate { library, settings })
}

#[tauri::command]
async fn emulation_search(app: AppHandle) -> Result<LibrarySettingsUpdate, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let found = emulation::Found::search(&emulation::fixed_drives());
        apply_emulation(&app, |persisted| {
            persisted.emulation.choose_missing(&found.emulators);
            persisted.emulation_found = found;
        })
    })
    .await
    .map_err(|e| format!("Erreur tâche interne : {e}"))?
}

#[tauri::command]
async fn save_emulation(
    settings: emulation::EmulationSettings,
    app: AppHandle,
) -> Result<LibrarySettingsUpdate, String> {
    tauri::async_runtime::spawn_blocking(move || {
        apply_emulation(&app, |persisted| persisted.emulation = settings)
    })
    .await
    .map_err(|e| format!("Erreur tâche interne : {e}"))?
}

#[tauri::command]
async fn pick_emulator(app: AppHandle) -> Result<Option<emulation::FoundEmulator>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let picked = app
            .dialog()
            .file()
            .set_title("Choisir un émulateur")
            .add_filter("Émulateurs", &["exe"])
            .blocking_pick_file();
        let Some(file) = picked else {
            return Ok(None);
        };
        let path = file
            .into_path()
            .map_err(|_| "Chemin de fichier non valide.".to_string())?;
        emulation::emulator_for(&path.to_string_lossy())
            .map(Some)
            .ok_or_else(|| "Cet émulateur n’est pas pris en charge par Vesper.".to_string())
    })
    .await
    .map_err(|e| format!("Erreur tâche interne : {e}"))?
}

/// Looks for the installed games without delaying the window; `get_bootstrap_state` waits for the result.
fn spawn_first_scan(app: AppHandle, sgdb_key: Option<String>) {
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

pub fn run() {
    let start_in_tray = std::env::args().any(|a| a == "--tray");
    let (mut persisted, loaded_from) = load_state();
    SETTINGS_FROM_BACKUP.store(
        loaded_from == settings::LoadedFrom::Backup,
        Ordering::SeqCst,
    );
    if settings::migrate_profile(&mut persisted.global_profile, hardware::find_display_by_gdi_name) {
        let _ = save_state(&persisted);
    }
    persisted.global_profile.start_with_windows = autostart::is_autostart_enabled();

    let sgdb_key = persisted.global_profile.steamgriddb_api_key.clone();
    haptics::set_enabled(persisted.global_profile.menu_vibrations);
    let hotkeys_enabled = persisted.global_profile.global_hotkeys_enabled;

    let app = tauri::Builder::default()
        .register_asynchronous_uri_scheme_protocol(
            artwork_protocol::SCHEME,
            artwork_protocol::handle_protocol_request,
        )
        .register_asynchronous_uri_scheme_protocol(clips::SCHEME, clips::handle_clip_protocol)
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
            library: Arc::new(Mutex::new(LibraryPayload {
                games: Vec::new(),
                stores: Vec::new(),
                playnite_installed: false,
                playnite_path: None,
            })),
            library_ready: Arc::new(OnceLock::new()),
            tv_mode_active: AtomicBool::new(false),
            transition_in_progress: AtomicBool::new(false),
            active_game_title: Mutex::new(None),
            game_window: AtomicIsize::new(0),
            launching: AtomicBool::new(false),
            last_launch: Mutex::new(None),
            launch_target: Mutex::new(None),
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
            hotkeys::start(app.handle().clone(), hotkeys_enabled);
            let audio_app = app.handle().clone();
            audio::on_late_switch(move |late| {
                let _ = audio_app.emit("vesper://tv-audio", late);
            });
            tv_watch::start(app.handle().clone());
            updates::start(app.handle().clone());
            configure_clips(app.handle());
            spawn_first_scan(app.handle().clone(), sgdb_key.clone());
            covers::start_auto_refresh(app.handle().clone());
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
            refresh_hardware,
            save_global_profile,
            save_steamgriddb_key,
            list_sgdb_artworks,
            apply_sgdb_artwork,
            reset_game_artwork,
            resumable_game,
            resume_game,
            leave_launch,
            show_launcher,
            close_game,
            pad_battery,
            pad_haptic,
            set_pointer,
            clips_status,
            clips_list,
            clip_save,
            clip_screenshot,
            clip_delete,
            clip_reveal,
            play_time,
            get_volume,
            change_volume,
            toggle_mute,
            sound_mixer,
            sound_app_volume,
            sound_app_mute,
            sound_select_output,
            game_updates,
            open_store_downloads,
            music_state,
            music_open,
            music_control,
            music_volume,
            music_lyrics,
            spotify_account,
            spotify_set_client_id,
            spotify_connect,
            spotify_cancel,
            spotify_disconnect,
            spotify_playlists,
            spotify_play,
            emulation_search,
            save_emulation,
            pick_emulator,
            power_action,
            quit_vesper,
            save_game_tv_override,
            activate_tv_mode,
            restore_desktop_now,
            hide_to_tray,
            launch_installed_game,
            pick_game_file,
            pick_cover_image,
            pick_watched_folder,
            add_manual_game,
            add_manual_games_batch,
            update_manual_game,
            remove_manual_game,
            set_game_hidden,
            set_game_favorite,
            set_game_title,
            game_screen_rate,
            achievements_overview,
            game_achievements,
            save_retro_account,
            unhide_all_games,
            add_watched_folder,
            remove_watched_folder,
            scan_watched_folder,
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
    fn only_settings_of_the_tv_touch_the_tv() {
        let old = GlobalTvProfile::default();
        let change = |edit: fn(&mut GlobalTvProfile)| {
            let mut new = old.clone();
            edit(&mut new);
            TvChange::between(&old, &new)
        };
        assert_eq!(change(|p| p.button_style = "xbox".into()), TvChange::default());
        assert_eq!(
            change(|p| p.audio_device_id = "keep".into()),
            TvChange { sound: true, ..Default::default() }
        );
        assert_eq!(
            change(|p| p.refresh_hz = 60).merge(change(|p| p.multi_monitor_mode = "extend".into())),
            TvChange { picture: true, screens: true, sound: false }
        );
    }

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

    #[test]
    fn second_instance_respects_tray_flag() {
        assert!(should_focus_on_second_instance(&["vesper.exe".to_string()]));
        assert!(!should_focus_on_second_instance(&[
            "vesper.exe".to_string(),
            "--tray".to_string()
        ]));
    }
}
