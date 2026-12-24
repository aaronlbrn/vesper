//! Which emulator a file is, and how it opens a game.

use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum EmulatorKind {
    Citra,
    Azahar,
    Lime3ds,
    Eden,
    Yuzu,
    Ryujinx,
    Dolphin,
    Desmume,
    Melonds,
    Fulldex,
    Mgba,
    Cemu,
    DuckStation,
    Pcsx2,
    Ppsspp,
    Rpcs3,
    Snes9x,
    Project64,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct EmulatorMatch {
    pub(super) kind: EmulatorKind,
    pub(super) name: &'static str,
    pub(super) systems: &'static [&'static str],
    /// Higher value wins when multiple executables of the same emulator share a directory.
    pub(super) priority: u8,
    /// False for CLI-only helpers so auto-discovery skips them while `emulator_for` still works.
    pub(super) auto_discover: bool,
}

/// Matches an executable path against known emulators.
pub(super) fn match_emulator_exe(path: &str) -> Option<EmulatorMatch> {
    let p = Path::new(path.trim());
    let ext = p.extension()?.to_str()?;
    if !ext.eq_ignore_ascii_case("exe") {
        return None;
    }
    let stem = p.file_stem()?.to_str()?.to_ascii_lowercase();

    // Ignore room servers, updaters, uninstallers, tools, and headless/helper binaries.
    if stem.contains("room")
        || stem.contains("updater")
        || stem.contains("uninstall")
        || stem.contains("setup")
        || stem.contains("install")
        || stem.contains("tool")
        || stem.contains("headless")
        || stem.contains("nogui")
        || stem.contains("crash")
    {
        return None;
    }

    if stem == "citra-qt" {
        return Some(EmulatorMatch {
            kind: EmulatorKind::Citra,
            name: "Citra",
            systems: &["3ds"],
            priority: 3,
            auto_discover: true,
        });
    }
    if stem == "citra" {
        return Some(EmulatorMatch {
            kind: EmulatorKind::Citra,
            name: "Citra",
            systems: &["3ds"],
            priority: 1,
            auto_discover: true,
        });
    }
    if stem == "azahar" || stem == "azahar-qt" {
        return Some(EmulatorMatch {
            kind: EmulatorKind::Azahar,
            name: "Azahar",
            systems: &["3ds"],
            priority: 3,
            auto_discover: true,
        });
    }
    if stem == "azahar-cli" {
        return Some(EmulatorMatch {
            kind: EmulatorKind::Azahar,
            name: "Azahar",
            systems: &["3ds"],
            priority: 1,
            auto_discover: false,
        });
    }
    if stem == "lime3ds-gui" || stem == "lime3ds-qt" || stem == "lime3ds" {
        return Some(EmulatorMatch {
            kind: EmulatorKind::Lime3ds,
            name: "Lime3DS",
            systems: &["3ds"],
            priority: if stem == "lime3ds-gui" || stem == "lime3ds-qt" {
                3
            } else {
                2
            },
            auto_discover: true,
        });
    }
    if stem == "lime3ds-cli" {
        return Some(EmulatorMatch {
            kind: EmulatorKind::Lime3ds,
            name: "Lime3DS",
            systems: &["3ds"],
            priority: 1,
            auto_discover: false,
        });
    }
    if stem == "eden" {
        return Some(EmulatorMatch {
            kind: EmulatorKind::Eden,
            name: "Eden",
            systems: &["switch"],
            priority: 3,
            auto_discover: true,
        });
    }
    if stem == "eden-cli" {
        return Some(EmulatorMatch {
            kind: EmulatorKind::Eden,
            name: "Eden",
            systems: &["switch"],
            priority: 1,
            auto_discover: false,
        });
    }
    if stem == "yuzu" {
        return Some(EmulatorMatch {
            kind: EmulatorKind::Yuzu,
            name: "Yuzu",
            systems: &["switch"],
            priority: 3,
            auto_discover: true,
        });
    }
    if stem == "yuzu-cmd" {
        return Some(EmulatorMatch {
            kind: EmulatorKind::Yuzu,
            name: "Yuzu",
            systems: &["switch"],
            priority: 1,
            auto_discover: false,
        });
    }
    if stem == "ryujinx" || stem == "ryujinx.ava" {
        return Some(EmulatorMatch {
            kind: EmulatorKind::Ryujinx,
            name: "Ryujinx",
            systems: &["switch"],
            priority: if stem == "ryujinx" { 3 } else { 2 },
            auto_discover: true,
        });
    }
    if stem == "dolphin" || stem == "dolphin-emu" {
        return Some(EmulatorMatch {
            kind: EmulatorKind::Dolphin,
            name: "Dolphin",
            systems: &["gamecube-wii"],
            priority: 3,
            auto_discover: true,
        });
    }
    if stem == "desmume"
        || stem.starts_with("desmume_")
        || stem.starts_with("desmume-")
        || stem.starts_with("desmume ")
    {
        let is_cli = stem.ends_with("-cli") || stem.ends_with("_cli");
        return Some(EmulatorMatch {
            kind: EmulatorKind::Desmume,
            name: "DeSmuME",
            systems: &["ds"],
            priority: if is_cli { 1 } else { 3 },
            auto_discover: !is_cli,
        });
    }
    if stem == "melonds" {
        return Some(EmulatorMatch {
            kind: EmulatorKind::Melonds,
            name: "melonDS",
            systems: &["ds"],
            priority: 3,
            auto_discover: true,
        });
    }
    if stem == "pokemon fulldex"
        || stem == "pokemon-fulldex"
        || stem == "fulldex"
        || stem == "pokemon-ds-wide"
    {
        return Some(EmulatorMatch {
            kind: EmulatorKind::Fulldex,
            name: "Pokémon FullDex",
            systems: &["ds", "gb-gbc-gba", "3ds"],
            priority: 3,
            auto_discover: true,
        });
    }
    if stem == "mgba" || stem == "mgba-qt" || stem == "mgba-sdl" {
        return Some(EmulatorMatch {
            kind: EmulatorKind::Mgba,
            name: "mGBA",
            systems: &["gb-gbc-gba"],
            priority: if stem == "mgba-sdl" { 1 } else { 3 },
            auto_discover: stem != "mgba-sdl",
        });
    }
    if stem == "cemu" {
        return Some(EmulatorMatch {
            kind: EmulatorKind::Cemu,
            name: "Cemu",
            systems: &["wiiu"],
            priority: 3,
            auto_discover: true,
        });
    }
    if stem == "duckstation"
        || stem.starts_with("duckstation-qt")
        || stem.starts_with("duckstation_")
        || stem.starts_with("duckstation-")
    {
        return Some(EmulatorMatch {
            kind: EmulatorKind::DuckStation,
            name: "DuckStation",
            systems: &["ps1"],
            priority: if stem.contains("qt") { 3 } else { 2 },
            auto_discover: true,
        });
    }
    if stem == "pcsx2"
        || stem.starts_with("pcsx2-qt")
        || stem.starts_with("pcsx2-qtx64")
        || stem.starts_with("pcsx2_")
        || stem.starts_with("pcsx2-")
    {
        return Some(EmulatorMatch {
            kind: EmulatorKind::Pcsx2,
            name: "PCSX2",
            systems: &["ps2"],
            priority: if stem.contains("qt") { 3 } else { 2 },
            auto_discover: true,
        });
    }
    if stem == "ppssppwindows64" || stem == "ppssppwindows" || stem == "ppsspp" {
        return Some(EmulatorMatch {
            kind: EmulatorKind::Ppsspp,
            name: "PPSSPP",
            systems: &["psp"],
            priority: if stem == "ppssppwindows64" { 3 } else { 2 },
            auto_discover: true,
        });
    }
    if stem == "rpcs3" {
        return Some(EmulatorMatch {
            kind: EmulatorKind::Rpcs3,
            name: "RPCS3",
            systems: &["ps3"],
            priority: 3,
            auto_discover: true,
        });
    }
    if stem == "snes9x-x64" || stem == "snes9x" {
        return Some(EmulatorMatch {
            kind: EmulatorKind::Snes9x,
            name: "Snes9x",
            systems: &["snes"],
            priority: if stem == "snes9x-x64" { 3 } else { 2 },
            auto_discover: true,
        });
    }
    if stem == "project64" {
        return Some(EmulatorMatch {
            kind: EmulatorKind::Project64,
            name: "Project64",
            systems: &["n64"],
            priority: 3,
            auto_discover: true,
        });
    }

    None
}

/// Recognizes a manually picked emulator executable.
pub fn emulator_for(path: &str) -> Option<FoundEmulator> {
    let m = match_emulator_exe(path)?;
    Some(FoundEmulator {
        name: m.name.to_string(),
        path: path.trim().to_string(),
        systems: m.systems.iter().map(|s| (*s).to_string()).collect(),
    })
}

/// Builds verified fullscreen launch arguments for a given emulator and ROM path.
pub(super) fn build_launch_args(emulator_path: &str, game_path: &str) -> Vec<String> {
    let game = game_path.to_string();
    match match_emulator_exe(emulator_path).map(|m| m.kind) {
        Some(EmulatorKind::Citra | EmulatorKind::Azahar | EmulatorKind::Lime3ds) => {
            vec!["-f".to_string(), game]
        }
        Some(EmulatorKind::Eden | EmulatorKind::Yuzu) => {
            vec!["-f".to_string(), "-g".to_string(), game]
        }
        Some(EmulatorKind::Ryujinx) => vec!["--fullscreen".to_string(), game],
        Some(EmulatorKind::Dolphin) => vec![
            "-b".to_string(),
            "-C".to_string(),
            "Dolphin.Display.Fullscreen=True".to_string(),
            "-e".to_string(),
            game,
        ],
        Some(EmulatorKind::Desmume) => vec!["--windowed-fullscreen".to_string(), game],
        Some(EmulatorKind::Melonds | EmulatorKind::Mgba) => vec!["-f".to_string(), game],
        Some(EmulatorKind::Fulldex) => vec!["--rom".to_string(), game],
        Some(EmulatorKind::Cemu) => vec!["-f".to_string(), "-g".to_string(), game],
        Some(EmulatorKind::DuckStation | EmulatorKind::Pcsx2) => vec![
            "-batch".to_string(),
            "-fullscreen".to_string(),
            "--".to_string(),
            game,
        ],
        Some(EmulatorKind::Ppsspp) => vec!["--fullscreen".to_string(), game],
        Some(EmulatorKind::Rpcs3) => {
            vec!["--no-gui".to_string(), "--fullscreen".to_string(), game]
        }
        Some(EmulatorKind::Snes9x) => vec!["-fullscreen".to_string(), game],
        // Project64 has no fullscreen CLI flag and rejects unknown -flags.
        Some(EmulatorKind::Project64) | None => vec![game],
    }
}
