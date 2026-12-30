//! The controller test of the settings: every button, trigger and stick as the controller gives them. Meanwhile the
//! buttons do nothing else, so that all of them can be tried, Guide included.

use crate::gamepad::PadButtons;
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// The page asks again every second: if it stops, the controller is given back.
const LASTS: Duration = Duration::from_secs(4);

static UNTIL: Mutex<Option<Instant>> = Mutex::new(None);

/// The page listens to choose a gesture (`gesture-recorder.ts`): the keyboard shortcuts wait too
static RECORDS: AtomicBool = AtomicBool::new(false);

pub(crate) fn ask(on: bool, records: bool) {
    RECORDS.store(on && records, Ordering::SeqCst);
    *UNTIL.lock().unwrap_or_else(|e| e.into_inner()) = on.then(|| Instant::now() + LASTS);
}

pub(crate) fn is_on(now: Instant) -> bool {
    UNTIL.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|until| now < until)
}

pub(crate) fn is_recording(now: Instant) -> bool {
    RECORDS.load(Ordering::SeqCst) && is_on(now)
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PadState {
    pub connected: bool,
    pub brand: String,
    pub dpad_up: bool,
    pub dpad_down: bool,
    pub dpad_left: bool,
    pub dpad_right: bool,
    pub confirm: bool,
    pub cancel: bool,
    pub west: bool,
    pub north: bool,
    pub lb: bool,
    pub rb: bool,
    pub create: bool,
    pub menu: bool,
    pub guide: bool,
    pub l3: bool,
    pub r3: bool,
    /// None: this controller does not have it, or does not tell
    pub touchpad: Option<bool>,
    pub mute: Option<bool>,
    /// Sticks from -1 to 1, up and right positive, exactly as given: no dead zone
    pub lx: f32,
    pub ly: f32,
    pub rx: f32,
    pub ry: f32,
    pub lt: f32,
    pub rt: f32,
}

/// A thousandth is enough: finer noise would wake the page for nothing.
fn rounded(value: f32) -> f32 {
    if value.is_finite() { (value * 1000.0).round() / 1000.0 } else { 0.0 }
}

impl From<&PadButtons> for PadState {
    fn from(pad: &PadButtons) -> Self {
        Self {
            connected: pad.connected,
            brand: if pad.brand.is_empty() { "xbox" } else { pad.brand }.to_string(),
            dpad_up: pad.dpad_up,
            dpad_down: pad.dpad_down,
            dpad_left: pad.dpad_left,
            dpad_right: pad.dpad_right,
            confirm: pad.confirm,
            cancel: pad.cancel,
            west: pad.west,
            north: pad.north,
            lb: pad.lb,
            rb: pad.rb,
            create: pad.create,
            menu: pad.menu,
            guide: pad.guide,
            l3: pad.l3,
            r3: pad.r3,
            touchpad: pad.touchpad,
            mute: pad.mute,
            lx: rounded(pad.lx),
            ly: rounded(pad.ly),
            rx: rounded(pad.rx),
            ry: rounded(pad.ry),
            lt: rounded(pad.lt),
            rt: rounded(pad.rt),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_controller_is_given_back_when_the_page_stops_asking() {
        ask(true, false);
        let now = Instant::now();
        assert!(is_on(now) && !is_recording(now));
        assert!(!is_on(now + LASTS));
        ask(true, true);
        assert!(is_recording(now) && !is_recording(now + LASTS + LASTS));
        ask(false, true);
        assert!(!is_on(now) && !is_recording(now));
    }

    #[test]
    fn a_small_drift_is_shown_and_noise_is_not() {
        let pad = PadButtons { connected: true, lx: 0.0412, ry: -0.07849, ..Default::default() };
        let told = PadState::from(&pad);
        assert_eq!((told.lx, told.ry), (0.041, -0.078));
        assert_eq!(told, PadState::from(&PadButtons { lx: 0.0413, ..pad.clone() }));
        assert_eq!(PadState::from(&PadButtons { lx: f32::NAN, ..pad }).lx, 0.0);
    }
}
