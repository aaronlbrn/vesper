use super::{epic_launcher, path_mtime_unix, DetectedGame, LaunchTarget, StoreConnector};
use serde::Deserialize;
use std::fs;
use std::path::{Path, PathBuf};

pub struct EpicConnector;

#[derive(Debug, Deserialize)]
pub struct EpicManifestItem {
    #[serde(rename = "DisplayName", default)]
    pub display_name: String,
    #[serde(rename = "InstallLocation", default)]
    pub install_location: String,
    #[serde(rename = "LaunchExecutable", default)]
    pub launch_executable: String,
    #[serde(rename = "AppName", default)]
    pub app_name: String,
    #[serde(rename = "CatalogNamespace", default)]
    pub catalog_namespace: String,
    #[serde(rename = "CatalogItemId", default)]
    pub catalog_item_id: String,
    #[serde(rename = "bIsIncompleteInstall", default)]
    pub is_incomplete: bool,
    #[serde(rename = "AppCategories", default)]
    pub app_categories: Vec<String>,
}

impl StoreConnector for EpicConnector {
    fn id(&self) -> &'static str {
        "epic"
    }

    fn name(&self) -> &'static str {
        "Epic Games"
    }

    fn scan(&self) -> Vec<DetectedGame> {
        let catalog = crate::covers::load_epic_catalog_cache();
        let mut games = Vec::new();
        for (path, raw) in installed_manifests() {
            let Some(game) = parse_epic_item_json(&raw, &path, &catalog) else {
                continue;
            };
            if !games.iter().any(|g: &DetectedGame| g.id == game.id) {
                games.push(game);
            }
        }
        games
    }
}

pub fn parse_epic_item_json(
    raw: &str,
    manifest_path: &Path,
    catalog: &std::collections::HashMap<String, crate::covers::EpicCatalogEntry>,
) -> Option<DetectedGame> {
    let item: EpicManifestItem = serde_json::from_str(raw).ok()?;
    if item.is_incomplete
        || item.display_name.trim().is_empty()
        || item.app_name.trim().is_empty()
        || item.launch_executable.trim().is_empty()
        || item.install_location.trim().is_empty()
    {
        return None;
    }

    if !item.app_categories.is_empty()
        && !item
            .app_categories
            .iter()
            .any(|c| c.eq_ignore_ascii_case("games"))
    {
        return None;
    }

    let install_dir = PathBuf::from(&item.install_location);
    if !install_dir.is_dir() {
        return None;
    }

    let uri = build_epic_launch_uri(
        &item.catalog_namespace,
        &item.catalog_item_id,
        &item.app_name,
    );
    let last_played = path_mtime_unix(&install_dir).max(path_mtime_unix(manifest_path));

    let cat_entry = catalog
        .get(&format!("{}:{}", item.catalog_namespace, item.catalog_item_id))
        .or_else(|| catalog.get(&item.catalog_item_id));

    // The new launcher files the engines and tools with the games: only its catalogue tells them apart
    if item.app_categories.is_empty()
        && cat_entry.is_some_and(|e| {
            !e.categories.is_empty() && !e.categories.iter().any(|c| c.eq_ignore_ascii_case("games"))
        })
    {
        return None;
    }

    let clean_title = cat_entry
        .map(|e| e.title.clone())
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| crate::covers::humanize_compact_title(&item.display_name));

    let remote_cover_url = cat_entry.and_then(|e| e.wide_image_url.clone());
    let cover_path = find_epic_local_splash(&install_dir).map(|p| p.to_string_lossy().to_string());

    Some(DetectedGame {
        id: format!("epic:{}", item.app_name),
        store_id: "epic".to_string(),
        store_name: "Epic Games".to_string(),
        title: clean_title,
        install_dir: install_dir.to_string_lossy().to_string(),
        launch_target: LaunchTarget::ProtocolUri { uri },
        cover_path,
        remote_cover_url,
        cover_data_url: None,
        cover_missing: false,
        hero_data_url: None,
        square_data_url: None,
        logo_data_url: None,
        details: None,
        last_played_unix: last_played,
        hidden: false,
    })
}

fn encode_epic_uri_segment(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for b in raw.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub fn build_epic_launch_uri(namespace: &str, item_id: &str, app_name: &str) -> String {
    let app = encode_epic_uri_segment(app_name.trim());
    if !namespace.trim().is_empty() && !item_id.trim().is_empty() {
        let ns = encode_epic_uri_segment(namespace.trim());
        let id = encode_epic_uri_segment(item_id.trim());
        format!(
            "com.epicgames.launcher://apps/{ns}%3A{id}%3A{app}?action=launch&silent=true"
        )
    } else {
        format!("com.epicgames.launcher://apps/{app}?action=launch&silent=true")
    }
}

/// Same address as a launch, but the launcher asks where to install the game.
pub(crate) fn build_epic_install_uri(namespace: &str, item_id: &str, app_name: &str) -> String {
    build_epic_launch_uri(namespace, item_id, app_name)
        .replace("?action=launch&silent=true", "?action=install")
}

pub(crate) fn locate_epic_manifest_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    #[cfg(windows)]
    {
        use super::win_reg::read_string;
        use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

        for (root, key) in [
            (
                HKEY_LOCAL_MACHINE,
                "SOFTWARE\\WOW6432Node\\Epic Games\\EpicGamesLauncher",
            ),
            (
                HKEY_CURRENT_USER,
                "Software\\Epic Games\\EpicGamesLauncher",
            ),
        ] {
            if let Some(app_data) = read_string(root, key, "AppDataPath") {
                let candidate = PathBuf::from(app_data).join("Manifests");
                if candidate.is_dir() && !dirs.contains(&candidate) {
                    dirs.push(candidate);
                }
            }
        }
    }

    let program_data = std::env::var("ProgramData").unwrap_or_else(|_| r"C:\ProgramData".to_string());
    let default_dir = PathBuf::from(program_data)
        .join("Epic")
        .join("EpicGamesLauncher")
        .join("Data")
        .join("Manifests");
    if default_dir.is_dir() && !dirs.contains(&default_dir) {
        dirs.push(default_dir);
    }
    dirs
}

/// What is installed, as `(path, manifest)`: the `.item` files first, then the list of the new launcher,
/// which does not write these files on every PC. The same game may come twice.
pub(crate) fn installed_manifests() -> Vec<(PathBuf, String)> {
    let mut found = Vec::new();
    for dir in locate_epic_manifest_dirs() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for path in entries.flatten().map(|entry| entry.path()) {
            if path.extension().and_then(|e| e.to_str()) == Some("item") {
                found.extend(fs::read_to_string(&path).ok().map(|raw| (path, raw)));
            }
        }
    }
    if let Some(data_dir) = epic_launcher::locate_data_dir() {
        // Dated by the game folder: the list itself is rewritten at every start of the launcher
        found.extend(epic_launcher::installed_manifests(&data_dir));
    }
    found
}

fn find_epic_local_splash(install_dir: &Path) -> Option<PathBuf> {
    let Ok(entries) = fs::read_dir(install_dir) else {
        return None;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            let splash_dir = p.join("Content").join("Splash");
            if let Ok(splashes) = fs::read_dir(splash_dir) {
                for s in splashes.flatten() {
                    let sp = s.path();
                    if let Some(ext) = sp.extension().and_then(|e| e.to_str()) {
                        if matches!(ext.to_ascii_lowercase().as_str(), "png" | "jpg" | "bmp") {
                            return Some(sp);
                        }
                    }
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn games_of_the_new_launcher_are_found_without_item_files() {
        let root = std::env::temp_dir().join(format!("vesper_epic_installed_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for folder in ["AmongUs", "Engine", "Removed", "Partial", "Fortnite"] {
            fs::create_dir_all(root.join(folder)).unwrap();
        }
        let line = |id: &str, folder: &str, extra: serde_json::Value| {
            let mut record = serde_json::json!({
                "installationId": id, "complete": true, "dir": root.join(folder), "version": "1",
                "namespace": "ns", "itemId": id, "artifactId": format!("App{id}"), "launchExecutable": "game.exe",
            });
            record.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            record.to_string()
        };
        let none = serde_json::json!({});
        let lines = [
            serde_json::json!({"version": 1, "entries": 7}).to_string(),
            line("1", "Removed", none.clone()),
            line("1", "AmongUs", none.clone()),
            line("2", "Engine", none.clone()),
            line("3", "Removed", none.clone()),
            serde_json::json!({"installationId": "3", "deleted": true}).to_string(),
            line("4", "Partial", serde_json::json!({"complete": false, "version": null, "pendingVersion": "1"})),
            line("7", "Removed", serde_json::json!({"complete": false})),
            line("8", "Fortnite", serde_json::json!({"complete": false, "pendingVersion": "2"})),
            line("5", "AmongUs", serde_json::json!({"parentInstallationId": "1"})),
            line("6", "Unplugged", none),
            "{\"installationId\": \"9\", \"dir\"".to_string(),
        ];
        fs::write(root.join("installations.jsonl"), lines.join("\n")).unwrap();

        let entry = |title: &str, category: &str| crate::covers::EpicCatalogEntry {
            title: title.to_string(),
            categories: vec![category.to_string()],
            ..Default::default()
        };
        let catalog = [("1".to_string(), entry("Among Us", "games")), ("2".to_string(), entry("Unreal Engine", "engines"))].into();
        let found = |catalog| -> Vec<DetectedGame> {
            epic_launcher::installed_manifests(&root)
                .iter()
                .filter_map(|(path, raw)| parse_epic_item_json(raw, path, catalog))
                .collect()
        };
        let games = found(&catalog);
        let unnamed = found(&std::collections::HashMap::new());
        fs::remove_dir_all(&root).unwrap();

        assert_eq!(games.len(), 2);
        // A game being updated stays in the library
        assert_eq!(games[1].id, "epic:App8");
        assert_eq!((games[0].id.as_str(), games[0].title.as_str()), ("epic:App1", "Among Us"));
        assert!(matches!(&games[0].launch_target, LaunchTarget::ProtocolUri { uri } if uri.contains("ns%3A1%3AApp1")));
        // Without a catalogue, the folder gives the name
        assert_eq!(unnamed[0].title, crate::covers::humanize_compact_title("AmongUs"));
    }

    #[test]
    #[ignore = "reads the real Epic launcher of this PC; read-only"]
    fn real_new_launcher_lists_the_same_games_as_the_item_files() {
        let catalog = crate::covers::load_epic_catalog_cache();
        let mut listed: Vec<String> = epic_launcher::installed_manifests(&epic_launcher::locate_data_dir().unwrap())
            .iter()
            .filter_map(|(path, raw)| parse_epic_item_json(raw, path, &catalog))
            .map(|g| format!("{} {}", g.id, g.title))
            .collect();
        let mut scanned: Vec<String> = EpicConnector.scan().iter().map(|g| format!("{} {}", g.id, g.title)).collect();
        listed.sort();
        scanned.sort();
        println!("{listed:#?}");
        assert_eq!(listed, scanned);
    }

    #[test]
    fn builds_valid_epic_launch_uri() {
        let uri = build_epic_launch_uri("9773aa1aa54f4f7b80e44bef04986cea", "530145df28a24424923f5828cc9031a1", "Sugar");
        assert_eq!(
            uri,
            "com.epicgames.launcher://apps/9773aa1aa54f4f7b80e44bef04986cea%3A530145df28a24424923f5828cc9031a1%3ASugar?action=launch&silent=true"
        );
    }
}
