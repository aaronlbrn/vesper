//! Per-application audio mixer and output switching for the PS-style Sound page.

use crate::audio;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use windows::core::{Interface, PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_INSUFFICIENT_BUFFER, RPC_E_CHANGED_MODE, S_OK,
};
use windows::Win32::Media::Audio::{
    eCommunications, eConsole, eMultimedia, eRender, AudioSessionStateActive,
    AudioSessionStateExpired, ERole, IAudioSessionControl2, IAudioSessionManager2, IMMDevice,
    IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator,
};
use windows::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
    COINIT_MULTITHREADED,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};

const SYSTEM_ID: &str = "system";
const SYSTEM_NAME: &str = "Sons système";
const MAX_VERSION_INFO_BYTES: u32 = 4 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SoundKind {
    Game,
    Music,
    Voice,
    System,
    App,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct AppSound {
    pub id: String,
    pub name: String,
    pub volume: u32,
    pub muted: bool,
    pub kind: SoundKind,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SoundOutput {
    pub id: String,
    pub name: String,
    pub current: bool,
}

/// Last output manually chosen by the user, kept in RAM for this run.
static MANUAL_CHOICE: Mutex<Option<String>> = Mutex::new(None);
/// Last game PID passed to `sessions`, so `change` / `toggle_mute` keep its `SoundKind::Game`.
static LAST_GAME_PID: Mutex<Option<u32>> = Mutex::new(None);

/// Returns the ID of the last output chosen manually via `select_output`, if any.
pub fn manual_choice() -> Option<String> {
    MANUAL_CHOICE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

/// Forgets any manual output choice so automatic TV audio switching can resume.
pub fn clear_manual_choice() {
    *MANUAL_CHOICE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn set_manual_choice(id: String) {
    *MANUAL_CHOICE.lock().unwrap_or_else(|e| e.into_inner()) = Some(id);
}

fn remembered_game_pid() -> Option<u32> {
    *LAST_GAME_PID.lock().unwrap_or_else(|e| e.into_inner())
}

fn remember_game_pid(pid: Option<u32>) {
    *LAST_GAME_PID.lock().unwrap_or_else(|e| e.into_inner()) = pid.filter(|&p| p != 0);
}

/// Lists grouped non-expired audio sessions across the default multimedia and communications outputs.
pub fn sessions(game_pid: Option<u32>) -> Result<Vec<AppSound>, String> {
    let game_pid = game_pid.filter(|&p| p != 0);
    remember_game_pid(game_pid);
    with_com(|| {
        let live = collect_live_sessions(game_pid)?;
        let raw = live.into_iter().map(|s| s.raw).collect();
        Ok(aggregate_sessions(raw))
    })
}

/// Adjusts the volume of every session belonging to `id` by `delta` percentage points (0..=100).
/// Raising the volume unmutes the application, matching `volume.rs`.
pub fn change(id: &str, delta: i32) -> Result<AppSound, String> {
    let target_id = normalize_target_id(id)?;
    let game_pid = remembered_game_pid();
    with_com(|| {
        let matching = matching_live_sessions(&target_id, game_pid)?;
        let current = aggregate_group(&matching_raw(&matching))
            .ok_or_else(|| "Cette application n’a plus de session audio active.".to_string())?;
        let (target_vol, target_muted) = apply_volume_delta(current.volume, current.muted, delta);
        let scalar = percent_to_scalar(target_vol);

        let mut applied = 0usize;
        for session in &matching {
            let mut ok = true;
            if session.raw.volume != target_vol
                && unsafe {
                    session
                        .volume_ctrl
                        .SetMasterVolume(scalar, std::ptr::null())
                }
                .is_err()
            {
                ok = false;
            }
            if delta > 0
                && session.raw.muted != target_muted
                && unsafe { session.volume_ctrl.SetMute(target_muted, std::ptr::null()) }.is_err()
            {
                ok = false;
            }
            if ok {
                applied += 1;
            }
        }
        if applied == 0 {
            return Err("Impossible de modifier le volume de cette application.".to_string());
        }

        let refreshed = refresh_live_sessions(&matching);
        aggregate_group(&refreshed)
            .ok_or_else(|| "Impossible de relire le volume de cette application.".to_string())
    })
}

/// Toggles mute on every session belonging to `id`.
pub fn toggle_mute(id: &str) -> Result<AppSound, String> {
    let target_id = normalize_target_id(id)?;
    let game_pid = remembered_game_pid();
    with_com(|| {
        let matching = matching_live_sessions(&target_id, game_pid)?;
        let current = aggregate_group(&matching_raw(&matching))
            .ok_or_else(|| "Cette application n’a plus de session audio active.".to_string())?;
        let target_muted = !current.muted;

        let mut applied = 0usize;
        for session in &matching {
            if unsafe { session.volume_ctrl.SetMute(target_muted, std::ptr::null()) }.is_ok() {
                applied += 1;
            }
        }
        if applied == 0 {
            return Err(
                "Impossible de couper ou réactiver le son de cette application.".to_string(),
            );
        }

        let refreshed = refresh_live_sessions(&matching);
        aggregate_group(&refreshed)
            .ok_or_else(|| "Impossible de relire l’état muet de cette application.".to_string())
    })
}

/// Lists active Windows audio outputs with short readable names.
pub fn outputs() -> Result<Vec<SoundOutput>, String> {
    let endpoints = audio::try_active_endpoints()?;
    let defaults = audio::current_defaults();
    let pairs: Vec<(String, String)> = endpoints.into_iter().map(|e| (e.id, e.name)).collect();
    Ok(format_outputs(&pairs, defaults.main.as_deref()))
}

/// Selects an active audio output for every Windows role, cancels any pending TV audio search,
/// and remembers the choice in RAM.
pub fn select_output(id: &str) -> Result<SoundOutput, String> {
    let selected = audio::select_endpoint(id)?;
    set_manual_choice(selected.id.clone());

    let pairs: Vec<(String, String)> = audio::try_active_endpoints()
        .unwrap_or_else(|_| vec![selected.clone()])
        .into_iter()
        .map(|e| (e.id, e.name))
        .collect();
    let formatted = format_outputs(&pairs, Some(&selected.id));
    if let Some(found) = formatted
        .into_iter()
        .find(|o| o.id.eq_ignore_ascii_case(&selected.id))
    {
        return Ok(found);
    }

    Ok(SoundOutput {
        id: selected.id,
        name: short_output_name(&selected.name),
        current: true,
    })
}

struct Com(bool);

impl Com {
    /// Initializes COM on the current thread; reuses an existing STA apartment if already set.
    fn init() -> Result<Self, String> {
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

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

/// Runs `f` with COM active so every COM object created inside `f` drops before `CoUninitialize`.
fn with_com<T>(f: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    let _com = Com::init()?;
    f()
}

struct LiveSession {
    raw: RawSession,
    volume_ctrl: ISimpleAudioVolume,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct RawSession {
    id: String,
    name: String,
    volume: u32,
    muted: bool,
    active: bool,
    kind: SoundKind,
}

#[derive(Default)]
struct ProcessSnapshot {
    parents: HashMap<u32, u32>,
    exe_names: HashMap<u32, String>,
}

fn matching_raw(sessions: &[LiveSession]) -> Vec<RawSession> {
    sessions.iter().map(|s| s.raw.clone()).collect()
}

fn matching_live_sessions(
    target_id: &str,
    game_pid: Option<u32>,
) -> Result<Vec<LiveSession>, String> {
    let live = collect_live_sessions(game_pid)?;
    let matching: Vec<LiveSession> = live.into_iter().filter(|s| s.raw.id == target_id).collect();
    if matching.is_empty() {
        return Err("Cette application n’a plus de session audio active.".to_string());
    }
    Ok(matching)
}

fn refresh_live_sessions(sessions: &[LiveSession]) -> Vec<RawSession> {
    sessions
        .iter()
        .map(|s| {
            let mut raw = s.raw.clone();
            if let Ok(scalar) = unsafe { s.volume_ctrl.GetMasterVolume() } {
                raw.volume = scalar_to_percent(scalar);
            }
            if let Ok(muted) = unsafe { s.volume_ctrl.GetMute() } {
                raw.muted = muted.as_bool();
            }
            raw
        })
        .collect()
}

fn device_id(device: &IMMDevice) -> Option<String> {
    unsafe {
        let raw = device.GetId().ok()?;
        let id = raw.to_string().ok();
        CoTaskMemFree(Some(raw.0 as *const _));
        id
    }
}

fn render_endpoints(enumerator: &IMMDeviceEnumerator) -> Result<Vec<IMMDevice>, String> {
    let mut devices = Vec::new();
    let mut seen = HashSet::new();
    for role in [eMultimedia, eConsole, eCommunications] {
        if let Some(device) = default_device_for(enumerator, role) {
            let key = device_id(&device).map(|id| id.to_ascii_lowercase());
            if let Some(k) = key {
                if seen.insert(k) {
                    devices.push(device);
                }
            }
        }
    }
    if devices.is_empty() {
        return Err("Aucune sortie audio par défaut disponible.".to_string());
    }
    Ok(devices)
}

fn default_device_for(enumerator: &IMMDeviceEnumerator, role: ERole) -> Option<IMMDevice> {
    unsafe { enumerator.GetDefaultAudioEndpoint(eRender, role) }.ok()
}

fn collect_live_sessions(game_pid: Option<u32>) -> Result<Vec<LiveSession>, String> {
    let enumerator: IMMDeviceEnumerator =
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
            .map_err(|_| "Service audio Windows inaccessible.".to_string())?;
    let endpoints = render_endpoints(&enumerator)?;

    let procs = snapshot_processes();
    let self_pid = std::process::id();
    let self_exe_norm = std::env::current_exe()
        .ok()
        .and_then(|p| p.to_str().map(normalize_exe_id));
    let game_exe_norm = game_pid
        .and_then(process_image_path)
        .map(|p| normalize_exe_id(&p));

    let mut path_cache: HashMap<u32, Option<String>> = HashMap::new();
    let mut name_cache: HashMap<String, String> = HashMap::new();
    let mut out = Vec::new();

    for device in &endpoints {
        let Ok(manager) = (unsafe { device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) })
        else {
            continue;
        };
        let Ok(session_enum) = (unsafe { manager.GetSessionEnumerator() }) else {
            continue;
        };
        let count = unsafe { session_enum.GetCount() }.unwrap_or(0);
        for i in 0..count {
            let Ok(ctrl) = (unsafe { session_enum.GetSession(i) }) else {
                continue;
            };
            let Ok(state) = (unsafe { ctrl.GetState() }) else {
                continue;
            };
            if state == AudioSessionStateExpired {
                continue;
            }
            let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() else {
                continue;
            };
            let Ok(volume_ctrl) = ctrl.cast::<ISimpleAudioVolume>() else {
                continue;
            };

            let is_system = unsafe { ctrl2.IsSystemSoundsSession() } == S_OK;
            let pid = unsafe { ctrl2.GetProcessId() }.unwrap_or(0);

            let (id, name) = if is_system {
                (SYSTEM_ID.to_string(), SYSTEM_NAME.to_string())
            } else {
                let raw_path = path_cache
                    .entry(pid)
                    .or_insert_with(|| process_image_path(pid))
                    .clone();
                let session_exe = if raw_path.is_none() {
                    session_identifier(&ctrl2).and_then(|s| extract_exe_from_session_id(&s))
                } else {
                    None
                };
                let toolhelp_exe = procs.exe_names.get(&pid).cloned();

                let exe_id = raw_path
                    .as_deref()
                    .map(normalize_exe_id)
                    .or(session_exe)
                    .or_else(|| toolhelp_exe.as_deref().map(normalize_exe_id));

                let Some(id) = exe_id else {
                    continue;
                };
                if is_vesper_process(
                    pid,
                    Some(&id),
                    self_pid,
                    self_exe_norm.as_deref(),
                    &procs.parents,
                ) {
                    continue;
                }

                let name = name_cache
                    .entry(id.clone())
                    .or_insert_with(|| {
                        resolve_app_name(
                            raw_path.as_deref(),
                            toolhelp_exe.as_deref().unwrap_or(&id),
                        )
                    })
                    .clone();
                (id, name)
            };

            let Ok(scalar) = (unsafe { volume_ctrl.GetMasterVolume() }) else {
                continue;
            };
            let Ok(muted) = (unsafe { volume_ctrl.GetMute() }) else {
                continue;
            };

            let kind = classify_kind(
                is_system,
                pid,
                (!is_system).then_some(id.as_str()),
                game_pid,
                game_exe_norm.as_deref(),
                &procs.parents,
            );

            out.push(LiveSession {
                raw: RawSession {
                    id,
                    name,
                    volume: scalar_to_percent(scalar),
                    muted: muted.as_bool(),
                    active: state == AudioSessionStateActive,
                    kind,
                },
                volume_ctrl,
            });
        }
    }

    Ok(out)
}

fn session_identifier(ctrl2: &IAudioSessionControl2) -> Option<String> {
    let raw = unsafe { ctrl2.GetSessionIdentifier() }.ok()?;
    let id = unsafe { raw.to_string() }.ok();
    unsafe { CoTaskMemFree(Some(raw.0 as *const _)) };
    id
}

fn snapshot_processes() -> ProcessSnapshot {
    let mut snap_data = ProcessSnapshot::default();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return snap_data;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snap, &mut entry).is_ok() {
            loop {
                let pid = entry.th32ProcessID;
                snap_data.parents.insert(pid, entry.th32ParentProcessID);
                let end = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let exe = String::from_utf16_lossy(&entry.szExeFile[..end]);
                if !exe.is_empty() {
                    snap_data.exe_names.insert(pid, exe);
                }
                if Process32NextW(snap, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }
    snap_data
}

fn process_image_path(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf_len = 1024usize;
        let mut result = None;
        for _ in 0..2 {
            let mut buf = vec![0u16; buf_len];
            let mut len = buf.len() as u32;
            match QueryFullProcessImageNameW(
                handle,
                PROCESS_NAME_WIN32,
                PWSTR(buf.as_mut_ptr()),
                &mut len,
            ) {
                Ok(()) => {
                    result = Some(String::from_utf16_lossy(&buf[..len as usize]));
                    break;
                }
                Err(err) if err.code() == ERROR_INSUFFICIENT_BUFFER.to_hresult() => {
                    buf_len = 4096;
                }
                Err(_) => break,
            }
        }
        let _ = CloseHandle(handle);
        result
    }
}

fn resolve_app_name(win32_path: Option<&str>, fallback: &str) -> String {
    if let Some(path) = win32_path {
        if let Some(desc) = file_description(path) {
            return desc;
        }
        return clean_exe_name(path);
    }
    clean_exe_name(fallback)
}

fn file_description(exe_path: &str) -> Option<String> {
    use std::ffi::c_void;

    if exe_path.trim().is_empty() || exe_path.starts_with("\\Device\\") {
        return None;
    }
    let path_w: Vec<u16> = exe_path.encode_utf16().chain(std::iter::once(0)).collect();
    let mut handle = 0u32;
    let size = unsafe { GetFileVersionInfoSizeW(PCWSTR(path_w.as_ptr()), Some(&mut handle)) };
    if size == 0 || size > MAX_VERSION_INFO_BYTES {
        return None;
    }
    let mut buffer = vec![0u8; size as usize];
    if unsafe {
        GetFileVersionInfoW(
            PCWSTR(path_w.as_ptr()),
            Some(0),
            size,
            buffer.as_mut_ptr() as *mut c_void,
        )
    }
    .is_err()
    {
        return None;
    }

    let mut candidates: Vec<(u16, u16)> = Vec::new();
    let trans_key: Vec<u16> = "\\VarFileInfo\\Translation\0".encode_utf16().collect();
    let mut trans_ptr: *mut c_void = std::ptr::null_mut();
    let mut trans_len = 0u32;
    let has_trans = unsafe {
        VerQueryValueW(
            buffer.as_ptr() as *const c_void,
            PCWSTR(trans_key.as_ptr()),
            &mut trans_ptr,
            &mut trans_len,
        )
    }
    .as_bool();
    if has_trans && !trans_ptr.is_null() && trans_len >= 4 {
        let pair_count = (trans_len as usize / 4).min(16);
        for i in 0..pair_count {
            let base = unsafe { (trans_ptr as *const u8).add(i * 4) };
            let lang = unsafe { std::ptr::read_unaligned(base as *const u16) };
            let codepage = unsafe { std::ptr::read_unaligned(base.add(2) as *const u16) };
            candidates.push((lang, codepage));
        }
    }
    for fallback in [
        (0x0409, 0x04b0),
        (0x040c, 0x04b0),
        (0x0409, 0x04e4),
        (0x0000, 0x04b0),
    ] {
        if !candidates.contains(&fallback) {
            candidates.push(fallback);
        }
    }

    for (lang, codepage) in candidates {
        let sub_block = format!("\\StringFileInfo\\{lang:04x}{codepage:04x}\\FileDescription\0");
        let sub_w: Vec<u16> = sub_block.encode_utf16().collect();
        let mut val_ptr: *mut c_void = std::ptr::null_mut();
        let mut val_len = 0u32;
        let found = unsafe {
            VerQueryValueW(
                buffer.as_ptr() as *const c_void,
                PCWSTR(sub_w.as_ptr()),
                &mut val_ptr,
                &mut val_len,
            )
        }
        .as_bool();
        if found && !val_ptr.is_null() && val_len > 0 {
            let max_units = (val_len as usize).min(512);
            let mut units = Vec::with_capacity(max_units);
            for i in 0..max_units {
                let unit = unsafe { std::ptr::read_unaligned((val_ptr as *const u16).add(i)) };
                if unit == 0 {
                    break;
                }
                units.push(unit);
            }
            let desc = String::from_utf16_lossy(&units);
            if let Some(clean) = sanitize_file_description(&desc) {
                return Some(clean);
            }
        }
    }
    None
}

// --- Pure logic ---

fn normalize_target_id(id: &str) -> Result<String, String> {
    let trimmed = id.trim();
    if trimmed.is_empty() {
        return Err("Application audio introuvable.".to_string());
    }
    if trimmed.eq_ignore_ascii_case(SYSTEM_ID) {
        return Ok(SYSTEM_ID.to_string());
    }
    Ok(normalize_exe_id(trimmed))
}

fn normalize_exe_id(path: &str) -> String {
    let trimmed = path.trim().replace('/', "\\");
    let stripped = trimmed.strip_prefix(r"\\?\").unwrap_or(&trimmed);
    stripped.to_lowercase()
}

fn extract_exe_from_session_id(session_id: &str) -> Option<String> {
    let (_, after_pipe) = session_id.split_once('|')?;
    let candidate = after_pipe
        .split_once("%b")
        .map_or(after_pipe, |(left, _)| left);
    let candidate = candidate
        .split_once('|')
        .map_or(candidate, |(left, _)| left);
    let trimmed = candidate.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('@') {
        return None;
    }
    if !trimmed.to_ascii_lowercase().ends_with(".exe") {
        return None;
    }
    Some(normalize_exe_id(trimmed))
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

/// Applies a percentage delta clamped to `0..=100`; raising volume clears mute.
fn apply_volume_delta(volume: u32, muted: bool, delta: i32) -> (u32, bool) {
    let base = i64::from(volume.min(100));
    let next_vol = (base + i64::from(delta)).clamp(0, 100) as u32;
    let next_muted = if delta > 0 { false } else { muted };
    (next_vol, next_muted)
}

fn sanitize_file_description(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("todo:") || lower.ends_with(".exe") {
        return None;
    }
    Some(trimmed.to_string())
}

fn clean_exe_name(path_or_file: &str) -> String {
    let file = path_or_file
        .trim()
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or("")
        .trim();
    let stem = if file.to_ascii_lowercase().ends_with(".exe") && file.len() > 4 {
        &file[..file.len() - 4]
    } else {
        file
    };

    const SUFFIXES: &[&str] = &[
        "-win64-shipping",
        "_win64_shipping",
        "-win32-shipping",
        "_win32_shipping",
        "-win64",
        "_win64",
        "-win32",
        "_win32",
        "-x86_64",
        "_x86_64",
        "-x64",
        "_x64",
        "-x86",
        "_x86",
    ];
    let mut base = stem;
    let lower = base.to_ascii_lowercase();
    for suffix in SUFFIXES {
        if lower.ends_with(suffix) && base.len() > suffix.len() {
            base = &base[..base.len() - suffix.len()];
            break;
        }
    }

    let spaced: String = base
        .replace('_', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if spaced.is_empty() {
        return "Application".to_string();
    }

    let has_upper = spaced.chars().any(char::is_uppercase);
    if has_upper {
        spaced
    } else {
        spaced
            .split(' ')
            .map(capitalize_word)
            .collect::<Vec<_>>()
            .join(" ")
    }
}

fn capitalize_word(word: &str) -> String {
    let mut chars = word.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    let mut out = String::new();
    for ch in first.to_uppercase() {
        out.push(ch);
    }
    out.push_str(chars.as_str());
    out
}

fn is_descendant_of(pid: u32, ancestor_pid: u32, parents: &HashMap<u32, u32>) -> bool {
    if pid == 0 || ancestor_pid == 0 || pid == ancestor_pid {
        return false;
    }
    let mut cur = pid;
    let mut visited = HashSet::new();
    for _ in 0..64 {
        if !visited.insert(cur) {
            break;
        }
        let Some(&parent) = parents.get(&cur) else {
            break;
        };
        if parent == 0 || parent == cur {
            break;
        }
        if parent == ancestor_pid {
            return true;
        }
        cur = parent;
    }
    false
}

fn is_vesper_process(
    pid: u32,
    exe_norm: Option<&str>,
    self_pid: u32,
    self_exe_norm: Option<&str>,
    parents: &HashMap<u32, u32>,
) -> bool {
    if pid != 0 && (pid == self_pid || is_descendant_of(pid, self_pid, parents)) {
        return true;
    }
    if let (Some(exe), Some(self_exe)) = (exe_norm, self_exe_norm) {
        if !exe.is_empty() && exe == self_exe {
            return true;
        }
    }
    false
}

fn exe_stem_lower(exe_norm: &str) -> &str {
    let file = exe_norm.rsplit(['\\', '/']).next().unwrap_or(exe_norm);
    file.strip_suffix(".exe").unwrap_or(file)
}

fn is_voice_exe(stem: &str) -> bool {
    matches!(
        stem,
        "discord"
            | "discordptb"
            | "discordcanary"
            | "vesktop"
            | "vencord"
            | "legcord"
            | "armcord"
            | "teamspeak"
            | "mumble"
            | "teams"
            | "ms-teams"
            | "skype"
            | "zoom"
            | "guilded"
            | "ventrilo"
            | "element"
            | "slack"
            | "signal"
            | "telegram"
            | "whatsapp"
    ) || stem.starts_with("ts3client")
        || stem.starts_with("ts5client")
        || stem.starts_with("ts6client")
        || stem.starts_with("teamspeak")
}

fn is_music_exe(stem: &str) -> bool {
    matches!(
        stem,
        "spotify"
            | "deezer"
            | "tidal"
            | "applemusic"
            | "itunes"
            | "cider"
            | "amazon music"
            | "amazonmusic"
            | "qobuz"
            | "youtube music"
            | "youtubemusic"
            | "ytmdesktop"
            | "foobar2000"
            | "musicbee"
            | "aimp"
            | "winamp"
            | "plexamp"
            | "soundcloud"
            | "mediamonkey"
            | "audacious"
            | "strawberry"
            | "clementine"
            | "dopamine"
    )
}

fn classify_kind(
    is_system: bool,
    pid: u32,
    exe_norm: Option<&str>,
    game_pid: Option<u32>,
    game_exe_norm: Option<&str>,
    parents: &HashMap<u32, u32>,
) -> SoundKind {
    if is_system {
        return SoundKind::System;
    }
    if let Some(gpid) = game_pid.filter(|&p| p != 0) {
        if pid == gpid || is_descendant_of(pid, gpid, parents) {
            return SoundKind::Game;
        }
        if let (Some(exe), Some(gexe)) = (exe_norm, game_exe_norm) {
            if !exe.is_empty() && exe == gexe {
                return SoundKind::Game;
            }
        }
    }
    if let Some(exe) = exe_norm {
        let stem = exe_stem_lower(exe);
        if is_voice_exe(stem) {
            return SoundKind::Voice;
        }
        if is_music_exe(stem) {
            return SoundKind::Music;
        }
    }
    SoundKind::App
}

fn kind_sort_rank(kind: SoundKind) -> u8 {
    match kind {
        SoundKind::Game => 0,
        SoundKind::Voice => 1,
        SoundKind::Music => 2,
        SoundKind::App => 3,
        SoundKind::System => 4,
    }
}

fn aggregate_group(group: &[RawSession]) -> Option<AppSound> {
    let first = group.first()?;
    let kind = group
        .iter()
        .map(|s| s.kind)
        .min_by_key(|&k| kind_sort_rank(k))
        .unwrap_or(first.kind);
    let name = group
        .iter()
        .map(|s| s.name.as_str())
        .find(|n| !n.is_empty() && *n != "Application")
        .or_else(|| {
            group
                .iter()
                .map(|s| s.name.as_str())
                .find(|n| !n.is_empty())
        })
        .unwrap_or("Application")
        .to_string();

    let active: Vec<&RawSession> = group.iter().filter(|s| s.active).collect();
    let preferred: Vec<&RawSession> = if active.is_empty() {
        group.iter().collect()
    } else {
        active
    };

    let muted = preferred.iter().all(|s| s.muted);
    let volume = preferred
        .iter()
        .filter(|s| !s.muted)
        .map(|s| s.volume)
        .max()
        .or_else(|| preferred.iter().map(|s| s.volume).max())
        .unwrap_or(0)
        .min(100);

    Some(AppSound {
        id: first.id.clone(),
        name,
        volume,
        muted,
        kind,
    })
}

fn aggregate_sessions(raw: Vec<RawSession>) -> Vec<AppSound> {
    let mut grouped: HashMap<String, Vec<RawSession>> = HashMap::new();
    for session in raw {
        grouped.entry(session.id.clone()).or_default().push(session);
    }

    let mut result: Vec<AppSound> = grouped
        .into_values()
        .filter_map(|group| aggregate_group(&group))
        .collect();

    result.sort_by(|a, b| {
        kind_sort_rank(a.kind)
            .cmp(&kind_sort_rank(b.kind))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.id.cmp(&b.id))
    });
    result
}

/// Splits `"Desc (Interface (R))"` into `("Desc", Some("Interface (R)"))` respecting nested parens.
fn split_endpoint_friendly_name(raw: &str) -> (&str, Option<&str>) {
    let trimmed = raw.trim();
    if !trimmed.ends_with(')') {
        return (trimmed, None);
    }
    let bytes = trimmed.as_bytes();
    let mut depth = 0i32;
    let mut open_idx = None;
    for (idx, &b) in bytes.iter().enumerate().rev() {
        if b == b')' {
            depth += 1;
        } else if b == b'(' {
            depth -= 1;
            if depth == 0 {
                open_idx = Some(idx);
                break;
            }
        }
    }
    let Some(open) = open_idx else {
        return (trimmed, None);
    };
    let desc = trimmed[..open].trim();
    let iface = trimmed[open + 1..trimmed.len() - 1].trim();
    if desc.is_empty() || iface.is_empty() {
        (trimmed, None)
    } else {
        (desc, Some(iface))
    }
}

fn strip_numeric_prefix<'a>(text: &'a str, sep: &str) -> &'a str {
    match text.split_once(sep) {
        Some((n, rest)) if !n.trim().is_empty() && n.trim().chars().all(|c| c.is_ascii_digit()) => {
            rest.trim()
        }
        _ => text.trim(),
    }
}

fn strip_trademarks(text: &str) -> String {
    text.replace("(R)", "")
        .replace("(r)", "")
        .replace("(TM)", "")
        .replace("(tm)", "")
        .replace(['®', '™'], "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn is_generic_connector_name(desc: &str) -> bool {
    matches!(
        desc.to_lowercase().as_str(),
        "haut-parleurs"
            | "haut-parleur"
            | "speakers"
            | "speaker"
            | "casque"
            | "écouteurs"
            | "ecouteurs"
            | "headphones"
            | "headset"
            | "headset earphone"
            | "casque pour téléphone"
            | "casque pour telephone"
            | "sortie numérique"
            | "sortie numerique"
            | "audio numérique"
            | "audio numerique"
            | "digital output"
            | "digital audio (s/pdif)"
            | "line out"
            | "sortie ligne"
    )
}

fn is_generic_driver_name(iface: &str) -> bool {
    let lower = iface.to_lowercase();
    lower.contains("high definition audio") || lower.contains("display audio")
}

fn short_output_name(raw: &str) -> String {
    let cleaned_raw = strip_trademarks(raw.trim());
    if cleaned_raw.is_empty() {
        return "Sortie audio".to_string();
    }
    let (desc, iface) = split_endpoint_friendly_name(&cleaned_raw);
    let desc = strip_numeric_prefix(desc, " - ");
    let iface = iface.map(|i| strip_numeric_prefix(i, "- "));

    match (desc.is_empty(), iface) {
        (false, Some(if_name)) if is_generic_connector_name(desc) => {
            if if_name.is_empty() || is_generic_driver_name(if_name) {
                desc.to_string()
            } else {
                format!("{desc} ({if_name})")
            }
        }
        (false, _) => desc.to_string(),
        (true, Some(if_name)) if !if_name.is_empty() => if_name.to_string(),
        _ => cleaned_raw,
    }
}

fn format_outputs(endpoints: &[(String, String)], current_id: Option<&str>) -> Vec<SoundOutput> {
    let mut short_names: Vec<String> = endpoints
        .iter()
        .map(|(_, raw)| short_output_name(raw))
        .collect();

    let mut counts: HashMap<String, usize> = HashMap::new();
    for name in &short_names {
        *counts.entry(name.to_lowercase()).or_insert(0) += 1;
    }

    // Disambiguate collisions (e.g. two identical monitors) using the full cleaned Windows name.
    for (idx, (_, raw)) in endpoints.iter().enumerate() {
        let key = short_names[idx].to_lowercase();
        if counts.get(&key).copied().unwrap_or(0) > 1 {
            let full = strip_trademarks(raw.trim());
            if !full.is_empty() {
                short_names[idx] = full;
            }
        }
    }

    let mut out: Vec<SoundOutput> = endpoints
        .iter()
        .zip(short_names)
        .map(|((id, _), name)| SoundOutput {
            current: current_id.is_some_and(|c| c.eq_ignore_ascii_case(id)),
            id: id.clone(),
            name,
        })
        .collect();

    out.sort_by(|a, b| {
        b.current
            .cmp(&a.current)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.id.cmp(&b.id))
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_sound_kind_in_lowercase() {
        assert_eq!(serde_json::to_string(&SoundKind::Game).unwrap(), "\"game\"");
        assert_eq!(
            serde_json::to_string(&SoundKind::Music).unwrap(),
            "\"music\""
        );
        assert_eq!(
            serde_json::to_string(&SoundKind::Voice).unwrap(),
            "\"voice\""
        );
        assert_eq!(
            serde_json::to_string(&SoundKind::System).unwrap(),
            "\"system\""
        );
        assert_eq!(serde_json::to_string(&SoundKind::App).unwrap(), "\"app\"");
    }

    #[test]
    fn volume_bounds_and_unmute_on_raise() {
        assert_eq!(scalar_to_percent(0.0), 0);
        assert_eq!(scalar_to_percent(0.504), 50);
        assert_eq!(scalar_to_percent(0.506), 51);
        assert_eq!(scalar_to_percent(1.0), 100);
        assert_eq!(scalar_to_percent(-0.5), 0);
        assert_eq!(scalar_to_percent(2.0), 100);
        assert_eq!(scalar_to_percent(f32::NAN), 0);
        assert_eq!(percent_to_scalar(0), 0.0);
        assert_eq!(percent_to_scalar(50), 0.5);
        assert_eq!(percent_to_scalar(150), 1.0);

        assert_eq!(apply_volume_delta(40, false, 10), (50, false));
        assert_eq!(apply_volume_delta(40, false, -100), (0, false));
        assert_eq!(apply_volume_delta(95, false, 20), (100, false));
        assert_eq!(apply_volume_delta(50, false, i32::MAX), (100, false));
        assert_eq!(apply_volume_delta(50, false, i32::MIN), (0, false));

        // Raising volume unmutes, even when already at 100%; lowering or 0 keeps mute.
        assert_eq!(apply_volume_delta(30, true, 5), (35, false));
        assert_eq!(apply_volume_delta(100, true, 5), (100, false));
        assert_eq!(apply_volume_delta(30, true, 0), (30, true));
        assert_eq!(apply_volume_delta(30, true, -5), (25, true));
    }

    #[test]
    fn cleans_executable_names_and_sanitizes_descriptions() {
        assert_eq!(clean_exe_name(r"C:\Apps\Spotify.exe"), "Spotify");
        assert_eq!(
            clean_exe_name(r"C:\Program Files\Mozilla Firefox\firefox.exe"),
            "Firefox"
        );
        assert_eq!(clean_exe_name(r"D:\Games\elden_ring.exe"), "Elden Ring");
        assert_eq!(
            clean_exe_name(r"D:\Games\RocketLeague-Win64-Shipping.exe"),
            "RocketLeague"
        );
        assert_eq!(clean_exe_name(r"C:\Tools\obs_x64.exe"), "Obs");
        assert_eq!(
            clean_exe_name(r"C:\Games\Counter-Strike.exe"),
            "Counter-Strike"
        );
        assert_eq!(clean_exe_name(""), "Application");

        assert_eq!(
            sanitize_file_description("  Mozilla Firefox  "),
            Some("Mozilla Firefox".to_string())
        );
        assert_eq!(sanitize_file_description("   "), None);
        assert_eq!(sanitize_file_description("TODO: <File description>"), None);
        assert_eq!(sanitize_file_description("game.exe"), None);
    }

    #[test]
    fn extracts_exe_from_wasapi_session_identifier() {
        assert_eq!(
            extract_exe_from_session_id(
                r"{0.0.0.00000000}.{abc}|\Device\HarddiskVolume3\Program Files\Spotify\Spotify.exe%b{0000}"
            ),
            Some(r"\device\harddiskvolume3\program files\spotify\spotify.exe".to_string())
        );
        assert_eq!(
            extract_exe_from_session_id(r"{0.0.0.00000000}.{abc}|#%b{A9EF3FD9}"),
            None
        );
    }

    #[test]
    fn classifies_game_descendants_same_exe_voice_music_system_and_app() {
        let mut parents = HashMap::new();
        parents.insert(200, 100); // direct child of game
        parents.insert(300, 200); // grandchild of game
        parents.insert(500, 400); // unrelated process

        let game_exe = Some(r"d:\games\celeste\celeste.exe");

        assert_eq!(
            classify_kind(true, 0, None, Some(100), game_exe, &parents),
            SoundKind::System
        );
        // Direct game PID
        assert_eq!(
            classify_kind(false, 100, game_exe, Some(100), game_exe, &parents),
            SoundKind::Game
        );
        // Grandchild of game PID (different exe)
        assert_eq!(
            classify_kind(
                false,
                300,
                Some(r"d:\games\celeste\audio_helper.exe"),
                Some(100),
                game_exe,
                &parents
            ),
            SoundKind::Game
        );
        // Separate process with same executable as game
        assert_eq!(
            classify_kind(false, 999, game_exe, Some(100), game_exe, &parents),
            SoundKind::Game
        );
        // Voice apps
        assert_eq!(
            classify_kind(
                false,
                500,
                Some(r"c:\users\u\appdata\local\discord\app-1.0\discord.exe"),
                Some(100),
                game_exe,
                &parents
            ),
            SoundKind::Voice
        );
        assert_eq!(
            classify_kind(
                false,
                501,
                Some(r"c:\program files\teamspeak 3 client\ts3client_win64.exe"),
                Some(100),
                game_exe,
                &parents
            ),
            SoundKind::Voice
        );
        // Music apps
        assert_eq!(
            classify_kind(
                false,
                502,
                Some(r"c:\users\u\appdata\roaming\spotify\spotify.exe"),
                Some(100),
                game_exe,
                &parents
            ),
            SoundKind::Music
        );
        assert_eq!(
            classify_kind(
                false,
                503,
                Some(r"c:\program files\deezer\deezer.exe"),
                Some(100),
                game_exe,
                &parents
            ),
            SoundKind::Music
        );
        // Generic app
        assert_eq!(
            classify_kind(
                false,
                504,
                Some(r"c:\program files\mozilla firefox\firefox.exe"),
                Some(100),
                game_exe,
                &parents
            ),
            SoundKind::App
        );
    }

    #[test]
    fn hides_vesper_and_its_webview2_descendants_only() {
        let mut parents = HashMap::new();
        parents.insert(20, 10); // WebView2 browser child of Vesper (pid 10)
        parents.insert(30, 20); // WebView2 audio utility grandchild of Vesper
        parents.insert(80, 70); // WebView2 belonging to another app (pid 70)
                                // Cycle guard check
        parents.insert(90, 91);
        parents.insert(91, 90);

        let self_exe = Some(r"c:\program files\vesper\vesper.exe");
        let wv = Some(r"c:\program files (x86)\microsoft\edgewebview\msedgewebview2.exe");

        assert!(is_vesper_process(10, self_exe, 10, self_exe, &parents));
        assert!(is_vesper_process(20, wv, 10, self_exe, &parents));
        assert!(is_vesper_process(30, wv, 10, self_exe, &parents));
        assert!(is_vesper_process(99, self_exe, 10, self_exe, &parents));
        assert!(!is_vesper_process(80, wv, 10, self_exe, &parents));
        assert!(!is_vesper_process(90, wv, 10, self_exe, &parents));
    }

    #[test]
    fn groups_sessions_by_id_and_sorts_game_voice_music_app_system() {
        let raw = vec![
            RawSession {
                id: SYSTEM_ID.to_string(),
                name: SYSTEM_NAME.to_string(),
                volume: 50,
                muted: false,
                active: false,
                kind: SoundKind::System,
            },
            RawSession {
                id: r"c:\apps\firefox.exe".to_string(),
                name: "Firefox".to_string(),
                volume: 80,
                muted: false,
                active: true,
                kind: SoundKind::App,
            },
            RawSession {
                id: r"c:\apps\spotify.exe".to_string(),
                name: "Spotify".to_string(),
                volume: 45,
                muted: false,
                active: true,
                kind: SoundKind::Music,
            },
            // Two Discord sessions (multimedia inactive muted + communications active unmuted)
            RawSession {
                id: r"c:\apps\discord.exe".to_string(),
                name: "Discord".to_string(),
                volume: 100,
                muted: true,
                active: false,
                kind: SoundKind::Voice,
            },
            RawSession {
                id: r"c:\apps\discord.exe".to_string(),
                name: "Discord".to_string(),
                volume: 70,
                muted: false,
                active: true,
                kind: SoundKind::Voice,
            },
            RawSession {
                id: r"d:\games\hades.exe".to_string(),
                name: "Hades".to_string(),
                volume: 90,
                muted: false,
                active: true,
                kind: SoundKind::Game,
            },
            RawSession {
                id: r"c:\apps\chrome.exe".to_string(),
                name: "Chrome".to_string(),
                volume: 60,
                muted: true,
                active: false,
                kind: SoundKind::App,
            },
        ];

        let grouped = aggregate_sessions(raw);
        let kinds_and_names: Vec<(SoundKind, &str, u32, bool)> = grouped
            .iter()
            .map(|a| (a.kind, a.name.as_str(), a.volume, a.muted))
            .collect();

        assert_eq!(
            kinds_and_names,
            vec![
                (SoundKind::Game, "Hades", 90, false),
                (SoundKind::Voice, "Discord", 70, false),
                (SoundKind::Music, "Spotify", 45, false),
                (SoundKind::App, "Chrome", 60, true),
                (SoundKind::App, "Firefox", 80, false),
                (SoundKind::System, "Sons système", 50, false),
            ]
        );
    }

    #[test]
    fn shortens_and_disambiguates_output_names() {
        let raw = vec![
            (
                "tv".to_string(),
                "4 - LIVINGROOM TV (AMD High Definition Audio Device)".to_string(),
            ),
            (
                "spk".to_string(),
                "Haut-parleurs (Realtek(R) Audio)".to_string(),
            ),
            (
                "hd".to_string(),
                "Casque (2- SteelSeries Arctis 7 Game)".to_string(),
            ),
            (
                "gen".to_string(),
                "Speakers (High Definition Audio Device)".to_string(),
            ),
        ];

        let list = format_outputs(&raw, Some("tv"));
        assert_eq!(
            list,
            vec![
                SoundOutput {
                    id: "tv".to_string(),
                    name: "LIVINGROOM TV".to_string(),
                    current: true,
                },
                SoundOutput {
                    id: "hd".to_string(),
                    name: "Casque (SteelSeries Arctis 7 Game)".to_string(),
                    current: false,
                },
                SoundOutput {
                    id: "spk".to_string(),
                    name: "Haut-parleurs (Realtek Audio)".to_string(),
                    current: false,
                },
                SoundOutput {
                    id: "gen".to_string(),
                    name: "Speakers".to_string(),
                    current: false,
                },
            ]
        );

        // Two identical monitors keep their distinguishing prefix
        let dup = vec![
            (
                "m1".to_string(),
                "1 - DELL U2720Q (NVIDIA High Definition Audio)".to_string(),
            ),
            (
                "m2".to_string(),
                "2 - DELL U2720Q (NVIDIA High Definition Audio)".to_string(),
            ),
        ];
        let dup_list = format_outputs(&dup, None);
        assert_ne!(dup_list[0].name, dup_list[1].name);
        assert!(dup_list[0].name.contains("1 - DELL U2720Q"));
        assert!(dup_list[1].name.contains("2 - DELL U2720Q"));
    }

    #[test]
    fn remembers_and_clears_manual_choice_in_ram() {
        clear_manual_choice();
        assert_eq!(manual_choice(), None);
        set_manual_choice("out-1".to_string());
        assert_eq!(manual_choice(), Some("out-1".to_string()));
        clear_manual_choice();
        assert_eq!(manual_choice(), None);
    }

    #[test]
    fn rejects_empty_ids_without_touching_hardware() {
        assert!(change("   ", 5).is_err());
        assert!(toggle_mute("").is_err());
        let err = select_output("   ").unwrap_err();
        assert!(err.contains("introuvable") || err.contains("débranchée"));
    }

    #[test]
    #[ignore = "reads real Windows audio sessions and outputs; read-only"]
    fn real_hardware_read_only_sessions_and_outputs() {
        use windows::Win32::System::Com::COINIT_APARTMENTTHREADED;

        let outs = outputs().expect("outputs() failed");
        println!("=== Audio outputs ({}) ===", outs.len());
        for o in &outs {
            println!(
                "  [{}] {} (id={})",
                if o.current { "*" } else { " " },
                o.name,
                o.id
            );
        }

        let apps = sessions(None).expect("sessions() failed");
        println!("=== Audio sessions ({}) ===", apps.len());
        for a in &apps {
            println!(
                "  [{:?}] {} : {}%{} (id={})",
                a.kind,
                a.name,
                a.volume,
                if a.muted { " [MUTED]" } else { "" },
                a.id
            );
        }

        // Verify COM initialization also succeeds on an already-initialized STA thread.
        let sta_result = std::thread::spawn(|| {
            let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            let res = (outputs(), sessions(None));
            if hr.is_ok() {
                unsafe { CoUninitialize() };
            }
            res
        })
        .join()
        .expect("STA thread panicked");
        assert!(sta_result.0.is_ok());
        assert!(sta_result.1.is_ok());

        // Verify selecting an unknown output returns a clear French error without changing audio.
        let unknown_err = select_output("vesper-unknown-device-id").unwrap_err();
        assert!(unknown_err.contains("introuvable") || unknown_err.contains("débranchée"));

        for a in &apps {
            assert!(a.volume <= 100);
            assert!(!a.id.is_empty());
            assert!(!a.name.is_empty());
        }
    }
}
