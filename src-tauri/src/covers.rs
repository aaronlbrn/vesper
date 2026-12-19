use crate::artwork_protocol::artwork_url_for_file;
use crate::official::{fetch_official, GameDetails, RemoteImage};
use crate::stores::DetectedGame;
use base64::Engine;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::env;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};

const MAX_DOWNLOAD_BYTES: u64 = crate::stores::MAX_COVER_BYTES;
/// Publishers change their pictures for events: how long before looking again.
const REFRESH_AFTER_SECS: u64 = 6 * 3600;
const AUTO_REFRESH_PERIOD: Duration = Duration::from_secs(3600);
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
}

impl ArtRecord {
    fn is_pinned(&self, kind: ArtKind) -> bool {
        self.pinned.iter().any(|k| k == kind.name())
    }
}

type ArtIndex = BTreeMap<String, ArtRecord>;

fn index_path() -> PathBuf {
    covers_cache_dir().join("index.json")
}

fn index_lock() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

fn load_index() -> ArtIndex {
    fs::read_to_string(index_path())
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

fn load_record(game_id: &str) -> ArtRecord {
    let _lock = index_lock();
    load_index().remove(game_id).unwrap_or_default()
}

fn update_record(game_id: &str, change: impl FnOnce(&mut ArtRecord)) {
    let _lock = index_lock();
    let mut index = load_index();
    change(index.entry(game_id.to_string()).or_default());
    if let Ok(json) = serde_json::to_string_pretty(&index) {
        let _ = crate::settings::write_atomic(&index_path(), &json);
    }
}

/// Details saved by the last refresh, by game ID.
pub fn cached_details() -> HashMap<String, GameDetails> {
    let _lock = index_lock();
    load_index()
        .into_iter()
        .filter_map(|(id, record)| record.details.map(|d| (id, d)))
        .collect()
}

/// Lets the automatic pictures come back after a manual choice.
pub fn unpin_artwork(game_id: &str) {
    update_record(game_id, |record| record.pinned.clear());
    recheck_artwork(game_id);
}

/// Everything but the pictures chosen by the user is looked up again at the next refresh.
pub fn recheck_artwork(game_id: &str) {
    update_record(game_id, |record| {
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
}

#[derive(Debug, Clone, Default)]
pub struct EpicCatalogEntry {
    pub title: String,
    pub wide_image_url: Option<String>,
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
    find_cached_file(&sanitize_id(game_id))
}

pub fn cached_art_file(game_id: &str, kind: ArtKind) -> Option<PathBuf> {
    find_cached_file(&kind.stem(game_id))
}

fn find_cached_file(stem: &str) -> Option<PathBuf> {
    let dir = covers_cache_dir();
    for ext in ["jpg", "png", "webp"] {
        let candidate = dir.join(format!("{stem}.{ext}"));
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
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

pub fn load_epic_catalog_cache() -> HashMap<String, EpicCatalogEntry> {
    let mut map = HashMap::new();
    let mut candidates = vec![PathBuf::from(
        r"C:\ProgramData\Epic\EpicGamesLauncher\Data\Catalog\catcache.bin",
    )];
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
            if item.id.is_empty() {
                continue;
            }
            let wide_url = pick_best_epic_wide_image(&item.key_images);
            let entry = EpicCatalogEntry {
                title: item.title.trim().to_string(),
                wide_image_url: wide_url,
            };
            map.insert(item.id.clone(), entry.clone());
            if !item.namespace.is_empty() {
                map.insert(format!("{}:{}", item.namespace, item.id), entry);
            }
        }
        if !map.is_empty() {
            break;
        }
    }

    map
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
        if let Some(found) = images
            .iter()
            .find(|img| img.img_type.eq_ignore_ascii_case(wanted) && img.url.starts_with("http"))
        {
            return Some(found.url.clone());
        }
    }
    images
        .iter()
        .find(|img| {
            img.url.starts_with("http") && !img.img_type.to_ascii_lowercase().contains("tall")
        })
        .map(|img| img.url.clone())
}

fn build_http_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(9)))
        .build()
        .new_agent()
}

/// Lists available SteamGridDB vertical covers, backgrounds and title logos for manual artwork switching.
pub fn list_sgdb_artworks_for_game(
    api_key: &str,
    game: &DetectedGame,
) -> Result<SgdbChoicesPayload, String> {
    let key = api_key.trim();
    if key.is_empty() {
        return Err("Aucune clé API SteamGridDB configurée dans Réglages, Bibliothèque.".to_string());
    }
    let agent = build_http_agent();
    let sgdb_id = resolve_sgdb_game_id(&agent, key, game)
        .ok_or_else(|| format!("Jeu introuvable sur SteamGridDB : {}", game.title))?;

    let grids = fetch_sgdb_media(
        &agent,
        key,
        &format!("{SGDB_API_BASE}/grids/game/{sgdb_id}?{POSTER_QUERY}"),
    );
    let heroes = fetch_sgdb_media(
        &agent,
        key,
        &format!("{SGDB_API_BASE}/heroes/game/{sgdb_id}?types=static"),
    );

    let logos = fetch_sgdb_media(
        &agent,
        key,
        &format!("{SGDB_API_BASE}/logos/game/{sgdb_id}?types=static"),
    );

    Ok(SgdbChoicesPayload {
        grids,
        heroes,
        logos,
    })
}

/// Downloads and saves the picture chosen by the user, which is then never replaced automatically.
pub fn apply_chosen_artwork(
    game_id: &str,
    kind: ArtKind,
    url: &str,
) -> Result<CoverReadyEvent, String> {
    if !url.starts_with("https://") {
        return Err("URL d'image non valide.".to_string());
    }
    let cache_dir = covers_cache_dir();
    fs::create_dir_all(&cache_dir).map_err(|e| format!("Impossible de créer le cache : {e}"))?;

    let agent = build_http_agent();
    let data_url = download_image_to_cache(&agent, url, &cache_dir, &kind.stem(game_id))
        .and_then(|saved| artwork_url_for_file(&saved))
        .ok_or_else(|| "Échec du téléchargement de l'image SteamGridDB.".to_string())?;
    update_record(game_id, |record| {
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

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Keeps pictures up to date while Vesper stays open, except during a game.
pub fn start_auto_refresh(app: AppHandle) {
    thread::spawn(move || loop {
        thread::sleep(AUTO_REFRESH_PERIOD);
        let state = app.state::<crate::AppState>();
        if state.watchdog.is_game_running() {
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
    thread::spawn(move || {
        // One refresh at a time: the next one finds the work already done
        static RUNNING: Mutex<()> = Mutex::new(());
        let _running = RUNNING.lock().unwrap_or_else(|e| e.into_inner());

        let games = match library.lock() {
            Ok(guard) => guard.games.clone(),
            Err(_) => return,
        };
        let key = sgdb_api_key
            .map(|k| k.trim().to_string())
            .filter(|k| !k.is_empty());
        let agent = build_http_agent();

        for game in games.iter().filter(|g| !g.hidden) {
            let Some(event) = refresh_game(&agent, key.as_deref(), game, force) else {
                continue;
            };
            if let Ok(mut guard) = library.lock() {
                if let Some(target) = guard.games.iter_mut().find(|g| g.id == game.id) {
                    event.apply_to(target);
                }
            }
            let _ = app.emit("vesper://cover-ready", event);
        }
    });
}

/// Returns what changed for this game, if anything.
fn refresh_game(
    agent: &ureq::Agent,
    sgdb_key: Option<&str>,
    game: &DetectedGame,
    force: bool,
) -> Option<CoverReadyEvent> {
    let record = load_record(&game.id);
    let now = now_secs();
    if !force && now.saturating_sub(record.checked_at) < REFRESH_AFTER_SECS {
        return None;
    }

    let cache_dir = covers_cache_dir();
    fs::create_dir_all(&cache_dir).ok()?;
    let mut official = fetch_official(agent, game);
    let mut event = CoverReadyEvent {
        game_id: game.id.clone(),
        ..Default::default()
    };
    let mut versions = Vec::new();
    let mut sgdb_id: Option<Option<u64>> = None;
    let own_cover = game.store_id == "manual"
        && game
            .cover_path
            .as_deref()
            .is_some_and(|p| Path::new(p).is_file());

    for kind in ArtKind::ALL {
        if record.is_pinned(kind) || (kind == ArtKind::Poster && own_cover) {
            continue;
        }
        let saved = cached_art_file(&game.id, kind).is_some();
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
                let id = *sgdb_id.get_or_insert_with(|| resolve_sgdb_game_id(agent, key, game));
                if let Some(found) = id.and_then(|id| find_sgdb_image(agent, key, id, kind)) {
                    wanted = Some(found);
                }
            }
        }
        let Some(image) = wanted else { continue };
        if saved && record.versions.get(kind.name()) == Some(&image.version) {
            continue;
        }
        // The user may have chosen a picture meanwhile
        if load_record(&game.id).is_pinned(kind) {
            continue;
        }
        if let Some(data_url) =
            download_image_to_cache(agent, &image.url, &cache_dir, &kind.stem(&game.id))
                .and_then(|file| artwork_url_for_file(&file))
        {
            event.set(kind, data_url);
            versions.push((kind, image.version));
        }
    }

    // Nothing vertical anywhere: a wide store picture is better than an empty card
    if event.cover_data_url.is_none() && game.cover_data_url.is_none() {
        event.cover_data_url = build_fallback_cover_urls(game).iter().find_map(|url| {
            download_image_to_cache(agent, url, &cache_dir, &sanitize_id(&game.id))
                .and_then(|file| artwork_url_for_file(&file))
        });
    }

    // An incomplete answer must not erase what a previous one gave
    let details = match (official.details, record.details) {
        (Some(_), Some(known)) if official.incomplete => Some(known),
        (found, known) => found.or(known),
    };
    if details != game.details {
        event.details = details.clone();
    }

    let complete = !official.incomplete;
    update_record(&game.id, |record| {
        record.details = details;
        for (kind, version) in versions {
            if !record.is_pinned(kind) {
                record.versions.insert(kind.name().to_string(), version);
            }
        }
        if complete {
            record.checked_at = now;
        }
    });

    let changed = event.cover_data_url.is_some()
        || event.hero_data_url.is_some()
        || event.logo_data_url.is_some()
        || event.details.is_some();
    changed.then_some(event)
}

fn find_sgdb_image(
    agent: &ureq::Agent,
    key: &str,
    sgdb_id: u64,
    kind: ArtKind,
) -> Option<RemoteImage> {
    let query = match kind {
        ArtKind::Poster => format!("grids/game/{sgdb_id}?{POSTER_QUERY}"),
        ArtKind::Hero => format!("heroes/game/{sgdb_id}?types=static"),
        // Black logos would be unreadable on the dark interface
        ArtKind::Logo => format!("logos/game/{sgdb_id}?types=static&styles=official,white"),
    };
    let found = fetch_sgdb_media(agent, key, &format!("{SGDB_API_BASE}/{query}"));
    let best = found
        .iter()
        .find(|m| kind != ArtKind::Logo || (500..=2600).contains(&m.width))
        .or_else(|| found.first())?;
    Some(RemoteImage {
        url: best.url.clone(),
        version: best.url.clone(),
    })
}

fn resolve_sgdb_game_id(agent: &ureq::Agent, api_key: &str, game: &DetectedGame) -> Option<u64> {
    let auth = format!("Bearer {api_key}");

    if let Some(appid) = game.id.strip_prefix("steam:") {
        let url = format!("{SGDB_API_BASE}/games/steam/{appid}");
        if let Ok(mut resp) = agent.get(&url).header("Authorization", &auth).call() {
            if let Ok(body) = resp.body_mut().read_to_string() {
                if let Ok(parsed) = serde_json::from_str::<SgdbSingleGameResp>(&body) {
                    if parsed.success {
                        if let Some(d) = parsed.data {
                            return Some(d.id);
                        }
                    }
                }
            }
        }
    }

    let emulated = crate::emulation::is_emulated(&game.store_id);
    let clean = if emulated {
        title_words(&game.title).join(" ")
    } else {
        humanize_compact_title(&game.title)
    };
    let url = format!("{SGDB_API_BASE}/search/autocomplete/{}", url_encode(&clean));
    let mut resp = agent.get(&url).header("Authorization", &auth).call().ok()?;
    let body = resp.body_mut().read_to_string().ok()?;
    let parsed: SgdbSearchResp = serde_json::from_str(&body).ok()?;
    if !parsed.success || parsed.data.is_empty() {
        return None;
    }

    let target = normalize_alnum(&clean);
    if let Some(exact) = parsed
        .data
        .iter()
        .find(|item| normalize_alnum(&item.name) == target)
    {
        return Some(exact.id);
    }
    if emulated {
        return closest_emulated(&clean, &parsed.data);
    }
    // Closest name, but never another episode: FC 24 is not FC 27
    parsed
        .data
        .iter()
        .find(|item| numbers_in(&item.name) == numbers_in(&clean))
        .map(|item| item.id)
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
fn title_words(title: &str) -> Vec<String> {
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

fn fetch_sgdb_media(agent: &ureq::Agent, api_key: &str, url: &str) -> Vec<SgdbArtworkChoice> {
    let auth = format!("Bearer {api_key}");
    let Ok(mut resp) = agent.get(url).header("Authorization", &auth).call() else {
        return Vec::new();
    };
    let Ok(body) = resp.body_mut().read_to_string() else {
        return Vec::new();
    };
    let Ok(parsed) = serde_json::from_str::<SgdbMediaListResp>(&body) else {
        return Vec::new();
    };
    if !parsed.success {
        return Vec::new();
    }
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
        .collect()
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

    let mut resp = agent.get(&url).call().map_err(|_| ())?;
    let body = resp.body_mut().read_to_string().map_err(|_| ())?;
    let parsed: SteamStoreSearchResponse = serde_json::from_str(&body).map_err(|_| ())?;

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

fn download_image_to_cache(
    agent: &ureq::Agent,
    url: &str,
    cache_dir: &Path,
    stem: &str,
) -> Option<PathBuf> {
    let mut resp = agent.get(url).call().ok()?;
    let content_type = resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("image/jpeg")
        .to_ascii_lowercase();

    if !content_type.starts_with("image/") {
        return None;
    }

    let ext = if content_type.contains("png") {
        "png"
    } else if content_type.contains("webp") {
        "webp"
    } else {
        "jpg"
    };

    let mut bytes = Vec::new();
    resp.body_mut()
        .as_reader()
        .take(MAX_DOWNLOAD_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;

    // Too big means cut short: an unreadable file must not replace a good one
    if bytes.len() < 1024 || bytes.len() as u64 > MAX_DOWNLOAD_BYTES {
        return None;
    }

    let dest = cache_dir.join(format!("{stem}.{ext}"));
    let partial = cache_dir.join(format!("{stem}.part"));
    fs::write(&partial, &bytes).ok()?;
    fs::rename(&partial, &dest).ok()?;
    for other in ["jpg", "png", "webp"] {
        if other != ext {
            let _ = fs::remove_file(cache_dir.join(format!("{stem}.{other}")));
        }
    }
    Some(dest)
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(numbers_in("Forza Horizon 6"), numbers_in("Forza Horizon 6: Deluxe"));
    }

    #[test]
    fn art_kinds_have_their_own_files() {
        assert_eq!(ArtKind::parse("poster"), Some(ArtKind::Poster));
        assert_eq!(ArtKind::parse("grid"), None);
        assert_eq!(ArtKind::Logo.stem("epic:Fortnite"), "epic_Fortnite_logo");
        // Same file as earlier versions
        assert_eq!(ArtKind::Hero.stem("steam:1"), "steam_1_hero");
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
        );
        let agent = build_http_agent();
        for game in &mut library.games {
            let event = refresh_game(&agent, key.as_deref(), game, false);
            let again = refresh_game(&agent, key.as_deref(), game, false).is_some();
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
        if let Ok(out) = env::var("VESPER_TEST_OUT") {
            fs::write(out, serde_json::to_string(&library).unwrap()).unwrap();
        }
    }
}
