//! Battle.net: installed games are listed in Windows with the product uid in the uninstall command.

use super::launcher_common::{
    clean_title, command_arg_value, existing_file, installed_game, native_dir, title_from_dir,
    uninstall_entries_with, UninstallEntry,
};
use super::{DetectedGame, LaunchTarget, StoreConnector};
use std::path::{Path, PathBuf};

pub struct BattleNetConnector;

impl StoreConnector for BattleNetConnector {
    fn id(&self) -> &'static str {
        "battlenet"
    }

    fn name(&self) -> &'static str {
        "Battle.net"
    }

    fn scan(&self) -> Vec<DetectedGame> {
        let entries = uninstall_entries_with("Blizzard Uninstaller.exe");
        let client = entries
            .iter()
            .filter(|e| product_uid(e).as_deref() == Some("battle.net"))
            .map(|e| PathBuf::from(native_dir(&e.install_location)))
            .chain([PathBuf::from(r"C:\Program Files (x86)\Battle.net")])
            .find_map(|dir| existing_file(dir.join("Battle.net.exe")));

        let mut games: Vec<DetectedGame> = Vec::new();
        for entry in &entries {
            if let Some(game) = battlenet_game(entry, client.as_deref()) {
                if !games.iter().any(|g| g.id == game.id) {
                    games.push(game);
                }
            }
        }
        games
    }
}

fn product_uid(entry: &UninstallEntry) -> Option<String> {
    command_arg_value(&entry.uninstall_string, "--uid=").map(|u| u.to_ascii_lowercase())
}

/// Product uid (Windows) → launch code (`Battle.net.exe --exec="launch CODE"`).
/// Some uids carry a suffix (`s2_frfr`), so the longest known prefix is used.
pub fn launch_code_for_uid(uid: &str) -> Option<&'static str> {
    const CODES: &[(&str, &str)] = &[
        ("prometheus", "Pro"),
        ("wow_classic", "WoWC"),
        ("wow", "WoW"),
        ("fenris", "Fen"),
        ("osi", "OSI"),
        ("diablo3", "D3"),
        ("anbs", "ANBS"),
        ("hs_beta", "WTCG"),
        ("heroes", "Hero"),
        ("s1", "S1"),
        ("s2", "S2"),
        ("w3", "W3"),
        ("gryphon", "GRY"),
        ("auks", "AUKS"),
        ("odin", "ODIN"),
        ("lazarus", "LAZR"),
        ("zeus", "ZEUS"),
        ("viper", "VIPR"),
        ("fore", "FORE"),
        ("wlby", "WLBY"),
        ("rtro", "RTRO"),
    ];
    CODES
        .iter()
        .filter(|(prefix, _)| {
            uid.strip_prefix(prefix)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('_'))
        })
        .max_by_key(|(prefix, _)| prefix.len())
        .map(|(_, code)| *code)
}

fn battlenet_game(entry: &UninstallEntry, client: Option<&Path>) -> Option<DetectedGame> {
    let uid = product_uid(entry)?;
    if uid == "battle.net" || uid == "agent" {
        return None;
    }
    let install_dir = native_dir(&entry.install_location);
    if install_dir.is_empty() || !Path::new(&install_dir).is_dir() {
        return None;
    }

    let launch_target = match (client, launch_code_for_uid(&uid)) {
        (Some(client), Some(code)) => LaunchTarget::Executable {
            path: client.to_string_lossy().to_string(),
            args: vec![format!("--exec=launch {code}")],
            working_dir: client.parent().map(|p| p.to_string_lossy().to_string()),
        },
        // Unknown product: its own executable, which opens the Battle.net login when needed.
        _ => {
            let icon = entry.display_icon.trim();
            let icon = icon.rsplit_once(',').map_or(icon, |(path, _)| path);
            let exe = existing_file(PathBuf::from(native_dir(icon)))
                .filter(|p| super::manual::is_exe_path(p))?;
            LaunchTarget::Executable {
                path: exe.to_string_lossy().to_string(),
                args: Vec::new(),
                working_dir: exe.parent().map(|p| p.to_string_lossy().to_string()),
            }
        }
    };

    let title = Some(clean_title(&entry.display_name))
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| title_from_dir(&install_dir));
    Some(installed_game(
        "battlenet",
        "Battle.net",
        &uid,
        title,
        install_dir,
        launch_target,
    ))
}

#[cfg(test)]
mod tests {
    use super::super::launcher_common::temp_game_dir;
    use super::*;

    fn entry(uid: &str, dir: &Path, icon: &Path) -> UninstallEntry {
        UninstallEntry {
            key: uid.into(),
            display_name: "Overwatch®".into(),
            install_location: dir.display().to_string(),
            uninstall_string: format!(
                r#""C:\Agent\Blizzard Uninstaller.exe" --lang=frFR --uid={uid} --displayname="Overwatch""#
            ),
            display_icon: icon.display().to_string(),
            ..Default::default()
        }
    }

    #[test]
    fn maps_product_uids_to_launch_codes() {
        assert_eq!(launch_code_for_uid("prometheus"), Some("Pro"));
        assert_eq!(launch_code_for_uid("wow"), Some("WoW"));
        assert_eq!(launch_code_for_uid("wow_classic"), Some("WoWC"));
        assert_eq!(launch_code_for_uid("s2_frfr"), Some("S2"));
        assert_eq!(launch_code_for_uid("s25"), None);
        assert_eq!(launch_code_for_uid("future"), None);
    }

    #[test]
    fn launches_through_the_client_or_the_game_itself() {
        let dir = temp_game_dir("battlenet");
        let exe = dir.join("Overwatch.exe");
        std::fs::write(&exe, b"x").unwrap();
        let client = Path::new(r"C:\Battle.net\Battle.net.exe");

        let game = battlenet_game(&entry("prometheus", &dir, &exe), Some(client)).unwrap();
        assert_eq!(
            (game.id.as_str(), game.title.as_str()),
            ("battlenet:prometheus", "Overwatch")
        );
        assert_eq!(
            game.launch_target,
            LaunchTarget::Executable {
                path: r"C:\Battle.net\Battle.net.exe".into(),
                args: vec!["--exec=launch Pro".into()],
                working_dir: Some(r"C:\Battle.net".into()),
            }
        );

        let direct = battlenet_game(&entry("future", &dir, &exe), Some(client)).unwrap();
        assert!(matches!(
            direct.launch_target,
            LaunchTarget::Executable { path, .. } if path == exe.to_string_lossy()
        ));

        assert!(battlenet_game(&entry("battle.net", &dir, &exe), Some(client)).is_none());
        let _ = std::fs::remove_dir_all(&dir);
        assert!(battlenet_game(&entry("prometheus", &dir, &exe), Some(client)).is_none());
    }
}
