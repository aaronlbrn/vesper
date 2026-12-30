//! What the player adds to the start of a game: arguments, a program before it, another one after it.

use crate::stores::manual::{is_exe_path, parse_command_args};
use crate::stores::{self, DetectedGame, LaunchTarget};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::{Duration, Instant};

/// A script has to finish before the game starts, but may not hold it for ever.
const SCRIPT_TIME: Duration = Duration::from_secs(30);
const POLL: Duration = Duration::from_millis(50);

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GameLaunch {
    pub arguments: String,
    /// Paths of programs or scripts, empty for none
    pub before: String,
    pub after: String,
}

impl GameLaunch {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// For the page of the game.
#[derive(Debug, Clone, Serialize)]
pub struct GameLaunchInfo {
    #[serde(flatten)]
    pub launch: GameLaunch,
    /// False when its shop starts the game without letting anything through
    pub takes_arguments: bool,
}

/// Steam number of a game started by its address. Shortcuts of the user have a longer one, unknown to `-applaunch`.
fn steam_app(target: &LaunchTarget) -> Option<u32> {
    match target {
        LaunchTarget::ProtocolUri { uri } => uri.strip_prefix("steam://rungameid/")?.parse().ok(),
        LaunchTarget::Executable { .. } => None,
    }
}

/// Vesper starts the file of the game itself, and not a launcher that would keep the arguments for itself.
fn is_own_file(game: &DetectedGame) -> bool {
    let LaunchTarget::Executable { path, .. } = &game.launch_target else {
        return false;
    };
    // Added by hand, a game has its own arguments. Xbox games start through a helper of Windows
    let elsewhere = ["manual", "xbox", "prism"].contains(&game.store_id.as_str())
        || crate::emulation::is_emulated(&game.store_id);
    let folder = game.install_dir.trim_end_matches(['\\', '/']).to_lowercase().replace('/', "\\");
    !elsewhere
        && !folder.is_empty()
        && path.to_lowercase().replace('/', "\\").starts_with(&format!("{folder}\\"))
}

pub fn takes_arguments(game: &DetectedGame) -> bool {
    steam_app(&game.launch_target).is_some() || is_own_file(game)
}

/// How the game starts, with what the player added.
pub fn target_of(game: &DetectedGame, launch: Option<&GameLaunch>) -> LaunchTarget {
    let mut target = game.launch_target.clone();
    if is_own_file(game) {
        if let (LaunchTarget::Executable { args, .. }, Some(launch)) = (&mut target, launch) {
            args.extend(parse_command_args(&launch.arguments));
        }
    }
    target
}

/// The program and arguments that start a Steam game with these ones. When Steam is closed, its address would
/// open it with its window: `-silent` keeps it near the clock.
fn steam_command(target: &LaunchTarget, arguments: &str, steam: &Path) -> Option<(PathBuf, Vec<String>)> {
    let LaunchTarget::ProtocolUri { uri } = target else {
        return None;
    };
    uri.strip_prefix("steam://rungameid/")?.parse::<u64>().ok()?;
    let extra = parse_command_args(arguments);
    let mut args = vec!["-silent".to_string()];
    match steam_app(target).filter(|_| !extra.is_empty()) {
        Some(app) => {
            args.extend(["-applaunch".to_string(), app.to_string()]);
            args.extend(extra);
        }
        None => args.push(uri.clone()),
    }
    Some((steam.join("steam.exe"), args))
}

/// Starts the game. The file that was started comes back when it is the one of the game.
pub fn start(target: &LaunchTarget, game_id: &str, launch: &GameLaunch) -> Result<Option<stores::Started>, String> {
    let steam = stores::steam::locate_steam_root()
        .and_then(|root| Some((steam_command(target, &launch.arguments, &root)?, root)));
    if let Some(((steam, args), root)) = steam {
        match Command::new(&steam).args(args).current_dir(root).spawn() {
            Ok(_) => return Ok(None),
            Err(e) => crate::logs::error(format!("Steam lancé par son adresse, sans arguments, {} : {e}", steam.display())),
        }
    }
    stores::launch_game_target(target, game_id)
}

pub fn is_program(path: &Path) -> bool {
    is_exe_path(path) || is_script(path)
}

fn is_script(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| ["bat", "cmd"].contains(&e.to_ascii_lowercase().as_str()))
}

fn open(path: &str) -> Result<Child, String> {
    let program = Path::new(path);
    if !program.is_file() {
        return Err(tr!("Programme introuvable : {path}", path));
    }
    let mut command = Command::new(program);
    if let Some(dir) = program.parent() {
        command.current_dir(dir);
    }
    #[cfg(windows)]
    if is_script(program) {
        use std::os::windows::process::CommandExt;
        command.creation_flags(windows::Win32::System::Threading::CREATE_NO_WINDOW.0);
    }
    command
        .spawn()
        .map_err(|e| crate::lang::logged(e, tr!("Impossible d’ouvrir {path}", path)))
}

/// A script is waited for, a program stays open beside the game.
pub fn run_before(path: &str) -> Result<(), String> {
    run_before_within(path, SCRIPT_TIME)
}

fn run_before_within(path: &str, time: Duration) -> Result<(), String> {
    if path.is_empty() {
        return Ok(());
    }
    let mut child = open(path)?;
    let started = Instant::now();
    while is_script(Path::new(path)) && matches!(child.try_wait(), Ok(None)) {
        if started.elapsed() >= time {
            crate::logs::error(format!("Toujours en cours, le jeu démarre sans attendre : {path}"));
            break;
        }
        std::thread::sleep(POLL);
    }
    Ok(())
}

pub fn run_after(path: &str) -> Result<(), String> {
    if path.is_empty() {
        return Ok(());
    }
    open(path).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(store: &str, dir: &str, launch_target: LaunchTarget) -> DetectedGame {
        DetectedGame {
            id: format!("{store}:1"),
            store_id: store.into(),
            store_name: store.into(),
            title: "Game".into(),
            install_dir: dir.into(),
            launch_target,
            cover_path: None,
            remote_cover_url: None,
            cover_data_url: None,
            cover_missing: false,
            hero_data_url: None,
            square_data_url: None,
            logo_data_url: None,
            details: None,
            last_played_unix: 0,
            hidden: false,
        }
    }

    fn exe(path: &str) -> LaunchTarget {
        LaunchTarget::Executable { path: path.into(), args: vec!["-own".into()], working_dir: None }
    }

    fn uri(uri: &str) -> LaunchTarget {
        LaunchTarget::ProtocolUri { uri: uri.into() }
    }

    fn with(arguments: &str) -> GameLaunch {
        GameLaunch { arguments: arguments.into(), ..Default::default() }
    }

    #[test]
    fn arguments_go_to_the_game_and_never_to_a_launcher() {
        let own = game("itch", r"C:\Games\One", exe(r"c:\games\one\bin\one.exe"));
        assert!(takes_arguments(&own));
        let LaunchTarget::Executable { args, .. } = target_of(&own, Some(&with(r#"-windowed "a b""#))) else { panic!() };
        assert_eq!(args, ["-own", "-windowed", "a b"]);
        assert_eq!(target_of(&own, None), own.launch_target);

        for other in [
            game("gog", r"C:\Games\One", exe(r"C:\GOG Galaxy\GalaxyClient.exe")),
            game("itch", r"C:\Games\One", exe(r"C:\Games\One more\one.exe")),
            game("itch", "", exe(r"C:\Games\One\one.exe")),
            game("xbox", r"C:\Games\One", exe(r"C:\Games\One\gamelaunchhelper.exe")),
            game("manual", r"C:\Games\One", exe(r"C:\Games\One\one.exe")),
            game("epic", r"C:\Games\One", uri("com.epicgames.launcher://apps/x?action=launch")),
        ] {
            assert!(!takes_arguments(&other), "{}", other.store_id);
            assert_eq!(target_of(&other, Some(&with("-windowed"))), other.launch_target);
        }
    }

    #[test]
    fn steam_receives_them_for_its_own_games_only() {
        let target = uri("steam://rungameid/620");
        assert!(takes_arguments(&game("steam", r"C:\Portal 2", target.clone())));
        let (program, args) = steam_command(&target, "-novid +map x", Path::new(r"C:\Steam")).unwrap();
        assert_eq!(program, Path::new(r"C:\Steam\steam.exe"));
        assert_eq!(args, ["-silent", "-applaunch", "620", "-novid", "+map", "x"]);
    }

    #[test]
    fn steam_opens_without_its_window() {
        let args = |address: &str, arguments: &str| {
            steam_command(&uri(address), arguments, Path::new(r"C:\Steam")).map(|(_, args)| args)
        };
        let game = "steam://rungameid/620";
        assert_eq!(args(game, "  ").unwrap(), ["-silent", game]);
        // A shortcut of the user: nothing can be added to it, but it starts
        let shortcut = "steam://rungameid/14123456789012345678";
        assert_eq!(args(shortcut, "-x").unwrap(), ["-silent", shortcut]);

        for other in ["com.epicgames.launcher://apps/x?action=launch", "steam://rungameid/", "steam://rungameid/6 -x"] {
            assert_eq!(args(other, ""), None, "{other}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_script_ends_before_the_game_starts_and_may_not_hold_it() {
        let dir = std::env::temp_dir().join(format!("vesper-launch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let script = |name: &str, text: &str| {
            let path = dir.join(name);
            std::fs::write(&path, text).unwrap();
            path.to_string_lossy().into_owned()
        };
        // Its own folder, whatever the one of Vesper
        let quick = script("before it.cmd", "@ping -n 2 127.0.0.1 >nul\r\n@echo done> trace.txt\r\n");
        run_before(&quick).unwrap();
        assert!(dir.join("trace.txt").is_file());

        let endless = script("endless.bat", "@ping -n 3 127.0.0.1 >nul\r\n");
        let started = Instant::now();
        run_before_within(&endless, Duration::from_millis(300)).unwrap();
        assert!(started.elapsed() < Duration::from_secs(2));

        assert!(run_before(&dir.join("gone.exe").to_string_lossy()).is_err());
        assert!(run_after(&dir.join("gone.exe").to_string_lossy()).is_err());
        assert_eq!(run_before(""), Ok(()));
        std::thread::sleep(Duration::from_millis(2500));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_programs_and_scripts_can_be_chosen() {
        for good in ["a.exe", "a.BAT", "a.cmd"] {
            assert!(is_program(Path::new(good)));
        }
        for bad in ["a.txt", "a.ps1", "a", "a.exe.txt"] {
            assert!(!is_program(Path::new(bad)));
        }
    }
}
