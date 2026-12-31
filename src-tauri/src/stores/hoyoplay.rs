//! HoYoPlay, the launcher of HoYoverse (Genshin Impact, Honkai: Star Rail, Zenless Zone Zero…): the folder of each
//! game is in the registry, `HYP\<version>\<game>_<region>`, value `GameInstallPath`, empty once it is uninstalled.
//! The launcher that comes with a single game, as on Epic, writes under `HYP\standalone` instead.
//! Games installed before HoYoPlay are in the list of programs of Windows.
//!
//! A game starts without its launcher. When it needs an update it says so, and HoYoPlay opens from Vesper.

use super::launcher_common::{clean_title, installed_game, native_dir, strip_icon_index, uninstall_entries_with, UninstallEntry};
use super::steam_owned::OwnedGame;
use super::{DetectedGame, LaunchTarget, StoreConnector};
use crate::covers::normalize_alnum;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

const STORE_ID: &str = "hoyoplay";
const STORE_NAME: &str = "HoYoPlay";
/// Address of the launcher outside China
pub const WORLDWIDE: &str = "hyp-global://";

pub struct HoYoPlayConnector;

impl StoreConnector for HoYoPlayConnector {
    fn id(&self) -> &'static str {
        STORE_ID
    }

    fn name(&self) -> &'static str {
        STORE_NAME
    }

    fn scan(&self) -> Vec<DetectedGame> {
        let mut seen_keys = HashSet::new();
        let mut seen_dirs = HashSet::new();
        let mut games = Vec::new();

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
        for game in installed(&registry()).into_iter().chain(detect_from_uninstall_entries(&entries)) {
            record_unique(game, &mut seen_keys, &mut seen_dirs, &mut games);
        }
        games
    }
}

/// A game HoYoPlay has in the registry, installed or not.
struct Known {
    /// Game and region: `hk4e_global`
    biz: String,
    /// Empty once uninstalled
    dir: String,
    /// Has a launcher of its own, which comes from another store
    standalone: bool,
}

/// The number of the version changes with the launcher and the region: every one is read.
fn registry() -> Vec<Known> {
    let mut known = Vec::new();
    #[cfg(windows)]
    {
        use super::win_reg::{list_subkeys, read_string};
        use windows::Win32::System::Registry::HKEY_CURRENT_USER;

        let keys = |path: &str| list_subkeys(HKEY_CURRENT_USER, path);
        let mut read = |path: &str, standalone: bool| {
            for biz in keys(path) {
                let dir = read_string(HKEY_CURRENT_USER, &format!(r"{path}\{biz}"), "GameInstallPath");
                known.push(Known { biz, dir: dir.unwrap_or_default(), standalone });
            }
        };
        for root in [r"Software\Cognosphere\HYP", r"Software\miHoYo\HYP"] {
            for version in keys(root).into_iter().filter(|version| version != "standalone") {
                read(&format!(r"{root}\{version}"), false);
            }
            let alone = format!(r"{root}\standalone");
            for version in keys(&alone) {
                for biz in keys(&format!(r"{alone}\{version}")) {
                    for id in keys(&format!(r"{alone}\{version}\{biz}")) {
                        read(&format!(r"{alone}\{version}\{biz}\{id}"), true);
                    }
                }
            }
        }
    }
    known
}

fn installed(entries: &[Known]) -> Vec<DetectedGame> {
    let mut seen_keys = HashSet::new();
    let mut seen_dirs = HashSet::new();
    let mut games = Vec::new();
    for entry in entries {
        let dir = PathBuf::from(native_dir(&entry.dir));
        // The registry outlives the game: its program does not
        if let Some(spec) = spec_of(&entry.biz).filter(|_| dir.is_absolute()) {
            if let Some(exe) = find_exe_in_dir_or_children(&dir, spec.executables) {
                record_unique(started_by(spec, &exe, &dir), &mut seen_keys, &mut seen_dirs, &mut games);
            }
        }
    }
    games
}

/// Games HoYoPlay knows on this PC, to install. They are all free.
pub fn owned_games() -> Vec<OwnedGame> {
    if launcher_uri().is_some() { to_install(&registry()) } else { Vec::new() }
}

fn to_install(entries: &[Known]) -> Vec<OwnedGame> {
    let here = installed(entries);
    KNOWN_GAMES
        .iter()
        .filter(|spec| {
            let id = format!("{STORE_ID}:{}", spec.key);
            entries.iter().any(|e| !e.standalone && spec_of(&e.biz).is_some_and(|s| s.key == spec.key))
                && !here.iter().any(|g| g.id == id)
        })
        .map(|spec| OwnedGame {
            id: format!("{STORE_ID}:{}", spec.key),
            store_id: STORE_ID,
            store_name: STORE_NAME,
            title: spec.title.to_string(),
            cover_data_url: spec.steam.map(|id| {
                format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{id}/library_600x900.jpg")
            }),
        })
        .collect()
}

/// The launcher itself, worldwide or Chinese. `None` when it is not on this PC.
pub fn launcher_uri() -> Option<&'static str> {
    #[cfg(windows)]
    {
        use windows::Win32::System::Registry::HKEY_CLASSES_ROOT;
        [("HYP-global", WORLDWIDE), ("HYP-cn", "hyp-cn://")]
            .into_iter()
            .find(|(scheme, _)| super::win_reg::has_key(HKEY_CLASSES_ROOT, scheme))
            .map(|(_, uri)| uri)
    }
    #[cfg(not(windows))]
    None
}

/// Opens the launcher on the page of this game.
pub fn install_uri(key: &str) -> Option<String> {
    page_uri(key, launcher_uri().unwrap_or(WORLDWIDE))
}

fn page_uri(key: &str, launcher: &str) -> Option<String> {
    let spec = KNOWN_GAMES.iter().find(|spec| spec.key == key)?;
    let region = if launcher == WORLDWIDE { "global" } else { "cn" };
    Some(format!("{launcher}launchgame?gamebiz={}_{region}", spec.code))
}

/// Epic gives each of these games its own launcher, which may install it out of the folder Epic knows.
pub fn drop_games_of_epic(detected: &mut Vec<DetectedGame>, already_found: &[DetectedGame]) {
    detected.retain(|game| {
        !already_found
            .iter()
            .any(|other| other.store_id == "epic" && normalize_alnum(&other.title) == normalize_alnum(&game.title))
    });
}

/// What HoYoPlay and Vesper know, for the report of a problem. `None` when it was never here.
pub fn summary() -> Option<String> {
    let known: Vec<String> = registry()
        .into_iter()
        .map(|k| format!("{}{}", k.biz, if k.dir.is_empty() { " (no folder)" } else { "" }))
        .collect();
    let found: Vec<String> = HoYoPlayConnector.scan().into_iter().map(|g| g.id).collect();
    let launcher = launcher_uri().is_some();
    (launcher || !known.is_empty() || !found.is_empty()).then(|| {
        format!("HoYoPlay: launcher {launcher}, known [{}], found [{}]", known.join(", "), found.join(", "))
    })
}

struct KnownHoYoGame {
    key: &'static str,
    /// Its name in the registry, before the region
    code: &'static str,
    /// Its number on Steam, for the cover
    steam: Option<u32>,
    title: &'static str,
    executables: &'static [&'static str],
    title_hints: &'static [&'static str],
}

const KNOWN_GAMES: &[KnownHoYoGame] = &[
    KnownHoYoGame {
        key: "genshin_impact",
        code: "hk4e",
        steam: None,
        title: "Genshin Impact",
        executables: &["GenshinImpact.exe", "YuanShen.exe"],
        title_hints: &["genshin impact", "yuanshen"],
    },
    KnownHoYoGame {
        key: "honkai_star_rail",
        code: "hkrpg",
        steam: None,
        title: "Honkai: Star Rail",
        executables: &["StarRail.exe"],
        title_hints: &["honkai: star rail", "honkai star rail", "starrail"],
    },
    KnownHoYoGame {
        key: "zenless_zone_zero",
        code: "nap",
        steam: None,
        title: "Zenless Zone Zero",
        executables: &["ZenlessZoneZero.exe"],
        title_hints: &["zenless zone zero"],
    },
    KnownHoYoGame {
        key: "honkai_impact_3rd",
        code: "bh3",
        steam: Some(1671200),
        title: "Honkai Impact 3rd",
        executables: &["BH3.exe"],
        title_hints: &["honkai impact 3rd", "honkai impact 3"],
    },
    KnownHoYoGame {
        key: "petit_planet",
        code: "hyg",
        steam: None,
        title: "Petit Planet",
        executables: &["PetitPlanet.exe"],
        title_hints: &["petit planet"],
    },
];

/// `hk4e_global` → Genshin Impact
fn spec_of(biz: &str) -> Option<&'static KnownHoYoGame> {
    let code = biz.split('_').next()?;
    KNOWN_GAMES.iter().find(|spec| spec.code.eq_ignore_ascii_case(code))
}

/// The game itself, from its own folder.
fn started_by(spec: &KnownHoYoGame, exe: &Path, dir: &Path) -> DetectedGame {
    let install_dir = native_dir(&exe.parent().unwrap_or(dir).to_string_lossy());
    installed_game(
        STORE_ID,
        STORE_NAME,
        spec.key,
        spec.title.to_string(),
        install_dir.clone(),
        LaunchTarget::Executable {
            path: exe.to_string_lossy().to_string(),
            args: Vec::new(),
            working_dir: Some(install_dir),
        },
    )
}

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
            return Some(started_by(spec, &exe, dir));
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

    fn known(biz: &str, dir: &str) -> Known {
        Known { biz: biz.into(), dir: dir.into(), standalone: false }
    }

    fn game_in(root: &Path, name: &str, program: &str) -> String {
        let dir = root.join(name);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(program), b"mz").unwrap();
        dir.display().to_string()
    }

    #[test]
    fn finds_the_games_of_the_registry_and_offers_the_others() {
        let root = temp_game_dir("hoyo_registry");
        let genshin = game_in(&root, "Genshin Impact game", "GenshinImpact.exe");
        let star_rail = game_in(&root, "Star Rail Games", "StarRail.exe");
        let planet = game_in(&root, "Petit Planet Game", "PetitPlanet.exe");
        let entries = [
            known("hk4e_global", &format!("{}/", genshin.replace('\\', "/"))),
            // Left by an earlier version of the launcher, then the right folder
            known("hkrpg_cn", &root.join("gone").display().to_string()),
            known("hkrpg_cn", &star_rail),
            Known { standalone: true, ..known("hyg_global", &planet) },
            // Never installed, then uninstalled, then a folder without its drive
            known("nap_global", ""),
            known("bh3_global", &game_in(&root, "Honkai", "readme.txt")),
            known("bh3_global", "Honkai"),
            // Not a game of the list
            known("xyz_global", &genshin),
        ];
        let games = installed(&entries);
        let found: Vec<_> = games.iter().map(|g| (g.id.as_str(), g.title.as_str())).collect();
        assert_eq!(
            found,
            [
                ("hoyoplay:genshin_impact", "Genshin Impact"),
                ("hoyoplay:honkai_star_rail", "Honkai: Star Rail"),
                ("hoyoplay:petit_planet", "Petit Planet"),
            ]
        );
        assert_eq!(games[0].install_dir, genshin);
        assert!(matches!(
            &games[0].launch_target,
            LaunchTarget::Executable { path, args, .. } if path.ends_with(r"\GenshinImpact.exe") && args.is_empty()
        ));

        let missing: Vec<_> = to_install(&entries).into_iter().map(|g| g.id).collect();
        assert_eq!(missing, ["hoyoplay:zenless_zone_zero", "hoyoplay:honkai_impact_3rd"]);
        // Its own launcher came from another store
        assert!(to_install(&[Known { standalone: true, ..known("hyg_global", "") }]).is_empty());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_game_of_epic_stays_there() {
        let game = |store: &str, title: &str, dir: &str| {
            installed_game(store, store, title, title.into(), dir.into(), LaunchTarget::ProtocolUri { uri: String::new() })
        };
        let mut found = vec![game("hoyoplay", "Honkai: Star Rail", r"D:\Rail"), game("hoyoplay", "Genshin Impact", r"D:\Genshin")];
        let others = [game("epic", "Honkai Star Rail™", r"C:\Epic\Rail"), game("steam", "Genshin Impact", r"C:\Steam")];
        drop_games_of_epic(&mut found, &others);
        let left: Vec<_> = found.iter().map(|g| g.title.as_str()).collect();
        assert_eq!(left, ["Genshin Impact"]);
    }

    #[test]
    fn the_launcher_opens_on_the_page_of_the_game() {
        let page = page_uri;
        assert_eq!(page("genshin_impact", WORLDWIDE).unwrap(), "hyp-global://launchgame?gamebiz=hk4e_global");
        assert_eq!(page("zenless_zone_zero", "hyp-cn://").unwrap(), "hyp-cn://launchgame?gamebiz=nap_cn");
        assert_eq!(page("genshin_impact?x", WORLDWIDE), None);
        assert_eq!(page("", WORLDWIDE), None);
    }

    #[test]
    #[ignore = "reads the real registry of this PC; read-only"]
    fn real_pc_hoyoplay() {
        for k in registry() {
            println!("{} standalone={} dir={:?}", k.biz, k.standalone, k.dir);
        }
        println!("launcher: {:?}, report: {:?}", launcher_uri(), summary());
    }
}
