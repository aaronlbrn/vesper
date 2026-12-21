//! On the desk, a screen turned off must not light the TV. Windows keeps one layout for each set of
//! connected screens: once a screen is off, it applies another one, where the TV may be on.
//!
//! Event-driven via `WM_DISPLAYCHANGE` so Vesper consumes zero CPU and performs zero CCD queries
//! while idle (and stays completely dormant in desktop-only or handheld mode).

use crate::displays::{self, Monitor, SavedLayout};
use crate::switcher::{self, TvSight};
use crate::{logs, AppState, TransitionGuard};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

/// Poll interval ONLY while waiting out the 10-second aftermath of a display change.
const AFTERMATH_TICK: Duration = Duration::from_secs(1);
/// Safety fallback interval when no `WM_DISPLAYCHANGE` occurred (baseline refresh).
const IDLE_CHECK: Duration = Duration::from_secs(30);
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

    fn in_aftermath(&self) -> bool {
        self.lost_at.is_some()
    }
}

#[cfg(windows)]
fn spawn_display_change_listener(signal: Arc<(Mutex<u64>, Condvar)>) {
    use std::sync::OnceLock;
    use windows::core::w;
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, RegisterClassW,
        TranslateMessage, CS_HREDRAW, CS_VREDRAW, MSG, WM_DISPLAYCHANGE, WNDCLASSW,
        WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
    };

    static SIGNAL: OnceLock<Arc<(Mutex<u64>, Condvar)>> = OnceLock::new();
    let _ = SIGNAL.set(signal);

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if msg == WM_DISPLAYCHANGE {
            if let Some(sig) = SIGNAL.get() {
                if let Ok(mut seq) = sig.0.lock() {
                    *seq = seq.wrapping_add(1);
                    sig.1.notify_all();
                }
            }
        }
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }

    thread::spawn(move || unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let class_name = w!("VesperDeskWatchWindow");
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinst.into(),
            lpszClassName: class_name,
            ..Default::default()
        };
        let _ = RegisterClassW(&wc);
        // Top-level invisible popup window (WM_DISPLAYCHANGE is broadcast to top-level windows only).
        let Ok(hwnd) = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class_name,
            w!(""),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(hinst.into()),
            None,
        ) else {
            return;
        };
        let _ = hwnd;
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    });
}

#[cfg(not(windows))]
fn spawn_display_change_listener(_signal: Arc<(Mutex<u64>, Condvar)>) {}

pub fn start(app: AppHandle) {
    let signal = Arc::new((Mutex::new(0u64), Condvar::new()));
    spawn_display_change_listener(Arc::clone(&signal));

    thread::spawn(move || {
        let mut watch = DeskWatch::default();
        let mut last_seq = 0u64;
        let mut rapid_until: Option<Instant> = None;

        loop {
            let timeout = if watch.in_aftermath()
                || rapid_until.is_some_and(|until| Instant::now() < until)
            {
                AFTERMATH_TICK
            } else {
                IDLE_CHECK
            };

            {
                let (lock, cvar) = &*signal;
                let guard = lock.lock().unwrap_or_else(|e| e.into_inner());
                if *guard == last_seq {
                    let (guard, _) = cvar
                        .wait_timeout(guard, timeout)
                        .unwrap_or_else(|e| e.into_inner());
                    if *guard != last_seq {
                        last_seq = *guard;
                        rapid_until = Some(Instant::now() + AFTERMATH);
                    }
                } else {
                    last_seq = *guard;
                    rapid_until = Some(Instant::now() + AFTERMATH);
                }
            }

            let state = app.state::<AppState>();
            if state.tv_mode_active.load(Ordering::SeqCst)
                || state.transition_in_progress.load(Ordering::SeqCst)
            {
                watch = DeskWatch::default();
                rapid_until = None;
                continue;
            }
            let Ok(profile) = state.persisted.lock().map(|p| p.global_profile.clone()) else {
                continue;
            };
            // Dormant when user has no TV or is in handheld mode
            if profile.desktop_only || profile.handheld_mode {
                watch = DeskWatch::default();
                rapid_until = None;
                continue;
            }

            let (Ok(monitors), Ok(layout)) = (displays::list_monitors(), displays::capture_layout())
            else {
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

    const DESK_1: &str = r"\\?\DISPLAY#MON1#a&UID260#{x}";
    const DESK_2: &str = r"\\?\DISPLAY#MON2#a&UID264#{x}";
    const TV: &str = r"\\?\DISPLAY#TV01#a&UID268#{x}";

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

    #[test]
    fn turning_a_desk_screen_off_does_not_light_the_tv() {
        let t = Instant::now();
        let s = |n| t + Duration::from_secs(n);
        let mut w = DeskWatch::default();
        assert!(look(&mut w, s(0), &[DESK_1, DESK_2, TV], &[DESK_1, DESK_2]).is_none());
        assert!(look(&mut w, s(1), &[DESK_2, TV], &[DESK_2]).is_none(), "Windows takes its time");
        assert_eq!(
            look(&mut w, s(2), &[DESK_2, TV], &[DESK_2, TV]),
            Some(vec![DESK_1.to_string(), DESK_2.to_string()])
        );
        assert!(look(&mut w, s(3), &[DESK_2, TV], &[DESK_2]).is_none());
        assert!(look(&mut w, s(60), &[DESK_1, DESK_2, TV], &[DESK_1, DESK_2]).is_none());
    }

    #[test]
    fn a_tv_lit_by_the_user_is_left_alone() {
        let t = Instant::now();
        let s = |n| t + Duration::from_secs(n);
        let mut w = DeskWatch::default();
        look(&mut w, s(0), &[DESK_1, DESK_2, TV], &[DESK_1, DESK_2]);
        assert!(look(&mut w, s(1), &[DESK_1, DESK_2, TV], &[DESK_1, DESK_2, TV]).is_none());
        assert!(look(&mut w, s(2), &[DESK_2, TV], &[DESK_2, TV]).is_none(), "it was already on");
        // Long after a screen left
        let mut w = DeskWatch::default();
        look(&mut w, s(0), &[DESK_1, DESK_2, TV], &[DESK_1, DESK_2]);
        look(&mut w, s(1), &[DESK_2, TV], &[DESK_2]);
        look(&mut w, s(12), &[DESK_2, TV], &[DESK_2]);
        assert!(look(&mut w, s(30), &[DESK_2, TV], &[DESK_2, TV]).is_none());
    }

    #[test]
    fn the_last_screen_left_is_never_turned_off() {
        let t = Instant::now();
        let mut w = DeskWatch::default();
        look(&mut w, t, &[DESK_1, TV], &[DESK_1]);
        assert!(look(&mut w, t + Duration::from_secs(1), &[TV], &[TV]).is_none());
    }
}
