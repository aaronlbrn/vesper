use crate::settings::{GameTvOverride, GlobalTvProfile};
use serde::{Deserialize, Serialize};
use std::env;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::AppHandle;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedDisplayMode {
    pub device_name: String,
    pub width: u32,
    pub height: u32,
    pub refresh_hz: u32,
    pub pos_x: i32,
    pub pos_y: i32,
    pub is_primary: bool,
    pub hdr_enabled: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedCcdPath {
    pub adapter_high: i32,
    pub adapter_low: u32,
    pub source_id: u32,
    pub target_id: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesktopSnapshot {
    pub active: bool,
    pub captured_at_unix: u64,
    pub displays: Vec<SavedDisplayMode>,
    pub default_audio_id: Option<String>,
    #[serde(default)]
    pub activated_target_device: Option<String>,
    #[serde(default)]
    pub active_ccd_paths: Vec<SavedCcdPath>,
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
    pub multi_monitor_mode: String,
    pub resolution: String,
    pub refresh_hz: u32,
    pub hdr_mode: String,
    pub audio_device_id: String,
}

impl EffectiveTvSettings {
    pub fn from_profile(global: &GlobalTvProfile, game_ov: Option<&GameTvOverride>) -> Self {
        Self {
            target_display: global.target_display.clone(),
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
            audio_device_id: game_ov
                .and_then(|o| o.audio_device_id.clone())
                .unwrap_or_else(|| global.audio_device_id.clone()),
        }
    }
}

pub fn snapshot_file_path() -> PathBuf {
    let base = env::var("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."));
    base.join("com.vesper.tv").join("snapshot_desktop.json")
}

pub fn load_snapshot() -> Option<DesktopSnapshot> {
    let raw = fs::read_to_string(snapshot_file_path()).ok()?;
    serde_json::from_str::<DesktopSnapshot>(&raw).ok()
}

pub fn save_snapshot(snap: &DesktopSnapshot) -> Result<(), String> {
    let path = snapshot_file_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Erreur dossier snapshot : {e}"))?;
    }
    let json =
        serde_json::to_string_pretty(snap).map_err(|e| format!("Erreur sérialisation : {e}"))?;
    fs::write(path, json).map_err(|e| format!("Erreur écriture snapshot_desktop.json : {e}"))
}

pub fn clear_snapshot_file() {
    let _ = fs::remove_file(snapshot_file_path());
}

pub fn has_pending_recovery_snapshot() -> bool {
    load_snapshot().map(|s| s.active).unwrap_or(false)
}

/// Captures the current Desktop state (if not already captured) and applies TV display/Hz/HDR/audio settings.
pub fn enter_tv_mode(
    global: &GlobalTvProfile,
    game_ov: Option<&GameTvOverride>,
) -> Result<Vec<String>, String> {
    let mut notes = Vec::new();

    let eff = EffectiveTvSettings::from_profile(global, game_ov);

    if !has_pending_recovery_snapshot() {
        let mut snap = capture_current_desktop_snapshot();
        #[cfg(windows)]
        {
            let resolved_target = resolve_target_display_device(&eff.target_display);
            let was_active = snap
                .displays
                .iter()
                .any(|d| d.device_name.eq_ignore_ascii_case(&resolved_target));
            if !was_active {
                snap.activated_target_device = Some(resolved_target);
            }
        }
        save_snapshot(&snap)?;
        notes.push(format!(
            "État du bureau sauvegardé ({} écran(s))",
            snap.displays.len()
        ));
    }

    apply_effective_tv_settings(&eff, &mut notes)?;
    Ok(notes)
}

/// Applies per-game or global TV settings without overwriting the original desktop snapshot.
pub fn apply_effective_tv_settings(
    eff: &EffectiveTvSettings,
    notes: &mut Vec<String>,
) -> Result<(), String> {
    #[cfg(windows)]
    {
        let target_dev = resolve_target_display_device(&eff.target_display);
        let parsed_res = parse_resolution_pair(&eff.resolution);

        // 1. Activate disconnected/virtual TV display & switch topology via modern Windows CCD (SetDisplayConfig)
        let tv_only = eff.multi_monitor_mode == "tv_only";
        match ccd_activate_display(&target_dev, tv_only) {
            Ok(Some(msg)) => {
                notes.push(msg);
                // Give Windows ~450ms to bring the newly awakened display's GDI device online
                thread::sleep(Duration::from_millis(450));
            }
            Ok(None) => {}
            Err(err) => {
                // Fallback to legacy GDI only if CCD failed
                if tv_only {
                    if let Some(msg) = switch_to_single_display(&target_dev, parsed_res, eff.refresh_hz) {
                        notes.push(msg);
                    } else {
                        return Err(err);
                    }
                } else if let Some(msg) = ensure_display_attached(
                    &target_dev,
                    eff.multi_monitor_mode == "tv_primary",
                    parsed_res,
                    eff.refresh_hz,
                ) {
                    notes.push(msg);
                } else {
                    return Err(err);
                }
            }
        }

        // 2. Resolution & Refresh Rate (validated with CDS_TEST first)
        if parsed_res.is_some() || eff.refresh_hz > 0 {
            match apply_display_mode(&target_dev, parsed_res, eff.refresh_hz) {
                Ok(msg) => notes.push(msg),
                Err(warn) => notes.push(format!("Affichage inchangé : {warn}")),
            }
        }

        // 3. Windows HDR (On / Off / Keep)
        if eff.hdr_mode == "on" || eff.hdr_mode == "off" {
            let want_hdr = eff.hdr_mode == "on";
            match set_display_hdr(&target_dev, want_hdr) {
                Ok(msg) => notes.push(msg),
                Err(warn) => notes.push(warn),
            }
        }

        // 4. Default Windows Audio Output (with short retry loop while HDMI audio wakes up)
        if !eff.audio_device_id.is_empty() && eff.audio_device_id != "keep" {
            match set_default_audio_endpoint_with_retry(&eff.audio_device_id, 6) {
                Ok(()) => notes.push("Sortie audio basculée".to_string()),
                Err(warn) => notes.push(format!("Audio inchangé : {warn}")),
            }
        }
    }

    #[cfg(not(windows))]
    {
        let _ = eff;
        notes.push("Simulation hors Windows".to_string());
    }

    Ok(())
}

/// Restores the exact Desktop state saved in `snapshot_desktop.json` and removes the snapshot file.
pub fn restore_desktop_snapshot() -> Result<Vec<String>, String> {
    let Some(snap) = load_snapshot() else {
        return Ok(vec!["Aucun état de bureau en attente.".to_string()]);
    };

    let mut notes = Vec::new();

    #[cfg(windows)]
    {
        // 1. Restore exact CCD display topology first (disconnects any awakened virtual/TV screen cleanly)
        if !snap.active_ccd_paths.is_empty() {
            if let Ok(msg) = ccd_restore_paths(&snap.active_ccd_paths) {
                notes.push(msg);
                thread::sleep(Duration::from_millis(400));
            }
        }
        // 2. Re-apply exact resolution, Hz, coordinates and HDR on each restored desktop monitor
        if !snap.displays.is_empty() {
            restore_displays(
                &snap.displays,
                snap.activated_target_device.as_deref(),
                &mut notes,
            );
            for d in &snap.displays {
                if let Some(hdr) = d.hdr_enabled {
                    let _ = set_display_hdr(&d.device_name, hdr);
                }
            }
        }
        if let Some(ref audio_id) = snap.default_audio_id {
            if !audio_id.is_empty() {
                match set_default_audio_endpoint(audio_id) {
                    Ok(()) => notes.push("Sortie audio du bureau restaurée".to_string()),
                    Err(e) => notes.push(format!("Restauration audio partielle : {e}")),
                }
            }
        }
    }

    clear_snapshot_file();
    notes.push("Bureau Windows restauré".to_string());
    Ok(notes)
}

/// Watchdog phase distinguishing waiting for a launcher/update from an actively running game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WatchdogPhase {
    #[default]
    Idle,
    Waiting,
    Running,
}

#[derive(Debug, Default)]
struct WatchdogInner {
    generation: u64,
    phase: WatchdogPhase,
}

/// Generation-scoped coordinator so each launch cancels any prior watcher,
/// and controller Guide-wake stays available while waiting for slow launchers.
#[derive(Debug, Default)]
pub struct WatchdogState {
    inner: std::sync::Mutex<WatchdogInner>,
}

impl WatchdogState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts a new watchdog generation in the `Waiting` phase, cancelling any earlier watcher.
    pub fn begin_waiting(&self) -> u64 {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.generation = guard.generation.wrapping_add(1);
        if guard.generation == 0 {
            guard.generation = 1;
        }
        guard.phase = WatchdogPhase::Waiting;
        guard.generation
    }

    /// Transitions the matching generation to `Running`. Returns `false` if superseded/cancelled.
    pub fn mark_running(&self, gen: u64) -> bool {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if guard.generation != gen {
            return false;
        }
        guard.phase = WatchdogPhase::Running;
        true
    }

    /// Finishes the matching generation and resets to `Idle`. Returns `false` if superseded/cancelled.
    pub fn finish(&self, gen: u64) -> bool {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if guard.generation != gen {
            return false;
        }
        guard.phase = WatchdogPhase::Idle;
        true
    }

    /// Cancels any active watcher immediately.
    pub fn cancel(&self) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.generation = guard.generation.wrapping_add(1);
        if guard.generation == 0 {
            guard.generation = 1;
        }
        guard.phase = WatchdogPhase::Idle;
    }

    /// Returns true if `gen` is still the active watcher generation.
    pub fn is_current(&self, gen: u64) -> bool {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.generation == gen
    }

    /// Returns true ONLY once a game process has been observed running (not while waiting).
    pub fn is_game_running(&self) -> bool {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.phase == WatchdogPhase::Running
    }

    pub fn phase(&self) -> WatchdogPhase {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.phase
    }
}

/// Target watched by the process exit watchdog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WatchTarget {
    /// Any process whose executable resides strictly inside this folder.
    Folder(String),
    /// Only processes matching this exact executable path (used for shared/root folders).
    ExactExe(String),
}

const WATCHDOG_WAIT_TIMEOUT: Duration = Duration::from_secs(600);
const WATCHDOG_POLL_INTERVAL: Duration = Duration::from_secs(2);

/// Lightweight anti-cheat-safe watchdog: watches only process exit (no memory access/injection).
pub fn spawn_game_watchdog(
    app: AppHandle,
    target: WatchTarget,
    game_title: String,
    global_profile: GlobalTvProfile,
    watchdog_state: Arc<WatchdogState>,
) -> u64 {
    let gen = watchdog_state.begin_waiting();

    thread::spawn(move || {
        let start = Instant::now();
        let mut tracked_pids: Vec<u32> = Vec::new();

        // Phase 1: wait up to 10 minutes for the game process (launchers/updates can be slow).
        // WatchdogPhase stays `Waiting` here so controller wake remains functional.
        while start.elapsed() < WATCHDOG_WAIT_TIMEOUT {
            if !watchdog_state.is_current(gen) {
                return;
            }
            thread::sleep(WATCHDOG_POLL_INTERVAL);
            if !watchdog_state.is_current(gen) {
                return;
            }
            let found = find_pids_for_target(&target);
            if !found.is_empty() {
                tracked_pids = found;
                break;
            }
        }

        if tracked_pids.is_empty() {
            if watchdog_state.finish(gen) {
                crate::clear_active_game_title(&app);
            }
            return;
        }

        if !watchdog_state.mark_running(gen) {
            return;
        }

        // Phase 2: wait until all tracked game processes exit (normal exit OR crash)
        loop {
            if !watchdog_state.is_current(gen) {
                return;
            }
            thread::sleep(WATCHDOG_POLL_INTERVAL);
            if !watchdog_state.is_current(gen) {
                return;
            }
            let still_running = tracked_pids.iter().any(|&pid| is_pid_alive(pid));
            if !still_running {
                // Re-check once in case a launcher stub handed off to the main game binary
                let more = find_pids_for_target(&target);
                if more.is_empty() {
                    break;
                }
                tracked_pids = more;
            }
        }

        if !watchdog_state.finish(gen) {
            return;
        }

        // Phase 3: route through AppState single source of truth
        if global_profile.after_game_close == "restore_desktop" {
            let _ = crate::restore_desktop_internal(&app, false);
        } else {
            let _ = crate::return_to_tv_home_internal(&app, &game_title);
        }
    });

    gen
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
fn capture_current_desktop_snapshot() -> DesktopSnapshot {
    use windows::core::PCWSTR;
    use windows::Win32::Graphics::Gdi::{
        EnumDisplayDevicesW, EnumDisplaySettingsW, DEVMODEW, DISPLAY_DEVICEW,
        DISPLAY_DEVICE_ACTIVE, DISPLAY_DEVICE_PRIMARY_DEVICE, ENUM_CURRENT_SETTINGS,
    };

    let mut displays = Vec::new();
    let mut idx = 0u32;

    unsafe {
        loop {
            let mut dev = DISPLAY_DEVICEW {
                cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32,
                ..Default::default()
            };
            if !EnumDisplayDevicesW(PCWSTR::null(), idx, &mut dev, 0).as_bool() {
                break;
            }
            idx += 1;
            if (dev.StateFlags & DISPLAY_DEVICE_ACTIVE).0 == 0 {
                continue;
            }
            let end = dev
                .DeviceName
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(dev.DeviceName.len());
            let name = String::from_utf16_lossy(&dev.DeviceName[..end]);
            let name_w: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();

            let mut dm = DEVMODEW {
                dmSize: std::mem::size_of::<DEVMODEW>() as u16,
                ..Default::default()
            };
            if !EnumDisplaySettingsW(PCWSTR(name_w.as_ptr()), ENUM_CURRENT_SETTINGS, &mut dm)
                .as_bool()
            {
                continue;
            }

            let pos = dm.Anonymous1.Anonymous2.dmPosition;
            let hdr_enabled = query_display_hdr(&name);

            displays.push(SavedDisplayMode {
                device_name: name,
                width: dm.dmPelsWidth,
                height: dm.dmPelsHeight,
                refresh_hz: dm.dmDisplayFrequency,
                pos_x: pos.x,
                pos_y: pos.y,
                is_primary: (dev.StateFlags & DISPLAY_DEVICE_PRIMARY_DEVICE).0 != 0,
                hdr_enabled,
            });
        }
    }

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    DesktopSnapshot {
        active: true,
        captured_at_unix: now,
        displays,
        default_audio_id: get_default_audio_endpoint_id(),
        activated_target_device: None,
        active_ccd_paths: capture_active_ccd_paths(),
    }
}

#[cfg(not(windows))]
fn capture_current_desktop_snapshot() -> DesktopSnapshot {
    DesktopSnapshot {
        active: true,
        captured_at_unix: 0,
        displays: Vec::new(),
        default_audio_id: None,
        activated_target_device: None,
        active_ccd_paths: Vec::new(),
    }
}

#[cfg(windows)]
fn capture_active_ccd_paths() -> Vec<SavedCcdPath> {
    use windows::Win32::Devices::Display::{
        GetDisplayConfigBufferSizes, QueryDisplayConfig, DISPLAYCONFIG_MODE_INFO,
        DISPLAYCONFIG_PATH_INFO, QDC_ONLY_ACTIVE_PATHS,
    };
    use windows::Win32::Foundation::ERROR_SUCCESS;

    let mut out = Vec::new();
    unsafe {
        let mut p_cnt = 0u32;
        let mut m_cnt = 0u32;
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut p_cnt, &mut m_cnt)
            != ERROR_SUCCESS
        {
            return out;
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); p_cnt as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); m_cnt as usize];
        if QueryDisplayConfig(
            QDC_ONLY_ACTIVE_PATHS,
            &mut p_cnt,
            paths.as_mut_ptr(),
            &mut m_cnt,
            modes.as_mut_ptr(),
            None,
        ) != ERROR_SUCCESS
        {
            return out;
        }
        for p in &paths[..p_cnt as usize] {
            out.push(SavedCcdPath {
                adapter_high: p.targetInfo.adapterId.HighPart,
                adapter_low: p.targetInfo.adapterId.LowPart,
                source_id: p.sourceInfo.id,
                target_id: p.targetInfo.id,
            });
        }
    }
    out
}

#[cfg(windows)]
fn ccd_activate_display(target_dev: &str, tv_only: bool) -> Result<Option<String>, String> {
    use windows::Win32::Devices::Display::{
        DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes, QueryDisplayConfig,
        SetDisplayConfig, DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
        DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO,
        DISPLAYCONFIG_SOURCE_DEVICE_NAME, QDC_ALL_PATHS, SDC_ALLOW_CHANGES, SDC_APPLY,
        SDC_SAVE_TO_DATABASE, SDC_USE_SUPPLIED_DISPLAY_CONFIG,
    };
    use windows::Win32::Foundation::ERROR_SUCCESS;

    const PATH_ACTIVE_FLAG: u32 = 0x0000_0001;
    const MODE_IDX_INVALID: u32 = 0xFFFF_FFFF;

    unsafe {
        let mut p_cnt = 0u32;
        let mut m_cnt = 0u32;
        if GetDisplayConfigBufferSizes(QDC_ALL_PATHS, &mut p_cnt, &mut m_cnt) != ERROR_SUCCESS {
            return Err("Impossible de lire la configuration CCD Windows".to_string());
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); p_cnt as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); m_cnt as usize];
        if QueryDisplayConfig(
            QDC_ALL_PATHS,
            &mut p_cnt,
            paths.as_mut_ptr(),
            &mut m_cnt,
            modes.as_mut_ptr(),
            None,
        ) != ERROR_SUCCESS
        {
            return Err("Échec de QueryDisplayConfig(QDC_ALL_PATHS)".to_string());
        }

        let all_paths = &paths[..p_cnt as usize];
        let mut matched_target: Option<DISPLAYCONFIG_PATH_INFO> = None;
        let mut currently_active: Vec<DISPLAYCONFIG_PATH_INFO> = Vec::new();

        for &p in all_paths {
            if !p.targetInfo.targetAvailable.as_bool() {
                continue;
            }
            let is_active = (p.flags & PATH_ACTIVE_FLAG) != 0;
            if is_active {
                currently_active.push(p);
            }

            let mut src = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
                header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                    size: std::mem::size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
                    adapterId: p.sourceInfo.adapterId,
                    id: p.sourceInfo.id,
                },
                ..Default::default()
            };
            if DisplayConfigGetDeviceInfo(&mut src.header) == 0 {
                let end = src
                    .viewGdiDeviceName
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(src.viewGdiDeviceName.len());
                let gdi = String::from_utf16_lossy(&src.viewGdiDeviceName[..end]);
                if gdi.eq_ignore_ascii_case(target_dev) {
                    if matched_target.is_none() || is_active {
                        matched_target = Some(p);
                    }
                }
            }
        }

        let Some(mut chosen) = matched_target else {
            return Err(format!("Écran cible introuvable dans Windows : {target_dev}"));
        };

        let already_active = (chosen.flags & PATH_ACTIVE_FLAG) != 0;
        if tv_only && already_active && currently_active.len() == 1 {
            return Ok(None);
        }
        if !tv_only && already_active {
            return Ok(None);
        }

        chosen.flags |= PATH_ACTIVE_FLAG;
        chosen.sourceInfo.Anonymous.modeInfoIdx = MODE_IDX_INVALID;
        chosen.targetInfo.Anonymous.modeInfoIdx = MODE_IDX_INVALID;

        let mut desired = Vec::new();
        if tv_only {
            desired.push(chosen);
        } else {
            for mut ap in currently_active {
                ap.sourceInfo.Anonymous.modeInfoIdx = MODE_IDX_INVALID;
                ap.targetInfo.Anonymous.modeInfoIdx = MODE_IDX_INVALID;
                desired.push(ap);
            }
            desired.push(chosen);
        }

        let flags = SDC_APPLY | SDC_USE_SUPPLIED_DISPLAY_CONFIG | SDC_ALLOW_CHANGES | SDC_SAVE_TO_DATABASE;
        let rc = SetDisplayConfig(Some(&desired), None, flags);
        if rc == ERROR_SUCCESS.0 as i32 {
            Ok(Some(if tv_only {
                "Bascule sur la Télé effectuée (écrans du bureau coupés)".to_string()
            } else {
                "Écran Télé activé".to_string()
            }))
        } else {
            Err(format!("SetDisplayConfig a refusé la bascule (code {rc})"))
        }
    }
}

#[cfg(windows)]
fn ccd_restore_paths(saved: &[SavedCcdPath]) -> Result<String, String> {
    use windows::Win32::Devices::Display::{
        GetDisplayConfigBufferSizes, QueryDisplayConfig, SetDisplayConfig,
        DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO, QDC_ALL_PATHS, SDC_ALLOW_CHANGES,
        SDC_APPLY, SDC_SAVE_TO_DATABASE, SDC_USE_SUPPLIED_DISPLAY_CONFIG,
    };
    use windows::Win32::Foundation::ERROR_SUCCESS;

    const PATH_ACTIVE_FLAG: u32 = 0x0000_0001;
    const MODE_IDX_INVALID: u32 = 0xFFFF_FFFF;

    unsafe {
        let mut p_cnt = 0u32;
        let mut m_cnt = 0u32;
        if GetDisplayConfigBufferSizes(QDC_ALL_PATHS, &mut p_cnt, &mut m_cnt) != ERROR_SUCCESS {
            return Err("Impossible de lire les chemins CCD pour restauration".to_string());
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); p_cnt as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); m_cnt as usize];
        if QueryDisplayConfig(
            QDC_ALL_PATHS,
            &mut p_cnt,
            paths.as_mut_ptr(),
            &mut m_cnt,
            modes.as_mut_ptr(),
            None,
        ) != ERROR_SUCCESS
        {
            return Err("Échec de QueryDisplayConfig pour restauration".to_string());
        }

        let all_paths = &paths[..p_cnt as usize];
        let mut restore = Vec::new();
        for s in saved {
            let found = all_paths
                .iter()
                .find(|p| {
                    p.targetInfo.adapterId.HighPart == s.adapter_high
                        && p.targetInfo.adapterId.LowPart == s.adapter_low
                        && p.sourceInfo.id == s.source_id
                        && p.targetInfo.id == s.target_id
                })
                .or_else(|| {
                    all_paths.iter().find(|p| {
                        p.targetInfo.adapterId.HighPart == s.adapter_high
                            && p.targetInfo.adapterId.LowPart == s.adapter_low
                            && p.targetInfo.id == s.target_id
                    })
                });
            if let Some(&mut_p) = found {
                let mut p = mut_p;
                p.flags |= PATH_ACTIVE_FLAG;
                p.sourceInfo.Anonymous.modeInfoIdx = MODE_IDX_INVALID;
                p.targetInfo.Anonymous.modeInfoIdx = MODE_IDX_INVALID;
                restore.push(p);
            }
        }

        if restore.is_empty() {
            return Err("Aucun écran bureau trouvé à restaurer".to_string());
        }

        let flags = SDC_APPLY | SDC_USE_SUPPLIED_DISPLAY_CONFIG | SDC_ALLOW_CHANGES | SDC_SAVE_TO_DATABASE;
        let rc = SetDisplayConfig(Some(&restore), None, flags);
        if rc == ERROR_SUCCESS.0 as i32 {
            Ok(format!("Topologie bureau restaurée ({} écran(s))", restore.len()))
        } else {
            Err(format!("Restauration SetDisplayConfig échouée (code {rc})"))
        }
    }
}

#[cfg(windows)]
fn resolve_target_display_device(wanted: &str) -> String {
    if !wanted.is_empty() && wanted != "primary" && wanted.starts_with(r"\\.\DISPLAY") {
        return wanted.to_string();
    }
    let snap = capture_current_desktop_snapshot();
    snap.displays
        .iter()
        .find(|d| d.is_primary)
        .or_else(|| snap.displays.first())
        .map(|d| d.device_name.clone())
        .unwrap_or_else(|| r"\\.\DISPLAY1".to_string())
}

#[cfg(windows)]
fn build_initial_mode_for_device(
    target_w: &[u16],
    parsed_res: Option<(u32, u32)>,
    hz: u32,
) -> windows::Win32::Graphics::Gdi::DEVMODEW {
    use windows::core::PCWSTR;
    use windows::Win32::Graphics::Gdi::{
        EnumDisplaySettingsW, DEVMODEW, DM_BITSPERPEL, DM_DISPLAYFREQUENCY, DM_PELSHEIGHT,
        DM_PELSWIDTH, DM_POSITION, ENUM_CURRENT_SETTINGS, ENUM_DISPLAY_SETTINGS_MODE,
        ENUM_REGISTRY_SETTINGS,
    };

    let mut dm = DEVMODEW {
        dmSize: std::mem::size_of::<DEVMODEW>() as u16,
        ..Default::default()
    };

    unsafe {
        let got_existing =
            EnumDisplaySettingsW(PCWSTR(target_w.as_ptr()), ENUM_CURRENT_SETTINGS, &mut dm)
                .as_bool()
                || EnumDisplaySettingsW(PCWSTR(target_w.as_ptr()), ENUM_REGISTRY_SETTINGS, &mut dm)
                    .as_bool()
                || EnumDisplaySettingsW(
                    PCWSTR(target_w.as_ptr()),
                    ENUM_DISPLAY_SETTINGS_MODE(0),
                    &mut dm,
                )
                .as_bool();

        if !got_existing || dm.dmPelsWidth == 0 {
            dm.dmPelsWidth = 1920;
            dm.dmPelsHeight = 1080;
            dm.dmDisplayFrequency = 60;
            dm.dmBitsPerPel = 32;
        }
        if let Some((w, h)) = parsed_res {
            dm.dmPelsWidth = w;
            dm.dmPelsHeight = h;
        }
        if hz > 0 {
            dm.dmDisplayFrequency = hz;
        }
        if dm.dmBitsPerPel == 0 {
            dm.dmBitsPerPel = 32;
        }
        dm.dmFields =
            DM_POSITION | DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY | DM_BITSPERPEL;
    }
    dm
}

#[cfg(windows)]
fn ensure_display_attached(
    target_dev: &str,
    make_primary: bool,
    parsed_res: Option<(u32, u32)>,
    hz: u32,
) -> Option<String> {
    use windows::core::PCWSTR;
    use windows::Win32::Graphics::Gdi::{
        ChangeDisplaySettingsExW, CDS_NORESET, CDS_SET_PRIMARY, CDS_TYPE, CDS_UPDATEREGISTRY,
        DISP_CHANGE_SUCCESSFUL,
    };

    let current = capture_current_desktop_snapshot();
    let already_active = current
        .displays
        .iter()
        .any(|d| d.device_name.eq_ignore_ascii_case(target_dev));
    if already_active && !make_primary {
        return None;
    }

    let target_w: Vec<u16> = target_dev
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let mut tdm = build_initial_mode_for_device(&target_w, parsed_res, hz);

    unsafe {
        if make_primary {
            tdm.Anonymous1.Anonymous2.dmPosition.x = 0;
            tdm.Anonymous1.Anonymous2.dmPosition.y = 0;
            let _ = ChangeDisplaySettingsExW(
                PCWSTR(target_w.as_ptr()),
                Some(&tdm),
                None,
                CDS_UPDATEREGISTRY | CDS_NORESET | CDS_SET_PRIMARY,
                None,
            );
        } else {
            let right_edge = current
                .displays
                .iter()
                .map(|d| d.pos_x + d.width as i32)
                .max()
                .unwrap_or(0);
            tdm.Anonymous1.Anonymous2.dmPosition.x = right_edge;
            tdm.Anonymous1.Anonymous2.dmPosition.y = 0;
            let _ = ChangeDisplaySettingsExW(
                PCWSTR(target_w.as_ptr()),
                Some(&tdm),
                None,
                CDS_UPDATEREGISTRY | CDS_NORESET,
                None,
            );
        }

        let res = ChangeDisplaySettingsExW(PCWSTR::null(), None, None, CDS_TYPE(0), None);
        if res == DISP_CHANGE_SUCCESSFUL {
            return Some("Écran Télé activé".to_string());
        }
    }
    None
}

#[cfg(windows)]
fn switch_to_single_display(
    target_dev: &str,
    parsed_res: Option<(u32, u32)>,
    hz: u32,
) -> Option<String> {
    use windows::core::PCWSTR;
    use windows::Win32::Graphics::Gdi::{
        ChangeDisplaySettingsExW, CDS_NORESET, CDS_SET_PRIMARY, CDS_TYPE, CDS_UPDATEREGISTRY,
        DEVMODEW, DISP_CHANGE_SUCCESSFUL, DM_PELSHEIGHT, DM_PELSWIDTH, DM_POSITION,
    };

    let current = capture_current_desktop_snapshot();
    let target_already_only = current.displays.len() == 1
        && current.displays[0]
            .device_name
            .eq_ignore_ascii_case(target_dev);
    if target_already_only {
        return None;
    }

    unsafe {
        // Activate target display (even if currently disconnected/virtual) at (0, 0) as primary
        let target_w: Vec<u16> = target_dev
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let mut tdm = build_initial_mode_for_device(&target_w, parsed_res, hz);
        tdm.Anonymous1.Anonymous2.dmPosition.x = 0;
        tdm.Anonymous1.Anonymous2.dmPosition.y = 0;
        let _ = ChangeDisplaySettingsExW(
            PCWSTR(target_w.as_ptr()),
            Some(&tdm),
            None,
            CDS_UPDATEREGISTRY | CDS_NORESET | CDS_SET_PRIMARY,
            None,
        );

        // Detach other desktop monitors cleanly
        for d in &current.displays {
            if d.device_name.eq_ignore_ascii_case(target_dev) {
                continue;
            }
            let dev_w: Vec<u16> = d
                .device_name
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            let mut off_dm = DEVMODEW {
                dmSize: std::mem::size_of::<DEVMODEW>() as u16,
                ..Default::default()
            };
            off_dm.dmPelsWidth = 0;
            off_dm.dmPelsHeight = 0;
            off_dm.dmFields = DM_POSITION | DM_PELSWIDTH | DM_PELSHEIGHT;
            let _ = ChangeDisplaySettingsExW(
                PCWSTR(dev_w.as_ptr()),
                Some(&off_dm),
                None,
                CDS_UPDATEREGISTRY | CDS_NORESET,
                None,
            );
        }

        let res = ChangeDisplaySettingsExW(PCWSTR::null(), None, None, CDS_TYPE(0), None);
        if res == DISP_CHANGE_SUCCESSFUL {
            return Some("Télé activée et écrans du bureau coupés".to_string());
        }
    }
    None
}

#[cfg(windows)]
fn apply_display_mode(
    device_name: &str,
    res: Option<(u32, u32)>,
    hz: u32,
) -> Result<String, String> {
    use windows::core::PCWSTR;
    use windows::Win32::Graphics::Gdi::{
        ChangeDisplaySettingsExW, EnumDisplaySettingsW, CDS_TEST, CDS_UPDATEREGISTRY, DEVMODEW,
        DISP_CHANGE_SUCCESSFUL, DM_DISPLAYFREQUENCY, DM_PELSHEIGHT, DM_PELSWIDTH,
        ENUM_CURRENT_SETTINGS,
    };

    let dev_w: Vec<u16> = device_name
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let mut dm = DEVMODEW {
        dmSize: std::mem::size_of::<DEVMODEW>() as u16,
        ..Default::default()
    };

    unsafe {
        if !EnumDisplaySettingsW(PCWSTR(dev_w.as_ptr()), ENUM_CURRENT_SETTINGS, &mut dm).as_bool() {
            return Err("Impossible de lire le mode d’affichage actuel".to_string());
        }

        if let Some((w, h)) = res {
            dm.dmPelsWidth = w;
            dm.dmPelsHeight = h;
            dm.dmFields |= DM_PELSWIDTH | DM_PELSHEIGHT;
        }
        if hz > 0 {
            dm.dmDisplayFrequency = hz;
            dm.dmFields |= DM_DISPLAYFREQUENCY;
        }

        // Always validate with CDS_TEST before applying
        let test_res =
            ChangeDisplaySettingsExW(PCWSTR(dev_w.as_ptr()), Some(&dm), None, CDS_TEST, None);
        if test_res != DISP_CHANGE_SUCCESSFUL {
            return Err(format!(
                "Mode {}×{} @ {} Hz non pris en charge par cet écran",
                dm.dmPelsWidth, dm.dmPelsHeight, dm.dmDisplayFrequency
            ));
        }

        let apply_res = ChangeDisplaySettingsExW(
            PCWSTR(dev_w.as_ptr()),
            Some(&dm),
            None,
            CDS_UPDATEREGISTRY,
            None,
        );
        if apply_res != DISP_CHANGE_SUCCESSFUL {
            return Err("Windows a refusé le changement de résolution/Hz".to_string());
        }

        Ok(format!(
            "Affichage appliqué : {}×{} · {} Hz",
            dm.dmPelsWidth, dm.dmPelsHeight, dm.dmDisplayFrequency
        ))
    }
}

#[cfg(windows)]
fn restore_displays(
    saved: &[SavedDisplayMode],
    detach_extra_device: Option<&str>,
    notes: &mut Vec<String>,
) {
    use windows::core::PCWSTR;
    use windows::Win32::Graphics::Gdi::{
        ChangeDisplaySettingsExW, CDS_NORESET, CDS_SET_PRIMARY, CDS_TYPE, CDS_UPDATEREGISTRY,
        DEVMODEW, DISP_CHANGE_SUCCESSFUL, DM_DISPLAYFREQUENCY, DM_PELSHEIGHT, DM_PELSWIDTH,
        DM_POSITION,
    };

    unsafe {
        for d in saved {
            let dev_w: Vec<u16> = d
                .device_name
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            let mut dm = DEVMODEW {
                dmSize: std::mem::size_of::<DEVMODEW>() as u16,
                ..Default::default()
            };
            dm.dmPelsWidth = d.width;
            dm.dmPelsHeight = d.height;
            dm.dmDisplayFrequency = d.refresh_hz;
            dm.Anonymous1.Anonymous2.dmPosition.x = d.pos_x;
            dm.Anonymous1.Anonymous2.dmPosition.y = d.pos_y;
            dm.dmFields = DM_POSITION | DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY;

            let mut flags = CDS_UPDATEREGISTRY | CDS_NORESET;
            if d.is_primary {
                flags |= CDS_SET_PRIMARY;
            }
            let _ =
                ChangeDisplaySettingsExW(PCWSTR(dev_w.as_ptr()), Some(&dm), None, flags, None);
        }

        // Re-disconnect a virtual/TV display that was disconnected before entering TV mode
        if let Some(extra) = detach_extra_device {
            let extra_w: Vec<u16> = extra.encode_utf16().chain(std::iter::once(0)).collect();
            let mut off_dm = DEVMODEW {
                dmSize: std::mem::size_of::<DEVMODEW>() as u16,
                ..Default::default()
            };
            off_dm.dmPelsWidth = 0;
            off_dm.dmPelsHeight = 0;
            off_dm.dmFields = DM_POSITION | DM_PELSWIDTH | DM_PELSHEIGHT;
            let _ = ChangeDisplaySettingsExW(
                PCWSTR(extra_w.as_ptr()),
                Some(&off_dm),
                None,
                CDS_UPDATEREGISTRY | CDS_NORESET,
                None,
            );
        }

        let res = ChangeDisplaySettingsExW(PCWSTR::null(), None, None, CDS_TYPE(0), None);
        if res == DISP_CHANGE_SUCCESSFUL {
            notes.push(format!("{} écran(s) de bureau restaurés", saved.len()));
        }
    }
}

#[cfg(windows)]
fn find_display_config_target(device_name: &str) -> Option<(windows::Win32::Foundation::LUID, u32)> {
    use windows::Win32::Devices::Display::{
        DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes, QueryDisplayConfig,
        DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_HEADER,
        DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_SOURCE_DEVICE_NAME,
        QDC_ONLY_ACTIVE_PATHS,
    };
    use windows::Win32::Foundation::ERROR_SUCCESS;

    unsafe {
        let mut path_count = 0u32;
        let mut mode_count = 0u32;
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut path_count, &mut mode_count)
            != ERROR_SUCCESS
        {
            return None;
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); path_count as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); mode_count as usize];
        if QueryDisplayConfig(
            QDC_ONLY_ACTIVE_PATHS,
            &mut path_count,
            paths.as_mut_ptr(),
            &mut mode_count,
            modes.as_mut_ptr(),
            None,
        ) != ERROR_SUCCESS
        {
            return None;
        }

        for path in &paths[..path_count as usize] {
            let mut src_name = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
                header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                    size: std::mem::size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
                    adapterId: path.sourceInfo.adapterId,
                    id: path.sourceInfo.id,
                },
                ..Default::default()
            };
            if DisplayConfigGetDeviceInfo(&mut src_name.header) == 0 {
                let end = src_name
                    .viewGdiDeviceName
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(src_name.viewGdiDeviceName.len());
                let gdi_name = String::from_utf16_lossy(&src_name.viewGdiDeviceName[..end]);
                if gdi_name.eq_ignore_ascii_case(device_name) {
                    return Some((path.targetInfo.adapterId, path.targetInfo.id));
                }
            }
        }
    }
    None
}

#[cfg(windows)]
fn query_display_hdr(device_name: &str) -> Option<bool> {
    use windows::Win32::Devices::Display::{
        DisplayConfigGetDeviceInfo, DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO,
        DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO,
    };

    let (adapter_id, target_id) = find_display_config_target(device_name)?;
    unsafe {
        let mut info = DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO {
            header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                r#type: DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO,
                size: std::mem::size_of::<DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO>() as u32,
                adapterId: adapter_id,
                id: target_id,
            },
            ..Default::default()
        };
        if DisplayConfigGetDeviceInfo(&mut info.header) != 0 {
            return None;
        }
        let bits = info.Anonymous.value;
        let supported = (bits & 0x1) != 0;
        let enabled = (bits & 0x2) != 0;
        if supported {
            Some(enabled)
        } else {
            None
        }
    }
}

#[cfg(windows)]
fn set_display_hdr(device_name: &str, enable: bool) -> Result<String, String> {
    use windows::Win32::Devices::Display::{
        DisplayConfigSetDeviceInfo, DISPLAYCONFIG_DEVICE_INFO_HEADER,
        DISPLAYCONFIG_DEVICE_INFO_SET_ADVANCED_COLOR_STATE,
        DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE,
    };

    let Some((adapter_id, target_id)) = find_display_config_target(device_name) else {
        return Err("Cible HDR introuvable pour cet écran".to_string());
    };
    if query_display_hdr(device_name).is_none() {
        return Err("HDR non pris en charge par cet écran".to_string());
    }

    unsafe {
        let mut req = DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE {
            header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                r#type: DISPLAYCONFIG_DEVICE_INFO_SET_ADVANCED_COLOR_STATE,
                size: std::mem::size_of::<DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE>() as u32,
                adapterId: adapter_id,
                id: target_id,
            },
            ..Default::default()
        };
        req.Anonymous.value = if enable { 1 } else { 0 };

        let status = DisplayConfigSetDeviceInfo(&req.header);
        if status == 0 {
            Ok(if enable {
                "HDR Windows activé".to_string()
            } else {
                "HDR Windows désactivé (SDR)".to_string()
            })
        } else {
            Err("Impossible de modifier le HDR sur cet écran".to_string())
        }
    }
}

#[cfg(windows)]
fn get_default_audio_endpoint_id() -> Option<String> {
    use windows::Win32::Media::Audio::{eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
    };

    unsafe {
        let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        let uninit = hr.is_ok();
        let res = CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
            .ok()
            .and_then(|e| e.GetDefaultAudioEndpoint(eRender, eConsole).ok())
            .and_then(|d| d.GetId().ok())
            .and_then(|pw| pw.to_string().ok());
        if uninit {
            CoUninitialize();
        }
        res
    }
}

#[cfg(windows)]
fn set_default_audio_endpoint_with_retry(device_id: &str, max_attempts: u32) -> Result<(), String> {
    let mut last_err = String::new();
    for attempt in 0..max_attempts {
        match set_default_audio_endpoint(device_id) {
            Ok(()) => return Ok(()),
            Err(e) => {
                last_err = e;
                if attempt + 1 < max_attempts {
                    thread::sleep(Duration::from_millis(400));
                }
            }
        }
    }
    Err(last_err)
}

#[cfg(windows)]
fn set_default_audio_endpoint(device_id: &str) -> Result<(), String> {
    use std::ffi::c_void;
    use windows::core::{GUID, HRESULT, PCWSTR};
    use windows::Win32::Media::Audio::{eCommunications, eConsole, eMultimedia, ERole};
    use windows::Win32::System::Com::{
        CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
    };

    // Undocumented but standard Windows IPolicyConfig COM interface used by EarTrumpet & SoundSwitch
    const CLSID_POLICY_CONFIG: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
    const IID_POLICY_CONFIG: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);

    #[repr(C)]
    struct IPolicyConfigVtbl {
        // IUnknown (0..2)
        query_interface: *const c_void,
        add_ref: *const c_void,
        release: unsafe extern "system" fn(*mut c_void) -> u32,
        // IPolicyConfig (3..12)
        _pad: [*const c_void; 10],
        // Slot 13: SetDefaultEndpoint(PCWSTR wszDeviceId, ERole eRole) -> HRESULT
        set_default_endpoint: unsafe extern "system" fn(*mut c_void, PCWSTR, ERole) -> HRESULT,
    }

    #[repr(C)]
    struct IPolicyConfigRaw {
        vtbl: *const IPolicyConfigVtbl,
    }

    let id_w: Vec<u16> = device_id
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();

    unsafe {
        let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        let uninit = hr.is_ok();

        let mut raw_ptr: *mut c_void = std::ptr::null_mut();
        let create_hr = windows::Win32::System::Com::CoCreateInstance::<_, windows::core::IUnknown>(
            &CLSID_POLICY_CONFIG,
            None,
            CLSCTX_ALL,
        );

        let result = match create_hr {
            Ok(unk) => {
                use windows::core::Interface;
                let qhr = (unk.vtable().QueryInterface)(
                    unk.as_raw(),
                    &IID_POLICY_CONFIG,
                    &mut raw_ptr,
                );
                if qhr.is_ok() && !raw_ptr.is_null() {
                    let iface = raw_ptr as *mut IPolicyConfigRaw;
                    let set_fn = (*(*iface).vtbl).set_default_endpoint;
                    let r1 = set_fn(raw_ptr, PCWSTR(id_w.as_ptr()), eConsole);
                    let _ = set_fn(raw_ptr, PCWSTR(id_w.as_ptr()), eMultimedia);
                    let _ = set_fn(raw_ptr, PCWSTR(id_w.as_ptr()), eCommunications);
                    ((*(*iface).vtbl).release)(raw_ptr);
                    if r1.is_ok() {
                        Ok(())
                    } else {
                        Err("Échec de la bascule audio Windows".to_string())
                    }
                } else {
                    Err("Interface audio Windows indisponible".to_string())
                }
            }
            Err(_) => Err("Service audio Windows inaccessible".to_string()),
        };

        if uninit {
            CoUninitialize();
        }
        result
    }
}

/// Normalizes a Windows path for case-insensitive boundary comparisons.
pub fn normalize_windows_path(path: &str) -> String {
    let trimmed = path.trim().replace('/', "\\");
    let stripped = trimmed.strip_prefix(r"\\?\").unwrap_or(&trimmed);
    let mut normalized = stripped.to_ascii_lowercase();
    while normalized.len() > 3 && normalized.ends_with('\\') {
        normalized.pop();
    }
    normalized
}

/// Checks whether `process_path` resides strictly inside `folder_path` with a path separator boundary.
/// Prevents `"C:\Games\Foo"` from matching `"C:\Games\Foo2\game.exe"`.
pub fn process_path_matches_folder(process_path: &str, folder_path: &str) -> bool {
    let proc_norm = normalize_windows_path(process_path);
    let folder_norm = normalize_windows_path(folder_path);
    if proc_norm.is_empty() || folder_norm.is_empty() {
        return false;
    }
    if !proc_norm.starts_with(&folder_norm) {
        return false;
    }
    if folder_norm.ends_with('\\') {
        return proc_norm.len() > folder_norm.len();
    }
    proc_norm.as_bytes().get(folder_norm.len()) == Some(&b'\\')
}

/// Matches a running process executable path against a `WatchTarget`.
pub fn process_path_matches_target(process_path: &str, target: &WatchTarget) -> bool {
    match target {
        WatchTarget::Folder(dir) => process_path_matches_folder(process_path, dir),
        WatchTarget::ExactExe(exe) => {
            let proc_norm = normalize_windows_path(process_path);
            let exe_norm = normalize_windows_path(exe);
            !proc_norm.is_empty() && proc_norm == exe_norm
        }
    }
}

#[cfg(windows)]
fn find_pids_for_target(target: &WatchTarget) -> Vec<u32> {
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

    let empty = match target {
        WatchTarget::Folder(s) | WatchTarget::ExactExe(s) => s.trim().is_empty(),
    };
    if empty {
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
                            let proc_path = String::from_utf16_lossy(&buf[..len as usize]);
                            if process_path_matches_target(&proc_path, target) {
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
fn find_pids_for_target(_target: &WatchTarget) -> Vec<u32> {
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

    #[test]
    fn path_boundary_matching_avoids_prefix_collisions() {
        assert!(process_path_matches_folder(
            r"C:\Games\Foo\game.exe",
            r"C:\Games\Foo"
        ));
        assert!(process_path_matches_folder(
            r"c:\games\foo\Binaries\Win64\game.exe",
            r"C:\Games\Foo\"
        ));
        assert!(process_path_matches_folder(
            r"\\?\C:\Games\Foo\game.exe",
            r"C:/Games/Foo"
        ));
        assert!(!process_path_matches_folder(
            r"C:\Games\Foo2\game.exe",
            r"C:\Games\Foo"
        ));
        assert!(!process_path_matches_folder(
            r"C:\Games\Foo.exe",
            r"C:\Games\Foo"
        ));
        assert!(!process_path_matches_folder(r"C:\Games\Foo", r"C:\Games\Foo"));
        assert!(!process_path_matches_folder(r"C:\Games\Foo\game.exe", ""));
    }

    #[test]
    fn exact_exe_target_matches_only_that_executable() {
        let target = WatchTarget::ExactExe(r"C:\Users\Alice\Desktop\Celeste.exe".to_string());
        assert!(process_path_matches_target(
            r"c:\users\alice\desktop\celeste.exe",
            &target
        ));
        assert!(process_path_matches_target(
            r"\\?\C:/Users/Alice/Desktop/Celeste.exe",
            &target
        ));
        assert!(!process_path_matches_target(
            r"C:\Users\Alice\Desktop\Other.exe",
            &target
        ));
    }

    #[test]
    fn watchdog_generations_cancel_prior_launch_and_distinguish_waiting_from_running() {
        let wd = WatchdogState::new();
        assert_eq!(wd.phase(), WatchdogPhase::Idle);
        assert!(!wd.is_game_running());

        let gen_a = wd.begin_waiting();
        assert_eq!(wd.phase(), WatchdogPhase::Waiting);
        assert!(!wd.is_game_running());
        assert!(wd.is_current(gen_a));

        // Launching game B cancels watcher A
        let gen_b = wd.begin_waiting();
        assert_ne!(gen_a, gen_b);
        assert!(!wd.is_current(gen_a));
        assert!(wd.is_current(gen_b));
        assert!(!wd.mark_running(gen_a));
        assert!(!wd.finish(gen_a));
        assert_eq!(wd.phase(), WatchdogPhase::Waiting);

        // Game B enters running phase -> controller wake should now see game running
        assert!(wd.mark_running(gen_b));
        assert_eq!(wd.phase(), WatchdogPhase::Running);
        assert!(wd.is_game_running());

        // Manual cancel clears running state and invalidates gen_b
        wd.cancel();
        assert_eq!(wd.phase(), WatchdogPhase::Idle);
        assert!(!wd.is_game_running());
        assert!(!wd.is_current(gen_b));
        assert!(!wd.finish(gen_b));
    }
}
