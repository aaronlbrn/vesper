//! Multi-launcher playtime collection (read-only).
//!
//! Reads playtime totals from launchers and emulators already installed on the PC
//! without modifying their files or requiring any extra login:
//! - Steam (`localconfig.vdf`, via `stores::steam::play_time`)
//! - GOG Galaxy 2.0 (`galaxy-2.0.db` — covers GOG, Epic, EA/Origin, Xbox, Ubisoft, Steam, Rockstar)
//! - Epic Games (`playtime-cache.json` of the new launcher)
//! - Xbox App (`Microsoft.GamingApp_8wekyb3d8bbwe\LocalState\AsyncCache.db`)
//! - Playnite (`%APPDATA%\Playnite\library\games.db` — LiteDB BSON scan)
//! - Ryujinx (`%APPDATA%\Ryujinx\games\*\gui\metadata.json`)
//! - RetroArch (`%APPDATA%\RetroArch\playlists\logs\*.lrtl`)
//! - Prism Launcher and MultiMC (`instance.cfg`)
//!
//! The times stay apart, one per store: `play-time.js` adds them to what Vesper counted itself.

use crate::stores::{epic_launcher, DetectedGame};
use rusqlite::{Connection, OpenFlags};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::UNIX_EPOCH;

const GALAXY_STORAGE: &str = r"GOG.com\Galaxy\storage";
const XBOX_CACHE_REL: &str = r"Packages\Microsoft.GamingApp_8wekyb3d8bbwe\LocalState";
/// Where a time goes when nothing tells which store counted it. Never added to the others.
const UNKNOWN_STORE: &str = "other";
const PLAYNITE_DB_REL: &str = r"Playnite\library\games.db";

/// One playtime record extracted from an external launcher or emulator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalPlaytime {
    /// Normalized Vesper store id when known (`"steam"`, `"epic"`, `"gog"`, `"ea"`, `"xbox"`,
    /// `"ubisoft"`, `"battlenet"`, `"rockstar"`). `None` for emulators or unknown Playnite plugins.
    pub store: Option<String>,
    /// Store-specific product / app / package ID when available.
    pub raw_id: Option<String>,
    /// Game title reported by the launcher.
    pub title: Option<String>,
    /// Total playtime in seconds.
    pub seconds: u64,
}

/// Store id -> seconds, for one game.
pub type StoreTimes = BTreeMap<String, u64>;

/// What the launchers counted.
#[derive(Debug, Default)]
pub struct LauncherTimes {
    /// Game id -> store -> seconds
    pub shops: HashMap<String, StoreTimes>,
    /// Game id -> title, for the games of `shops` that are not on this PC
    pub names: HashMap<String, String>,
}

type Fingerprint = (u64, u64);
type CachedEntries = Option<(Fingerprint, Vec<ExternalPlaytime>)>;

static GALAXY_CACHE: LazyLock<Mutex<CachedEntries>> = LazyLock::new(|| Mutex::new(None));
static EPIC_CACHE: LazyLock<Mutex<CachedEntries>> = LazyLock::new(|| Mutex::new(None));
static XBOX_CACHE: LazyLock<Mutex<CachedEntries>> = LazyLock::new(|| Mutex::new(None));
static PLAYNITE_CACHE: LazyLock<Mutex<CachedEntries>> = LazyLock::new(|| Mutex::new(None));

/// Temporary copy of a SQLite database (plus optional `-wal` and `-shm` sidecars),
/// deleted automatically on drop so we never lock or touch live launcher databases.
struct TempSqliteCopy {
    db: Option<Connection>,
    dir: PathBuf,
}

impl Drop for TempSqliteCopy {
    fn drop(&mut self) {
        self.db = None;
        let _ = fs::remove_dir_all(&self.dir);
    }
}

impl TempSqliteCopy {
    fn open(folder: &Path, filename: &str) -> Option<Self> {
        let src = folder.join(filename);
        if !src.is_file() {
            return None;
        }
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = env::temp_dir().join(format!("vesper-playtime-{}-{n}", std::process::id()));
        fs::create_dir_all(&dir).ok()?;
        let mut copy = Self { db: None, dir };
        fs::copy(&src, copy.dir.join(filename)).ok()?;
        for suffix in ["-wal", "-shm"] {
            let side = format!("{filename}{suffix}");
            let side_src = folder.join(&side);
            if side_src.is_file() {
                let _ = fs::copy(&side_src, copy.dir.join(&side));
            }
        }
        // Open read-write on our private temp copy so SQLite can cleanly recover a WAL if present.
        copy.db = Connection::open_with_flags(
            copy.dir.join(filename),
            OpenFlags::SQLITE_OPEN_READ_WRITE,
        )
        .ok();
        copy.db.as_ref()?;
        Some(copy)
    }

    fn conn(&self) -> Option<&Connection> {
        self.db.as_ref()
    }
}

fn file_meta_stamp(path: &Path) -> (u64, u64) {
    let Ok(m) = fs::metadata(path) else {
        return (0, 0);
    };
    let ms = m
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis() as u64);
    (ms, m.len())
}

fn sqlite_fingerprint(folder: &Path, filename: &str) -> Option<Fingerprint> {
    let (t1, s1) = file_meta_stamp(&folder.join(filename));
    if s1 == 0 {
        return None;
    }
    let (t2, s2) = file_meta_stamp(&folder.join(format!("{filename}-wal")));
    Some((t1.wrapping_add(t2), s1.wrapping_add(s2)))
}

fn cached_read(
    cache: &Mutex<CachedEntries>,
    fp: Option<Fingerprint>,
    read_fn: impl FnOnce() -> Vec<ExternalPlaytime>,
) -> Vec<ExternalPlaytime> {
    let Some(fp) = fp else {
        return Vec::new();
    };
    if let Ok(guard) = cache.lock() {
        if let Some((cached_fp, entries)) = guard.as_ref() {
            if *cached_fp == fp {
                return entries.clone();
            }
        }
    }
    let fresh = read_fn();
    if let Ok(mut guard) = cache.lock() {
        *guard = Some((fp, fresh.clone()));
    }
    fresh
}

/// Collects playtimes across Steam and all detected local launchers/emulators,
/// mapped onto Vesper game IDs, installed or not.
pub fn collect_launcher_playtimes(games: &[DetectedGame]) -> LauncherTimes {
    let steam = crate::stores::steam::play_time();

    let mut entries = steam_entries(&steam, &crate::stores::steam_owned::known_names());
    entries.extend(read_galaxy_cached());
    entries.extend(read_epic_cached());
    entries.extend(read_xbox_cache_cached());
    entries.extend(read_playnite_cached());
    entries.extend(read_ryujinx_playtimes());
    entries.extend(read_retroarch_playtimes());
    entries.extend(read_prism_playtimes());

    let mut found = away_playtimes(games, &entries);
    found.shops.extend(match_playtimes(games, &entries));
    // Steam also counts games whose name is not known here
    for (game_id, seconds) in steam.into_iter().filter(|(_, seconds)| *seconds > 0) {
        keep_longest(found.shops.entry(game_id).or_default(), "steam", seconds);
    }
    found
}

/// Several programs may know the time of one store: they count the same hours.
fn keep_longest(times: &mut StoreTimes, store: &str, seconds: u64) {
    let known = times.entry(store.to_string()).or_default();
    *known = (*known).max(seconds);
}

/// Steam only gives numbers. The names let its hours reach the copy of another store.
fn steam_entries(times: &HashMap<String, u64>, names: &HashMap<String, String>) -> Vec<ExternalPlaytime> {
    times
        .iter()
        .filter_map(|(game_id, seconds)| {
            let appid = game_id.strip_prefix("steam:")?;
            Some(ExternalPlaytime {
                store: Some("steam".to_string()),
                raw_id: Some(appid.to_string()),
                title: names.get(appid).cloned(),
                seconds: *seconds,
            })
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Epic Games (`playtime-cache.json`, one per account)
// ---------------------------------------------------------------------------

fn epic_playtime_files(data_dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(data_dir.join("cache").join("prod").join("account"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|account| account.path().join("playtime-cache.json"))
        .filter(|file| file.is_file())
        .collect()
}

fn read_epic_cached() -> Vec<ExternalPlaytime> {
    let Some(dir) = epic_launcher::locate_data_dir() else {
        return Vec::new();
    };
    let files = epic_playtime_files(&dir);
    if files.is_empty() {
        return Vec::new();
    }
    let fp = files
        .iter()
        .map(PathBuf::as_path)
        .chain([epic_launcher::catalog_path(&dir).as_path()])
        .map(file_meta_stamp)
        .fold((0u64, 0u64), |sum, stamp| {
            (sum.0.wrapping_add(stamp.0), sum.1.wrapping_add(stamp.1))
        });
    cached_read(&EPIC_CACHE, Some(fp), || read_epic_from_dir(&dir))
}

pub(crate) fn read_epic_from_dir(data_dir: &Path) -> Vec<ExternalPlaytime> {
    let read_json = |path: &Path| -> Option<Value> { serde_json::from_slice(&fs::read(path).ok()?).ok() };
    let catalogue = read_json(&epic_launcher::catalog_path(data_dir)).unwrap_or_default();
    let mut names: HashMap<&str, &str> = HashMap::new();
    for cached in catalogue["items"].as_object().into_iter().flat_map(|items| items.values()) {
        let item = &cached["item"];
        // The hours of "Fortnite Battle Royale" are already those of Fortnite: without a name, it is not a game
        if crate::stores::owned::is_epic_addon(item) {
            continue;
        }
        let Some(title) = item["title"].as_str().filter(|t| !t.trim().is_empty()) else {
            continue;
        };
        for release in item["releaseInfo"].as_array().into_iter().flatten() {
            if let Some(app) = release["appId"].as_str() {
                names.insert(app, title);
            }
        }
    }

    let mut out = Vec::new();
    for file in epic_playtime_files(data_dir) {
        let Some(times) = read_json(&file) else {
            continue;
        };
        for item in times["items"].as_array().into_iter().flatten() {
            let (Some(app), Some(seconds)) = (item["artifactId"].as_str(), item["totalTime"].as_u64()) else {
                continue;
            };
            if app.is_empty() || seconds == 0 {
                continue;
            }
            out.push(ExternalPlaytime {
                store: Some("epic".to_string()),
                raw_id: Some(app.to_string()),
                title: names.get(app).map(|t| t.trim().to_string()),
                seconds,
            });
        }
    }
    out
}

// ---------------------------------------------------------------------------
// GOG Galaxy 2.0 (`galaxy-2.0.db`)
// ---------------------------------------------------------------------------

fn read_galaxy_cached() -> Vec<ExternalPlaytime> {
    let Some(program_data) = env::var_os("ProgramData") else {
        return Vec::new();
    };
    let dir = PathBuf::from(program_data).join(GALAXY_STORAGE);
    let fp = sqlite_fingerprint(&dir, "galaxy-2.0.db");
    cached_read(&GALAXY_CACHE, fp, || read_galaxy_from_dir(&dir))
}

fn galaxy_prefix_to_store(prefix: &str) -> Option<&'static str> {
    match prefix.to_ascii_lowercase().as_str() {
        "gog" => Some("gog"),
        "epic" => Some("epic"),
        "origin" | "ea" => Some("ea"),
        "xboxone" | "xbox" => Some("xbox"),
        "uplay" | "ubisoft" => Some("ubisoft"),
        "steam" => Some("steam"),
        "rockstar" => Some("rockstar"),
        "battlenet" | "bnet" => Some("battlenet"),
        _ => None,
    }
}

pub(crate) fn read_galaxy_from_dir(dir: &Path) -> Vec<ExternalPlaytime> {
    let Some(copy) = TempSqliteCopy::open(dir, "galaxy-2.0.db") else {
        return Vec::new();
    };
    let Some(db) = copy.conn() else {
        return Vec::new();
    };

    // Load titles keyed by releaseKey (`title` preferred over `originalTitle`).
    let mut titles: HashMap<String, String> = HashMap::new();
    if let Ok(mut stmt) = db.prepare(
        "SELECT gp.releaseKey, gpt.type, gp.value
         FROM GamePieces gp
         JOIN GamePieceTypes gpt ON gpt.id = gp.gamePieceTypeId
         WHERE gpt.type IN ('title', 'originalTitle')",
    ) {
        if let Ok(rows) = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        }) {
            for (release_key, kind, raw_json) in rows.flatten() {
                let Ok(v) = serde_json::from_str::<Value>(&raw_json) else {
                    continue;
                };
                let Some(t) = v["title"].as_str().map(str::trim).filter(|s| !s.is_empty()) else {
                    continue;
                };
                if kind == "title" || !titles.contains_key(&release_key) {
                    titles.insert(release_key, t.to_string());
                }
            }
        }
    }

    let mut out = Vec::new();
    let Ok(mut stmt) = db.prepare(
        "SELECT releaseKey, MAX(minutesInGame)
         FROM GameTimes
         WHERE minutesInGame > 0
         GROUP BY releaseKey",
    ) else {
        return out;
    };
    let Ok(rows) = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))) else {
        return out;
    };

    for (release_key, minutes) in rows.flatten() {
        if minutes <= 0 {
            continue;
        }
        let seconds = (minutes as u64).saturating_mul(60);
        let (store, raw_id) = match release_key.split_once('_') {
            Some((prefix, id)) if !id.is_empty() => (
                galaxy_prefix_to_store(prefix).map(str::to_string),
                Some(id.to_string()),
            ),
            _ => (None, None),
        };
        let title = titles.get(&release_key).cloned();
        out.push(ExternalPlaytime {
            store,
            raw_id,
            title,
            seconds,
        });
    }
    out
}

// ---------------------------------------------------------------------------
// Xbox App (`AsyncCache.db`)
// ---------------------------------------------------------------------------

fn read_xbox_cache_cached() -> Vec<ExternalPlaytime> {
    let Some(local_app) = env::var_os("LOCALAPPDATA") else {
        return Vec::new();
    };
    let dir = PathBuf::from(local_app).join(XBOX_CACHE_REL);
    let fp = sqlite_fingerprint(&dir, "AsyncCache.db");
    cached_read(&XBOX_CACHE, fp, || read_xbox_cache_from_dir(&dir))
}

pub(crate) fn read_xbox_cache_from_dir(dir: &Path) -> Vec<ExternalPlaytime> {
    let Some(copy) = TempSqliteCopy::open(dir, "AsyncCache.db") else {
        return Vec::new();
    };
    let Some(db) = copy.conn() else {
        return Vec::new();
    };

    let mut tid_to_pid: HashMap<String, String> = HashMap::new();
    if let Ok(mut stmt) =
        db.prepare("SELECT key, value FROM AsyncCache WHERE scope = 'product_altid_titleid'")
    {
        if let Ok(rows) =
            stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
        {
            for (tid, val) in rows.flatten() {
                if let Ok(v) = serde_json::from_str::<Value>(&val) {
                    if let Some(pid) = v["data"].as_str().filter(|s| !s.is_empty()) {
                        tid_to_pid.insert(tid, pid.to_string());
                    }
                }
            }
        }
    }

    let mut pid_to_pfn: HashMap<String, String> = HashMap::new();
    if let Ok(mut stmt) =
        db.prepare("SELECT key, value FROM AsyncCache WHERE scope = 'product_altid_pfn'")
    {
        if let Ok(rows) =
            stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
        {
            for (pfn, val) in rows.flatten() {
                if let Ok(v) = serde_json::from_str::<Value>(&val) {
                    if let Some(pid) = v["data"].as_str().filter(|s| !s.is_empty()) {
                        pid_to_pfn.entry(pid.to_string()).or_insert(pfn);
                    }
                }
            }
        }
    }

    let mut pid_to_title: HashMap<String, String> = HashMap::new();
    if let Ok(mut stmt) =
        db.prepare("SELECT key, value FROM AsyncCache WHERE scope = 'product_summary'")
    {
        if let Ok(rows) =
            stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
        {
            for (pid, val) in rows.flatten() {
                if let Ok(v) = serde_json::from_str::<Value>(&val) {
                    if let Some(t) = v["data"]["title"]
                        .as_str()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                    {
                        pid_to_title.insert(pid, t.to_string());
                    }
                }
            }
        }
    }

    let mut out = Vec::new();
    let Ok(mut stmt) = db.prepare(
        "SELECT key, value FROM AsyncCache WHERE scope = 'achievements' AND key LIKE 'userStats_%'",
    ) else {
        return out;
    };
    let Ok(rows) = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
    else {
        return out;
    };

    for (key, val) in rows.flatten() {
        let Some(tid) = key.rsplit('_').next().filter(|s| !s.is_empty()) else {
            continue;
        };
        let Ok(arr) = serde_json::from_str::<Value>(&val) else {
            continue;
        };
        let Some(items) = arr.as_array() else {
            continue;
        };
        let mins = items
            .iter()
            .find(|item| item["name"].as_str() == Some("MinutesPlayed"))
            .and_then(|item| {
                item["value"]
                    .as_u64()
                    .or_else(|| item["value"].as_str().and_then(|s| s.parse::<u64>().ok()))
            })
            .unwrap_or(0);
        if mins == 0 {
            continue;
        }
        let pid = tid_to_pid.get(tid);
        let pfn = pid.and_then(|p| pid_to_pfn.get(p)).cloned();
        let title = pid.and_then(|p| pid_to_title.get(p)).cloned();
        out.push(ExternalPlaytime {
            store: Some("xbox".to_string()),
            raw_id: pfn.or_else(|| Some(tid.to_string())),
            title,
            seconds: mins.saturating_mul(60),
        });
    }
    out
}

// ---------------------------------------------------------------------------
// Playnite (`%APPDATA%\Playnite\library\games.db`, LiteDB BSON scan)
// ---------------------------------------------------------------------------

fn read_playnite_cached() -> Vec<ExternalPlaytime> {
    let Some(appdata) = env::var_os("APPDATA") else {
        return Vec::new();
    };
    let path = PathBuf::from(appdata).join(PLAYNITE_DB_REL);
    let (t, s) = file_meta_stamp(&path);
    if s == 0 {
        return Vec::new();
    }
    cached_read(&PLAYNITE_CACHE, Some((t, s)), || {
        fs::read(&path)
            .map(|bytes| parse_playnite_games_db(&bytes))
            .unwrap_or_default()
    })
}

/// Formats a 16-byte .NET `Guid` (stored by LiteDB as BSON Binary subtype 0x03/0x04)
/// into its canonical lowercase hyphenated UUID string.
fn dotnet_guid_to_string(b: &[u8]) -> Option<String> {
    if b.len() != 16 {
        return None;
    }
    let d1 = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    let d2 = u16::from_le_bytes([b[4], b[5]]);
    let d3 = u16::from_le_bytes([b[6], b[7]]);
    Some(format!(
        "{d1:08x}-{d2:04x}-{d3:04x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]
    ))
}

fn playnite_plugin_to_store(guid: &str) -> Option<&'static str> {
    match guid {
        "cb91dfc9-b977-43bf-8e70-55f46e410fab" => Some("steam"),
        "00000002-dbd1-46c6-b5d0-b1ba559d10e4" => Some("epic"),
        "aebe8b7c-6dc3-4a66-af31-e7375c6b5e9e" => Some("gog"),
        "85dd7072-2f20-4e76-a007-41035e390724" => Some("ea"),
        "7e4fbb5e-2ae3-48d4-8ba0-6b30e7a4e287" => Some("xbox"),
        "c2f038e5-8b92-4877-91f1-da9094155fc5" => Some("ubisoft"),
        "e3c26a3d-d695-4cb7-a769-5ff7612c7edd" => Some("battlenet"),
        "883c6371-3011-4090-9100-7d7a368a4d96" => Some("rockstar"),
        _ => None,
    }
}

fn read_i32_le(buf: &[u8], pos: usize) -> Option<i32> {
    let slice: [u8; 4] = buf.get(pos..pos + 4)?.try_into().ok()?;
    Some(i32::from_le_bytes(slice))
}

fn read_i64_le(buf: &[u8], pos: usize) -> Option<i64> {
    let slice: [u8; 8] = buf.get(pos..pos + 8)?.try_into().ok()?;
    Some(i64::from_le_bytes(slice))
}

/// Parses a single top-level BSON document at `start` in `buf`, extracting only
/// Playnite `Game` fields (`Name`, `GameId`, `Playtime`, `PluginId`).
fn parse_playnite_bson_doc(buf: &[u8], start: usize) -> Option<ExternalPlaytime> {
    let doc_len = read_i32_le(buf, start)?;
    if !(16..=262_144).contains(&doc_len) {
        return None;
    }
    let end_with_nul = start.checked_add(doc_len as usize)?;
    if end_with_nul > buf.len() || buf[end_with_nul - 1] != 0 {
        return None;
    }
    let end = end_with_nul - 1;
    let mut pos = start + 4;

    let mut name: Option<String> = None;
    let mut game_id: Option<String> = None;
    let mut plugin_store: Option<String> = None;
    let mut playtime: u64 = 0;

    while pos < end {
        let ftype = buf[pos];
        pos += 1;
        let nul_rel = buf[pos..end].iter().position(|&b| b == 0)?;
        let key = std::str::from_utf8(&buf[pos..pos + nul_rel]).ok()?;
        pos += nul_rel + 1;

        match ftype {
            0x01 => {
                // double
                pos = pos.checked_add(8)?;
            }
            0x02 => {
                // UTF-8 string (4-byte length including NUL terminator)
                let slen = read_i32_le(buf, pos)?;
                if slen < 1 {
                    return None;
                }
                let str_start = pos + 4;
                let str_end = str_start.checked_add(slen as usize)?;
                if str_end > end || buf[str_end - 1] != 0 {
                    return None;
                }
                if key == "Name" || key == "GameId" {
                    let s = String::from_utf8_lossy(&buf[str_start..str_end - 1])
                        .trim()
                        .to_string();
                    if !s.is_empty() {
                        if key == "Name" {
                            name = Some(s);
                        } else {
                            game_id = Some(s);
                        }
                    }
                }
                pos = str_end;
            }
            0x03 | 0x04 => {
                // embedded document / array (skip cleanly without descending into Links/etc.)
                let sub_len = read_i32_le(buf, pos)?;
                if sub_len < 5 {
                    return None;
                }
                pos = pos.checked_add(sub_len as usize)?;
            }
            0x05 => {
                // binary: 4-byte len + 1-byte subtype + data
                let blen = read_i32_le(buf, pos)?;
                if blen < 0 {
                    return None;
                }
                let data_start = pos + 5;
                let data_end = data_start.checked_add(blen as usize)?;
                if data_end > end {
                    return None;
                }
                if key == "PluginId" && blen == 16 {
                    if let Some(guid) = dotnet_guid_to_string(&buf[data_start..data_end]) {
                        plugin_store = playnite_plugin_to_store(&guid).map(str::to_string);
                    }
                }
                pos = data_end;
            }
            0x07 => {
                // ObjectId (12 bytes)
                pos = pos.checked_add(12)?;
            }
            0x08 => {
                // boolean (1 byte)
                pos = pos.checked_add(1)?;
            }
            0x09 => {
                // UTC datetime (8 bytes)
                pos = pos.checked_add(8)?;
            }
            0x0A => {
                // null (0 bytes)
            }
            0x10 => {
                // int32
                let val = read_i32_le(buf, pos)?;
                if key == "Playtime" && val > 0 {
                    playtime = val as u64;
                }
                pos = pos.checked_add(4)?;
            }
            0x11 | 0x12 => {
                // uint64 / int64
                let val = read_i64_le(buf, pos)?;
                if key == "Playtime" && val > 0 {
                    playtime = val as u64;
                }
                pos = pos.checked_add(8)?;
            }
            0x13 => {
                // decimal128 (16 bytes)
                pos = pos.checked_add(16)?;
            }
            _ => return None,
        }
        if pos > end {
            return None;
        }
    }

    if pos != end || playtime == 0 || (name.is_none() && game_id.is_none()) {
        return None;
    }

    Some(ExternalPlaytime {
        store: plugin_store,
        raw_id: game_id,
        title: name,
        seconds: playtime,
    })
}

pub(crate) fn parse_playnite_games_db(bytes: &[u8]) -> Vec<ExternalPlaytime> {
    const MARKER: &[u8] = b"\x05_id\x00";
    let mut out = Vec::new();
    if bytes.len() < 20 {
        return out;
    }
    let mut i = 4;
    while i + MARKER.len() <= bytes.len() {
        if &bytes[i..i + MARKER.len()] == MARKER {
            if let Some(entry) = parse_playnite_bson_doc(bytes, i - 4) {
                out.push(entry);
            }
            i += MARKER.len();
        } else {
            i += 1;
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Emulators: Ryujinx (`metadata.json`) & RetroArch (`.lrtl`)
// ---------------------------------------------------------------------------

/// Parses a duration formatted as `"HH:MM:SS"`, `"D.HH:MM:SS"`, or `"HH:MM:SS.fffffff"`.
pub(crate) fn parse_timespan_seconds(raw: &str) -> u64 {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return 0;
    }
    let mut parts = trimmed.split(':');
    let Some(first) = parts.next() else { return 0 };
    let Some(min_str) = parts.next() else { return 0 };
    let Some(sec_part) = parts.next() else { return 0 };

    let (days, hours) = match first.split_once('.') {
        Some((d, h)) => (
            d.parse::<u64>().unwrap_or(0),
            h.parse::<u64>().unwrap_or(0),
        ),
        None => (0, first.parse::<u64>().unwrap_or(0)),
    };
    let minutes = min_str.parse::<u64>().unwrap_or(0);
    let secs = sec_part
        .split('.')
        .next()
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);

    days.saturating_mul(86_400)
        .saturating_add(hours.saturating_mul(3_600))
        .saturating_add(minutes.saturating_mul(60))
        .saturating_add(secs)
}

fn read_ryujinx_playtimes() -> Vec<ExternalPlaytime> {
    let Some(appdata) = env::var_os("APPDATA") else {
        return Vec::new();
    };
    let games_dir = PathBuf::from(appdata).join("Ryujinx").join("games");
    read_ryujinx_from_dir(&games_dir)
}

pub(crate) fn read_ryujinx_from_dir(games_dir: &Path) -> Vec<ExternalPlaytime> {
    let Ok(entries) = fs::read_dir(games_dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let meta_path = entry.path().join("gui").join("metadata.json");
        let Ok(raw) = fs::read_to_string(&meta_path) else {
            continue;
        };
        let Ok(v) = serde_json::from_str::<Value>(&raw) else {
            continue;
        };
        let title = v["title"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("Unknown"))
            .map(str::to_string);
        let seconds = v["timespan_played"]
            .as_str()
            .map(parse_timespan_seconds)
            .unwrap_or(0)
            .max(v["time_played"].as_u64().unwrap_or(0));
        if seconds == 0 || title.is_none() {
            continue;
        }
        let raw_id = entry
            .file_name()
            .to_str()
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        out.push(ExternalPlaytime {
            store: None,
            raw_id,
            title,
            seconds,
        });
    }
    out
}

fn read_retroarch_playtimes() -> Vec<ExternalPlaytime> {
    let Some(appdata) = env::var_os("APPDATA") else {
        return Vec::new();
    };
    let logs_dir = PathBuf::from(appdata)
        .join("RetroArch")
        .join("playlists")
        .join("logs");
    read_retroarch_from_dir(&logs_dir)
}

pub(crate) fn read_retroarch_from_dir(logs_dir: &Path) -> Vec<ExternalPlaytime> {
    let Ok(entries) = fs::read_dir(logs_dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("lrtl") {
            continue;
        }
        let Ok(raw) = fs::read_to_string(&path) else {
            continue;
        };
        let Ok(v) = serde_json::from_str::<Value>(&raw) else {
            continue;
        };
        let seconds = v["runtime"]
            .as_str()
            .map(parse_timespan_seconds)
            .unwrap_or(0);
        if seconds == 0 {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let cleaned = strip_rom_tags(stem);
        if cleaned.is_empty() {
            continue;
        }
        out.push(ExternalPlaytime {
            store: None,
            raw_id: None,
            title: Some(cleaned),
            seconds,
        });
    }
    out
}

// ---------------------------------------------------------------------------
// Prism Launcher and MultiMC (`instance.cfg`)
// ---------------------------------------------------------------------------

fn read_prism_playtimes() -> Vec<ExternalPlaytime> {
    let Some(appdata) = env::var_os("APPDATA") else {
        return Vec::new();
    };
    ["PrismLauncher", "MultiMC"]
        .iter()
        .flat_map(|launcher| read_prism_from_dir(&PathBuf::from(&appdata).join(launcher).join("instances")))
        .collect()
}

/// Without a title: two instances may bear the same name, only the folder tells them apart.
pub(crate) fn read_prism_from_dir(instances: &Path) -> Vec<ExternalPlaytime> {
    let Ok(folders) = fs::read_dir(instances) else {
        return Vec::new();
    };
    folders
        .flatten()
        .filter_map(|folder| {
            let raw = fs::read(folder.path().join("instance.cfg")).ok()?;
            let seconds = String::from_utf8_lossy(&raw)
                .lines()
                .find_map(|line| line.trim().strip_prefix("totalTimePlayed=")?.trim().parse::<u64>().ok())
                .filter(|seconds| *seconds > 0)?;
            Some(ExternalPlaytime {
                store: Some("prism".to_string()),
                raw_id: Some(folder.file_name().to_str()?.to_string()),
                title: None,
                seconds,
            })
        })
        .collect()
}

fn strip_rom_tags(stem: &str) -> String {
    let mut out = String::with_capacity(stem.len());
    let mut depth_paren = 0usize;
    let mut depth_bracket = 0usize;
    for ch in stem.chars() {
        match ch {
            '(' => depth_paren += 1,
            ')' => depth_paren = depth_paren.saturating_sub(1),
            '[' => depth_bracket += 1,
            ']' => depth_bracket = depth_bracket.saturating_sub(1),
            _ if depth_paren == 0 && depth_bracket == 0 => out.push(ch),
            _ => {}
        }
    }
    out.trim().to_string()
}

// ---------------------------------------------------------------------------
// Title normalization & tiered matching
// ---------------------------------------------------------------------------

fn fold_char(c: char) -> Option<&'static str> {
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' => Some("a"),
        'ç' | 'Ç' => Some("c"),
        'è' | 'é' | 'ê' | 'ë' | 'È' | 'É' | 'Ê' | 'Ë' => Some("e"),
        'ì' | 'í' | 'î' | 'ï' | 'Ì' | 'Í' | 'Î' | 'Ï' => Some("i"),
        'ñ' | 'Ñ' => Some("n"),
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' | 'Ø' => Some("o"),
        'ù' | 'ú' | 'û' | 'ü' | 'Ù' | 'Ú' | 'Û' | 'Ü' => Some("u"),
        'ý' | 'ÿ' | 'Ý' => Some("y"),
        'œ' | 'Œ' => Some("oe"),
        'æ' | 'Æ' => Some("ae"),
        _ => None,
    }
}

/// Normalizes a game title for playtime matching: folds accents, strips trademark symbols and
/// safe platform/trial tags (`(Windows)`, `for Windows`, `Xbox One`, `(Trial)`), while keeping
/// sequel numbers (`2`, `22`, `26`, `27`, `5`, `V`, etc.) intact.
pub(crate) fn title_key(raw: &str) -> String {
    let mut s = raw
        .replace(['™', '®', '©'], " ")
        .trim()
        .to_string();
    // Strip trailing safe platform / trial qualifiers (case-insensitive) without ever touching numbers.
    const TRAILING_TAGS: &[&str] = &[
        "for windows",
        "(windows)",
        "windows edition",
        "windows 10 edition",
        "xbox one",
        "(trial)",
        "(pc)",
        "starter access",
    ];
    loop {
        let low = s.to_ascii_lowercase();
        let mut stripped = false;
        for tag in TRAILING_TAGS {
            if low.ends_with(tag) && s.len() > tag.len() {
                let cut = s.len() - tag.len();
                let before = &s[..cut];
                if before
                    .chars()
                    .last()
                    .is_some_and(|c| !c.is_ascii_alphanumeric())
                {
                    s = before
                        .trim_end_matches(|c: char| {
                            c.is_whitespace() || matches!(c, '-' | ':' | '–' | '—')
                        })
                        .to_string();
                    stripped = true;
                    break;
                }
            }
        }
        if !stripped {
            break;
        }
    }

    let mut key = String::with_capacity(s.len());
    for ch in s.chars() {
        if let Some(folded) = fold_char(ch) {
            key.push_str(folded);
        } else if ch.is_ascii_alphanumeric() {
            key.push(ch.to_ascii_lowercase());
        }
    }
    key
}

fn id_matches(game_store: &str, game_raw_id: &str, entry: &ExternalPlaytime) -> bool {
    let Some(entry_id) = entry.raw_id.as_deref().filter(|s| !s.is_empty()) else {
        return false;
    };
    if let Some(entry_store) = entry.store.as_deref() {
        if entry_store != game_store {
            return false;
        }
    }
    if entry_id.eq_ignore_ascii_case(game_raw_id) {
        return true;
    }
    if game_store == "xbox" {
        // Xbox PFN format: `<IdentityName>_<PublisherId>` vs Vesper's `xbox:<IdentityName>`
        let entry_ident = entry_id.split('_').next().unwrap_or(entry_id);
        let game_ident = game_raw_id.split('_').next().unwrap_or(game_raw_id);
        if !entry_ident.is_empty() && entry_ident.eq_ignore_ascii_case(game_ident) {
            return true;
        }
    }
    false
}

/// Matches collected external playtime records onto Vesper's installed library.
///
/// A record belongs to a game by its store ID, or by its normalized title whatever the store.
/// Each store keeps its own time: Fortnite on Epic also gets the hours of Fortnite on Xbox, apart.
/// Within one store, the longest time wins: GOG Galaxy and Playnite both report the hours of Epic.
pub(crate) fn match_playtimes(
    games: &[DetectedGame],
    entries: &[ExternalPlaytime],
) -> HashMap<String, StoreTimes> {
    let mut out = HashMap::new();
    if games.is_empty() || entries.is_empty() {
        return out;
    }

    // Pre-compute normalized titles for entries once.
    let prepared: Vec<(&ExternalPlaytime, String)> = entries
        .iter()
        .filter(|e| e.seconds > 0)
        .map(|e| {
            let tk = e.title.as_deref().map(title_key).unwrap_or_default();
            (e, tk)
        })
        .collect();

    for game in games {
        let game_raw_id = game
            .id
            .split_once(':')
            .map(|(_, rest)| rest)
            .unwrap_or(game.id.as_str());
        let game_tkey = title_key(&game.title);

        let mut times = StoreTimes::new();
        for (entry, entry_tkey) in &prepared {
            if id_matches(&game.store_id, game_raw_id, entry) {
                keep_longest(&mut times, &game.store_id, entry.seconds);
            } else if game_tkey.len() >= 2 && *entry_tkey == game_tkey {
                keep_longest(&mut times, entry.store.as_deref().unwrap_or(UNKNOWN_STORE), entry.seconds);
            }
        }
        if !times.is_empty() {
            out.insert(game.id.clone(), times);
        }
    }

    out
}

/// Times of the games that are not on this PC, under the id they would have once installed.
/// A record without a title is left out: nothing could be shown for it.
fn away_playtimes(games: &[DetectedGame], entries: &[ExternalPlaytime]) -> LauncherTimes {
    let installed: Vec<(&str, &str)> = games
        .iter()
        .map(|g| (g.store_id.as_str(), g.id.split_once(':').map_or(g.id.as_str(), |(_, rest)| rest)))
        .collect();
    let titles: HashSet<String> = games.iter().map(|g| title_key(&g.title)).collect();

    // Playnite also names the parts of an Epic game, left without a name above
    let nameless: HashSet<&str> = entries
        .iter()
        .filter(|e| e.title.is_none() && e.store.as_deref() == Some("epic"))
        .filter_map(|e| e.raw_id.as_deref())
        .collect();

    let mut out = LauncherTimes::default();
    for entry in entries.iter().filter(|e| e.seconds > 0) {
        let Some(title) = entry.title.as_deref().map(str::trim).filter(|t| !t.is_empty()) else {
            continue;
        };
        let Some(raw_id) = entry.raw_id.as_deref().filter(|id| !id.is_empty()) else {
            continue;
        };
        let key = title_key(title);
        if (key.len() >= 2 && titles.contains(&key)) || installed.iter().any(|(store, id)| id_matches(store, id, entry)) {
            continue;
        }
        let store = entry.store.as_deref().unwrap_or(UNKNOWN_STORE);
        if store == "epic" && nameless.contains(raw_id) {
            continue;
        }
        // `xbox:<IdentityName>`, without the publisher, as once installed
        let raw_id = if store == "xbox" { raw_id.split('_').next().unwrap_or(raw_id) } else { raw_id };
        let id = format!("{store}:{raw_id}");
        keep_longest(out.shops.entry(id.clone()).or_default(), store, entry.seconds);
        out.names.entry(id).or_insert_with(|| title.to_string());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stores::LaunchTarget;

    fn fake_game(id: &str, store_id: &str, title: &str) -> DetectedGame {
        DetectedGame {
            id: id.to_string(),
            store_id: store_id.to_string(),
            store_name: store_id.to_string(),
            title: title.to_string(),
            install_dir: String::new(),
            launch_target: LaunchTarget::Executable {
                path: String::new(),
                args: Vec::new(),
                working_dir: None,
            },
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
        }
    }

    fn temp_test_dir(tag: &str) -> PathBuf {
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = env::temp_dir().join(format!(
            "vesper_pt_test_{tag}_{}_{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn reads_galaxy_sqlite_playtimes_and_titles() {
        let dir = temp_test_dir("galaxy");
        let db_path = dir.join("galaxy-2.0.db");
        let conn = Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE GameTimes (userId INTEGER, releaseKey TEXT, minutesInGame INTEGER);
             CREATE TABLE GamePieceTypes (id INTEGER, type TEXT);
             CREATE TABLE GamePieces (releaseKey TEXT, gamePieceTypeId INTEGER, value TEXT);
             INSERT INTO GamePieceTypes VALUES (1, 'title'), (2, 'originalTitle');
             INSERT INTO GameTimes VALUES (1, 'epic_Fortnite', 1200);
             INSERT INTO GameTimes VALUES (1, 'xboxone_558797228', 600);
             INSERT INTO GameTimes VALUES (1, 'origin_Origin.OFR.1', 0);
             INSERT INTO GamePieces VALUES ('epic_Fortnite', 1, '{\"title\":\"Fortnite\"}');
             INSERT INTO GamePieces VALUES ('xboxone_558797228', 2, '{\"title\":\"Rocket League\"}');",
        )
        .unwrap();
        drop(conn);

        let entries = read_galaxy_from_dir(&dir);
        assert_eq!(entries.len(), 2);
        let fn_entry = entries
            .iter()
            .find(|e| e.raw_id.as_deref() == Some("Fortnite"))
            .unwrap();
        assert_eq!(fn_entry.store.as_deref(), Some("epic"));
        assert_eq!(fn_entry.title.as_deref(), Some("Fortnite"));
        assert_eq!(fn_entry.seconds, 1200 * 60);

        let rl_entry = entries
            .iter()
            .find(|e| e.raw_id.as_deref() == Some("558797228"))
            .unwrap();
        assert_eq!(rl_entry.store.as_deref(), Some("xbox"));
        assert_eq!(rl_entry.title.as_deref(), Some("Rocket League"));
        assert_eq!(rl_entry.seconds, 600 * 60);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn reads_xbox_async_cache_minutes_played() {
        let dir = temp_test_dir("xbox");
        let db_path = dir.join("AsyncCache.db");
        let conn = Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE AsyncCache (scope TEXT, scopeVersion INTEGER, key TEXT, value TEXT);
             INSERT INTO AsyncCache VALUES ('product_altid_titleid', 1, '2030093255', '{\"data\":\"9NNX1VVR3KNQ\"}');
             INSERT INTO AsyncCache VALUES ('product_altid_pfn', 1, 'Microsoft.624F8B84B80_8wekyb3d8bbwe', '{\"data\":\"9NNX1VVR3KNQ\"}');
             INSERT INTO AsyncCache VALUES ('product_summary', 1, '9NNX1VVR3KNQ', '{\"data\":{\"title\":\"Forza Horizon 5\"}}');
             INSERT INTO AsyncCache VALUES ('achievements', 1, 'userStats_2535_2030093255', '[{\"name\":\"MinutesPlayed\",\"value\":\"1586\"}]');",
        )
        .unwrap();
        drop(conn);

        let entries = read_xbox_cache_from_dir(&dir);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].store.as_deref(), Some("xbox"));
        assert_eq!(
            entries[0].raw_id.as_deref(),
            Some("Microsoft.624F8B84B80_8wekyb3d8bbwe")
        );
        assert_eq!(entries[0].title.as_deref(), Some("Forza Horizon 5"));
        assert_eq!(entries[0].seconds, 1586 * 60);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn parses_playnite_bson_game_document_without_link_name_collision() {
        // Build a synthetic BSON document matching Playnite's Game schema, including a nested
        // `Links` array with a `Name` field that must NOT overwrite the top-level game `Name`.
        let mut body = Vec::new();
        // _id (binary 16 bytes)
        body.push(0x05);
        body.extend_from_slice(b"_id\0");
        body.extend_from_slice(&16i32.to_le_bytes());
        body.push(0x03);
        body.extend_from_slice(&[1u8; 16]);
        // Name: "Among Us"
        body.push(0x02);
        body.extend_from_slice(b"Name\0");
        body.extend_from_slice(&9i32.to_le_bytes());
        body.extend_from_slice(b"Among Us\0");
        // GameId: "963137e4c29d4c79a81323b8fab03a40"
        let gid = b"963137e4c29d4c79a81323b8fab03a40\0";
        body.push(0x02);
        body.extend_from_slice(b"GameId\0");
        body.extend_from_slice(&(gid.len() as i32).to_le_bytes());
        body.extend_from_slice(gid);
        // Embedded subdoc `Links` containing another `Name` = "Google Play"
        let mut sub = Vec::new();
        sub.push(0x02);
        sub.extend_from_slice(b"Name\0");
        sub.extend_from_slice(&12i32.to_le_bytes());
        sub.extend_from_slice(b"Google Play\0");
        let sub_len = (4 + sub.len() + 1) as i32;
        body.push(0x03);
        body.extend_from_slice(b"Links\0");
        body.extend_from_slice(&sub_len.to_le_bytes());
        body.extend_from_slice(&sub);
        body.push(0x00);
        // Playtime (int64): 247570 seconds
        body.push(0x12);
        body.extend_from_slice(b"Playtime\0");
        body.extend_from_slice(&247_570i64.to_le_bytes());
        // PluginId: Epic Games GUID 00000002-dbd1-46c6-b5d0-b1ba559d10e4 (.NET byte order)
        body.push(0x05);
        body.extend_from_slice(b"PluginId\0");
        body.extend_from_slice(&16i32.to_le_bytes());
        body.push(0x03);
        body.extend_from_slice(&[
            0x02, 0x00, 0x00, 0x00, 0xd1, 0xdb, 0xc6, 0x46, 0xb5, 0xd0, 0xb1, 0xba, 0x55, 0x9d,
            0x10, 0xe4,
        ]);

        let doc_len = (4 + body.len() + 1) as i32;
        let mut blob = vec![0u8; 32]; // random page header noise before the doc
        blob.extend_from_slice(&doc_len.to_le_bytes());
        blob.extend_from_slice(&body);
        blob.push(0x00);
        blob.extend_from_slice(&[0u8; 16]);

        let parsed = parse_playnite_games_db(&blob);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].title.as_deref(), Some("Among Us"));
        assert_eq!(
            parsed[0].raw_id.as_deref(),
            Some("963137e4c29d4c79a81323b8fab03a40")
        );
        assert_eq!(parsed[0].store.as_deref(), Some("epic"));
        assert_eq!(parsed[0].seconds, 247_570);
    }

    #[test]
    fn parses_ryujinx_and_retroarch_durations() {
        assert_eq!(parse_timespan_seconds("00:00:29"), 29);
        assert_eq!(parse_timespan_seconds("12:34:56.7890123"), 12 * 3600 + 34 * 60 + 56);
        assert_eq!(parse_timespan_seconds("2.03:04:05"), 2 * 86_400 + 3 * 3600 + 4 * 60 + 5);
        assert_eq!(strip_rom_tags("Pokemon SoulSilver (Europe) (Fr) [b]"), "Pokemon SoulSilver");

        let dir = temp_test_dir("emu");
        let ryu_meta = dir.join("0100152000022000").join("gui");
        fs::create_dir_all(&ryu_meta).unwrap();
        fs::write(
            ryu_meta.join("metadata.json"),
            r#"{"title":"Mario Kart 8 Deluxe","timespan_played":"05:30:00"}"#,
        )
        .unwrap();
        let ryu = read_ryujinx_from_dir(&dir);
        assert_eq!(ryu.len(), 1);
        assert_eq!(ryu[0].title.as_deref(), Some("Mario Kart 8 Deluxe"));
        assert_eq!(ryu[0].seconds, 5 * 3600 + 30 * 60);

        let ra_dir = temp_test_dir("ra");
        fs::write(
            ra_dir.join("Super Mario 64 (USA).lrtl"),
            r#"{"runtime": "01:15:10"}"#,
        )
        .unwrap();
        let ra = read_retroarch_from_dir(&ra_dir);
        assert_eq!(ra.len(), 1);
        assert_eq!(ra[0].title.as_deref(), Some("Super Mario 64"));
        assert_eq!(ra[0].seconds, 3600 + 15 * 60 + 10);

        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&ra_dir);
    }

    #[test]
    fn matching_keeps_stores_apart_takes_max_and_never_confuses_sequels() {
        let games = vec![
            fake_game("epic:Fortnite", "epic", "Fortnite"),
            fake_game("xbox:Microsoft.MinecraftUWP", "xbox", "Minecraft"),
            fake_game("steam:2322010", "steam", "God of War Ragnarök"),
            fake_game("manual:mario", "manual", "Mario Kart 8 Deluxe"),
        ];
        let entries = vec![
            // Fortnite on Epic (2 sources: Galaxy + Playnite) AND on Xbox (larger, different store)
            ExternalPlaytime {
                store: Some("epic".into()),
                raw_id: Some("Fortnite".into()),
                title: Some("Fortnite".into()),
                seconds: 1000,
            },
            ExternalPlaytime {
                store: Some("epic".into()),
                raw_id: Some("Fortnite".into()),
                title: Some("Fortnite".into()),
                seconds: 2500,
            },
            ExternalPlaytime {
                store: Some("xbox".into()),
                raw_id: Some("267695549".into()),
                title: Some("Fortnite".into()),
                seconds: 9999,
            },
            // Minecraft Xbox PFN match
            ExternalPlaytime {
                store: Some("xbox".into()),
                raw_id: Some("Microsoft.MinecraftUWP_8wekyb3d8bbwe".into()),
                title: Some("Minecraft for Windows".into()),
                seconds: 13_140,
            },
            // God of War (2018) must NOT match God of War Ragnarök
            ExternalPlaytime {
                store: Some("steam".into()),
                raw_id: Some("1593500".into()),
                title: Some("God of War".into()),
                seconds: 75_000,
            },
            // Ryujinx fallback for manual / emulated game
            ExternalPlaytime {
                store: None,
                raw_id: Some("0100152000022000".into()),
                title: Some("Mario Kart 8 Deluxe".into()),
                seconds: 19_800,
            },
        ];

        let matched = match_playtimes(&games, &entries);
        let times = |list: &[(&str, u64)]| -> StoreTimes {
            list.iter().map(|(store, seconds)| (store.to_string(), *seconds)).collect()
        };
        // Epic known twice: the longest. Xbox stays apart, to be added.
        assert_eq!(matched.get("epic:Fortnite"), Some(&times(&[("epic", 2500), ("xbox", 9999)])));
        // Xbox PFN prefix match works.
        assert_eq!(matched.get("xbox:Microsoft.MinecraftUWP"), Some(&times(&[("xbox", 13_140)])));
        // Sequel is NOT polluted by the previous game.
        assert_eq!(matched.get("steam:2322010"), None);
        // An emulator does not say which store: kept as unknown.
        assert_eq!(matched.get("manual:mario"), Some(&times(&[("other", 19_800)])));
    }

    #[test]
    fn a_game_that_is_not_installed_keeps_its_name_and_its_time() {
        let entry = |store: Option<&str>, id: Option<&str>, title: Option<&str>, seconds| ExternalPlaytime {
            store: store.map(str::to_string),
            raw_id: id.map(str::to_string),
            title: title.map(str::to_string),
            seconds,
        };
        let games = [
            fake_game("epic:Fortnite", "epic", "Fortnite"),
            fake_game("xbox:Microsoft.MinecraftUWP", "xbox", "Minecraft for Windows"),
        ];
        let found = away_playtimes(
            &games,
            &[
                entry(Some("epic"), Some("be23"), Some("Marvel's Spider-Man Remastered"), 107_640),
                // GOG Galaxy or Playnite know the same hours
                entry(Some("epic"), Some("be23"), Some("Marvel’s Spider-Man Remastered"), 90_000),
                entry(Some("xbox"), Some("Studio.Pentiment_8wekyb3d8bbwe"), Some("Pentiment"), 7200),
                entry(None, Some("0100"), Some("Mario Kart 8 Deluxe"), 600),
                // On this PC: by its id, or by its name in another store
                entry(Some("xbox"), Some("Microsoft.MinecraftUWP_8wekyb3d8bbwe"), Some("Minecraft"), 600),
                entry(Some("xbox"), Some("267695549"), Some("Fortnite"), 600),
                // Nothing to show
                entry(Some("epic"), Some("afdb"), None, 4000),
                entry(Some("epic"), Some("afdb"), Some("Fortnite Battle Royale"), 4000),
                entry(Some("epic"), None, Some("Sans numéro"), 4000),
                entry(Some("epic"), Some("never"), Some("Jamais lancé"), 0),
            ],
        );
        assert_eq!(found.shops.len(), 3);
        assert_eq!(found.names.len(), 3);
        assert_eq!(found.shops["epic:be23"], StoreTimes::from([("epic".to_string(), 107_640)]));
        assert_eq!(found.names["epic:be23"], "Marvel's Spider-Man Remastered");
        assert_eq!(found.names["xbox:Studio.Pentiment"], "Pentiment");
        assert_eq!(found.shops["other:0100"], StoreTimes::from([("other".to_string(), 600)]));
    }

    #[test]
    fn the_parts_of_an_epic_game_are_not_games() {
        let dir = temp_test_dir("epic-addon");
        let prod = dir.join("cache").join("prod");
        fs::create_dir_all(prod.join("account").join("a")).unwrap();
        fs::write(
            prod.join("account").join("a").join("playtime-cache.json"),
            r#"{"items":[{"artifactId":"Fortnite","totalTime":9000},{"artifactId":"br","totalTime":4000}]}"#,
        )
        .unwrap();
        fs::write(
            prod.join("catalog-cache.json"),
            r#"{"items":{"x":{"item":{"title":"Fortnite","categories":[{"path":"games"}],"releaseInfo":[{"appId":"Fortnite"}]}},
                "y":{"item":{"title":"Fortnite Battle Royale","categories":[{"path":"addons"}],"mainGameItem":{"id":"x"},"releaseInfo":[{"appId":"br"}]}}}}"#,
        )
        .unwrap();
        let found = away_playtimes(&[], &read_epic_from_dir(&dir));
        assert_eq!(found.names, HashMap::from([("epic:Fortnite".to_string(), "Fortnite".to_string())]));
        assert_eq!(found.shops.len(), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn steam_hours_reach_the_copy_of_another_store() {
        let steam = HashMap::from([("steam:252950".to_string(), 7200), ("steam:10".to_string(), 60)]);
        let names = HashMap::from([("252950".to_string(), "Rocket League®".to_string())]);
        let games = vec![fake_game("epic:Sugar", "epic", "Rocket League")];
        let matched = match_playtimes(&games, &steam_entries(&steam, &names));
        assert_eq!(matched["epic:Sugar"], StoreTimes::from([("steam".to_string(), 7200)]));
        assert_eq!(matched.len(), 1);
    }

    #[test]
    fn reads_epic_times_of_every_account_with_their_names() {
        let dir = temp_test_dir("epic");
        let prod = dir.join("cache").join("prod");
        for (account, time) in [("a", 7200), ("b", 60)] {
            let folder = prod.join("account").join(account);
            fs::create_dir_all(&folder).unwrap();
            let raw = format!(r#"{{"items":[{{"artifactId":"Sugar","totalTime":{time}}},{{"artifactId":"Never","totalTime":0}}]}}"#);
            fs::write(folder.join("playtime-cache.json"), raw).unwrap();
        }
        fs::create_dir_all(prod.join("account").join("empty")).unwrap();
        // Without the catalogue, the ids are enough for the games of Epic
        assert!(read_epic_from_dir(&dir).iter().all(|e| e.title.is_none()));
        fs::write(
            prod.join("catalog-cache.json"),
            r#"{"items":{"x":{"item":{"title":"Rocket League","releaseInfo":[{"appId":"Sugar"}]}}}}"#,
        )
        .unwrap();
        let entries = read_epic_from_dir(&dir);
        assert_eq!(entries.len(), 2);
        assert!(entries.iter().all(|e| e.title.as_deref() == Some("Rocket League")));
        let games = vec![fake_game("epic:Sugar", "epic", "Rocket League")];
        assert_eq!(match_playtimes(&games, &entries)["epic:Sugar"]["epic"], 7200);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn reads_prism_times_by_folder() {
        let dir = temp_test_dir("prism");
        for (folder, cfg) in [
            ("26.3", "[General]\r\nname=26.3\r\nlastTimePlayed=168\r\ntotalTimePlayed=234\r\n"),
            ("new", "name=26.3\ntotalTimePlayed=0\n"),
        ] {
            fs::create_dir_all(dir.join(folder)).unwrap();
            fs::write(dir.join(folder).join("instance.cfg"), cfg).unwrap();
        }
        let games = vec![
            fake_game("prism:26.3", "prism", "Minecraft 26.3"),
            fake_game("prism:new", "prism", "Minecraft 26.3"),
        ];
        let matched = match_playtimes(&games, &read_prism_from_dir(&dir));
        assert_eq!(matched.len(), 1);
        assert_eq!(matched["prism:26.3"]["prism"], 234);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    #[ignore = "shows the times found on this PC; read-only"]
    fn times_on_this_pc() {
        let games = vec![
            fake_game("epic:Fortnite", "epic", "Fortnite"),
            fake_game("epic:Sugar", "epic", "Rocket League"),
            fake_game("epic:9d2d0eb64d5c44529cece33fe2a46482", "epic", "Grand Theft Auto V"),
            fake_game("ubisoft:5d20614c", "ubisoft", "Trackmania"),
            fake_game("prism:26.3", "prism", "Minecraft 26.3"),
        ];
        let found = collect_launcher_playtimes(&games);
        for game in &games {
            println!("{}: {:?}", game.title, found.shops.get(&game.id));
        }
        println!("Not on this PC:");
        for (id, title) in &found.names {
            println!("{title} ({id}): {:?}", found.shops[id]);
        }
    }
}
