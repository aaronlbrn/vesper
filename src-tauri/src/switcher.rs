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
use tauri::AppHandle;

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
    pub stream_mode_active: bool,
    pub pending_crash_recovery: bool,
    pub active_game_title: Option<String>,
    pub last_actions: Vec<String>,
}

/// What a change of screen did, in order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Notes(Vec<(bool, String)>);

impl Notes {
    /// As planned: a console does not tell it, only the journal keeps it.
    pub fn usual(&mut self, text: impl Into<String>) {
        self.0.push((false, text.into()));
    }

    /// The user must know.
    pub fn tell(&mut self, text: impl Into<String>) {
        self.0.push((true, text.into()));
    }

    /// Before these ones.
    pub fn after(mut self, first: Notes) -> Notes {
        self.0.splice(0..0, first.0);
        self
    }

    pub fn told(&self) -> Vec<String> {
        self.0.iter().filter(|(told, _)| *told).map(|(_, text)| text.clone()).collect()
    }
}

impl std::fmt::Display for Notes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let all: Vec<&str> = self.0.iter().map(|(_, text)| text.as_str()).collect();
        f.write_str(&all.join(" ; "))
    }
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

/// Desk that could not be put back entirely: one of its screens was turned off meanwhile. Windows still
/// remembers the TV alone for all these screens together, and would light it once they are all back.
fn incomplete_desk_file_path() -> PathBuf {
    data_dir().join("incomplete_desktop.json")
}

fn read_snapshot(path: PathBuf) -> Option<DesktopSnapshot> {
    serde_json::from_str(&fs::read_to_string(path).ok()?).ok()
}

pub fn load_snapshot() -> Option<DesktopSnapshot> {
    read_snapshot(snapshot_file_path())
}

fn save_snapshot(snap: &DesktopSnapshot) -> Result<(), String> {
    let json =
        serde_json::to_string_pretty(snap).map_err(|e| crate::lang::technical(format!("Erreur sérialisation : {e}")))?;
    for path in [last_desktop_file_path(), snapshot_file_path()] {
        write_atomic(&path, &json)
            .map_err(|e| tr!("Impossible de sauvegarder la disposition du bureau : {e}", e))?;
    }
    Ok(())
}

pub fn has_pending_recovery_snapshot() -> bool {
    load_snapshot().map(|s| s.active).unwrap_or(false)
}

fn capture_desktop(mode: &str, exclude_display: Option<&str>) -> Result<DesktopSnapshot, String> {
    let active: Vec<Monitor> = displays::list_monitors()?
        .into_iter()
        .filter(|m| m.is_active())
        .collect();
    let kept: Vec<&Monitor> = if let Some(excluded) = exclude_display.filter(|s| !s.trim().is_empty()) {
        let filtered: Vec<&Monitor> = active
            .iter()
            .filter(|m| !m.device_path.eq_ignore_ascii_case(excluded))
            .collect();
        if filtered.is_empty() {
            active.iter().collect()
        } else {
            filtered
        }
    } else {
        active.iter().collect()
    };
    let monitors = kept
        .into_iter()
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
        layout: displays::capture_layout_excluding(exclude_display)?,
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
        tr!(
            "Télé non détectée ({name}) : allumez-la, vérifiez le câble ou choisissez-la à nouveau dans Réglages, Télé",
            name = name.unwrap_or(crate::lang::text(fr!("écran inconnu")))
        )
    })
}

/// Top-left corner of the TV on the Windows desktop, to place the Vesper window on it.
pub fn tv_position(global: &GlobalTvProfile) -> Option<(i32, i32)> {
    let tv = resolve_target(&global.target_display, None).ok()?;
    tv.is_active().then_some((tv.x, tv.y))
}

/// Refresh rate of the TV at this moment.
fn tv_hz(global: &GlobalTvProfile) -> Option<u32> {
    let tv = resolve_target(&global.target_display, None).ok()?;
    displays::current_hz(&tv)
}

/// Without a wish of its own, a game in exclusive fullscreen gets from Windows the lowest rate of the TV
/// (24 Hz in 4K), and runs at that many images per second with V-Sync.
fn rate_was_lowered(expected: Option<u32>, now: Option<u32>) -> Option<u32> {
    now.filter(|hz| expected.is_some_and(|wanted| wanted >= 48 && *hz > 0 && hz * 2 <= wanted))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TvSight {
    On,
    /// Connected, but Windows shows nothing on it
    Dark,
    Gone,
}

/// Anything else than `On` only when Windows positively reports it.
pub fn tv_sight(global: &GlobalTvProfile) -> TvSight {
    if displays::list_monitors().is_err() {
        return TvSight::On;
    }
    match resolve_target(&global.target_display, None) {
        Ok(tv) if tv.is_active() => TvSight::On,
        Ok(_) => TvSight::Dark,
        Err(_) => TvSight::Gone,
    }
}

/// Changes the sound alone, e.g. while a game is running. What it did is for the journal.
pub fn apply_tv_audio(global: &GlobalTvProfile) -> Option<String> {
    let _guard = lock_switch();
    if global.audio_device_id == "keep" {
        // The sound chosen before for the TV must not stay
        audio::restore(&load_snapshot()?.audio).ok()?;
        return Some("Son : sortie du Bureau".to_string());
    }
    let tv = resolve_target(&global.target_display, None).ok()?;
    wanted_audio(&global.audio_device_id, &tv.name).map(audio::switch_to_tv)
}

fn wanted_audio(device_id: &str, tv_name: &str) -> Option<Wanted> {
    match device_id {
        "" | "keep" => None,
        audio::TV_AUTO => Some(Wanted::MonitorNamed(tv_name.to_string())),
        id => Some(Wanted::Id(id.to_string())),
    }
}

/// Saves the desk (if not already saved) and applies the TV display, scaling, HDR and audio settings.
/// When the TV cannot be lit, the desk is put back and an error is returned.
pub fn enter_tv_mode(
    global: &GlobalTvProfile,
    game_ov: Option<&GameTvOverride>,
) -> Result<Notes, String> {
    let _guard = lock_switch();
    let mut notes = Notes::default();
    let eff = EffectiveTvSettings::from_profile(global, game_ov);

    // Checked first: nothing must change if the TV is not there.
    resolve_target(&eff.target_display, eff.target_display_name.as_deref())?;

    let in_session = TV_SESSION.load(Ordering::SeqCst);
    let pending = load_snapshot().filter(|s| s.active);
    let desk_is_back = pending.as_ref().is_some_and(|s| {
        displays::list_monitors().is_ok_and(|m| s.layout.same_screens_active(&m))
    });
    if must_capture(pending.as_ref(), in_session, desk_is_back) {
        let snap = capture_desktop(&eff.multi_monitor_mode, global.excluded_desktop_display())?;
        save_snapshot(&snap)?;
        notes.usual(format!("Bureau sauvegardé ({} écran(s))", snap.layout.paths.len()));
    }

    if let Err(err) = apply_tv_settings(&eff, &mut notes) {
        if in_session {
            return Err(err);
        }
        return Err(match restore_locked() {
            Ok(_) => tr!("{err}. Le bureau a été conservé.", err),
            Err(e) => format!("{err}. {e}"),
        });
    }
    if !global.is_stream() {
        // Not for a virtual screen: after a power cut, the sign-in page would be nowhere to be seen
        let safe = crate::autostart::give_desk_back_at_next_start(true);
        let remembered = safe.and_then(|_| {
            displays::remember_layout()?;
            let tv = resolve_target(&eff.target_display, eff.target_display_name.as_deref())?;
            displays::remember_mode(&tv)
        });
        if let Err(err) = remembered {
            crate::logs::error(format!("Disposition de la télé non enregistrée : {err}"));
        }
    }
    TV_SESSION.store(true, Ordering::SeqCst);
    crate::quiet_windows::follow(global.wants_quiet_windows());
    *LAST_OVERRIDE.lock().unwrap_or_else(|e| e.into_inner()) = game_ov.cloned();
    Ok(notes)
}

/// Settings of the game in use on the TV, if it has its own
static LAST_OVERRIDE: std::sync::Mutex<Option<GameTvOverride>> = std::sync::Mutex::new(None);

/// Same screen settings as before Windows left the TV.
pub fn reenter_tv_mode(global: &GlobalTvProfile) -> Result<Notes, String> {
    let game_ov = LAST_OVERRIDE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    enter_tv_mode(global, game_ov.as_ref())
}

/// Only the topology is mandatory: an unsupported refresh rate or HDR must not prevent playing.
fn apply_tv_settings(eff: &EffectiveTvSettings, notes: &mut Notes) -> Result<(), String> {
    let name = eff.target_display_name.as_deref();
    let tv = resolve_target(&eff.target_display, name)?;
    if !tv.is_active() {
        audio::remember_outputs();
    }

    // 1. Topology
    let tv_only = eff.multi_monitor_mode == "tv_only";
    if displays::activate(tv.target, tv_only, parse_resolution_pair(&eff.resolution), eff.refresh_hz)? {
        notes.usual(if tv_only {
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
            .ok_or_else(|| tr!("La télé s’est éteinte pendant la bascule"))
    };

    // 2. Resolution and refresh rate
    let resolution = parse_resolution_pair(&eff.resolution);
    match displays::apply_mode(&refresh()?, resolution, eff.refresh_hz) {
        Ok((width, height, hz)) if eff.refresh_hz > 0 && hz != eff.refresh_hz => {
            let wanted = eff.refresh_hz;
            notes.tell(tr!("{width}×{height} à {hz} Hz ({wanted} Hz non disponible)", width, height, hz, wanted));
        }
        Ok((width, height, hz)) => notes.usual(format!("{width}×{height}, {hz} Hz")),
        Err(warn) => notes.tell(tr!("Affichage inchangé : {warn}", warn)),
    }

    // 3. Primary screen (games open on it), once the TV has its final size
    if eff.multi_monitor_mode == "tv_primary" {
        if let Err(warn) = displays::make_primary(tv.target) {
            notes.tell(tr!("Télé non définie comme écran principal : {warn}", warn));
        }
    }

    // 4. HDR
    if eff.hdr_mode == "on" || eff.hdr_mode == "off" {
        let want = eff.hdr_mode == "on";
        match displays::hdr_enabled(tv.target) {
            Some(current) if current != want => match displays::set_hdr(tv.target, want) {
                Ok(()) => notes.usual(if want { "HDR activé" } else { "HDR désactivé" }),
                Err(warn) => notes.tell(warn),
            },
            None if want => notes.tell(tr!("HDR non pris en charge par cet écran")),
            _ => {}
        }
    }

    // 5. Windows scaling
    if eff.dpi_scale > 0 {
        if let Some(source) = refresh()?.source {
            if let Err(warn) = displays::set_dpi_percent(source, eff.dpi_scale) {
                notes.tell(warn);
            }
        }
    }

    // 6. Sound
    if let Some(wanted) = wanted_audio(&eff.audio_device_id, &tv.name) {
        notes.usual(audio::switch_to_tv(wanted));
    }
    Ok(())
}

/// Puts the desk back exactly as it was. The snapshot is deleted only once the screens really are back;
/// on error it is kept, so that the user can try again.
pub fn restore_desktop_snapshot() -> Result<Notes, String> {
    let _guard = lock_switch();
    let notes = restore_locked()?;
    crate::quiet_windows::follow(false);
    Ok(notes)
}

fn restore_locked() -> Result<Notes, String> {
    let mut notes = Notes::default();
    let snap = match load_snapshot().filter(|s| s.active) {
        Some(s) => s,
        None => {
            // Nothing pending: only useful if a screen of the last known desk is off.
            let last = read_snapshot(last_desktop_file_path());
            let monitors = displays::list_monitors()?;
            match last {
                Some(s) if !s.layout.same_screens_active(&monitors) => s,
                _ => {
                    notes.usual("Le bureau est déjà en place");
                    return Ok(notes);
                }
            }
        }
    };

    for warning in snap.layout.restore()? {
        notes.tell(warning);
    }
    restore_screen_settings(&snap)?;
    if let Err(err) = note_incomplete_desk(&snap) {
        crate::logs::error(format!("Bureau incomplet non noté : {err}"));
    }

    if let Err(e) = audio::restore(&snap.audio) {
        notes.tell(tr!("Son du bureau non rétabli : {e}", e));
    }

    let _ = fs::remove_file(snapshot_file_path());
    let _ = crate::autostart::give_desk_back_at_next_start(false);
    TV_SESSION.store(false, Ordering::SeqCst);
    notes.usual("Bureau restauré");
    Ok(notes)
}

fn note_incomplete_desk(snap: &DesktopSnapshot) -> Result<(), String> {
    let path = incomplete_desk_file_path();
    let known = read_snapshot(path.clone());
    match incomplete_desk(known.as_ref(), snap, &displays::list_monitors()?) {
        Some(desk) => {
            let json = serde_json::to_string_pretty(desk).map_err(|e| e.to_string())?;
            write_atomic(&path, &json).map_err(|e| e.to_string())
        }
        None => {
            let _ = fs::remove_file(path);
            Ok(())
        }
    }
}

/// Desk still to be completed, once `put_back` has been applied on the connected screens.
fn incomplete_desk<'a>(
    known: Option<&'a DesktopSnapshot>,
    put_back: &'a DesktopSnapshot,
    monitors: &[Monitor],
) -> Option<&'a DesktopSnapshot> {
    let known = known.filter(|k| !put_back.layout.includes(&k.layout));
    known.or_else(|| (!put_back.layout.all_connected(monitors)).then_some(put_back))
}

/// All the screens of the incomplete desk are there again.
pub fn desk_can_be_completed(monitors: &[Monitor]) -> bool {
    read_snapshot(incomplete_desk_file_path()).is_some_and(|s| s.layout.all_connected(monitors))
}

pub fn complete_desk() -> Result<(), String> {
    let _guard = lock_switch();
    let Some(snap) = read_snapshot(incomplete_desk_file_path()) else {
        return Ok(());
    };
    // Tried once only: the user may want something else
    let _ = fs::remove_file(incomplete_desk_file_path());
    snap.layout.restore()?;
    restore_screen_settings(&snap)
}

/// A desk screen was turned off: the others stay as they were.
pub fn keep_tv_dark(desk: &displays::SavedLayout) -> Result<(), String> {
    let _guard = lock_switch();
    desk.restore_connected().map(|_| ())
}

fn restore_screen_settings(snap: &DesktopSnapshot) -> Result<(), String> {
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
        // The TV may have used the same output: its rate must not stay behind
        if let Err(err) = displays::remember_mode(m) {
            crate::logs::error(format!("{} : {err}", m.display_name()));
        }
    }
    Ok(())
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
    target: Option<WatchTarget>,
    /// The user asked to close the game: no doubt left once it is gone
    closing: bool,
    /// Another game starts once this one is closed: no going through the home screen
    replaced: bool,
    /// Rate the game brought the TV down to
    lowered_hz: Option<u32>,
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
        guard.target = None;
        guard.closing = false;
        guard.replaced = false;
        guard.lowered_hz = None;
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
        guard.target = None;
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
        guard.target = None;
        guard.phase = WatchdogPhase::Idle;
    }

    fn watch(&self, gen: u64, target: &WatchTarget) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if guard.generation == gen {
            guard.target = Some(target.clone());
        }
    }

    /// What identifies the running game, once it has been seen.
    pub fn running_target(&self) -> Option<WatchTarget> {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard
            .target
            .clone()
            .filter(|_| guard.phase == WatchdogPhase::Running)
    }

    /// Rate the running game brought the TV down to.
    pub fn lowered_hz(&self) -> Option<u32> {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard
            .lowered_hz
            .filter(|_| guard.phase == WatchdogPhase::Running)
    }

    fn set_lowered_hz(&self, hz: Option<u32>) {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).lowered_hz = hz;
    }

    /// Target being waited on or actively watched (both `Waiting` and `Running`).
    pub(crate) fn watched_target(&self) -> Option<WatchTarget> {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard
            .target
            .clone()
            .filter(|_| guard.phase != WatchdogPhase::Idle)
    }

    pub fn set_closing(&self, closing: bool) {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).closing = closing;
    }

    pub fn set_replaced(&self, replaced: bool) {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).replaced = replaced;
    }

    fn is_replaced(&self) -> bool {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).replaced
    }

    fn is_closing(&self) -> bool {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).closing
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
    /// One process Vesper started itself, when other copies of the same program must be left alone:
    /// the browser of a media app is often the one used every day.
    Process { pid: u32, exe: String },
    /// The Java started by this launcher: Minecraft has no program of its own in its folder.
    JavaOf(String),
}

const WATCHDOG_WAIT_TIMEOUT: Duration = Duration::from_secs(600);
const WATCHDOG_POLL_INTERVAL: Duration = Duration::from_secs(2);
/// Looking whether known processes are still there costs nothing: the home screen comes back sooner.
const WATCHDOG_EXIT_POLL: Duration = Duration::from_millis(400);
/// Games restart themselves, and launchers close a few seconds before the game appears.
const WATCHDOG_EXIT_GRACE: Duration = Duration::from_secs(7);

/// Lightweight anti-cheat-safe watchdog: watches only process exit (no memory access/injection).
pub fn spawn_game_watchdog(
    app: AppHandle,
    target: WatchTarget,
    game_title: String,
    global_profile: GlobalTvProfile,
    has_override: bool,
    watchdog_state: Arc<WatchdogState>,
) -> u64 {
    let gen = watchdog_state.begin_waiting();
    watchdog_state.watch(gen, &target);

    thread::spawn(move || {
        let expected_hz = tv_hz(&global_profile);
        let mut lowered_hz = None;
        let mut just_seen_hz = None;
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
            let found = find_game_pids(&target);
            if !found.is_empty() {
                tracked_pids = found;
                break;
            }
        }

        if tracked_pids.is_empty() {
            if !watchdog_state.finish(gen) {
                return;
            }
            // When something else than Vesper is on screen, it may well be the game, only not recognised:
            // its picture settings are left alone.
            if has_override && crate::gamepad::is_vesper_foreground() {
                let mut note = Notes::default();
                note.tell(tr!("{game_title} n’a pas démarré : réglages de la Télé rétablis", game_title));
                let _ = crate::return_to_tv_home_internal(&app, Some(note));
            } else {
                crate::forget_active_game(&app);
            }
            return;
        }

        if !watchdog_state.mark_running(gen) {
            return;
        }

        // Phase 2: wait until all tracked game processes exit (normal exit OR crash)
        let to_home = global_profile.after_game_close != "restore_desktop";
        let mut welcomed = false;
        let mut last_rate_check = Instant::now();
        loop {
            if !watchdog_state.is_current(gen) {
                return;
            }
            thread::sleep(WATCHDOG_EXIT_POLL);
            if !watchdog_state.is_current(gen) {
                return;
            }
            if last_rate_check.elapsed() >= WATCHDOG_POLL_INTERVAL {
                last_rate_check = Instant::now();
                let seen = rate_was_lowered(expected_hz, tv_hz(&global_profile));
                // Seen twice: the TV also slows down for a moment when Windows moves the screens around
                if seen.is_some() && seen == just_seen_hz {
                    lowered_hz = seen;
                    watchdog_state.set_lowered_hz(lowered_hz);
                }
                just_seen_hz = seen;
            }
            let still_running = tracked_pids.iter().any(|&pid| is_pid_alive(pid));
            if !still_running {
                let gone_since = Instant::now();
                tracked_pids = loop {
                    let more = find_game_pids(&target);
                    if !more.is_empty()
                        || watchdog_state.is_closing()
                        || gone_since.elapsed() >= WATCHDOG_EXIT_GRACE
                    {
                        break more;
                    }
                    if to_home && !welcomed {
                        welcomed = crate::welcome_back(&app);
                    }
                    thread::sleep(Duration::from_millis(700));
                    if !watchdog_state.is_current(gen) {
                        return;
                    }
                };
                if tracked_pids.is_empty() {
                    // The launch takes over, with the settings of the next game
                    if watchdog_state.is_replaced() {
                        return;
                    }
                    break;
                }
                // The game restarted itself behind the home screen
                if welcomed {
                    welcomed = false;
                    crate::launch::bring_back_when_ready(&app, game_title.clone(), target.clone());
                }
            }
        }

        if !watchdog_state.finish(gen) {
            return;
        }

        // Phase 3: route through AppState single source of truth
        let slowed = lowered_hz.map(|hz| {
            tr!("{game_title} a fait passer la Télé à {hz} Hz : vérifiez la fréquence dans ses réglages vidéo", game_title, hz)
        });
        if global_profile.after_game_close == "restore_desktop" {
            let restored = crate::restore_desktop_internal(&app, false);
            if let (Ok(_), Some(message)) = (restored, slowed) {
                crate::emit_tv_error(&app, &message);
            }
        } else {
            let mut note = Notes::default();
            match slowed {
                Some(message) => note.tell(message),
                None => note.usual(format!("{game_title} fermé — retour à l’accueil Télé")),
            }
            let already_home = welcomed && !has_override && note.told().is_empty();
            let _ = crate::return_to_tv_home_internal(&app, (!already_home).then_some(note));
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
        // A path alone does not tell which copy it is
        WatchTarget::Process { .. } => false,
        WatchTarget::JavaOf(_) => is_java(process_path),
    }
}

fn is_java(process_path: &str) -> bool {
    matches!(crate::launch::stem(process_path).as_str(), "java" | "javaw")
}

/// Java processes started by this launcher, among `(pid, parent, path)`. Some Java only start another one.
fn java_started_by(processes: &[(u32, u32, String)], launcher: &str) -> Vec<u32> {
    let launcher = normalize_windows_path(launcher);
    let mut parents: Vec<u32> = processes
        .iter()
        .filter(|(_, _, path)| normalize_windows_path(path) == launcher)
        .map(|(pid, ..)| *pid)
        .collect();
    let mut found = Vec::new();
    while !parents.is_empty() {
        parents = processes
            .iter()
            .filter(|(pid, parent, path)| {
                parents.contains(parent) && !found.contains(pid) && is_java(path)
            })
            .map(|(pid, ..)| *pid)
            .collect();
        found.extend(&parents);
    }
    found
}

/// Crash reporters, updaters and the like sit in the game folder too, and may outlive the game.
/// Interpreters are kept: some games are nothing else.
pub(crate) fn is_companion_process(process_path: &str) -> bool {
    let file = process_path.rsplit('\\').next().unwrap_or(process_path);
    let stem = file.to_ascii_lowercase();
    let stem = stem.strip_suffix(".exe").unwrap_or(&stem);
    !matches!(stem, "java" | "javaw" | "python" | "pythonw" | "node" | "dotnet")
        && crate::stores::manual::is_obvious_non_game_exe(file)
}

/// Processes of the game, which may be several.
pub(crate) fn find_game_pids(target: &WatchTarget) -> Vec<u32> {
    let path = match target {
        WatchTarget::Folder(path) | WatchTarget::ExactExe(path) => path,
        WatchTarget::Process { pid, exe } => {
            let same = is_pid_alive(*pid)
                && crate::running_game::process_path(*pid)
                    .is_some_and(|path| normalize_windows_path(&path) == normalize_windows_path(exe));
            return if same { vec![*pid] } else { Vec::new() };
        }
        WatchTarget::JavaOf(launcher) => {
            let mut processes = Vec::new();
            each_process(|pid, parent, path| processes.push((pid, parent, path.to_string())));
            return java_started_by(&processes, launcher);
        }
    };
    if path.trim().is_empty() {
        return Vec::new();
    }
    pids_where(|path| {
        let companion = matches!(target, WatchTarget::Folder(_)) && is_companion_process(path);
        !companion && process_path_matches_target(path, target)
    })
}

/// Processes whose executable path is accepted, Vesper excepted.
pub(crate) fn pids_where(accept: impl Fn(&str) -> bool) -> Vec<u32> {
    let mut pids = Vec::new();
    each_process(|pid, _, path| {
        if accept(path) {
            pids.push(pid);
        }
    });
    pids
}

/// The process started by `parent`, even when `parent` has left since.
pub(crate) fn child_of(parent: u32) -> Option<u32> {
    let mut found = None;
    each_process(|pid, from, _| {
        if from == parent {
            found = found.or(Some(pid));
        }
    });
    found
}

/// Gives the number, the parent and the path of each process, Vesper excepted.
#[cfg(windows)]
fn each_process(mut look: impl FnMut(u32, u32, &str)) {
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

    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return;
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
                            look(pid, entry.th32ParentProcessID, &proc_path);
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
}

#[cfg(not(windows))]
fn each_process(_look: impl FnMut(u32, u32, &str)) {}

#[cfg(windows)]
pub(crate) fn is_pid_alive(pid: u32) -> bool {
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
pub(crate) fn is_pid_alive(_pid: u32) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_did_not_go_as_planned_is_told() {
        let mut notes = Notes::default();
        notes.usual("TV on");
        notes.tell("no HDR");
        let mut before = Notes::default();
        before.usual("game closed");
        let notes = notes.after(before);
        assert_eq!(notes.told(), ["no HDR"]);
        assert_eq!(notes.to_string(), "game closed ; TV on ; no HDR", "the journal keeps everything");
    }

    /// The browser of a media app is often the one used every day: only the window Vesper opened counts.
    #[cfg(windows)]
    #[test]
    fn a_process_target_leaves_other_copies_of_the_program_alone() {
        let start = || {
            std::process::Command::new("ping")
                .args(["-n", "30", "127.0.0.1"])
                .stdout(std::process::Stdio::null())
                .spawn()
                .unwrap()
        };
        let (mut ours, mut other) = (start(), start());
        let exe = crate::running_game::process_path(ours.id()).unwrap();
        let target = |exe: &str| WatchTarget::Process {
            pid: ours.id(),
            exe: exe.to_string(),
        };
        let found = find_game_pids(&target(&exe));
        // The number may be given to another program once ours is gone
        let reused = find_game_pids(&target(r"C:\Other\app.exe"));
        let ours_target = target(&exe);
        let _ = ours.kill();
        let _ = ours.wait();
        let gone = find_game_pids(&ours_target);
        let other_alive = other.try_wait().unwrap().is_none();
        let _ = other.kill();
        let _ = other.wait();

        assert_eq!(found, vec![ours.id()]);
        assert!(reused.is_empty());
        assert!(gone.is_empty());
        assert!(other_alive);
    }

    /// Java sits outside the folder of the instance, and each instance may have its own.
    #[test]
    fn minecraft_is_the_java_started_by_its_launcher() {
        let prism = r"C:\Users\Alice\AppData\Local\Programs\PrismLauncher\prismlauncher.exe";
        let java = r"C:\Users\Alice\AppData\Roaming\PrismLauncher\java\java-runtime-epsilon\bin\javaw.exe";
        let process = |pid, parent, path: &str| (pid, parent, path.to_string());
        let mut all = vec![
            // Oracle's java.exe only starts the real one; the order is not the one of the starts
            process(31, 30, r"C:\Program Files\Java\jdk-25\bin\java.exe"),
            process(10, 4, &prism.to_uppercase()),
            process(20, 10, java),
            process(21, 10, r"C:\Windows\System32\conhost.exe"),
            process(30, 10, r"C:\Program Files\Common Files\Oracle\Java\javapath\java.exe"),
            process(40, 5, java),
        ];
        assert_eq!(java_started_by(&all, prism), vec![20, 30, 31]);
        all.retain(|(pid, ..)| *pid != 10);
        assert!(java_started_by(&all, prism).is_empty());

        let target = WatchTarget::JavaOf(prism.to_string());
        assert!(process_path_matches_target(java, &target));
        assert!(!process_path_matches_target(prism, &target));
    }

    #[cfg(windows)]
    #[test]
    fn processes_come_with_the_one_that_started_them() {
        let mut child = std::process::Command::new("ping")
            .args(["-n", "30", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let mut parent = 0;
        each_process(|pid, started_by, _| {
            if pid == child.id() {
                parent = started_by;
            }
        });
        let _ = child.kill();
        let _ = child.wait();
        assert_eq!(parent, std::process::id());
    }

    #[test]
    fn a_desk_screen_turned_off_during_a_game_is_put_back_later() {
        use crate::displays::test_screens::{layout_of, monitor};
        let (desk1, desk2) = (r"\\?\DISPLAY#MON1#a&UID260#{x}", r"\\?\DISPLAY#MON2#a&UID264#{x}");
        let snap = |on: &[&str]| DesktopSnapshot {
            active: true,
            captured_at_unix: on.len() as u64,
            mode: "tv_only".to_string(),
            layout: layout_of(on),
            monitors: Vec::new(),
            audio: Default::default(),
        };
        let (full, small) = (snap(&[desk1, desk2]), snap(&[desk2]));
        let without_desk1 = [monitor(desk2, (0, 1, 1))];
        let all = [monitor(desk1, (0, 1, 0)), monitor(desk2, (0, 1, 1))];
        let left = |known, done, now: &[Monitor]| incomplete_desk(known, done, now).map(|s| s.captured_at_unix);
        assert_eq!(left(None, &full, &all), None);
        assert_eq!(left(None, &full, &without_desk1), Some(2));
        assert_eq!(left(Some(&full), &small, &without_desk1), Some(2), "played again with the screen off");
        assert_eq!(left(Some(&full), &full, &all), None);
    }

    #[test]
    fn notices_a_game_that_slows_the_tv_down() {
        assert_eq!(rate_was_lowered(Some(120), Some(24)), Some(24));
        assert_eq!(rate_was_lowered(Some(120), Some(60)), Some(60));
        assert_eq!(rate_was_lowered(Some(120), Some(119)), None);
        assert_eq!(rate_was_lowered(Some(60), Some(50)), None);
        assert_eq!(rate_was_lowered(Some(120), None), None);
        assert_eq!(rate_was_lowered(None, Some(24)), None);
    }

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
    fn helpers_left_behind_are_not_the_game() {
        assert!(is_companion_process(r"C:\Games\Foo\UnityCrashHandler64.exe"));
        assert!(is_companion_process(r"C:\Games\Foo\Engine\CrashReportClient.exe"));
        assert!(!is_companion_process(r"C:\Games\Foo\Foo-Win64-Shipping.exe"));
        assert!(!is_companion_process(r"C:\Games\Minecraft\runtime\bin\javaw.exe"));
    }

    #[test]
    fn the_target_is_known_only_while_the_game_runs() {
        let wd = WatchdogState::new();
        let target = WatchTarget::Folder(r"C:\Games\Foo".to_string());
        let gen = wd.begin_waiting();
        wd.watch(gen, &target);
        assert_eq!(wd.running_target(), None);
        wd.mark_running(gen);
        assert_eq!(wd.running_target(), Some(target));
        wd.finish(gen);
        assert_eq!(wd.running_target(), None);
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
