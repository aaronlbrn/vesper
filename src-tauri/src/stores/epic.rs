use super::{path_mtime_unix, DetectedGame, LaunchTarget, StoreConnector};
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
        for dir in locate_epic_manifest_dirs() {
            let Ok(entries) = fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) != Some("item") {
                    continue;
                }
                let Ok(raw) = fs::read_to_string(&path) else {
                    continue;
                };
                let Some(game) = parse_epic_item_json(&raw, &path, &catalog) else {
                    continue;
                };
                if !games.iter().any(|g: &DetectedGame| g.id == game.id) {
                    games.push(game);
                }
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
        hero_data_url: None,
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
    fn builds_valid_epic_launch_uri() {
        let uri = build_epic_launch_uri("9773aa1aa54f4f7b80e44bef04986cea", "530145df28a24424923f5828cc9031a1", "Sugar");
        assert_eq!(
            uri,
            "com.epicgames.launcher://apps/9773aa1aa54f4f7b80e44bef04986cea%3A530145df28a24424923f5828cc9031a1%3ASugar?action=launch&silent=true"
        );
    }
}
