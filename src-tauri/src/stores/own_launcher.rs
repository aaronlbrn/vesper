//! Games with a launcher of their own, from their publisher and not from a store: Wuthering Waves, Arknights: Endfield…
//!
//! Windows lists the launcher among its programs, and the game is in its folder or beside it. A game only counts when
//! both files are there: the launcher is often installed first, and its entry may outlive the game.
//!
//! Wuthering Waves and Punishing: Gray Raven start by themselves. The others refuse to, or are not known to accept:
//! their launcher opens, and « Play » is pressed there.

use super::launcher_common::{
    installed_game, native_dir, strip_icon_index, uninstall_entries_with, UninstallEntry,
};
use super::uninstall::split_command;
use super::{DetectedGame, LaunchTarget, StoreConnector};
use serde_json::Value;
use std::path::{Path, PathBuf};

pub const STORE_ID: &str = "publisher";
const STORE_NAME: &str = fr!("Launcher officiel");
/// Folders looked into beside a launcher: a game folder holds many files, but few folders.
const MOST_FOLDERS: usize = 64;

struct Spec {
    key: &'static str,
    title: &'static str,
    /// In the name of its launcher in Windows, in small letters
    names: &'static [&'static str],
    /// From the folder of the launcher
    launchers: &'static [&'static str],
    /// Open the launcher on this game
    args: &'static [&'static str],
    /// From the folder of the game
    exes: &'static [&'static str],
    /// The game starts without its launcher
    direct: bool,
    /// What Windows uninstalls is this game, and not a launcher that would leave it or take others along
    own_entry: bool,
}

const SPECS: [Spec; 13] = [
    Spec {
        key: "wuthering_waves",
        title: "Wuthering Waves",
        names: &["wuthering waves", "鸣潮"],
        launchers: &["launcher.exe"],
        args: &[],
        exes: &["Wuthering Waves.exe"],
        direct: true,
        own_entry: true,
    },
    Spec {
        key: "punishing_gray_raven",
        title: "Punishing: Gray Raven",
        names: &["punishing gray raven", "punishing: gray raven", "krinstall pgr"],
        launchers: &["launcher.exe"],
        args: &[],
        exes: &["PGR.exe"],
        direct: true,
        own_entry: true,
    },
    Spec {
        key: "arknights_endfield",
        title: "Arknights: Endfield",
        names: &["gryphlink", "gryphline", "hypergryph", "鹰角启动器", "endfield"],
        launchers: &["Launcher.exe"],
        // Those of the shortcut its launcher puts on the desktop
        args: &["--game=endfield", "--reason=4"],
        exes: &["Endfield.exe"],
        direct: false,
        own_entry: false,
    },
    Spec {
        key: "arknights",
        title: "Arknights",
        names: &["arknights", "hypergryph", "鹰角启动器"],
        launchers: &["Arknights_EN_Gamelauncher.exe", "Launcher.exe"],
        args: &[],
        exes: &["Arknights.exe"],
        direct: false,
        own_entry: false,
    },
    Spec {
        key: "infinity_nikki",
        title: "Infinity Nikki",
        names: &["infinitynikki", "infinity nikki", "无限暖暖"],
        launchers: &["launcher.exe"],
        args: &[],
        exes: &["InfinityNikki.exe"],
        direct: false,
        own_entry: false,
    },
    Spec {
        key: "neverness_to_everness",
        title: "Neverness to Everness",
        names: &["neverness", "异环"],
        launchers: &[
            "NTEGlobalLauncher.exe",
            r"NTEGlobal\NTEGlobalLauncher.exe",
            "NTELauncher.exe",
            r"NTELauncher\NTELauncher.exe",
        ],
        args: &[],
        exes: &[
            r"Client\WindowsNoEditor\HT\Binaries\Win64\HTGame.exe",
            r"WindowsNoEditor\HT\Binaries\Win64\HTGame.exe",
        ],
        direct: false,
        own_entry: true,
    },
    Spec {
        key: "tower_of_fantasy",
        title: "Tower of Fantasy",
        names: &["tower of fantasy", "幻塔"],
        launchers: &[
            "HottaLauncher.exe",
            r"HottaLaunch\HottaLauncher.exe",
            r"HottaLaunch\HottaGame.exe",
            r"WmGpLaunch\WmgpLauncher.exe",
        ],
        args: &[],
        exes: &[r"Client\WindowsNoEditor\Hotta\Binaries\Win64\QRSL.exe"],
        direct: false,
        own_entry: true,
    },
    Spec {
        key: "girls_frontline_2",
        title: "Girls' Frontline 2: Exilium",
        names: &["exilium"],
        launchers: &["PCLauncher.exe"],
        args: &[],
        exes: &["GF2_Exilium.exe"],
        direct: false,
        own_entry: true,
    },
    Spec {
        key: "snowbreak",
        title: "Snowbreak: Containment Zone",
        names: &["snowbreak", "尘白禁区"],
        launchers: &["snow_launcher.exe", "Launcher.exe"],
        args: &[],
        exes: &[r"Game\Binaries\Win64\Game.exe"],
        direct: false,
        own_entry: true,
    },
    Spec {
        key: "duet_night_abyss",
        title: "Duet Night Abyss",
        names: &["duet night abyss", "二重螺旋"],
        launchers: &["EMLauncher.exe"],
        args: &[],
        exes: &[r"EM\Binaries\Win64\EM-Win64-Shipping.exe"],
        direct: false,
        own_entry: true,
    },
    Spec {
        key: "nikke",
        title: "Goddess of Victory: NIKKE",
        names: &["nikke"],
        launchers: &["nikke_launcher.exe", r"Launcher\nikke_launcher.exe"],
        args: &[],
        exes: &["nikke.exe", r"game\nikke.exe"],
        direct: false,
        own_entry: true,
    },
    Spec {
        key: "reverse_1999",
        title: "Reverse: 1999",
        names: &["reverse1999", "reverse: 1999"],
        launchers: &["reverse1999-launcher.exe"],
        args: &[],
        exes: &["reverse1999.exe"],
        direct: false,
        own_entry: true,
    },
    Spec {
        key: "stella_sora",
        title: "Stella Sora",
        names: &["stellasora", "stella sora"],
        launchers: &["StellaSora_EN_Gamelauncher.exe"],
        args: &[],
        exes: &["StellaSora.exe"],
        direct: false,
        own_entry: true,
    },
];

pub struct OwnLauncherConnector;

impl StoreConnector for OwnLauncherConnector {
    fn id(&self) -> &'static str {
        STORE_ID
    }

    fn name(&self) -> &'static str {
        crate::lang::text(STORE_NAME)
    }

    fn scan(&self) -> Vec<DetectedGame> {
        games_in(&uninstall_entries_with(""))
    }
}

fn games_in(entries: &[UninstallEntry]) -> Vec<DetectedGame> {
    SPECS.iter().filter_map(|spec| Some(find(spec, entries)?.game(spec))).collect()
}

/// A game on this PC.
struct Found<'a> {
    entry: &'a UninstallEntry,
    launcher: PathBuf,
    exe: PathBuf,
    /// Holds the game and not its launcher, which would pass for the game once open
    dir: PathBuf,
}

fn find<'a>(spec: &Spec, entries: &'a [UninstallEntry]) -> Option<Found<'a>> {
    entries.iter().filter(|entry| is_named(spec, entry)).find_map(|entry| {
        folders_of(entry).into_iter().find_map(|folder| {
            // A launcher may have its own folder, beside the game
            [Some(folder.as_path()), folder.parent()].into_iter().flatten().find_map(|home| {
                let launcher = spec.launchers.iter().map(|file| home.join(file)).find(|file| file.is_file())?;
                let (dir, exe) = game_under(spec, home)?;
                let dir = if launcher.starts_with(&dir) { exe.parent()?.to_path_buf() } else { dir };
                Some(Found { entry, launcher, exe, dir })
            })
        })
    })
}

fn is_named(spec: &Spec, entry: &UninstallEntry) -> bool {
    let name = format!("{}\n{}", entry.display_name, entry.key).to_lowercase();
    spec.names.iter().any(|part| name.contains(part))
}

/// Every folder this entry points at. The copies of Steam start from Steam.
fn folders_of(entry: &UninstallEntry) -> Vec<PathBuf> {
    let beside = |file: &str| Path::new(file).parent().map(Path::to_path_buf);
    let mut folders: Vec<PathBuf> = [
        Some(PathBuf::from(native_dir(&entry.install_path))),
        Some(PathBuf::from(native_dir(&entry.install_location))),
        beside(&strip_icon_index(&entry.display_icon)),
        split_command(&entry.uninstall_string).and_then(|(program, _)| beside(&program)),
    ]
    .into_iter()
    .flatten()
    .filter(|dir| dir.is_absolute() && !dir.to_string_lossy().to_lowercase().contains(r"\steamapps\"))
    .collect();
    folders.dedup();
    folders
}

/// Folder and file of the game: in this folder, in one of its own, or in its « games ».
fn game_under(spec: &Spec, home: &Path) -> Option<(PathBuf, PathBuf)> {
    let inside = folders_in(home);
    let games = inside
        .iter()
        .filter(|dir| dir.file_name().is_some_and(|name| name.eq_ignore_ascii_case("games")))
        .flat_map(|dir| folders_in(dir));
    let all: Vec<PathBuf> = std::iter::once(home.to_path_buf()).chain(inside.iter().cloned()).chain(games).collect();
    all.into_iter().find_map(|dir| {
        let exe = spec.exes.iter().map(|file| dir.join(file)).find(|file| file.is_file())?;
        Some((dir, exe))
    })
}

fn folders_in(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.path())
        .take(MOST_FOLDERS)
        .collect()
}

fn executable(path: &Path, args: Vec<String>) -> LaunchTarget {
    LaunchTarget::Executable {
        path: path.to_string_lossy().into_owned(),
        args,
        working_dir: path.parent().map(|dir| dir.to_string_lossy().into_owned()),
    }
}

impl Found<'_> {
    fn game(&self, spec: &Spec) -> DetectedGame {
        let record = self.dir.join("launcherDownloadConfig.json");
        let record = std::fs::read(record).ok().and_then(|text| serde_json::from_slice(&text).ok()).unwrap_or(Value::Null);
        let target = match spec.key {
            _ if !spec.direct || is_busy(&record) => self.open_launcher(spec),
            // Refuses to start without the quality of its pictures
            "wuthering_waves" => executable(&self.exe, vec![format!("-krqlv={}", quality(&self.dir, &record))]),
            _ => executable(&self.exe, Vec::new()),
        };
        let dir = native_dir(&self.dir.to_string_lossy());
        installed_game(STORE_ID, crate::lang::text(STORE_NAME), spec.key, spec.title.to_string(), dir, target)
    }

    fn open_launcher(&self, spec: &Spec) -> LaunchTarget {
        executable(&self.launcher, spec.args.iter().map(ToString::to_string).collect())
    }
}

/// Its launcher is moving or repairing the game, which must not start meanwhile.
fn is_busy(record: &Value) -> bool {
    record["state"].as_str().is_some_and(|state| ["moving", "repairing"].contains(&state.to_lowercase().as_str()))
}

/// The pictures that were downloaded: `hd`, `uhd` or `sd`. With several, the one everyone gets first.
fn quality(dir: &Path, record: &Value) -> &'static str {
    let recorded = |tier: &str| record["bundles"].as_object().is_some_and(|all| all.keys().any(|k| k.eq_ignore_ascii_case(tier)));
    let on_disk = |tier: &str| dir.join(r"Client\Content").join(tier.to_uppercase()).is_dir();
    let tiers = ["hd", "uhd", "sd"];
    tiers
        .into_iter()
        .find(|tier| recorded(tier))
        .or_else(|| tiers.into_iter().find(|tier| on_disk(tier)))
        .unwrap_or("hd")
}

/// « Play » has to be pressed in its launcher, which starts instead of the game.
pub fn through_launcher(game: &DetectedGame) -> bool {
    let LaunchTarget::Executable { path, .. } = &game.launch_target else {
        return false;
    };
    game.store_id == STORE_ID
        && spec_of(&game.id).is_some_and(|spec| {
            !spec.exes.iter().any(|exe| Path::new(exe).file_name() == Path::new(path).file_name())
        })
}

fn spec_of(game_id: &str) -> Option<&'static Spec> {
    let key = game_id.strip_prefix(STORE_ID)?.strip_prefix(':')?;
    SPECS.iter().find(|spec| spec.key == key)
}

/// Opens the launcher of this game, for an update or when the game does not start.
pub fn open_launcher(game_id: &str) -> Result<(), String> {
    let entries = uninstall_entries_with("");
    let target = spec_of(game_id).and_then(|spec| Some(find(spec, &entries)?.open_launcher(spec)));
    let target = target.ok_or_else(|| tr!("Le launcher de ce jeu est introuvable."))?;
    // Not under the name of the game: its lasting permission is for the game only
    super::launch_game_target(&target, "launcher").map(|_| ())
}

/// The uninstaller of this very game. `None`: it is removed from its launcher.
pub fn uninstall_command(game_id: &str) -> Option<String> {
    let spec = spec_of(game_id).filter(|spec| spec.own_entry)?;
    find(spec, &uninstall_entries_with("")).map(|found| found.entry.uninstall_string.clone())
}

/// For the report of a problem: the launchers Windows lists, and the games found. `None` without any.
pub fn summary() -> Option<String> {
    let entries = uninstall_entries_with("");
    let listed: Vec<&str> =
        SPECS.iter().filter(|spec| entries.iter().any(|e| is_named(spec, e))).map(|spec| spec.key).collect();
    let found: Vec<String> = games_in(&entries).into_iter().map(|g| g.id).collect();
    (!listed.is_empty()).then(|| format!("Own launchers: listed [{}], found [{}]", listed.join(", "), found.join(", ")))
}

#[cfg(test)]
mod tests {
    use super::super::launcher_common::temp_game_dir;
    use super::*;
    use std::fs;

    struct Pc(PathBuf);

    impl Drop for Pc {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    impl Pc {
        fn with(name: &str, files: &[&str]) -> Self {
            let pc = Pc(temp_game_dir(name));
            for file in files {
                pc.write(file, "");
            }
            pc
        }

        fn write(&self, file: &str, text: &str) {
            let path = self.0.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }

        fn at(&self, file: &str) -> String {
            self.0.join(file).display().to_string()
        }

        /// Listed by Windows under this name, with an uninstaller in this folder
        fn listed(&self, name: &str, folder: &str) -> UninstallEntry {
            UninstallEntry {
                key: name.into(),
                uninstall_string: format!(r#""{}""#, self.at(&format!(r"{folder}\uninst.exe"))),
                ..Default::default()
            }
        }
    }

    fn started(game: &DetectedGame) -> (&str, Vec<&str>) {
        match &game.launch_target {
            LaunchTarget::Executable { path, args, .. } => (path, args.iter().map(String::as_str).collect()),
            LaunchTarget::ProtocolUri { .. } => panic!("not a file"),
        }
    }

    const WAVES: &str = r"WW\Wuthering Waves Game\Wuthering Waves.exe";

    #[test]
    fn wuthering_waves_starts_by_itself_with_the_quality_it_has() {
        let pc = Pc::with("own-waves", &[r"WW\launcher.exe", WAVES]);
        let entries = [pc.listed("KRInstall Wuthering Waves Overseas", "WW")];
        let play = || {
            let game = games_in(&entries).remove(0);
            let (path, args) = started(&game);
            (path.to_string(), args.join(" "), through_launcher(&game))
        };
        let game = games_in(&entries).remove(0);
        assert_eq!((game.id.as_str(), game.title.as_str()), ("publisher:wuthering_waves", "Wuthering Waves"));
        assert_eq!(game.install_dir, pc.at(r"WW\Wuthering Waves Game"));
        assert_eq!(play(), (pc.at(WAVES), "-krqlv=hd".into(), false));

        fs::create_dir_all(pc.at(r"WW\Wuthering Waves Game\Client\Content\SD")).unwrap();
        assert_eq!(play().1, "-krqlv=sd");
        // What its launcher says comes first
        let record = r"WW\Wuthering Waves Game\launcherDownloadConfig.json";
        pc.write(record, r#"{"appId":"50004","state":"","bundles":{"UHD":{}}}"#);
        assert_eq!(play().1, "-krqlv=uhd");
        pc.write(record, r#"{"state":"repairing"}"#);
        assert_eq!(play(), (pc.at(r"WW\launcher.exe"), String::new(), true));
        pc.write(record, "not json");
        assert_eq!(play().1, "-krqlv=sd");
    }

    #[test]
    fn a_launcher_without_its_game_shows_nothing() {
        let pc = Pc::with("own-alone", &[r"WW\launcher.exe", r"PGR\Punishing Gray Raven Game\PGR.exe"]);
        let entries = [
            pc.listed("KRInstall Wuthering Waves", "WW"),
            // The game without its launcher
            pc.listed("KRInstall PGR Overseas", "PGR"),
            UninstallEntry { key: "Wuthering Waves".into(), install_path: "WW".into(), ..Default::default() },
            UninstallEntry { key: "NIKKE".into(), uninstall_string: "MsiExec.exe /X{12}".into(), ..Default::default() },
        ];
        assert!(games_in(&entries).is_empty());
    }

    #[test]
    fn the_others_open_their_launcher() {
        let pc = Pc::with(
            "own-others",
            &[
                r"GRYPHLINK\Launcher.exe",
                r"GRYPHLINK\games\Arknights Endfield\Endfield.exe",
                r"NTE\NTELauncher\NTELauncher.exe",
                r"NTE\Client\WindowsNoEditor\HT\Binaries\Win64\HTGame.exe",
                r"NIKKE\Launcher\nikke_launcher.exe",
                r"NIKKE\NIKKE\game\nikke.exe",
            ],
        );
        let entries = [
            UninstallEntry {
                display_name: "GRYPHLINK".into(),
                display_icon: format!("{},0", pc.at(r"GRYPHLINK\Launcher.exe")),
                ..Default::default()
            },
            UninstallEntry {
                display_name: "Neverness To Everness".into(),
                install_location: format!("{}\\", pc.at("NTE")),
                ..Default::default()
            },
            UninstallEntry { display_name: "NIKKE".into(), install_path: pc.at(r"NIKKE\Launcher"), ..Default::default() },
        ];
        let games = games_in(&entries);
        let ids: Vec<_> = games.iter().map(|g| g.id.as_str()).collect();
        assert_eq!(ids, ["publisher:arknights_endfield", "publisher:neverness_to_everness", "publisher:nikke"]);
        assert!(games.iter().all(through_launcher));
        assert_eq!(started(&games[0]), (pc.at(r"GRYPHLINK\Launcher.exe").as_str(), vec!["--game=endfield", "--reason=4"]));
        assert_eq!(games[0].install_dir, pc.at(r"GRYPHLINK\games\Arknights Endfield"));
        // The launcher is in the folder of the game: once open, it is not the game
        assert_eq!(games[1].install_dir, pc.at(r"NTE\Client\WindowsNoEditor\HT\Binaries\Win64"));
        assert_eq!(started(&games[2]).0, pc.at(r"NIKKE\Launcher\nikke_launcher.exe"));
    }

    #[test]
    fn the_copy_of_steam_is_left_to_steam() {
        let pc = Pc::with("own-steam", &[r"steamapps\common\WW\launcher.exe", &format!(r"steamapps\common\{WAVES}")]);
        assert!(games_in(&[pc.listed("Wuthering Waves", r"steamapps\common\WW")]).is_empty());
    }

    #[test]
    fn every_game_has_its_own_name_and_its_launcher_is_known() {
        for (i, spec) in SPECS.iter().enumerate() {
            assert!(SPECS[..i].iter().all(|other| other.key != spec.key), "{}", spec.key);
            assert!(spec.names.iter().all(|name| *name == name.to_lowercase()), "{}", spec.key);
            for launcher in spec.launchers {
                assert!(crate::launch::accepts_pointer(launcher), "{launcher}");
            }
        }
        assert!(spec_of("publisher:nikke").is_some());
        assert!(spec_of("publisher:").is_none() && spec_of("nikke").is_none() && spec_of("steam:nikke").is_none());
    }

    #[test]
    #[ignore = "reads the programs of this PC; read-only"]
    fn real_pc_own_launchers() {
        println!("{:?} {:?}", summary(), games_in(&uninstall_entries_with("")));
    }
}
