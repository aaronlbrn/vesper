use crate::stores::{DetectedGame, LaunchTarget};
use crate::switcher::normalize_windows_path;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

mod emulators;
mod files;
mod skipped;
mod titles;

pub use emulators::*;
use files::*;
use skipped::*;
use titles::*;

/// Supported emulated systems: (stable system id, French display name).
const SYSTEMS: &[(&str, &str)] = &[
    ("ds", "Nintendo DS"),
    ("3ds", "Nintendo 3DS"),
    ("switch", "Nintendo Switch"),
    ("gamecube-wii", fr!("GameCube et Wii")),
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

pub fn system_display_name(system_id: &str) -> Option<&'static str> {
    SYSTEMS
        .iter()
        .find(|(id, _)| *id == system_id)
        .map(|(_, name)| crate::lang::text(name))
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

pub(crate) fn fnv1a_64(bytes: &[u8]) -> u64 {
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
                cover_missing: false,
                hero_data_url: None,
                square_data_url: None,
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
        "users" | "program files" | "program files (x86)"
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
mod tests;
