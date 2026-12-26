//! PS5-style instant replay clips and screenshots for Vesper (Windows 11).
//!
//! Pipeline:
//! - Monitor capture via Windows.Graphics.Capture (`CreateForMonitor`, anti-cheat safe:
//!   no process handles, no injection/hooks, no overlays, automatic DWM HDR-to-SDR tonemapping).
//! - GPU scaling and NV12 conversion via D3D11 Video Processor.
//! - Hardware-only asynchronous H.264 Media Foundation MFT bound to D3D11 (`IMFDXGIDeviceManager`).
//! - System audio via WASAPI loopback (`eRender` only, never microphone) encoded to AAC-LC on QPC clock.
//! - Compressed circular buffer always starting on a keyframe, remuxed to MP4 without re-encoding.

#[cfg(windows)]
mod audio;
#[cfg(windows)]
mod capture;
#[cfg(windows)]
mod encoder;
#[cfg(windows)]
mod muxer;
mod protocol;
mod ring_buffer;
mod storage;

pub use protocol::{clip_url, SCHEME};
pub use storage::{folder_for, is_writable, resolve_inside_folder, same_folder};

use ring_buffer::{ReplayRingBuffer, VideoCodecConfig, TICKS_PER_SEC};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, UNIX_EPOCH};

const THUMB_MAX_WIDTH: u32 = 640;
const NV12_POOL_SIZE: usize = 8;

/// Replay buffer and capture configuration. Disabled by default.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ClipOptions {
    pub enabled: bool,
    /// Replay window in seconds (typically 30, 60, or 120).
    pub seconds: u32,
    pub folder: PathBuf,
    /// Folders of earlier clips. The first takes over when `folder` is gone: a drive unplugged loses no clip
    pub others: Vec<PathBuf>,
    /// Target vertical resolution (1080 by default, 1440, 2160). Never upscaled above monitor height.
    pub height: u32,
    /// Target frame rate (60 by default).
    pub fps: u32,
}

impl Default for ClipOptions {
    fn default() -> Self {
        Self {
            enabled: false,
            seconds: 60,
            folder: default_clips_folder(),
            others: Vec::new(),
            height: 1080,
            fps: 60,
        }
    }
}

impl ClipOptions {
    fn normalized(mut self) -> Self {
        self.seconds = if self.seconds == 0 {
            60
        } else {
            self.seconds.clamp(1, 300)
        };
        self.height = if self.height == 0 {
            1080
        } else {
            (self.height.clamp(360, 2160)) & !1
        };
        self.fps = if self.fps == 0 {
            60
        } else {
            self.fps.clamp(15, 120)
        };
        if self.folder.as_os_str().is_empty() {
            self.folder = default_clips_folder();
        }
        self
    }
}

impl ClipOptions {
    fn folder_now(&self) -> PathBuf {
        if fs::create_dir_all(&self.folder).is_ok() {
            return self.folder.clone();
        }
        let instead = self.others.iter().find(|other| fs::create_dir_all(other).is_ok());
        if instead.is_some() {
            crate::logs::error("Clips : dossier choisi introuvable, le clip va dans l’autre");
        }
        instead.unwrap_or(&self.folder).clone()
    }
}

fn default_clips_folder() -> PathBuf {
    if let Ok(profile) = std::env::var("USERPROFILE") {
        return PathBuf::from(profile).join("Videos").join("Vesper Clips");
    }
    PathBuf::from("Vesper Clips")
}

/// Metadata for a saved video clip or screenshot.
#[derive(Clone, Debug, Serialize)]
pub struct Clip {
    pub id: String,
    pub game: String,
    /// `"video"` or `"image"`.
    pub kind: String,
    /// `vesper-clip` URL ready for WebView `<video>` / `<img>` elements.
    pub path: String,
    /// Unix timestamp in seconds.
    pub created: u64,
    pub duration_ms: Option<u64>,
    pub size: u64,
    /// `vesper-clip` URL for the JPEG thumbnail (or the image itself for screenshots).
    pub thumb: Option<String>,
}

/// Current state of the hardware clip recorder.
#[derive(Clone, Debug, Serialize)]
pub struct ClipStatus {
    pub available: bool,
    pub enabled: bool,
    pub recording: bool,
    pub buffered_seconds: u32,
    pub message: String,
    /// The Share button of the Xbox Series controllers can be read on this PC
    pub share_button: bool,
}

#[cfg(windows)]
struct ScreenshotRequest {
    dest_path: PathBuf,
    reply: mpsc::SyncSender<Result<(), String>>,
}

struct ActiveSession {
    stop: Arc<AtomicBool>,
    ring: Arc<Mutex<ReplayRingBuffer>>,
    recording: Arc<AtomicBool>,
    last_error: Arc<Mutex<Option<String>>>,
    #[cfg(windows)]
    screenshot_req: Arc<Mutex<Option<ScreenshotRequest>>>,
    height: u32,
    fps: u32,
    video_thread: Option<JoinHandle<()>>,
    audio_thread: Option<JoinHandle<()>>,
}

impl ActiveSession {
    fn shutdown(mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.video_thread.take() {
            let _ = h.join();
        }
        if let Some(h) = self.audio_thread.take() {
            let _ = h.join();
        }
        if let Ok(mut guard) = self.ring.lock() {
            guard.clear();
        }
    }
}

struct ClipManager {
    options: ClipOptions,
    active_game: bool,
    game_title: String,
    monitor: Option<isize>,
    available: Option<Result<String, String>>,
    session: Option<ActiveSession>,
}

impl Default for ClipManager {
    fn default() -> Self {
        Self {
            options: ClipOptions::default(),
            active_game: false,
            game_title: tr!("Jeu"),
            monitor: None,
            available: None,
            session: None,
        }
    }
}

fn manager() -> &'static Mutex<ClipManager> {
    static MANAGER: OnceLock<Mutex<ClipManager>> = OnceLock::new();
    MANAGER.get_or_init(|| Mutex::new(ClipManager::default()))
}

fn configured_folders() -> Vec<PathBuf> {
    manager()
        .lock()
        .map(|m| std::iter::once(&m.options.folder).chain(&m.options.others).cloned().collect())
        .unwrap_or_default()
}

/// The folder that holds this clip, among those Vesper uses.
pub fn folder_of<'a>(folders: &'a [PathBuf], id: &str) -> Option<&'a PathBuf> {
    folders.iter().find(|folder| storage::resolve_inside_folder(folder, id, true).is_ok())
}

/// Updates replay capture options. Recording remains disabled by default until `enabled` is set to `true`
/// and a game is marked active with [`set_active`].
pub fn configure(options: ClipOptions) {
    let options = options.normalized();
    let old_session: Option<ActiveSession>;

    {
        let Ok(mut mgr) = manager().lock() else {
            return;
        };
        let need_restart = mgr.session.as_ref().is_some_and(|s| {
            !options.enabled || s.height != options.height || s.fps != options.fps
        });

        mgr.options = options.clone();

        if need_restart {
            old_session = mgr.session.take();
        } else {
            old_session = None;
            if let Some(ref s) = mgr.session {
                if let Ok(mut rb) = s.ring.lock() {
                    rb.set_max_seconds(options.seconds);
                }
            }
        }
    }

    if let Some(session) = old_session {
        session.shutdown();
    }

    reconcile_session();
}

/// Starts or stops the replay buffer for the active game session.
/// Zero background threads or GPU resources run when disabled or when no game is active.
pub fn set_active(active: bool, title: Option<String>, monitor: Option<isize>) {
    let old_session: Option<ActiveSession>;

    {
        let Ok(mut mgr) = manager().lock() else {
            return;
        };
        mgr.active_game = active;
        // A failed start is tried again with the next game
        if !active && matches!(mgr.available, Some(Err(_))) {
            mgr.available = None;
        }
        if let Some(t) = title.filter(|s| !s.trim().is_empty()) {
            mgr.game_title = t;
        } else if !active {
            mgr.game_title = tr!("Jeu");
        }

        let monitor_changed = mgr.monitor != monitor;
        mgr.monitor = monitor;

        if !active || monitor_changed {
            old_session = mgr.session.take();
        } else {
            old_session = None;
        }
    }

    if let Some(session) = old_session {
        session.shutdown();
    }

    reconcile_session();
}

fn reconcile_session() {
    let params = {
        let Ok(mut mgr) = manager().lock() else {
            return;
        };
        if !mgr.options.enabled || !mgr.active_game {
            return;
        }
        if mgr.session.is_some() {
            return;
        }
        let hw = ensure_hw_probed(&mut mgr);
        if hw.is_err() {
            return;
        }
        (
            mgr.options.seconds,
            mgr.options.height,
            mgr.options.fps,
            mgr.monitor,
        )
    };

    #[cfg(windows)]
    {
        let (seconds, height, fps, monitor) = params;
        match start_windows_session(seconds, height, fps, monitor) {
            Ok(session) => {
                let mut drop_new = None;
                if let Ok(mut mgr) = manager().lock() {
                    if mgr.options.enabled && mgr.active_game && mgr.session.is_none() {
                        mgr.session = Some(session);
                    } else {
                        drop_new = Some(session);
                    }
                } else {
                    drop_new = Some(session);
                }
                if let Some(s) = drop_new {
                    s.shutdown();
                }
            }
            Err(err) => {
                if let Ok(mut mgr) = manager().lock() {
                    mgr.available = Some(Err(err));
                }
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = params;
    }
}

fn ensure_hw_probed(mgr: &mut ClipManager) -> Result<String, String> {
    if let Some(ref cached) = mgr.available {
        return cached.clone();
    }
    #[cfg(windows)]
    let res = encoder::probe_hardware_h264_encoder();
    #[cfg(not(windows))]
    let res = Err(crate::lang::technical("Capture vidéo prise en charge uniquement sous Windows."));
    mgr.available = Some(res.clone());
    res
}

/// Returns current availability, recording state, buffered duration, and a user-facing French message.
pub fn status() -> ClipStatus {
    let Ok(mut mgr) = manager().lock() else {
        return ClipStatus {
            available: false,
            enabled: false,
            recording: false,
            buffered_seconds: 0,
            message: crate::lang::technical("État de capture indisponible."),
            share_button: false,
        };
    };

    let hw_res = ensure_hw_probed(&mut mgr);
    let available = hw_res.is_ok();
    let enabled = mgr.options.enabled;

    if let Some(ref session) = mgr.session {
        let recording = session.recording.load(Ordering::Relaxed);
        let buffered_seconds = session
            .ring
            .lock()
            .map(|r| r.buffered_seconds())
            .unwrap_or(0);
        let err_msg = session
            .last_error
            .lock()
            .ok()
            .and_then(|e| e.clone())
            .unwrap_or_default();
        let message = if !err_msg.is_empty() {
            err_msg
        } else if recording {
            tr!("Les {buffered_seconds} dernières secondes sont gardées.", buffered_seconds)
        } else {
            tr!("La capture se prépare…")
        };
        return ClipStatus {
            available,
            enabled,
            recording,
            buffered_seconds,
            message,
            share_button: crate::share_button::is_available(),
        };
    }

    let message = match hw_res {
        Err(err) => err,
        Ok(_) if !enabled => tr!("L’enregistrement de clips est désactivé."),
        Ok(_) => tr!("En attente d’un jeu actif."),
    };

    ClipStatus {
        available,
        enabled,
        recording: false,
        buffered_seconds: 0,
        message,
        share_button: crate::share_button::is_available(),
    }
}

/// Saves the current circular replay buffer to `folder/<game>/YYYY-MM-DD HH-MM-SS.mp4`
/// without re-encoding and without interrupting live recording, then generates a JPEG thumbnail.
pub fn save_clip() -> Result<Clip, String> {
    #[cfg(not(windows))]
    {
        Err("Capture de clips disponible uniquement sous Windows.".to_string())
    }

    #[cfg(windows)]
    {
        let (options, game_title, snapshot) = {
            let mgr = manager()
                .lock()
                .map_err(crate::lang::technical)?;
            if !mgr.options.enabled {
                return Err(tr!("L’enregistrement de clips est désactivé."));
            }
            let session = mgr
                .session
                .as_ref()
                .ok_or_else(|| tr!("Aucun jeu n’est en cours."))?;
            let snap = session
                .ring
                .lock()
                .map_err(|_| crate::lang::technical("Mémoire tampon inaccessible."))?
                .snapshot()
                .ok_or_else(|| {
                    tr!("L’enregistrement vient de commencer : réessayez dans un instant.")
                })?;
            (mgr.options.clone(), mgr.game_title.clone(), snap)
        };
        let folder = options.folder_now();

        storage::check_free_space(&folder, snapshot.estimated_bytes())?;

        let stem = storage::current_local_stem();
        let (final_path, temp_path, rel_id) =
            storage::allocate_output_paths(&folder, &game_title, &stem, "mp4")?;

        if let Err(err) = muxer::write_mp4_passthrough(&snapshot, &temp_path) {
            let _ = fs::remove_file(&temp_path);
            return Err(err);
        }
        storage::commit_temp_file(&temp_path, &final_path)?;

        // Generate JPEG thumbnail into `.thumbs/<game>/<stem>.jpg`.
        let thumb_url = generate_clip_thumbnail(&folder, &rel_id, &final_path);

        let meta = fs::metadata(&final_path)
            .map_err(|e| crate::lang::technical(format!("Impossible de lire les informations du clip : {e}")))?;
        let created = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let duration_ms = storage::read_mp4_duration_ms(&final_path).or(Some(snapshot.duration_ms));
        let game = storage::sanitize_game_name(&game_title);

        Ok(Clip {
            id: rel_id.clone(),
            game,
            kind: "video".to_string(),
            path: clip_url(&rel_id),
            created,
            duration_ms,
            size: meta.len(),
            thumb: thumb_url,
        })
    }
}

#[cfg(windows)]
fn generate_clip_thumbnail(folder: &Path, video_rel_id: &str, mp4_path: &Path) -> Option<String> {
    let thumb_rel = storage::thumb_rel_for_video_id(video_rel_id)?;
    let thumb_final = folder.join(thumb_rel.replace('/', std::path::MAIN_SEPARATOR_STR));
    let parent = thumb_final.parent()?;
    fs::create_dir_all(parent).ok()?;
    let tmp_name = format!(".{}.tmp.jpg", thumb_final.file_stem()?.to_string_lossy());
    let thumb_temp = parent.join(tmp_name);

    if muxer::generate_jpeg_thumbnail(mp4_path, &thumb_temp, THUMB_MAX_WIDTH).is_ok()
        && storage::commit_temp_file(&thumb_temp, &thumb_final).is_ok()
    {
        Some(clip_url(&thumb_rel))
    } else {
        let _ = fs::remove_file(&thumb_temp);
        None
    }
}

/// Captures a full-resolution PNG screenshot to `folder/<game>/YYYY-MM-DD HH-MM-SS.png`.
pub fn screenshot() -> Result<Clip, String> {
    #[cfg(not(windows))]
    {
        Err(crate::lang::technical("Capture d’écran disponible uniquement sous Windows."))
    }

    #[cfg(windows)]
    {
        let (options, game_title, monitor, live_slot) = {
            let mgr = manager()
                .lock()
                .map_err(crate::lang::technical)?;
            let slot = mgr.session.as_ref().map(|s| Arc::clone(&s.screenshot_req));
            (
                mgr.options.clone(),
                mgr.game_title.clone(),
                mgr.monitor,
                slot,
            )
        };
        let folder = options.folder_now();

        // Reserve at least 32 MiB (+ safety margin) for a 4K PNG screenshot.
        storage::check_free_space(&folder, 32 * 1024 * 1024)?;

        let stem = storage::current_local_stem();
        let (final_path, temp_path, rel_id) =
            storage::allocate_output_paths(&folder, &game_title, &stem, "png")?;

        let capture_res = if let Some(req_slot) = live_slot {
            let (tx, rx) = mpsc::sync_channel(1);
            if let Ok(mut guard) = req_slot.lock() {
                *guard = Some(ScreenshotRequest {
                    dest_path: temp_path.clone(),
                    reply: tx,
                });
            }
            match rx.recv_timeout(Duration::from_secs(3)) {
                Ok(res) => res,
                Err(_) => {
                    if let Ok(mut guard) = req_slot.lock() {
                        *guard = None;
                    }
                    capture::capture_single_screenshot(monitor, &temp_path)
                }
            }
        } else {
            let _com = encoder::ComGuard::init();
            capture::capture_single_screenshot(monitor, &temp_path)
        };

        if let Err(err) = capture_res {
            let _ = fs::remove_file(&temp_path);
            return Err(err);
        }
        storage::commit_temp_file(&temp_path, &final_path)?;

        let meta = fs::metadata(&final_path)
            .map_err(|e| crate::lang::technical(format!("Impossible de lire la capture d’écran : {e}")))?;
        let created = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let url = clip_url(&rel_id);

        Ok(Clip {
            id: rel_id,
            game: storage::sanitize_game_name(&game_title),
            kind: "image".to_string(),
            path: url.clone(),
            created,
            duration_ms: None,
            size: meta.len(),
            thumb: Some(url),
        })
    }
}

#[cfg(windows)]
pub use capture::Picture;

/// The screen as it is now. WinRT must be ready on the thread: done here.
#[cfg(windows)]
pub fn grab_screen(monitor: isize) -> Result<Picture, String> {
    let _com = encoder::ComGuard::init();
    capture::grab(Some(monitor))
}

#[cfg(windows)]
pub fn save_jpeg(picture: &Picture, max_width: u32, dest: &Path) -> Result<(), String> {
    let _com = encoder::ComGuard::init();
    let (width, height) = (picture.width, picture.height);
    capture::write_bgra_image_wic(&picture.bgra, width, height, Some(max_width), capture::ImageFormat::Jpeg, dest)
}

/// Can the screen be captured without anything showing on it?
pub fn capture_is_discreet() -> bool {
    #[cfg(windows)]
    return capture::can_hide_border();
    #[cfg(not(windows))]
    false
}

/// Shortest part worth keeping: the pictures are cut on whole seconds.
const TRIM_MIN_MS: u64 = 1000;

/// Copies the part of a clip between two moments into a new clip of the same game, without encoding it again: it starts on
/// the full picture just before `start_ms`, at most a second earlier. The clip itself is left as it is.
#[cfg(windows)]
pub fn trim(folder: &Path, id: &str, start_ms: u64, end_ms: u64) -> Result<Clip, String> {
    let source = storage::resolve_inside_folder(folder, id, false)?;
    let is_video = storage::mime_for_clip_path(&source) == Some("video/mp4");
    if !is_video || end_ms < start_ms.saturating_add(TRIM_MIN_MS) {
        return Err(tr!("Gardez au moins une seconde."));
    }
    let game = id.replace('\\', "/").rsplit_once('/').map(|(game, _)| game.to_string()).unwrap_or_else(|| tr!("Jeu"));
    let size = fs::metadata(&source).map(|m| m.len()).unwrap_or(0);
    storage::check_free_space(folder, size)?;
    let stem = storage::current_local_stem();
    let (final_path, temp_path, rel_id) = storage::allocate_output_paths(folder, &game, &stem, "mp4")?;
    if let Err(e) = muxer::copy_part(&source, &temp_path, start_ms, end_ms) {
        let _ = fs::remove_file(&temp_path);
        crate::logs::error(format!("Découpe du clip : {e}"));
        return Err(tr!("Ce clip n’a pas pu être raccourci."));
    }
    storage::commit_temp_file(&temp_path, &final_path)?;
    let thumb = generate_clip_thumbnail(folder, &rel_id, &final_path);
    let meta = fs::metadata(&final_path).map_err(crate::lang::technical)?;
    let created = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
    Ok(Clip {
        path: clip_url(&rel_id),
        id: rel_id,
        game: storage::sanitize_game_name(&game),
        kind: "video".to_string(),
        created,
        duration_ms: storage::read_mp4_duration_ms(&final_path),
        size: meta.len(),
        thumb,
    })
}

/// Lists all clips and screenshots of these folders, newest first. A clip copied from one to the other counts once.
pub fn list(folders: &[PathBuf]) -> Vec<Clip> {
    let mut seen = std::collections::HashSet::new();
    let mut clips: Vec<Clip> = folders.iter().flat_map(|folder| storage::list_clips(folder)).collect();
    clips.retain(|clip| seen.insert(clip.id.clone()));
    clips.sort_by(|a, b| b.created.cmp(&a.created).then_with(|| b.id.cmp(&a.id)));
    clips
}

/// Moves a clip inside `folder` to the Windows Recycle Bin. Refuses any path outside `folder`.
pub fn delete(folder: &Path, id: &str) -> Result<(), String> {
    storage::delete_clip(folder, id)
}

/// Opens Windows File Explorer with the clip selected. Refuses any path outside `folder`.
pub fn reveal(folder: &Path, id: &str) -> Result<(), String> {
    storage::reveal_clip(folder, id)
}

/// Serves clips and thumbnails off the main thread for Tauri's `vesper-clip` URI scheme protocol,
/// with full HTTP Range (`206 Partial Content`) support and strict confinement to the configured folder.
pub fn handle_clip_protocol<R: tauri::Runtime>(
    _ctx: tauri::UriSchemeContext<'_, R>,
    request: tauri::http::Request<Vec<u8>>,
    responder: tauri::UriSchemeResponder,
) {
    tauri::async_runtime::spawn_blocking(move || {
        let response = protocol::handle_request_in_folders(&configured_folders(), &request);
        responder.respond(response);
    });
}

#[cfg(windows)]
fn lower_capture_thread_priority() {
    use windows::Win32::System::Threading::{
        GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
    };
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
    }
}

#[cfg(windows)]
fn start_windows_session(
    seconds: u32,
    height: u32,
    fps: u32,
    monitor: Option<isize>,
) -> Result<ActiveSession, String> {
    let stop = Arc::new(AtomicBool::new(false));
    let ring = Arc::new(Mutex::new(ReplayRingBuffer::new(seconds)));
    let recording = Arc::new(AtomicBool::new(false));
    let last_error = Arc::new(Mutex::new(None));
    let screenshot_req: Arc<Mutex<Option<ScreenshotRequest>>> = Arc::new(Mutex::new(None));

    let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<(), String>>(1);

    let v_stop = Arc::clone(&stop);
    let v_ring = Arc::clone(&ring);
    let v_rec = Arc::clone(&recording);
    let v_err = Arc::clone(&last_error);
    let v_shot = Arc::clone(&screenshot_req);

    let video_thread = thread::Builder::new()
        .name("vesper-clip-video".to_string())
        .spawn(move || {
            lower_capture_thread_priority();
            run_video_loop(
                v_stop, v_ring, v_rec, v_err, v_shot, height, fps, monitor, ready_tx,
            );
        })
        .map_err(|e| crate::lang::technical(format!("Impossible de démarrer le fil de capture vidéo : {e}")))?;

    // Wait briefly for initial hardware pipeline verification so hard errors surface immediately.
    match ready_rx.recv_timeout(Duration::from_secs(4)) {
        Ok(Ok(())) => {}
        Ok(Err(err)) => {
            stop.store(true, Ordering::SeqCst);
            let _ = video_thread.join();
            return Err(err);
        }
        Err(_) => {
            // Still initializing (e.g. during display mode switch): let it keep retrying in background.
        }
    }

    let a_stop = Arc::clone(&stop);
    let a_ring = Arc::clone(&ring);
    let audio_thread = thread::Builder::new()
        .name("vesper-clip-audio".to_string())
        .spawn(move || {
            lower_capture_thread_priority();
            audio::run_audio_loop(a_stop, a_ring);
        })
        .ok();

    Ok(ActiveSession {
        stop,
        ring,
        recording,
        last_error,
        screenshot_req,
        height,
        fps,
        video_thread: Some(video_thread),
        audio_thread,
    })
}

#[cfg(windows)]
#[allow(clippy::too_many_arguments)]
fn run_video_loop(
    stop: Arc<AtomicBool>,
    ring: Arc<Mutex<ReplayRingBuffer>>,
    recording: Arc<AtomicBool>,
    last_error: Arc<Mutex<Option<String>>>,
    screenshot_req: Arc<Mutex<Option<ScreenshotRequest>>>,
    target_height: u32,
    fps: u32,
    monitor: Option<isize>,
    ready_tx: mpsc::SyncSender<Result<(), String>>,
) {
    let _com = encoder::ComGuard::init();
    let _mf = match encoder::MfGuard::startup() {
        Ok(g) => g,
        Err(err) => {
            let _ = ready_tx.try_send(Err(err));
            return;
        }
    };

    let mut ready_tx = Some(ready_tx);
    let mut backoff_ms = 100u64;
    let frame_interval = Duration::from_nanos(1_000_000_000u64 / (fps.max(1) as u64));
    let frame_dur_100ns = TICKS_PER_SEC / (fps.max(1) as i64);

    while !stop.load(Ordering::Relaxed) {
        let cap = match capture::CaptureDevice::open(monitor) {
            Ok(c) => c,
            Err(err) => {
                set_error(&last_error, Some(err));
                recording.store(false, Ordering::Relaxed);
                sleep_interruptible(&stop, backoff_ms);
                backoff_ms = (backoff_ms * 2).min(2000);
                continue;
            }
        };

        let mut dupl = match capture::MonitorCapturer::new(&cap) {
            Ok(d) => d,
            Err(err) => {
                set_error(&last_error, Some(err));
                recording.store(false, Ordering::Relaxed);
                sleep_interruptible(&stop, backoff_ms);
                backoff_ms = (backoff_ms * 2).min(2000);
                continue;
            }
        };

        let (dst_w, dst_h) =
            capture::compute_output_dimensions(dupl.src_width, dupl.src_height, target_height);

        let mut vp = match capture::GpuVideoProcessor::new(
            &cap.device,
            &cap.context,
            dupl.last_frame(),
            dupl.src_width,
            dupl.src_height,
            dst_w,
            dst_h,
            NV12_POOL_SIZE,
        ) {
            Ok(v) => v,
            Err(err) => {
                if let Some(tx) = ready_tx.take() {
                    let _ = tx.try_send(Err(err.clone()));
                }
                set_error(&last_error, Some(err));
                recording.store(false, Ordering::Relaxed);
                return;
            }
        };

        let mut enc = match encoder::HardwareH264Encoder::new(&cap.device, dst_w, dst_h, fps) {
            Ok(e) => e,
            Err(err) => {
                if let Some(tx) = ready_tx.take() {
                    let _ = tx.try_send(Err(err.clone()));
                }
                set_error(&last_error, Some(err));
                recording.store(false, Ordering::Relaxed);
                return;
            }
        };

        if let Ok(mut rb) = ring.lock() {
            rb.set_video_config(VideoCodecConfig {
                width: dst_w,
                height: dst_h,
                fps,
                bitrate: enc.bitrate,
                sequence_header: enc.sequence_header.clone(),
            });
        }

        if let Some(tx) = ready_tx.take() {
            let _ = tx.try_send(Ok(()));
        }
        set_error(&last_error, None);
        recording.store(true, Ordering::Relaxed);
        backoff_ms = 100;

        let mut pending_inputs = 0usize;
        let mut next_deadline = Instant::now();
        let mut last_submitted_pts = 0i64;

        while !stop.load(Ordering::Relaxed) {
            // 1. Drain ready async encoder events first.
            if let Err(err) = drain_encoder_events(&mut enc, &ring, &mut pending_inputs) {
                set_error(&last_error, Some(err));
                break;
            }

            // 2. Service any pending screenshot request directly from the latest GPU texture.
            if dupl.has_frame() {
                if let Some(req) = screenshot_req.lock().ok().and_then(|mut g| g.take()) {
                    let res = capture::save_gpu_texture_as_png(
                        &cap.device,
                        &cap.context,
                        dupl.last_frame(),
                        &req.dest_path,
                    );
                    let _ = req.reply.try_send(res);
                }
            }

            // 3. Acquire next desktop frame without busy-spinning and without blocking long.
            let now = Instant::now();
            let wait_ms = if !dupl.has_frame() {
                8
            } else if next_deadline > now {
                (next_deadline - now).as_millis().min(8) as u32
            } else {
                0
            };

            match dupl.acquire_next(&cap.context, wait_ms) {
                capture::AcquireStatus::NewFrame | capture::AcquireStatus::Timeout => {}
                capture::AcquireStatus::AccessLost => {
                    // Resolution/HDR change or exclusive fullscreen: cleanly rebuild with backoff.
                    set_error(
                        &last_error,
                        Some(tr!("La capture se prépare…")),
                    );
                    recording.store(false, Ordering::Relaxed);
                    break;
                }
            }

            // 4. Drain again after waiting so any NeedInput/HaveOutput events are handled immediately.
            if let Err(err) = drain_encoder_events(&mut enc, &ring, &mut pending_inputs) {
                set_error(&last_error, Some(err));
                break;
            }

            // 5. Submit one NV12 frame on target FPS cadence when the hardware encoder wants input.
            let now = Instant::now();
            if now >= next_deadline && dupl.has_frame() && pending_inputs > 0 {
                next_deadline = if now.saturating_duration_since(next_deadline) > frame_interval * 2
                {
                    now + frame_interval
                } else {
                    next_deadline + frame_interval
                };

                match vp.convert_to_nv12() {
                    Ok(nv12_tex) => {
                        let pts = capture::qpc_now_100ns().max(last_submitted_pts + 10_000);
                        last_submitted_pts = pts;
                        match enc.process_input_texture(&nv12_tex, pts, frame_dur_100ns) {
                            Ok(()) => pending_inputs -= 1,
                            Err(err) => {
                                set_error(&last_error, Some(err));
                                break;
                            }
                        }
                    }
                    Err(err) => {
                        set_error(&last_error, Some(err));
                        break;
                    }
                }
            } else if wait_ms == 0 {
                // Encoder not yet asking for input or first frame not yet captured: yield briefly.
                thread::sleep(Duration::from_millis(2));
            }
        }

        recording.store(false, Ordering::Relaxed);
        if !stop.load(Ordering::Relaxed) {
            sleep_interruptible(&stop, backoff_ms);
            backoff_ms = (backoff_ms * 2).min(2000);
        }
    }
}

#[cfg(windows)]
fn drain_encoder_events(
    enc: &mut encoder::HardwareH264Encoder,
    ring: &Mutex<ReplayRingBuffer>,
    pending_inputs: &mut usize,
) -> Result<(), String> {
    for _ in 0..32 {
        match enc.poll_event()? {
            encoder::EncoderPoll::NeedInput => {
                *pending_inputs = pending_inputs.saturating_add(1);
            }
            encoder::EncoderPoll::Output(pkt, new_hdr) => {
                if let Ok(mut rb) = ring.lock() {
                    if let Some(hdr) = new_hdr {
                        rb.update_sequence_header(hdr);
                    }
                    rb.push_video(pkt);
                }
            }
            encoder::EncoderPoll::NoEvents => return Ok(()),
        }
    }
    Ok(())
}

#[cfg(windows)]
fn set_error(slot: &Mutex<Option<String>>, msg: Option<String>) {
    if let Ok(mut g) = slot.lock() {
        *g = msg;
    }
}

#[cfg(windows)]
fn sleep_interruptible(stop: &AtomicBool, total_ms: u64) {
    let mut left = total_ms;
    while left > 0 && !stop.load(Ordering::Relaxed) {
        let step = left.min(50);
        thread::sleep(Duration::from_millis(step));
        left -= step;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_default_is_disabled_and_normalized() {
        let def = ClipOptions::default();
        assert!(!def.enabled);
        assert_eq!(def.height, 1080);
        assert_eq!(def.fps, 60);

        let weird = ClipOptions {
            enabled: true,
            seconds: 0,
            folder: PathBuf::new(),
            others: Vec::new(),
            height: 1081,
            fps: 0,
        }
        .normalized();
        assert_eq!(weird.seconds, 60);
        assert_eq!(weird.height, 1080);
        assert_eq!(weird.fps, 60);
        assert!(!weird.folder.as_os_str().is_empty());
    }

    #[test]
    fn clips_of_every_folder_are_listed_and_a_lost_drive_loses_none() {
        let dir = std::env::temp_dir().join(format!("vesper_clips_folders_{}", std::process::id()));
        let (first, second) = (dir.join("Un"), dir.join("Deux"));
        for (folder, name) in [(&first, "a.mp4"), (&first, "b.mp4"), (&second, "b.mp4"), (&second, "c.png")] {
            fs::create_dir_all(folder.join("Jeu")).unwrap();
            fs::write(folder.join("Jeu").join(name), b"x").unwrap();
        }
        let folders = [first.clone(), second.clone()];
        let mut ids: Vec<String> = list(&folders).into_iter().map(|c| c.id).collect();
        ids.sort();
        assert_eq!(ids, ["Jeu/a.mp4", "Jeu/b.mp4", "Jeu/c.png"]);
        assert_eq!(folder_of(&folders, "Jeu/c.png"), Some(&second));
        assert_eq!(folder_of(&folders, "Jeu/b.mp4"), Some(&first));
        assert_eq!(folder_of(&folders, "../Un/Jeu/a.mp4"), None);

        // As with an unplugged drive: this folder cannot exist
        fs::write(dir.join("file"), b"x").unwrap();
        let options = ClipOptions { folder: dir.join("file").join("Vesper"), others: vec![second.clone()], ..Default::default() };
        assert_eq!(options.folder_now(), second);
        assert_eq!(ClipOptions { folder: first.clone(), ..options }.folder_now(), first);
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[test]
    fn compute_output_dimensions_preserves_aspect_without_upscaling() {
        assert_eq!(
            capture::compute_output_dimensions(3840, 2160, 1080),
            (1920, 1080)
        );
        assert_eq!(
            capture::compute_output_dimensions(3840, 2160, 1440),
            (2560, 1440)
        );
        assert_eq!(
            capture::compute_output_dimensions(3840, 2160, 2160),
            (3840, 2160)
        );
        assert_eq!(
            capture::compute_output_dimensions(1920, 1080, 2160),
            (1920, 1080)
        );
        assert_eq!(
            capture::compute_output_dimensions(2560, 1440, 1080),
            (1920, 1080)
        );
    }

    #[cfg(windows)]
    fn process_cpu_time_100ns() -> u64 {
        use windows::Win32::Foundation::FILETIME;
        use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

        let mut creation = FILETIME::default();
        let mut exit = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        let ok = unsafe {
            GetProcessTimes(
                GetCurrentProcess(),
                &mut creation,
                &mut exit,
                &mut kernel,
                &mut user,
            )
        }
        .is_ok();
        if !ok {
            return 0;
        }
        let to_u64 = |ft: FILETIME| ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64);
        to_u64(kernel).saturating_add(to_u64(user))
    }

    /// End-to-end test: captures the primary screen for AT MOST 3 seconds into a temporary directory,
    /// verifies duration, dimensions, audio presence, and decodable frames via `IMFSourceReader`,
    /// measures CPU time, and deletes all temporary files unconditionally.
    /// Never opens, inspects, or exports image/video pixel content.
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn e2e_capture_primary_screen_max_3s() {
        struct TempCleanup(PathBuf);
        impl Drop for TempCleanup {
            fn drop(&mut self) {
                set_active(false, None, None);
                configure(ClipOptions::default());
                let _ = fs::remove_dir_all(&self.0);
            }
        }

        let tmp_dir = std::env::temp_dir().join(format!("vesper_clips_e2e_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp_dir);
        fs::create_dir_all(&tmp_dir).expect("create e2e temp dir");
        let _cleanup = TempCleanup(tmp_dir.clone());

        let hw = encoder::probe_hardware_h264_encoder().expect("hardware H.264 encoder required");
        eprintln!("[e2e] Hardware encoder: {hw}");

        configure(ClipOptions {
            enabled: true,
            seconds: 30,
            folder: tmp_dir.clone(),
            others: Vec::new(),
            height: 1080,
            fps: 60,
        });

        let cpu_before_init = process_cpu_time_100ns();
        set_active(true, Some("E2E Test".to_string()), None);

        // Steady-state recording window (strictly <= 3 seconds total capture).
        let rec_start = Instant::now();
        let cpu_rec_start = process_cpu_time_100ns();
        let deadline = rec_start + Duration::from_millis(2500);
        while Instant::now() < deadline {
            thread::sleep(Duration::from_millis(50));
        }

        let st = status();
        let cpu_rec_end = process_cpu_time_100ns();
        let rec_wall = rec_start.elapsed();

        let clip = save_clip().expect("save_clip should succeed");
        let cpu_after_save = process_cpu_time_100ns();

        set_active(false, None, None);
        configure(ClipOptions::default());

        let st_after = status();
        assert!(!st_after.recording, "recording must stop cleanly");
        assert_eq!(
            st_after.buffered_seconds, 0,
            "buffer must be cleared on stop"
        );

        let mp4_path = storage::resolve_inside_folder(&tmp_dir, &clip.id, false)
            .expect("saved mp4 must exist inside temp folder");
        let thumb_rel = storage::thumb_rel_for_video_id(&clip.id).expect("thumb rel path");
        let thumb_path = storage::resolve_inside_folder(&tmp_dir, &thumb_rel, true)
            .expect("jpeg thumbnail must exist");

        let thumb_size = fs::metadata(&thumb_path).expect("thumb metadata").len();
        assert!(thumb_size > 0, "thumbnail must be non-empty");

        let verif = muxer::verify_mp4_with_source_reader(&mp4_path)
            .expect("IMFSourceReader verification must succeed");

        let init_cpu_ms = (cpu_rec_start.saturating_sub(cpu_before_init)) as f64 / 10_000.0;
        let rec_cpu_ms = (cpu_rec_end.saturating_sub(cpu_rec_start)) as f64 / 10_000.0;
        let save_cpu_ms = (cpu_after_save.saturating_sub(cpu_rec_end)) as f64 / 10_000.0;
        let rec_wall_ms = rec_wall.as_secs_f64() * 1000.0;
        let rec_cpu_pct_one_core = if rec_wall_ms > 0.0 {
            (rec_cpu_ms / rec_wall_ms) * 100.0
        } else {
            0.0
        };
        let logical_cores = thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1);
        let rec_cpu_pct_total = rec_cpu_pct_one_core / (logical_cores as f64);

        eprintln!(
            "[e2e] rec_wall_ms={rec_wall_ms:.1}, init_cpu_ms={init_cpu_ms:.1}, \
             rec_cpu_ms={rec_cpu_ms:.1} ({rec_cpu_pct_one_core:.2}% of 1 core, {rec_cpu_pct_total:.2}% of {logical_cores} threads), \
             save_cpu_ms={save_cpu_ms:.1}, status_rec={}, buffered_s={}, mp4_bytes={}, thumb_bytes={}, verif={verif:?}",
            st.recording, st.buffered_seconds, clip.size, thumb_size
        );

        assert!(st.available && st.recording);
        assert!(
            verif.duration_ms >= 1000 && verif.duration_ms <= 4500,
            "unexpected duration: {} ms",
            verif.duration_ms
        );
        assert!(
            verif.width >= 640 && verif.height >= 360 && verif.height <= 1080,
            "unexpected dimensions: {}x{}",
            verif.width,
            verif.height
        );
        assert!(
            verif.decoded_video_frames >= 20,
            "too few decodable video frames: {}",
            verif.decoded_video_frames
        );
        assert!(verif.has_audio, "MP4 must contain an audio stream");
        assert!(
            verif.decoded_audio_samples >= 5,
            "MP4 audio stream must have decodable samples: {}",
            verif.decoded_audio_samples
        );

        // The second half of it, as a clip of its own
        let asked = verif.duration_ms - verif.duration_ms / 2;
        let part = trim(&tmp_dir, &clip.id, verif.duration_ms / 2, verif.duration_ms).expect("trim should succeed");
        let part_path = storage::resolve_inside_folder(&tmp_dir, &part.id, false).expect("trimmed mp4");
        let cut = muxer::verify_mp4_with_source_reader(&part_path).expect("the part can be read");
        eprintln!("[e2e] asked={asked} ms, trimmed={cut:?}, clip={part:?}");
        assert!(part.id != clip.id && mp4_path.exists(), "the first clip stays");
        assert!(cut.duration_ms + 100 >= asked && cut.duration_ms <= asked + 1050, "{} ms", cut.duration_ms);
        // As many pictures a second as before: neither a hole nor a frozen end
        let pace = |v: &muxer::Mp4Verification| v.decoded_video_frames as f64 * 1000.0 / v.duration_ms as f64;
        assert!((pace(&cut) - pace(&verif)).abs() < 6.0, "{} then {} pictures a second", pace(&verif), pace(&cut));
        assert_eq!((cut.width, cut.height), (verif.width, verif.height));
        assert!(cut.has_audio && cut.decoded_audio_samples > 0 && cut.decoded_video_frames > 0);
        assert!(part.thumb.is_some());
        assert!(trim(&tmp_dir, &clip.id, 500, 900).is_err(), "too short");
        assert!(trim(&tmp_dir, "../x.mp4", 0, 2000).is_err());

        // Explicitly delete the temporary clip and thumbnail right after verification.
        fs::remove_file(&mp4_path).expect("delete temporary mp4");
        fs::remove_file(&thumb_path).expect("delete temporary thumb");
        assert!(!mp4_path.exists());
    }
}
