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

mod engine;
mod fetch;
mod search;
mod store;

use engine::*;
pub(crate) use fetch::*;
pub(crate) use search::*;
pub use store::*;

const MAX_DOWNLOAD_BYTES: u64 = crate::stores::MAX_COVER_BYTES;
/// Publishers change their pictures for events: how long before looking again.
const REFRESH_AFTER_SECS: u64 = 6 * 3600;
/// A square cover drawn by someone may appear one day: how long before asking again.
const SQUARE_AGAIN_AFTER_SECS: u64 = 7 * 24 * 3600;
const AUTO_REFRESH_PERIOD: Duration = Duration::from_secs(3600);
const INDEX_FLUSH_INTERVAL: Duration = Duration::from_secs(2);
const WATCHDOG_PAUSE_POLL: Duration = Duration::from_millis(500);
const MAX_CONCURRENT_WORKERS: usize = 4;
const MAX_HTTP_ATTEMPTS: usize = 3;
const DEFAULT_RATE_LIMIT_DELAY: Duration = Duration::from_secs(2);
const MAX_RATE_LIMIT_DELAY: Duration = Duration::from_secs(60);
const ART_EXTENSIONS: [&str; 3] = ["jpg", "png", "webp"];
const POSTER_QUERY: &str = "dimensions=600x900,660x930,342x482&types=static";
const SQUARE_QUERY: &str = "dimensions=512x512,1024x1024&types=static";
const SGDB_API_BASE: &str = "https://www.steamgriddb.com/api/v2";

#[derive(Debug, Clone, Default, Serialize)]
pub struct CoverReadyEvent {
    pub game_id: String,
    pub cover_data_url: Option<String>,
    /// No cover exists for this game: `cover_data_url` is its icon, if it has one.
    pub cover_missing: bool,
    pub hero_data_url: Option<String>,
    pub logo_data_url: Option<String>,
    pub square_data_url: Option<String>,
    pub details: Option<GameDetails>,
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
    store.forget_shortcut_pictures();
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
        record.no_square_at = 0;
    });
}

/// Everything but the pictures chosen by the user is looked up again at the next refresh.
pub fn recheck_artwork(game_id: &str) {
    global_store().update_record(game_id, true, true, |record| {
        let pinned = record.pinned.clone();
        record.versions.retain(|kind, _| pinned.contains(kind));
        record.checked_at = 0;
        record.no_square_at = 0;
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
    /// Empty when this player keeps vertical covers
    pub squares: Vec<SgdbArtworkChoice>,
    pub current_poster: Option<String>,
    pub current_hero: Option<String>,
    pub current_logo: Option<String>,
    pub current_square: Option<String>,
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

/// Every place was asked for the cover of this game, under its present name. None had it if it is not among the saved ones.
pub fn is_cover_missing(game: &DetectedGame) -> bool {
    let record = global_store().get_record(&game.id);
    record.checked_at > 0 && record.asked == game.search_title()
}

/// The cover made from the icon of this game, if it was.
pub fn icon_cover_url(game_id: &str) -> Option<String> {
    global_store().find_cached_file(&icon_stem(game_id)).and_then(|file| game_art_url(&file, ArtKind::Poster))
}

fn icon_stem(game_id: &str) -> String {
    format!("{}_icon", sanitize_id(game_id))
}

/// Those the user was never told about, among these games without a cover. They will not be given again.
pub fn take_untold(game_ids: Vec<String>) -> Vec<String> {
    take_untold_in(&global_store(), game_ids)
}

fn take_untold_in(store: &CoverStore, mut game_ids: Vec<String>) -> Vec<String> {
    game_ids.retain(|id| !store.get_record(id).missing_told);
    for id in &game_ids {
        store.update_record(id, false, false, |record| record.missing_told = true);
    }
    store.flush_index();
    game_ids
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
    } else {
        trimmed.strip_prefix("http://").map(|rest| format!("https://{rest}"))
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

/// Where a SteamGridDB account gets its key.
pub const SGDB_KEY_PAGE: &str = "https://www.steamgriddb.com/profile/preferences/api";

/// The key in what was copied. Anything else, such as a password, is not sent to the site.
pub fn sgdb_key_in(copied: &str) -> Option<&str> {
    let key = copied.trim();
    ((32..=64).contains(&key.len()) && key.bytes().all(|b| b.is_ascii_alphanumeric())).then_some(key)
}

/// Asks SteamGridDB whether it knows this key.
pub fn check_sgdb_key(key: &str) -> Result<(), String> {
    check_sgdb_key_at(SGDB_API_BASE, key)
}

fn check_sgdb_key_at(base: &str, key: &str) -> Result<(), String> {
    let answer = build_download_agent()
        .get(format!("{base}/search/autocomplete/portal"))
        .header("Authorization", format!("Bearer {key}"))
        .call();
    match answer.map(|resp| resp.status().as_u16()) {
        Ok(200..=299) => Ok(()),
        Ok(401) => Err(tr!("SteamGridDB ne reconnaît pas cette clé. Copiez-la de nouveau en entier.")),
        _ => Err(tr!("SteamGridDB ne répond pas. Réessayez plus tard.")),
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

    let list = |place: &str, query: &str| {
        let url = format!("{SGDB_API_BASE}/{place}/game/{sgdb_id}?{query}");
        match fetch_sgdb_media_with(&agent, &limiter, key, &url) {
            HttpFetch::Ok(list) => list,
            _ => Vec::new(),
        }
    };
    let record = global_store().get_record(&game.id);
    let current = |kind: ArtKind| record.versions.get(kind.name()).cloned();

    Ok(SgdbChoicesPayload {
        grids: list("grids", POSTER_QUERY),
        heroes: list("heroes", "types=static"),
        logos: list("logos", "types=static"),
        squares: if global_engine().wants_squares() { list("grids", SQUARE_QUERY) } else { Vec::new() },
        current_poster: current(ArtKind::Poster),
        current_hero: current(ArtKind::Hero),
        current_logo: current(ArtKind::Logo),
        current_square: current(ArtKind::Square),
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
            ArtKind::Square => self.square_data_url = Some(data_url),
            ArtKind::Tile => {}
        }
    }

    pub fn apply_to(&self, game: &mut DetectedGame) {
        if self.cover_data_url.is_some() || self.cover_missing {
            game.cover_data_url = self.cover_data_url.clone();
            game.cover_missing = self.cover_missing;
        }
        if self.hero_data_url.is_some() {
            game.hero_data_url = self.hero_data_url.clone();
        }
        if self.logo_data_url.is_some() {
            game.logo_data_url = self.logo_data_url.clone();
        }
        if self.square_data_url.is_some() {
            game.square_data_url = self.square_data_url.clone();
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
        ArtKind::Square => game.square_data_url.as_deref(),
        ArtKind::Tile => None,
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

/// Square covers are only looked for while they are shown. Returns whether they were not before.
pub fn want_squares(on: bool) -> bool {
    global_engine().want_squares(on)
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

#[cfg(test)]
mod tests;
