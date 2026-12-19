pub mod epic;
pub mod gog;
pub mod playnite;
pub mod steam;
pub mod xbox;

use base64::Engine;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;
use std::time::UNIX_EPOCH;

const CREATE_NO_WINDOW: u32 = 0x08000000;
const MAX_COVER_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LaunchTarget {
    ProtocolUri {
        uri: String,
    },
    Executable {
        path: String,
        args: Vec<String>,
        working_dir: Option<String>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetectedGame {
    pub id: String,
    pub store_id: String,
    pub store_name: String,
    pub title: String,
    pub install_dir: String,
    pub launch_target: LaunchTarget,
    #[serde(skip_serializing)]
    pub cover_path: Option<String>,
    #[serde(skip_serializing)]
    pub remote_cover_url: Option<String>,
    pub cover_data_url: Option<String>,
    pub hero_data_url: Option<String>,
    pub last_played_unix: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoreSummary {
    pub id: String,
    pub name: String,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibraryPayload {
    pub games: Vec<DetectedGame>,
    pub stores: Vec<StoreSummary>,
    pub playnite_installed: bool,
    pub playnite_path: Option<String>,
}

/// Trait implemented by every store integration (Steam, Epic Games, Xbox, GOG, etc.).
/// Adding a new launcher only requires implementing this trait and registering it in `registered_connectors()`.
pub trait StoreConnector: Send + Sync {
    fn id(&self) -> &'static str;
    fn name(&self) -> &'static str;
    fn scan(&self) -> Vec<DetectedGame>;
}

pub fn registered_connectors() -> Vec<Box<dyn StoreConnector>> {
    vec![
        Box::new(steam::SteamConnector),
        Box::new(epic::EpicConnector),
        Box::new(xbox::XboxConnector),
        Box::new(gog::GogConnector),
    ]
}

pub fn scan_all_stores(
    local_last_played: &HashMap<String, u64>,
    custom_playnite_path: Option<&str>,
) -> LibraryPayload {
    let connectors = registered_connectors();
    let mut stores = Vec::with_capacity(connectors.len());
    let mut all_games = Vec::new();

    for connector in connectors {
        let mut detected = connector.scan();
        stores.push(StoreSummary {
            id: connector.id().to_string(),
            name: connector.name().to_string(),
            count: detected.len(),
        });

        for game in &mut detected {
            if let Some(&recorded_ts) = local_last_played.get(&game.id) {
                if recorded_ts > game.last_played_unix {
                    game.last_played_unix = recorded_ts;
                }
            }
            // 1. Prefer previously downloaded high-res 16:9 cover & hero in Vesper's cache
            if let Some(cached) = crate::covers::cached_cover_file_for_id(&game.id) {
                game.cover_data_url = image_file_to_data_url(&cached);
            }
            if let Some(cached_hero) = crate::covers::cached_hero_file_for_id(&game.id) {
                game.hero_data_url = image_file_to_data_url(&cached_hero);
            }
            // 2. Otherwise use local store cache image if available
            if game.cover_data_url.is_none() {
                if let Some(ref p) = game.cover_path {
                    game.cover_data_url = image_file_to_data_url(Path::new(p));
                }
            }
        }
        all_games.extend(detected);
    }

    all_games.sort_by(|a, b| {
        b.last_played_unix
            .cmp(&a.last_played_unix)
            .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
    });

    let playnite_path = playnite::detect_playnite_fullscreen(custom_playnite_path);
    LibraryPayload {
        games: all_games,
        stores,
        playnite_installed: playnite_path.is_some(),
        playnite_path,
    }
}

pub fn launch_game_target(target: &LaunchTarget) -> Result<(), String> {
    match target {
        LaunchTarget::ProtocolUri { uri } => {
            if !is_allowed_uri(uri) {
                return Err(format!("Unsupported store protocol URI: {uri}"));
            }
            Command::new("explorer.exe")
                .arg(uri)
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()
                .map_err(|e| format!("Failed to launch store URI: {e}"))?;
            Ok(())
        }
        LaunchTarget::Executable {
            path,
            args,
            working_dir,
        } => {
            let exe_path = Path::new(path);
            if !exe_path.is_file() {
                return Err(format!("Executable not found: {path}"));
            }
            let mut cmd = Command::new(exe_path);
            cmd.args(args);
            if let Some(dir) = working_dir {
                if Path::new(dir).is_dir() {
                    cmd.current_dir(dir);
                }
            } else if let Some(parent) = exe_path.parent() {
                cmd.current_dir(parent);
            }
            cmd.spawn()
                .map_err(|e| format!("Failed to start executable: {e}"))?;
            Ok(())
        }
    }
}

fn is_allowed_uri(uri: &str) -> bool {
    let lower = uri.to_ascii_lowercase();
    lower.starts_with("steam://")
        || lower.starts_with("com.epicgames.launcher://")
        || lower.starts_with("goggalaxy://")
        || lower.starts_with("ms-xbl-")
        || lower.starts_with("shell:appsfolder\\")
}

pub fn path_mtime_unix(path: &Path) -> u64 {
    fs::metadata(path)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn image_file_to_data_url(path: &Path) -> Option<String> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_COVER_BYTES {
        return None;
    }
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    let mime = match ext.as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        _ => return None,
    };
    let bytes = fs::read(path).ok()?;
    let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
    Some(format!("data:{mime};base64,{b64}"))
}

#[cfg(windows)]
pub mod win_reg {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW, HKEY, KEY_READ, REG_SZ,
        REG_EXPAND_SZ,
    };

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn read_string(root: HKEY, subkey: &str, value_name: &str) -> Option<String> {
        unsafe {
            let sub_w = to_wide(subkey);
            let mut hkey = HKEY::default();
            if RegOpenKeyExW(root, PCWSTR(sub_w.as_ptr()), Some(0), KEY_READ, &mut hkey)
                != ERROR_SUCCESS
            {
                return None;
            }

            let val_w = to_wide(value_name);
            let mut kind = Default::default();
            let mut byte_len: u32 = 0;
            let status = RegQueryValueExW(
                hkey,
                PCWSTR(val_w.as_ptr()),
                None,
                Some(&mut kind),
                None,
                Some(&mut byte_len),
            );
            if status != ERROR_SUCCESS || (kind != REG_SZ && kind != REG_EXPAND_SZ) || byte_len < 2
            {
                let _ = RegCloseKey(hkey);
                return None;
            }

            let mut buf = vec![0u8; byte_len as usize];
            let status2 = RegQueryValueExW(
                hkey,
                PCWSTR(val_w.as_ptr()),
                None,
                Some(&mut kind),
                Some(buf.as_mut_ptr()),
                Some(&mut byte_len),
            );
            let _ = RegCloseKey(hkey);
            if status2 != ERROR_SUCCESS {
                return None;
            }

            let u16_slice: Vec<u16> = buf
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .take_while(|&ch| ch != 0)
                .collect();
            let s = String::from_utf16_lossy(&u16_slice).trim().to_string();
            if s.is_empty() { None } else { Some(s) }
        }
    }

    pub fn list_subkeys(root: HKEY, subkey: &str) -> Vec<String> {
        let mut out = Vec::new();
        unsafe {
            let sub_w = to_wide(subkey);
            let mut hkey = HKEY::default();
            if RegOpenKeyExW(root, PCWSTR(sub_w.as_ptr()), Some(0), KEY_READ, &mut hkey)
                != ERROR_SUCCESS
            {
                return out;
            }

            let mut index: u32 = 0;
            loop {
                let mut name_buf = vec![0u16; 260];
                let mut name_len = name_buf.len() as u32;
                let res = RegEnumKeyExW(
                    hkey,
                    index,
                    Some(windows::core::PWSTR(name_buf.as_mut_ptr())),
                    &mut name_len,
                    None,
                    None,
                    None,
                    None,
                );
                if res != ERROR_SUCCESS {
                    break;
                }
                let name = String::from_utf16_lossy(&name_buf[..name_len as usize]);
                out.push(name);
                index += 1;
            }
            let _ = RegCloseKey(hkey);
        }
        out
    }
}
