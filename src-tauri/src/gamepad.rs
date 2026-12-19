use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

#[derive(Debug, Clone, Serialize)]
pub struct PadEventPayload {
    pub action: String,
    pub brand: String,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct PadButtons {
    pub(crate) connected: bool,
    pub(crate) brand: &'static str,
    pub(crate) up: bool,
    pub(crate) down: bool,
    pub(crate) left: bool,
    pub(crate) right: bool,
    pub(crate) confirm: bool,
    pub(crate) cancel: bool,
    pub(crate) west: bool,
    pub(crate) north: bool,
    pub(crate) lb: bool,
    pub(crate) rb: bool,
    pub(crate) menu: bool,
    pub(crate) guide: bool,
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
        self.confirm |= other.confirm;
        self.cancel |= other.cancel;
        self.west |= other.west;
        self.north |= other.north;
        self.lb |= other.lb;
        self.rb |= other.rb;
        self.menu |= other.menu;
        self.guide |= other.guide;
    }

    pub(crate) fn any_pressed(&self) -> bool {
        self.up
            || self.down
            || self.left
            || self.right
            || self.confirm
            || self.cancel
            || self.west
            || self.north
            || self.lb
            || self.rb
            || self.menu
            || self.guide
    }

    /// Stands in for the Guide / PS button on controllers that do not report it
    fn wake_combo(&self) -> bool {
        self.lb && self.rb && self.menu
    }

    fn any_besides_guide(&self) -> bool {
        PadButtons {
            guide: false,
            ..self.clone()
        }
        .any_pressed()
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

/// Windows ignores controllers when it decides to turn the screen off.
fn keep_screen_awake() {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::Power::{
            SetThreadExecutionState, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED,
        };
        SetThreadExecutionState(ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED);
    }
}

pub fn spawn_gamepad_listener(app: AppHandle) {
    #[cfg(windows)]
    crate::playstation::start();

    thread::spawn(move || {
        #[cfg(windows)]
        unsafe {
            use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }

        let mut prev = PadButtons::default();
        let mut last_brand = "";
        let mut dir_hold_start: Option<(&'static str, Instant)> = None;
        let mut last_repeat = Instant::now();
        let mut last_wake: Option<Instant> = None;
        let mut last_awake: Option<Instant> = None;
        let mut guide_tap = GuideTap::default();

        loop {
            let fg = is_vesper_foreground();
            // Poll fast (12ms) when Vesper is focused, gently (45ms) when sleeping in background tray
            thread::sleep(Duration::from_millis(if fg { 12 } else { 45 }));

            let cur = poll_all_controllers();
            let brand = if cur.brand.is_empty() { "xbox" } else { cur.brand };

            let guide_tapped = guide_tap.update(&cur, Instant::now());
            if cur.connected && (cur.any_pressed() || !prev.connected) {
                PLAYSTATION_LAST.store(brand == "playstation", Ordering::Relaxed);
                SEEN.store(true, Ordering::Relaxed);
            }

            let state = app.state::<crate::AppState>();
            let tv_active = state.tv_mode_active.load(Ordering::SeqCst);
            if (fg || tv_active)
                && cur.any_pressed()
                && last_awake.is_none_or(|t| t.elapsed() >= Duration::from_secs(20))
            {
                last_awake = Some(Instant::now());
                keep_screen_awake();
            }

            if !fg {
                // Background standby mode: listen ONLY for Xbox Guide / PS button / LB+RB+Menu wake.
                // During a game LB+RB+Menu belongs to the game.
                let combo = state.watchdog.phase() == crate::switcher::WatchdogPhase::Idle
                    && cur.wake_combo()
                    && !prev.wake_combo();
                if (guide_tapped || combo)
                    && last_wake.is_none_or(|t| t.elapsed() >= Duration::from_secs(1))
                {
                    last_wake = Some(Instant::now());
                    if tv_active {
                        crate::open_quick_menu(&app);
                    } else if state
                        .persisted
                        .lock()
                        .map(|p| p.global_profile.guide_wake_enabled)
                        .unwrap_or(true)
                    {
                        // Takes seconds: the controller must still be read meanwhile
                        let app = app.clone();
                        thread::spawn(move || {
                            let _ = crate::activate_tv_mode_internal(&app);
                        });
                    }
                }
                prev = cur;
                dir_hold_start = None;
                continue;
            }

            if cur.connected && brand != last_brand && (cur.any_pressed() || !prev.connected) {
                last_brand = brand;
                let _ = app.emit(
                    "vesper://pad",
                    PadEventPayload {
                        action: "connected".to_string(),
                        brand: brand.to_string(),
                    },
                );
            }

            let actions: [(&str, bool, bool); 8] = [
                ("confirm", cur.confirm, prev.confirm),
                ("cancel", cur.cancel, prev.cancel),
                ("west", cur.west, prev.west),
                ("north", cur.north, prev.north),
                ("lb", cur.lb, prev.lb),
                ("rb", cur.rb, prev.rb),
                ("menu", cur.menu, prev.menu),
                ("guide", guide_tapped, false),
            ];

            for (name, now_on, was_on) in actions {
                if now_on && !was_on {
                    last_brand = brand;
                    let _ = app.emit(
                        "vesper://pad",
                        PadEventPayload {
                            action: name.to_string(),
                            brand: brand.to_string(),
                        },
                    );
                }
            }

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

            let prev_dir = if prev.left {
                Some("left")
            } else if prev.right {
                Some("right")
            } else if prev.up {
                Some("up")
            } else if prev.down {
                Some("down")
            } else {
                None
            };

            let now = Instant::now();
            match active_dir {
                Some(dir) if Some(dir) != prev_dir => {
                    dir_hold_start = Some((dir, now));
                    last_repeat = now;
                    last_brand = brand;
                    let _ = app.emit(
                        "vesper://pad",
                        PadEventPayload {
                            action: dir.to_string(),
                            brand: brand.to_string(),
                        },
                    );
                }
                Some(dir) => {
                    if let Some((held_dir, started)) = dir_hold_start {
                        if held_dir == dir
                            && now.duration_since(started) >= Duration::from_millis(330)
                            && now.duration_since(last_repeat) >= Duration::from_millis(125)
                        {
                            last_repeat = now;
                            let _ = app.emit(
                                "vesper://pad",
                                PadEventPayload {
                                    action: dir.to_string(),
                                    brand: brand.to_string(),
                                },
                            );
                        }
                    }
                }
                None => {
                    dir_hold_start = None;
                }
            }

            prev = cur;
        }
    });
}

#[cfg(windows)]
pub(crate) fn is_vesper_foreground() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return false;
        }
        let mut fg_pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut fg_pid));
        fg_pid == std::process::id()
    }
}

#[cfg(not(windows))]
pub(crate) fn is_vesper_foreground() -> bool {
    true
}

#[cfg(windows)]
fn poll_all_controllers() -> PadButtons {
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

    if !combined.connected {
        let mm_pad = poll_winmm();
        combined.merge(&mm_pad);
    }

    combined
}

#[cfg(not(windows))]
fn poll_all_controllers() -> PadButtons {
    PadButtons::default()
}

/// Calls XInputGetStateEx (ordinal 100 in xinput1_4.dll) when available to read the real Xbox Guide button (0x0400).
#[cfg(windows)]
fn xinput_get_state_ex(slot: u32, st: &mut windows::Win32::UI::Input::XboxController::XINPUT_STATE) -> u32 {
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
        Some(std::mem::transmute::<_, XInputGetStateExFn>(proc))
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
fn poll_xinput() -> PadButtons {
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::UI::Input::XboxController::{
        XINPUT_GAMEPAD_A, XINPUT_GAMEPAD_B, XINPUT_GAMEPAD_BACK, XINPUT_GAMEPAD_DPAD_DOWN,
        XINPUT_GAMEPAD_DPAD_LEFT, XINPUT_GAMEPAD_DPAD_RIGHT, XINPUT_GAMEPAD_DPAD_UP,
        XINPUT_GAMEPAD_LEFT_SHOULDER, XINPUT_GAMEPAD_RIGHT_SHOULDER, XINPUT_GAMEPAD_START,
        XINPUT_GAMEPAD_X, XINPUT_GAMEPAD_Y, XINPUT_STATE,
    };

    const XINPUT_GAMEPAD_GUIDE: u16 = 0x0400;
    const DEADZONE: i16 = 16500;
    let mut out = PadButtons::default();

    for slot in 0..4 {
        let mut st = XINPUT_STATE::default();
        if xinput_get_state_ex(slot, &mut st) != ERROR_SUCCESS.0 {
            continue;
        }
        out.connected = true;
        out.brand = "xbox";
        let b = st.Gamepad.wButtons;
        let lx = st.Gamepad.sThumbLX;
        let ly = st.Gamepad.sThumbLY;

        out.confirm |= (b & XINPUT_GAMEPAD_A).0 != 0;
        out.cancel |= (b & XINPUT_GAMEPAD_B).0 != 0;
        out.west |= (b & XINPUT_GAMEPAD_X).0 != 0;
        out.north |= (b & XINPUT_GAMEPAD_Y).0 != 0;
        out.lb |= (b & XINPUT_GAMEPAD_LEFT_SHOULDER).0 != 0;
        out.rb |= (b & XINPUT_GAMEPAD_RIGHT_SHOULDER).0 != 0;
        out.menu |= (b & XINPUT_GAMEPAD_START).0 != 0 || (b & XINPUT_GAMEPAD_BACK).0 != 0;
        out.guide |= (b.0 & XINPUT_GAMEPAD_GUIDE) != 0;
        out.up |= (b & XINPUT_GAMEPAD_DPAD_UP).0 != 0 || ly > DEADZONE;
        out.down |= (b & XINPUT_GAMEPAD_DPAD_DOWN).0 != 0 || ly < -DEADZONE;
        out.left |= (b & XINPUT_GAMEPAD_DPAD_LEFT).0 != 0 || lx < -DEADZONE;
        out.right |= (b & XINPUT_GAMEPAD_DPAD_RIGHT).0 != 0 || lx > DEADZONE;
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
        out.connected = true;
        out.brand = "xbox";
        let b = reading.Buttons;
        out.confirm |= (b & GamepadButtons::A) != GamepadButtons::None;
        out.cancel |= (b & GamepadButtons::B) != GamepadButtons::None;
        out.west |= (b & GamepadButtons::X) != GamepadButtons::None;
        out.north |= (b & GamepadButtons::Y) != GamepadButtons::None;
        out.lb |= (b & GamepadButtons::LeftShoulder) != GamepadButtons::None;
        out.rb |= (b & GamepadButtons::RightShoulder) != GamepadButtons::None;
        out.menu |= (b & GamepadButtons::Menu) != GamepadButtons::None
            || (b & GamepadButtons::View) != GamepadButtons::None;
        out.up |= (b & GamepadButtons::DPadUp) != GamepadButtons::None
            || reading.LeftThumbstickY > 0.52;
        out.down |= (b & GamepadButtons::DPadDown) != GamepadButtons::None
            || reading.LeftThumbstickY < -0.52;
        out.left |= (b & GamepadButtons::DPadLeft) != GamepadButtons::None
            || reading.LeftThumbstickX < -0.52;
        out.right |= (b & GamepadButtons::DPadRight) != GamepadButtons::None
            || reading.LeftThumbstickX > 0.52;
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
        // neither count as connected (it would disable the WinMM fallback) nor be read as "all axes at 0"
        if !matches!(raw.GetCurrentReading(&mut btns, &mut sws, &mut axes), Ok(ts) if ts > 0) {
            continue;
        }

        out.connected = true;
        if vid == 0x054C {
            out.brand = "playstation";
            out.west |= *btns.get(0).unwrap_or(&false);
            out.confirm |= *btns.get(1).unwrap_or(&false);
            out.cancel |= *btns.get(2).unwrap_or(&false);
            out.north |= *btns.get(3).unwrap_or(&false);
            out.lb |= *btns.get(4).unwrap_or(&false);
            out.rb |= *btns.get(5).unwrap_or(&false);
            out.menu |= *btns.get(9).unwrap_or(&false) || *btns.get(8).unwrap_or(&false);
            out.guide |= *btns.get(12).unwrap_or(&false);
        } else if vid == 0x057E {
            out.brand = "xbox";
            out.cancel |= *btns.get(0).unwrap_or(&false);
            out.confirm |= *btns.get(1).unwrap_or(&false);
            out.west |= *btns.get(2).unwrap_or(&false);
            out.north |= *btns.get(3).unwrap_or(&false);
            out.lb |= *btns.get(4).unwrap_or(&false);
            out.rb |= *btns.get(5).unwrap_or(&false);
            out.menu |= *btns.get(9).unwrap_or(&false) || *btns.get(8).unwrap_or(&false);
            out.guide |= *btns.get(12).unwrap_or(&false);
        } else {
            if out.brand.is_empty() {
                out.brand = "xbox";
            }
            out.confirm |= *btns.get(0).unwrap_or(&false);
            out.cancel |= *btns.get(1).unwrap_or(&false);
            out.west |= *btns.get(2).unwrap_or(&false);
            out.north |= *btns.get(3).unwrap_or(&false);
            out.lb |= *btns.get(4).unwrap_or(&false);
            out.rb |= *btns.get(5).unwrap_or(&false);
            out.menu |= *btns.get(7).unwrap_or(&false) || *btns.get(6).unwrap_or(&false);
        }

        if let Some(&hat) = sws.first() {
            out.up |= matches!(
                hat,
                GameControllerSwitchPosition::Up
                    | GameControllerSwitchPosition::UpLeft
                    | GameControllerSwitchPosition::UpRight
            );
            out.down |= matches!(
                hat,
                GameControllerSwitchPosition::Down
                    | GameControllerSwitchPosition::DownLeft
                    | GameControllerSwitchPosition::DownRight
            );
            out.left |= matches!(
                hat,
                GameControllerSwitchPosition::Left
                    | GameControllerSwitchPosition::UpLeft
                    | GameControllerSwitchPosition::DownLeft
            );
            out.right |= matches!(
                hat,
                GameControllerSwitchPosition::Right
                    | GameControllerSwitchPosition::UpRight
                    | GameControllerSwitchPosition::DownRight
            );
        }

        if axes.len() >= 2 {
            let ax_x = axes[0];
            let ax_y = axes[1];
            out.left |= ax_x < 0.23;
            out.right |= ax_x > 0.77;
            out.up |= ax_y < 0.23;
            out.down |= ax_y > 0.77;
        }
    }
    out
}

#[cfg(windows)]
fn poll_winmm() -> PadButtons {
    use windows::Win32::Media::Multimedia::{
        joyGetDevCapsW, joyGetPosEx, JOYCAPSW, JOYINFOEX,
    };
    const JOY_RETURNALL_FLAGS: u32 = 0x0000_00FF;

    let mut out = PadButtons::default();
    for id in 0..4u32 {
        let mut info = JOYINFOEX {
            dwSize: std::mem::size_of::<JOYINFOEX>() as u32,
            dwFlags: JOY_RETURNALL_FLAGS,
            ..Default::default()
        };
        if unsafe { joyGetPosEx(id, &mut info) } != 0 {
            continue;
        }

        let mut caps = JOYCAPSW::default();
        let vid = if unsafe {
            joyGetDevCapsW(id as usize, &mut caps, std::mem::size_of::<JOYCAPSW>() as u32)
        } == 0
        {
            caps.wMid
        } else {
            0
        };

        out.connected = true;
        let b = info.dwButtons;
        if vid == 0x054C {
            out.brand = "playstation";
            out.west |= (b & (1 << 0)) != 0;
            out.confirm |= (b & (1 << 1)) != 0;
            out.cancel |= (b & (1 << 2)) != 0;
            out.north |= (b & (1 << 3)) != 0;
            out.lb |= (b & (1 << 4)) != 0;
            out.rb |= (b & (1 << 5)) != 0;
            out.menu |= (b & (1 << 9)) != 0 || (b & (1 << 8)) != 0;
            out.guide |= (b & (1 << 12)) != 0;
        } else {
            if out.brand.is_empty() {
                out.brand = "xbox";
            }
            out.confirm |= (b & (1 << 0)) != 0;
            out.cancel |= (b & (1 << 1)) != 0;
            out.west |= (b & (1 << 2)) != 0;
            out.north |= (b & (1 << 3)) != 0;
            out.lb |= (b & (1 << 4)) != 0;
            out.rb |= (b & (1 << 5)) != 0;
            out.menu |= (b & (1 << 7)) != 0 || (b & (1 << 6)) != 0;
        }

        let pov = info.dwPOV;
        if pov < 36000 {
            out.up |= pov <= 4500 || pov >= 31500;
            out.right |= (4500..=13500).contains(&pov);
            out.down |= (13500..=22500).contains(&pov);
            out.left |= (22500..=31500).contains(&pov);
        }

        out.left |= info.dwXpos < 16000;
        out.right |= info.dwXpos > 49500;
        out.up |= info.dwYpos < 16000;
        out.down |= info.dwYpos > 49500;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pad(guide: bool, other: bool) -> PadButtons {
        PadButtons {
            connected: true,
            guide,
            lb: other,
            ..Default::default()
        }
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
    }
}
