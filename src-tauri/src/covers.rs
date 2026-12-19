use crate::stores::{image_file_to_data_url, DetectedGame};
use base64::Engine;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::env;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Emitter};

const MAX_DOWNLOAD_BYTES: usize = 5 * 1024 * 1024;
const SGDB_API_BASE: &str = "https://www.steamgriddb.com/api/v2";

#[derive(Debug, Clone, Serialize)]
pub struct CoverReadyEvent {
    pub game_id: String,
    pub cover_data_url: Option<String>,
    pub hero_data_url: Option<String>,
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

pub fn cached_cover_file_for_id(game_id: &str) -> Option<PathBuf> {
    find_cached_file(&sanitize_id(game_id))
}

pub fn cached_hero_file_for_id(game_id: &str) -> Option<PathBuf> {
    find_cached_file(&format!("{}_hero", sanitize_id(game_id)))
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

fn remove_cached_variants(cache_dir: &Path, stem: &str) {
    for ext in ["jpg", "png", "webp"] {
        let _ = fs::remove_file(cache_dir.join(format!("{stem}.{ext}")));
    }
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

/// Lists available SteamGridDB 16:9 grids and HD heroes for manual artwork switching.
pub fn list_sgdb_artworks_for_game(
    api_key: &str,
    game: &DetectedGame,
) -> Result<SgdbChoicesPayload, String> {
    let key = api_key.trim();
    if key.is_empty() {
        return Err("Aucune clé API SteamGridDB configurée dans Profil Télé.".to_string());
    }
    let agent = build_http_agent();
    let sgdb_id = resolve_sgdb_game_id(&agent, key, game)
        .ok_or_else(|| format!("Jeu introuvable sur SteamGridDB : {}", game.title))?;

    let grids = fetch_sgdb_media(
        &agent,
        key,
        &format!("{SGDB_API_BASE}/grids/game/{sgdb_id}?dimensions=920x430,460x215&types=static"),
    );
    let heroes = fetch_sgdb_media(
        &agent,
        key,
        &format!("{SGDB_API_BASE}/heroes/game/{sgdb_id}?types=static"),
    );

    Ok(SgdbChoicesPayload { grids, heroes })
}

/// Downloads and saves a specific chosen SteamGridDB image as either "grid" or "hero".
pub fn apply_chosen_artwork(
    game_id: &str,
    kind: &str,
    url: &str,
) -> Result<CoverReadyEvent, String> {
    if !url.starts_with("https://") {
        return Err("URL d'image non valide.".to_string());
    }
    let cache_dir = covers_cache_dir();
    fs::create_dir_all(&cache_dir).map_err(|e| format!("Impossible de créer le cache : {e}"))?;

    let stem = if kind == "hero" {
        format!("{}_hero", sanitize_id(game_id))
    } else {
        sanitize_id(game_id)
    };
    remove_cached_variants(&cache_dir, &stem);

    let agent = build_http_agent();
    let saved = download_image_to_cache(&agent, url, &cache_dir, &stem)
        .ok_or_else(|| "Échec du téléchargement de l'image SteamGridDB.".to_string())?;
    let data_url = image_file_to_data_url(&saved)
        .ok_or_else(|| "Format d'image non supporté.".to_string())?;

    Ok(CoverReadyEvent {
        game_id: game_id.to_string(),
        cover_data_url: if kind == "hero" { None } else { Some(data_url.clone()) },
        hero_data_url: if kind == "hero" { Some(data_url) } else { None },
    })
}

/// Background worker that fetches missing 16:9 covers (and SteamGridDB HD Heroes when an API key is set).
pub fn spawn_missing_covers_fetcher(
    app: AppHandle,
    library_mutex: Arc<Mutex<crate::stores::LibraryPayload>>,
    sgdb_api_key: Option<String>,
    force_sgdb_upgrade: bool,
) {
    thread::spawn(move || {
        let games: Vec<DetectedGame> = {
            let Ok(guard) = library_mutex.lock() else {
                return;
            };
            guard.games.clone()
        };

        if games.is_empty() {
            return;
        }

        let cache_dir = covers_cache_dir();
        let _ = fs::create_dir_all(&cache_dir);
        let agent = build_http_agent();
        let clean_key = sgdb_api_key
            .map(|k| k.trim().to_string())
            .filter(|k| !k.is_empty());

        for game in games {
            if game.hidden {
                continue;
            }
            let has_user_manual_cover = game.store_id == "manual"
                && game
                    .cover_path
                    .as_deref()
                    .map(|p| Path::new(p).is_file())
                    .unwrap_or(false);
            let has_cached_grid = cached_cover_file_for_id(&game.id).is_some();
            let has_cached_hero = cached_hero_file_for_id(&game.id).is_some();

            let need_grid = !has_user_manual_cover
                && (!has_cached_grid || (force_sgdb_upgrade && clean_key.is_some()));
            let need_hero = clean_key.is_some() && (!has_cached_hero || force_sgdb_upgrade);

            if !need_grid && !need_hero {
                continue;
            }

            let mut new_cover: Option<String> = None;
            let mut new_hero: Option<String> = None;

            // 1. SteamGridDB priority when user configured their API key
            if let Some(ref key) = clean_key {
                if let Some(sgdb_id) = resolve_sgdb_game_id(&agent, key, &game) {
                    if need_grid {
                        let grids = fetch_sgdb_media(
                            &agent,
                            key,
                            &format!("{SGDB_API_BASE}/grids/game/{sgdb_id}?dimensions=920x430,460x215&types=static"),
                        );
                        if let Some(first) = grids.first() {
                            let stem = sanitize_id(&game.id);
                            remove_cached_variants(&cache_dir, &stem);
                            if let Some(saved) =
                                download_image_to_cache(&agent, &first.url, &cache_dir, &stem)
                            {
                                new_cover = image_file_to_data_url(&saved);
                            }
                        }
                    }

                    if need_hero {
                        let heroes = fetch_sgdb_media(
                            &agent,
                            key,
                            &format!("{SGDB_API_BASE}/heroes/game/{sgdb_id}?types=static"),
                        );
                        if let Some(first) = heroes.first() {
                            let stem = format!("{}_hero", sanitize_id(&game.id));
                            remove_cached_variants(&cache_dir, &stem);
                            if let Some(saved) =
                                download_image_to_cache(&agent, &first.url, &cache_dir, &stem)
                            {
                                new_hero = image_file_to_data_url(&saved);
                            }
                        }
                    }
                }
            }

            // 2. Automatic store/CDN fallback if grid is still missing
            if new_cover.is_none() && !has_cached_grid {
                let candidate_urls = build_fallback_cover_urls(&agent, &game);
                let stem = sanitize_id(&game.id);
                for url in candidate_urls {
                    if let Some(saved) = download_image_to_cache(&agent, &url, &cache_dir, &stem) {
                        new_cover = image_file_to_data_url(&saved);
                        if new_cover.is_some() {
                            break;
                        }
                    }
                }
            }

            if new_cover.is_some() || new_hero.is_some() {
                if let Ok(mut guard) = library_mutex.lock() {
                    if let Some(target) = guard.games.iter_mut().find(|g| g.id == game.id) {
                        if let Some(ref c) = new_cover {
                            target.cover_data_url = Some(c.clone());
                        }
                        if let Some(ref h) = new_hero {
                            target.hero_data_url = Some(h.clone());
                        }
                    }
                }
                let _ = app.emit(
                    "vesper://cover-ready",
                    CoverReadyEvent {
                        game_id: game.id.clone(),
                        cover_data_url: new_cover,
                        hero_data_url: new_hero,
                    },
                );
            }
        }
    });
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

    let clean = humanize_compact_title(&game.title);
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
    parsed.data.first().map(|item| item.id)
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

fn build_fallback_cover_urls(agent: &ureq::Agent, game: &DetectedGame) -> Vec<String> {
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
    } else if let Some(appid) = lookup_steam_appid_by_title(agent, &game.title) {
        urls.push(format!(
            "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{appid}/capsule_616x353.jpg"
        ));
        urls.push(format!(
            "https://cdn.akamai.steamstatic.com/steam/apps/{appid}/header.jpg"
        ));
    }

    urls
}

fn lookup_steam_appid_by_title(agent: &ureq::Agent, title: &str) -> Option<u64> {
    let clean = humanize_compact_title(title);
    let encoded = url_encode(&clean);
    let url =
        format!("https://store.steampowered.com/api/storesearch/?term={encoded}&l=english&cc=US");

    let mut resp = agent.get(&url).call().ok()?;
    let body_str = resp.body_mut().read_to_string().ok()?;
    let parsed: SteamStoreSearchResponse = serde_json::from_str(&body_str).ok()?;

    let norm_target = normalize_alnum(&clean);
    if norm_target.is_empty() {
        return None;
    }
    for item in &parsed.items {
        if normalize_alnum(&item.name) == norm_target {
            return Some(item.id);
        }
    }
    for item in &parsed.items {
        let norm_item = normalize_alnum(&item.name);
        if norm_target.len() >= 5 && norm_item.starts_with(&norm_target) {
            return Some(item.id);
        }
    }
    None
}

fn normalize_alnum(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

fn url_encode(s: &str) -> String {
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
        .take(MAX_DOWNLOAD_BYTES as u64)
        .read_to_end(&mut bytes)
        .ok()?;

    if bytes.len() < 1024 {
        return None;
    }

    let dest = cache_dir.join(format!("{stem}.{ext}"));
    fs::write(&dest, &bytes).ok()?;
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
}
