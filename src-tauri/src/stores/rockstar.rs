//! Rockstar Games Launcher: installed games are listed in Windows (`Launcher.exe -uninstall=<title id>`).
//! Copies bought on Steam or Epic are not listed there and stay in their own store.

use super::launcher_common::{
    clean_title, command_arg_value, existing_file, installed_game, native_dir, title_from_dir,
    uninstall_entries_with, UninstallEntry,
};
use super::{DetectedGame, LaunchTarget, StoreConnector};
use std::path::{Path, PathBuf};

pub struct RockstarConnector;

impl StoreConnector for RockstarConnector {
    fn id(&self) -> &'static str {
        "rockstar"
    }

    fn name(&self) -> &'static str {
        "Rockstar Games"
    }

    fn scan(&self) -> Vec<DetectedGame> {
        let Some(launcher) = locate_launcher() else {
            return Vec::new();
        };
        let mut games: Vec<DetectedGame> = Vec::new();
        for entry in uninstall_entries_with("-uninstall=") {
            if let Some(game) = rockstar_game(&entry, &launcher) {
                if !games.iter().any(|g| g.id == game.id) {
                    games.push(game);
                }
            }
        }
        games
    }
}

fn locate_launcher() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        use super::win_reg::read_string;
        use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;

        let dir = read_string(
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\WOW6432Node\Rockstar Games\Launcher",
            "InstallFolder",
        );
        if let Some(exe) =
            dir.and_then(|d| existing_file(Path::new(&native_dir(&d)).join("Launcher.exe")))
        {
            return Some(exe);
        }
    }
    existing_file(PathBuf::from(
        r"C:\Program Files\Rockstar Games\Launcher\Launcher.exe",
    ))
}

/// Title id ("gta5") of a game, `None` for the launcher itself and for other publishers.
/// Works even when Rockstar Games Launcher is installed in a custom directory.
pub fn rockstar_title_id(uninstall_string: &str, launcher_dir: Option<&Path>) -> Option<String> {
    let lower = uninstall_string.to_ascii_lowercase();
    let matches_custom = launcher_dir
        .and_then(|d| d.to_str())
        .map(|s| s.to_ascii_lowercase())
        .is_some_and(|dir| !dir.is_empty() && lower.contains(&dir));
    let matches_default = lower.contains(r"rockstar games\launcher\")
        || (lower.contains("launcher.exe") && lower.contains("-enablefullmode"));
    if !matches_default && !matches_custom {
        return None;
    }
    command_arg_value(&lower, "-uninstall=").filter(|id| id != "launcher")
}

fn rockstar_game(entry: &UninstallEntry, launcher: &Path) -> Option<DetectedGame> {
    let title_id = rockstar_title_id(&entry.uninstall_string, launcher.parent())?;
    let install_dir = native_dir(&entry.install_location);
    if install_dir.is_empty() || !Path::new(&install_dir).is_dir() {
        return None;
    }
    let title = Some(clean_title(&entry.display_name))
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| title_from_dir(&install_dir));
    Some(installed_game(
        "rockstar",
        "Rockstar Games",
        &title_id,
        title,
        install_dir.clone(),
        LaunchTarget::Executable {
            path: launcher.to_string_lossy().to_string(),
            args: vec!["-launchTitleInFolder".to_string(), install_dir],
            working_dir: launcher.parent().map(|p| p.to_string_lossy().to_string()),
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::super::launcher_common::temp_game_dir;
    use super::*;

    const LAUNCHER: &str = r"C:\Program Files\Rockstar Games\Launcher\Launcher.exe";

    #[test]
    fn reads_the_title_id_and_ignores_other_programs() {
        let cmd = format!(r#""{LAUNCHER}" -enableFullMode -uninstall=gta5"#);
        assert_eq!(rockstar_title_id(&cmd, None).as_deref(), Some("gta5"));
        let custom = r#""D:\Launchers\RGL\Launcher.exe" -uninstall=rdr2"#;
        assert_eq!(
            rockstar_title_id(custom, Some(Path::new(r"D:\Launchers\RGL"))).as_deref(),
            Some("rdr2")
        );
        let own = r#""C:\Program Files\Rockstar Games\Launcher\uninstall.exe" -enableFullMode -uninstall=launcher"#;
        assert_eq!(rockstar_title_id(own, None), None);
        assert_eq!(rockstar_title_id(r"C:\Other\setup.exe -uninstall=foo", None), None);
    }

    #[test]
    fn builds_a_game_launched_by_folder() {
        let dir = temp_game_dir("rockstar");
        let mut entry = UninstallEntry {
            display_name: "Red Dead Redemption 2".into(),
            install_location: dir.display().to_string(),
            uninstall_string: format!(r#""{LAUNCHER}" -enableFullMode -uninstall=rdr2"#),
            ..Default::default()
        };
        let game = rockstar_game(&entry, Path::new(LAUNCHER)).unwrap();
        assert_eq!(game.id, "rockstar:rdr2");
        assert!(matches!(
            game.launch_target,
            LaunchTarget::Executable { ref args, .. }
                if args == &["-launchTitleInFolder".to_string(), dir.display().to_string()]
        ));
        entry.install_location.clear();
        assert!(rockstar_game(&entry, Path::new(LAUNCHER)).is_none());
        let _ = std::fs::remove_dir_all(dir);
    }
}
