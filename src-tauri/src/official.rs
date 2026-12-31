//! Official pictures and details of a game, from the public Steam and Microsoft Store catalogues (no key).
//! Publishers change these pictures for seasons and events, which makes them the source to follow.

use crate::stores::DetectedGame;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

const STEAM_ASSETS: &str = "https://shared.fastly.steamstatic.com/store_item_assets";
const MS_CATALOG: &str = "https://displaycatalog.mp.microsoft.com/v7.0";
const MS_MINECRAFT: &str = "9NXP44L49SHJ";
const MAX_DESCRIPTION_CHARS: usize = 260;

/// Supported app locales mapped to `(code, steam_lang, steam_cc, ms_market, ms_lang)`.
const LOCALES: [(&str, &str, &str, &str, &str); 9] = [
    ("fr", "french", "FR", "FR", "fr-FR"),
    ("en", "english", "US", "US", "en-US"),
    ("es", "spanish", "ES", "ES", "es-ES"),
    ("de", "german", "DE", "DE", "de-DE"),
    ("it", "italian", "IT", "IT", "it-IT"),
    ("pt", "brazilian", "BR", "BR", "pt-BR"),
    ("ru", "russian", "RU", "RU", "ru-RU"),
    ("ja", "japanese", "JP", "JP", "ja-JP"),
    ("zh", "schinese", "CN", "CN", "zh-CN"),
];

/// Place of the current language in `LOCALES`.
#[cfg(not(test))]
mod active {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static PLACE: AtomicUsize = AtomicUsize::new(0);
    pub fn get() -> usize {
        PLACE.load(Ordering::Relaxed)
    }
    pub fn set(place: usize) {
        PLACE.store(place, Ordering::Relaxed);
    }
}

/// Tests run side by side: each has its own language.
#[cfg(test)]
mod active {
    use std::cell::Cell;
    thread_local!(static PLACE: Cell<usize> = const { Cell::new(0) });
    pub fn get() -> usize {
        PLACE.get()
    }
    pub fn set(place: usize) {
        PLACE.set(place);
    }
}

/// Sets the active backend locale used for Steam, Microsoft Store and achievement API requests.
/// Accepts short codes (`"en"`, `"de"`, …) or regional tags (`"en-US"`, `"pt_BR"`, …).
/// Unknown codes fall back to `"fr"`.
pub fn set_language(code: &str) {
    let base = code
        .trim()
        .split(['-', '_'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let idx = LOCALES
        .iter()
        .position(|(c, _, _, _, _)| *c == base)
        .unwrap_or(0);
    active::set(idx);
}

/// Returns the active 2-letter locale code (default `"fr"`).
pub fn current_language() -> &'static str {
    LOCALES.get(active::get()).map_or("fr", |(c, _, _, _, _)| *c)
}

/// Returns `(steam_lang, steam_cc, ms_market, ms_lang)` for the active locale.
pub fn locale_api_params() -> (&'static str, &'static str, &'static str, &'static str) {
    let (_, steam_lang, steam_cc, ms_market, ms_lang) = LOCALES.get(active::get()).copied().unwrap_or(LOCALES[0]);
    (steam_lang, steam_cc, ms_market, ms_lang)
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GameDetails {
    /// "3", "7", "12", "16", "18", or "!" for parental guidance.
    pub pegi: Option<String>,
    pub genres: Vec<String>,
    pub developer: Option<String>,
    pub publisher: Option<String>,
    pub year: Option<u32>,
    pub description: Option<String>,
    pub in_game_purchases: bool,
    pub online_interactions: bool,
    /// "full" or "partial" (Steam), nothing when the shop does not say.
    pub controller_support: Option<String>,
    /// Shared / split screen, local co-op or Remote Play Together.
    pub local_coop: bool,
    /// Metacritic score, 1 to 100.
    pub metacritic: Option<u8>,
    /// Share of positive Steam reviews, 0 to 100 (only with at least 10 reviews).
    pub steam_review_score: Option<u8>,
    /// Steam summary of the reviews, in the language of the interface ("Très positif").
    pub steam_review_desc: Option<String>,
    /// Up to 6 HTTPS screenshots.
    pub screenshots: Vec<String>,
}

impl GameDetails {
    fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    fn fill_from(&mut self, other: GameDetails) {
        self.pegi = self.pegi.take().or(other.pegi);
        if self.genres.is_empty() {
            self.genres = other.genres;
        }
        self.developer = self.developer.take().or(other.developer);
        self.publisher = self.publisher.take().or(other.publisher);
        // The same game may have reached one of the shops years later
        self.year = match (self.year, other.year) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        self.description = self.description.take().or(other.description);
        self.in_game_purchases |= other.in_game_purchases;
        self.online_interactions |= other.online_interactions;
        self.controller_support = self.controller_support.take().or(other.controller_support);
        self.local_coop |= other.local_coop;
        self.metacritic = self.metacritic.or(other.metacritic);
        self.steam_review_score = self.steam_review_score.or(other.steam_review_score);
        self.steam_review_desc = self.steam_review_desc.take().or(other.steam_review_desc);
        if self.screenshots.is_empty() {
            self.screenshots = other.screenshots;
        }
    }
}

/// `version` changes whenever the publisher replaces the picture, even when its address does not.
#[derive(Debug, Clone, PartialEq)]
pub struct RemoteImage {
    pub url: String,
    pub version: String,
}

#[derive(Debug, Clone, Default)]
pub struct OfficialArt {
    pub poster: Option<RemoteImage>,
    pub hero: Option<RemoteImage>,
    pub logo: Option<RemoteImage>,
    pub details: Option<GameDetails>,
    /// A shop could not be reached: what is missing here may still exist.
    pub incomplete: bool,
}

type Shop = fn(&ureq::Agent, &DetectedGame) -> Result<OfficialArt, ()>;

/// The shop the game comes from is followed first; the other one fills the gaps.
pub fn fetch_official(agent: &ureq::Agent, game: &DetectedGame) -> OfficialArt {
    // A game of the same name would be another one
    if crate::stores::is_console_game(&game.store_id) {
        return OfficialArt::default();
    }
    let shops: [Shop; 2] = if game.store_id == "steam" {
        [from_steam, from_microsoft]
    } else {
        [from_microsoft, from_steam]
    };

    let mut out = OfficialArt::default();
    let mut details = GameDetails::default();
    for shop in shops {
        match shop(agent, game) {
            Ok(found) => {
                out.poster = out.poster.take().or(found.poster);
                out.hero = out.hero.take().or(found.hero);
                out.logo = out.logo.take().or(found.logo);
                details.fill_from(found.details.unwrap_or_default());
            }
            Err(()) => out.incomplete = true,
        }
    }
    out.details = Some(details).filter(|d| !d.is_empty());
    out
}

pub(crate) fn get_json(agent: &ureq::Agent, url: &str) -> Result<Value, ()> {
    serde_json::from_str(&crate::covers::get_text(agent, url)?).map_err(|_| ())
}

fn text(value: &Value) -> Option<String> {
    value
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn first_text(value: &Value) -> Option<String> {
    value.as_array()?.iter().find_map(text)
}

/// First number of four digits, whatever the date format ("3 août 2020", "2020-08-03T00:00:00Z").
pub(crate) fn year_in(date: &str) -> Option<u32> {
    date.split(|c: char| !c.is_ascii_digit())
        .find(|part| part.len() == 4)
        .and_then(|part| part.parse().ok())
        // The Microsoft Store uses far away dates for "not announced"
        .filter(|year| (1970..2100).contains(year))
}

pub(crate) fn shorten(description: &str) -> Option<String> {
    let is_heading = |l: &str| {
        l.chars().any(char::is_uppercase) && !l.chars().any(char::is_lowercase) && l.chars().count() < 40
    };
    let lines = || description.lines().map(str::trim).filter(|l| !l.is_empty());
    let first = lines().find(|l| !is_heading(l)).or_else(|| lines().next())?;
    if first.chars().count() <= MAX_DESCRIPTION_CHARS {
        return Some(first.to_string());
    }
    let cut: String = first.chars().take(MAX_DESCRIPTION_CHARS).collect();
    let end = cut.rfind(' ').unwrap_or(cut.len());
    Some(format!("{}…", cut[..end].trim_end_matches([',', ';', ':', ' '])))
}

/* ---------- Steam ---------- */

fn from_steam(agent: &ureq::Agent, game: &DetectedGame) -> Result<OfficialArt, ()> {
    let appid = match game.id.strip_prefix("steam:") {
        Some(id) => id.to_string(),
        None => match crate::covers::lookup_steam_appid_by_title(agent, game.search_title())? {
            Some(id) => id.to_string(),
            None => return Ok(OfficialArt::default()),
        },
    };
    let (steam_lang, steam_cc, _, _) = locale_api_params();
    let request = format!(
        r#"{{"ids":[{{"appid":{appid}}}],"context":{{"language":"{steam_lang}","country_code":"{steam_cc}"}},"data_request":{{"include_assets":true}}}}"#
    );
    let store = get_json(
        agent,
        &format!(
            "https://api.steampowered.com/IStoreBrowseService/GetItems/v1?input_json={}",
            crate::covers::url_encode(&request)
        ),
    )?;
    let assets = &store["response"]["store_items"][0]["assets"];
    let poster = steam_asset(assets, &["library_capsule_2x", "library_capsule"]);
    let hero = steam_asset(assets, &["library_hero_2x", "library_hero"]);
    let logo = steam_logo(agent, &appid)?;
    let page = get_json(
        agent,
        &format!("https://store.steampowered.com/api/appdetails?appids={appid}&l={steam_lang}&cc={steam_cc}"),
    )?;
    let mut details = steam_details(&page[&appid]["data"]);
    // Best effort: the reviews are a bonus, a slow answer must not lose the rest
    if let Some((score, desc)) = fetch_steam_reviews(agent, &appid) {
        details.steam_review_score = Some(score);
        details.steam_review_desc = desc;
    }
    Ok(OfficialArt {
        poster,
        hero,
        logo,
        details: Some(details),
        incomplete: false,
    })
}

/// Public Steam reviews summary, no key. `None` when unreachable or too few reviews.
fn fetch_steam_reviews(agent: &ureq::Agent, appid: &str) -> Option<(u8, Option<String>)> {
    let json = get_json(
        agent,
        &format!(
            "https://store.steampowered.com/appreviews/{appid}?json=1&language=all&purchase_type=all&num_per_page=0"
        ),
    )
    .ok()?;
    parse_steam_reviews(&json)
}

/// Percentage of positive reviews and the French summary, from an `appreviews` answer.
fn parse_steam_reviews(json: &Value) -> Option<(u8, Option<String>)> {
    let summary = &json["query_summary"];
    let total = summary["total_reviews"].as_u64().filter(|t| *t >= 10)?;
    let positive = summary["total_positive"].as_u64()?.min(total);
    let score = ((positive * 100 + total / 2) / total).min(100) as u8;
    let desc = summary["review_score_desc"]
        .as_str()
        .and_then(|raw| {
            let trimmed = raw.trim();
            french_review_desc(trimmed).map(|desc| crate::lang::text(desc).to_string())
        });
    Some((score, desc))
}

fn french_review_desc(english: &str) -> Option<&'static str> {
    Some(match english.trim() {
        "Overwhelmingly Positive" => fr!("Extrêmement positif"),
        "Very Positive" => fr!("Très positif"),
        "Mostly Positive" => fr!("Plutôt positif"),
        "Positive" => fr!("Positif"),
        "Mixed" => fr!("Variables"),
        "Mostly Negative" => fr!("Plutôt négatif"),
        "Negative" => fr!("Négatif"),
        "Very Negative" => fr!("Très négatif"),
        "Overwhelmingly Negative" => fr!("Extrêmement négatif"),
        _ => return None,
    })
}

/// First existing picture. Its address carries the date of the last change.
pub(crate) fn steam_asset(assets: &Value, names: &[&str]) -> Option<RemoteImage> {
    let format = assets["asset_url_format"].as_str()?;
    let file = names.iter().find_map(|name| text(&assets[*name]))?;
    let url = format!("{STEAM_ASSETS}/{}", format.replace("${FILENAME}", &file));
    Some(RemoteImage {
        version: url.clone(),
        url,
    })
}

pub(crate) fn steam_logo_url(appid: impl std::fmt::Display) -> String {
    format!("{STEAM_ASSETS}/steam/apps/{appid}/logo.png")
}

/// Logos are not listed by Steam, and keep their address when they change: the ETag tells them apart.
fn steam_logo(agent: &ureq::Agent, appid: &str) -> Result<Option<RemoteImage>, ()> {
    let url = steam_logo_url(appid);
    match agent.head(&url).call() {
        Ok(resp) => {
            let tag = resp
                .headers()
                .get("etag")
                .and_then(|v| v.to_str().ok())
                .unwrap_or_default();
            Ok(Some(RemoteImage {
                version: format!("{url}#{tag}"),
                url,
            }))
        }
        Err(ureq::Error::StatusCode(403 | 404)) => Ok(None),
        Err(_) => Err(()),
    }
}

fn steam_details(data: &Value) -> GameDetails {
    GameDetails {
        pegi: text(&data["ratings"]["pegi"]["rating"]),
        genres: data["genres"]
            .as_array()
            .map(|list| {
                list.iter()
                    .filter_map(|g| text(&g["description"]))
                    .take(2)
                    .collect()
            })
            .unwrap_or_default(),
        developer: first_text(&data["developers"]),
        publisher: first_text(&data["publishers"]),
        year: data["release_date"]["date"].as_str().and_then(year_in),
        description: data["short_description"]
            .as_str()
            .map(unescape_html)
            .as_deref()
            .and_then(shorten),
        in_game_purchases: false,
        online_interactions: false,
        controller_support: parse_controller_support(data),
        local_coop: parse_local_coop(data),
        metacritic: data["metacritic"]["score"]
            .as_u64()
            .filter(|s| *s > 0)
            .map(|s| s.clamp(1, 100) as u8),
        steam_review_score: None,
        steam_review_desc: None,
        screenshots: parse_steam_screenshots(data),
    }
}

fn parse_controller_support(data: &Value) -> Option<String> {
    match data["controller_support"].as_str()?.trim().to_lowercase().as_str() {
        "full" => Some("full".to_string()),
        "partial" => Some("partial".to_string()),
        _ => None,
    }
}

/// Steam categories: 24 Shared/Split Screen, 37 Shared/Split Screen PvP, 39 Shared/Split Screen Co-op,
/// 44 Remote Play Together.
fn parse_local_coop(data: &Value) -> bool {
    const IDS: [u64; 4] = [24, 37, 39, 44];
    const WORDS: [&str; 5] = [
        "écran partagé",
        "écran scindé",
        "shared/split screen",
        "coopération locale",
        "local co-op",
    ];
    data["categories"].as_array().is_some_and(|list| {
        list.iter().any(|c| {
            c["id"].as_u64().is_some_and(|id| IDS.contains(&id))
                || c["description"].as_str().is_some_and(|d| {
                    let d = d.to_lowercase();
                    WORDS.iter().any(|w| d.contains(w))
                })
        })
    })
}

/// Up to 6 HTTPS screenshots, the full size first (crisp on a TV), the thumbnail otherwise.
pub(crate) fn parse_steam_screenshots(data: &Value) -> Vec<String> {
    let https = |raw: &str| -> Option<String> {
        let raw = raw.trim();
        if raw.starts_with("https://") {
            Some(raw.to_string())
        } else {
            raw.strip_prefix("http://").map(|rest| format!("https://{rest}"))
        }
    };
    data["screenshots"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| {
            s["path_full"]
                .as_str()
                .and_then(https)
                .or_else(|| s["path_thumbnail"].as_str().and_then(https))
        })
        .take(6)
        .collect()
}

fn unescape_html(s: &str) -> String {
    s.replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
}

/// Picks the best playable HTTPS trailer URL from Steam `appdetails` JSON (`movies[]`).
pub(crate) fn parse_steam_trailer_url(data: &Value) -> Option<String> {
    let movies = data["movies"].as_array()?;
    let pick_url = |movie: &Value| -> Option<String> {
        let candidates = [
            movie["mp4"]["max"].as_str(),
            movie["mp4"]["480"].as_str(),
            movie["webm"]["max"].as_str(),
            movie["webm"]["480"].as_str(),
        ];
        candidates.into_iter().flatten().find_map(|raw| {
            let trimmed = raw.trim();
            if trimmed.starts_with("https://") {
                Some(trimmed.to_string())
            } else {
                trimmed.strip_prefix("http://").map(|rest| format!("https://{rest}"))
            }
        })
    };
    movies
        .iter()
        .find(|m| m["highlight"].as_bool() == Some(true))
        .and_then(pick_url)
        .or_else(|| movies.iter().find_map(pick_url))
}

static TRAILER_CACHE: OnceLock<Mutex<HashMap<String, Option<String>>>> = OnceLock::new();

/// Lazily resolves and caches the official Steam trailer video URL for a game (no API key).
/// A failed request is not cached: it is tried again next time.
pub fn fetch_game_trailer(game: &DetectedGame) -> Option<String> {
    if crate::stores::is_console_game(&game.store_id) {
        return None;
    }
    let cache = TRAILER_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(cached) = guard.get(&game.id) {
            return cached.clone();
        }
    }
    let agent: ureq::Agent = crate::http::client()
        .timeout_global(Some(Duration::from_secs(6)))
        .build()
        .into();
    let appid = match game.id.strip_prefix("steam:") {
        Some(id) if id.bytes().all(|b| b.is_ascii_digit()) => Some(id.to_string()),
        _ => crate::covers::lookup_steam_appid_by_title(&agent, game.search_title())
            .ok()?
            .map(|id| id.to_string()),
    };
    let (steam_lang, steam_cc, _, _) = locale_api_params();
    let url = match appid {
        None => None,
        Some(id) => {
            let page = get_json(
                &agent,
                &format!("https://store.steampowered.com/api/appdetails?appids={id}&filters=movies&l={steam_lang}&cc={steam_cc}"),
            )
            .ok()?;
            parse_steam_trailer_url(&page[&id]["data"])
        }
    };
    if let Ok(mut guard) = cache.lock() {
        guard.insert(game.id.clone(), url.clone());
    }
    url
}

/// Trailer and screenshots of a game, loaded when its page is opened.
#[derive(Debug, Clone, Default, Serialize)]
pub struct GameMedia {
    pub trailer_url: Option<String>,
    pub screenshots: Vec<String>,
}

static MEDIA_CACHE: OnceLock<Mutex<HashMap<String, GameMedia>>> = OnceLock::new();

/// Lazily resolves and caches the Steam trailer and screenshots, even for games whose details were saved
/// before screenshots existed. A failed request is not cached: it is tried again next time.
pub fn fetch_game_media(game: &DetectedGame) -> GameMedia {
    if crate::stores::is_console_game(&game.store_id) {
        return GameMedia::default();
    }
    let cache = MEDIA_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(cached) = guard.get(&game.id) {
            return cached.clone();
        }
    }
    let agent: ureq::Agent = crate::http::client()
        .timeout_global(Some(Duration::from_secs(6)))
        .build()
        .into();
    let appid = match game.id.strip_prefix("steam:") {
        Some(id) if id.bytes().all(|b| b.is_ascii_digit()) => Ok(Some(id.to_string())),
        _ => crate::covers::lookup_steam_appid_by_title(&agent, game.search_title())
            .map(|found| found.map(|id| id.to_string())),
    };
    let mut media = match appid {
        Err(()) => return GameMedia::default(),
        Ok(None) => GameMedia::default(),
        Ok(Some(id)) => {
            let (steam_lang, steam_cc, _, _) = locale_api_params();
            let Ok(page) = get_json(
                &agent,
                &format!(
                    "https://store.steampowered.com/api/appdetails?appids={id}&filters=movies,screenshots&l={steam_lang}&cc={steam_cc}"
                ),
            ) else {
                return GameMedia::default();
            };
            let data = &page[&id]["data"];
            GameMedia {
                trailer_url: parse_steam_trailer_url(data),
                screenshots: parse_steam_screenshots(data),
            }
        }
    };
    // Games absent from Steam (Fortnite, Alan Wake 2, Roblox, Xbox/Epic exclusives…):
    // fall back to Microsoft Store official screenshots.
    if media.screenshots.is_empty() {
        if let Ok(ms) = from_microsoft(&agent, game) {
            if let Some(details) = ms.details {
                media.screenshots = details.screenshots;
            }
        }
    }
    if let Ok(mut guard) = cache.lock() {
        guard.insert(game.id.clone(), media.clone());
    }
    media
}

/* ---------- Microsoft Store ---------- */

fn from_microsoft(agent: &ureq::Agent, game: &DetectedGame) -> Result<OfficialArt, ()> {
    let (_, _, ms_market, ms_lang) = locale_api_params();
    let title = crate::covers::humanize_compact_title(game.search_title());
    let id = if title == "Minecraft" {
        // Sold as "Minecraft: Java & Bedrock Edition for PC", a name no launcher uses
        MS_MINECRAFT.to_string()
    } else {
        // Searched in English, the language of the titles written by most launchers
        let found = get_json(
            agent,
            &format!(
                "{MS_CATALOG}/productFamilies/autosuggest?market={ms_market}&languages=en-US&productFamilyNames=Games&query={}",
                crate::covers::url_encode(&title)
            ),
        )?;
        match find_ms_product(&found, &title) {
            Some(id) => id,
            None => return Ok(OfficialArt::default()),
        }
    };
    let page = get_json(
        agent,
        &format!("{MS_CATALOG}/products?market={ms_market}&languages={ms_lang}&bigIds={id}"),
    )?;
    let mut art = parse_ms_product(&page["Products"][0]);
    if let Some(details) = art.details.as_mut().filter(|_| id == MS_MINECRAFT) {
        // The page has the date of the bundle that sells it
        details.year = Some(2011);
    }
    Ok(art)
}

/// Exact titles only: the search also returns add-ons, editions and unrelated games.
fn find_ms_product(search: &Value, title: &str) -> Option<String> {
    let wanted = crate::covers::normalize_alnum(title);
    search["Results"]
        .as_array()?
        .iter()
        .filter_map(|r| r["Products"].as_array())
        .flatten()
        .find(|p| {
            p["Type"].as_str() == Some("Game")
                && p["Title"]
                    .as_str()
                    .is_some_and(|t| crate::covers::normalize_alnum(t) == wanted)
        })
        .and_then(|p| text(&p["ProductId"]))
}

fn parse_ms_product(product: &Value) -> OfficialArt {
    let page = &product["LocalizedProperties"][0];
    let market = &product["MarketProperties"][0];

    let image = |purpose: &str, size: &str| {
        let uri = page["Images"]
            .as_array()?
            .iter()
            .find(|i| i["ImagePurpose"].as_str() == Some(purpose))?["Uri"]
            .as_str()?;
        let base = if uri.starts_with("//") {
            format!("https:{uri}")
        } else {
            uri.to_string()
        };
        base.starts_with("https://").then(|| RemoteImage {
            url: format!("{base}?{size}"),
            // Each new picture gets a new address
            version: base,
        })
    };

    let rating = market["ContentRatings"].as_array().and_then(|list| {
        list.iter()
            .find(|r| r["RatingSystem"].as_str() == Some("PEGI"))
    });
    let has_notice = |code: &str| {
        rating
            .and_then(|r| r["InteractiveElements"].as_array())
            .is_some_and(|list| list.iter().any(|e| e.as_str() == Some(code)))
    };

    let mut genres: Vec<String> = Vec::new();
    let categories = product["Properties"]["Categories"].as_array();
    for raw in categories.into_iter().flatten() {
        if let Some(cat) = raw.as_str() {
            if let Some(fr_name) = french_genre(cat) {
                let name = crate::lang::text(fr_name);
                if genres.len() < 2 && !genres.iter().any(|g| g == name) {
                    genres.push(name.to_string());
                }
            }
        }
    }

    let screenshots: Vec<String> = page["Images"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|i| i["ImagePurpose"].as_str() == Some("Screenshot"))
        .filter_map(|i| {
            let uri = i["Uri"].as_str()?.trim();
            let base = if uri.starts_with("//") {
                format!("https:{uri}")
            } else {
                uri.to_string()
            };
            base.starts_with("https://")
                .then(|| format!("{base}?w=1280&q=85&format=jpg"))
        })
        .take(6)
        .collect();

    let details = GameDetails {
        pegi: rating
            .and_then(|r| r["RatingId"].as_str())
            .and_then(|id| id.strip_prefix("PEGI:"))
            .filter(|r| matches!(*r, "3" | "7" | "12" | "16" | "18" | "!"))
            .map(str::to_string),
        genres,
        developer: text(&page["DeveloperName"]),
        publisher: text(&page["PublisherName"]),
        year: market["OriginalReleaseDate"].as_str().and_then(year_in),
        description: text(&page["ShortDescription"])
            .or_else(|| text(&page["ProductDescription"]))
            .as_deref()
            .and_then(shorten),
        // The second one: purchases that include random items
        in_game_purchases: has_notice("PEGI:InGamPur") || has_notice("PEGI:IncRanIte"),
        online_interactions: has_notice("PEGI:UseInt"),
        screenshots,
        ..Default::default()
    };

    OfficialArt {
        poster: image("Poster", "w=800&h=1200&q=90&format=jpg"),
        // Without the title, which is shown separately
        hero: image("SuperHeroArt", "w=2560&q=88&format=jpg"),
        logo: None,
        details: Some(details),
        incomplete: false,
    }
}

fn french_genre(category: &str) -> Option<&'static str> {
    Some(match category {
        "Action & adventure" => fr!("Action et aventure"),
        "Shooter" => fr!("Tir"),
        "Racing & flying" => fr!("Course et vol"),
        "Role playing" => fr!("Jeu de rôle"),
        "Strategy" => fr!("Stratégie"),
        "Simulation" => fr!("Simulation"),
        "Sports" => fr!("Sport"),
        "Fighting" => fr!("Combat"),
        "Platformer" => fr!("Plateforme"),
        "Puzzle & trivia" => fr!("Réflexion"),
        "Family & kids" => fr!("Famille"),
        "Music" => fr!("Musique"),
        "Card & board" => fr!("Cartes et plateau"),
        "Multi-player Online Battle Arena" => fr!("MOBA"),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_shop_that_asks_to_slow_down_is_asked_again() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/page", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            for answer in [
                "HTTP/1.1 429 Too Many Requests\r\nRetry-After: 0.05\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                "HTTP/1.1 200 OK\r\nContent-Length: 11\r\nConnection: close\r\n\r\n{\"name\":42}",
            ] {
                let (mut stream, _) = listener.accept().unwrap();
                let _ = stream.read(&mut [0u8; 512]);
                stream.write_all(answer.as_bytes()).unwrap();
            }
        });
        // Like the agents of this file, where a refusal is an error
        let agent = crate::http::client().timeout_global(Some(Duration::from_secs(5))).build().new_agent();
        assert_eq!(get_json(&agent, &url).unwrap()["name"], 42);
        server.join().unwrap();
    }

    #[test]
    fn picks_the_game_and_not_its_add_ons() {
        let search = json!({"Results": [{"Products": [
            {"Title": "Forza Horizon 6 Car Voucher 4", "ProductId": "A", "Type": "UnmanagedConsumable"},
            {"Title": "Forza Horizon 6 Standard Edition", "ProductId": "B", "Type": "Game"},
            {"Title": "Forza Horizon® 6", "ProductId": "C", "Type": "Game"}
        ]}]});
        assert_eq!(find_ms_product(&search, "Forza Horizon 6").as_deref(), Some("C"));
        assert_eq!(find_ms_product(&search, "Forza"), None);
        assert_eq!(find_ms_product(&json!({}), "Forza"), None);
    }

    #[test]
    fn reads_pictures_and_details_of_a_microsoft_product() {
        let art = parse_ms_product(&json!({
            "LocalizedProperties": [{
                "DeveloperName": "Epic Games Inc.", "ShortDescription": "",
                "ProductDescription": "\nTout ce que vous aimez.\nSuite",
                "Images": [{"ImagePurpose": "Poster", "Uri": "//store-images.s-microsoft.com/image/p1"},
                           {"ImagePurpose": "SuperHeroArt", "Uri": "//store-images.s-microsoft.com/image/h1"}]
            }],
            "MarketProperties": [{
                "OriginalReleaseDate": "2017-07-25T00:00:00.0000000Z",
                "ContentRatings": [{"RatingSystem": "ESRB", "RatingId": "ESRB:T"},
                    {"RatingSystem": "PEGI", "RatingId": "PEGI:12", "InteractiveElements": ["PEGI:InGamPur"]}]
            }],
            "Properties": {"Categories": ["Action & adventure", "Other", "Shooter", "Strategy"]}
        }));
        let d = art.details.unwrap();
        assert_eq!(d.pegi.as_deref(), Some("12"));
        assert_eq!(d.genres, ["Action et aventure", "Tir"]);
        assert_eq!(d.year, Some(2017));
        assert_eq!(d.description.as_deref(), Some("Tout ce que vous aimez."));
        assert!(d.in_game_purchases && !d.online_interactions);
        let poster = art.poster.unwrap();
        assert_eq!(poster.version, "https://store-images.s-microsoft.com/image/p1");
        assert!(poster.url.starts_with("https://store-images.s-microsoft.com/image/p1?w="));
        assert!(parse_ms_product(&Value::Null).poster.is_none());
    }

    #[test]
    fn builds_steam_picture_addresses() {
        let assets = json!({"asset_url_format": "steam/apps/1/${FILENAME}?t=5",
            "library_capsule": "ab/library_capsule.jpg"});
        let poster = steam_asset(&assets, &["library_capsule_2x", "library_capsule"]).unwrap();
        assert!(poster.url.ends_with("/steam/apps/1/ab/library_capsule.jpg?t=5"));
        assert_eq!(steam_asset(&assets, &["library_hero"]), None);
        assert_eq!(steam_asset(&Value::Null, &["library_hero"]), None);
    }

    #[test]
    fn reads_steam_details() {
        let d = steam_details(&json!({
            "ratings": {"pegi": {"rating": "18"}}, "developers": ["Santa Monica Studio"],
            "genres": [{"description": "Action"}], "short_description": "Kratos &amp; Atreus",
            "release_date": {"date": "19 sept. 2024"}
        }));
        assert_eq!((d.pegi.as_deref(), d.year), (Some("18"), Some(2024)));
        assert_eq!(d.description.as_deref(), Some("Kratos & Atreus"));
        assert!(steam_details(&Value::Null).is_empty());
    }

    #[test]
    fn shortens_accented_descriptions_on_a_word() {
        let short = shorten(&"événement ".repeat(60)).unwrap();
        assert!(short.ends_with("événement…"));
        assert!(short.chars().count() <= MAX_DESCRIPTION_CHARS + 1);
        assert_eq!(shorten("  \n "), None);
        // A heading alone says nothing
        assert_eq!(shorten("CRÉEZ \nConstruisez tout.").as_deref(), Some("Construisez tout."));
        assert_eq!(shorten("ゲーム\n続き").as_deref(), Some("ゲーム"));
        assert_eq!(shorten("DOOM").as_deref(), Some("DOOM"));
        assert_eq!(year_in("9998-12-31T00:00:00Z"), None);
    }

    #[test]
    fn parses_steam_trailer_preferring_highlight_and_https() {
        let data = json!({
            "movies": [
                {
                    "highlight": false,
                    "mp4": { "480": "http://video.akamai.steamstatic.com/a_480.mp4" }
                },
                {
                    "highlight": true,
                    "mp4": { "max": "http://video.akamai.steamstatic.com/b_max.mp4" }
                }
            ]
        });
        assert_eq!(
            parse_steam_trailer_url(&data).as_deref(),
            Some("https://video.akamai.steamstatic.com/b_max.mp4")
        );
        assert_eq!(parse_steam_trailer_url(&Value::Null), None);
    }

    #[test]
    fn reads_steam_controller_coop_metacritic_and_screenshots() {
        let d = steam_details(&json!({
            "controller_support": "full",
            "categories": [{"id": 2, "description": "Solo"}, {"id": 24, "description": "Écran partagé/scindé"}],
            "metacritic": {"score": 94},
            "screenshots": [
                {"path_thumbnail": "http://cdn/t1.jpg", "path_full": "http://cdn/f1.jpg"},
                {"path_thumbnail": "https://cdn/t2.jpg"},
                {"path_full": ""}
            ]
        }));
        assert_eq!(d.controller_support.as_deref(), Some("full"));
        assert!(d.local_coop);
        assert_eq!(d.metacritic, Some(94));
        assert_eq!(d.screenshots, ["https://cdn/f1.jpg", "https://cdn/t2.jpg"]);

        let partial = steam_details(&json!({"controller_support": "partial"}));
        assert_eq!(partial.controller_support.as_deref(), Some("partial"));
        assert_eq!(steam_details(&json!({"controller_support": "none"})).controller_support, None);
        assert!(!partial.local_coop && partial.metacritic.is_none() && partial.screenshots.is_empty());
        assert_eq!(steam_details(&json!({"metacritic": {"score": 250}})).metacritic, Some(100));
        assert_eq!(steam_details(&json!({"metacritic": {"score": 0}})).metacritic, None);
    }

    #[test]
    fn recognises_local_coop_by_category_or_wording() {
        assert!(parse_local_coop(&json!({"categories": [{"id": 39}]})));
        assert!(parse_local_coop(&json!({"categories": [{"id": 44, "description": "Remote Play Together"}]})));
        assert!(parse_local_coop(&json!({"categories": [{"id": 1, "description": "Shared/Split Screen Co-op"}]})));
        assert!(parse_local_coop(&json!({"categories": [{"id": 1, "description": "Coopération locale"}]})));
        assert!(!parse_local_coop(&json!({"categories": [{"id": 1, "description": "Multijoueur"}, {"id": 2}]})));
        assert!(!parse_local_coop(&Value::Null));
    }

    #[test]
    fn keeps_at_most_six_screenshots() {
        let shots: Vec<Value> = (0..9)
            .map(|i| json!({"path_full": format!("https://cdn/{i}.jpg")}))
            .collect();
        let found = parse_steam_screenshots(&json!({ "screenshots": shots }));
        assert_eq!(found.len(), 6);
        assert_eq!(found[5], "https://cdn/5.jpg");
        assert!(parse_steam_screenshots(&Value::Null).is_empty());
    }

    #[test]
    fn parses_steam_reviews() {
        let answer = json!({"success": 1, "query_summary": {
            "review_score_desc": "Very Positive", "total_positive": 905, "total_negative": 95, "total_reviews": 1000}});
        assert_eq!(
            parse_steam_reviews(&answer),
            Some((91, Some("Très positif".to_string())))
        );
        // Too few answers to tell
        let few = json!({"query_summary": {"review_score_desc": "Mixed", "total_positive": 4, "total_reviews": 9}});
        assert_eq!(parse_steam_reviews(&few), None);
        let odd = json!({"query_summary": {"review_score_desc": "5 user reviews", "total_positive": 10, "total_reviews": 10}});
        assert_eq!(parse_steam_reviews(&odd), Some((100, None)));
        assert_eq!(parse_steam_reviews(&Value::Null), None);
        assert_eq!(french_review_desc("Overwhelmingly Negative"), Some("Extrêmement négatif"));
        assert_eq!(french_review_desc("Mixed"), Some("Variables"));
    }

    #[test]
    fn merging_details_keeps_what_is_known() {
        let mut a = GameDetails {
            controller_support: Some("partial".into()),
            metacritic: Some(80),
            ..Default::default()
        };
        a.fill_from(GameDetails {
            controller_support: Some("full".into()),
            local_coop: true,
            metacritic: Some(90),
            steam_review_score: Some(88),
            steam_review_desc: Some("Très positif".into()),
            screenshots: vec!["https://cdn/1.jpg".into()],
            ..Default::default()
        });
        assert_eq!(a.controller_support.as_deref(), Some("partial"));
        assert_eq!(a.metacritic, Some(80));
        assert!(a.local_coop);
        assert_eq!(a.steam_review_score, Some(88));
        assert_eq!(a.steam_review_desc.as_deref(), Some("Très positif"));
        assert_eq!(a.screenshots.len(), 1);
        // Details saved by an older version still load
        let old: GameDetails = serde_json::from_str(r#"{"pegi":"12","genres":["Action"]}"#).unwrap();
        assert!(old.screenshots.is_empty() && old.controller_support.is_none());
    }

    #[test]
    fn maps_all_nine_locales_and_resets_to_french() {
        struct ResetLocale;
        impl Drop for ResetLocale {
            fn drop(&mut self) {
                set_language("fr");
            }
        }
        let _reset = ResetLocale;

        let expected = [
            ("fr", ("french", "FR", "FR", "fr-FR")),
            ("en", ("english", "US", "US", "en-US")),
            ("es", ("spanish", "ES", "ES", "es-ES")),
            ("de", ("german", "DE", "DE", "de-DE")),
            ("it", ("italian", "IT", "IT", "it-IT")),
            ("pt", ("brazilian", "BR", "BR", "pt-BR")),
            ("ru", ("russian", "RU", "RU", "ru-RU")),
            ("ja", ("japanese", "JP", "JP", "ja-JP")),
            ("zh", ("schinese", "CN", "CN", "zh-CN")),
        ];
        for (code, params) in expected {
            set_language(code);
            assert_eq!(current_language(), code);
            assert_eq!(locale_api_params(), params);
        }

        // Regional tag & uppercase normalization + unknown fallback
        set_language("DE-de");
        assert_eq!(current_language(), "de");
        assert_eq!(locale_api_params(), ("german", "DE", "DE", "de-DE"));

        set_language("pt_BR");
        assert_eq!(current_language(), "pt");

        set_language("unknown");
        assert_eq!(current_language(), "fr");
        assert_eq!(locale_api_params(), ("french", "FR", "FR", "fr-FR"));

        // The review summary comes in the language of the interface
        set_language("en");
        let answer = json!({"success": 1, "query_summary": {
            "review_score_desc": "Very Positive", "total_positive": 905, "total_negative": 95, "total_reviews": 1000}});
        assert_eq!(
            parse_steam_reviews(&answer),
            Some((91, Some("Very positive".to_string())))
        );

        set_language("fr");
        assert_eq!(current_language(), "fr");
    }

    #[test]
    #[ignore = "asks the shops for the page of Minecraft; read-only"]
    fn real_minecraft_page() {
        let agent: ureq::Agent = crate::http::client()
            .timeout_global(Some(Duration::from_secs(20)))
            .build()
            .into();
        let game = crate::stores::DetectedGame {
            id: "prism:26.3".into(),
            store_id: "prism".into(),
            store_name: "Prism Launcher".into(),
            title: "Minecraft 26.3".into(),
            install_dir: String::new(),
            launch_target: crate::stores::LaunchTarget::ProtocolUri { uri: String::new() },
            cover_path: None,
            remote_cover_url: None,
            cover_data_url: None,
            cover_missing: false,
            hero_data_url: None,
            square_data_url: None,
            logo_data_url: None,
            details: None,
            last_played_unix: 0,
            hidden: false,
        };
        let art = fetch_official(&agent, &game);
        println!("{:?}\n{:?}\n{:?}", art.poster, art.hero, art.details);
        assert!(art.poster.is_some() && art.hero.is_some());
        assert_eq!(art.details.unwrap().year, Some(2011));
    }
}
