//! Riot Client: one `<product>.<patchline>.product_settings.yaml` per game in ProgramData.

use super::launcher_common::{
    existing_file, installed_game, native_dir, read_text_lossy, title_from_dir,
};
use super::{DetectedGame, LaunchTarget, StoreConnector};
use crate::switcher::normalize_windows_path;
use serde::Deserialize;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

pub struct RiotConnector;

impl StoreConnector for RiotConnector {
    fn id(&self) -> &'static str {
        "riot"
    }

    fn name(&self) -> &'static str {
        "Riot Games"
    }

    fn scan(&self) -> Vec<DetectedGame> {
        let program_data =
            std::env::var("ProgramData").unwrap_or_else(|_| r"C:\ProgramData".to_string());
        scan_riot_data(&Path::new(&program_data).join("Riot Games"))
    }
}

/// `RiotClientInstalls.json`
#[derive(Debug, Default, Deserialize)]
struct RiotClientInstalls {
    #[serde(default)]
    associated_client: HashMap<String, String>,
    #[serde(default)]
    rc_live: Option<String>,
    #[serde(default)]
    rc_default: Option<String>,
}

impl RiotClientInstalls {
    fn client_for(&self, install_dir: &str) -> Option<PathBuf> {
        let wanted = normalize_windows_path(install_dir);
        self.associated_client
            .iter()
            .filter(|(dir, _)| normalize_windows_path(&native_dir(dir)) == wanted)
            .map(|(_, exe)| exe)
            .chain(&self.rc_live)
            .chain(&self.rc_default)
            .find_map(|exe| existing_file(PathBuf::from(native_dir(exe))))
    }
}

fn scan_riot_data(root: &Path) -> Vec<DetectedGame> {
    let installs: RiotClientInstalls = read_text_lossy(&root.join("RiotClientInstalls.json"))
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    let Ok(products) = fs::read_dir(root.join("Metadata")) else {
        return Vec::new();
    };
    products
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().to_string();
            let yaml =
                read_text_lossy(&entry.path().join(format!("{name}.product_settings.yaml")))?;
            riot_game(&name, &yaml, &installs)
        })
        .collect()
}

/// Top-level `key: "value"` of the flat YAML written by the Riot Client.
pub fn yaml_top_level(yaml: &str, key: &str) -> Option<String> {
    yaml.lines()
        .find_map(|l| l.strip_prefix(key)?.strip_prefix(':'))
        .map(|v| v.trim().trim_matches(['"', '\'']).to_string())
        .filter(|v| !v.is_empty())
}

pub(crate) fn riot_title(product: &str, yaml: &str, install_dir: &str) -> String {
    match product {
        "valorant" => "VALORANT".to_string(),
        "league_of_legends" => "League of Legends".to_string(),
        "bacon" => "Legends of Runeterra".to_string(),
        "lion" => "2XKO".to_string(),
        _ => yaml_top_level(yaml, "shortcut_name")
            .and_then(|s| s.strip_suffix(".lnk").map(str::to_string))
            .unwrap_or_else(|| title_from_dir(install_dir)),
    }
}

fn riot_game(folder_name: &str, yaml: &str, installs: &RiotClientInstalls) -> Option<DetectedGame> {
    let (product, patchline) = folder_name.split_once('.')?;
    // "x.live.game_patch" folders are only parts of a game.
    if patchline.is_empty() || patchline.contains('.') {
        return None;
    }
    // Without this path the product was never installed (only its update policy is stored).
    let install_dir = native_dir(&yaml_top_level(yaml, "product_install_full_path")?);
    if !Path::new(&install_dir).is_dir() {
        return None;
    }
    let client = installs.client_for(&install_dir)?;

    let mut title = riot_title(product, yaml, &install_dir);
    if patchline != "live" {
        title = format!("{title} ({})", patchline.to_uppercase());
    }
    Some(installed_game(
        "riot",
        "Riot Games",
        folder_name,
        title,
        install_dir,
        LaunchTarget::Executable {
            path: client.to_string_lossy().to_string(),
            args: vec![
                format!("--launch-product={product}"),
                format!("--launch-patchline={patchline}"),
            ],
            working_dir: client.parent().map(|p| p.to_string_lossy().to_string()),
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::super::launcher_common::temp_game_dir;
    use super::*;

    #[test]
    fn reads_only_top_level_yaml_values() {
        let yaml = "locale_data:\n    product_install_full_path: \"nested\"\npatching_policy: \"manual\"\r\nproduct_install_full_path: \"A:/Riot Games/VALORANT/live\"\r\nshortcut_name: \"\"\n";
        assert_eq!(
            yaml_top_level(yaml, "product_install_full_path").as_deref(),
            Some("A:/Riot Games/VALORANT/live")
        );
        assert_eq!(yaml_top_level(yaml, "shortcut_name"), None);
        assert_eq!(yaml_top_level(yaml, "product_install"), None);
    }

    #[test]
    fn scans_installed_products_only() {
        let root = temp_game_dir("riot");
        let fwd = |p: &Path| p.display().to_string().replace('\\', "/");
        let client = root.join("RiotClientServices.exe");
        fs::write(&client, b"x").unwrap();
        fs::write(
            root.join("RiotClientInstalls.json"),
            format!(r#"{{"rc_live": "{}", "patchlines": {{}}}}"#, fwd(&client)),
        )
        .unwrap();

        let add = |name: &str, dir: Option<&str>| {
            let meta = root.join("Metadata").join(name);
            fs::create_dir_all(&meta).unwrap();
            let mut yaml = "patching_policy: \"manual\"\n".to_string();
            if let Some(dir) = dir {
                yaml += &format!("product_install_full_path: \"{}\"\n", fwd(&root.join(dir)));
            }
            fs::write(meta.join(format!("{name}.product_settings.yaml")), yaml).unwrap();
        };
        fs::create_dir_all(root.join("lol")).unwrap();
        fs::create_dir_all(root.join("pbe")).unwrap();
        add("league_of_legends.live", Some("lol"));
        add("league_of_legends.pbe", Some("pbe"));
        add("league_of_legends.live.game_patch", Some("lol"));
        add("teamfighttactics.live", None);
        add("valorant.live", Some("removed"));
        fs::create_dir_all(root.join("Metadata").join("Riot Client")).unwrap();

        let mut games = scan_riot_data(&root);
        games.sort_by(|a, b| a.id.cmp(&b.id));
        let titles: Vec<&str> = games.iter().map(|g| g.title.as_str()).collect();
        assert_eq!(titles, ["League of Legends", "League of Legends (PBE)"]);
        assert_eq!(games[0].id, "riot:league_of_legends.live");
        assert_eq!(
            games[0].launch_target,
            LaunchTarget::Executable {
                path: client.to_string_lossy().to_string(),
                args: vec![
                    "--launch-product=league_of_legends".into(),
                    "--launch-patchline=live".into()
                ],
                working_dir: Some(root.to_string_lossy().to_string()),
            }
        );
        let _ = fs::remove_dir_all(root);
    }
}
