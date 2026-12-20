//! Gives the desk back when the TV disappears (unplugged, or a TV that cuts the link when turned off).

use crate::{emit_tv_error, restore_desktop_internal, switcher, AppState};
use std::sync::atomic::Ordering;
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

const TICK: Duration = Duration::from_secs(2);
/// HDMI links drop for a few seconds on every resolution or HDR change.
const PATIENCE: Duration = Duration::from_secs(9);
/// After the PC sleeps, the TV needs longer to come back; also the delay before trying again.
const LONG_PATIENCE: Duration = Duration::from_secs(40);
/// A longer gap between two ticks means the PC was asleep.
const SLEEP_GAP: Duration = Duration::from_secs(20);

struct Presence {
    missing_since: Option<Instant>,
    patience: Duration,
    last_tick: Option<Instant>,
}

impl Presence {
    fn new() -> Self {
        Self {
            missing_since: None,
            patience: PATIENCE,
            last_tick: None,
        }
    }

    /// Returns true when the TV has been missing for too long.
    fn tick(&mut self, now: Instant, present: bool) -> bool {
        let slept = self.last_tick.is_some_and(|t| now - t >= SLEEP_GAP);
        self.last_tick = Some(now);
        if slept {
            self.missing_since = None;
            self.patience = LONG_PATIENCE;
        }
        if present {
            self.missing_since = None;
            if !slept {
                self.patience = PATIENCE;
            }
            return false;
        }
        let since = *self.missing_since.get_or_insert(now);
        if now - since < self.patience {
            return false;
        }
        self.missing_since = Some(now);
        self.patience = LONG_PATIENCE;
        true
    }
}

pub fn start(app: AppHandle) {
    thread::spawn(move || {
        let mut presence = Presence::new();
        loop {
            thread::sleep(TICK);
            let state = app.state::<AppState>();
            let watching = state.tv_mode_active.load(Ordering::SeqCst)
                && !state.transition_in_progress.load(Ordering::SeqCst);
            let in_stream = state.stream_mode_active.load(Ordering::SeqCst);
            let present = !watching || {
                let profile = match state.persisted.lock() {
                    Ok(persisted) => persisted.global_profile.clone(),
                    Err(_) => continue,
                };
                if in_stream {
                    profile
                        .for_stream()
                        .map(|p| switcher::tv_is_on(&p))
                        .unwrap_or(false)
                } else {
                    switcher::tv_is_on(&profile)
                }
            };
            if presence.tick(Instant::now(), present)
                && restore_desktop_internal(&app, false).is_ok()
            {
                emit_tv_error(
                    &app,
                    if in_stream {
                        "Écran virtuel déconnecté : retour au Bureau."
                    } else {
                        "Télé éteinte ou débranchée : retour au Bureau."
                    },
                );
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secs(s: u64) -> Duration {
        Duration::from_secs(s)
    }

    #[test]
    fn short_cuts_are_ignored_and_long_ones_are_not() {
        let t = Instant::now();
        let mut p = Presence::new();
        assert!(!p.tick(t, true));
        assert!(!p.tick(t + secs(2), false));
        assert!(!p.tick(t + secs(8), false));
        assert!(!p.tick(t + secs(10), true), "the picture came back");
        assert!(!p.tick(t + secs(12), false));
        assert!(!p.tick(t + secs(20), false));
        assert!(p.tick(t + secs(22), false));
        assert!(!p.tick(t + secs(24), false), "not again at once");
    }

    #[test]
    fn the_tv_gets_more_time_after_the_pc_slept() {
        let t = Instant::now();
        let mut p = Presence::new();
        p.tick(t, true);
        let wake = t + secs(3600);
        assert!(!p.tick(wake, false));
        assert!(!p.tick(wake + secs(15), false));
        assert!(!p.tick(wake + secs(30), false));
        assert!(p.tick(wake + secs(42), false));
    }
}
