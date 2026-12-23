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

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct SteamUpdateManifest {
    appid: String,
    name: String,
    state_flags: u32,
    bytes_to_download: u64,
    bytes_downloaded: u64,
    bytes_to_stage: u64,
    bytes_staged: u64,
    buildid: u64,
    target_build_id: u64,
    scheduled_auto_update: u64,
}

impl SteamUpdateManifest {
    fn has_newer_target_build(&self) -> bool {
        self.target_build_id != 0 && self.target_build_id != self.buildid
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum AcfParseResult {
    Complete(SteamUpdateManifest),
    Incomplete,
}

/// Parses a Steam `appmanifest_*.acf` while verifying balanced braces so partial writes
/// are rejected rather than misread.
fn parse_steam_acf_update_manifest(content: &str) -> AcfParseResult {
    let mut appid: Option<String> = None;
    let mut name: Option<String> = None;
    let mut state_flags: Option<u32> = None;
    let mut bytes_to_download: u64 = 0;
    let mut bytes_downloaded: u64 = 0;
    let mut bytes_to_stage: u64 = 0;
    let mut bytes_staged: u64 = 0;
    let mut buildid: u64 = 0;
    let mut target_build_id: u64 = 0;
    let mut scheduled_auto_update: u64 = 0;

    let mut depth: usize = 0;
    let mut seen_open = false;
    let mut in_quotes = false;
    let mut escaped = false;

    for line in content.lines() {
        let line_start_depth = depth;
        if line_start_depth == 1 && !in_quotes {
            let tokens = steam::extract_quoted_tokens(line);
            if tokens.len() >= 2 {
                let key = tokens[0].as_str();
                let val = tokens[1].as_str();
                match key {
                    "appid" if !val.is_empty() => appid = Some(val.to_string()),
                    "name" if !val.is_empty() => name = Some(val.to_string()),
                    "StateFlags" => {
                        let Ok(parsed) = val.parse::<u32>() else {
                            return AcfParseResult::Incomplete;
                        };
                        state_flags = Some(parsed);
                    }
                    "BytesToDownload" => bytes_to_download = val.parse::<u64>().unwrap_or(0),
                    "BytesDownloaded" => bytes_downloaded = val.parse::<u64>().unwrap_or(0),
                    "BytesToStage" => bytes_to_stage = val.parse::<u64>().unwrap_or(0),
                    "BytesStaged" => bytes_staged = val.parse::<u64>().unwrap_or(0),
                    "buildid" => buildid = val.parse::<u64>().unwrap_or(0),
                    "TargetBuildID" => target_build_id = val.parse::<u64>().unwrap_or(0),
                    "ScheduledAutoUpdate" => {
                        scheduled_auto_update = val.parse::<u64>().unwrap_or(0);
                    }
                    _ => {}
                }
            }
        }

        for ch in line.chars() {
            if in_quotes {
                if escaped {
                    escaped = false;
                } else if ch == '\\' {
                    escaped = true;
                } else if ch == '"' {
                    in_quotes = false;
                }
                continue;
            }
            match ch {
                '"' => in_quotes = true,
                '{' => {
                    seen_open = true;
                    depth += 1;
                }
                '}' => {
                    if depth == 0 {
                        return AcfParseResult::Incomplete;
                    }
                    depth -= 1;
                }
                _ => {}
            }
        }
    }

    if !seen_open || depth != 0 || in_quotes {
        return AcfParseResult::Incomplete;
    }

    let (Some(appid), Some(name), Some(state_flags)) = (appid, name, state_flags) else {
        return AcfParseResult::Incomplete;
    };

    AcfParseResult::Complete(SteamUpdateManifest {
        appid,
        name,
        state_flags,
        bytes_to_download,
        bytes_downloaded,
        bytes_to_stage,
        bytes_staged,
        buildid,
        target_build_id,
        scheduled_auto_update,
    })
}

fn steam_manifest_to_update(m: &SteamUpdateManifest) -> Option<GameUpdate> {
    if steam::is_excluded_steam_tool(&m.appid, &m.name) {
        return None;
    }

    let f = m.state_flags;
    if f == 0 || (f & STEAM_STATE_UNINSTALLING) != 0 {
        return None;
    }
    if (f & STEAM_STATE_BACKUP_RUNNING) != 0 && (f & STEAM_INTERESTING_MASK) == 0 {
        return None;
    }
    // Installed and up-to-date (4), running (4|64), or plain uninstalled (1): never report.
    if (f & STEAM_INTERESTING_MASK) == 0 {
        return None;
    }

    let dl_remaining = m.bytes_to_download > 0 && m.bytes_downloaded < m.bytes_to_download;
    let has_dl = (f & STEAM_STATE_DOWNLOADING) != 0;
    let has_install = (f & STEAM_INSTALLING_MASK) != 0;
    let fully_installed = (f & STEAM_STATE_FULLY_INSTALLED) != 0;

    let state = if (f & STEAM_STATE_UPDATE_PAUSED) != 0 {
        UpdateState::Paused
    } else if has_dl && (!has_install || dl_remaining) {
        UpdateState::Downloading
    } else if has_install {
        UpdateState::Installing
    } else if (f & STEAM_STATE_UPDATE_RUNNING) != 0 {
        if m.bytes_to_stage > 0 && !dl_remaining {
            UpdateState::Installing
        } else {
            UpdateState::Downloading
        }
    } else if (f & STEAM_STATE_UPDATE_STOPPING) != 0 {
        UpdateState::Paused
    } else if (f & STEAM_STATE_UPDATE_STARTED) != 0 {
        if fully_installed
            && m.scheduled_auto_update > 0
            && m.bytes_downloaded == 0
            && m.bytes_staged == 0
        {
            UpdateState::Available
        } else {
            UpdateState::Queued
        }
    } else if !fully_installed {
        UpdateState::Queued
    } else {
        // Installed game with UpdateRequired / FilesMissing / FilesCorrupt (e.g. StateFlags = 6).
        // `TargetBuildID != buildid` or `ScheduledAutoUpdate > 0` typically accompany a waiting update.
        let _ = m.has_newer_target_build();
        UpdateState::Available
    };

    let new_install = !fully_installed && (m.buildid == 0 || (f & STEAM_STATE_UNINSTALLED) != 0);
    let (downloaded, total, progress) = steam_progress(state, m);

    Some(GameUpdate {
        game_id: format!("steam:{}", m.appid),
        store: "steam".to_string(),
        title: m.name.clone(),
        state,
        progress,
        downloaded,
        total,
        speed: None,
        new_install,
    })
}

fn steam_progress(
    state: UpdateState,
    m: &SteamUpdateManifest,
) -> (Option<u64>, Option<u64>, Option<f32>) {
    let ratio = |done: u64, total: u64| -> f32 {
        ((done.min(total) as f64) / (total as f64)).clamp(0.0, 1.0) as f32
    };

    match state {
        UpdateState::Installing => {
            if m.bytes_to_stage > 0 {
                let done = m.bytes_staged.min(m.bytes_to_stage);
                (
                    Some(done),
                    Some(m.bytes_to_stage),
                    Some(ratio(done, m.bytes_to_stage)),
                )
            } else if m.bytes_to_download > 0 {
                let done = m.bytes_downloaded.min(m.bytes_to_download);
                (
                    Some(done),
                    Some(m.bytes_to_download),
                    Some(ratio(done, m.bytes_to_download)),
                )
            } else {
                (None, None, None)
            }
        }
        UpdateState::Available => {
            if m.bytes_to_download > 0 {
                if m.bytes_downloaded > 0 {
                    let done = m.bytes_downloaded.min(m.bytes_to_download);
                    (
                        Some(done),
                        Some(m.bytes_to_download),
                        Some(ratio(done, m.bytes_to_download)),
                    )
                } else {
                    (None, Some(m.bytes_to_download), None)
                }
            } else {
                (None, None, None)
            }
        }
        UpdateState::Downloading | UpdateState::Paused | UpdateState::Queued => {
            if m.bytes_to_download > 0 {
                let done = m.bytes_downloaded.min(m.bytes_to_download);
                (
                    Some(done),
                    Some(m.bytes_to_download),
                    Some(ratio(done, m.bytes_to_download)),
                )
            } else if m.bytes_to_stage > 0 {
                let done = m.bytes_staged.min(m.bytes_to_stage);
                (
                    Some(done),
                    Some(m.bytes_to_stage),
                    Some(ratio(done, m.bytes_to_stage)),
                )
            } else {
                (None, None, None)
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Epic Games manifest and .egstore inspection
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Deserialize)]
struct RawEpicItem {
    #[serde(rename = "DisplayName", default)]
    display_name: String,
    #[serde(rename = "AppVersionString", default)]
    version: String,
    #[serde(rename = "InstallLocation", default)]
    install_location: String,
    #[serde(rename = "StagingLocation", default)]
    staging_location: String,
    #[serde(rename = "AppName", default)]
    app_name: String,
    #[serde(rename = "CatalogNamespace", default)]
    catalog_namespace: String,
    #[serde(rename = "CatalogItemId", default)]
    catalog_item_id: String,
    #[serde(rename = "bIsIncompleteInstall", default)]
    is_incomplete: bool,
    #[serde(rename = "AppCategories", default)]
    app_categories: Vec<String>,
}

#[derive(Clone, Debug)]
struct EpicItemEntry {
    display_name: String,
    version: String,
    install_location: String,
    staging_location: String,
    app_name: String,
    catalog_namespace: String,
    catalog_item_id: String,
    is_incomplete: bool,
}

fn parse_epic_item_entry(raw: &str) -> Result<Option<EpicItemEntry>, serde_json::Error> {
    let item: RawEpicItem = serde_json::from_str(raw)?;
    if item.display_name.trim().is_empty() || item.app_name.trim().is_empty() {
        return Ok(None);
    }
    if !item.app_categories.is_empty()
        && !item
            .app_categories
            .iter()
            .any(|c| c.eq_ignore_ascii_case("games"))
    {
        return Ok(None);
    }

    Ok(Some(EpicItemEntry {
        display_name: item.display_name,
        version: item.version,
        install_location: item.install_location,
        staging_location: item.staging_location,
        app_name: item.app_name,
        catalog_namespace: item.catalog_namespace,
        catalog_item_id: item.catalog_item_id,
        is_incomplete: item.is_incomplete,
    }))
}

fn resolve_epic_title(item: &EpicItemEntry, catalog: &HashMap<String, EpicCatalogEntry>) -> String {
    catalog
        .get(&format!(
            "{}:{}",
            item.catalog_namespace, item.catalog_item_id
        ))
        .or_else(|| catalog.get(&item.catalog_item_id))
        .map(|e| e.title.clone())
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| humanize_compact_title(&item.display_name))
}

/// Checks `.egstore/Pending`, `.egstore/bps`, and an optional `StagingLocation` for active
/// staging files. Empty directories (such as idle `.egstore/Pending`) return `None`.
fn inspect_epic_staging(
    install_location: Option<&str>,
    staging_location: Option<&str>,
) -> Option<StagingSnapshot> {
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Some(install) = install_location {
        let egstore = Path::new(install).join(".egstore");
        if egstore.is_dir() {
            roots.push(egstore.join("Pending"));
            roots.push(egstore.join("bps"));
        }
    }
    if let Some(staging) = staging_location {
        let staging_path = PathBuf::from(staging);
        if staging_path.is_dir() && !roots.contains(&staging_path) {
            roots.push(staging_path);
        }
    }

    let mut file_count = 0usize;
    let mut total_bytes = 0u64;
    let mut latest_mtime: Option<SystemTime> = None;

    for root in roots {
        if !root.is_dir() {
            continue;
        }
        scan_staging_dir(
            &root,
            0,
            &mut file_count,
            &mut total_bytes,
            &mut latest_mtime,
        );
    }

    (file_count > 0).then_some(StagingSnapshot {
        file_count,
        total_bytes,
        latest_mtime,
    })
}

fn scan_staging_dir(
    dir: &Path,
    depth: usize,
    file_count: &mut usize,
    total_bytes: &mut u64,
    latest_mtime: &mut Option<SystemTime>,
) {
    if depth > MAX_EPIC_STAGING_DEPTH || *file_count >= MAX_EPIC_STAGING_ENTRIES {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };

    let mut dir_has_files = false;
    for entry in entries.flatten() {
        if *file_count >= MAX_EPIC_STAGING_ENTRIES {
            break;
        }
        let path = entry.path();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.is_file() {
            dir_has_files = true;
            *file_count += 1;
            *total_bytes = total_bytes.saturating_add(meta.len());
            if let Ok(modified) = meta.modified() {
                update_latest(latest_mtime, modified);
            }
        } else if meta.is_dir() {
            let before = *file_count;
            scan_staging_dir(&path, depth + 1, file_count, total_bytes, latest_mtime);
            if *file_count > before {
                dir_has_files = true;
            }
        }
    }

    if dir_has_files {
        if let Ok(modified) = fs::metadata(dir).and_then(|m| m.modified()) {
            update_latest(latest_mtime, modified);
        }
    }
}

fn update_latest(slot: &mut Option<SystemTime>, candidate: SystemTime) {
    if slot.is_none_or(|prev| candidate > prev) {
        *slot = Some(candidate);
    }
}

fn classify_epic_state(
    has_pending_manifest: bool,
    has_incomplete_manifest: bool,
    staging: Option<StagingSnapshot>,
    staging_changed: bool,
    now_wall: SystemTime,
) -> Option<UpdateState> {
    if !has_pending_manifest && !has_incomplete_manifest && staging.is_none() {
        return None;
    }

    let recently_active = staging_changed
        || staging.and_then(|s| s.latest_mtime).is_some_and(|mtime| {
            now_wall
                .duration_since(mtime)
                .map(|age| age <= EPIC_ACTIVE_WINDOW)
                .unwrap_or(true)
        });

    if recently_active {
        Some(UpdateState::Downloading)
    } else if staging.is_some() || has_incomplete_manifest {
        Some(UpdateState::Paused)
    } else {
        Some(UpdateState::Queued)
    }
}

// ---------------------------------------------------------------------------
// Riot Games local update-status.json
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Deserialize)]
struct RawRiotUpdateStatusFile {
    #[serde(default)]
    status: RiotUpdateStatus,
}

#[derive(Clone, Debug, Default, Deserialize)]
struct RiotUpdateStatus {
    #[serde(rename = "updateAvailable", default)]
    update_available: bool,
    #[serde(rename = "updateRequired", default)]
    update_required: bool,
}

#[derive(Clone, Debug)]
struct RiotProductInfo {
    install_dir: String,
    title: String,
}

fn parse_riot_update_status(raw: &str) -> Result<RiotUpdateStatus, serde_json::Error> {
    let parsed: RawRiotUpdateStatusFile = serde_json::from_str(raw)?;
    Ok(parsed.status)
}

fn parse_riot_product_info(yaml: &str, product: &str, patchline: &str) -> Option<RiotProductInfo> {
    let raw_dir = riot::yaml_top_level(yaml, "product_install_full_path")?;
    let install_dir = raw_dir
        .trim()
        .trim_matches('"')
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_string();
    if install_dir.is_empty() {
        return None;
    }
    let mut title = riot::riot_title(product, yaml, &install_dir);
    if patchline != "live" {
        title = format!("{title} ({})", patchline.to_uppercase());
    }
    Some(RiotProductInfo { install_dir, title })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "vesper_updates_{tag}_{}_{nonce}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn steam_acf(m: &SteamUpdateManifest) -> String {
        format!(
            r#""AppState"
{{
    "appid" "{}"
    "Universe" "1"
    "name" "{}"
    "StateFlags" "{}"
    "installdir" "{}"
    "buildid" "{}"
    "BytesToDownload" "{}"
    "BytesDownloaded" "{}"
    "BytesToStage" "{}"
    "BytesStaged" "{}"
    "TargetBuildID" "{}"
    "ScheduledAutoUpdate" "{}"
    "UserConfig"
    {{
        "name" "nested_should_not_override"
    }}
}}
"#,
            m.appid,
            m.name,
            m.state_flags,
            m.name,
            m.buildid,
            m.bytes_to_download,
            m.bytes_downloaded,
            m.bytes_to_stage,
            m.bytes_staged,
            m.target_build_id,
            m.scheduled_auto_update
        )
    }

    #[test]
    fn update_state_serializes_in_lowercase() {
        assert_eq!(
            serde_json::to_string(&UpdateState::Queued).unwrap(),
            "\"queued\""
        );
        assert_eq!(
            serde_json::to_string(&UpdateState::Downloading).unwrap(),
            "\"downloading\""
        );
        assert_eq!(
            serde_json::to_string(&UpdateState::Paused).unwrap(),
            "\"paused\""
        );
        assert_eq!(
            serde_json::to_string(&UpdateState::Installing).unwrap(),
            "\"installing\""
        );
        assert_eq!(
            serde_json::to_string(&UpdateState::Available).unwrap(),
            "\"available\""
        );
    }

    #[test]
    fn steam_installed_up_to_date_and_tools_never_appear() {
        // StateFlags = 4 (installed and up to date), even with TargetBuildID = 0.
        let up_to_date = steam_acf(&SteamUpdateManifest {
            appid: "431960".into(),
            name: "Wallpaper Engine".into(),
            state_flags: 4,
            buildid: 27098361,
            ..Default::default()
        });
        let AcfParseResult::Complete(parsed) = parse_steam_acf_update_manifest(&up_to_date) else {
            panic!("should parse");
        };
        assert_eq!(parsed.name, "Wallpaper Engine");
        assert!(steam_manifest_to_update(&parsed).is_none());

        // StateFlags = 4 | 64 (installed and currently running).
        let running = steam_acf(&SteamUpdateManifest {
            appid: "1245620".into(),
            name: "ELDEN RING".into(),
            state_flags: 68,
            buildid: 100,
            target_build_id: 100,
            ..Default::default()
        });
        let AcfParseResult::Complete(parsed) = parse_steam_acf_update_manifest(&running) else {
            panic!("should parse");
        };
        assert!(steam_manifest_to_update(&parsed).is_none());

        // StateFlags = 2048 | 4 (uninstalling).
        let uninstalling = steam_acf(&SteamUpdateManifest {
            appid: "1245620".into(),
            name: "ELDEN RING".into(),
            state_flags: 2052,
            buildid: 100,
            target_build_id: 100,
            ..Default::default()
        });
        let AcfParseResult::Complete(parsed) = parse_steam_acf_update_manifest(&uninstalling)
        else {
            panic!("should parse");
        };
        assert!(steam_manifest_to_update(&parsed).is_none());

        // Steamworks Common Redistributables (228980) must be excluded even with UpdateRequired.
        let tool = steam_acf(&SteamUpdateManifest {
            appid: "228980".into(),
            name: "Steamworks Common Redistributables".into(),
            state_flags: 6,
            bytes_to_download: 1000,
            buildid: 1,
            target_build_id: 2,
            ..Default::default()
        });
        let AcfParseResult::Complete(parsed) = parse_steam_acf_update_manifest(&tool) else {
            panic!("should parse");
        };
        assert!(steam_manifest_to_update(&parsed).is_none());
    }

    #[test]
    fn steam_classifies_all_update_and_install_states() {
        // Available / scheduled update (StateFlags = 6 = FullyInstalled | UpdateRequired).
        let available = steam_acf(&SteamUpdateManifest {
            appid: "1097150".into(),
            name: "Fall Guys".into(),
            state_flags: 6,
            bytes_to_download: 75_060_048,
            buildid: 24457741,
            target_build_id: 26765941,
            scheduled_auto_update: 1797995208,
            ..Default::default()
        });
        let AcfParseResult::Complete(m) = parse_steam_acf_update_manifest(&available) else {
            panic!("valid");
        };
        let u = steam_manifest_to_update(&m).unwrap();
        assert_eq!(u.game_id, "steam:1097150");
        assert_eq!(u.store, "steam");
        assert_eq!(u.state, UpdateState::Available);
        assert_eq!(u.downloaded, None);
        assert_eq!(u.total, Some(75_060_048));
        assert_eq!(u.progress, None);
        assert!(!u.new_install);

        // Downloading new install (UpdateRequired | UpdateRunning | UpdateStarted | Downloading).
        let flags_dl_new = STEAM_STATE_UPDATE_REQUIRED
            | STEAM_STATE_UPDATE_RUNNING
            | STEAM_STATE_UPDATE_STARTED
            | STEAM_STATE_DOWNLOADING;
        let dl_new = steam_acf(&SteamUpdateManifest {
            appid: "1245620".into(),
            name: "ELDEN RING".into(),
            state_flags: flags_dl_new,
            bytes_downloaded: 250,
            bytes_to_download: 1000,
            target_build_id: 500,
            ..Default::default()
        });
        let AcfParseResult::Complete(m) = parse_steam_acf_update_manifest(&dl_new) else {
            panic!("valid");
        };
        let u = steam_manifest_to_update(&m).unwrap();
        assert_eq!(u.state, UpdateState::Downloading);
        assert_eq!(u.downloaded, Some(250));
        assert_eq!(u.total, Some(1000));
        assert!((u.progress.unwrap() - 0.25).abs() < 1e-5);
        assert!(u.new_install);

        // Downloading + Staging simultaneously, bytes still left to download -> Downloading.
        let dl_and_stage = steam_acf(&SteamUpdateManifest {
            appid: "1245620".into(),
            name: "ELDEN RING".into(),
            state_flags: STEAM_STATE_FULLY_INSTALLED
                | STEAM_STATE_UPDATE_REQUIRED
                | STEAM_STATE_DOWNLOADING
                | STEAM_STATE_STAGING,
            bytes_downloaded: 500,
            bytes_to_download: 1000,
            bytes_staged: 200,
            bytes_to_stage: 2000,
            buildid: 100,
            target_build_id: 101,
            ..Default::default()
        });
        let AcfParseResult::Complete(m) = parse_steam_acf_update_manifest(&dl_and_stage) else {
            panic!("valid");
        };
        let u = steam_manifest_to_update(&m).unwrap();
        assert_eq!(u.state, UpdateState::Downloading);
        assert_eq!(u.downloaded, Some(500));
        assert_eq!(u.total, Some(1000));
        assert!(!u.new_install);

        // Staging after download finished -> Installing with staging progress.
        let staging = steam_acf(&SteamUpdateManifest {
            appid: "1245620".into(),
            name: "ELDEN RING".into(),
            state_flags: STEAM_STATE_FULLY_INSTALLED
                | STEAM_STATE_UPDATE_REQUIRED
                | STEAM_STATE_UPDATE_RUNNING
                | STEAM_STATE_STAGING,
            bytes_downloaded: 1000,
            bytes_to_download: 1000,
            bytes_staged: 1500,
            bytes_to_stage: 2000,
            buildid: 100,
            target_build_id: 101,
            ..Default::default()
        });
        let AcfParseResult::Complete(m) = parse_steam_acf_update_manifest(&staging) else {
            panic!("valid");
        };
        let u = steam_manifest_to_update(&m).unwrap();
        assert_eq!(u.state, UpdateState::Installing);
        assert_eq!(u.downloaded, Some(1500));
        assert_eq!(u.total, Some(2000));
        assert!((u.progress.unwrap() - 0.75).abs() < 1e-5);

        // Paused update.
        let paused = steam_acf(&SteamUpdateManifest {
            appid: "1245620".into(),
            name: "ELDEN RING".into(),
            state_flags: STEAM_STATE_FULLY_INSTALLED
                | STEAM_STATE_UPDATE_REQUIRED
                | STEAM_STATE_UPDATE_PAUSED
                | STEAM_STATE_UPDATE_STARTED,
            bytes_downloaded: 400,
            bytes_to_download: 1000,
            buildid: 100,
            target_build_id: 101,
            ..Default::default()
        });
        let AcfParseResult::Complete(m) = parse_steam_acf_update_manifest(&paused) else {
            panic!("valid");
        };
        let u = steam_manifest_to_update(&m).unwrap();
        assert_eq!(u.state, UpdateState::Paused);
        assert_eq!(u.downloaded, Some(400));
        assert_eq!(u.total, Some(1000));

        // Queued update (UpdateStarted without Running/Paused).
        let queued = steam_acf(&SteamUpdateManifest {
            appid: "1245620".into(),
            name: "ELDEN RING".into(),
            state_flags: STEAM_STATE_FULLY_INSTALLED
                | STEAM_STATE_UPDATE_REQUIRED
                | STEAM_STATE_UPDATE_STARTED,
            bytes_to_download: 1000,
            buildid: 100,
            target_build_id: 101,
            ..Default::default()
        });
        let AcfParseResult::Complete(m) = parse_steam_acf_update_manifest(&queued) else {
            panic!("valid");
        };
        assert!(m.has_newer_target_build());
        let u = steam_manifest_to_update(&m).unwrap();
        assert_eq!(u.state, UpdateState::Queued);
        assert!(!u.new_install);

        // Scheduled update (UpdateStarted + ScheduledAutoUpdate > 0 + 0 downloaded) -> Available.
        let scheduled = steam_acf(&SteamUpdateManifest {
            appid: "1245620".into(),
            name: "ELDEN RING".into(),
            state_flags: STEAM_STATE_FULLY_INSTALLED
                | STEAM_STATE_UPDATE_REQUIRED
                | STEAM_STATE_UPDATE_STARTED,
            bytes_to_download: 1000,
            buildid: 100,
            target_build_id: 101,
            scheduled_auto_update: 1797995208,
            ..Default::default()
        });
        let AcfParseResult::Complete(m) = parse_steam_acf_update_manifest(&scheduled) else {
            panic!("valid");
        };
        let u = steam_manifest_to_update(&m).unwrap();
        assert_eq!(u.state, UpdateState::Available);
        assert!(!u.new_install);
    }

    #[test]
    fn steam_partial_write_keeps_previous_state_without_flickering() {
        let dir = temp_dir("steam_partial");
        let steamapps = dir.join("steamapps");
        fs::create_dir_all(&steamapps).unwrap();
        let manifest_path = steamapps.join("appmanifest_1245620.acf");

        let flags_dl = STEAM_STATE_FULLY_INSTALLED
            | STEAM_STATE_UPDATE_REQUIRED
            | STEAM_STATE_UPDATE_RUNNING
            | STEAM_STATE_UPDATE_STARTED
            | STEAM_STATE_DOWNLOADING;

        fs::write(
            &manifest_path,
            steam_acf(&SteamUpdateManifest {
                appid: "1245620".into(),
                name: "ELDEN RING".into(),
                state_flags: flags_dl,
                bytes_downloaded: 1_000,
                bytes_to_download: 10_000,
                buildid: 1,
                target_build_id: 2,
                ..Default::default()
            }),
        )
        .unwrap();

        let sources = UpdateSources {
            epic_launcher_dir: None,
            steam_libraries: vec![dir.clone()],
            ..Default::default()
        };
        let mut tracker = UpdateTracker::new_with_catalog(HashMap::new());
        let t0 = Instant::now();
        let wall = SystemTime::now();

        let r0 = tracker.poll_sources(&sources, t0, wall);
        assert_eq!(r0.len(), 1);
        assert_eq!(r0[0].downloaded, Some(1_000));
        assert_eq!(r0[0].speed, None);

        // Simulate Steam truncating the manifest mid-write.
        fs::write(
            &manifest_path,
            "\"AppState\"\n{\n\t\"appid\"\t\t\"1245620\"\n",
        )
        .unwrap();
        let r1 = tracker.poll_sources(&sources, t0 + Duration::from_secs(2), wall);
        assert_eq!(
            r1.len(),
            1,
            "must keep previous entry instead of flickering"
        );
        assert_eq!(r1[0].downloaded, Some(1_000));
        assert_eq!(r1[0].state, UpdateState::Downloading);

        // Steam finishes writing updated byte count at t0 + 4s (4000 bytes over 4s = 1000 B/s).
        // The file has its first size again: only its date tells them apart, and it moves by steps.
        std::thread::sleep(Duration::from_millis(50));
        fs::write(
            &manifest_path,
            steam_acf(&SteamUpdateManifest {
                appid: "1245620".into(),
                name: "ELDEN RING".into(),
                state_flags: flags_dl,
                bytes_downloaded: 5_000,
                bytes_to_download: 10_000,
                buildid: 1,
                target_build_id: 2,
                ..Default::default()
            }),
        )
        .unwrap();
        let r2 = tracker.poll_sources(&sources, t0 + Duration::from_secs(4), wall);
        assert_eq!(r2.len(), 1);
        assert_eq!(r2[0].downloaded, Some(5_000));
        assert_eq!(r2[0].speed, Some(1_000));

        // Update completes (StateFlags = 4) -> disappears cleanly.
        fs::write(
            &manifest_path,
            steam_acf(&SteamUpdateManifest {
                appid: "1245620".into(),
                name: "ELDEN RING".into(),
                state_flags: 4,
                buildid: 2,
                target_build_id: 2,
                ..Default::default()
            }),
        )
        .unwrap();
        let r3 = tracker.poll_sources(&sources, t0 + Duration::from_secs(6), wall);
        assert!(r3.is_empty());

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn speed_smoothing_handles_flushes_changes_and_stalls() {
        let t0 = Instant::now();
        let mut s = SpeedSample::new(UpdateState::Downloading, 0, t0);

        // No progress yet after 2s (Steam hasn't flushed) -> still None, baseline kept at t0.
        assert_eq!(
            s.update(UpdateState::Downloading, 0, t0 + Duration::from_secs(2)),
            None
        );

        // 40 MB after 4s -> 10 MB/s.
        assert_eq!(
            s.update(
                UpdateState::Downloading,
                40_000_000,
                t0 + Duration::from_secs(4)
            ),
            Some(10_000_000)
        );

        // 2s later, no flush yet -> keeps previous smoothed speed instead of dipping to 0.
        assert_eq!(
            s.update(
                UpdateState::Downloading,
                40_000_000,
                t0 + Duration::from_secs(6)
            ),
            Some(10_000_000)
        );

        // 2s later (4s since last delta), 8 MB more -> 2 MB/s instant, smoothed = 0.35*2M + 0.65*10M = 7.2M.
        assert_eq!(
            s.update(
                UpdateState::Downloading,
                48_000_000,
                t0 + Duration::from_secs(8)
            ),
            Some(7_200_000)
        );

        // Stalled past timeout -> cleared to None.
        assert_eq!(
            s.update(
                UpdateState::Downloading,
                48_000_000,
                t0 + Duration::from_secs(25)
            ),
            None
        );

        // Switching to Installing resets baseline so staging bytes aren't subtracted from download bytes.
        assert_eq!(
            s.update(
                UpdateState::Installing,
                100_000_000,
                t0 + Duration::from_secs(27)
            ),
            None
        );
    }

    #[test]
    fn epic_detects_pending_incomplete_and_egstore_without_false_positives() {
        let dir = temp_dir("epic");
        let manifests = dir.join("Manifests");
        let pending_dir = manifests.join("Pending");
        fs::create_dir_all(&pending_dir).unwrap();

        // 1. Installed game with an EMPTY .egstore/Pending folder -> must NOT be reported!
        let idle_game = dir.join("IdleGame");
        fs::create_dir_all(idle_game.join(".egstore").join("Pending")).unwrap();
        fs::write(idle_game.join(".egstore").join("AAA.manifest"), b"ok").unwrap();
        let idle_json = serde_json::json!({
            "DisplayName": "Idle Game",
            "InstallLocation": idle_game.to_string_lossy(),
            "AppName": "IdleApp",
            "CatalogNamespace": "ns1",
            "CatalogItemId": "id1",
            "bIsIncompleteInstall": false,
            "AppCategories": ["games"]
        });
        fs::write(manifests.join("AAA.item"), idle_json.to_string()).unwrap();

        // 2. Installed game currently updating (non-empty .egstore/bps).
        let updating_game = dir.join("UpdatingGame");
        fs::create_dir_all(updating_game.join(".egstore").join("bps").join("Install")).unwrap();
        fs::write(
            updating_game
                .join(".egstore")
                .join("bps")
                .join("Install")
                .join("chunk.01"),
            b"data",
        )
        .unwrap();
        let upd_json = serde_json::json!({
            "DisplayName": "RocketLeague",
            "InstallLocation": updating_game.to_string_lossy(),
            "AppName": "Sugar",
            "CatalogNamespace": "ns2",
            "CatalogItemId": "id2",
            "bIsIncompleteInstall": false,
            "AppCategories": ["games"]
        });
        fs::write(manifests.join("BBB.item"), upd_json.to_string()).unwrap();

        // 3. Brand new install in Manifests/Pending (not yet in Manifests/).
        let new_game = dir.join("NewGame");
        let new_json = serde_json::json!({
            "DisplayName": "Alan Wake 2",
            "InstallLocation": new_game.to_string_lossy(),
            "AppName": "AlanWake2",
            "CatalogNamespace": "ns3",
            "CatalogItemId": "id3",
            "bIsIncompleteInstall": true,
            "AppCategories": ["games"]
        });
        fs::write(pending_dir.join("CCC.item"), new_json.to_string()).unwrap();

        // 4. Incomplete install with stale/no staging -> Paused, new_install = true.
        let paused_game = dir.join("PausedGame");
        fs::create_dir_all(&paused_game).unwrap();
        let paused_json = serde_json::json!({
            "DisplayName": "Control",
            "InstallLocation": paused_game.to_string_lossy(),
            "AppName": "ControlApp",
            "CatalogNamespace": "ns4",
            "CatalogItemId": "id4",
            "bIsIncompleteInstall": true,
            "AppCategories": ["games"]
        });
        fs::write(manifests.join("DDD.item"), paused_json.to_string()).unwrap();

        let sources = UpdateSources {
            epic_launcher_dir: None,
            epic_manifest_dirs: vec![manifests],
            ..Default::default()
        };
        let mut tracker = UpdateTracker::new_with_catalog(HashMap::new());
        let updates = tracker.poll_sources(&sources, Instant::now(), SystemTime::now());

        // IdleGame must NOT be present.
        assert!(!updates.iter().any(|u| u.game_id == "epic:IdleApp"));
        assert_eq!(updates.len(), 3);

        // Sorted: Downloading -> Queued -> Paused.
        assert_eq!(updates[0].game_id, "epic:Sugar");
        assert_eq!(updates[0].title, "Rocket League");
        assert_eq!(updates[0].state, UpdateState::Downloading);
        assert_eq!(updates[0].progress, None);
        assert_eq!(updates[0].downloaded, None);
        assert_eq!(updates[0].total, None);
        assert!(!updates[0].new_install);

        assert_eq!(updates[1].game_id, "epic:AlanWake2");
        assert_eq!(updates[1].state, UpdateState::Queued);
        assert_eq!(updates[1].progress, None);
        assert!(updates[1].new_install);

        assert_eq!(updates[2].game_id, "epic:ControlApp");
        assert_eq!(updates[2].state, UpdateState::Paused);
        assert_eq!(updates[2].progress, None);
        assert!(updates[2].new_install);

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn epic_pending_update_of_installed_game_is_not_new_install_and_handles_partial_json() {
        let dir = temp_dir("epic_update");
        let manifests = dir.join("Manifests");
        let pending_dir = manifests.join("Pending");
        let game_dir = dir.join("Fortnite");
        fs::create_dir_all(&pending_dir).unwrap();
        fs::create_dir_all(&game_dir).unwrap();

        let item = serde_json::json!({
            "DisplayName": "Fortnite",
            "InstallLocation": game_dir.to_string_lossy(),
            "AppName": "Fortnite",
            "CatalogNamespace": "fn",
            "CatalogItemId": "fn_id",
            "bIsIncompleteInstall": false,
            "AppCategories": ["games"]
        });
        fs::write(manifests.join("FN.item"), item.to_string()).unwrap();
        let pending_path = pending_dir.join("FN_new.item");
        fs::write(&pending_path, item.to_string()).unwrap();

        let sources = UpdateSources {
            epic_launcher_dir: None,
            epic_manifest_dirs: vec![manifests],
            ..Default::default()
        };
        let mut tracker = UpdateTracker::new_with_catalog(HashMap::new());
        let t0 = Instant::now();
        let wall = SystemTime::now();

        let r0 = tracker.poll_sources(&sources, t0, wall);
        assert_eq!(r0.len(), 1);
        assert_eq!(r0[0].game_id, "epic:Fortnite");
        assert_eq!(r0[0].state, UpdateState::Queued);
        assert!(!r0[0].new_install);

        // Truncate pending manifest mid-write -> previous state is preserved.
        fs::write(&pending_path, "{\"DisplayName\": \"Fort").unwrap();
        let r1 = tracker.poll_sources(&sources, t0 + Duration::from_secs(2), wall);
        assert_eq!(r1.len(), 1);
        assert_eq!(r1[0].game_id, "epic:Fortnite");
        assert_eq!(r1[0].state, UpdateState::Queued);

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn epic_new_launcher_reports_waiting_updates_and_groups_add_ons() {
        use crate::stores::epic_launcher::tests::{available, transition};
        let dir = temp_dir("eglv2");
        let manifests = dir.join("Manifests");
        let catalog = epic_launcher::catalog_path(&dir);
        fs::create_dir_all(&manifests).unwrap();
        fs::create_dir_all(dir.join("logs")).unwrap();
        fs::create_dir_all(catalog.parent().unwrap()).unwrap();
        for (app, item, version) in [("9631", "among", "7489"), ("Sugar", "rl", "62"), ("Fortnite", "fn1", "44")] {
            let json = serde_json::json!({
                "DisplayName": app, "AppName": app, "AppVersionString": version,
                "CatalogItemId": item, "CatalogNamespace": "ns", "AppCategories": ["games"]
            });
            fs::write(manifests.join(format!("{app}.item")), json.to_string()).unwrap();
        }
        let item = |id: &str, title: &str, main: Option<&str>| {
            serde_json::json!({ "item": {
                "id": id, "namespace": "ns", "title": title, "keyImages": [],
                "mainGameItem": main.map(|m| serde_json::json!({ "id": m }))
            }})
        };
        let json = serde_json::json!({ "items": {
            "among": item("among", "Among Us", None),
            "fn1": item("fn1", "Fortnite", None),
            "lego": item("lego", "Contenu de LEGO Fortnite", Some("fn1")),
            "new": item("new", "Alan Wake 2", None),
            "broken": { "item": { "id": 12 } }
        }});
        fs::write(&catalog, json.to_string()).unwrap();

        let log = [
            available("ns:among:9631", "7489", "7793"),
            // Already updated: the manifest moved on to 62
            available("ns:rl:Sugar", "61", "62"),
            transition("ns:fn1:Fortnite", "Some(Queued)", "Updating"),
            available("ns:lego:LegoApp", "43", "44"),
            transition("ns:new:Wake", "Some(CanInstall)", "Queued"),
            // Neither installed nor being installed
            available("ns:ghost:Ghost", "1", "2"),
        ]
        .concat();
        fs::write(dir.join("logs").join("EpicGamesLauncher_2026-12-19_08-30-32.log"), log).unwrap();

        let sources = UpdateSources {
            epic_manifest_dirs: vec![manifests],
            epic_launcher_dir: Some(dir.clone()),
            ..Default::default()
        };
        let mut tracker = UpdateTracker::new_with_catalog(HashMap::new());
        let updates = tracker.poll_sources(&sources, Instant::now(), SystemTime::now());
        let mut seen: Vec<_> = updates
            .iter()
            .map(|u| (u.game_id.as_str(), u.title.as_str(), u.state, u.new_install))
            .collect();
        seen.sort_by_key(|u| u.0);
        assert_eq!(
            seen,
            [
                ("epic:9631", "Among Us", UpdateState::Available, false),
                ("epic:Fortnite", "Fortnite", UpdateState::Downloading, false),
                ("epic:Wake", "Alan Wake 2", UpdateState::Queued, true),
            ]
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn current_returns_immediately() {
        let _ = current();
    }

    #[test]
    fn riot_reports_only_installed_products_with_available_update() {
        let dir = temp_dir("riot");
        let meta = dir.join("Metadata");
        let val_install = dir.join("VALORANT").join("live");
        let lol_install = dir.join("LoL").join("live");
        fs::create_dir_all(&val_install).unwrap();
        fs::create_dir_all(&lol_install).unwrap();

        let add_riot = |name: &str, install: Option<&Path>, avail: bool, req: bool| {
            let folder = meta.join(name);
            fs::create_dir_all(&folder).unwrap();
            let mut yaml = "patching_policy: \"manual\"\n".to_string();
            if let Some(p) = install {
                yaml += &format!(
                    "product_install_full_path: \"{}\"\n",
                    p.to_string_lossy().replace('\\', "/")
                );
            }
            fs::write(folder.join(format!("{name}.product_settings.yaml")), yaml).unwrap();
            let status = serde_json::json!({
                "productSessionId": "test",
                "status": { "updateAvailable": avail, "updateRequired": req }
            });
            fs::write(
                folder.join(format!("{name}.update-status.json")),
                status.to_string(),
            )
            .unwrap();
        };

        add_riot("valorant.live", Some(&val_install), false, false);
        add_riot("league_of_legends.live", Some(&lol_install), true, false);
        add_riot("bacon.live", None, true, true);

        let sources = UpdateSources {
            epic_launcher_dir: None,
            riot_metadata_dir: Some(meta),
            ..Default::default()
        };
        let mut tracker = UpdateTracker::new_with_catalog(HashMap::new());
        let updates = tracker.poll_sources(&sources, Instant::now(), SystemTime::now());

        assert_eq!(updates.len(), 1);
        assert_eq!(updates[0].game_id, "riot:league_of_legends.live");
        assert_eq!(updates[0].store, "riot");
        assert_eq!(updates[0].title, "League of Legends");
        assert_eq!(updates[0].state, UpdateState::Available);
        assert_eq!(updates[0].progress, None);
        assert!(!updates[0].new_install);

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn poll_interval_speeds_up_only_for_active_states() {
        let make = |state| GameUpdate {
            game_id: "steam:1".to_string(),
            store: "steam".to_string(),
            title: "Test".to_string(),
            state,
            progress: None,
            downloaded: None,
            total: None,
            speed: None,
            new_install: false,
        };

        assert_eq!(poll_interval(&[]), IDLE_POLL_INTERVAL);
        assert_eq!(
            poll_interval(&[make(UpdateState::Available)]),
            IDLE_POLL_INTERVAL
        );
        assert_eq!(
            poll_interval(&[make(UpdateState::Paused)]),
            IDLE_POLL_INTERVAL
        );
        assert_eq!(
            poll_interval(&[make(UpdateState::Queued)]),
            ACTIVE_POLL_INTERVAL
        );
        assert_eq!(
            poll_interval(&[make(UpdateState::Downloading)]),
            ACTIVE_POLL_INTERVAL
        );
        assert_eq!(
            poll_interval(&[make(UpdateState::Installing)]),
            ACTIVE_POLL_INTERVAL
        );
    }

    #[test]
    fn downloads_uri_maps_known_stores_and_rejects_unknown() {
        assert_eq!(
            downloads_uri_for_store("steam").unwrap(),
            "steam://open/downloads"
        );
        assert_eq!(
            downloads_uri_for_store("EPIC").unwrap(),
            "com.epicgames.launcher://library"
        );
        assert_eq!(
            downloads_uri_for_store("xbox").unwrap(),
            "ms-windows-store://downloadsandupdates"
        );
        assert!(downloads_uri_for_store("manual").is_err());
        assert!(open_launcher("manual").is_err());
    }

    #[test]
    #[ignore = "reads the real store manifests installed on this PC; read-only"]
    fn real_pc_updates_scan() {
        let sources = discover_sources();
        println!("Steam libraries: {:?}", sources.steam_libraries);
        println!("Epic manifest dirs: {:?}", sources.epic_manifest_dirs);
        println!("Riot metadata dir: {:?}", sources.riot_metadata_dir);

        let mut tracker = UpdateTracker::new();
        let updates = tracker.poll_sources(&sources, Instant::now(), SystemTime::now());
        println!("Detected updates ({}):", updates.len());
        for u in &updates {
            println!("  {u:?}");
        }
    }
}
