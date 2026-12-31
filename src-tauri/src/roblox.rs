//! Roblox from the Microsoft Store opens the way it was last closed: left in a window once, it stays in one.
//! It has no argument for this, only its own settings, which it reads when it starts.

use std::fs;
use std::path::{Path, PathBuf};

const GAME_ID: &str = "xbox:ROBLOXCorporation.RobloxGDK";
const SETTINGS_FOLDER: &str = "RobloxPCGDK";
const IN_A_WINDOW: &str = r#"<bool name="Fullscreen">false</bool>"#;
const FULL_SCREEN: &str = r#"<bool name="Fullscreen">true</bool>"#;

/// To call right before a game starts: does nothing for the others. Without it, the game still starts.
pub fn open_in_full_screen(game_id: &str) {
    if game_id != GAME_ID {
        return;
    }
    let Some(local) = std::env::var_os("LOCALAPPDATA") else {
        return;
    };
    for path in settings_files(&PathBuf::from(local).join(SETTINGS_FOLDER)) {
        match set_full_screen(&path) {
            Ok(true) => crate::logs::info("Roblox était resté en fenêtre : il s’ouvrira en plein écran"),
            Ok(false) => {}
            Err(e) => crate::logs::error(format!("Plein écran de Roblox non réglé : {e}")),
        }
    }
}

/// `GlobalBasicSettings_13.xml`: the number changes with the versions of Roblox. None before its first start.
fn settings_files(folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    entries.flatten().map(|entry| entry.path()).filter(|path| is_settings_file(path)).collect()
}

fn is_settings_file(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .and_then(|name| name.strip_prefix("GlobalBasicSettings_")?.strip_suffix(".xml"))
        .is_some_and(|number| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
}

/// Returns whether the file had to change.
fn set_full_screen(path: &Path) -> std::io::Result<bool> {
    let settings = fs::read_to_string(path)?;
    if !settings.contains(IN_A_WINDOW) {
        return Ok(false);
    }
    crate::settings::write_atomic(path, &settings.replace(IN_A_WINDOW, FULL_SCREEN))?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roblox_left_in_a_window_opens_in_full_screen_again() {
        let folder = std::env::temp_dir().join(format!("vesper-roblox-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let settings = folder.join("GlobalBasicSettings_13.xml");
        let studio = folder.join("GlobalBasicSettings_13_Studio.xml");
        let content = |full: bool| {
            format!("<Properties>\n\t<bool name=\"Fullscreen\">{full}</bool>\n\t<bool name=\"StartMaximized\">false</bool>\n</Properties>")
        };
        fs::write(&settings, content(false)).unwrap();
        fs::write(&studio, content(false)).unwrap();

        assert_eq!(settings_files(&folder), std::slice::from_ref(&settings));
        assert!(set_full_screen(&settings).unwrap());
        assert_eq!(fs::read_to_string(&settings).unwrap(), content(true));
        // Already as it should be: the file is left alone
        assert!(!set_full_screen(&settings).unwrap());

        fs::remove_dir_all(&folder).unwrap();
        assert!(settings_files(&folder).is_empty());
    }
}
