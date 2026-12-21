//! Gamepad-as-mouse pointer mode for store windows (Epic, Steam, etc.).
//!
//! Disabled at startup and activated only manually. Automatically turns off as soon as Vesper
//! returns to the foreground or a watched game takes the foreground. For anti-cheat safety,
//! no `SendInput` is ever emitted while inactive or while a game is in the foreground.

use crate::gamepad::PadButtons;
use crate::switcher::{process_path_matches_target, WatchTarget, WatchdogPhase};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

const LOOP_INTERVAL: Duration = Duration::from_millis(8);
const POINTER_DEADZONE: f32 = 0.14;
const POINTER_EXPONENT: f32 = 2.2;
/// Full-tilt cursor speed as a fraction of the current monitor's height per second.
const POINTER_HEIGHTS_PER_SEC: f32 = 0.95;

const SCROLL_DEADZONE: f32 = 0.18;
const SCROLL_EXPONENT: f32 = 1.8;
const WHEEL_DELTA_STEP: i32 = 120;
const SCROLL_NOTCHES_PER_SEC: f32 = 14.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum PointerProfile {
    /// Store / launcher / desktop pointer mode (Square = right click, Circle = Escape).
    Standard = 0,
    /// Temporary pointer mode while Vesper owns a native Windows file/folder dialog.
    Dialog = 1,
    /// Living-room web media remote (Netflix, Twitch, Crunchyroll, web Plex/Jellyfin):
    /// Cross = click, Circle = browser back, Square = Space (play/pause), Triangle = F (fullscreen).
    MediaRemote = 2,
}

impl PointerProfile {
    fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Dialog,
            2 => Self::MediaRemote,
            _ => Self::Standard,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct PointerEventPayload {
    pub active: bool,
    pub profile: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ForegroundKind {
    Vesper,
    Game,
    Other,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PointerDecision {
    /// Emit `SendInput` for controller movement, scroll and buttons.
    Allow,
    /// Stay active without emitting any `SendInput` (e.g. waiting for Vesper to yield focus).
    Pause,
    /// Stop pointer mode; `release_inputs` is always `false` when a game is in the foreground.
    Deactivate { release_inputs: bool },
}

/// Classifies the current foreground window for anti-cheat and auto-deactivation rules.
pub(crate) fn classify_foreground(
    fg_hwnd: isize,
    fg_pid: u32,
    vesper_pid: u32,
    game_window: isize,
    watchdog_phase: WatchdogPhase,
    target: Option<&WatchTarget>,
    fg_exe_path: Option<&str>,
) -> ForegroundKind {
    if fg_hwnd == 0 || fg_pid == 0 {
        return ForegroundKind::None;
    }
    if fg_pid == vesper_pid {
        return ForegroundKind::Vesper;
    }
    if watchdog_phase == WatchdogPhase::Running && game_window != 0 && fg_hwnd == game_window {
        return ForegroundKind::Game;
    }
    if watchdog_phase != WatchdogPhase::Idle {
        if let Some(t) = target {
            match fg_exe_path {
                Some(path) if process_path_matches_target(path, t) => {
                    return ForegroundKind::Game;
                }
                // Protected anti-cheat processes may refuse OpenProcess: fail closed.
                None => return ForegroundKind::Game,
                Some(_) => {}
            }
        }
    }
    ForegroundKind::Other
}

/// Checks whether manual activation is allowed for the current foreground window.
pub(crate) fn can_activate(fg: ForegroundKind) -> Result<(), String> {
    if fg == ForegroundKind::Game {
        return Err(
            "Impossible d’activer le mode souris pendant qu’un jeu est au premier plan."
                .to_string(),
        );
    }
    Ok(())
}

/// Decides what the pointer loop should do on the current tick.
pub(crate) fn decide_tick(
    active: bool,
    fg: ForegroundKind,
    saw_non_vesper: bool,
) -> PointerDecision {
    if !active {
        return PointerDecision::Deactivate {
            release_inputs: fg != ForegroundKind::Game,
        };
    }
    match fg {
        ForegroundKind::Game => PointerDecision::Deactivate {
            release_inputs: false,
        },
        ForegroundKind::Vesper => {
            if saw_non_vesper {
                PointerDecision::Deactivate {
                    release_inputs: true,
                }
            } else {
                PointerDecision::Pause
            }
        }
        ForegroundKind::None => PointerDecision::Pause,
        ForegroundKind::Other => PointerDecision::Allow,
    }
}

/// Applies radial deadzone and a progressive power curve to a stick vector in `-1..=1`.
pub(crate) fn apply_stick_curve(x: f32, y: f32, deadzone: f32, exponent: f32) -> (f32, f32) {
    if !x.is_finite() || !y.is_finite() {
        return (0.0, 0.0);
    }
    let mag = x.hypot(y);
    if mag <= deadzone || mag == 0.0 {
        return (0.0, 0.0);
    }
    let clamped = mag.min(1.0);
    let norm = ((clamped - deadzone) / (1.0 - deadzone)).clamp(0.0, 1.0);
    let curved = norm.powf(exponent);
    ((x / mag) * curved, (y / mag) * curved)
}

/// Computes floating-point screen pixel deltas for one tick, proportional to monitor height.
/// Stick Y positive (up) maps to negative screen Y (cursor moves upward).
pub(crate) fn pointer_delta(x: f32, y: f32, screen_height_px: i32, dt_secs: f32) -> (f32, f32) {
    if dt_secs <= 0.0 || !dt_secs.is_finite() {
        return (0.0, 0.0);
    }
    let (cx, cy) = apply_stick_curve(x, y, POINTER_DEADZONE, POINTER_EXPONENT);
    if cx == 0.0 && cy == 0.0 {
        return (0.0, 0.0);
    }
    let height = screen_height_px.max(480) as f32;
    let speed = height * POINTER_HEIGHTS_PER_SEC;
    (cx * speed * dt_secs, -cy * speed * dt_secs)
}

/// Accumulates sub-pixel fractional movement so slow aiming remains smooth.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct PixelAccumulator {
    rem_x: f32,
    rem_y: f32,
}

impl PixelAccumulator {
    pub(crate) fn accumulate(&mut self, dx: f32, dy: f32) -> (i32, i32) {
        if dx == 0.0 && dy == 0.0 {
            self.reset();
            return (0, 0);
        }
        self.rem_x += dx;
        self.rem_y += dy;
        let ix = self.rem_x.trunc() as i32;
        let iy = self.rem_y.trunc() as i32;
        self.rem_x -= ix as f32;
        self.rem_y -= iy as f32;
        (ix, iy)
    }

    pub(crate) fn reset(&mut self) {
        self.rem_x = 0.0;
        self.rem_y = 0.0;
    }
}

/// Accumulates right-stick vertical scrolling and emits exact `WHEEL_DELTA` (120) increments.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct ScrollAccumulator {
    rem_notches: f32,
}

impl ScrollAccumulator {
    pub(crate) fn accumulate(&mut self, ry: f32, dt_secs: f32) -> i32 {
        if !ry.is_finite() || dt_secs <= 0.0 || !dt_secs.is_finite() {
            return 0;
        }
        let mag = ry.abs();
        if mag <= SCROLL_DEADZONE {
            self.reset();
            return 0;
        }
        let norm = ((mag.min(1.0) - SCROLL_DEADZONE) / (1.0 - SCROLL_DEADZONE)).clamp(0.0, 1.0);
        let rate = norm.powf(SCROLL_EXPONENT) * SCROLL_NOTCHES_PER_SEC;
        self.rem_notches += ry.signum() * rate * dt_secs;
        let steps = self.rem_notches.trunc() as i32;
        self.rem_notches -= steps as f32;
        steps * WHEEL_DELTA_STEP
    }

    pub(crate) fn reset(&mut self) {
        self.rem_notches = 0.0;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PointerButton {
    LeftClick,
    RightClick,
    Escape,
    Enter,
    Up,
    Down,
    Left,
    Right,
    BrowserBack,
    BrowserForward,
    Space,
    KeyF,
}

const ALL_BUTTONS: [PointerButton; 12] = [
    PointerButton::LeftClick,
    PointerButton::RightClick,
    PointerButton::Escape,
    PointerButton::Enter,
    PointerButton::Up,
    PointerButton::Down,
    PointerButton::Left,
    PointerButton::Right,
    PointerButton::BrowserBack,
    PointerButton::BrowserForward,
    PointerButton::Space,
    PointerButton::KeyF,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ButtonEvent {
    Down(PointerButton),
    Up(PointerButton),
}

fn read_button_states_for(pad: &PadButtons, profile: PointerProfile) -> [bool; 12] {
    if !pad.connected {
        return [false; 12];
    }
    match profile {
        PointerProfile::MediaRemote => [
            pad.confirm,              // Cross / A -> Left click
            false,                    // Square / X is Play/Pause in media mode
            false,                    // Circle / B is Browser Back in media mode
            pad.menu,                 // Options / Menu -> Enter
            pad.dpad_up,              // D-pad -> Arrow keys (volume / seek)
            pad.dpad_down,
            pad.dpad_left,
            pad.dpad_right,
            pad.lb || pad.cancel,     // L1 or Circle / B -> Browser back
            pad.rb,                   // R1 -> Browser forward
            pad.west,                 // Square / X -> Space (play / pause)
            pad.north,                // Triangle / Y -> F (fullscreen toggle)
        ],
        PointerProfile::Standard | PointerProfile::Dialog => [
            pad.confirm, // Cross -> Left click (hold = drag)
            pad.west,    // Square -> Right click
            pad.cancel,  // Circle -> Escape
            pad.menu,    // Options -> Enter
            pad.dpad_up, // D-pad -> Arrow keys (left stick moves cursor only)
            pad.dpad_down,
            pad.dpad_left,
            pad.dpad_right,
            pad.lb, // L1 -> Browser back
            pad.rb, // R1 -> Browser forward
            false,
            false,
        ],
    }
}

/// Tracks held virtual buttons/keys, suppresses inputs already held on entry, and guarantees
/// every held input is released on deactivation.
#[derive(Debug, Default)]
pub(crate) struct HeldInputs {
    held: [bool; 12],
    suppressed: [bool; 12],
    initialized: bool,
    profile: u8,
}

impl HeldInputs {
    pub(crate) fn with_profile(profile: PointerProfile) -> Self {
        Self {
            profile: profile as u8,
            ..Self::default()
        }
    }

    fn current_profile(&self) -> PointerProfile {
        PointerProfile::from_u8(self.profile)
    }

    /// Marks buttons already pressed when entering active pointer control so activating
    /// pointer mode with Cross does not immediately fire a stray click.
    pub(crate) fn sync_initial(&mut self, pad: &PadButtons) {
        self.suppressed = read_button_states_for(pad, self.current_profile());
        self.initialized = true;
    }

    pub(crate) fn update(&mut self, pad: &PadButtons) -> Vec<ButtonEvent> {
        let desired = read_button_states_for(pad, self.current_profile());
        if !self.initialized {
            self.suppressed = desired;
            self.initialized = true;
            return Vec::new();
        }
        let mut events = Vec::new();
        for (idx, &btn) in ALL_BUTTONS.iter().enumerate() {
            let now = desired[idx];
            if self.suppressed[idx] {
                if !now {
                    self.suppressed[idx] = false;
                }
                continue;
            }
            if now && !self.held[idx] {
                self.held[idx] = true;
                events.push(ButtonEvent::Down(btn));
            } else if !now && self.held[idx] {
                self.held[idx] = false;
                events.push(ButtonEvent::Up(btn));
            }
        }
        events
    }

    pub(crate) fn release_all(&mut self) -> Vec<ButtonEvent> {
        let mut events = Vec::new();
        for (idx, &btn) in ALL_BUTTONS.iter().enumerate() {
            if self.held[idx] {
                self.held[idx] = false;
                events.push(ButtonEvent::Up(btn));
            }
            self.suppressed[idx] = false;
        }
        self.initialized = false;
        events
    }

    pub(crate) fn clear_without_sending(&mut self) {
        self.held = [false; 12];
        self.suppressed = [false; 12];
        self.initialized = false;
    }
}

static ACTIVE: AtomicBool = AtomicBool::new(false);
static PROFILE: AtomicU8 = AtomicU8::new(0);
static GENERATION: AtomicU64 = AtomicU64::new(0);
static RUNTIME: OnceLock<Mutex<Option<JoinHandle<()>>>> = OnceLock::new();

fn runtime() -> &'static Mutex<Option<JoinHandle<()>>> {
    RUNTIME.get_or_init(|| Mutex::new(None))
}

fn profile_name(profile: PointerProfile) -> &'static str {
    match profile {
        PointerProfile::Standard => "standard",
        PointerProfile::Dialog => "dialog",
        PointerProfile::MediaRemote => "media",
    }
}

fn current_profile() -> PointerProfile {
    PointerProfile::from_u8(PROFILE.load(Ordering::SeqCst))
}

fn emit_state(app: &AppHandle, active: bool) {
    let profile = if active {
        profile_name(current_profile())
    } else {
        "standard"
    };
    let _ = app.emit("vesper://pointer", PointerEventPayload { active, profile });
}

/// Returns whether gamepad-as-mouse pointer mode is currently active.
pub fn is_active() -> bool {
    ACTIVE.load(Ordering::SeqCst)
}

/// Returns true while Vesper has temporarily enabled gamepad-as-mouse for a native Windows file/folder dialog.
pub fn is_dialog_active() -> bool {
    ACTIVE.load(Ordering::SeqCst) && current_profile() == PointerProfile::Dialog
}

/// RAII guard that activates gamepad-as-mouse for the lifetime of a blocking Windows file/folder picker.
pub struct DialogPointerGuard {
    app: AppHandle,
    enabled_here: bool,
}

impl DialogPointerGuard {
    pub fn enter(app: &AppHandle) -> Self {
        if is_active() {
            return Self {
                app: app.clone(),
                enabled_here: false,
            };
        }
        let enabled_here = set_active_with_profile(app, true, PointerProfile::Dialog).is_ok();
        if enabled_here && crate::gamepad::poll_all_controllers().connected {
            crate::overlay::notify(
                app,
                crate::overlay::OverlayNotification::new("pad", "Sélecteur Windows à la manette")
                    .body("Stick gauche : curseur · Valider : clic · Retour : annuler")
                    .duration_ms(5500),
            );
        }
        Self {
            app: app.clone(),
            enabled_here,
        }
    }
}

impl Drop for DialogPointerGuard {
    fn drop(&mut self) {
        if self.enabled_here {
            let _ = set_active(&self.app, false);
        }
    }
}

/// Manually enables or disables gamepad-as-mouse pointer mode (standard store/launcher profile).
/// Refuses to activate when a watched game is running and in the foreground.
pub fn set_active(app: &AppHandle, on: bool) -> Result<(), String> {
    set_active_with_profile(app, on, PointerProfile::Standard)
}

/// Enables or disables the Media Remote profile for non-TV web apps (Netflix, Twitch, Crunchyroll…).
pub fn set_media_remote(app: &AppHandle, on: bool) -> Result<(), String> {
    set_active_with_profile(app, on, PointerProfile::MediaRemote)
}

fn set_active_with_profile(
    app: &AppHandle,
    on: bool,
    profile: PointerProfile,
) -> Result<(), String> {
    if !on {
        ACTIVE.store(false, Ordering::SeqCst);
        PROFILE.store(PointerProfile::Standard as u8, Ordering::SeqCst);
        GENERATION.fetch_add(1, Ordering::SeqCst);
        let handle = runtime().lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(join) = handle {
            if join.thread().id() != thread::current().id() {
                let _ = join.join();
            }
        }
        return Ok(());
    }

    let fg = native::classify_current_foreground(app, &mut native::PidExeCache::default(), profile);
    can_activate(fg)?;

    let mut guard = runtime().lock().unwrap_or_else(|e| e.into_inner());
    if ACTIVE.load(Ordering::SeqCst) {
        if current_profile() == profile {
            return Ok(());
        }
        ACTIVE.store(false, Ordering::SeqCst);
        GENERATION.fetch_add(1, Ordering::SeqCst);
    }
    if let Some(prev) = guard.take() {
        if prev.thread().id() != thread::current().id() {
            let _ = prev.join();
        }
    }

    let gen = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    PROFILE.store(profile as u8, Ordering::SeqCst);
    ACTIVE.store(true, Ordering::SeqCst);
    emit_state(app, true);

    let app_clone = app.clone();
    let initial_saw_non_vesper = fg == ForegroundKind::Other;
    let handle = thread::Builder::new()
        .name("vesper-pointer".to_string())
        .spawn(move || pointer_loop(app_clone, gen, initial_saw_non_vesper, profile))
        .map_err(|e| {
            ACTIVE.store(false, Ordering::SeqCst);
            PROFILE.store(PointerProfile::Standard as u8, Ordering::SeqCst);
            emit_state(app, false);
            format!("Impossible de démarrer le mode souris : {e}")
        })?;
    *guard = Some(handle);
    Ok(())
}

fn pointer_loop(
    app: AppHandle,
    gen: u64,
    mut saw_non_vesper: bool,
    profile: PointerProfile,
) {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }

    let mut held = HeldInputs::with_profile(profile);
    let mut pixels = PixelAccumulator::default();
    let mut scroll = ScrollAccumulator::default();
    let mut pid_cache = native::PidExeCache::default();
    let mut last_tick = Instant::now();
    let mut last_awake: Option<Instant> = None;

    let release_inputs = loop {
        thread::sleep(LOOP_INTERVAL);

        let now = Instant::now();
        let dt = now
            .saturating_duration_since(last_tick)
            .as_secs_f32()
            .min(0.05);
        last_tick = now;

        let active = ACTIVE.load(Ordering::SeqCst) && GENERATION.load(Ordering::SeqCst) == gen;
        let fg = native::classify_current_foreground(&app, &mut pid_cache, profile);

        match decide_tick(active, fg, saw_non_vesper) {
            PointerDecision::Deactivate { release_inputs } => break release_inputs,
            PointerDecision::Pause => {
                pixels.reset();
                scroll.reset();
                continue;
            }
            PointerDecision::Allow => {
                let pad = crate::gamepad::poll_all_controllers();
                if !saw_non_vesper {
                    saw_non_vesper = true;
                    held.sync_initial(&pad);
                }

                let screen_h = native::cursor_monitor_height();
                let (fx, fy) = pointer_delta(pad.lx, pad.ly, screen_h, dt);
                let (dx, dy) = pixels.accumulate(fx, fy);
                let wheel = scroll.accumulate(pad.ry, dt);
                let button_events = held.update(&pad);

                if (dx != 0 || dy != 0 || wheel != 0 || !button_events.is_empty())
                    && last_awake.is_none_or(|t| t.elapsed() >= Duration::from_secs(20))
                {
                    last_awake = Some(now);
                    crate::gamepad::keep_screen_awake();
                }

                // Double-check authorization immediately before emitting SendInput
                if (dx != 0 || dy != 0 || wheel != 0 || !button_events.is_empty())
                    && ACTIVE.load(Ordering::SeqCst)
                    && GENERATION.load(Ordering::SeqCst) == gen
                    && native::classify_current_foreground(&app, &mut pid_cache, profile)
                        == ForegroundKind::Other
                {
                    native::send_inputs(dx, dy, wheel, &button_events);
                }
            }
        }
    };

    if release_inputs {
        let releases = held.release_all();
        if !releases.is_empty()
            && native::classify_current_foreground(&app, &mut pid_cache, profile)
                != ForegroundKind::Game
        {
            native::send_inputs(0, 0, 0, &releases);
        }
    } else {
        held.clear_without_sending();
    }

    if GENERATION.load(Ordering::SeqCst) == gen {
        ACTIVE.store(false, Ordering::SeqCst);
        PROFILE.store(PointerProfile::Standard as u8, Ordering::SeqCst);
    }
    emit_state(&app, false);
}

#[cfg(windows)]
mod native {
    use super::*;
    use tauri::Manager;
    use windows::core::PWSTR;
    use windows::Win32::Foundation::{CloseHandle, POINT};
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT,
        KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, MAPVK_VK_TO_VSC, MOUSEEVENTF_LEFTDOWN,
        MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP,
        MOUSEEVENTF_WHEEL, MOUSEINPUT, VIRTUAL_KEY, VK_BROWSER_BACK, VK_BROWSER_FORWARD, VK_DOWN,
        VK_ESCAPE, VK_F, VK_LEFT, VK_RETURN, VK_RIGHT, VK_SPACE, VK_UP,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetCursorPos, GetForegroundWindow, GetWindowThreadProcessId,
    };

    #[derive(Default)]
    pub(super) struct PidExeCache {
        pid: u32,
        exe: Option<String>,
    }

    impl PidExeCache {
        fn exe_for(&mut self, pid: u32) -> Option<&str> {
            if self.pid != pid {
                self.pid = pid;
                self.exe = query_process_exe(pid);
            }
            self.exe.as_deref()
        }
    }

    fn query_process_exe(pid: u32) -> Option<String> {
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let mut buf = vec![0u16; 512];
            let mut len = buf.len() as u32;
            let res = QueryFullProcessImageNameW(
                handle,
                PROCESS_NAME_FORMAT(0),
                PWSTR(buf.as_mut_ptr()),
                &mut len,
            );
            let _ = CloseHandle(handle);
            res.ok()?;
            Some(String::from_utf16_lossy(&buf[..len as usize]))
        }
    }

    pub(super) fn classify_current_foreground(
        app: &AppHandle,
        cache: &mut PidExeCache,
        profile: PointerProfile,
    ) -> ForegroundKind {
        let (fg_hwnd, fg_pid) = unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.0.is_null() {
                (0isize, 0u32)
            } else {
                let mut pid = 0u32;
                GetWindowThreadProcessId(hwnd, Some(&mut pid));
                (hwnd.0 as isize, pid)
            }
        };

        let vesper_pid = std::process::id();
        // Native Windows file/folder pickers opened by Vesper run in-process with a different HWND
        // than the main `"tv"` window. While `PointerProfile::Dialog` is active, let the user drive
        // that dialog with the controller.
        if profile == PointerProfile::Dialog && fg_pid == vesper_pid && fg_hwnd != 0 {
            let tv_hwnd = app
                .get_webview_window("tv")
                .and_then(|w| w.hwnd().ok())
                .map(|h| h.0 as isize)
                .unwrap_or(0);
            if tv_hwnd != 0 && fg_hwnd != tv_hwnd {
                return ForegroundKind::Other;
            }
            return ForegroundKind::Vesper;
        }

        let state = app.state::<crate::AppState>();
        let phase = state.watchdog.phase();
        let game_window = state.game_window.load(Ordering::SeqCst);
        let target = state.watchdog.watched_target();
        let exe = if fg_pid != 0 && fg_pid != vesper_pid {
            cache.exe_for(fg_pid)
        } else {
            None
        };

        // In MediaRemote mode, a browser launched as a living-room web app (Netflix, Twitch,
        // Crunchyroll, Plex/Jellyfin web) may be tracked by the TV watchdog as `target`.
        // Real games are never known browsers, so allowing known browsers preserves anti-cheat safety.
        if profile == PointerProfile::MediaRemote
            && fg_pid != vesper_pid
            && exe.is_some_and(crate::launch::is_browser)
        {
            return ForegroundKind::Other;
        }

        let kind = classify_foreground(
            fg_hwnd,
            fg_pid,
            vesper_pid,
            game_window,
            phase,
            target.as_ref(),
            exe,
        );
        // Anything but a known launcher or browser gets nothing: it may be a game Vesper did not start
        if kind == ForegroundKind::Other && !exe.is_some_and(crate::launch::accepts_pointer) {
            return ForegroundKind::None;
        }
        kind
    }

    /// Physical pixel height of the monitor currently containing the mouse cursor.
    pub(super) fn cursor_monitor_height() -> i32 {
        unsafe {
            let mut pt = POINT::default();
            if GetCursorPos(&mut pt).is_err() {
                return 1080;
            }
            let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(hmon, &mut info).as_bool() {
                (info.rcMonitor.bottom - info.rcMonitor.top).max(480)
            } else {
                1080
            }
        }
    }

    fn mouse_input(
        dx: i32,
        dy: i32,
        mouse_data: u32,
        flags: windows::Win32::UI::Input::KeyboardAndMouse::MOUSE_EVENT_FLAGS,
    ) -> INPUT {
        INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx,
                    dy,
                    mouseData: mouse_data,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        }
    }

    fn key_input(vk: VIRTUAL_KEY, extended: bool, key_up: bool) -> INPUT {
        let scan = unsafe { MapVirtualKeyW(u32::from(vk.0), MAPVK_VK_TO_VSC) } as u16;
        let mut flags = windows::Win32::UI::Input::KeyboardAndMouse::KEYBD_EVENT_FLAGS(0);
        if extended {
            flags |= KEYEVENTF_EXTENDEDKEY;
        }
        if key_up {
            flags |= KEYEVENTF_KEYUP;
        }
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: scan,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        }
    }

    pub(super) fn send_inputs(dx: i32, dy: i32, wheel: i32, events: &[ButtonEvent]) {
        let mut batch = Vec::with_capacity(events.len() + 2);
        if dx != 0 || dy != 0 {
            batch.push(mouse_input(dx, dy, 0, MOUSEEVENTF_MOVE));
        }
        if wheel != 0 {
            batch.push(mouse_input(0, 0, wheel as u32, MOUSEEVENTF_WHEEL));
        }
        for &ev in events {
            let (btn, is_up) = match ev {
                ButtonEvent::Down(b) => (b, false),
                ButtonEvent::Up(b) => (b, true),
            };
            let input = match btn {
                PointerButton::LeftClick => mouse_input(
                    0,
                    0,
                    0,
                    if is_up {
                        MOUSEEVENTF_LEFTUP
                    } else {
                        MOUSEEVENTF_LEFTDOWN
                    },
                ),
                PointerButton::RightClick => mouse_input(
                    0,
                    0,
                    0,
                    if is_up {
                        MOUSEEVENTF_RIGHTUP
                    } else {
                        MOUSEEVENTF_RIGHTDOWN
                    },
                ),
                PointerButton::Escape => key_input(VK_ESCAPE, false, is_up),
                PointerButton::Enter => key_input(VK_RETURN, false, is_up),
                PointerButton::Up => key_input(VK_UP, true, is_up),
                PointerButton::Down => key_input(VK_DOWN, true, is_up),
                PointerButton::Left => key_input(VK_LEFT, true, is_up),
                PointerButton::Right => key_input(VK_RIGHT, true, is_up),
                PointerButton::BrowserBack => key_input(VK_BROWSER_BACK, true, is_up),
                PointerButton::BrowserForward => key_input(VK_BROWSER_FORWARD, true, is_up),
                PointerButton::Space => key_input(VK_SPACE, false, is_up),
                PointerButton::KeyF => key_input(VK_F, false, is_up),
            };
            batch.push(input);
        }
        if !batch.is_empty() {
            unsafe {
                let _ = SendInput(&batch, std::mem::size_of::<INPUT>() as i32);
            }
        }
    }
}

#[cfg(not(windows))]
mod native {
    use super::*;

    #[derive(Default)]
    pub(super) struct PidExeCache;

    pub(super) fn classify_current_foreground(
        _app: &AppHandle,
        _cache: &mut PidExeCache,
        _profile: PointerProfile,
    ) -> ForegroundKind {
        ForegroundKind::Other
    }

    pub(super) fn cursor_monitor_height() -> i32 {
        1080
    }

    pub(super) fn send_inputs(_dx: i32, _dy: i32, _wheel: i32, _events: &[ButtonEvent]) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deadzone_and_progressive_curve() {
        // Inside radial deadzone -> exact zero
        assert_eq!(
            apply_stick_curve(0.0, 0.0, POINTER_DEADZONE, POINTER_EXPONENT),
            (0.0, 0.0)
        );
        assert_eq!(
            apply_stick_curve(0.10, 0.09, POINTER_DEADZONE, POINTER_EXPONENT),
            (0.0, 0.0)
        );
        assert_eq!(
            apply_stick_curve(f32::NAN, 0.5, POINTER_DEADZONE, POINTER_EXPONENT),
            (0.0, 0.0)
        );

        // Progressive: half deflection moves much less than half speed
        let (mid_x, mid_y) = apply_stick_curve(0.5, 0.0, POINTER_DEADZONE, POINTER_EXPONENT);
        let (full_x, full_y) = apply_stick_curve(1.0, 0.0, POINTER_DEADZONE, POINTER_EXPONENT);
        assert!(mid_x > 0.0 && mid_x < 0.25 && mid_y == 0.0);
        assert!((full_x - 1.0).abs() < 1e-5 && full_y == 0.0);

        // Diagonal clamped to unit circle (never exceeds speed 1.0)
        let (dx, dy) = apply_stick_curve(1.0, 1.0, POINTER_DEADZONE, POINTER_EXPONENT);
        assert!((dx.hypot(dy) - 1.0).abs() < 1e-5);
    }

    #[test]
    fn pointer_speed_scales_with_monitor_height_and_inverts_y() {
        let (dx_1080, dy_1080) = pointer_delta(1.0, 0.0, 1080, 0.01);
        let (dx_4k, _) = pointer_delta(1.0, 0.0, 2160, 0.01);
        assert!((dx_4k - 2.0 * dx_1080).abs() < 1e-4);
        assert_eq!(dy_1080, 0.0);

        // Stick up (+1.0) moves cursor up (negative screen Y)
        let (dx, dy) = pointer_delta(0.0, 1.0, 1080, 0.01);
        assert_eq!(dx, 0.0);
        assert!(dy < 0.0);
    }

    #[test]
    fn subpixel_accumulator_carries_fractions_and_resets_when_idle() {
        let mut acc = PixelAccumulator::default();
        assert_eq!(acc.accumulate(0.4, -0.4), (0, 0));
        assert_eq!(acc.accumulate(0.4, -0.4), (0, 0));
        assert_eq!(acc.accumulate(0.4, -0.4), (1, -1));
        // Remainder is 0.2 / -0.2; adding 0.8 / -0.8 reaches 1 / -1
        assert_eq!(acc.accumulate(0.8, -0.8), (1, -1));
        // Idle resets any leftover fraction
        assert_eq!(acc.accumulate(0.4, 0.0), (0, 0));
        assert_eq!(acc.accumulate(0.0, 0.0), (0, 0));
        assert_eq!(acc.accumulate(0.7, 0.0), (0, 0));
    }

    #[test]
    fn scroll_accumulator_emits_wheel_delta_steps() {
        let mut acc = ScrollAccumulator::default();
        // Inside deadzone -> 0
        assert_eq!(acc.accumulate(0.10, 0.1), 0);
        // Full tilt up for 0.1 s -> 1.4 notches -> emits +120, keeps 0.4
        assert_eq!(acc.accumulate(1.0, 0.1), 120);
        // Another 0.05 s -> 0.4 + 0.7 = 1.1 -> emits +120
        assert_eq!(acc.accumulate(1.0, 0.05), 120);
        // Full tilt down -> negative wheel delta
        acc.reset();
        assert_eq!(acc.accumulate(-1.0, 0.1), -120);
    }

    #[test]
    fn button_transitions_suppress_initial_hold_ignore_triangle_and_release_all() {
        let mut held = HeldInputs::default();

        // Cross is still held from activating pointer mode: must be suppressed, no click fired
        let mut pad = PadButtons {
            connected: true,
            confirm: true,
            north: true, // Triangle = nothing
            ..Default::default()
        };
        assert!(held.update(&pad).is_empty());

        // Release Cross -> still no Up because Down was never sent
        pad.confirm = false;
        assert!(held.update(&pad).is_empty());

        // Press Cross (drag start), Square (right click), D-pad Up, L1, Options, Triangle
        pad.confirm = true;
        pad.west = true;
        pad.dpad_up = true;
        pad.lb = true;
        pad.menu = true;
        pad.north = true;
        // Left stick alone sets `up` but NOT `dpad_up`: must not fire arrow keys
        pad.left = true;
        assert_eq!(
            held.update(&pad),
            vec![
                ButtonEvent::Down(PointerButton::LeftClick),
                ButtonEvent::Down(PointerButton::RightClick),
                ButtonEvent::Down(PointerButton::Enter),
                ButtonEvent::Down(PointerButton::Up),
                ButtonEvent::Down(PointerButton::BrowserBack),
            ]
        );

        // Holding produces no duplicate Down events
        assert!(held.update(&pad).is_empty());

        // Release Square and press Circle (Escape) + R1 (Forward)
        pad.west = false;
        pad.cancel = true;
        pad.rb = true;
        assert_eq!(
            held.update(&pad),
            vec![
                ButtonEvent::Up(PointerButton::RightClick),
                ButtonEvent::Down(PointerButton::Escape),
                ButtonEvent::Down(PointerButton::BrowserForward),
            ]
        );

        // Deactivation releases every still-held button/key
        assert_eq!(
            held.release_all(),
            vec![
                ButtonEvent::Up(PointerButton::LeftClick),
                ButtonEvent::Up(PointerButton::Escape),
                ButtonEvent::Up(PointerButton::Enter),
                ButtonEvent::Up(PointerButton::Up),
                ButtonEvent::Up(PointerButton::BrowserBack),
                ButtonEvent::Up(PointerButton::BrowserForward),
            ]
        );
        assert!(held.release_all().is_empty());
    }

    #[test]
    fn authorization_rules_block_games_and_auto_deactivate_on_vesper_return() {
        let target = WatchTarget::Folder(r"C:\Games\Hades".to_string());

        // Vesper foreground
        assert_eq!(
            classify_foreground(10, 100, 100, 0, WatchdogPhase::Idle, None, None),
            ForegroundKind::Vesper
        );
        // Store window (Epic) while game is watched -> allowed (Other)
        assert_eq!(
            classify_foreground(
                20,
                200,
                100,
                30,
                WatchdogPhase::Running,
                Some(&target),
                Some(r"C:\Program Files (x86)\Epic Games\Launcher\EpicGamesLauncher.exe")
            ),
            ForegroundKind::Other
        );
        // Game exe inside watched folder -> Game
        assert_eq!(
            classify_foreground(
                30,
                300,
                100,
                0,
                WatchdogPhase::Running,
                Some(&target),
                Some(r"C:\Games\Hades\x64\Hades.exe")
            ),
            ForegroundKind::Game
        );
        // Game window handle match even if exe lookup was skipped -> Game
        assert_eq!(
            classify_foreground(
                30,
                300,
                100,
                30,
                WatchdogPhase::Running,
                Some(&target),
                Some(r"C:\Windows\Other.exe")
            ),
            ForegroundKind::Game
        );
        // Protected process (exe query denied) while game is active -> fail closed as Game
        assert_eq!(
            classify_foreground(40, 400, 100, 0, WatchdogPhase::Running, Some(&target), None),
            ForegroundKind::Game
        );

        // Manual activation refused when game is in foreground, allowed otherwise
        assert!(can_activate(ForegroundKind::Game).is_err());
        assert!(can_activate(ForegroundKind::Other).is_ok());
        assert!(can_activate(ForegroundKind::Vesper).is_ok());

        // Off at startup -> never emits SendInput
        assert!(!is_active());
        assert_eq!(
            decide_tick(false, ForegroundKind::Other, true),
            PointerDecision::Deactivate {
                release_inputs: true
            }
        );
        assert_eq!(
            decide_tick(false, ForegroundKind::Game, true),
            PointerDecision::Deactivate {
                release_inputs: false
            }
        );

        // While Vesper has not yet yielded focus after activation -> Pause (zero SendInput)
        assert_eq!(
            decide_tick(true, ForegroundKind::Vesper, false),
            PointerDecision::Pause
        );
        // Once store window is foreground -> Allow
        assert_eq!(
            decide_tick(true, ForegroundKind::Other, true),
            PointerDecision::Allow
        );
        // As soon as Vesper returns to foreground -> Deactivate and release held inputs
        assert_eq!(
            decide_tick(true, ForegroundKind::Vesper, true),
            PointerDecision::Deactivate {
                release_inputs: true
            }
        );
        // If a game takes foreground -> Deactivate WITHOUT sending any release SendInput
        assert_eq!(
            decide_tick(true, ForegroundKind::Game, true),
            PointerDecision::Deactivate {
                release_inputs: false
            }
        );
    }

    #[test]
    fn media_remote_maps_square_to_space_triangle_to_f_and_circle_to_back() {
        let mut held = HeldInputs::with_profile(PointerProfile::MediaRemote);
        let mut pad = PadButtons {
            connected: true,
            ..Default::default()
        };
        assert!(held.update(&pad).is_empty());

        pad.west = true;
        pad.north = true;
        pad.cancel = true;
        assert_eq!(
            held.update(&pad),
            vec![
                ButtonEvent::Down(PointerButton::BrowserBack),
                ButtonEvent::Down(PointerButton::Space),
                ButtonEvent::Down(PointerButton::KeyF),
            ]
        );
        assert_eq!(
            held.release_all(),
            vec![
                ButtonEvent::Up(PointerButton::BrowserBack),
                ButtonEvent::Up(PointerButton::Space),
                ButtonEvent::Up(PointerButton::KeyF),
            ]
        );
    }
}
