//! What the friends see on Discord: Vesper while its menus are on screen, then the game itself.
//! Vesper withdraws during a PC game, which Discord or the game tells better. It only names what Discord
//! cannot know: an emulated game, a media app.
//!
//! Pure Rust, zero external crates, zero network calls: talks directly to the local Discord
//! desktop client (`\\.\pipe\discord-ipc-0..9`). Silently stays idle when Discord is not running
//! and reconnects automatically when Discord starts.

use serde_json::{json, Value};
use crate::switcher::{watch_game_pids, WatchTarget};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager};

/// Discord Application ID of Vesper (users can override it in Settings). Public by nature.
pub const DEFAULT_DISCORD_CLIENT_ID: &str = "1584378586062921778";

/// Icon beside the activity. Pinned to a release: the picture behind it never changes.
const ICON_URL: &str =
    "https://raw.githubusercontent.com/aaronlbrn/vesper/v0.10.0/src-tauri/icons/128x128%402x.png";

/// Logos of the media apps, drawn by `scripts/media-logos.ts`. Installed versions read them there: never move them.
const MEDIA_LOGOS: &str = "https://raw.githubusercontent.com/aaronlbrn/vesper/main/docs/images/media";

/// Where the button under the activity leads
const DOWNLOAD_URL: &str = "https://github.com/aaronlbrn/vesper/";

const OP_HANDSHAKE: u32 = 0;
const OP_FRAME: u32 = 1;
const OP_CLOSE: u32 = 2;

/// Discord takes five changes in twenty seconds, no more.
const BEAT: Duration = Duration::from_secs(4);

const PLAYING: u8 = 0;
const WATCHING: u8 = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PresenceActivity {
    /// `PLAYING` or `WATCHING`
    pub kind: u8,
    /// "Playing <details>" in the list of friends, in place of "Playing Vesper"
    pub named: bool,
    pub details: String,
    pub state: String,
    pub started_at: Option<u64>,
    /// Address of the large picture, with Vesper in its corner. `None`: Vesper itself
    pub logo: Option<String>,
}

/// What runs over the menus.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Running {
    Nothing,
    /// A PC game, or a site chosen by the user: Vesper has nothing to say
    Silent,
    Named(PresenceActivity),
}

struct RpcRuntime {
    enabled: AtomicBool,
    in_menus: AtomicBool,
    client_id: Mutex<String>,
    /// Screen of the interface: "home", "library" or "media"
    screen: Mutex<String>,
    /// Media app opened from Vesper, until it closes
    media: Mutex<Option<(Running, WatchTarget)>>,
    shutdown: AtomicBool,
}

static RUNTIME: OnceLock<RpcRuntime> = OnceLock::new();

fn runtime() -> &'static RpcRuntime {
    RUNTIME.get_or_init(|| RpcRuntime {
        enabled: AtomicBool::new(false),
        in_menus: AtomicBool::new(true),
        client_id: Mutex::new(DEFAULT_DISCORD_CLIENT_ID.to_string()),
        screen: Mutex::new("home".to_string()),
        media: Mutex::new(None),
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
            // Under the name of a game or an app, "Download" alone would seem to be about that game
            let download = if a.named { tr!("Télécharger Vesper") } else { tr!("Télécharger") };
            let mut obj = json!({
                "type": a.kind,
                // 0: the name of the application, 2: the details
                "status_display_type": if a.named { 2 } else { 0 },
                "details": a.details,
                "state": a.state,
                "assets": { "large_image": ICON_URL, "large_text": "Vesper" },
                "buttons": [{ "label": download, "url": DOWNLOAD_URL }]
            });
            if let Some(logo) = &a.logo {
                obj["assets"] = json!({
                    "large_image": logo, "large_text": a.details,
                    "small_image": ICON_URL, "small_text": "Vesper"
                });
            }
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

/// Discord refuses a longer text.
fn short(text: &str) -> String {
    text.trim().chars().take(128).collect()
}

/// A game Discord cannot know: it only sees the emulator.
pub fn activity_for_game(title: &str, console: &str, started_at: u64) -> PresenceActivity {
    PresenceActivity {
        kind: PLAYING,
        named: true,
        details: short(title),
        state: short(&format!("{console} · {}", tr!("sur Vesper"))),
        started_at: Some(started_at),
        logo: None,
    }
}

/// A Multimedia app (YouTube TV, Stremio, Plex...), or a site with the address of its icon once it is known.
pub fn activity_for_media(app_name: &str, logo: Option<String>, started_at: u64) -> PresenceActivity {
    PresenceActivity {
        kind: WATCHING,
        named: true,
        details: short(app_name),
        state: tr!("sur Vesper"),
        started_at: Some(started_at),
        logo,
    }
}

fn logo_of(app_id: &str) -> Option<String> {
    Some(format!("{MEDIA_LOGOS}/{app_id}.png"))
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
        kind: PLAYING,
        named: false,
        details,
        state: mode,
        started_at: None,
        logo: None,
    }
}

fn shown(running: Running, menu: Option<PresenceActivity>) -> Option<PresenceActivity> {
    match running {
        Running::Nothing => menu,
        Running::Silent => None,
        Running::Named(activity) => Some(activity),
    }
}

/// What Discord may know of a media app.
pub enum Media<'a> {
    /// One of Vesper, by its id
    App(&'a str),
    /// A site the user agreed to show, by its address
    Site(&'a str),
    /// A site added by the user: its name is never sent
    Hidden,
}

/// A media app was opened.
pub fn media_opened(name: &str, app: Media, target: WatchTarget) {
    let running = match app {
        Media::App(id) => Running::Named(activity_for_media(name, logo_of(id), unix_now())),
        Media::Site(_) => Running::Named(activity_for_media(name, None, unix_now())),
        Media::Hidden => Running::Silent,
    };
    if let Ok(mut media) = runtime().media.lock() {
        *media = Some((running.clone(), target));
    }
    // The icon of a site takes a moment to find: the site shows without it until then
    if let (Media::Site(url), true) = (app, runtime().enabled.load(Ordering::SeqCst)) {
        let url = url.to_string();
        std::thread::spawn(move || {
            if let Some(icon) = crate::site_icon::find(&url) {
                if let Ok(mut media) = runtime().media.lock() {
                    add_logo(&mut media, &running, icon);
                }
            }
        });
    }
}

/// Something else may have been opened, or the site closed, while its icon was looked for.
fn add_logo(media: &mut Option<(Running, WatchTarget)>, site: &Running, icon: String) {
    if let Some((now, _)) = media.as_mut().filter(|(now, _)| now == site) {
        if let Running::Named(activity) = now {
            activity.logo = Some(icon);
        }
    }
}

pub fn set_screen(screen: &str) {
    if let Ok(mut known) = runtime().screen.lock() {
        *known = screen.to_string();
    }
}

fn running() -> Running {
    if let Some(game) = crate::play::now_playing() {
        return match game.console {
            Some(console) => Running::Named(activity_for_game(&game.title, &console, game.start_unix)),
            None => Running::Silent,
        };
    }
    if let Ok(mut media) = runtime().media.lock() {
        if media.as_ref().is_some_and(|(_, target)| watch_game_pids(target).is_empty()) {
            *media = None;
        }
        if let Some((running, _)) = media.as_ref() {
            return running.clone();
        }
    }
    // Started without Vesper
    if crate::running_game::is_game_in_front() {
        return Running::Silent;
    }
    Running::Nothing
}

/// Only while the menus are on screen: Vesper often waits near the clock all day.
fn menu(app: &AppHandle) -> Option<PresenceActivity> {
    let window = app.get_webview_window("tv")?;
    if !window.is_visible().unwrap_or(false) || window.is_minimized().unwrap_or(true) {
        return None;
    }
    let state = app.state::<crate::AppState>();
    let handheld = state.persisted.lock().is_ok_and(|p| p.global_profile.handheld_mode);
    let screen = runtime().screen.lock().map(|s| s.clone()).unwrap_or_default();
    Some(activity_for_screen(&screen, state.tv_mode_active.load(Ordering::SeqCst), handheld))
}

/// Follows the settings.
pub fn configure(profile: &crate::settings::GlobalTvProfile) {
    let rt = runtime();
    if let Ok(mut id) = rt.client_id.lock() {
        *id = clean_client_id(profile.discord_client_id.as_deref());
    }
    rt.in_menus.store(profile.discord_in_menus, Ordering::SeqCst);
    rt.enabled.store(profile.discord_rpc_enabled, Ordering::SeqCst);
}

/// Starts the background Discord IPC worker once. Safe to call multiple times.
pub fn start(app: &AppHandle) {
    static STARTED: OnceLock<()> = OnceLock::new();
    STARTED.get_or_init(|| {
        let app = app.clone();
        let _ = std::thread::Builder::new()
            .name("vesper-discord-rpc".to_string())
            .spawn(move || worker_loop(&app));
    });
}

pub fn shutdown() {
    runtime().shutdown.store(true, Ordering::SeqCst);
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

fn worker_loop(app: &AppHandle) {
    let rt = runtime();
    let pid = std::process::id();
    let mut pipe: Option<std::fs::File> = None;
    let mut connected_client_id = String::new();
    let mut warned_client_id = String::new();
    let mut seq: u64 = 0;
    // What Discord shows for Vesper; `None` when it was never told
    let mut told: Option<Option<PresenceActivity>> = None;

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
            std::thread::sleep(BEAT);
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
                        told = None;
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

        if let Some(ref mut p) = pipe {
            let wanted = shown(running(), rt.in_menus.load(Ordering::SeqCst).then(|| menu(app)).flatten());
            if told.as_ref() != Some(&wanted) {
                seq += 1;
                let payload = build_set_activity_payload(pid, wanted.as_ref(), &format!("vesper-{seq}"));
                match send_ipc(p, OP_FRAME, &payload) {
                    Ok((op, _)) if op != OP_CLOSE => told = Some(wanted),
                    _ => pipe = None,
                }
            }
        }

        std::thread::sleep(BEAT);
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

    fn sent(activity: &PresenceActivity) -> Value {
        build_set_activity_payload(42, Some(activity), "n1")["args"]["activity"].clone()
    }

    #[test]
    fn an_emulated_game_is_named_in_place_of_vesper() {
        let game = sent(&activity_for_game("Metroid Prime", "GameCube", 1000));
        assert_eq!(game["details"], "Metroid Prime");
        assert_eq!(game["state"], "GameCube · sur Vesper");
        // "Playing Metroid Prime" in the list of friends, not "Playing Vesper"
        assert_eq!((game["type"].as_u64(), game["status_display_type"].as_u64()), (Some(0), Some(2)));
        assert_eq!(game["timestamps"]["start"], 1000);
    }

    #[test]
    fn a_media_app_is_watched() {
        let media = sent(&activity_for_media("Netflix", logo_of("netflix"), 1000));
        assert_eq!(media["details"], "Netflix");
        assert_eq!((media["type"].as_u64(), media["status_display_type"].as_u64()), (Some(3), Some(2)));
    }

    #[test]
    fn the_menus_are_vesper_itself() {
        let menu = sent(&activity_for_screen("library", true, false));
        assert_eq!(menu["details"], "Parcourt sa bibliothèque");
        assert_eq!((menu["type"].as_u64(), menu["status_display_type"].as_u64()), (Some(0), Some(0)));
        assert!(menu.get("timestamps").is_none());
        let payload = build_set_activity_payload(42, None, "n2");
        assert_eq!((payload["cmd"].as_str(), payload["args"]["pid"].as_u64()), (Some("SET_ACTIVITY"), Some(42)));
        assert!(payload["args"]["activity"].is_null());
    }

    #[test]
    fn a_very_long_title_is_not_refused_by_discord() {
        let game = sent(&activity_for_game(&"é".repeat(300), "SNES", 0));
        assert_eq!(game["details"].as_str().unwrap().chars().count(), 128);
    }

    #[test]
    fn vesper_is_silent_during_a_game() {
        let menu = || Some(activity_for_screen("home", false, false));
        let emulated = activity_for_game("Metroid Prime", "GameCube", 0);
        assert_eq!(shown(Running::Nothing, menu()), menu());
        // Discord, or the game itself, tells what is played
        assert_eq!(shown(Running::Silent, menu()), None);
        assert_eq!(shown(Running::Named(emulated.clone()), menu()), Some(emulated.clone()));
        assert_eq!(shown(Running::Named(emulated.clone()), None), Some(emulated));
        assert_eq!(shown(Running::Nothing, None), None);
    }

    #[test]
    fn a_media_app_shows_its_logo_with_vesper_in_the_corner() {
        let media = sent(&activity_for_media("Netflix", logo_of("netflix"), 0));
        let assets = &media["assets"];
        assert_eq!(assets["large_image"], format!("{MEDIA_LOGOS}/netflix.png"));
        assert_eq!(assets["large_text"], "Netflix");
        assert_eq!((&assets["small_image"], assets["small_text"].as_str()), (&json!(ICON_URL), Some("Vesper")));
    }

    #[test]
    fn the_icon_of_a_site_joins_it_only_while_it_is_open() {
        let target = || WatchTarget::ExactExe("chrome.exe".into());
        let arte = Running::Named(activity_for_media("Arte", None, 5));
        let logo = |media: &Option<(Running, WatchTarget)>| match media {
            Some((Running::Named(activity), _)) => sent(activity)["assets"]["large_image"].as_str().unwrap().to_string(),
            _ => String::new(),
        };
        let mut media = Some((arte.clone(), target()));
        assert_eq!(logo(&media), ICON_URL);
        add_logo(&mut media, &arte, "https://arte.tv/icon.png".into());
        assert_eq!(logo(&media), "https://arte.tv/icon.png");

        for other in [Running::Named(activity_for_media("Netflix", logo_of("netflix"), 9)), Running::Silent] {
            let mut media = Some((other.clone(), target()));
            add_logo(&mut media, &arte, "https://arte.tv/icon.png".into());
            assert_eq!(media.unwrap().0, other);
        }
        let mut closed = None;
        add_logo(&mut closed, &arte, "https://arte.tv/icon.png".into());
        assert!(closed.is_none());
    }

    #[test]
    fn every_media_app_has_its_logo() {
        let logos = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/images/media");
        for app in crate::media_apps::list_media_apps(&Default::default(), &[]) {
            let logo = logos.join(format!("{}.png", app.id));
            assert!(logo.is_file(), "{} : npx tsx scripts/media-logos.ts", logo.display());
        }
    }

    #[test]
    fn the_activity_shows_the_icon_of_vesper() {
        let game = sent(&activity_for_game("Metroid Prime", "GameCube", 0));
        let assets = &game["assets"];
        assert!(assets.get("small_image").is_none());
        assert_eq!(assets["large_text"], "Vesper");
        let icon = assets["large_image"].as_str().unwrap();
        // An address works with the application ID of any user, an uploaded picture only with ours
        assert!(icon.starts_with("https://") && icon.ends_with(".png"), "{icon}");
    }

    #[test]
    fn a_button_leads_to_vesper() {
        let menu = sent(&activity_for_screen("home", false, false));
        assert_eq!(menu["buttons"], json!([{ "label": "Télécharger", "url": "https://github.com/aaronlbrn/vesper/" }]));
        // Not "Download" under the name of a game: it is not the game that is downloaded
        for named in [activity_for_game("Metroid Prime", "GameCube", 0), activity_for_media("Netflix", logo_of("netflix"), 0)] {
            assert_eq!(sent(&named)["buttons"][0]["label"], "Télécharger Vesper");
        }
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
