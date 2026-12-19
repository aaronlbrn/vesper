use crate::audio::{self, DefaultOutputs, Wanted};
use crate::displays::{self, Monitor, SavedLayout};
use crate::settings::{data_dir, write_atomic, GameTvOverride, GlobalTvProfile};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};

/// Serializes every switch: UI, tray, controller and game watchdog may all ask at the same time.
static SWITCH_LOCK: Mutex<()> = Mutex::new(());
/// True between a successful switch to the TV and the matching restore, within this process.
static TV_SESSION: AtomicBool = AtomicBool::new(false);

fn lock_switch() -> MutexGuard<'static, ()> {
    SWITCH_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedMonitorSettings {
    pub device_path: String,
    pub hdr: Option<bool>,
    pub dpi: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesktopSnapshot {
    pub active: bool,
    pub captured_at_unix: u64,
    /// `multi_monitor_mode` in use when leaving the desk.
    pub mode: String,
    pub layout: SavedLayout,
    pub monitors: Vec<SavedMonitorSettings>,
    pub audio: DefaultOutputs,
}

#[derive(Debug, Clone, Serialize)]
pub struct TvModeStatus {
    pub tv_mode_active: bool,
    pub pending_crash_recovery: bool,
    pub active_game_title: Option<String>,
    pub last_actions: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct EffectiveTvSettings {
    pub target_display: String,
    pub target_display_name: Option<String>,
    pub multi_monitor_mode: String,
    pub resolution: String,
    pub refresh_hz: u32,
    pub hdr_mode: String,
    pub dpi_scale: u32,
    pub audio_device_id: String,
}

impl EffectiveTvSettings {
    pub fn from_profile(global: &GlobalTvProfile, game_ov: Option<&GameTvOverride>) -> Self {
        Self {
            target_display: global.target_display.clone(),
            target_display_name: global.target_display_name.clone(),
            multi_monitor_mode: global.multi_monitor_mode.clone(),
            resolution: game_ov
                .and_then(|o| o.resolution.clone())
                .unwrap_or_else(|| global.resolution.clone()),
            refresh_hz: game_ov
                .and_then(|o| o.refresh_hz)
                .unwrap_or(global.refresh_hz),
            hdr_mode: game_ov
                .and_then(|o| o.hdr_mode.clone())
                .unwrap_or_else(|| global.hdr_mode.clone()),
            dpi_scale: global.dpi_scale,
            audio_device_id: game_ov
                .and_then(|o| o.audio_device_id.clone())
                .unwrap_or_else(|| global.audio_device_id.clone()),
        }
    }
}

/// Present only while the desk still has to be restored.
pub fn snapshot_file_path() -> PathBuf {
    data_dir().join("snapshot_desktop.json")
}

/// Permanent copy of the last desk layout, never deleted.
fn last_desktop_file_path() -> PathBuf {
    data_dir().join("last_desktop.json")
}

fn read_snapshot(path: PathBuf) -> Option<DesktopSnapshot> {
    serde_json::from_str(&fs::read_to_string(path).ok()?).ok()
}

pub fn load_snapshot() -> Option<DesktopSnapshot> {
    read_snapshot(snapshot_file_path())
}

fn save_snapshot(snap: &DesktopSnapshot) -> Result<(), String> {
    let json =
        serde_json::to_string_pretty(snap).map_err(|e| format!("Erreur sérialisation : {e}"))?;
    for path in [last_desktop_file_path(), snapshot_file_path()] {
        write_atomic(&path, &json)
            .map_err(|e| format!("Impossible de sauvegarder la disposition du bureau : {e}"))?;
    }
    Ok(())
}

pub fn has_pending_recovery_snapshot() -> bool {
    load_snapshot().map(|s| s.active).unwrap_or(false)
}

fn capture_desktop(mode: &str) -> Result<DesktopSnapshot, String> {
    let monitors = displays::list_monitors()?
        .iter()
        .filter(|m| m.is_active())
        .map(|m| SavedMonitorSettings {
            device_path: m.device_path.clone(),
            hdr: displays::hdr_enabled(m.target),
            dpi: m.source.and_then(displays::dpi_percent),
        })
        .collect();
    Ok(DesktopSnapshot {
        active: true,
        captured_at_unix: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
        mode: mode.to_string(),
        layout: displays::capture_layout()?,
        monitors,
        audio: audio::current_defaults(),
    })
}

/// A snapshot left by a crashed session must be kept while the screens are still in TV layout, but it is
/// outdated once the desk came back by itself (reboot): the user may have rearranged it since.
fn must_capture(pending: Option<&DesktopSnapshot>, in_session: bool, desk_is_back: bool) -> bool {
    match pending {
        None => true,
        Some(snap) => !in_session && snap.mode == "tv_only" && desk_is_back,
    }
}

/// Finds the TV chosen in the profile. Never falls back to another screen.
fn resolve_target(wanted: &str, name: Option<&str>) -> Result<Monitor, String> {
    let monitors = displays::list_monitors()?;
    let found = if wanted.is_empty() || wanted == "primary" {
        monitors.iter().find(|m| m.is_primary())
    } else if wanted.starts_with(r"\\.\") {
        // Profile from an older version that could not be migrated yet.
        crate::hardware::find_display_by_gdi_name(wanted)
            .and_then(|(path, _)| displays::find_monitor(&monitors, &path))
    } else {
        displays::find_monitor(&monitors, wanted)
    };
    found.cloned().ok_or_else(|| {
        format!(
            "Télé non détectée ({}) : allumez-la, vérifiez le câble ou choisissez-la à nouveau dans Profil Télé",
            name.unwrap_or("écran inconnu")
        )
    })
}

/// Top-left corner of the TV on the Windows desktop, to place the Vesper window on it.
pub fn tv_position(global: &GlobalTvProfile) -> Option<(i32, i32)> {
    let tv = resolve_target(&global.target_display, None).ok()?;
    tv.is_active().then_some((tv.x, tv.y))
}

/// Saves the desk (if not already saved) and applies the TV display, scaling, HDR and audio settings.
/// When the TV cannot be lit, the desk is put back and an error is returned.
pub fn enter_tv_mode(
    global: &GlobalTvProfile,
    game_ov: Option<&GameTvOverride>,
) -> Result<Vec<String>, String> {
    let _guard = lock_switch();
    let mut notes = Vec::new();
    let eff = EffectiveTvSettings::from_profile(global, game_ov);

    // Checked first: nothing must change if the TV is not there.
    resolve_target(&eff.target_display, eff.target_display_name.as_deref())?;

    let in_session = TV_SESSION.load(Ordering::SeqCst);
    let pending = load_snapshot().filter(|s| s.active);
    let desk_is_back = pending.as_ref().is_some_and(|s| {
        displays::list_monitors().is_ok_and(|m| s.layout.same_screens_active(&m))
    });
    if must_capture(pending.as_ref(), in_session, desk_is_back) {
        let snap = capture_desktop(&eff.multi_monitor_mode)?;
        save_snapshot(&snap)?;
        notes.push(format!(
            "Bureau sauvegardé ({} écran(s))",
            snap.layout.paths.len()
        ));
    }

    if let Err(err) = apply_tv_settings(&eff, &mut notes) {
        if in_session {
            return Err(err);
        }
        return Err(match restore_locked() {
            Ok(_) => format!("{err}. Le bureau a été conservé."),
            Err(e) => format!("{err}. {e}"),
        });
    }
    TV_SESSION.store(true, Ordering::SeqCst);
    Ok(notes)
}

/// Re-applies TV settings during a TV session (after a game changed them). Does nothing on the desk.
pub fn apply_effective_tv_settings(
    eff: &EffectiveTvSettings,
    notes: &mut Vec<String>,
) -> Result<(), String> {
    let _guard = lock_switch();
    if !TV_SESSION.load(Ordering::SeqCst) {
        return Err("Le mode Télé n’est plus actif".to_string());
    }
    apply_tv_settings(eff, notes)
}

/// Only the topology is mandatory: an unsupported refresh rate or HDR must not prevent playing.
fn apply_tv_settings(eff: &EffectiveTvSettings, notes: &mut Vec<String>) -> Result<(), String> {
    let name = eff.target_display_name.as_deref();
    let tv = resolve_target(&eff.target_display, name)?;

    // 1. Topology
    let tv_only = eff.multi_monitor_mode == "tv_only";
    if displays::activate(tv.target, tv_only)? {
        notes.push(if tv_only {
            format!("{} allumée, écrans du bureau éteints", tv.display_name())
        } else {
            format!("{} allumée", tv.display_name())
        });
    }
    // From now on, follow this exact screen ("primary" could designate another one after the switch).
    let refresh = || -> Result<Monitor, String> {
        displays::list_monitors()?
            .into_iter()
            .find(|m| m.target == tv.target && m.is_active())
            .ok_or_else(|| "La télé s’est éteinte pendant la bascule".to_string())
    };

    // 2. Resolution and refresh rate
    let resolution = parse_resolution_pair(&eff.resolution);
    match displays::apply_mode(&refresh()?, resolution, eff.refresh_hz) {
        Ok(msg) => notes.push(msg),
        Err(warn) => notes.push(format!("Affichage inchangé : {warn}")),
    }

    // 3. Primary screen (games open on it), once the TV has its final size
    if eff.multi_monitor_mode == "tv_primary" {
        if let Err(warn) = displays::make_primary(tv.target) {
            notes.push(format!("Télé non définie comme écran principal : {warn}"));
        }
    }

    // 4. HDR
    if eff.hdr_mode == "on" || eff.hdr_mode == "off" {
        let want = eff.hdr_mode == "on";
        match displays::hdr_enabled(tv.target) {
            Some(current) if current != want => match displays::set_hdr(tv.target, want) {
                Ok(()) => notes.push(if want { "HDR activé" } else { "HDR désactivé" }.to_string()),
                Err(warn) => notes.push(warn),
            },
            None if want => notes.push("HDR non pris en charge par cet écran".to_string()),
            _ => {}
        }
    }

    // 5. Windows scaling
    if eff.dpi_scale > 0 {
        if let Some(source) = refresh()?.source {
            if let Err(warn) = displays::set_dpi_percent(source, eff.dpi_scale) {
                notes.push(warn);
            }
        }
    }

    // 6. Sound
    let wanted = match eff.audio_device_id.as_str() {
        "" | "keep" => None,
        audio::TV_AUTO => Some(Wanted::MonitorNamed(tv.name.clone())),
        id => Some(Wanted::Id(id.to_string())),
    };
    if let Some(wanted) = wanted {
        notes.push(audio::switch_to_tv(wanted));
    }
    Ok(())
}

/// Puts the desk back exactly as it was. The snapshot is deleted only once the screens really are back;
/// on error it is kept, so that the user can try again.
pub fn restore_desktop_snapshot() -> Result<Vec<String>, String> {
    let _guard = lock_switch();
    restore_locked()
}

fn restore_locked() -> Result<Vec<String>, String> {
    let snap = match load_snapshot().filter(|s| s.active) {
        Some(s) => s,
        None => {
            // Nothing pending: only useful if a screen of the last known desk is off.
            let last = read_snapshot(last_desktop_file_path());
            let monitors = displays::list_monitors()?;
            match last {
                Some(s) if !s.layout.same_screens_active(&monitors) => s,
                _ => return Ok(vec!["Le bureau est déjà en place".to_string()]),
            }
        }
    };

    let mut notes = snap.layout.restore()?;

    for m in displays::list_monitors()?.iter().filter(|m| m.is_active()) {
        let Some(saved) = snap
            .monitors
            .iter()
            .find(|s| s.device_path.eq_ignore_ascii_case(&m.device_path))
        else {
            continue;
        };
        if let Some(hdr) = saved.hdr {
            if displays::hdr_enabled(m.target) != Some(hdr) {
                let _ = displays::set_hdr(m.target, hdr);
            }
        }
        if let (Some(source), Some(dpi)) = (m.source, saved.dpi) {
            let _ = displays::set_dpi_percent(source, dpi);
        }
    }

    if let Err(e) = audio::restore(&snap.audio) {
        notes.push(format!("Son du bureau non rétabli : {e}"));
    }

    let _ = fs::remove_file(snapshot_file_path());
    TV_SESSION.store(false, Ordering::SeqCst);
    notes.push("Bureau restauré".to_string());
    Ok(notes)
}

/// Lightweight anti-cheat-safe watchdog: watches only process exit (no memory access/injection).
pub fn spawn_game_watchdog(
    app: AppHandle,
    install_dir: String,
    game_title: String,
    global_profile: GlobalTvProfile,
    active_flag: Arc<AtomicBool>,
) {
    active_flag.store(true, Ordering::SeqCst);
    thread::spawn(move || {
        let install_lower = install_dir.to_ascii_lowercase();
        let start = Instant::now();
        let mut tracked_pids: Vec<u32> = Vec::new();

        // Phase 1: wait up to 45 seconds for a process launched from the game's install_dir
        while start.elapsed() < Duration::from_secs(45) {
            if !active_flag.load(Ordering::SeqCst) {
                return;
            }
            thread::sleep(Duration::from_secs(2));
            let found = find_pids_in_folder(&install_lower);
            if !found.is_empty() {
                tracked_pids = found;
                break;
            }
        }

        if tracked_pids.is_empty() {
            active_flag.store(false, Ordering::SeqCst);
            return;
        }

        // Phase 2: wait until all tracked game processes exit (normal exit OR crash)
        loop {
            if !active_flag.load(Ordering::SeqCst) {
                return;
            }
            thread::sleep(Duration::from_secs(2));
            let still_running = tracked_pids.iter().any(|&pid| is_pid_alive(pid));
            if !still_running {
                // Re-check folder once in case a launcher stub handed off to the main game binary
                let more = find_pids_in_folder(&install_lower);
                if more.is_empty() {
                    break;
                }
                tracked_pids = more;
            }
        }

        active_flag.store(false, Ordering::SeqCst);

        // Phase 3: restore either Desktop or Global TV profile and refocus Vesper
        let status = if global_profile.after_game_close == "restore_desktop" {
            let notes = restore_desktop_snapshot().unwrap_or_default();
            TvModeStatus {
                tv_mode_active: false,
                pending_crash_recovery: false,
                active_game_title: None,
                last_actions: notes,
            }
        } else {
            let mut notes = vec![format!("{game_title} fermé — retour à l’accueil Télé")];
            let eff = EffectiveTvSettings::from_profile(&global_profile, None);
            let _ = apply_effective_tv_settings(&eff, &mut notes);
            if let Some(win) = app.get_webview_window("tv") {
                let _ = win.unminimize();
                let _ = win.set_focus();
            }
            TvModeStatus {
                tv_mode_active: has_pending_recovery_snapshot(),
                pending_crash_recovery: false,
                active_game_title: None,
                last_actions: notes,
            }
        };

        let _ = app.emit("vesper://tv-state", status);
    });
}

pub fn parse_resolution_pair(res: &str) -> Option<(u32, u32)> {
    let lower = res.trim().to_ascii_lowercase();
    if lower.is_empty() || lower == "native" {
        return None;
    }
    let sep = if lower.contains('x') {
        'x'
    } else if lower.contains('×') {
        '×'
    } else {
        return None;
    };
    let mut parts = lower.split(sep);
    let w = parts.next()?.trim().parse::<u32>().ok()?;
    let h = parts.next()?.trim().parse::<u32>().ok()?;
    if w >= 800 && h >= 600 {
        Some((w, h))
    } else {
        None
    }
}

#[cfg(windows)]
fn find_pids_in_folder(install_dir_lower: &str) -> Vec<u32> {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };

    if install_dir_lower.is_empty() {
        return Vec::new();
    }

    let mut pids = Vec::new();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return pids;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };

        if Process32FirstW(snap, &mut entry).is_ok() {
            loop {
                let pid = entry.th32ProcessID;
                if pid > 4 && pid != std::process::id() {
                    if let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                        let mut buf = vec![0u16; 512];
                        let mut len = buf.len() as u32;
                        if QueryFullProcessImageNameW(
                            handle,
                            PROCESS_NAME_FORMAT(0),
                            PWSTR(buf.as_mut_ptr()),
                            &mut len,
                        )
                        .is_ok()
                        {
                            let path_low =
                                String::from_utf16_lossy(&buf[..len as usize]).to_ascii_lowercase();
                            if path_low.starts_with(install_dir_lower) {
                                pids.push(pid);
                            }
                        }
                        let _ = CloseHandle(handle);
                    }
                }
                if Process32NextW(snap, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }
    pids
}

#[cfg(not(windows))]
fn find_pids_in_folder(_install_dir_lower: &str) -> Vec<u32> {
    Vec::new()
}

#[cfg(windows)]
fn is_pid_alive(pid: u32) -> bool {
    use windows::Win32::Foundation::{CloseHandle, STILL_ACTIVE};
    use windows::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return false;
        };
        let mut code = 0u32;
        let alive = GetExitCodeProcess(handle, &mut code).is_ok() && code == STILL_ACTIVE.0 as u32;
        let _ = CloseHandle(handle);
        alive
    }
}

#[cfg(not(windows))]
fn is_pid_alive(_pid: u32) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_resolution_strings_cleanly() {
        assert_eq!(parse_resolution_pair("3840x2160"), Some((3840, 2160)));
        assert_eq!(parse_resolution_pair("2560×1440"), Some((2560, 1440)));
        assert_eq!(parse_resolution_pair("native"), None);
        assert_eq!(parse_resolution_pair("bad"), None);
    }

    #[test]
    fn merges_per_game_override_onto_global_profile() {
        let global = GlobalTvProfile::default();
        let ov = GameTvOverride {
            resolution: Some("2560x1440".to_string()),
            refresh_hz: Some(60),
            hdr_mode: Some("off".to_string()),
            audio_device_id: None,
            vrr_fullscreen_hint: None,
        };
        let eff = EffectiveTvSettings::from_profile(&global, Some(&ov));
        assert_eq!(eff.resolution, "2560x1440");
        assert_eq!(eff.refresh_hz, 60);
        assert_eq!(eff.hdr_mode, "off");
        assert_eq!(eff.audio_device_id, global.audio_device_id);
    }

    fn snapshot(mode: &str) -> DesktopSnapshot {
        DesktopSnapshot {
            active: true,
            captured_at_unix: 0,
            mode: mode.to_string(),
            layout: SavedLayout::default(),
            monitors: Vec::new(),
            audio: DefaultOutputs::default(),
        }
    }

    #[test]
    fn keeps_the_desk_snapshot_until_the_desk_is_really_back() {
        let tv_only = snapshot("tv_only");
        assert!(must_capture(None, false, false));
        // Launching a game from the TV must not overwrite the desk with the TV layout.
        assert!(!must_capture(Some(&tv_only), true, false));
        // Crash, screens still in TV layout.
        assert!(!must_capture(Some(&tv_only), false, false));
        // Crash then reboot: the desk came back by itself.
        assert!(must_capture(Some(&tv_only), false, true));
        // Both screens stay on in this mode: cannot tell, keep the snapshot.
        assert!(!must_capture(Some(&snapshot("tv_primary")), false, true));
    }
}
