//! Disk space taken by the games, plus small helpers of the game page: open its folder, look it up
//! on PCGamingWiki, and save the picture of the year review.

use crate::stores::DetectedGame;
use crate::switcher::normalize_windows_path;
use base64::Engine;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

const MAX_DEPTH: usize = 16;
const SIZE_TTL: Duration = Duration::from_secs(5 * 60);
const MAX_PNG_BYTES: usize = 10 * 1024 * 1024;
const PNG_MAGIC: &[u8] = b"\x89PNG\r\n\x1a\n";

#[derive(Debug, Clone, Serialize)]
pub struct GameStorageItem {
    pub game_id: String,
    pub title: String,
    pub store_id: String,
    pub store_name: String,
    pub install_dir: String,
    /// `C:\`, empty for a network folder
    pub drive: String,
    pub bytes: u64,
    pub cover_data_url: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DriveSummary {
    pub drive: String,
    /// Name given to the drive in Windows, empty without one
    pub label: String,
    /// 0 when the drive does not answer (unplugged)
    pub total_bytes: u64,
    pub free_bytes: u64,
    pub games_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct StorageOverview {
    pub total_games_bytes: u64,
    pub drives: Vec<DriveSummary>,
    /// Largest first
    pub games: Vec<GameStorageItem>,
}

/// Normalized folder -> size and when it was measured
static SIZES: LazyLock<Mutex<HashMap<String, (u64, Instant)>>> = LazyLock::new(Default::default);

/// `C:\` for `c:\Games\Foo`. Empty for anything that does not start with a drive letter.
pub fn extract_drive_root(path: &str) -> String {
    let path = path.trim();
    let path = path.strip_prefix(r"\\?\").unwrap_or(path);
    match path.as_bytes() {
        [letter, b':'] | [letter, b':', b'\\' | b'/', ..] if letter.is_ascii_alphabetic() => {
            format!("{}:\\", letter.to_ascii_uppercase() as char)
        }
        _ => String::new(),
    }
}

/// Size of everything inside `path`, kept for 5 minutes. Unreadable entries count for nothing.
pub fn dir_size_bytes(path: &Path) -> u64 {
    let key = normalize_windows_path(&path.to_string_lossy());
    let known = SIZES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&key)
        .copied();
    if let Some((bytes, _)) = known.filter(|(_, at)| at.elapsed() < SIZE_TTL) {
        return bytes;
    }
    // Not under the lock: a large game takes seconds
    let bytes = measure(path);
    SIZES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(key, (bytes, Instant::now()));
    bytes
}

/// Links and junctions found inside are never followed, so there is no way to loop. `path` itself
/// may be one: that is how players move a game to another drive.
fn measure(path: &Path) -> u64 {
    let mut total = 0u64;
    let mut folders = vec![(path.to_path_buf(), 0usize)];
    while let Some((folder, depth)) = folders.pop() {
        let Ok(entries) = fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.flatten() {
            // Same answer as `fs::symlink_metadata`, without opening every file on Windows
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.is_dir() {
                if depth < MAX_DEPTH {
                    folders.push((entry.path(), depth + 1));
                }
            } else if meta.is_file() {
                total = total.saturating_add(meta.len());
            }
        }
    }
    total
}

/// Size of an installed game, 0 when its folder is unknown or gone.
pub fn game_disk_size(install_dir: &str) -> u64 {
    let dir = install_dir.trim();
    if dir.is_empty() || !Path::new(dir).is_dir() {
        return 0;
    }
    dir_size_bytes(Path::new(dir))
}

/// Measures every visible game. Slow the first time: never call it on the main thread.
pub fn compute_storage_overview(games: &[DetectedGame]) -> StorageOverview {
    let mut seen = HashSet::new();
    let mut items: Vec<GameStorageItem> = games
        .iter()
        .filter(|g| !g.hidden && !g.install_dir.trim().is_empty())
        // Two shortcuts to the same folder take its space only once
        .filter(|g| seen.insert(normalize_windows_path(&g.install_dir)))
        .map(|g| GameStorageItem {
            game_id: g.id.clone(),
            title: g.title.clone(),
            store_id: g.store_id.clone(),
            store_name: g.store_name.clone(),
            install_dir: g.install_dir.clone(),
            drive: extract_drive_root(&g.install_dir),
            bytes: game_disk_size(&g.install_dir),
            cover_data_url: g.cover_data_url.clone(),
        })
        .collect();
    items.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.title.cmp(&b.title)));

    let mut by_drive: BTreeMap<&str, u64> = BTreeMap::new();
    for item in items.iter().filter(|i| !i.drive.is_empty()) {
        *by_drive.entry(&item.drive).or_default() += item.bytes;
    }
    let drives = by_drive
        .into_iter()
        .map(|(drive, games_bytes)| {
            let (total_bytes, free_bytes) = disk_space(drive).unwrap_or_default();
            DriveSummary {
                drive: drive.to_string(),
                label: drive_label(drive).unwrap_or_default(),
                total_bytes,
                free_bytes,
                games_bytes,
            }
        })
        .collect();

    StorageOverview {
        total_games_bytes: items.iter().map(|i| i.bytes).sum(),
        drives,
        games: items,
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct DriveSpace {
    pub drive: String,
    pub total_bytes: u64,
    pub free_bytes: u64,
}

/// Space left on the drives that hold games. Immediate: no game is measured.
pub fn drive_space(games: &[DetectedGame]) -> Vec<DriveSpace> {
    let drives: std::collections::BTreeSet<String> = games
        .iter()
        .map(|g| extract_drive_root(&g.install_dir))
        .filter(|drive| !drive.is_empty())
        .collect();
    drives
        .into_iter()
        .filter_map(|drive| {
            let (total_bytes, free_bytes) = disk_space(&drive)?;
            Some(DriveSpace { drive, total_bytes, free_bytes })
        })
        .collect()
}

/// Total and free bytes of a drive.
#[cfg(windows)]
fn disk_space(root: &str) -> Option<(u64, u64)> {
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

    let wide: Vec<u16> = root.encode_utf16().chain(std::iter::once(0)).collect();
    let mut free = 0u64;
    let mut total = 0u64;
    unsafe {
        GetDiskFreeSpaceExW(
            PCWSTR(wide.as_ptr()),
            Some(&mut free),
            Some(&mut total),
            None,
        )
    }
    .ok()?;
    Some((total, free))
}

#[cfg(not(windows))]
fn disk_space(_root: &str) -> Option<(u64, u64)> {
    None
}

/// Name of a drive. `None` when it does not answer.
#[cfg(windows)]
fn drive_label(root: &str) -> Option<String> {
    use windows::core::HSTRING;
    use windows::Win32::Storage::FileSystem::GetVolumeInformationW;

    // Longest name Windows allows, and its end
    let mut name = [0u16; 261];
    unsafe { GetVolumeInformationW(&HSTRING::from(root), Some(&mut name), None, None, None, None) }.ok()?;
    let len = name.iter().position(|c| *c == 0).unwrap_or(name.len());
    Some(String::from_utf16_lossy(&name[..len]).trim().to_string())
}

#[cfg(not(windows))]
fn drive_label(_root: &str) -> Option<String> {
    None
}

/// Folder to show for `install_dir`: itself, or the one that holds it when it is a file.
fn folder_to_open(install_dir: &str) -> Result<PathBuf, String> {
    let missing = || tr!("Le dossier du jeu est introuvable.");
    // Explorer opens "Documents" when it is given forward slashes
    let path = PathBuf::from(install_dir.trim().replace('/', std::path::MAIN_SEPARATOR_STR));
    if !path.is_absolute() {
        return Err(missing());
    }
    if path.is_dir() {
        return Ok(path);
    }
    if path.is_file() {
        if let Some(parent) = path.parent() {
            return Ok(parent.to_path_buf());
        }
    }
    Err(missing())
}

/// Opens the folder of a game in Windows File Explorer.
pub fn open_game_folder(install_dir: &str) -> Result<(), String> {
    let folder = folder_to_open(install_dir)?;
    #[cfg(windows)]
    {
        std::process::Command::new("explorer.exe")
            .arg(&folder)
            .spawn()
            .map_err(|e| tr!("Impossible d’ouvrir l’Explorateur Windows : {e}", e))?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = folder;
        Err(crate::lang::technical("Non pris en charge hors de Windows."))
    }
}

/// Search page of PCGamingWiki, which goes straight to the game when the title is exact.
pub fn pcgamingwiki_url(title: &str) -> String {
    use std::fmt::Write;
    let mut url = String::from("https://www.pcgamingwiki.com/w/index.php?search=");
    for &b in title.trim().as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            url.push(b as char);
        } else {
            let _ = write!(url, "%{b:02X}");
        }
    }
    url
}

/// Saves the picture of the year review in "Pictures\Vesper" and returns its full path.
pub fn save_year_review_png(year: u32, data_url: &str) -> Result<String, String> {
    let png = decode_png(data_url)?;
    let name = format!("Vesper-Bilan-{year}.png");
    let pictures = std::env::var_os("USERPROFILE")
        .filter(|home| !home.is_empty())
        .map(|home| PathBuf::from(home).join("Pictures").join("Vesper"));
    let saved = match pictures.map(|dir| write_in(&dir, &name, &png)) {
        Some(Ok(path)) => path,
        // Pictures may be protected against unknown apps
        _ => write_in(&crate::settings::data_dir(), &name, &png)
            .map_err(|e| crate::lang::logged(e, tr!("Impossible d’enregistrer l’image.")))?,
    };
    Ok(saved.to_string_lossy().into_owned())
}

fn write_in(dir: &Path, name: &str, bytes: &[u8]) -> std::io::Result<PathBuf> {
    fs::create_dir_all(dir)?;
    let path = dir.join(name);
    fs::write(&path, bytes)?;
    Ok(path)
}

fn decode_png(data_url: &str) -> Result<Vec<u8>, String> {
    let data_url = data_url.trim();
    let encoded = data_url
        .strip_prefix("data:image/png;base64,")
        .unwrap_or(data_url);
    let too_large = || tr!("L’image est trop volumineuse.");
    // Checked before decoding: base64 takes 4 characters for 3 bytes
    if encoded.len() > MAX_PNG_BYTES.div_ceil(3) * 4 {
        return Err(too_large());
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .map_err(|_| tr!("L’image est illisible."))?;
    if bytes.len() > MAX_PNG_BYTES {
        return Err(too_large());
    }
    if !bytes.starts_with(PNG_MAGIC) {
        return Err(tr!("L’image est illisible."));
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stores::LaunchTarget;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            let dir = std::env::temp_dir()
                .join(format!("vesper_storage_test_{}_{tag}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn game(id: &str, dir: &str, hidden: bool) -> DetectedGame {
        DetectedGame {
            id: id.to_string(),
            store_id: "steam".to_string(),
            store_name: "Steam".to_string(),
            title: id.to_string(),
            install_dir: dir.to_string(),
            launch_target: LaunchTarget::ProtocolUri {
                uri: "steam://rungameid/1".to_string(),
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
            hidden,
        }
    }

    fn encode(bytes: &[u8]) -> String {
        base64::engine::general_purpose::STANDARD.encode(bytes)
    }

    #[test]
    fn finds_the_drive_of_a_path() {
        assert_eq!(extract_drive_root(r"C:\Games\Foo"), "C:\\");
        assert_eq!(extract_drive_root("d:/SteamLibrary"), "D:\\");
        assert_eq!(extract_drive_root(r"\\?\e:\Jeux"), "E:\\");
        assert_eq!(extract_drive_root("f:"), "F:\\");
        for invalid in ["", "  ", r"\\nas\jeux", r"Games\Foo", "1:\\x", "C:relatif", "é:\\x"] {
            assert_eq!(extract_drive_root(invalid), "", "{invalid}");
        }
    }

    #[test]
    fn adds_up_a_folder_and_remembers_it() {
        let dir = TempDir::new("size");
        let nested = dir.0.join("data").join("maps");
        fs::create_dir_all(&nested).unwrap();
        fs::write(dir.0.join("game.exe"), vec![0u8; 100]).unwrap();
        fs::write(nested.join("a.pak"), vec![0u8; 2000]).unwrap();
        assert_eq!(dir_size_bytes(&dir.0), 2100);

        fs::write(nested.join("b.pak"), vec![0u8; 5]).unwrap();
        assert_eq!(measure(&dir.0), 2105);
        assert_eq!(dir_size_bytes(&dir.0), 2100, "comes from the cache");

        assert_eq!(game_disk_size(""), 0);
        assert_eq!(game_disk_size(&dir.0.join("absent").to_string_lossy()), 0);
    }

    #[test]
    fn stops_at_the_maximum_depth() {
        let dir = TempDir::new("depth");
        let mut deep = dir.0.clone();
        for _ in 0..MAX_DEPTH {
            deep.push("d");
        }
        fs::create_dir_all(deep.join("d")).unwrap();
        fs::write(deep.join("counted"), b"1234").unwrap();
        fs::write(deep.join("d").join("ignored"), b"12345678").unwrap();
        assert_eq!(measure(&dir.0), 4);
    }

    #[test]
    fn overview_counts_a_shared_folder_once_and_sorts_by_size() {
        let dir = TempDir::new("overview");
        let small = dir.0.join("small");
        let big = dir.0.join("big");
        let secret = dir.0.join("secret");
        for (folder, size) in [(&small, 10), (&big, 500), (&secret, 9000)] {
            fs::create_dir_all(folder).unwrap();
            fs::write(folder.join("data"), vec![0u8; size]).unwrap();
        }
        let small = small.to_string_lossy().into_owned();
        let big = big.to_string_lossy().into_owned();
        let overview = compute_storage_overview(&[
            game("small", &small, false),
            game("big", &big, false),
            game("big-again", &format!("{big}{}", std::path::MAIN_SEPARATOR), false),
            game("secret", &secret.to_string_lossy(), true),
            game("nowhere", "", false),
        ]);
        let ids: Vec<&str> = overview.games.iter().map(|g| g.game_id.as_str()).collect();
        assert_eq!(ids[0], "big");
        assert_eq!(overview.games.last().unwrap().game_id, "small");
        assert!(!ids.contains(&"secret") && !ids.contains(&"nowhere"));

        #[cfg(windows)]
        {
            assert_eq!(ids, ["big", "small"]);
            assert_eq!(overview.total_games_bytes, 510);
            assert_eq!(overview.drives.len(), 1);
            let drive = &overview.drives[0];
            assert_eq!(drive.drive, extract_drive_root(&small));
            assert_eq!(drive.games_bytes, 510);
            assert!(drive.total_bytes >= drive.free_bytes && drive.total_bytes > 0);
        }
    }

    #[test]
    fn opens_the_folder_or_the_one_holding_the_file() {
        let dir = TempDir::new("open");
        let exe = dir.0.join("game.exe");
        fs::write(&exe, b"x").unwrap();
        assert_eq!(folder_to_open(&dir.0.to_string_lossy()), Ok(dir.0.clone()));
        assert_eq!(folder_to_open(&exe.to_string_lossy()), Ok(dir.0.clone()));
        assert!(folder_to_open(&dir.0.join("absent").to_string_lossy()).is_err());
        assert!(folder_to_open("").is_err());
        assert!(folder_to_open(".").is_err());
    }

    #[test]
    fn builds_the_pcgamingwiki_address() {
        assert_eq!(
            pcgamingwiki_url(" Baldur's Gate 3 "),
            "https://www.pcgamingwiki.com/w/index.php?search=Baldur%27s%20Gate%203"
        );
        assert_eq!(
            pcgamingwiki_url("Pokémon & Co?"),
            "https://www.pcgamingwiki.com/w/index.php?search=Pok%C3%A9mon%20%26%20Co%3F"
        );
    }

    #[test]
    fn refuses_what_is_not_a_png() {
        assert!(save_year_review_png(2026, "").is_err());
        assert!(save_year_review_png(2026, "data:image/png;base64,***").is_err());
        let jpeg = format!("data:image/png;base64,{}", encode(b"\xFF\xD8\xFF\xE0jpeg"));
        assert!(save_year_review_png(2026, &jpeg).is_err());

        let mut huge = PNG_MAGIC.to_vec();
        huge.resize(MAX_PNG_BYTES + 1, 0);
        assert!(save_year_review_png(2026, &encode(&huge)).is_err());
    }

    #[test]
    fn decodes_and_writes_a_png() {
        let png = [PNG_MAGIC, b"content"].concat();
        let decoded = decode_png(&format!("data:image/png;base64,{}", encode(&png))).unwrap();
        assert_eq!(decoded, png);

        // Not through `save_year_review_png`, which would write in the real Pictures folder
        let dir = TempDir::new("png");
        let path = write_in(&dir.0.join("Vesper"), "Vesper-Bilan-2026.png", &decoded).unwrap();
        assert_eq!(fs::read(path).unwrap(), png);
    }

    #[test]
    fn the_space_left_is_read_once_for_each_drive_that_holds_games() {
        let here = std::env::temp_dir().to_string_lossy().to_string();
        let games = [game("a", &here, false), game("b", &here.to_lowercase(), true), game("c", "", false), game("d", r"\\nas\jeux", false)];
        let drives = drive_space(&games);
        assert_eq!(drives.len(), 1);
        assert_eq!(drives[0].drive, extract_drive_root(&here));
        assert!(drives[0].free_bytes > 0 && drives[0].free_bytes < drives[0].total_bytes);
    }
}
