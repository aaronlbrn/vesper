//! Folders where neither games nor emulators are looked for.

use super::*;

/// Checks whether a directory entry is a symlink or Windows reparse point (junction).
pub(super) fn is_symlink_or_junction(path: &Path, file_type: &fs::FileType) -> bool {
    if file_type.is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        if let Ok(meta) = fs::symlink_metadata(path) {
            return (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0;
        }
    }
    false
}

/// Directory names always skipped when scanning for games or emulators.
pub(super) fn is_always_skipped_dir(lower_name: &str) -> bool {
    if lower_name.starts_with('$')
        || lower_name == ".git"
        || lower_name == ".hg"
        || lower_name == ".svn"
        || lower_name == ".update-backup"
        || lower_name == "com.vesper.tv"
    {
        return true;
    }

    matches!(
        lower_name,
        "windows"
            | "system volume information"
            | "recovery"
            | "perflogs"
            | "msocache"
            | "programdata"
            | "windowsapps"
            | "wpsystem"
            | "wudownloadcache"
            | "config.msi"
            | "found.000"
            | "winsxs"
            | "drivers"
            | "intel"
            | "amd"
            | "nvidia"
            | "node_modules"
            | "__pycache__"
            | ".venv"
            | "venv"
            | ".cargo"
            | ".rustup"
            | ".gradle"
            | ".m2"
            | "temp"
            | "tmp"
            | "cache"
            | "caches"
            | "shadercache"
            | "shader_cache"
            | "crashdumps"
            | "crashreports"
            | "logs"
            | "steamlibrary"
            | "epic games"
            | "gog"
            | "ea"
            | "xbox"
            | "google photos"
            | "clips"
            | "spotify"
            | "photo"
            | "photos"
            | "pictures"
            | "music"
            | "videos"
            | "onedrive"
            | "saved games"
            | "contacts"
            | "favorites"
            | "links"
            | "searches"
    ) || lower_name.starts_with("serveur")
        || lower_name.starts_with("server ")
        || lower_name.starts_with("server_")
}

/// Console CFW, firmware, dump extraction, and save directories always ignored for ROM scanning.
pub(super) fn is_console_system_dir(lower_name: &str) -> bool {
    matches!(
        lower_name,
        "atmosphere"
            | "contents"
            | "moonshl2"
            | "o3dsupdate"
            | "n3dsupdate"
            | "exefs"
            | "romfs"
            | "extractedbanner"
            | "extractedexefs"
            | "extractedromfs"
            | "luma"
            | "gm9"
            | "godmode9"
            | "jksv"
            | "checkpoint"
            | "emummc"
            | "sysdvr"
            | "tinfoil"
            | "bootlogos"
            | "firmware"
            | "_rpg"
            | "__rpg"
            | "ttmenu"
            | "ysmenu"
            | "decryptor"
            | "3ds decryptor"
            | "packagemanager"
            | "240psuite"
            | "saves"
            | "save"
            | "savestates"
            | "backup save"
            | "nintendo"
    ) || lower_name.starts_with("atmosphere-")
        || lower_name.starts_with("luma3ds")
        || lower_name.starts_with("boot9strap")
        || lower_name.starts_with("safeb9sinstaller")
        || lower_name.starts_with("nimdsphax")
        || lower_name.starts_with("firmware ")
        || lower_name.starts_with("tinfoil ")
        || lower_name.starts_with("saves ")
}

/// Returns true if a directory name inside AppData looks relevant to emulator installs.
pub(super) fn is_appdata_emulator_dir(lower_name: &str) -> bool {
    if lower_name == "com.vesper.tv" {
        return false;
    }
    const HINTS: &[&str] = &[
        "programs",
        "emulat",
        "citra",
        "azahar",
        "lime3ds",
        "eden",
        "yuzu",
        "ryujinx",
        "dolphin",
        "desmume",
        "melonds",
        "mgba",
        "cemu",
        "duckstation",
        "pcsx2",
        "ppsspp",
        "rpcs3",
        "snes9x",
        "project64",
    ];
    HINTS.iter().any(|h| lower_name.contains(h))
}

pub(super) fn should_skip_dir_for_emulators(path: &Path, lower_name: &str) -> bool {
    if is_always_skipped_dir(lower_name)
        || is_console_system_dir(lower_name)
        || lower_name.contains("modding")
        || lower_name == "archives"
        || lower_name == "roms"
        || lower_name == "sauvegardes"
        || lower_name == "target"
    {
        return true;
    }

    // Inside AppData, only inspect Local/Programs or emulator-named directories (never com.vesper.tv).
    if let Some(parent_name) = path
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .map(|s| s.to_ascii_lowercase())
    {
        if parent_name == "appdata" {
            return lower_name != "local";
        }
        if parent_name == "local" {
            let grandparent_is_appdata = path
                .parent()
                .and_then(|p| p.parent())
                .and_then(|p| p.file_name())
                .and_then(|n| n.to_str())
                .map(|s| s.eq_ignore_ascii_case("appdata"))
                .unwrap_or(false);
            if grandparent_is_appdata {
                return !is_appdata_emulator_dir(lower_name);
            }
        }
    }

    false
}

pub(super) fn should_skip_dir_for_folder_discovery(lower_name: &str) -> bool {
    is_always_skipped_dir(lower_name)
        || is_console_system_dir(lower_name)
        || matches!(
            lower_name,
            "appdata"
                | "program files"
                | "program files (x86)"
                | "archives"
                | "target"
                | "sauvegardes"
                | "emulateurs"
                | "emulators"
        )
}
