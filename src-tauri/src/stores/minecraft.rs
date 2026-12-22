//! Prism Launcher / MultiMC Minecraft instances connector.
//!
//! Scans `%APPDATA%\PrismLauncher\instances\*\instance.cfg` and
//! `%APPDATA%\MultiMC\instances\*\instance.cfg` for valid instances (`name=...`) and launches
//! them via `prismlauncher.exe --launch <folder_name>` (or `MultiMC.exe --launch <folder_name>`).

use super::launcher_common::{
    clean_title, existing_file, installed_game, native_dir, read_text_lossy, uninstall_entries_with,
};
use super::{DetectedGame, LaunchTarget, StoreConnector};
use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

pub struct PrismConnector;

impl StoreConnector for PrismConnector {
    fn id(&self) -> &'static str {
        "prism"
    }

    fn name(&self) -> &'static str {
        "Prism Launcher"
    }

    fn scan(&self) -> Vec<DetectedGame> {
        let Some(appdata) = env::var_os("APPDATA") else {
            return Vec::new();
        };
        let appdata = PathBuf::from(appdata);

        let mut seen_ids = HashSet::new();
        let mut games = Vec::new();

        let prism_exe = locate_prism_exe();
        if let Some(exe) = prism_exe.as_deref() {
            let prism_instances = appdata.join("PrismLauncher").join("instances");
            for game in scan_instances_dir(&prism_instances, exe) {
                if seen_ids.insert(game.id.clone()) {
                    games.push(game);
                }
            }
        }

        let multimc_instances = appdata.join("MultiMC").join("instances");
        if multimc_instances.is_dir() {
            let multimc_exe = locate_multimc_exe(&multimc_instances).or(prism_exe);
            if let Some(exe) = multimc_exe.as_deref() {
                for game in scan_instances_dir(&multimc_instances, exe) {
                    if seen_ids.insert(game.id.clone()) {
                        games.push(game);
                    }
                }
            }
        }

        games
    }
}

fn locate_prism_exe() -> Option<PathBuf> {
    if let Some(local_appdata) = env::var_os("LOCALAPPDATA") {
        if let Some(exe) = existing_file(
            PathBuf::from(local_appdata)
                .join("Programs")
                .join("PrismLauncher")
                .join("prismlauncher.exe"),
        ) {
            return Some(exe);
        }
    }

    for candidate in [
        r"C:\Program Files\PrismLauncher\prismlauncher.exe",
        r"C:\Program Files (x86)\PrismLauncher\prismlauncher.exe",
    ] {
        if let Some(exe) = existing_file(PathBuf::from(candidate)) {
            return Some(exe);
        }
    }

    for entry in uninstall_entries_with("prismlauncher") {
        let dir = native_dir(&entry.install_location);
        if !dir.is_empty() {
            if let Some(exe) = existing_file(Path::new(&dir).join("prismlauncher.exe")) {
                return Some(exe);
            }
        }
        let icon = entry
            .display_icon
            .trim()
            .trim_matches('"')
            .split(',')
            .next()
            .unwrap_or("")
            .trim()
            .trim_matches('"');
        if icon.to_ascii_lowercase().ends_with("prismlauncher.exe") {
            if let Some(exe) = existing_file(PathBuf::from(icon)) {
                return Some(exe);
            }
        }
    }

    None
}

fn locate_multimc_exe(instances_dir: &Path) -> Option<PathBuf> {
    if let Some(parent) = instances_dir.parent() {
        if let Some(exe) = existing_file(parent.join("MultiMC.exe")) {
            return Some(exe);
        }
    }
    if let Some(local_appdata) = env::var_os("LOCALAPPDATA") {
        if let Some(exe) = existing_file(
            PathBuf::from(local_appdata)
                .join("Programs")
                .join("MultiMC")
                .join("MultiMC.exe"),
        ) {
            return Some(exe);
        }
    }
    for candidate in [
        r"C:\Program Files\MultiMC\MultiMC.exe",
        r"C:\Program Files (x86)\MultiMC\MultiMC.exe",
    ] {
        if let Some(exe) = existing_file(PathBuf::from(candidate)) {
            return Some(exe);
        }
    }
    None
}

/// An instance is often named after its version alone ("26.3"): Minecraft is then missing from its name.
pub(super) fn shown_title(name: &str) -> String {
    let version = name.split([' ', '-', '_']).next().unwrap_or_default();
    let is_version = version.contains('.')
        && version.split('.').all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    if is_version {
        format!("Minecraft {name}")
    } else {
        name.to_string()
    }
}

/// Extracts the `name=...` value from a Prism Launcher / MultiMC `instance.cfg` file.
pub(crate) fn parse_instance_cfg(content: &str) -> Option<String> {
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed.starts_with('#')
            || trimmed.starts_with(';')
            || trimmed.starts_with('[')
        {
            continue;
        }
        let Some((key, value)) = trimmed.split_once('=') else {
            continue;
        };
        if key.trim().eq_ignore_ascii_case("name") {
            let name = clean_title(value.trim());
            if !name.is_empty() {
                return Some(name);
            }
        }
    }
    None
}

pub(crate) fn scan_instances_dir(instances_dir: &Path, launcher_exe: &Path) -> Vec<DetectedGame> {
    if !instances_dir.is_dir() || !launcher_exe.is_file() {
        return Vec::new();
    }

    let Ok(entries) = fs::read_dir(instances_dir) else {
        return Vec::new();
    };

    let launcher_str = launcher_exe.to_string_lossy().to_string();
    let mut games = Vec::new();

    for entry in entries.flatten() {
        let instance_dir = entry.path();
        if !instance_dir.is_dir() {
            continue;
        }
        let Some(folder_name) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        if folder_name.is_empty() || folder_name.starts_with('.') || folder_name.starts_with('_') {
            continue;
        }

        let cfg_path = instance_dir.join("instance.cfg");
        let Some(content) = read_text_lossy(&cfg_path) else {
            continue;
        };
        let Some(name) = parse_instance_cfg(&content) else {
            continue;
        };

        let install_dir = native_dir(&instance_dir.to_string_lossy());
        games.push(installed_game(
            "prism",
            "Prism Launcher",
            &folder_name,
            shown_title(&name),
            install_dir.clone(),
            LaunchTarget::Executable {
                path: launcher_str.clone(),
                args: vec!["--launch".to_string(), folder_name.clone()],
                working_dir: Some(install_dir),
            },
        ));
    }

    games
}

#[cfg(test)]
mod tests {
    use super::super::launcher_common::temp_game_dir;
    use super::*;

    #[test]
    fn parses_instance_cfg_name() {
        let cfg = "[General]\nConfigVersion=1.2\nInstanceType=OneSix\nname=All the Mods 10\n";
        assert_eq!(parse_instance_cfg(cfg).as_deref(), Some("All the Mods 10"));

        let missing = "[General]\nInstanceType=OneSix\n";
        assert_eq!(parse_instance_cfg(missing), None);

        let empty = "name=   \n";
        assert_eq!(parse_instance_cfg(empty), None);
    }

    #[test]
    fn an_instance_named_after_its_version_is_still_minecraft() {
        for (name, shown) in [
            ("26.3", "Minecraft 26.3"),
            ("1.21.1-Fabric", "Minecraft 1.21.1-Fabric"),
            ("All the Mods 10", "All the Mods 10"),
            ("Minecraft 1.21.1 Fabric", "Minecraft 1.21.1 Fabric"),
            ("7 Days", "7 Days"),
        ] {
            assert_eq!(shown_title(name), shown);
            // Whatever the player named it, the pictures and the durations are those of Minecraft
            assert_eq!(super::super::search_title(&format!("prism:{name}"), shown), "Minecraft");
        }
        assert_eq!(super::super::search_title("steam:1", "26.3"), "26.3");
    }

    #[test]
    fn scans_valid_prism_instances_and_ignores_invalid_folders() {
        let root = temp_game_dir("prism");
        let exe = root.join("prismlauncher.exe");
        fs::write(&exe, b"mz").unwrap();

        let instances = root.join("instances");
        let valid = instances.join("1.21.1-Fabric");
        let no_name = instances.join("BrokenInstance");
        let no_cfg = instances.join("RandomFolder");
        let hidden = instances.join("_MMC_TEMP");
        for d in [&valid, &no_name, &no_cfg, &hidden] {
            fs::create_dir_all(d).unwrap();
        }

        fs::write(
            valid.join("instance.cfg"),
            "InstanceType=OneSix\nname=Minecraft 1.21.1 Fabric\n",
        )
        .unwrap();
        fs::write(no_name.join("instance.cfg"), "InstanceType=OneSix\n").unwrap();
        fs::write(hidden.join("instance.cfg"), "name=Temp\n").unwrap();

        let games = scan_instances_dir(&instances, &exe);
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].id, "prism:1.21.1-Fabric");
        assert_eq!(games[0].store_id, "prism");
        assert_eq!(games[0].store_name, "Prism Launcher");
        assert_eq!(games[0].title, "Minecraft 1.21.1 Fabric");
        assert_eq!(
            games[0].launch_target,
            LaunchTarget::Executable {
                path: exe.to_string_lossy().into_owned(),
                args: vec!["--launch".to_string(), "1.21.1-Fabric".to_string()],
                working_dir: Some(native_dir(&valid.to_string_lossy())),
            }
        );

        let _ = fs::remove_dir_all(root);
    }
}
