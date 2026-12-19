//! Ubisoft Connect: installs are listed in the registry, names in the launcher's configuration cache.

use super::launcher_common::{clean_title, installed_game, native_dir, title_from_dir};
use super::{DetectedGame, LaunchTarget, StoreConnector};
use std::collections::HashMap;
use std::path::Path;

pub struct UbisoftConnector;

impl StoreConnector for UbisoftConnector {
    fn id(&self) -> &'static str {
        "ubisoft"
    }

    fn name(&self) -> &'static str {
        "Ubisoft Connect"
    }

    fn scan(&self) -> Vec<DetectedGame> {
        #[cfg(not(windows))]
        {
            Vec::new()
        }
        #[cfg(windows)]
        {
            use super::launcher_common::uninstall_entries_with;
            use super::win_reg::{list_subkeys, read_string};
            use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;

            const LAUNCHER: &str = r"SOFTWARE\WOW6432Node\Ubisoft\Launcher";
            let installs_key = format!(r"{LAUNCHER}\Installs");
            let installs: Vec<(String, String)> = list_subkeys(HKEY_LOCAL_MACHINE, &installs_key)
                .into_iter()
                .filter_map(|id| {
                    let key = format!(r"{installs_key}\{id}");
                    let dir = read_string(HKEY_LOCAL_MACHINE, &key, "InstallDir")?;
                    Some((id, dir))
                })
                .collect();
            if installs.is_empty() {
                return Vec::new();
            }

            // By preference: name shown by Windows, name of the launcher, folder name.
            let mut names: HashMap<String, String> = HashMap::new();
            let launcher_dir = read_string(HKEY_LOCAL_MACHINE, LAUNCHER, "InstallDir")
                .unwrap_or_else(|| {
                    r"C:\Program Files (x86)\Ubisoft\Ubisoft Game Launcher".to_string()
                });
            let cache = Path::new(&launcher_dir)
                .join("cache")
                .join("configuration")
                .join("configurations");
            if let Ok(bytes) = std::fs::read(cache) {
                names.extend(parse_ubisoft_configurations(&String::from_utf8_lossy(&bytes)));
            }
            for entry in uninstall_entries_with("uplay://uninstall/") {
                if let Some(id) = entry.key.strip_prefix("Uplay Install ") {
                    if !entry.display_name.is_empty() {
                        names.insert(id.to_string(), entry.display_name.clone());
                    }
                }
            }
            installs
                .iter()
                .filter_map(|(id, dir)| ubisoft_game(id, dir, names.get(id).map(String::as_str)))
                .collect()
        }
    }
}

fn yaml_scalar(raw: &str) -> &str {
    let raw = raw.trim();
    raw.strip_prefix('"')
        .and_then(|r| r.strip_suffix('"'))
        .or_else(|| raw.strip_prefix('\'').and_then(|r| r.strip_suffix('\'')))
        .unwrap_or(raw)
}

/// The cache is a sequence of YAML documents wrapped in protobuf: each one starts with `root:`.
/// Returns `install id → name`; an id refers to the first document that uses its registry key.
pub fn parse_ubisoft_configurations(raw: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for doc in raw.split("root:").skip(1) {
        let Some(name) = doc
            .lines()
            .find_map(|l| l.strip_prefix("  name:"))
            .map(yaml_scalar)
            .filter(|n| !n.is_empty())
        else {
            continue;
        };
        // The name may be a key of `localizations: default:`, which is the first language listed.
        let translated = doc.split_once("localizations:").and_then(|(_, loc)| {
            let prefix = format!("    {name}:");
            loc.lines()
                .find_map(|l| l.strip_prefix(prefix.as_str()))
                .map(yaml_scalar)
        });
        let title = clean_title(translated.unwrap_or(name));

        for part in doc.split(r"\Launcher\Installs\").skip(1) {
            let id: String = part.chars().take_while(char::is_ascii_digit).collect();
            if !id.is_empty() && !title.is_empty() {
                out.entry(id).or_insert_with(|| title.clone());
            }
        }
    }
    out
}

fn ubisoft_game(id: &str, raw_dir: &str, name: Option<&str>) -> Option<DetectedGame> {
    let install_dir = native_dir(raw_dir);
    // Ubisoft Connect leaves its registry keys behind when a folder is deleted by hand.
    if !id.chars().all(|c| c.is_ascii_digit())
        || install_dir.is_empty()
        || !Path::new(&install_dir).is_dir()
    {
        return None;
    }
    let title = name
        .map(clean_title)
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| title_from_dir(&install_dir));
    Some(installed_game(
        "ubisoft",
        "Ubisoft Connect",
        id,
        title,
        install_dir,
        LaunchTarget::ProtocolUri {
            uri: format!("uplay://launch/{id}/0"),
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::super::launcher_common::temp_game_dir;
    use super::*;

    #[test]
    fn reads_names_from_the_configuration_cache() {
        let register = r"register: HKEY_LOCAL_MACHINE\SOFTWARE\Ubisoft\Launcher\Installs";
        let raw = format!(
            "\u{1}\u{8}version: 2.0\nroot:\n  name: Assassin's Creed® Mirage\n  start_game:\n    {register}\\6100\\InstallDir\n\
             \u{12}version: 2.0\r\nroot:\r\n  name: GAMENAME\r\n    {register}\\420\\InstallDir\r\nlocalizations:\r\n  default:\r\n    FC4_EDITOR: Map Editor\r\n    GAMENAME: \"Far Cry® 4\"\r\n  ja-JP:\r\n    GAMENAME: other\r\n\
             \u{12}root:\n  name: DLC\n    {register}\\6100\\InstallDir\n"
        );
        let names = parse_ubisoft_configurations(&raw);
        assert_eq!(names["6100"], "Assassin's Creed Mirage");
        assert_eq!(names["420"], "Far Cry 4");
        assert_eq!(names.len(), 2);
    }

    #[test]
    fn builds_a_game_only_when_its_folder_exists() {
        assert!(ubisoft_game("6100", r"Z:\absent\Mirage", Some("Mirage")).is_none());
        let dir = temp_game_dir("ubisoft");
        let raw = format!("{}/", dir.display()).replace('\\', "/");
        let game = ubisoft_game("6100", &raw, Some("Far Cry® 6")).unwrap();
        assert_eq!(
            (game.id.as_str(), game.title.as_str()),
            ("ubisoft:6100", "Far Cry 6")
        );
        assert_eq!(
            game.launch_target,
            LaunchTarget::ProtocolUri {
                uri: "uplay://launch/6100/0".into()
            }
        );
        assert!(ubisoft_game("6100/../x", &raw, None).is_none());
        let _ = std::fs::remove_dir_all(dir);
    }
}
