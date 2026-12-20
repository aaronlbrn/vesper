use crate::stores::{DetectedGame, LaunchTarget};
use crate::switcher::normalize_windows_path;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// Supported emulated systems: (stable system id, French display name).
const SYSTEMS: &[(&str, &str)] = &[
    ("ds", "Nintendo DS"),
    ("3ds", "Nintendo 3DS"),
    ("switch", "Nintendo Switch"),
    ("gamecube-wii", "GameCube et Wii"),
    ("wiiu", "Wii U"),
    ("gb-gbc-gba", "Game Boy"),
    ("nes", "NES"),
    ("snes", "Super Nintendo"),
    ("n64", "Nintendo 64"),
    ("ps1", "PlayStation"),
    ("ps2", "PlayStation 2"),
    ("psp", "PSP"),
    ("ps3", "PlayStation 3"),
];

const MAX_EMULATOR_SCAN_DEPTH: usize = 5;
const MAX_FOLDER_DISCOVERY_DEPTH: usize = 6;
const MAX_GAME_SCAN_DEPTH: usize = 6;
const MAX_ENTRIES_PER_ROOT: usize = 120_000;
const MAX_FILES_PER_FOLDER: usize = 25_000;
const MAX_PFS0_FILES: usize = 256;
const MAX_PFS0_STRING_TABLE: usize = 64 * 1024;
const MAX_CNMT_XML_BYTES: usize = 32 * 1024;
const MAX_CUE_BYTES: usize = 64 * 1024;

const FNV_OFFSET_BASIS: u64 = 0xcbf29ce484222325;
const FNV_PRIME: u64 = 0x100000001b3;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EmulationSettings {
    /// System id -> chosen emulator executable path.
    pub emulators: BTreeMap<String, String>,
    /// User-selected game library folders.
    pub folders: Vec<String>,
    /// Game id -> emulator chosen for this game only.
    pub per_game: BTreeMap<String, String>,
}

/// Result of a search on the drives.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Found {
    pub emulators: Vec<FoundEmulator>,
    pub folders: Vec<FoundFolder>,
}

impl Found {
    pub fn search(roots: &[PathBuf]) -> Self {
        let emulators = find_emulators(roots);
        let mut folders = find_game_folders(roots);
        // FullDex stores its ROMs in a sibling `roms/` folder inside the emulator directory,
        // which `find_game_folders` otherwise skips when it lives under `Emulateurs`.
        let mut seen: HashSet<String> = folders
            .iter()
            .map(|f| normalize_windows_path(&f.path))
            .collect();
        for emu in &emulators {
            if match_emulator_exe(&emu.path).map(|m| m.kind) != Some(EmulatorKind::Fulldex) {
                continue;
            }
            let Some(roms_dir) = Path::new(&emu.path).parent().map(|p| p.join("roms")) else {
                continue;
            };
            if !roms_dir.is_dir() {
                continue;
            }
            for folder in find_game_folders(&[roms_dir]) {
                let norm = normalize_windows_path(&folder.path);
                if seen.insert(norm) {
                    folders.push(folder);
                }
            }
        }
        Self { emulators, folders }
    }
}

impl EmulationSettings {
    /// Gives an emulator to the consoles the user said nothing about ("none" is kept as an empty path).
    pub fn choose_missing(&mut self, found: &[FoundEmulator]) {
        for (id, _) in SYSTEMS {
            if self.emulators.contains_key(*id) {
                continue;
            }
            let mut fitting = found
                .iter()
                .filter(|e| e.systems.iter().any(|s| s == id));
            let Some(first) = fitting.next() else { continue };
            // Of several copies, the special versions are in the longer folders
            let best = fitting
                .filter(|e| e.name == first.name)
                .fold(first, |a, b| if b.path.len() < a.path.len() { b } else { a });
            self.emulators.insert(id.to_string(), best.path.clone());
        }
    }
}

/// Games found by this module, as opposed to those of a shop.
pub fn is_emulated(store_id: &str) -> bool {
    store_id.starts_with("emu-")
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct FoundEmulator {
    pub name: String,
    pub path: String,
    pub systems: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct FoundFolder {
    pub path: String,
    pub count: usize,
    pub systems: Vec<String>,
}

/// Returns the supported console list as `(id, display_name)`.
pub fn systems() -> &'static [(&'static str, &'static str)] {
    SYSTEMS
}

fn system_display_name(system_id: &str) -> Option<&'static str> {
    SYSTEMS
        .iter()
        .find(|(id, _)| *id == system_id)
        .map(|(_, name)| *name)
}

/// Returns internal fixed drives only (`DRIVE_FIXED`), never network or removable drives.
pub fn fixed_drives() -> Vec<PathBuf> {
    #[cfg(not(windows))]
    {
        Vec::new()
    }
    #[cfg(windows)]
    {
        use windows::core::PCWSTR;
        use windows::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};

        // Win32 DRIVE_FIXED constant.
        const DRIVE_FIXED: u32 = 3;

        let mask = unsafe { GetLogicalDrives() };
        let mut drives = Vec::new();
        for bit in 0..26u32 {
            if (mask & (1 << bit)) == 0 {
                continue;
            }
            let letter = (b'A' + bit as u8) as char;
            let root = format!("{letter}:\\");
            let wide: Vec<u16> = root.encode_utf16().chain(std::iter::once(0)).collect();
            let kind = unsafe { GetDriveTypeW(PCWSTR(wide.as_ptr())) };
            if kind == DRIVE_FIXED {
                drives.push(PathBuf::from(root));
            }
        }
        drives
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EmulatorKind {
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
struct EmulatorMatch {
    kind: EmulatorKind,
    name: &'static str,
    systems: &'static [&'static str],
    /// Higher value wins when multiple executables of the same emulator share a directory.
    priority: u8,
    /// False for CLI-only helpers so auto-discovery skips them while `emulator_for` still works.
    auto_discover: bool,
}

/// Matches an executable path against known emulators.
fn match_emulator_exe(path: &str) -> Option<EmulatorMatch> {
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
fn build_launch_args(emulator_path: &str, game_path: &str) -> Vec<String> {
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

/// Checks whether a directory entry is a symlink or Windows reparse point (junction).
fn is_symlink_or_junction(path: &Path, file_type: &fs::FileType) -> bool {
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
fn is_always_skipped_dir(lower_name: &str) -> bool {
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
            | "overwatch"
            | "imazing.backups"
            | "google photos"
            | "immich"
            | "medal"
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
fn is_console_system_dir(lower_name: &str) -> bool {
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
            | "saves intéressantes"
            | "saves interessantes"
            | "nintendo"
            | "nintendo 2"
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
fn is_appdata_emulator_dir(lower_name: &str) -> bool {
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

fn should_skip_dir_for_emulators(path: &Path, lower_name: &str) -> bool {
    if is_always_skipped_dir(lower_name)
        || is_console_system_dir(lower_name)
        || lower_name == "modding consoles"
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

fn should_skip_dir_for_folder_discovery(lower_name: &str) -> bool {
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

/// Scans `roots` for installed emulators, preferring GUI executables over CLI helpers.
pub fn find_emulators(roots: &[PathBuf]) -> Vec<FoundEmulator> {
    // Key: (normalized_parent_dir, emulator_name) -> (priority, FoundEmulator)
    let mut best_per_dir: HashMap<(String, &'static str), (u8, FoundEmulator)> = HashMap::new();
    let mut visited_roots: HashSet<String> = HashSet::new();

    for root in roots {
        if !root.is_dir() {
            continue;
        }
        let norm_root = normalized_path_key(root);
        if !visited_roots.insert(norm_root) {
            continue;
        }

        let mut stack: Vec<(PathBuf, usize)> = vec![(root.clone(), 0)];
        let mut entries_seen = 0usize;

        while let Some((dir, depth)) = stack.pop() {
            if entries_seen >= MAX_ENTRIES_PER_ROOT {
                break;
            }
            let Ok(read_dir) = fs::read_dir(&dir) else {
                continue;
            };
            for entry in read_dir.flatten() {
                entries_seen += 1;
                if entries_seen > MAX_ENTRIES_PER_ROOT {
                    break;
                }
                let Ok(ft) = entry.file_type() else {
                    continue;
                };
                let entry_path = entry.path();
                if ft.is_dir() {
                    if depth >= MAX_EMULATOR_SCAN_DEPTH {
                        continue;
                    }
                    if is_symlink_or_junction(&entry_path, &ft) {
                        continue;
                    }
                    let Some(name) = entry.file_name().to_str().map(|s| s.to_ascii_lowercase())
                    else {
                        continue;
                    };
                    if should_skip_dir_for_emulators(&entry_path, &name) {
                        continue;
                    }
                    stack.push((entry_path, depth + 1));
                } else if ft.is_file() {
                    let path_str = entry_path.to_string_lossy().to_string();
                    let Some(matched) = match_emulator_exe(&path_str) else {
                        continue;
                    };
                    if !matched.auto_discover {
                        continue;
                    }
                    let dir_key = normalized_path_key(&dir);
                    let candidate = FoundEmulator {
                        name: matched.name.to_string(),
                        path: path_str,
                        systems: matched.systems.iter().map(|s| (*s).to_string()).collect(),
                    };
                    let map_key = (dir_key, matched.name);
                    match best_per_dir.get(&map_key) {
                        Some((existing_prio, existing))
                            if *existing_prio > matched.priority
                                || (*existing_prio == matched.priority
                                    && existing.path <= candidate.path) => {}
                        _ => {
                            best_per_dir.insert(map_key, (matched.priority, candidate));
                        }
                    }
                }
            }
        }
    }

    let mut out: Vec<FoundEmulator> = best_per_dir.into_values().map(|(_, emu)| emu).collect();
    out.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.path.to_lowercase().cmp(&b.path.to_lowercase()))
    });
    out
}

/// Filenames of known console CFW/homebrew utilities that are never playable games.
fn is_ignored_system_filename(lower_file_name: &str) -> bool {
    matches!(
        lower_file_name,
        "hbl.nsp"
            | "exefs.nsp"
            | "boot.3dsx"
            | "hbmenu.3dsx"
            | "safeb9sinstaller.nds"
            | "safeb9sinstaller.3dsx"
            | "nimdsphax.3dsx"
            | "godmode9.3dsx"
            | "fbi.3dsx"
            | "checkpoint.3dsx"
            | "moonshl2.nds"
    )
}

#[derive(Debug, Clone)]
struct DiscoveredGameFile {
    path: PathBuf,
    system: &'static str,
    title: String,
    title_id: Option<String>,
    size_bytes: u64,
    folder_order: usize,
    fulldex_exe: Option<String>,
}

/// Checks if a file path is `.../PS3_GAME/USRDIR/EBOOT.BIN`.
fn is_ps3_eboot(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    if !name.eq_ignore_ascii_case("eboot.bin") {
        return false;
    }
    let parent_ok = path
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .map(|s| s.eq_ignore_ascii_case("usrdir"))
        .unwrap_or(false);
    let grand_ok = path
        .parent()
        .and_then(|p| p.parent())
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .map(|s| s.eq_ignore_ascii_case("ps3_game"))
        .unwrap_or(false);
    parent_ok && grand_ok
}

/// Extracts filenames referenced by `FILE "..." ...` directives inside a `.cue` sheet.
fn parse_cue_referenced_files(cue_path: &Path) -> Vec<String> {
    let Ok(mut file) = File::open(cue_path) else {
        return Vec::new();
    };
    let mut buf = vec![0u8; MAX_CUE_BYTES];
    let Ok(n) = file.read(&mut buf) else {
        return Vec::new();
    };
    buf.truncate(n);
    let text = String::from_utf8_lossy(&buf);

    let mut out = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        let rest = if trimmed.as_bytes().len() >= 5
            && trimmed.as_bytes()[..5].eq_ignore_ascii_case(b"file ")
        {
            trimmed[5..].trim_start()
        } else {
            continue;
        };

        let target = if let Some(after_quote) = rest.strip_prefix('"') {
            after_quote.split('"').next().unwrap_or("")
        } else {
            rest.split_whitespace().next().unwrap_or("")
        };
        if let Some(name) = Path::new(target).file_name().and_then(|s| s.to_str()) {
            if !name.is_empty() {
                out.push(name.to_string());
            }
        }
    }
    out
}

/// Detects the console system implied by a directory name using word-level matching.
fn system_from_folder_name(folder_name: &str) -> Option<&'static str> {
    let lower = folder_name.to_ascii_lowercase();
    let tokens: Vec<&str> = lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();
    if tokens.is_empty() {
        return None;
    }

    // Check multi-word phrases first so "playstation 2" does not match "playstation".
    let joined = tokens.join(" ");
    if joined.contains("playstation 3") {
        return Some("ps3");
    }
    if joined.contains("playstation 2") {
        return Some("ps2");
    }
    if joined.contains("playstation portable") {
        return Some("psp");
    }
    if joined.contains("playstation 1") || joined.contains("ps one") {
        return Some("ps1");
    }
    if joined.contains("wii u") {
        return Some("wiiu");
    }
    if joined.contains("nintendo 3ds") {
        return Some("3ds");
    }
    if joined.contains("nintendo ds") {
        return Some("ds");
    }
    if joined.contains("nintendo switch") && !joined.contains("switch 2") {
        return Some("switch");
    }
    if joined.contains("nintendo 64") {
        return Some("n64");
    }
    if joined.contains("super nintendo") || joined.contains("super famicom") {
        return Some("snes");
    }
    if joined.contains("game boy") || joined.contains("gameboy") {
        return Some("gb-gbc-gba");
    }
    if joined.contains("gamecube") || joined.contains("game cube") {
        return Some("gamecube-wii");
    }

    for &tok in &tokens {
        match tok {
            "3ds" => return Some("3ds"),
            "ds" | "nds" => return Some("ds"),
            "switch" | "nsw" => return Some("switch"),
            "wiiu" | "cemu" => return Some("wiiu"),
            "wii" | "gc" | "ngc" | "gamecube" | "dolphin" => return Some("gamecube-wii"),
            "gb" | "gbc" | "gba" => return Some("gb-gbc-gba"),
            "snes" | "sfc" => return Some("snes"),
            "nes" | "famicom" => return Some("nes"),
            "n64" => return Some("n64"),
            "ps3" => return Some("ps3"),
            "ps2" => return Some("ps2"),
            "psp" => return Some("psp"),
            "ps1" | "psx" | "psone" | "playstation" => return Some("ps1"),
            _ => {}
        }
    }

    None
}

/// Walks up to 3 ancestor directories to infer a console system from folder names.
fn system_from_ancestors(path: &Path) -> Option<&'static str> {
    let mut cur = path.parent();
    for _ in 0..3 {
        let dir = cur?;
        if let Some(name) = dir.file_name().and_then(|n| n.to_str()) {
            if let Some(sys) = system_from_folder_name(name) {
                return Some(sys);
            }
        }
        cur = dir.parent();
    }
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum IsoHeaderProbe {
    System(&'static str),
    PlayStationDisc,
    SoftwareIso,
    Unknown,
}

/// Reads small fixed offsets of an ISO/BIN disc image to identify console headers.
fn probe_iso_header(path: &Path) -> IsoHeaderProbe {
    let Ok(mut file) = File::open(path) else {
        return IsoHeaderProbe::Unknown;
    };

    // Check GameCube / Wii 4-byte magic words at 0x18 and 0x1C.
    let mut head = [0u8; 32];
    if file.read_exact(&mut head).is_ok() {
        if head[0x18..0x1C] == [0x5D, 0x1C, 0x9E, 0xA3]
            || head[0x1C..0x20] == [0xC2, 0x33, 0x9F, 0x3D]
        {
            return IsoHeaderProbe::System("gamecube-wii");
        }
    }

    // Check PS3 disc header marker at 0x800.
    let mut ps3_hdr = [0u8; 32];
    if file.seek(SeekFrom::Start(0x800)).is_ok()
        && file.read_exact(&mut ps3_hdr).is_ok()
        && ps3_hdr.windows(12).any(|w| w == b"PlayStation3")
    {
        return IsoHeaderProbe::System("ps3");
    }

    // Check ISO 9660 Primary Volume Descriptor in 2048-byte sector (0x8000) or raw 2352-byte CD sectors.
    for pvd_offset in [0x8000u64, 16 * 2352 + 24, 16 * 2352 + 16] {
        let mut pvd = [0u8; 128];
        if file.seek(SeekFrom::Start(pvd_offset)).is_err() || file.read_exact(&mut pvd).is_err() {
            continue;
        }
        if pvd[0] != 0x01 || &pvd[1..6] != b"CD001" {
            continue;
        }
        let sys_id = String::from_utf8_lossy(&pvd[8..40]).to_ascii_uppercase();
        let vol_id = String::from_utf8_lossy(&pvd[40..72]).to_ascii_uppercase();

        if sys_id.contains("PSP GAME") {
            return IsoHeaderProbe::System("psp");
        }
        if sys_id.contains("PLAYSTATION3") || vol_id.contains("PS3VOLUME") {
            return IsoHeaderProbe::System("ps3");
        }
        if sys_id.contains("PLAYSTATION") {
            return IsoHeaderProbe::PlayStationDisc;
        }

        // Known non-console software / OS ISO signatures.
        const SOFTWARE_MARKERS: &[&str] = &[
            "LINUX",
            "WIN32",
            "WINDOWS",
            "APPLE",
            "MACOS",
            "FREEBSD",
            "UBUNTU",
            "DEBIAN",
            "FEDORA",
            "ARCH",
            "CCCOMA",
            "ESD-ISO",
            "IR5_",
            "OFFICE",
            "MEMTEST",
            "HIREN",
            "VBOX",
            "VIRTUALBOX",
            "GPARTED",
            "KALI",
            "MINT",
        ];
        if SOFTWARE_MARKERS
            .iter()
            .any(|m| sys_id.contains(m) || vol_id.contains(m))
        {
            return IsoHeaderProbe::SoftwareIso;
        }
        return IsoHeaderProbe::Unknown;
    }

    IsoHeaderProbe::Unknown
}

fn resolve_playstation_disc(path: &Path, size_bytes: u64) -> &'static str {
    if let Some(sys) = system_from_ancestors(path) {
        if sys == "ps1" || sys == "ps2" || sys == "psp" || sys == "ps3" {
            return sys;
        }
    }
    // PS1 CD-ROM images fit under ~740 MiB; DVD images belong to PS2.
    if size_bytes > 750 * 1024 * 1024 {
        "ps2"
    } else {
        "ps1"
    }
}

/// Checks if a `.cso` file is a valid compressed ISO (`CISO` magic), rejecting DirectX shaders.
fn is_valid_cso_image(path: &Path) -> bool {
    let Ok(mut file) = File::open(path) else {
        return false;
    };
    let mut hdr = [0u8; 24];
    if file.read_exact(&mut hdr).is_err() {
        return false;
    }
    if &hdr[0..4] != b"CISO" {
        return false;
    }
    let total_bytes = u64::from_le_bytes(hdr[8..16].try_into().unwrap_or([0; 8]));
    let block_size = u32::from_le_bytes(hdr[16..20].try_into().unwrap_or([0; 4]));
    total_bytes > 0 && block_size == 2048
}

/// Checks if a `.chd` file starts with the MAME CHD magic (`MComprHD`).
fn is_valid_chd_image(path: &Path) -> bool {
    let Ok(mut file) = File::open(path) else {
        return false;
    };
    let mut magic = [0u8; 8];
    file.read_exact(&mut magic).is_ok() && &magic == b"MComprHD"
}

/// Extracts a 16-hex Switch title ID enclosed in `[` or `(` and `]` or `)`.
fn extract_switch_title_id_from_name(name: &str) -> Option<String> {
    let bytes = name.as_bytes();
    for i in 0..bytes.len() {
        if bytes[i] != b'[' && bytes[i] != b'(' {
            continue;
        }
        let start = i + 1;
        if start + 16 >= bytes.len() {
            continue;
        }
        let close = bytes[start + 16];
        if close != b']' && close != b')' {
            continue;
        }
        let candidate = &bytes[start..start + 16];
        if candidate.iter().all(|b| b.is_ascii_hexdigit()) {
            let s = std::str::from_utf8(candidate).ok()?.to_ascii_lowercase();
            // Switch application/update/DLC title IDs start with 01 or 05 (homebrew/forwarders).
            if s.starts_with("01") || s.starts_with("05") {
                return Some(s);
            }
        }
    }
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SwitchRole {
    Base,
    Update,
    Dlc,
}

fn classify_switch_title_id(title_id: &str) -> SwitchRole {
    if title_id.ends_with("000") {
        SwitchRole::Base
    } else if title_id.ends_with("800") {
        SwitchRole::Update
    } else {
        SwitchRole::Dlc
    }
}

/// Reads a Switch NSP PFS0 header without decrypting anything.
/// Looks first at `*.tik` / `*.cert` filenames, then at plaintext `*.cnmt.xml`.
fn inspect_nsp_pfs0(path: &Path) -> Option<(Option<String>, SwitchRole)> {
    let mut file = File::open(path).ok()?;
    let mut hdr = [0u8; 16];
    file.read_exact(&mut hdr).ok()?;
    if &hdr[0..4] != b"PFS0" {
        return None;
    }

    let file_count = u32::from_le_bytes(hdr[4..8].try_into().ok()?) as usize;
    let string_table_size = u32::from_le_bytes(hdr[8..12].try_into().ok()?) as usize;
    if file_count == 0 || file_count > MAX_PFS0_FILES || string_table_size > MAX_PFS0_STRING_TABLE {
        return None;
    }

    let entries_bytes_len = file_count.checked_mul(24)?;
    let mut table_buf = vec![0u8; entries_bytes_len.checked_add(string_table_size)?];
    file.read_exact(&mut table_buf).ok()?;

    let str_table = &table_buf[entries_bytes_len..];
    let data_start = 16u64 + entries_bytes_len as u64 + string_table_size as u64;
    let mut cnmt_xml_loc: Option<(u64, usize)> = None;

    for idx in 0..file_count {
        let base = idx * 24;
        let data_offset = u64::from_le_bytes(table_buf[base..base + 8].try_into().ok()?);
        let data_size = u64::from_le_bytes(table_buf[base + 8..base + 16].try_into().ok()?);
        let name_offset =
            u32::from_le_bytes(table_buf[base + 16..base + 20].try_into().ok()?) as usize;
        if name_offset >= str_table.len() {
            continue;
        }
        let end = str_table[name_offset..]
            .iter()
            .position(|&b| b == 0)
            .map(|rel| name_offset + rel)
            .unwrap_or(str_table.len());
        let entry_name = String::from_utf8_lossy(&str_table[name_offset..end]).to_ascii_lowercase();

        if entry_name.ends_with(".tik") || entry_name.ends_with(".cert") {
            if let Some(prefix) = entry_name.as_bytes().get(..16) {
                if prefix.iter().all(|b| b.is_ascii_hexdigit()) {
                    let tid = std::str::from_utf8(prefix).ok()?.to_string();
                    let role = classify_switch_title_id(&tid);
                    return Some((Some(tid), role));
                }
            }
        } else if entry_name.ends_with(".cnmt.xml")
            && data_size > 0
            && (data_size as usize) <= MAX_CNMT_XML_BYTES
            && cnmt_xml_loc.is_none()
        {
            cnmt_xml_loc = Some((data_start.checked_add(data_offset)?, data_size as usize));
        }
    }

    // Fallback: inspect plaintext `.cnmt.xml` inside the PFS0 container.
    if let Some((offset, size)) = cnmt_xml_loc {
        file.seek(SeekFrom::Start(offset)).ok()?;
        let mut xml_buf = vec![0u8; size];
        file.read_exact(&mut xml_buf).ok()?;
        let xml = String::from_utf8_lossy(&xml_buf);

        let tid = extract_xml_tag(&xml, "Id").and_then(|raw| {
            let clean = raw
                .trim()
                .trim_start_matches("0x")
                .trim_start_matches("0X")
                .to_ascii_lowercase();
            if clean.len() == 16 && clean.bytes().all(|b| b.is_ascii_hexdigit()) {
                Some(clean)
            } else {
                None
            }
        });
        if let Some(ref id) = tid {
            return Some((Some(id.clone()), classify_switch_title_id(id)));
        }
        if let Some(kind) = extract_xml_tag(&xml, "Type") {
            let role = match kind.trim().to_ascii_lowercase().as_str() {
                "application" => SwitchRole::Base,
                "patch" => SwitchRole::Update,
                "addoncontent" => SwitchRole::Dlc,
                _ => return None,
            };
            return Some((None, role));
        }
    }

    None
}

fn extract_xml_tag<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = xml.find(&open)? + open.len();
    let end = xml[start..].find(&close)? + start;
    Some(&xml[start..end])
}

/// Conservative filename/size heuristic when a Switch file has neither filename nor PFS0 title ID.
fn switch_heuristic_is_non_base(file_name: &str, size_bytes: u64, has_larger_sibling: bool) -> bool {
    let lower = file_name.to_ascii_lowercase();
    let tokens: Vec<&str> = lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();

    if tokens.iter().any(|&t| {
        matches!(
            t,
            "update" | "upd" | "patch" | "dlc" | "addon" | "unlock" | "unlocker"
        )
    }) {
        return true;
    }

    // Version tags like [v65536] or [v131072] (non-zero version) denote updates.
    for tok in &tokens {
        if let Some(rest) = tok.strip_prefix('v') {
            if !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()) {
                if let Ok(ver) = rest.parse::<u64>() {
                    if ver >= 65536 {
                        return true;
                    }
                }
            }
        }
    }

    // Tiny DLC unlock tickets (< 512 KiB) sitting next to a full game file.
    if has_larger_sibling && size_bytes < 512 * 1024 {
        return true;
    }

    false
}

/// Evaluates whether a Switch file is a base game and returns its optional title ID.
fn classify_switch_file(
    path: &Path,
    size_bytes: u64,
    has_larger_sibling: bool,
) -> Option<Option<String>> {
    let name = path.file_name()?.to_str()?;

    if let Some(tid) = extract_switch_title_id_from_name(name) {
        return match classify_switch_title_id(&tid) {
            SwitchRole::Base => Some(Some(tid)),
            SwitchRole::Update | SwitchRole::Dlc => None,
        };
    }

    let is_nsp = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("nsp"))
        .unwrap_or(false);
    if is_nsp {
        if let Some((tid, role)) = inspect_nsp_pfs0(path) {
            return match role {
                SwitchRole::Base => Some(tid),
                SwitchRole::Update | SwitchRole::Dlc => None,
            };
        }
    }

    if switch_heuristic_is_non_base(name, size_bytes, has_larger_sibling) {
        return None;
    }

    Some(None)
}

/// Classifies all candidate ROM files inside a single directory (resolving `.cue` over `.bin`).
fn collect_games_in_dir(
    dir: &Path,
    files: &[(PathBuf, u64)],
    allowed_systems: Option<&HashSet<&str>>,
    folder_order: usize,
) -> Vec<DiscoveredGameFile> {
    // 1. Collect `.bin` (or other image) filenames referenced by `.cue` files in this directory.
    let mut cue_referenced: HashSet<String> = HashSet::new();
    let mut cue_primary_bin: HashMap<PathBuf, PathBuf> = HashMap::new();
    for (p, _) in files {
        let is_cue = p
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("cue"))
            .unwrap_or(false);
        if is_cue {
            let refs = parse_cue_referenced_files(p);
            if let Some(first) = refs.first() {
                cue_primary_bin.insert(p.clone(), dir.join(first));
            }
            for r in refs {
                cue_referenced.insert(r.to_ascii_lowercase());
            }
        }
    }

    // Track largest Switch file size in this folder for DLC size heuristic.
    let max_switch_size: u64 = files
        .iter()
        .filter(|(p, _)| {
            p.extension()
                .and_then(|e| e.to_str())
                .map(|e| {
                    matches!(
                        e.to_ascii_lowercase().as_str(),
                        "nsp" | "xci" | "nsz" | "xcz"
                    )
                })
                .unwrap_or(false)
        })
        .map(|(_, sz)| *sz)
        .max()
        .unwrap_or(0);

    let mut out = Vec::new();
    for (path, size_bytes) in files {
        let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let lower_name = file_name.to_ascii_lowercase();
        if is_ignored_system_filename(&lower_name) {
            continue;
        }

        let Some(ext) = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
        else {
            continue;
        };

        // `.cia` files are installed in 3DS NAND, not booted directly.
        if ext == "cia" {
            continue;
        }

        // Skip `.bin` / disc tracks already owned by a `.cue` sheet in the same folder.
        if ext == "bin" && cue_referenced.contains(&lower_name) {
            continue;
        }

        let (system, title_id) = match ext.as_str() {
            "nds" | "dsi" | "ids" => ("ds", None),
            "3ds" | "cci" | "cxi" | "3dsx" => ("3ds", None),
            "nsp" | "xci" | "nsz" | "xcz" => {
                if let Some(allowed) = allowed_systems {
                    if !allowed.contains("switch") {
                        continue;
                    }
                }
                let has_larger = max_switch_size > *size_bytes && max_switch_size >= 10 * 1024 * 1024;
                let Some(tid) = classify_switch_file(path, *size_bytes, has_larger) else {
                    continue;
                };
                ("switch", tid)
            }
            "gcm" | "gcz" | "rvz" | "wbfs" | "wia" | "ciso" => ("gamecube-wii", None),
            "wud" | "wux" | "wua" => ("wiiu", None),
            "rpx" => {
                // Wii U unpacked executable lives under `.../code/*.rpx`.
                let in_code_dir = path
                    .parent()
                    .and_then(|p| p.file_name())
                    .and_then(|n| n.to_str())
                    .map(|s| s.eq_ignore_ascii_case("code"))
                    .unwrap_or(false);
                if !in_code_dir && system_from_ancestors(path) != Some("wiiu") {
                    continue;
                }
                ("wiiu", None)
            }
            "gb" | "gbc" | "gba" => ("gb-gbc-gba", None),
            "nes" | "unf" | "fds" => ("nes", None),
            "sfc" | "smc" => ("snes", None),
            "z64" | "n64" | "v64" => ("n64", None),
            "cso" => {
                if !is_valid_cso_image(path) {
                    continue;
                }
                let sys = match system_from_ancestors(path) {
                    Some("ps2") => "ps2",
                    _ => "psp",
                };
                (sys, None)
            }
            "iso" => {
                let sys = match probe_iso_header(path) {
                    IsoHeaderProbe::System(s) => s,
                    IsoHeaderProbe::PlayStationDisc => resolve_playstation_disc(path, *size_bytes),
                    IsoHeaderProbe::SoftwareIso => continue,
                    IsoHeaderProbe::Unknown => match system_from_ancestors(path) {
                        Some(s @ ("gamecube-wii" | "ps1" | "ps2" | "psp" | "ps3")) => s,
                        _ => continue,
                    },
                };
                (sys, None)
            }
            "cue" => {
                let probe = cue_primary_bin
                    .get(path)
                    .map(|b| probe_iso_header(b))
                    .unwrap_or(IsoHeaderProbe::Unknown);
                let sys = match probe {
                    IsoHeaderProbe::System(s) => s,
                    IsoHeaderProbe::PlayStationDisc => {
                        let bin_size = cue_primary_bin
                            .get(path)
                            .and_then(|b| fs::metadata(b).ok())
                            .map(|m| m.len())
                            .unwrap_or(*size_bytes);
                        resolve_playstation_disc(path, bin_size)
                    }
                    IsoHeaderProbe::SoftwareIso => continue,
                    IsoHeaderProbe::Unknown => match system_from_ancestors(path) {
                        Some(s @ ("ps1" | "ps2" | "psp")) => s,
                        _ => continue,
                    },
                };
                (sys, None)
            }
            "chd" => {
                if !is_valid_chd_image(path) {
                    continue;
                }
                match system_from_ancestors(path) {
                    Some(s @ ("ps1" | "ps2" | "psp" | "gamecube-wii")) => (s, None),
                    _ => continue,
                }
            }
            "bin" => {
                if is_ps3_eboot(path) {
                    ("ps3", None)
                } else if *size_bytes >= 1024 * 1024 {
                    match probe_iso_header(path) {
                        IsoHeaderProbe::System(s) => (s, None),
                        IsoHeaderProbe::PlayStationDisc => {
                            (resolve_playstation_disc(path, *size_bytes), None)
                        }
                        IsoHeaderProbe::SoftwareIso => continue,
                        IsoHeaderProbe::Unknown => match system_from_ancestors(path) {
                            Some(s @ ("ps1" | "ps2")) if *size_bytes >= 5 * 1024 * 1024 => {
                                (s, None)
                            }
                            _ => continue,
                        },
                    }
                } else {
                    continue;
                }
            }
            _ => continue,
        };

        if let Some(allowed) = allowed_systems {
            if !allowed.contains(system) {
                continue;
            }
        }

        let title = clean_title(path);
        if title.is_empty() {
            continue;
        }

        out.push(DiscoveredGameFile {
            path: path.clone(),
            system,
            title,
            title_id,
            size_bytes: *size_bytes,
            folder_order,
            fulldex_exe: None,
        });
    }

    out
}

/// Produces a clean, human-readable game title suitable for display and cover lookup.
fn clean_title(path: &Path) -> String {
    // Unpacked PS3 (`.../GameTitle/PS3_GAME/USRDIR/EBOOT.BIN`) and Wii U (`.../GameTitle/code/*.rpx`).
    let raw_name = if is_ps3_eboot(path) {
        path.parent()
            .and_then(|p| p.parent())
            .and_then(|p| p.parent())
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string()
    } else if path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("rpx"))
        .unwrap_or(false)
        && path
            .parent()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .map(|s| s.eq_ignore_ascii_case("code"))
            .unwrap_or(false)
    {
        path.parent()
            .and_then(|p| p.parent())
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string()
    } else {
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
        if is_generic_dump_stem(&stem) {
            path.parent()
                .and_then(|p| p.file_name())
                .and_then(|n| n.to_str())
                .filter(|parent| !is_generic_container_folder(parent))
                .map(|s| s.to_string())
                .unwrap_or(stem)
        } else {
            stem
        }
    };

    clean_title_str(&raw_name)
}

fn is_generic_dump_stem(stem: &str) -> bool {
    let trimmed = stem.trim();
    if trimmed.is_empty() {
        return true;
    }
    let upper = trimmed.to_ascii_uppercase();
    if upper.contains("CARTDUMP") || upper.contains("_CTR_") || upper.starts_with("CTR-") {
        return true;
    }
    // Pure hex title ID filename (e.g. `01006FE013472000`).
    if trimmed.len() >= 8 && trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
        return true;
    }
    matches!(
        upper.as_str(),
        "GAME" | "ROM" | "DUMP" | "IMAGE" | "DISC1" | "DISK1" | "CD1" | "EBOOT" | "MAIN"
    )
}

fn is_generic_container_folder(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    system_from_folder_name(&lower).is_some()
        || matches!(
            lower.as_str(),
            "jeux" | "games" | "roms" | "rom" | "downloads" | "desktop"
        )
        || lower.starts_with("carte sd")
}

fn clean_title_str(raw: &str) -> String {
    let mut s = raw.trim().to_string();

    // 1. Strip leading console tag like `[NDS]` or `[3DS]`.
    if s.starts_with('[') {
        if let Some(close) = s.find(']') {
            let inner = &s[1..close];
            if system_from_folder_name(inner).is_some() {
                s = s[close + 1..].trim_start().to_string();
            }
        }
    }

    // 2. Strip leading scene/catalog number with separator (e.g. `0451 - `, `3DS1773 - `, `5279 - `).
    s = strip_leading_release_number(&s);

    // 3. Remove 16-hex Switch title IDs even with mismatched delimiters like `(0100...]`!
    s = strip_delimited_title_ids(&s);

    // 4. Remove trailing dump markers attached with `-` / `_` / space before stripping tags.
    s = strip_trailing_dump_markers(&s);

    // 5. Strip bracketed `[...]` metadata tags (preserving single-letter infix like `Hub[K]iller`).
    s = strip_bracket_tags(&s);

    // 6. Strip parenthesized `(...)` release metadata (region, language, revision, group, CRC).
    s = strip_paren_metadata(&s);

    // 7. Replace underscores with spaces and clean dot-separated names that have no spaces.
    if s.contains('_') {
        s = s.replace('_', " ");
    }
    if !s.contains(' ') && s.matches('.').count() >= 2 {
        s = s.replace('.', " ");
    }

    // 8. Strip trailing region/dump/version suffixes left after tag removal.
    s = strip_trailing_dump_markers(&s);
    s = strip_trailing_region_suffix(&s);

    // 9. Remove stray unmatched trailing `]` and excessive trailing dots (`...`).
    while s.ends_with(']') && !s.contains('[') {
        s.pop();
    }
    if s.ends_with("..") {
        while s.ends_with('.') {
            s.pop();
        }
    }

    // 10. Collapse whitespace and trim stray edge punctuation.
    let collapsed: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed
        .trim_matches(|c: char| matches!(c, ' ' | '-' | '–' | '_' | ':' | ','))
        .trim()
        .to_string()
}

fn strip_leading_release_number(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut i = 0;

    // Optional console prefix like `3DS`, `NDS`, `GBA`, `NSW`.
    const PREFIXES: &[&str] = &[
        "3DS", "NDS", "GBA", "GBC", "GB", "NSW", "SW", "GC", "WII", "PS1", "PS2", "PSP", "N64",
        "SNES", "NES",
    ];
    for pref in PREFIXES {
        let pref_bytes = pref.as_bytes();
        if bytes.len() > pref_bytes.len() && bytes[..pref_bytes.len()].eq_ignore_ascii_case(pref_bytes) {
            let next = bytes[pref_bytes.len()];
            if next.is_ascii_digit() || next == b' ' || next == b'#' {
                i = pref_bytes.len();
                break;
            }
        }
    }
    while i < bytes.len() && (bytes[i] == b' ' || bytes[i] == b'#') {
        i += 1;
    }

    let digit_start = i;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    let digit_count = i - digit_start;
    if !(3..=5).contains(&digit_count) {
        return s.to_string();
    }

    // Require an explicit dash separator so titles like `100 Classic Games` or `2048` stay intact.
    let mut j = i;
    while j < bytes.len() && bytes[j] == b' ' {
        j += 1;
    }
    if j < bytes.len() && bytes[j] == b'-' {
        j += 1;
        while j < bytes.len() && bytes[j] == b' ' {
            j += 1;
        }
        return s[j..].to_string();
    }
    s.to_string()
}

fn strip_delimited_title_ids(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < bytes.len() {
        if (bytes[i] == b'[' || bytes[i] == b'(')
            && i + 17 < bytes.len()
            && (bytes[i + 17] == b']' || bytes[i + 17] == b')')
            && bytes[i + 1..i + 17].iter().all(|b| b.is_ascii_hexdigit())
        {
            i += 18;
            continue;
        }
        let ch = s[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn strip_bracket_tags(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '[' {
            if let Some(rel_end) = chars[i + 1..].iter().position(|&c| c == ']') {
                let end = i + 1 + rel_end;
                let inner: String = chars[i + 1..end].iter().collect();
                // Keep single-char stylized letters inside words like `Hub[K]iller`.
                let infix_letter = inner.len() == 1
                    && i > 0
                    && end + 1 < chars.len()
                    && chars[i - 1].is_ascii_alphabetic()
                    && chars[end + 1].is_ascii_alphabetic();
                if !infix_letter {
                    i = end + 1;
                    continue;
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn strip_paren_metadata(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '(' {
            if let Some(rel_end) = chars[i + 1..].iter().position(|&c| c == ')') {
                let end = i + 1 + rel_end;
                let inner: String = chars[i + 1..end].iter().collect();
                if is_metadata_paren(&inner) {
                    i = end + 1;
                    continue;
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn is_metadata_paren(inner: &str) -> bool {
    let trimmed = inner.trim();
    if trimmed.is_empty() {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();

    // 8-hex CRC32 or 16-hex title ID.
    if (lower.len() == 8 || lower.len() == 16) && lower.bytes().all(|b| b.is_ascii_hexdigit()) {
        return true;
    }

    // Known domains or release groups/tags.
    if lower.contains(".com")
        || lower.contains(".net")
        || lower.contains(".org")
        || lower.starts_with("rev ")
        || lower.starts_with("v0")
        || lower.starts_with("v1.")
        || lower.starts_with("v2.")
        || lower.starts_with("multi")
        || lower.starts_with("ndsi ")
        || lower.starts_with("dsi ")
        || lower.starts_with("disc ")
        || lower.starts_with("disk ")
    {
        return true;
    }

    // Multi-language notation like `M8`, `M5`, `En,Ja,Fr,De,Es,It,Ko`.
    if lower.starts_with('m')
        && lower.len() >= 2
        && lower.len() <= 3
        && lower[1..].bytes().all(|b| b.is_ascii_digit())
    {
        return true;
    }

    let parts: Vec<&str> = lower
        .split(|c: char| matches!(c, ',' | '+' | '/' | '-' | ' '))
        .filter(|p| !p.is_empty())
        .collect();
    if parts.is_empty() {
        return true;
    }

    const META_TOKENS: &[&str] = &[
        "europe",
        "eur",
        "eu",
        "e",
        "usa",
        "us",
        "u",
        "france",
        "fra",
        "fr",
        "f",
        "japan",
        "jpn",
        "jp",
        "j",
        "ja",
        "world",
        "w",
        "uk",
        "germany",
        "ger",
        "de",
        "spain",
        "spa",
        "es",
        "italy",
        "ita",
        "it",
        "korea",
        "kor",
        "ko",
        "china",
        "chn",
        "zh",
        "nl",
        "sv",
        "no",
        "da",
        "fi",
        "pt",
        "ru",
        "pl",
        "en",
        "australia",
        "aus",
        "pal",
        "ntsc",
        "rf",
        "region",
        "free",
        "decrypted",
        "encrypted",
        "trimmed",
        "untrimmed",
        "eshop",
        "nsp",
        "xci",
        "cia",
        "3ds",
        "nds",
        "switch",
        "beta",
        "proto",
        "demo",
        "sample",
        "unl",
        "virtual",
        "console",
        "trashman",
        "supremacy",
        "venom",
        "xenophobia",
        "bahamut",
        "suxxors",
        "duplex",
        "legacy",
        "ind",
        "proper",
        "clean",
        "repack",
        "rev",
        "enhanced",
        "ndsi",
        "dsi",
    ];

    parts.iter().all(|p| META_TOKENS.contains(p))
}

fn strip_trailing_dump_markers(s: &str) -> String {
    let mut cur = s.trim_end().to_string();
    const SUFFIXES: &[&str] = &[
        "-decrypted",
        "_decrypted",
        " decrypted",
        "-encrypted",
        "_encrypted",
        "-trimmed",
        "_trimmed",
        " trimmed",
        " v0",
        "_v0",
    ];
    loop {
        let lower = cur.to_ascii_lowercase();
        let mut changed = false;
        for suf in SUFFIXES {
            if lower.ends_with(suf) {
                cur.truncate(cur.len() - suf.len());
                cur = cur.trim_end().to_string();
                changed = true;
                break;
            }
        }
        if !changed {
            break;
        }
    }
    cur
}

fn strip_trailing_region_suffix(s: &str) -> String {
    let mut cur = s.trim_end().to_string();
    const SUFFIXES: &[&str] = &[
        "-euro-multi-ind",
        "- eur multi6",
        "- eur multi5",
        "- eur multi",
        " eur multi6",
        " eur multi5",
        " eur",
        " fra",
        " usa",
        " jpn",
    ];
    let lower = cur.to_ascii_lowercase();
    for suf in SUFFIXES {
        if lower.ends_with(suf) && cur.len() > suf.len() + 2 {
            cur.truncate(cur.len() - suf.len());
            break;
        }
    }
    cur
}

/// Folds common accented Latin characters to ASCII for deduplication comparisons.
fn fold_latin_char(c: char) -> &'static str {
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' => "a",
        'ç' | 'Ç' => "c",
        'è' | 'é' | 'ê' | 'ë' | 'È' | 'É' | 'Ê' | 'Ë' => "e",
        'ì' | 'í' | 'î' | 'ï' | 'Ì' | 'Í' | 'Î' | 'Ï' => "i",
        'ñ' | 'Ñ' => "n",
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' => "o",
        'ù' | 'ú' | 'û' | 'ü' | 'Ù' | 'Ú' | 'Û' | 'Ü' => "u",
        'ý' | 'ÿ' | 'Ý' => "y",
        'œ' | 'Œ' => "oe",
        'æ' | 'Æ' => "ae",
        _ => "",
    }
}

/// Returns true when a title or path denotes a modified/hacked edition that must stay distinct.
fn has_mod_edition_marker(title: &str) -> bool {
    let lower = title.to_ascii_lowercase();
    const MARKERS: &[&str] = &[
        "randomiz",
        "nuzlocke",
        "shiny",
        "kaizo",
        "renegade",
        "hack",
        "romhack",
        "modded",
        "100%",
        "port with",
    ];
    MARKERS.iter().any(|m| lower.contains(m))
}

fn dedup_title_key(title: &str) -> String {
    let mut out = String::with_capacity(title.len());
    for ch in title.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if ch == '%' {
            out.push('%');
        } else {
            let folded = fold_latin_char(ch);
            if !folded.is_empty() {
                out.push_str(folded);
            }
        }
    }
    out
}

/// Scores two duplicate candidates so the cleanest copy wins deterministically.
fn candidate_quality_score(c: &DiscoveredGameFile) -> (u8, u8, u8, u8, u64) {
    let in_fulldex = u8::from(c.fulldex_exe.is_some());
    let name_lower = c
        .path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let not_trimmed = u8::from(!name_lower.contains("trimmed"));
    let format_pref = match c
        .path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .as_deref()
    {
        Some("nsp") => 2,
        Some("xci") => 1,
        _ => 1,
    };
    let has_mixed_case = u8::from(
        c.title.chars().any(|ch| ch.is_uppercase()) && c.title.chars().any(|ch| ch.is_lowercase()),
    );
    (in_fulldex, not_trimmed, format_pref, has_mixed_case, c.size_bytes)
}

/// Deduplicates games by Switch Title ID (for unmodified base games) and by `(system, title)`.
fn deduplicate_games(candidates: Vec<DiscoveredGameFile>) -> Vec<DiscoveredGameFile> {
    // 1. Deduplicate Switch games sharing the same 16-hex Title ID (unless modified edition).
    let mut by_tid: HashMap<(&'static str, String), DiscoveredGameFile> = HashMap::new();
    let mut no_tid: Vec<DiscoveredGameFile> = Vec::new();

    for cand in candidates {
        if let Some(ref tid) = cand.title_id {
            if !has_mod_edition_marker(&cand.title) {
                let key = (cand.system, tid.clone());
                match by_tid.get(&key) {
                    Some(existing) if !should_replace_candidate(existing, &cand) => continue,
                    _ => {
                        by_tid.insert(key, cand);
                        continue;
                    }
                }
            }
        }
        no_tid.push(cand);
    }

    let mut stage1: Vec<DiscoveredGameFile> = by_tid.into_values().collect();
    stage1.extend(no_tid);

    // 2. Deduplicate by `(system, normalized_title_key)`.
    let mut by_title: HashMap<(&'static str, String), DiscoveredGameFile> = HashMap::new();
    for cand in stage1 {
        let key = (cand.system, dedup_title_key(&cand.title));
        match by_title.get(&key) {
            Some(existing) if !should_replace_candidate(existing, &cand) => continue,
            _ => {
                by_title.insert(key, cand);
            }
        }
    }

    by_title.into_values().collect()
}

fn should_replace_candidate(existing: &DiscoveredGameFile, incoming: &DiscoveredGameFile) -> bool {
    let s_old = candidate_quality_score(existing);
    let s_new = candidate_quality_score(incoming);
    if s_new != s_old {
        return s_new > s_old;
    }
    if incoming.folder_order != existing.folder_order {
        return incoming.folder_order < existing.folder_order;
    }
    normalized_path_key(&incoming.path) < normalized_path_key(&existing.path)
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash = FNV_OFFSET_BASIS;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash
}

fn normalized_path_key(path: &Path) -> String {
    normalize_windows_path(&path.to_string_lossy()).to_lowercase()
}

fn stable_game_id(system: &str, game_path: &Path) -> String {
    let norm = normalized_path_key(game_path);
    let hash = fnv1a_64(norm.as_bytes());
    format!("emu:{system}:{hash:016x}")
}

/// Finds a sibling Pokémon FullDex executable for a directory inside a FullDex installation
/// (e.g. `<fulldex>`, `<fulldex>/roms`, or `<fulldex>/roms/GBA`).
fn sibling_fulldex_for_dir(
    dir: &Path,
    cache: &mut HashMap<PathBuf, Option<(String, &'static [&'static str])>>,
) -> Option<(String, &'static [&'static str])> {
    if let Some(cached) = cache.get(dir) {
        return cached.clone();
    }

    let mut result = None;
    let mut current = dir;
    for _ in 0..3 {
        if let Some(found) = find_fulldex_exe_in_dir(current) {
            result = Some(found);
            break;
        }
        let Some(parent) = current.parent() else {
            break;
        };
        current = parent;
    }

    cache.insert(dir.to_path_buf(), result.clone());
    result
}

fn find_fulldex_exe_in_dir(dir: &Path) -> Option<(String, &'static [&'static str])> {
    let entries = fs::read_dir(dir).ok()?;
    let mut matches: Vec<(String, &'static [&'static str])> = Vec::new();
    for entry in entries.flatten() {
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if !ft.is_file() {
            continue;
        }
        let path_str = entry.path().to_string_lossy().to_string();
        if let Some(m) = match_emulator_exe(&path_str) {
            if m.kind == EmulatorKind::Fulldex {
                matches.push((path_str, m.systems));
            }
        }
    }
    matches.sort_by(|a, b| a.0.cmp(&b.0));
    matches.into_iter().next()
}

/// Scans configured folders and returns playable games for systems with an existing emulator.
pub fn scan_games(settings: &EmulationSettings) -> Vec<DetectedGame> {
    let mut active_emulators: HashMap<&'static str, String> = HashMap::new();
    for (sys_id, exe_path) in &settings.emulators {
        let trimmed = exe_path.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Some((known_id, _)) = SYSTEMS.iter().find(|(id, _)| *id == sys_id.as_str()) else {
            continue;
        };
        if Path::new(trimmed).is_file() {
            active_emulators.insert(*known_id, trimmed.to_string());
        }
    }

    if settings.folders.is_empty() {
        return Vec::new();
    }

    let base_allowed_systems: HashSet<&str> = active_emulators.keys().copied().collect();
    let mut discovered: Vec<DiscoveredGameFile> = Vec::new();
    let mut visited_dirs: HashSet<String> = HashSet::new();
    let mut fulldex_cache: HashMap<PathBuf, Option<(String, &'static [&'static str])>> =
        HashMap::new();

    for (folder_order, folder_str) in settings.folders.iter().enumerate() {
        let trimmed = folder_str.trim();
        if trimmed.is_empty() {
            continue;
        }
        let root = PathBuf::from(trimmed);
        if !root.is_dir() {
            continue;
        }

        let mut stack: Vec<(PathBuf, usize)> = vec![(root, 0)];
        let mut files_seen = 0usize;

        while let Some((dir, depth)) = stack.pop() {
            if files_seen >= MAX_FILES_PER_FOLDER {
                break;
            }
            if !visited_dirs.insert(normalized_path_key(&dir)) {
                continue;
            }
            let Ok(read_dir) = fs::read_dir(&dir) else {
                continue;
            };

            let mut dir_files: Vec<(PathBuf, u64)> = Vec::new();
            for entry in read_dir.flatten() {
                files_seen += 1;
                if files_seen > MAX_FILES_PER_FOLDER {
                    break;
                }
                let Ok(ft) = entry.file_type() else {
                    continue;
                };
                let entry_path = entry.path();
                if ft.is_dir() {
                    if depth >= MAX_GAME_SCAN_DEPTH || is_symlink_or_junction(&entry_path, &ft) {
                        continue;
                    }
                    let Some(lower) = entry.file_name().to_str().map(|s| s.to_ascii_lowercase())
                    else {
                        continue;
                    };
                    if is_always_skipped_dir(&lower) || is_console_system_dir(&lower) {
                        continue;
                    }
                    stack.push((entry_path, depth + 1));
                } else if ft.is_file() {
                    let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                    dir_files.push((entry_path, size));
                }
            }

            let fulldex = sibling_fulldex_for_dir(&dir, &mut fulldex_cache);
            let mut dir_discovered = if let Some((_, fulldex_systems)) = fulldex {
                let mut allowed = base_allowed_systems.clone();
                allowed.extend(fulldex_systems.iter().copied());
                collect_games_in_dir(&dir, &dir_files, Some(&allowed), folder_order)
            } else if base_allowed_systems.is_empty() {
                Vec::new()
            } else {
                collect_games_in_dir(&dir, &dir_files, Some(&base_allowed_systems), folder_order)
            };
            if let Some((ref fulldex_exe, fulldex_systems)) = fulldex {
                for item in &mut dir_discovered {
                    if fulldex_systems.contains(&item.system) {
                        item.fulldex_exe = Some(fulldex_exe.clone());
                    }
                }
            }
            discovered.extend(dir_discovered);
        }
    }

    let unique = deduplicate_games(discovered);
    let mut games: Vec<DetectedGame> = unique
        .into_iter()
        .filter_map(|item| {
            let id = stable_game_id(item.system, &item.path);
            let exe_path = settings
                .per_game
                .get(&id)
                .filter(|path| Path::new(path.as_str()).is_file())
                .or(item.fulldex_exe.as_ref())
                .or_else(|| active_emulators.get(item.system))?;
            let display_name = system_display_name(item.system)?;
            let game_path_str = item.path.to_string_lossy().to_string();
            let install_dir = item
                .path
                .parent()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default();
            let working_dir = Path::new(exe_path)
                .parent()
                .map(|p| p.to_string_lossy().to_string());
            let args = build_launch_args(exe_path, &game_path_str);

            Some(DetectedGame {
                id,
                store_id: format!("emu-{}", item.system),
                store_name: display_name.to_string(),
                title: item.title,
                install_dir,
                launch_target: LaunchTarget::Executable {
                    path: exe_path.clone(),
                    args,
                    working_dir,
                },
                cover_path: None,
                remote_cover_url: None,
                cover_data_url: None,
                hero_data_url: None,
                logo_data_url: None,
                details: None,
                last_played_unix: 0,
                hidden: false,
            })
        })
        .collect();

    games.sort_by(|a, b| {
        a.store_id
            .cmp(&b.store_id)
            .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
            .then_with(|| a.id.cmp(&b.id))
    });
    games
}

fn is_low_priority_folder_path(path: &Path) -> bool {
    const DEMOTE_MARKERS: &[&str] = &[
        "modding",
        "homebrew",
        "backup",
        "carte sd",
        "sd card",
        "old",
        "archive",
        "downloads",
        "téléchargements",
        "telechargements",
        "temp",
        "dump",
        "apps utiles",
        "crack",
    ];
    for comp in path.components() {
        let lower = comp.as_os_str().to_string_lossy().to_ascii_lowercase();
        if DEMOTE_MARKERS.iter().any(|m| lower.contains(m)) {
            return true;
        }
    }
    false
}

fn is_non_collapsible_container(path: &Path, roots: &HashSet<String>) -> bool {
    if roots.contains(&normalized_path_key(path)) || path.parent().is_none() {
        return true;
    }
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return true;
    };
    let lower = name.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "users" | "program files" | "program files (x86)" | "modding consoles"
    ) || lower.contains("modding")
        || lower.starts_with("backup")
        || lower.starts_with("homebrew")
}

/// Discovers readable candidate game folders across `roots`, rolled up to useful parent folders.
pub fn find_game_folders(roots: &[PathBuf]) -> Vec<FoundFolder> {
    let mut root_keys: HashSet<String> = HashSet::new();
    let mut leaf_games: HashMap<PathBuf, Vec<DiscoveredGameFile>> = HashMap::new();

    for root in roots {
        if !root.is_dir() {
            continue;
        }
        let norm_root = normalized_path_key(root);
        if !root_keys.insert(norm_root) {
            continue;
        }

        let mut stack: Vec<(PathBuf, usize)> = vec![(root.clone(), 0)];
        let mut entries_seen = 0usize;

        while let Some((dir, depth)) = stack.pop() {
            if entries_seen >= MAX_ENTRIES_PER_ROOT {
                break;
            }
            let Ok(read_dir) = fs::read_dir(&dir) else {
                continue;
            };

            let mut dir_files: Vec<(PathBuf, u64)> = Vec::new();
            for entry in read_dir.flatten() {
                entries_seen += 1;
                if entries_seen > MAX_ENTRIES_PER_ROOT {
                    break;
                }
                let Ok(ft) = entry.file_type() else {
                    continue;
                };
                let entry_path = entry.path();
                if ft.is_dir() {
                    if depth >= MAX_FOLDER_DISCOVERY_DEPTH
                        || is_symlink_or_junction(&entry_path, &ft)
                    {
                        continue;
                    }
                    let Some(lower) = entry.file_name().to_str().map(|s| s.to_ascii_lowercase())
                    else {
                        continue;
                    };
                    if should_skip_dir_for_folder_discovery(&lower) {
                        continue;
                    }
                    stack.push((entry_path, depth + 1));
                } else if ft.is_file() {
                    let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                    dir_files.push((entry_path, size));
                }
            }

            let found = collect_games_in_dir(&dir, &dir_files, None, 0);
            if !found.is_empty() {
                leaf_games.entry(dir).or_default().extend(found);
            }
        }
    }

    if leaf_games.is_empty() {
        return Vec::new();
    }

    // Build active folder buckets, then roll up bottom-up to useful parent directories.
    let mut active: HashMap<PathBuf, Vec<DiscoveredGameFile>> = leaf_games;

    loop {
        let mut by_parent: HashMap<PathBuf, Vec<PathBuf>> = HashMap::new();
        for dir in active.keys() {
            if let Some(parent) = dir.parent() {
                by_parent
                    .entry(parent.to_path_buf())
                    .or_default()
                    .push(dir.clone());
            }
        }

        // Process deepest candidate parents first so collapsing works bottom-up.
        let mut parents: Vec<PathBuf> = by_parent.keys().cloned().collect();
        parents.sort_by_key(|p| std::cmp::Reverse(p.components().count()));

        let mut merged_any = false;
        for parent in parents {
            if is_non_collapsible_container(&parent, &root_keys) {
                continue;
            }
            let Some(children) = by_parent.get(&parent) else {
                continue;
            };
            let live_children: Vec<PathBuf> = children
                .iter()
                .filter(|c| active.contains_key(*c))
                .cloned()
                .collect();
            if live_children.is_empty() {
                continue;
            }

            let parent_has_direct = active.contains_key(&parent);
            let mut combined_systems: BTreeSet<&'static str> = BTreeSet::new();
            if let Some(direct) = active.get(&parent) {
                for g in direct {
                    combined_systems.insert(g.system);
                }
            }
            let mut max_child_count = 0usize;
            let mut any_child_named_like_system = false;
            for child in &live_children {
                if let Some(games) = active.get(child) {
                    max_child_count = max_child_count.max(games.len());
                    for g in games {
                        combined_systems.insert(g.system);
                    }
                }
                if child
                    .file_name()
                    .and_then(|n| n.to_str())
                    .and_then(system_from_folder_name)
                    .is_some()
                {
                    any_child_named_like_system = true;
                }
            }

            let parent_matches_single_sys = combined_systems.len() == 1
                && parent
                    .file_name()
                    .and_then(|n| n.to_str())
                    .and_then(system_from_folder_name)
                    == combined_systems.iter().next().copied();

            let single_system_rollup = combined_systems.len() == 1
                && (parent_has_direct || live_children.len() >= 2 || parent_matches_single_sys);

            let flat_game_folders_rollup = live_children.len() >= 2
                && !any_child_named_like_system
                && max_child_count <= 2;

            if single_system_rollup || flat_game_folders_rollup {
                let mut merged = active.remove(&parent).unwrap_or_default();
                for child in live_children {
                    if let Some(games) = active.remove(&child) {
                        merged.extend(games);
                    }
                }
                active.insert(parent, merged);
                merged_any = true;
            }
        }

        if !merged_any {
            break;
        }
    }

    let mut folders: Vec<FoundFolder> = active
        .into_iter()
        .map(|(dir, games)| {
            let unique = deduplicate_games(games);
            let systems_set: BTreeSet<String> =
                unique.iter().map(|g| g.system.to_string()).collect();
            FoundFolder {
                path: dir.to_string_lossy().to_string(),
                count: unique.len(),
                systems: systems_set.into_iter().collect(),
            }
        })
        .filter(|f| f.count > 0)
        .collect();

    folders.sort_by(|a, b| {
        let a_low = is_low_priority_folder_path(Path::new(&a.path));
        let b_low = is_low_priority_folder_path(Path::new(&b.path));
        a_low
            .cmp(&b_low)
            .then_with(|| b.count.cmp(&a.count))
            .then_with(|| a.path.to_lowercase().cmp(&b.path.to_lowercase()))
    });

    folders
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(label: &str) -> Self {
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let n = COUNTER.fetch_add(1, Ordering::Relaxed);
            let ts = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let path = std::env::temp_dir().join(format!(
                "vesper_emu_test_{label}_{}_{}_{n}",
                std::process::id(),
                ts
            ));
            fs::create_dir_all(&path).expect("create temp test dir");
            Self { path }
        }

        fn write(&self, rel: &str, bytes: &[u8]) -> PathBuf {
            let full = self.path.join(rel);
            if let Some(parent) = full.parent() {
                fs::create_dir_all(parent).expect("create parent dirs");
            }
            fs::write(&full, bytes).expect("write test file");
            full
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn build_fake_pfs0(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut string_table = Vec::new();
        let mut name_offsets = Vec::new();
        for (name, _) in entries {
            name_offsets.push(string_table.len() as u32);
            string_table.extend_from_slice(name.as_bytes());
            string_table.push(0);
        }

        let mut out = Vec::new();
        out.extend_from_slice(b"PFS0");
        out.extend_from_slice(&(entries.len() as u32).to_le_bytes());
        out.extend_from_slice(&(string_table.len() as u32).to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());

        let mut data_offset = 0u64;
        for (idx, (_, data)) in entries.iter().enumerate() {
            out.extend_from_slice(&data_offset.to_le_bytes());
            out.extend_from_slice(&(data.len() as u64).to_le_bytes());
            out.extend_from_slice(&name_offsets[idx].to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
            data_offset += data.len() as u64;
        }
        out.extend_from_slice(&string_table);
        for (_, data) in entries {
            out.extend_from_slice(data);
        }
        out
    }

    fn build_fake_iso9660(system_id: &str, volume_id: &str) -> Vec<u8> {
        let mut buf = vec![0u8; 0x8080];
        buf[0x8000] = 0x01;
        buf[0x8001..0x8006].copy_from_slice(b"CD001");
        let sys_bytes = system_id.as_bytes();
        buf[0x8008..0x8008 + sys_bytes.len().min(32)]
            .copy_from_slice(&sys_bytes[..sys_bytes.len().min(32)]);
        let vol_bytes = volume_id.as_bytes();
        buf[0x8028..0x8028 + vol_bytes.len().min(32)]
            .copy_from_slice(&vol_bytes[..vol_bytes.len().min(32)]);
        buf
    }

    #[test]
    fn systems_contains_all_expected_consoles() {
        let map: HashMap<&str, &str> = systems().iter().copied().collect();
        for id in [
            "ds",
            "3ds",
            "switch",
            "gamecube-wii",
            "wiiu",
            "gb-gbc-gba",
            "nes",
            "snes",
            "n64",
            "ps1",
            "ps2",
            "psp",
            "ps3",
        ] {
            assert!(map.contains_key(id), "missing system {id}");
        }
        assert_eq!(map["gamecube-wii"], "GameCube et Wii");
        assert_eq!(map["gb-gbc-gba"], "Game Boy");
    }

    #[test]
    fn emulator_recognition_and_launch_arguments() {
        assert_eq!(
            emulator_for(r"A:\Emulateurs\Citra\citra-qt.exe")
                .unwrap()
                .name,
            "Citra"
        );
        assert!(emulator_for(r"A:\Emulateurs\Citra\citra-room.exe").is_none());
        assert!(emulator_for(r"D:\Jeux\dolphin\Dolphin-x64\DolphinTool.exe").is_none());
        assert_eq!(
            emulator_for(r"A:\Emulateurs\DeSmuME\DeSmuME_0.9.13_x64.exe")
                .unwrap()
                .systems,
            vec!["ds"]
        );
        assert_eq!(
            emulator_for(r"C:\Emu\duckstation-qt-x64-ReleaseLTCG.exe")
                .unwrap()
                .name,
            "DuckStation"
        );
        assert_eq!(
            emulator_for(r"C:\Emu\pcsx2-qtx64-avx2.exe").unwrap().name,
            "PCSX2"
        );

        assert_eq!(
            build_launch_args(r"C:\citra-qt.exe", r"D:\g.3ds"),
            vec!["-f", r"D:\g.3ds"]
        );
        assert_eq!(
            build_launch_args(r"C:\azahar.exe", r"D:\g.3ds"),
            vec!["-f", r"D:\g.3ds"]
        );
        assert_eq!(
            build_launch_args(r"C:\eden.exe", r"D:\g.nsp"),
            vec!["-f", "-g", r"D:\g.nsp"]
        );
        assert_eq!(
            build_launch_args(r"C:\yuzu.exe", r"D:\g.nsp"),
            vec!["-f", "-g", r"D:\g.nsp"]
        );
        assert_eq!(
            build_launch_args(r"C:\Ryujinx.exe", r"D:\g.nsp"),
            vec!["--fullscreen", r"D:\g.nsp"]
        );
        assert_eq!(
            build_launch_args(r"C:\Dolphin.exe", r"D:\g.iso"),
            vec![
                "-b",
                "-C",
                "Dolphin.Display.Fullscreen=True",
                "-e",
                r"D:\g.iso"
            ]
        );
        assert_eq!(
            build_launch_args(r"C:\DeSmuME_0.9.13_x64.exe", r"D:\g.nds"),
            vec!["--windowed-fullscreen", r"D:\g.nds"]
        );
        assert_eq!(
            emulator_for(r"A:\Emulateurs\Pokémon-Widescreen\pokemon-ds-wide\Pokemon Fulldex.exe")
                .unwrap()
                .name,
            "Pokémon FullDex"
        );
        assert_eq!(
            emulator_for(r"A:\Emulateurs\Pokémon-Widescreen\pokemon-ds-wide\Pokemon Fulldex.exe")
                .unwrap()
                .systems,
            vec!["ds", "gb-gbc-gba", "3ds"]
        );
        assert_eq!(
            build_launch_args(
                r"A:\Emulateurs\Pokémon-Widescreen\pokemon-ds-wide\Pokemon Fulldex.exe",
                r"D:\g.nds"
            ),
            vec!["--rom", r"D:\g.nds"]
        );

        assert_eq!(
            build_launch_args(r"C:\melonDS.exe", r"D:\g.nds"),
            vec!["-f", r"D:\g.nds"]
        );
        assert_eq!(
            build_launch_args(r"C:\mGBA.exe", r"D:\g.gba"),
            vec!["-f", r"D:\g.gba"]
        );
        assert_eq!(
            build_launch_args(r"C:\Cemu.exe", r"D:\g.wua"),
            vec!["-f", "-g", r"D:\g.wua"]
        );
        assert_eq!(
            build_launch_args(r"C:\duckstation-qt.exe", r"D:\g.cue"),
            vec!["-batch", "-fullscreen", "--", r"D:\g.cue"]
        );
        assert_eq!(
            build_launch_args(r"C:\pcsx2-qt.exe", r"D:\g.iso"),
            vec!["-batch", "-fullscreen", "--", r"D:\g.iso"]
        );
        assert_eq!(
            build_launch_args(r"C:\PPSSPPWindows64.exe", r"D:\g.cso"),
            vec!["--fullscreen", r"D:\g.cso"]
        );
        assert_eq!(
            build_launch_args(r"C:\rpcs3.exe", r"D:\EBOOT.BIN"),
            vec!["--no-gui", "--fullscreen", r"D:\EBOOT.BIN"]
        );
        assert_eq!(
            build_launch_args(r"C:\snes9x-x64.exe", r"D:\g.sfc"),
            vec!["-fullscreen", r"D:\g.sfc"]
        );
        assert_eq!(
            build_launch_args(r"C:\Project64.exe", r"D:\g.z64"),
            vec![r"D:\g.z64"]
        );
    }

    #[test]
    fn find_emulators_prefers_gui_and_skips_room_and_cli() {
        let tmp = TempDir::new("emus");
        tmp.write(r"Emulateurs\Citra\citra-qt.exe", b"mz");
        tmp.write(r"Emulateurs\Citra\citra.exe", b"mz");
        tmp.write(r"Emulateurs\Citra\citra-room.exe", b"mz");
        tmp.write(r"Emulateurs\Eden\eden.exe", b"mz");
        tmp.write(r"Emulateurs\Eden\eden-cli.exe", b"mz");
        tmp.write(r"Emulateurs\Yuzu\yuzu.exe", b"mz");
        tmp.write(r"Emulateurs\Yuzu\yuzu-cmd.exe", b"mz");
        tmp.write(r"Emulateurs\Yuzu\yuzu-room.exe", b"mz");
        tmp.write(r"Emulateurs\Dolphin\Dolphin.exe", b"mz");
        tmp.write(r"Emulateurs\Dolphin\DolphinTool.exe", b"mz");
        tmp.write(r"Emulateurs\DeSmuME\DeSmuME_0.9.13_x64.exe", b"mz");
        tmp.write(r"Emulateurs\PPSSPP\PPSSPPWindows64.exe", b"mz");
        tmp.write(r"Emulateurs\PPSSPP\PPSSPPWindows.exe", b"mz");

        let found = find_emulators(&[tmp.path.clone()]);
        let names_and_files: Vec<(String, String)> = found
            .iter()
            .map(|e| {
                (
                    e.name.clone(),
                    Path::new(&e.path)
                        .file_name()
                        .unwrap()
                        .to_string_lossy()
                        .to_string(),
                )
            })
            .collect();

        assert_eq!(
            names_and_files,
            vec![
                ("Citra".to_string(), "citra-qt.exe".to_string()),
                ("DeSmuME".to_string(), "DeSmuME_0.9.13_x64.exe".to_string()),
                ("Dolphin".to_string(), "Dolphin.exe".to_string()),
                ("Eden".to_string(), "eden.exe".to_string()),
                ("PPSSPP".to_string(), "PPSSPPWindows64.exe".to_string()),
                ("Yuzu".to_string(), "yuzu.exe".to_string()),
            ]
        );
    }

    #[test]
    fn clean_title_handles_real_naming_patterns() {
        assert_eq!(
            clean_title(Path::new(
                r"D:\Jeux\3DS\0451 - Pokemon Y (Europe) (En,Ja,Fr,De,Es,It,Ko)-decrypted.3ds"
            )),
            "Pokemon Y"
        );
        assert_eq!(
            clean_title(Path::new(
                r"D:\Jeux\3DS\3DS1773 - Pokemon Ultra Sun (Europe)(M8)-decrypted.3ds"
            )),
            "Pokemon Ultra Sun"
        );
        assert_eq!(
            clean_title(Path::new(
                r"D:\Jeux\Switch\Pokemon Legends Arceus[01001F5010DFA000][US][v0].nsp"
            )),
            "Pokemon Legends Arceus"
        );
        assert_eq!(
            clean_title(Path::new(
                r"D:\Jeux\3DS\Pokémon Saphir Alpha\250211_CTR_CARTDUMP_00.3ds"
            )),
            "Pokémon Saphir Alpha"
        );
        assert_eq!(
            clean_title(Path::new(
                r"D:\Jeux\3DS\Pokémon Rubis Oméga Randomize Nuzlocke\RubisOmega-randomized.cxi"
            )),
            "RubisOmega-randomized"
        );
        assert_eq!(
            clean_title(Path::new(
                r"D:\Jeux\3DS\Yo-Kai Watch 2\Yo-Kai Watch 2 - Fleshy Souls (Europe).3ds"
            )),
            "Yo-Kai Watch 2 - Fleshy Souls"
        );
        assert_eq!(
            clean_title(Path::new(
                r"D:\Jeux\Switch\Paper Mario\Paper Mario The Thousand-Year Door v0 (0100ECD018EBE000][v0].xci"
            )),
            "Paper Mario The Thousand-Year Door"
        );
        assert_eq!(
            clean_title(Path::new(
                r"D:\Jeux\DS\Carte SD 4\5279 - Michael Jackson The Experience.nds"
            )),
            "Michael Jackson The Experience"
        );
        assert_eq!(
            clean_title(Path::new(
                r"D:\Jeux\DS\Carte SD 3\Best of Card Games.............nds"
            )),
            "Best of Card Games"
        );
        assert_eq!(
            clean_title(Path::new(r"D:\Jeux\DS\Carte SD 4\[NDS]Metal_Slug_7].nds")),
            "Metal Slug 7"
        );
        assert_eq!(
            clean_title(Path::new(
                r"D:\Jeux\DS\Carte SD 4\100 Classic Games -EURO-MULTI-IND.nds"
            )),
            "100 Classic Games"
        );
    }

    #[test]
    fn switch_filtering_pfs0_and_deduplication() {
        let tmp = TempDir::new("switch");
        let emu = tmp.write(r"Emu\eden.exe", b"mz");

        // Base + update + DLC via filename Title IDs.
        tmp.write(
            r"Switch\Smash\Super Smash Bros. Ultimate [01006A800016E000][v0].nsp",
            b"dummy",
        );
        tmp.write(
            r"Switch\Smash\Super Smash Bros. Ultimate [01006A800016E800][v1835008].nsp",
            b"dummy",
        );
        tmp.write(
            r"Switch\Smash\Super Smash Bros. Ultimate [DLC][01006A800016F001][v0].nsp",
            b"dummy",
        );

        // Missing title ID in filename: update identified via PFS0 `.tik`, base via `.cnmt.xml`.
        let update_pfs0 = build_fake_pfs0(&[
            ("0100abf008968800000000000000000a.tik", b"ticket"),
            ("abc.nca", b"nca"),
        ]);
        tmp.write(r"Switch\Sword\Pokemon_Sword_Update.nsp", &update_pfs0);
        tmp.write(
            r"Switch\Sword\Pokemon Sword[0100ABF008968000][US][v0].nsp",
            b"base",
        );

        let za_xml = b"<ContentMeta><Type>Application</Type><Id>0x0100f43008c44000</Id></ContentMeta>";
        let za_pfs0 = build_fake_pfs0(&[("meta.cnmt.xml", za_xml), ("prog.nca", b"data")]);
        tmp.write(r"Switch\ZA\Pokémon Legends Z-A.nsp", &za_pfs0);
        tmp.write(
            r"Switch\ZA\Pokmon Legends ZA [0100F43008C44800][v65536][Update].nsp",
            b"upd",
        );

        // Same Title ID present as both `.nsp` and `.xci` -> appears once.
        tmp.write(
            r"Switch\Shield\Pokémon Bouclier [01008DB008C2C000].xci",
            b"xci-full",
        );
        tmp.write(
            r"Switch\Shield\Pokémon Bouclier [01008DB008C2C000] (trimmed).xci",
            b"xci-trim",
        );
        tmp.write(
            r"Switch\Shield\Pokemon Shield [01008DB008C2C000].nsp",
            b"nsp-copy",
        );

        // Small homebrew NSP with 000 title ID stays.
        tmp.write(
            r"Switch\Pokemon Pokopia [0100289584648000][v0].nsp",
            b"tiny-hb",
        );

        // CFW system NSPs under atmosphere/contents are always ignored.
        tmp.write(r"Switch\atmosphere\hbl.nsp", b"hbl");
        tmp.write(r"Switch\atmosphere\contents\01000000\exefs.nsp", b"exefs");

        let mut emulators = BTreeMap::new();
        emulators.insert("switch".to_string(), emu.to_string_lossy().to_string());
        let settings = EmulationSettings {
            emulators,
            folders: vec![tmp.path.join("Switch").to_string_lossy().to_string()],
            ..Default::default()
        };

        let games = scan_games(&settings);
        let titles: Vec<&str> = games.iter().map(|g| g.title.as_str()).collect();
        assert_eq!(titles.len(), 5, "got titles: {titles:?}");
        assert!(titles.contains(&"Super Smash Bros. Ultimate"));
        assert!(titles.contains(&"Pokemon Sword"));
        assert!(titles.contains(&"Pokémon Legends Z-A"));
        assert!(titles.contains(&"Pokemon Pokopia"));
        // Shield deduplicated across 3 copies (preferred .nsp copy).
        let shield = games
            .iter()
            .find(|g| g.title.contains("Shield") || g.title.contains("Bouclier"))
            .unwrap();
        assert!(
            matches!(&shield.launch_target, LaunchTarget::Executable { args, .. } if args.last().unwrap().ends_with(".nsp"))
        );
    }

    #[test]
    fn threeds_ignores_cia_and_keeps_modified_editions_distinct() {
        let tmp = TempDir::new("3ds");
        let emu = tmp.write(r"Emu\citra-qt.exe", b"mz");
        tmp.write(
            r"3DS\Rubis\3DS1129 - Pokemon Omega Ruby (Europe)-decrypted.3ds",
            b"rom",
        );
        tmp.write(r"3DS\RubisMod\RubisOmega-randomized.cxi", b"rom");
        tmp.write(r"3DS\RubisOrig\RubisOmega.3ds", b"rom");
        tmp.write(r"3DS\Installable\Game.cia", b"cia");
        tmp.write(r"3DS\O3DSUpdate\0004001000022000.cia", b"cia");
        tmp.write(r"3DS\Extracted\HeaderNCCH.bin", b"bin");

        let mut emulators = BTreeMap::new();
        emulators.insert("3ds".to_string(), emu.to_string_lossy().to_string());
        let settings = EmulationSettings {
            emulators,
            folders: vec![tmp.path.join("3DS").to_string_lossy().to_string()],
            ..Default::default()
        };

        let games = scan_games(&settings);
        let titles: Vec<&str> = games.iter().map(|g| g.title.as_str()).collect();
        assert_eq!(
            titles,
            vec!["Pokemon Omega Ruby", "RubisOmega", "RubisOmega-randomized"]
        );
        for g in &games {
            assert_eq!(g.store_id, "emu-3ds");
            assert_eq!(g.store_name, "Nintendo 3DS");
            assert!(g.id.starts_with("emu:3ds:"));
            assert!(g.cover_path.is_none());
            assert!(g.cover_data_url.is_none());
            assert!(g.hero_data_url.is_none());
            assert!(g.logo_data_url.is_none());
        }
    }

    #[test]
    fn ambiguous_disc_formats_cue_bin_iso_cso_chd() {
        let tmp = TempDir::new("discs");
        let dolphin = tmp.write(r"Emu\Dolphin.exe", b"mz");
        let duck = tmp.write(r"Emu\duckstation-qt.exe", b"mz");
        let ppsspp = tmp.write(r"Emu\PPSSPPWindows64.exe", b"mz");
        let pcsx2 = tmp.write(r"Emu\pcsx2-qt.exe", b"mz");

        // GameCube ISO identified purely by magic word at 0x1C (even in neutral folder).
        let mut gc_iso = vec![0u8; 64];
        gc_iso[0x1C..0x20].copy_from_slice(&[0xC2, 0x33, 0x9F, 0x3D]);
        tmp.write(r"Mixed\Super Mario Sunshine.iso", &gc_iso);

        // Software Linux ISO must be ignored even inside a PS2 folder.
        let linux_iso = build_fake_iso9660("LINUX", "UBUNTU 24.04");
        tmp.write(r"PS2\ubuntu-24.04.iso", &linux_iso);

        // Unidentified ISO in a neutral folder must be ignored.
        tmp.write(r"Mixed\mystery.iso", b"not an iso");

        // `.cue` replaces its `.bin` tracks.
        let ps1_bin = build_fake_iso9660("PLAYSTATION", "CRASH");
        tmp.write(r"PS1\Crash Bandicoot (Track 1).bin", &ps1_bin);
        tmp.write(r"PS1\Crash Bandicoot (Track 2).bin", b"audio");
        tmp.write(
            r"PS1\Crash Bandicoot.cue",
            b"FILE \"Crash Bandicoot (Track 1).bin\" BINARY\n  TRACK 01 MODE2/2352\nFILE \"Crash Bandicoot (Track 2).bin\" BINARY\n",
        );

        // Valid PSP `.cso` vs DirectX shader `.cso`.
        let mut psp_cso = vec![0u8; 24];
        psp_cso[0..4].copy_from_slice(b"CISO");
        psp_cso[8..16].copy_from_slice(&10_000_000u64.to_le_bytes());
        psp_cso[16..20].copy_from_slice(&2048u32.to_le_bytes());
        tmp.write(r"Mixed\LittleBigPlanet.cso", &psp_cso);
        tmp.write(r"Mixed\pixel_shader.cso", b"DXBC\x00\x00\x00\x00shader");

        // Valid CHD in PS2 folder vs invalid CHD.
        tmp.write(r"PS2\Final Fantasy X.chd", b"MComprHD\x00\x00\x00\x05");
        tmp.write(r"PS2\broken.chd", b"NOTACHD!");

        let mut emulators = BTreeMap::new();
        emulators.insert(
            "gamecube-wii".to_string(),
            dolphin.to_string_lossy().to_string(),
        );
        emulators.insert("ps1".to_string(), duck.to_string_lossy().to_string());
        emulators.insert("ps2".to_string(), pcsx2.to_string_lossy().to_string());
        emulators.insert("psp".to_string(), ppsspp.to_string_lossy().to_string());

        let settings = EmulationSettings {
            emulators,
            folders: vec![
                tmp.path.join("Mixed").to_string_lossy().to_string(),
                tmp.path.join("PS1").to_string_lossy().to_string(),
                tmp.path.join("PS2").to_string_lossy().to_string(),
            ],
            ..Default::default()
        };

        let games = scan_games(&settings);
        let summary: Vec<(&str, &str)> = games
            .iter()
            .map(|g| (g.store_id.as_str(), g.title.as_str()))
            .collect();
        assert_eq!(
            summary,
            vec![
                ("emu-gamecube-wii", "Super Mario Sunshine"),
                ("emu-ps1", "Crash Bandicoot"),
                ("emu-ps2", "Final Fantasy X"),
                ("emu-psp", "LittleBigPlanet"),
            ]
        );
    }

    #[test]
    fn find_game_folders_groups_under_useful_parents_and_demotes_modding() {
        let tmp = TempDir::new("folders");
        tmp.write(r"Jeux\3DS\GameA\a.3ds", b"rom");
        tmp.write(r"Jeux\3DS\GameB\b.3ds", b"rom");
        tmp.write(r"Jeux\Switch\Mario\Mario [0100152000022000][v0].nsp", b"rom");
        tmp.write(
            r"Jeux\Switch\Mario\Mario [0100152000022800][v65536].nsp",
            b"upd",
        );
        tmp.write(r"Jeux\Switch\Zelda\Zelda [0100F2C0115B6000][v0].nsp", b"rom");
        tmp.write(r"Jeux\DS\SD1\Mario Kart DS.nds", b"rom");
        tmp.write(r"Jeux\DS\SD2\Mario Kart DS.nds", b"rom");
        tmp.write(r"Jeux\DS\SD2\Tetris DS.nds", b"rom");
        tmp.write(r"Modding consoles\Backup R4\jeux\Mario Kart DS.nds", b"rom");
        tmp.write(r"Modding consoles\Backup R4\moonshl2\moonshl2.nds", b"sys");
        tmp.write(
            r"Modding consoles\Homebrew Switch\atmosphere\hbl.nsp",
            b"sys",
        );

        let folders = find_game_folders(&[tmp.path.clone()]);
        assert_eq!(folders.len(), 4, "got folders: {folders:?}");

        let top3: Vec<String> = folders[..3]
            .iter()
            .map(|f| {
                Path::new(&f.path)
                    .strip_prefix(&tmp.path)
                    .unwrap()
                    .to_string_lossy()
                    .to_string()
            })
            .collect();
        assert!(top3.contains(&r"Jeux\3DS".to_string()));
        assert!(top3.contains(&r"Jeux\DS".to_string()));
        assert!(top3.contains(&r"Jeux\Switch".to_string()));
        // Modding backup folder is ranked last, never first.
        assert!(folders[3].path.contains("Modding consoles"));
        assert!(!folders.iter().any(|f| f.path.contains("moonshl2")));
        assert!(!folders.iter().any(|f| f.path.contains("atmosphere")));

        let sw = folders
            .iter()
            .find(|f| f.path.ends_with(r"Jeux\Switch"))
            .unwrap();
        assert_eq!(sw.count, 2);
        assert_eq!(sw.systems, vec!["switch"]);

        let ds = folders
            .iter()
            .find(|f| f.path.ends_with(r"Jeux\DS"))
            .unwrap();
        assert_eq!(ds.count, 2);
    }

    #[test]
    fn scan_games_skips_unconfigured_or_missing_emulators_and_hashes_stably() {
        let tmp = TempDir::new("stable");
        let emu = tmp.write(r"Emu\melonDS.exe", b"mz");
        let rom = tmp.write(r"DS\Mario Kart DS.nds", b"rom");
        tmp.write(r"DS2\Mario Kart DS (EU).nds", b"rom");
        tmp.write(r"3DS\Pokemon Y.3ds", b"rom");

        let mut emulators = BTreeMap::new();
        emulators.insert("ds".to_string(), emu.to_string_lossy().to_string());
        emulators.insert("3ds".to_string(), r"Z:\does_not_exist\citra-qt.exe".to_string());

        let settings = EmulationSettings {
            emulators,
            folders: vec![
                tmp.path.join("DS").to_string_lossy().to_string(),
                tmp.path.join("DS2").to_string_lossy().to_string(),
                tmp.path.join("3DS").to_string_lossy().to_string(),
            ],
            ..Default::default()
        };

        let games = scan_games(&settings);
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].title, "Mario Kart DS");
        assert_eq!(games[0].id, stable_game_id("ds", &rom));
        // Normalized path hash is stable across case and slash differences.
        let alt_path = PathBuf::from(rom.to_string_lossy().replace('\\', "/").to_uppercase());
        assert_eq!(stable_game_id("ds", &rom), stable_game_id("ds", &alt_path));
    }

    #[test]
    fn consoles_without_a_choice_get_the_plain_copy() {
        let emu = |name: &str, path: &str, system: &str| FoundEmulator {
            name: name.to_string(),
            path: path.to_string(),
            systems: vec![system.to_string()],
        };
        let found = [
            emu("Citra", r"A:\Citra Artic Base\citra-qt.exe", "3ds"),
            emu("Citra", r"A:\Citra\citra-qt.exe", "3ds"),
            emu("Eden", r"A:\Emulateurs\Eden\eden.exe", "switch"),
            emu("Yuzu", r"A:\Yuzu\yuzu.exe", "switch"),
            emu("DeSmuME", r"A:\DeSmuME\DeSmuME.exe", "ds"),
        ];
        let mut settings = EmulationSettings::default();
        settings.emulators.insert("ds".to_string(), String::new());
        settings.choose_missing(&found);
        assert_eq!(settings.emulators["3ds"], r"A:\Citra\citra-qt.exe");
        assert_eq!(settings.emulators["switch"], r"A:\Emulateurs\Eden\eden.exe");
        assert_eq!(settings.emulators["ds"], "", "« Aucun » is a choice");
        assert_eq!(settings.emulators.len(), 3);
    }

    #[test]
    fn settings_serde_defaults_and_round_trip() {
        let empty: EmulationSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(empty, EmulationSettings::default());

        let mut s = EmulationSettings::default();
        s.emulators
            .insert("3ds".to_string(), r"A:\Emulateurs\Citra\citra-qt.exe".to_string());
        s.folders.push(r"D:\Jeux\3DS".to_string());
        let json = serde_json::to_string(&s).unwrap();
        let decoded: EmulationSettings = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, s);
    }

    #[test]
    #[ignore = "reads real drives on this PC in read-only mode"]
    fn real_pc_discovery_and_scan() {
        let drives = fixed_drives();
        println!("Fixed drives: {drives:?}");
        for d in &drives {
            assert!(
                !d.to_string_lossy().starts_with("Y:") && !d.to_string_lossy().starts_with("Z:"),
                "network drive leaked into fixed_drives: {d:?}"
            );
        }

        let t0 = std::time::Instant::now();
        let emus = find_emulators(&drives);
        println!(
            "find_emulators ({} found in {:.2}s):",
            emus.len(),
            t0.elapsed().as_secs_f64()
        );
        for e in &emus {
            println!("  {} | {:?} | {}", e.name, e.systems, e.path);
        }

        let t1 = std::time::Instant::now();
        let folders = find_game_folders(&drives);
        println!(
            "find_game_folders ({} found in {:.2}s):",
            folders.len(),
            t1.elapsed().as_secs_f64()
        );
        for f in &folders {
            println!("  {} | count={} | {:?}", f.path, f.count, f.systems);
        }

        // Configure detected emulators and the main D:\Jeux folders for a real scan check.
        let mut chosen = BTreeMap::new();
        for (sys, preferred_name) in [
            ("3ds", "Citra"),
            ("switch", "Eden"),
            ("ds", "DeSmuME"),
            ("gamecube-wii", "Dolphin"),
        ] {
            if let Some(e) = emus
                .iter()
                .find(|e| e.name == preferred_name && e.systems.iter().any(|s| s == sys))
            {
                chosen.insert(sys.to_string(), e.path.clone());
            }
        }

        let scan_folders: Vec<String> = [r"D:\Jeux\3DS", r"D:\Jeux\DS", r"D:\Jeux\Switch"]
            .into_iter()
            .filter(|p| Path::new(p).is_dir())
            .map(|p| p.to_string())
            .collect();

        let t2 = std::time::Instant::now();
        let games = scan_games(&EmulationSettings {
            emulators: chosen,
            folders: scan_folders,
            ..Default::default()
        });
        println!(
            "scan_games ({} total in {:.2}s):",
            games.len(),
            t2.elapsed().as_secs_f64()
        );
        let mut by_store: BTreeMap<String, usize> = BTreeMap::new();
        for g in &games {
            *by_store.entry(g.store_id.clone()).or_default() += 1;
            println!("  [{}] {} | {} | {:?}", g.store_id, g.title, g.id, g.launch_target);
        }
        println!("Counts per console: {by_store:?}");
    }

    #[test]
    fn fulldex_roms_launch_with_sibling_fulldex_even_when_ds_emulator_is_desmume() {
        let tmp = TempDir::new("fulldex_launch");
        let desmume = tmp.write(r"Emulateurs\DeSmuME\DeSmuME_0.9.13_x64.exe", b"mz");
        let fulldex = tmp.write(
            r"Emulateurs\Pokémon-Widescreen\pokemon-ds-wide\Pokemon Fulldex.exe",
            b"mz",
        );
        let fulldex_rom = tmp.write(
            r"Emulateurs\Pokémon-Widescreen\pokemon-ds-wide\roms\Pokemon - Version Blanche 2 (France).nds",
            b"rom",
        );
        // Duplicate of the same Pokémon ROM in a generic DS folder + a non-Pokémon DS game.
        tmp.write(r"DS\Pokemon - Version Blanche 2 (France).nds", b"rom");
        let mario_rom = tmp.write(r"DS\Mario Kart DS.nds", b"rom");

        let mut emulators = BTreeMap::new();
        emulators.insert("ds".to_string(), desmume.to_string_lossy().to_string());

        let settings = EmulationSettings {
            emulators,
            folders: vec![
                tmp.path.join("DS").to_string_lossy().to_string(),
                tmp.path
                    .join(r"Emulateurs\Pokémon-Widescreen\pokemon-ds-wide")
                    .to_string_lossy()
                    .to_string(),
            ],
            per_game: BTreeMap::new(),
        };

        let games = scan_games(&settings);
        assert_eq!(games.len(), 2);

        let pokemon = games
            .iter()
            .find(|g| g.title.contains("Blanche 2"))
            .expect("Pokemon game found");
        assert_eq!(
            pokemon.launch_target,
            LaunchTarget::Executable {
                path: fulldex.to_string_lossy().to_string(),
                args: vec![
                    "--rom".to_string(),
                    fulldex_rom.to_string_lossy().to_string(),
                ],
                working_dir: Some(fulldex.parent().unwrap().to_string_lossy().to_string()),
            }
        );

        let mario = games
            .iter()
            .find(|g| g.title == "Mario Kart DS")
            .expect("Mario Kart DS found");
        assert_eq!(
            mario.launch_target,
            LaunchTarget::Executable {
                path: desmume.to_string_lossy().to_string(),
                args: vec![
                    "--windowed-fullscreen".to_string(),
                    mario_rom.to_string_lossy().to_string(),
                ],
                working_dir: Some(desmume.parent().unwrap().to_string_lossy().to_string()),
            }
        );

        // Explicit per_game override still takes precedence over sibling FullDex.
        let mut overridden = settings.clone();
        overridden
            .per_game
            .insert(pokemon.id.clone(), desmume.to_string_lossy().to_string());
        let games_overridden = scan_games(&overridden);
        let pokemon_overridden = games_overridden
            .iter()
            .find(|g| g.id == pokemon.id)
            .expect("overridden Pokemon game found");
        assert!(matches!(
            &pokemon_overridden.launch_target,
            LaunchTarget::Executable { path, .. } if path == &desmume.to_string_lossy()
        ));

        // FullDex ROMs still work even if no global DS emulator is configured.
        let no_global_ds = EmulationSettings {
            emulators: BTreeMap::new(),
            folders: vec![tmp
                .path
                .join(r"Emulateurs\Pokémon-Widescreen\pokemon-ds-wide")
                .to_string_lossy()
                .to_string()],
            per_game: BTreeMap::new(),
        };
        let games_no_ds = scan_games(&no_global_ds);
        assert_eq!(games_no_ds.len(), 1);
        assert!(matches!(
            &games_no_ds[0].launch_target,
            LaunchTarget::Executable { path, args, .. }
                if path == &fulldex.to_string_lossy()
                    && args == &vec!["--rom".to_string(), fulldex_rom.to_string_lossy().to_string()]
        ));
    }
}
