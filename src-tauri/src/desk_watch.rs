//! On the desk, a screen turned off must not light the TV. Windows keeps one layout for each set of
//! connected screens: once a screen is off, it applies another one, where the TV may be on.

use crate::displays::{self, Monitor, SavedLayout};
use crate::switcher::{self, TvSight};
use crate::{logs, AppState, TransitionGuard};
use std::sync::atomic::Ordering;
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

const TICK: Duration = Duration::from_secs(1);
/// Windows changes the layout right after it loses a screen; later, the user lit the TV.
const AFTERMATH: Duration = Duration::from_secs(10);

/// The desk as it was before a screen left.
struct Desk {
    layout: SavedLayout,
    tv_on: bool,
}

#[derive(Default)]
struct DeskWatch {
    before: Option<Desk>,
    lost_at: Option<Instant>,
}

impl DeskWatch {
    /// Returns the layout to put back when the TV was lit because a desk screen left.
    fn tick(&mut self, now: Instant, monitors: &[Monitor], desk: Desk) -> Option<SavedLayout> {
        if let Some(before) = &self.before {
            let lost = !before.layout.all_connected(monitors);
            if lost && now - *self.lost_at.get_or_insert(now) < AFTERMATH {
                if !desk.tv_on || before.tv_on || !before.layout.any_connected(monitors) {
                    return None;
                }
                self.lost_at = None;
                return self.before.take().map(|b| b.layout);
            }
        }
        self.lost_at = None;
        self.before = Some(desk);
        None
    }
}

pub fn start(app: AppHandle) {
    thread::spawn(move || {
        let mut watch = DeskWatch::default();
        loop {
            thread::sleep(TICK);
            let state = app.state::<AppState>();
            if state.tv_mode_active.load(Ordering::SeqCst)
                || state.transition_in_progress.load(Ordering::SeqCst)
            {
                watch = DeskWatch::default();
                continue;
            }
            let Ok(profile) = state.persisted.lock().map(|p| p.global_profile.clone()) else {
                continue;
            };
            let (Ok(monitors), Ok(layout)) = (displays::list_monitors(), displays::capture_layout()) else {
                continue;
            };
            let desk = Desk {
                layout,
                tv_on: switcher::tv_sight(&profile) == TvSight::On,
            };
            let put_back = watch.tick(Instant::now(), &monitors, desk);
            if put_back.is_none() && !switcher::desk_can_be_completed(&monitors) {
                continue;
            }
            let Ok(_guard) = TransitionGuard::try_acquire_quietly(
                &state.transition_in_progress,
                &app,
                "Un écran du bureau a été éteint ou rallumé",
            ) else {
                continue;
            };
            // Checked under the guard: the user may just have gone to the TV
            if state.tv_mode_active.load(Ordering::SeqCst) {
                continue;
            }
            let (what, done) = match put_back {
                Some(layout) => ("Télé laissée éteinte", switcher::keep_tv_dark(&layout)),
                None => ("Bureau complété", switcher::complete_desk()),
            };
            match done {
                Ok(()) => logs::info(format!("{what} : la disposition est retenue par Windows")),
                Err(err) => logs::error(format!("{what}, sans succès : {err}")),
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::displays::test_screens::{layout_of, monitor};

    const LG: &str = r"\\?\DISPLAY#GSM1#a&UID260#{x}";
    const M27: &str = r"\\?\DISPLAY#GBT1#a&UID264#{x}";
    const TV: &str = r"\\?\DISPLAY#HEC1#a&UID268#{x}";

    fn look(w: &mut DeskWatch, t: Instant, connected: &[&str], on: &[&str]) -> Option<Vec<String>> {
        let monitors: Vec<Monitor> = connected
            .iter()
            .enumerate()
            .map(|(i, path)| monitor(path, (0, 1, i as u32)))
            .collect();
        let desk = Desk { layout: layout_of(on), tv_on: on.contains(&TV) };
        w.tick(t, &monitors, desk)
            .map(|l| l.paths.into_iter().map(|p| p.device_path).collect())
    }

    /// 20 December 2026: the LG was turned off to spare its panel, and Windows lit the TV.
    #[test]
    fn turning_a_desk_screen_off_does_not_light_the_tv() {
        let t = Instant::now();
        let s = |n| t + Duration::from_secs(n);
        let mut w = DeskWatch::default();
        assert!(look(&mut w, s(0), &[LG, M27, TV], &[LG, M27]).is_none());
        assert!(look(&mut w, s(1), &[M27, TV], &[M27]).is_none(), "Windows takes its time");
        assert_eq!(
            look(&mut w, s(2), &[M27, TV], &[M27, TV]),
            Some(vec![LG.to_string(), M27.to_string()])
        );
        assert!(look(&mut w, s(3), &[M27, TV], &[M27]).is_none());
        assert!(look(&mut w, s(60), &[LG, M27, TV], &[LG, M27]).is_none());
    }

    #[test]
    fn a_tv_lit_by_the_user_is_left_alone() {
        let t = Instant::now();
        let s = |n| t + Duration::from_secs(n);
        let mut w = DeskWatch::default();
        look(&mut w, s(0), &[LG, M27, TV], &[LG, M27]);
        assert!(look(&mut w, s(1), &[LG, M27, TV], &[LG, M27, TV]).is_none());
        assert!(look(&mut w, s(2), &[M27, TV], &[M27, TV]).is_none(), "it was already on");
        // Long after a screen left
        let mut w = DeskWatch::default();
        look(&mut w, s(0), &[LG, M27, TV], &[LG, M27]);
        look(&mut w, s(1), &[M27, TV], &[M27]);
        look(&mut w, s(12), &[M27, TV], &[M27]);
        assert!(look(&mut w, s(30), &[M27, TV], &[M27, TV]).is_none());
    }

    #[test]
    fn the_last_screen_left_is_never_turned_off() {
        let t = Instant::now();
        let mut w = DeskWatch::default();
        look(&mut w, t, &[LG, TV], &[LG]);
        assert!(look(&mut w, t + Duration::from_secs(1), &[TV], &[TV]).is_none());
    }
}
