//! Local Discord Rich Presence ("Console Vesper") over Discord's Windows IPC named pipe.
//!
//! Pure Rust, zero external crates, zero network calls: talks directly to the local Discord
//! desktop client (`\\.\pipe\discord-ipc-0..9`). Silently stays idle when Discord is not running
//! and reconnects automatically when Discord starts.

use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Discord Application ID of Vesper (users can override it in Settings). Public by nature.
pub const DEFAULT_DISCORD_CLIENT_ID: &str = "1584378586062921778";

/// Icon beside the activity. Pinned to a release: the picture behind it never changes.
const ICON_URL: &str =
    "https://raw.githubusercontent.com/aaronlbrn/vesper/v0.10.0/src-tauri/icons/128x128%402x.png";

const OP_HANDSHAKE: u32 = 0;
const OP_FRAME: u32 = 1;
const OP_CLOSE: u32 = 2;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PresenceActivity {
    pub details: String,
    pub state: String,
    pub started_at: Option<u64>,
}

struct RpcRuntime {
    enabled: AtomicBool,
    client_id: Mutex<String>,
    desired: Mutex<Option<PresenceActivity>>,
    dirty: AtomicBool,
    shutdown: AtomicBool,
}

static RUNTIME: OnceLock<RpcRuntime> = OnceLock::new();

fn runtime() -> &'static RpcRuntime {
    RUNTIME.get_or_init(|| RpcRuntime {
        enabled: AtomicBool::new(false),
        client_id: Mutex::new(DEFAULT_DISCORD_CLIENT_ID.to_string()),
        desired: Mutex::new(None),
        dirty: AtomicBool::new(false),
        shutdown: AtomicBool::new(false),
    })
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn clean_client_id(raw: Option<&str>) -> String {
    let trimmed = raw.unwrap_or("").trim();
    if trimmed.len() >= 15 && trimmed.bytes().all(|b| b.is_ascii_digit()) {
        trimmed.to_string()
    } else {
        DEFAULT_DISCORD_CLIENT_ID.to_string()
    }
}

/// Encodes a Discord IPC frame: `[opcode: u32 LE][length: u32 LE][utf-8 json]`.
pub fn encode_ipc_frame(opcode: u32, payload: &Value) -> Vec<u8> {
    let body = payload.to_string();
    let bytes = body.as_bytes();
    let mut frame = Vec::with_capacity(8 + bytes.len());
    frame.extend_from_slice(&opcode.to_le_bytes());
    frame.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
    frame.extend_from_slice(bytes);
    frame
}

/// Builds a `SET_ACTIVITY` payload for Discord IPC.
pub fn build_set_activity_payload(
    pid: u32,
    activity: Option<&PresenceActivity>,
    nonce: &str,
) -> Value {
    let act = match activity {
        Some(a) => {
            let mut obj = json!({
                "details": a.details,
                "state": a.state,
                "assets": { "large_image": ICON_URL, "large_text": "Vesper" }
            });
            if let Some(start) = a.started_at {
                obj["timestamps"] = json!({ "start": start });
            }
            obj
        }
        None => Value::Null,
    };

    json!({
        "cmd": "SET_ACTIVITY",
        "args": {
            "pid": pid,
            "activity": act
        },
        "nonce": nonce
    })
}

/// Formats a clean console-style activity for a launched game.
pub fn activity_for_game(title: &str, platform: Option<&str>) -> PresenceActivity {
    let clean_title = title.trim();
    let plat = platform.map(str::trim).filter(|s| !s.is_empty());
    let details = match plat {
        Some(p) if !clean_title.to_ascii_lowercase().contains(&p.to_ascii_lowercase()) => {
            tr!("Joue à {clean_title} ({p})", clean_title, p)
        }
        _ => tr!("Joue à {clean_title}", clean_title),
    };
    PresenceActivity {
        details,
        state: tr!("sur Vesper"),
        started_at: Some(unix_now()),
    }
}

/// Formats a clean console-style activity for a Multimedia app (YouTube TV, Stremio, Plex...).
pub fn activity_for_media(app_name: &str) -> PresenceActivity {
    PresenceActivity {
        details: tr!("Regarde {app}", app = app_name.trim()),
        state: tr!("Multimédia · sur Vesper"),
        started_at: Some(unix_now()),
    }
}

/// Formats a clean console-style activity while browsing Vesper menus.
pub fn activity_for_screen(screen: &str, tv_mode: bool, handheld: bool) -> PresenceActivity {
    let details = match screen {
        "library" => tr!("Parcourt sa bibliothèque"),
        "media" => tr!("Onglet Multimédia"),
        _ => tr!("Écran d’accueil"),
    };
    let mode = if tv_mode {
        tr!("Mode Télé · sur Vesper")
    } else if handheld {
        tr!("Console portable · sur Vesper")
    } else {
        tr!("sur Vesper")
    };
    PresenceActivity {
        details,
        state: mode,
        started_at: None,
    }
}

fn update_desired(activity: Option<PresenceActivity>) {
    let rt = runtime();
    if let Ok(mut guard) = rt.desired.lock() {
        *guard = activity;
    }
    rt.dirty.store(true, Ordering::SeqCst);
}

pub fn set_game(title: &str, platform: Option<&str>) {
    update_desired(Some(activity_for_game(title, platform)));
}

pub fn set_media(app_name: &str) {
    update_desired(Some(activity_for_media(app_name)));
}

pub fn set_screen(screen: &str, tv_mode: bool, handheld: bool) {
    update_desired(Some(activity_for_screen(screen, tv_mode, handheld)));
}

pub fn clear() {
    update_desired(None);
}

/// Updates enabled state and optional custom Client ID from persisted settings.
pub fn configure(enabled: bool, custom_client_id: Option<&str>) {
    let rt = runtime();
    let new_id = clean_client_id(custom_client_id);
    if let Ok(mut id) = rt.client_id.lock() {
        if *id != new_id {
            *id = new_id;
        }
    }
    rt.enabled.store(enabled, Ordering::SeqCst);
    rt.dirty.store(true, Ordering::SeqCst);
}

/// Starts the background Discord IPC worker once. Safe to call multiple times.
pub fn start(enabled: bool, custom_client_id: Option<&str>) {
    configure(enabled, custom_client_id);
    static STARTED: OnceLock<()> = OnceLock::new();
    STARTED.get_or_init(|| {
        set_screen("home", false, false);
        let _ = std::thread::Builder::new()
            .name("vesper-discord-rpc".to_string())
            .spawn(worker_loop);
    });
}

pub fn shutdown() {
    let rt = runtime();
    rt.shutdown.store(true, Ordering::SeqCst);
    rt.dirty.store(true, Ordering::SeqCst);
}

#[cfg(windows)]
fn open_discord_pipe() -> Option<std::fs::File> {
    use std::fs::OpenOptions;
    for idx in 0..10 {
        let path = format!(r"\\.\pipe\discord-ipc-{idx}");
        if let Ok(file) = OpenOptions::new().read(true).write(true).open(&path) {
            return Some(file);
        }
    }
    None
}

#[cfg(not(windows))]
fn open_discord_pipe() -> Option<std::fs::File> {
    None
}

fn read_ipc_response(pipe: &mut std::fs::File) -> Result<(u32, String), std::io::Error> {
    use std::io::Read;
    let mut header = [0u8; 8];
    pipe.read_exact(&mut header)?;
    let opcode = u32::from_le_bytes([header[0], header[1], header[2], header[3]]);
    let len = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
    let mut body = String::new();
    if len > 0 && len <= 65_536 {
        let mut buf = vec![0u8; len];
        pipe.read_exact(&mut buf)?;
        body = String::from_utf8_lossy(&buf).to_string();
    }
    Ok((opcode, body))
}

fn send_ipc(pipe: &mut std::fs::File, opcode: u32, payload: &Value) -> Result<(u32, String), std::io::Error> {
    use std::io::Write;
    let frame = encode_ipc_frame(opcode, payload);
    pipe.write_all(&frame)?;
    pipe.flush()?;
    read_ipc_response(pipe)
}

fn worker_loop() {
    let rt = runtime();
    let pid = std::process::id();
    let mut pipe: Option<std::fs::File> = None;
    let mut connected_client_id = String::new();
    let mut warned_client_id = String::new();
    let mut seq: u64 = 0;

    while !rt.shutdown.load(Ordering::SeqCst) {
        let enabled = rt.enabled.load(Ordering::SeqCst);
        let client_id = rt
            .client_id
            .lock()
            .map(|g| g.clone())
            .unwrap_or_else(|_| DEFAULT_DISCORD_CLIENT_ID.to_string());

        if !enabled {
            if let Some(mut p) = pipe.take() {
                seq += 1;
                let clear_payload = build_set_activity_payload(pid, None, &format!("vesper-{seq}"));
                let _ = send_ipc(&mut p, OP_FRAME, &clear_payload);
                let _ = send_ipc(&mut p, OP_CLOSE, &json!({}));
            }
            rt.dirty.store(false, Ordering::SeqCst);
            std::thread::sleep(Duration::from_secs(2));
            continue;
        }

        // Re-handshake if the user changed their Discord Client ID
        if pipe.is_some() && connected_client_id != client_id {
            pipe = None;
        }

        if pipe.is_none() {
            if let Some(mut p) = open_discord_pipe() {
                let hs = json!({ "v": 1, "client_id": client_id });
                match send_ipc(&mut p, OP_HANDSHAKE, &hs) {
                    Ok((op, body)) if op != OP_CLOSE && !body.contains("\"ERROR\"") => {
                        connected_client_id = client_id.clone();
                        warned_client_id.clear();
                        pipe = Some(p);
                        rt.dirty.store(true, Ordering::SeqCst);
                    }
                    Ok((_, body)) => {
                        if warned_client_id != client_id {
                            warned_client_id = client_id.clone();
                            crate::logs::error(format!(
                                "Discord RPC refusé (client_id={client_id}) : {body}"
                            ));
                        }
                    }
                    Err(_) => {}
                }
            }
        }

        if rt.dirty.swap(false, Ordering::SeqCst) {
            if let Some(ref mut p) = pipe {
                let desired = rt.desired.lock().ok().and_then(|g| g.clone());
                seq += 1;
                let payload =
                    build_set_activity_payload(pid, desired.as_ref(), &format!("vesper-{seq}"));
                match send_ipc(p, OP_FRAME, &payload) {
                    Ok((op, _)) if op != OP_CLOSE => {}
                    _ => {
                        pipe = None;
                        rt.dirty.store(true, Ordering::SeqCst);
                    }
                }
            }
        }

        std::thread::sleep(Duration::from_millis(if pipe.is_some() { 800 } else { 4000 }));
    }

    if let Some(mut p) = pipe.take() {
        let clear_payload = build_set_activity_payload(pid, None, "vesper-exit");
        let _ = send_ipc(&mut p, OP_FRAME, &clear_payload);
        let _ = send_ipc(&mut p, OP_CLOSE, &json!({}));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_discord_ipc_frame_header_and_body() {
        let payload = json!({ "v": 1, "client_id": "12345" });
        let frame = encode_ipc_frame(OP_HANDSHAKE, &payload);
        let op = u32::from_le_bytes([frame[0], frame[1], frame[2], frame[3]]);
        let len = u32::from_le_bytes([frame[4], frame[5], frame[6], frame[7]]) as usize;
        assert_eq!(op, 0);
        assert_eq!(len, frame.len() - 8);
        let parsed: Value = serde_json::from_slice(&frame[8..]).unwrap();
        assert_eq!(parsed["client_id"], "12345");
    }

    #[test]
    fn builds_console_presence_for_emulated_game_and_media() {
        let game = activity_for_game("Metroid Prime", Some("GameCube"));
        assert_eq!(game.details, "Joue à Metroid Prime (GameCube)");
        assert_eq!(game.state, "sur Vesper");
        assert!(game.started_at.is_some());

        let media = activity_for_media("Stremio");
        assert_eq!(media.details, "Regarde Stremio");
        assert_eq!(media.state, "Multimédia · sur Vesper");

        let payload = build_set_activity_payload(42, Some(&game), "n1");
        assert_eq!(payload["cmd"], "SET_ACTIVITY");
        assert_eq!(payload["args"]["pid"], 42);
        assert_eq!(
            payload["args"]["activity"]["details"],
            "Joue à Metroid Prime (GameCube)"
        );

        let cleared = build_set_activity_payload(42, None, "n2");
        assert!(cleared["args"]["activity"].is_null());
    }

    #[test]
    fn the_activity_shows_the_icon_of_vesper() {
        let payload = build_set_activity_payload(42, Some(&activity_for_media("Stremio")), "n1");
        let assets = &payload["args"]["activity"]["assets"];
        assert_eq!(assets["large_text"], "Vesper");
        let icon = assets["large_image"].as_str().unwrap();
        // An address works with the application ID of any user, an uploaded picture only with ours
        assert!(icon.starts_with("https://") && icon.ends_with(".png"), "{icon}");
    }

    #[test]
    fn works_without_any_id_to_type() {
        // The placeholder of the first versions, which Discord refused
        assert_ne!(DEFAULT_DISCORD_CLIENT_ID, "1320000000000000000");
        assert_eq!(clean_client_id(Some(DEFAULT_DISCORD_CLIENT_ID)), DEFAULT_DISCORD_CLIENT_ID);
    }

    #[test]
    fn validates_discord_client_id() {
        assert_eq!(clean_client_id(None), DEFAULT_DISCORD_CLIENT_ID);
        assert_eq!(clean_client_id(Some("abc")), DEFAULT_DISCORD_CLIENT_ID);
        assert_eq!(
            clean_client_id(Some("123456789012345678")),
            "123456789012345678"
        );
    }
}
