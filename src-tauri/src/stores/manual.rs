use crate::covers::humanize_compact_title;
use crate::settings::ManualGameEntry;
use crate::stores::{DetectedGame, LaunchTarget, StoreConnector, MAX_COVER_BYTES};
use crate::switcher::{normalize_windows_path, process_path_matches_folder, WatchTarget};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const MAX_SCAN_DEPTH: usize = 4;
pub const MAX_SCAN_ENTRIES: usize = 8_000;

#[derive(Debug, Clone, Deserialize)]
pub struct ManualGameInput {
    pub title: String,
    pub exe_path: String,
    #[serde(default)]
    pub arguments: Option<String>,
    #[serde(default)]
    pub working_dir: Option<String>,
    #[serde(default)]
    pub cover_path: Option<String>,
    #[serde(default)]
    pub install_dir: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PickedGameFile {
    pub path: String,
    pub suggested_title: String,
    pub suggested_arguments: Option<String>,
    pub suggested_working_dir: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FolderCandidate {
    pub exe_path: String,
    pub title: String,
    pub install_dir: Option<String>,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct FolderScanResult {
    pub folder: String,
    pub candidates: Vec<FolderCandidate>,
    pub truncated: bool,
}

/// New games found in all the watched folders together.
#[derive(Debug, Clone, Default, Serialize)]
pub struct WatchedCandidates {
    pub count: usize,
    pub candidates: Vec<FolderCandidate>,
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedShortcut {
    pub target_path: String,
    pub arguments: Option<String>,
    pub working_dir: Option<String>,
}

pub struct ManualConnector {
    entries: Vec<ManualGameEntry>,
}

impl ManualConnector {
    pub fn new(entries: Vec<ManualGameEntry>) -> Self {
        Self { entries }
    }
}

impl StoreConnector for ManualConnector {
    fn id(&self) -> &'static str {
        "manual"
    }

    fn name(&self) -> &'static str {
        crate::lang::text(fr!("Ajoutés"))
    }

    fn scan(&self) -> Vec<DetectedGame> {
        self.entries
            .iter()
            .map(manual_entry_to_detected_game)
            .collect()
    }
}

pub fn manual_entry_to_detected_game(entry: &ManualGameEntry) -> DetectedGame {
    let default_dir = entry
        .install_dir
        .clone()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            Path::new(&entry.exe_path)
                .parent()
                .map(|p| p.to_string_lossy().to_string())
        })
        .unwrap_or_default();

    let args = entry
        .arguments
        .as_deref()
        .map(parse_command_args)
        .unwrap_or_default();

    DetectedGame {
        id: entry.id.clone(),
        store_id: "manual".to_string(),
        store_name: tr!("Ajoutés"),
        title: entry.title.clone(),
        install_dir: default_dir,
        launch_target: LaunchTarget::Executable {
            path: entry.exe_path.clone(),
            args,
            working_dir: entry
                .working_dir
                .clone()
                .filter(|s| !s.trim().is_empty()),
        },
        cover_path: entry.cover_path.clone().filter(|s| !s.trim().is_empty()),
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

/// Generates a stable unique `"manual:<slug>"` identifier that does not collide with existing IDs.
pub fn generate_manual_game_id(title: &str, existing_ids: &[String]) -> String {
    let mut slug: String = title
        .chars()
        .filter_map(|c| {
            if c.is_ascii_alphanumeric() {
                Some(c.to_ascii_lowercase())
            } else if c.is_whitespace() || c == '-' || c == '_' {
                Some('-')
            } else {
                None
            }
        })
        .collect();
    while slug.contains("--") {
        slug = slug.replace("--", "-");
    }
    let slug = slug.trim_matches('-').to_string();
    let base_slug = if slug.is_empty() {
        "jeu".to_string()
    } else {
        slug.chars().take(36).collect()
    };

    let existing: HashSet<&str> = existing_ids.iter().map(|s| s.as_str()).collect();
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let first = format!("manual:{base_slug}-{ts:x}");
    if !existing.contains(first.as_str()) {
        return first;
    }

    for n in 2u32..10_000 {
        let candidate = format!("manual:{base_slug}-{ts:x}-{n}");
        if !existing.contains(candidate.as_str()) {
            return candidate;
        }
    }
    format!("manual:{base_slug}-{ts:x}-extra")
}

/// Parses a Windows command-line argument string using `CommandLineToArgvW` quoting rules:
/// double quotes preserve spaces, backslashes are literal unless escaping a quote,
/// and apostrophes inside Windows paths are preserved untouched.
pub fn parse_command_args(input: &str) -> Vec<String> {
    let mut args = Vec::new();
    let chars: Vec<char> = input.chars().collect();
    let len = chars.len();
    let mut i = 0;

    while i < len {
        while i < len && chars[i].is_whitespace() {
            i += 1;
        }
        if i >= len {
            break;
        }

        let mut current = String::new();
        let mut in_quotes = false;

        while i < len {
            let ch = chars[i];
            if ch == '\\' {
                let mut slashes = 0;
                while i < len && chars[i] == '\\' {
                    slashes += 1;
                    i += 1;
                }
                if i < len && chars[i] == '"' {
                    for _ in 0..(slashes / 2) {
                        current.push('\\');
                    }
                    if slashes % 2 == 1 {
                        current.push('"');
                        i += 1;
                    }
                } else {
                    for _ in 0..slashes {
                        current.push('\\');
                    }
                }
            } else if ch == '"' {
                if in_quotes && i + 1 < len && chars[i + 1] == '"' {
                    current.push('"');
                    i += 2;
                } else {
                    in_quotes = !in_quotes;
                    i += 1;
                }
            } else if ch.is_whitespace() && !in_quotes {
                break;
            } else {
                current.push(ch);
                i += 1;
            }
        }

        args.push(current);
    }

    args
}

/// Formats parsed arguments back into a Windows command-line parameter string (for ShellExecuteW).
pub fn format_windows_command_line(args: &[String]) -> String {
    args.iter()
        .map(|arg| {
            let needs_quotes =
                arg.is_empty() || arg.chars().any(|c| c.is_whitespace() || c == '"');
            if !needs_quotes {
                return arg.clone();
            }
            let mut out = String::from("\"");
            let mut backslashes = 0usize;
            for ch in arg.chars() {
                if ch == '\\' {
                    backslashes += 1;
                } else if ch == '"' {
                    for _ in 0..(backslashes * 2 + 1) {
                        out.push('\\');
                    }
                    out.push('"');
                    backslashes = 0;
                } else {
                    for _ in 0..backslashes {
                        out.push('\\');
                    }
                    backslashes = 0;
                    out.push(ch);
                }
            }
            for _ in 0..(backslashes * 2) {
                out.push('\\');
            }
            out.push('"');
            out
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn is_exe_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("exe"))
        .unwrap_or(false)
}

pub fn is_lnk_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("lnk"))
        .unwrap_or(false)
}

pub fn is_allowed_cover_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| {
            matches!(
                e.to_ascii_lowercase().as_str(),
                "png" | "jpg" | "jpeg" | "webp" | "bmp"
            )
        })
        .unwrap_or(false)
}

/// Resolves a Windows `.lnk` shortcut using `IShellLinkW`.
#[cfg(windows)]
pub fn resolve_lnk_shortcut(path: &Path) -> Result<ResolvedShortcut, String> {
    use windows::core::{Interface, PCWSTR};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED, STGM_READ,
    };
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};

    if !path.is_file() {
        return Err(tr!(
            "Fichier introuvable : {path}. Le jeu a peut-être été déplacé ou supprimé.",
            path = path.display()
        ));
    }

    let wide_path: Vec<u16> = path
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();

    unsafe {
        let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let should_uninit = hr.is_ok();

        let result = (|| -> Result<ResolvedShortcut, String> {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
                .map_err(|_| crate::lang::technical("Impossible d'initialiser le lecteur de raccourcis Windows."))?;
            let persist: IPersistFile = link
                .cast()
                .map_err(|_| tr!("Impossible de lire le raccourci : {path}", path = path.display()))?;
            persist
                .Load(PCWSTR(wide_path.as_ptr()), STGM_READ)
                .map_err(|_| tr!("Impossible de lire le raccourci : {path}", path = path.display()))?;

            let mut target_buf = vec![0u16; 1024];
            link.GetPath(&mut target_buf, std::ptr::null_mut(), 0)
                .map_err(|_| tr!("Impossible de lire le raccourci : {path}", path = path.display()))?;
            let target_end = target_buf
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(target_buf.len());
            let target_path = String::from_utf16_lossy(&target_buf[..target_end])
                .trim()
                .to_string();

            if target_path.is_empty() {
                return Err(tr!(
                    "Le raccourci ne pointe pas vers un exécutable (.exe) : {path}.",
                    path = path.display()
                ));
            }

            let mut args_buf = vec![0u16; 2048];
            let arguments = if link.GetArguments(&mut args_buf).is_ok() {
                let end = args_buf
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(args_buf.len());
                let s = String::from_utf16_lossy(&args_buf[..end]).trim().to_string();
                if s.is_empty() { None } else { Some(s) }
            } else {
                None
            };

            let mut wd_buf = vec![0u16; 1024];
            let working_dir = if link.GetWorkingDirectory(&mut wd_buf).is_ok() {
                let end = wd_buf.iter().position(|&c| c == 0).unwrap_or(wd_buf.len());
                let s = String::from_utf16_lossy(&wd_buf[..end]).trim().to_string();
                if s.is_empty() { None } else { Some(s) }
            } else {
                None
            };

            Ok(ResolvedShortcut {
                target_path,
                arguments,
                working_dir,
            })
        })();

        if should_uninit {
            CoUninitialize();
        }
        result
    }
}

#[cfg(not(windows))]
pub fn resolve_lnk_shortcut(path: &Path) -> Result<ResolvedShortcut, String> {
    Err(crate::lang::technical(format!("raccourci {} hors de Windows", path.display())))
}

/// Validates user-supplied manual game fields on the Rust side (never trusting JS paths).
pub fn validate_manual_game_input(input: &ManualGameInput) -> Result<ManualGameInput, String> {
    let title = input.title.trim().to_string();
    if title.is_empty() {
        return Err(tr!("Veuillez indiquer un nom pour le jeu."));
    }

    let exe_str = input.exe_path.trim().to_string();
    if exe_str.is_empty() {
        return Err(tr!("Veuillez choisir un fichier exécutable (.exe) ou un raccourci (.lnk)."));
    }

    let exe_path = Path::new(&exe_str);
    if !exe_path.is_file() {
        return Err(tr!("Fichier introuvable : {path}. Le jeu a peut-être été déplacé ou supprimé.", path = exe_str));
    }

    if !is_exe_path(exe_path) && !is_lnk_path(exe_path) {
        return Err(
            tr!("Format non pris en charge : choisissez un fichier .exe ou un raccourci .lnk."),
        );
    }

    if is_lnk_path(exe_path) {
        let resolved = resolve_lnk_shortcut(exe_path)?;
        let target = Path::new(&resolved.target_path);
        if !target.is_file() {
            return Err(tr!(
                "La cible du raccourci est introuvable : {path}. Le jeu a peut-être été déplacé ou supprimé.",
                path = resolved.target_path
            ));
        }
        if !is_exe_path(target) {
            return Err(tr!(
                "Le raccourci ne pointe pas vers un exécutable (.exe) : {path}.",
                path = resolved.target_path
            ));
        }
    }

    let arguments = input
        .arguments
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());

    let working_dir = match input.working_dir.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(dir) => {
            if !Path::new(dir).is_dir() {
                return Err(tr!("Dossier introuvable : {path}.", path = dir));
            }
            Some(dir.to_string())
        }
        None => None,
    };

    let install_dir = match input.install_dir.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(dir) => {
            if !Path::new(dir).is_dir() {
                return Err(tr!("Dossier introuvable : {path}.", path = dir));
            }
            Some(dir.to_string())
        }
        None => None,
    };

    let cover_path = match input.cover_path.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(cp) => {
            let p = Path::new(cp);
            let meta = fs::metadata(p)
                .map_err(|_| tr!("Fichier image introuvable."))?;
            if !meta.is_file() {
                return Err(tr!("Fichier image introuvable."));
            }
            if !is_allowed_cover_extension(p) {
                return Err(
                    tr!("Format d’image non pris en charge (PNG, JPG, WebP ou BMP)."),
                );
            }
            if meta.len() == 0 || meta.len() > MAX_COVER_BYTES {
                return Err(tr!("L’image de jaquette est vide ou dépasse 4 Mo."));
            }
            Some(cp.to_string())
        }
        None => None,
    };

    Ok(ManualGameInput {
        title,
        exe_path: exe_str,
        arguments,
        working_dir,
        cover_path,
        install_dir,
    })
}

pub fn validate_watched_folder(folder: &str) -> Result<String, String> {
    let trimmed = folder.trim();
    if trimmed.is_empty() {
        return Err(tr!("Veuillez choisir un dossier valide."));
    }
    let path = Path::new(trimmed);
    if !path.is_dir() {
        return Err(tr!("Dossier introuvable : {path}.", path = trimmed));
    }
    Ok(trimmed.to_string())
}

/// Checks whether a directory is a drive root or shared folder (Desktop, Downloads, Documents,
/// Program Files, watched folder roots, etc.) where watching the whole folder would track unrelated processes.
pub fn is_shared_or_root_folder(
    dir: &Path,
    user_profile: Option<&Path>,
    watched_folders: &[String],
) -> bool {
    let norm = normalize_windows_path(&dir.to_string_lossy());
    if norm.is_empty() {
        return true;
    }

    // Drive roots like "c:\" or "d:"
    if norm.len() <= 3 && norm.as_bytes().get(1) == Some(&b':') {
        return true;
    }

    // Check against configured watched folder roots
    for wf in watched_folders {
        if normalize_windows_path(wf) == norm {
            return true;
        }
    }

    // Check against standard Windows user shared folders
    if let Some(profile) = user_profile {
        let p_norm = normalize_windows_path(&profile.to_string_lossy());
        let shared_under_profile = [
            "",
            r"\desktop",
            r"\bureau",
            r"\downloads",
            r"\téléchargements",
            r"\telechargements",
            r"\documents",
            r"\onedrive",
            r"\onedrive\desktop",
            r"\onedrive\bureau",
            r"\onedrive\documents",
            r"\appdata",
            r"\appdata\local",
            r"\appdata\roaming",
            r"\appdata\local\temp",
        ];
        for suffix in shared_under_profile {
            if norm == format!("{p_norm}{suffix}") {
                return true;
            }
        }
    }

    // System-wide shared paths and top-level shared folders directly under a drive root
    let without_drive = if norm.len() >= 3 && norm.as_bytes()[1] == b':' && norm.as_bytes()[2] == b'\\' {
        &norm[3..]
    } else {
        norm.as_str()
    };

    const SYSTEM_SHARED: &[&str] = &[
        "windows",
        r"windows\system32",
        r"windows\syswow64",
        "program files",
        "program files (x86)",
        "programdata",
        "users",
        r"users\public",
        r"users\public\desktop",
        r"users\public\downloads",
        r"users\public\documents",
        "temp",
        "tmp",
        "desktop",
        "bureau",
        "downloads",
        "téléchargements",
        "telechargements",
        "documents",
        "games",
        "jeux",
        "apps",
        "programs",
    ];

    if SYSTEM_SHARED.contains(&without_drive) {
        return true;
    }

    // Any "Users\<name>\Desktop|Downloads|Documents" even if USERPROFILE differs
    let parts: Vec<&str> = without_drive.split('\\').collect();
    if parts.len() == 3
        && parts[0] == "users"
        && matches!(
            parts[2],
            "desktop" | "bureau" | "downloads" | "téléchargements" | "telechargements" | "documents"
        )
    {
        return true;
    }
    parts.len() == 4
        && parts[0] == "users"
        && parts[2] == "onedrive"
        && matches!(parts[3], "desktop" | "bureau" | "documents")
}

/// Chooses whether the watchdog should track the game's folder or only the specific executable.
pub fn choose_watch_target_with_profile(
    resolved_exe_path: &str,
    explicit_install_dir: Option<&str>,
    user_profile: Option<&Path>,
    watched_folders: &[String],
) -> WatchTarget {
    if let Some(dir) = explicit_install_dir.map(str::trim).filter(|s| !s.is_empty()) {
        if !is_shared_or_root_folder(Path::new(dir), user_profile, watched_folders) {
            return WatchTarget::Folder(dir.to_string());
        }
    }

    if let Some(parent) = Path::new(resolved_exe_path).parent() {
        let parent_str = parent.to_string_lossy();
        if !parent_str.is_empty()
            && !is_shared_or_root_folder(parent, user_profile, watched_folders)
        {
            return WatchTarget::Folder(parent_str.to_string());
        }
    }

    WatchTarget::ExactExe(resolved_exe_path.to_string())
}

pub fn choose_watch_target(
    resolved_exe_path: &str,
    explicit_install_dir: Option<&str>,
    watched_folders: &[String],
) -> WatchTarget {
    let profile = env::var("USERPROFILE").ok().map(PathBuf::from);
    choose_watch_target_with_profile(
        resolved_exe_path,
        explicit_install_dir,
        profile.as_deref(),
        watched_folders,
    )
}

/// Builds a user-friendly title suggestion from an `.exe`, `.lnk`, or folder path.
pub fn suggest_title_from_path(path: &Path) -> String {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .trim();

    let cleaned = clean_executable_stem(stem);
    let low = cleaned.to_ascii_lowercase();

    let is_generic_exe_name = is_exe_path(path)
        && matches!(
            low.as_str(),
            "" | "game"
                | "play"
                | "start"
                | "main"
                | "client"
                | "app"
                | "shipping"
                | "win64"
                | "win32"
                | "x64"
                | "x86"
                | "launcher"
                | "run"
        );

    if is_generic_exe_name {
        if let Some(folder_name) = find_meaningful_game_folder_name(path) {
            return clean_folder_title(&folder_name);
        }
    }

    if cleaned.is_empty() {
        if let Some(folder_name) = find_meaningful_game_folder_name(path) {
            return clean_folder_title(&folder_name);
        }
        return tr!("Nouveau jeu");
    }

    humanize_compact_title(&cleaned)
}

fn find_meaningful_game_folder_name(exe_path: &Path) -> Option<String> {
    let profile = env::var("USERPROFILE").ok().map(PathBuf::from);
    let mut cur = exe_path.parent();
    while let Some(dir) = cur {
        if is_shared_or_root_folder(dir, profile.as_deref(), &[]) {
            break;
        }
        if let Some(name) = dir.file_name().and_then(|n| n.to_str()) {
            let low = name.to_ascii_lowercase();
            if !matches!(
                low.as_str(),
                "bin" | "binaries" | "win64" | "win32" | "x64" | "x86" | "release" | "retail" | "game"
            ) {
                return Some(name.to_string());
            }
        }
        cur = dir.parent();
    }
    None
}

fn clean_executable_stem(stem: &str) -> String {
    let mut s = stem.trim().to_string();
    for suffix in [
        "-Win64-Shipping",
        "_Win64_Shipping",
        "-Win32-Shipping",
        "-Shipping",
        "_x64",
        "-x64",
        "_64",
        "Win64",
    ] {
        let Some(cut) = s.len().checked_sub(suffix.len()).filter(|&c| c > 0) else {
            continue;
        };
        // `get` is None when the cut falls inside an accented letter.
        if s.get(cut..).is_some_and(|end| end.eq_ignore_ascii_case(suffix)) {
            s.truncate(cut);
            break;
        }
    }
    let replaced = s.replace(['_', '.'], " ");
    let collapsed: Vec<&str> = replaced.split_whitespace().collect();
    collapsed.join(" ")
}

fn clean_folder_title(name: &str) -> String {
    let replaced = name.replace('_', " ");
    let collapsed: Vec<&str> = replaced.split_whitespace().collect();
    humanize_compact_title(&collapsed.join(" "))
}

pub fn is_ignored_directory_name(name: &str) -> bool {
    let low = name.trim().to_ascii_lowercase();
    if low.is_empty() || low.starts_with('.') || low.starts_with('$') {
        return true;
    }
    matches!(
        low.as_str(),
        "node_modules"
            | "system volume information"
            | "windows"
            | "redist"
            | "_commonredist"
            | "commonredist"
            | "directx"
            | "vcredist"
            | "support"
            | "prerequisites"
            | "prereq"
            | "easyanticheat"
            | "battleye"
            | "crashreport"
            | "crashreporter"
            | "crashhandler"
            | "installers"
            | "installer"
            | "setup"
            | "dotnet"
            | "physx"
            | "mono"
            | "jre"
            | "jdk"
            | "python"
            | "sdk"
            | "tools"
            | "docs"
            | "doc"
            | "manual"
            | "soundtrack"
            | "ost"
            | "artbook"
            | "bonus"
            | "modtools"
            | "editor"
            | "__pycache__"
            | "temp"
            | "cache"
            | "logs"
    )
}

/// Filters out obvious non-game executables (uninstallers, installers, redists, crash handlers,
/// anti-cheat services, browser/launcher helpers, etc.).
pub fn is_obvious_non_game_exe(file_name: &str) -> bool {
    let stem = Path::new(file_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(file_name)
        .trim()
        .to_ascii_lowercase();

    if stem.is_empty() {
        return true;
    }

    const EXACT_BLOCKLIST: &[&str] = &[
        "setup",
        "install",
        "installer",
        "uninstall",
        "dxsetup",
        "vcredist",
        "oalinst",
        "updater",
        "update",
        "patcher",
        "repair",
        "config",
        "settings",
        "benchmark",
        "readme",
        "register",
        "activation",
        "7z",
        "7za",
        "rar",
        "unrar",
        "unzip",
        "curl",
        "wget",
        "ffmpeg",
        "ffprobe",
        "python",
        "pythonw",
        "node",
        "java",
        "javaw",
        "cmd",
        "powershell",
        "msiexec",
        "regsvr32",
        "rundll32",
        "conhost",
        "wscript",
        "cscript",
        "taskkill",
        "vc_redist",
        "dotnet",
        "physx",
        "helper",
        "watchdog",
    ];
    if EXACT_BLOCKLIST.contains(&stem.as_str()) {
        return true;
    }

    const PREFIX_BLOCKLIST: &[&str] = &[
        "unins",
        "uninstall",
        "vcredist",
        "vc_redist",
        "dxsetup",
        "ndp4",
        "dotnet",
        "ue4prereq",
        "ueprereq",
        "easyanticheat",
        "eac_",
        "battleye",
        "beclient",
        "beservice",
        "pbsvc",
        "pbsetup",
        "unitycrashhandler",
        "crashhandler",
        "crashreport",
        "crashpad",
        "crashsender",
        "bugsplat",
        "bsndrpt",
    ];
    if PREFIX_BLOCKLIST.iter().any(|p| stem.starts_with(p)) {
        return true;
    }

    const SUBSTRING_BLOCKLIST: &[&str] = &[
        "unins",
        "uninstall",
        "installer",
        "websetup",
        "dxsetup",
        "vcredist",
        "vc_redist",
        "redist",
        "prereq",
        "crashhandler",
        "crashreport",
        "crashpad",
        "crashsender",
        "bugsplat",
        "unitycrashhandler",
        "cefsubprocess",
        "webhelper",
        "browserhelper",
        "launcherhelper",
        "zfgamebrowser",
        "overlay",
        "updater",
        "patcher",
        "telemetry",
        "diagnostic",
        "configtool",
        "bootstrapper",
        "cleanup",
        "remover",
        "steamcmd",
        "steamservice",
        "epicwebhelper",
        "eosoverlay",
        "galaxycommunication",
        "socialclub",
        "rockstarservice",
        "easyanticheat",
        "battleye",
    ];
    if SUBSTRING_BLOCKLIST.iter().any(|sub| stem.contains(sub)) {
        return true;
    }

    // Standalone "*setup" or "setup_*"
    if stem.ends_with("setup") || stem.starts_with("setup_") || stem.starts_with("setup-") {
        return true;
    }

    false
}

fn normalize_alnum_ascii(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

/// Scores candidate executables inside the same game folder to pick the single main game binary.
pub fn score_candidate_exe(exe_path: &Path, game_folder: &Path, size_bytes: u64) -> i64 {
    let mut score: i64 = 0;

    let stem = exe_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let folder_name = game_folder
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    // Depth inside game_folder (1 = directly in game folder)
    let rel_depth = exe_path
        .strip_prefix(game_folder)
        .map(|rel| rel.components().count())
        .unwrap_or(4);

    if rel_depth == 1 {
        score += 35;
    } else if rel_depth == 2 {
        score += 18;
    } else if rel_depth == 3 {
        score += 8;
    }

    // Unreal Engine standard shipping binary bonus
    if stem.ends_with("-win64-shipping") || stem.ends_with("_win64_shipping") {
        score += 45;
    } else if stem.contains("shipping") {
        score += 20;
    }

    // Name similarity with the game folder
    let norm_stem = normalize_alnum_ascii(&clean_executable_stem(&stem));
    let norm_folder = normalize_alnum_ascii(&folder_name);
    if !norm_stem.is_empty() && !norm_folder.is_empty() {
        if norm_stem == norm_folder {
            score += 50;
        } else if norm_folder.contains(&norm_stem) || norm_stem.contains(&norm_folder) {
            score += 30;
        }
    }

    // Larger binaries are far more likely to be the game engine than tiny stubs
    if size_bytes >= 20 * 1024 * 1024 {
        score += 28;
    } else if size_bytes >= 5 * 1024 * 1024 {
        score += 20;
    } else if size_bytes >= 1024 * 1024 {
        score += 12;
    } else if size_bytes >= 256 * 1024 {
        score += 5;
    }

    // Penalize secondary utilities that were not outright blocked
    for penalty_word in [
        "launcher",
        "server",
        "dedicated",
        "editor",
        "mod",
        "tool",
        "config",
        "settings",
        "benchmark",
        "daemon",
        "service",
        "agent",
        "helper",
    ] {
        if stem.contains(penalty_word) {
            score -= 35;
        }
    }

    // Prefer 64-bit over 32-bit when both exist
    if stem.contains("win64") || stem.contains("x64") || stem.ends_with("64") {
        score += 8;
    } else if stem.contains("win32") || stem.contains("x86") || stem.ends_with("32") {
        score -= 6;
    }

    score
}

/// The programs of the folder of one game, the most likely to be the game first.
pub fn main_exes_in(folder: &Path) -> Vec<PathBuf> {
    let profile = env::var("USERPROFILE").ok().map(PathBuf::from);
    if is_shared_or_root_folder(folder, profile.as_deref(), &[]) {
        return Vec::new();
    }
    let mut found: Vec<(i64, u64, PathBuf)> = Vec::new();
    let mut visited = 0;
    let mut stack = vec![(folder.to_path_buf(), 0)];
    'folders: while let Some((dir, depth)) = stack.pop() {
        for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
            visited += 1;
            if visited > MAX_SCAN_ENTRIES {
                break 'folders;
            }
            let (path, name) = (entry.path(), entry.file_name().to_string_lossy().into_owned());
            // A link is neither a folder nor a file here: it could go round in circles
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_dir() && depth < MAX_SCAN_DEPTH && !is_ignored_directory_name(&name) {
                stack.push((path, depth + 1));
            } else if kind.is_file() && is_exe_path(&path) && !is_obvious_non_game_exe(&name) {
                let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                found.push((score_candidate_exe(&path, folder, size), size, path));
            }
        }
    }
    found.sort_by(|a, b| b.cmp(a));
    found.into_iter().map(|(_, _, path)| path).collect()
}

/// Scans a watched folder with bounded depth and entry count, returning candidate games
/// that are not already present in `known_games`. Never mutates persisted state.
pub fn scan_folder_for_candidates(
    root: &Path,
    known_games: &[DetectedGame],
    watched_folders: &[String],
) -> Result<FolderScanResult, String> {
    if !root.is_dir() {
        return Err(tr!("Dossier introuvable : {path}.", path = root.display()));
    }

    let profile = env::var("USERPROFILE").ok().map(PathBuf::from);
    let mut known_exes: HashSet<String> = HashSet::new();
    let mut known_install_dirs: Vec<String> = Vec::new();

    for game in known_games {
        if let LaunchTarget::Executable { ref path, .. } = game.launch_target {
            known_exes.insert(normalize_windows_path(path));
            let p = Path::new(path);
            if is_lnk_path(p) {
                if let Ok(resolved) = resolve_lnk_shortcut(p) {
                    known_exes.insert(normalize_windows_path(&resolved.target_path));
                }
            }
        }
        if !game.install_dir.trim().is_empty()
            && !is_shared_or_root_folder(
                Path::new(&game.install_dir),
                profile.as_deref(),
                watched_folders,
            )
        {
            known_install_dirs.push(game.install_dir.clone());
        }
    }

    let is_already_known = |exe_or_lnk: &Path| -> bool {
        let norm = normalize_windows_path(&exe_or_lnk.to_string_lossy());
        if known_exes.contains(&norm) {
            return true;
        }
        if is_lnk_path(exe_or_lnk) {
            if let Ok(resolved) = resolve_lnk_shortcut(exe_or_lnk) {
                let target_norm = normalize_windows_path(&resolved.target_path);
                if known_exes.contains(&target_norm) {
                    return true;
                }
                if known_install_dirs
                    .iter()
                    .any(|dir| process_path_matches_folder(&resolved.target_path, dir))
                {
                    return true;
                }
            }
        }
        known_install_dirs
            .iter()
            .any(|dir| process_path_matches_folder(&exe_or_lnk.to_string_lossy(), dir))
    };

    let mut direct_candidates: Vec<FolderCandidate> = Vec::new();
    let mut grouped_exes: HashMap<PathBuf, Vec<(PathBuf, u64)>> = HashMap::new();
    let mut visited: usize = 0;
    let mut truncated = false;

    // Iterative bounded DFS: (directory_path, depth, optional top-level game_folder under root)
    let mut stack: Vec<(PathBuf, usize, Option<PathBuf>)> = vec![(root.to_path_buf(), 0, None)];

    while let Some((dir, depth, top_game_folder)) = stack.pop() {
        if visited >= MAX_SCAN_ENTRIES {
            truncated = true;
            break;
        }

        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };

        for entry in entries.flatten() {
            visited += 1;
            if visited >= MAX_SCAN_ENTRIES {
                truncated = true;
                break;
            }

            let path = entry.path();
            let Ok(ft) = entry.file_type() else {
                continue;
            };

            // Avoid symlink loops
            if ft.is_symlink() {
                continue;
            }

            if ft.is_dir() {
                if depth < MAX_SCAN_DEPTH {
                    let name = entry.file_name().to_string_lossy().to_string();
                    if is_ignored_directory_name(&name) {
                        continue;
                    }
                    let next_top = top_game_folder.clone().or_else(|| Some(path.clone()));
                    stack.push((path, depth + 1, next_top));
                }
            } else if ft.is_file() {
                let file_name = entry.file_name().to_string_lossy().to_string();
                let is_exe = is_exe_path(&path);
                let is_lnk = depth == 0 && is_lnk_path(&path);

                if !is_exe && !is_lnk {
                    continue;
                }
                if is_exe && is_obvious_non_game_exe(&file_name) {
                    continue;
                }

                let size_bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);

                if let Some(ref game_folder) = top_game_folder {
                    grouped_exes
                        .entry(game_folder.clone())
                        .or_default()
                        .push((path, size_bytes));
                } else {
                    // Direct .exe or .lnk inside the watched root
                    if is_lnk {
                        if let Ok(resolved) = resolve_lnk_shortcut(&path) {
                            let target = Path::new(&resolved.target_path);
                            if !target.is_file() || !is_exe_path(target) {
                                continue;
                            }
                            if let Some(tname) = target.file_name().and_then(|n| n.to_str()) {
                                if is_obvious_non_game_exe(tname) {
                                    continue;
                                }
                            }
                        } else {
                            continue;
                        }
                    }

                    if !is_already_known(&path) {
                        direct_candidates.push(FolderCandidate {
                            exe_path: path.to_string_lossy().to_string(),
                            title: suggest_title_from_path(&path),
                            install_dir: None,
                            size_bytes,
                        });
                    }
                }
            }
        }
    }

    let mut candidates = direct_candidates;

    // Pick one best main executable per game subfolder
    for (game_folder, exes) in grouped_exes {
        if let Some((best_path, best_size)) = exes
            .into_iter()
            .max_by_key(|(p, sz)| (score_candidate_exe(p, &game_folder, *sz), *sz))
        {
            if is_already_known(&best_path) {
                continue;
            }
            let folder_title = game_folder
                .file_name()
                .and_then(|n| n.to_str())
                .map(clean_folder_title)
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| suggest_title_from_path(&best_path));

            candidates.push(FolderCandidate {
                exe_path: best_path.to_string_lossy().to_string(),
                title: folder_title,
                install_dir: Some(game_folder.to_string_lossy().to_string()),
                size_bytes: best_size,
            });
        }
    }

    candidates.sort_by_key(|a| a.title.to_lowercase());

    Ok(FolderScanResult {
        folder: root.to_string_lossy().to_string(),
        candidates,
        truncated,
    })
}

/// Folders that cannot be read (unplugged drive) are skipped.
pub fn find_watched_candidates(
    watched_folders: &[String],
    known_games: &[DetectedGame],
) -> WatchedCandidates {
    let mut found = WatchedCandidates::default();
    let mut seen: HashSet<String> = HashSet::new();
    for folder in watched_folders {
        let Ok(scan) = scan_folder_for_candidates(Path::new(folder), known_games, watched_folders)
        else {
            continue;
        };
        found.truncated |= scan.truncated;
        // One watched folder may contain another.
        found.candidates.extend(
            scan.candidates
                .into_iter()
                .filter(|c| seen.insert(normalize_windows_path(&c.exe_path))),
        );
    }
    found.candidates.sort_by_key(|c| c.title.to_lowercase());
    found.count = found.candidates.len();
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_test_dir(tag: &str) -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "vesper_manual_test_{tag}_{}_{}",
            std::process::id(),
            nonce
        ));
        fs::create_dir_all(&dir).expect("create temp test dir");
        dir
    }

    #[test]
    fn accented_names_do_not_panic() {
        for stem in ["Pokémon", "Pokémo", "é", "éé", "Légende-Win64-Shipping", "ééWin6"] {
            clean_executable_stem(stem);
        }
        assert_eq!(clean_executable_stem("Légende-Win64-Shipping"), "Légende");
        assert_eq!(clean_executable_stem("Pokémon_x64"), "Pokémon");
    }

    #[test]
    fn parses_command_args_with_quotes_backslashes_and_apostrophes() {
        assert!(parse_command_args("").is_empty());
        assert!(parse_command_args("   \t  ").is_empty());

        assert_eq!(
            parse_command_args("-fullscreen -skipintro"),
            vec!["-fullscreen", "-skipintro"]
        );

        assert_eq!(
            parse_command_args(r#"--save "C:\My Games\Baldur's Gate 3\Save 1" -dx12"#),
            vec!["--save", r"C:\My Games\Baldur's Gate 3\Save 1", "-dx12"]
        );

        assert_eq!(
            parse_command_args(r#"-title "Hello \"World\"" --empty "" --dir="C:\Games\Test\\""#),
            vec![
                "-title",
                "Hello \"World\"",
                "--empty",
                "",
                r"--dir=C:\Games\Test\"
            ]
        );
    }

    #[test]
    fn formats_windows_command_line_round_trip() {
        let original = vec![
            "-fullscreen".to_string(),
            r"C:\My Games\Save 1".to_string(),
            r#"say "hi""#.to_string(),
            "".to_string(),
        ];
        let formatted = format_windows_command_line(&original);
        assert_eq!(parse_command_args(&formatted), original);
    }

    #[test]
    fn filters_obvious_non_game_executables_and_keeps_games() {
        assert!(is_obvious_non_game_exe("unins000.exe"));
        assert!(is_obvious_non_game_exe("Uninstall.exe"));
        assert!(is_obvious_non_game_exe("setup.exe"));
        assert!(is_obvious_non_game_exe("GameInstaller.exe"));
        assert!(is_obvious_non_game_exe("vcredist_x64.exe"));
        assert!(is_obvious_non_game_exe("DXSETUP.exe"));
        assert!(is_obvious_non_game_exe("UnityCrashHandler64.exe"));
        assert!(is_obvious_non_game_exe("CrashReportClient.exe"));
        assert!(is_obvious_non_game_exe("EpicWebHelper.exe"));
        assert!(is_obvious_non_game_exe("EasyAntiCheat_EOS_Setup.exe"));
        assert!(is_obvious_non_game_exe("UnrealCEFSubProcess.exe"));

        assert!(!is_obvious_non_game_exe("Hades.exe"));
        assert!(!is_obvious_non_game_exe("Celeste.exe"));
        assert!(!is_obvious_non_game_exe("Palworld-Win64-Shipping.exe"));
        assert!(!is_obvious_non_game_exe("eldenring.exe"));
    }

    #[test]
    fn shared_folder_detection_uses_exact_exe_for_desktop_downloads_roots() {
        let profile = PathBuf::from(r"C:\Users\Alice");
        let watched = vec![r"D:\Jeux".to_string()];

        assert_eq!(
            choose_watch_target_with_profile(
                r"C:\Game.exe",
                None,
                Some(&profile),
                &watched
            ),
            WatchTarget::ExactExe(r"C:\Game.exe".to_string())
        );
        assert_eq!(
            choose_watch_target_with_profile(
                r"C:\Users\Alice\Desktop\Celeste.exe",
                None,
                Some(&profile),
                &watched
            ),
            WatchTarget::ExactExe(r"C:\Users\Alice\Desktop\Celeste.exe".to_string())
        );
        assert_eq!(
            choose_watch_target_with_profile(
                r"C:\Users\Alice\Downloads\IndieGame.exe",
                None,
                Some(&profile),
                &watched
            ),
            WatchTarget::ExactExe(r"C:\Users\Alice\Downloads\IndieGame.exe".to_string())
        );
        assert_eq!(
            choose_watch_target_with_profile(
                r"D:\Jeux\Standalone.exe",
                None,
                Some(&profile),
                &watched
            ),
            WatchTarget::ExactExe(r"D:\Jeux\Standalone.exe".to_string())
        );
        assert_eq!(
            choose_watch_target_with_profile(
                r"D:\Jeux\Hades\Hades.exe",
                None,
                Some(&profile),
                &watched
            ),
            WatchTarget::Folder(r"D:\Jeux\Hades".to_string())
        );
    }

    #[test]
    fn the_programs_of_one_game_start_with_the_game_itself() {
        let root = temp_test_dir("main_exes");
        let game = root.join("Hollow Knight");
        fs::create_dir_all(game.join("bin")).unwrap();
        fs::create_dir_all(game.join("redist")).unwrap();
        fs::write(game.join("bin").join("helper_tool.exe"), vec![0u8; 100_000]).unwrap();
        fs::write(game.join("hollow_knight.exe"), vec![0u8; 2_000_000]).unwrap();
        fs::write(game.join("unins000.exe"), vec![0u8; 300_000]).unwrap();
        fs::write(game.join("redist").join("other.exe"), vec![0u8; 300_000]).unwrap();
        fs::write(game.join("readme.txt"), "").unwrap();
        let names: Vec<_> = main_exes_in(&game).iter().map(|p| p.file_name().unwrap().to_owned()).collect();
        assert_eq!(names, ["hollow_knight.exe", "helper_tool.exe"]);
        assert!(main_exes_in(&root.join("gone")).is_empty());
        assert!(main_exes_in(Path::new("")).is_empty());
        assert!(main_exes_in(Path::new("C:\\")).is_empty(), "a whole drive is not a game");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn scans_watched_folder_picks_one_main_exe_and_skips_known_games() {
        let root = temp_test_dir("scan");

        // Game 1: normal folder with main exe + non-games + secondary helper
        let g1 = root.join("Hollow Knight");
        fs::create_dir_all(g1.join("_CommonRedist")).unwrap();
        fs::write(g1.join("hollow_knight.exe"), vec![0u8; 2_000_000]).unwrap();
        fs::write(g1.join("UnityCrashHandler64.exe"), vec![0u8; 500_000]).unwrap();
        fs::write(g1.join("unins000.exe"), vec![0u8; 300_000]).unwrap();
        fs::write(g1.join("HollowLauncher.exe"), vec![0u8; 100_000]).unwrap();
        fs::write(g1.join("_CommonRedist").join("vcredist_x64.exe"), vec![0u8; 1_000_000]).unwrap();

        // Game 2: Unreal nested Binaries/Win64 shipping exe
        let g2 = root.join("Split Fiction");
        fs::create_dir_all(g2.join("Binaries").join("Win64")).unwrap();
        fs::write(
            g2.join("Binaries").join("Win64").join("SplitFiction-Win64-Shipping.exe"),
            vec![0u8; 6_000_000],
        )
        .unwrap();
        fs::write(g2.join("SplitFiction.exe"), vec![0u8; 120_000]).unwrap();

        // Game 3: already known via a store install_dir -> must be skipped!
        let g3 = root.join("KnownSteamGame");
        fs::create_dir_all(&g3).unwrap();
        fs::write(g3.join("KnownSteamGame.exe"), vec![0u8; 3_000_000]).unwrap();

        // Non-game folder only
        let g4 = root.join("RedistOnly");
        fs::create_dir_all(&g4).unwrap();
        fs::write(g4.join("dxsetup.exe"), vec![0u8; 200_000]).unwrap();

        let known = vec![DetectedGame {
            id: "steam:12345".to_string(),
            store_id: "steam".to_string(),
            store_name: "Steam".to_string(),
            title: "KnownSteamGame".to_string(),
            install_dir: g3.to_string_lossy().to_string(),
            launch_target: LaunchTarget::ProtocolUri {
                uri: "steam://rungameid/12345".to_string(),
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
        }];

        let watched = vec![root.to_string_lossy().to_string()];
        let res = scan_folder_for_candidates(&root, &known, &watched).expect("scan succeeds");

        assert!(!res.truncated);
        assert_eq!(res.candidates.len(), 2);

        let hollow = res.candidates.iter().find(|c| c.title == "Hollow Knight");
        assert!(hollow.is_some());
        assert!(hollow.unwrap().exe_path.ends_with("hollow_knight.exe"));

        let split = res.candidates.iter().find(|c| c.title == "Split Fiction");
        assert!(split.is_some());
        assert!(split.unwrap().exe_path.ends_with("SplitFiction-Win64-Shipping.exe"));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn counts_new_games_of_all_watched_folders_once() {
        let root = temp_test_dir("watched");
        let (a, b) = (root.join("A"), root.join("B"));
        for (dir, exe) in [
            (a.join("Celeste"), "Celeste.exe"),
            (a.join("Known"), "Known.exe"),
            (b.join("Balatro"), "Balatro.exe"),
        ] {
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join(exe), vec![0u8; 2_000_000]).unwrap();
        }
        let known = [manual_entry_to_detected_game(&ManualGameEntry {
            id: "manual:known".to_string(),
            title: "Known".to_string(),
            exe_path: a.join("Known").join("Known.exe").to_string_lossy().to_string(),
            arguments: None,
            working_dir: None,
            cover_path: None,
            install_dir: None,
        })];
        let path = |p: &Path| p.to_string_lossy().to_string();
        let watched = [path(&a), path(&b), path(&a), path(&root.join("unplugged"))];

        let found = find_watched_candidates(&watched, &known);
        let titles: Vec<&str> = found.candidates.iter().map(|c| c.title.as_str()).collect();
        assert_eq!(titles, ["Balatro", "Celeste"]);
        assert_eq!(found.count, 2);
        assert_eq!(find_watched_candidates(&[], &known).count, 0);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn validates_manual_game_paths_on_rust_side() {
        let dir = temp_test_dir("validate");
        let exe = dir.join("MyGame.exe");
        let txt = dir.join("readme.txt");
        let cover = dir.join("cover.png");
        fs::write(&exe, b"MZ").unwrap();
        fs::write(&txt, b"hello").unwrap();
        fs::write(&cover, b"PNGDATA").unwrap();

        // Missing file rejected
        let missing = ManualGameInput {
            title: "Ghost".to_string(),
            exe_path: dir.join("nope.exe").to_string_lossy().to_string(),
            arguments: None,
            working_dir: None,
            cover_path: None,
            install_dir: None,
        };
        assert!(validate_manual_game_input(&missing).is_err());

        // Non-.exe/.lnk rejected
        let bad_ext = ManualGameInput {
            title: "Script".to_string(),
            exe_path: txt.to_string_lossy().to_string(),
            arguments: None,
            working_dir: None,
            cover_path: None,
            install_dir: None,
        };
        assert!(validate_manual_game_input(&bad_ext).is_err());

        // Bad cover extension rejected
        let bad_cover = ManualGameInput {
            title: "My Game".to_string(),
            exe_path: exe.to_string_lossy().to_string(),
            arguments: None,
            working_dir: None,
            cover_path: Some(txt.to_string_lossy().to_string()),
            install_dir: None,
        };
        assert!(validate_manual_game_input(&bad_cover).is_err());

        // Valid exe + cover accepted
        let valid = ManualGameInput {
            title: "  My Game  ".to_string(),
            exe_path: exe.to_string_lossy().to_string(),
            arguments: Some("  -windowed  ".to_string()),
            working_dir: Some(dir.to_string_lossy().to_string()),
            cover_path: Some(cover.to_string_lossy().to_string()),
            install_dir: None,
        };
        let checked = validate_manual_game_input(&valid).expect("valid manual game");
        assert_eq!(checked.title, "My Game");
        assert_eq!(checked.arguments.as_deref(), Some("-windowed"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn generates_unique_manual_ids() {
        let id1 = generate_manual_game_id("Baldur's Gate 3", &[]);
        assert!(id1.starts_with("manual:"));
        let id2 = generate_manual_game_id("Baldur's Gate 3", std::slice::from_ref(&id1));
        assert_ne!(id1, id2);
        assert!(id2.starts_with("manual:"));
    }

    #[cfg(windows)]
    #[test]
    fn resolves_windows_lnk_shortcut_target_args_and_workdir() {
        use windows::core::{Interface, PCWSTR};
        use windows::Win32::System::Com::{
            CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER,
            COINIT_APARTMENTTHREADED,
        };
        use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};

        let dir = temp_test_dir("lnk");
        let exe = dir.join("DemoGame.exe");
        let lnk = dir.join("Demo Game.lnk");
        fs::write(&exe, b"MZ").unwrap();

        let exe_w: Vec<u16> = exe.to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect();
        let args_w: Vec<u16> = "-fullscreen \"save 1\"\0".encode_utf16().collect();
        let dir_w: Vec<u16> = dir.to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect();
        let lnk_w: Vec<u16> = lnk.to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect();

        unsafe {
            let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let uninit = hr.is_ok();
            let sl: IShellLinkW =
                CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).expect("create ShellLink");
            sl.SetPath(PCWSTR(exe_w.as_ptr())).expect("SetPath");
            sl.SetArguments(PCWSTR(args_w.as_ptr())).expect("SetArguments");
            sl.SetWorkingDirectory(PCWSTR(dir_w.as_ptr())).expect("SetWorkingDirectory");
            let pf: IPersistFile = sl.cast().expect("cast IPersistFile");
            pf.Save(PCWSTR(lnk_w.as_ptr()), true).expect("Save .lnk");
            if uninit {
                CoUninitialize();
            }
        }

        let resolved = resolve_lnk_shortcut(&lnk).expect("resolve .lnk");
        // Windows may write a short path (RUNNER~1) in full
        assert_eq!(
            fs::canonicalize(&resolved.target_path).unwrap(),
            fs::canonicalize(&exe).unwrap()
        );
        assert_eq!(
            resolved.arguments.as_deref(),
            Some("-fullscreen \"save 1\"")
        );
        assert_eq!(
            resolved.working_dir.as_deref().map(normalize_windows_path),
            Some(normalize_windows_path(&dir.to_string_lossy()))
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
