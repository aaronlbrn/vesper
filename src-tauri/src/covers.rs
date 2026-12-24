use crate::artwork_protocol::game_art_url;
use crate::official::{fetch_official, GameDetails, OfficialArt, RemoteImage};
use crate::stores::DetectedGame;
use base64::Engine;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::env;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};

const MAX_DOWNLOAD_BYTES: u64 = crate::stores::MAX_COVER_BYTES;
/// Publishers change their pictures for events: how long before looking again.
const REFRESH_AFTER_SECS: u64 = 6 * 3600;
const AUTO_REFRESH_PERIOD: Duration = Duration::from_secs(3600);
const INDEX_FLUSH_INTERVAL: Duration = Duration::from_secs(2);
const WATCHDOG_PAUSE_POLL: Duration = Duration::from_millis(500);
const MAX_CONCURRENT_WORKERS: usize = 4;
const MAX_HTTP_ATTEMPTS: usize = 3;
const DEFAULT_RATE_LIMIT_DELAY: Duration = Duration::from_secs(2);
const MAX_RATE_LIMIT_DELAY: Duration = Duration::from_secs(60);
const ART_EXTENSIONS: [&str; 3] = ["jpg", "png", "webp"];
const POSTER_QUERY: &str = "dimensions=600x900,660x930,342x482&types=static";
const SGDB_API_BASE: &str = "https://www.steamgriddb.com/api/v2";

#[derive(Debug, Clone, Default, Serialize)]
pub struct CoverReadyEvent {
    pub game_id: String,
    pub cover_data_url: Option<String>,
    pub hero_data_url: Option<String>,
    pub logo_data_url: Option<String>,
    pub details: Option<GameDetails>,
}

/// The three pictures kept for each game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArtKind {
    /// Vertical 2:3 cover
    Poster,
    /// Full screen background, without text
    Hero,
    /// Title of the game in its own lettering
    Logo,
}

impl ArtKind {
    pub const ALL: [ArtKind; 3] = [ArtKind::Poster, ArtKind::Hero, ArtKind::Logo];

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.name() == name)
    }

    fn name(self) -> &'static str {
        match self {
            ArtKind::Poster => "poster",
            ArtKind::Hero => "hero",
            ArtKind::Logo => "logo",
        }
    }

    fn stem(self, game_id: &str) -> String {
        format!("{}_{}", sanitize_id(game_id), self.name())
    }
}

/// What is known of the pictures of a game, so that only what changed is downloaded again.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct ArtRecord {
    checked_at: u64,
    details: Option<GameDetails>,
    /// Version of the saved picture, by kind name
    versions: BTreeMap<String, String>,
    /// Kinds chosen by the user, never replaced automatically
    pinned: Vec<String>,
    /// Name the last answer is for
    asked: String,
}

impl ArtRecord {
    fn is_pinned(&self, kind: ArtKind) -> bool {
        self.pinned.iter().any(|k| k == kind.name())
    }
}

type ArtIndex = BTreeMap<String, ArtRecord>;

#[derive(Debug, Default)]
struct IndexData {
    loaded: bool,
    index: ArtIndex,
    dirty: bool,
    dirty_since: Option<Instant>,
    /// Bumped on explicit unpin/recheck so an active pass knows to re-process the game.
    recheck_revs: HashMap<String, u64>,
    index_reads: u64,
    index_writes: u64,
}

#[derive(Debug, Default)]
struct DirData {
    loaded: bool,
    /// Lowercase stem -> filenames for [jpg, png, webp] in lookup priority order.
    files: HashMap<String, [Option<String>; 3]>,
    dir_reads: u64,
}

#[cfg(test)]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct StoreStats {
    index_reads: u64,
    index_writes: u64,
    dir_reads: u64,
}

/// In-memory index and directory cache for one covers folder, with batched atomic writes.
struct CoverStore {
    cache_dir: PathBuf,
    flush_interval: Duration,
    /// Lock ordering: always acquire `io_lock` before `index`.
    io_lock: Mutex<()>,
    index: Mutex<IndexData>,
    dir: Mutex<DirData>,
}

impl CoverStore {
    fn new(cache_dir: PathBuf, flush_interval: Duration) -> Self {
        Self {
            cache_dir,
            flush_interval,
            io_lock: Mutex::new(()),
            index: Mutex::new(IndexData::default()),
            dir: Mutex::new(DirData::default()),
        }
    }

    fn index_path(&self) -> PathBuf {
        self.cache_dir.join("index.json")
    }

    fn corrupted_index_path(&self) -> PathBuf {
        self.cache_dir.join("index.json.abime")
    }

    fn ensure_index_loaded(&self, data: &mut IndexData) {
        if data.loaded {
            return;
        }
        data.loaded = true;
        data.index_reads = data.index_reads.saturating_add(1);
        let path = self.index_path();
        match fs::read(&path) {
            Ok(bytes) => match serde_json::from_slice::<ArtIndex>(&bytes) {
                Ok(parsed) => data.index = parsed,
                Err(_) => {
                    quarantine_corrupted_index(&path, &self.corrupted_index_path());
                    data.index = ArtIndex::new();
                }
            },
            Err(_) => {
                data.index = ArtIndex::new();
            }
        }
    }

    fn get_record(&self, game_id: &str) -> ArtRecord {
        let mut data = self.index.lock().unwrap_or_else(|e| e.into_inner());
        self.ensure_index_loaded(&mut data);
        data.index.get(game_id).cloned().unwrap_or_default()
    }

    fn recheck_rev(&self, game_id: &str) -> u64 {
        let data = self.index.lock().unwrap_or_else(|e| e.into_inner());
        data.recheck_revs.get(game_id).copied().unwrap_or(0)
    }

    fn cached_details(&self) -> HashMap<String, GameDetails> {
        let mut data = self.index.lock().unwrap_or_else(|e| e.into_inner());
        self.ensure_index_loaded(&mut data);
        data.index
            .iter()
            .filter_map(|(id, record)| record.details.clone().map(|d| (id.clone(), d)))
            .collect()
    }

    fn update_record(
        &self,
        game_id: &str,
        immediate: bool,
        bump_recheck: bool,
        change: impl FnOnce(&mut ArtRecord),
    ) {
        {
            let mut data = self.index.lock().unwrap_or_else(|e| e.into_inner());
            self.ensure_index_loaded(&mut data);
            change(data.index.entry(game_id.to_string()).or_default());
            if bump_recheck {
                let rev = data.recheck_revs.entry(game_id.to_string()).or_insert(0);
                *rev = rev.saturating_add(1);
            }
            if !data.dirty {
                data.dirty = true;
                data.dirty_since = Some(Instant::now());
            }
        }
        if immediate {
            self.flush_index();
        } else {
            self.maybe_flush_index();
        }
    }

    fn maybe_flush_index(&self) {
        let due = {
            let data = self.index.lock().unwrap_or_else(|e| e.into_inner());
            data.dirty
                && data
                    .dirty_since
                    .is_some_and(|since| since.elapsed() >= self.flush_interval)
        };
        if !due {
            return;
        }
        let Ok(io_guard) = self.io_lock.try_lock() else {
            return;
        };
        self.flush_index_locked(&io_guard);
    }

    fn flush_index(&self) {
        let io_guard = self.io_lock.lock().unwrap_or_else(|e| e.into_inner());
        self.flush_index_locked(&io_guard);
    }

    fn flush_index_locked(&self, _io_guard: &MutexGuard<'_, ()>) {
        let json = {
            let mut data = self.index.lock().unwrap_or_else(|e| e.into_inner());
            if !data.dirty {
                return;
            }
            let Ok(serialized) = serde_json::to_string_pretty(&data.index) else {
                return;
            };
            data.dirty = false;
            data.dirty_since = None;
            serialized
        };

        if write_atomic_file(&self.index_path(), &json).is_ok() {
            let mut data = self.index.lock().unwrap_or_else(|e| e.into_inner());
            data.index_writes = data.index_writes.saturating_add(1);
        } else {
            let mut data = self.index.lock().unwrap_or_else(|e| e.into_inner());
            data.dirty = true;
            data.dirty_since.get_or_insert_with(Instant::now);
        }
    }

    fn ensure_dir_loaded(&self, dir: &mut DirData) {
        if dir.loaded {
            return;
        }
        dir.loaded = true;
        dir.dir_reads = dir.dir_reads.saturating_add(1);
        dir.files.clear();
        let Ok(entries) = fs::read_dir(&self.cache_dir) else {
            return;
        };
        for entry in entries.flatten() {
            if !entry.file_type().is_ok_and(|ft| ft.is_file()) {
                continue;
            }
            let Ok(file_name) = entry.file_name().into_string() else {
                continue;
            };
            let Some((stem, ext)) = file_name.rsplit_once('.') else {
                continue;
            };
            if let Some(slot) = ext_slot(ext) {
                let key = stem.to_ascii_lowercase();
                dir.files.entry(key).or_default()[slot] = Some(file_name);
            }
        }
    }

    fn find_cached_file(&self, stem: &str) -> Option<PathBuf> {
        let mut dir = self.dir.lock().unwrap_or_else(|e| e.into_inner());
        self.ensure_dir_loaded(&mut dir);
        let slots = dir.files.get(&stem.to_ascii_lowercase())?;
        slots
            .iter()
            .flatten()
            .next()
            .map(|file_name| self.cache_dir.join(file_name))
    }

    fn cached_art_file(&self, game_id: &str, kind: ArtKind) -> Option<PathBuf> {
        self.find_cached_file(&kind.stem(game_id))
    }

    fn record_cached_file(&self, stem: &str, ext: &str) {
        let Some(slot) = ext_slot(ext) else {
            return;
        };
        let mut dir = self.dir.lock().unwrap_or_else(|e| e.into_inner());
        self.ensure_dir_loaded(&mut dir);
        let mut slots: [Option<String>; 3] = Default::default();
        slots[slot] = Some(format!("{stem}.{ext}"));
        dir.files.insert(stem.to_ascii_lowercase(), slots);
    }

    #[cfg(test)]
    fn remove_cached_file(&self, stem: &str, ext: &str) {
        let Some(slot) = ext_slot(ext) else {
            return;
        };
        let _ = fs::remove_file(self.cache_dir.join(format!("{stem}.{ext}")));
        let mut dir = self.dir.lock().unwrap_or_else(|e| e.into_inner());
        if !dir.loaded {
            return;
        }
        let key = stem.to_ascii_lowercase();
        let remove_entry = if let Some(slots) = dir.files.get_mut(&key) {
            slots[slot] = None;
            slots.iter().all(Option::is_none)
        } else {
            false
        };
        if remove_entry {
            dir.files.remove(&key);
        }
    }

    #[cfg(test)]
    fn stats(&self) -> StoreStats {
        let index = self.index.lock().unwrap_or_else(|e| e.into_inner());
        let dir = self.dir.lock().unwrap_or_else(|e| e.into_inner());
        StoreStats {
            index_reads: index.index_reads,
            index_writes: index.index_writes,
            dir_reads: dir.dir_reads,
        }
    }
}

fn ext_slot(ext: &str) -> Option<usize> {
    if ext.eq_ignore_ascii_case("jpg") {
        Some(0)
    } else if ext.eq_ignore_ascii_case("png") {
        Some(1)
    } else if ext.eq_ignore_ascii_case("webp") {
        Some(2)
    } else {
        None
    }
}

fn write_atomic_file(path: &Path, content: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, content)?;
    if let Err(err) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    Ok(())
}

fn quarantine_corrupted_index(path: &Path, backup_path: &Path) {
    if fs::rename(path, backup_path).is_ok() {
        return;
    }
    if fs::copy(path, backup_path).is_ok() {
        let _ = fs::remove_file(path);
    }
}

fn global_store() -> Arc<CoverStore> {
    static STORE: Mutex<Option<Arc<CoverStore>>> = Mutex::new(None);
    let dir = covers_cache_dir();
    let mut guard = STORE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(existing) = guard.as_ref() {
        if existing.cache_dir == dir {
            return Arc::clone(existing);
        }
    }
    let store = Arc::new(CoverStore::new(dir, INDEX_FLUSH_INTERVAL));
    *guard = Some(Arc::clone(&store));
    store
}

/// Details saved by the last refresh, by game ID.
pub fn cached_details() -> HashMap<String, GameDetails> {
    global_store().cached_details()
}

/// Lets the automatic pictures come back after a manual choice.
pub fn unpin_artwork(game_id: &str) {
    global_store().update_record(game_id, true, true, |record| {
        record.pinned.clear();
        record.versions.clear();
        record.checked_at = 0;
    });
}

/// Everything but the pictures chosen by the user is looked up again at the next refresh.
pub fn recheck_artwork(game_id: &str) {
    global_store().update_record(game_id, true, true, |record| {
        let pinned = record.pinned.clone();
        record.versions.retain(|kind, _| pinned.contains(kind));
        record.checked_at = 0;
    });
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SgdbArtworkChoice {
    pub url: String,
    pub thumb: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct SgdbChoicesPayload {
    pub grids: Vec<SgdbArtworkChoice>,
    pub heroes: Vec<SgdbArtworkChoice>,
    pub logos: Vec<SgdbArtworkChoice>,
    pub current_poster: Option<String>,
    pub current_hero: Option<String>,
    pub current_logo: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct EpicCatalogEntry {
    pub title: String,
    pub wide_image_url: Option<String>,
    /// Catalog id of the game this add-on belongs to (new launcher only).
    pub main_game_id: Option<String>,
    /// "games", "engines", "addons"… Empty when the catalog does not say.
    pub categories: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct RawEpicCategory {
    #[serde(default)]
    path: String,
}

#[derive(Debug, Deserialize)]
struct RawEpicMainGame {
    #[serde(default)]
    id: String,
}

#[derive(Debug, Deserialize)]
struct RawEpicCatalogItem {
    #[serde(default)]
    id: String,
    #[serde(default)]
    namespace: String,
    #[serde(default)]
    title: String,
    #[serde(rename = "keyImages", default)]
    key_images: Vec<RawEpicKeyImage>,
    #[serde(rename = "mainGameItem", default)]
    main_game_item: Option<RawEpicMainGame>,
    #[serde(default)]
    categories: Vec<RawEpicCategory>,
}

#[derive(Debug, Deserialize)]
struct RawEpicKeyImage {
    #[serde(rename = "type", default)]
    img_type: String,
    #[serde(default)]
    url: String,
}

#[derive(Debug, Deserialize)]
struct SteamStoreSearchResponse {
    #[serde(default)]
    items: Vec<SteamStoreSearchItem>,
}

#[derive(Debug, Deserialize)]
struct SteamStoreSearchItem {
    id: u64,
    #[serde(default)]
    name: String,
}

#[derive(Debug, Deserialize)]
struct SgdbSingleGameResp {
    #[serde(default)]
    success: bool,
    data: Option<SgdbGameObj>,
}

#[derive(Debug, Deserialize)]
struct SgdbSearchResp {
    #[serde(default)]
    success: bool,
    #[serde(default)]
    data: Vec<SgdbGameObj>,
}

#[derive(Debug, Deserialize)]
struct SgdbGameObj {
    id: u64,
    #[serde(default)]
    name: String,
}

#[derive(Debug, Deserialize)]
struct SgdbMediaListResp {
    #[serde(default)]
    success: bool,
    #[serde(default)]
    data: Vec<SgdbMediaItem>,
}

#[derive(Debug, Deserialize)]
struct SgdbMediaItem {
    #[serde(default)]
    url: String,
    #[serde(default)]
    thumb: String,
    #[serde(default)]
    width: u32,
    #[serde(default)]
    height: u32,
}

pub fn covers_cache_dir() -> PathBuf {
    let base = env::var("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."));
    base.join("com.vesper.tv").join("covers")
}

/// 16:9 picture saved by earlier versions, shown until the vertical one arrives.
pub fn cached_cover_file_for_id(game_id: &str) -> Option<PathBuf> {
    global_store().find_cached_file(&sanitize_id(game_id))
}

pub fn cached_art_file(game_id: &str, kind: ArtKind) -> Option<PathBuf> {
    global_store().cached_art_file(game_id, kind)
}

fn sanitize_id(id: &str) -> String {
    id.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

pub fn humanize_compact_title(title: &str) -> String {
    let trimmed = title.trim();
    if trimmed.contains(' ') || trimmed.is_empty() {
        return trimmed.to_string();
    }
    if trimmed
        .chars()
        .all(|c| !c.is_alphabetic() || c.is_uppercase())
    {
        return trimmed.to_string();
    }

    let mut out = String::with_capacity(trimmed.len() + 4);
    let chars: Vec<char> = trimmed.chars().collect();
    for (i, &ch) in chars.iter().enumerate() {
        if i > 0 {
            let prev = chars[i - 1];
            let next_is_lower = chars.get(i + 1).map(|c| c.is_lowercase()).unwrap_or(false);
            let split_camel = prev.is_lowercase() && ch.is_uppercase();
            let split_digit = prev.is_alphabetic() && ch.is_ascii_digit();
            let split_acronym = prev.is_uppercase() && ch.is_uppercase() && next_is_lower;
            if split_camel || split_digit || split_acronym {
                out.push(' ');
            }
        }
        out.push(ch);
    }
    out
}

fn insert_epic_catalog_item(map: &mut HashMap<String, EpicCatalogEntry>, item: RawEpicCatalogItem) {
    if item.id.is_empty() {
        return;
    }
    let entry = EpicCatalogEntry {
        title: item.title.trim().to_string(),
        wide_image_url: pick_best_epic_wide_image(&item.key_images),
        main_game_id: item.main_game_item.map(|m| m.id).filter(|id| !id.is_empty()),
        categories: item.categories.into_iter().map(|c| c.path).collect(),
    };
    if !item.namespace.is_empty() {
        map.insert(format!("{}:{}", item.namespace, item.id), entry.clone());
    }
    map.insert(item.id, entry);
}

/// Catalog of the new Epic launcher: `{"items": {"<id>": {"item": {…}}}}`.
pub(crate) fn load_epic_launcher_catalog(path: &Path) -> HashMap<String, EpicCatalogEntry> {
    let mut map = HashMap::new();
    let Some(mut root) = fs::read(path)
        .ok()
        .and_then(|raw| serde_json::from_slice::<serde_json::Value>(&raw).ok())
    else {
        return map;
    };
    let Some(items) = root.get_mut("items").and_then(|i| i.as_object_mut()) else {
        return map;
    };
    for cached in items.values_mut() {
        let Some(item) = cached.get_mut("item").map(serde_json::Value::take) else {
            continue;
        };
        if let Ok(item) = serde_json::from_value(item) {
            insert_epic_catalog_item(&mut map, item);
        }
    }
    map
}

pub fn load_epic_catalog_cache() -> HashMap<String, EpicCatalogEntry> {
    use crate::stores::epic_launcher;
    let mut map = epic_launcher::locate_data_dir()
        .map(|dir| load_epic_launcher_catalog(&epic_launcher::catalog_path(&dir)))
        .unwrap_or_default();
    if !map.is_empty() {
        return map;
    }
    let program_data = env::var("ProgramData").unwrap_or_else(|_| r"C:\ProgramData".to_string());
    let mut candidates = vec![PathBuf::from(program_data)
        .join("Epic")
        .join("EpicGamesLauncher")
        .join("Data")
        .join("Catalog")
        .join("catcache.bin")];
    if let Ok(local) = env::var("LOCALAPPDATA") {
        candidates.push(
            PathBuf::from(local)
                .join("EpicGamesLauncher")
                .join("Saved")
                .join("Data")
                .join("Catalog")
                .join("catcache.bin"),
        );
    }

    for path in candidates {
        let Ok(raw_bytes) = fs::read(&path) else {
            continue;
        };
        let without_bom = raw_bytes
            .strip_prefix(&[0xEF, 0xBB, 0xBF])
            .unwrap_or(&raw_bytes);
        let cleaned: Vec<u8> = without_bom
            .iter()
            .copied()
            .filter(|b| !b.is_ascii_whitespace())
            .collect();
        if cleaned.is_empty() {
            continue;
        }
        let decoded = if cleaned.first() == Some(&b'[') {
            cleaned
        } else {
            let Ok(d) = base64::engine::general_purpose::STANDARD.decode(&cleaned) else {
                continue;
            };
            d
        };
        let Ok(items) = serde_json::from_slice::<Vec<RawEpicCatalogItem>>(&decoded) else {
            continue;
        };

        for item in items {
            insert_epic_catalog_item(&mut map, item);
        }
        if !map.is_empty() {
            break;
        }
    }

    map
}

fn sanitize_https_image_url(url: &str) -> Option<String> {
    let trimmed = url.trim();
    if trimmed.starts_with("https://") {
        Some(trimmed.to_string())
    } else if let Some(rest) = trimmed.strip_prefix("http://") {
        Some(format!("https://{rest}"))
    } else {
        None
    }
}

fn pick_best_epic_wide_image(images: &[RawEpicKeyImage]) -> Option<String> {
    const PRIORITY: &[&str] = &[
        "DieselGameBoxWide",
        "OfferImageWide",
        "DieselStoreFrontWide",
        "Featured",
        "DieselGameBox",
        "Screenshot",
        "Thumbnail",
    ];
    for wanted in PRIORITY {
        if let Some(url) = images
            .iter()
            .filter(|img| img.img_type.eq_ignore_ascii_case(wanted))
            .find_map(|img| sanitize_https_image_url(&img.url))
        {
            return Some(url);
        }
    }
    images
        .iter()
        .filter(|img| !img.img_type.to_ascii_lowercase().contains("tall"))
        .find_map(|img| sanitize_https_image_url(&img.url))
}

/* ---------- Shared HTTP 429 rate limiting ---------- */

#[derive(Debug, Default)]
struct RateLimitState {
    paused_until: Option<Instant>,
    consecutive_429: u32,
}

/// Shared pause across worker threads when a server replies HTTP 429.
struct RateLimiter {
    state: Mutex<RateLimitState>,
    base_delay: Duration,
    max_delay: Duration,
    max_attempts: usize,
}

impl RateLimiter {
    fn new(base_delay: Duration, max_delay: Duration, max_attempts: usize) -> Self {
        Self {
            state: Mutex::new(RateLimitState::default()),
            base_delay,
            max_delay,
            max_attempts: max_attempts.max(1),
        }
    }

    fn wait_if_paused(&self) {
        loop {
            let remaining = {
                let guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
                guard
                    .paused_until
                    .and_then(|until| until.checked_duration_since(Instant::now()))
            };
            match remaining {
                Some(delay) if !delay.is_zero() => thread::sleep(delay),
                _ => return,
            }
        }
    }

    fn record_429(&self, retry_after: Option<&str>) -> Duration {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let delay = compute_rate_limit_delay(
            retry_after,
            self.base_delay,
            self.max_delay,
            guard.consecutive_429,
        );
        guard.consecutive_429 = guard.consecutive_429.saturating_add(1);
        let deadline = Instant::now() + delay;
        guard.paused_until = Some(match guard.paused_until {
            Some(existing) if existing > deadline => existing,
            _ => deadline,
        });
        delay
    }

    fn record_success(&self) {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        guard.consecutive_429 = 0;
    }
}

fn compute_rate_limit_delay(
    retry_after: Option<&str>,
    base_delay: Duration,
    max_delay: Duration,
    consecutive: u32,
) -> Duration {
    if let Some(raw) = retry_after.map(str::trim).filter(|s| !s.is_empty()) {
        if let Ok(secs) = raw.parse::<u64>() {
            return if secs == 0 {
                base_delay.min(max_delay)
            } else {
                Duration::from_secs(secs).min(max_delay)
            };
        }
        if let Ok(secs) = raw.parse::<f64>() {
            if secs.is_finite() && secs > 0.0 {
                return Duration::from_secs_f64(secs).min(max_delay);
            }
        }
    }
    let factor = 1u32.checked_shl(consecutive.min(5)).unwrap_or(32);
    base_delay.saturating_mul(factor).min(max_delay)
}

fn global_rate_limiter() -> Arc<RateLimiter> {
    static LIMITER: std::sync::OnceLock<Arc<RateLimiter>> = std::sync::OnceLock::new();
    Arc::clone(LIMITER.get_or_init(|| {
        Arc::new(RateLimiter::new(
            DEFAULT_RATE_LIMIT_DELAY,
            MAX_RATE_LIMIT_DELAY,
            MAX_HTTP_ATTEMPTS,
        ))
    }))
}

#[derive(Debug)]
enum HttpFetch<T> {
    Ok(T),
    NotFoundOrError,
    RateLimited,
}

fn build_http_agent() -> ureq::Agent {
    crate::http::client()
        .timeout_global(Some(Duration::from_secs(9)))
        .build()
        .new_agent()
}

fn build_download_agent() -> ureq::Agent {
    crate::http::client()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(9)))
        .build()
        .new_agent()
}

fn get_response_with_retry(
    agent: &ureq::Agent,
    url: &str,
    auth_header: Option<&str>,
    rate_limiter: &RateLimiter,
) -> HttpFetch<ureq::http::Response<ureq::Body>> {
    for attempt in 0..rate_limiter.max_attempts {
        rate_limiter.wait_if_paused();
        // The answer 429 is read below, also with an agent that takes it for an error
        let mut req = agent.get(url).config().http_status_as_error(false).build();
        if let Some(auth) = auth_header {
            req = req.header("Authorization", auth);
        }
        match req.call() {
            Ok(resp) => {
                let status = resp.status().as_u16();
                if status == 429 {
                    let retry_after = resp
                        .headers()
                        .get("retry-after")
                        .and_then(|v| v.to_str().ok());
                    rate_limiter.record_429(retry_after);
                    if attempt + 1 < rate_limiter.max_attempts {
                        continue;
                    }
                    return HttpFetch::RateLimited;
                }
                if (200..300).contains(&status) {
                    rate_limiter.record_success();
                    return HttpFetch::Ok(resp);
                }
                return HttpFetch::NotFoundOrError;
            }
            Err(_) => return HttpFetch::NotFoundOrError,
        }
    }
    HttpFetch::RateLimited
}

fn get_string_with_retry(
    agent: &ureq::Agent,
    url: &str,
    auth_header: Option<&str>,
    rate_limiter: &RateLimiter,
) -> HttpFetch<String> {
    match get_response_with_retry(agent, url, auth_header, rate_limiter) {
        HttpFetch::Ok(mut resp) => match resp.body_mut().read_to_string() {
            Ok(body) => HttpFetch::Ok(body),
            Err(_) => HttpFetch::NotFoundOrError,
        },
        HttpFetch::NotFoundOrError => HttpFetch::NotFoundOrError,
        HttpFetch::RateLimited => HttpFetch::RateLimited,
    }
}

/// The page at this address. All the requests wait together when a site asks to slow down.
pub(crate) fn get_text(agent: &ureq::Agent, url: &str) -> Result<String, ()> {
    match get_string_with_retry(agent, url, None, &global_rate_limiter()) {
        HttpFetch::Ok(body) => Ok(body),
        HttpFetch::NotFoundOrError | HttpFetch::RateLimited => Err(()),
    }
}

/// Lists available SteamGridDB vertical covers, backgrounds and title logos for manual artwork switching.
pub fn list_sgdb_artworks_for_game(
    api_key: &str,
    game: &DetectedGame,
) -> Result<SgdbChoicesPayload, String> {
    let key = api_key.trim();
    if key.is_empty() {
        return Err(
            tr!("Aucune clé API SteamGridDB configurée dans Réglages, Bibliothèque."),
        );
    }
    let agent = build_download_agent();
    let limiter = global_rate_limiter();
    let sgdb_id = match resolve_sgdb_game_id_with(&agent, &limiter, key, game) {
        HttpFetch::Ok(Some(id)) => id,
        HttpFetch::RateLimited => {
            return Err(
                tr!("SteamGridDB limite temporairement les demandes : réessayez dans un instant."),
            );
        }
        HttpFetch::Ok(None) | HttpFetch::NotFoundOrError => {
            return Err(tr!("Jeu introuvable sur SteamGridDB : {title}", title = game.search_title()));
        }
    };

    let grids = match fetch_sgdb_media_with(
        &agent,
        &limiter,
        key,
        &format!("{SGDB_API_BASE}/grids/game/{sgdb_id}?{POSTER_QUERY}"),
    ) {
        HttpFetch::Ok(list) => list,
        _ => Vec::new(),
    };
    let heroes = match fetch_sgdb_media_with(
        &agent,
        &limiter,
        key,
        &format!("{SGDB_API_BASE}/heroes/game/{sgdb_id}?types=static"),
    ) {
        HttpFetch::Ok(list) => list,
        _ => Vec::new(),
    };
    let logos = match fetch_sgdb_media_with(
        &agent,
        &limiter,
        key,
        &format!("{SGDB_API_BASE}/logos/game/{sgdb_id}?types=static"),
    ) {
        HttpFetch::Ok(list) => list,
        _ => Vec::new(),
    };

    let record = global_store().get_record(&game.id);
    let current_poster = record.versions.get(ArtKind::Poster.name()).cloned();
    let current_hero = record.versions.get(ArtKind::Hero.name()).cloned();
    let current_logo = record.versions.get(ArtKind::Logo.name()).cloned();

    Ok(SgdbChoicesPayload {
        grids,
        heroes,
        logos,
        current_poster,
        current_hero,
        current_logo,
    })
}

fn build_strict_download_agent() -> ureq::Agent {
    crate::http::client()
        .http_status_as_error(false)
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(9)))
        .build()
        .new_agent()
}

/// Restricts user-chosen artwork downloads strictly to official SteamGridDB HTTPS CDN hosts,
/// preventing SSRF, credential injection, custom ports, and redirect abuse.
pub fn is_allowed_sgdb_image_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty()
        || authority.contains('@')
        || authority.contains(':')
        || authority.chars().any(|c| c.is_ascii_control() || c.is_whitespace())
    {
        return false;
    }
    let host = authority.to_ascii_lowercase();
    host == "cdn2.steamgriddb.com"
        || host == "cdn.steamgriddb.com"
        || (host.ends_with(".steamgriddb.com")
            && host
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-'))
}

/// Downloads and saves the picture chosen by the user, which is then never replaced automatically.
pub fn apply_chosen_artwork(
    game_id: &str,
    kind: ArtKind,
    url: &str,
) -> Result<CoverReadyEvent, String> {
    if !is_allowed_sgdb_image_url(url) {
        return Err(crate::lang::technical("URL d’image non autorisée (seul SteamGridDB HTTPS est accepté)."));
    }
    let store = global_store();
    fs::create_dir_all(&store.cache_dir)
        .map_err(|e| crate::lang::technical(format!("Impossible de créer le cache : {e}")))?;

    let agent = build_strict_download_agent();
    let limiter = global_rate_limiter();
    let image = match fetch_image_bytes(&agent, &limiter, url) {
        HttpFetch::Ok(img) => img,
        HttpFetch::RateLimited => {
            return Err(
                tr!("SteamGridDB limite temporairement les demandes : réessayez dans un instant."),
            );
        }
        HttpFetch::NotFoundOrError => {
            return Err(tr!("Échec du téléchargement de l’image SteamGridDB."));
        }
    };

    let data_url = save_downloaded_image(&store, &kind.stem(game_id), image.ext, &image.bytes)
        .and_then(|(saved, _)| game_art_url(&saved, kind))
        .ok_or_else(|| tr!("Échec du téléchargement de l’image SteamGridDB."))?;

    // User-pinned choices must be persisted immediately.
    store.update_record(game_id, true, false, |record| {
        record
            .versions
            .insert(kind.name().to_string(), url.to_string());
        if !record.is_pinned(kind) {
            record.pinned.push(kind.name().to_string());
        }
    });

    let mut event = CoverReadyEvent {
        game_id: game_id.to_string(),
        ..Default::default()
    };
    event.set(kind, data_url);
    Ok(event)
}

/// Saves a local image file chosen by the user for any game (Steam, Epic, Xbox, GOG, manual…)
/// and pins it so automatic artwork refreshes never overwrite it.
pub fn apply_local_artwork(
    game_id: &str,
    kind: ArtKind,
    file_path: &Path,
) -> Result<CoverReadyEvent, String> {
    let ext = file_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .ok_or_else(|| tr!("Format d’image non pris en charge (PNG, JPG, WebP ou BMP)."))?;
    let normalized_ext: &'static str = match ext.as_str() {
        "png" => "png",
        "jpg" | "jpeg" => "jpg",
        "webp" => "webp",
        "bmp" => "bmp",
        _ => return Err(tr!("Format d’image non pris en charge (PNG, JPG, WebP ou BMP).")),
    };
    let meta = fs::metadata(file_path).map_err(|_| tr!("Fichier image introuvable."))?;
    if meta.len() == 0 || meta.len() > 20 * 1024 * 1024 {
        return Err(tr!("L’image doit faire moins de 20 Mo."));
    }
    let bytes = fs::read(file_path).map_err(|e| crate::lang::logged(e, tr!("L’image est illisible.")))?;

    let store = global_store();
    fs::create_dir_all(&store.cache_dir)
        .map_err(|e| crate::lang::technical(format!("Impossible de créer le cache : {e}")))?;

    let data_url = save_downloaded_image(&store, &kind.stem(game_id), normalized_ext, &bytes)
        .and_then(|(saved, _)| game_art_url(&saved, kind))
        .ok_or_else(|| tr!("Impossible d’enregistrer l’image."))?;

    store.update_record(game_id, true, false, |record| {
        record
            .versions
            .insert(kind.name().to_string(), format!("local:{normalized_ext}"));
        if !record.is_pinned(kind) {
            record.pinned.push(kind.name().to_string());
        }
    });

    let mut event = CoverReadyEvent {
        game_id: game_id.to_string(),
        ..Default::default()
    };
    event.set(kind, data_url);
    Ok(event)
}

impl CoverReadyEvent {
    fn set(&mut self, kind: ArtKind, data_url: String) {
        match kind {
            ArtKind::Poster => self.cover_data_url = Some(data_url),
            ArtKind::Hero => self.hero_data_url = Some(data_url),
            ArtKind::Logo => self.logo_data_url = Some(data_url),
        }
    }

    pub fn apply_to(&self, game: &mut DetectedGame) {
        if self.cover_data_url.is_some() {
            game.cover_data_url = self.cover_data_url.clone();
        }
        if self.hero_data_url.is_some() {
            game.hero_data_url = self.hero_data_url.clone();
        }
        if self.logo_data_url.is_some() {
            game.logo_data_url = self.logo_data_url.clone();
        }
        if self.details.is_some() {
            game.details = self.details.clone();
        }
    }
}

fn current_game_art_url(game: &DetectedGame, kind: ArtKind) -> Option<&str> {
    match kind {
        ArtKind::Poster => game.cover_data_url.as_deref(),
        ArtKind::Hero => game.hero_data_url.as_deref(),
        ArtKind::Logo => game.logo_data_url.as_deref(),
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/* ---------- Priority ordering & single-pass refresh engine ---------- */

fn game_priority_tier(game: &DetectedGame) -> u8 {
    if game.last_played_unix > 0 {
        0
    } else if !crate::emulation::is_emulated(&game.store_id) {
        1
    } else {
        2
    }
}

/// Orders games: recently played first, then PC games, then emulated games.
fn compare_game_priority(a: &DetectedGame, b: &DetectedGame) -> std::cmp::Ordering {
    game_priority_tier(a)
        .cmp(&game_priority_tier(b))
        .then_with(|| b.last_played_unix.cmp(&a.last_played_unix))
        .then_with(|| {
            crate::emulation::is_emulated(&a.store_id)
                .cmp(&crate::emulation::is_emulated(&b.store_id))
        })
        .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
        .then_with(|| a.id.cmp(&b.id))
}

struct DownloadedImage {
    ext: &'static str,
    bytes: Vec<u8>,
}

trait ArtBackend: Send + Sync {
    fn fetch_official(&self, game: &DetectedGame) -> OfficialArt;
    fn resolve_sgdb_game_id(&self, api_key: &str, game: &DetectedGame) -> HttpFetch<Option<u64>>;
    fn find_sgdb_image(
        &self,
        api_key: &str,
        sgdb_id: u64,
        kind: ArtKind,
    ) -> HttpFetch<Option<RemoteImage>>;
    fn download_image(&self, url: &str) -> HttpFetch<DownloadedImage>;
}

struct RealArtBackend {
    official_agent: ureq::Agent,
    download_agent: ureq::Agent,
    rate_limiter: Arc<RateLimiter>,
}

impl RealArtBackend {
    fn new(rate_limiter: Arc<RateLimiter>) -> Self {
        Self {
            official_agent: build_http_agent(),
            download_agent: build_download_agent(),
            rate_limiter,
        }
    }
}

impl ArtBackend for RealArtBackend {
    fn fetch_official(&self, game: &DetectedGame) -> OfficialArt {
        self.rate_limiter.wait_if_paused();
        fetch_official(&self.official_agent, game)
    }

    fn resolve_sgdb_game_id(&self, api_key: &str, game: &DetectedGame) -> HttpFetch<Option<u64>> {
        resolve_sgdb_game_id_with(&self.download_agent, &self.rate_limiter, api_key, game)
    }

    fn find_sgdb_image(
        &self,
        api_key: &str,
        sgdb_id: u64,
        kind: ArtKind,
    ) -> HttpFetch<Option<RemoteImage>> {
        find_sgdb_image_with(
            &self.download_agent,
            &self.rate_limiter,
            api_key,
            sgdb_id,
            kind,
        )
    }

    fn download_image(&self, url: &str) -> HttpFetch<DownloadedImage> {
        fetch_image_bytes(&self.download_agent, &self.rate_limiter, url)
    }
}

type EventSink = Arc<dyn Fn(CoverReadyEvent) + Send + Sync>;
type PauseCheck = Arc<dyn Fn() -> bool + Send + Sync>;

struct QueuedGame {
    game: DetectedGame,
    force: bool,
}

#[derive(Clone, Copy)]
struct SeenEntry {
    force: bool,
    key_gen: u64,
    recheck_rev: u64,
}

struct WorkerJob {
    item: QueuedGame,
    key: Option<String>,
    on_event: Option<EventSink>,
}

#[derive(Default)]
struct PassState {
    running: bool,
    sgdb_key: Option<String>,
    key_generation: u64,
    /// Kept sorted in reverse priority order so `pop()` returns the highest-priority game.
    pending: Vec<QueuedGame>,
    seen: HashMap<String, SeenEntry>,
    in_flight_ids: HashSet<String>,
    requeue: HashMap<String, QueuedGame>,
    passes_started: u64,
    on_event: Option<EventSink>,
    is_paused: Option<PauseCheck>,
}

struct ArtworkEngine {
    store: Arc<CoverStore>,
    backend: Arc<dyn ArtBackend>,
    coordinator: Mutex<PassState>,
    wakeup: Condvar,
    max_workers: usize,
    pause_poll_interval: Duration,
}

impl ArtworkEngine {
    fn new(
        store: Arc<CoverStore>,
        backend: Arc<dyn ArtBackend>,
        max_workers: usize,
        pause_poll_interval: Duration,
    ) -> Self {
        Self {
            store,
            backend,
            coordinator: Mutex::new(PassState::default()),
            wakeup: Condvar::new(),
            max_workers: max_workers.max(1),
            pause_poll_interval,
        }
    }

    fn enqueue(
        self: &Arc<Self>,
        games: Vec<DetectedGame>,
        sgdb_key: Option<String>,
        force: bool,
        on_event: EventSink,
        is_paused: PauseCheck,
    ) {
        let visible: Vec<DetectedGame> = games.into_iter().filter(|g| !g.hidden).collect();
        if visible.is_empty() {
            return;
        }

        let mut state = self.coordinator.lock().unwrap_or_else(|e| e.into_inner());
        state.on_event = Some(on_event);
        state.is_paused = Some(is_paused);

        if state.sgdb_key != sgdb_key {
            if sgdb_key.is_some() {
                state.key_generation = state.key_generation.saturating_add(1);
            }
            state.sgdb_key = sgdb_key;
        }
        let key_gen = state.key_generation;

        let mut pending_pos: HashMap<String, usize> = state
            .pending
            .iter()
            .enumerate()
            .map(|(idx, item)| (item.game.id.clone(), idx))
            .collect();

        let mut changed = false;
        for game in visible {
            if let Some(&idx) = pending_pos.get(&game.id) {
                state.pending[idx].game = game;
                state.pending[idx].force |= force;
                changed = true;
                continue;
            }

            if let Some(&seen) = state.seen.get(&game.id) {
                let current_rev = self.store.recheck_rev(&game.id);
                let needs_recheck = (force && !seen.force)
                    || seen.key_gen != key_gen
                    || current_rev != seen.recheck_rev;
                if !needs_recheck {
                    continue;
                }
                if state.in_flight_ids.contains(&game.id) {
                    let entry =
                        state
                            .requeue
                            .entry(game.id.clone())
                            .or_insert_with(|| QueuedGame {
                                game: game.clone(),
                                force,
                            });
                    entry.game = game;
                    entry.force |= force;
                    changed = true;
                    continue;
                }
                state.seen.remove(&game.id);
            }

            let idx = state.pending.len();
            pending_pos.insert(game.id.clone(), idx);
            state.pending.push(QueuedGame { game, force });
            changed = true;
        }

        if changed {
            state
                .pending
                .sort_by(|a, b| compare_game_priority(&b.game, &a.game));
        }

        if state.running {
            if changed {
                self.wakeup.notify_all();
            }
            return;
        }

        if state.pending.is_empty() {
            return;
        }

        state.running = true;
        state.passes_started = state.passes_started.saturating_add(1);
        drop(state);

        let engine = Arc::clone(self);
        thread::spawn(move || engine.run_pass());
    }

    fn run_pass(self: Arc<Self>) {
        loop {
            let worker_count = {
                let state = self.coordinator.lock().unwrap_or_else(|e| e.into_inner());
                if state.pending.is_empty() {
                    0
                } else {
                    self.max_workers
                }
            };

            if worker_count > 0 {
                thread::scope(|scope| {
                    for _ in 0..worker_count {
                        scope.spawn(|| self.worker_loop());
                    }
                });
            }

            // Always persist remaining batched updates at the end of a pass.
            self.store.flush_index();

            let mut state = self.coordinator.lock().unwrap_or_else(|e| e.into_inner());
            if state.pending.is_empty() {
                state.running = false;
                state.seen.clear();
                state.requeue.clear();
                self.wakeup.notify_all();
                return;
            }
        }
    }

    fn worker_loop(&self) {
        loop {
            let next = {
                let mut state = self.coordinator.lock().unwrap_or_else(|e| e.into_inner());
                loop {
                    if state.pending.is_empty() && state.in_flight_ids.is_empty() {
                        return;
                    }
                    if state.is_paused.as_ref().is_some_and(|check| check()) {
                        break None;
                    }
                    if let Some(item) = state.pending.pop() {
                        if state.in_flight_ids.contains(&item.game.id) {
                            state.requeue.insert(item.game.id.clone(), item);
                            continue;
                        }
                        let recheck_rev = self.store.recheck_rev(&item.game.id);
                        let key_gen = state.key_generation;
                        state.in_flight_ids.insert(item.game.id.clone());
                        state.seen.insert(
                            item.game.id.clone(),
                            SeenEntry {
                                force: item.force,
                                key_gen,
                                recheck_rev,
                            },
                        );
                        break Some(WorkerJob {
                            item,
                            key: state.sgdb_key.clone(),
                            on_event: state.on_event.clone(),
                        });
                    }
                    state = self.wakeup.wait(state).unwrap_or_else(|e| e.into_inner());
                }
            };

            let Some(job) = next else {
                // Watchdog active: flush pending index updates once, then wait for game exit.
                self.store.flush_index();
                thread::sleep(self.pause_poll_interval);
                continue;
            };

            let game_id = job.item.game.id.clone();
            if let Some(event) = refresh_game_with(
                &self.store,
                self.backend.as_ref(),
                job.key.as_deref(),
                &job.item.game,
                job.item.force,
            ) {
                if let Some(on_event) = job.on_event {
                    on_event(event);
                }
            }

            let mut state = self.coordinator.lock().unwrap_or_else(|e| e.into_inner());
            state.in_flight_ids.remove(&game_id);
            if let Some(requeued) = state.requeue.remove(&game_id) {
                state.pending.push(requeued);
                state
                    .pending
                    .sort_by(|a, b| compare_game_priority(&b.game, &a.game));
            }
            self.wakeup.notify_all();
        }
    }

    #[cfg(test)]
    fn wait_idle(&self) {
        let mut state = self.coordinator.lock().unwrap_or_else(|e| e.into_inner());
        while state.running {
            state = self.wakeup.wait(state).unwrap_or_else(|e| e.into_inner());
        }
    }

    #[cfg(test)]
    fn passes_started(&self) -> u64 {
        self.coordinator
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .passes_started
    }
}

fn global_engine() -> Arc<ArtworkEngine> {
    static ENGINE: Mutex<Option<Arc<ArtworkEngine>>> = Mutex::new(None);
    let store = global_store();
    let mut guard = ENGINE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(existing) = guard.as_ref() {
        if Arc::ptr_eq(&existing.store, &store) {
            return Arc::clone(existing);
        }
    }
    let backend: Arc<dyn ArtBackend> = Arc::new(RealArtBackend::new(global_rate_limiter()));
    let engine = Arc::new(ArtworkEngine::new(
        store,
        backend,
        MAX_CONCURRENT_WORKERS,
        WATCHDOG_PAUSE_POLL,
    ));
    *guard = Some(Arc::clone(&engine));
    engine
}

/// Keeps pictures up to date while Vesper stays open, except during a game.
pub fn start_auto_refresh(app: AppHandle) {
    thread::spawn(move || loop {
        thread::sleep(AUTO_REFRESH_PERIOD);
        let state = app.state::<crate::AppState>();
        if state.watchdog.phase() != crate::switcher::WatchdogPhase::Idle {
            continue;
        }
        let key = match state.persisted.lock() {
            Ok(p) => p.global_profile.steamgriddb_api_key.clone(),
            Err(_) => continue,
        };
        spawn_artwork_refresh(app.clone(), Arc::clone(&state.library), key, false);
    });
}

/// Looks for new pictures and details in the background. `force` ignores the delay between two checks.
pub fn spawn_artwork_refresh(
    app: AppHandle,
    library: Arc<Mutex<crate::stores::LibraryPayload>>,
    sgdb_api_key: Option<String>,
    force: bool,
) {
    let games = match library.lock() {
        Ok(guard) => guard.games.clone(),
        Err(_) => return,
    };
    let key = sgdb_api_key
        .map(|k| k.trim().to_string())
        .filter(|k| !k.is_empty());

    let on_event: EventSink = {
        let app = app.clone();
        let library = Arc::clone(&library);
        Arc::new(move |event: CoverReadyEvent| {
            if let Ok(mut guard) = library.lock() {
                if let Some(target) = guard.games.iter_mut().find(|g| g.id == event.game_id) {
                    event.apply_to(target);
                }
            }
            let _ = app.emit("vesper://cover-ready", event);
        })
    };

    let is_paused: PauseCheck = {
        let app = app.clone();
        Arc::new(move || {
            app.state::<crate::AppState>().watchdog.phase() != crate::switcher::WatchdogPhase::Idle
        })
    };

    global_engine().enqueue(games, key, force, on_event, is_paused);
}

/// Returns what changed for this game, if anything.
fn refresh_game_with(
    store: &CoverStore,
    backend: &dyn ArtBackend,
    sgdb_key: Option<&str>,
    game: &DetectedGame,
    force: bool,
) -> Option<CoverReadyEvent> {
    let record = store.get_record(&game.id);
    let now = now_secs();
    let asked = game.search_title();
    // Nothing was found under another name: this one deserves its own search
    let never_asked =
        record.asked != asked && record.versions.is_empty() && record.details.is_none();
    if !force && !never_asked && now.saturating_sub(record.checked_at) < REFRESH_AFTER_SECS {
        return None;
    }

    fs::create_dir_all(&store.cache_dir).ok()?;
    let mut official = backend.fetch_official(game);
    let mut event = CoverReadyEvent {
        game_id: game.id.clone(),
        ..Default::default()
    };
    let mut versions = Vec::new();
    let mut sgdb_id: Option<HttpFetch<Option<u64>>> = None;
    let mut rate_limited = false;
    let own_cover = game.store_id == "manual"
        && game
            .cover_path
            .as_deref()
            .is_some_and(|p| Path::new(p).is_file());

    for kind in ArtKind::ALL {
        if record.is_pinned(kind) || (kind == ArtKind::Poster && own_cover) {
            continue;
        }
        let saved = store.cached_art_file(&game.id, kind).is_some();
        // With a shop out of reach, the other one must not replace a picture for a few hours
        if saved && official.incomplete {
            continue;
        }
        let mut wanted = match kind {
            ArtKind::Poster => official.poster.take(),
            ArtKind::Hero => official.hero.take(),
            ArtKind::Logo => official.logo.take(),
        };
        if let Some(key) = sgdb_key {
            let version = record.versions.get(kind.name());
            let saved_from_sgdb = saved && version.is_some_and(|v| v.contains("steamgriddb.com"));
            // Logos come from SteamGridDB first; for the others it only fills the gaps
            if kind == ArtKind::Logo && saved_from_sgdb {
                continue;
            }
            if kind == ArtKind::Logo || (!saved && wanted.is_none()) {
                let resolved =
                    sgdb_id.get_or_insert_with(|| backend.resolve_sgdb_game_id(key, game));
                match resolved {
                    HttpFetch::Ok(Some(id)) => match backend.find_sgdb_image(key, *id, kind) {
                        HttpFetch::Ok(Some(found)) => wanted = Some(found),
                        HttpFetch::RateLimited => rate_limited = true,
                        HttpFetch::Ok(None) | HttpFetch::NotFoundOrError => {}
                    },
                    HttpFetch::RateLimited => rate_limited = true,
                    HttpFetch::Ok(None) | HttpFetch::NotFoundOrError => {}
                }
            }
        }
        let Some(image) = wanted else { continue };
        if saved && record.versions.get(kind.name()) == Some(&image.version) {
            continue;
        }
        // The user may have chosen a picture meanwhile
        if store.get_record(&game.id).is_pinned(kind) {
            continue;
        }
        match backend.download_image(&image.url) {
            HttpFetch::Ok(downloaded) => {
                if let Some((file, file_changed)) = save_downloaded_image(
                    store,
                    &kind.stem(&game.id),
                    downloaded.ext,
                    &downloaded.bytes,
                ) {
                    if let Some(data_url) = game_art_url(&file, kind) {
                        if file_changed
                            || current_game_art_url(game, kind) != Some(data_url.as_str())
                        {
                            event.set(kind, data_url);
                        }
                        versions.push((kind, image.version));
                    }
                }
            }
            HttpFetch::RateLimited => rate_limited = true,
            HttpFetch::NotFoundOrError => {}
        }
    }

    // Nothing vertical anywhere: a wide store picture is better than an empty card
    if event.cover_data_url.is_none() && game.cover_data_url.is_none() {
        for url in build_fallback_cover_urls(game) {
            match backend.download_image(&url) {
                HttpFetch::Ok(downloaded) => {
                    if let Some((file, _)) = save_downloaded_image(
                        store,
                        &sanitize_id(&game.id),
                        downloaded.ext,
                        &downloaded.bytes,
                    ) {
                        if let Some(data_url) = game_art_url(&file, ArtKind::Poster) {
                            event.cover_data_url = Some(data_url);
                            break;
                        }
                    }
                }
                HttpFetch::RateLimited => {
                    rate_limited = true;
                    break;
                }
                HttpFetch::NotFoundOrError => {}
            }
        }
    }

    // An incomplete answer must not erase what a previous one gave
    let details = match (official.details, record.details) {
        (Some(_), Some(known)) if official.incomplete => Some(known),
        (found, known) => found.or(known),
    };
    if details != game.details {
        event.details = details.clone();
    }

    let complete = !official.incomplete && !rate_limited;
    store.update_record(&game.id, false, false, |record| {
        record.details = details;
        for (kind, version) in versions {
            if !record.is_pinned(kind) {
                record.versions.insert(kind.name().to_string(), version);
            }
        }
        if complete {
            record.checked_at = now;
            record.asked = asked.to_string();
        }
    });

    let changed = event.cover_data_url.is_some()
        || event.hero_data_url.is_some()
        || event.logo_data_url.is_some()
        || event.details.is_some();
    changed.then_some(event)
}

fn find_sgdb_image_with(
    agent: &ureq::Agent,
    rate_limiter: &RateLimiter,
    key: &str,
    sgdb_id: u64,
    kind: ArtKind,
) -> HttpFetch<Option<RemoteImage>> {
    let query = match kind {
        ArtKind::Poster => format!("grids/game/{sgdb_id}?{POSTER_QUERY}"),
        ArtKind::Hero => format!("heroes/game/{sgdb_id}?types=static"),
        // Black logos would be unreadable on the dark interface
        ArtKind::Logo => format!("logos/game/{sgdb_id}?types=static&styles=official,white"),
    };
    let found = match fetch_sgdb_media_with(
        agent,
        rate_limiter,
        key,
        &format!("{SGDB_API_BASE}/{query}"),
    ) {
        HttpFetch::Ok(list) => list,
        HttpFetch::RateLimited => return HttpFetch::RateLimited,
        HttpFetch::NotFoundOrError => return HttpFetch::Ok(None),
    };
    let Some(best) = found
        .iter()
        .find(|m| kind != ArtKind::Logo || (500..=2600).contains(&m.width))
        .or_else(|| found.first())
    else {
        return HttpFetch::Ok(None);
    };
    HttpFetch::Ok(Some(RemoteImage {
        url: best.url.clone(),
        version: best.url.clone(),
    }))
}

fn resolve_sgdb_game_id_with(
    agent: &ureq::Agent,
    rate_limiter: &RateLimiter,
    api_key: &str,
    game: &DetectedGame,
) -> HttpFetch<Option<u64>> {
    let auth = format!("Bearer {api_key}");

    if let Some(appid) = game.id.strip_prefix("steam:") {
        let url = format!("{SGDB_API_BASE}/games/steam/{appid}");
        match get_string_with_retry(agent, &url, Some(&auth), rate_limiter) {
            HttpFetch::Ok(body) => {
                if let Ok(parsed) = serde_json::from_str::<SgdbSingleGameResp>(&body) {
                    if parsed.success {
                        if let Some(d) = parsed.data {
                            return HttpFetch::Ok(Some(d.id));
                        }
                    }
                }
            }
            HttpFetch::RateLimited => return HttpFetch::RateLimited,
            HttpFetch::NotFoundOrError => {}
        }
    }

    let emulated = crate::emulation::is_emulated(&game.store_id);
    let clean = if emulated {
        title_words(game.search_title()).join(" ")
    } else {
        humanize_compact_title(game.search_title())
    };
    let url = format!("{SGDB_API_BASE}/search/autocomplete/{}", url_encode(&clean));
    let body = match get_string_with_retry(agent, &url, Some(&auth), rate_limiter) {
        HttpFetch::Ok(b) => b,
        HttpFetch::RateLimited => return HttpFetch::RateLimited,
        HttpFetch::NotFoundOrError => return HttpFetch::Ok(None),
    };
    let Ok(parsed) = serde_json::from_str::<SgdbSearchResp>(&body) else {
        return HttpFetch::Ok(None);
    };
    if !parsed.success || parsed.data.is_empty() {
        return HttpFetch::Ok(None);
    }

    let target = normalize_alnum(&clean);
    if let Some(exact) = parsed
        .data
        .iter()
        .find(|item| normalize_alnum(&item.name) == target)
    {
        return HttpFetch::Ok(Some(exact.id));
    }
    if emulated {
        return HttpFetch::Ok(closest_emulated(&clean, &parsed.data));
    }
    // Closest name, but never another episode: FC 24 is not FC 27
    HttpFetch::Ok(
        parsed
            .data
            .iter()
            .find(|item| numbers_in(&item.name) == numbers_in(&clean))
            .map(|item| item.id),
    )
}

/// Names of files are free: a game missing a word of the title would be another one
/// ("Pokémon Pinball" for "Pokémon Bouclier"), and no picture is better than a wrong one.
fn closest_emulated(title: &str, found: &[SgdbGameObj]) -> Option<u64> {
    let wanted = title_words(title);
    found
        .iter()
        .map(|item| (title_words(&item.name), item))
        .filter(|(words, item)| {
            numbers_in(&item.name) == numbers_in(title) && wanted.iter().all(|w| words.contains(w))
        })
        .min_by_key(|(words, _)| words.len())
        .map(|(_, item)| item.id)
}

/// Words of a title without accents, with the French names of the Pokémon games in English.
pub(crate) fn title_words(title: &str) -> Vec<String> {
    let plain: String = title
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' | 'ō' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            c if c.is_alphanumeric() => c,
            _ => ' ',
        })
        .collect();
    let mut plain = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    let is_pokemon = plain.contains("pokemon");
    if is_pokemon {
        for (french, english) in [
            ("or heartgold", "heartgold"),
            ("or heart gold", "heartgold"),
            ("argent soulsilver", "soulsilver"),
            ("argent soul silver", "soulsilver"),
            ("rouge feu", "firered"),
            ("vert feuille", "leafgreen"),
            ("diamant etincelant", "brilliant diamond"),
            ("perle scintillante", "shining pearl"),
            ("legendes pokemon", "pokemon legends"),
        ] {
            plain = plain.replace(french, english);
        }
    }
    plain
        .split(' ')
        .filter(|w| !matches!(*w, "" | "version" | "the" | "and" | "et"))
        .map(|w| if is_pokemon { pokemon_word(w) } else { w }.to_string())
        .collect()
}

fn pokemon_word(french: &str) -> &str {
    match french {
        "noire" => "black",
        "blanche" => "white",
        "or" => "gold",
        "diamant" => "diamond",
        "perle" => "pearl",
        "platine" => "platinum",
        "bouclier" => "shield",
        "epee" => "sword",
        "ecarlate" => "scarlet",
        "soleil" => "sun",
        "lune" => "moon",
        "rubis" => "ruby",
        "saphir" => "sapphire",
        "emeraude" => "emerald",
        "rouge" => "red",
        "bleu" | "bleue" => "blue",
        "jaune" => "yellow",
        "argent" => "silver",
        "cristal" => "crystal",
        "legendes" => "legends",
        other => other,
    }
}

fn numbers_in(title: &str) -> Vec<&str> {
    title
        .split(|c: char| !c.is_ascii_digit())
        .filter(|part| !part.is_empty())
        .collect()
}

fn fetch_sgdb_media_with(
    agent: &ureq::Agent,
    rate_limiter: &RateLimiter,
    api_key: &str,
    url: &str,
) -> HttpFetch<Vec<SgdbArtworkChoice>> {
    let auth = format!("Bearer {api_key}");
    let body = match get_string_with_retry(agent, url, Some(&auth), rate_limiter) {
        HttpFetch::Ok(b) => b,
        HttpFetch::RateLimited => return HttpFetch::RateLimited,
        HttpFetch::NotFoundOrError => return HttpFetch::Ok(Vec::new()),
    };
    let Ok(parsed) = serde_json::from_str::<SgdbMediaListResp>(&body) else {
        return HttpFetch::Ok(Vec::new());
    };
    if !parsed.success {
        return HttpFetch::Ok(Vec::new());
    }
    HttpFetch::Ok(
        parsed
            .data
            .into_iter()
            .filter(|m| m.url.starts_with("https://"))
            .take(12)
            .map(|m| SgdbArtworkChoice {
                thumb: if m.thumb.starts_with("https://") {
                    m.thumb
                } else {
                    m.url.clone()
                },
                url: m.url,
                width: m.width,
                height: m.height,
            })
            .collect(),
    )
}

fn build_fallback_cover_urls(game: &DetectedGame) -> Vec<String> {
    let mut urls = Vec::new();

    if let Some(ref direct) = game.remote_cover_url {
        if direct.contains("epicgames.com") && !direct.contains('?') {
            urls.push(format!("{direct}?h=720&resize=1&w=1280"));
        }
        urls.push(direct.clone());
    }

    if let Some(appid) = game.id.strip_prefix("steam:") {
        urls.push(format!(
            "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{appid}/library_hero.jpg"
        ));
        urls.push(format!(
            "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{appid}/capsule_616x353.jpg"
        ));
        urls.push(format!(
            "https://cdn.akamai.steamstatic.com/steam/apps/{appid}/header.jpg"
        ));
    }

    urls
}

/// `Err` when Steam could not be reached. Exact titles only: "Minecraft" is not "Minecraft Dungeons".
pub(crate) fn lookup_steam_appid_by_title(
    agent: &ureq::Agent,
    title: &str,
) -> Result<Option<u64>, ()> {
    let clean = humanize_compact_title(title);
    let encoded = url_encode(&clean);
    let url =
        format!("https://store.steampowered.com/api/storesearch/?term={encoded}&l=english&cc=US");

    let parsed: SteamStoreSearchResponse =
        serde_json::from_str(&get_text(agent, &url)?).map_err(|_| ())?;

    let wanted = normalize_alnum(&clean);
    Ok(parsed
        .items
        .iter()
        .find(|item| !wanted.is_empty() && normalize_alnum(&item.name) == wanted)
        .map(|item| item.id))
}

pub(crate) fn normalize_alnum(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

pub(crate) fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.' {
            out.push(b as char);
        } else if b == b' ' {
            out.push_str("%20");
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn fetch_image_bytes(
    agent: &ureq::Agent,
    rate_limiter: &RateLimiter,
    url: &str,
) -> HttpFetch<DownloadedImage> {
    let mut resp = match get_response_with_retry(agent, url, None, rate_limiter) {
        HttpFetch::Ok(resp) => resp,
        HttpFetch::NotFoundOrError => return HttpFetch::NotFoundOrError,
        HttpFetch::RateLimited => return HttpFetch::RateLimited,
    };
    let content_type = resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("image/jpeg")
        .to_ascii_lowercase();

    if !content_type.starts_with("image/") {
        return HttpFetch::NotFoundOrError;
    }

    let ext = if content_type.contains("png") {
        "png"
    } else if content_type.contains("webp") {
        "webp"
    } else {
        "jpg"
    };

    let mut bytes = Vec::new();
    if resp
        .body_mut()
        .as_reader()
        .take(MAX_DOWNLOAD_BYTES + 1)
        .read_to_end(&mut bytes)
        .is_err()
    {
        return HttpFetch::NotFoundOrError;
    }

    // Too big means cut short: an unreadable file must not replace a good one
    if bytes.len() < 1024 || bytes.len() as u64 > MAX_DOWNLOAD_BYTES {
        return HttpFetch::NotFoundOrError;
    }

    HttpFetch::Ok(DownloadedImage { ext, bytes })
}

fn save_downloaded_image(
    store: &CoverStore,
    stem: &str,
    ext: &str,
    bytes: &[u8],
) -> Option<(PathBuf, bool)> {
    fs::create_dir_all(&store.cache_dir).ok()?;
    let dest = store.cache_dir.join(format!("{stem}.{ext}"));

    let same_bytes = fs::metadata(&dest)
        .ok()
        .is_some_and(|m| m.is_file() && m.len() == bytes.len() as u64)
        && fs::read(&dest)
            .ok()
            .is_some_and(|existing| existing == bytes);

    let mut removed_other = false;
    if !same_bytes {
        let partial = store.cache_dir.join(format!("{stem}.part"));
        fs::write(&partial, bytes).ok()?;
        if fs::rename(&partial, &dest).is_err() {
            let _ = fs::remove_file(&partial);
            return None;
        }
    }
    for other in ART_EXTENSIONS {
        if other != ext {
            let old = store.cache_dir.join(format!("{stem}.{other}"));
            if fs::remove_file(&old).is_ok() {
                removed_other = true;
            }
        }
    }
    store.record_cached_file(stem, ext);
    Some((dest, !same_bytes || removed_other))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stores::LaunchTarget;
    use std::io::Write;
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let n = COUNTER.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "vesper_covers_test_{}_{}_{}",
                std::process::id(),
                tag,
                n
            ));
            fs::create_dir_all(&dir).expect("create temp dir");
            Self(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn fake_game(id: &str, store_id: &str, title: &str, last_played_unix: u64) -> DetectedGame {
        DetectedGame {
            id: id.to_string(),
            store_id: store_id.to_string(),
            store_name: store_id.to_string(),
            title: title.to_string(),
            install_dir: String::new(),
            launch_target: LaunchTarget::ProtocolUri {
                uri: "steam://rungameid/1".to_string(),
            },
            cover_path: None,
            remote_cover_url: None,
            cover_data_url: None,
            hero_data_url: None,
            logo_data_url: None,
            details: None,
            last_played_unix,
            hidden: false,
        }
    }

    fn fake_jpg(seed: u8) -> Vec<u8> {
        let mut bytes = vec![seed; 2048];
        bytes[0] = 0xFF;
        bytes[1] = 0xD8;
        bytes
    }

    struct FakeBackend {
        delay: Duration,
        processed: Mutex<Vec<String>>,
        in_flight: AtomicUsize,
        max_in_flight: AtomicUsize,
        image_seed: AtomicUsize,
        version_tag: Mutex<String>,
    }

    impl FakeBackend {
        fn new(delay: Duration) -> Self {
            Self {
                delay,
                processed: Mutex::new(Vec::new()),
                in_flight: AtomicUsize::new(0),
                max_in_flight: AtomicUsize::new(0),
                image_seed: AtomicUsize::new(1),
                version_tag: Mutex::new("v1".to_string()),
            }
        }

        fn processed_ids(&self) -> Vec<String> {
            self.processed.lock().unwrap().clone()
        }
    }

    impl ArtBackend for FakeBackend {
        fn fetch_official(&self, game: &DetectedGame) -> OfficialArt {
            let active = self.in_flight.fetch_add(1, Ordering::SeqCst) + 1;
            self.max_in_flight.fetch_max(active, Ordering::SeqCst);
            self.processed.lock().unwrap().push(game.id.clone());
            if !self.delay.is_zero() {
                thread::sleep(self.delay);
            }
            self.in_flight.fetch_sub(1, Ordering::SeqCst);

            let ver = self.version_tag.lock().unwrap().clone();
            OfficialArt {
                poster: Some(RemoteImage {
                    url: format!("https://fake.local/{}/poster.jpg", game.id),
                    version: format!("{}:{ver}", game.id),
                }),
                hero: None,
                logo: None,
                details: None,
                incomplete: false,
            }
        }

        fn resolve_sgdb_game_id(
            &self,
            _api_key: &str,
            _game: &DetectedGame,
        ) -> HttpFetch<Option<u64>> {
            HttpFetch::Ok(None)
        }

        fn find_sgdb_image(
            &self,
            _api_key: &str,
            _sgdb_id: u64,
            _kind: ArtKind,
        ) -> HttpFetch<Option<RemoteImage>> {
            HttpFetch::Ok(None)
        }

        fn download_image(&self, _url: &str) -> HttpFetch<DownloadedImage> {
            let seed = (self.image_seed.load(Ordering::Relaxed) & 0xFF) as u8;
            HttpFetch::Ok(DownloadedImage {
                ext: "jpg",
                bytes: fake_jpg(seed),
            })
        }
    }

    #[test]
    fn humanizes_camelcase_manifest_titles() {
        assert_eq!(humanize_compact_title("AmongUs"), "Among Us");
        assert_eq!(humanize_compact_title("SlimeRancher2"), "Slime Rancher 2");
        assert_eq!(humanize_compact_title("VALORANT"), "VALORANT");
        assert_eq!(humanize_compact_title("Rocket League"), "Rocket League");
    }

    #[test]
    fn emulated_games_never_get_the_picture_of_another_one() {
        let found: Vec<SgdbGameObj> = serde_json::from_str(
            r#"[{"id":1,"name":"Pokémon Pinball"},{"id":2,"name":"Pokémon Black Version 2"},
                {"id":3,"name":"Pokémon Black and White Pack"},{"id":4,"name":"Pokémon Black Version"},
                {"id":5,"name":"Pokémon Alpha Sapphire"},{"id":6,"name":"Pokémon HeartGold Version"}]"#,
        )
        .unwrap();
        let id = |title: &str| closest_emulated(&title_words(title).join(" "), &found);
        assert_eq!(id("Pokémon Bouclier"), None);
        assert_eq!(id("Pokemon Version Noire"), Some(4));
        assert_eq!(id("Pokemon - Version Noire 2"), Some(2));
        assert_eq!(id("Pokémon Saphir Alpha"), Some(5));
        assert_eq!(id("Pokemon - Version Or HeartGold"), Some(6));
    }

    #[test]
    fn tells_episodes_apart() {
        assert_ne!(numbers_in("EA SPORTS FC 27"), numbers_in("EA SPORTS FC 24"));
        assert_ne!(numbers_in("Slime Rancher"), numbers_in("Slime Rancher 2"));
        assert_eq!(
            numbers_in("Forza Horizon 6"),
            numbers_in("Forza Horizon 6: Deluxe")
        );
    }

    #[test]
    fn art_kinds_have_their_own_files() {
        assert_eq!(ArtKind::parse("poster"), Some(ArtKind::Poster));
        assert_eq!(ArtKind::parse("grid"), None);
        assert_eq!(ArtKind::Logo.stem("epic:Fortnite"), "epic_Fortnite_logo");
        // Same file as earlier versions
        assert_eq!(ArtKind::Hero.stem("steam:1"), "steam_1_hero");
    }

    #[test]
    fn a_game_never_found_is_asked_again_under_another_name() {
        let dir = TempDir::new("asked_again");
        let store = CoverStore::new(dir.0.clone(), Duration::from_secs(2));
        let backend = FakeBackend::new(Duration::ZERO);
        let now = now_secs();
        let game = fake_game("prism:26.3", "prism", "Minecraft 26.3", 0);
        // An earlier version looked for "26.3": nothing
        store.update_record(&game.id, false, false, |r| {
            r.checked_at = now;
            r.asked = "26.3".to_string();
        });
        assert!(refresh_game_with(&store, &backend, None, &game, false).is_some());
        assert_eq!(store.get_record(&game.id).asked, "Minecraft");
        assert!(refresh_game_with(&store, &backend, None, &game, false).is_none());
        // Found under the old name: kept until its usual check
        store.update_record(&game.id, false, false, |r| r.asked = "26.3".to_string());
        assert!(refresh_game_with(&store, &backend, None, &game, false).is_none());
        assert_eq!(backend.processed_ids(), ["prism:26.3"]);
    }

    #[test]
    fn single_pass_merges_missing_games_without_restarting() {
        let dir = TempDir::new("single_pass");
        let store = Arc::new(CoverStore::new(dir.0.clone(), Duration::from_secs(2)));
        let backend = Arc::new(FakeBackend::new(Duration::from_millis(25)));
        let engine = Arc::new(ArtworkEngine::new(
            Arc::clone(&store),
            Arc::clone(&backend) as Arc<dyn ArtBackend>,
            4,
            Duration::from_millis(10),
        ));

        let initial: Vec<DetectedGame> = (0..12)
            .map(|i| fake_game(&format!("steam:{i}"), "steam", &format!("Game {i}"), 0))
            .collect();
        let mut second = initial.clone();
        second.push(fake_game("steam:99", "steam", "Missing Game", 0));

        let events = Arc::new(Mutex::new(Vec::<String>::new()));
        let sink: EventSink = {
            let events = Arc::clone(&events);
            Arc::new(move |ev| events.lock().unwrap().push(ev.game_id))
        };
        let never_paused: PauseCheck = Arc::new(|| false);

        engine.enqueue(
            initial.clone(),
            None,
            false,
            Arc::clone(&sink),
            Arc::clone(&never_paused),
        );
        // Simulate second startup request + a newly discovered game arriving mid-pass.
        thread::sleep(Duration::from_millis(10));
        engine.enqueue(second, None, false, sink, never_paused);
        engine.wait_idle();

        assert_eq!(engine.passes_started(), 1, "must run a single pass");
        let processed = backend.processed_ids();
        assert_eq!(processed.len(), 13, "each game must be processed once");
        let unique: HashSet<&str> = processed.iter().map(String::as_str).collect();
        assert_eq!(unique.len(), 13);
        assert!(unique.contains("steam:99"));
        assert!(
            backend.max_in_flight.load(Ordering::SeqCst) <= 4,
            "must never exceed 4 concurrent workers"
        );
        assert_eq!(events.lock().unwrap().len(), 13);
    }

    #[test]
    fn batched_writes_coalesce_and_pinned_writes_immediately() {
        let dir = TempDir::new("batched_writes");
        let store = CoverStore::new(dir.0.clone(), Duration::from_secs(60));

        for i in 0..50 {
            store.update_record(&format!("steam:{i}"), false, false, |r| {
                r.checked_at = 1000 + i;
            });
        }
        // Within the batch window, nothing is flushed to disk yet.
        assert_eq!(store.stats().index_writes, 0);
        assert!(!store.index_path().exists());

        // End-of-pass flush writes all 50 updates in one atomic write.
        store.flush_index();
        assert_eq!(store.stats().index_writes, 1);
        assert!(store.index_path().is_file());
        assert!(!store.index_path().with_extension("json.tmp").exists());

        // Flushing again when clean does zero writes.
        store.flush_index();
        assert_eq!(store.stats().index_writes, 1);

        // User-pinned artwork writes immediately without waiting for the batch timer.
        store.update_record("steam:1", true, false, |r| {
            r.pinned.push("poster".to_string());
        });
        assert_eq!(store.stats().index_writes, 2);

        // Periodic batch flush triggers once the batch interval has elapsed.
        let fast_store = CoverStore::new(dir.0.clone(), Duration::from_millis(30));
        fast_store.update_record("steam:2", false, false, |r| r.checked_at = 2000);
        assert_eq!(fast_store.stats().index_writes, 0);
        thread::sleep(Duration::from_millis(45));
        fast_store.update_record("steam:3", false, false, |r| r.checked_at = 2001);
        assert_eq!(fast_store.stats().index_writes, 1);

        let reloaded = CoverStore::new(dir.0.clone(), Duration::from_secs(60));
        assert!(reloaded.get_record("steam:1").is_pinned(ArtKind::Poster));
        assert_eq!(reloaded.get_record("steam:49").checked_at, 1049);
        assert_eq!(reloaded.get_record("steam:3").checked_at, 2001);
        assert_eq!(reloaded.stats().index_reads, 1);
    }

    #[test]
    fn corrupted_index_is_preserved_as_abime() {
        let dir = TempDir::new("corrupted_index");
        let broken = b"{ not valid json at all";
        fs::write(dir.0.join("index.json"), broken).unwrap();

        let store = CoverStore::new(dir.0.clone(), Duration::from_secs(60));
        assert_eq!(store.get_record("steam:1").checked_at, 0);
        assert_eq!(
            fs::read(dir.0.join("index.json.abime")).unwrap(),
            broken,
            "corrupted index must be moved to index.json.abime"
        );

        // Writing new data creates a clean index.json while keeping index.json.abime intact.
        store.update_record("steam:1", true, false, |r| r.checked_at = 42);
        assert_eq!(fs::read(dir.0.join("index.json.abime")).unwrap(), broken);
        let reloaded = CoverStore::new(dir.0.clone(), Duration::from_secs(60));
        assert_eq!(reloaded.get_record("steam:1").checked_at, 42);
    }

    #[test]
    fn dir_cache_reads_once_and_tracks_downloads_and_deletions() {
        let dir = TempDir::new("dir_cache");
        let existing = dir.0.join("steam_1_poster.png");
        fs::write(&existing, fake_jpg(7)).unwrap();

        let store = CoverStore::new(dir.0.clone(), Duration::from_secs(60));
        assert_eq!(
            store.cached_art_file("steam:1", ArtKind::Poster),
            Some(existing)
        );
        assert_eq!(store.cached_art_file("steam:2", ArtKind::Poster), None);
        assert_eq!(store.cached_art_file("steam:3", ArtKind::Hero), None);
        assert_eq!(store.stats().dir_reads, 1, "folder must be read only once");

        // Download adds to the in-memory map without re-reading the folder.
        let (saved, changed) = save_downloaded_image(
            &store,
            &ArtKind::Poster.stem("steam:2"),
            "jpg",
            &fake_jpg(9),
        )
        .unwrap();
        assert!(changed);
        assert_eq!(
            store.cached_art_file("steam:2", ArtKind::Poster),
            Some(saved)
        );
        assert_eq!(store.stats().dir_reads, 1);

        // Deletion updates the in-memory map immediately.
        store.remove_cached_file(&ArtKind::Poster.stem("steam:2"), "jpg");
        assert_eq!(store.cached_art_file("steam:2", ArtKind::Poster), None);
        assert_eq!(store.stats().dir_reads, 1);
    }

    #[test]
    fn prioritizes_recently_played_then_pc_then_emulated() {
        let dir = TempDir::new("priority");
        let store = Arc::new(CoverStore::new(dir.0.clone(), Duration::from_secs(60)));
        let backend = Arc::new(FakeBackend::new(Duration::ZERO));
        // 1 worker guarantees deterministic pop order matching priority.
        let engine = Arc::new(ArtworkEngine::new(
            store,
            Arc::clone(&backend) as Arc<dyn ArtBackend>,
            1,
            Duration::from_millis(5),
        ));

        let games = vec![
            fake_game("emu:ds:1", "ds", "Zelda Phantom Hourglass", 0),
            fake_game("steam:2", "steam", "Cyberpunk", 0),
            fake_game("emu:switch:1", "switch", "Mario Kart 8", 500),
            fake_game("epic:1", "epic", "Alan Wake 2", 1000),
            fake_game("manual:1", "manual", "Celeste", 0),
            fake_game("emu:ps2:1", "ps2", "Shadow of the Colossus", 0),
        ];

        engine.enqueue(games, None, false, Arc::new(|_| {}), Arc::new(|| false));
        engine.wait_idle();

        assert_eq!(
            backend.processed_ids(),
            vec![
                "epic:1",       // played most recently (1000)
                "emu:switch:1", // played recently (500)
                "manual:1",     // unplayed PC (alphabetical: Celeste)
                "steam:2",      // unplayed PC (Cyberpunk)
                "emu:ps2:1",    // unplayed emulated (Shadow...)
                "emu:ds:1",     // unplayed emulated (Zelda...)
            ]
        );
    }

    #[test]
    fn rate_limit_429_pauses_all_workers_and_stops_after_max_attempts() {
        // Part 1: real HTTP 429 + Retry-After pauses all threads together, then succeeds.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_srv = Arc::clone(&hits);

        let server = thread::spawn(move || {
            for stream in listener.incoming().take(5) {
                let Ok(mut stream) = stream else { break };
                let mut buf = [0u8; 512];
                let _ = stream.read(&mut buf);
                let n = hits_srv.fetch_add(1, Ordering::SeqCst);
                let resp = if n == 0 {
                    "HTTP/1.1 429 Too Many Requests\r\nRetry-After: 1\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                } else {
                    "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok"
                };
                let _ = stream.write_all(resp.as_bytes());
                let _ = stream.flush();
            }
        });

        let limiter = Arc::new(RateLimiter::new(
            Duration::from_millis(50),
            Duration::from_secs(5),
            3,
        ));
        let url = format!("http://{addr}/art");
        let start = Instant::now();

        // Thread 1 triggers 429 with Retry-After: 1s.
        let agent1 = build_download_agent();
        let limiter1 = Arc::clone(&limiter);
        let url1 = url.clone();
        let t1 = thread::spawn(move || get_string_with_retry(&agent1, &url1, None, &limiter1));

        // Wait until first 429 was received, then fire 3 other threads: all must share the pause.
        while hits.load(Ordering::SeqCst) == 0 {
            thread::sleep(Duration::from_millis(5));
        }
        thread::sleep(Duration::from_millis(20));
        let others: Vec<_> = (0..3)
            .map(|_| {
                let agent = build_download_agent();
                let limiter = Arc::clone(&limiter);
                let url = url.clone();
                thread::spawn(move || {
                    let res = get_string_with_retry(&agent, &url, None, &limiter);
                    (res, Instant::now())
                })
            })
            .collect();

        assert!(matches!(t1.join().unwrap(), HttpFetch::Ok(ref b) if b == "ok"));
        for handle in others {
            let (res, finished_at) = handle.join().unwrap();
            assert!(matches!(res, HttpFetch::Ok(ref b) if b == "ok"));
            assert!(
                finished_at.duration_since(start) >= Duration::from_millis(850),
                "sibling worker must respect shared Retry-After pause"
            );
        }
        let _ = server.join();

        // Part 2: persistent 429 stops after max_attempts (no infinite retry).
        let listener2 = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr2 = listener2.local_addr().unwrap();
        let attempts = Arc::new(AtomicUsize::new(0));
        let attempts_srv = Arc::clone(&attempts);
        let server2 = thread::spawn(move || {
            for stream in listener2.incoming().take(3) {
                let Ok(mut stream) = stream else { break };
                let mut buf = [0u8; 512];
                let _ = stream.read(&mut buf);
                attempts_srv.fetch_add(1, Ordering::SeqCst);
                let resp = "HTTP/1.1 429 Too Many Requests\r\nRetry-After: 0.05\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                let _ = stream.write_all(resp.as_bytes());
                let _ = stream.flush();
            }
        });
        let limiter2 = RateLimiter::new(Duration::from_millis(20), Duration::from_secs(1), 3);
        let agent2 = build_download_agent();
        let outcome = get_string_with_retry(
            &agent2,
            &format!("http://{addr2}/always429"),
            None,
            &limiter2,
        );
        assert!(matches!(outcome, HttpFetch::RateLimited));
        assert_eq!(attempts.load(Ordering::SeqCst), 3);
        let _ = server2.join();
    }

    #[test]
    fn pauses_refresh_while_watchdog_is_active() {
        let dir = TempDir::new("watchdog_pause");
        let store = Arc::new(CoverStore::new(dir.0.clone(), Duration::from_secs(60)));
        let backend = Arc::new(FakeBackend::new(Duration::ZERO));
        let engine = Arc::new(ArtworkEngine::new(
            store,
            Arc::clone(&backend) as Arc<dyn ArtBackend>,
            4,
            Duration::from_millis(15),
        ));

        let paused = Arc::new(AtomicBool::new(true));
        let pause_check: PauseCheck = {
            let paused = Arc::clone(&paused);
            Arc::new(move || paused.load(Ordering::SeqCst))
        };
        let games: Vec<DetectedGame> = (0..6)
            .map(|i| fake_game(&format!("steam:{i}"), "steam", &format!("Game {i}"), 0))
            .collect();

        engine.enqueue(games, None, false, Arc::new(|_| {}), pause_check);
        thread::sleep(Duration::from_millis(60));
        assert!(
            backend.processed_ids().is_empty(),
            "no game should be processed while watchdog is active"
        );

        paused.store(false, Ordering::SeqCst);
        engine.wait_idle();
        assert_eq!(backend.processed_ids().len(), 6);
    }

    #[test]
    fn emits_cover_ready_only_when_artwork_actually_changes() {
        let dir = TempDir::new("event_dedup");
        let store = CoverStore::new(dir.0.clone(), Duration::from_secs(60));
        let backend = FakeBackend::new(Duration::ZERO);
        let mut game = fake_game("steam:42", "steam", "Portal 2", 0);

        // First refresh downloads and emits once.
        let first = refresh_game_with(&store, &backend, None, &game, true).expect("first event");
        assert!(first.cover_data_url.is_some());
        first.apply_to(&mut game);

        // Forced refresh with identical bytes (even with a new version token) emits nothing.
        *backend.version_tag.lock().unwrap() = "v2".to_string();
        let unchanged = refresh_game_with(&store, &backend, None, &game, true);
        assert!(
            unchanged.is_none(),
            "identical image bytes must not emit a redundant cover-ready event"
        );

        // Forced refresh with new image bytes emits a new event.
        *backend.version_tag.lock().unwrap() = "v3".to_string();
        backend.image_seed.store(99, Ordering::Relaxed);
        let updated = refresh_game_with(&store, &backend, None, &game, true);
        assert!(updated.is_some());
    }

    #[test]
    fn benchmark_before_after_300_games() {
        let mut games = Vec::with_capacity(300);
        for i in 0..41 {
            let played = if i < 5 { 10_000 - i as u64 } else { 0 };
            games.push(fake_game(
                &format!("steam:{}", 1000 + i),
                "steam",
                &format!("PC Game {i}"),
                played,
            ));
        }
        for i in 0..259 {
            games.push(fake_game(
                &format!("emu:ds:{i}"),
                "ds",
                &format!("Retro Game {i}"),
                0,
            ));
        }

        let fake_download_delay = Duration::from_millis(2);
        let payload = fake_jpg(42);

        // --- BEFORE: legacy behavior (2 startup passes, sequential, per-game index read/write & stat) ---
        let before_dir = TempDir::new("bench_before");
        let before_index = before_dir.0.join("index.json");
        let mut before_reads: u64 = 0;
        let mut before_writes: u64 = 0;
        let before_start = Instant::now();
        let now = now_secs();

        for pass in 0..2 {
            for game in &games {
                // Legacy load_record reads & parses full index.json
                before_reads += 1;
                let record = fs::read_to_string(&before_index)
                    .ok()
                    .and_then(|raw| serde_json::from_str::<ArtIndex>(&raw).ok())
                    .and_then(|mut idx| idx.remove(&game.id))
                    .unwrap_or_default();
                if now.saturating_sub(record.checked_at) < REFRESH_AFTER_SECS {
                    continue;
                }
                // Legacy find_cached_file checks 3 extensions per kind
                for kind in ArtKind::ALL {
                    let stem = kind.stem(&game.id);
                    for ext in ART_EXTENSIONS {
                        let _ = before_dir.0.join(format!("{stem}.{ext}")).is_file();
                    }
                }
                // Legacy sequential fake download + second load_record before download
                before_reads += 1;
                let _ = fs::read_to_string(&before_index)
                    .ok()
                    .and_then(|raw| serde_json::from_str::<ArtIndex>(&raw).ok());
                thread::sleep(fake_download_delay);
                let stem = ArtKind::Poster.stem(&game.id);
                let dest = before_dir.0.join(format!("{stem}.jpg"));
                let part = before_dir.0.join(format!("{stem}.part"));
                fs::write(&part, &payload).unwrap();
                fs::rename(&part, &dest).unwrap();
                let _ = game_art_url(&dest, ArtKind::Poster);

                // Legacy update_record reads full index.json and writes atomically per game
                before_reads += 1;
                let mut index = fs::read_to_string(&before_index)
                    .ok()
                    .and_then(|raw| serde_json::from_str::<ArtIndex>(&raw).ok())
                    .unwrap_or_default();
                let entry = index.entry(game.id.clone()).or_default();
                entry
                    .versions
                    .insert("poster".to_string(), format!("{}:v1", game.id));
                entry.checked_at = now;
                let json = serde_json::to_string_pretty(&index).unwrap();
                write_atomic_file(&before_index, &json).unwrap();
                before_writes += 1;
            }
            if pass == 0 {
                // Second startup pass immediately follows as in spawn_first_scan + get_bootstrap_state.
            }
        }
        let before_elapsed = before_start.elapsed();

        // --- AFTER: in-memory index + dir cache + 4 workers + coalesced startup passes ---
        let after_dir = TempDir::new("bench_after");
        let store = Arc::new(CoverStore::new(after_dir.0.clone(), Duration::from_secs(2)));
        let backend = Arc::new(FakeBackend::new(fake_download_delay));
        let engine = Arc::new(ArtworkEngine::new(
            Arc::clone(&store),
            Arc::clone(&backend) as Arc<dyn ArtBackend>,
            4,
            Duration::from_millis(10),
        ));

        let events = Arc::new(AtomicUsize::new(0));
        let sink: EventSink = {
            let events = Arc::clone(&events);
            Arc::new(move |_| {
                events.fetch_add(1, Ordering::Relaxed);
            })
        };
        let never_paused: PauseCheck = Arc::new(|| false);

        let after_start = Instant::now();
        engine.enqueue(
            games.clone(),
            None,
            false,
            Arc::clone(&sink),
            Arc::clone(&never_paused),
        );
        // Second startup trigger merges into the running pass instead of restarting.
        engine.enqueue(games, None, false, sink, never_paused);
        engine.wait_idle();
        let after_elapsed = after_start.elapsed();

        let stats = store.stats();
        println!(
            "BENCH 300 games | BEFORE: reads={before_reads} writes={before_writes} time={:?} | AFTER: reads={} writes={} dir_reads={} passes={} events={} time={:?}",
            before_elapsed,
            stats.index_reads,
            stats.index_writes,
            stats.dir_reads,
            engine.passes_started(),
            events.load(Ordering::Relaxed),
            after_elapsed
        );

        assert_eq!(before_reads, 1200);
        assert_eq!(before_writes, 300);
        assert_eq!(stats.index_reads, 1);
        assert!(
            stats.index_writes <= 2,
            "expected <= 2 writes, got {}",
            stats.index_writes
        );
        assert_eq!(stats.dir_reads, 1);
        assert_eq!(engine.passes_started(), 1);
        assert_eq!(events.load(Ordering::Relaxed), 300);
        assert!(
            after_elapsed < before_elapsed,
            "after ({after_elapsed:?}) must be faster than before ({before_elapsed:?})"
        );
    }

    #[test]
    fn sgdb_artwork_url_allowlist_blocks_ssrf_and_non_sgdb_hosts() {
        assert!(is_allowed_sgdb_image_url(
            "https://cdn2.steamgriddb.com/grid/abc123.png"
        ));
        assert!(is_allowed_sgdb_image_url(
            "https://cdn.steamgriddb.com/hero/abc123.jpg"
        ));
        assert!(!is_allowed_sgdb_image_url("http://cdn2.steamgriddb.com/grid/a.png"));
        assert!(!is_allowed_sgdb_image_url("https://127.0.0.1/secret.png"));
        assert!(!is_allowed_sgdb_image_url("https://cdn2.steamgriddb.com@evil.com/a.png"));
        assert!(!is_allowed_sgdb_image_url("https://cdn2.steamgriddb.com:8443/a.png"));
        assert!(!is_allowed_sgdb_image_url("https://evilsteamgriddb.com/a.png"));
    }

    /// Fills the cache of the folder given by APPDATA: run it with a temporary one.
    #[test]
    #[ignore = "downloads pictures from the shops"]
    fn real_artwork() {
        let key = env::var("VESPER_TEST_SGDB_KEY").ok();
        let (persisted, _) = crate::settings::load_state();
        let mut library = crate::stores::scan_all_stores(
            &persisted.local_last_played,
            None,
            &persisted.manual_games,
            &[],
            &persisted.emulation,
            &persisted.watched_folders,
        );
        let store = global_store();
        let backend = RealArtBackend::new(global_rate_limiter());
        for game in &mut library.games {
            let event = refresh_game_with(&store, &backend, key.as_deref(), game, false);
            let again = refresh_game_with(&store, &backend, key.as_deref(), game, false).is_some();
            if let Some(event) = event {
                event.apply_to(game);
            }
            println!(
                "{} | poster {} hero {} logo {} again {again} | {:?}",
                game.title,
                cached_art_file(&game.id, ArtKind::Poster).is_some(),
                cached_art_file(&game.id, ArtKind::Hero).is_some(),
                cached_art_file(&game.id, ArtKind::Logo).is_some(),
                game.details
            );
        }
        store.flush_index();
        if let Ok(out) = env::var("VESPER_TEST_OUT") {
            fs::write(out, serde_json::to_string(&library).unwrap()).unwrap();
        }
    }
}
