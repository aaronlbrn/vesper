//! Rockstar Games Launcher: the folder of each installed game is in the registry, `Rockstar Games\<game>`, value
//! `InstallFolder`. Windows also lists them (`Launcher.exe -uninstall=<title id>`), but not those installed before
//! the launcher, which it has taken over: GTA V keeps the entry of its first installer.
//! Copies bought on Steam or Epic use other values (`InstallFolderEpic`) and stay in their own store.
//!
//! The library of the account is encrypted, and Vesper leaves it alone. But the launcher keeps one manifest per
//! game it has installed on this PC, whose file name says which one: those can be installed again.

use super::launcher_common::{
    clean_title, command_arg_value, existing_file, installed_game, native_dir, title_from_dir,
    uninstall_entries_with, UninstallEntry,
};
use super::steam_owned::OwnedGame;
use super::{DetectedGame, LaunchTarget, StoreConnector};
use crate::covers::normalize_alnum;
use crate::switcher::normalize_windows_path;
use std::path::{Path, PathBuf};

/// Title id of the launcher, name, id on Steam, whose picture is used, and key in the registry.
/// See `title_metadata.json`, which Rockstar publishes for its launcher.
const TITLES: [(&str, &str, u32, &str); 15] = [
    ("gta5", "Grand Theft Auto V", 271590, "Grand Theft Auto V"),
    ("gta5_gen9", "Grand Theft Auto V Enhanced", 3240220, "Grand Theft Auto V Enhanced"),
    ("gta4", "Grand Theft Auto IV", 12210, "Grand Theft Auto IV"),
    ("gta3", "Grand Theft Auto III", 12100, "Grand Theft Auto III"),
    ("gtavc", "Grand Theft Auto: Vice City", 12110, "Grand Theft Auto: Vice City"),
    ("gtasa", "Grand Theft Auto: San Andreas", 12120, "GTA: San Andreas"),
    ("gta3unreal", "Grand Theft Auto III: The Definitive Edition", 1546970, "GTA III - DE"),
    ("gtavcunreal", "Grand Theft Auto: Vice City – The Definitive Edition", 1546990, "GTA Vice City - DE"),
    ("gtasaunreal", "Grand Theft Auto: San Andreas – The Definitive Edition", 1547000, "GTA San Andreas - DE"),
    ("rdr", "Red Dead Redemption", 2668510, "Red Dead Redemption"),
    ("rdr2", "Red Dead Redemption 2", 1174180, "Red Dead Redemption 2"),
    ("bully", "Bully: Scholarship Edition", 12200, "Bully"),
    ("lanoire", "L.A. Noire", 110800, "LANoireMTL"),
    ("lanoirevr", "L.A. Noire: The VR Case Files", 722230, "LANoireVR"),
    ("mp3", "Max Payne 3", 204100, "MP3MTL"),
];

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
        add_from_folders(&mut games, &install_folders(), &launcher);
        games
    }
}

/// Key and folder of every game the launcher has in the registry.
fn install_folders() -> Vec<(String, String)> {
    #[cfg(windows)]
    {
        use super::win_reg::{list_subkeys, read_string};
        use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;

        [r"SOFTWARE\WOW6432Node\Rockstar Games", r"SOFTWARE\Rockstar Games"]
            .into_iter()
            .flat_map(|base| list_subkeys(HKEY_LOCAL_MACHINE, base).into_iter().map(move |key| (base, key)))
            .filter_map(|(base, key)| {
                let dir = read_string(HKEY_LOCAL_MACHINE, &format!(r"{base}\{key}"), "InstallFolder")?;
                Some((key, dir))
            })
            .collect()
    }
    #[cfg(not(windows))]
    Vec::new()
}

/// Adds the games Windows does not list. A game newer than `TITLES` goes by the name of its key.
fn add_from_folders(games: &mut Vec<DetectedGame>, folders: &[(String, String)], launcher: &Path) {
    for (key, dir) in folders {
        if ["launcher", "rockstar games social club"].contains(&key.to_ascii_lowercase().as_str()) {
            continue;
        }
        let dir = native_dir(dir);
        let known = TITLES.iter().find(|(.., name)| name.eq_ignore_ascii_case(key));
        let (id, title) = known.map_or_else(
            || (normalize_alnum(key), key.clone()),
            |(id, title, ..)| (id.to_string(), title.to_string()),
        );
        let listed = games
            .iter()
            .any(|g| g.id == format!("rockstar:{id}") || normalize_windows_path(&g.install_dir) == normalize_windows_path(&dir));
        if !listed && holds_a_game(Path::new(&dir)) {
            games.push(launched_by_folder(&id, title, dir, launcher));
        }
    }
}

/// The registry and the folder may outlive the game: its program does not.
fn holds_a_game(dir: &Path) -> bool {
    dir.is_absolute()
        && (dir.join(r"Gameface\Binaries\Win64").is_dir()
            || std::fs::read_dir(dir).into_iter().flatten().flatten().any(|file| {
                let name = file.file_name().to_string_lossy().to_ascii_lowercase();
                name.ends_with(".exe") && !name.starts_with("unins")
            }))
}

/// What the launcher and Windows know, for the report of a problem. `None` without the launcher.
pub fn summary() -> Option<String> {
    locate_launcher()?;
    let folders = install_folders();
    let keys: Vec<&str> = folders.iter().map(|(key, _)| key.as_str()).collect();
    let listed = uninstall_entries_with("-uninstall=")
        .iter()
        .filter_map(|e| command_arg_value(&e.uninstall_string, " -uninstall="))
        .collect::<Vec<_>>();
    let found: Vec<String> = RockstarConnector.scan().into_iter().map(|g| g.id).collect();
    Some(format!(
        "Rockstar: folders [{}], listed [{}], found [{}]",
        keys.join(", "),
        listed.join(", "),
        found.join(", ")
    ))
}

/// Games this launcher has already installed here, to install again. `elsewhere`: games owned in other stores,
/// which also go through this launcher and stay in theirs.
pub fn owned_games(elsewhere: &[OwnedGame]) -> Vec<OwnedGame> {
    let Some(local) = std::env::var_os("LOCALAPPDATA").filter(|_| locate_launcher().is_some()) else {
        return Vec::new();
    };
    once_installed(&Path::new(&local).join(r"Rockstar Games\Launcher"), elsewhere)
}

fn once_installed(dir: &Path, elsewhere: &[OwnedGame]) -> Vec<OwnedGame> {
    let files: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|file| file.file_name().to_string_lossy().to_ascii_lowercase())
        .collect();
    TITLES
        .iter()
        .filter(|(id, title, steam, _)| {
            files.iter().any(|name| manifest_title(name) == Some(id))
                && !elsewhere.iter().any(|g| {
                    g.id == format!("steam:{steam}") || normalize_alnum(&g.title) == normalize_alnum(title)
                })
        })
        .map(|(id, title, steam, _)| OwnedGame {
            id: format!("rockstar:{id}"),
            store_id: "rockstar",
            store_name: "Rockstar Games",
            title: title.to_string(),
            cover_data_url: Some(format!(
                "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{steam}/library_600x900.jpg"
            )),
        })
        .collect()
}

/// `manifest_gta5_gen9_dev_12.xml` → "gta5_gen9", and not "gta5".
fn manifest_title(file_name: &str) -> Option<&'static str> {
    let rest = file_name.strip_prefix("manifest_")?.strip_suffix(".xml")?;
    TITLES
        .iter()
        .map(|(id, ..)| *id)
        .filter(|id| rest.strip_prefix(id).is_some_and(|after| after.starts_with('_')))
        .max_by_key(|id| id.len())
}

/// The launcher has no address for one game: it opens on the library of the account.
pub fn install_uri(title_id: &str) -> Option<String> {
    TITLES.iter().any(|(id, ..)| *id == title_id).then(|| "rockstar://".to_string())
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
    Some(launched_by_folder(&title_id, title, install_dir, launcher))
}

fn launched_by_folder(title_id: &str, title: String, install_dir: String, launcher: &Path) -> DetectedGame {
    installed_game(
        "rockstar",
        "Rockstar Games",
        title_id,
        title,
        install_dir.clone(),
        LaunchTarget::Executable {
            path: launcher.to_string_lossy().to_string(),
            args: vec!["-launchTitleInFolder".to_string(), install_dir],
            working_dir: launcher.parent().map(|p| p.to_string_lossy().to_string()),
        },
    )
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
    fn finds_the_games_windows_does_not_list() {
        let root = temp_game_dir("rockstar-folders");
        let game_in = |name: &str, program: &str| {
            let dir = root.join(name);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join(program), "").unwrap();
            dir.display().to_string()
        };
        let gta = game_in("GTAV", "GTA5.exe");
        let rdr2 = game_in("RDR2", "RDR2.exe");
        let folders = [
            ("Launcher", game_in("Launcher", "Launcher.exe")),
            ("Rockstar Games Social Club", game_in("Social Club", "helper.exe")),
            // GTA V installed before the launcher
            ("Grand Theft Auto V", format!("{gta}\\")),
            ("Red Dead Redemption 2", rdr2.clone()),
            // Not known yet
            ("Grand Theft Auto VI", game_in("GTAVI", "GTA6.exe")),
            // Uninstalled
            ("Bully", root.join("gone").display().to_string()),
            ("MP3MTL", game_in("mp3", "save.dat")),
        ]
        .map(|(key, dir)| (key.to_string(), dir));

        // Windows lists this one
        let entry = UninstallEntry {
            display_name: "Red Dead Redemption 2".into(),
            install_location: rdr2,
            uninstall_string: format!(r#""{LAUNCHER}" -enableFullMode -uninstall=rdr2"#),
            ..Default::default()
        };
        let mut games = vec![rockstar_game(&entry, Path::new(LAUNCHER)).unwrap()];
        add_from_folders(&mut games, &folders, Path::new(LAUNCHER));
        let found: Vec<_> = games.iter().map(|g| (g.id.as_str(), g.title.as_str())).collect();
        assert_eq!(
            found,
            [
                ("rockstar:rdr2", "Red Dead Redemption 2"),
                ("rockstar:gta5", "Grand Theft Auto V"),
                ("rockstar:grandtheftautovi", "Grand Theft Auto VI"),
            ]
        );
        assert_eq!(games[1].install_dir, gta);
        assert!(matches!(
            games[1].launch_target,
            LaunchTarget::Executable { ref args, .. } if args == &["-launchTitleInFolder".to_string(), gta.clone()]
        ));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn games_once_installed_can_be_installed_again() {
        let dir = temp_game_dir("rockstar-once");
        for name in [
            "manifest_launcher_dev_617.xml",
            "manifest_rdr2_dev_392.xml",
            "manifest_rdr2_dev_553.xml",
            "manifest_gta5_gen9_dev_12.xml",
            "manifest_gta4_dev_3.xml",
            "manifest_bully_dev_3.xml",
            "manifest_unknown_dev_1.xml",
            "settings_user.dat",
        ] {
            std::fs::write(dir.join(name), "encrypted").unwrap();
        }
        let ids = |games: Vec<OwnedGame>| games.into_iter().map(|g| g.id).collect::<Vec<_>>();
        assert_eq!(
            ids(once_installed(&dir, &[])),
            ["rockstar:gta5_gen9", "rockstar:gta4", "rockstar:rdr2", "rockstar:bully"]
        );

        // Bought elsewhere: by its name with Epic, by its number with Steam, which names it otherwise
        let copy = |id: &str, title: &str| OwnedGame {
            id: id.into(),
            store_id: "epic",
            store_name: "Epic Games",
            title: title.into(),
            cover_data_url: None,
        };
        let elsewhere = [
            copy("epic:x", "Grand Theft Auto V: Enhanced"),
            copy("steam:12210", "Grand Theft Auto IV: The Complete Edition"),
        ];
        let games = once_installed(&dir, &elsewhere);
        assert_eq!(games[0].title, "Red Dead Redemption 2");
        assert!(games[0].cover_data_url.as_deref().unwrap().contains("/1174180/"));
        assert_eq!(ids(games), ["rockstar:rdr2", "rockstar:bully"]);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(once_installed(&dir, &[]).is_empty());
    }

    #[test]
    #[ignore = "reads the Rockstar Games Launcher of this PC; read-only"]
    fn real_pc_owned_games() {
        let elsewhere = crate::stores::owned::games();
        println!("{:#?}", elsewhere.iter().filter(|g| g.store_id == "rockstar").collect::<Vec<_>>());
        println!("{:?}", summary());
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
