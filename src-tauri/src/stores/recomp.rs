//! Console games recompiled for the PC. They belong to no shop: each project keeps its own notes.
//!
//! Recompia and Longshot write down where their game is; the others are looked for in the watched folders.
//! Vesper only starts games already built on this PC.

use super::launcher_common::{existing_file, installed_game, native_dir, read_text_lossy, uninstall_entries_with};
use super::manual::{is_ignored_directory_name, is_lnk_path, resolve_lnk_shortcut};
use super::{path_mtime_unix, DetectedGame, LaunchTarget, StoreConnector};
use crate::settings::ManualGameEntry;
use crate::switcher::{normalize_windows_path, process_path_matches_folder};
use serde_json::Value;
use std::collections::VecDeque;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

pub const STORE_ID: &str = "recomp";
const STORE_NAME: &str = "Recomp";

pub const POKOPIA: &str = "Pokémon Pokopia";
pub const COOP_ID: &str = "recomp:pokopia-coop";

const RECOMPIA_EXE: &str = "Recompia.exe";
const LONGSHOT_LAUNCHER_EXE: &str = "LongshotLauncher.exe";
const MARIO_KART_EXE: &str = "mkw.exe";
const MAJORA_EXE: &str = "Zelda64Recompiled.exe";
const PORTABLE_EXES: [&str; 3] = [RECOMPIA_EXE, MARIO_KART_EXE, MAJORA_EXE];

const MAX_DEPTH: usize = 3;
const MAX_ENTRIES: usize = 8_000;

pub struct RecompConnector {
    watched_folders: Vec<String>,
}

impl RecompConnector {
    pub fn new(watched_folders: &[String]) -> Self {
        Self { watched_folders: watched_folders.to_vec() }
    }
}

impl StoreConnector for RecompConnector {
    fn id(&self) -> &'static str {
        STORE_ID
    }

    fn name(&self) -> &'static str {
        STORE_NAME
    }

    fn scan(&self) -> Vec<DetectedGame> {
        let found = find_portable(&self.watched_folders);
        let appdata = env::var_os("APPDATA").map(PathBuf::from);
        let local = env::var_os("LOCALAPPDATA").map(PathBuf::from);
        let mut games = recompia(appdata.as_deref(), &found);
        let others = [
            local.as_deref().and_then(|local| longshot(local, &longshot_launcher(local)?)),
            newest(&found, MARIO_KART_EXE, |exe| mario_kart_is_built(exe)).map(|exe| {
                game("mario-kart-world", "Mario Kart World", parent_of(&exe), &exe, &["--play"])
            }),
            newest(&found, MAJORA_EXE, |_| true).map(|exe| {
                game("majoras-mask", "The Legend of Zelda: Majora's Mask", parent_of(&exe), &exe, &[])
            }),
        ];
        games.extend(others.into_iter().flatten());
        games
    }
}

fn game(key: &str, title: &str, install_dir: &Path, exe: &Path, args: &[&str]) -> DetectedGame {
    installed_game(
        STORE_ID,
        STORE_NAME,
        key,
        title.to_string(),
        native_dir(&install_dir.to_string_lossy()),
        LaunchTarget::Executable {
            path: native_dir(&exe.to_string_lossy()),
            args: args.iter().map(|a| a.to_string()).collect(),
            working_dir: Some(native_dir(&parent_of(exe).to_string_lossy())),
        },
    )
}

fn parent_of(path: &Path) -> &Path {
    path.parent().unwrap_or(path)
}

fn has_name(path: &Path, name: &str) -> bool {
    path.file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(name))
}

fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_str(&read_text_lossy(path)?).ok()
}

/// The known programs of the watched folders, the closest to their root first.
fn find_portable(folders: &[String]) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for folder in folders {
        let mut visited = 0;
        let mut queue = VecDeque::from([(PathBuf::from(folder), 0)]);
        while let Some((dir, depth)) = queue.pop_front() {
            let Ok(entries) = fs::read_dir(&dir) else {
                continue;
            };
            let before = found.len();
            let mut inside = Vec::new();
            for entry in entries.flatten() {
                visited += 1;
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                let path = entry.path();
                if kind.is_file() && PORTABLE_EXES.iter().any(|exe| has_name(&path, exe)) {
                    found.push(path);
                } else if kind.is_dir()
                    && depth < MAX_DEPTH
                    && !is_ignored_directory_name(&entry.file_name().to_string_lossy())
                {
                    inside.push((path, depth + 1));
                }
            }
            // A game does not hold another one
            if found.len() == before {
                queue.extend(inside);
            }
            if visited >= MAX_ENTRIES {
                break;
            }
        }
    }
    found
}

/// Old versions are often kept beside the new one.
fn newest(found: &[PathBuf], exe: &str, is_ready: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    found
        .iter()
        .filter(|path| has_name(path, exe) && is_ready(path))
        .max_by_key(|path| path_mtime_unix(path))
        .cloned()
}

/* ---------- Recompia (Pokémon Pokopia) ---------- */

fn recompia_is_built(dir: &Path) -> bool {
    dir.join("pkp.exe").is_file() && dir.join("build").join("done.json").is_file()
}

/// Its own version, at the top of its changelog.
fn recompia_version(launcher: &Path) -> Option<(u32, u32)> {
    read_text_lossy(&parent_of(launcher).join("CHANGELOG.txt"))
        .and_then(|text| {
            text.lines()
                .filter_map(|line| line.strip_prefix("## "))
                .find_map(|title| {
                    let version = title.split_whitespace().next()?.trim_start_matches('v');
                    let mut numbers = version.split('.').map(|n| n.parse::<u32>().ok());
                    Some((numbers.next()??, numbers.next()??))
                })
        })
}

/// The game alone, and in co-op when this version offers it.
fn recompia(appdata: Option<&Path>, found: &[PathBuf]) -> Vec<DetectedGame> {
    let notes = appdata
        .and_then(|dir| read_json(&dir.join("org.pkp-recomp.launcher").join("launcher.json")))
        .unwrap_or_default();
    let noted = |key: &str| {
        notes[key].as_str().map(native_dir).filter(|dir| !dir.is_empty()).map(PathBuf::from)
    };
    // Only set when the game is not beside its launcher
    let elsewhere = noted("game_dir");
    let game_dir = |launcher: &Path| elsewhere.clone().unwrap_or_else(|| parent_of(launcher).to_path_buf());

    let launcher = noted("renamed_in")
        .and_then(|dir| existing_file(dir.join(RECOMPIA_EXE)))
        .filter(|exe| recompia_is_built(&game_dir(exe)))
        .or_else(|| newest(found, RECOMPIA_EXE, |exe| recompia_is_built(&game_dir(exe))));
    let Some(launcher) = launcher else {
        return Vec::new();
    };
    let (dir, version) = (game_dir(&launcher), recompia_version(&launcher));
    let args: &[&str] = if version.is_some_and(|v| v >= (0, 21)) { &["--play"] } else { &[] };
    let mut games = vec![game("pokopia", POKOPIA, &dir, &launcher, args)];

    // `--play` is for one player: hosting and joining are done in the window of Recompia, made for controllers.
    // Since 0.25 it hides co-op, unless its settings ask for it.
    if notes["show_coop"] == true || version.is_some_and(|v| v < (0, 25)) {
        games.push(game("pokopia-coop", "Pokémon Pokopia Co-op", &dir, &launcher, &[]));
    }
    games
}

/* ---------- Longshot (Ocarina of Time) ---------- */

fn longshot_launcher(local: &Path) -> Option<PathBuf> {
    existing_file(local.join("Programs").join("LongshotLauncher").join(LONGSHOT_LAUNCHER_EXE)).or_else(|| {
        uninstall_entries_with(LONGSHOT_LAUNCHER_EXE)
            .iter()
            .find_map(|entry| existing_file(Path::new(&native_dir(&entry.install_location)).join(LONGSHOT_LAUNCHER_EXE)))
    })
}

/// `--play` alone starts the default version, as the shortcut made by Longshot does.
fn longshot(local: &Path, launcher: &Path) -> Option<DetectedGame> {
    let notes = read_json(&local.join("LongshotLauncher").join("builds.json"))?;
    let builds = notes["builds"].as_array()?;
    let build = builds.iter().find(|b| b["default"] == true).or_else(|| builds.first())?;
    let dir = PathBuf::from(native_dir(build["folder"].as_str()?));
    dir.join("longshot.exe").is_file().then(|| {
        game("ocarina-of-time", "The Legend of Zelda: Ocarina of Time", &dir, launcher, &["--play"])
    })
}

/* ---------- mkw-recomp (Mario Kart World) ---------- */

/// The program is only a launcher until the setup has made the library of the game.
fn mario_kart_is_built(exe: &Path) -> bool {
    const LIBRARY: &str = "mkwgame.dll";
    let dir = parent_of(exe);
    dir.join(LIBRARY).is_file()
        || read_text_lossy(&dir.join("mkw.ini")).is_some_and(|ini| {
            ini.lines()
                .filter_map(|line| line.split_once('='))
                .find(|(key, _)| key.trim().eq_ignore_ascii_case("game_dir"))
                .is_some_and(|(_, chosen)| dir.join(native_dir(chosen)).join(LIBRARY).is_file())
        })
}

/// A game added by hand keeps its own card, with the name and the cover chosen for it.
pub fn drop_added_by_hand(detected: &mut Vec<DetectedGame>, manual_games: &[ManualGameEntry]) {
    if detected.is_empty() {
        return;
    }
    let by_hand: Vec<String> = manual_games
        .iter()
        .map(|entry| {
            let path = Path::new(&entry.exe_path);
            if is_lnk_path(path) {
                resolve_lnk_shortcut(path).map(|l| l.target_path).unwrap_or_default()
            } else {
                entry.exe_path.clone()
            }
        })
        .filter(|exe| !exe.is_empty())
        .collect();
    detected.retain(|game| {
        let LaunchTarget::Executable { path, .. } = &game.launch_target else {
            return true;
        };
        !by_hand.iter().any(|exe| {
            normalize_windows_path(exe) == normalize_windows_path(path)
                // The game added by hand is the one for one player
                || (game.id != COOP_ID && process_path_matches_folder(exe, &game.install_dir))
        })
    });
}

#[cfg(test)]
mod tests {
    use super::super::launcher_common::temp_game_dir;
    use super::*;

    fn write(path: PathBuf, text: &str) -> PathBuf {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        path
    }

    fn started(game: &DetectedGame) -> (String, Vec<String>) {
        match &game.launch_target {
            LaunchTarget::Executable { path, args, .. } => (path.clone(), args.clone()),
            other => panic!("{other:?}"),
        }
    }

    fn folder(dir: &Path) -> Vec<String> {
        vec![dir.to_string_lossy().into_owned()]
    }

    #[test]
    fn recompia_is_found_from_its_notes_once_built() {
        let root = temp_game_dir("recompia");
        let dir = root.join("Recompia-0.18.1");
        let launcher = write(dir.join(RECOMPIA_EXE), "x");
        write(dir.join("pkp.exe"), "x");
        write(dir.join("CHANGELOG.txt"), "# Changelog\n\n## Unreleased\n\n## 0.24.1 (build B)\n\n## 0.18.0\n");
        let notes = serde_json::json!({ "game_dir": "", "renamed_in": dir.to_string_lossy() });
        write(root.join("org.pkp-recomp.launcher").join("launcher.json"), &notes.to_string());
        assert!(recompia(Some(&root), &[]).is_empty(), "not built yet");

        write(dir.join("build").join("done.json"), "{}");
        let game = recompia(Some(&root), &[]).remove(0);
        assert_eq!((game.id.as_str(), game.title.as_str()), ("recomp:pokopia", "Pokémon Pokopia"));
        assert_eq!(game.install_dir, dir.to_string_lossy());
        assert_eq!(started(&game), (launcher.to_string_lossy().into_owned(), vec!["--play".to_string()]));

        // Without its notes, from the watched folders
        assert!(recompia(None, &[]).is_empty());
        assert!(!recompia(None, &find_portable(&folder(&root))).is_empty());

        // Older ones do not know --play: their window opens
        write(dir.join("CHANGELOG.txt"), "## 0.18.1\n\n## 0.17.0\n");
        assert!(started(&recompia(Some(&root), &[])[0]).1.is_empty());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn co_op_opens_the_window_of_recompia_when_it_offers_it() {
        let root = temp_game_dir("recompia_coop");
        let dir = root.join("Recompia");
        for file in [RECOMPIA_EXE, "pkp.exe", r"build\done.json"] {
            write(dir.join(file), "x");
        }
        for (version, asked, offered) in [("0.24.1", false, true), ("0.25.11", false, false), ("0.25.11", true, true)] {
            write(dir.join("CHANGELOG.txt"), &format!("## {version} (build)\n"));
            let notes = serde_json::json!({ "renamed_in": dir.to_string_lossy(), "show_coop": asked });
            write(root.join("org.pkp-recomp.launcher").join("launcher.json"), &notes.to_string());
            let mut games = recompia(Some(&root), &[]);
            let coop = games.iter().find(|g| g.id == COOP_ID);
            assert_eq!(coop.is_some(), offered, "{version} {asked}");
            let Some(coop) = coop else { continue };
            assert!(started(coop).1.is_empty(), "--play would start the game for one player");
            assert_eq!(coop.search_title(), POKOPIA);
            assert_ne!(coop.title, games[0].title, "the running game is known by its title");

            let by_hand = serde_json::from_value(
                serde_json::json!({ "id": "manual:x", "title": "X", "exe_path": dir.join("pkp.exe") }),
            );
            drop_added_by_hand(&mut games, &[by_hand.unwrap()]);
            assert_eq!(games.iter().map(|g| g.id.as_str()).collect::<Vec<_>>(), [COOP_ID]);
        }
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn longshot_starts_its_default_version_and_follows_its_folder() {
        let root = temp_game_dir("longshot");
        let launcher = write(root.join("Programs").join("LongshotLauncher").join(LONGSHOT_LAUNCHER_EXE), "x");
        let (old, new) = (root.join("v3.1.0"), root.join("v3.2.0"));
        write(old.join("longshot.exe"), "x");
        let notes = serde_json::json!({ "builds": [
            { "folder": old.to_string_lossy(), "default": false },
            { "folder": new.to_string_lossy(), "default": true },
        ]});
        write(root.join("LongshotLauncher").join("builds.json"), &notes.to_string());
        assert_eq!(longshot_launcher(&root).as_deref(), Some(launcher.as_path()));
        assert!(longshot(&root, &launcher).is_none(), "default version removed");

        write(new.join("longshot.exe"), "x");
        let game = longshot(&root, &launcher).unwrap();
        assert_eq!(game.id, "recomp:ocarina-of-time");
        assert_eq!(game.install_dir, new.to_string_lossy());
        assert_eq!(started(&game), (launcher.to_string_lossy().into_owned(), vec!["--play".to_string()]));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn the_others_are_found_in_the_watched_folders() {
        let root = temp_game_dir("portable");
        let kart = write(root.join("Recomps").join("mkw-recomp").join("mkw.exe"), "x");
        write(root.join("Zelda64").join("zelda64recompiled.exe"), "x");
        write(root.join("a").join("b").join("c").join("d").join(MAJORA_EXE), "too deep");
        let found = find_portable(&folder(&root));
        assert_eq!(found.len(), 2, "{found:?}");

        assert!(!mario_kart_is_built(&kart));
        // Built in another folder, chosen in its settings
        let data = root.join("données");
        write(kart.with_file_name("mkw.ini"), &format!("[paths]\ngame_dir = {}\n", data.display()));
        assert!(!mario_kart_is_built(&kart));
        write(data.join("mkwgame.dll"), "x");
        assert!(mario_kart_is_built(&kart));

        let games = RecompConnector::new(&folder(&root)).scan();
        let has = |id: &str| games.iter().any(|g| g.id == id);
        assert!(has("recomp:mario-kart-world") && has("recomp:majoras-mask"));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_game_added_by_hand_is_not_listed_twice() {
        let by_hand = |exe: &str| -> ManualGameEntry {
            serde_json::from_value(serde_json::json!({ "id": "manual:x", "title": "X", "exe_path": exe })).unwrap()
        };
        let detected = || {
            vec![game("ocarina-of-time", "Z", Path::new(r"A:\Switch2\v3.2.0"), Path::new(r"C:\L\LongshotLauncher.exe"), &[])]
        };
        for (exe, kept) in [
            (r"a:\switch2\v3.2.0\longshot.exe", 0),
            (r"C:\L\LongshotLauncher.exe", 0),
            (r"A:\Switch2\autre.exe", 1),
        ] {
            let mut games = detected();
            drop_added_by_hand(&mut games, &[by_hand(exe)]);
            assert_eq!(games.len(), kept, "{exe}");
        }
    }

    #[test]
    #[ignore = "reads the games recompiled on this PC; read-only"]
    fn real_recompiled_games() {
        for g in RecompConnector::new(&[]).scan() {
            println!("{} | {} | {} | {:?}", g.id, g.title, g.install_dir, g.launch_target);
        }
    }
}
