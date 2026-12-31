//! Gives the desk back when the TV disappears (unplugged, or a TV that cuts the link when turned off).
//! A crash of the graphics driver also makes every screen disappear for a moment: the TV is then waited
//! for.
//! Windows only knows the desk layout, and may go back to it by itself, e.g. around a game in exclusive
//! fullscreen: the TV is then connected but dark, and is lit again.
//! The PC sleeps and wakes up on the TV, as a console does. Only a TV that Windows no longer sees after
//! waking gives the desk back, and Vesper returns to it as soon as it is there again.

use crate::switcher::{self, TvSight};
use crate::{
    activate_tv_mode_internal, emit_tv_error, gamepad, launch, logs, play, relight_tv,
    restore_desktop_internal, running_game, AppState,
};
use std::sync::atomic::Ordering;
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

const TICK: Duration = Duration::from_secs(2);
/// HDMI links drop for a few seconds on every resolution or HDR change.
const PATIENCE: Duration = Duration::from_secs(9);
/// After the PC sleeps, the TV needs longer to come back; also the delay before trying again.
const LONG_PATIENCE: Duration = Duration::from_secs(40);
/// A TV still starting may come and go for this long after the PC woke up.
const WAKING: Duration = Duration::from_secs(60);
/// The two clocks of `time_asleep` are not read at the very same instant.
pub(crate) const ASLEEP: Duration = Duration::from_secs(1);

/// Loading a game in fullscreen may cut the link for longer; leaving the TV would send the game to the desk.
const PLAYING_PATIENCE: Duration = Duration::from_secs(20);
/// Insisting more would prevent leaving the TV from the settings of Windows.
const MAX_RELIGHTS: usize = 2;
const RELIGHT_WINDOW: Duration = Duration::from_secs(60);
/// Once the graphics driver restarted, Windows still moves the screens around for a few seconds.
const SETTLE: Duration = Duration::from_secs(6);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Verdict {
    Nothing,
    /// The TV has been missing for too long
    GiveUp,
    /// The graphics driver crashed, and the TV is back by itself
    Recovered,
    /// Windows left the TV connected but dark
    Relight,
}

struct Presence {
    missing_since: Option<Instant>,
    patience: Duration,
    /// The PC woke up, and the TV has not been on for good since
    woke_at: Option<Instant>,
    /// Crash of the graphics driver from which the screens have not recovered yet
    reset_at: Option<Instant>,
    was_dark: bool,
    relights: Vec<Instant>,
}

impl Presence {
    fn new() -> Self {
        Self {
            missing_since: None,
            patience: PATIENCE,
            woke_at: None,
            reset_at: None,
            was_dark: false,
            relights: Vec::new(),
        }
    }

    /// The PC slept since the last tick.
    fn woke(&mut self, now: Instant) {
        self.woke_at = Some(now);
        self.missing_since = None;
        self.patience = LONG_PATIENCE;
        self.relights.clear();
    }

    /// Did the PC wake up without the TV?
    fn since_waking(&self) -> bool {
        self.woke_at.is_some()
    }

    fn tick(&mut self, now: Instant, tv: TvSight, gpu_reset: bool, playing: bool) -> Verdict {
        let still_dark = std::mem::replace(&mut self.was_dark, tv == TvSight::Dark) && self.was_dark;
        let waking = self.woke_at.is_some_and(|t| now - t < WAKING);
        if gpu_reset {
            self.missing_since = None;
            self.patience = LONG_PATIENCE;
        }
        if gpu_reset {
            self.reset_at = Some(now);
        }
        let settled = self.reset_at.is_some_and(|t| now - t >= SETTLE);
        if tv == TvSight::On {
            self.missing_since = None;
            if settled {
                self.reset_at = None;
                self.patience = PATIENCE;
                return Verdict::Recovered;
            }
            if !waking {
                self.woke_at = None;
                if self.reset_at.is_none() {
                    self.patience = PATIENCE;
                }
            }
            return Verdict::Nothing;
        }
        self.relights.retain(|t| now - *t < RELIGHT_WINDOW);
        if still_dark
            && (settled || self.reset_at.is_none())
            && self.relights.len() < MAX_RELIGHTS
        {
            self.relights.push(now);
            self.was_dark = false;
            // The crash is told once the picture is back
            self.reset_at = self.reset_at.map(|_| now);
            self.missing_since = Some(now);
            self.patience = if waking { LONG_PATIENCE } else { PATIENCE };
            return Verdict::Relight;
        }
        let since = *self.missing_since.get_or_insert(now);
        let patience = if playing {
            self.patience.max(PLAYING_PATIENCE)
        } else {
            self.patience
        };
        if now - since < patience {
            return Verdict::Nothing;
        }
        self.missing_since = Some(now);
        self.patience = LONG_PATIENCE;
        self.reset_at = None;
        Verdict::GiveUp
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Next {
    Wait,
    /// The TV is there again
    Return,
    /// Someone is at the desk
    Forget,
}

/// A mouse that trembles once is not someone at the desk.
const DESK_INPUTS: u8 = 2;

/// The PC woke up without its TV, and the desk was given back: the TV is waited for.
#[derive(Default)]
struct Comeback {
    last_input: Option<u32>,
    desk_inputs: u8,
    was_there: bool,
}

impl Comeback {
    /// `last_input` changes with the keyboard and the mouse, but also when a controller drives the mouse.
    fn tick(&mut self, tv: TvSight, last_input: u32, pad_in_use: bool, game_in_front: bool) -> Next {
        let used = self.last_input.replace(last_input).is_some_and(|l| l != last_input);
        if used && !pad_in_use {
            self.desk_inputs += 1;
            if self.desk_inputs >= DESK_INPUTS {
                return Next::Forget;
            }
        }
        let there = tv != TvSight::Gone && !game_in_front;
        // Seen twice: the link may only be trembling
        if std::mem::replace(&mut self.was_there, there) && there {
            Next::Return
        } else {
            Next::Wait
        }
    }
}

/// Time spent asleep since the PC started: one clock counts it, the other does not.
#[cfg(windows)]
pub(crate) fn time_asleep() -> Duration {
    use windows::Win32::System::SystemInformation::GetTickCount64;
    use windows::Win32::System::WindowsProgramming::QueryUnbiasedInterruptTime;
    let mut awake = 0u64;
    if !unsafe { QueryUnbiasedInterruptTime(&mut awake) }.as_bool() {
        return Duration::ZERO;
    }
    // In units of 100 ns
    let awake = Duration::from_micros(awake / 10);
    Duration::from_millis(unsafe { GetTickCount64() }).saturating_sub(awake)
}

#[cfg(not(windows))]
pub(crate) fn time_asleep() -> Duration {
    Duration::ZERO
}

/// What `time_asleep` said the last time the interface asked.
static TOLD: Mutex<Duration> = Mutex::new(Duration::ZERO);

/// Did the PC sleep since the last call?
pub(crate) fn has_slept() -> bool {
    let asleep = time_asleep();
    let told = std::mem::replace(&mut *TOLD.lock().unwrap_or_else(|e| e.into_inner()), asleep);
    asleep.saturating_sub(told) >= ASLEEP
}

/// Follows a TV that was missing when the PC woke up. Returns false once there is nothing left to wait for.
fn follow_comeback(app: &AppHandle, comeback: &mut Comeback) -> bool {
    let state = app.state::<AppState>();
    if state.tv_mode_active.load(Ordering::SeqCst) {
        return false;
    }
    if state.transition_in_progress.load(Ordering::SeqCst) {
        return true;
    }
    let Ok(profile) = state.persisted.lock().map(|p| p.global_profile.clone()) else {
        return true;
    };
    if profile.desktop_only || profile.handheld_mode {
        return false;
    }
    let next = comeback.tick(
        switcher::tv_sight(&profile),
        gamepad::last_other_input(),
        gamepad::pad_used_within(TICK * 2),
        gamepad::wake_belongs_to_game(),
    );
    match next {
        Next::Wait => true,
        Next::Forget => {
            logs::info("Télé absente au réveil : quelqu’un est au Bureau, on y reste");
            false
        }
        Next::Return => {
            logs::info("Télé rallumée après le réveil : Vesper y retourne");
            // A failure is told by the switch itself, and the desk stays
            let _ = activate_tv_mode_internal(app);
            false
        }
    }
}

/// Writes down what comes in front of a game on the TV: it makes a game leave exclusive fullscreen.
fn note_what_takes_the_focus(app: AppHandle) {
    thread::spawn(move || {
        let mut last = 0;
        loop {
            thread::sleep(Duration::from_millis(250));
            if !app.state::<AppState>().tv_mode_active.load(Ordering::SeqCst) || !play::is_playing() {
                last = 0;
                continue;
            }
            let pid = running_game::front_pid();
            if pid != 0 && pid != last {
                last = pid;
                let name = running_game::process_path(pid).map(|path| launch::stem(&path));
                logs::info(format!("Au premier plan : {}", name.as_deref().unwrap_or("programme protégé")));
            }
        }
    });
}

/// A game in exclusive fullscreen may lower the resolution of the TV: Windows shrinks Vesper with it, and
/// does not enlarge it when the resolution comes back.
fn keep_vesper_full(app: AppHandle) {
    thread::spawn(move || {
        let mut was_small = false;
        loop {
            thread::sleep(Duration::from_millis(250));
            let state = app.state::<AppState>();
            let vesper = (state.tv_mode_active.load(Ordering::SeqCst)
                && !state.transition_in_progress.load(Ordering::SeqCst))
            .then(|| app.get_webview_window("tv").and_then(|w| w.hwnd().ok()))
            .flatten()
            .map(|hwnd| hwnd.0 as isize);
            // Never while the game has the screen for itself: it would lose it
            let small = vesper.filter(|v| {
                running_game::is_too_small(*v) && !running_game::exclusive_fullscreen()
            });
            // Seen twice: the resolution may still be changing
            if let Some(vesper) = small.filter(|_| was_small) {
                running_game::fill_screen(vesper);
                logs::info("Vesper remis à la taille de la télé");
            }
            was_small = small.is_some();
        }
    });
}

/// How long a game keeps the same window before it is made to fill the TV: it may be about to do it itself.
const WINDOW_SETTLED: Duration = Duration::from_secs(3);

/// A game left in a window on the desk fills the TV, as on a console. Once for each window: the user, or the
/// game, may want it otherwise afterwards.
fn keep_games_full(app: AppHandle) {
    thread::spawn(move || {
        let mut seen: Option<(isize, [i32; 4], Instant)> = None;
        let mut done = 0;
        loop {
            thread::sleep(Duration::from_millis(500));
            let state = app.state::<AppState>();
            if !state.tv_mode_active.load(Ordering::SeqCst)
                || state.transition_in_progress.load(Ordering::SeqCst)
            {
                seen = None;
                continue;
            }
            let front = running_game::front_window();
            let place = Some(front)
                .filter(|front| *front != done && !running_game::exclusive_fullscreen())
                .and_then(running_game::framed_window)
                .filter(|_| front_is_the_game(&state));
            let Some(place) = place else {
                seen = None;
                continue;
            };
            match seen {
                Some((window, at, since)) if window == front && at == place => {
                    if since.elapsed() >= WINDOW_SETTLED {
                        done = front;
                        seen = None;
                        running_game::remove_frame(front);
                        running_game::fill_screen(front);
                        logs::info(if running_game::covers_screen(front) {
                            "Jeu en fenêtre : agrandi à toute la télé"
                        } else {
                            "Jeu en fenêtre : il refuse d’être agrandi"
                        });
                    }
                }
                _ => seen = Some((front, place, Instant::now())),
            }
        }
    });
}

/// Emulators and shared folders are followed by their file: their windows have menus, and are left alone.
fn front_is_the_game(state: &AppState) -> bool {
    let Some(target @ (switcher::WatchTarget::Folder(_) | switcher::WatchTarget::JavaOf(_))) =
        state.watchdog.running_target()
    else {
        return false;
    };
    running_game::process_path(running_game::front_pid()).is_some_and(|path| {
        switcher::process_path_matches_target(&path, &target)
            && !crate::launch::accepts_pointer(&path)
            && !switcher::is_companion_process(&path)
    })
}

pub fn start(app: AppHandle) {
    has_slept(); // before Vesper was open: nothing to tell
    keep_vesper_full(app.clone());
    keep_games_full(app.clone());
    note_what_takes_the_focus(app.clone());
    thread::spawn(move || {
        let mut presence = Presence::new();
        let mut witness = gpu::Witness::default();
        let mut last_sight = TvSight::On;
        let mut comeback: Option<Comeback> = None;
        let mut asleep = time_asleep();
        loop {
            thread::sleep(TICK);
            let state = app.state::<AppState>();
            let on_tv = state.tv_mode_active.load(Ordering::SeqCst);
            let watching = on_tv && !state.transition_in_progress.load(Ordering::SeqCst);
            let in_stream = state.stream_mode_active.load(Ordering::SeqCst);
            let slept = time_asleep().saturating_sub(asleep);
            if slept >= ASLEEP {
                asleep += slept;
                logs::info(format!(
                    "Réveil du PC après {} s de veille, {}",
                    slept.as_secs(),
                    if on_tv { "sur la télé" } else { "au Bureau" }
                ));
                let _ = app.emit("vesper://pc-woke", ());
                if on_tv {
                    presence.woke(Instant::now());
                }
            }
            if comeback.as_mut().is_some_and(|c| !follow_comeback(&app, c)) {
                comeback = None;
            }
            let gpu_reset = if on_tv {
                witness.saw_reset()
            } else {
                witness = gpu::Witness::default();
                presence.reset_at = None;
                false
            };
            if gpu_reset {
                logs::error("Carte graphique : le pilote a planté et a été relancé par Windows");
            }
            let tv = if !watching {
                TvSight::On
            } else {
                let profile = match state.persisted.lock() {
                    Ok(persisted) => persisted.global_profile.clone(),
                    Err(_) => continue,
                };
                if in_stream {
                    profile
                        .for_stream()
                        .map_or(TvSight::Gone, |p| switcher::tv_sight(&p))
                } else {
                    switcher::tv_sight(&profile)
                }
            };
            if tv != last_sight {
                last_sight = tv;
                logs::info(match tv {
                    TvSight::On => "Télé : affichée",
                    TvSight::Dark => "Télé : branchée, mais Windows n’affiche plus rien dessus",
                    TvSight::Gone => "Télé : plus détectée par Windows",
                });
            }
            match presence.tick(Instant::now(), tv, gpu_reset, play::is_playing()) {
                Verdict::Nothing => {}
                Verdict::Recovered => emit_tv_error(&app, GPU_CRASHED),
                // The virtual screen of a stream has its own way of being lit: it is only waited for
                Verdict::Relight if in_stream => {}
                Verdict::Relight => {
                    if let Err(err) = relight_tv(&app) {
                        logs::error(format!("Télé non rallumée : {err}"));
                    }
                }
                Verdict::GiveUp => {
                    let expected = !in_stream && tv == TvSight::Gone && presence.since_waking();
                    if restore_desktop_internal(&app, false).is_ok() {
                        comeback = expected.then(Comeback::default);
                        emit_tv_error(
                            &app,
                            &if in_stream {
                                tr!("Écran virtuel déconnecté : retour au Bureau.")
                            } else if expected {
                                tr!("Télé introuvable au réveil : retour au Bureau. Allumez-la et Vesper y reviendra.")
                            } else {
                                tr!("Télé éteinte ou débranchée : retour au Bureau.")
                            },
                        );
                    }
                }
            }
        }
    });
}

const GPU_CRASHED: &str =
    fr!("Le pilote de la carte graphique a planté et Windows l’a relancé : le jeu a pu se fermer.");

#[cfg(windows)]
mod gpu {
    use windows::Win32::Foundation::HMODULE;
    use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
    use windows::Win32::Graphics::Direct3D11::{
        D3D11CreateDevice, ID3D11Device, D3D11_SDK_VERSION,
    };

    /// Draws nothing: Windows invalidates every Direct3D device when the graphics driver restarts.
    #[derive(Default)]
    pub struct Witness(Option<ID3D11Device>);

    impl Witness {
        /// Did the driver restart since the last look?
        pub fn saw_reset(&mut self) -> bool {
            let Some(device) = &self.0 else {
                self.0 = create();
                return false;
            };
            let lost = unsafe { device.GetDeviceRemovedReason() }.is_err();
            if lost {
                self.0 = None;
            }
            lost
        }

        #[cfg(test)]
        pub fn is_watching(&self) -> bool {
            self.0.is_some()
        }
    }

    fn create() -> Option<ID3D11Device> {
        let mut device = None;
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                Default::default(),
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                None,
            )
        }
        .ok()?;
        device
    }
}

#[cfg(not(windows))]
mod gpu {
    #[derive(Default)]
    pub struct Witness;

    impl Witness {
        pub fn saw_reset(&mut self) -> bool {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::TvSight::{Dark, Gone, On};
    use super::*;

    fn secs(s: u64) -> Duration {
        Duration::from_secs(s)
    }

    #[test]
    fn short_cuts_are_ignored_and_long_ones_are_not() {
        let t = Instant::now();
        let mut p = Presence::new();
        let mut gives_up = |s, tv| p.tick(t + secs(s), tv, false, false) == Verdict::GiveUp;
        assert!(!gives_up(0, On));
        assert!(!gives_up(2, Gone));
        assert!(!gives_up(8, Gone));
        assert!(!gives_up(10, On), "the picture came back");
        assert!(!gives_up(12, Gone));
        assert!(!gives_up(20, Gone));
        assert!(gives_up(22, Gone));
        assert!(!gives_up(24, Gone), "not again at once");
    }

    #[test]
    fn the_tv_gets_more_time_after_the_pc_slept() {
        let t = Instant::now();
        let mut p = Presence::new();
        p.tick(t, On, false, false);
        let wake = t + secs(3600);
        p.woke(wake);
        assert_eq!(p.tick(wake, Gone, false, false), Verdict::Nothing);
        assert_eq!(p.tick(wake + secs(15), Gone, false, false), Verdict::Nothing);
        assert_eq!(p.tick(wake + secs(30), Gone, false, false), Verdict::Nothing);
        assert_eq!(p.tick(wake + secs(42), Gone, false, false), Verdict::GiveUp);
        assert!(p.since_waking(), "the TV is waited for");
    }

    /// Windows still lists the TV for an instant, then loses it while it starts.
    #[test]
    fn a_tv_seen_for_an_instant_on_waking_still_gets_its_time() {
        let t = Instant::now();
        let mut p = Presence::new();
        p.woke(t);
        assert_eq!(p.tick(t, On, false, false), Verdict::Nothing);
        assert_eq!(p.tick(t + secs(2), On, false, false), Verdict::Nothing);
        for s in (4..44).step_by(2) {
            assert_eq!(p.tick(t + secs(s), Gone, false, false), Verdict::Nothing, "{s} s");
        }
        assert_eq!(p.tick(t + secs(44), Gone, false, false), Verdict::GiveUp);
    }

    #[test]
    fn a_tv_turned_off_long_after_waking_is_not_waited_for() {
        let t = Instant::now();
        let mut p = Presence::new();
        p.woke(t);
        p.tick(t + secs(70), On, false, false);
        assert_eq!(p.tick(t + secs(72), Gone, false, false), Verdict::Nothing);
        assert_eq!(p.tick(t + secs(82), Gone, false, false), Verdict::GiveUp);
        assert!(!p.since_waking());
    }

    #[test]
    fn a_tv_dark_on_waking_is_lit_again_and_keeps_its_time() {
        let t = Instant::now();
        let mut p = Presence::new();
        p.woke(t);
        assert_eq!(p.tick(t, Dark, false, false), Verdict::Nothing);
        assert_eq!(p.tick(t + secs(2), Dark, false, false), Verdict::Relight);
        for s in (4..42).step_by(2) {
            assert_eq!(p.tick(t + secs(s), Gone, false, false), Verdict::Nothing, "{s} s");
        }
        assert_eq!(p.tick(t + secs(42), Gone, false, false), Verdict::GiveUp);
    }

    #[test]
    fn vesper_goes_back_to_the_tv_once_it_is_really_there() {
        let mut c = Comeback::default();
        assert_eq!(c.tick(Gone, 10, false, false), Next::Wait);
        assert_eq!(c.tick(Dark, 10, false, false), Next::Wait, "a link that trembles");
        assert_eq!(c.tick(Gone, 10, false, false), Next::Wait);
        assert_eq!(c.tick(Dark, 10, false, false), Next::Wait);
        assert_eq!(c.tick(Dark, 10, false, false), Next::Return);
    }

    #[test]
    fn the_keyboard_or_the_mouse_keeps_the_desk() {
        let mut c = Comeback::default();
        c.tick(Gone, 10, false, false);
        assert_eq!(c.tick(Gone, 20, false, false), Next::Wait, "a mouse may tremble once");
        assert_eq!(c.tick(Gone, 30, false, false), Next::Forget);
    }

    #[test]
    fn a_controller_driving_the_mouse_is_not_someone_at_the_desk() {
        let mut c = Comeback::default();
        for input in 0..20 {
            assert_eq!(c.tick(Gone, input, true, false), Next::Wait);
        }
        assert_eq!(c.tick(Dark, 20, true, false), Next::Wait);
        assert_eq!(c.tick(Dark, 20, false, false), Next::Return);
    }

    #[test]
    fn screens_never_change_under_a_game_at_the_desk() {
        let mut c = Comeback::default();
        for _ in 0..5 {
            assert_eq!(c.tick(Dark, 10, false, true), Next::Wait);
        }
        c.tick(Dark, 10, false, false);
        assert_eq!(c.tick(Dark, 10, false, false), Next::Return);
    }

    #[cfg(windows)]
    #[test]
    fn time_asleep_does_not_grow_while_awake() {
        let before = time_asleep();
        thread::sleep(Duration::from_millis(1500));
        assert!(time_asleep().saturating_sub(before) < ASLEEP);
        has_slept();
        assert!(!has_slept(), "the interface only hears of it once");
    }

    /// 20 December 2026: the screens left 4 s before the driver had restarted, and the desk came back
    /// at the 10th second.
    #[test]
    fn a_crash_of_the_graphics_driver_is_not_a_tv_turned_off() {
        let t = Instant::now();
        let mut p = Presence::new();
        p.tick(t, On, false, false);
        assert_eq!(p.tick(t + secs(2), Gone, false, false), Verdict::Nothing);
        assert_eq!(p.tick(t + secs(4), Gone, false, false), Verdict::Nothing);
        assert_eq!(p.tick(t + secs(6), Gone, true, false), Verdict::Nothing);
        assert_eq!(p.tick(t + secs(12), Gone, false, false), Verdict::Nothing);
        assert_eq!(p.tick(t + secs(14), Dark, false, false), Verdict::Nothing);
        assert_eq!(p.tick(t + secs(16), Dark, false, false), Verdict::Relight);
        assert_eq!(p.tick(t + secs(18), On, false, false), Verdict::Nothing, "said once");
    }

    /// 20 December 2026, second try: Windows put Fortnite on the desk screens without any crash.
    #[test]
    fn a_tv_left_by_windows_is_lit_again_but_not_forever() {
        let t = Instant::now();
        let mut p = Presence::new();
        let mut tick = |s, tv| p.tick(t + secs(s), tv, false, true);
        assert_eq!(tick(0, On), Verdict::Nothing);
        assert_eq!(tick(2, Dark), Verdict::Nothing, "a change in progress");
        assert_eq!(tick(4, Dark), Verdict::Relight);
        assert_eq!(tick(6, On), Verdict::Nothing);
        assert_eq!(tick(8, Dark), Verdict::Nothing);
        assert_eq!(tick(10, Dark), Verdict::Relight);
        for s in (12..30).step_by(2) {
            assert_eq!(tick(s, Dark), Verdict::Nothing);
        }
        assert_eq!(tick(30, Dark), Verdict::GiveUp, "the desk is really wanted");
    }

    #[test]
    fn a_running_game_gives_the_tv_more_time() {
        let t = Instant::now();
        let mut p = Presence::new();
        assert_eq!(p.tick(t, Gone, false, true), Verdict::Nothing);
        assert_eq!(p.tick(t + secs(18), Gone, false, true), Verdict::Nothing);
        assert_eq!(p.tick(t + secs(20), Gone, false, true), Verdict::GiveUp);
    }

    #[test]
    fn a_tv_back_by_itself_after_a_crash_is_left_alone() {
        let t = Instant::now();
        let mut p = Presence::new();
        assert_eq!(p.tick(t, On, true, false), Verdict::Nothing);
        assert_eq!(p.tick(t + secs(2), Dark, false, false), Verdict::Nothing, "screens still moving");
        assert_eq!(p.tick(t + secs(6), On, false, false), Verdict::Recovered);
        assert_eq!(p.tick(t + secs(8), On, false, false), Verdict::Nothing);
    }

    #[test]
    fn a_tv_that_never_returns_after_a_crash_gives_the_desk_back() {
        let t = Instant::now();
        let mut p = Presence::new();
        p.tick(t, Gone, true, false);
        for s in (2..40).step_by(2) {
            assert_eq!(p.tick(t + secs(s), Gone, false, false), Verdict::Nothing);
        }
        assert_eq!(p.tick(t + secs(40), Gone, false, false), Verdict::GiveUp);
    }

    /// Needs a graphics card: `cargo test -- --ignored a_healthy_driver`
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn a_healthy_driver_is_not_reported_as_crashed() {
        let mut witness = gpu::Witness::default();
        for _ in 0..3 {
            assert!(!witness.saw_reset());
            assert!(witness.is_watching());
        }
    }
}
