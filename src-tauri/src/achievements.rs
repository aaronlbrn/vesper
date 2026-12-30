//! Achievements of every game, read where they already are:
//! - Steam keeps them in its own files (no account or key needed, uninstalled games included);
//! - GOG Galaxy 2.0 keeps GOG, Xbox, Epic, EA… achievements locally in `galaxy-2.0.db`;
//! - OpenXBL (`xbl.io`) and Epic Games GraphQL read Xbox and Epic achievements directly;
//! - the service of the EA app gives those of EA, see `ea_account.rs`;
//! - the Playnite extension "Playnite Achievements" collects those of Epic, EA, Xbox or GOG;
//! - RetroAchievements has a web API for emulated games.
//!
//! What comes from the network is kept in `achievements.json`, so that the profile opens offline.

use crate::covers::{normalize_alnum, url_encode};
use crate::settings::{data_dir, write_atomic, EaAccount, EpicAccount, RetroAccount, XboxAccount};
use crate::stores::{epic::installed_manifests, image_file_to_data_url, steam::locate_steam_root, DetectedGame};
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};

const RA_API: &str = "https://retroachievements.org/API";
const RA_MEDIA: &str = "https://media.retroachievements.org";
const XBL_API: &str = "https://xbl.io/api/v2";
const EPIC_GRAPHQL: &str = "https://store.epicgames.com/graphql";
const STEAM_ICONS: &str = "https://cdn.steamstatic.com/steamcommunity/public/images/apps";
const STEAM_ASSETS: &str = "https://shared.fastly.steamstatic.com/store_item_assets";
const PLAYNITE_DATA: &str = r"Playnite\ExtensionsData\e6aad2c9-6e06-4d8d-ac55-ac3b252b5f7b";
const GALAXY_STORAGE: &str = r"GOG.com\Galaxy\storage";
const REMOTE_TTL_SECS: u64 = 300;
const RECENT_COUNT: usize = 30;
const XBOX_CACHE_VERSION: u8 = 2;
const XBOX_HYDRATE_BUDGET: usize = 10;
const XBOX_MAX_PAGES: usize = 20;
/// A failed unlock date is never shown; this one separates Steam account numbers from their 64-bit form.
const STEAM_ID_BASE: u64 = 76_561_197_960_265_728;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct GameProgress {
    /// "steam:1097150", "retro:1" or "playnite:3"
    pub key: String,
    pub title: String,
    /// Shop or console
    pub source: String,
    pub total: u32,
    pub unlocked: u32,
    /// 0..=100 progress reported by the shop when `total` is not known yet (e.g. Xbox TitleHub)
    #[serde(default)]
    pub percent: Option<u8>,
    pub last_unlock: u64,
    pub image: Option<String>,
    /// Same game in the Vesper library
    #[serde(default)]
    pub library_id: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Achievement {
    /// Internal API identifier (used to match Steam global rarity accurately even for single live unlocks)
    #[serde(default, skip_serializing)]
    pub api_id: String,
    pub title: String,
    pub description: String,
    pub icon: Option<String>,
    pub unlocked: bool,
    /// 0 when the date is not known
    pub unlocked_at: u64,
    /// Share of the players who have it, in percent
    pub rarity: Option<f32>,
    pub points: Option<u32>,
    pub hidden: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RecentUnlock {
    pub game_key: String,
    pub game_title: String,
    #[serde(flatten)]
    pub achievement: Achievement,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RetroData {
    pub user: String,
    pub points: u64,
    pub games: Vec<GameProgress>,
    pub recent: Vec<RecentUnlock>,
    fetched_at: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct XboxTitleStats {
    pub total: u32,
    pub unlocked: u32,
    pub last_unlock: u64,
    pub total_gamerscore: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct XboxData {
    pub version: u8,
    pub gamertag: String,
    pub gamerscore: u64,
    pub games: Vec<GameProgress>,
    pub title_stats: BTreeMap<String, XboxTitleStats>,
    fetched_at: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct EpicData {
    pub account_id: String,
    pub games: Vec<GameProgress>,
    pub recent: Vec<RecentUnlock>,
    pub by_sandbox: BTreeMap<String, Vec<Achievement>>,
    fetched_at: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct EaData {
    player: String,
    pub games: Vec<GameProgress>,
    pub by_offer: BTreeMap<String, Vec<Achievement>>,
    fetched_at: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct SteamApp {
    name: String,
    poster: Option<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Cache {
    steam_apps: BTreeMap<String, SteamApp>,
    retro: Option<RetroData>,
    xbox: Option<XboxData>,
    epic: Option<EpicData>,
    ea: Option<EaData>,
}

#[derive(Debug, Clone, Default)]
pub struct AchievementAccounts {
    pub retro: RetroAccount,
    pub xbox: XboxAccount,
    pub epic: EpicAccount,
    /// Account of the Epic launcher, used or not
    pub epic_launcher: Option<String>,
    pub ea: EaAccount,
}

#[derive(Debug, Default, Serialize)]
pub struct Overview {
    pub games: Vec<GameProgress>,
    pub recent: Vec<RecentUnlock>,
    /// Unlocked since the 1st of January, for the review of the year
    pub year_count: usize,
    pub year_rarest: Option<RecentUnlock>,
    pub steam_found: bool,
    pub galaxy_found: bool,
    pub playnite_found: bool,
    /// Account whose achievements are in the list
    pub retro_user: Option<String>,
    pub retro_points: u64,
    pub retro_error: Option<String>,
    pub xbox_gamertag: Option<String>,
    pub xbox_gamerscore: u64,
    pub xbox_error: Option<String>,
    pub epic_connected: bool,
    /// Account found in the Epic launcher, used or not
    pub epic_launcher_id: Option<String>,
    pub epic_error: Option<String>,
    pub ea_error: Option<String>,
}

static CACHE_LOCK: Mutex<()> = Mutex::new(());

fn cache_path() -> PathBuf {
    data_dir().join("achievements.json")
}

fn load_cache() -> Cache {
    fs::read_to_string(cache_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_cache(cache: &Cache) {
    if let Ok(json) = serde_json::to_string(cache) {
        let _ = write_atomic(&cache_path(), &json);
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn agent() -> ureq::Agent {
    crate::http::client()
        .timeout_global(Some(Duration::from_secs(12)))
        .build()
        .new_agent()
}

/// `online` also refreshes RetroAchievements, Xbox, Epic, EA and the names of the Steam games.
pub fn overview(
    library: &[DetectedGame],
    accounts: &AchievementAccounts,
    online: bool,
) -> Overview {
    let _guard = CACHE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut cache = load_cache();
    let (out, changed) = build_overview(&mut cache, library, accounts, online);
    if changed {
        save_cache(&cache);
    }
    out
}

/// Returns true with the list when `cache` has new content to keep.
fn build_overview(
    cache: &mut Cache,
    library: &[DetectedGame],
    accounts: &AchievementAccounts,
    online: bool,
) -> (Overview, bool) {
    let mut out = Overview::default();

    let steam = SteamFiles::locate();
    out.steam_found = steam.is_some();
    let steam_games = steam.map(|s| s.read_all()).unwrap_or_default();
    let mut changed = online && refresh_steam_names(cache, &steam_games);
    for game in &steam_games {
        let id = format!("steam:{}", game.appid);
        let installed = library.iter().find(|g| g.id == id);
        // A game only looked at in the Steam library is not a game of the profile
        if installed.is_none() && game.unlocked() == 0 {
            continue;
        }
        let known = cache.steam_apps.get(&game.appid);
        let title = installed
            .map(|g| g.title.clone())
            .or_else(|| known.map(|a| a.name.clone()))
            .unwrap_or_else(|| game.fallback_title());
        out.recent.extend(
            game.achievements
                .iter()
                .filter(|a| a.unlocked_at > 0)
                .map(|a| RecentUnlock {
                    game_key: id.clone(),
                    game_title: title.clone(),
                    achievement: a.clone(),
                }),
        );
        out.games.push(GameProgress {
            key: id,
            title,
            source: "Steam".to_string(),
            total: game.achievements.len() as u32,
            unlocked: game.unlocked(),
            percent: None,
            last_unlock: last_unlock(&game.achievements),
            image: known.and_then(|a| a.poster.clone()),
            library_id: installed.map(|g| g.id.clone()),
        });
    }

    // Native Xbox (OpenXBL)
    if accounts.xbox.is_complete() {
        let valid_cache = cache
            .xbox
            .as_ref()
            .is_some_and(|d| d.version >= XBOX_CACHE_VERSION);
        let fresh = valid_cache
            && cache
                .xbox
                .as_ref()
                .is_some_and(|d| now().saturating_sub(d.fetched_at) < REMOTE_TTL_SECS);
        if online && !fresh {
            let prev_stats = cache
                .xbox
                .as_ref()
                .filter(|d| d.version >= XBOX_CACHE_VERSION)
                .map(|d| d.title_stats.clone())
                .unwrap_or_default();
            match fetch_xbox(&accounts.xbox, library, prev_stats) {
                Ok(data) => {
                    cache.xbox = Some(data);
                    changed = true;
                }
                Err(e) => out.xbox_error = Some(e),
            }
        }
        if let Some(data) = cache.xbox.clone().filter(|d| d.version >= XBOX_CACHE_VERSION) {
            out.xbox_gamertag = (!data.gamertag.is_empty()).then_some(data.gamertag);
            out.xbox_gamerscore = data.gamerscore;
            out.games.extend(data.games);
        }
    }

    // Native Epic Games (GraphQL for installed Epic games)
    out.epic_launcher_id = accounts.epic_launcher.clone();
    if accounts.epic.is_complete() {
        let same_account = |d: &EpicData| d.account_id.eq_ignore_ascii_case(&accounts.epic.account_id);
        let fresh = cache
            .epic
            .as_ref()
            .is_some_and(|d| same_account(d) && now().saturating_sub(d.fetched_at) < REMOTE_TTL_SECS);
        if online && !fresh {
            match fetch_epic(&accounts.epic, library) {
                Ok(data) => {
                    cache.epic = Some(data);
                    changed = true;
                }
                Err(e) => out.epic_error = Some(e),
            }
        }
        if let Some(data) = cache.epic.clone().filter(same_account) {
            out.epic_connected = true;
            out.games.extend(data.games);
            out.recent.extend(data.recent);
        }
    }

    if accounts.ea.is_complete() {
        let same_player = |d: &EaData| d.player == accounts.ea.player;
        let fresh = cache
            .ea
            .as_ref()
            .is_some_and(|d| same_player(d) && now().saturating_sub(d.fetched_at) < REMOTE_TTL_SECS);
        if online && !fresh {
            match fetch_ea(&accounts.ea, library) {
                Ok(data) => {
                    cache.ea = Some(data);
                    changed = true;
                }
                Err(e) => out.ea_error = Some(e),
            }
        }
        if let Some(data) = cache.ea.clone().filter(same_player) {
            for game in data.games {
                let list = game.key.strip_prefix("ea:").and_then(|offer| data.by_offer.get(offer));
                out.recent.extend(list.into_iter().flatten().filter(|a| a.unlocked_at > 0).map(|a| RecentUnlock {
                    game_key: game.key.clone(),
                    game_title: game.title.clone(),
                    achievement: a.clone(),
                }));
                out.games.push(game);
            }
        }
    }

    // GOG Galaxy 2.0 local database (GOG, Xbox, Epic, EA…) — skips anything already covered above
    if let Some(db) = GalaxyDb::open() {
        out.galaxy_found = true;
        let (games, recent) = db.read_all(&out.games, library);
        out.games.extend(games);
        out.recent.extend(recent);
    }

    if let Some(db) = PlayniteDb::open() {
        out.playnite_found = true;
        let (games, recent) = db.read_all(&out.games);
        out.games.extend(games);
        out.recent.extend(recent);
    }

    if accounts.retro.is_complete() {
        let same_user = |d: &RetroData| d.user.eq_ignore_ascii_case(&accounts.retro.user);
        let fresh = cache
            .retro
            .as_ref()
            .is_some_and(|d| same_user(d) && now().saturating_sub(d.fetched_at) < REMOTE_TTL_SECS);
        if online && !fresh {
            match fetch_retro(&accounts.retro) {
                Ok(data) => {
                    cache.retro = Some(data);
                    changed = true;
                }
                Err(e) => out.retro_error = Some(e),
            }
        }
        if let Some(data) = cache.retro.clone().filter(same_user) {
            out.retro_user = Some(data.user);
            out.retro_points = data.points;
            out.games.extend(data.games);
            out.recent.extend(data.recent);
        }
    }

    link_to_library(&mut out.games, library);
    out.games
        .sort_by(|a, b| b.last_unlock.cmp(&a.last_unlock).then(a.title.cmp(&b.title)));
    out.recent.sort_by_key(|u| std::cmp::Reverse(u.achievement.unlocked_at));
    let january = start_of_year(now());
    let this_year = || out.recent.iter().filter(|u| u.achievement.unlocked_at >= january);
    out.year_count = this_year().count();
    out.year_rarest = this_year()
        .filter(|u| u.achievement.rarity.is_some_and(|r| r > 0.0))
        .min_by(|a, b| a.achievement.rarity.partial_cmp(&b.achievement.rarity).unwrap_or(std::cmp::Ordering::Equal))
        .or_else(|| this_year().next())
        .cloned();
    out.recent.truncate(RECENT_COUNT);
    if let Some(db) = PlayniteFolder::locate() {
        for unlock in out.recent.iter_mut().chain(out.year_rarest.as_mut()) {
            db.load_icon(&mut unlock.achievement);
        }
    }
    (out, changed)
}

fn store_for_source(source: &str) -> Option<&'static str> {
    match source {
        "GOG" => Some("gog"),
        "Xbox" => Some("xbox"),
        "Epic Games" => Some("epic"),
        "EA" => Some("ea"),
        "Ubisoft" => Some("ubisoft"),
        "Steam" => Some("steam"),
        _ => None,
    }
}

/// Games found by Playnite, GOG Galaxy, Xbox or Epic carry external IDs: link them to installed library entries.
fn link_to_library(games: &mut [GameProgress], library: &[DetectedGame]) {
    for game in games.iter_mut().filter(|g| g.library_id.is_none()) {
        if game.key.starts_with("steam:") {
            continue;
        }
        if let Some(gog_id) = game.key.strip_prefix("galaxy:gog_") {
            let target = format!("gog:{gog_id}");
            if let Some(found) = library.iter().find(|g| g.id == target) {
                game.library_id = Some(found.id.clone());
                continue;
            }
        }
        let title = normalize_alnum(&game.title);
        if title.is_empty() {
            continue;
        }
        // Known PC stores only link to an installed copy from the same store:
        // e.g. Xbox progress must never attach itself to an Epic, GOG or Steam copy.
        game.library_id = match store_for_source(&game.source) {
            Some(store) => library
                .iter()
                .find(|g| g.store_id == store && normalize_alnum(&g.title) == title)
                .map(|g| g.id.clone()),
            None => library
                .iter()
                .find(|g| g.store_id != "steam" && normalize_alnum(&g.title) == title)
                .map(|g| g.id.clone()),
        };
    }
}

/// 1st of January of the year of this moment.
fn start_of_year(at: u64) -> u64 {
    let january = |year: u64| parse_date(&format!("{year:04}-01-01 00:00:00"));
    let year = 1970 + at / 31_556_952;
    // Around New Year the average length of a year may be a day off
    [year + 1, year, year - 1]
        .into_iter()
        .map(january)
        .find(|start| *start <= at)
        .unwrap_or(0)
}

fn last_unlock(achievements: &[Achievement]) -> u64 {
    achievements.iter().map(|a| a.unlocked_at).max().unwrap_or(0)
}

/// Every achievement of one game: the latest unlocked first, then the easiest to get.
pub fn game_achievements(key: &str, accounts: &AchievementAccounts) -> Result<Vec<Achievement>, String> {
    let (source, id) = key.split_once(':').unwrap_or_default();
    let mut list = match source {
        "steam" => {
            let mut list = SteamFiles::locate()
                .and_then(|s| s.read(id))
                .map(|g| g.achievements)
                .ok_or_else(|| tr!("Steam n’a plus les succès de ce jeu sur ce PC."))?;
            add_steam_rarity(id, &mut list);
            list
        }
        "retro" => fetch_retro_game(&accounts.retro, id)?,
        "xbox" => {
            let (list, total_records, complete) = fetch_xbox_game_detailed(&accounts.xbox, id)?;
            update_cached_xbox_game(id, &list, total_records, complete);
            list
        }
        "epic" => fetch_epic_game(&accounts.epic, id)?,
        "ea" => fetch_ea_game(&accounts.ea, id)?,
        "galaxy" => {
            let db = GalaxyDb::open().ok_or_else(|| tr!("Les succès de ce jeu ne sont pas lisibles."))?;
            db.read_game(id)
        }
        "playnite" => {
            let db = PlayniteDb::open().ok_or_else(|| tr!("Les succès de ce jeu ne sont pas lisibles."))?;
            let mut list = db.read_game(id.parse().unwrap_or(0));
            if let Some(folder) = PlayniteFolder::locate() {
                list.iter_mut().for_each(|a| folder.load_icon(a));
            }
            list
        }
        _ => return Err(tr!("Jeu introuvable.")),
    };
    list.sort_by(|a, b| {
        b.unlocked
            .cmp(&a.unlocked)
            .then(b.unlocked_at.cmp(&a.unlocked_at))
            .then(b.rarity.unwrap_or(0.0).total_cmp(&a.rarity.unwrap_or(0.0)))
    });
    Ok(list)
}

/* ---------------------------------- During a game ---------------------------------- */

/// Looks for achievements while a game runs:
/// - Steam writes local stats files on this PC;
/// - GOG Galaxy 2.0 writes `galaxy-2.0.db` (GOG + synced providers);
/// - Xbox polls OpenXBL lightly (or falls back to GOG Galaxy);
/// - EA is asked like Xbox, once connected;
/// - RetroAchievements answers for emulated games.
pub struct Watch {
    /// Dropped with the game: the search ends
    _stop: Option<Sender<()>>,
}

struct LiveSnapshot {
    unlocked: Vec<Achievement>,
    total: usize,
}

enum Live {
    Steam(String),
    Gog {
        release_key: Option<String>,
        game_title: String,
        last_fingerprint: Option<(u64, u64)>,
    },
    Xbox {
        account: XboxAccount,
        title_id: Option<String>,
        game_title: String,
    },
    Ea {
        account: EaAccount,
        offer: String,
    },
    Retro(RetroAccount),
}

impl Live {
    fn of(game_id: &str, game_title: &str, accounts: &AchievementAccounts) -> Option<Self> {
        let AchievementAccounts { retro, xbox, ea, .. } = accounts;
        if let Some(appid) = game_id.strip_prefix("steam:") {
            return Some(Self::Steam(appid.to_string()));
        }
        if let Some(product_id) = game_id.strip_prefix("gog:") {
            if GalaxyDb::locate_dir().is_some() {
                return Some(Self::Gog {
                    release_key: Some(format!("gog_{product_id}")),
                    game_title: game_title.to_string(),
                    last_fingerprint: None,
                });
            }
        }
        if game_id.starts_with("xbox:") {
            if xbox.is_complete() {
                return Some(Self::Xbox {
                    account: xbox.clone(),
                    title_id: resolve_cached_xbox_title_id(game_id, game_title),
                    game_title: game_title.to_string(),
                });
            }
            if GalaxyDb::locate_dir().is_some() {
                return Some(Self::Gog {
                    release_key: None,
                    game_title: game_title.to_string(),
                    last_fingerprint: None,
                });
            }
        }
        if game_id.starts_with("ea:") && ea.is_complete() {
            if let Some(offer) = cached_ea_offer(&load_cache(), game_id, game_title) {
                return Some(Self::Ea { account: ea.clone(), offer });
            }
        }
        if game_id.starts_with("emu") && retro.is_complete() {
            return Some(Self::Retro(retro.clone()));
        }
        // Fallback: if GOG Galaxy tracks this non-Steam title locally, watch it too
        if !game_title.trim().is_empty() && GalaxyDb::locate_dir().is_some() {
            if let Some(db) = GalaxyDb::open() {
                if let Some(key) = db.find_release_key_by_title(game_title) {
                    return Some(Self::Gog {
                        release_key: Some(key),
                        game_title: game_title.to_string(),
                        last_fingerprint: None,
                    });
                }
            }
        }
        None
    }

    fn every(&self) -> Duration {
        match self {
            Self::Steam(_) => Duration::from_secs(10),
            Self::Gog { .. } => Duration::from_secs(12),
            Self::Xbox { .. } | Self::Ea { .. } => Duration::from_secs(30),
            Self::Retro(_) => Duration::from_secs(45),
        }
    }

    /// None when it cannot be read for now or nothing changed on disk since last check.
    fn poll(&mut self) -> Option<LiveSnapshot> {
        match self {
            Self::Steam(appid) => {
                let game = SteamFiles::locate()?.read(appid)?;
                let total = game.achievements.len();
                let unlocked = game.achievements.into_iter().filter(|a| a.unlocked).collect();
                Some(LiveSnapshot { unlocked, total })
            }
            Self::Gog {
                release_key,
                game_title,
                last_fingerprint,
            } => {
                let dir = GalaxyDb::locate_dir()?;
                let fp = GalaxyDb::fingerprint(&dir)?;
                if last_fingerprint.is_some_and(|prev| prev == fp) {
                    return None;
                }
                let db = GalaxyDb::open_from_dir(&dir)?;
                let key = match release_key.clone() {
                    Some(k) => k,
                    None => {
                        let found = db.find_release_key_by_title(game_title)?;
                        *release_key = Some(found.clone());
                        found
                    }
                };
                let all = db.read_game(&key);
                *last_fingerprint = Some(fp);
                if all.is_empty() {
                    return None;
                }
                let total = all.len();
                let unlocked = all.into_iter().filter(|a| a.unlocked).collect();
                Some(LiveSnapshot { unlocked, total })
            }
            Self::Xbox {
                account,
                title_id,
                game_title,
            } => {
                let tid = match title_id.clone() {
                    Some(id) => id,
                    None => {
                        let id = find_xbox_title_id(account, game_title)?;
                        *title_id = Some(id.clone());
                        id
                    }
                };
                let (all, total_records, complete) = fetch_xbox_game_detailed(account, &tid).ok()?;
                let total = if complete { all.len() } else { total_records as usize };
                let unlocked = all.into_iter().filter(|a| a.unlocked).collect();
                Some(LiveSnapshot { unlocked, total })
            }
            Self::Ea { account, offer } => {
                let mut all = crate::ea_account::fetch_one(account, offer).ok()?;
                // The notification counts in Gamerscore, which these points are not
                all.iter_mut().for_each(|a| a.points = None);
                let total = all.len();
                let unlocked = all.into_iter().filter(|a| a.unlocked).collect();
                Some(LiveSnapshot { unlocked, total })
            }
            Self::Retro(account) => {
                let list = retro_call(&agent(), account, "GetUserRecentAchievements", "&m=60").ok()?;
                let unlocked: Vec<Achievement> = retro_recent(&list)
                    .into_iter()
                    .map(|u| u.achievement)
                    .collect();
                Some(LiveSnapshot { unlocked, total: 0 })
            }
        }
    }
}

fn cached_ea_offer(cache: &Cache, game_id: &str, game_title: &str) -> Option<String> {
    let wanted = normalize_alnum(game_title);
    let games = &cache.ea.as_ref()?.games;
    games
        .iter()
        .find(|g| g.library_id.as_deref() == Some(game_id))
        .or_else(|| games.iter().find(|g| !wanted.is_empty() && normalize_alnum(&g.title) == wanted))
        .and_then(|g| g.key.strip_prefix("ea:"))
        .map(str::to_string)
}

fn resolve_cached_xbox_title_id(game_id: &str, game_title: &str) -> Option<String> {
    let cache = load_cache();
    let xbox = cache.xbox.as_ref()?;
    let wanted = normalize_alnum(game_title);
    xbox.games
        .iter()
        .find(|g| {
            g.library_id.as_deref() == Some(game_id)
                || (!wanted.is_empty() && normalize_alnum(&g.title) == wanted)
        })
        .and_then(|g| g.key.strip_prefix("xbox:"))
        .map(str::to_string)
}

/// What was not there at the last look. The first look only remembers.
#[derive(Default)]
struct Seen {
    known: Option<HashSet<String>>,
    had_platinum: bool,
}

impl Seen {
    fn new_ones(&mut self, list: Vec<Achievement>, total: usize) -> (Vec<Achievement>, bool) {
        let key = |a: &Achievement| format!("{}|{}", a.title, a.description);
        let unlocked_count = list.len();
        let Some(seen) = self.known.as_mut() else {
            self.known = Some(list.iter().map(key).collect());
            self.had_platinum = total > 0 && unlocked_count >= total;
            return (Vec::new(), false);
        };
        let new: Vec<Achievement> = list.into_iter().filter(|a| seen.insert(key(a))).collect();
        let just_platinum = !new.is_empty() && !self.had_platinum && total > 0 && unlocked_count >= total;
        if just_platinum {
            self.had_platinum = true;
        }
        (new, just_platinum)
    }
}

fn trophy_text(a: &Achievement) -> String {
    let mut parts: Vec<String> = Vec::new();
    match a.rarity.filter(|r| *r > 0.0) {
        Some(r) => {
            parts.push(if r < 10.0 {
                tr!("Succès rare")
            } else {
                tr!("Succès débloqué")
            });
            if let Some(pts) = a.points.filter(|p| *p > 0) {
                parts.push(format!("{pts} G"));
            }
            let percent = crate::lang::decimal(r);
            parts.push(tr!("{percent} % des joueurs l’ont", percent));
        }
        None => {
            parts.push(tr!("Succès débloqué"));
            if let Some(pts) = a.points.filter(|p| *p > 0) {
                parts.push(format!("{pts} G"));
            }
        }
    }
    parts.join(" · ")
}

impl Watch {
    pub fn start(app: &AppHandle, game_id: &str, game_title: &str) -> Self {
        let accounts =
            crate::commands::achievements::achievement_accounts(&app.state::<crate::AppState>()).unwrap_or_default();
        let Some(mut live) = Live::of(game_id, game_title, &accounts) else {
            return Self { _stop: None };
        };
        let (stop, stopped) = channel();
        let app = app.clone();
        let title_owned = game_title.to_string();
        std::thread::spawn(move || {
            let mut seen = Seen::default();
            loop {
                let snap = live.poll();
                if matches!(live, Live::Ea { .. }) {
                    crate::commands::achievements::keep_ea_session(&app.state::<crate::AppState>());
                }
                if let Some(snap) = snap {
                    let (mut new, just_platinum) = seen.new_ones(snap.unlocked, snap.total);
                    if let (Live::Steam(appid), false) = (&live, new.is_empty()) {
                        add_steam_rarity(appid, &mut new);
                    }
                    for a in &new {
                        crate::overlay::notify(
                            &app,
                            crate::overlay::OverlayNotification::new("trophy", &a.title)
                                .body(trophy_text(a))
                                .thumb(a.icon.clone())
                                .duration_ms(7000),
                        );
                    }
                    if just_platinum && !title_owned.trim().is_empty() {
                        crate::overlay::notify(
                            &app,
                            crate::overlay::OverlayNotification::new(
                                "trophy",
                                format!("100 % — {title_owned}"),
                            )
                            .body(tr!("Tous les succès débloqués !"))
                            .duration_ms(8500),
                        );
                    }
                    if !new.is_empty() {
                        let _ = app.emit("vesper://achievement", ());
                    }
                }
                if stopped.recv_timeout(live.every()) != Err(RecvTimeoutError::Timeout) {
                    return;
                }
            }
        });
        Self { _stop: Some(stop) }
    }
}

/* ---------------------------------- Steam ---------------------------------- */

struct SteamFiles {
    stats: PathBuf,
    account: u64,
}

struct SteamGame {
    appid: String,
    name: String,
    /// `icon` is the address of the picture for the current state, the name is the Steam identifier
    achievements: Vec<Achievement>,
}

impl SteamGame {
    fn unlocked(&self) -> u32 {
        self.achievements.iter().filter(|a| a.unlocked).count() as u32
    }

    fn fallback_title(&self) -> String {
        if self.name.is_empty() || self.name.starts_with("ValveTestApp") {
            tr!("Jeu Steam {id}", id = self.appid)
        } else {
            self.name.clone()
        }
    }
}

impl SteamFiles {
    fn locate() -> Option<Self> {
        let root = locate_steam_root()?;
        let users = fs::read_to_string(root.join("config").join("loginusers.vdf")).ok()?;
        let stats = root.join("appcache").join("stats");
        Some(Self {
            account: current_steam_account(&users)?,
            stats: stats.is_dir().then_some(stats)?,
        })
    }

    fn read_all(&self) -> Vec<SteamGame> {
        let Ok(entries) = fs::read_dir(&self.stats) else {
            return Vec::new();
        };
        entries
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().into_string().ok()?;
                let appid = name.strip_prefix("UserGameStatsSchema_")?.strip_suffix(".bin")?;
                self.read(appid)
            })
            .filter(|g| !g.achievements.is_empty())
            .collect()
    }

    fn read(&self, appid: &str) -> Option<SteamGame> {
        if !appid.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let schema = fs::read(self.stats.join(format!("UserGameStatsSchema_{appid}.bin"))).ok()?;
        let progress = fs::read(
            self.stats
                .join(format!("UserGameStats_{}_{appid}.bin", self.account)),
        )
        .unwrap_or_default();
        read_steam_game(appid, &schema, &progress)
    }
}

/// Steam lists the accounts used on this PC; the last one is marked "MostRecent".
pub(crate) fn current_steam_account(loginusers: &str) -> Option<u64> {
    let mut account = None;
    let mut first = None;
    for line in loginusers.lines() {
        let tokens: Vec<&str> = line.split('"').skip(1).step_by(2).collect();
        match tokens[..] {
            [id] => {
                if let Some(n) = id.parse::<u64>().ok().and_then(|n| n.checked_sub(STEAM_ID_BASE)) {
                    account = Some(n);
                    first = first.or(account);
                }
            }
            [key, "1"] if key.eq_ignore_ascii_case("MostRecent") => return account,
            _ => {}
        }
    }
    first
}

fn read_steam_game(appid: &str, schema: &[u8], progress: &[u8]) -> Option<SteamGame> {
    let schema = parse_key_values(schema)?;
    let game = schema.get(appid)?;
    let progress = parse_key_values(progress);
    let mut out = SteamGame {
        appid: appid.to_string(),
        name: game.get("gamename").and_then(Kv::text).unwrap_or_default().to_string(),
        achievements: Vec::new(),
    };
    for (stat_id, stat) in game.get("stats").map(Kv::children).unwrap_or_default() {
        let Some(bits) = stat.get("bits") else { continue };
        let saved = progress.as_ref().and_then(|p| p.get("cache")?.get(stat_id));
        let flags = saved.and_then(|s| s.get("data")?.int()).unwrap_or(0) as u32;
        let times = saved.and_then(|s| s.get("AchievementTimes"));
        for (bit, definition) in bits.children() {
            let Some(index) = bit.parse::<u32>().ok().filter(|b| *b < 32) else {
                continue;
            };
            let unlocked = flags >> index & 1 == 1;
            let display = definition.get("display");
            let field = |name: &str| display.and_then(|d| localized(d.get(name)?)).unwrap_or_default();
            let icon = display
                .and_then(|d| d.get(if unlocked { "icon" } else { "icon_gray" })?.text())
                .filter(|s| !s.is_empty())
                .map(|file| format!("{STEAM_ICONS}/{appid}/{file}"));
            let id = definition.get("name").and_then(Kv::text).unwrap_or_default().to_string();
            let title = field("name");
            out.achievements.push(Achievement {
                api_id: id.clone(),
                title: if title.is_empty() { id.clone() } else { title },
                description: field("desc"),
                icon,
                unlocked,
                unlocked_at: times
                    .and_then(|t| t.get(bit)?.int())
                    .filter(|_| unlocked)
                    .map_or(0, |t| t as u32 as u64),
                hidden: display
                    .and_then(|d| d.get("hidden"))
                    .is_some_and(|h| h.int() == Some(1) || h.text() == Some("1")),
                ..Default::default()
            });
        }
    }
    Some(out)
}

fn localized(value: &Kv) -> Option<String> {
    let steam_lang = crate::official::locale_api_params().0;
    let text = match value {
        Kv::Text(s) => s.as_str(),
        _ => [steam_lang, "english", "french"]
            .iter()
            .find_map(|lang| value.get(lang)?.text().filter(|s| !s.is_empty()))?,
    };
    Some(text.trim().to_string())
}

/// Valve "binary KeyValues", used by the statistics files.
#[derive(Debug, PartialEq)]
enum Kv {
    Node(Vec<(String, Kv)>),
    Text(String),
    Int(i32),
    Other,
}

impl Kv {
    fn children(&self) -> &[(String, Kv)] {
        match self {
            Kv::Node(list) => list,
            _ => &[],
        }
    }

    fn get(&self, key: &str) -> Option<&Kv> {
        self.children()
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v)
    }

    fn text(&self) -> Option<&str> {
        match self {
            Kv::Text(s) => Some(s),
            _ => None,
        }
    }

    fn int(&self) -> Option<i32> {
        match self {
            Kv::Int(n) => Some(*n),
            _ => None,
        }
    }
}

fn parse_key_values(bytes: &[u8]) -> Option<Kv> {
    fn take<'a>(b: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
        let (head, tail) = b.split_at_checked(n)?;
        *b = tail;
        Some(head)
    }
    fn string(b: &mut &[u8]) -> Option<String> {
        let end = b.iter().position(|c| *c == 0)?;
        let s = String::from_utf8_lossy(take(b, end + 1)?);
        Some(s.trim_end_matches('\0').to_string())
    }
    fn node(b: &mut &[u8], depth: u8) -> Option<Kv> {
        let mut list = Vec::new();
        while let Some(kind) = take(b, 1) {
            if kind[0] == 8 {
                break;
            }
            let key = string(b)?;
            let value = match kind[0] {
                0 if depth < 16 => node(b, depth + 1)?,
                1 => Kv::Text(string(b)?),
                2 => Kv::Int(i32::from_le_bytes(take(b, 4)?.try_into().ok()?)),
                3 | 4 | 6 => take(b, 4).map(|_| Kv::Other)?,
                7 | 10 => take(b, 8).map(|_| Kv::Other)?,
                _ => return None,
            };
            list.push((key, value));
        }
        Some(Kv::Node(list))
    }
    let mut rest = bytes;
    node(&mut rest, 0)
}

/// The statistics files often carry a working title: the shop has the real one, with a cover.
fn refresh_steam_names(cache: &mut Cache, games: &[SteamGame]) -> bool {
    let missing: Vec<&str> = games
        .iter()
        .filter(|g| g.unlocked() > 0 && !cache.steam_apps.contains_key(&g.appid))
        .map(|g| g.appid.as_str())
        .collect();
    let agent = agent();
    let mut changed = false;
    let (steam_lang, steam_cc, _, _) = crate::official::locale_api_params();
    for ids in missing.chunks(50) {
        let list: Vec<String> = ids.iter().map(|id| format!(r#"{{"appid":{id}}}"#)).collect();
        let request = format!(
            r#"{{"ids":[{}],"context":{{"language":"{steam_lang}","country_code":"{steam_cc}"}},"data_request":{{"include_assets":true}}}}"#,
            list.join(",")
        );
        let url = format!(
            "https://api.steampowered.com/IStoreBrowseService/GetItems/v1?input_json={}",
            url_encode(&request)
        );
        let Ok(answer) = get_json(&agent, &url) else { break };
        for item in answer["response"]["store_items"].as_array().into_iter().flatten() {
            let (Some(appid), Some(name)) = (item["appid"].as_u64(), item["name"].as_str()) else {
                continue;
            };
            let assets = &item["assets"];
            let poster = assets["asset_url_format"]
                .as_str()
                .zip(assets["library_capsule"].as_str())
                .map(|(format, file)| {
                    format!("{STEAM_ASSETS}/{}", format.replace("${FILENAME}", file))
                });
            let app = SteamApp { name: name.to_string(), poster };
            cache.steam_apps.insert(appid.to_string(), app);
            changed = true;
        }
    }
    changed
}

fn apply_steam_rarity_shares(list: &mut [Achievement], shares: &HashMap<&str, f32>) {
    for achievement in list.iter_mut() {
        if !achievement.api_id.is_empty() {
            achievement.rarity = shares.get(achievement.api_id.as_str()).copied();
        }
    }
}

fn add_steam_rarity(appid: &str, list: &mut [Achievement]) {
    let url = format!(
        "https://api.steampowered.com/ISteamUserStats/GetGlobalAchievementPercentagesForApp/v2/?gameid={appid}"
    );
    let Ok(answer) = get_json(&agent(), &url) else { return };
    let shares: HashMap<&str, f32> = answer["achievementpercentages"]["achievements"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| Some((a["name"].as_str()?, number(&a["percent"])? as f32)))
        .collect();
    apply_steam_rarity_shares(list, &shares);
}

/* ----------------------------- RetroAchievements ----------------------------- */

#[derive(Debug, PartialEq)]
pub(crate) enum FetchError {
    Refused,
    Unreachable,
}

impl FetchError {
    fn retro_message(self) -> String {
        match self {
            FetchError::Refused => tr!("RetroAchievements refuse ce nom ou cette clé."),
            FetchError::Unreachable => tr!("RetroAchievements ne répond pas."),
        }
    }
}

/// The address holds the key: it must never end up in a message.
fn get_json(agent: &ureq::Agent, url: &str) -> Result<Value, FetchError> {
    let mut resp = agent.get(url).call().map_err(|e| match e {
        ureq::Error::StatusCode(401 | 403 | 404 | 422) => FetchError::Refused,
        _ => FetchError::Unreachable,
    })?;
    let body = resp.body_mut().read_to_string().map_err(|_| FetchError::Unreachable)?;
    serde_json::from_str(&body).map_err(|_| FetchError::Unreachable)
}

fn retro_call(
    agent: &ureq::Agent,
    account: &RetroAccount,
    method: &str,
    params: &str,
) -> Result<Value, FetchError> {
    let url = format!(
        "{RA_API}/API_{method}.php?u={}&y={}{params}",
        url_encode(&account.user),
        url_encode(&account.api_key)
    );
    get_json(agent, &url)
}

/// Asks for the profile with this name and key. Returns the name as the site writes it.
pub fn check_retro_account(account: &RetroAccount) -> Result<String, String> {
    let profile = retro_call(&agent(), account, "GetUserProfile", "")
        .map_err(FetchError::retro_message)?;
    profile["User"]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| FetchError::Refused.retro_message())
}

fn fetch_retro(account: &RetroAccount) -> Result<RetroData, String> {
    let agent = agent();
    let call = |method: &str, params: &str| {
        retro_call(&agent, account, method, params).map_err(FetchError::retro_message)
    };
    let profile = call("GetUserProfile", "")?;
    let mut games = Vec::new();
    loop {
        let page = call(
            "GetUserCompletionProgress",
            &format!("&c=500&o={}", games.len()),
        )?;
        let found = retro_games(&page);
        let total = number(&page["Total"]).unwrap_or(0.0) as usize;
        let done = found.is_empty();
        games.extend(found);
        if done || games.len() >= total || games.len() >= 5000 {
            break;
        }
    }
    // One year back
    let recent = retro_recent(&call("GetUserRecentAchievements", "&m=525600")?);
    Ok(RetroData {
        user: account.user.clone(),
        points: (number(&profile["TotalPoints"]).unwrap_or(0.0)
            + number(&profile["TotalSoftcorePoints"]).unwrap_or(0.0)) as u64,
        games,
        recent,
        fetched_at: now(),
    })
}

fn retro_games(page: &Value) -> Vec<GameProgress> {
    page["Results"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|g| {
            Some(GameProgress {
                key: format!("retro:{}", g["GameID"].as_u64()?),
                title: g["Title"].as_str()?.to_string(),
                source: g["ConsoleName"].as_str().unwrap_or("RetroAchievements").to_string(),
                total: number(&g["MaxPossible"]).unwrap_or(0.0) as u32,
                unlocked: number(&g["NumAwarded"]).unwrap_or(0.0) as u32,
                percent: None,
                last_unlock: g["MostRecentAwardedDate"].as_str().map_or(0, parse_date),
                image: g["ImageIcon"].as_str().map(|p| format!("{RA_MEDIA}{p}")),
                library_id: None,
            })
        })
        .collect()
}

fn retro_recent(list: &Value) -> Vec<RecentUnlock> {
    let mut out: Vec<RecentUnlock> = list
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| {
            Some(RecentUnlock {
                game_key: format!("retro:{}", a["GameID"].as_u64()?),
                game_title: a["GameTitle"].as_str()?.to_string(),
                achievement: Achievement {
                    title: a["Title"].as_str()?.to_string(),
                    description: a["Description"].as_str().unwrap_or_default().to_string(),
                    icon: a["BadgeURL"].as_str().map(|p| format!("{RA_MEDIA}{p}")),
                    unlocked: true,
                    unlocked_at: a["Date"].as_str().map_or(0, parse_date),
                    points: number(&a["Points"]).map(|p| p as u32),
                    ..Default::default()
                },
            })
        })
        .collect();
    out.sort_by_key(|u| std::cmp::Reverse(u.achievement.unlocked_at));
    // The same achievement counts once in normal mode and once in hardcore mode
    let mut seen = std::collections::HashSet::new();
    out.retain(|u| seen.insert((u.game_key.clone(), u.achievement.title.clone())));
    out.truncate(RECENT_COUNT);
    out
}

fn fetch_retro_game(account: &RetroAccount, id: &str) -> Result<Vec<Achievement>, String> {
    if !account.is_complete() {
        return Err(tr!("Connectez RetroAchievements dans votre profil."));
    }
    let game = retro_call(
        &agent(),
        account,
        "GetGameInfoAndUserProgress",
        &format!("&g={}", url_encode(id)),
    )
    .map_err(FetchError::retro_message)?;
    Ok(retro_game_achievements(&game))
}

fn retro_game_achievements(game: &Value) -> Vec<Achievement> {
    let players = number(&game["NumDistinctPlayers"]).unwrap_or(0.0);
    // An empty list comes as [] instead of {}
    game["Achievements"]
        .as_object()
        .into_iter()
        .flat_map(|o| o.values())
        .filter_map(|a| {
            let date = a["DateEarned"].as_str().or(a["DateEarnedHardcore"].as_str());
            let badge = a["BadgeName"].as_str().unwrap_or_default();
            let lock = if date.is_some() { "" } else { "_lock" };
            Some(Achievement {
                api_id: String::new(),
                title: a["Title"].as_str()?.to_string(),
                description: a["Description"].as_str().unwrap_or_default().to_string(),
                icon: (!badge.is_empty()).then(|| format!("{RA_MEDIA}/Badge/{badge}{lock}.png")),
                unlocked: date.is_some(),
                unlocked_at: date.map_or(0, parse_date),
                rarity: number(&a["NumAwarded"])
                    .filter(|_| players > 0.0)
                    .map(|n| (n * 100.0 / players).min(100.0) as f32),
                points: number(&a["Points"]).map(|p| p as u32),
                hidden: false,
            })
        })
        .collect()
}

/// These sites send numbers as numbers or as text.
pub(crate) fn number(value: &Value) -> Option<f64> {
    value.as_f64().or_else(|| value.as_str()?.trim().parse().ok())
}

/// "2023-12-27 16:04:50" or "2023-12-27T16:04:50…", in UTC.
pub(crate) fn parse_date(text: &str) -> u64 {
    let parts: Vec<i64> = text
        .get(..19)
        .unwrap_or_default()
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|p| p.parse().ok())
        .collect();
    let [y, m, d, h, min, s] = parts[..] else { return 0 };
    if !(1..=12).contains(&m) || !(1970..=9999).contains(&y) {
        return 0;
    }
    // Days since 1970, with years starting in March so that the leap day comes last
    let y = if m <= 2 { y - 1 } else { y };
    let day_of_year = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    let days = y * 365 + y / 4 - y / 100 + y / 400 + day_of_year - 719_468;
    (days * 86_400 + h * 3_600 + min * 60 + s).max(0) as u64
}

/* ---------------------------------- Playnite ---------------------------------- */

struct PlayniteFolder(PathBuf);

impl PlayniteFolder {
    fn locate() -> Option<Self> {
        let dir = PathBuf::from(env::var_os("APPDATA")?).join(PLAYNITE_DATA);
        dir.join("achievement_cache.db").is_file().then_some(Self(dir))
    }

    /// Pictures are kept as files next to the database, under a relative path.
    fn load_icon(&self, achievement: &mut Achievement) {
        let Some(path) = achievement.icon.as_deref().filter(|p| p.starts_with("icon_cache")) else {
            return;
        };
        let safe = !path.contains("..");
        achievement.icon = safe
            .then(|| image_file_to_data_url(&self.0.join(path)))
            .flatten();
    }
}

/// A copy of the database, so that Playnite can keep writing in its own.
struct PlayniteDb {
    db: Option<Connection>,
    copy: PathBuf,
}

impl Drop for PlayniteDb {
    fn drop(&mut self) {
        self.db = None;
        let _ = fs::remove_dir_all(&self.copy);
    }
}

impl PlayniteDb {
    fn open() -> Option<Self> {
        static COUNTER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let folder = PlayniteFolder::locate()?;
        let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let copy = env::temp_dir().join(format!("vesper-playnite-{}-{n}", std::process::id()));
        Self::copy_from(&folder.0, copy)
    }

    fn copy_from(folder: &Path, copy: PathBuf) -> Option<Self> {
        fs::create_dir_all(&copy).ok()?;
        let mut out = Self { db: None, copy };
        let name = "achievement_cache.db";
        fs::copy(folder.join(name), out.copy.join(name)).ok()?;
        // Latest changes, when Playnite has not merged them yet
        let wal = format!("{name}-wal");
        let _ = fs::copy(folder.join(&wal), out.copy.join(&wal));
        out.db = Some(
            Connection::open_with_flags(out.copy.join(name), OpenFlags::SQLITE_OPEN_READ_WRITE).ok()?,
        );
        Some(out)
    }

    /// Skips the Steam games already read from the files of Steam.
    fn read_all(&self, known: &[GameProgress]) -> (Vec<GameProgress>, Vec<RecentUnlock>) {
        let mut games = Vec::new();
        let mut recent = Vec::new();
        for (id, provider, provider_id, title) in self.list_games().unwrap_or_default() {
            let steam_key = format!("steam:{provider_id}");
            let is_retro = provider.eq_ignore_ascii_case("RetroAchievements");
            let is_steam = provider.eq_ignore_ascii_case("Steam");
            if is_retro
                || (is_steam && known.iter().any(|g| g.key == steam_key))
                || known.iter().any(|g| {
                    normalize_alnum(&g.title) == normalize_alnum(&title)
                        && !title.trim().is_empty()
                })
            {
                continue;
            }
            let list = self.read_game(id);
            let unlocked = list.iter().filter(|a| a.unlocked).count() as u32;
            if unlocked == 0 {
                continue;
            }
            let key = format!("playnite:{id}");
            games.push(GameProgress {
                key: key.clone(),
                title: title.clone(),
                source: provider,
                total: list.len() as u32,
                unlocked,
                percent: None,
                last_unlock: last_unlock(&list),
                image: None,
                library_id: None,
            });
            recent.extend(list.into_iter().filter(|a| a.unlocked_at > 0).map(|a| RecentUnlock {
                game_key: key.clone(),
                game_title: title.clone(),
                achievement: a,
            }));
        }
        (games, recent)
    }

    fn list_games(&self) -> rusqlite::Result<Vec<(i64, String, i64, String)>> {
        let Some(db) = &self.db else { return Ok(Vec::new()) };
        let mut query = db.prepare(
            "SELECT g.Id, g.ProviderKey, COALESCE(g.ProviderGameId, 0), TRIM(g.GameName, char(10, 13, 32))
             FROM Games g
             JOIN UserGameProgress p ON p.GameId = g.Id
             JOIN Users u ON u.Id = p.UserId
             WHERE u.IsCurrentUser = 1 AND g.GameName IS NOT NULL",
        )?;
        let rows = query.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
        rows.collect()
    }

    /// Icons are left as relative paths, see `PlayniteFolder::load_icon`.
    fn read_game(&self, id: i64) -> Vec<Achievement> {
        let read = || -> rusqlite::Result<Vec<Achievement>> {
            let Some(db) = &self.db else { return Ok(Vec::new()) };
            let mut query = db.prepare(
                "SELECT COALESCE(d.DisplayName, d.ApiName), COALESCE(d.Description, ''), d.UnlockedIconPath,
                        COALESCE(a.Unlocked, 0), COALESCE(a.UnlockTimeUtc, ''), d.GlobalPercentUnlocked, d.Points, d.Hidden
                 FROM AchievementDefinitions d
                 JOIN UserGameProgress p ON p.GameId = d.GameId
                 JOIN Users u ON u.Id = p.UserId
                 LEFT JOIN UserAchievements a
                   ON a.UserGameProgressId = p.Id AND a.AchievementDefinitionId = d.Id
                 WHERE d.GameId = ?1 AND u.IsCurrentUser = 1",
            )?;
            let rows = query.query_map([id], |r| {
                let unlocked = r.get::<_, i64>(3)? != 0;
                Ok(Achievement {
                    api_id: String::new(),
                    title: r.get(0)?,
                    description: r.get(1)?,
                    icon: r.get(2)?,
                    unlocked,
                    unlocked_at: if unlocked { parse_date(&r.get::<_, String>(4)?) } else { 0 },
                    rarity: r.get::<_, Option<f64>>(5)?.map(|p| p as f32),
                    points: r.get::<_, Option<i64>>(6)?.map(|p| p.max(0) as u32),
                    hidden: r.get::<_, i64>(7)? != 0,
                })
            })?;
            rows.collect()
        };
        read().unwrap_or_default()
    }
}

/* ----------------------------- GOG Galaxy 2.0 ----------------------------- */

struct GalaxyDb {
    db: Option<Connection>,
    copy: PathBuf,
}

impl Drop for GalaxyDb {
    fn drop(&mut self) {
        self.db = None;
        let _ = fs::remove_dir_all(&self.copy);
    }
}

impl GalaxyDb {
    fn locate_dir() -> Option<PathBuf> {
        let dir = PathBuf::from(env::var_os("ProgramData")?).join(GALAXY_STORAGE);
        dir.join("galaxy-2.0.db").is_file().then_some(dir)
    }

    fn fingerprint(dir: &Path) -> Option<(u64, u64)> {
        let meta = |name: &str| -> (u64, u64) {
            let Ok(m) = fs::metadata(dir.join(name)) else {
                return (0, 0);
            };
            let secs = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_millis() as u64);
            (secs, m.len())
        };
        let (t1, s1) = meta("galaxy-2.0.db");
        if s1 == 0 {
            return None;
        }
        let (t2, s2) = meta("galaxy-2.0.db-wal");
        Some((t1.wrapping_add(t2), s1.wrapping_add(s2)))
    }

    fn open_from_dir(dir: &Path) -> Option<Self> {
        static COUNTER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let copy = env::temp_dir().join(format!("vesper-galaxy-{}-{n}", std::process::id()));
        Self::copy_from(dir, copy)
    }

    fn open() -> Option<Self> {
        let dir = Self::locate_dir()?;
        Self::open_from_dir(&dir)
    }

    fn find_release_key_by_title(&self, title: &str) -> Option<String> {
        let wanted = normalize_alnum(title);
        if wanted.is_empty() {
            return None;
        }
        let (titles, _) = self.load_titles_and_images();
        // Prefer gog_ or xboxone_ release keys when matching a title
        let mut fallback = None;
        for (key, t) in titles {
            if normalize_alnum(&t) != wanted {
                continue;
            }
            let low = key.to_ascii_lowercase();
            if low.starts_with("gog_") || low.starts_with("xbox") {
                return Some(key);
            }
            if fallback.is_none() && !low.starts_with("steam_") {
                fallback = Some(key);
            }
        }
        fallback
    }

    fn copy_from(folder: &Path, copy: PathBuf) -> Option<Self> {
        fs::create_dir_all(&copy).ok()?;
        let mut out = Self { db: None, copy };
        let name = "galaxy-2.0.db";
        fs::copy(folder.join(name), out.copy.join(name)).ok()?;
        for suffix in ["-wal", "-shm"] {
            let side = format!("{name}{suffix}");
            let _ = fs::copy(folder.join(&side), out.copy.join(&side));
        }
        out.db = Some(
            Connection::open_with_flags(out.copy.join(name), OpenFlags::SQLITE_OPEN_READ_WRITE).ok()?,
        );
        Some(out)
    }

    fn language_priority(&self) -> (Vec<i64>, Vec<i64>, Vec<i64>) {
        let Some(db) = &self.db else {
            return (Vec::new(), Vec::new(), Vec::new());
        };
        let active = crate::official::current_language();
        let mut primary = Vec::new();
        let mut en = Vec::new();
        let mut fr = Vec::new();
        if let Ok(mut stmt) = db.prepare("SELECT id, code FROM Languages") {
            if let Ok(rows) = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))) {
                for (id, code) in rows.flatten() {
                    let low = code.to_ascii_lowercase();
                    if low.starts_with(active) {
                        primary.push(id);
                    } else if low.starts_with("en") {
                        en.push(id);
                    } else if low.starts_with("fr") {
                        fr.push(id);
                    }
                }
            }
        }
        (primary, en, fr)
    }

    fn load_titles_and_images(&self) -> (HashMap<String, String>, HashMap<String, String>) {
        let mut titles: HashMap<String, String> = HashMap::new();
        let mut images: HashMap<String, String> = HashMap::new();
        let Some(db) = &self.db else {
            return (titles, images);
        };
        let Ok(mut stmt) = db.prepare(
            "SELECT gp.releaseKey, gpt.type, gp.value
             FROM GamePieces gp
             JOIN GamePieceTypes gpt ON gpt.id = gp.gamePieceTypeId
             WHERE gpt.type IN ('title', 'originalTitle', 'originalImages')",
        ) else {
            return (titles, images);
        };
        let Ok(rows) = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        }) else {
            return (titles, images);
        };
        for (release_key, kind, raw_json) in rows.flatten() {
            let Ok(v) = serde_json::from_str::<Value>(&raw_json) else {
                continue;
            };
            match kind.as_str() {
                "title" => {
                    if let Some(t) = v["title"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
                        titles.insert(release_key, t.to_string());
                    }
                }
                "originalTitle" => {
                    if let std::collections::hash_map::Entry::Vacant(e) = titles.entry(release_key) {
                        if let Some(t) = v["title"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
                            e.insert(t.to_string());
                        }
                    }
                }
                "originalImages" => {
                    let img = v["verticalCover"]
                        .as_str()
                        .or_else(|| v["squareIcon"].as_str())
                        .map(str::trim)
                        .filter(|s| s.starts_with("http"));
                    if let Some(url) = img {
                        images.entry(release_key).or_insert_with(|| url.to_string());
                    }
                }
                _ => {}
            }
        }
        (titles, images)
    }

    fn active_user_id(&self) -> Option<i64> {
        let db = self.db.as_ref()?;
        db.query_row(
            "SELECT userId FROM UserRecentClientLanguages ORDER BY lastUsed DESC LIMIT 1",
            [],
            |r| r.get::<_, i64>(0),
        )
        .ok()
        .or_else(|| {
            db.query_row(
                "SELECT userId FROM UserAchievements ORDER BY unlockTime DESC LIMIT 1",
                [],
                |r| r.get::<_, i64>(0),
            )
            .ok()
        })
    }

    fn read_all(
        &self,
        known: &[GameProgress],
        library: &[DetectedGame],
    ) -> (Vec<GameProgress>, Vec<RecentUnlock>) {
        let Some(db) = &self.db else {
            return (Vec::new(), Vec::new());
        };
        let user_id = self.active_user_id();
        let (titles, images) = self.load_titles_and_images();
        let mut games = Vec::new();
        let mut included_keys: HashMap<String, (String, String)> = HashMap::new();

        // Count from Achievements LEFT JOIN UserAchievements so unlocked-only plugins
        // (or multi-user Galaxy DBs) never report unlocked == total falsely.
        let Ok(mut stmt) = db.prepare(
            "SELECT a.gameReleaseKey,
                    COUNT(DISTINCT a.apikey),
                    COUNT(DISTINCT CASE WHEN ua.isUnlocked = 1 THEN ua.apikey END),
                    COALESCE(MAX(CASE WHEN ua.isUnlocked = 1 THEN ua.unlockTime ELSE '' END), '')
             FROM Achievements a
             LEFT JOIN UserAchievements ua
               ON ua.gameReleaseKey = a.gameReleaseKey
              AND ua.apikey = a.apikey
              AND (?1 IS NULL OR ua.userId = ?1)
             GROUP BY a.gameReleaseKey",
        ) else {
            return (Vec::new(), Vec::new());
        };
        let Ok(rows) = stmt.query_map([user_id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, String>(3)?,
            ))
        }) else {
            return (Vec::new(), Vec::new());
        };

        for (release_key, total, unlocked, last_str) in rows.flatten() {
            if total <= 0 {
                continue;
            }
            let (provider, ext_id) = release_key
                .split_once('_')
                .unwrap_or((release_key.as_str(), ""));
            if provider.eq_ignore_ascii_case("steam") {
                let steam_key = format!("steam:{ext_id}");
                if known.iter().any(|g| g.key == steam_key) {
                    continue;
                }
            }
            if provider.eq_ignore_ascii_case("xboxone") || provider.eq_ignore_ascii_case("xbox") {
                let xbox_key = format!("xbox:{ext_id}");
                if known.iter().any(|g| g.key == xbox_key) {
                    continue;
                }
            }
            let source = galaxy_provider_label(provider);
            let title = titles
                .get(&release_key)
                .cloned()
                .unwrap_or_else(|| format!("{source} {ext_id}"));
            let norm_title = normalize_alnum(&title);

            // Skip duplicates already fetched from native Xbox / Epic / Steam
            if !norm_title.is_empty()
                && known.iter().any(|g| {
                    g.source.eq_ignore_ascii_case(&source) && normalize_alnum(&g.title) == norm_title
                })
            {
                continue;
            }

            let installed = if provider.eq_ignore_ascii_case("gog") {
                let gog_id = format!("gog:{ext_id}");
                library.iter().find(|g| g.id == gog_id)
            } else if !norm_title.is_empty() {
                match store_for_source(&source) {
                    Some(store) => library
                        .iter()
                        .find(|g| g.store_id == store && normalize_alnum(&g.title) == norm_title),
                    None => library
                        .iter()
                        .find(|g| g.store_id != "steam" && normalize_alnum(&g.title) == norm_title),
                }
            } else {
                None
            };

            if unlocked <= 0 && installed.is_none() {
                continue;
            }

            let key = format!("galaxy:{release_key}");
            included_keys.insert(release_key.clone(), (key.clone(), title.clone()));
            games.push(GameProgress {
                key,
                title,
                source,
                total: total as u32,
                unlocked: unlocked.max(0) as u32,
                percent: None,
                last_unlock: parse_date(&last_str),
                image: images.get(&release_key).cloned(),
                library_id: installed.map(|g| g.id.clone()),
            });
        }

        let recent = self.read_recent(&included_keys, user_id);
        (games, recent)
    }

    fn read_recent(
        &self,
        included: &HashMap<String, (String, String)>,
        user_id: Option<i64>,
    ) -> Vec<RecentUnlock> {
        let Some(db) = &self.db else {
            return Vec::new();
        };
        let (primary_ids, en_ids, fr_ids) = self.language_priority();
        let Ok(mut stmt) = db.prepare(
            "SELECT ua.gameReleaseKey, ua.apikey, COALESCE(ua.unlockTime, ''),
                    a.imageUnlockedUrl, a.rarity, a.isVisible
             FROM UserAchievements ua
             LEFT JOIN Achievements a
               ON a.gameReleaseKey = ua.gameReleaseKey AND a.apikey = ua.apikey
             WHERE ua.isUnlocked = 1 AND ua.unlockTime IS NOT NULL AND ua.unlockTime != ''
               AND (?1 IS NULL OR ua.userId = ?1)
             ORDER BY ua.unlockTime DESC
             LIMIT 120",
        ) else {
            return Vec::new();
        };
        let Ok(rows) = stmt.query_map([user_id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, Option<String>>(3)?,
                r.get::<_, Option<f64>>(4)?,
                r.get::<_, Option<i64>>(5)?,
            ))
        }) else {
            return Vec::new();
        };

        let mut out = Vec::new();
        for (release_key, apikey, unlock_time, icon, rarity, is_visible) in rows.flatten() {
            let Some((game_key, game_title)) = included.get(&release_key) else {
                continue;
            };
            let unlocked_at = parse_date(&unlock_time);
            if unlocked_at == 0 {
                continue;
            }
            let (title, description) =
                self.localized_text(&release_key, &apikey, &primary_ids, &en_ids, &fr_ids);
            out.push(RecentUnlock {
                game_key: game_key.clone(),
                game_title: game_title.clone(),
                achievement: Achievement {
                    api_id: apikey.clone(),
                    title: if title.is_empty() { apikey } else { title },
                    description,
                    icon: icon.filter(|s| s.starts_with("http")),
                    unlocked: true,
                    unlocked_at,
                    rarity: rarity.map(|r| r as f32),
                    points: None,
                    hidden: is_visible == Some(0),
                },
            });
            if out.len() >= RECENT_COUNT {
                break;
            }
        }
        out
    }

    fn localized_text(
        &self,
        release_key: &str,
        apikey: &str,
        primary_ids: &[i64],
        en_ids: &[i64],
        fr_ids: &[i64],
    ) -> (String, String) {
        let Some(db) = &self.db else {
            return (String::new(), String::new());
        };
        let Ok(mut stmt) = db.prepare(
            "SELECT languageId, COALESCE(name, ''), COALESCE(description, '')
             FROM LocalizedAchievements
             WHERE gameReleaseKey = ?1 AND apikey = ?2",
        ) else {
            return (String::new(), String::new());
        };
        let Ok(rows) = stmt.query_map([release_key, apikey], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        }) else {
            return (String::new(), String::new());
        };
        let mut best: Option<(u8, String, String)> = None;
        for (lang_id, name, desc) in rows.flatten() {
            let name = name.trim().to_string();
            let desc = desc.trim().to_string();
            if name.is_empty() && desc.is_empty() {
                continue;
            }
            let rank = if primary_ids.contains(&lang_id) {
                0
            } else if en_ids.contains(&lang_id) {
                1
            } else if fr_ids.contains(&lang_id) {
                2
            } else {
                3
            };
            if best.as_ref().is_none_or(|(r, _, _)| rank < *r) {
                best = Some((rank, name, desc));
                if rank == 0 {
                    break;
                }
            }
        }
        best.map(|(_, n, d)| (n, d)).unwrap_or_default()
    }

    fn read_game(&self, release_key: &str) -> Vec<Achievement> {
        let Some(db) = &self.db else {
            return Vec::new();
        };
        let (primary_ids, en_ids, fr_ids) = self.language_priority();

        // Bulk-load localized strings for this game to avoid N+1 queries
        let mut texts: HashMap<String, (u8, String, String)> = HashMap::new();
        if let Ok(mut stmt) = db.prepare(
            "SELECT apikey, languageId, COALESCE(name, ''), COALESCE(description, '')
             FROM LocalizedAchievements
             WHERE gameReleaseKey = ?1",
        ) {
            if let Ok(rows) = stmt.query_map([release_key], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                ))
            }) {
                for (apikey, lang_id, name, desc) in rows.flatten() {
                    let name = name.trim().to_string();
                    let desc = desc.trim().to_string();
                    if name.is_empty() && desc.is_empty() {
                        continue;
                    }
                    let rank = if primary_ids.contains(&lang_id) {
                        0
                    } else if en_ids.contains(&lang_id) {
                        1
                    } else if fr_ids.contains(&lang_id) {
                        2
                    } else {
                        3
                    };
                    if texts.get(&apikey).is_none_or(|(r, _, _)| rank < *r) {
                        texts.insert(apikey, (rank, name, desc));
                    }
                }
            }
        }

        let user_id = self.active_user_id();
        let Ok(mut stmt) = db.prepare(
            "SELECT a.apikey, COALESCE(ua.isUnlocked, 0), COALESCE(ua.unlockTime, ''),
                    a.imageUnlockedUrl, a.imageLockedUrl, a.rarity, a.isVisible
             FROM Achievements a
             LEFT JOIN UserAchievements ua
               ON ua.gameReleaseKey = a.gameReleaseKey
              AND ua.apikey = a.apikey
              AND (?2 IS NULL OR ua.userId = ?2)
             WHERE a.gameReleaseKey = ?1",
        ) else {
            return Vec::new();
        };
        let Ok(rows) = stmt.query_map(rusqlite::params![release_key, user_id], |r| {
            let unlocked = r.get::<_, i64>(1)? != 0;
            let apikey: String = r.get(0)?;
            let unlock_time: String = r.get(2)?;
            let img_on: Option<String> = r.get(3)?;
            let img_off: Option<String> = r.get(4)?;
            let rarity = r.get::<_, Option<f64>>(5)?.map(|p| p as f32);
            let is_visible: Option<i64> = r.get(6)?;
            let icon = if unlocked { img_on } else { img_off.or(img_on) }
                .filter(|s| s.starts_with("http"));
            let (title, description) = texts
                .get(&apikey)
                .map(|(_, n, d)| (n.clone(), d.clone()))
                .unwrap_or_default();
            Ok(Achievement {
                api_id: apikey.clone(),
                title: if title.is_empty() { apikey } else { title },
                description,
                icon,
                unlocked,
                unlocked_at: if unlocked { parse_date(&unlock_time) } else { 0 },
                rarity,
                points: None,
                hidden: is_visible == Some(0),
            })
        }) else {
            return Vec::new();
        };
        rows.flatten().collect()
    }
}

fn galaxy_provider_label(provider: &str) -> String {
    match provider.to_ascii_lowercase().as_str() {
        "gog" => "GOG".to_string(),
        "xboxone" | "xbox" => "Xbox".to_string(),
        "epic" => "Epic Games".to_string(),
        "origin" | "ea" => "EA".to_string(),
        "uplay" | "ubisoft" => "Ubisoft".to_string(),
        "psn" => "PlayStation".to_string(),
        "steam" => "Steam".to_string(),
        other => other.to_string(),
    }
}

/* ----------------------------- Xbox (OpenXBL) ----------------------------- */

fn xbl_get_json(agent: &ureq::Agent, api_key: &str, path: &str) -> Result<Value, FetchError> {
    let url = format!("{XBL_API}{path}");
    let (_, _, _, ms_lang) = crate::official::locale_api_params();
    let mut resp = agent
        .get(&url)
        .header("X-Authorization", api_key)
        .header("Accept", "application/json")
        .header("Accept-Language", ms_lang)
        .call()
        .map_err(|e| match e {
            ureq::Error::StatusCode(401 | 403 | 404 | 422) => FetchError::Refused,
            _ => FetchError::Unreachable,
        })?;
    let body = resp.body_mut().read_to_string().map_err(|_| FetchError::Unreachable)?;
    serde_json::from_str(&body)
        .map_err(|_| FetchError::Unreachable)
        .and_then(open_xbl_envelope)
}

/// OpenXBL puts Xbox's own answer in an envelope: `{"content": …, "code": 200}`.
/// `code` is Xbox's status: it can be an error while OpenXBL itself answers 200.
fn open_xbl_envelope(mut json: Value) -> Result<Value, FetchError> {
    let Some(content) = json.get_mut("content").map(Value::take) else {
        return Ok(json);
    };
    match json["code"].as_u64().unwrap_or(200) {
        401 | 403 => Err(FetchError::Refused),
        400.. => Err(FetchError::Unreachable),
        _ => Ok(content),
    }
}

fn xbl_error_message(err: FetchError) -> String {
    match err {
        FetchError::Refused => tr!("OpenXBL refuse cette clé API Xbox."),
        FetchError::Unreachable => tr!("OpenXBL (Xbox) ne répond pas."),
    }
}

/// Validates an OpenXBL API key and returns the player's Gamertag.
pub fn check_xbox_account(account: &XboxAccount) -> Result<String, String> {
    let key = account.api_key.trim();
    if key.is_empty() {
        return Ok(String::new());
    }
    let json = xbl_get_json(&agent(), key, "/account").map_err(xbl_error_message)?;
    // The key was accepted: do not blame it for an answer Vesper cannot read.
    parse_xbox_gamertag(&json)
        .ok_or_else(|| tr!("OpenXBL accepte cette clé, mais Vesper n’a pas trouvé le compte Xbox."))
}

fn parse_xbox_gamertag(json: &Value) -> Option<String> {
    let settings = json["profileUsers"][0]["settings"].as_array()?;
    for id in ["ModernGamertag", "Gamertag", "GameDisplayName"] {
        if let Some(val) = settings
            .iter()
            .find(|s| s["id"].as_str() == Some(id))
            .and_then(|s| s["value"].as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return Some(val.to_string());
        }
    }
    None
}

struct ParsedXboxTitle {
    title_id: String,
    game: GameProgress,
    total_gamerscore: u64,
    has_achievements: bool,
}

fn find_xbox_title_id(account: &XboxAccount, game_title: &str) -> Option<String> {
    let wanted = normalize_alnum(game_title);
    if wanted.is_empty() {
        return None;
    }
    let list = xbl_get_json(&agent(), account.api_key.trim(), "/achievements").ok()?;
    let (titles, _) = parse_xbox_titles_detailed(&list);
    titles
        .into_iter()
        .find(|t| normalize_alnum(&t.game.title) == wanted)
        .map(|t| t.title_id)
}

fn apply_cached_xbox_stats(
    titles: &mut [ParsedXboxTitle],
    stats: &BTreeMap<String, XboxTitleStats>,
) {
    for entry in titles.iter_mut() {
        if entry.game.total > 0 {
            continue;
        }
        let Some(cached) = stats.get(&entry.title_id) else {
            continue;
        };
        let gs_matches = entry.total_gamerscore == 0
            || cached.total_gamerscore == 0
            || cached.total_gamerscore == entry.total_gamerscore;
        if cached.total > 0
            && cached.total >= entry.game.unlocked
            && cached.unlocked == entry.game.unlocked
            && gs_matches
        {
            entry.game.total = cached.total;
            entry.game.percent = Some(
                ((entry.game.unlocked as u64 * 100) / cached.total as u64).min(100) as u8,
            );
            if cached.last_unlock > 0 {
                entry.game.last_unlock = cached.last_unlock;
            }
        }
    }
}

fn fetch_xbox(
    account: &XboxAccount,
    library: &[DetectedGame],
    mut title_stats: BTreeMap<String, XboxTitleStats>,
) -> Result<XboxData, String> {
    let agent = agent();
    let key = account.api_key.trim();
    let gamertag = xbl_get_json(&agent, key, "/account")
        .ok()
        .and_then(|v| parse_xbox_gamertag(&v))
        .unwrap_or_default();
    let list = xbl_get_json(&agent, key, "/achievements").map_err(xbl_error_message)?;
    let (mut titles, gamerscore) = parse_xbox_titles_detailed(&list);

    let installed_xbox: HashSet<String> = library
        .iter()
        .filter(|g| g.store_id == "xbox")
        .map(|g| normalize_alnum(&g.title))
        .filter(|s| !s.is_empty())
        .collect();

    titles.retain(|t| {
        t.has_achievements
            && (t.game.unlocked > 0 || installed_xbox.contains(&normalize_alnum(&t.game.title)))
    });

    apply_cached_xbox_stats(&mut titles, &title_stats);

    // Xbox One / Series / PC titles return totalAchievements = 0 from TitleHub.
    // Hydrate exact totals for installed and most recent games within a small per-refresh budget.
    let mut need_hydrate: Vec<usize> = titles
        .iter()
        .enumerate()
        .filter(|(_, t)| t.game.total == 0)
        .map(|(idx, _)| idx)
        .collect();
    need_hydrate.sort_by(|&a, &b| {
        let ta = &titles[a];
        let tb = &titles[b];
        let inst_a = installed_xbox.contains(&normalize_alnum(&ta.game.title));
        let inst_b = installed_xbox.contains(&normalize_alnum(&tb.game.title));
        let full_a = ta.game.percent == Some(100);
        let full_b = tb.game.percent == Some(100);
        inst_b
            .cmp(&inst_a)
            .then(full_b.cmp(&full_a))
            .then(tb.game.last_unlock.cmp(&ta.game.last_unlock))
    });

    for idx in need_hydrate.into_iter().take(XBOX_HYDRATE_BUDGET) {
        let title_id = titles[idx].title_id.clone();
        match fetch_xbox_title_pages(&agent, key, &title_id) {
            Ok((ach_list, total_records, complete)) => {
                let exact_total = if complete {
                    ach_list.len() as u32
                } else {
                    total_records
                };
                let exact_unlocked = if complete {
                    ach_list.iter().filter(|a| a.unlocked).count() as u32
                } else {
                    titles[idx].game.unlocked
                };
                if exact_total > 0 && exact_total >= exact_unlocked {
                    let exact_last = last_unlock(&ach_list);
                    titles[idx].game.total = exact_total;
                    if complete {
                        titles[idx].game.unlocked = exact_unlocked;
                    }
                    if exact_last > 0 {
                        titles[idx].game.last_unlock = exact_last;
                    }
                    titles[idx].game.percent = Some(
                        ((titles[idx].game.unlocked as u64 * 100) / exact_total as u64).min(100)
                            as u8,
                    );
                    title_stats.insert(
                        title_id,
                        XboxTitleStats {
                            total: exact_total,
                            unlocked: titles[idx].game.unlocked,
                            last_unlock: exact_last,
                            total_gamerscore: titles[idx].total_gamerscore,
                        },
                    );
                }
            }
            Err(FetchError::Unreachable) => break,
            Err(FetchError::Refused) => continue,
        }
    }

    let games = titles.into_iter().map(|t| t.game).collect();
    Ok(XboxData {
        version: XBOX_CACHE_VERSION,
        gamertag,
        gamerscore,
        games,
        title_stats,
        fetched_at: now(),
    })
}

#[cfg(test)]
fn parse_xbox_titles(json: &Value) -> (Vec<GameProgress>, u64) {
    let (titles, gamerscore) = parse_xbox_titles_detailed(json);
    let games = titles
        .into_iter()
        .filter(|t| t.game.total > 0 || t.game.unlocked > 0)
        .map(|t| t.game)
        .collect();
    (games, gamerscore)
}

fn parse_xbox_titles_detailed(json: &Value) -> (Vec<ParsedXboxTitle>, u64) {
    let mut games = Vec::new();
    let mut gamerscore = 0u64;
    for t in json["titles"].as_array().into_iter().flatten() {
        let Some(title_id) = t["titleId"]
            .as_str()
            .map(str::to_string)
            .or_else(|| t["titleId"].as_u64().map(|n| n.to_string()))
        else {
            continue;
        };
        let Some(name) = t["name"].as_str().map(str::trim).filter(|s| !s.is_empty()) else {
            continue;
        };
        // Counts ready-made, or the achievements themselves, as in OpenXBL's documentation.
        let ach = &t["achievement"];
        let list = parse_xbox_game_achievements(t);
        let unlocked = number(&ach["currentAchievements"])
            .map_or_else(|| list.iter().filter(|a| a.unlocked).count() as u32, |n| n as u32);
        // TitleHub returns totalAchievements = 0 for Xbox One / Series / PC games (sourceVersion 2).
        // Never clamp total to unlocked (total.max(unlocked)), which would falsely mark every game 100%!
        let raw_total = number(&ach["totalAchievements"])
            .filter(|&n| n > 0.0)
            .map_or(list.len() as u32, |n| n as u32);
        let total = if raw_total >= unlocked { raw_total } else { 0 };
        let current_gs = number(&ach["currentGamerscore"])
            .or_else(|| number(&t["currentGamerscore"]))
            .unwrap_or(0.0)
            .max(0.0) as u64;
        let total_gs = number(&ach["totalGamerscore"])
            .or_else(|| number(&t["maxGamerscore"]))
            .unwrap_or(0.0)
            .max(0.0) as u64;
        gamerscore = gamerscore.saturating_add(current_gs);
        let has_achievements = total > 0 || unlocked > 0 || total_gs > 0;
        if !has_achievements {
            continue;
        }
        let percent = if total > 0 {
            Some(((unlocked as u64 * 100) / total as u64).min(100) as u8)
        } else {
            number(&ach["progressPercentage"])
                .or_else(|| (total_gs > 0).then(|| (current_gs as f64 * 100.0) / total_gs as f64))
                .map(|p| p.clamp(0.0, 100.0).floor() as u8)
        };
        let last_unlock = t["titleHistory"]["lastTimePlayed"].as_str().map_or_else(
            || list.iter().map(|a| a.unlocked_at).max().unwrap_or(0),
            parse_date,
        );
        let image = t["displayImage"]
            .as_str()
            .filter(|s| s.starts_with("http"))
            .map(str::to_string);
        games.push(ParsedXboxTitle {
            title_id: title_id.clone(),
            game: GameProgress {
                key: format!("xbox:{title_id}"),
                title: name.to_string(),
                source: "Xbox".to_string(),
                total,
                unlocked,
                percent,
                last_unlock,
                image,
                library_id: None,
            },
            total_gamerscore: total_gs,
            has_achievements,
        });
    }
    (games, gamerscore)
}

fn fetch_xbox_title_pages(
    agent: &ureq::Agent,
    api_key: &str,
    title_id: &str,
) -> Result<(Vec<Achievement>, u32, bool), FetchError> {
    let mut all = Vec::new();
    let mut seen_ids = HashSet::new();
    let mut seen_tokens = HashSet::new();
    let mut total_records = 0u32;
    let mut path = format!("/achievements/title/{}", url_encode(title_id));
    let mut complete = false;

    for page in 0..XBOX_MAX_PAGES {
        let json = match xbl_get_json(agent, api_key, &path) {
            Ok(v) => v,
            Err(e) if page == 0 => return Err(e),
            Err(_) => return Ok((all, total_records, false)),
        };
        if let Some(records) = number(&json["pagingInfo"]["totalRecords"]) {
            total_records = total_records.max(records.max(0.0) as u32);
        }
        for ach in parse_xbox_game_achievements(&json) {
            let dedup_key = if !ach.api_id.is_empty() {
                format!("id:{}", ach.api_id)
            } else {
                format!("t:{}|{}", ach.title, ach.description)
            };
            if seen_ids.insert(dedup_key) {
                all.push(ach);
            }
        }
        let next_token = json["pagingInfo"]["continuationToken"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        match next_token {
            Some(token) if seen_tokens.insert(token.clone()) => {
                path = format!(
                    "/achievements/title/{}/{}",
                    url_encode(title_id),
                    url_encode(&token)
                );
            }
            _ => {
                complete = true;
                break;
            }
        }
    }
    Ok((all, total_records, complete))
}

fn fetch_xbox_game_detailed(
    account: &XboxAccount,
    title_id: &str,
) -> Result<(Vec<Achievement>, u32, bool), String> {
    if !account.is_complete() {
        return Err(tr!("Connectez votre clé OpenXBL (Xbox) dans votre profil."));
    }
    fetch_xbox_title_pages(&agent(), account.api_key.trim(), title_id).map_err(xbl_error_message)
}

fn update_cached_xbox_game(
    title_id: &str,
    list: &[Achievement],
    total_records: u32,
    complete: bool,
) {
    let exact_total = if complete {
        list.len() as u32
    } else {
        total_records
    };
    if exact_total == 0 {
        return;
    }
    let _guard = CACHE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut cache = load_cache();
    let Some(xbox) = cache.xbox.as_mut() else {
        return;
    };
    let unlocked = list.iter().filter(|a| a.unlocked).count() as u32;
    let last = last_unlock(list);
    let key = format!("xbox:{title_id}");
    if let Some(game) = xbox.games.iter_mut().find(|g| g.key == key) {
        if exact_total >= unlocked {
            game.total = exact_total;
            if complete {
                game.unlocked = unlocked;
            }
            if last > 0 {
                game.last_unlock = last;
            }
            game.percent = Some(
                ((game.unlocked as u64 * 100) / exact_total as u64).min(100) as u8,
            );
        }
    }
    if complete && exact_total >= unlocked {
        let total_gs = xbox
            .title_stats
            .get(title_id)
            .map(|s| s.total_gamerscore)
            .unwrap_or(0);
        xbox.title_stats.insert(
            title_id.to_string(),
            XboxTitleStats {
                total: exact_total,
                unlocked,
                last_unlock: last,
                total_gamerscore: total_gs,
            },
        );
    }
    save_cache(&cache);
}

fn parse_xbox_game_achievements(json: &Value) -> Vec<Achievement> {
    json["achievements"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|a| a["isRevoked"].as_bool() != Some(true))
        .filter_map(|a| {
            let title = a["name"].as_str()?.trim().to_string();
            let unlocked = a["progressState"]
                .as_str()
                .is_some_and(|s| s.eq_ignore_ascii_case("Achieved"))
                || a["isUnlocked"].as_bool() == Some(true)
                || a["unlocked"].as_bool() == Some(true)
                || a["unlockedOnline"].as_bool() == Some(true);
            let desc = if unlocked {
                a["description"].as_str().or_else(|| a["lockedDescription"].as_str())
            } else {
                a["lockedDescription"].as_str().or_else(|| a["description"].as_str())
            }
            .unwrap_or_default()
            .trim()
            .to_string();
            let unlocked_at = if unlocked {
                a["progression"]["timeUnlocked"]
                    .as_str()
                    .or_else(|| a["timeUnlocked"].as_str())
                    .map_or(0, parse_date)
            } else {
                0
            };
            let icon = a["mediaAssets"]
                .as_array()
                .and_then(|arr| arr.first())
                .and_then(|m| m["url"].as_str())
                .filter(|s| s.starts_with("http"))
                .map(str::to_string);
            let rarity = number(&a["rarity"]["currentPercentage"]).map(|r| r as f32);
            let points = a["rewards"]
                .as_array()
                .and_then(|arr| {
                    arr.iter()
                        .find(|r| r["type"].as_str() == Some("Gamerscore"))
                        .or_else(|| arr.first())
                })
                .and_then(|r| number(&r["value"]))
                .or_else(|| number(&a["gamerscore"]))
                .map(|v| v.max(0.0) as u32);
            Some(Achievement {
                api_id: a["id"]
                    .as_str()
                    .map(str::to_string)
                    .or_else(|| a["id"].as_u64().map(|n| n.to_string()))
                    .unwrap_or_default(),
                title,
                description: desc,
                icon,
                unlocked,
                unlocked_at,
                rarity,
                points,
                hidden: a["isSecret"].as_bool().unwrap_or(false),
            })
        })
        .collect()
}

/* ----------------------------- Epic Games ----------------------------- */

pub fn check_epic_account(account: &EpicAccount) -> Result<String, String> {
    let id = account.account_id.trim();
    if id.is_empty() {
        return Ok(String::new());
    }
    if id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()) {
        Ok(id.to_ascii_lowercase())
    } else {
        Err(tr!("L’identifiant de compte Epic doit contenir 32 caractères hexadécimaux (visible dans Compte Epic → Général → ID de compte)."))
    }
}

/// Maps installed Epic games to their `(sandbox_id, library_id, title)`.
fn installed_epic_sandboxes(library: &[DetectedGame]) -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for (_, raw) in installed_manifests() {
        let Ok(v) = serde_json::from_str::<Value>(&raw) else {
            continue;
        };
        let Some(sandbox) = v["CatalogNamespace"].as_str().map(str::trim).filter(|s| !s.is_empty()) else {
            continue;
        };
        let Some(app_name) = v["AppName"].as_str().map(str::trim).filter(|s| !s.is_empty()) else {
            continue;
        };
        if !seen.insert(sandbox.to_string()) {
            continue;
        }
        let lib_id = format!("epic:{app_name}");
        let title = library
            .iter()
            .find(|g| g.id == lib_id)
            .map(|g| g.title.clone())
            .or_else(|| v["DisplayName"].as_str().map(str::to_string))
            .unwrap_or_else(|| app_name.to_string());
        out.push((sandbox.to_string(), lib_id, title));
    }
    out
}

fn epic_graphql(agent: &ureq::Agent, payload: &Value) -> Result<Value, FetchError> {
    let body_str = serde_json::to_string(payload).map_err(|_| FetchError::Unreachable)?;
    let mut resp = agent
        .post(EPIC_GRAPHQL)
        .header("Content-Type", "application/json")
        .header("Accept", "application/json")
        .header("User-Agent", "Vesper/0.1")
        .send(body_str)
        .map_err(|e| match e {
            ureq::Error::StatusCode(401 | 403 | 404 | 422) => FetchError::Refused,
            _ => FetchError::Unreachable,
        })?;
    let body = resp.body_mut().read_to_string().map_err(|_| FetchError::Unreachable)?;
    serde_json::from_str(&body).map_err(|_| FetchError::Unreachable)
}

const EPIC_GAME_QUERY: &str = r#"query Achievement($sandboxId: String!, $locale: String!) {
  Achievement {
    productAchievementsRecordBySandbox(sandboxId: $sandboxId, locale: $locale) {
      productId
      achievements {
        achievement {
          name
          unlockedDisplayName
          lockedDisplayName
          unlockedDescription
          lockedDescription
          unlockedIconLink
          lockedIconLink
          hidden
          XP
          rarity { percent }
        }
      }
    }
  }
}"#;

/// Answered without signing in, as long as the profile is public.
const EPIC_PLAYER_QUERY: &str = r#"query playerProfileAchievementsByProductId($epicAccountId: String!, $productId: String!) {
  PlayerProfile {
    playerProfile(epicAccountId: $epicAccountId) {
      productAchievements(productId: $productId) {
        __typename
        ... on PlayerProductAchievementsResponseSuccess {
          data {
            playerAchievements {
              playerAchievement {
                achievementName
                unlocked
                unlockDate
              }
            }
          }
        }
      }
    }
  }
}"#;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EpicRefusal {
    Unreachable,
    /// No account has this ID
    Unknown,
    /// Private profile, or nothing unlocked in this game: Epic answers the same
    Hidden,
}

impl EpicRefusal {
    fn message(self) -> String {
        match self {
            Self::Unreachable => tr!("Epic Games ne répond pas."),
            Self::Unknown => tr!("Epic Games ne connaît pas cet ID de compte."),
            Self::Hidden => tr!("Epic Games ne montre pas vos succès : rendez votre profil public dans les réglages de confidentialité de votre compte Epic."),
        }
    }
}

/// Epic only knows some languages with their country.
fn epic_locale() -> &'static str {
    match crate::official::current_language() {
        "es" => "es-ES",
        "pt" => "pt-BR",
        "zh" => "zh-CN",
        language => language,
    }
}

/// The achievements of a game, then those of the player. A game without achievements gives an empty list.
fn fetch_epic_sandbox(
    agent: &ureq::Agent,
    account_id: &str,
    sandbox_id: &str,
) -> Result<(Vec<Achievement>, Option<EpicRefusal>), EpicRefusal> {
    let ask = |query: &str, variables: Value| {
        epic_graphql(agent, &serde_json::json!({ "query": query, "variables": variables }))
            .map_err(|_| EpicRefusal::Unreachable)
    };
    let game = ask(EPIC_GAME_QUERY, serde_json::json!({ "sandboxId": sandbox_id, "locale": epic_locale() }))?;
    let record = &game["data"]["Achievement"]["productAchievementsRecordBySandbox"];
    let (Some(product), true) = (record["productId"].as_str(), record["achievements"][0].is_object()) else {
        return Ok((Vec::new(), None));
    };
    let player = ask(EPIC_PLAYER_QUERY, serde_json::json!({ "epicAccountId": account_id, "productId": product }))?;
    match parse_epic_progress(&player) {
        Ok(unlocked) => Ok((parse_epic_achievements(&game, &unlocked), None)),
        Err(EpicRefusal::Hidden) => Ok((parse_epic_achievements(&game, &HashMap::new()), Some(EpicRefusal::Hidden))),
        Err(refusal) => Err(refusal),
    }
}

fn fetch_epic(account: &EpicAccount, library: &[DetectedGame]) -> Result<EpicData, String> {
    let account_id = check_epic_account(account)?;
    let agent = agent();
    let mut data = EpicData { account_id: account_id.clone(), fetched_at: now(), ..Default::default() };
    let mut readable = false;
    let mut problem = None;

    for (sandbox_id, lib_id, title) in installed_epic_sandboxes(library) {
        let list = match fetch_epic_sandbox(&agent, &account_id, &sandbox_id) {
            Err(EpicRefusal::Unknown) => return Err(EpicRefusal::Unknown.message()),
            Err(refusal) => {
                problem = Some(refusal);
                continue;
            }
            Ok((list, _)) if list.is_empty() => continue,
            Ok((list, hidden)) => {
                readable |= hidden.is_none();
                problem = problem.or(hidden);
                list
            }
        };
        let unlocked = list.iter().filter(|a| a.unlocked).count() as u32;
        let key = format!("epic:{sandbox_id}");
        data.recent.extend(
            list.iter()
                .filter(|a| a.unlocked && a.unlocked_at > 0)
                .map(|a| RecentUnlock {
                    game_key: key.clone(),
                    game_title: title.clone(),
                    achievement: a.clone(),
                }),
        );
        data.games.push(GameProgress {
            key,
            title,
            source: "Epic Games".to_string(),
            total: list.len() as u32,
            unlocked,
            percent: None,
            last_unlock: last_unlock(&list),
            image: None,
            library_id: Some(lib_id),
        });
        data.by_sandbox.insert(sandbox_id, list);
    }

    // Better nothing than every game at zero
    match problem {
        Some(refusal) if !readable => Err(refusal.message()),
        _ => Ok(data),
    }
}

/// Name of the unlocked achievements -> when.
fn parse_epic_progress(json: &Value) -> Result<HashMap<String, u64>, EpicRefusal> {
    let profile = &json["data"]["PlayerProfile"]["playerProfile"];
    if profile.is_null() {
        let missing = json["errors"][0]["status"].as_u64() == Some(404);
        return Err(if missing { EpicRefusal::Unknown } else { EpicRefusal::Unreachable });
    }
    let found = &profile["productAchievements"];
    if found["__typename"].as_str() != Some("PlayerProductAchievementsResponseSuccess") {
        return Err(EpicRefusal::Hidden);
    }
    Ok(found["data"]["playerAchievements"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|entry| &entry["playerAchievement"])
        .filter(|a| a["unlocked"].as_bool().unwrap_or(false))
        .filter_map(|a| Some((a["achievementName"].as_str()?.to_string(), a["unlockDate"].as_str().map_or(0, parse_date))))
        .collect())
}

fn parse_epic_achievements(def_json: &Value, unlocked_map: &HashMap<String, u64>) -> Vec<Achievement> {
    def_json["data"]["Achievement"]["productAchievementsRecordBySandbox"]["achievements"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let a = &entry["achievement"];
            let api_id = a["name"].as_str()?.to_string();
            let unlocked_at = unlocked_map.get(&api_id).copied();
            let unlocked = unlocked_at.is_some();
            let title = if unlocked {
                a["unlockedDisplayName"].as_str().or_else(|| a["lockedDisplayName"].as_str())
            } else {
                a["lockedDisplayName"].as_str().or_else(|| a["unlockedDisplayName"].as_str())
            }
            .unwrap_or(&api_id)
            .trim()
            .to_string();
            let description = if unlocked {
                a["unlockedDescription"].as_str().or_else(|| a["lockedDescription"].as_str())
            } else {
                a["lockedDescription"].as_str().or_else(|| a["unlockedDescription"].as_str())
            }
            .unwrap_or_default()
            .trim()
            .to_string();
            let icon = if unlocked {
                a["unlockedIconLink"].as_str()
            } else {
                a["lockedIconLink"].as_str().or_else(|| a["unlockedIconLink"].as_str())
            }
            .filter(|s| s.starts_with("http"))
            .map(str::to_string);
            Some(Achievement {
                api_id,
                title,
                description,
                icon,
                unlocked,
                unlocked_at: unlocked_at.unwrap_or(0),
                rarity: number(&a["rarity"]["percent"]).map(|r| r as f32),
                points: number(&a["XP"]).map(|x| x.max(0.0) as u32),
                hidden: a["hidden"].as_bool().unwrap_or(false),
            })
        })
        .collect()
}

fn fetch_epic_game(account: &EpicAccount, sandbox_id: &str) -> Result<Vec<Achievement>, String> {
    let account_id = check_epic_account(account)?;
    if account_id.is_empty() {
        return Err(tr!("Ajoutez votre ID de compte Epic dans votre profil."));
    }
    let kept = load_cache().epic.filter(|d| d.account_id == account_id);
    if let Some(list) = kept.and_then(|d| d.by_sandbox.get(sandbox_id).cloned()) {
        return Ok(list);
    }
    fetch_epic_sandbox(&agent(), &account_id, sandbox_id)
        .and_then(|(list, hidden)| hidden.map_or(Ok(list), Err))
        .map_err(EpicRefusal::message)
}

/* ----------------------------- EA ----------------------------- */

fn ea_error_message(err: FetchError) -> String {
    match err {
        FetchError::Refused => tr!("La connexion à EA a expiré : reconnectez votre compte."),
        FetchError::Unreachable => tr!("EA ne répond pas."),
    }
}

fn fetch_ea(account: &EaAccount, library: &[DetectedGame]) -> Result<EaData, String> {
    let found = crate::ea_account::fetch(account, library).map_err(ea_error_message)?;
    let mut data = EaData { player: account.player.clone(), fetched_at: now(), ..Default::default() };
    for game in found {
        data.games.push(GameProgress {
            key: format!("ea:{}", game.offer),
            title: game.title,
            source: "EA".to_string(),
            total: game.list.len() as u32,
            unlocked: game.list.iter().filter(|a| a.unlocked).count() as u32,
            percent: None,
            last_unlock: last_unlock(&game.list),
            image: None,
            library_id: game.library_id,
        });
        data.by_offer.insert(game.offer, game.list);
    }
    Ok(data)
}

fn fetch_ea_game(account: &EaAccount, offer: &str) -> Result<Vec<Achievement>, String> {
    if !account.is_complete() {
        return Err(tr!("Connectez votre compte EA dans votre profil."));
    }
    let kept = load_cache().ea.filter(|d| d.player == account.player);
    if let Some(list) = kept.and_then(|d| d.by_offer.get(offer).cloned()) {
        return Ok(list);
    }
    crate::ea_account::fetch_one(account, offer).map_err(ea_error_message)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn ea_games_come_from_the_cache_for_the_connected_player_only() {
        let list = vec![
            Achievement { title: "Joueur suprême".into(), unlocked: true, unlocked_at: 1_798_117_949, ..Default::default() },
            Achievement { title: "Secret".into(), ..Default::default() },
        ];
        let mut cache = Cache {
            ea: Some(EaData {
                player: "42".into(),
                games: vec![GameProgress {
                    key: "ea:Origin.SFT.1".into(),
                    title: "Vesper EA Test".into(),
                    source: "EA".into(),
                    total: 2,
                    unlocked: 1,
                    library_id: Some("ea:16425884".into()),
                    ..Default::default()
                }],
                by_offer: [("Origin.SFT.1".to_string(), list)].into(),
                fetched_at: 0,
            }),
            ..Default::default()
        };
        assert_eq!(cached_ea_offer(&cache, "ea:16425884", "").as_deref(), Some("Origin.SFT.1"));
        assert_eq!(cached_ea_offer(&cache, "ea:9", "Vesper: EA test").as_deref(), Some("Origin.SFT.1"));
        assert_eq!(cached_ea_offer(&cache, "ea:9", ""), None);

        let of = |cache: &mut Cache, player: &str| {
            let ea = EaAccount { name: "a".into(), player: player.into(), session: "s".into() };
            let accounts = AchievementAccounts { ea, ..Default::default() };
            let (out, _) = build_overview(cache, &[], &accounts, false);
            let games = out.games.iter().filter(|g| g.key == "ea:Origin.SFT.1").count();
            (games, out.recent.iter().any(|r| r.achievement.title == "Joueur suprême"))
        };
        assert_eq!(of(&mut cache, "42").0, 1);
        assert_eq!(of(&mut cache, "7"), (0, false));
    }

    enum V {
        N(Vec<(&'static str, V)>),
        S(&'static str),
        I(i32),
    }

    fn encode(list: &[(&str, V)]) -> Vec<u8> {
        let mut out = Vec::new();
        for (key, value) in list {
            out.push(match value {
                V::N(_) => 0,
                V::S(_) => 1,
                V::I(_) => 2,
            });
            out.extend(key.bytes().chain([0]));
            match value {
                V::N(children) => out.extend(encode(children)),
                V::S(s) => out.extend(s.bytes().chain([0])),
                V::I(n) => out.extend(n.to_le_bytes()),
            }
        }
        out.push(8);
        out
    }

    #[test]
    fn only_new_achievements_are_announced() {
        let a = |title: &str, rarity| Achievement { title: title.into(), rarity, ..Default::default() };
        let mut seen = Seen::default();
        let (init, plat0) = seen.new_ones(vec![a("Un", None)], 2);
        assert!(init.is_empty() && !plat0, "déjà là au départ");
        let (new, plat1) = seen.new_ones(vec![a("Un", None), a("Deux", Some(3.44))], 2);
        assert_eq!(new.len(), 1);
        assert!(plat1, "100 % atteint au deuxième succès");
        assert_eq!(trophy_text(&new[0]), "Succès rare · 3,4 % des joueurs l’ont");
        assert_eq!(trophy_text(&a("X", Some(52.0))), "Succès débloqué · 52,0 % des joueurs l’ont");
        let xbox_ach = Achievement { title: "Chef".into(), rarity: Some(4.5), points: Some(50), ..Default::default() };
        assert_eq!(trophy_text(&xbox_ach), "Succès rare · 50 G · 4,5 % des joueurs l’ont");
        let (again, plat2) = seen.new_ones(vec![a("Un", None), a("Deux", None)], 2);
        assert!(again.is_empty() && !plat2, "platine annoncé une seule fois");
    }

    #[test]
    fn the_year_starts_on_the_first_of_january() {
        let at = |text: &str| parse_date(text);
        assert_eq!(start_of_year(at("2026-12-20 17:00:00")), at("2026-01-01 00:00:00"));
        assert_eq!(start_of_year(at("2026-01-01 00:00:01")), at("2026-01-01 00:00:00"));
        assert_eq!(start_of_year(at("2025-12-31 23:59:59")), at("2025-01-01 00:00:00"));
    }

    #[test]
    fn reads_steam_files_with_french_names_dates_and_bit_31() {
        let one = |name: &'static str, fr: &'static str, hidden| {
            V::N(vec![
                ("name", V::S(name)),
                (
                    "display",
                    V::N(vec![
                        ("name", V::N(vec![("english", V::S("EN")), ("french", V::S(fr))])),
                        ("desc", V::N(vec![("english", V::S("only english"))])),
                        ("hidden", V::I(hidden)),
                        ("icon", V::S("on.jpg")),
                        ("icon_gray", V::S("off.jpg")),
                    ]),
                ),
            ])
        };
        let schema = encode(&[(
            "42",
            V::N(vec![
                ("gamename", V::S("ValveTestApp42")),
                (
                    "stats",
                    V::N(vec![
                        ("1", V::N(vec![("bits", V::N(vec![("0", one("A", "Un", 0)), ("1", one("B", "Deux", 1)), ("31", one("C", "Trois", 0))]))])),
                        ("2", V::N(vec![("name", V::S("a counter, not an achievement"))])),
                    ]),
                ),
            ]),
        )]);
        let progress = encode(&[(
            "cache",
            V::N(vec![(
                "1",
                V::N(vec![
                    ("data", V::I(i32::MIN + 1)),
                    ("AchievementTimes", V::N(vec![("0", V::I(1_640_539_647)), ("1", V::I(5))])),
                ]),
            )]),
        )]);

        let game = read_steam_game("42", &schema, &progress).unwrap();
        assert_eq!(game.fallback_title(), "Jeu Steam 42");
        assert_eq!((game.achievements.len(), game.unlocked()), (3, 2));
        let [a, b, c] = &game.achievements[..] else { panic!() };
        assert_eq!((a.title.as_str(), a.description.as_str()), ("Un", "only english"));
        assert_eq!(a.unlocked_at, 1_640_539_647);
        assert!(a.icon.as_deref().unwrap().ends_with("/42/on.jpg"));
        assert!(!b.unlocked && b.hidden && b.unlocked_at == 0);
        assert!(b.icon.as_deref().unwrap().ends_with("/42/off.jpg"));
        assert!(c.unlocked);

        // Never played
        assert_eq!(read_steam_game("42", &schema, &[]).unwrap().unlocked(), 0);
        // Cut short
        assert!(read_steam_game("42", &schema[..30], &[]).is_none());
    }

    #[test]
    fn picks_the_last_used_steam_account() {
        let file = "\"users\"\n{\n\t\"76561197960265738\"\n\t{\n\t\t\"MostRecent\"\t\t\"0\"\n\t}\n\t\"76561197960265748\"\n\t{\n\t\t\"MostRecent\"\t\t\"1\"\n\t}\n}";
        assert_eq!(current_steam_account(file), Some(20));
        assert_eq!(current_steam_account(&file.replace("\"1\"", "\"0\"")), Some(10));
        assert_eq!(current_steam_account(""), None);
    }

    #[test]
    fn parses_dates() {
        assert_eq!(parse_date("1970-01-01 00:00:00"), 0);
        assert_eq!(parse_date("2000-02-29 12:00:00"), 951_825_600);
        assert_eq!(parse_date("2023-12-27T16:04:50+00:00"), 1_703_693_090);
        assert_eq!(parse_date("2023-12-27T16:04:50.0000000Z"), 1_703_693_090);
        for bad in ["", "bientôt", "2023-13-01 00:00:00", "été été été été été"] {
            assert_eq!(parse_date(bad), 0);
        }
    }

    #[test]
    fn reads_retroachievements_answers() {
        let games = retro_games(&json!({"Count": 1, "Total": 1, "Results": [{
            "GameID": 1, "Title": "Sonic", "ImageIcon": "/Images/1.png", "ConsoleName": "Mega Drive",
            "MaxPossible": 23, "NumAwarded": "5", "MostRecentAwardedDate": "2023-10-27T02:52:34+00:00"
        }]}));
        assert_eq!((games[0].key.as_str(), games[0].total, games[0].unlocked), ("retro:1", 23, 5));
        assert_eq!(games[0].image.as_deref(), Some("https://media.retroachievements.org/Images/1.png"));

        let list = retro_game_achievements(&json!({"NumDistinctPlayers": 200, "Achievements": {
            "9": {"Title": "Easy", "Description": "", "BadgeName": "250", "NumAwarded": 50, "Points": 3,
                  "DateEarnedHardcore": "2016-03-12 17:47:29"},
            "10": {"Title": "Hard", "Description": "x", "BadgeName": "251", "NumAwarded": 1, "Points": 25}
        }}));
        let easy = list.iter().find(|a| a.title == "Easy").unwrap();
        let hard = list.iter().find(|a| a.title == "Hard").unwrap();
        assert!(easy.unlocked && easy.rarity == Some(25.0));
        assert!(!hard.unlocked && hard.icon.as_deref().unwrap().ends_with("251_lock.png"));
        assert!(retro_game_achievements(&json!({"Achievements": []})).is_empty());

        let unlock = |date: &str| json!({"GameID": 1, "GameTitle": "Sonic", "Title": "Easy", "Date": date, "Points": 3, "BadgeURL": "/Badge/250.png"});
        let recent = retro_recent(&json!([unlock("2023-12-26 16:04:50"), unlock("2023-12-27 16:04:50")]));
        assert_eq!(recent.len(), 1);
        assert_eq!(recent[0].achievement.unlocked_at, 1_703_693_090);
    }

    #[test]
    fn reads_the_playnite_database_without_the_steam_duplicates() {
        let root = env::temp_dir().join(format!("vesper-test-playnite-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let db = Connection::open(root.join("achievement_cache.db")).unwrap();
        db.execute_batch(
            "CREATE TABLE Users (Id INTEGER, IsCurrentUser INTEGER);
             CREATE TABLE Games (Id INTEGER, ProviderKey TEXT, ProviderGameId INTEGER, GameName TEXT);
             CREATE TABLE UserGameProgress (Id INTEGER, UserId INTEGER, GameId INTEGER);
             CREATE TABLE AchievementDefinitions (Id INTEGER, GameId INTEGER, ApiName TEXT, DisplayName TEXT, Description TEXT,
                 UnlockedIconPath TEXT, GlobalPercentUnlocked REAL, Points INTEGER, Hidden INTEGER);
             CREATE TABLE UserAchievements (Id INTEGER, UserGameProgressId INTEGER, AchievementDefinitionId INTEGER, Unlocked INTEGER, UnlockTimeUtc TEXT);
             INSERT INTO Users VALUES (1, 1), (2, 0);
             INSERT INTO Games VALUES (1, 'EA', NULL, 'FC' || char(10)), (2, 'Steam', 42, 'Known');
             INSERT INTO UserGameProgress VALUES (1, 1, 1), (2, 1, 2), (3, 2, 1);
             INSERT INTO AchievementDefinitions VALUES (1, 1, 'a', 'Builder', NULL, NULL, 12.5, NULL, 0), (2, 1, 'b', NULL, 'x', NULL, NULL, NULL, 1), (3, 2, 'c', 'C', '', NULL, NULL, NULL, 0);
             INSERT INTO UserAchievements VALUES (1, 1, 1, 1, '2026-05-15T02:00:58.0000000Z'), (2, 1, 2, 0, NULL), (3, 2, 3, 1, NULL), (4, 3, 2, 1, NULL);",
        )
        .unwrap();
        drop(db);

        let copy = root.join("copy");
        let reader = PlayniteDb::copy_from(&root, copy.clone()).unwrap();
        let known = [GameProgress { key: "steam:42".into(), ..Default::default() }];
        let (games, recent) = reader.read_all(&known);
        assert_eq!(games.len(), 1);
        assert_eq!((games[0].title.as_str(), games[0].source.as_str()), ("FC", "EA"));
        assert_eq!((games[0].unlocked, games[0].total), (1, 2));
        assert_eq!(recent[0].achievement.title, "Builder");
        drop(reader);
        assert!(!copy.exists());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn reads_gog_galaxy_database_with_french_priority_and_dedup() {
        let root = env::temp_dir().join(format!("vesper-test-galaxy-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let db = Connection::open(root.join("galaxy-2.0.db")).unwrap();
        db.execute_batch(
            "CREATE TABLE Languages (id INTEGER, name TEXT, code TEXT);
             CREATE TABLE GamePieceTypes (id INTEGER, type TEXT);
             CREATE TABLE GamePieces (releaseKey TEXT, gamePieceTypeId INTEGER, userId INTEGER, value TEXT, languageId INTEGER);
             CREATE TABLE Achievements (gameReleaseKey TEXT, apikey TEXT, backendId TEXT, imageUnlockedUrl TEXT, imageLockedUrl TEXT, isVisible INTEGER, rarity REAL, raritySlug TEXT);
             CREATE TABLE UserAchievements (gameReleaseKey TEXT, userId INTEGER, apikey TEXT, unlockTime TEXT, isUnlocked INTEGER);
             CREATE TABLE LocalizedAchievements (gameReleaseKey TEXT, apikey TEXT, name TEXT, description TEXT, languageId INTEGER, isLocalized INTEGER);
             INSERT INTO Languages VALUES (16, 'English', 'en-US'), (24, 'French', 'fr-FR');
             INSERT INTO GamePieceTypes VALUES (1, 'title'), (2, 'originalImages');
             INSERT INTO GamePieces VALUES
               ('gog_1423049311', 1, 1, '{\"title\":\"Cyberpunk 2077\"}', 24),
               ('gog_1423049311', 2, 1, '{\"verticalCover\":\"https://images.gog.com/cp.jpg\"}', 24),
               ('xboxone_1717', 1, 1, '{\"title\":\"Sea of Thieves\"}', 24),
               ('steam_42', 1, 1, '{\"title\":\"Known Steam\"}', 24);
             INSERT INTO Achievements VALUES
               ('gog_1423049311', 'a1', '1', 'https://images.gog.com/on.png', 'https://images.gog.com/off.png', 1, 14.5, 'rare'),
               ('gog_1423049311', 'a2', '2', 'https://images.gog.com/on2.png', 'https://images.gog.com/off2.png', 0, 2.0, 'epic'),
               ('xboxone_1717', 'x1', '1', 'https://images.gog.com/x.png', '', 1, 50.0, 'common'),
               ('steam_42', 's1', '1', '', '', 1, 80.0, 'common');
             INSERT INTO UserAchievements VALUES
               ('gog_1423049311', 1, 'a1', '2026-06-01 12:00:00', 1),
               ('gog_1423049311', 1, 'a2', NULL, 0),
               ('xboxone_1717', 1, 'x1', '2026-05-01 10:00:00', 1),
               ('steam_42', 1, 's1', '2026-04-01 10:00:00', 1);
             INSERT INTO LocalizedAchievements VALUES
               ('gog_1423049311', 'a1', 'The Fool', 'Become a mercenary', 16, 1),
               ('gog_1423049311', 'a1', 'Le Mat', 'Devenir mercenaire', 24, 1),
               ('gog_1423049311', 'a2', 'Secret', 'Hidden desc', 16, 1),
               ('xboxone_1717', 'x1', 'Set Sail', 'First voyage', 16, 1);",
        )
        .unwrap();
        drop(db);

        let copy = root.join("copy");
        let reader = GalaxyDb::copy_from(&root, copy.clone()).unwrap();
        let known = [GameProgress { key: "steam:42".into(), source: "Steam".into(), ..Default::default() }];
        let (games, recent) = reader.read_all(&known, &[]);
        assert_eq!(games.len(), 2);
        let cp = games.iter().find(|g| g.key == "galaxy:gog_1423049311").unwrap();
        assert_eq!((cp.title.as_str(), cp.source.as_str(), cp.unlocked, cp.total), ("Cyberpunk 2077", "GOG", 1, 2));
        assert_eq!(cp.image.as_deref(), Some("https://images.gog.com/cp.jpg"));
        let sot = games.iter().find(|g| g.key == "galaxy:xboxone_1717").unwrap();
        assert_eq!((sot.title.as_str(), sot.source.as_str(), sot.unlocked), ("Sea of Thieves", "Xbox", 1));
        assert_eq!(recent.len(), 2);
        assert_eq!(recent[0].achievement.title, "Le Mat");

        let list = reader.read_game("gog_1423049311");
        assert_eq!(list.len(), 2);
        let a1 = list.iter().find(|a| a.api_id == "a1").unwrap();
        let a2 = list.iter().find(|a| a.api_id == "a2").unwrap();
        assert_eq!((a1.title.as_str(), a1.description.as_str()), ("Le Mat", "Devenir mercenaire"));
        assert!(a1.unlocked && a1.rarity == Some(14.5));
        assert!(!a2.unlocked && a2.hidden && a2.icon.as_deref() == Some("https://images.gog.com/off2.png"));
        drop(reader);
        assert!(!copy.exists());
        fs::remove_dir_all(&root).unwrap();
    }

    /// The examples of OpenXBL's own documentation (api.xbl.io/docs).
    #[test]
    fn reads_openxbl_answers_inside_their_envelope() {
        let open = |json| open_xbl_envelope(json).ok().unwrap();
        let account = open(json!({"content": {"profileUsers": [{"id": "2533274792093122", "settings": [
            {"id": "Gamerscore", "value": "45678"},
            {"id": "Gamertag", "value": "ExamplePlayer"}
        ]}]}, "code": 200}));
        assert_eq!(parse_xbox_gamertag(&account).as_deref(), Some("ExamplePlayer"));

        let list = open(json!({"content": {"titles": [{
            "titleId": "1810924247", "name": "Halo Infinite",
            "currentGamerscore": 450, "maxGamerscore": 1000,
            "achievements": [
                {"id": "1", "name": "Legendary Warrior", "isUnlocked": true,
                 "timeUnlocked": "2024-01-15T18:30:00.0000000Z", "gamerscore": 100},
                {"id": "2", "name": "Not yet", "isUnlocked": false, "gamerscore": 50}
            ]
        }]}, "code": 200}));
        let (titles, gamerscore) = parse_xbox_titles(&list);
        assert_eq!((titles.len(), gamerscore), (1, 450));
        assert_eq!((titles[0].unlocked, titles[0].total), (1, 2));
        assert!(titles[0].last_unlock > 0);

        let game = open(json!({"content": {"achievements": [
            {"id": "1", "name": "First Step", "progressState": "Achieved"}
        ]}, "code": 200}));
        assert_eq!(parse_xbox_game_achievements(&game).len(), 1);

        // Without an envelope, as before.
        let bare = open(json!({"titles": [], "code": 200}));
        assert!(bare["titles"].is_array());
    }

    #[test]
    fn an_error_inside_the_openxbl_envelope_is_an_error() {
        let read = |code: u64| open_xbl_envelope(json!({"content": null, "code": code}));
        assert!(matches!(read(401), Err(FetchError::Refused)));
        assert!(matches!(read(403), Err(FetchError::Refused)));
        assert!(matches!(read(429), Err(FetchError::Unreachable)));
        assert!(matches!(read(500), Err(FetchError::Unreachable)));
    }

    #[test]
    fn tells_why_epic_shows_no_progress() {
        let profile = |found: Value| json!({"data": {"PlayerProfile": {"playerProfile": {"productAchievements": found}}}});
        let read = parse_epic_progress(&profile(json!({
            "__typename": "PlayerProductAchievementsResponseSuccess",
            "data": {"playerAchievements": [
                {"playerAchievement": {"achievementName": "E1", "unlocked": true, "unlockDate": "2026-08-15T10:30:00.000Z"}},
                {"playerAchievement": {"achievementName": "E2", "unlocked": false, "unlockDate": null}}
            ]}
        })));
        assert_eq!(read, Ok([("E1".to_string(), parse_date("2026-08-15T10:30:00"))].into()));
        // What Epic really answers for a private profile, then for an ID nobody has
        assert_eq!(parse_epic_progress(&profile(json!({"__typename": "ServiceError"}))), Err(EpicRefusal::Hidden));
        let nobody = json!({"errors": [{"status": 404}], "data": {"PlayerProfile": {"playerProfile": null}}});
        assert_eq!(parse_epic_progress(&nobody), Err(EpicRefusal::Unknown));
        assert_eq!(parse_epic_progress(&json!({"errors": [{"status": 500}], "data": null})), Err(EpicRefusal::Unreachable));
    }

    #[test]
    #[ignore = "asks Epic, without an account; read-only"]
    fn epic_still_answers_these_questions() {
        const ROCKET_LEAGUE: &str = "9773aa1aa54f4f7b80e44bef04986cea";
        let agent = agent();
        let query = json!({"query": EPIC_GAME_QUERY, "variables": {"sandboxId": ROCKET_LEAGUE, "locale": epic_locale()}});
        let game = epic_graphql(&agent, &query).expect("Epic answers");
        let list = parse_epic_achievements(&game, &HashMap::new());
        assert!(list.len() > 50 && list[0].icon.is_some(), "{}", list.len());
        assert_eq!(fetch_epic_sandbox(&agent, &"0".repeat(32), ROCKET_LEAGUE), Err(EpicRefusal::Unknown));
    }

    #[test]
    fn parses_xbox_openxbl_and_epic_graphql_responses() {
        let gt = parse_xbox_gamertag(&json!({
            "profileUsers": [{"settings": [{"id": "ModernGamertag", "value": "MasterChief"}]}]
        }));
        assert_eq!(gt.as_deref(), Some("MasterChief"));

        let (titles, gs) = parse_xbox_titles(&json!({"titles": [{
            "titleId": "1717113201",
            "name": "Halo Infinite",
            "displayImage": "https://store-images.s-microsoft.com/halo.png",
            "achievement": {"currentAchievements": 12, "totalAchievements": 100, "currentGamerscore": 250},
            "titleHistory": {"lastTimePlayed": "2026-10-01T14:00:00Z"}
        }]}));
        assert_eq!((titles.len(), gs), (1, 250));
        assert_eq!((titles[0].key.as_str(), titles[0].unlocked, titles[0].total), ("xbox:1717113201", 12, 100));

        let xlist = parse_xbox_game_achievements(&json!({"achievements": [{
            "id": "1",
            "name": "First Step",
            "description": "Unlocked desc",
            "lockedDescription": "Locked desc",
            "progressState": "Achieved",
            "isSecret": false,
            "progression": {"timeUnlocked": "2026-10-01T14:00:00Z"},
            "mediaAssets": [{"url": "https://images-eds.xboxlive.com/a.png"}],
            "rarity": {"currentPercentage": 42.5},
            "rewards": [{"type": "Gamerscore", "value": "15"}]
        }]}));
        assert_eq!(xlist.len(), 1);
        assert!(xlist[0].unlocked && xlist[0].points == Some(15) && xlist[0].rarity == Some(42.5));

        let elist = parse_epic_achievements(
            &json!({"data": {"Achievement": {"productAchievementsRecordBySandbox": {"achievements": [
                {"achievement": {
                    "name": "E1", "unlockedDisplayName": "Victoire", "lockedDisplayName": "Victoire",
                    "unlockedDescription": "Gagner", "lockedDescription": "Gagner",
                    "unlockedIconLink": "https://cdn1.epicgames.com/on.png",
                    "lockedIconLink": "https://cdn1.epicgames.com/off.png",
                    "hidden": false, "XP": 50, "rarity": {"percent": 18.2}
                }}
            ]}}}}),
            &[("E1".to_string(), parse_date("2026-08-15T10:30:00Z"))].into(),
        );
        assert_eq!(elist.len(), 1);
        assert_eq!((elist[0].title.as_str(), elist[0].unlocked, elist[0].points), ("Victoire", true, Some(50)));
        assert!(check_epic_account(&EpicAccount { account_id: "0123456789abcdef0123456789abcdef".into(), off: false }).is_ok());
        assert!(check_epic_account(&EpicAccount { account_id: "not-valid".into(), off: false }).is_err());
    }

    #[test]
    fn steam_live_rarity_matches_by_api_id_not_slice_position() {
        let mut live_unlock = vec![Achievement {
            api_id: "ACH_BOSS_FINAL".into(),
            title: "Final Boss".into(),
            unlocked: true,
            ..Default::default()
        }];
        let shares = HashMap::from([
            ("ACH_FIRST_STEP", 92.4_f32),
            ("ACH_BOSS_FINAL", 3.1_f32),
        ]);
        apply_steam_rarity_shares(&mut live_unlock, &shares);
        assert_eq!(live_unlock[0].rarity, Some(3.1));
    }

    #[test]
    fn xbox_titlehub_zero_total_is_never_marked_complete() {
        let payload = json!({"titles": [
            {
                "titleId": "625948041",
                "name": "Slime Rancher",
                "achievement": {
                    "currentAchievements": 28,
                    "totalAchievements": 0,
                    "currentGamerscore": 450,
                    "totalGamerscore": 1000,
                    "progressPercentage": 45,
                    "sourceVersion": 2
                },
                "titleHistory": {"lastTimePlayed": "2026-06-01T12:00:00Z"}
            },
            {
                "titleId": "999",
                "name": "Stale DLC Game",
                "achievement": {
                    "currentAchievements": 15,
                    "totalAchievements": 10,
                    "currentGamerscore": 300,
                    "totalGamerscore": 1200,
                    "progressPercentage": 25
                }
            }
        ]});
        let (mut detailed, gs) = parse_xbox_titles_detailed(&payload);
        assert_eq!(gs, 750);
        assert_eq!(detailed.len(), 2);
        // Must NEVER clamp total to unlocked (28/28 or 15/15)
        assert_eq!((detailed[0].game.unlocked, detailed[0].game.total, detailed[0].game.percent), (28, 0, Some(45)));
        assert_eq!((detailed[1].game.unlocked, detailed[1].game.total, detailed[1].game.percent), (15, 0, Some(25)));

        // Cached per-title stats restore exact total only when unlocked and total_gamerscore still match
        let stats = BTreeMap::from([
            ("625948041".to_string(), XboxTitleStats { total: 57, unlocked: 28, last_unlock: 1_780_000_000, total_gamerscore: 1000 }),
            ("999".to_string(), XboxTitleStats { total: 20, unlocked: 14, last_unlock: 1_780_000_000, total_gamerscore: 1200 }),
        ]);
        apply_cached_xbox_stats(&mut detailed, &stats);
        assert_eq!((detailed[0].game.unlocked, detailed[0].game.total, detailed[0].game.percent), (28, 57, Some(49)));
        assert_eq!(detailed[0].game.last_unlock, 1_780_000_000);
        // Unlocked count changed (15 != 14) -> stale cache ignored so it gets re-hydrated
        assert_eq!(detailed[1].game.total, 0);

        // Revoked achievements are skipped and Xbox 360 unlocked booleans are supported
        let parsed = parse_xbox_game_achievements(&json!({"achievements": [
            {"id": 1, "name": "Valid", "unlocked": true, "gamerscore": 20},
            {"id": 2, "name": "Revoked", "progressState": "Achieved", "isRevoked": true}
        ]}));
        assert_eq!(parsed.len(), 1);
        assert_eq!((parsed[0].api_id.as_str(), parsed[0].title.as_str(), parsed[0].unlocked), ("1", "Valid", true));
    }

    #[test]
    fn old_xbox_cache_version_is_ignored_and_cross_store_linking_is_blocked() {
        let mut cache = Cache {
            xbox: Some(XboxData {
                version: 0,
                gamertag: "Player".into(),
                gamerscore: 450,
                games: vec![GameProgress {
                    key: "xbox:625948041".into(),
                    title: "Slime Rancher".into(),
                    source: "Xbox".into(),
                    total: 28,
                    unlocked: 28,
                    ..Default::default()
                }],
                title_stats: BTreeMap::new(),
                fetched_at: now(),
            }),
            ..Default::default()
        };
        let accounts = AchievementAccounts {
            xbox: XboxAccount { api_key: "secret".into() },
            ..Default::default()
        };
        let (out_old, _) = build_overview(&mut cache, &[], &accounts, false);
        assert!(!out_old.games.iter().any(|g| g.key == "xbox:625948041"), "stale v0 Xbox cache must be discarded");

        cache.xbox.as_mut().unwrap().version = XBOX_CACHE_VERSION;
        let (out_new, _) = build_overview(&mut cache, &[], &accounts, false);
        assert!(out_new.games.iter().any(|g| g.key == "xbox:625948041"));

        // link_to_library must NEVER link Xbox progress to Steam or Epic installations of the same game
        let make_game = |id: &str, store_id: &str, title: &str| DetectedGame {
            id: id.into(),
            store_id: store_id.into(),
            store_name: store_id.into(),
            title: title.into(),
            install_dir: String::new(),
            launch_target: crate::stores::LaunchTarget::ProtocolUri { uri: String::new() },
            cover_path: None,
            remote_cover_url: None,
            cover_data_url: None,
            cover_missing: false,
            hero_data_url: None,
            logo_data_url: None,
            square_data_url: None,
            details: None,
            last_played_unix: 0,
            hidden: false,
        };
        let lib_no_xbox = [
            make_game("steam:433340", "steam", "Slime Rancher"),
            make_game("epic:SlimeRancher", "epic", "Slime Rancher"),
        ];
        let mut progress = [GameProgress {
            key: "xbox:625948041".into(),
            title: "Slime Rancher".into(),
            source: "Xbox".into(),
            total: 57,
            unlocked: 28,
            ..Default::default()
        }];
        link_to_library(&mut progress, &lib_no_xbox);
        assert_eq!(progress[0].library_id, None);

        let lib_with_xbox = [
            make_game("steam:433340", "steam", "Slime Rancher"),
            make_game("xbox:MonomiPark.SlimeRancher", "xbox", "Slime Rancher"),
        ];
        link_to_library(&mut progress, &lib_with_xbox);
        assert_eq!(progress[0].library_id.as_deref(), Some("xbox:MonomiPark.SlimeRancher"));
    }

    #[test]
    fn galaxy_counts_all_achievements_even_when_user_table_only_has_unlocked_or_multiple_users() {
        let root = env::temp_dir().join(format!("vesper-test-galaxy-xbox-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let db = Connection::open(root.join("galaxy-2.0.db")).unwrap();
        db.execute_batch(
            "CREATE TABLE Languages (id INTEGER, name TEXT, code TEXT);
             CREATE TABLE GamePieceTypes (id INTEGER, type TEXT);
             CREATE TABLE GamePieces (releaseKey TEXT, gamePieceTypeId INTEGER, userId INTEGER, value TEXT, languageId INTEGER);
             CREATE TABLE Achievements (gameReleaseKey TEXT, apikey TEXT, backendId TEXT, imageUnlockedUrl TEXT, imageLockedUrl TEXT, isVisible INTEGER, rarity REAL, raritySlug TEXT);
             CREATE TABLE UserAchievements (gameReleaseKey TEXT, userId INTEGER, apikey TEXT, unlockTime TEXT, isUnlocked INTEGER);
             CREATE TABLE LocalizedAchievements (gameReleaseKey TEXT, apikey TEXT, name TEXT, description TEXT, languageId INTEGER, isLocalized INTEGER);
             CREATE TABLE UserRecentClientLanguages (languageId INTEGER, userId INTEGER, lastUsed TEXT);
             INSERT INTO Languages VALUES (16, 'English', 'en-US');
             INSERT INTO UserRecentClientLanguages VALUES (16, 1, '2026-06-01 12:00:00'), (16, 2, '2025-01-01 00:00:00');
             INSERT INTO GamePieceTypes VALUES (1, 'title');
             INSERT INTO GamePieces VALUES
               ('xboxone_625948041', 1, 1, '{\"title\":\"Slime Rancher (PC)\"}', 16),
               ('xboxone_777', 1, 1, '{\"title\":\"Grounded\"}', 16);
             INSERT INTO Achievements VALUES
               ('xboxone_625948041', 'a1', '1', '', '', 1, 50.0, 'common'),
               ('xboxone_625948041', 'a2', '2', '', '', 1, 10.0, 'rare'),
               ('xboxone_777', 'g1', '1', '', '', 1, 50.0, 'common'),
               ('xboxone_777', 'g2', '2', '', '', 1, 20.0, 'rare');
             INSERT INTO UserAchievements VALUES
               ('xboxone_625948041', 1, 'a1', '2026-05-01 10:00:00', 1),
               ('xboxone_777', 1, 'g1', '2026-05-02 10:00:00', 1),
               ('xboxone_777', 2, 'g2', '2025-01-01 10:00:00', 1);
             INSERT INTO LocalizedAchievements VALUES
               ('xboxone_777', 'g1', 'First', '', 16, 1),
               ('xboxone_777', 'g2', 'Second', '', 16, 1);",
        )
        .unwrap();
        drop(db);

        let copy = root.join("copy");
        let reader = GalaxyDb::copy_from(&root, copy).unwrap();
        // OpenXBL already has xbox:625948041 under a slightly different title -> Galaxy must skip it by titleId
        let known = [GameProgress {
            key: "xbox:625948041".into(),
            title: "Slime Rancher".into(),
            source: "Xbox".into(),
            ..Default::default()
        }];
        let (games, _) = reader.read_all(&known, &[]);
        assert_eq!(games.len(), 1);
        assert_eq!((games[0].title.as_str(), games[0].unlocked, games[0].total), ("Grounded", 1, 2));

        let list = reader.read_game("xboxone_777");
        assert_eq!(list.len(), 2);
        assert_eq!(list.iter().filter(|a| a.unlocked).count(), 1);
        drop(reader);
        fs::remove_dir_all(&root).unwrap();
    }

    /// Reads the real files of this PC, without writing anything: `cargo test real_profile -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn real_profile() {
        let steam = SteamFiles::locate().expect("Steam").read_all();
        for g in steam.iter().filter(|g| g.unlocked() > 0) {
            println!("{} {} {}/{}", g.appid, g.fallback_title(), g.unlocked(), g.achievements.len());
        }
        if let Some(db) = PlayniteDb::open() {
            for g in db.read_all(&[]).0 {
                println!("{} {} {}/{}", g.source, g.title, g.unlocked, g.total);
            }
        }
        let mut cache = Cache::default();
        let (overview, changed) = build_overview(&mut cache, &[], &AchievementAccounts::default(), true);
        assert!(changed);
        println!("{} noms trouvés", cache.steam_apps.len());
        // For the screenshots of the interface
        if let Some(file) = env::var_os("VESPER_DUMP") {
            let games = ["steam:1097150", "steam:431960", "playnite:1"]
                .map(|k| (k, game_achievements(k, &AchievementAccounts::default()).unwrap_or_default()));
            let dump = serde_json::json!({ "overview": overview, "games": HashMap::from(games) });
            fs::write(file, dump.to_string()).unwrap();
        }
        let list = game_achievements("steam:1097150", &AchievementAccounts::default()).unwrap();
        println!("{:?}", list.first());
        let wrong = RetroAccount { user: "x".into(), api_key: "x".into() };
        println!("{:?}", check_retro_account(&wrong));
    }
}
