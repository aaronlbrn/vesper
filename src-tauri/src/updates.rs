//! Real-time tracking of PC game downloads and updates from local store files.
//!
//! Strictly read-only, no network calls, no store API keys, no live SQLite locks:
//! - Steam: `appmanifest_*.acf` across all Steam library folders.
//! - Epic Games, new launcher: its log (see `stores::epic_launcher`) and `Manifests/*.item`.
//! - Epic Games, old launcher: `Manifests/*.item`, `Manifests/Pending/*.item`, and `<game>/.egstore/{Pending,bps}`.
//! - Riot Games: `<ProgramData>/Riot Games/Metadata/<id>/<id>.update-status.json`.

use crate::covers::{
    humanize_compact_title, load_epic_catalog_cache, load_epic_launcher_catalog, EpicCatalogEntry,
};
use crate::stores::epic_launcher::{self, Activity, LauncherLog};
use crate::stores::{epic, open_uri, riot, steam};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant, SystemTime};
use tauri::{AppHandle, Emitter};

mod from_epic;
mod from_riot;
mod from_steam;

use from_epic::*;
use from_riot::*;
use from_steam::*;

const UPDATES_EVENT: &str = "vesper://updates";
const ACTIVE_POLL_INTERVAL: Duration = Duration::from_secs(2);
const IDLE_POLL_INTERVAL: Duration = Duration::from_secs(15);
/// How recently an Epic `.egstore` staging file must have changed to count as actively downloading.
const EPIC_ACTIVE_WINDOW: Duration = Duration::from_secs(15);
/// Maximum time with zero byte progress before clearing a stale speed estimate.
const SPEED_STALL_TIMEOUT: Duration = Duration::from_secs(12);
/// Exponential moving average smoothing factor for download speed.
const SPEED_EMA_ALPHA: f64 = 0.35;
/// Cap on entries inspected per Epic staging subfolder so large chunk dirs stay cheap to poll.
const MAX_EPIC_STAGING_ENTRIES: usize = 64;
const MAX_EPIC_STAGING_DEPTH: usize = 3;

// Steam AppState StateFlags bitmask (Valve Steamworks).
const STEAM_STATE_UNINSTALLED: u32 = 1 << 0;
const STEAM_STATE_UPDATE_REQUIRED: u32 = 1 << 1;
const STEAM_STATE_FULLY_INSTALLED: u32 = 1 << 2;
const STEAM_STATE_FILES_MISSING: u32 = 1 << 5;
const STEAM_STATE_FILES_CORRUPT: u32 = 1 << 7;
const STEAM_STATE_UPDATE_RUNNING: u32 = 1 << 8;
const STEAM_STATE_UPDATE_PAUSED: u32 = 1 << 9;
const STEAM_STATE_UPDATE_STARTED: u32 = 1 << 10;
const STEAM_STATE_UNINSTALLING: u32 = 1 << 11;
const STEAM_STATE_BACKUP_RUNNING: u32 = 1 << 12;
const STEAM_STATE_RECONFIGURING: u32 = 1 << 16;
const STEAM_STATE_VALIDATING: u32 = 1 << 17;
const STEAM_STATE_ADDING_FILES: u32 = 1 << 18;
const STEAM_STATE_PREALLOCATING: u32 = 1 << 19;
const STEAM_STATE_DOWNLOADING: u32 = 1 << 20;
const STEAM_STATE_STAGING: u32 = 1 << 21;
const STEAM_STATE_COMMITTING: u32 = 1 << 22;
const STEAM_STATE_UPDATE_STOPPING: u32 = 1 << 23;

const STEAM_INSTALLING_MASK: u32 = STEAM_STATE_RECONFIGURING
    | STEAM_STATE_VALIDATING
    | STEAM_STATE_ADDING_FILES
    | STEAM_STATE_PREALLOCATING
    | STEAM_STATE_STAGING
    | STEAM_STATE_COMMITTING;

const STEAM_INTERESTING_MASK: u32 = STEAM_STATE_UPDATE_REQUIRED
    | STEAM_STATE_FILES_MISSING
    | STEAM_STATE_FILES_CORRUPT
    | STEAM_STATE_UPDATE_RUNNING
    | STEAM_STATE_UPDATE_PAUSED
    | STEAM_STATE_UPDATE_STARTED
    | STEAM_STATE_DOWNLOADING
    | STEAM_INSTALLING_MASK;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum UpdateState {
    Queued,
    Downloading,
    Paused,
    Installing,
    Available,
}

impl UpdateState {
    fn sort_rank(self) -> u8 {
        match self {
            Self::Downloading => 0,
            Self::Installing => 1,
            Self::Queued => 2,
            Self::Paused => 3,
            Self::Available => 4,
        }
    }

    fn is_active(self) -> bool {
        matches!(self, Self::Downloading | Self::Installing | Self::Queued)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct GameUpdate {
    pub game_id: String,
    pub store: String,
    pub title: String,
    pub state: UpdateState,
    pub progress: Option<f32>,
    pub downloaded: Option<u64>,
    pub total: Option<u64>,
    pub speed: Option<u64>,
    pub new_install: bool,
}

static STARTED: AtomicBool = AtomicBool::new(false);
static CURRENT: Mutex<Vec<GameUpdate>> = Mutex::new(Vec::new());

/// Starts the single background thread that watches local store manifests and emits
/// `vesper://updates` whenever the list of updates changes.
pub fn start(app: AppHandle) {
    if STARTED.swap(true, Ordering::SeqCst) {
        return;
    }

    thread::spawn(move || {
        let mut tracker = UpdateTracker::new();
        let mut last_emitted: Vec<GameUpdate> = Vec::new();

        loop {
            let sources = discover_sources();
            let updates = tracker.poll_sources(&sources, Instant::now(), SystemTime::now());
            if updates != last_emitted {
                if !crate::gamepad::is_vesper_foreground() {
                    for old in &last_emitted {
                        if old.state.is_active()
                            && !updates.iter().any(|u| u.game_id == old.game_id)
                        {
                            let body = if old.new_install {
                                tr!("{title} est installé", title = old.title)
                            } else {
                                tr!("{title} est à jour", title = old.title)
                            };
                            crate::overlay::notify(
                                &app,
                                crate::overlay::OverlayNotification::new(
                                    "update",
                                    tr!("Téléchargement terminé"),
                                )
                                .body(body),
                            );
                        }
                    }
                }
                if let Ok(mut guard) = CURRENT.lock() {
                    *guard = updates.clone();
                }
                let _ = app.emit(UPDATES_EVENT, &updates);
                last_emitted = updates;
            }
            thread::sleep(poll_interval(&last_emitted));
        }
    });
}

/// Returns the last known list of downloads and updates immediately, without disk I/O.
pub fn current() -> Vec<GameUpdate> {
    CURRENT.lock().map(|g| g.clone()).unwrap_or_default()
}

/// Is a store downloading or installing something, or about to?
pub fn any_active() -> bool {
    CURRENT
        .lock()
        .is_ok_and(|g| g.iter().any(|u| u.state.is_active()))
}

/// Opens the downloads or library page of a store using Vesper's standard protocol opener.
pub fn open_downloads(store: &str) -> Result<(), String> {
    let uri = downloads_uri_for_store(store)?;
    open_uri(uri)
}

/// Opens the store itself: its window says what stops a game better than Vesper can.
pub fn open_launcher(store: &str) -> Result<(), String> {
    open_uri(match store {
        "steam" => "steam://open/main",
        "xbox" => r"shell:AppsFolder\Microsoft.GamingApp_8wekyb3d8bbwe!Microsoft.Xbox.App",
        other => downloads_uri_for_store(other)?,
    })
}

/// The stores to install a first game from, among those of this PC.
pub fn installed_launchers() -> Vec<&'static str> {
    use windows::Win32::System::Registry::HKEY_CLASSES_ROOT;
    [("steam", "steam"), ("epic", "com.epicgames.launcher"), ("gog", "goggalaxy"), ("xbox", "msxbox")]
        .into_iter()
        .filter(|(_, scheme)| crate::stores::win_reg::has_key(HKEY_CLASSES_ROOT, scheme))
        .map(|(store, _)| store)
        .collect()
}

/// Where to get what is missing. Only these pages: the interface does not choose an address.
pub fn open_download_page(program: &str) -> Result<(), String> {
    open_uri(match program {
        "chrome" => "https://www.google.com/chrome/",
        "steam" => "https://store.steampowered.com/about/",
        _ => return Err(crate::lang::technical("Page de téléchargement inconnue")),
    })
}

fn downloads_uri_for_store(store: &str) -> Result<&'static str, String> {
    match store.trim().to_ascii_lowercase().as_str() {
        "steam" => Ok("steam://open/downloads"),
        "epic" => Ok("com.epicgames.launcher://library"),
        "xbox" => Ok("ms-windows-store://downloadsandupdates"),
        "gog" => Ok("goggalaxy://"),
        "ubisoft" => Ok("uplay://"),
        "ea" => Ok("origin2://library/open"),
        "battlenet" => Ok("battlenet://"),
        "riot" => Ok("riotclient://"),
        "rockstar" => Ok("rockstar://"),
        "amazon" => Ok("amazon-games://"),
        "itch" => Ok("itch://library/installed"),
        "heroic" => Ok("heroic://"),
        "hoyoplay" => Ok(crate::stores::hoyoplay::launcher_uri().unwrap_or(crate::stores::hoyoplay::WORLDWIDE)),
        other => Err(tr!("Page des téléchargements indisponible pour cette boutique ({other}).", other)),
    }
}

fn poll_interval(updates: &[GameUpdate]) -> Duration {
    if updates.iter().any(|u| u.state.is_active()) {
        ACTIVE_POLL_INTERVAL
    } else {
        IDLE_POLL_INTERVAL
    }
}

#[derive(Clone, Debug, Default)]
struct UpdateSources {
    steam_libraries: Vec<PathBuf>,
    epic_manifest_dirs: Vec<PathBuf>,
    /// Data folder of the new Epic launcher; `None` with the old one.
    epic_launcher_dir: Option<PathBuf>,
    riot_metadata_dir: Option<PathBuf>,
}

fn discover_sources() -> UpdateSources {
    let mut seen_steam = HashSet::new();
    let steam_libraries = steam::locate_steam_root()
        .map(|root| steam::collect_library_folders(&root))
        .unwrap_or_default()
        .into_iter()
        .filter(|dir| {
            let key = crate::switcher::normalize_windows_path(&dir.to_string_lossy());
            seen_steam.insert(key)
        })
        .collect();
    let epic_manifest_dirs = epic::locate_epic_manifest_dirs();
    let program_data =
        std::env::var("ProgramData").unwrap_or_else(|_| r"C:\ProgramData".to_string());
    let riot_dir = Path::new(&program_data).join("Riot Games").join("Metadata");
    let riot_metadata_dir = riot_dir.is_dir().then_some(riot_dir);

    UpdateSources {
        steam_libraries,
        epic_manifest_dirs,
        epic_launcher_dir: epic_launcher::locate_data_dir(),
        riot_metadata_dir,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FileStamp {
    modified: Option<SystemTime>,
    len: u64,
}

impl FileStamp {
    fn from_path(path: &Path) -> Option<Self> {
        let meta = fs::metadata(path).ok()?;
        if !meta.is_file() {
            return None;
        }
        Some(Self {
            modified: meta.modified().ok(),
            len: meta.len(),
        })
    }
}

#[derive(Clone, Debug)]
struct CachedFile<T> {
    stamp: FileStamp,
    value: T,
}

#[derive(Clone, Debug)]
struct SpeedSample {
    state: UpdateState,
    last_bytes: u64,
    last_time: Instant,
    smoothed_bps: Option<u64>,
    smoothed_raw: Option<f64>,
}

impl SpeedSample {
    fn new(state: UpdateState, bytes: u64, now: Instant) -> Self {
        Self {
            state,
            last_bytes: bytes,
            last_time: now,
            smoothed_bps: None,
            smoothed_raw: None,
        }
    }

    fn update(&mut self, state: UpdateState, bytes: u64, now: Instant) -> Option<u64> {
        if self.state != state || bytes < self.last_bytes {
            *self = Self::new(state, bytes, now);
            return None;
        }

        let elapsed = now.saturating_duration_since(self.last_time);
        let delta = bytes - self.last_bytes;

        if delta == 0 {
            if elapsed >= SPEED_STALL_TIMEOUT {
                self.last_time = now;
                self.smoothed_raw = None;
                self.smoothed_bps = None;
            }
            return self.smoothed_bps;
        }

        let dt = elapsed.as_secs_f64();
        if dt < 0.1 {
            return self.smoothed_bps;
        }

        let instant_bps = delta as f64 / dt;
        let smoothed = match self.smoothed_raw {
            Some(prev) => SPEED_EMA_ALPHA * instant_bps + (1.0 - SPEED_EMA_ALPHA) * prev,
            None => instant_bps,
        };
        let rounded = smoothed.round().max(0.0) as u64;
        self.last_bytes = bytes;
        self.last_time = now;
        self.smoothed_raw = Some(smoothed);
        self.smoothed_bps = Some(rounded);
        self.smoothed_bps
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct StagingSnapshot {
    file_count: usize,
    total_bytes: u64,
    latest_mtime: Option<SystemTime>,
}

struct UpdateTracker {
    steam_cache: HashMap<PathBuf, CachedFile<Option<GameUpdate>>>,
    epic_cache: HashMap<PathBuf, CachedFile<Option<EpicItemEntry>>>,
    epic_staging_prev: HashMap<String, StagingSnapshot>,
    epic_catalog: HashMap<String, EpicCatalogEntry>,
    epic_catalog_stamp: Option<FileStamp>,
    epic_log: LauncherLog,
    riot_cache: HashMap<PathBuf, CachedFile<Option<RiotUpdateStatus>>>,
    riot_settings_cache: HashMap<PathBuf, CachedFile<Option<RiotProductInfo>>>,
    speed_trackers: HashMap<String, SpeedSample>,
}

impl UpdateTracker {
    fn new() -> Self {
        Self::new_with_catalog(load_epic_catalog_cache())
    }

    fn new_with_catalog(epic_catalog: HashMap<String, EpicCatalogEntry>) -> Self {
        Self {
            steam_cache: HashMap::new(),
            epic_cache: HashMap::new(),
            epic_staging_prev: HashMap::new(),
            epic_catalog,
            epic_catalog_stamp: None,
            epic_log: LauncherLog::default(),
            riot_cache: HashMap::new(),
            riot_settings_cache: HashMap::new(),
            speed_trackers: HashMap::new(),
        }
    }

    fn poll_sources(
        &mut self,
        sources: &UpdateSources,
        now_instant: Instant,
        now_wall: SystemTime,
    ) -> Vec<GameUpdate> {
        let mut updates = Vec::new();
        self.poll_steam(&sources.steam_libraries, &mut updates);
        match sources.epic_launcher_dir {
            Some(ref dir) => {
                self.poll_epic_launcher(dir, &sources.epic_manifest_dirs, now_wall, &mut updates)
            }
            None => self.poll_epic(&sources.epic_manifest_dirs, now_wall, &mut updates),
        }
        if let Some(ref riot_dir) = sources.riot_metadata_dir {
            self.poll_riot(riot_dir, &mut updates);
        }

        self.apply_speeds(&mut updates, now_instant);
        sort_updates(&mut updates);
        updates
    }

    fn apply_speeds(&mut self, updates: &mut [GameUpdate], now: Instant) {
        let mut active_ids = HashSet::new();
        for update in updates.iter_mut() {
            let tracks_speed = matches!(
                update.state,
                UpdateState::Downloading | UpdateState::Installing
            );
            if let (true, Some(bytes)) = (tracks_speed, update.downloaded) {
                active_ids.insert(update.game_id.clone());
                let speed = match self.speed_trackers.get_mut(&update.game_id) {
                    Some(sample) => sample.update(update.state, bytes, now),
                    None => {
                        self.speed_trackers.insert(
                            update.game_id.clone(),
                            SpeedSample::new(update.state, bytes, now),
                        );
                        None
                    }
                };
                update.speed = speed;
            } else {
                update.speed = None;
            }
        }
        self.speed_trackers.retain(|id, _| active_ids.contains(id));
    }

    fn poll_steam(&mut self, libraries: &[PathBuf], out: &mut Vec<GameUpdate>) {
        let mut seen_paths = HashSet::new();
        let mut seen_game_ids = HashSet::new();

        for lib in libraries {
            let steamapps = lib.join("steamapps");
            let Ok(entries) = fs::read_dir(&steamapps) else {
                continue;
            };

            for entry in entries.flatten() {
                let path = entry.path();
                let Some(fname) = path.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                if !fname.starts_with("appmanifest_") || !fname.ends_with(".acf") {
                    continue;
                }
                seen_paths.insert(path.clone());

                let update = self.read_steam_manifest_cached(&path);
                if let Some(u) = update {
                    if seen_game_ids.insert(u.game_id.clone()) {
                        out.push(u);
                    }
                }
            }
        }

        self.steam_cache.retain(|path, _| seen_paths.contains(path));
    }

    fn read_steam_manifest_cached(&mut self, path: &Path) -> Option<GameUpdate> {
        let Some(stamp) = FileStamp::from_path(path) else {
            // Keep previous state on transient metadata errors while Steam writes the file.
            return self.steam_cache.get(path).and_then(|c| c.value.clone());
        };

        if let Some(cached) = self.steam_cache.get(path) {
            if cached.stamp == stamp {
                return cached.value.clone();
            }
        }

        let Ok(content) = fs::read_to_string(path) else {
            // Keep previous state on sharing violation / transient read error, without updating stamp.
            return self.steam_cache.get(path).and_then(|c| c.value.clone());
        };

        match parse_steam_acf_update_manifest(&content) {
            AcfParseResult::Complete(manifest) => {
                let update = steam_manifest_to_update(&manifest);
                self.steam_cache.insert(
                    path.to_path_buf(),
                    CachedFile {
                        stamp,
                        value: update.clone(),
                    },
                );
                update
            }
            AcfParseResult::Incomplete => {
                // File is mid-write by Steam: keep previous known state, retry next poll.
                self.steam_cache.get(path).and_then(|c| c.value.clone())
            }
        }
    }

    fn poll_epic(
        &mut self,
        manifest_dirs: &[PathBuf],
        now_wall: SystemTime,
        out: &mut Vec<GameUpdate>,
    ) {
        let mut seen_paths = HashSet::new();
        let mut installed_by_app: HashMap<String, EpicItemEntry> = HashMap::new();
        let mut pending_by_app: HashMap<String, (EpicItemEntry, Option<SystemTime>)> =
            HashMap::new();

        for dir in manifest_dirs {
            if let Ok(entries) = fs::read_dir(dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.extension().and_then(|e| e.to_str()) != Some("item") {
                        continue;
                    }
                    seen_paths.insert(path.clone());
                    if let Some(item) = self.read_epic_item_cached(&path) {
                        installed_by_app
                            .entry(item.app_name.clone())
                            .and_modify(|existing| {
                                if !item.is_incomplete && existing.is_incomplete {
                                    *existing = item.clone();
                                }
                            })
                            .or_insert(item);
                    }
                }
            }

            let pending_dir = dir.join("Pending");
            if let Ok(entries) = fs::read_dir(&pending_dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.extension().and_then(|e| e.to_str()) != Some("item") {
                        continue;
                    }
                    seen_paths.insert(path.clone());
                    let mtime = FileStamp::from_path(&path).and_then(|s| s.modified);
                    if let Some(item) = self.read_epic_item_cached(&path) {
                        pending_by_app
                            .entry(item.app_name.clone())
                            .or_insert((item, mtime));
                    }
                }
            }
        }

        self.epic_cache.retain(|path, _| seen_paths.contains(path));

        let mut all_apps: HashSet<String> = installed_by_app.keys().cloned().collect();
        all_apps.extend(pending_by_app.keys().cloned());

        let mut active_staging_keys = HashSet::new();
        let mut seen_game_ids = HashSet::new();

        for app_name in all_apps {
            let installed = installed_by_app.get(&app_name);
            let pending = pending_by_app.get(&app_name);
            let primary = pending
                .map(|(item, _)| item)
                .or(installed)
                .expect("app_name came from installed or pending");

            let has_complete_install = installed.is_some_and(|i| !i.is_incomplete);
            let has_pending_manifest = pending.is_some();
            let has_incomplete_manifest = installed.is_some_and(|i| i.is_incomplete);

            let install_loc = if !primary.install_location.trim().is_empty() {
                Some(primary.install_location.as_str())
            } else {
                installed
                    .map(|i| i.install_location.as_str())
                    .filter(|s| !s.trim().is_empty())
            };
            let staging_loc = Some(primary.staging_location.as_str())
                .filter(|s| !s.trim().is_empty())
                .or_else(|| {
                    installed
                        .map(|i| i.staging_location.as_str())
                        .filter(|s| !s.trim().is_empty())
                });

            let staging = inspect_epic_staging(install_loc, staging_loc);
            let staging_changed = match (&staging, self.epic_staging_prev.get(&app_name)) {
                (Some(cur), Some(prev)) => cur != prev,
                _ => false,
            };
            if let Some(snap) = staging {
                active_staging_keys.insert(app_name.clone());
                self.epic_staging_prev.insert(app_name.clone(), snap);
            }

            let Some(state) = classify_epic_state(
                has_pending_manifest,
                has_incomplete_manifest,
                staging,
                staging_changed,
                now_wall,
            ) else {
                continue;
            };

            let game_id = format!("epic:{app_name}");
            if !seen_game_ids.insert(game_id.clone()) {
                continue;
            }

            let title = resolve_epic_title(primary, &self.epic_catalog);
            out.push(GameUpdate {
                game_id,
                store: "epic".to_string(),
                title,
                state,
                progress: None,
                downloaded: None,
                total: None,
                speed: None,
                new_install: !has_complete_install,
            });
        }

        self.epic_staging_prev
            .retain(|k, _| active_staging_keys.contains(k));
    }

    /// New Epic launcher: its log names the waiting updates, the manifests tell what is installed.
    fn poll_epic_launcher(
        &mut self,
        data_dir: &Path,
        manifest_dirs: &[PathBuf],
        now_wall: SystemTime,
        out: &mut Vec<GameUpdate>,
    ) {
        let catalog_path = epic_launcher::catalog_path(data_dir);
        let stamp = FileStamp::from_path(&catalog_path);
        if stamp.is_some() && stamp != self.epic_catalog_stamp {
            let catalog = load_epic_launcher_catalog(&catalog_path);
            // Empty while the launcher rewrites it: keep the previous one, retry next poll
            if !catalog.is_empty() {
                self.epic_catalog = catalog;
                self.epic_catalog_stamp = stamp;
            }
        }

        let mut installed: Vec<EpicItemEntry> = Vec::new();
        for dir in manifest_dirs {
            let Ok(entries) = fs::read_dir(dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) == Some("item") {
                    installed.extend(
                        self.read_epic_item_cached(&path)
                            .filter(|item| !item.is_incomplete),
                    );
                }
            }
        }

        // The `.item` files are missing on some PCs
        for (_, raw) in epic_launcher::installed_manifests(data_dir) {
            if let Ok(Some(item)) = parse_epic_item_entry(&raw) {
                if !item.is_incomplete && !installed.iter().any(|i| i.app_name == item.app_name) {
                    installed.push(item);
                }
            }
        }

        let mut found: HashMap<String, GameUpdate> = HashMap::new();
        for (app_name, app) in self.epic_log.poll(data_dir, now_wall) {
            let entry = self.epic_catalog.get(&app.item_id);
            // An add-on counts as its game
            let main_id = entry.and_then(|e| e.main_game_id.as_deref());
            let game = match main_id {
                Some(id) => installed.iter().find(|i| i.catalog_item_id == id),
                None => installed.iter().find(|i| i.app_name == app_name),
            };

            let state = match app.activity {
                Some(Activity::Queued) => UpdateState::Queued,
                Some(Activity::Downloading) => UpdateState::Downloading,
                Some(Activity::Paused) => UpdateState::Paused,
                None => {
                    let Some(outdated) = &app.outdated_version else {
                        continue;
                    };
                    // Updated since the launcher wrote that line
                    if main_id.is_none() && game.is_some_and(|g| g.version != *outdated) {
                        continue;
                    }
                    UpdateState::Available
                }
            };

            let (app_name, title, new_install) = match game {
                Some(game) => (
                    game.app_name.clone(),
                    resolve_epic_title(game, &self.epic_catalog),
                    false,
                ),
                None if main_id.is_none() && app.new_install && app.activity.is_some() => {
                    match entry.filter(|e| !e.title.is_empty()) {
                        Some(e) => (app_name, e.title.clone(), true),
                        None => continue,
                    }
                }
                None => continue,
            };
            let update = GameUpdate {
                game_id: format!("epic:{app_name}"),
                store: "epic".to_string(),
                title,
                state,
                progress: None,
                downloaded: None,
                total: None,
                speed: None,
                new_install,
            };
            // The game and its add-ons share one line: the most active state wins
            found
                .entry(update.game_id.clone())
                .and_modify(|kept| {
                    if update.state.sort_rank() < kept.state.sort_rank() {
                        *kept = update.clone();
                    }
                })
                .or_insert(update);
        }
        out.extend(found.into_values());
    }

    fn read_epic_item_cached(&mut self, path: &Path) -> Option<EpicItemEntry> {
        let Some(stamp) = FileStamp::from_path(path) else {
            return self.epic_cache.get(path).and_then(|c| c.value.clone());
        };

        if let Some(cached) = self.epic_cache.get(path) {
            if cached.stamp == stamp {
                return cached.value.clone();
            }
        }

        let Ok(raw) = fs::read_to_string(path) else {
            return self.epic_cache.get(path).and_then(|c| c.value.clone());
        };

        let Ok(parsed) = parse_epic_item_entry(&raw) else {
            // Partial JSON while Epic writes the manifest: keep previous state, retry next poll.
            return self.epic_cache.get(path).and_then(|c| c.value.clone());
        };

        self.epic_cache.insert(
            path.to_path_buf(),
            CachedFile {
                stamp,
                value: parsed.clone(),
            },
        );
        parsed
    }

    fn poll_riot(&mut self, metadata_dir: &Path, out: &mut Vec<GameUpdate>) {
        let Ok(products) = fs::read_dir(metadata_dir) else {
            return;
        };

        let mut seen_status = HashSet::new();
        let mut seen_settings = HashSet::new();

        for entry in products.flatten() {
            let folder_path = entry.path();
            if !folder_path.is_dir() {
                continue;
            }
            let folder_name = entry.file_name().to_string_lossy().to_string();
            let Some((product, patchline)) = folder_name.split_once('.') else {
                continue;
            };
            if patchline.is_empty() || patchline.contains('.') {
                continue;
            }

            let status_path = folder_path.join(format!("{folder_name}.update-status.json"));
            if !status_path.is_file() {
                continue;
            }
            let settings_path = folder_path.join(format!("{folder_name}.product_settings.yaml"));
            if !settings_path.is_file() {
                continue;
            }

            seen_status.insert(status_path.clone());
            seen_settings.insert(settings_path.clone());

            let Some(status) = self.read_riot_status_cached(&status_path) else {
                continue;
            };
            if !status.update_available && !status.update_required {
                continue;
            }

            let Some(info) = self.read_riot_product_cached(&settings_path, product, patchline)
            else {
                continue;
            };
            if !Path::new(&info.install_dir).is_dir() {
                continue;
            }

            out.push(GameUpdate {
                game_id: format!("riot:{folder_name}"),
                store: "riot".to_string(),
                title: info.title,
                state: UpdateState::Available,
                progress: None,
                downloaded: None,
                total: None,
                speed: None,
                new_install: false,
            });
        }

        self.riot_cache.retain(|p, _| seen_status.contains(p));
        self.riot_settings_cache
            .retain(|p, _| seen_settings.contains(p));
    }

    fn read_riot_status_cached(&mut self, path: &Path) -> Option<RiotUpdateStatus> {
        let Some(stamp) = FileStamp::from_path(path) else {
            return self.riot_cache.get(path).and_then(|c| c.value.clone());
        };
        if let Some(cached) = self.riot_cache.get(path) {
            if cached.stamp == stamp {
                return cached.value.clone();
            }
        }
        let Ok(raw) = fs::read_to_string(path) else {
            return self.riot_cache.get(path).and_then(|c| c.value.clone());
        };
        let Ok(parsed) = parse_riot_update_status(&raw) else {
            return self.riot_cache.get(path).and_then(|c| c.value.clone());
        };
        self.riot_cache.insert(
            path.to_path_buf(),
            CachedFile {
                stamp,
                value: Some(parsed.clone()),
            },
        );
        Some(parsed)
    }

    fn read_riot_product_cached(
        &mut self,
        path: &Path,
        product: &str,
        patchline: &str,
    ) -> Option<RiotProductInfo> {
        let Some(stamp) = FileStamp::from_path(path) else {
            return self
                .riot_settings_cache
                .get(path)
                .and_then(|c| c.value.clone());
        };
        if let Some(cached) = self.riot_settings_cache.get(path) {
            if cached.stamp == stamp {
                return cached.value.clone();
            }
        }
        let Ok(raw) = fs::read_to_string(path) else {
            return self
                .riot_settings_cache
                .get(path)
                .and_then(|c| c.value.clone());
        };
        let info = parse_riot_product_info(&raw, product, patchline);
        self.riot_settings_cache.insert(
            path.to_path_buf(),
            CachedFile {
                stamp,
                value: info.clone(),
            },
        );
        info
    }
}

fn sort_updates(updates: &mut [GameUpdate]) {
    updates.sort_by(|a, b| {
        a.state
            .sort_rank()
            .cmp(&b.state.sort_rank())
            .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
            .then_with(|| a.game_id.cmp(&b.game_id))
    });
}

// ---------------------------------------------------------------------------
// Steam ACF parsing and classification
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Epic Games manifest and .egstore inspection
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Riot Games local update-status.json
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests;
