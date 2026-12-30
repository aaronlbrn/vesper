//! What keeps a clip or takes a picture on the controller, as chosen in the settings: `how:button+button`, where
//! `how` is "tap", "twice" or "hold" and the buttons have the names of `pad_test::PadState`.
//! The game receives these buttons too: a gesture is only told when the game was not likely the one asked.

use crate::gamepad::{PadButtons, TRIGGER_PRESS, TRIGGER_RELEASE};
use std::time::{Duration, Instant};

pub(crate) const DEFAULT_CLIP: &str = "twice:create";
pub(crate) const DEFAULT_SCREENSHOT: &str = "hold:create";

/// What the controller asks for during a game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CreateGesture {
    Clip,
    Screenshot,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum How {
    Tap,
    /// Twice quickly, one button only
    Twice,
    Hold,
}

/// Without the Guide / PS button, which opens the menu of Vesper.
const NAMES: [&str; 18] = [
    "create", "menu", "touchpad", "mute", "confirm", "cancel", "west", "north", "lb", "rb", "l3", "r3", "dpad_up",
    "dpad_down", "dpad_left", "dpad_right", "lt", "rt",
];
const GUIDE: u32 = 1 << 18;
const DPAD: u32 = 0b1111 << 12;
const LT: u32 = 1 << 16;
const RT: u32 = 1 << 17;

/// Long enough not to be a press meant for the game. The page recognises gestures with the same times
/// (`gesture-recorder.ts`).
const HOLD: Duration = Duration::from_millis(900);
/// Several buttons are rarely down together by accident for that long.
const HOLD_TOGETHER: Duration = Duration::from_millis(500);
/// Longest press, and longest wait between two, to count as one double press.
const TAP: Duration = Duration::from_millis(350);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Gesture {
    how: How,
    buttons: u32,
}

impl Gesture {
    fn parse(text: &str) -> Option<Self> {
        let (how, names) = text.split_once(':')?;
        let how = match how {
            "tap" => How::Tap,
            "twice" => How::Twice,
            "hold" => How::Hold,
            _ => return None,
        };
        let mut buttons = 0u32;
        for name in names.split('+') {
            buttons |= 1 << NAMES.iter().position(|n| *n == name)?;
        }
        (how != How::Twice || buttons.count_ones() == 1).then_some(Self { how, buttons })
    }

    /// A profile of a later version, or a file changed by hand: the gestures of the start
    fn or_default(text: &str, default: &str) -> Self {
        Self::parse(text).or_else(|| Self::parse(default)).expect("the default gestures are valid")
    }
}

/// The gestures of the earlier versions: one name for both.
pub(crate) fn from_earlier_version(gesture: &str) -> Option<(&'static str, &'static str)> {
    match gesture {
        "double" => Some((DEFAULT_CLIP, DEFAULT_SCREENSHOT)),
        "hold" => Some(("hold:create", "twice:create")),
        "sticks" => Some(("hold:l3+r3", DEFAULT_SCREENSHOT)),
        _ => None,
    }
}

struct Press {
    since: Instant,
    /// No other button joined it: moving and aiming are allowed, the game goes on
    alone: bool,
    /// Nothing else at all, sticks and triggers included
    still: bool,
}

/// The buttons of one gesture, or of both when they only differ by the way to press.
struct Tracker {
    buttons: u32,
    tap: bool,
    twice: bool,
    hold: bool,
    /// Buttons that would make it the other gesture
    rivals: u32,
    down: bool,
    /// `None` once used
    press: Option<Press>,
    /// End of a first short press
    tapped: Option<Instant>,
}

impl Tracker {
    fn new(buttons: u32, gestures: &[Gesture]) -> Self {
        let wants = |how| gestures.contains(&Gesture { how, buttons });
        let larger = gestures.iter().filter(|g| g.buttons & buttons == buttons);
        Self {
            buttons,
            tap: wants(How::Tap),
            twice: wants(How::Twice),
            hold: wants(How::Hold),
            rivals: larger.fold(0, |all, g| all | g.buttons) & !buttons,
            down: false,
            press: None,
            tapped: None,
        }
    }

    fn reset(&mut self) {
        (self.down, self.press, self.tapped) = (false, None, None);
    }

    fn update(&mut self, pressed: u32, moving: bool, now: Instant) -> Option<How> {
        if self.buttons.count_ones() > 1 {
            self.together(pressed, now)
        } else {
            self.single(pressed, moving, now)
        }
    }

    fn single(&mut self, pressed: u32, moving: bool, now: Instant) -> Option<How> {
        let others = pressed & !self.buttons;
        let joined = others & !(LT | RT) != 0 || others & self.rivals != 0;
        if joined {
            self.tapped = None;
        } else if self.tapped.is_some_and(|end| now - end > TAP) {
            self.tapped = None;
            if self.tap {
                return Some(How::Tap);
            }
        }
        if pressed & self.buttons == 0 {
            self.down = false;
            let press = self.press.take().filter(|p| p.alone && !joined)?;
            let lasted = now - press.since;
            if self.twice && lasted <= TAP {
                self.tapped = Some(now);
                return None;
            }
            return (self.tap && lasted < HOLD).then_some(How::Tap);
        }
        if !self.down {
            self.down = true;
            if self.tapped.take().is_some() {
                return Some(How::Twice);
            }
            self.press = Some(Press { since: now, alone: true, still: true });
        }
        let press = self.press.as_mut()?;
        press.alone &= !joined;
        press.still &= others == 0 && (!moving || self.buttons & DPAD != 0);
        if self.hold && press.still && now - press.since >= HOLD {
            self.press = None;
            return Some(How::Hold);
        }
        None
    }

    fn together(&mut self, pressed: u32, now: Instant) -> Option<How> {
        let joined = pressed & self.rivals != 0;
        if pressed & self.buttons != self.buttons {
            self.down = false;
            // Told on release only when it could still have become something else
            let press = self.press.take().filter(|p| p.alone && !joined)?;
            return (self.tap && (!self.hold || now - press.since < HOLD_TOGETHER)).then_some(How::Tap);
        }
        if !self.down {
            self.down = true;
            self.press = Some(Press { since: now, alone: true, still: true });
        }
        let press = self.press.as_mut()?;
        press.alone &= !joined;
        if !press.alone {
            return None;
        }
        let how = if self.hold && now - press.since >= HOLD_TOGETHER {
            How::Hold
        } else if self.tap && !self.hold && self.rivals == 0 {
            How::Tap
        } else {
            return None;
        };
        self.press = None;
        Some(how)
    }
}

/// Recognises the two gestures of the settings.
pub(crate) struct Watcher {
    chosen: (String, String),
    clip: Gesture,
    screenshot: Gesture,
    trackers: Vec<Tracker>,
    lt: bool,
    rt: bool,
}

impl Watcher {
    pub(crate) fn new(clip: &str, screenshot: &str) -> Self {
        let chosen = (clip.to_string(), screenshot.to_string());
        let clip = Gesture::or_default(clip, DEFAULT_CLIP);
        let screenshot = Gesture::or_default(screenshot, DEFAULT_SCREENSHOT);
        let both = [clip, screenshot];
        let mut trackers = vec![Tracker::new(clip.buttons, &both)];
        if screenshot.buttons != clip.buttons {
            trackers.push(Tracker::new(screenshot.buttons, &both));
        }
        Self { chosen, clip, screenshot, trackers, lt: false, rt: false }
    }

    /// Another choice in the settings starts over.
    pub(crate) fn follow(&mut self, clip: &str, screenshot: &str) {
        if self.chosen.0 != clip || self.chosen.1 != screenshot {
            *self = Self::new(clip, screenshot);
        }
    }

    pub(crate) fn update(&mut self, pad: &PadButtons, now: Instant) -> Option<CreateGesture> {
        if !pad.connected {
            self.trackers.iter_mut().for_each(Tracker::reset);
            (self.lt, self.rt) = (false, false);
            return None;
        }
        self.lt = pad.lt >= if self.lt { TRIGGER_RELEASE } else { TRIGGER_PRESS };
        self.rt = pad.rt >= if self.rt { TRIGGER_RELEASE } else { TRIGGER_PRESS };
        let pressed = self.pressed(pad);
        let moving = pad.up || pad.down || pad.left || pad.right;
        let mut asked = None;
        for tracker in &mut self.trackers {
            let Some(how) = tracker.update(pressed, moving, now) else { continue };
            let gesture = Gesture { how, buttons: tracker.buttons };
            if gesture == self.clip {
                asked = Some(CreateGesture::Clip);
            } else if gesture == self.screenshot {
                asked = asked.or(Some(CreateGesture::Screenshot));
            }
        }
        asked
    }

    /// One bit per button, in the order of `NAMES`
    fn pressed(&self, pad: &PadButtons) -> u32 {
        let downs = [
            pad.create,
            pad.menu,
            pad.touchpad == Some(true),
            pad.mute == Some(true),
            pad.confirm,
            pad.cancel,
            pad.west,
            pad.north,
            pad.lb,
            pad.rb,
            pad.l3,
            pad.r3,
            pad.dpad_up,
            pad.dpad_down,
            pad.dpad_left,
            pad.dpad_right,
            self.lt,
            self.rt,
        ];
        let all = downs.iter().enumerate().fold(0, |all, (i, down)| all | (u32::from(*down) << i));
        if pad.guide { all | GUIDE } else { all }
    }

    /// Between two reads far apart, a quick press would be missed.
    pub(crate) fn is_busy(&self) -> bool {
        self.trackers.iter().any(|t| t.press.is_some() || t.tapped.is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use CreateGesture::{Clip, Screenshot};

    /// Plays the presses of a controller read every 15 ms, and gives what was asked.
    fn play(clip: &str, screenshot: &str, steps: &[(u64, PadButtons)]) -> Vec<CreateGesture> {
        let start = Instant::now();
        let mut watcher = Watcher::new(clip, screenshot);
        let mut seen = Vec::new();
        let mut at = 0;
        for (lasts, pad) in steps {
            let end = at + lasts;
            while at < end {
                seen.extend(watcher.update(pad, start + Duration::from_millis(at)));
                at += 15;
            }
        }
        seen
    }

    /// With the gestures of the start
    fn usual(steps: &[(u64, PadButtons)]) -> Vec<CreateGesture> {
        play(DEFAULT_CLIP, DEFAULT_SCREENSHOT, steps)
    }

    fn create_down() -> PadButtons {
        PadButtons { create: true, ..all_up() }
    }

    fn all_up() -> PadButtons {
        PadButtons { connected: true, ..Default::default() }
    }

    #[test]
    fn two_quick_presses_of_create_keep_a_clip() {
        let double = [(90, create_down()), (90, all_up()), (90, create_down()), (600, all_up())];
        assert_eq!(usual(&double), [Clip]);
        // The second press may last: it is still one clip, and no picture
        let long_end = [(90, create_down()), (90, all_up()), (2000, create_down())];
        assert_eq!(usual(&long_end), [Clip]);
        // A third press does not make a second clip
        let triple = [(90, create_down()), (90, all_up()), (90, create_down()), (90, all_up()), (90, create_down()), (600, all_up())];
        assert_eq!(usual(&triple), [Clip]);
    }

    #[test]
    fn playing_goes_on_during_the_two_presses() {
        let moving = |create| PadButtons { create, up: true, ly: 1.0, rt: 1.0, ..all_up() };
        let double = [(90, moving(true)), (90, moving(false)), (90, moving(true)), (600, moving(false))];
        assert_eq!(usual(&double), [Clip]);
    }

    #[test]
    fn slow_or_joined_presses_of_create_belong_to_the_game() {
        // A map opened, then closed
        let slow = [(90, create_down()), (900, all_up()), (90, create_down()), (600, all_up())];
        assert!(usual(&slow).is_empty());
        let first_is_long = [(600, create_down()), (90, all_up()), (90, create_down()), (600, all_up())];
        assert!(usual(&first_is_long).is_empty());
        let other = PadButtons { confirm: true, ..all_up() };
        let between = [(90, create_down()), (60, other), (30, all_up()), (90, create_down()), (600, all_up())];
        assert!(usual(&between).is_empty());
        let together = PadButtons { confirm: true, ..create_down() };
        let joined = [(90, together.clone()), (90, all_up()), (90, create_down()), (600, all_up())];
        assert!(usual(&joined).is_empty());
        assert!(usual(&[(300, create_down()), (60, together), (2000, create_down())]).is_empty());
        // Turned off between the two
        let lost = [(90, create_down()), (90, PadButtons::default()), (90, create_down()), (600, all_up())];
        assert!(usual(&lost).is_empty());
    }

    #[test]
    fn create_held_alone_takes_one_picture() {
        assert_eq!(usual(&[(3000, create_down()), (600, all_up())]), [Screenshot]);
        assert!(usual(&[(800, create_down()), (600, all_up())]).is_empty());
        let moving = PadButtons { left: true, ..create_down() };
        assert!(usual(&[(3000, moving)]).is_empty());
    }

    #[test]
    fn both_sticks_kept_clicked_count_once() {
        let both = PadButtons { l3: true, r3: true, ly: 1.0, up: true, ..all_up() };
        let one = PadButtons { l3: true, ..all_up() };
        let sticks = |steps: &[(u64, PadButtons)]| play("hold:l3+r3", DEFAULT_SCREENSHOT, steps);
        assert!(sticks(&[(450, both.clone()), (600, all_up())]).is_empty());
        assert_eq!(sticks(&[(3000, both.clone()), (90, one.clone())]), [Clip]);
        assert_eq!(sticks(&[(600, both.clone()), (90, one), (600, both.clone())]), [Clip, Clip], "counted from the start again");
        assert!(usual(&[(3000, both)]).is_empty(), "they belong to the game unless they were chosen");
    }

    #[test]
    fn a_single_press_is_told_once_let_go() {
        let touch = PadButtons { touchpad: Some(true), rt: 1.0, up: true, ..all_up() };
        assert_eq!(play("tap:touchpad", "hold:create", &[(120, touch.clone()), (30, all_up())]), [Clip]);
        assert!(play("tap:touchpad", "hold:create", &[(120, touch.clone())]).is_empty());
        assert!(play("tap:touchpad", "hold:create", &[(1500, touch), (600, all_up())]).is_empty(), "a long press is another gesture");
    }

    #[test]
    fn the_same_button_can_do_both() {
        let both = |steps: &[(u64, PadButtons)]| play("twice:create", "tap:create", steps);
        assert_eq!(both(&[(90, create_down()), (600, all_up())]), [Screenshot]);
        assert!(both(&[(90, create_down()), (300, all_up())]).is_empty(), "a second press may still come");
        assert_eq!(both(&[(90, create_down()), (90, all_up()), (90, create_down()), (600, all_up())]), [Clip]);
        assert_eq!(play("hold:create", "tap:create", &[(1500, create_down()), (600, all_up())]), [Clip]);
        assert_eq!(play("hold:create", "tap:create", &[(200, create_down()), (600, all_up())]), [Screenshot]);
    }

    #[test]
    fn buttons_together_do_not_count_as_one_of_them() {
        let pair = PadButtons { rb: true, ..create_down() };
        let rb = PadButtons { rb: true, ..all_up() };
        // Fingers never land nor leave at the same time
        let steps = [(45, create_down()), (120, pair.clone()), (45, rb), (600, all_up())];
        assert_eq!(play("tap:create+rb", "tap:create", &steps), [Clip]);
        assert_eq!(play("tap:create+rb", "hold:create", &[(2000, pair.clone()), (90, create_down()), (600, all_up())]), [Clip]);
        // The same two buttons, tapped or held
        let held = |ms| play("tap:create+rb", "hold:create+rb", &[(ms, pair.clone()), (600, all_up())]);
        assert_eq!((held(200), held(900)), (vec![Clip], vec![Screenshot]));
        // With a trigger, which a single press ignores otherwise
        let aimed = PadButtons { rt: 1.0, ..create_down() };
        let steps = [(45, create_down()), (120, aimed), (45, create_down()), (600, all_up())];
        assert_eq!(play("tap:create+rt", "tap:create", &steps), [Clip]);
    }

    #[test]
    fn three_buttons_are_not_the_two_of_the_other_gesture() {
        let two = PadButtons { rb: true, ..create_down() };
        let three = PadButtons { lb: true, ..two.clone() };
        let ask = |steps: &[(u64, PadButtons)]| play("tap:create+rb", "tap:create+lb+rb", steps);
        assert_eq!(ask(&[(60, two.clone()), (120, three), (60, two.clone()), (600, all_up())]), [Screenshot]);
        assert_eq!(ask(&[(120, two), (600, all_up())]), [Clip]);
    }

    #[test]
    fn a_trigger_at_the_edge_is_pressed_once() {
        let pulled = |lt| PadButtons { lt, l3: true, ..all_up() };
        let steps = [(60, pulled(0.6)), (60, pulled(0.5)), (60, pulled(0.6)), (60, pulled(0.0))];
        assert_eq!(play("tap:lt+l3", "hold:create", &steps), [Clip]);
    }

    #[test]
    fn an_unknown_gesture_gives_the_usual_one() {
        for bad in ["", "double", "tap:", "tap:guide", "twice:create+rb", "thrice:create", "tap:create+"] {
            assert_eq!(Gesture::parse(bad), None, "{bad}");
        }
        let double = [(90, create_down()), (90, all_up()), (90, create_down()), (600, all_up())];
        assert_eq!(play("???", "tap:guide", &double), [Clip]);
    }

    #[test]
    fn the_gestures_of_earlier_versions_are_kept() {
        for old in ["double", "hold", "sticks"] {
            let (clip, screenshot) = from_earlier_version(old).unwrap();
            assert!(Gesture::parse(clip).is_some() && Gesture::parse(screenshot).is_some());
        }
        assert_eq!(from_earlier_version("twice:create"), None);
    }

    #[test]
    fn a_new_choice_applies_at_once() {
        let start = Instant::now();
        let mut watcher = Watcher::new(DEFAULT_CLIP, DEFAULT_SCREENSHOT);
        watcher.update(&create_down(), start);
        assert!(watcher.is_busy());
        watcher.follow(DEFAULT_CLIP, DEFAULT_SCREENSHOT);
        assert!(watcher.is_busy(), "the same choice changes nothing");
        watcher.follow("tap:mute", DEFAULT_SCREENSHOT);
        assert!(!watcher.is_busy());
    }
}
