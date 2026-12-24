//! Steam games that are owned but not installed, without any key or account to give.
//!
//! Steam keeps the licences of the account in `appcache/packageinfo.vdf`, and one folder of pictures per
//! game of its library in `appcache/librarycache`. An app found in both belongs to the library; the public
//! catalogue then gives its name and tells games from tools, soundtracks and add-ons.

use super::steam::{
    find_steam_cover, is_excluded_steam_tool, locate_steam_root, parse_binary_vdf_map,
    BinaryVdfValue,
};
use crate::settings::{data_dir, write_atomic};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const DAY: u64 = 24 * 3600;
/// Names hardly ever change; an app missing from the catalogue may come back.
const KEEP: u64 = 180 * DAY;
const KEEP_NOTHING: u64 = 30 * DAY;
const BATCH: usize = 100;
/// `EStoreItemType`: 0 is a game; demos, add-ons, software, videos… have their own numbers
const TYPE_GAME: i64 = 0;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OwnedGame {
    /// Same id as once installed: `steam:620`
    pub id: String,
    pub store_id: &'static str,
    pub store_name: &'static str,
    pub title: String,
    pub cover_data_url: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct CatalogueEntry {
    name: String,
    game: bool,
    checked: u64,
}

/// Answers of the catalogue, kept on this PC.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Catalogue {
    language: String,
    apps: HashMap<u32, CatalogueEntry>,
}

/// One request at a time: two would ask the same names.
static ASKING: Mutex<()> = Mutex::new(());

fn packages_file(steam_root: &Path) -> PathBuf {
    steam_root.join("appcache").join("packageinfo.vdf")
}

/// Apps of every licence in `packageinfo.vdf`. Keeps what was read before anything unexpected.
fn licensed_apps(bytes: &[u8]) -> HashSet<u32> {
    let mut apps = HashSet::new();
    let word = |pos: usize| -> Option<u32> {
        Some(u32::from_le_bytes(bytes.get(pos..pos + 4)?.try_into().ok()?))
    };
    // SHA-1 of the record, change number, then an access token since 2020
    let header = match word(0) {
        Some(0x0656_5527) => 20 + 4,
        Some(0x0656_5528) => 20 + 4 + 8,
        _ => return apps,
    };
    let mut pos = 8;
    while word(pos).is_some_and(|package| package != u32::MAX) {
        pos += 4 + header;
        if pos >= bytes.len() {
            break;
        }
        let Some(record) = parse_binary_vdf_map(bytes, &mut pos, 0) else {
            break;
        };
        for (_, package) in &record {
            let BinaryVdfValue::Map(fields) = package else {
                continue;
            };
            for (name, value) in fields {
                if let ("appids", BinaryVdfValue::Map(ids)) = (name.as_str(), value) {
                    apps.extend(ids.iter().filter_map(|(_, id)| match id {
                        BinaryVdfValue::U32(id) => Some(*id),
                        _ => None,
                    }));
                }
            }
        }
    }
    apps
}

/// Apps Steam has pictures of: `librarycache/620/` today, `librarycache/620_….jpg` before.
fn library_apps(steam_root: &Path) -> HashSet<u32> {
    fs::read_dir(steam_root.join("appcache").join("librarycache"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().to_str()?.split('_').next()?.parse().ok())
        .collect()
}

fn owned_apps(steam_root: &Path) -> BTreeSet<u32> {
    let Ok(bytes) = fs::read(packages_file(steam_root)) else {
        return BTreeSet::new();
    };
    let library = library_apps(steam_root);
    licensed_apps(&bytes)
        .into_iter()
        .filter(|app| library.contains(app))
        .collect()
}

impl Catalogue {
    fn path() -> PathBuf {
        data_dir().join("steam-catalogue.json")
    }

    fn load() -> Self {
        fs::read_to_string(Self::path())
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default()
    }

    fn save(&self) {
        if let Ok(json) = serde_json::to_string(self) {
            let _ = write_atomic(&Self::path(), &json);
        }
    }

    /// Apps to ask about, never asked or too long ago.
    fn missing(&self, owned: &BTreeSet<u32>, now: u64) -> Vec<u32> {
        owned
            .iter()
            .copied()
            .filter(|app| {
                self.apps.get(app).is_none_or(|known| {
                    let keep = if known.name.is_empty() { KEEP_NOTHING } else { KEEP };
                    now >= known.checked + keep
                })
            })
            .collect()
    }

    fn learn(&mut self, asked: &[u32], answer: &Value, now: u64) {
        let Some(items) = answer["response"]["store_items"].as_array() else {
            return;
        };
        for &app in asked {
            let item = items
                .iter()
                .find(|item| item["id"].as_u64() == Some(u64::from(app)));
            let name = item
                .filter(|item| item["success"].as_i64() == Some(1))
                .and_then(|item| item["name"].as_str())
                .unwrap_or_default()
                .trim();
            self.apps.insert(
                app,
                CatalogueEntry {
                    name: name.to_string(),
                    game: !name.is_empty()
                        && item.is_some_and(|item| item["type"].as_i64() == Some(TYPE_GAME)),
                    checked: now,
                },
            );
        }
    }
}

/// App number -> name, for the games already asked about. Never goes online.
pub(crate) fn known_names() -> HashMap<String, String> {
    Catalogue::load()
        .apps
        .into_iter()
        .filter(|(_, known)| known.game)
        .map(|(app, known)| (app.to_string(), known.name))
        .collect()
}

/// Only app numbers are sent, never the account.
fn catalogue_url(apps: &[u32], language: &str, country: &str) -> String {
    let ids: Vec<Value> = apps
        .iter()
        .map(|app| serde_json::json!({ "appid": app }))
        .collect();
    let request = serde_json::json!({
        "ids": ids,
        "context": { "language": language, "country_code": country },
        "data_request": {},
    });
    format!(
        "https://api.steampowered.com/IStoreBrowseService/GetItems/v1?input_json={}",
        crate::covers::url_encode(&request.to_string())
    )
}

/// Games of the Steam library, installed or not. Slow the first time: never on the main thread.
/// Without internet, only those already named are returned.
pub fn games() -> Vec<OwnedGame> {
    let Some(root) = locate_steam_root() else {
        return Vec::new();
    };
    let owned = owned_apps(&root);
    if owned.is_empty() {
        return Vec::new();
    }
    let _asking = ASKING.lock().unwrap_or_else(|e| e.into_inner());
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let language = crate::official::current_language();
    let before = Catalogue::load();
    let mut catalogue = if before.language == language {
        before.clone()
    } else {
        Catalogue {
            language: language.to_string(),
            apps: HashMap::new(),
        }
    };

    let missing = catalogue.missing(&owned, now);
    if !missing.is_empty() {
        let agent: ureq::Agent = crate::http::client()
            .timeout_global(Some(Duration::from_secs(10)))
            .build()
            .into();
        let (steam_language, country, _, _) = crate::official::locale_api_params();
        for batch in missing.chunks(BATCH) {
            let url = catalogue_url(batch, steam_language, country);
            let Ok(answer) = crate::official::get_json(&agent, &url) else {
                break;
            };
            catalogue.learn(batch, &answer, now);
        }
        if !catalogue.apps.is_empty() {
            catalogue.save();
        }
    }

    owned
        .iter()
        .filter_map(|app| {
            // Still in the previous language when the catalogue could not be reached
            let known = catalogue.apps.get(app).or_else(|| before.apps.get(app))?;
            let appid = app.to_string();
            if !known.game || is_excluded_steam_tool(&appid, &known.name) {
                return None;
            }
            Some(OwnedGame {
                id: format!("steam:{appid}"),
                store_id: "steam",
                store_name: "Steam",
                title: known.name.clone(),
                cover_data_url: find_steam_cover(&root, &appid)
                    .and_then(|path| crate::artwork_protocol::game_art_url(&path, crate::covers::ArtKind::Poster)),
            })
        })
        .collect()
}

/// Opens the installation window of Steam, which asks where to put the game.
pub fn install_uri(game_id: &str) -> Result<String, String> {
    game_id
        .strip_prefix("steam:")
        .filter(|app| app.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|app| app.parse::<u32>().ok())
        .map(|app| format!("steam://install/{app}"))
        .ok_or_else(|| tr!("Ce jeu ne peut pas être installé depuis Vesper."))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn string(out: &mut Vec<u8>, text: &str) {
        out.extend(text.as_bytes());
        out.push(0);
    }

    /// One licence, as Steam writes it
    fn package(id: u32, apps: &[u32], token: bool) -> Vec<u8> {
        let mut out = id.to_le_bytes().to_vec();
        out.extend([7u8; 20]);
        out.extend(42u32.to_le_bytes());
        if token {
            out.extend(99u64.to_le_bytes());
        }
        out.push(0);
        string(&mut out, &id.to_string());
        out.push(2);
        string(&mut out, "packageid");
        out.extend(id.to_le_bytes());
        out.push(10);
        string(&mut out, "somedate");
        out.extend(1u64.to_le_bytes());
        out.push(0);
        string(&mut out, "appids");
        for (i, app) in apps.iter().enumerate() {
            out.push(2);
            string(&mut out, &i.to_string());
            out.extend(app.to_le_bytes());
        }
        // End of appids, of the package, of the record
        out.extend([8, 8, 8]);
        out
    }

    fn file(magic: u32, packages: &[Vec<u8>]) -> Vec<u8> {
        let mut out = magic.to_le_bytes().to_vec();
        out.extend(1u32.to_le_bytes());
        packages.iter().for_each(|p| out.extend(p));
        out.extend(u32::MAX.to_le_bytes());
        out
    }

    #[test]
    fn reads_the_apps_of_every_licence() {
        let new = file(
            0x0656_5528,
            &[package(1, &[620, 400], true), package(2, &[620, 730], true)],
        );
        assert_eq!(licensed_apps(&new), HashSet::from([620, 400, 730]));
        let old = file(0x0656_5527, &[package(1, &[10], false)]);
        assert_eq!(licensed_apps(&old), HashSet::from([10]));
    }

    #[test]
    fn a_cut_or_unknown_file_never_breaks_the_library() {
        let whole = file(
            0x0656_5528,
            &[package(1, &[620], true), package(2, &[730], true)],
        );
        // What was read before the cut is kept
        assert_eq!(licensed_apps(&whole[..whole.len() - 30]), HashSet::from([620]));
        assert!(licensed_apps(&file(0x0656_5599, &[package(1, &[620], true)])).is_empty());
        assert!(licensed_apps(b"").is_empty());
        for cut in 0..whole.len() {
            licensed_apps(&whole[..cut]);
        }
    }

    #[test]
    fn owned_means_licensed_and_in_the_library() {
        let root = std::env::temp_dir().join(format!("vesper-owned-{}", std::process::id()));
        let cache = root.join("appcache").join("librarycache");
        for app in ["620", "999", "assets"] {
            fs::create_dir_all(cache.join(app)).unwrap();
        }
        fs::write(cache.join("730_library_600x900.jpg"), b"x").unwrap();
        fs::write(
            root.join("appcache").join("packageinfo.vdf"),
            file(0x0656_5528, &[package(1, &[620, 400, 730], true)]),
        )
        .unwrap();
        let owned = owned_apps(&root);
        fs::remove_dir_all(&root).unwrap();
        // 400 is not in the library, 999 has no licence
        assert_eq!(owned, BTreeSet::from([620, 730]));
    }

    #[test]
    fn the_catalogue_tells_games_from_the_rest() {
        let answer = serde_json::json!({"response": {"store_items": [
            {"id": 620, "appid": 620, "success": 1, "type": 0, "name": "Portal 2"},
            {"id": 2138330, "appid": 2138330, "success": 1, "type": 4, "name": "Phantom Liberty"},
            {"id": 480, "appid": 0, "success": 15},
        ]}});
        let mut catalogue = Catalogue::default();
        catalogue.learn(&[620, 2138330, 480, 7], &answer, 1000);
        assert!(catalogue.apps[&620].game);
        assert_eq!(catalogue.apps[&620].name, "Portal 2");
        assert!(!catalogue.apps[&2138330].game);
        // Withdrawn from sale, or left out of the answer: known, and not asked at every start
        assert!(!catalogue.apps[&480].game && !catalogue.apps[&7].game);
        assert_eq!(catalogue.missing(&BTreeSet::from([480, 620, 8]), 1000 + DAY), [8]);
        assert_eq!(
            catalogue.missing(&BTreeSet::from([480, 620]), 1000 + 31 * DAY),
            [480]
        );
    }

    #[test]
    fn an_answer_without_items_is_not_learnt() {
        let mut catalogue = Catalogue::default();
        catalogue.learn(&[620], &serde_json::json!({"error": "busy"}), 1000);
        assert!(catalogue.apps.is_empty());
    }

    #[test]
    fn asks_nothing_but_app_numbers() {
        let url = catalogue_url(&[620, 730], "french", "FR");
        assert!(url.starts_with("https://api.steampowered.com/IStoreBrowseService/GetItems/v1?input_json="));
        assert!(url.contains("620") && url.contains("730") && url.contains("french"));
    }

    #[test]
    fn install_link_accepts_only_steam_games() {
        assert_eq!(install_uri("steam:620").unwrap(), "steam://install/620");
        for bad in ["steam:", "steam:62a", "epic:620", "steam:620/../x", "620", "steam:99999999999"] {
            assert!(install_uri(bad).is_err(), "{bad}");
        }
    }

    #[test]
    #[ignore = "reads the real Steam library of this PC; read-only"]
    fn real_pc_owned_games() {
        let root = locate_steam_root().unwrap();
        let licensed = licensed_apps(&fs::read(packages_file(&root)).unwrap());
        println!("{} apps licensed, {} in the library", licensed.len(), owned_apps(&root).len());
        assert!(!owned_apps(&root).is_empty());
    }
}
