//! HoYoPlay / HoYoverse connector (Genshin Impact, Honkai: Star Rail, Zenless Zone Zero, Honkai Impact 3rd).
//!
//! Detects installed games via Windows Uninstall entries (HoYoPlay / miHoYo / Cognosphere or known
//! game titles) and HoYoPlay config files under `%APPDATA%\Cognosphere\HYP` and `%LOCALAPPDATA%\HoYoPlay`.

use super::launcher_common::{
    clean_title, installed_game, native_dir, read_text_lossy, uninstall_entries_with,
    UninstallEntry,
};
use super::{DetectedGame, LaunchTarget, StoreConnector};
use serde_json::Value;
use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

pub struct HoYoPlayConnector;

impl StoreConnector for HoYoPlayConnector {
    fn id(&self) -> &'static str {
        "hoyoplay"
    }

    fn name(&self) -> &'static str {
        "HoYoPlay"
    }

    fn scan(&self) -> Vec<DetectedGame> {
        let mut seen_keys = HashSet::new();
        let mut seen_dirs = HashSet::new();
        let mut games = Vec::new();

        // 1. Windows Uninstall registry entries
        let mut entries = Vec::new();
        for marker in [
            "hoyoplay",
            "mihoyo",
            "cognosphere",
            "genshin",
            "star rail",
            "zenless",
            "honkai",
        ] {
            entries.extend(uninstall_entries_with(marker));
        }
        for game in detect_from_uninstall_entries(&entries) {
            record_unique(game, &mut seen_keys, &mut seen_dirs, &mut games);
        }

        // 2. HoYoPlay / Cognosphere HYP config directories
        for config_dir in hoyo_config_dirs() {
            for game in scan_hoyo_config_dir(&config_dir) {
                record_unique(game, &mut seen_keys, &mut seen_dirs, &mut games);
            }
        }

        games
    }
}

struct KnownHoYoGame {
    key: &'static str,
    title: &'static str,
    executables: &'static [&'static str],
    title_hints: &'static [&'static str],
}

const KNOWN_GAMES: &[KnownHoYoGame] = &[
    KnownHoYoGame {
        key: "genshin_impact",
        title: "Genshin Impact",
        executables: &["GenshinImpact.exe", "YuanShen.exe"],
        title_hints: &["genshin impact", "yuanshen"],
    },
    KnownHoYoGame {
        key: "honkai_star_rail",
        title: "Honkai: Star Rail",
        executables: &["StarRail.exe"],
        title_hints: &["honkai: star rail", "honkai star rail", "starrail"],
    },
    KnownHoYoGame {
        key: "zenless_zone_zero",
        title: "Zenless Zone Zero",
        executables: &["ZenlessZoneZero.exe"],
        title_hints: &["zenless zone zero"],
    },
    KnownHoYoGame {
        key: "honkai_impact_3rd",
        title: "Honkai Impact 3rd",
        executables: &["BH3.exe"],
        title_hints: &["honkai impact 3rd", "honkai impact 3"],
    },
];

fn record_unique(
    game: DetectedGame,
    seen_keys: &mut HashSet<String>,
    seen_dirs: &mut HashSet<String>,
    games: &mut Vec<DetectedGame>,
) {
    let norm_dir = game.install_dir.to_ascii_lowercase();
    if seen_keys.insert(game.id.clone()) && seen_dirs.insert(norm_dir) {
        games.push(game);
    }
}

fn hoyo_config_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(appdata) = env::var_os("APPDATA") {
        let hyp = PathBuf::from(appdata).join("Cognosphere").join("HYP");
        if hyp.is_dir() {
            dirs.push(hyp);
        }
    }
    if let Some(local_appdata) = env::var_os("LOCALAPPDATA") {
        let hoyo = PathBuf::from(local_appdata).join("HoYoPlay");
        if hoyo.is_dir() {
            dirs.push(hoyo);
        }
    }
    dirs
}

fn strip_icon_index(raw: &str) -> String {
    let trimmed = raw.trim().trim_matches('"');
    match trimmed.rsplit_once(',') {
        Some((before, after)) if after.trim().chars().all(|c| c.is_ascii_digit() || c == '-') => {
            before.trim().trim_matches('"').to_string()
        }
        _ => trimmed.to_string(),
    }
}

fn find_exe_in_dir_or_children(dir: &Path, exe_names: &[&str]) -> Option<PathBuf> {
    for exe in exe_names {
        let direct = dir.join(exe);
        if direct.is_file() {
            return Some(direct);
        }
    }
    // Classic HoYoverse layout nests the actual game one level down (e.g. "Genshin Impact game/GenshinImpact.exe").
    let Ok(entries) = fs::read_dir(dir) else {
        return None;
    };
    for entry in entries.flatten() {
        let sub = entry.path();
        if !sub.is_dir() {
            continue;
        }
        for exe in exe_names {
            let nested = sub.join(exe);
            if nested.is_file() {
                return Some(nested);
            }
        }
    }
    None
}

pub(crate) fn find_hoyo_game_in_dir(dir: &Path) -> Option<DetectedGame> {
    if !dir.is_dir() {
        return None;
    }
    for spec in KNOWN_GAMES {
        if let Some(exe) = find_exe_in_dir_or_children(dir, spec.executables) {
            let game_dir = exe.parent().unwrap_or(dir);
            let install_dir = native_dir(&game_dir.to_string_lossy());
            return Some(installed_game(
                "hoyoplay",
                "HoYoPlay",
                spec.key,
                spec.title.to_string(),
                install_dir.clone(),
                LaunchTarget::Executable {
                    path: exe.to_string_lossy().to_string(),
                    args: Vec::new(),
                    working_dir: Some(install_dir),
                },
            ));
        }
    }
    None
}

fn match_spec_by_title(display_name: &str) -> Option<&'static KnownHoYoGame> {
    let lower = clean_title(display_name).to_ascii_lowercase();
    KNOWN_GAMES
        .iter()
        .find(|spec| spec.title_hints.iter().any(|hint| lower.contains(hint)))
}

pub(crate) fn detect_from_uninstall_entries(entries: &[UninstallEntry]) -> Vec<DetectedGame> {
    let mut seen_keys = HashSet::new();
    let mut seen_dirs = HashSet::new();
    let mut games = Vec::new();

    for entry in entries {
        let mut candidate_dirs = Vec::new();
        let install_loc = native_dir(&entry.install_location);
        if !install_loc.is_empty() {
            candidate_dirs.push(PathBuf::from(&install_loc));
        }
        let icon_path = strip_icon_index(&entry.display_icon);
        if !icon_path.is_empty() {
            let p = PathBuf::from(&icon_path);
            if let Some(parent) = p.parent() {
                if !candidate_dirs.iter().any(|d| d == parent) {
                    candidate_dirs.push(parent.to_path_buf());
                }
            }
        }

        let mut matched = false;
        for dir in &candidate_dirs {
            if let Some(game) = find_hoyo_game_in_dir(dir) {
                record_unique(game, &mut seen_keys, &mut seen_dirs, &mut games);
                matched = true;
                break;
            }
        }
        if matched {
            continue;
        }

        // Fallback: entry explicitly names a known HoYoverse game and has a `launcher.exe` in its folder.
        if let Some(spec) = match_spec_by_title(&entry.display_name) {
            for dir in &candidate_dirs {
                let launcher = dir.join("launcher.exe");
                if launcher.is_file() {
                    let install_dir = native_dir(&dir.to_string_lossy());
                    let game = installed_game(
                        "hoyoplay",
                        "HoYoPlay",
                        spec.key,
                        spec.title.to_string(),
                        install_dir.clone(),
                        LaunchTarget::Executable {
                            path: launcher.to_string_lossy().to_string(),
                            args: Vec::new(),
                            working_dir: Some(install_dir),
                        },
                    );
                    record_unique(game, &mut seen_keys, &mut seen_dirs, &mut games);
                    break;
                }
            }
        }
    }

    games
}

fn collect_paths_from_json(value: &Value, out: &mut Vec<PathBuf>) {
    match value {
        Value::Object(map) => {
            for (k, v) in map {
                let kl = k.to_ascii_lowercase();
                if (kl.contains("install_path")
                    || kl.contains("installpath")
                    || kl.contains("game_path")
                    || kl == "path")
                    && v.is_string()
                {
                    if let Some(s) = v.as_str() {
                        let cleaned = native_dir(s);
                        if !cleaned.is_empty() {
                            out.push(PathBuf::from(cleaned));
                        }
                    }
                } else {
                    collect_paths_from_json(v, out);
                }
            }
        }
        Value::Array(items) => {
            for item in items {
                collect_paths_from_json(item, out);
            }
        }
        _ => {}
    }
}

fn collect_paths_from_ini(content: &str, out: &mut Vec<PathBuf>) {
    for line in content.lines() {
        let trimmed = line.trim();
        let Some((k, v)) = trimmed.split_once('=') else {
            continue;
        };
        let kl = k.trim().to_ascii_lowercase();
        if kl == "game_install_path" || kl == "install_path" {
            let cleaned = native_dir(v);
            if !cleaned.is_empty() {
                out.push(PathBuf::from(cleaned));
            }
        }
    }
}

fn walk_config_files(dir: &Path, depth: usize, paths: &mut Vec<PathBuf>) {
    if depth > 3 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            walk_config_files(&p, depth + 1, paths);
        } else if p.is_file() {
            let ext = p
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_ascii_lowercase());
            match ext.as_deref() {
                Some("json") => {
                    if let Some(text) = read_text_lossy(&p) {
                        if let Ok(val) = serde_json::from_str::<Value>(&text) {
                            collect_paths_from_json(&val, paths);
                        }
                    }
                }
                Some("ini") => {
                    if let Some(text) = read_text_lossy(&p) {
                        collect_paths_from_ini(&text, paths);
                    }
                }
                _ => {}
            }
        }
    }
}

pub(crate) fn scan_hoyo_config_dir(config_dir: &Path) -> Vec<DetectedGame> {
    if !config_dir.is_dir() {
        return Vec::new();
    }
    let mut candidate_dirs = Vec::new();
    walk_config_files(config_dir, 0, &mut candidate_dirs);

    let mut seen_keys = HashSet::new();
    let mut seen_dirs = HashSet::new();
    let mut games = Vec::new();

    for dir in candidate_dirs {
        if let Some(game) = find_hoyo_game_in_dir(&dir) {
            record_unique(game, &mut seen_keys, &mut seen_dirs, &mut games);
        }
    }

    games
}

#[cfg(test)]
mod tests {
    use super::super::launcher_common::temp_game_dir;
    use super::*;

    #[test]
    fn detects_games_from_uninstall_entries_direct_and_nested() {
        let root = temp_game_dir("hoyo_reg");
        let genshin_root = root.join("Genshin Impact");
        let genshin_nested = genshin_root.join("Genshin Impact game");
        fs::create_dir_all(&genshin_nested).unwrap();
        let genshin_exe = genshin_nested.join("GenshinImpact.exe");
        fs::write(&genshin_exe, b"mz").unwrap();

        let zzz_dir = root.join("ZenlessZoneZero");
        fs::create_dir_all(&zzz_dir).unwrap();
        let zzz_launcher = zzz_dir.join("launcher.exe");
        fs::write(&zzz_launcher, b"mz").unwrap();

        let entries = vec![
            UninstallEntry {
                display_name: "Genshin Impact".into(),
                install_location: genshin_root.to_string_lossy().into_owned(),
                uninstall_string: r#""C:\Program Files\HoYoPlay\uninstall.exe""#.into(),
                ..Default::default()
            },
            UninstallEntry {
                display_name: "Zenless Zone Zero".into(),
                install_location: zzz_dir.to_string_lossy().into_owned(),
                uninstall_string: r#""C:\Program Files\HoYoPlay\uninstall.exe""#.into(),
                ..Default::default()
            },
            // HoYoPlay launcher itself without any game exe must be ignored
            UninstallEntry {
                display_name: "HoYoPlay".into(),
                install_location: root.join("EmptyLauncher").to_string_lossy().into_owned(),
                uninstall_string: r#""C:\Program Files\HoYoPlay\uninstall.exe""#.into(),
                ..Default::default()
            },
        ];

        let games = detect_from_uninstall_entries(&entries);
        assert_eq!(games.len(), 2);

        let gi = games
            .iter()
            .find(|g| g.id == "hoyoplay:genshin_impact")
            .unwrap();
        assert_eq!(gi.title, "Genshin Impact");
        assert_eq!(
            gi.launch_target,
            LaunchTarget::Executable {
                path: genshin_exe.to_string_lossy().into_owned(),
                args: Vec::new(),
                working_dir: Some(native_dir(&genshin_nested.to_string_lossy())),
            }
        );

        let zzz = games
            .iter()
            .find(|g| g.id == "hoyoplay:zenless_zone_zero")
            .unwrap();
        assert_eq!(
            zzz.launch_target,
            LaunchTarget::Executable {
                path: zzz_launcher.to_string_lossy().into_owned(),
                args: Vec::new(),
                working_dir: Some(native_dir(&zzz_dir.to_string_lossy())),
            }
        );

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn scans_hoyo_config_json_and_ini() {
        let root = temp_game_dir("hoyo_cfg");
        let hsr_dir = root.join("StarRail");
        let hi3_dir = root.join("HonkaiImpact3rd");
        fs::create_dir_all(&hsr_dir).unwrap();
        fs::create_dir_all(&hi3_dir).unwrap();
        fs::write(hsr_dir.join("StarRail.exe"), b"mz").unwrap();
        fs::write(hi3_dir.join("BH3.exe"), b"mz").unwrap();

        let cfg_dir = root.join("HYP").join("1_1");
        fs::create_dir_all(&cfg_dir).unwrap();
        fs::write(
            cfg_dir.join("games.json"),
            serde_json::json!({
                "installed": [
                    { "game_install_path": hsr_dir.to_string_lossy() }
                ]
            })
            .to_string(),
        )
        .unwrap();
        fs::write(
            cfg_dir.join("config.ini"),
            format!("[General]\ngame_install_path={}\n", hi3_dir.to_string_lossy()),
        )
        .unwrap();

        let games = scan_hoyo_config_dir(&root.join("HYP"));
        assert_eq!(games.len(), 2);
        assert!(games.iter().any(|g| g.id == "hoyoplay:honkai_star_rail"));
        assert!(games.iter().any(|g| g.id == "hoyoplay:honkai_impact_3rd"));

        let _ = fs::remove_dir_all(root);
    }
}
