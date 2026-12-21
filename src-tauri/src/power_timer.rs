//! Sleep or shutdown later: after some time, when the game closes, or when the downloads are done.
//! Lives here and not in the interface, which is asleep behind a game.

use crate::*;
use std::sync::Mutex;

/// Time left to cancel once the warning is shown.
const WARNING: Duration = Duration::from_secs(120);
/// A store pauses between downloading and installing, a launcher closes before its game opens.
const GAME_SETTLE: Duration = Duration::from_secs(15);
const DOWNLOADS_SETTLE: Duration = Duration::from_secs(90);
/// Longer than this between two ticks, the PC was asleep: nobody asked for it to go back to sleep.
const ASLEEP: Duration = Duration::from_secs(45);
const TICK: Duration = Duration::from_secs(2);
const MAX_MINUTES: u32 = 12 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Until {
    Minutes(u32),
    GameEnd,
    DownloadsEnd,
}

impl Until {
    pub fn parse(kind: &str, minutes: Option<u32>) -> Result<Self, String> {
        match (kind, minutes) {
            ("minutes", Some(m)) if (1..=MAX_MINUTES).contains(&m) => Ok(Self::Minutes(m)),
            ("game", _) => Ok(Self::GameEnd),
            ("downloads", _) => Ok(Self::DownloadsEnd),
            _ => Err("Minuterie inconnue".to_string()),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Minutes(_) => "minutes",
            Self::GameEnd => "game",
            Self::DownloadsEnd => "downloads",
        }
    }
}

/// What the PC is doing at a tick.
#[derive(Debug, Clone, Copy)]
struct Around {
    playing: bool,
    downloading: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Wait,
    /// Last minutes: time to cancel
    Warn,
    /// The countdown stops: a game or a download started again
    Hold,
    Act,
    Forget,
}

struct Timer {
    until: Until,
    /// Known at once for a delay, only during the last minutes otherwise
    deadline: Option<Instant>,
    warned: bool,
    /// Since when what is waited for is over
    calm_since: Option<Instant>,
    last_tick: Instant,
}

impl Timer {
    fn new(until: Until, now: Instant) -> Self {
        Self {
            until,
            deadline: match until {
                Until::Minutes(m) => Some(now + Duration::from_secs(u64::from(m) * 60)),
                _ => None,
            },
            warned: false,
            calm_since: None,
            last_tick: now,
        }
    }

    fn seconds_left(&self, now: Instant) -> Option<u64> {
        self.deadline
            .map(|d| d.saturating_duration_since(now).as_secs())
    }

    fn step(&mut self, now: Instant, around: Around) -> Step {
        if now.saturating_duration_since(self.last_tick) > ASLEEP {
            return Step::Forget;
        }
        self.last_tick = now;

        let settle = match self.until {
            Until::Minutes(_) => None,
            Until::GameEnd => Some(GAME_SETTLE),
            Until::DownloadsEnd => Some(DOWNLOADS_SETTLE),
        };
        if let Some(settle) = settle {
            let busy = around.playing
                || (self.until == Until::DownloadsEnd && around.downloading);
            if busy {
                self.calm_since = None;
                self.warned = false;
                return match self.deadline.take() {
                    Some(_) => Step::Hold,
                    None => Step::Wait,
                };
            }
            let since = *self.calm_since.get_or_insert(now);
            if self.deadline.is_none() && now.saturating_duration_since(since) >= settle {
                self.deadline = Some(now + WARNING);
            }
        }

        let Some(deadline) = self.deadline else {
            return Step::Wait;
        };
        if now >= deadline {
            return Step::Act;
        }
        if !self.warned && deadline.saturating_duration_since(now) <= WARNING {
            self.warned = true;
            return Step::Warn;
        }
        Step::Wait
    }
}

/// Words of the warning, in the language of the interface.
#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct Warning {
    pub title: String,
    pub body: String,
}

/// For the interface, sent as `vesper://power-timer` (`null` when there is none).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PowerTimer {
    pub action: String,
    pub until: &'static str,
    /// `None` while the game or the downloads are not over
    pub seconds_left: Option<u64>,
}

struct Running {
    action: String,
    timer: Timer,
}

static RUNNING: Mutex<Option<Running>> = Mutex::new(None);
/// A thread stops as soon as it is no longer the latest
static GENERATION: AtomicU64 = AtomicU64::new(0);

fn running() -> std::sync::MutexGuard<'static, Option<Running>> {
    RUNNING.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn current() -> Option<PowerTimer> {
    running().as_ref().map(|r| PowerTimer {
        action: r.action.clone(),
        until: r.timer.until.name(),
        seconds_left: r.timer.seconds_left(Instant::now()),
    })
}

fn tell(app: &AppHandle) {
    let _ = app.emit("vesper://power-timer", current());
}

pub fn cancel(app: &AppHandle) {
    GENERATION.fetch_add(1, Ordering::SeqCst);
    *running() = None;
    tell(app);
}

fn around(app: &AppHandle) -> Around {
    Around {
        playing: play::is_playing()
            || commands::game::active_game_info(&app.state::<AppState>()).is_some(),
        downloading: updates::any_active(),
    }
}

/// Replaces the previous timer. `run` puts the PC to sleep or shuts it down.
pub fn set(
    app: &AppHandle,
    action: String,
    until: Until,
    warning: Warning,
    run: fn(&AppHandle, &str) -> Result<(), String>,
) -> Result<(), String> {
    let now = around(app);
    match until {
        Until::GameEnd if !now.playing => return Err("Aucun jeu n’est en cours.".to_string()),
        Until::DownloadsEnd if !now.downloading => {
            return Err("Aucun téléchargement n’est en cours.".to_string())
        }
        _ => {}
    }
    let generation = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    *running() = Some(Running {
        action: action.clone(),
        timer: Timer::new(until, Instant::now()),
    });
    tell(app);
    logs::info(format!("Minuterie : {action}, {until:?}"));

    let app = app.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(TICK);
        let around = around(&app);
        let step = {
            let mut guard = running();
            if GENERATION.load(Ordering::SeqCst) != generation {
                return;
            }
            let Some(current) = guard.as_mut() else {
                return;
            };
            let step = current.timer.step(Instant::now(), around);
            if matches!(step, Step::Act | Step::Forget) {
                *guard = None;
            }
            step
        };
        match step {
            Step::Wait => continue,
            Step::Warn => {
                let notif = overlay::OverlayNotification::new("warning", &warning.title)
                    .body(&warning.body)
                    .duration_ms(10_000);
                // Shown over the game even when the other notifications are turned off
                if gamepad::is_vesper_foreground() {
                    overlay::notify(&app, notif);
                } else {
                    overlay::notify_overlay_now(&app, notif);
                }
                tell(&app);
            }
            Step::Hold => tell(&app),
            Step::Forget => {
                logs::info("Minuterie oubliée : le PC a dormi entre-temps");
                tell(&app);
                return;
            }
            Step::Act => {
                tell(&app);
                logs::info(format!("Minuterie écoulée : {action}"));
                if let Err(err) = run(&app, &action) {
                    logs::error(format!("Minuterie : {err}"));
                    let _ = app.emit("vesper://tv-error", serde_json::json!({ "message": err }));
                }
                return;
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Clock(Instant);
    impl Clock {
        fn at(&self, seconds: u64) -> Instant {
            self.0 + Duration::from_secs(seconds)
        }
    }
    const CALM: Around = Around {
        playing: false,
        downloading: false,
    };
    const GAME: Around = Around {
        playing: true,
        downloading: false,
    };
    const DOWNLOAD: Around = Around {
        playing: false,
        downloading: true,
    };

    /// Every tick from `from` to `to`: when each step that is not `Wait` happened.
    fn run(timer: &mut Timer, clock: &Clock, from: u64, to: u64, around: Around) -> Vec<(u64, Step)> {
        (from..=to)
            .step_by(2)
            .map(|s| (s, timer.step(clock.at(s), around)))
            .filter(|(_, step)| *step != Step::Wait)
            .collect()
    }

    #[test]
    fn warns_two_minutes_before_then_acts_even_during_a_game() {
        let clock = Clock(Instant::now());
        let mut timer = Timer::new(Until::Minutes(30), clock.at(0));
        assert_eq!(timer.seconds_left(clock.at(600)), Some(1200));
        assert_eq!(
            run(&mut timer, &clock, 0, 1800, GAME),
            [(1680, Step::Warn), (1800, Step::Act)]
        );
    }

    #[test]
    fn a_closed_game_leaves_time_to_cancel_and_another_game_puts_it_off() {
        let clock = Clock(Instant::now());
        let mut timer = Timer::new(Until::GameEnd, clock.at(0));
        assert_eq!(run(&mut timer, &clock, 0, 600, GAME), []);
        assert_eq!(timer.seconds_left(clock.at(600)), None);
        // The game closes at 600
        assert_eq!(run(&mut timer, &clock, 602, 640, CALM), [(618, Step::Warn)]);
        assert_eq!(timer.seconds_left(clock.at(638)), Some(100));
        // Another one is started during the countdown
        assert_eq!(run(&mut timer, &clock, 642, 700, GAME), [(642, Step::Hold)]);
        assert_eq!(timer.seconds_left(clock.at(700)), None);
        assert_eq!(
            run(&mut timer, &clock, 702, 838, CALM),
            [(718, Step::Warn), (838, Step::Act)]
        );
    }

    #[test]
    fn downloads_may_pause_and_never_interrupt_a_game() {
        let clock = Clock(Instant::now());
        let mut timer = Timer::new(Until::DownloadsEnd, clock.at(0));
        assert_eq!(run(&mut timer, &clock, 0, 100, DOWNLOAD), []);
        // From downloading to installing
        assert_eq!(run(&mut timer, &clock, 102, 160, CALM), []);
        assert_eq!(run(&mut timer, &clock, 162, 200, DOWNLOAD), []);
        // Done, but a game is being played
        assert_eq!(run(&mut timer, &clock, 202, 900, GAME), []);
        assert_eq!(
            run(&mut timer, &clock, 902, 1112, CALM),
            [(992, Step::Warn), (1112, Step::Act)]
        );
    }

    #[test]
    fn forgotten_when_the_pc_slept_meanwhile() {
        let clock = Clock(Instant::now());
        let mut timer = Timer::new(Until::Minutes(60), clock.at(0));
        assert_eq!(timer.step(clock.at(2), CALM), Step::Wait);
        assert_eq!(timer.step(clock.at(8 * 3600), CALM), Step::Forget);
    }

    #[test]
    fn refuses_unknown_requests() {
        assert_eq!(Until::parse("minutes", Some(30)), Ok(Until::Minutes(30)));
        assert_eq!(Until::parse("game", None), Ok(Until::GameEnd));
        assert_eq!(Until::parse("downloads", None), Ok(Until::DownloadsEnd));
        assert!(Until::parse("minutes", None).is_err());
        assert!(Until::parse("minutes", Some(0)).is_err());
        assert!(Until::parse("minutes", Some(100_000)).is_err());
        assert!(Until::parse("later", None).is_err());
    }
}
