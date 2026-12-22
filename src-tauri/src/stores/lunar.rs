//! Lunar Client connector: one game per profile of its launcher, that is one per Minecraft version.
//!
//! Profiles are read from a copy of `%USERPROFILE%\.lunarclient\db\profiles.db`, and started with
//! `Lunar Client.exe --launch <profile id>`, which works whether the launcher is open or not.

use super::launcher_common::{
    clean_title, existing_file, installed_game, native_dir, uninstall_entries_with,
};
use super::minecraft::shown_title;
use super::{DetectedGame, LaunchTarget, StoreConnector, TempSqliteCopy};
use rusqlite::Row;
use std::env;
use std::path::{Path, PathBuf};

const LAUNCHER_EXE: &str = "Lunar Client.exe";

pub struct LunarConnector;

impl StoreConnector for LunarConnector {
    fn id(&self) -> &'static str {
        "lunar"
    }

    fn name(&self) -> &'static str {
        "Lunar Client"
    }

    fn scan(&self) -> Vec<DetectedGame> {
        let (Some(home), Some(launcher)) = (env::var_os("USERPROFILE"), locate_launcher()) else {
            return Vec::new();
        };
        scan_profiles(&PathBuf::from(home).join(".lunarclient"), &launcher)
    }
}

fn locate_launcher() -> Option<PathBuf> {
    let usual = env::var_os("LOCALAPPDATA").and_then(|local| {
        existing_file(
            PathBuf::from(local)
                .join("Programs")
                .join("lunarclient")
                .join(LAUNCHER_EXE),
        )
    });
    usual.or_else(|| {
        // "C:\...\Uninstall Lunar Client.exe" /currentuser
        uninstall_entries_with("uninstall lunar client.exe")
            .iter()
            .filter_map(|entry| entry.uninstall_string.trim_start_matches('"').split('"').next())
            .filter_map(|uninstaller| Path::new(uninstaller).parent())
            .find_map(|dir| existing_file(dir.join(LAUNCHER_EXE)))
    })
}

struct Profile {
    id: String,
    title: String,
    last_played_unix: u64,
}

/// `None` for what cannot be started, or only exists for the time of a launch.
fn read_profile(row: &Row) -> Option<Profile> {
    // Older launchers do not have every column
    let text = |column: &str| row.get::<_, Option<String>>(column).ok().flatten().unwrap_or_default();
    let id = text("id");
    if id.trim().is_empty() || id.starts_with('-') || !text("temporary_of").is_empty() {
        return None;
    }

    let (name, version) = (clean_title(&text("name")), text("game_version"));
    // Lunar names a profile after the major version, whatever the version chosen in it
    let title = if name.is_empty() || name == format!("Minecraft {}", text("major_game_version")) {
        let vanilla = if text("type") == "vanilla" { " (vanilla)" } else { "" };
        format!("Minecraft {version}{vanilla}")
    } else {
        shown_title(&name)
    };
    let played_ms = row.get::<_, Option<i64>>("last_played_at").ok().flatten().unwrap_or(0);
    Some(Profile {
        id,
        title,
        last_played_unix: u64::try_from(played_ms).unwrap_or(0) / 1000,
    })
}

fn scan_profiles(data_dir: &Path, launcher_exe: &Path) -> Vec<DetectedGame> {
    if !launcher_exe.is_file() {
        return Vec::new();
    }
    let Some(copy) = TempSqliteCopy::open(&data_dir.join("db"), "profiles.db") else {
        return Vec::new();
    };
    let Some(mut stmt) = copy
        .conn()
        .and_then(|db| db.prepare("SELECT * FROM profiles ORDER BY rowid").ok())
    else {
        return Vec::new();
    };
    let Ok(rows) = stmt.query_map([], |row| Ok(read_profile(row))) else {
        return Vec::new();
    };

    // The game is the Java that Lunar keeps in there, its launcher lives elsewhere
    let install_dir = native_dir(&data_dir.to_string_lossy());
    rows.flatten()
        .flatten()
        .map(|profile| DetectedGame {
            last_played_unix: profile.last_played_unix,
            ..installed_game(
                "lunar",
                "Lunar Client",
                &profile.id,
                profile.title,
                install_dir.clone(),
                LaunchTarget::Executable {
                    path: launcher_exe.to_string_lossy().into_owned(),
                    args: vec!["--launch".to_string(), profile.id.clone()],
                    working_dir: None,
                },
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::launcher_common::temp_game_dir;
    use super::super::{manual, search_title, LaunchTarget};
    use super::*;
    use crate::switcher::{process_path_matches_target, WatchTarget};
    use rusqlite::Connection;
    use std::fs;
    use std::path::PathBuf;

    const COLUMNS: &str = "id TEXT, name TEXT, type TEXT, major_game_version TEXT, game_version TEXT";

    /// Data folder of Lunar and its launcher, with these columns and rows.
    fn lunar(test: &str, columns: &str, rows: &[&str]) -> (PathBuf, PathBuf) {
        let root = temp_game_dir(test);
        let exe = root.join("Lunar Client.exe");
        fs::write(&exe, b"mz").unwrap();
        fs::create_dir_all(root.join("db")).unwrap();
        let db = Connection::open(root.join("db").join("profiles.db")).unwrap();
        db.execute_batch(&format!("CREATE TABLE profiles ({columns})")).unwrap();
        for row in rows {
            db.execute_batch(&format!("INSERT INTO profiles VALUES ({row})")).unwrap();
        }
        (root, exe)
    }

    #[test]
    fn each_profile_is_a_game_named_after_its_exact_version() {
        let (root, exe) = lunar(
            "lunar_titles",
            COLUMNS,
            &[
                "'a', 'Minecraft 1.8', 'lunar', '1.8', '1.8.9'",
                "'b', 'Minecraft 1.8', 'vanilla', '1.8', '1.8.9'",
                "'c', 'Minecraft 26', 'lunar', '26', '26.3'",
                "'d', 'Soirée Skyblock', 'lunar', '1.21', '1.21.11'",
                "'e', '1.20 PvP', 'lunar', '1.20', '1.20'",
            ],
        );
        let games = scan_profiles(&root, &exe);
        let shown: Vec<(&str, &str)> = games.iter().map(|g| (g.id.as_str(), g.title.as_str())).collect();
        assert_eq!(
            shown,
            [
                ("lunar:a", "Minecraft 1.8.9"),
                ("lunar:b", "Minecraft 1.8.9 (vanilla)"),
                ("lunar:c", "Minecraft 26.3"),
                ("lunar:d", "Soirée Skyblock"),
                ("lunar:e", "Minecraft 1.20 PvP"),
            ]
        );
        for game in &games {
            assert_eq!((game.store_id.as_str(), game.store_name.as_str()), ("lunar", "Lunar Client"));
            assert_eq!(search_title(&game.id, &game.title), "Minecraft");
        }
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_profile_is_started_by_its_id_and_followed_by_the_java_of_lunar() {
        let (root, exe) = lunar("lunar_launch", COLUMNS, &["'2fda-18', 'Minecraft 26', 'lunar', '26', '26.3'"]);
        let games = scan_profiles(&root, &exe);
        assert_eq!(games.len(), 1);
        let exe = exe.to_string_lossy().into_owned();
        assert_eq!(
            games[0].launch_target,
            LaunchTarget::Executable {
                path: exe.clone(),
                args: vec!["--launch".to_string(), "2fda-18".to_string()],
                working_dir: None,
            }
        );
        let _ = fs::remove_dir_all(root);

        // The launcher stays open after the game: only the Java it brings is the game
        let launcher = r"C:\Users\Alice\AppData\Local\Programs\lunarclient\Lunar Client.exe";
        let data = r"C:\Users\Alice\.lunarclient";
        let target = manual::choose_watch_target_with_profile(
            launcher,
            Some(data),
            Some(Path::new(r"C:\Users\Alice")),
            &[],
        );
        assert_eq!(target, WatchTarget::Folder(data.to_string()));
        let java = r"C:\Users\Alice\.lunarclient\jre\81e7\zulu25\bin\javaw.exe";
        assert!(process_path_matches_target(java, &target));
        assert!(!process_path_matches_target(launcher, &target));
    }

    #[test]
    fn the_last_game_of_each_profile_comes_from_lunar() {
        let (root, exe) = lunar(
            "lunar_played",
            &format!("{COLUMNS}, last_played_at INTEGER, temporary_of TEXT"),
            &[
                "'a', 'Minecraft 26', 'lunar', '26', '26.3', 1797862940650, NULL",
                "'b', 'Minecraft 1.8', 'lunar', '1.8', '1.8.9', NULL, NULL",
                // Copy Lunar makes for one launch only
                "'c', 'Minecraft 26', 'lunar', '26', '26.3', 1797862940650, 'a'",
            ],
        );
        let games = scan_profiles(&root, &exe);
        let played: Vec<(&str, u64)> = games.iter().map(|g| (g.id.as_str(), g.last_played_unix)).collect();
        assert_eq!(played, [("lunar:a", 1_797_862_940), ("lunar:b", 0)]);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn nothing_is_listed_without_a_launcher_or_readable_profiles() {
        let (root, exe) = lunar(
            "lunar_broken",
            COLUMNS,
            &[
                "'', 'Minecraft 26', 'lunar', '26', '26.3'",
                "NULL, 'Minecraft 26', 'lunar', '26', '26.3'",
                "'--dir', 'Minecraft 26', 'lunar', '26', '26.3'",
                "'ok', 'Minecraft 26', 'lunar', '26', '26.3'",
            ],
        );
        let ids: Vec<String> = scan_profiles(&root, &exe).into_iter().map(|g| g.id).collect();
        assert_eq!(ids, ["lunar:ok"]);
        assert!(scan_profiles(&root, &root.join("missing.exe")).is_empty());
        fs::write(root.join("db").join("profiles.db"), b"not a database").unwrap();
        assert!(scan_profiles(&root, &exe).is_empty());
        let _ = fs::remove_dir_all(root);
    }
}
