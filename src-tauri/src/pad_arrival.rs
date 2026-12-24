//! A controller that turns on can take Vesper to the TV, as on a console. Only when someone has just turned
//! it on: controllers also come back by themselves, after the PC slept or when the signal drops.

use crate::tv_watch::{time_asleep, ASLEEP};
use std::time::{Duration, Instant};

/// Controllers already on are found one after the other.
const STARTING: Duration = Duration::from_secs(30);
/// After waking up, Windows finds the controllers again.
const WAKING: Duration = Duration::from_secs(60);
/// The desk was just asked for: turning the controller off then on is not asking for the TV.
const DESK_ASKED: Duration = Duration::from_secs(60);
const BETWEEN_TWO: Duration = Duration::from_secs(60);
/// A controller whose signal drops comes back within this delay.
const DROPOUT: Duration = Duration::from_secs(5);

/// Why the desk stays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stay {
    OnTv,
    NoTvMode,
    Switching,
    JustStarted,
    JustWokeUp,
    DeskJustAsked,
    JustDone,
    SignalDropped,
    ScreenTaken,
}

/// What the PC is doing when the controller turns on.
#[derive(Debug, Clone, Copy, Default)]
pub struct Surroundings {
    pub on_tv: bool,
    /// Desktop-only and handheld modes
    pub no_tv_mode: bool,
    pub switching: bool,
    /// A game is running, or something fills the screen at the desk
    pub screen_taken: bool,
}

/// How long ago each thing happened, `None` for never.
#[derive(Debug, Clone, Copy, Default)]
struct Past {
    start: Duration,
    waking: Option<Duration>,
    desk: Option<Duration>,
    last: Option<Duration>,
    lost: Option<Duration>,
}

fn may_go(around: Surroundings, past: Past) -> Result<(), Stay> {
    let within = |since: Option<Duration>, delay| since.is_some_and(|d| d < delay);
    let reasons = [
        (around.on_tv, Stay::OnTv),
        (around.no_tv_mode, Stay::NoTvMode),
        (around.switching, Stay::Switching),
        (past.start < STARTING, Stay::JustStarted),
        (within(past.waking, WAKING), Stay::JustWokeUp),
        (within(past.desk, DESK_ASKED), Stay::DeskJustAsked),
        (within(past.last, BETWEEN_TWO), Stay::JustDone),
        (within(past.lost, DROPOUT), Stay::SignalDropped),
        (around.screen_taken, Stay::ScreenTaken),
    ];
    reasons.into_iter().find(|(met, _)| *met).map_or(Ok(()), |(_, why)| Err(why))
}

/// Follows the controllers and what happened before one turns on.
pub struct Watch {
    started: Instant,
    pads: usize,
    on_tv: bool,
    asleep: Duration,
    woke_at: Option<Instant>,
    desk_at: Option<Instant>,
    went_at: Option<Instant>,
    lost_at: Option<Instant>,
    /// When the one before was lost, for the controller that has just arrived
    lost_before: Option<Instant>,
}

impl Watch {
    pub fn new(started: Instant) -> Self {
        Self {
            started,
            pads: 0,
            on_tv: false,
            asleep: time_asleep(),
            woke_at: None,
            desk_at: None,
            went_at: None,
            lost_at: None,
            lost_before: None,
        }
    }

    /// To be called at each reading of the controllers. Returns true when one more is there.
    pub fn update(&mut self, pads: usize, on_tv: bool, now: Instant) -> bool {
        self.look(pads, on_tv, time_asleep(), now)
    }

    fn look(&mut self, pads: usize, on_tv: bool, asleep: Duration, now: Instant) -> bool {
        if asleep.saturating_sub(self.asleep) >= ASLEEP {
            self.asleep = asleep;
            self.woke_at = Some(now);
        }
        if std::mem::replace(&mut self.on_tv, on_tv) && !on_tv {
            self.desk_at = Some(now);
        }
        let before = std::mem::replace(&mut self.pads, pads);
        if pads < before {
            self.lost_at = Some(now);
        }
        let arrived = pads > before;
        if arrived {
            self.lost_before = self.lost_at.take();
        }
        arrived
    }

    pub fn arrival(&self, now: Instant, around: Surroundings) -> Result<(), Stay> {
        let since = |at: Option<Instant>| at.map(|at| now.saturating_duration_since(at));
        may_go(
            around,
            Past {
                start: now.saturating_duration_since(self.started),
                waking: since(self.woke_at),
                desk: since(self.desk_at),
                last: since(self.went_at),
                lost: since(self.lost_before),
            },
        )
    }

    pub fn went(&mut self, now: Instant) {
        self.went_at = Some(now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LONG_AGO: Duration = Duration::from_secs(3600);

    fn secs(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    fn quiet_past() -> Past {
        Past { start: LONG_AGO, ..Default::default() }
    }

    #[test]
    fn a_controller_turned_on_at_the_desk_goes_to_the_tv() {
        assert_eq!(may_go(Surroundings::default(), quiet_past()), Ok(()));
        let long_ago = Some(LONG_AGO);
        let past = Past { start: LONG_AGO, waking: long_ago, desk: long_ago, last: long_ago, lost: long_ago };
        assert_eq!(may_go(Surroundings::default(), past), Ok(()));
    }

    #[test]
    fn each_rule_is_enough_to_stay_at_the_desk() {
        let around = Surroundings::default();
        for (around, why) in [
            (Surroundings { on_tv: true, ..around }, Stay::OnTv),
            (Surroundings { no_tv_mode: true, ..around }, Stay::NoTvMode),
            (Surroundings { switching: true, ..around }, Stay::Switching),
            (Surroundings { screen_taken: true, ..around }, Stay::ScreenTaken),
        ] {
            assert_eq!(may_go(around, quiet_past()), Err(why));
        }
        let past = quiet_past();
        for (just, over, why) in [
            (Past { start: secs(29), ..past }, Past { start: secs(30), ..past }, Stay::JustStarted),
            (Past { waking: Some(secs(59)), ..past }, Past { waking: Some(secs(60)), ..past }, Stay::JustWokeUp),
            (Past { desk: Some(secs(59)), ..past }, Past { desk: Some(secs(60)), ..past }, Stay::DeskJustAsked),
            (Past { last: Some(secs(59)), ..past }, Past { last: Some(secs(60)), ..past }, Stay::JustDone),
            (Past { lost: Some(secs(4)), ..past }, Past { lost: Some(secs(5)), ..past }, Stay::SignalDropped),
        ] {
            assert_eq!(may_go(around, just), Err(why));
            assert_eq!(may_go(around, over), Ok(()), "{why:?}");
        }
    }

    /// One controller at a time: `(second, controllers, on the TV, seconds asleep)`, and what it does.
    fn play(events: &[(u64, usize, bool, u64)]) -> Vec<(u64, Result<(), Stay>)> {
        let t = Instant::now();
        let mut watch = Watch { asleep: secs(0), ..Watch::new(t) };
        let mut seen = Vec::new();
        for &(at, pads, on_tv, asleep) in events {
            let now = t + secs(at);
            if watch.look(pads, on_tv, secs(asleep), now) {
                let around = Surroundings { on_tv, ..Default::default() };
                let done = watch.arrival(now, around);
                if done.is_ok() {
                    watch.went(now);
                }
                seen.push((at, done));
            }
        }
        seen
    }

    #[test]
    fn follows_an_evening() {
        assert_eq!(
            play(&[
                (0, 1, false, 0),   // Vesper starts, the controller is already on
                (100, 0, false, 0), // turned off
                (200, 1, false, 0), // turned on from the sofa
                (205, 1, true, 0),  // on the TV
                (900, 2, true, 0),  // a friend plays too
                (2000, 1, true, 0),
                (2100, 1, false, 0), // back to the desk
                (2110, 0, false, 0),
                (2130, 1, false, 0), // too soon
                (2300, 0, false, 0),
                (2400, 1, false, 0),
            ]),
            [
                (0, Err(Stay::JustStarted)),
                (200, Ok(())),
                (900, Err(Stay::OnTv)),
                (2130, Err(Stay::DeskJustAsked)),
                (2400, Ok(())),
            ]
        );
    }

    #[test]
    fn a_controller_that_comes_back_by_itself_moves_nothing() {
        assert_eq!(
            play(&[
                (0, 1, false, 0),
                (300, 0, false, 8 * 3600), // asleep all night, seen at waking
                (303, 1, false, 8 * 3600),
                (500, 0, false, 8 * 3600), // the signal drops
                (502, 1, false, 8 * 3600),
                (900, 2, false, 8 * 3600), // a second one, while the first stays on
                (930, 1, false, 8 * 3600),
                (950, 2, false, 8 * 3600),
            ]),
            [
                (0, Err(Stay::JustStarted)),
                (303, Err(Stay::JustWokeUp)),
                (502, Err(Stay::SignalDropped)),
                (900, Ok(())),
                (950, Err(Stay::JustDone)),
            ]
        );
    }
}
