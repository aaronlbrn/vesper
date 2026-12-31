//! Gamepad-as-mouse pointer mode for store windows (Epic, Steam, etc.).
//!
//! Disabled at startup and activated only manually. Automatically turns off as soon as Vesper
//! returns to the foreground or a watched game takes the foreground. For anti-cheat safety,
//! no `SendInput` is ever emitted while inactive or while a game is in the foreground.

use crate::gamepad::PadButtons;
use crate::switcher::{process_path_matches_target, WatchTarget, WatchdogPhase};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

const LOOP_INTERVAL: Duration = Duration::from_millis(8);
/// Vesper or an unknown window is in front: nothing to send
const PAUSED_INTERVAL: Duration = Duration::from_millis(40);
/// How often the media app is checked to be still open
const OWNER_CHECK: Duration = Duration::from_secs(2);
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
    /// Interfaces made for a TV (YouTube TV): D-pad or left stick = arrows, Cross = Enter,
    /// Circle = Escape, Square = Space (play/pause). No mouse at all.
    TvRemote = 3,
    /// Stremio: right stick = cursor, left stick = wheel, D-pad = arrows, Circle = Backspace (Escape would
    /// leave its full screen), Triangle = F. Cross clicks, or validates when the D-pad was used last.
    AppRemote = 4,
    /// Page of a streamed game (Luna, Xbox), which reads the controller too: only what it does not use in its menus.
    /// Right stick = cursor, R2 = click, L2 = page before. For the sign-in, and off by itself after it.
    StreamMouse = 5,
}

impl PointerProfile {
    fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Dialog,
            2 => Self::MediaRemote,
            3 => Self::TvRemote,
            4 => Self::AppRemote,
            5 => Self::StreamMouse,
            _ => Self::Standard,
        }
    }

    /// These belong to one media app, and last as long as it does.
    fn is_media(self) -> bool {
        matches!(self, Self::MediaRemote | Self::TvRemote | Self::AppRemote | Self::StreamMouse)
    }

    /// Directions and Circle are tapped by `RemoteTaps`
    fn is_remote(self) -> bool {
        matches!(self, Self::TvRemote | Self::AppRemote)
    }

    fn back_key(self) -> PointerButton {
        if self == Self::AppRemote {
            PointerButton::Backspace
        } else {
            PointerButton::Escape
        }
    }

    fn direction(self, pad: &PadButtons) -> Option<&'static str> {
        if self == Self::AppRemote {
            cross_direction(pad)
        } else {
            remote_direction(pad)
        }
    }

    fn poll_pad(self) -> PadButtons {
        crate::playstation::watch_closely();
        if self == Self::AppRemote {
            // The app reads every other controller itself: each press would count twice
            crate::playstation::poll_missed_by_browsers()
        } else {
            crate::gamepad::poll_all_controllers()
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
            tr!("Impossible d’activer le mode souris pendant qu’un jeu est au premier plan."),
        );
    }
    Ok(())
}

/// Decides what the pointer loop should do on the current tick.
pub(crate) fn decide_tick(
    active: bool,
    fg: ForegroundKind,
    saw_non_vesper: bool,
    media: bool,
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
            if saw_non_vesper && !media {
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
    /// Only tapped, never held
    Backspace,
    F11,
    VolumeDown,
    VolumeUp,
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
        PointerProfile::StreamMouse => {
            let mut states = [false; 12];
            for (state, button) in states.iter_mut().zip(ALL_BUTTONS) {
                *state = match button {
                    PointerButton::LeftClick => pad.rt > VOLUME_TRIGGER,
                    PointerButton::BrowserBack => pad.lt > VOLUME_TRIGGER,
                    _ => false,
                };
            }
            states
        }
        // Directions and Circle are not held but tapped, see `RemoteTaps`
        PointerProfile::TvRemote | PointerProfile::AppRemote => {
            let mut states = [false; 12];
            for (idx, button) in ALL_BUTTONS.iter().enumerate() {
                states[idx] = match button {
                    PointerButton::Enter => pad.confirm,
                    PointerButton::Space => pad.west,
                    PointerButton::KeyF => profile == PointerProfile::AppRemote && pad.north,
                    _ => false,
                };
            }
            states
        }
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
    /// `AppRemote`: the mouse moved last, so Cross clicks instead of validating
    aiming: bool,
}

impl HeldInputs {
    pub(crate) fn with_profile(profile: PointerProfile) -> Self {
        Self {
            profile: profile as u8,
            aiming: profile == PointerProfile::AppRemote,
            ..Self::default()
        }
    }

    fn current_profile(&self) -> PointerProfile {
        PointerProfile::from_u8(self.profile)
    }

    /// Whether Cross clicks or validates. Never changes while it is down.
    fn note_aim(&mut self, pad: &PadButtons) {
        if self.current_profile() != PointerProfile::AppRemote || pad.confirm {
            return;
        }
        if pad.rx.hypot(pad.ry) > AIM_STICK {
            self.aiming = true;
        } else if cross_direction(pad).is_some() {
            self.aiming = false;
        }
    }

    fn desired(&self, pad: &PadButtons) -> [bool; 12] {
        let mut states = read_button_states_for(pad, self.current_profile());
        if self.aiming {
            for (state, button) in states.iter_mut().zip(ALL_BUTTONS) {
                match button {
                    PointerButton::LeftClick => *state = pad.connected && pad.confirm,
                    PointerButton::Enter => *state = false,
                    _ => {}
                }
            }
        }
        states
    }

    /// Marks buttons already pressed when entering active pointer control so activating
    /// pointer mode with Cross does not immediately fire a stray click.
    pub(crate) fn sync_initial(&mut self, pad: &PadButtons) {
        self.suppressed = self.desired(pad);
        self.initialized = true;
    }

    pub(crate) fn update(&mut self, pad: &PadButtons) -> Vec<ButtonEvent> {
        self.note_aim(pad);
        let desired = self.desired(pad);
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

const REMOTE_STICK: f32 = 0.52;
/// Above the drift of a worn stick
const AIM_STICK: f32 = 0.3;

fn cross_direction(pad: &PadButtons) -> Option<&'static str> {
    if !pad.connected {
        return None;
    }
    let cross = [
        (pad.dpad_up, "up"),
        (pad.dpad_down, "down"),
        (pad.dpad_left, "left"),
        (pad.dpad_right, "right"),
    ];
    cross.into_iter().find(|(on, _)| *on).map(|(_, dir)| dir)
}

/// Direction asked by the D-pad, else by the left stick, whichever way it leans the most.
fn remote_direction(pad: &PadButtons) -> Option<&'static str> {
    if let Some(dir) = cross_direction(pad) {
        return Some(dir);
    }
    if !pad.connected {
        return None;
    }
    if pad.lx.abs().max(pad.ly.abs()) < REMOTE_STICK {
        return None;
    }
    Some(if pad.lx.abs() > pad.ly.abs() {
        if pad.lx > 0.0 { "right" } else { "left" }
    } else if pad.ly > 0.0 {
        "up"
    } else {
        "down"
    })
}

/// Keys of the TV remote sent as short presses. A held key would not repeat by itself, and holding
/// Escape makes the browser leave its full screen.
#[derive(Debug, Default)]
struct RemoteTaps {
    repeat: crate::gamepad::HoldRepeat,
    back_was_down: bool,
    ready: bool,
}

impl RemoteTaps {
    /// What is held right now will not count.
    fn reset(&mut self) {
        self.ready = false;
    }

    fn update(
        &mut self,
        pad: &PadButtons,
        now: Instant,
        profile: PointerProfile,
    ) -> Vec<PointerButton> {
        let dir = profile.direction(pad);
        let back = pad.connected && pad.cancel;
        if !self.ready {
            self.ready = true;
            self.repeat.suspend(dir);
            self.back_was_down = back;
            return Vec::new();
        }
        let mut taps = Vec::new();
        taps.extend(self.repeat.update(dir, now).map(|dir| match dir {
            "up" => PointerButton::Up,
            "down" => PointerButton::Down,
            "left" => PointerButton::Left,
            _ => PointerButton::Right,
        }));
        if back && !self.back_was_down {
            taps.push(profile.back_key());
        }
        self.back_was_down = back;
        taps
    }
}

/// Half-way down
const VOLUME_TRIGGER: f32 = 0.5;

/// L2 / R2 = Windows volume in every media app, which then shows its own gauge.
#[derive(Debug, Default)]
struct VolumeTaps {
    repeat: crate::gamepad::HoldRepeat,
    ready: bool,
}

impl VolumeTaps {
    /// What is held right now will not count.
    fn reset(&mut self) {
        self.ready = false;
    }

    fn update(&mut self, pad: &PadButtons, now: Instant) -> Option<PointerButton> {
        let asked = match (pad.lt > VOLUME_TRIGGER, pad.rt > VOLUME_TRIGGER) {
            (true, false) if pad.connected => Some("down"),
            (false, true) if pad.connected => Some("up"),
            _ => None,
        };
        if !self.ready {
            self.ready = true;
            self.repeat.suspend(asked);
            return None;
        }
        self.repeat.update(asked, now).map(|way| match way {
            "up" => PointerButton::VolumeUp,
            _ => PointerButton::VolumeDown,
        })
    }
}

/// The controller in the keyboard shown over media apps: R3 opens it, then every button goes to it.
#[derive(Debug, Default)]
struct KeyboardTaps {
    repeat: crate::gamepad::HoldRepeat,
    l2: crate::gamepad::TriggerHysteresis,
    r2: crate::gamepad::TriggerHysteresis,
    /// Buttons down at the last tick
    was_down: [bool; 7],
    ready: bool,
}

impl KeyboardTaps {
    /// What is held right now will not count.
    fn reset(&mut self) {
        self.ready = false;
    }

    /// Actions of keyboard.ts, or "open".
    fn update(&mut self, pad: &PadButtons, now: Instant, open: bool) -> Vec<&'static str> {
        let buttons = [
            (crate::gamepad::stick_click(pad.r3, pad.rx, pad.ry), "cancel"),
            (pad.confirm, "confirm"),
            (pad.cancel, "cancel"),
            (pad.north, "north"),
            // Not L1 / R1: they move the cursor of a field of Vesper, which this keyboard cannot see
            (self.l2.update(pad.lt, pad.connected), "lt"),
            (self.r2.update(pad.rt, pad.connected), "rt"),
            (pad.menu, "menu"),
        ];
        let down = buttons.map(|(down, _)| down && pad.connected);
        let was_down = std::mem::replace(&mut self.was_down, down);
        let held = remote_direction(pad).or((pad.connected && pad.west).then_some("west"));
        if !self.ready {
            self.ready = true;
            self.repeat.suspend(held);
            return Vec::new();
        }
        if !open {
            self.repeat.suspend(held);
            return if down[0] && !was_down[0] { vec!["open"] } else { Vec::new() };
        }
        let pressed = (0..buttons.len()).filter(|&i| down[i] && !was_down[i]);
        let mut actions: Vec<&'static str> = pressed.map(|i| buttons[i].1).collect();
        actions.extend(self.repeat.update(held, now));
        actions
    }
}

pub(crate) enum KeyboardKey<'a> {
    Text(&'a str),
    Backspace,
    Enter,
}

/// One character, as the keyboard sends them.
fn is_typable(text: &str) -> bool {
    (1..=2).contains(&text.chars().count()) && !text.chars().any(char::is_control)
}

/// Types in the media app the controller drives, only if it is in front.
pub(crate) fn type_in_media_app(app: &AppHandle, key: KeyboardKey) {
    let profile = current_profile();
    let owner = OWNER.load(Ordering::SeqCst);
    if !is_active()
        || !profile.is_media()
        || native::classify_current_foreground(
            app,
            &mut native::PidExeCache::default(),
            profile,
            owner,
        ) != ForegroundKind::Other
    {
        return;
    }
    let tap = |key| native::send_inputs(0, 0, 0, &[ButtonEvent::Down(key), ButtonEvent::Up(key)]);
    match key {
        KeyboardKey::Text(text) if is_typable(text) => native::send_text(text),
        KeyboardKey::Text(_) => {}
        KeyboardKey::Backspace => tap(PointerButton::Backspace),
        // YouTube TV searches as you type, and Enter would press the button chosen behind the keyboard
        KeyboardKey::Enter if profile == PointerProfile::TvRemote => {}
        KeyboardKey::Enter => tap(PointerButton::Enter),
    }
}

/// Time out of the app before its keyboard closes: Windows may have no window in front for an instant
const KEYBOARD_GRACE: Duration = Duration::from_millis(400);

static ACTIVE: AtomicBool = AtomicBool::new(false);
static PROFILE: AtomicU8 = AtomicU8::new(0);
/// Process of the media app the controller drives, 0 for none
static OWNER: AtomicU32 = AtomicU32::new(0);
static GENERATION: AtomicU64 = AtomicU64::new(0);
/// Last media app opened, to give its remote back after another mode was used
static LAST_MEDIA: Mutex<Option<(u32, PointerProfile)>> = Mutex::new(None);
static RUNTIME: OnceLock<Mutex<Option<JoinHandle<()>>>> = OnceLock::new();

fn runtime() -> &'static Mutex<Option<JoinHandle<()>>> {
    RUNTIME.get_or_init(|| Mutex::new(None))
}

fn profile_name(profile: PointerProfile) -> &'static str {
    match profile {
        PointerProfile::Standard => "standard",
        PointerProfile::Dialog => "dialog",
        PointerProfile::MediaRemote | PointerProfile::StreamMouse => "media",
        PointerProfile::TvRemote | PointerProfile::AppRemote => "remote",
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
        Self::enter_with(
            app,
            tr!("Sélecteur Windows à la manette"),
            tr!("Stick gauche : curseur · Valider : clic · Retour : annuler"),
        )
    }

    /// `title` and `help` are shown to whoever holds a controller.
    pub fn enter_with(app: &AppHandle, title: String, help: String) -> Self {
        if is_active() {
            return Self {
                app: app.clone(),
                enabled_here: false,
            };
        }
        let enabled_here = set_active_with_profile(app, true, PointerProfile::Dialog, 0).is_ok();
        if enabled_here && crate::gamepad::poll_all_controllers().connected {
            crate::overlay::notify(
                app,
                crate::overlay::OverlayNotification::new("pad", title)
                    .body(help)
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
    set_active_with_profile(app, on, PointerProfile::Standard, 0)
}

/// The controller drives this media app, and only its windows, until it closes.
pub fn drive_media(app: &AppHandle, pid: u32, profile: PointerProfile) -> Result<(), String> {
    *LAST_MEDIA.lock().unwrap_or_else(|e| e.into_inner()) = Some((pid, profile));
    crate::app_keyboard::prepare(app);
    set_active_with_profile(app, true, profile, pid)
}

/// Process of the page a game is streamed in, 0 for none
static STREAM: AtomicU32 = AtomicU32::new(0);
static STREAM_SITE: Mutex<StreamSite> = Mutex::new(StreamSite { name: "", address: "" });

/// How the pages of a streaming site are told from the ones where its account signs in, in small letters
#[derive(Debug, Clone, Copy, Default)]
pub struct StreamSite {
    /// In the title of all its pages
    pub name: &'static str,
    /// What a page still loading shows instead of its title
    pub address: &'static str,
}

/// A streamed game reads the controller itself: whatever drove another app stops.
pub fn stream_opened(pid: u32, site: StreamSite) {
    *STREAM_SITE.lock().unwrap_or_else(|e| e.into_inner()) = site;
    STREAM.store(pid, Ordering::SeqCst);
    ACTIVE.store(false, Ordering::SeqCst);
    *LAST_MEDIA.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

pub fn is_stream(target: &WatchTarget) -> bool {
    matches!(target, WatchTarget::Process { pid, .. } if *pid == STREAM.load(Ordering::SeqCst))
}

/// The mouse in the page of a streamed game, until its sign-in is done.
pub fn drive_stream(app: &AppHandle) -> Result<(), String> {
    crate::app_keyboard::prepare(app);
    set_active_with_profile(app, true, PointerProfile::StreamMouse, STREAM.load(Ordering::SeqCst))?;
    crate::overlay::notify(
        app,
        crate::overlay::OverlayNotification::new("pad", tr!("Souris pour la connexion"))
            .body(tr!("Stick D : curseur · R2 : clic · L2 : page préc. · R3 : clavier. Elle s’arrête une fois connecté."))
            .duration_ms(9000),
    );
    Ok(())
}

/// Amazon and Microsoft sign in on a page of their own. Back on the streaming site, the mouse has nothing more to
/// do, and would act in the game at the same time as the controller.
#[derive(Debug, Default)]
struct SignIn {
    site: StreamSite,
    seen: bool,
}

impl SignIn {
    fn is_over(&mut self, title: Option<&str>) -> bool {
        let Some(title) = title.map(str::to_lowercase) else {
            return false;
        };
        if title.contains(self.site.address) {
            return false;
        }
        if title.contains(self.site.name) {
            return self.seen;
        }
        self.seen = true;
        false
    }
}

/// Puts an app that always opens in a window in full screen, with its own keys. They do nothing until its
/// page is loaded, hence the new attempts, and only go to its window.
pub fn make_fullscreen(pid: u32) {
    const GIVE_UP: Duration = Duration::from_secs(30);
    const TIME_TO_REACT: Duration = Duration::from_millis(1500);
    thread::spawn(move || {
        let start = Instant::now();
        let mut keys = [PointerButton::F11, PointerButton::KeyF].into_iter().cycle();
        while start.elapsed() < GIVE_UP && crate::switcher::is_pid_alive(pid) {
            thread::sleep(TIME_TO_REACT);
            let Some(window) = crate::running_game::main_window(&[pid]) else {
                continue;
            };
            if window.fills_screen {
                return;
            }
            if crate::running_game::front_pid() == pid {
                if let Some(key) = keys.next() {
                    native::send_inputs(0, 0, 0, &[ButtonEvent::Down(key), ButtonEvent::Up(key)]);
                }
            }
        }
        crate::logs::info(format!("Plein écran non obtenu (PID {pid})"));
    });
}

/// Going back to an app: its remote is there again, even if the mouse mode was used meanwhile.
pub fn resume_media(app: &AppHandle) {
    let last = *LAST_MEDIA.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((pid, profile)) = last {
        if crate::switcher::is_pid_alive(pid) {
            let _ = set_active_with_profile(app, true, profile, pid);
        }
    }
}

fn set_active_with_profile(
    app: &AppHandle,
    on: bool,
    profile: PointerProfile,
    owner: u32,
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

    let fg = native::classify_current_foreground(
        app,
        &mut native::PidExeCache::default(),
        profile,
        owner,
    );
    can_activate(fg)?;

    let mut guard = runtime().lock().unwrap_or_else(|e| e.into_inner());
    if ACTIVE.load(Ordering::SeqCst) {
        if current_profile() == profile && OWNER.load(Ordering::SeqCst) == owner {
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
    OWNER.store(owner, Ordering::SeqCst);
    ACTIVE.store(true, Ordering::SeqCst);
    emit_state(app, true);

    let app_clone = app.clone();
    let initial_saw_non_vesper = fg == ForegroundKind::Other;
    let handle = thread::Builder::new()
        .name("vesper-pointer".to_string())
        .spawn(move || pointer_loop(app_clone, gen, initial_saw_non_vesper, profile, owner))
        .map_err(|e| {
            ACTIVE.store(false, Ordering::SeqCst);
            PROFILE.store(PointerProfile::Standard as u8, Ordering::SeqCst);
            emit_state(app, false);
            tr!("Impossible de démarrer le mode souris : {e}", e)
        })?;
    *guard = Some(handle);
    Ok(())
}

fn pointer_loop(
    app: AppHandle,
    gen: u64,
    mut saw_non_vesper: bool,
    profile: PointerProfile,
    owner: u32,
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
    let mut taps = RemoteTaps::default();
    let mut volume = VolumeTaps::default();
    let mut keyboard = KeyboardTaps::default();
    let mut left_app_at: Option<Instant> = None;
    let mut last_owner_check = Instant::now();
    let mut paused = false;
    let site = *STREAM_SITE.lock().unwrap_or_else(|e| e.into_inner());
    let mut sign_in = SignIn { site, seen: false };

    let release_inputs = loop {
        thread::sleep(if paused { PAUSED_INTERVAL } else { LOOP_INTERVAL });
        if owner != 0 && last_owner_check.elapsed() >= OWNER_CHECK {
            last_owner_check = Instant::now();
            if !crate::switcher::is_pid_alive(owner) {
                crate::app_keyboard::discard(&app);
                break true;
            }
            if profile == PointerProfile::StreamMouse && crate::running_game::front_pid() == owner {
                let title = crate::running_game::window_title(crate::running_game::front_window());
                if sign_in.is_over(title.as_deref()) {
                    break true;
                }
            }
        }

        let now = Instant::now();
        let dt = now
            .saturating_duration_since(last_tick)
            .as_secs_f32()
            .min(0.05);
        last_tick = now;

        let active = ACTIVE.load(Ordering::SeqCst) && GENERATION.load(Ordering::SeqCst) == gen;
        let fg = native::classify_current_foreground(&app, &mut pid_cache, profile, owner);

        match decide_tick(active, fg, saw_non_vesper, profile.is_media()) {
            PointerDecision::Deactivate { release_inputs } => break release_inputs,
            PointerDecision::Pause => {
                pixels.reset();
                scroll.reset();
                taps.reset();
                volume.reset();
                keyboard.reset();
                if profile.is_media()
                    && now.saturating_duration_since(*left_app_at.get_or_insert(now)) >= KEYBOARD_GRACE
                {
                    crate::app_keyboard::close(&app);
                }
                // Back in Vesper with a button still down: let go, and do not count it on return
                if fg == ForegroundKind::Vesper && !paused {
                    let releases = held.release_all();
                    if !releases.is_empty() {
                        native::send_inputs(0, 0, 0, &releases);
                    }
                }
                paused = true;
                continue;
            }
            PointerDecision::Allow => {
                paused = false;
                left_app_at = None;
                let pad = profile.poll_pad();
                if !saw_non_vesper {
                    saw_non_vesper = true;
                    held.sync_initial(&pad);
                }

                if profile.is_media() {
                    let actions = keyboard.update(&pad, now, crate::app_keyboard::is_open());
                    for &action in &actions {
                        if action == "open" {
                            crate::app_keyboard::open(&app, pad.brand);
                        } else {
                            crate::app_keyboard::press(&app, action);
                        }
                    }
                    if crate::app_keyboard::is_open() {
                        pixels.reset();
                        scroll.reset();
                        taps.reset();
                        // L2 / R2 are the capitals and symbols of the keyboard: no volume until it closes
                        volume.reset();
                        let events = held.release_all();
                        if !events.is_empty() {
                            native::send_inputs(0, 0, 0, &events);
                        }
                        if !actions.is_empty()
                            && last_awake.is_none_or(|t| t.elapsed() >= Duration::from_secs(20))
                        {
                            last_awake = Some(now);
                            crate::gamepad::keep_screen_awake();
                        }
                        continue;
                    }
                }

                let screen_h = native::cursor_monitor_height();
                let mut button_events = held.update(&pad);
                if profile.is_media() && profile != PointerProfile::StreamMouse {
                    if let Some(key) = volume.update(&pad, now) {
                        button_events.extend([ButtonEvent::Down(key), ButtonEvent::Up(key)]);
                    }
                }
                if profile.is_remote() {
                    for key in taps.update(&pad, now, profile) {
                        button_events.extend([ButtonEvent::Down(key), ButtonEvent::Up(key)]);
                    }
                }
                let (dx, dy, wheel) = if profile == PointerProfile::TvRemote {
                    (0, 0, 0)
                } else if profile == PointerProfile::AppRemote {
                    let (fx, fy) = pointer_delta(pad.rx, pad.ry, screen_h, dt);
                    let (dx, dy) = pixels.accumulate(fx, fy);
                    (dx, dy, scroll.accumulate(pad.ly, dt))
                } else if profile == PointerProfile::StreamMouse {
                    let (fx, fy) = pointer_delta(pad.rx, pad.ry, screen_h, dt);
                    let (dx, dy) = pixels.accumulate(fx, fy);
                    (dx, dy, 0)
                } else {
                    let (fx, fy) = pointer_delta(pad.lx, pad.ly, screen_h, dt);
                    let (dx, dy) = pixels.accumulate(fx, fy);
                    (dx, dy, scroll.accumulate(pad.ry, dt))
                };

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
                    && native::classify_current_foreground(&app, &mut pid_cache, profile, owner)
                        == ForegroundKind::Other
                {
                    native::send_inputs(dx, dy, wheel, &button_events);
                }
            }
        }
    };

    if profile.is_media() {
        crate::app_keyboard::close(&app);
    }

    if release_inputs {
        let releases = held.release_all();
        if !releases.is_empty()
            && native::classify_current_foreground(&app, &mut pid_cache, profile, owner)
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
        GetKeyState, GetKeyboardLayout, MapVirtualKeyW, SendInput, VkKeyScanExW, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT,
        KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, MAPVK_VK_TO_CHAR, MAPVK_VK_TO_VSC, MOUSEEVENTF_LEFTDOWN,
        MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP,
        MOUSEEVENTF_WHEEL, MOUSEINPUT, VIRTUAL_KEY, VK_BACK, VK_BROWSER_BACK, VK_BROWSER_FORWARD, VK_CAPITAL, VK_DOWN,
        VK_ESCAPE, VK_F, VK_F11, VK_LEFT, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_UP, VK_VOLUME_DOWN, VK_VOLUME_UP,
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
        owner: u32,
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

        // The media app is a browser Vesper opened, or Stremio, never a game. Another window of the same
        // browser is not it: the controller must not act there.
        let media = profile.is_media();
        let known_app = profile == PointerProfile::AppRemote && owner != 0;
        if media && fg_pid == owner && (known_app || exe.is_some_and(crate::launch::is_browser)) {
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
        if kind == ForegroundKind::Other
            && (media || !exe.is_some_and(crate::launch::accepts_pointer))
        {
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

    /// Key of the keyboard layout of the app in front that writes this character alone, or with Shift.
    fn key_for(ch: char) -> Option<(VIRTUAL_KEY, bool)> {
        let unit = u16::try_from(u32::from(ch)).ok()?;
        let (scan, caps_lock) = unsafe {
            let thread = GetWindowThreadProcessId(GetForegroundWindow(), None);
            (
                VkKeyScanExW(unit, GetKeyboardLayout(thread)),
                GetKeyState(i32::from(VK_CAPITAL.0)) & 1 != 0,
            )
        };
        let [key, modifiers] = scan.to_le_bytes();
        // ^ alone writes nothing: it waits for the next letter
        let waits = unsafe { MapVirtualKeyW(u32::from(key), MAPVK_VK_TO_CHAR) } & 0x8000_0000 != 0;
        // -1: no such key; above 1: needs Ctrl or Alt, which the app could take for a shortcut
        (scan != -1 && modifiers <= 1 && !caps_lock && !waits)
            .then_some((VIRTUAL_KEY(u16::from(key)), modifiers == 1))
    }

    /// Real keys whenever there is one: YouTube TV ignores the characters Windows sends without a key.
    pub(super) fn send_text(text: &str) {
        let mut batch = Vec::new();
        for ch in text.chars() {
            if let Some((key, shift)) = key_for(ch) {
                if shift {
                    batch.push(key_input(VK_SHIFT, false, false));
                }
                batch.push(key_input(key, false, false));
                batch.push(key_input(key, false, true));
                if shift {
                    batch.push(key_input(VK_SHIFT, false, true));
                }
                continue;
            }
            let mut units = [0u16; 2];
            for &unit in ch.encode_utf16(&mut units).iter() {
                for up in [false, true] {
                    let mut input = key_input(VIRTUAL_KEY(0), false, up);
                    unsafe {
                        input.Anonymous.ki.wScan = unit;
                        input.Anonymous.ki.dwFlags |= KEYEVENTF_UNICODE;
                    }
                    batch.push(input);
                }
            }
        }
        unsafe {
            let _ = SendInput(&batch, std::mem::size_of::<INPUT>() as i32);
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
                PointerButton::Backspace => key_input(VK_BACK, false, is_up),
                PointerButton::F11 => key_input(VK_F11, false, is_up),
                PointerButton::VolumeDown => key_input(VK_VOLUME_DOWN, true, is_up),
                PointerButton::VolumeUp => key_input(VK_VOLUME_UP, true, is_up),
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
        _owner: u32,
    ) -> ForegroundKind {
        ForegroundKind::Other
    }

    pub(super) fn cursor_monitor_height() -> i32 {
        1080
    }

    pub(super) fn send_text(_text: &str) {}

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
            decide_tick(false, ForegroundKind::Other, true, false),
            PointerDecision::Deactivate {
                release_inputs: true
            }
        );
        assert_eq!(
            decide_tick(false, ForegroundKind::Game, true, false),
            PointerDecision::Deactivate {
                release_inputs: false
            }
        );

        // While Vesper has not yet yielded focus after activation -> Pause (zero SendInput)
        assert_eq!(
            decide_tick(true, ForegroundKind::Vesper, false, false),
            PointerDecision::Pause
        );
        // Once store window is foreground -> Allow
        assert_eq!(
            decide_tick(true, ForegroundKind::Other, true, false),
            PointerDecision::Allow
        );
        // As soon as Vesper returns to foreground -> Deactivate and release held inputs
        assert_eq!(
            decide_tick(true, ForegroundKind::Vesper, true, false),
            PointerDecision::Deactivate {
                release_inputs: true
            }
        );
        // If a game takes foreground -> Deactivate WITHOUT sending any release SendInput
        assert_eq!(
            decide_tick(true, ForegroundKind::Game, true, false),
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

    #[test]
    fn a_media_app_keeps_its_remote_after_a_visit_to_vesper() {
        assert_eq!(
            decide_tick(true, ForegroundKind::Vesper, true, true),
            PointerDecision::Pause
        );
        assert_eq!(
            decide_tick(true, ForegroundKind::Other, true, true),
            PointerDecision::Allow
        );
        // A game always wins
        assert_eq!(
            decide_tick(true, ForegroundKind::Game, true, true),
            PointerDecision::Deactivate {
                release_inputs: false
            }
        );
    }

    fn pad() -> PadButtons {
        PadButtons {
            connected: true,
            ..Default::default()
        }
    }

    #[test]
    fn tv_remote_validates_with_cross_pauses_with_square_and_never_clicks() {
        let mut held = HeldInputs::with_profile(PointerProfile::TvRemote);
        assert!(held.update(&pad()).is_empty());
        let all = PadButtons {
            confirm: true,
            west: true,
            north: true,
            cancel: true,
            menu: true,
            lb: true,
            rb: true,
            dpad_up: true,
            ..pad()
        };
        assert_eq!(
            held.update(&all),
            vec![
                ButtonEvent::Down(PointerButton::Enter),
                ButtonEvent::Down(PointerButton::Space),
            ]
        );
    }

    #[test]
    fn app_remote_clicks_unless_the_cross_was_used_last() {
        let mut held = HeldInputs::with_profile(PointerProfile::AppRemote);
        assert!(held.update(&pad()).is_empty());
        let cross = PadButtons { confirm: true, ..pad() };
        let down = |b| vec![ButtonEvent::Down(b)];
        let up = |b| vec![ButtonEvent::Up(b)];

        assert_eq!(held.update(&cross), down(PointerButton::LeftClick), "a cursor from the start");
        assert_eq!(held.update(&pad()), up(PointerButton::LeftClick));

        assert!(held.update(&PadButtons { dpad_left: true, ..pad() }).is_empty());
        assert_eq!(held.update(&cross), down(PointerButton::Enter));
        // The stick moves with Cross still down: the key let go is the one that was pressed
        let dragging = PadButtons { rx: 0.9, ..cross.clone() };
        assert!(held.update(&dragging).is_empty());
        assert_eq!(held.update(&pad()), up(PointerButton::Enter));

        assert!(held.update(&PadButtons { rx: 0.9, ..pad() }).is_empty());
        assert_eq!(held.update(&cross), down(PointerButton::LeftClick));
        assert_eq!(held.update(&pad()), up(PointerButton::LeftClick));

        // The left stick scrolls: still a cursor
        let scrolling = PadButtons { ly: -0.9, ..pad() };
        assert!(held.update(&scrolling).is_empty());
        assert_eq!(held.update(&cross), down(PointerButton::LeftClick));
        assert_eq!(PointerProfile::AppRemote.direction(&scrolling), None);
        assert_eq!(PointerProfile::TvRemote.direction(&scrolling), Some("down"));
    }

    #[test]
    fn app_remote_goes_back_without_escape_and_toggles_full_screen() {
        assert_eq!(PointerProfile::AppRemote.back_key(), PointerButton::Backspace);
        assert_eq!(PointerProfile::TvRemote.back_key(), PointerButton::Escape);

        let mut held = HeldInputs::with_profile(PointerProfile::AppRemote);
        assert!(held.update(&pad()).is_empty());
        let buttons = PadButtons { west: true, north: true, cancel: true, menu: true, ..pad() };
        assert_eq!(
            held.update(&buttons),
            vec![
                ButtonEvent::Down(PointerButton::Space),
                ButtonEvent::Down(PointerButton::KeyF),
            ]
        );
    }

    #[test]
    fn the_mouse_of_a_streamed_game_leaves_its_buttons_alone() {
        let mut held = HeldInputs::with_profile(PointerProfile::StreamMouse);
        assert!(held.update(&pad()).is_empty());
        // Luna reads all of these: one press must not count twice
        let menus = PadButtons {
            confirm: true, cancel: true, west: true, north: true, menu: true, lb: true, rb: true, dpad_down: true, lx: 1.0, ..pad()
        };
        assert!(held.update(&menus).is_empty());
        assert_eq!(held.update(&PadButtons { rt: 1.0, ..pad() }), [ButtonEvent::Down(PointerButton::LeftClick)]);
        assert_eq!(
            held.update(&PadButtons { lt: 1.0, ..pad() }),
            [ButtonEvent::Up(PointerButton::LeftClick), ButtonEvent::Down(PointerButton::BrowserBack)]
        );
    }

    #[test]
    fn the_mouse_stops_once_signed_in_and_not_before() {
        let mut sign_in = SignIn { site: crate::luna::PAGES, seen: false };
        let luna = Some("Jouer à Alan Wake 2 | Amazon Luna");
        assert!(!sign_in.is_over(luna), "the button to sign in is still to be pressed");
        assert!(!sign_in.is_over(Some("luna.amazon.fr/game/alan-wake-2")));
        assert!(!sign_in.is_over(None));
        assert!(!sign_in.is_over(luna), "nothing but Luna was seen");
        assert!(!sign_in.is_over(Some("Connexion Amazon")));
        assert!(!sign_in.is_over(None));
        assert!(sign_in.is_over(luna));

        let mut sign_in = SignIn { site: crate::xcloud::PAGES, seen: false };
        let xbox = Some("Game stream | Play  XBOX");
        assert!(!sign_in.is_over(xbox));
        assert!(!sign_in.is_over(Some("https://play.xbox.com/stream/BT5P2X999VH2/fortnite")));
        assert!(!sign_in.is_over(xbox), "nothing but Xbox was seen");
        assert!(!sign_in.is_over(Some("Se connecter")));
        assert!(!sign_in.is_over(Some("play.xbox.com/auth/msa")));
        assert!(sign_in.is_over(xbox));
    }

    #[test]
    fn every_media_profile_survives_its_number() {
        for profile in [
            PointerProfile::MediaRemote,
            PointerProfile::TvRemote,
            PointerProfile::AppRemote,
            PointerProfile::StreamMouse,
        ] {
            assert_eq!(PointerProfile::from_u8(profile as u8), profile);
            assert!(profile.is_media());
        }
    }

    #[test]
    fn triggers_change_the_volume_and_repeat_while_held() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut volume = VolumeTaps::default();
        let louder = PadButtons { rt: 1.0, ..pad() };
        let quieter = PadButtons { lt: 1.0, ..pad() };
        assert_eq!(volume.update(&louder, at(0)), None, "held since before: does not count");
        assert_eq!(volume.update(&pad(), at(8)), None);
        assert_eq!(volume.update(&louder, at(16)), Some(PointerButton::VolumeUp));
        assert_eq!(volume.update(&louder, at(100)), None);
        assert_eq!(volume.update(&louder, at(600)), Some(PointerButton::VolumeUp));
        assert_eq!(volume.update(&quieter, at(700)), Some(PointerButton::VolumeDown));
        assert_eq!(volume.update(&PadButtons { lt: 1.0, rt: 1.0, ..pad() }, at(800)), None);
        assert_eq!(volume.update(&PadButtons { rt: 0.2, ..pad() }, at(900)), None, "barely touched");
    }

    #[test]
    fn r3_opens_the_keyboard_then_the_pad_moves_only_in_it() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut keys = KeyboardTaps::default();
        let r3 = PadButtons { r3: true, ..pad() };
        let cross = PadButtons { confirm: true, ..pad() };
        assert!(keys.update(&r3, at(0), false).is_empty(), "held since before: does not count");
        assert!(keys.update(&pad(), at(8), false).is_empty());
        assert!(keys.update(&cross, at(16), false).is_empty(), "closed: Cross belongs to the app");
        assert!(keys.update(&PadButtons { rx: 0.9, ..r3.clone() }, at(24), false).is_empty(), "stick pushed: accident");
        keys.update(&pad(), at(32), false);
        assert_eq!(keys.update(&r3, at(40), false), ["open"]);
        assert!(keys.update(&r3, at(48), true).is_empty());
        keys.update(&pad(), at(56), true);
        assert_eq!(keys.update(&cross, at(64), true), ["confirm"]);
        assert!(keys.update(&cross, at(900), true).is_empty(), "a held Cross types one letter");
        for (pad, action) in [
            (PadButtons { cancel: true, ..pad() }, "cancel"),
            (PadButtons { north: true, ..pad() }, "north"),
            (PadButtons { lt: 1.0, ..pad() }, "lt"),
            (PadButtons { rt: 1.0, ..pad() }, "rt"),
            (PadButtons { menu: true, ..pad() }, "menu"),
            (r3, "cancel"),
        ] {
            keys.update(&PadButtons { connected: true, ..Default::default() }, at(1000), true);
            assert_eq!(keys.update(&pad, at(1008), true), [action]);
        }
    }

    #[test]
    fn l2_and_r2_count_once_and_l1_r1_do_nothing_over_an_app() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut keys = KeyboardTaps::default();
        let l2 = |lt| PadButtons { lt, ..pad() };
        keys.update(&pad(), at(0), true);
        assert!(keys.update(&l2(0.4), at(8), true).is_empty(), "barely touched");
        assert_eq!(keys.update(&l2(0.6), at(16), true), ["lt"]);
        assert!(keys.update(&l2(0.5), at(24), true).is_empty());
        assert!(keys.update(&l2(0.6), at(32), true).is_empty(), "the finger trembles: still one press");
        assert!(keys.update(&l2(1.0), at(900), true).is_empty(), "held: still one press");
        keys.update(&pad(), at(908), true);
        assert_eq!(keys.update(&l2(1.0), at(916), true), ["lt"]);
        let r2 = PadButtons { rt: 1.0, ..pad() };
        assert_eq!(keys.update(&r2, at(924), true), ["rt"]);
        assert!(keys.update(&r2, at(1900), true).is_empty(), "held: still one press");
        // The page would answer L1 / R1 with a cursor key, which closes the keyboard
        assert!(keys.update(&PadButtons { lb: true, ..pad() }, at(1908), true).is_empty());
        assert!(keys.update(&PadButtons { rb: true, ..pad() }, at(1916), true).is_empty());
    }

    #[test]
    fn directions_and_erase_repeat_in_the_keyboard() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut keys = KeyboardTaps::default();
        keys.update(&pad(), at(0), true);
        let left = PadButtons { lx: -0.9, ..pad() };
        assert_eq!(keys.update(&left, at(8), true), ["left"]);
        assert!(keys.update(&left, at(100), true).is_empty());
        assert_eq!(keys.update(&left, at(600), true), ["left"]);
        let erase = PadButtons { west: true, ..pad() };
        assert_eq!(keys.update(&erase, at(608), true), ["west"]);
        assert_eq!(keys.update(&erase, at(1200), true), ["west"]);
    }

    #[test]
    fn only_short_printable_text_is_typed() {
        assert!(is_typable("a") && is_typable("é") && is_typable(" ") && is_typable("ß"));
        for bad in ["", "\n", "\u{8}", "rm -rf"] {
            assert!(!is_typable(bad), "{bad:?}");
        }
    }

    #[test]
    fn tv_remote_moves_with_the_cross_or_the_left_stick() {
        let dir = |pad: PadButtons| remote_direction(&pad);
        assert_eq!(dir(pad()), None);
        assert_eq!(dir(PadButtons { dpad_down: true, ..pad() }), Some("down"));
        assert_eq!(dir(PadButtons { lx: 0.9, ly: 0.3, ..pad() }), Some("right"));
        assert_eq!(dir(PadButtons { lx: -0.4, ly: -0.8, ..pad() }), Some("down"));
        assert_eq!(dir(PadButtons { lx: 0.3, ly: 0.3, ..pad() }), None, "stick barely moved");
        assert_eq!(dir(PadButtons { dpad_up: true, connected: false, ..pad() }), None);
    }

    #[test]
    fn tv_remote_repeats_a_held_direction_but_goes_back_once() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut taps = RemoteTaps::default();
        let down = PadButtons { dpad_down: true, ..pad() };
        assert!(taps.update(&pad(), at(0), PointerProfile::TvRemote).is_empty());
        assert_eq!(taps.update(&down, at(8), PointerProfile::TvRemote), vec![PointerButton::Down]);
        assert!(taps.update(&down, at(100), PointerProfile::TvRemote).is_empty());
        assert_eq!(taps.update(&down, at(500), PointerProfile::TvRemote), vec![PointerButton::Down]);

        let back = PadButtons { cancel: true, ..pad() };
        assert_eq!(taps.update(&back, at(600), PointerProfile::TvRemote), vec![PointerButton::Escape]);
        assert!(taps.update(&back, at(3000), PointerProfile::TvRemote).is_empty());
    }

    #[test]
    fn tv_remote_ignores_what_was_held_when_it_started() {
        let now = Instant::now();
        let mut taps = RemoteTaps::default();
        let held = PadButtons { cancel: true, dpad_left: true, ..pad() };
        assert!(taps.update(&held, now, PointerProfile::TvRemote).is_empty());
        assert!(taps.update(&pad(), now, PointerProfile::TvRemote).is_empty());
        assert_eq!(
            taps.update(&held, now, PointerProfile::TvRemote),
            vec![PointerButton::Left, PointerButton::Escape]
        );
        // Same thing when coming back from Vesper
        taps.reset();
        assert!(taps.update(&held, now, PointerProfile::TvRemote).is_empty());
    }
}
