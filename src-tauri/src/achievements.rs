//! Achievements of every game, read where they already are:
//! - Steam keeps them in its own files (no account or key needed, uninstalled games included);
//! - the Playnite extension "Playnite Achievements" collects those of Epic, EA, Xbox or GOG;
//! - RetroAchievements has a web API for emulated games.
//!
//! What comes from the network is kept in `achievements.json`, so that the profile opens offline.

use crate::covers::{normalize_alnum, url_encode};
use crate::settings::{data_dir, write_atomic, RetroAccount};
use crate::stores::{image_file_to_data_url, steam::locate_steam_root, DetectedGame};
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
const STEAM_ICONS: &str = "https://cdn.steamstatic.com/steamcommunity/public/images/apps";
const STEAM_ASSETS: &str = "https://shared.fastly.steamstatic.com/store_item_assets";
const PLAYNITE_DATA: &str = r"Playnite\ExtensionsData\e6aad2c9-6e06-4d8d-ac55-ac3b252b5f7b";
const RETRO_TTL_SECS: u64 = 300;
const RECENT_COUNT: usize = 30;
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
    pub last_unlock: u64,
    pub image: Option<String>,
    /// Same game in the Vesper library
    #[serde(default)]
    pub library_id: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Achievement {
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
}

#[derive(Debug, Default, Serialize)]
pub struct Overview {
    pub games: Vec<GameProgress>,
    pub recent: Vec<RecentUnlock>,
    /// Unlocked since the 1st of January, for the review of the year
    pub year_count: usize,
    pub year_rarest: Option<RecentUnlock>,
    pub steam_found: bool,
    pub playnite_found: bool,
    /// Account whose achievements are in the list
    pub retro_user: Option<String>,
    pub retro_points: u64,
    pub retro_error: Option<String>,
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
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(12)))
        .build()
        .new_agent()
}

/// `online` also refreshes RetroAchievements and the names of the Steam games.
pub fn overview(library: &[DetectedGame], retro: &RetroAccount, online: bool) -> Overview {
    let _guard = CACHE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut cache = load_cache();
    let (out, changed) = build_overview(&mut cache, library, retro, online);
    if changed {
        save_cache(&cache);
    }
    out
}

/// Returns true with the list when `cache` has new content to keep.
fn build_overview(
    cache: &mut Cache,
    library: &[DetectedGame],
    retro: &RetroAccount,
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
            last_unlock: last_unlock(&game.achievements),
            image: known.and_then(|a| a.poster.clone()),
            library_id: installed.map(|g| g.id.clone()),
        });
    }

    if let Some(db) = PlayniteDb::open() {
        out.playnite_found = true;
        let (games, recent) = db.read_all(&out.games);
        out.games.extend(games);
        out.recent.extend(recent);
    }

    if retro.is_complete() {
        let same_user = |d: &RetroData| d.user.eq_ignore_ascii_case(&retro.user);
        let fresh = cache
            .retro
            .as_ref()
            .is_some_and(|d| same_user(d) && now().saturating_sub(d.fetched_at) < RETRO_TTL_SECS);
        if online && !fresh {
            match fetch_retro(retro) {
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
    out.recent
        .sort_by(|a, b| b.achievement.unlocked_at.cmp(&a.achievement.unlocked_at));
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

/// Games found by Playnite carry no shop number: the exact title tells which one it is.
fn link_to_library(games: &mut [GameProgress], library: &[DetectedGame]) {
    for game in games.iter_mut().filter(|g| g.key.starts_with("playnite:")) {
        let title = normalize_alnum(&game.title);
        game.library_id = library
            .iter()
            .find(|g| normalize_alnum(&g.title) == title && g.store_id != "steam")
            .map(|g| g.id.clone());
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
pub fn game_achievements(key: &str, retro: &RetroAccount) -> Result<Vec<Achievement>, String> {
    let (source, id) = key.split_once(':').unwrap_or_default();
    let mut list = match source {
        "steam" => {
            let mut list = SteamFiles::locate()
                .and_then(|s| s.read(id))
                .map(|g| g.achievements)
                .ok_or("Steam n’a plus les succès de ce jeu sur ce PC.")?;
            add_steam_rarity(id, &mut list);
            list
        }
        "retro" => fetch_retro_game(retro, id)?,
        "playnite" => {
            let db = PlayniteDb::open().ok_or("Les succès de Playnite ne sont pas lisibles.")?;
            let mut list = db.read_game(id.parse().unwrap_or(0));
            if let Some(folder) = PlayniteFolder::locate() {
                list.iter_mut().for_each(|a| folder.load_icon(a));
            }
            list
        }
        _ => return Err("Jeu inconnu.".to_string()),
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

/// Looks for achievements while a game runs, where they are known at once: Steam writes them on this PC,
/// RetroAchievements answers for the emulated games. The other shops say nothing before Playnite is refreshed.
pub struct Watch {
    /// Dropped with the game: the search ends
    _stop: Option<Sender<()>>,
}

enum Live {
    Steam(String),
    Retro(RetroAccount),
}

impl Live {
    fn of(game_id: &str, retro: &RetroAccount) -> Option<Self> {
        if let Some(appid) = game_id.strip_prefix("steam:") {
            return Some(Self::Steam(appid.to_string()));
        }
        (game_id.starts_with("emu") && retro.is_complete()).then(|| Self::Retro(retro.clone()))
    }

    fn every(&self) -> Duration {
        Duration::from_secs(if matches!(self, Self::Steam(_)) { 10 } else { 45 })
    }

    /// None when it cannot be read for now.
    fn unlocked(&self) -> Option<Vec<Achievement>> {
        match self {
            Self::Steam(appid) => {
                let game = SteamFiles::locate()?.read(appid)?;
                Some(game.achievements.into_iter().filter(|a| a.unlocked).collect())
            }
            Self::Retro(account) => {
                let list = retro_call(&agent(), account, "GetUserRecentAchievements", "&m=60").ok()?;
                Some(retro_recent(&list).into_iter().map(|u| u.achievement).collect())
            }
        }
    }
}

/// What was not there at the last look. The first look only remembers.
#[derive(Default)]
struct Seen(Option<HashSet<String>>);

impl Seen {
    fn new_ones(&mut self, list: Vec<Achievement>) -> Vec<Achievement> {
        let key = |a: &Achievement| format!("{}|{}", a.title, a.description);
        let Some(seen) = self.0.as_mut() else {
            self.0 = Some(list.iter().map(key).collect());
            return Vec::new();
        };
        list.into_iter().filter(|a| seen.insert(key(a))).collect()
    }
}

fn trophy_text(a: &Achievement) -> String {
    match a.rarity.filter(|r| *r > 0.0) {
        Some(r) => format!(
            "{} · {} % des joueurs l’ont",
            if r < 10.0 { "Succès rare" } else { "Succès débloqué" },
            format!("{r:.1}").replace('.', ",")
        ),
        None => "Succès débloqué".to_string(),
    }
}

impl Watch {
    pub fn start(app: &AppHandle, game_id: &str) -> Self {
        let retro = app
            .state::<crate::AppState>()
            .persisted
            .lock()
            .map(|p| p.retro_account.clone())
            .unwrap_or_default();
        let Some(live) = Live::of(game_id, &retro) else {
            return Self { _stop: None };
        };
        let (stop, stopped) = channel();
        let app = app.clone();
        std::thread::spawn(move || {
            let mut seen = Seen::default();
            loop {
                if let Some(list) = live.unlocked() {
                    let mut new = seen.new_ones(list);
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
    ids: Vec<String>,
}

impl SteamGame {
    fn unlocked(&self) -> u32 {
        self.achievements.iter().filter(|a| a.unlocked).count() as u32
    }

    fn fallback_title(&self) -> String {
        if self.name.is_empty() || self.name.starts_with("ValveTestApp") {
            format!("Jeu Steam {}", self.appid)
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
        ids: Vec::new(),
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
            out.ids.push(id);
        }
    }
    Some(out)
}

fn localized(value: &Kv) -> Option<String> {
    let text = match value {
        Kv::Text(s) => s.as_str(),
        _ => ["french", "english"]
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
    for ids in missing.chunks(50) {
        let list: Vec<String> = ids.iter().map(|id| format!(r#"{{"appid":{id}}}"#)).collect();
        let request = format!(
            r#"{{"ids":[{}],"context":{{"language":"french","country_code":"FR"}},"data_request":{{"include_assets":true}}}}"#,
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

fn add_steam_rarity(appid: &str, list: &mut [Achievement]) {
    let url = format!(
        "https://api.steampowered.com/ISteamUserStats/GetGlobalAchievementPercentagesForApp/v2/?gameid={appid}"
    );
    let Ok(answer) = get_json(&agent(), &url) else { return };
    let Some(game) = SteamFiles::locate().and_then(|s| s.read(appid)) else {
        return;
    };
    let shares: HashMap<&str, f32> = answer["achievementpercentages"]["achievements"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| Some((a["name"].as_str()?, number(&a["percent"])? as f32)))
        .collect();
    for (achievement, id) in list.iter_mut().zip(&game.ids) {
        achievement.rarity = shares.get(id.as_str()).copied();
    }
}

/* ----------------------------- RetroAchievements ----------------------------- */

#[derive(Debug, PartialEq)]
enum FetchError {
    Refused,
    Unreachable,
}

impl FetchError {
    fn retro_message(self) -> String {
        match self {
            FetchError::Refused => "RetroAchievements refuse ce nom ou cette clé.",
            FetchError::Unreachable => "RetroAchievements ne répond pas.",
        }
        .to_string()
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
    out.sort_by(|a, b| b.achievement.unlocked_at.cmp(&a.achievement.unlocked_at));
    // The same achievement counts once in normal mode and once in hardcore mode
    let mut seen = std::collections::HashSet::new();
    out.retain(|u| seen.insert((u.game_key.clone(), u.achievement.title.clone())));
    out.truncate(RECENT_COUNT);
    out
}

fn fetch_retro_game(account: &RetroAccount, id: &str) -> Result<Vec<Achievement>, String> {
    if !account.is_complete() {
        return Err("Connectez RetroAchievements dans votre profil.".to_string());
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
fn number(value: &Value) -> Option<f64> {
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
            if is_retro || (is_steam && known.iter().any(|g| g.key == steam_key)) {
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
                        a.Unlocked, COALESCE(a.UnlockTimeUtc, ''), d.GlobalPercentUnlocked, d.Points, d.Hidden
                 FROM UserAchievements a
                 JOIN AchievementDefinitions d ON d.Id = a.AchievementDefinitionId
                 JOIN UserGameProgress p ON p.Id = a.UserGameProgressId
                 JOIN Users u ON u.Id = p.UserId
                 WHERE d.GameId = ?1 AND u.IsCurrentUser = 1",
            )?;
            let rows = query.query_map([id], |r| {
                let unlocked = r.get::<_, i64>(3)? != 0;
                Ok(Achievement {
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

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
        assert!(seen.new_ones(vec![a("Un", None)]).is_empty(), "déjà là au départ");
        let new = seen.new_ones(vec![a("Un", None), a("Deux", Some(3.44))]);
        assert_eq!(new.len(), 1);
        assert_eq!(trophy_text(&new[0]), "Succès rare · 3,4 % des joueurs l’ont");
        assert_eq!(trophy_text(&a("X", Some(52.0))), "Succès débloqué · 52,0 % des joueurs l’ont");
        assert!(seen.new_ones(vec![a("Un", None), a("Deux", None)]).is_empty());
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
        let (overview, changed) = build_overview(&mut cache, &[], &RetroAccount::default(), true);
        assert!(changed);
        println!("{} noms trouvés", cache.steam_apps.len());
        // For the screenshots of the interface
        if let Some(file) = env::var_os("VESPER_DUMP") {
            let games = ["steam:1097150", "steam:431960", "playnite:1"]
                .map(|k| (k, game_achievements(k, &RetroAccount::default()).unwrap_or_default()));
            let dump = serde_json::json!({ "overview": overview, "games": HashMap::from(games) });
            fs::write(file, dump.to_string()).unwrap();
        }
        let list = game_achievements("steam:1097150", &RetroAccount::default()).unwrap();
        println!("{:?}", list.first());
        let wrong = RetroAccount { user: "x".into(), api_key: "x".into() };
        println!("{:?}", check_retro_account(&wrong));
    }
}
