//! Local Spotify control without an account: Windows GSMTC session, Spotify.exe audio volume,
//! and detection/launch for both Microsoft Store and classic desktop installs.

use base64::Engine;
use serde::Serialize;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const MAX_ART_BYTES: usize = 2 * 1024 * 1024;
const ASYNC_TIMEOUT: Duration = Duration::from_secs(2);
const STA_THREAD_TIMEOUT: Duration = Duration::from_secs(5);
/// 100-nanosecond ticks between 1601-01-01 (Windows FILETIME) and 1970-01-01 (Unix epoch).
const FILETIME_UNIX_EPOCH_TICKS: i64 = 116_444_736_000_000_000;
const MAX_EXTRAPOLATION_100NS: i64 = 24 * 3600 * 10_000_000;

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct NowPlaying {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub playing: bool,
    /// Verified raster cover art encoded as a `data:` URL, bounded in size.
    pub art: Option<String>,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub can_next: bool,
    pub can_previous: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MediaAction {
    Toggle,
    Next,
    Previous,
}

fn parse_action(action: &str) -> Option<MediaAction> {
    match action {
        "toggle" => Some(MediaAction::Toggle),
        "next" => Some(MediaAction::Next),
        "previous" => Some(MediaAction::Previous),
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct TrackKey {
    title: String,
    artist: String,
    album: String,
}

impl TrackKey {
    fn is_empty(&self) -> bool {
        self.title.is_empty() && self.artist.is_empty() && self.album.is_empty()
    }
}

#[derive(Debug, Clone)]
struct ArtCacheEntry {
    key: TrackKey,
    art: String,
}

static ART_CACHE: Mutex<Option<ArtCacheEntry>> = Mutex::new(None);

fn cached_art_for(cache: &mut Option<ArtCacheEntry>, key: &TrackKey) -> Option<String> {
    if key.is_empty() {
        *cache = None;
        return None;
    }
    match cache.as_ref() {
        Some(entry) if entry.key == *key => Some(entry.art.clone()),
        Some(_) => {
            *cache = None;
            None
        }
        None => None,
    }
}

fn store_art_in(cache: &mut Option<ArtCacheEntry>, key: TrackKey, art: String) {
    if !key.is_empty() {
        *cache = Some(ArtCacheEntry { key, art });
    }
}

fn clear_art_cache() {
    if let Ok(mut guard) = ART_CACHE.lock() {
        *guard = None;
    }
}

/// Matches both Microsoft Store (`SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify`) and classic
/// desktop (`Spotify.exe`) AUMIDs, without matching browsers or unrelated apps.
fn is_spotify_aumid(aumid: &str) -> bool {
    let lower = aumid.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return false;
    }
    lower == "spotify.exe"
        || lower == "spotify"
        || lower.ends_with("\\spotify.exe")
        || lower.ends_with("/spotify.exe")
        || lower == "spotifyab.spotifymusic"
        || lower.starts_with("spotifyab.spotifymusic_")
}

/// Matches a full process path whose file name is `Spotify.exe`.
fn is_spotify_exe_path(path: &str) -> bool {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return false;
    }
    let name = trimmed
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(trimmed);
    name.eq_ignore_ascii_case("spotify.exe")
}

/// Fallback check on a WASAPI session identifier when the process path cannot be queried.
fn is_spotify_session_id(session_id: &str) -> bool {
    let lower = session_id.to_ascii_lowercase();
    lower.contains("\\spotify.exe|")
        || lower.contains("\\spotify.exe%")
        || lower.ends_with("\\spotify.exe")
        || lower.contains("spotifyab.spotifymusic_")
}

/// Detects a safe raster image MIME type by magic bytes only (never SVG or arbitrary types).
fn detect_image_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.len() >= 3 && bytes[0..3] == [0xFF, 0xD8, 0xFF] {
        Some("image/jpeg")
    } else if bytes.len() >= 8 && bytes[0..8] == [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A] {
        Some("image/png")
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else if bytes.len() >= 6 && (&bytes[0..6] == b"GIF87a" || &bytes[0..6] == b"GIF89a") {
        Some("image/gif")
    } else if bytes.len() >= 2 && &bytes[0..2] == b"BM" {
        Some("image/bmp")
    } else {
        None
    }
}

/// Encodes verified raster cover art as a bounded `data:` URL.
fn encode_art_data_url(bytes: &[u8]) -> Option<String> {
    if bytes.is_empty() || bytes.len() > MAX_ART_BYTES {
        return None;
    }
    let mime = detect_image_mime(bytes)?;
    let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
    Some(format!("data:{mime};base64,{encoded}"))
}

fn current_filetime_100ns() -> i64 {
    let unix_100ns = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| (d.as_nanos() / 100) as i64)
        .unwrap_or(0);
    FILETIME_UNIX_EPOCH_TICKS.saturating_add(unix_100ns)
}

/// Converts GSMTC 100ns timeline values to `(position_ms, duration_ms)`, extrapolating while playing.
fn compute_timeline_ms(
    start_100ns: i64,
    end_100ns: i64,
    position_100ns: i64,
    last_updated_100ns: i64,
    now_100ns: i64,
    playing: bool,
) -> (u64, u64) {
    let duration_100ns = end_100ns.saturating_sub(start_100ns).max(0);
    let mut pos_100ns = position_100ns.saturating_sub(start_100ns).max(0);
    if playing && last_updated_100ns > 0 && now_100ns > last_updated_100ns {
        let elapsed = now_100ns.saturating_sub(last_updated_100ns);
        if elapsed < MAX_EXTRAPOLATION_100NS {
            pos_100ns = pos_100ns.saturating_add(elapsed);
        }
    }
    if duration_100ns > 0 {
        pos_100ns = pos_100ns.min(duration_100ns);
    }
    ((pos_100ns / 10_000) as u64, (duration_100ns / 10_000) as u64)
}

fn scalar_to_percent(scalar: f32) -> u32 {
    if !scalar.is_finite() {
        return 0;
    }
    (scalar.clamp(0.0, 1.0) * 100.0).round() as u32
}

fn percent_to_scalar(percent: u32) -> f32 {
    percent.min(100) as f32 / 100.0
}

fn apply_volume_delta(current: u32, delta: i32) -> u32 {
    (i64::from(current.min(100)) + i64::from(delta)).clamp(0, 100) as u32
}

/// Returns current Spotify playback info, or `None` when Spotify has no active GSMTC session.
pub fn now_playing() -> Option<NowPlaying> {
    native::now_playing()
}

/// Sends a transport action (`"toggle"`, `"next"`, `"previous"`) to Spotify's GSMTC session.
pub fn control(action: &str) -> Result<(), String> {
    let parsed = parse_action(action)
        .ok_or_else(|| "Action média inconnue (utilisez toggle, next ou previous).".to_string())?;
    native::control(parsed)
}

/// Reads Spotify's per-app Windows audio volume (0..=100), or `None` when Spotify has no audio session.
pub fn app_volume() -> Option<u32> {
    native::app_volume()
}

/// Adjusts Spotify's per-app Windows audio volume by `delta` percentage points (clamped to 0..=100).
pub fn change_app_volume(delta: i32) -> Result<u32, String> {
    native::change_app_volume(delta)
}

/// Returns whether Spotify (Microsoft Store or classic desktop) is installed on this PC.
pub fn is_installed() -> bool {
    native::is_installed()
}

/// Whether this window belongs to Spotify.
pub fn is_spotify_window(handle: isize) -> bool {
    native::is_spotify_window(handle)
}

/// Launches Spotify (classic desktop executable or Microsoft Store package).
pub fn open() -> Result<(), String> {
    native::open()
}

#[cfg(windows)]
mod native {
    use super::*;
    use std::env;
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::sync::{mpsc, Arc, Condvar, Mutex};
    use std::time::Instant;
    use windows::core::{w, Interface, PCWSTR, PWSTR};
    use windows::Media::Control::{
        GlobalSystemMediaTransportControlsSession, GlobalSystemMediaTransportControlsSessionManager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus,
    };
    use windows::Storage::Streams::{DataReader, IRandomAccessStreamReference};
    use windows::Win32::Foundation::{
        CloseHandle, ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS, RPC_E_CHANGED_MODE, S_OK,
    };
    use windows::Win32::Media::Audio::{
        eConsole, eRender, AudioSessionStateActive, AudioSessionStateExpired, IAudioSessionControl2,
        IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator, ISimpleAudioVolume,
        MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
    };
    use windows::Win32::Storage::Packaging::Appx::GetPackagesByPackageFamily;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
        COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED,
    };
    use windows::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, HKEY, HKEY_CLASSES_ROOT, HKEY_CURRENT_USER, KEY_READ,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED};
    use windows::Win32::UI::Shell::{
        ApplicationActivationManager, IApplicationActivationManager, ShellExecuteW, AO_NONE,
    };
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows_future::{AsyncOperationCompletedHandler, IAsyncOperation};

    const SPOTIFY_PACKAGE_FAMILY: PCWSTR = w!("SpotifyAB.SpotifyMusic_zpdnekdrzrea0");
    const SPOTIFY_STORE_AUMID: PCWSTR = w!("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify");

    struct WinRtGuard(bool);

    impl WinRtGuard {
        fn try_init_mta() -> Result<Self, windows::core::Error> {
            unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.map(|()| Self(true))
        }
    }

    impl Drop for WinRtGuard {
        fn drop(&mut self) {
            if self.0 {
                unsafe { RoUninitialize() };
            }
        }
    }

    struct ComGuard(bool);

    impl ComGuard {
        fn init_mta_or_reuse() -> Result<Self, String> {
            let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            if hr.is_ok() {
                Ok(Self(true))
            } else if hr == RPC_E_CHANGED_MODE {
                Ok(Self(false))
            } else {
                Err("Initialisation du service audio Windows impossible.".to_string())
            }
        }
    }

    impl Drop for ComGuard {
        fn drop(&mut self) {
            if self.0 {
                unsafe { CoUninitialize() };
            }
        }
    }

    /// Runs a WinRT closure inside an MTA apartment so STA callers never deadlock on async ops.
    fn run_in_mta<T, F>(f: F) -> Result<T, String>
    where
        T: Send + 'static,
        F: FnOnce() -> Result<T, String> + Send + 'static,
    {
        match WinRtGuard::try_init_mta() {
            Ok(_guard) => f(),
            Err(err) if err.code() == RPC_E_CHANGED_MODE => {
                let (tx, rx) = mpsc::sync_channel(1);
                std::thread::spawn(move || {
                    let res = match WinRtGuard::try_init_mta() {
                        Ok(_guard) => f(),
                        Err(_) => Err("Initialisation WinRT impossible.".to_string()),
                    };
                    let _ = tx.send(res);
                });
                rx.recv_timeout(STA_THREAD_TIMEOUT)
                    .map_err(|_| "Délai dépassé lors de la communication avec Spotify.".to_string())?
            }
            Err(_) => Err("Initialisation WinRT impossible.".to_string()),
        }
    }

    /// Awaits a WinRT `IAsyncOperation<T>` with a bounded timeout, cancelling on expiry.
    fn await_op<T>(op: &IAsyncOperation<T>, timeout: Duration) -> Result<T, String>
    where
        T: windows::core::RuntimeType + 'static,
    {
        let signal = Arc::new((Mutex::new(false), Condvar::new()));
        let signal_cb = Arc::clone(&signal);
        let handler = AsyncOperationCompletedHandler::new(move |_, _| {
            let (lock, cvar) = &*signal_cb;
            if let Ok(mut done) = lock.lock() {
                *done = true;
                cvar.notify_one();
            }
            Ok(())
        });
        op.SetCompleted(&handler)
            .map_err(|_| "Appel média Windows impossible.".to_string())?;

        let (lock, cvar) = &*signal;
        let mut done = lock.lock().unwrap_or_else(|e| e.into_inner());
        let deadline = Instant::now() + timeout;
        while !*done {
            let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
                let _ = op.Cancel();
                return Err("Délai dépassé lors de l’appel média Windows.".to_string());
            };
            let (guard, wait_res) = cvar
                .wait_timeout(done, remaining)
                .unwrap_or_else(|e| e.into_inner());
            done = guard;
            if wait_res.timed_out() && !*done {
                let _ = op.Cancel();
                return Err("Délai dépassé lors de l’appel média Windows.".to_string());
            }
        }
        op.GetResults()
            .map_err(|_| "Échec de l’opération média Windows.".to_string())
    }

    fn find_spotify_session() -> Result<Option<GlobalSystemMediaTransportControlsSession>, String> {
        let req = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
            .map_err(|_| "Service média Windows inaccessible.".to_string())?;
        let manager = await_op(&req, ASYNC_TIMEOUT)?;
        let sessions = manager
            .GetSessions()
            .map_err(|_| "Impossible de lister les sessions média Windows.".to_string())?;
        let count = sessions.Size().unwrap_or(0);
        let mut fallback: Option<GlobalSystemMediaTransportControlsSession> = None;

        for i in 0..count {
            let Ok(session) = sessions.GetAt(i) else {
                continue;
            };
            let Ok(aumid) = session.SourceAppUserModelId() else {
                continue;
            };
            if !is_spotify_aumid(&aumid.to_string_lossy()) {
                continue;
            }
            let is_playing = session
                .GetPlaybackInfo()
                .and_then(|info| info.PlaybackStatus())
                .is_ok_and(|s| s == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing);
            if is_playing {
                return Ok(Some(session));
            }
            if fallback.is_none() {
                fallback = Some(session);
            }
        }
        Ok(fallback)
    }

    fn read_thumbnail_art(thumb_ref: &IRandomAccessStreamReference) -> Option<String> {
        let open_op = thumb_ref.OpenReadAsync().ok()?;
        let stream = await_op(&open_op, ASYNC_TIMEOUT).ok()?;
        if let Ok(size) = stream.Size() {
            if size == 0 || size > MAX_ART_BYTES as u64 {
                return None;
            }
        }
        let reader = DataReader::CreateDataReader(&stream).ok()?;
        let mut bytes = Vec::new();
        let chunk_size: u32 = 64 * 1024;
        loop {
            let load_op: IAsyncOperation<u32> = reader.LoadAsync(chunk_size).ok()?.cast().ok()?;
            let loaded = await_op(&load_op, ASYNC_TIMEOUT).ok()?;
            if loaded == 0 {
                break;
            }
            if bytes.len().saturating_add(loaded as usize) > MAX_ART_BYTES {
                return None;
            }
            let mut chunk = vec![0u8; loaded as usize];
            reader.ReadBytes(&mut chunk).ok()?;
            bytes.extend_from_slice(&chunk);
        }
        let _ = reader.Close();
        let _ = stream.Close();
        encode_art_data_url(&bytes)
    }

    pub fn now_playing() -> Option<NowPlaying> {
        let res = run_in_mta(|| {
            let Some(session) = find_spotify_session()? else {
                clear_art_cache();
                return Ok(None);
            };
            let props_op = session
                .TryGetMediaPropertiesAsync()
                .map_err(|_| "Lecture des métadonnées Spotify impossible.".to_string())?;
            let props = await_op(&props_op, ASYNC_TIMEOUT)?;

            let title = props.Title().map(|s| s.to_string_lossy()).unwrap_or_default();
            let artist = props.Artist().map(|s| s.to_string_lossy()).unwrap_or_default();
            let album = props
                .AlbumTitle()
                .map(|s| s.to_string_lossy())
                .unwrap_or_default();

            let playback_info = session.GetPlaybackInfo().ok();
            let playing = playback_info
                .as_ref()
                .and_then(|i| i.PlaybackStatus().ok())
                .is_some_and(|s| s == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing);
            let controls = playback_info.as_ref().and_then(|i| i.Controls().ok());
            let can_next = controls
                .as_ref()
                .and_then(|c| c.IsNextEnabled().ok())
                .unwrap_or(false);
            let can_previous = controls
                .as_ref()
                .and_then(|c| c.IsPreviousEnabled().ok())
                .unwrap_or(false);

            let (position_ms, duration_ms) = session
                .GetTimelineProperties()
                .ok()
                .map(|tl| {
                    let start = tl.StartTime().map(|t| t.Duration).unwrap_or(0);
                    let end = tl.EndTime().map(|t| t.Duration).unwrap_or(0);
                    let pos = tl.Position().map(|t| t.Duration).unwrap_or(0);
                    let updated = tl.LastUpdatedTime().map(|t| t.UniversalTime).unwrap_or(0);
                    compute_timeline_ms(start, end, pos, updated, current_filetime_100ns(), playing)
                })
                .unwrap_or((0, 0));

            let key = TrackKey {
                title: title.clone(),
                artist: artist.clone(),
                album: album.clone(),
            };
            let cached = ART_CACHE
                .lock()
                .ok()
                .and_then(|mut guard| cached_art_for(&mut guard, &key));
            let art = match cached {
                Some(hit) => Some(hit),
                None if key.is_empty() => None,
                None => {
                    let loaded = props
                        .Thumbnail()
                        .ok()
                        .and_then(|thumb| read_thumbnail_art(&thumb));
                    if let Some(ref data_url) = loaded {
                        if let Ok(mut guard) = ART_CACHE.lock() {
                            store_art_in(&mut guard, key, data_url.clone());
                        }
                    }
                    loaded
                }
            };

            Ok(Some(NowPlaying {
                title,
                artist,
                album,
                playing,
                art,
                position_ms,
                duration_ms,
                can_next,
                can_previous,
            }))
        });
        res.ok().flatten()
    }

    pub fn control(action: MediaAction) -> Result<(), String> {
        run_in_mta(move || {
            let Some(session) = find_spotify_session()? else {
                return Err("Spotify n’est pas ouvert.".to_string());
            };
            let op = match action {
                MediaAction::Toggle => session.TryTogglePlayPauseAsync(),
                MediaAction::Next => session.TrySkipNextAsync(),
                MediaAction::Previous => session.TrySkipPreviousAsync(),
            }
            .map_err(|_| "Commande Spotify impossible.".to_string())?;
            let ok = await_op(&op, ASYNC_TIMEOUT)?;
            if ok {
                Ok(())
            } else {
                Err("Spotify n’a pas accepté cette commande.".to_string())
            }
        })
    }

    fn process_image_path(pid: u32) -> Option<String> {
        if pid == 0 {
            return None;
        }
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let mut buf = vec![0u16; 512];
            let mut len = buf.len() as u32;
            let res = QueryFullProcessImageNameW(
                handle,
                PROCESS_NAME_WIN32,
                PWSTR(buf.as_mut_ptr()),
                &mut len,
            );
            let _ = CloseHandle(handle);
            res.ok()?;
            Some(String::from_utf16_lossy(&buf[..len as usize]))
        }
    }

    pub fn is_spotify_window(handle: isize) -> bool {
        use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
        let mut pid = 0u32;
        unsafe {
            GetWindowThreadProcessId(
                windows::Win32::Foundation::HWND(handle as *mut _),
                Some(&mut pid),
            )
        };
        process_image_path(pid).is_some_and(|path| is_spotify_exe_path(&path))
    }

    fn session_is_spotify(ctrl2: &IAudioSessionControl2) -> bool {
        if unsafe { ctrl2.IsSystemSoundsSession() } == S_OK {
            return false;
        }
        if let Ok(pid) = unsafe { ctrl2.GetProcessId() } {
            if let Some(path) = process_image_path(pid) {
                return is_spotify_exe_path(&path);
            }
        }
        if let Ok(raw) = unsafe { ctrl2.GetSessionIdentifier() } {
            let id = unsafe { raw.to_string() }.unwrap_or_default();
            unsafe { CoTaskMemFree(Some(raw.0 as *const _)) };
            return is_spotify_session_id(&id);
        }
        false
    }

    fn collect_spotify_volumes(device: &IMMDevice) -> Vec<(bool, ISimpleAudioVolume)> {
        let mut found = Vec::new();
        let Ok(mgr) = (unsafe { device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) }) else {
            return found;
        };
        let Ok(enumerator) = (unsafe { mgr.GetSessionEnumerator() }) else {
            return found;
        };
        let count = unsafe { enumerator.GetCount() }.unwrap_or(0);
        for i in 0..count {
            let Ok(ctrl) = (unsafe { enumerator.GetSession(i) }) else {
                continue;
            };
            if unsafe { ctrl.GetState() }.ok() == Some(AudioSessionStateExpired) {
                continue;
            }
            let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() else {
                continue;
            };
            if !session_is_spotify(&ctrl2) {
                continue;
            }
            let Ok(vol) = ctrl.cast::<ISimpleAudioVolume>() else {
                continue;
            };
            let active = unsafe { ctrl.GetState() }.ok() == Some(AudioSessionStateActive);
            found.push((active, vol));
        }
        found
    }

    fn with_spotify_audio_sessions<T>(
        f: impl FnOnce(&[(bool, ISimpleAudioVolume)]) -> Result<T, String>,
    ) -> Result<T, String> {
        let _com = ComGuard::init_mta_or_reuse()?;
        let enumerator: IMMDeviceEnumerator =
            unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
                .map_err(|_| "Service audio Windows inaccessible.".to_string())?;

        // Check default render output first; fall back to any other active render output.
        if let Ok(default_dev) = unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole) } {
            let sessions = collect_spotify_volumes(&default_dev);
            if !sessions.is_empty() {
                return f(&sessions);
            }
        }
        if let Ok(collection) =
            unsafe { enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) }
        {
            let count = unsafe { collection.GetCount() }.unwrap_or(0);
            for i in 0..count {
                if let Ok(dev) = unsafe { collection.Item(i) } {
                    let sessions = collect_spotify_volumes(&dev);
                    if !sessions.is_empty() {
                        return f(&sessions);
                    }
                }
            }
        }
        Err("Spotify n’a pas de session audio active.".to_string())
    }

    fn read_session_percent(sessions: &[(bool, ISimpleAudioVolume)]) -> Result<u32, String> {
        let (_, vol) = sessions
            .iter()
            .find(|(active, _)| *active)
            .or_else(|| sessions.first())
            .ok_or_else(|| "Spotify n’a pas de session audio active.".to_string())?;
        let muted = unsafe { vol.GetMute() }
            .map_err(|_| "Impossible de lire le volume de Spotify.".to_string())?
            .as_bool();
        if muted {
            return Ok(0);
        }
        let scalar = unsafe { vol.GetMasterVolume() }
            .map_err(|_| "Impossible de lire le volume de Spotify.".to_string())?;
        Ok(scalar_to_percent(scalar))
    }

    pub fn app_volume() -> Option<u32> {
        with_spotify_audio_sessions(read_session_percent).ok()
    }

    pub fn change_app_volume(delta: i32) -> Result<u32, String> {
        with_spotify_audio_sessions(|sessions| {
            let current = read_session_percent(sessions)?;
            let target = apply_volume_delta(current, delta);
            let scalar = percent_to_scalar(target);
            for (_, vol) in sessions {
                unsafe { vol.SetMasterVolume(scalar, std::ptr::null()) }
                    .map_err(|_| "Impossible de modifier le volume de Spotify.".to_string())?;
                if delta > 0 || target > 0 {
                    let _ = unsafe { vol.SetMute(false, std::ptr::null()) };
                }
            }
            Ok(target)
        })
    }

    fn classic_spotify_exe() -> Option<PathBuf> {
        let candidates = [
            env::var_os("APPDATA").map(|p| PathBuf::from(p).join("Spotify").join("Spotify.exe")),
            env::var_os("LOCALAPPDATA")
                .map(|p| PathBuf::from(p).join("Spotify").join("Spotify.exe")),
            env::var_os("ProgramFiles")
                .map(|p| PathBuf::from(p).join("Spotify").join("Spotify.exe")),
            env::var_os("ProgramFiles(x86)")
                .map(|p| PathBuf::from(p).join("Spotify").join("Spotify.exe")),
        ];
        candidates.into_iter().flatten().find(|p| p.is_file())
    }

    fn is_store_package_installed() -> bool {
        let mut count = 0u32;
        let mut buf_len = 0u32;
        let err = unsafe {
            GetPackagesByPackageFamily(
                SPOTIFY_PACKAGE_FAMILY,
                &mut count,
                None,
                &mut buf_len,
                None,
            )
        };
        (err == ERROR_INSUFFICIENT_BUFFER || err == ERROR_SUCCESS) && count > 0
    }

    fn has_spotify_protocol_registration() -> bool {
        let open_key = |root: HKEY, subkey: PCWSTR| -> bool {
            let mut key = HKEY::default();
            let status = unsafe { RegOpenKeyExW(root, subkey, Some(0), KEY_READ, &mut key) };
            if status == ERROR_SUCCESS {
                unsafe {
                    let _ = RegCloseKey(key);
                }
                true
            } else {
                false
            }
        };
        open_key(
            HKEY_CURRENT_USER,
            w!(r"Software\Classes\spotify\shell\open\command"),
        ) || open_key(HKEY_CLASSES_ROOT, w!(r"spotify\shell\open\command"))
    }

    pub fn is_installed() -> bool {
        classic_spotify_exe().is_some()
            || is_store_package_installed()
            || has_spotify_protocol_registration()
    }

    fn shell_open(target: PCWSTR) -> Result<(), String> {
        let code = unsafe {
            let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let res = ShellExecuteW(
                None,
                w!("open"),
                target,
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            );
            if com.is_ok() {
                CoUninitialize();
            }
            res.0 as isize
        };
        if code > 32 {
            Ok(())
        } else {
            Err(format!("Impossible d’ouvrir Spotify (code Windows {code})."))
        }
    }

    fn launch_store_spotify() -> Result<(), String> {
        let com_res = unsafe {
            let com = CoInitializeEx(None, COINIT_MULTITHREADED);
            let res = CoCreateInstance::<_, IApplicationActivationManager>(
                &ApplicationActivationManager,
                None,
                CLSCTX_ALL,
            )
            .and_then(|mgr| mgr.ActivateApplication(SPOTIFY_STORE_AUMID, PCWSTR::null(), AO_NONE));
            if com.is_ok() {
                CoUninitialize();
            }
            res
        };
        if com_res.is_ok() {
            return Ok(());
        }
        shell_open(w!(
            r"shell:AppsFolder\SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"
        ))
    }

    pub fn open() -> Result<(), String> {
        if let Some(exe) = classic_spotify_exe() {
            let mut cmd = Command::new(&exe);
            if let Some(parent) = Path::new(&exe).parent() {
                cmd.current_dir(parent);
            }
            return cmd
                .spawn()
                .map(|_| ())
                .map_err(|e| format!("Impossible d’ouvrir Spotify : {e}"));
        }
        if is_store_package_installed() {
            return launch_store_spotify();
        }
        if has_spotify_protocol_registration() {
            return shell_open(w!("spotify:"));
        }
        Err("Spotify n’est pas installé sur ce PC.".to_string())
    }
}

#[cfg(not(windows))]
mod native {
    use super::*;

    pub fn now_playing() -> Option<NowPlaying> {
        None
    }
    pub fn control(_action: MediaAction) -> Result<(), String> {
        Err("Pilotage média disponible uniquement sous Windows.".to_string())
    }
    pub fn app_volume() -> Option<u32> {
        None
    }
    pub fn change_app_volume(_delta: i32) -> Result<u32, String> {
        Err("Volume par application disponible uniquement sous Windows.".to_string())
    }
    pub fn is_installed() -> bool {
        false
    }
    pub fn is_spotify_window(_handle: isize) -> bool {
        false
    }
    pub fn open() -> Result<(), String> {
        Err("Lancement de Spotify disponible uniquement sous Windows.".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_store_and_classic_spotify_aumids_only() {
        assert!(is_spotify_aumid("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"));
        assert!(is_spotify_aumid("spotifyab.spotifymusic_zpdnekdrzrea0!spotify"));
        assert!(is_spotify_aumid("Spotify.exe"));
        assert!(is_spotify_aumid(r"C:\Users\alice\AppData\Roaming\Spotify\Spotify.exe"));
        assert!(is_spotify_aumid("Spotify"));

        assert!(!is_spotify_aumid(""));
        assert!(!is_spotify_aumid("Chrome"));
        assert!(!is_spotify_aumid("MSEdge"));
        assert!(!is_spotify_aumid("NotSpotify.exe"));
        assert!(!is_spotify_aumid("SpotifyDownloader.exe"));
        assert!(!is_spotify_aumid("Discord.exe"));
    }

    #[test]
    fn matches_spotify_exe_paths_and_session_ids() {
        assert!(is_spotify_exe_path(r"C:\Program Files\WindowsApps\SpotifyAB.SpotifyMusic_1.0_x64__zpdnekdrzrea0\Spotify.exe"));
        assert!(is_spotify_exe_path(r"C:\Users\u\AppData\Roaming\Spotify\spotify.exe"));
        assert!(!is_spotify_exe_path(r"C:\Program Files\Chrome\chrome.exe"));
        assert!(!is_spotify_exe_path(r"C:\Tools\MySpotify.exe"));

        assert!(is_spotify_session_id(r"{0.0.0.00000000}.{id}|\Device\HarddiskVolume3\Users\u\Spotify\Spotify.exe%b{00000000}"));
        assert!(is_spotify_session_id("SpotifyAB.SpotifyMusic_zpdnekdrzrea0"));
        assert!(!is_spotify_session_id(r"{0.0.0.00000000}.{id}|\Device\HarddiskVolume3\Chrome\chrome.exe%b{00000000}"));
    }

    #[test]
    fn validates_and_encodes_cover_art_with_type_and_size_bounds() {
        let jpeg = [0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10];
        let png = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0x00];
        let webp = b"RIFF\x24\x00\x00\x00WEBPVP8 ";
        let gif = b"GIF89a\x01\x00";
        let bmp = b"BM\x00\x00";

        assert!(encode_art_data_url(&jpeg).unwrap().starts_with("data:image/jpeg;base64,"));
        assert!(encode_art_data_url(&png).unwrap().starts_with("data:image/png;base64,"));
        assert!(encode_art_data_url(webp).unwrap().starts_with("data:image/webp;base64,"));
        assert!(encode_art_data_url(gif).unwrap().starts_with("data:image/gif;base64,"));
        assert!(encode_art_data_url(bmp).unwrap().starts_with("data:image/bmp;base64,"));

        // Reject empty, SVG, HTML, unknown bytes, and oversized payloads.
        assert_eq!(encode_art_data_url(&[]), None);
        assert_eq!(encode_art_data_url(b"<svg xmlns='http://www.w3.org/2000/svg'/>"), None);
        assert_eq!(encode_art_data_url(b"<html>nope</html>"), None);
        assert_eq!(encode_art_data_url(b"not an image"), None);

        let mut oversized = vec![0u8; MAX_ART_BYTES + 1];
        oversized[0..3].copy_from_slice(&[0xFF, 0xD8, 0xFF]);
        assert_eq!(encode_art_data_url(&oversized), None);
    }

    #[test]
    fn caches_cover_art_until_track_changes() {
        let mut cache = None;
        let track_a = TrackKey {
            title: "One More Time".into(),
            artist: "Daft Punk".into(),
            album: "Discovery".into(),
        };
        let track_b = TrackKey {
            title: "Aerodynamic".into(),
            artist: "Daft Punk".into(),
            album: "Discovery".into(),
        };

        assert_eq!(cached_art_for(&mut cache, &track_a), None);
        store_art_in(&mut cache, track_a.clone(), "data:image/jpeg;base64,AAA".into());
        assert_eq!(
            cached_art_for(&mut cache, &track_a).as_deref(),
            Some("data:image/jpeg;base64,AAA")
        );
        // Track change invalidates previous entry.
        assert_eq!(cached_art_for(&mut cache, &track_b), None);
        assert!(cache.is_none());
    }

    #[test]
    fn computes_timeline_ms_with_extrapolation_and_clamping() {
        let ms = |n: i64| n * 10_000;
        let now = FILETIME_UNIX_EPOCH_TICKS + ms(10_000);
        let updated_2s_ago = now - ms(2_000);

        // Paused: no extrapolation.
        assert_eq!(
            compute_timeline_ms(0, ms(180_000), ms(30_000), updated_2s_ago, now, false),
            (30_000, 180_000)
        );
        // Playing: extrapolates +2s.
        assert_eq!(
            compute_timeline_ms(0, ms(180_000), ms(30_000), updated_2s_ago, now, true),
            (32_000, 180_000)
        );
        // Playing past end: clamped to duration.
        assert_eq!(
            compute_timeline_ms(0, ms(31_000), ms(30_000), updated_2s_ago, now, true),
            (31_000, 31_000)
        );
        // Missing LastUpdatedTime: no extrapolation.
        assert_eq!(
            compute_timeline_ms(0, ms(180_000), ms(30_000), 0, now, true),
            (30_000, 180_000)
        );
        // Negative / invalid bounds stay at 0.
        assert_eq!(compute_timeline_ms(ms(10_000), ms(5_000), 0, 0, now, false), (0, 0));
    }

    #[test]
    fn converts_and_clamps_volume_percentages() {
        assert_eq!(scalar_to_percent(0.0), 0);
        assert_eq!(scalar_to_percent(0.456), 46);
        assert_eq!(scalar_to_percent(1.0), 100);
        assert_eq!(scalar_to_percent(f32::NAN), 0);
        assert_eq!(percent_to_scalar(50), 0.5);
        assert_eq!(percent_to_scalar(140), 1.0);

        assert_eq!(apply_volume_delta(50, 10), 60);
        assert_eq!(apply_volume_delta(50, -10), 40);
        assert_eq!(apply_volume_delta(95, 20), 100);
        assert_eq!(apply_volume_delta(5, -20), 0);
        assert_eq!(apply_volume_delta(50, i32::MAX), 100);
        assert_eq!(apply_volume_delta(50, i32::MIN), 0);
    }

    #[test]
    fn parses_valid_media_actions_only() {
        assert_eq!(parse_action("toggle"), Some(MediaAction::Toggle));
        assert_eq!(parse_action("next"), Some(MediaAction::Next));
        assert_eq!(parse_action("previous"), Some(MediaAction::Previous));
        assert_eq!(parse_action("stop"), None);
        assert_eq!(parse_action(""), None);
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "reads real Windows GSMTC state; read-only"]
    fn reads_now_playing_from_mta_and_sta_threads() {
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};

        let from_mta = std::thread::spawn(now_playing).join().unwrap();
        let from_sta = std::thread::spawn(|| {
            let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            let np = now_playing();
            if hr.is_ok() {
                unsafe { CoUninitialize() };
            }
            np
        })
        .join()
        .unwrap();

        assert_eq!(
            from_mta.as_ref().map(|n| (&n.title, &n.artist)),
            from_sta.as_ref().map(|n| (&n.title, &n.artist))
        );
        println!("now_playing: {from_mta:?}");
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "reads real Spotify install and audio session state; read-only"]
    fn reads_app_volume_and_installed_status() {
        println!("spotify installed: {}", is_installed());
        println!("spotify app_volume: {:?}", app_volume());
    }
}
