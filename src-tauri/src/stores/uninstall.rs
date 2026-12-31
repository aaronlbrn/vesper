//! Uninstalling a game: Vesper runs the game's uninstaller, removes its Xbox AppX package directly,
//! or opens its store when no direct uninstaller exists.

use super::launcher_common::{command_arg_value, native_dir, uninstall_entries_with, UninstallEntry};
use super::{open_uri, own_launcher, xbox, DetectedGame};
use crate::switcher::normalize_windows_path;

/// Stores whose games are installed on this PC. ROMs, shortcuts and games added by hand are not Vesper's to remove.
const STORES: [&str; 13] = [
    "steam", "epic", "gog", "xbox", "ubisoft", "ea", "battlenet", "riot", "rockstar", "amazon", "hoyoplay", "itch",
    "heroic",
];

/// What has just been done, for the interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Opened {
    Uninstaller,
    /// The game has to be removed from there
    Store,
    /// Removed directly from this PC (e.g. an Xbox / Microsoft Store package)
    Removed,
}

pub fn open(game: &DetectedGame) -> Result<Opened, String> {
    let not_found =
        || tr!("Vesper n’a pas trouvé comment désinstaller ce jeu. Passez par sa boutique ou par Windows.");
    if game.store_id == own_launcher::STORE_ID {
        return match own_launcher::uninstall_command(&game.id).as_deref().and_then(split_command) {
            Some((exe, args)) => run(&exe, &args).map(|()| Opened::Uninstaller),
            None => own_launcher::open_launcher(&game.id).map(|()| Opened::Store),
        };
    }
    if !STORES.contains(&game.store_id.as_str()) {
        return Err(not_found());
    }
    if game.store_id == "steam" {
        let uri = steam_uri(game).ok_or_else(not_found)?;
        return open_uri(&uri).map(|()| Opened::Uninstaller);
    }
    if game.store_id == "xbox" {
        if let Some(pkg) = xbox::package_full_name(game) {
            match remove_appx_package(&pkg) {
                Ok(()) => return Ok(Opened::Removed),
                Err(err) => crate::logs::error(format!("Désinstallation Xbox ({pkg}) impossible, ouverture de Xbox : {err}")),
            }
        }
    }
    if let Some(command) = find_command(&uninstall_entries_with(""), game) {
        let (exe, args) = split_command(&command).ok_or_else(not_found)?;
        return run(&exe, &args).map(|()| Opened::Uninstaller);
    }
    crate::updates::open_launcher(&game.store_id)
        .map(|()| Opened::Store)
        .map_err(|_| not_found())
}

fn key_of(game: &DetectedGame) -> &str {
    game.id.split_once(':').map_or("", |(_, key)| key)
}

fn steam_uri(game: &DetectedGame) -> Option<String> {
    let key = key_of(game);
    (game.store_id == "steam" && !key.is_empty() && key.bytes().all(|b| b.is_ascii_digit()))
        .then(|| format!("steam://uninstall/{key}"))
}

/// The uninstall command Windows knows for this very game. With a doubt, nothing: the wrong game would go.
fn find_command(entries: &[UninstallEntry], game: &DetectedGame) -> Option<String> {
    let key = key_of(game);
    // Named after the game: add-ons share a folder with GOG, and several launchers omit InstallLocation
    let named = entries.iter().find(|e| match game.store_id.as_str() {
        "gog" => e.key.eq_ignore_ascii_case(&format!("{key}_is1")),
        "ubisoft" => e.uninstall_string.trim_end().ends_with(&format!("uplay://uninstall/{key}")),
        "battlenet" => command_arg_value(&e.uninstall_string, "--uid=").is_some_and(|u| u.eq_ignore_ascii_case(key)),
        "rockstar" => {
            command_arg_value(&e.uninstall_string, "-uninstall=").is_some_and(|u| u.eq_ignore_ascii_case(key))
        }
        "riot" => key.split_once('.').is_some_and(|(product, patchline)| {
            command_arg_value(&e.uninstall_string, "--uninstall-product=")
                .is_some_and(|p| p.eq_ignore_ascii_case(product))
                && command_arg_value(&e.uninstall_string, "--uninstall-patchline=")
                    .is_some_and(|p| p.eq_ignore_ascii_case(patchline))
        }),
        _ => false,
    });
    if let Some(entry) = named.filter(|_| !key.is_empty()) {
        return Some(entry.uninstall_string.clone());
    }
    let dir = normalize_windows_path(&native_dir(&game.install_dir));
    if dir.is_empty() {
        return None;
    }
    let mut commands: Vec<&str> = entries
        .iter()
        .filter(|e| {
            normalize_windows_path(&native_dir(&e.install_location)) == dir
                || normalize_windows_path(&native_dir(&e.install_path)) == dir
        })
        .map(|e| e.uninstall_string.trim())
        .filter(|c| !c.is_empty())
        .collect();
    commands.sort_unstable();
    commands.dedup();
    match commands[..] {
        [only] => Some(only.to_string()),
        _ => None,
    }
}

/// Removes a verified AppX / MSIX package for the current user via PowerShell.
#[cfg(windows)]
fn remove_appx_package(package_full_name: &str) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    if !xbox::is_safe_package_name(package_full_name) {
        return Err("invalid package name".to_string());
    }
    const CREATE_NO_WINDOW: u32 = 0x08000000;
    let output = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-Command",
            &format!("Remove-AppxPackage -Package '{package_full_name}' -ErrorAction Stop"),
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| e.to_string())?;
    if output.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        Err(if stderr.is_empty() {
            format!("exit {}", output.status)
        } else {
            stderr
        })
    }
}

#[cfg(not(windows))]
fn remove_appx_package(_package_full_name: &str) -> Result<(), String> {
    Err("Windows only".to_string())
}

/// Program and arguments of an uninstall command, whose path is not always quoted.
pub(super) fn split_command(command: &str) -> Option<(String, String)> {
    let command = command.trim();
    let (exe, args) = if let Some(quoted) = command.strip_prefix('"') {
        quoted.split_once('"')?
    } else {
        // ASCII lowering keeps the byte offsets of `command` valid
        let lower = command.to_ascii_lowercase();
        let end = lower
            .match_indices(".exe")
            .map(|(at, found)| at + found.len())
            .find(|&end| matches!(lower.as_bytes().get(end), None | Some(b' ')))?;
        command.split_at(end)
    };
    let args = args.trim();
    // Windows Installer: `/I` would open the repair page
    let args = if exe.to_ascii_lowercase().ends_with("msiexec.exe") {
        args.replacen("/I{", "/X{", 1)
    } else {
        args.to_string()
    };
    (!exe.is_empty()).then(|| (exe.to_string(), args))
}

/// Through the shell: Windows asks for its permission when the uninstaller needs it.
#[cfg(windows)]
fn run(exe: &str, args: &str) -> Result<(), String> {
    use windows::core::{w, PCWSTR};
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let (exe, args) = (wide(exe), wide(args));
    let code = unsafe {
        ShellExecuteW(None, w!("open"), PCWSTR(exe.as_ptr()), PCWSTR(args.as_ptr()), PCWSTR::null(), SW_SHOWNORMAL)
    }
    .0 as isize;
    if code > 32 {
        Ok(())
    } else {
        Err(tr!("Le désinstalleur ne s’est pas ouvert (code {code}).", code))
    }
}

#[cfg(not(windows))]
fn run(_exe: &str, _args: &str) -> Result<(), String> {
    Err("Windows only".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stores::{launcher_common::installed_game, LaunchTarget};

    fn game(store: &str, key: &str, dir: &str) -> DetectedGame {
        installed_game(store, store, key, "Jeu".into(), dir.into(), LaunchTarget::ProtocolUri { uri: String::new() })
    }

    fn entry(key: &str, location: &str, command: &str) -> UninstallEntry {
        UninstallEntry {
            key: key.into(),
            install_location: location.into(),
            uninstall_string: command.into(),
            ..Default::default()
        }
    }

    #[test]
    fn steam_is_asked_by_number_only() {
        assert_eq!(steam_uri(&game("steam", "620", "")).as_deref(), Some("steam://uninstall/620"));
        assert_eq!(steam_uri(&game("steam", "shortcut_1", "")), None);
        assert_eq!(steam_uri(&game("gog", "620", "")), None);
        assert!(open(&game("steam", "shortcut_1", r"C:\Jeux")).is_err());
    }

    #[test]
    fn finds_the_uninstaller_of_this_game_and_no_other() {
        let entries = [
            entry("a", "C:/Jeux/Un/", "un.exe"),
            entry("b", r"C:\Jeux\Deux", "deux.exe"),
            entry("c", "", "rien.exe"),
            UninstallEntry {
                key: "d".into(),
                install_path: r"C:\Jeux\Trois".into(),
                uninstall_string: "trois.exe".into(),
                ..Default::default()
            },
        ];
        assert_eq!(find_command(&entries, &game("ea", "x", r"C:\Jeux\Un")).as_deref(), Some("un.exe"));
        assert_eq!(find_command(&entries, &game("ea", "x", r"C:\Jeux\Trois")).as_deref(), Some("trois.exe"));
        // A folder that holds other games, or no folder at all
        assert_eq!(find_command(&entries, &game("ea", "x", r"C:\Jeux")), None);
        assert_eq!(find_command(&entries, &game("ea", "x", "")), None);
        // Two different programs for the same folder: no guess
        let twice = [entry("a", r"C:\Jeux\Un", "un.exe"), entry("b", r"C:\Jeux\Un", "deux.exe")];
        assert_eq!(find_command(&twice, &game("ea", "x", r"C:\Jeux\Un")), None);
    }

    #[test]
    fn a_game_is_not_taken_for_its_add_on_and_matches_store_keys() {
        let gog = [entry("22_is1", r"C:\J", "dlc.exe"), entry("11_is1", r"C:\J", "jeu.exe")];
        assert_eq!(find_command(&gog, &game("gog", "11", r"C:\J")).as_deref(), Some("jeu.exe"));
        let ubisoft = [
            entry("a", "", r#""C:\U\UbisoftConnect.exe" uplay://uninstall/1234"#),
            entry("b", "", r#""C:\U\UbisoftConnect.exe" uplay://uninstall/34"#),
        ];
        let found = find_command(&ubisoft, &game("ubisoft", "34", r"C:\J")).unwrap();
        assert!(found.ends_with("/34"));

        let bnet = [entry("b1", "", r#""C:\B\Blizzard Uninstaller.exe" --lang=frFR --uid=fenris --displayname="Diablo IV""#)];
        assert!(find_command(&bnet, &game("battlenet", "fenris", "")).unwrap().contains("--uid=fenris"));

        let rockstar = [entry("r1", "", r#""C:\R\Launcher.exe" -uninstall=gta5"#)];
        assert!(find_command(&rockstar, &game("rockstar", "gta5", "")).unwrap().contains("-uninstall=gta5"));

        let riot = [
            entry("v1", "", r#""C:\Riot\RiotClientServices.exe" --uninstall-product=valorant --uninstall-patchline=live"#),
            entry("v2", "", r#""C:\Riot\RiotClientServices.exe" --uninstall-product=valorant --uninstall-patchline=pbe"#),
        ];
        assert!(find_command(&riot, &game("riot", "valorant.pbe", "")).unwrap().contains("--uninstall-patchline=pbe"));
    }

    #[test]
    fn splits_the_commands_written_by_installers() {
        let split = |c: &str| split_command(c).unwrap();
        assert_eq!(split(r#""C:\Mes Jeux\u.exe" /a "b c""#), (r"C:\Mes Jeux\u.exe".into(), r#"/a "b c""#.into()));
        assert_eq!(split(r"C:\Mes Jeux\u.exe /a"), (r"C:\Mes Jeux\u.exe".into(), "/a".into()));
        assert_eq!(split("MsiExec.exe /I{12-34}"), ("MsiExec.exe".into(), "/X{12-34}".into()));
        assert_eq!(split_command("rien"), None);
    }

    #[test]
    fn games_added_by_hand_are_left_alone() {
        assert!(open(&game("manual", "1", r"C:\Jeux")).is_err());
        assert!(open(&game("emu-snes", "1", r"C:\Roms")).is_err());
    }
}
