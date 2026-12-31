//! Helpers shared by the launcher connectors (EA, Ubisoft, Battle.net, Riot, Rockstar).

use super::{path_mtime_unix, DetectedGame, LaunchTarget};
use std::fs;
use std::path::{Path, PathBuf};

/// One program listed in Windows "Installed apps".
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UninstallEntry {
    pub key: String,
    pub display_name: String,
    pub install_location: String,
    /// Written by some launchers instead of the usual one above
    pub install_path: String,
    pub uninstall_string: String,
    pub display_icon: String,
}

/// Programs whose uninstall command contains `marker` (ASCII case ignored).
#[cfg(windows)]
pub fn uninstall_entries_with(marker: &str) -> Vec<UninstallEntry> {
    use super::win_reg::{list_subkeys, read_string};
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

    let marker = marker.to_ascii_lowercase();
    let mut out = Vec::new();
    for (root, base) in [
        (
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
        ),
        (
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
        ),
        (
            HKEY_CURRENT_USER,
            r"Software\Microsoft\Windows\CurrentVersion\Uninstall",
        ),
    ] {
        for key in list_subkeys(root, base) {
            let path = format!(r"{base}\{key}");
            let Some(uninstall_string) = read_string(root, &path, "UninstallString") else {
                continue;
            };
            if !uninstall_string.to_ascii_lowercase().contains(&marker) {
                continue;
            }
            let read = |name: &str| read_string(root, &path, name).unwrap_or_default();
            out.push(UninstallEntry {
                display_name: read("DisplayName"),
                install_location: read("InstallLocation"),
                install_path: read("InstallPath"),
                display_icon: read("DisplayIcon"),
                uninstall_string,
                key,
            });
        }
    }
    out
}

#[cfg(not(windows))]
pub fn uninstall_entries_with(_marker: &str) -> Vec<UninstallEntry> {
    Vec::new()
}

/// Value of a `--name=value` argument inside a command line, quotes removed.
pub fn command_arg_value(command: &str, prefix: &str) -> Option<String> {
    // ASCII lowering keeps the byte offsets of `command` valid.
    let start = command
        .to_ascii_lowercase()
        .find(&prefix.to_ascii_lowercase())?
        + prefix.len();
    let rest = &command[start..];
    let value = match rest.strip_prefix('"') {
        Some(quoted) => quoted.split('"').next()?,
        None => rest.split(|c: char| c.is_whitespace() || c == '"').next()?,
    };
    (!value.is_empty()).then(|| value.to_string())
}

/// `C:\Game\game.exe,0` → the file
pub fn strip_icon_index(raw: &str) -> String {
    let trimmed = raw.trim().trim_matches('"');
    match trimmed.rsplit_once(',') {
        Some((before, after)) if after.trim().chars().all(|c| c.is_ascii_digit() || c == '-') => {
            before.trim().trim_matches('"').to_string()
        }
        _ => trimmed.to_string(),
    }
}

/// Native separators and no trailing one, so that paths compare with those of other stores.
pub fn native_dir(raw: &str) -> String {
    raw.trim()
        .trim_matches('"')
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_string()
}

/// Removes trademark signs, which clutter the cards and break cover lookups by title.
pub fn clean_title(raw: &str) -> String {
    raw.replace(['™', '®', '©'], "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Last folder name, as a readable title.
pub fn title_from_dir(dir: &str) -> String {
    dir.rsplit('\\')
        .next()
        .map(crate::covers::humanize_compact_title)
        .unwrap_or_default()
}

/// Text file in UTF-8 (with or without BOM) or UTF-16 LE.
pub fn read_text_lossy(path: &Path) -> Option<String> {
    let bytes = fs::read(path).ok()?;
    Some(match bytes.as_slice() {
        [0xFF, 0xFE, rest @ ..] => {
            let units: Vec<u16> = rest
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            String::from_utf16_lossy(&units)
        }
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        all => String::from_utf8_lossy(all).into_owned(),
    })
}

pub fn existing_file(path: PathBuf) -> Option<PathBuf> {
    path.is_file().then_some(path)
}

pub fn installed_game(
    store_id: &str,
    store_name: &str,
    key: &str,
    title: String,
    install_dir: String,
    launch_target: LaunchTarget,
) -> DetectedGame {
    let last_played_unix = path_mtime_unix(Path::new(&install_dir));
    DetectedGame {
        id: format!("{store_id}:{key}"),
        store_id: store_id.to_string(),
        store_name: store_name.to_string(),
        title,
        install_dir,
        launch_target,
        cover_path: None,
        remote_cover_url: None,
        cover_data_url: None,
        cover_missing: false,
        hero_data_url: None,
        square_data_url: None,
        logo_data_url: None,
        details: None,
        last_played_unix,
        hidden: false,
    }
}

#[cfg(test)]
pub fn temp_game_dir(tag: &str) -> PathBuf {
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("vesper_{tag}_{}_{nonce}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_arguments_of_uninstall_commands() {
        let cmd = r#""C:\Agent\Blizzard Uninstaller.exe" --lang=frFR --uid=prometheus --displayname="Overwatch 2""#;
        assert_eq!(command_arg_value(cmd, "--uid=").as_deref(), Some("prometheus"));
        assert_eq!(
            command_arg_value(cmd, "--displayname=").as_deref(),
            Some("Overwatch 2")
        );
        assert_eq!(command_arg_value(cmd, "--absent="), None);
        assert_eq!(command_arg_value("x --uid=", "--uid="), None);
    }

    #[test]
    fn normalizes_paths_and_titles() {
        assert_eq!(native_dir("A:/Riot Games/VALORANT/live/"), r"A:\Riot Games\VALORANT\live");
        assert_eq!(clean_title("Assassin's Creed® Mirage ™"), "Assassin's Creed Mirage");
        assert_eq!(title_from_dir(r"C:\Jeux\AssassinsCreedMirage"), "Assassins Creed Mirage");
    }

    #[test]
    fn reads_utf16_and_utf8_files() {
        let dir = temp_game_dir("text");
        let utf16: Vec<u8> = [0xFF, 0xFE]
            .into_iter()
            .chain("é<a>".encode_utf16().flat_map(u16::to_le_bytes))
            .collect();
        fs::write(dir.join("a.xml"), utf16).unwrap();
        fs::write(dir.join("b.xml"), "\u{feff}é<a>").unwrap();
        assert_eq!(read_text_lossy(&dir.join("a.xml")).as_deref(), Some("é<a>"));
        assert_eq!(read_text_lossy(&dir.join("b.xml")).as_deref(), Some("é<a>"));
        let _ = fs::remove_dir_all(dir);
    }
}
