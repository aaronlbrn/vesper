//! Heroic Games Launcher connector (`%APPDATA%\heroic`).
//!
//! Reads installed games from Heroic's Legendary (Epic), GOG, and Nile (Amazon) JSON manifests.
//! Registered after native Epic, GOG, and Amazon connectors in `stores::registered_connectors()`
//! so `drop_resold_games` prevents duplicates when the same install directory is already detected.

use super::launcher_common::{clean_title, installed_game, native_dir, title_from_dir};
use super::{DetectedGame, LaunchTarget, StoreConnector};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

pub struct HeroicConnector;

impl StoreConnector for HeroicConnector {
    fn id(&self) -> &'static str {
        "heroic"
    }

    fn name(&self) -> &'static str {
        "Heroic"
    }

    fn scan(&self) -> Vec<DetectedGame> {
        let Some(appdata) = env::var_os("APPDATA") else {
            return Vec::new();
        };
        let heroic_root = PathBuf::from(appdata).join("heroic");
        scan_heroic_root(&heroic_root)
    }
}

pub(crate) fn scan_heroic_root(root: &Path) -> Vec<DetectedGame> {
    if !root.is_dir() {
        return Vec::new();
    }

    let mut seen_ids = HashSet::new();
    let mut games = Vec::new();

    scan_legendary(root, &mut seen_ids, &mut games);
    scan_gog(root, &mut seen_ids, &mut games);
    scan_nile(root, &mut seen_ids, &mut games);

    games
}

fn push_heroic_game(
    runner: &str,
    app_id: &str,
    raw_title: Option<&str>,
    raw_install_path: &str,
    seen_ids: &mut HashSet<String>,
    games: &mut Vec<DetectedGame>,
) {
    let app_id = app_id.trim();
    let install_dir = native_dir(raw_install_path);
    if app_id.is_empty() || install_dir.is_empty() || !Path::new(&install_dir).is_dir() {
        return;
    }

    let key = format!("{runner}_{app_id}");
    if !seen_ids.insert(key.clone()) {
        return;
    }

    let title = raw_title
        .map(clean_title)
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| title_from_dir(&install_dir));

    games.push(installed_game(
        "heroic",
        "Heroic",
        &key,
        title,
        install_dir,
        LaunchTarget::ProtocolUri {
            uri: format!("heroic://launch/{runner}/{app_id}"),
        },
    ));
}

fn scan_legendary(root: &Path, seen_ids: &mut HashSet<String>, games: &mut Vec<DetectedGame>) {
    let path = root
        .join("legendaryConfig")
        .join("legendary")
        .join("installed.json");
    let Ok(raw) = fs::read_to_string(path) else {
        return;
    };
    let Ok(Value::Object(map)) = serde_json::from_str::<Value>(&raw) else {
        return;
    };

    for (app_name, entry) in map {
        if entry["is_dlc"].as_bool().unwrap_or(false) {
            continue;
        }
        let Some(install_path) = entry["install_path"].as_str() else {
            continue;
        };
        let title = entry["title"].as_str();
        push_heroic_game("legendary", &app_name, title, install_path, seen_ids, games);
    }
}

fn load_gog_library_titles(root: &Path) -> HashMap<String, String> {
    let mut titles = HashMap::new();
    let path = root.join("store_cache").join("gog_library.json");
    let Ok(raw) = fs::read_to_string(path) else {
        return titles;
    };
    let Ok(v) = serde_json::from_str::<Value>(&raw) else {
        return titles;
    };
    let Some(list) = v["games"].as_array() else {
        return titles;
    };
    for item in list {
        if let (Some(id), Some(title)) = (item["app_name"].as_str(), item["title"].as_str()) {
            if !id.is_empty() && !title.trim().is_empty() {
                titles.insert(id.to_string(), title.to_string());
            }
        }
    }
    titles
}

fn scan_gog(root: &Path, seen_ids: &mut HashSet<String>, games: &mut Vec<DetectedGame>) {
    let path = root.join("gog_store").join("installed.json");
    let Ok(raw) = fs::read_to_string(path) else {
        return;
    };
    let Ok(v) = serde_json::from_str::<Value>(&raw) else {
        return;
    };
    let Some(list) = v["installed"].as_array() else {
        return;
    };

    let cached_titles = load_gog_library_titles(root);

    for item in list {
        if item["is_dlc"].as_bool().unwrap_or(false) {
            continue;
        }
        let Some(app_name) = item["appName"].as_str().or_else(|| item["app_name"].as_str()) else {
            continue;
        };
        let Some(install_path) = item["install_path"].as_str() else {
            continue;
        };
        let title = item["title"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| cached_titles.get(app_name).map(String::as_str));
        push_heroic_game("gog", app_name, title, install_path, seen_ids, games);
    }
}

fn load_nile_library_titles(root: &Path) -> HashMap<String, String> {
    let mut titles = HashMap::new();
    let path = root.join("store_cache").join("nile_library.json");
    let Ok(raw) = fs::read_to_string(path) else {
        return titles;
    };
    let Ok(v) = serde_json::from_str::<Value>(&raw) else {
        return titles;
    };
    let Some(list) = v["library"].as_array() else {
        return titles;
    };
    for item in list {
        if let (Some(id), Some(title)) = (item["app_name"].as_str(), item["title"].as_str()) {
            if !id.is_empty() && !title.trim().is_empty() {
                titles.insert(id.to_string(), title.to_string());
            }
        }
    }
    titles
}

fn scan_nile(root: &Path, seen_ids: &mut HashSet<String>, games: &mut Vec<DetectedGame>) {
    let path = root
        .join("nile_config")
        .join("nile")
        .join("installed.json");
    let Ok(raw) = fs::read_to_string(path) else {
        return;
    };
    let Ok(v) = serde_json::from_str::<Value>(&raw) else {
        return;
    };
    let Some(list) = v.as_array().or_else(|| v["installed"].as_array()) else {
        return;
    };

    let cached_titles = load_nile_library_titles(root);

    for item in list {
        let Some(id) = item["id"].as_str() else {
            continue;
        };
        let Some(install_path) = item["path"].as_str() else {
            continue;
        };
        let title = item["title"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| cached_titles.get(id).map(String::as_str));
        push_heroic_game("nile", id, title, install_path, seen_ids, games);
    }
}

#[cfg(test)]
mod tests {
    use super::super::launcher_common::temp_game_dir;
    use super::*;

    #[test]
    fn scans_legendary_gog_and_nile_manifests_and_skips_dlcs() {
        let root = temp_game_dir("heroic");
        let epic_dir = root.join("Games").join("Hades");
        let dlc_dir = root.join("Games").join("HadesSoundtrack");
        let gog_dir = root.join("Games").join("Cyberpunk2077");
        let nile_dir = root.join("Games").join("Control");
        for d in [&epic_dir, &dlc_dir, &gog_dir, &nile_dir] {
            fs::create_dir_all(d).unwrap();
        }

        // Legendary
        let leg_dir = root.join("legendaryConfig").join("legendary");
        fs::create_dir_all(&leg_dir).unwrap();
        fs::write(
            leg_dir.join("installed.json"),
            serde_json::json!({
                "Min": {
                    "title": "Hades™",
                    "install_path": epic_dir.to_string_lossy(),
                    "is_dlc": false
                },
                "MinOST": {
                    "title": "Hades Soundtrack",
                    "install_path": dlc_dir.to_string_lossy(),
                    "is_dlc": true
                },
                "Ghost": {
                    "title": "Missing Game",
                    "install_path": root.join("DoesNotExist").to_string_lossy(),
                    "is_dlc": false
                }
            })
            .to_string(),
        )
        .unwrap();

        // GOG + cached library title
        let gog_store = root.join("gog_store");
        let cache_dir = root.join("store_cache");
        fs::create_dir_all(&gog_store).unwrap();
        fs::create_dir_all(&cache_dir).unwrap();
        fs::write(
            gog_store.join("installed.json"),
            serde_json::json!({
                "installed": [
                    {
                        "appName": "1423049311",
                        "install_path": gog_dir.to_string_lossy(),
                        "is_dlc": false
                    },
                    {
                        "appName": "1423049312",
                        "install_path": gog_dir.to_string_lossy(),
                        "is_dlc": true
                    }
                ]
            })
            .to_string(),
        )
        .unwrap();
        fs::write(
            cache_dir.join("gog_library.json"),
            serde_json::json!({
                "games": [
                    { "app_name": "1423049311", "title": "Cyberpunk 2077" }
                ]
            })
            .to_string(),
        )
        .unwrap();

        // Nile
        let nile_cfg = root.join("nile_config").join("nile");
        fs::create_dir_all(&nile_cfg).unwrap();
        fs::write(
            nile_cfg.join("installed.json"),
            serde_json::json!([
                {
                    "id": "amzn1.adg.control",
                    "path": nile_dir.to_string_lossy()
                }
            ])
            .to_string(),
        )
        .unwrap();

        let games = scan_heroic_root(&root);
        assert_eq!(games.len(), 3);

        let hades = games.iter().find(|g| g.id == "heroic:legendary_Min").unwrap();
        assert_eq!(hades.title, "Hades");
        assert_eq!(
            hades.launch_target,
            LaunchTarget::ProtocolUri {
                uri: "heroic://launch/legendary/Min".to_string(),
            }
        );

        let cp = games.iter().find(|g| g.id == "heroic:gog_1423049311").unwrap();
        assert_eq!(cp.title, "Cyberpunk 2077");
        assert_eq!(
            cp.launch_target,
            LaunchTarget::ProtocolUri {
                uri: "heroic://launch/gog/1423049311".to_string(),
            }
        );

        let control = games
            .iter()
            .find(|g| g.id == "heroic:nile_amzn1.adg.control")
            .unwrap();
        assert_eq!(control.title, "Control");
        assert_eq!(
            control.launch_target,
            LaunchTarget::ProtocolUri {
                uri: "heroic://launch/nile/amzn1.adg.control".to_string(),
            }
        );

        let _ = fs::remove_dir_all(root);
    }
}
