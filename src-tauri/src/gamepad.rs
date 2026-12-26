use crate::haptics::Haptic;
use crate::playstation::PadBattery;
use serde::Serialize;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

pub(crate) const TRIGGER_PRESS: f32 = 0.55;
pub(crate) const TRIGGER_RELEASE: f32 = 0.30;

const REPEAT_INITIAL_DELAY: Duration = Duration::from_millis(330);
const REPEAT_START_MS: f32 = 125.0;
const REPEAT_MIN_VERTICAL_MS: f32 = 45.0;
const REPEAT_MIN_HORIZONTAL_MS: f32 = 80.0;
const REPEAT_FULL_SPEED_HOLD_MS: f32 = 1500.0;
/// Each step scrolls several rows
const REPEAT_MIN_SCROLL_MS: f32 = 90.0;

/// Below, a stick is considered at rest
const STICK_REST: f32 = 0.35;
const SCROLL_PRESS: f32 = 0.6;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct PadConflict {
    pub id: String,
    pub app_name: String,
    pub detail: String,
    pub advice: String,
}

pub(crate) fn classify_pad_conflicts(
    running_exes: &[String],
    steam_big_picture_visible: bool,
) -> Vec<PadConflict> {
    let mut out = Vec::new();
    let has_exe = |names: &[&str]| {
        running_exes.iter().any(|e| {
            let low = e.to_ascii_lowercase();
            names.iter().any(|n| low == *n)
        })
    };
    if has_exe(&["ds4windows.exe"]) {
        out.push(PadConflict {
            id: "ds4windows".into(),
            app_name: "DS4Windows".into(),
            detail: tr!("DS4Windows émule une manette virtuelle Xbox en parallèle de la manette PlayStation, ce qui peut provoquer des doubles entrées dans Vesper."),
            advice: tr!("Vesper gère déjà les manettes DualSense / DualShock en natif : fermez DS4Windows ou masquez la manette réelle avec HidHide."),
        });
    }
    if has_exe(&["dualsensex.exe", "dsx.exe"]) {
        out.push(PadConflict {
            id: "dsx".into(),
            app_name: "DualSenseX (DSX)".into(),
            detail: tr!("DualSenseX crée une manette virtuelle qui peut déclencher des doubles appuis."),
            advice: tr!("Fermez DualSenseX ou passez-le en mode natif sans émulation Xbox."),
        });
    }
    if has_exe(&["rewasd.exe", "rewasdengine.exe"]) {
        out.push(PadConflict {
            id: "rewasd".into(),
            app_name: "reWASD".into(),
            detail: tr!("reWASD remappe la manette en arrière-plan et peut interférer avec les raccourcis."),
            advice: tr!("Désactivez reWASD pour Vesper ou utilisez L1 + R1 + Options (LB + RB + Menu)."),
        });
    }
    if steam_big_picture_visible {
        out.push(PadConflict {
            id: "steam_big_picture".into(),
            app_name: "Steam Big Picture".into(),
            detail: tr!("Steam Big Picture est ouvert et intercepte aussi le bouton Guide / PS et les directions."),
            advice: tr!("Fermez Big Picture ou ouvrez Vesper avec le raccourci alternatif L1 + R1 + Options (LB + RB + Menu)."),
        });
    }
    out
}

#[cfg(windows)]
pub fn detect_pad_conflicts() -> Vec<PadConflict> {
    use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM};
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowTextW, IsWindowVisible,
    };
    use windows::core::BOOL;

    let mut exes = Vec::new();
    unsafe {
        if let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
            let mut entry = PROCESSENTRY32W {
                dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            if Process32FirstW(snap, &mut entry).is_ok() {
                loop {
                    let len = entry
                        .szExeFile
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(entry.szExeFile.len());
                    exes.push(String::from_utf16_lossy(&entry.szExeFile[..len]));
                    if Process32NextW(snap, &mut entry).is_err() {
                        break;
                    }
                }
            }
            let _ = CloseHandle(snap);
        }
    }

    let mut big_picture = false;
    unsafe extern "system" fn check_window(hwnd: HWND, lparam: LPARAM) -> BOOL {
        if !IsWindowVisible(hwnd).as_bool() {
            return BOOL(1);
        }
        let mut buf = [0u16; 128];
        let len = GetWindowTextW(hwnd, &mut buf);
        if len > 0 {
            let title = String::from_utf16_lossy(&buf[..len as usize]);
            if title.eq_ignore_ascii_case("Steam Big Picture Mode") {
                *(lparam.0 as *mut bool) = true;
                return BOOL(0);
            }
        }
        BOOL(1)
    }
    unsafe {
        let _ = EnumWindows(Some(check_window), LPARAM(&mut big_picture as *mut bool as isize));
    }

    classify_pad_conflicts(&exes, big_picture)
}

#[cfg(not(windows))]
pub fn detect_pad_conflicts() -> Vec<PadConflict> {
    Vec::new()
}

#[derive(Debug, Clone, Serialize)]
pub struct PadEventPayload {
    pub action: String,
    pub brand: String,
    /// The direction is still held: at the end of a list, the interface stops instead of looping
    pub repeat: bool,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct PadButtons {
    pub(crate) connected: bool,
    pub(crate) brand: &'static str,
    pub(crate) up: bool,
    pub(crate) down: bool,
    pub(crate) left: bool,
    pub(crate) right: bool,
    pub(crate) dpad_up: bool,
    pub(crate) dpad_down: bool,
    pub(crate) dpad_left: bool,
    pub(crate) dpad_right: bool,
    pub(crate) confirm: bool,
    pub(crate) cancel: bool,
    pub(crate) west: bool,
    pub(crate) north: bool,
    pub(crate) lb: bool,
    pub(crate) rb: bool,
    pub(crate) create: bool,
    pub(crate) menu: bool,
    pub(crate) guide: bool,
    /// Clicks of the left and right sticks
    pub(crate) l3: bool,
    pub(crate) r3: bool,
    /// Click of the touchpad and mute button. None: the controller does not tell
    pub(crate) touchpad: Option<bool>,
    pub(crate) mute: Option<bool>,
    /// Analog sticks in -1.0..=1.0: X right is positive, Y up is positive.
    pub(crate) lx: f32,
    pub(crate) ly: f32,
    pub(crate) rx: f32,
    pub(crate) ry: f32,
    /// Analog triggers in 0.0..=1.0.
    pub(crate) lt: f32,
    pub(crate) rt: f32,
}

fn pick_stronger_stick(a: (f32, f32), b: (f32, f32)) -> (f32, f32) {
    let mag_a = a.0 * a.0 + a.1 * a.1;
    let mag_b = b.0 * b.0 + b.1 * b.1;
    if mag_b > mag_a {
        b
    } else {
        a
    }
}

impl PadButtons {
    pub(crate) fn merge(&mut self, other: &PadButtons) {
        if !other.connected {
            return;
        }
        self.connected = true;
        // The icons follow the controller being used, not the ones merely connected
        if other.any_pressed() || self.brand.is_empty() {
            self.brand = other.brand;
        }
        self.up |= other.up;
        self.down |= other.down;
        self.left |= other.left;
        self.right |= other.right;
        self.dpad_up |= other.dpad_up;
        self.dpad_down |= other.dpad_down;
        self.dpad_left |= other.dpad_left;
        self.dpad_right |= other.dpad_right;
        self.confirm |= other.confirm;
        self.cancel |= other.cancel;
        self.west |= other.west;
        self.north |= other.north;
        self.lb |= other.lb;
        self.rb |= other.rb;
        self.create |= other.create;
        self.menu |= other.menu;
        self.guide |= other.guide;
        self.l3 |= other.l3;
        self.r3 |= other.r3;
        self.touchpad = self.touchpad.max(other.touchpad);
        self.mute = self.mute.max(other.mute);
        (self.lx, self.ly) = pick_stronger_stick((self.lx, self.ly), (other.lx, other.ly));
        (self.rx, self.ry) = pick_stronger_stick((self.rx, self.ry), (other.rx, other.ry));
        self.lt = self.lt.max(other.lt);
        self.rt = self.rt.max(other.rt);
    }

    fn any_button_besides_create(&self) -> bool {
        self.dpad_up
            || self.dpad_down
            || self.dpad_left
            || self.dpad_right
            || self.confirm
            || self.cancel
            || self.west
            || self.north
            || self.lb
            || self.rb
            || self.menu
            || self.guide
            || self.l3
            || self.r3
    }

    pub(crate) fn any_pressed(&self) -> bool {
        self.up
            || self.down
            || self.left
            || self.right
            || self.dpad_up
            || self.dpad_down
            || self.dpad_left
            || self.dpad_right
            || self.confirm
            || self.cancel
            || self.west
            || self.north
            || self.lb
            || self.rb
            || self.create
            || self.menu
            || self.guide
            || self.l3
            || self.r3
            || self.lt >= TRIGGER_PRESS
            || self.rt >= TRIGGER_PRESS
    }

    /// Stands in for the Guide / PS button on controllers that do not report it
    fn wake_combo(&self) -> bool {
        self.lb && self.rb && self.menu
    }

    /// Options (Menu) and Circle (B) together, without any other button: from the desk to the TV
    fn tv_combo(&self) -> bool {
        self.menu
            && self.cancel
            && !PadButtons {
                menu: false,
                cancel: false,
                ..self.clone()
            }
            .any_pressed()
    }

    fn any_besides_guide(&self) -> bool {
        PadButtons {
            guide: false,
            ..self.clone()
        }
        .any_pressed()
    }
}

/// A stick is often clicked by accident while it is being pushed to browse
pub(crate) fn stick_click(pressed: bool, x: f32, y: f32) -> bool {
    pressed && x.abs() < STICK_REST && y.abs() < STICK_REST
}

/// Long pages and libraries scroll with the right stick.
fn scroll_action(x: f32, y: f32) -> Option<&'static str> {
    if !x.is_finite() || !y.is_finite() || y.abs() < SCROLL_PRESS || x.abs() > y.abs() {
        return None;
    }
    Some(if y > 0.0 { "scroll_up" } else { "scroll_down" })
}

/// Schmitt-trigger hysteresis for analog triggers so resting fingers never double-fire.
#[derive(Debug, Default, Clone, Copy)]
struct TriggerHysteresis {
    pressed: bool,
}

impl TriggerHysteresis {
    fn update(&mut self, value: f32, connected: bool) -> bool {
        if !connected {
            self.pressed = false;
        } else if !self.pressed && value >= TRIGGER_PRESS {
            self.pressed = true;
        } else if self.pressed && value <= TRIGGER_RELEASE {
            self.pressed = false;
        }
        self.pressed
    }
}

/// Computes the repeat interval for a held direction or trigger.
/// Starts at 125 ms after the initial 330 ms delay and ramps down to ~45 ms at ~1.5 s
/// (capped at 80 ms for horizontal left/right navigation).
pub(crate) fn repeat_interval(action: &str, held: Duration) -> Duration {
    let held_ms = held.as_secs_f32() * 1000.0;
    let start_ms = REPEAT_INITIAL_DELAY.as_secs_f32() * 1000.0;
    let span = (REPEAT_FULL_SPEED_HOLD_MS - start_ms).max(1.0);
    let t = ((held_ms - start_ms) / span).clamp(0.0, 1.0);
    let raw = REPEAT_START_MS - t * (REPEAT_START_MS - REPEAT_MIN_VERTICAL_MS);
    let floor = match action {
        "left" | "right" => REPEAT_MIN_HORIZONTAL_MS,
        "scroll_up" | "scroll_down" => REPEAT_MIN_SCROLL_MS,
        _ => REPEAT_MIN_VERTICAL_MS,
    };
    Duration::from_millis(raw.max(floor).round() as u64)
}

/// Emits once on press and repeats with acceleration while held.
#[derive(Debug, Default)]
pub(crate) struct HoldRepeat {
    held: Option<(&'static str, Instant, Instant)>,
    /// Action already held when Vesper returned to the foreground; ignored until released.
    suppressed: Option<&'static str>,
}

impl HoldRepeat {
    /// Was the last action sent because the button stays down?
    fn is_repeating(&self) -> bool {
        self.held.is_some_and(|(_, started, last_emit)| last_emit > started)
    }

    pub(crate) fn suspend(&mut self, active: Option<&'static str>) {
        self.held = None;
        self.suppressed = active;
    }

    pub(crate) fn update(
        &mut self,
        active: Option<&'static str>,
        now: Instant,
    ) -> Option<&'static str> {
        if let Some(sup) = self.suppressed {
            if active == Some(sup) {
                return None;
            }
            self.suppressed = None;
        }
        match active {
            None => {
                self.held = None;
                None
            }
            Some(action) => match self.held {
                Some((cur, started, last_emit)) if cur == action => {
                    let held_for = now.saturating_duration_since(started);
                    if held_for >= REPEAT_INITIAL_DELAY
                        && now.saturating_duration_since(last_emit)
                            >= repeat_interval(action, held_for)
                    {
                        self.held = Some((action, started, now));
                        Some(action)
                    } else {
                        None
                    }
                }
                _ => {
                    self.held = Some((action, now, now));
                    Some(action)
                }
            },
        }
    }
}

/// A longer press belongs to the controller: that is how it is turned off.
const GUIDE_TAP: Duration = Duration::from_millis(600);

/// Recognises a short press of the Guide / PS button alone.
#[derive(Default)]
struct GuideTap {
    /// Start of the press, and whether no other button joined it
    press: Option<(Instant, bool)>,
}

impl GuideTap {
    /// Returns true once, when the button is released after a short press.
    fn update(&mut self, pad: &PadButtons, now: Instant) -> bool {
        if !pad.connected {
            self.press = None;
            return false;
        }
        if pad.guide {
            let (since, alone) = self.press.unwrap_or((now, true));
            self.press = Some((since, alone && !pad.any_besides_guide()));
            return false;
        }
        self.press
            .take()
            .is_some_and(|(since, alone)| alone && now - since <= GUIDE_TAP)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HoldStep {
    None,
    /// PS held for a moment: the game switcher
    Switcher,
    /// Held long enough: the controller vibrates
    LetGo,
    GiveDeskBack,
}

/// Longer than `GUIDE_TAP`: letting go afterwards is not a short press.
const SWITCHER_HOLD: Duration = Duration::from_millis(700);
/// Longer than any press meant for a menu.
const WAY_OUT_HOLD: Duration = Duration::from_secs(5);

struct GuidePress {
    since: Instant,
    alone: bool,
    /// Windows keeps this gesture for itself on Xbox controllers
    playstation: bool,
    switcher_shown: bool,
    /// Controllers connected at that time
    pads: usize,
    told: bool,
}

/// Guide / PS held alone. After a moment, the game switcher. Much longer, then let go: the way out of the TV
/// without any picture. An Xbox controller held a little longer turns off: the button is then never let go,
/// and nothing happens.
#[derive(Default)]
struct GuideHold {
    press: Option<GuidePress>,
}

impl GuideHold {
    fn update(&mut self, pad: &PadButtons, pads: usize, now: Instant) -> HoldStep {
        if !pad.connected {
            self.press = None;
            return HoldStep::None;
        }
        if !pad.guide {
            return match self.press.take() {
                Some(p) if p.alone && pads >= p.pads && now - p.since >= WAY_OUT_HOLD => {
                    HoldStep::GiveDeskBack
                }
                _ => HoldStep::None,
            };
        }
        let press = self.press.get_or_insert(GuidePress {
            since: now,
            alone: true,
            playstation: true,
            switcher_shown: false,
            pads,
            told: false,
        });
        press.alone &= !pad.any_besides_guide();
        press.playstation &= pad.brand == "playstation";
        let held = now - press.since;
        if !press.alone {
            return HoldStep::None;
        }
        if !press.told && held >= WAY_OUT_HOLD {
            press.told = true;
            press.switcher_shown = true;
            return HoldStep::LetGo;
        }
        if press.playstation && !press.switcher_shown && held >= SWITCHER_HOLD {
            press.switcher_shown = true;
            return HoldStep::Switcher;
        }
        HoldStep::None
    }
}

fn connected_pads() -> usize {
    XINPUT_CONNECTED_MASK.load(Ordering::Relaxed).count_ones() as usize + crate::playstation::connected()
}

/// The user did not ask for the TV: when it is not there, nothing is said and nothing moves.
fn go_to_tv_with_pad(app: &AppHandle) {
    let state = app.state::<crate::AppState>();
    let Ok(profile) = state.persisted.lock().map(|p| p.global_profile.clone()) else {
        return;
    };
    if crate::switcher::tv_sight(&profile) == crate::switcher::TvSight::Gone {
        crate::logs::info("Manette allumée, mais la télé est absente : on reste au Bureau");
        return;
    }
    crate::logs::info("Manette allumée : passage sur la télé");
    crate::wake_tv(app);
}

/// Same as closing the window of Vesper: the desk comes back, Vesper waits near the clock.
fn give_desk_back(app: AppHandle) {
    thread::spawn(move || {
        let state = app.state::<crate::AppState>();
        // On waking, the TV may just be being lit again
        for _ in 0..80 {
            if !state.transition_in_progress.load(Ordering::SeqCst) {
                break;
            }
            thread::sleep(Duration::from_millis(250));
        }
        if state.tv_mode_active.load(Ordering::SeqCst) {
            crate::logs::info("Bureau demandé à la manette (PS / Guide maintenu)");
            let _ = crate::restore_desktop_internal(&app, true);
        }
    });
}

/// What the controller asks for during a game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CreateGesture {
    Clip,
    Screenshot,
}

/// How Create / View was pressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CreatePressed {
    /// Twice quickly
    Twice,
    Held,
}

/// The gesture of the settings (`clip_gesture`): the game receives these buttons too, and may use one of them.
fn wanted_capture(gesture: &str, create: Option<CreatePressed>, sticks: bool) -> Option<CreateGesture> {
    use CreateGesture::{Clip, Screenshot};
    use CreatePressed::{Held, Twice};
    match (gesture, create) {
        ("sticks", _) if sticks => Some(Clip),
        ("sticks", Some(Held)) => Some(Screenshot),
        ("sticks", _) => None,
        ("hold", Some(Held)) => Some(Clip),
        ("hold", Some(Twice)) => Some(Screenshot),
        (_, Some(Twice)) => Some(Clip),
        (_, Some(Held)) => Some(Screenshot),
        (_, None) => None,
    }
}

/// Both sticks clicked and kept so: a single click, or two at slightly different times, belong to the game.
#[derive(Default)]
struct StickClicks {
    since: Option<Instant>,
    told: bool,
}

const STICKS_HOLD: Duration = Duration::from_millis(500);

impl StickClicks {
    fn update(&mut self, pad: &PadButtons, now: Instant) -> bool {
        if !(pad.connected && pad.l3 && pad.r3) {
            *self = Self::default();
            return false;
        }
        let since = *self.since.get_or_insert(now);
        if self.told || now - since < STICKS_HOLD {
            return false;
        }
        self.told = true;
        true
    }
}

/// Long enough not to be a press meant for the game.
const CREATE_HOLD: Duration = Duration::from_millis(900);
/// Longest press, and longest wait between two, to count as one double press.
const CREATE_TAP: Duration = Duration::from_millis(350);

struct CreatePress {
    since: Instant,
    /// No other button joined it: moving and aiming are allowed, the game goes on
    alone: bool,
    /// Nothing else at all, sticks and triggers included
    still: bool,
}

/// Recognises the gestures of the Create / View button.
#[derive(Default)]
struct CreateButton {
    held: bool,
    /// `None` once used
    press: Option<CreatePress>,
    /// End of a first short press
    tapped: Option<Instant>,
}

impl CreateButton {
    fn update(&mut self, pad: &PadButtons, now: Instant) -> Option<CreatePressed> {
        if !pad.connected {
            *self = Self::default();
            return None;
        }
        let joined = pad.any_button_besides_create();
        if joined || self.tapped.is_some_and(|end| now - end > CREATE_TAP) {
            self.tapped = None;
        }
        if !pad.create {
            self.held = false;
            if self.press.take().is_some_and(|p| p.alone && !joined && now - p.since <= CREATE_TAP) {
                self.tapped = Some(now);
            }
            return None;
        }
        if !self.held {
            self.held = true;
            if self.tapped.take().is_some() {
                return Some(CreatePressed::Twice);
            }
            self.press = Some(CreatePress { since: now, alone: true, still: true });
        }
        let press = self.press.as_mut()?;
        press.alone &= !joined;
        press.still &= !PadButtons { create: false, ..pad.clone() }.any_pressed();
        if press.still && now - press.since >= CREATE_HOLD {
            self.press = None;
            return Some(CreatePressed::Held);
        }
        None
    }

    /// Between two reads far apart, a quick press would be missed.
    fn is_busy(&self) -> bool {
        self.press.is_some() || self.tapped.is_some()
    }
}

static PLAYSTATION_LAST: AtomicBool = AtomicBool::new(false);

/// Brand of the controller last seen, for the icons shown at startup. `None` before any controller.
pub fn current_brand() -> Option<&'static str> {
    SEEN.load(Ordering::Relaxed).then(|| {
        if PLAYSTATION_LAST.load(Ordering::Relaxed) {
            "playstation"
        } else {
            "xbox"
        }
    })
}

static SEEN: AtomicBool = AtomicBool::new(false);
static XINPUT_CONNECTED_MASK: AtomicU8 = AtomicU8::new(0);
static LAST_XINPUT_SLOT: AtomicU8 = AtomicU8::new(u8::MAX);

/// Most recently used connected XInput slot (0..4), if any.
pub(crate) fn last_active_xinput_slot() -> Option<u32> {
    let mask = XINPUT_CONNECTED_MASK.load(Ordering::Relaxed);
    if mask == 0 {
        return None;
    }
    let last = LAST_XINPUT_SLOT.load(Ordering::Relaxed);
    if last < 4 && (mask & (1 << last)) != 0 {
        Some(u32::from(last))
    } else {
        Some(mask.trailing_zeros())
    }
}

/// Battery of the controller in use, or of the other brand when that one says nothing.
pub(crate) fn battery() -> Option<PadBattery> {
    let playstation = crate::playstation::battery;
    if PLAYSTATION_LAST.load(Ordering::Relaxed) {
        playstation().or_else(xbox_battery)
    } else {
        xbox_battery().or_else(playstation)
    }
}

/// A controller and its battery, for the Control Center and the alerts
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct PadLevel {
    pub id: String,
    /// "DualSense", or "DualSense 2" when there are several
    pub name: String,
    /// `None` when it is wired or says nothing
    pub battery: Option<PadBattery>,
    /// Whether `pad_turn_off` works on it
    pub can_turn_off: bool,
}

/// Every connected controller, each with its own battery.
pub(crate) fn pad_levels() -> Vec<PadLevel> {
    let playstation = crate::playstation::known_pads().into_iter().map(playstation_level);
    let mask = XINPUT_CONNECTED_MASK.load(Ordering::Relaxed);
    let xbox = (0..4u32).filter(|slot| mask & (1 << slot) != 0).map(xbox_level);
    numbered(playstation.chain(xbox).collect())
}

fn playstation_level(pad: crate::playstation::KnownPad) -> PadLevel {
    PadLevel {
        id: pad.id,
        name: pad.model.name().to_string(),
        battery: pad.battery,
        can_turn_off: pad.transport == crate::playstation::Transport::Bluetooth,
    }
}

fn xbox_level(slot: u32) -> PadLevel {
    PadLevel {
        id: format!("xinput:{slot}"),
        name: tr!("Manette Xbox"),
        battery: xbox_battery_of(slot),
        can_turn_off: false,
    }
}

/// Two controllers of the same kind are told apart by a number.
fn numbered(mut pads: Vec<PadLevel>) -> Vec<PadLevel> {
    let names: Vec<String> = pads.iter().map(|pad| pad.name.clone()).collect();
    for (i, pad) in pads.iter_mut().enumerate() {
        let same = |list: &[String]| list.iter().filter(|n| **n == names[i]).count();
        if same(&names) > 1 {
            pad.name = format!("{} {}", names[i], same(&names[..=i]));
        }
    }
    pads
}

/// Windows gives four levels, and nothing at all for a wired controller.
fn rough_battery(kind: u8, level: u8) -> Option<PadBattery> {
    const ALKALINE: u8 = 2;
    const NIMH: u8 = 3;
    let percent = match (kind, level) {
        (ALKALINE | NIMH, 0) => 5,
        (ALKALINE | NIMH, 1) => 15,
        (ALKALINE | NIMH, 2) => 60,
        (ALKALINE | NIMH, 3) => 100,
        _ => return None,
    };
    Some(PadBattery { percent, charging: false, rough: true })
}

fn xbox_battery() -> Option<PadBattery> {
    xbox_battery_of(last_active_xinput_slot()?)
}

#[cfg(windows)]
fn xbox_battery_of(slot: u32) -> Option<PadBattery> {
    use windows::Win32::UI::Input::XboxController::{
        XInputGetBatteryInformation, BATTERY_DEVTYPE_GAMEPAD, XINPUT_BATTERY_INFORMATION,
    };
    let mut info = XINPUT_BATTERY_INFORMATION::default();
    let code = unsafe { XInputGetBatteryInformation(slot, BATTERY_DEVTYPE_GAMEPAD, &mut info) };
    (code == 0).then(|| rough_battery(info.BatteryType.0, info.BatteryLevel.0)).flatten()
}

#[cfg(not(windows))]
fn xbox_battery_of(_slot: u32) -> Option<PadBattery> {
    None
}

/// Windows ignores controllers when it decides to turn the screen off.
pub(crate) fn keep_screen_awake() {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::Power::{
            SetThreadExecutionState, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED,
        };
        SetThreadExecutionState(ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED);
    }
}

const REFUSAL_REMINDER: Duration = Duration::from_secs(600);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BackgroundAction {
    None,
    OpenQuickMenu,
    WakeTv,
    RefuseTvInGame,
}

/// Decides what a background Guide/PS press or controller combo should do.
/// - PS / Guide button (and LB+RB+Menu) always opens the quick menu, both on TV and on the Desktop,
///   without switching screens.
/// - Options + Circle (`tv_combo`) switches from the Desktop to the TV (unless a game is in front).
fn decide_background_action(
    tv_active: bool,
    guide_wake_enabled: bool,
    guide_triggered: bool,
    tv_combo_triggered: bool,
    game_on_desktop: bool,
) -> BackgroundAction {
    if tv_active {
        return if guide_triggered {
            BackgroundAction::OpenQuickMenu
        } else {
            BackgroundAction::None
        };
    }
    if !guide_wake_enabled {
        return BackgroundAction::None;
    }
    if guide_triggered {
        BackgroundAction::OpenQuickMenu
    } else if tv_combo_triggered {
        if game_on_desktop {
            BackgroundAction::RefuseTvInGame
        } else {
            BackgroundAction::WakeTv
        }
    } else {
        BackgroundAction::None
    }
}

/// Does the TV switch combo, pressed away from Vesper at the desk, belong to a running game?
pub(crate) fn wake_belongs_to_game() -> bool {
    crate::play::is_playing() || crate::running_game::is_game_in_front()
}

/// Name of the message that waits for the controller
const LOST_PAD: &str = "lost-pad";
/// Pressed less than this ago, the controller was the one playing.
const PAD_IN_USE: Duration = Duration::from_secs(300);
/// A mouse that trembles once is not someone playing.
const OTHER_INPUTS: u8 = 4;

/// The controller stopped answering during a game: the message stays until it is back,
/// or until the game goes on with the keyboard and mouse.
struct LostPad {
    last_input: u32,
    checked: Option<Instant>,
    seen: u8,
}

impl LostPad {
    fn new(last_input: u32) -> Self {
        Self { last_input, checked: None, seen: 0 }
    }

    /// Looked at once per second: counts the seconds with something else than the controller.
    fn is_replaced(&mut self, last_input: u32, now: Instant) -> bool {
        if self.checked.is_some_and(|t| now - t < Duration::from_secs(1)) {
            return false;
        }
        self.checked = Some(now);
        if last_input != self.last_input {
            self.last_input = last_input;
            self.seen += 1;
        }
        self.seen >= OTHER_INPUTS
    }
}

/// Changes each time the keyboard or the mouse is used. Controllers do not count.
pub(crate) fn last_other_input() -> u32 {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
        let mut info = LASTINPUTINFO {
            cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        let _ = GetLastInputInfo(&mut info);
        info.dwTime
    }
    #[cfg(not(windows))]
    0
}

static LAST_PAD_PRESS: Mutex<Option<Instant>> = Mutex::new(None);

/// A controller can drive the mouse: Windows then believes that the mouse was used.
pub(crate) fn pad_used_within(delay: Duration) -> bool {
    LAST_PAD_PRESS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .is_some_and(|t| t.elapsed() < delay)
}

pub fn spawn_gamepad_listener(app: AppHandle) {
    #[cfg(windows)]
    crate::playstation::start();

    // Without controller, nothing can be done from the sofa: the reading starts again after a crash
    thread::spawn(move || loop {
        let app = app.clone();
        let reading = std::panic::AssertUnwindSafe(move || listen(app));
        let _ = std::panic::catch_unwind(reading);
        crate::logs::error("La lecture des manettes s’est arrêtée : elle redémarre");
        thread::sleep(Duration::from_secs(2));
    });
}

fn listen(app: AppHandle) {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }

    let started_at = Instant::now();
    let mut prev = PadButtons::default();
    let mut last_brand = "";
    let mut dir_repeat = HoldRepeat::default();
    let mut lt_hyst = TriggerHysteresis::default();
    let mut rt_hyst = TriggerHysteresis::default();
    let mut lt_repeat = HoldRepeat::default();
    let mut rt_repeat = HoldRepeat::default();
    let mut scroll_repeat = HoldRepeat::default();
    let mut west_repeat = HoldRepeat::default();
    // Some unknown pads report something else than a stick there: it must first be seen at rest
    let mut scroll_ready = false;
    let mut last_wake: Option<Instant> = None;
    let mut last_refusal: Option<Instant> = None;
    let mut last_awake: Option<Instant> = None;
    let mut guide_tap = GuideTap::default();
    let mut guide_hold = GuideHold::default();
    let mut create_button = CreateButton::default();
    let mut stick_clicks = StickClicks::default();
    let mut share_press = crate::share_button::Press::default();
    let mut last_press: Option<Instant> = None;
    let mut lost: Option<LostPad> = None;
    let mut turned_on = crate::pad_arrival::Watch::new(started_at);
    let mut tested: Option<crate::pad_test::PadState> = None;

    loop {
        let fg = is_vesper_foreground() || crate::launch::pad_is_ours();
        // Poll fast (12ms) when Vesper is focused, gently (45ms) when sleeping in background tray
        let fast = fg || create_button.is_busy() || share_press.is_busy();
        thread::sleep(Duration::from_millis(if fast { 12 } else { 45 }));

        let fg = is_vesper_foreground() || crate::launch::pad_is_ours();
        let cur = poll_all_controllers();
        let brand = if cur.brand.is_empty() {
            "xbox"
        } else {
            cur.brand
        };
        let now = Instant::now();

        let guide_tapped = guide_tap.update(&cur, now);
        let create_pressed = create_button.update(&cur, now);
        let sticks_clicked = stick_clicks.update(&cur, now);
        let share_gesture = share_press.update(&crate::share_button::changes(), now);
        let lt_on = lt_hyst.update(cur.lt, cur.connected);
        let rt_on = rt_hyst.update(cur.rt, cur.connected);

        let active_dir = if cur.left {
            Some("left")
        } else if cur.right {
            Some("right")
        } else if cur.up {
            Some("up")
        } else if cur.down {
            Some("down")
        } else {
            None
        };

        scroll_ready = cur.connected && (scroll_ready || cur.ry.abs() < STICK_REST);
        let active_scroll = if scroll_ready {
            scroll_action(cur.rx, cur.ry)
        } else {
            None
        };
        let l3 = stick_click(cur.l3, cur.lx, cur.ly);
        let r3 = stick_click(cur.r3, cur.rx, cur.ry);

        if cur.connected && (cur.any_pressed() || !prev.connected) {
            PLAYSTATION_LAST.store(brand == "playstation", Ordering::Relaxed);
            SEEN.store(true, Ordering::Relaxed);
        }

        if started_at.elapsed() >= Duration::from_secs(3) {
            if cur.connected && !prev.connected {
                let title = if lost.is_some() { tr!("Manette de retour") } else { tr!("Manette connectée") };
                let mut detail = if brand == "playstation" {
                    tr!("Manette PlayStation")
                } else {
                    tr!("Manette Xbox")
                };
                if let Some(level) = battery().map(|b| b.text()) {
                    detail.push_str(&format!(" · {level}"));
                }
                // Before the answer: closing hides the window a moment later, unless a message came
                if lost.take().is_some() {
                    crate::overlay::close(&app, LOST_PAD);
                }
                crate::overlay::notify(
                    &app,
                    crate::overlay::OverlayNotification::new("pad", title)
                        .body(detail)
                        .sound("padConnect")
                        .duration_ms(3800),
                );
            } else if !cur.connected && prev.connected {
                let told = crate::overlay::OverlayNotification::new("pad", tr!("Manette déconnectée"))
                    .sound("padDisconnect");
                // Whoever plays with the keyboard has no use for it
                let needed = !fg
                    && crate::play::is_playing()
                    && last_press.is_some_and(|t| t.elapsed() < PAD_IN_USE);
                if needed {
                    lost = Some(LostPad::new(last_other_input()));
                    crate::overlay::notify(
                        &app,
                        told.body(tr!("Rallumez-la ou branchez-la pour continuer")).until_closed(LOST_PAD),
                    );
                } else {
                    crate::overlay::notify(&app, told.body(tr!("Rebranchez ou rallumez la manette")).duration_ms(4000));
                }
            }
        }
        if cur.any_pressed() {
            last_press = Some(now);
            *LAST_PAD_PRESS.lock().unwrap_or_else(|e| e.into_inner()) = Some(now);
        }
        if lost.as_mut().is_some_and(|l| {
            cur.connected || !crate::play::is_playing() || l.is_replaced(last_other_input(), now)
        }) {
            lost = None;
            crate::overlay::close(&app, LOST_PAD);
        }
        // The menu is about to cover the game: its last picture is now
        if !fg && cur.guide && !prev.guide {
            crate::moments::take_before_menu(&app);
        }

        let state = app.state::<crate::AppState>();
        let tv_active = state.tv_mode_active.load(Ordering::SeqCst);
        let pads = connected_pads();
        let hold_step = guide_hold.update(&cur, pads, now);
        match hold_step {
            HoldStep::LetGo if tv_active => crate::haptics::signal(Haptic::Error),
            HoldStep::GiveDeskBack if tv_active => give_desk_back(app.clone()),
            _ => {}
        }
        if (fg || tv_active)
            && cur.any_pressed()
            && last_awake.is_none_or(|t| t.elapsed() >= Duration::from_secs(20))
        {
            last_awake = Some(now);
            keep_screen_awake();
        }

        let (guide_wake_enabled, no_tv_mode, hold_switcher, tv_on_pad, clip_gesture) = state
            .persisted
            .lock()
            .map(|p| {
                (
                    p.global_profile.guide_wake_enabled,
                    p.global_profile.desktop_only || p.global_profile.handheld_mode,
                    p.global_profile.guide_hold_switcher,
                    p.global_profile.tv_on_pad,
                    p.global_profile.clip_gesture.clone(),
                )
            })
            .unwrap_or((true, false, true, false, String::new()));
        let guide_held = hold_switcher && hold_step == HoldStep::Switcher;

        // A controller kind unknown to `connected_pads` is only seen in `cur`
        if turned_on.update(pads.max(usize::from(cur.connected)), tv_active, now) && tv_on_pad {
            let arrival = turned_on.arrival(
                now,
                crate::pad_arrival::Surroundings {
                    on_tv: tv_active,
                    no_tv_mode,
                    switching: state.transition_in_progress.load(Ordering::SeqCst),
                    screen_taken: crate::play::is_playing()
                        || crate::running_game::is_app_filling_screen(),
                },
            );
            match arrival {
                Ok(()) => {
                    turned_on.went(now);
                    last_wake = Some(now);
                    let app = app.clone();
                    thread::spawn(move || go_to_tv_with_pad(&app));
                }
                Err(why) => crate::logs::info(format!("Manette allumée, on reste au Bureau ({why:?})")),
            }
        }

        // Only from the desk: in TV, desktop-only or handheld mode these buttons do not switch to TV
        let tv_combo = !tv_active && !no_tv_mode && cur.tv_combo() && !prev.tv_combo();

        if !fg {
            if let Some(gesture) = share_gesture.or_else(|| wanted_capture(&clip_gesture, create_pressed, sticks_clicked)) {
                crate::capture_in_game(&app, gesture, crate::CaptureKey::Pad);
            }
            // Background standby mode:
            // - Xbox Guide / PS button (and LB+RB+Menu when idle) opens the quick menu on TV or Desktop.
            // - Options+Circle (`tv_combo`) switches from Desktop to TV when no game is running.
            let idle = state.watchdog.phase() == crate::switcher::WatchdogPhase::Idle;
            let guide_triggered =
                guide_tapped || guide_held || (idle && cur.wake_combo() && !prev.wake_combo());
            let tv_combo_triggered = idle && tv_combo;
            if (guide_triggered || tv_combo_triggered)
                && last_wake.is_none_or(|t| t.elapsed() >= Duration::from_secs(1))
            {
                let action = decide_background_action(
                    tv_active,
                    guide_wake_enabled,
                    guide_triggered,
                    tv_combo_triggered,
                    !tv_active && tv_combo_triggered && wake_belongs_to_game(),
                );
                if action != BackgroundAction::None {
                    last_wake = Some(now);
                }
                match action {
                    BackgroundAction::None => {}
                    BackgroundAction::OpenQuickMenu if guide_held => {
                        crate::haptics::signal(Haptic::Confirm);
                        crate::open_quick_menu(&app, Some("switcher"));
                    }
                    BackgroundAction::OpenQuickMenu => crate::open_quick_menu(&app, None),
                    BackgroundAction::RefuseTvInGame => {
                        crate::logs::info("Réveil à la manette ignoré : un jeu est en cours sur le Bureau");
                        // The combo also serves the game: told once, not at every press
                        if last_refusal.is_none_or(|t| t.elapsed() >= REFUSAL_REMINDER) {
                            last_refusal = Some(now);
                            crate::volume::notify(false);
                            crate::overlay::notify(
                                &app,
                                crate::overlay::OverlayNotification::new("tv", tr!("Mode Télé ignoré"))
                                    .body(tr!("Un jeu tourne sur le Bureau · Ctrl+Alt+T pour forcer"))
                                    .duration_ms(4200),
                            );
                        }
                    }
                    BackgroundAction::WakeTv => {
                        // Takes seconds: the controller must still be read meanwhile
                        let app = app.clone();
                        thread::spawn(move || {
                            crate::wake_tv(&app);
                        });
                    }
                }
            }
            prev = cur;
            dir_repeat.suspend(active_dir);
            lt_repeat.suspend(lt_on.then_some("lt"));
            rt_repeat.suspend(rt_on.then_some("rt"));
            scroll_repeat.suspend(active_scroll);
            west_repeat.suspend(prev.west.then_some("west"));
            continue;
        }

        // The buttons only show themselves. Those still held at the end stay quiet: `prev` knows them
        if crate::pad_test::is_on(now) && is_vesper_foreground() {
            let told = crate::pad_test::PadState::from(&cur);
            if tested.as_ref() != Some(&told) {
                let _ = app.emit("vesper://pad-state", told.clone());
                tested = Some(told);
            }
            prev = cur;
            dir_repeat.suspend(active_dir);
            lt_repeat.suspend(lt_on.then_some("lt"));
            rt_repeat.suspend(rt_on.then_some("rt"));
            scroll_repeat.suspend(active_scroll);
            west_repeat.suspend(prev.west.then_some("west"));
            continue;
        }
        tested = None;

        // Vesper already open in its window on the desk
        if tv_combo
            && is_vesper_foreground()
            && last_wake.is_none_or(|t| t.elapsed() >= Duration::from_secs(1))
        {
            last_wake = Some(now);
            let app = app.clone();
            thread::spawn(move || crate::wake_tv(&app));
            prev = cur;
            continue;
        }

        if cur.connected && brand != last_brand && (cur.any_pressed() || !prev.connected) {
            last_brand = brand;
            let _ = app.emit(
                "vesper://pad",
                PadEventPayload {
                    action: "connected".to_string(),
                    brand: brand.to_string(),
                    repeat: false,
                },
            );
        }

        if guide_held {
            crate::haptics::signal(Haptic::Confirm);
        }
        let actions: [(&str, bool, bool); 11] = [
            ("confirm", cur.confirm, prev.confirm),
            ("cancel", cur.cancel, prev.cancel),
            ("north", cur.north, prev.north),
            ("lb", cur.lb, prev.lb),
            ("rb", cur.rb, prev.rb),
            ("create", cur.create, prev.create),
            ("menu", cur.menu, prev.menu),
            ("guide", guide_tapped, false),
            ("guide_hold", guide_held, false),
            ("l3", l3, prev.l3),
            ("r3", r3, prev.r3),
        ];

        // Holding confirm starts moving a game: the page has to know when it is let go
        let released = [
            ("confirm_up", cur.confirm, prev.confirm),
            ("cancel_up", cur.cancel, prev.cancel),
        ];
        for (name, now_on, was_on) in released {
            if was_on && !now_on {
                let _ = app.emit(
                    "vesper://pad",
                    PadEventPayload {
                        action: name.to_string(),
                        brand: brand.to_string(),
                        repeat: false,
                    },
                );
            }
        }

        for (name, now_on, was_on) in actions {
            if now_on && !was_on {
                last_brand = brand;
                let _ = app.emit(
                    "vesper://pad",
                    PadEventPayload {
                        action: name.to_string(),
                        brand: brand.to_string(),
                        repeat: false,
                    },
                );
            }
        }

        for (action, repeat) in [
            (dir_repeat.update(active_dir, now), dir_repeat.is_repeating()),
            (lt_repeat.update(lt_on.then_some("lt"), now), lt_repeat.is_repeating()),
            (rt_repeat.update(rt_on.then_some("rt"), now), rt_repeat.is_repeating()),
            (scroll_repeat.update(active_scroll, now), scroll_repeat.is_repeating()),
            (west_repeat.update(cur.west.then_some("west"), now), west_repeat.is_repeating()),
        ]
        .into_iter()
        .filter_map(|(action, repeat)| Some((action?, repeat)))
        {
            last_brand = brand;
            let _ = app.emit(
                "vesper://pad",
                PadEventPayload {
                    action: action.to_string(),
                    brand: brand.to_string(),
                    repeat,
                },
            );
        }

        prev = cur;
    }
}

#[cfg(windows)]
pub(crate) fn is_vesper_foreground() -> bool {
    if crate::pointer::is_dialog_active() {
        return false;
    }
    use windows::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
    };
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return false;
        }
        let mut fg_pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut fg_pid));
        if fg_pid != std::process::id() {
            return false;
        }
        if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
            return false;
        }
        !crate::running_game::is_covered_by_other_window(hwnd.0 as isize)
    }
}

#[cfg(not(windows))]
pub(crate) fn is_vesper_foreground() -> bool {
    true
}

#[cfg(windows)]
pub(crate) fn poll_all_controllers() -> PadButtons {
    let mut combined = PadButtons::default();

    let xinput = poll_xinput();
    combined.merge(&xinput);

    let wgi_pad = poll_wgi_gamepad();
    combined.merge(&wgi_pad);

    // Direct HID first: the paths below only serve Sony pads that could not be opened
    let ps_pad = crate::playstation::poll();
    combined.merge(&ps_pad);

    let raw_pad = poll_wgi_raw(ps_pad.connected);
    combined.merge(&raw_pad);

    combined
}

#[cfg(not(windows))]
pub(crate) fn poll_all_controllers() -> PadButtons {
    PadButtons::default()
}

/// Calls XInputGetStateEx (ordinal 100 in xinput1_4.dll) when available to read the real Xbox Guide button (0x0400).
#[cfg(windows)]
fn xinput_get_state_ex(
    slot: u32,
    st: &mut windows::Win32::UI::Input::XboxController::XINPUT_STATE,
) -> u32 {
    use std::sync::OnceLock;
    use windows::core::{PCSTR, PCWSTR};
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    use windows::Win32::UI::Input::XboxController::{XInputGetState, XINPUT_STATE};

    type XInputGetStateExFn = unsafe extern "system" fn(u32, *mut XINPUT_STATE) -> u32;
    static FN_EX: OnceLock<Option<XInputGetStateExFn>> = OnceLock::new();

    let func = *FN_EX.get_or_init(|| unsafe {
        let dll: Vec<u16> = "xinput1_4.dll\0".encode_utf16().collect();
        let hmod = LoadLibraryW(PCWSTR(dll.as_ptr())).ok()?;
        let proc = GetProcAddress(hmod, PCSTR(100 as *const u8))?;
        Some(std::mem::transmute::<
            unsafe extern "system" fn() -> isize,
            XInputGetStateExFn,
        >(proc))
    });

    unsafe {
        if let Some(f) = func {
            f(slot, st as *mut XINPUT_STATE)
        } else {
            XInputGetState(slot, st)
        }
    }
}

#[cfg(windows)]
fn normalize_i16_axis(v: i16) -> f32 {
    if v >= 0 {
        f32::from(v) / 32767.0
    } else {
        f32::from(v) / 32768.0
    }
}

#[cfg(windows)]
fn poll_xinput() -> PadButtons {
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::UI::Input::XboxController::{
        XINPUT_GAMEPAD_A, XINPUT_GAMEPAD_B, XINPUT_GAMEPAD_BACK, XINPUT_GAMEPAD_DPAD_DOWN,
        XINPUT_GAMEPAD_DPAD_LEFT, XINPUT_GAMEPAD_DPAD_RIGHT, XINPUT_GAMEPAD_DPAD_UP,
        XINPUT_GAMEPAD_LEFT_SHOULDER, XINPUT_GAMEPAD_LEFT_THUMB, XINPUT_GAMEPAD_RIGHT_SHOULDER,
        XINPUT_GAMEPAD_RIGHT_THUMB, XINPUT_GAMEPAD_START,
        XINPUT_GAMEPAD_X, XINPUT_GAMEPAD_Y, XINPUT_STATE,
    };

    const XINPUT_GAMEPAD_GUIDE: u16 = 0x0400;
    const DEADZONE: i16 = 16500;
    let mut out = PadButtons::default();
    let mut mask: u8 = 0;

    for slot in 0..4u32 {
        let mut st = XINPUT_STATE::default();
        if xinput_get_state_ex(slot, &mut st) != ERROR_SUCCESS.0 {
            continue;
        }
        mask |= 1 << slot;
        let b = st.Gamepad.wButtons;
        let lx = st.Gamepad.sThumbLX;
        let ly = st.Gamepad.sThumbLY;
        let dpad_up = (b & XINPUT_GAMEPAD_DPAD_UP).0 != 0;
        let dpad_down = (b & XINPUT_GAMEPAD_DPAD_DOWN).0 != 0;
        let dpad_left = (b & XINPUT_GAMEPAD_DPAD_LEFT).0 != 0;
        let dpad_right = (b & XINPUT_GAMEPAD_DPAD_RIGHT).0 != 0;

        let slot_pad = PadButtons {
            connected: true,
            brand: "xbox",
            confirm: (b & XINPUT_GAMEPAD_A).0 != 0,
            cancel: (b & XINPUT_GAMEPAD_B).0 != 0,
            west: (b & XINPUT_GAMEPAD_X).0 != 0,
            north: (b & XINPUT_GAMEPAD_Y).0 != 0,
            lb: (b & XINPUT_GAMEPAD_LEFT_SHOULDER).0 != 0,
            rb: (b & XINPUT_GAMEPAD_RIGHT_SHOULDER).0 != 0,
            create: (b & XINPUT_GAMEPAD_BACK).0 != 0,
            menu: (b & XINPUT_GAMEPAD_START).0 != 0,
            guide: (b.0 & XINPUT_GAMEPAD_GUIDE) != 0,
            l3: (b & XINPUT_GAMEPAD_LEFT_THUMB).0 != 0,
            r3: (b & XINPUT_GAMEPAD_RIGHT_THUMB).0 != 0,
            dpad_up,
            dpad_down,
            dpad_left,
            dpad_right,
            up: dpad_up || ly > DEADZONE,
            down: dpad_down || ly < -DEADZONE,
            left: dpad_left || lx < -DEADZONE,
            right: dpad_right || lx > DEADZONE,
            lx: normalize_i16_axis(lx),
            ly: normalize_i16_axis(ly),
            rx: normalize_i16_axis(st.Gamepad.sThumbRX),
            ry: normalize_i16_axis(st.Gamepad.sThumbRY),
            lt: f32::from(st.Gamepad.bLeftTrigger) / 255.0,
            rt: f32::from(st.Gamepad.bRightTrigger) / 255.0,
            touchpad: None,
            mute: None,
        };
        if slot_pad.any_pressed() {
            LAST_XINPUT_SLOT.store(slot as u8, Ordering::Relaxed);
        }
        out.merge(&slot_pad);
    }

    XINPUT_CONNECTED_MASK.store(mask, Ordering::Relaxed);
    if mask == 0 {
        LAST_XINPUT_SLOT.store(u8::MAX, Ordering::Relaxed);
    }
    out
}

#[cfg(windows)]
fn poll_wgi_gamepad() -> PadButtons {
    use windows::Gaming::Input::{Gamepad, GamepadButtons};

    let mut out = PadButtons::default();
    let Ok(pads) = Gamepad::Gamepads() else {
        return out;
    };
    let count = pads.Size().unwrap_or(0);
    for i in 0..count {
        let Ok(pad) = pads.GetAt(i) else {
            continue;
        };
        let Ok(reading) = pad.GetCurrentReading() else {
            continue;
        };
        let b = reading.Buttons;
        let dpad_up = (b & GamepadButtons::DPadUp) != GamepadButtons::None;
        let dpad_down = (b & GamepadButtons::DPadDown) != GamepadButtons::None;
        let dpad_left = (b & GamepadButtons::DPadLeft) != GamepadButtons::None;
        let dpad_right = (b & GamepadButtons::DPadRight) != GamepadButtons::None;
        let gp = PadButtons {
            connected: true,
            brand: "xbox",
            confirm: (b & GamepadButtons::A) != GamepadButtons::None,
            cancel: (b & GamepadButtons::B) != GamepadButtons::None,
            west: (b & GamepadButtons::X) != GamepadButtons::None,
            north: (b & GamepadButtons::Y) != GamepadButtons::None,
            lb: (b & GamepadButtons::LeftShoulder) != GamepadButtons::None,
            rb: (b & GamepadButtons::RightShoulder) != GamepadButtons::None,
            create: (b & GamepadButtons::View) != GamepadButtons::None,
            menu: (b & GamepadButtons::Menu) != GamepadButtons::None,
            guide: false,
            l3: (b & GamepadButtons::LeftThumbstick) != GamepadButtons::None,
            r3: (b & GamepadButtons::RightThumbstick) != GamepadButtons::None,
            dpad_up,
            dpad_down,
            dpad_left,
            dpad_right,
            up: dpad_up || reading.LeftThumbstickY > 0.52,
            down: dpad_down || reading.LeftThumbstickY < -0.52,
            left: dpad_left || reading.LeftThumbstickX < -0.52,
            right: dpad_right || reading.LeftThumbstickX > 0.52,
            lx: (reading.LeftThumbstickX as f32).clamp(-1.0, 1.0),
            ly: (reading.LeftThumbstickY as f32).clamp(-1.0, 1.0),
            rx: (reading.RightThumbstickX as f32).clamp(-1.0, 1.0),
            ry: (reading.RightThumbstickY as f32).clamp(-1.0, 1.0),
            lt: (reading.LeftTrigger as f32).clamp(0.0, 1.0),
            rt: (reading.RightTrigger as f32).clamp(0.0, 1.0),
            touchpad: None,
            mute: None,
        };
        out.merge(&gp);
    }
    out
}

#[cfg(windows)]
fn poll_wgi_raw(skip_sony: bool) -> PadButtons {
    use windows::Gaming::Input::{GameControllerSwitchPosition, Gamepad, RawGameController};

    let mut out = PadButtons::default();
    let Ok(raws) = RawGameController::RawGameControllers() else {
        return out;
    };
    let count = raws.Size().unwrap_or(0);
    for i in 0..count {
        let Ok(raw) = raws.GetAt(i) else {
            continue;
        };
        let vid = raw.HardwareVendorId().unwrap_or(0);

        if vid == 0x054C && skip_sony {
            continue;
        }
        if vid != 0x054C {
            if let Ok(gp) = Gamepad::FromGameController(&raw) {
                if gp.GetCurrentReading().is_ok() {
                    continue;
                }
            }
        }

        let btn_len = raw.ButtonCount().unwrap_or(0) as usize;
        let sw_len = raw.SwitchCount().unwrap_or(0) as usize;
        let ax_len = raw.AxisCount().unwrap_or(0) as usize;
        if btn_len < 4 {
            continue;
        }

        let mut btns = vec![false; btn_len];
        let mut sws = vec![GameControllerSwitchPosition::Center; sw_len];
        let mut axes = vec![0.5f64; ax_len];

        // A zero timestamp means that nothing was ever received: a listed but silent controller must
        // neither count as connected nor be read as "all axes at 0"
        if !matches!(raw.GetCurrentReading(&mut btns, &mut sws, &mut axes), Ok(ts) if ts > 0) {
            continue;
        }

        let mut pad = PadButtons {
            connected: true,
            ..Default::default()
        };
        if vid == 0x054C {
            pad.brand = "playstation";
            pad.west = *btns.first().unwrap_or(&false);
            pad.confirm = *btns.get(1).unwrap_or(&false);
            pad.cancel = *btns.get(2).unwrap_or(&false);
            pad.north = *btns.get(3).unwrap_or(&false);
            pad.lb = *btns.get(4).unwrap_or(&false);
            pad.rb = *btns.get(5).unwrap_or(&false);
            pad.lt = if *btns.get(6).unwrap_or(&false) {
                1.0
            } else {
                0.0
            };
            pad.rt = if *btns.get(7).unwrap_or(&false) {
                1.0
            } else {
                0.0
            };
            pad.create = *btns.get(8).unwrap_or(&false);
            pad.menu = *btns.get(9).unwrap_or(&false);
            pad.guide = *btns.get(12).unwrap_or(&false);
            pad.l3 = *btns.get(10).unwrap_or(&false);
            pad.r3 = *btns.get(11).unwrap_or(&false);
        } else if vid == 0x057E {
            pad.brand = "xbox";
            pad.cancel = *btns.first().unwrap_or(&false);
            pad.confirm = *btns.get(1).unwrap_or(&false);
            pad.west = *btns.get(2).unwrap_or(&false);
            pad.north = *btns.get(3).unwrap_or(&false);
            pad.lb = *btns.get(4).unwrap_or(&false);
            pad.rb = *btns.get(5).unwrap_or(&false);
            pad.lt = if *btns.get(6).unwrap_or(&false) {
                1.0
            } else {
                0.0
            };
            pad.rt = if *btns.get(7).unwrap_or(&false) {
                1.0
            } else {
                0.0
            };
            pad.create = *btns.get(8).unwrap_or(&false);
            pad.menu = *btns.get(9).unwrap_or(&false);
            pad.guide = *btns.get(12).unwrap_or(&false);
            pad.l3 = *btns.get(10).unwrap_or(&false);
            pad.r3 = *btns.get(11).unwrap_or(&false);
        } else {
            pad.brand = "xbox";
            pad.confirm = *btns.first().unwrap_or(&false);
            pad.cancel = *btns.get(1).unwrap_or(&false);
            pad.west = *btns.get(2).unwrap_or(&false);
            pad.north = *btns.get(3).unwrap_or(&false);
            pad.lb = *btns.get(4).unwrap_or(&false);
            pad.rb = *btns.get(5).unwrap_or(&false);
            pad.create = *btns.get(6).unwrap_or(&false);
            pad.menu = *btns.get(7).unwrap_or(&false);
            pad.l3 = *btns.get(8).unwrap_or(&false);
            pad.r3 = *btns.get(9).unwrap_or(&false);
        }

        if let Some(&hat) = sws.first() {
            pad.dpad_up = matches!(
                hat,
                GameControllerSwitchPosition::Up
                    | GameControllerSwitchPosition::UpLeft
                    | GameControllerSwitchPosition::UpRight
            );
            pad.dpad_down = matches!(
                hat,
                GameControllerSwitchPosition::Down
                    | GameControllerSwitchPosition::DownLeft
                    | GameControllerSwitchPosition::DownRight
            );
            pad.dpad_left = matches!(
                hat,
                GameControllerSwitchPosition::Left
                    | GameControllerSwitchPosition::UpLeft
                    | GameControllerSwitchPosition::DownLeft
            );
            pad.dpad_right = matches!(
                hat,
                GameControllerSwitchPosition::Right
                    | GameControllerSwitchPosition::UpRight
                    | GameControllerSwitchPosition::DownRight
            );
            pad.up = pad.dpad_up;
            pad.down = pad.dpad_down;
            pad.left = pad.dpad_left;
            pad.right = pad.dpad_right;
        }

        if axes.len() >= 2 {
            let ax_x = axes[0];
            let ax_y = axes[1];
            pad.lx = ((ax_x - 0.5) * 2.0).clamp(-1.0, 1.0) as f32;
            pad.ly = -(((ax_y - 0.5) * 2.0).clamp(-1.0, 1.0) as f32);
            pad.left |= ax_x < 0.23;
            pad.right |= ax_x > 0.77;
            pad.up |= ax_y < 0.23;
            pad.down |= ax_y > 0.77;
        }
        if axes.len() >= 4 {
            pad.rx = ((axes[2] - 0.5) * 2.0).clamp(-1.0, 1.0) as f32;
            pad.ry = -(((axes[3] - 0.5) * 2.0).clamp(-1.0, 1.0) as f32);
        }
        out.merge(&pad);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn two_controllers_of_the_same_kind_get_a_number() {
        let pad = |id: &str, name: &str| PadLevel { id: id.into(), name: name.into(), battery: None, can_turn_off: false };
        let named = |pads| numbered(pads).into_iter().map(|p| p.name).collect::<Vec<_>>();
        assert_eq!(named(vec![pad("a", "DualSense"), pad("b", "Manette Xbox")]), ["DualSense", "Manette Xbox"]);
        assert_eq!(
            named(vec![pad("a", "DualSense"), pad("b", "DualSense"), pad("c", "Manette Xbox")]),
            ["DualSense 1", "DualSense 2", "Manette Xbox"]
        );
    }


    #[test]
    fn only_a_wireless_playstation_controller_can_be_turned_off() {
        use crate::playstation::{KnownPad, Model, Transport};
        let pad = |transport| playstation_level(KnownPad { id: "a".into(), model: Model::DualSense, transport, battery: None });
        assert!(pad(Transport::Bluetooth).can_turn_off);
        assert!(!pad(Transport::Usb).can_turn_off, "it is powered by the cable");
        assert!(!xbox_level(0).can_turn_off, "nor the built-in one of a handheld");
    }

    #[test]
    fn an_xbox_controller_gives_a_rough_level_unless_it_is_wired() {
        let percent = |kind, level| rough_battery(kind, level).map(|b| b.percent);
        assert_eq!([0, 1, 2, 3].map(|level| percent(2, level)), [Some(5), Some(15), Some(60), Some(100)]);
        assert_eq!(percent(3, 1), Some(15), "rechargeable batteries");
        assert_eq!(percent(0, 0), None, "disconnected");
        assert_eq!(percent(1, 3), None, "wired");
        assert_eq!(percent(255, 0), None, "unknown, just after it connects");
        assert!(rough_battery(2, 2).unwrap().rough);
    }

    #[test]
    fn a_lost_controller_is_waited_for_unless_the_keyboard_plays() {
        let t = Instant::now();
        let at = |s: u64| t + Duration::from_secs(s);
        let mut lost = LostPad::new(7);
        assert!((0..60).all(|s| !lost.is_replaced(7, at(s))), "personne ne touche à rien");
        assert!(!lost.is_replaced(8, at(60)), "une souris qui bouge une fois");
        assert!(!lost.is_replaced(9, at(60)), "pas deux fois dans la même seconde");
        assert!(!lost.is_replaced(9, at(61)));
        assert!(!lost.is_replaced(10, at(62)));
        assert!(lost.is_replaced(11, at(63)));
    }

    fn pad(guide: bool, other: bool) -> PadButtons {
        PadButtons {
            connected: true,
            guide,
            lb: other,
            ..Default::default()
        }
    }

    /// The old `joyGetPosEx` left 9 handles behind at each call, i.e. millions per day.
    #[test]
    #[cfg(windows)]
    fn reading_the_controllers_leaks_no_handle() {
        use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessHandleCount};
        let handles = || {
            let mut count = 0;
            unsafe { GetProcessHandleCount(GetCurrentProcess(), &mut count) }.unwrap();
            count
        };
        for _ in 0..5 {
            poll_all_controllers();
        }
        let before = handles();
        for _ in 0..300 {
            poll_all_controllers();
        }
        // The other tests, in parallel, open and close a few of their own
        assert!(handles() < before + 200, "{before} -> {}", handles());
    }

    /// Plays the presses of a controller read every 15 ms, and gives what was recognised.
    fn create_gestures(steps: &[(u64, PadButtons)]) -> Vec<CreatePressed> {
        let start = Instant::now();
        let mut button = CreateButton::default();
        let mut seen = Vec::new();
        let mut at = 0;
        for (lasts, pad) in steps {
            let end = at + lasts;
            while at < end {
                seen.extend(button.update(pad, start + Duration::from_millis(at)));
                at += 15;
            }
        }
        seen
    }

    fn create_down() -> PadButtons {
        PadButtons { connected: true, create: true, ..Default::default() }
    }

    fn all_up() -> PadButtons {
        PadButtons { connected: true, ..Default::default() }
    }

    #[test]
    fn two_quick_presses_of_create_keep_a_clip() {
        use CreatePressed::Twice;
        let double = [(90, create_down()), (90, all_up()), (90, create_down()), (600, all_up())];
        assert_eq!(create_gestures(&double), [Twice]);
        // The second press may last: it is still one clip, and no picture
        let long_end = [(90, create_down()), (90, all_up()), (2000, create_down())];
        assert_eq!(create_gestures(&long_end), [Twice]);
        // A third press does not make a second clip
        let triple = [(90, create_down()), (90, all_up()), (90, create_down()), (90, all_up()), (90, create_down()), (600, all_up())];
        assert_eq!(create_gestures(&triple), [Twice]);
    }

    #[test]
    fn playing_goes_on_during_the_two_presses() {
        let moving = |create| PadButtons { create, up: true, ly: 1.0, rt: 1.0, ..all_up() };
        let double = [(90, moving(true)), (90, moving(false)), (90, moving(true)), (600, moving(false))];
        assert_eq!(create_gestures(&double), [CreatePressed::Twice]);
    }

    #[test]
    fn slow_or_joined_presses_of_create_belong_to_the_game() {
        // A map opened, then closed
        let slow = [(90, create_down()), (900, all_up()), (90, create_down()), (600, all_up())];
        assert!(create_gestures(&slow).is_empty());
        let first_is_long = [(600, create_down()), (90, all_up()), (90, create_down()), (600, all_up())];
        assert!(create_gestures(&first_is_long).is_empty());
        let other = PadButtons { confirm: true, ..all_up() };
        let between = [(90, create_down()), (60, other.clone()), (30, all_up()), (90, create_down()), (600, all_up())];
        assert!(create_gestures(&between).is_empty());
        let together = PadButtons { confirm: true, ..create_down() };
        let joined = [(90, together.clone()), (90, all_up()), (90, create_down()), (600, all_up())];
        assert!(create_gestures(&joined).is_empty());
        assert!(create_gestures(&[(300, create_down()), (60, together), (2000, create_down())]).is_empty());
        // Turned off between the two
        let lost = [(90, create_down()), (90, PadButtons::default()), (90, create_down()), (600, all_up())];
        assert!(create_gestures(&lost).is_empty());
    }

    #[test]
    fn the_gesture_of_the_settings_decides_what_is_kept() {
        use CreateGesture::{Clip, Screenshot};
        use CreatePressed::{Held, Twice};
        for (gesture, twice, held) in [("double", Some(Clip), Some(Screenshot)), ("hold", Some(Screenshot), Some(Clip)), ("sticks", None, Some(Screenshot))] {
            assert_eq!(wanted_capture(gesture, Some(Twice), false), twice, "{gesture}");
            assert_eq!(wanted_capture(gesture, Some(Held), false), held, "{gesture}");
            assert_eq!(wanted_capture(gesture, None, false), None, "{gesture}");
        }
        assert_eq!(wanted_capture("sticks", None, true), Some(Clip));
        // Clicked sticks belong to the game unless they were chosen
        assert_eq!(wanted_capture("double", None, true), None);
        // A profile of a later version
        assert_eq!(wanted_capture("???", Some(Twice), false), Some(Clip));
    }

    #[test]
    fn both_sticks_kept_clicked_count_once() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let both = PadButtons { l3: true, r3: true, ly: 1.0, up: true, ..all_up() };
        let mut clicks = StickClicks::default();
        assert!(!clicks.update(&both, at(0)));
        assert!(!clicks.update(&both, at(300)));
        assert!(clicks.update(&both, at(500)));
        assert!(!clicks.update(&both, at(3000)), "one clip only");
        assert!(!clicks.update(&PadButtons { l3: true, ..all_up() }, at(3100)));
        assert!(!clicks.update(&both, at(3200)), "counted from the start again");
        assert!(clicks.update(&both, at(3700)));
    }

    #[test]
    fn create_held_alone_takes_one_picture() {
        assert_eq!(create_gestures(&[(3000, create_down()), (600, all_up())]), [CreatePressed::Held]);
        assert!(create_gestures(&[(800, create_down()), (600, all_up())]).is_empty());
        let moving = PadButtons { left: true, ..create_down() };
        assert!(create_gestures(&[(3000, moving)]).is_empty());
    }

    #[test]
    fn only_a_short_press_of_the_guide_button_alone_counts() {
        let t = Instant::now();
        let at = |ms| t + Duration::from_millis(ms);

        let mut tap = GuideTap::default();
        assert!(!tap.update(&pad(true, false), at(0)));
        assert!(!tap.update(&pad(true, false), at(200)));
        assert!(tap.update(&pad(false, false), at(250)));
        assert!(!tap.update(&pad(false, false), at(260)), "once per press");

        // Held to turn the controller off
        tap.update(&pad(true, false), at(1000));
        assert!(!tap.update(&pad(false, false), at(4000)));

        // Turned off while held: not a release
        tap.update(&pad(true, false), at(5000));
        assert!(!tap.update(&PadButtons::default(), at(5100)));
        assert!(!tap.update(&pad(false, false), at(5200)));

        // With another button, even one released first
        tap.update(&pad(true, true), at(6000));
        tap.update(&pad(true, false), at(6100));
        assert!(!tap.update(&pad(false, false), at(6200)));

        // Slight analog drift does not prevent a PS tap
        let drifty = PadButtons {
            connected: true,
            guide: true,
            lx: 0.08,
            ly: -0.06,
            lt: 0.1,
            ..Default::default()
        };
        tap.update(&drifty, at(7000));
        assert!(tap.update(&pad(false, false), at(7150)));
    }

    #[test]
    fn holding_guide_five_seconds_then_letting_go_is_the_way_out() {
        let pad = |guide, confirm| PadButtons { connected: true, guide, confirm, ..Default::default() };
        let t = Instant::now();
        let at = |ms| t + Duration::from_millis(ms);

        let mut hold = GuideHold::default();
        assert_eq!(hold.update(&pad(true, false), 1, at(0)), HoldStep::None);
        assert_eq!(hold.update(&pad(true, false), 1, at(4900)), HoldStep::None);
        assert_eq!(hold.update(&pad(true, false), 1, at(5000)), HoldStep::LetGo);
        assert_eq!(hold.update(&pad(true, false), 1, at(5050)), HoldStep::None, "told once");
        assert_eq!(hold.update(&pad(false, false), 1, at(5400)), HoldStep::GiveDeskBack);
        assert_eq!(hold.update(&pad(false, false), 1, at(5450)), HoldStep::None);

        // Let go too early
        hold.update(&pad(true, false), 1, at(6000));
        assert_eq!(hold.update(&pad(false, false), 1, at(10_500)), HoldStep::None);

        // With another button, even for a moment
        hold.update(&pad(true, false), 1, at(20_000));
        hold.update(&pad(true, true), 1, at(21_000));
        assert_eq!(hold.update(&pad(true, false), 1, at(25_500)), HoldStep::None);
        assert_eq!(hold.update(&pad(false, false), 1, at(26_000)), HoldStep::None);
    }

    #[test]
    fn ps_held_for_a_moment_opens_the_switcher_once() {
        let pad = |guide| PadButtons { connected: true, brand: "playstation", guide, ..Default::default() };
        let t = Instant::now();
        let at = |ms| t + Duration::from_millis(ms);

        let mut hold = GuideHold::default();
        let mut tap = GuideTap::default();
        let mut steps = Vec::new();
        // Read every 45 ms, as during a game
        for ms in (0..2000).step_by(45) {
            assert!(!tap.update(&pad(true), at(ms)));
            match hold.update(&pad(true), 1, at(ms)) {
                HoldStep::None => {}
                step => steps.push((ms, step)),
            }
        }
        assert_eq!(steps, [(720, HoldStep::Switcher)]);
        assert_eq!(hold.update(&pad(false), 1, at(2000)), HoldStep::None);
        assert!(!tap.update(&pad(false), at(2000)), "letting go is not a short press");

        // Just after the threshold too
        hold.update(&pad(true), 1, at(3000));
        tap.update(&pad(true), at(3000));
        assert_eq!(hold.update(&pad(true), 1, at(3700)), HoldStep::Switcher);
        tap.update(&pad(true), at(3700));
        assert_eq!(hold.update(&pad(false), 1, at(3701)), HoldStep::None);
        assert!(!tap.update(&pad(false), at(3701)));

        // A short press stays one
        hold.update(&pad(true), 1, at(5000));
        tap.update(&pad(true), at(5000));
        assert_eq!(hold.update(&pad(false), 1, at(5200)), HoldStep::None);
        assert!(tap.update(&pad(false), at(5200)));
    }

    #[test]
    fn the_way_out_still_works_after_the_switcher() {
        let pad = |guide| PadButtons { connected: true, brand: "playstation", guide, ..Default::default() };
        let t = Instant::now();
        let at = |ms| t + Duration::from_millis(ms);
        let mut hold = GuideHold::default();
        hold.update(&pad(true), 1, at(0));
        assert_eq!(hold.update(&pad(true), 1, at(700)), HoldStep::Switcher);
        assert_eq!(hold.update(&pad(true), 1, at(4990)), HoldStep::None);
        assert_eq!(hold.update(&pad(true), 1, at(5000)), HoldStep::LetGo);
        assert_eq!(hold.update(&pad(true), 1, at(5050)), HoldStep::None);
        assert_eq!(hold.update(&pad(false), 1, at(5400)), HoldStep::GiveDeskBack);

        // Between the two, letting go does nothing
        hold.update(&pad(true), 1, at(10_000));
        assert_eq!(hold.update(&pad(true), 1, at(10_800)), HoldStep::Switcher);
        assert_eq!(hold.update(&pad(false), 1, at(13_000)), HoldStep::None);
    }

    #[test]
    fn the_switcher_needs_ps_alone_on_a_playstation_controller() {
        let ps = PadButtons { connected: true, brand: "playstation", guide: true, ..Default::default() };
        let t = Instant::now();
        let at = |ms| t + Duration::from_millis(ms);
        let mut hold = GuideHold::default();

        let xbox = PadButtons { brand: "xbox", ..ps.clone() };
        hold.update(&xbox, 1, at(0));
        assert_eq!(hold.update(&xbox, 1, at(1000)), HoldStep::None, "Windows uses this gesture");
        hold.update(&PadButtons { guide: false, ..xbox.clone() }, 1, at(1100));

        // Another button joined for a moment, before the end
        hold.update(&ps, 1, at(2000));
        hold.update(&PadButtons { confirm: true, ..ps.clone() }, 1, at(2300));
        assert_eq!(hold.update(&ps, 1, at(2900)), HoldStep::None);
        hold.update(&PadButtons { guide: false, ..ps.clone() }, 1, at(3000));

        // Turned off while held
        hold.update(&ps, 1, at(4000));
        assert_eq!(hold.update(&PadButtons::default(), 0, at(4800)), HoldStep::None);
    }

    #[test]
    fn turning_a_controller_off_is_not_the_way_out() {
        let pad = |guide| PadButtons { connected: true, guide, ..Default::default() };
        let t = Instant::now();
        let at = |ms| t + Duration::from_millis(ms);

        let mut hold = GuideHold::default();
        hold.update(&pad(true), 1, at(0));
        assert_eq!(hold.update(&pad(true), 1, at(5000)), HoldStep::LetGo);
        assert_eq!(hold.update(&PadButtons::default(), 0, at(6000)), HoldStep::None);

        // Another player's controller is still on
        hold.update(&pad(true), 2, at(10_000));
        assert_eq!(hold.update(&pad(true), 2, at(15_000)), HoldStep::LetGo);
        assert_eq!(hold.update(&pad(false), 1, at(16_000)), HoldStep::None);
        assert_eq!(hold.update(&pad(false), 1, at(16_050)), HoldStep::None);
    }

    #[test]
    fn trigger_hysteresis_fires_once_and_ignores_jitter() {
        let mut h = TriggerHysteresis::default();
        assert!(!h.update(0.0, true));
        assert!(!h.update(0.54, true));
        assert!(h.update(0.55, true));
        // Stays pressed through the deadband above 0.30
        assert!(h.update(0.45, true));
        assert!(h.update(0.31, true));
        // Releases at or below 0.30
        assert!(!h.update(0.30, true));
        // Must cross 0.55 again to re-engage
        assert!(!h.update(0.50, true));
        assert!(h.update(0.60, true));
        // Disconnect resets state
        assert!(!h.update(0.90, false));
    }

    #[test]
    fn repeat_interval_accelerates_and_caps_horizontal_speed() {
        // Before and at the initial delay: 125 ms
        assert_eq!(
            repeat_interval("down", Duration::from_millis(0)),
            Duration::from_millis(125)
        );
        assert_eq!(
            repeat_interval("down", Duration::from_millis(330)),
            Duration::from_millis(125)
        );
        // Mid-ramp: strictly between 125 and 45 ms
        let mid = repeat_interval("down", Duration::from_millis(915));
        assert!(mid < Duration::from_millis(125) && mid > Duration::from_millis(45));
        // At and past ~1.5 s: ~45 ms for vertical and triggers
        for action in ["up", "down", "lt", "rt"] {
            assert_eq!(
                repeat_interval(action, Duration::from_millis(1500)),
                Duration::from_millis(45),
                "{action}"
            );
            assert_eq!(
                repeat_interval(action, Duration::from_millis(4000)),
                Duration::from_millis(45),
                "{action}"
            );
        }
        // Horizontal left/right never accelerates past 80 ms
        for action in ["left", "right"] {
            assert_eq!(
                repeat_interval(action, Duration::from_millis(330)),
                Duration::from_millis(125),
                "{action}"
            );
            assert_eq!(
                repeat_interval(action, Duration::from_millis(1500)),
                Duration::from_millis(80),
                "{action}"
            );
            assert_eq!(
                repeat_interval(action, Duration::from_millis(4000)),
                Duration::from_millis(80),
                "{action}"
            );
        }
    }

    #[test]
    fn hold_repeat_respects_initial_delay_acceleration_and_suspend() {
        let t = Instant::now();
        let at = |ms| t + Duration::from_millis(ms);

        let mut rep = HoldRepeat::default();
        // Immediate emit on press
        assert_eq!(rep.update(Some("rt"), at(0)), Some("rt"));
        assert!(!rep.is_repeating(), "a press of its own");
        // Nothing before 330 ms
        assert_eq!(rep.update(Some("rt"), at(329)), None);
        // First repeat at 330 ms
        assert_eq!(rep.update(Some("rt"), at(330)), Some("rt"));
        assert!(rep.is_repeating());
        // Next repeat needs ~125 ms right after 330 ms
        assert_eq!(rep.update(Some("rt"), at(420)), None);
        assert_eq!(rep.update(Some("rt"), at(460)), Some("rt"));
        // At 1600 ms held, interval is 45 ms
        assert_eq!(rep.update(Some("rt"), at(1600)), Some("rt"));
        assert_eq!(rep.update(Some("rt"), at(1640)), None);
        assert_eq!(rep.update(Some("rt"), at(1645)), Some("rt"));

        // Suspended while still held: ignored until released and pressed again
        rep.suspend(Some("rt"));
        assert_eq!(rep.update(Some("rt"), at(1700)), None);
        assert_eq!(rep.update(None, at(1750)), None);
        assert_eq!(rep.update(Some("rt"), at(1800)), Some("rt"));
        assert!(!rep.is_repeating());
    }

    #[test]
    fn stick_clicks_count_only_with_the_stick_at_rest() {
        // Pushing the stick hard to browse often clicks it by accident
        assert!(stick_click(true, 0.0, 0.1));
        assert!(!stick_click(true, 0.9, 0.0));
        assert!(!stick_click(true, 0.0, -0.8));
        assert!(!stick_click(false, 0.0, 0.0));
    }

    #[test]
    fn right_stick_scrolls_vertically_only_when_clearly_pushed() {
        assert_eq!(scroll_action(0.0, 0.9), Some("scroll_up"));
        assert_eq!(scroll_action(0.2, -0.9), Some("scroll_down"));
        assert_eq!(scroll_action(0.0, 0.4), None);
        assert_eq!(scroll_action(0.95, 0.6), None, "mostly sideways");
        assert_eq!(scroll_action(f32::NAN, 0.9), None);
    }

    #[test]
    fn scrolling_repeats_calmly() {
        assert_eq!(
            repeat_interval("scroll_down", Duration::from_millis(3000)).as_millis(),
            90
        );
    }

    #[test]
    fn merge_keeps_stick_clicks_and_they_count_as_a_press() {
        let mut out = PadButtons::default();
        out.merge(&PadButtons {
            connected: true,
            brand: "playstation",
            l3: true,
            r3: true,
            ..Default::default()
        });
        assert!(out.l3 && out.r3 && out.any_pressed());
        assert_eq!(out.brand, "playstation");
    }

    #[test]
    fn wake_combo_requires_lb_rb_and_menu_not_create() {
        let with_menu = PadButtons {
            connected: true,
            lb: true,
            rb: true,
            menu: true,
            ..Default::default()
        };
        assert!(with_menu.wake_combo());

        let with_create = PadButtons {
            connected: true,
            lb: true,
            rb: true,
            create: true,
            ..Default::default()
        };
        assert!(!with_create.wake_combo());
    }

    #[test]
    fn tv_combo_is_options_and_circle_alone() {
        let both = PadButtons {
            connected: true,
            menu: true,
            cancel: true,
            ..Default::default()
        };
        assert!(both.tv_combo());
        assert!(!PadButtons { cancel: false, ..both.clone() }.tv_combo());
        assert!(!PadButtons { menu: false, ..both.clone() }.tv_combo());
        assert!(!PadButtons { lb: true, ..both }.tv_combo());
    }

    #[test]
    fn merge_keeps_stronger_stick_and_max_triggers() {
        let mut a = PadButtons {
            connected: true,
            brand: "xbox",
            lx: 0.05,
            ly: 0.0,
            lt: 0.2,
            ..Default::default()
        };
        let b = PadButtons {
            connected: true,
            brand: "playstation",
            lx: -0.8,
            ly: 0.4,
            lt: 0.7,
            rt: 0.9,
            ..Default::default()
        };
        a.merge(&b);
        assert_eq!(a.brand, "playstation");
        assert_eq!(a.lx, -0.8);
        assert_eq!(a.ly, 0.4);
        assert_eq!(a.lt, 0.7);
        assert_eq!(a.rt, 0.9);
    }

    #[test]
    fn guide_button_opens_quick_menu_on_desktop_without_waking_tv() {
        // On desktop: PS/Guide button opens quick menu, even if a game is running
        assert_eq!(
            decide_background_action(false, true, true, false, false),
            BackgroundAction::OpenQuickMenu
        );
        assert_eq!(
            decide_background_action(false, true, true, false, true),
            BackgroundAction::OpenQuickMenu
        );
        // On desktop: Options+Circle switches to TV unless a game is running
        assert_eq!(
            decide_background_action(false, true, false, true, false),
            BackgroundAction::WakeTv
        );
        assert_eq!(
            decide_background_action(false, true, false, true, true),
            BackgroundAction::RefuseTvInGame
        );
        // Disabled in settings: nothing happens on desktop, TV mode still opens quick menu
        assert_eq!(
            decide_background_action(false, false, true, false, false),
            BackgroundAction::None
        );
        assert_eq!(
            decide_background_action(true, false, true, false, false),
            BackgroundAction::OpenQuickMenu
        );
    }

    #[test]
    fn detects_ds4windows_dsx_rewasd_and_steam_big_picture_conflicts() {
        let none = classify_pad_conflicts(&["explorer.exe".into(), "steam.exe".into()], false);
        assert!(none.is_empty());

        let both = classify_pad_conflicts(&["DS4Windows.exe".into(), "reWASD.exe".into()], true);
        let ids: Vec<&str> = both.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, vec!["ds4windows", "rewasd", "steam_big_picture"]);
    }
}
