//! Games opened without Vesper: their last seconds are kept for a clip, like those of the others.
//!
//! Only what is certainly a game is recorded: one of the library, or one that Windows itself knows as a game.

use crate::{processes, running_game};
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Manager};

const LOOK: Duration = Duration::from_secs(3);
/// Closed for that many looks: games restart themselves.
const GONE_LOOKS: u8 = 4;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Front {
    path: String,
    title: String,
}

#[derive(Debug, PartialEq, Eq)]
enum Step {
    Nothing,
    /// Start, or go on with, this one
    Record(String),
    Stop(String),
}

#[derive(Default)]
struct Watch {
    /// Seen once: a window may only be passing by
    passing: Option<String>,
    recorded: Option<Front>,
    gone: u8,
}

impl Watch {
    /// `playing`: title of the game started from Vesper. `is_open`: is this program still running?
    fn step(&mut self, playing: Option<&str>, front: Option<Front>, is_open: impl FnOnce(&str) -> bool) -> Step {
        if let Some(playing) = playing {
            self.passing = None;
            // The same game, now followed by Vesper, keeps what was already recorded
            return match self.recorded.take() {
                Some(ours) if ours.title != playing => Step::Stop(ours.title),
                _ => Step::Nothing,
            };
        }
        if let Some(front) = front {
            let same = self.recorded.as_ref().is_some_and(|r| r.path == front.path);
            if !same && self.passing.as_deref() != Some(&front.path) {
                self.passing = Some(front.path);
                return Step::Nothing;
            }
            self.passing = None;
            self.gone = 0;
            if let Some(before) = self.recorded.take_if(|r| r.title != front.title && !same) {
                // Its place is given at the next look
                self.passing = Some(front.path);
                return Step::Stop(before.title);
            }
            let title = self.recorded.get_or_insert(front).title.clone();
            return Step::Record(title);
        }
        self.passing = None;
        let Some(recorded) = &self.recorded else {
            return Step::Nothing;
        };
        self.gone = if is_open(&recorded.path) { 0 } else { self.gone + 1 };
        if self.gone < GONE_LOOKS {
            return Step::Nothing;
        }
        self.gone = 0;
        self.recorded.take().map_or(Step::Nothing, |r| Step::Stop(r.title))
    }
}

/// Is this program on the list Windows keeps of the games of this PC?
#[cfg(windows)]
fn windows_knows(path: &str) -> bool {
    use crate::stores::win_reg::{list_subkeys, read_string};
    use windows::Win32::System::Registry::HKEY_CURRENT_USER;
    const GAMES: &str = r"System\GameConfigStore\Children";
    let path = crate::switcher::normalize_windows_path(path);
    list_subkeys(HKEY_CURRENT_USER, GAMES).iter().any(|key| {
        read_string(HKEY_CURRENT_USER, &format!(r"{GAMES}\{key}"), "MatchedExeFullPath")
            .is_some_and(|known| crate::switcher::normalize_windows_path(&known) == path)
    })
}

#[cfg(not(windows))]
fn windows_knows(_path: &str) -> bool {
    false
}

/// Starts looking, for as long as Vesper is open. Costs one question about the window in front.
pub fn start(app: AppHandle) {
    thread::spawn(move || {
        let mut watch = Watch::default();
        // The list of Windows is only read again for another program
        let mut judged: Option<(String, Option<String>)> = None;
        loop {
            thread::sleep(LOOK);
            let playing = crate::play::now_playing().map(|g| g.title);
            let front = running_game::foreground_game().filter(|_| playing.is_none());
            let monitor = front.as_ref().map(|(window, ..)| running_game::monitor_of(*window));
            let front = front.and_then(|(_, path, window_title)| {
                if judged.as_ref().is_none_or(|(known, _)| *known != path) {
                    let title = crate::library_title_of(&app.state::<crate::AppState>(), &path)
                        .or_else(|| windows_knows(&path).then_some(window_title));
                    judged = Some((path.clone(), title));
                }
                let title = judged.as_ref()?.1.clone()?;
                Some(Front { path, title })
            });
            let is_open = |path: &str| processes::recent(processes::SHARED).iter().any(|p| p.path == path);
            match watch.step(playing.as_deref(), front, is_open) {
                Step::Nothing => {}
                Step::Record(title) => {
                    if let Some(monitor) = monitor {
                        crate::record_game(&app, &title, monitor);
                    }
                }
                Step::Stop(title) => crate::stop_recording(&title),
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hades() -> Option<Front> {
        Some(Front { path: r"D:\Hades\Hades.exe".into(), title: "Hades".into() })
    }

    fn celeste() -> Option<Front> {
        Some(Front { path: r"D:\Celeste\Celeste.exe".into(), title: "Celeste".into() })
    }

    #[test]
    fn a_game_is_recorded_once_it_stays_in_front_and_until_it_closes() {
        let mut watch = Watch::default();
        assert_eq!(watch.step(None, hades(), |_| true), Step::Nothing, "it may only be passing by");
        assert_eq!(watch.step(None, hades(), |_| true), Step::Record("Hades".into()));
        assert_eq!(watch.step(None, None, |_| true), Step::Nothing, "minimised, still open");
        assert_eq!(watch.step(None, hades(), |_| true), Step::Record("Hades".into()));
        for _ in 1..GONE_LOOKS {
            assert_eq!(watch.step(None, None, |_| false), Step::Nothing);
        }
        assert_eq!(watch.step(None, None, |_| false), Step::Stop("Hades".into()));
        assert_eq!(watch.step(None, None, |_| false), Step::Nothing);
    }

    #[test]
    fn a_game_started_from_vesper_comes_first() {
        let mut watch = Watch::default();
        watch.step(None, hades(), |_| true);
        watch.step(None, hades(), |_| true);
        assert_eq!(watch.step(Some("Celeste"), None, |_| true), Step::Stop("Hades".into()));
        assert_eq!(watch.step(Some("Celeste"), None, |_| true), Step::Nothing);
    }

    #[test]
    fn the_same_game_taken_over_by_vesper_keeps_its_recording() {
        let mut watch = Watch::default();
        watch.step(None, hades(), |_| true);
        watch.step(None, hades(), |_| true);
        assert_eq!(watch.step(Some("Hades"), None, |_| true), Step::Nothing);
    }

    #[test]
    fn another_game_takes_the_place_of_the_first_one() {
        let mut watch = Watch::default();
        watch.step(None, hades(), |_| true);
        watch.step(None, hades(), |_| true);
        assert_eq!(watch.step(None, celeste(), |_| true), Step::Nothing);
        assert_eq!(watch.step(None, celeste(), |_| true), Step::Stop("Hades".into()));
        assert_eq!(watch.step(None, celeste(), |_| true), Step::Record("Celeste".into()));
    }
}
