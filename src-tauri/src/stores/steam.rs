use super::{path_mtime_unix, DetectedGame, LaunchTarget, StoreConnector};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

pub struct SteamConnector;

impl StoreConnector for SteamConnector {
    fn id(&self) -> &'static str {
        "steam"
    }

    fn name(&self) -> &'static str {
        "Steam"
    }

    fn scan(&self) -> Vec<DetectedGame> {
        let Some(steam_root) = locate_steam_root() else {
            return Vec::new();
        };

        let libraries = collect_library_folders(&steam_root);
        let mut seen_appids = HashSet::new();
        let mut games = Vec::new();

        for lib in libraries {
            let steamapps = lib.join("steamapps");
            let Ok(entries) = fs::read_dir(&steamapps) else {
                continue;
            };

            for entry in entries.flatten() {
                let path = entry.path();
                let Some(fname) = path.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                if !fname.starts_with("appmanifest_") || !fname.ends_with(".acf") {
                    continue;
                }
                let Ok(content) = fs::read_to_string(&path) else {
                    continue;
                };
                let Some(parsed) = parse_acf_manifest(&content) else {
                    continue;
                };
                if !parsed.is_fully_installed() || is_excluded_steam_tool(&parsed.appid, &parsed.name) {
                    continue;
                }
                if !seen_appids.insert(parsed.appid.clone()) {
                    continue;
                }

                let install_path = steamapps.join("common").join(&parsed.installdir);
                if !install_path.is_dir() {
                    continue;
                }

                let last_played = if parsed.last_played > 0 {
                    parsed.last_played
                } else {
                    path_mtime_unix(&install_path).max(path_mtime_unix(&path))
                };

                let cover_path = find_steam_cover(&steam_root, &parsed.appid)
                    .map(|p| p.to_string_lossy().to_string());

                games.push(DetectedGame {
                    id: format!("steam:{}", parsed.appid),
                    store_id: "steam".to_string(),
                    store_name: "Steam".to_string(),
                    title: parsed.name,
                    install_dir: install_path.to_string_lossy().to_string(),
                    launch_target: LaunchTarget::ProtocolUri {
                        uri: format!("steam://rungameid/{}", parsed.appid),
                    },
                    cover_path,
                    remote_cover_url: None,
                    cover_data_url: None,
                    hero_data_url: None,
                    logo_data_url: None,
                    details: None,
                    last_played_unix: last_played,
                    hidden: false,
                });
            }
        }

        games
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct SteamManifest {
    pub appid: String,
    pub name: String,
    pub installdir: String,
    pub last_played: u64,
    pub state_flags: Option<u32>,
}

impl SteamManifest {
    /// Bit 2 (`4` = StateFullyInstalled) indicates a completed install.
    /// If `StateFlags` is absent (legacy/minimal manifests), treat as installed.
    pub fn is_fully_installed(&self) -> bool {
        self.state_flags.is_none_or(|f| (f & 4) != 0)
    }
}

pub fn parse_acf_manifest(content: &str) -> Option<SteamManifest> {
    let mut appid = None;
    let mut name = None;
    let mut installdir = None;
    let mut last_played: u64 = 0;
    let mut state_flags: Option<u32> = None;
    let mut depth: usize = 0;

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed == "{" {
            depth = depth.saturating_add(1);
            continue;
        }
        if trimmed == "}" {
            depth = depth.saturating_sub(1);
            continue;
        }
        // Only read top-level AppState keys (depth == 1) so nested blocks cannot overwrite title/appid
        if depth == 1 {
            let tokens = extract_quoted_tokens(line);
            if tokens.len() >= 2 {
                match tokens[0].as_str() {
                    "appid" => {
                        let id = tokens[1].trim();
                        if !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) {
                            appid = Some(id.to_string());
                        }
                    }
                    "name" => name = Some(tokens[1].clone()),
                    "installdir" => installdir = Some(tokens[1].clone()),
                    "StateFlags" | "stateflags" => {
                        state_flags = tokens[1].trim().parse::<u32>().ok();
                    }
                    "LastPlayed" | "lastplayed" => {
                        last_played = tokens[1].parse::<u64>().unwrap_or(0);
                    }
                    _ => {}
                }
            }
        }
    }

    Some(SteamManifest {
        appid: appid?,
        name: name?,
        installdir: installdir?,
        last_played,
        state_flags,
    })
}

pub fn parse_library_folders_vdf(content: &str) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    for line in content.lines() {
        let tokens = extract_quoted_tokens(line);
        if tokens.len() < 2 {
            continue;
        }
        let is_modern_path = tokens[0].eq_ignore_ascii_case("path");
        let is_legacy_numeric_path = tokens[0].bytes().all(|b| b.is_ascii_digit())
            && (tokens[1].contains(":\\") || tokens[1].contains(":/"));
        if is_modern_path || is_legacy_numeric_path {
            let unescaped = tokens[1].replace("\\\\", "\\");
            if !unescaped.is_empty() {
                paths.push(PathBuf::from(unescaped));
            }
        }
    }
    paths
}

pub(crate) fn extract_quoted_tokens(line: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut chars = line.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '"' {
            let mut val = String::new();
            while let Some(c) = chars.next() {
                if c == '\\' {
                    if let Some(&next) = chars.peek() {
                        val.push(c);
                        val.push(next);
                        chars.next();
                        continue;
                    }
                }
                if c == '"' {
                    break;
                }
                val.push(c);
            }
            tokens.push(val);
        }
    }
    tokens
}

pub(crate) fn is_excluded_steam_tool(appid: &str, name: &str) -> bool {
    if appid == "228980" || appid == "250820" {
        return true;
    }
    let lower = name.to_ascii_lowercase();
    lower.starts_with("proton ")
        || lower.starts_with("steam linux runtime")
        || lower.contains("steamworks common redistributables")
}

pub fn locate_steam_root() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        use super::win_reg::read_string;
        use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

        if let Some(p) = read_string(HKEY_CURRENT_USER, "Software\\Valve\\Steam", "SteamPath") {
            let pb = PathBuf::from(p.replace('/', "\\"));
            if pb.is_dir() {
                return Some(pb);
            }
        }
        if let Some(p) = read_string(
            HKEY_LOCAL_MACHINE,
            "SOFTWARE\\WOW6432Node\\Valve\\Steam",
            "InstallPath",
        ) {
            let pb = PathBuf::from(p);
            if pb.is_dir() {
                return Some(pb);
            }
        }
    }

    for candidate in [
        r"C:\Program Files (x86)\Steam",
        r"C:\Program Files\Steam",
    ] {
        let pb = PathBuf::from(candidate);
        if pb.is_dir() {
            return Some(pb);
        }
    }
    None
}

pub(crate) fn collect_library_folders(steam_root: &Path) -> Vec<PathBuf> {
    let mut result = vec![steam_root.to_path_buf()];
    let vdf_path = steam_root.join("steamapps").join("libraryfolders.vdf");
    if let Ok(content) = fs::read_to_string(vdf_path) {
        for p in parse_library_folders_vdf(&content) {
            if p.is_dir() && !result.iter().any(|existing| existing == &p) {
                result.push(p);
            }
        }
    }
    result
}

fn find_steam_cover(steam_root: &Path, appid: &str) -> Option<PathBuf> {
    let cache = steam_root.join("appcache").join("librarycache");
    if !cache.is_dir() {
        return None;
    }

    // Vertical covers first, wide pictures only when there is none
    let direct_candidates = [
        cache.join(format!("{appid}_library_600x900.jpg")),
        cache.join(appid).join("library_600x900.jpg"),
        cache.join(appid).join("library_capsule.jpg"),
        cache.join(format!("{appid}_header.jpg")),
        cache.join(appid).join("header.jpg"),
    ];
    for c in direct_candidates {
        if c.is_file() {
            return Some(c);
        }
    }

    // Modern Steam client also nests localized/hashed assets under librarycache/<appid>/<hash>/
    let app_dir = cache.join(appid);
    if let Ok(entries) = fs::read_dir(&app_dir) {
        let mut fallback_header = None;
        for entry in entries.flatten() {
            let sub = entry.path();
            if sub.is_dir() {
                for name in ["library_600x900.jpg", "library_capsule.jpg"] {
                    let vertical = sub.join(name);
                    if vertical.is_file() {
                        return Some(vertical);
                    }
                }
                let header = sub.join("header.jpg");
                if header.is_file() && fallback_header.is_none() {
                    fallback_header = Some(header);
                }
            }
        }
        if fallback_header.is_some() {
            return fallback_header;
        }
    }

    None
}

/// Game id -> seconds played, as counted by Steam for the account last used on this PC.
pub fn play_time() -> HashMap<String, u64> {
    let read = || {
        let root = locate_steam_root()?;
        let users = fs::read_to_string(root.join("config").join("loginusers.vdf")).ok()?;
        let account = crate::achievements::current_steam_account(&users)?;
        let file = root
            .join("userdata")
            .join(account.to_string())
            .join("config")
            .join("localconfig.vdf");
        fs::read_to_string(file).ok()
    };
    read().map(|f| parse_play_time(&f)).unwrap_or_default()
}

/// The file has other lists named "apps": only Software > Valve > Steam > apps counts minutes.
fn parse_play_time(localconfig: &str) -> HashMap<String, u64> {
    let mut times = HashMap::new();
    let mut path: Vec<String> = Vec::new();
    let mut name = String::new();
    for line in localconfig.lines() {
        match line.trim() {
            "{" => path.push(std::mem::take(&mut name)),
            "}" => {
                path.pop();
            }
            _ => match extract_quoted_tokens(line).as_slice() {
                [section] => name = section.to_ascii_lowercase(),
                [key, value] if key.eq_ignore_ascii_case("playtime") => {
                    if let [.., steam, apps, appid] = path.as_slice() {
                        if steam == "steam" && apps == "apps" {
                            let minutes = value.parse::<u64>().unwrap_or(0);
                            times.insert(format!("steam:{appid}"), minutes * 60);
                        }
                    }
                }
                _ => {}
            },
        }
    }
    times
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "reads the Steam files of this PC"]
    fn real_play_time() {
        println!("{} games", play_time().len());
    }

    #[test]
    fn reads_the_minutes_counted_by_steam() {
        let file = "\"UserLocalConfigStore\"\n{\n\t\"Software\"\n\t{\n\t\"Valve\"\n\t{\n\t\"Steam\"\n\t{\n\t\"apps\"\n\t{\n\t\"570\"\n\t{\n\t\"LastPlayed\"\t\"9\"\n\t\"Playtime\"\t\"90\"\n\t\"cloud\"\n\t{\n\t}\n\t}\n\t\"730\"\n\t{\n\t}\n\t}\n\t}\n\t}\n\t}\n\t\"other\"\n\t{\n\t\"apps\"\n\t{\n\t\"10\"\n\t{\n\t\"playtime\"\t\"5\"\n\t}\n\t}\n\t}\n}";
        assert_eq!(parse_play_time(file), HashMap::from([("steam:570".to_string(), 5400)]));
    }

    #[test]
    fn parses_steam_acf_manifest() {
        let sample = r#"
"AppState"
{
    "appid"      "1245620"
    "Universe"   "1"
    "name"       "ELDEN RING"
    "StateFlags" "4"
    "installdir" "ELDEN RING"
    "LastPlayed" "1734301200"
}
"#;
        let parsed = parse_acf_manifest(sample).expect("should parse valid acf");
        assert_eq!(parsed.appid, "1245620");
        assert_eq!(parsed.name, "ELDEN RING");
        assert_eq!(parsed.installdir, "ELDEN RING");
        assert_eq!(parsed.last_played, 1734301200);
        assert!(parsed.is_fully_installed());

        // Nested "name" must not overwrite top-level title, and StateFlags=2 (uninstalled) must be rejected
        let nested = r#"
"AppState"
{
    "appid"      "42"
    "name"       "Real Title"
    "StateFlags" "2"
    "installdir" "RealTitle"
    "UserConfig"
    {
        "name"   "Nested Config Name"
    }
}
"#;
        let parsed_nested = parse_acf_manifest(nested).expect("parses nested");
        assert_eq!(parsed_nested.name, "Real Title");
        assert!(!parsed_nested.is_fully_installed());

        // Non-numeric appid is rejected to prevent URI injection
        let bad_id = "\"AppState\"\n{\n\"appid\" \"123/evil\"\n\"name\" \"X\"\n\"installdir\" \"X\"\n}\n";
        assert!(parse_acf_manifest(bad_id).is_none());
    }

    #[test]
    fn parses_libraryfolders_vdf() {
        let vdf = r#"
"libraryfolders"
{
    "0"
    {
        "path" "C:\\Program Files (x86)\\Steam"
    }
    "1"
    {
        "path" "D:\\SteamLibrary"
    }
}
"#;
        let dirs = parse_library_folders_vdf(vdf);
        assert_eq!(dirs.len(), 2);
        assert_eq!(dirs[1], PathBuf::from(r"D:\SteamLibrary"));
    }
}
