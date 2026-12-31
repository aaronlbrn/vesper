//! From « Jouer » to the game on screen: follows the start of a game, then puts its window in front.
//! Only public window functions are used, the game itself is never touched.

use crate::game_exit::{self, GameExit};
use crate::running_game::{self, GameWindow};
use crate::switcher::{find_game_pids, WatchTarget};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

const POLL: Duration = Duration::from_millis(250);
/// A window that does not fill the screen may be a loading picture: it has to stay that long.
const SMALL_WINDOW_DELAY: Duration = Duration::from_secs(5);
/// In front for that long, a window was not only passing by.
const SETTLED: Duration = Duration::from_millis(1200);
/// Games replace their first window: they are still followed for a moment once in front.
const FOLLOW_UP: Duration = Duration::from_secs(12);
const SLOW_AFTER: Duration = Duration::from_secs(25);
/// Lunar Client updates itself first, then Minecraft takes about twenty seconds to open a window.
const LUNAR_SLOW_AFTER: Duration = Duration::from_secs(60);
/// The launcher needs a moment to open, and then waits for the player.
const PLAY_THERE_AFTER: Duration = Duration::from_secs(3);
const REFUSED_AFTER: Duration = Duration::from_secs(8);
/// Games restart themselves: gone for that long, it has closed.
const GONE_AFTER: Duration = Duration::from_secs(15);
const GIVE_UP_AFTER: Duration = Duration::from_secs(600);
/// Nothing tells what the game is: the screen only stays a moment.
const BLIND_DELAY: Duration = Duration::from_secs(8);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LaunchState {
    /// The shop was asked to start the game
    Starting,
    /// Nothing on screen after a while: the launcher may be waiting for something
    Slow,
    /// The game is open, but Windows keeps it behind
    Behind,
    /// The game is in front, the launch screen can go
    Front,
    Failed,
    /// Followed no more: the user went elsewhere, or nothing more will be known
    Ended,
}

#[derive(Debug, Clone, Serialize)]
struct LaunchEvent {
    game_id: String,
    state: LaunchState,
    message: Option<String>,
}

/// Launch being followed. Anything that changes it stops the previous one.
static CURRENT: AtomicU64 = AtomicU64::new(0);

/// Vesper's window while its launch screen hides the launchers, 0 otherwise.
static COVER: AtomicIsize = AtomicIsize::new(0);
/// The game itself has the focus: the controller is its own.
static GAME_HAS_FOCUS: AtomicBool = AtomicBool::new(false);

/// The user went somewhere else: the game must not come in front by itself any more.
/// Returns whether the launch screen was hiding the launchers.
pub fn cancel() -> bool {
    CURRENT.fetch_add(1, Ordering::SeqCst);
    uncover(None)
}

/// The windows of the launchers open behind the launch screen.
fn cover(app: &AppHandle, hides: Hides) {
    let Some(vesper) = app.get_webview_window("tv").and_then(|w| w.hwnd().ok()) else {
        return;
    };
    let vesper = vesper.0 as isize;
    if hides == Hides::Nothing || (hides == Hides::Launchers && !running_game::is_shown(vesper)) {
        return;
    }
    GAME_HAS_FOCUS.store(false, Ordering::SeqCst);
    COVER.store(vesper, Ordering::SeqCst);
    running_game::cover_everything(vesper);
}

/// Vesper goes behind `front` when there is one, and stays visible otherwise.
fn uncover(front: Option<isize>) -> bool {
    let vesper = COVER.swap(0, Ordering::SeqCst);
    if vesper == 0 {
        return false;
    }
    match front {
        Some(front) if front != 0 && running_game::exclusive_fullscreen() => {
            thread::spawn(move || go_behind_later(vesper, front));
        }
        Some(front) if front != 0 => running_game::put_behind(vesper, front),
        _ => running_game::stop_covering(vesper),
    }
    true
}

/// Moving a window that covers the screen makes a game lose exclusive fullscreen, more than once out of two
/// with Slime Rancher. Vesper is not seen meanwhile, and moves once the game has left that mode.
fn go_behind_later(vesper: isize, front: isize) {
    let mut left = LeftExclusive::default();
    while !left.look(running_game::exclusive_fullscreen()) {
        thread::sleep(EXCLUSIVE_POLL);
    }
    if COVER.load(Ordering::SeqCst) != 0 {
        return; // Another launch is being hidden
    }
    if running_game::owns_front(vesper) {
        running_game::stop_covering(vesper);
    } else {
        running_game::put_behind(vesper, front);
    }
}

const EXCLUSIVE_POLL: Duration = Duration::from_millis(100);

/// A game changing its resolution leaves exclusive fullscreen for an instant only.
#[derive(Default)]
struct LeftExclusive(u32);

impl LeftExclusive {
    fn look(&mut self, exclusive: bool) -> bool {
        self.0 = if exclusive { 0 } else { self.0 + 1 };
        self.0 >= 2
    }
}

/// What stays behind the launch screen until the game is there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Hides {
    Nothing,
    /// On the TV
    Everything,
    /// On the desk, where the user may go to another application
    Launchers,
}

/// On the desk, only the launchers stay hidden.
#[derive(Default)]
struct Desk {
    /// Looks in a row that found another application over Vesper
    elsewhere: u32,
    launcher: bool,
}

impl Desk {
    /// The game shows from its first window, even a small one: it may ask something. What the user opens over Vesper
    /// shows too, once seen twice: a notification passing by would uncover the launchers.
    fn gives_way(&mut self, in_front: InFront, over_vesper: bool) -> bool {
        self.elsewhere = if in_front == InFront::Other && over_vesper { self.elsewhere + 1 } else { 0 };
        in_front == InFront::Game || self.elsewhere >= 2
    }

    /// Otherwise the keys would answer a question of the launcher that nobody sees. Once each time it comes:
    /// Windows may refuse, and insisting would only disturb.
    fn takes_keyboard_back(&mut self, launcher: bool) -> bool {
        !std::mem::replace(&mut self.launcher, launcher) && launcher
    }
}

/// A message to read is no reason to take the keyboard from what the user does on the desk.
fn may_come_in_front(hides: Hides, in_front: InFront) -> bool {
    hides != Hides::Launchers || in_front != InFront::Other
}

/// The keyboard goes back to Vesper, which stays above.
fn take_keyboard_back(vesper: isize) {
    crate::foreground::force_to_front(vesper, true);
    if !is_hiding_launchers() {
        running_game::stop_covering(vesper); // Left meanwhile
    }
}

pub fn is_hiding_launchers() -> bool {
    COVER.load(Ordering::SeqCst) != 0
}

/// A launcher behind the launch screen may have the focus: the buttons still are for Vesper,
/// unless the game has focus or another fullscreen window is already covering Vesper.
pub fn pad_is_ours() -> bool {
    let cover = COVER.load(Ordering::SeqCst);
    cover != 0
        && !GAME_HAS_FOCUS.load(Ordering::SeqCst)
        && !running_game::is_covered_by_other_window(cover)
}

/// The window the launch screen must give way to, if any.
fn gives_way_to(step: Step, seen: Seen, settling: bool) -> Option<Option<isize>> {
    match step {
        Step::Show(window) => Some(Some(window)),
        // Something has to be read or answered
        Step::Tell(LaunchState::Slow | LaunchState::Behind) => Some(None),
        Step::Tell(LaunchState::Front) | Step::Wait if settling => Some(seen.window.map(|w| w.handle)),
        Step::Stop(_) => Some(seen.window.map(|w| w.handle)),
        Step::Tell(_) | Step::Wait => None,
    }
}

fn emit(app: &AppHandle, game_id: &str, state: LaunchState, message: Option<String>) {
    let _ = app.emit(
        "vesper://launch",
        LaunchEvent {
            game_id: game_id.to_string(),
            state,
            message,
        },
    );
}

/// For a game that was already running and has just been brought back.
pub fn already_in_front(app: &AppHandle, game_id: &str) {
    cancel();
    emit(app, game_id, LaunchState::Front, None);
}

/// What is on screen at one moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InFront {
    Game,
    Vesper,
    /// Launchers, the Windows desktop, or nothing
    Launcher,
    /// Something the user opened
    Other,
}

#[derive(Debug, Clone, Copy)]
struct Seen {
    running: bool,
    window: Option<GameWindow>,
    in_front: InFront,
    /// Error that stopped the file Vesper started
    crash: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Wait,
    /// Put this window in front
    Show(isize),
    Tell(LaunchState),
    Stop(LaunchState),
}

fn slow_after(game_id: &str) -> Duration {
    if game_id.starts_with("lunar:") {
        LUNAR_SLOW_AFTER
    } else {
        SLOW_AFTER
    }
}

/// Decides what to do, from what is seen at each moment.
#[derive(Debug)]
struct Follower {
    slow_after: Duration,
    told: Option<LaunchState>,
    was_running: bool,
    gone_since: Option<Duration>,
    /// Window seen and since when
    window: Option<(isize, Duration)>,
    front_since: Option<Duration>,
    behind_since: Option<Duration>,
    /// Window that was put in front, and when
    shown: Option<(isize, Duration)>,
}

impl Follower {
    fn new(slow_after: Duration) -> Self {
        Self {
            slow_after,
            told: None,
            was_running: false,
            gone_since: None,
            window: None,
            front_since: None,
            behind_since: None,
            shown: None,
        }
    }

    fn step(&mut self, now: Duration, seen: Seen) -> Step {
        if now >= GIVE_UP_AFTER {
            return Step::Stop(LaunchState::Ended);
        }
        if let Some(shown) = self.shown {
            return self.follow_up(now, shown, seen);
        }
        if !seen.running && seen.crash.is_some() {
            return Step::Stop(LaunchState::Failed);
        }
        if seen.running {
            self.was_running = true;
            self.gone_since = None;
        } else if self.was_running {
            let since = *self.gone_since.get_or_insert(now);
            if now - since >= GONE_AFTER {
                return Step::Stop(LaunchState::Failed);
            }
        }

        let Some(window) = self.ready_window(now, seen.window) else {
            self.front_since = None;
            self.behind_since = None;
            if now >= self.slow_after {
                return self.tell(LaunchState::Slow);
            }
            return Step::Wait;
        };

        match seen.in_front {
            InFront::Game => {
                self.behind_since = None;
                let since = *self.front_since.get_or_insert(now);
                if now - since < SETTLED {
                    return Step::Wait;
                }
                self.shown = Some((window, now));
                self.tell(LaunchState::Front)
            }
            // Never in front of what the user chose to look at
            InFront::Other => Step::Stop(LaunchState::Ended),
            InFront::Vesper | InFront::Launcher => {
                self.front_since = None;
                let since = *self.behind_since.get_or_insert(now);
                // Fighting any longer would only disturb: the user is told, and can ask for it
                if now - since >= REFUSED_AFTER {
                    return self.tell(LaunchState::Behind);
                }
                Step::Show(window)
            }
        }
    }

    /// The first window is often replaced by the real one, which opens behind Vesper.
    /// Going back to Vesper from the same window is a choice of the user.
    fn follow_up(&mut self, now: Duration, (shown, at): (isize, Duration), seen: Seen) -> Step {
        if now - at >= FOLLOW_UP {
            return Step::Stop(LaunchState::Ended);
        }
        match (seen.in_front, seen.window) {
            (InFront::Vesper, Some(window)) if window.handle != shown => Step::Show(window.handle),
            (InFront::Other, _) => Step::Stop(LaunchState::Ended),
            _ => Step::Wait,
        }
    }

    fn ready_window(&mut self, now: Duration, window: Option<GameWindow>) -> Option<isize> {
        let Some(window) = window else {
            self.window = None;
            return None;
        };
        let since = match self.window {
            Some((handle, since)) if handle == window.handle => since,
            _ => now,
        };
        self.window = Some((window.handle, since));
        (window.fills_screen || now - since >= SMALL_WINDOW_DELAY).then_some(window.handle)
    }

    fn tell(&mut self, state: LaunchState) -> Step {
        if self.told == Some(state) {
            return Step::Wait;
        }
        self.told = Some(state);
        Step::Tell(state)
    }
}

/// Programs that open on the way to a game, with the Windows desktop.
const LAUNCHERS: &[&str] = &[
    "steam", "steamwebhelper", "epicgameslauncher", "epicwebhelper", "eadesktop", "ealauncher", "origin",
    "ubisoftconnect", "upc", "uplay", "uplaywebcore", "battle.net", "riotclientservices", "riotclientux",
    "riotclient", "galaxyclient", "galaxyclient helper", "launcher", "launcherpatcher",
    "rockstargameslauncher", "socialclubhelper", "xboxpcapp", "gamingservicesui", "applicationframehost",
    "explorer", "easyanticheat", "easyanticheat_eos", "start_protected_game", "beservice", "consent",
    "conhost", "cmd", "prismlauncher", "multimc", "lunar client", "longshotlauncher", "hyp",
    // Those of a single game, see `stores::own_launcher`
    "games", "xstarter", "ntelauncher", "ntegloballauncher", "ntegame", "nteglobalgame", "hottalauncher", "hottagame",
    "wmgplauncher", "pclauncher", "snow_launcher", "emlauncher", "nikke_launcher", "reverse1999-launcher",
    "stellasora_en_gamelauncher", "arknights_en_gamelauncher",
];

/// Where launchers ask to sign in
const BROWSERS: &[&str] = &["chrome", "msedge", "firefox", "brave", "opera", "vivaldi"];
/// Never given a mouse: they guard a game
const GUARDS: &[&str] = &[
    "easyanticheat", "easyanticheat_eos", "start_protected_game", "beservice", "consent",
];

pub(crate) fn stem(path: &str) -> String {
    let file = path.rsplit('\\').next().unwrap_or(path).to_ascii_lowercase();
    file.strip_suffix(".exe").map(str::to_string).unwrap_or(file)
}

fn is_launcher(path: &str) -> bool {
    LAUNCHERS.contains(&stem(path).as_str())
}

/// Known web browsers (sign-in windows and fullscreen web media apps).
pub fn is_browser(path: &str) -> bool {
    BROWSERS.contains(&stem(path).as_str())
}

/// Windows the controller may act on as a mouse: known ones only, so that a game, even one started
/// without Vesper, never receives anything.
pub fn accepts_pointer(path: &str) -> bool {
    let name = stem(path);
    let name = name.as_str();
    (LAUNCHERS.contains(&name) && !GUARDS.contains(&name)) || BROWSERS.contains(&name)
}

fn who_is_in_front(game_pids: &[u32]) -> InFront {
    let pid = running_game::front_pid();
    if pid == 0 {
        InFront::Launcher
    } else if pid == std::process::id() {
        InFront::Vesper
    } else if game_pids.contains(&pid) {
        InFront::Game
    } else if running_game::process_path(pid).is_some_and(|path| is_launcher(&path)) {
        InFront::Launcher
    } else {
        InFront::Other
    }
}

/// A launcher, and not the desk of Windows: its taskbar and its questions keep the keyboard.
fn a_store_is_in_front() -> bool {
    running_game::process_path(running_game::front_pid()).is_some_and(|path| is_launcher(&path) && !is_shell(&path))
}

/// Nothing the user opened is on screen: Vesper may take it.
pub fn screen_is_free() -> bool {
    who_is_in_front(&[]) != InFront::Other
}

/// Follows the game just started until it is in front. `play_there`: « Play » is still to be pressed in its launcher,
/// which must not stay hidden.
pub fn follow(app: &AppHandle, game_id: String, title: String, target: WatchTarget, exit: Option<GameExit>, play_there: bool) {
    let on_tv = app.state::<crate::AppState>().tv_mode_active.load(Ordering::SeqCst);
    let hides = match () {
        _ if play_there => Hides::Nothing,
        _ if on_tv => Hides::Everything,
        _ => Hides::Launchers,
    };
    start(app, game_id, title, target, hides, exit, play_there);
}

/// For a game that restarted itself while the home screen was already back.
pub fn bring_back_when_ready(app: &AppHandle, title: String, target: WatchTarget) {
    start(app, String::new(), title, target, Hides::Nothing, None, false);
}

fn start(
    app: &AppHandle,
    game_id: String,
    title: String,
    target: WatchTarget,
    hides: Hides,
    mut exit: Option<GameExit>,
    play_there: bool,
) {
    cancel();
    let turn = CURRENT.load(Ordering::SeqCst);
    let app = app.clone();
    emit(&app, &game_id, LaunchState::Starting, None);
    let unknown = match &target {
        WatchTarget::Folder(path)
        | WatchTarget::ExactExe(path)
        | WatchTarget::JavaOf(path)
        | WatchTarget::Process { exe: path, .. } => path.trim().is_empty(),
    };
    // A game that cannot be recognised must not stay hidden
    if !unknown {
        cover(&app, hides);
    }
    thread::spawn(move || {
        let is_current = || CURRENT.load(Ordering::SeqCst) == turn;
        if unknown {
            thread::sleep(BLIND_DELAY);
            if is_current() {
                emit(&app, &game_id, LaunchState::Ended, None);
            }
            return;
        }

        let start = Instant::now();
        let mut follower = Follower::new(if play_there { PLAY_THERE_AFTER } else { slow_after(&game_id) });
        let mut desk = Desk::default();
        loop {
            thread::sleep(POLL);
            if !is_current() {
                return;
            }
            // Windows are being moved around by Vesper itself
            let state = app.state::<crate::AppState>();
            if state.transition_in_progress.load(Ordering::SeqCst) {
                continue;
            }
            // Asked first: a game that takes over from this file is then seen running
            let crash = exit.as_mut().and_then(GameExit::crash);
            let pids = find_game_pids(&target);
            let seen = Seen {
                running: !pids.is_empty(),
                window: running_game::main_window(&pids),
                in_front: who_is_in_front(&pids),
                crash,
            };
            GAME_HAS_FOCUS.store(seen.in_front == InFront::Game, Ordering::SeqCst);
            let step = follower.step(start.elapsed(), seen);
            if !is_current() {
                return;
            }
            let vesper = COVER.load(Ordering::SeqCst);
            let in_front = running_game::front_window();
            // Beside Vesper, on another screen, an application of the desk hides nothing
            let over_vesper = hides != Hides::Launchers
                || running_game::monitor_of(in_front) == running_game::monitor_of(vesper);
            if let Some(front) = gives_way_to(step, seen, follower.front_since.is_some()) {
                // What the user has opened stays above
                let front = match step {
                    Step::Stop(_) if seen.in_front == InFront::Other && over_vesper => Some(in_front),
                    _ => front,
                };
                // The message of the launch screen is answered with the controller
                if uncover(front) && front.is_none() && may_come_in_front(hides, seen.in_front) {
                    crate::bring_vesper_to_front(&app);
                }
            } else if hides == Hides::Launchers && vesper != 0 {
                if desk.gives_way(seen.in_front, over_vesper) || !running_game::is_shown(vesper) {
                    uncover(Some(in_front));
                } else if desk.takes_keyboard_back(seen.in_front == InFront::Launcher && a_store_is_in_front()) {
                    take_keyboard_back(vesper);
                }
            }
            match step {
                Step::Wait => {}
                Step::Show(window) => show(&app, window),
                Step::Tell(state) => emit(&app, &game_id, state, message(state, &title, seen.running, play_there)),
                Step::Stop(state) => {
                    if state == LaunchState::Failed {
                        // Trying again is not one press too many
                        if let Ok(mut last) = app.state::<crate::AppState>().last_launch.lock() {
                            *last = None;
                        }
                    }
                    let crash = crash.filter(|_| state == LaunchState::Failed);
                    if let Some(code) = crash {
                        crate::logs::error(format!("{title} s’est arrêté au démarrage : 0x{code:08X}"));
                        app.state::<crate::AppState>().watchdog.stop_waiting();
                    }
                    let message = crash
                        .map(|code| game_exit::reason(&title, code))
                        .or_else(|| message(state, &title, seen.running, play_there));
                    emit(&app, &game_id, state, message);
                    return;
                }
            }
        }
    });
}

fn message(state: LaunchState, title: &str, running: bool, play_there: bool) -> Option<String> {
    match state {
        LaunchState::Slow if running => Some(tr!("{title} est ouvert, mais n’affiche encore rien. Il se prépare peut-être.", title)),
        LaunchState::Slow if play_there => Some(tr!("Appuyez sur « Jouer » dans le launcher de {title}.", title)),
        LaunchState::Slow => Some(
            tr!("La boutique attend peut-être quelque chose : une mise à jour ou une connexion."),
        ),
        LaunchState::Behind => Some(tr!("{title} est ouvert, mais Windows le garde derrière Vesper.", title)),
        LaunchState::Failed => Some(tr!("{title} s’est fermé avant de s’afficher.", title)),
        _ => None,
    }
}

/// Windows only lets the application in front give its place: Vesper takes it first when needed.
fn show(app: &AppHandle, window: isize) {
    if running_game::put_in_front(window) {
        return;
    }
    if let Some(vesper) = app.get_webview_window("tv") {
        if vesper.is_visible().unwrap_or(false) {
            crate::logs::info("Vesper passe devant pour céder sa place au jeu");
            let _ = vesper.set_focus();
            thread::sleep(Duration::from_millis(60));
            running_game::put_in_front(window);
        }
    }
}

/// Brings what the user may have to answer in front: the game itself, or its launcher.
pub fn show_what_waits(target: Option<WatchTarget>) -> bool {
    if let Some(window) = target.and_then(|t| running_game::main_window(&find_game_pids(&t))) {
        return running_game::put_in_front(window.handle);
    }
    let pids = running_game::pids_where(|path| is_launcher(path) && !is_shell(path));
    running_game::main_window(&pids).is_some_and(|w| running_game::put_in_front(w.handle))
}

/// Windows's own programs never wait for an answer about a game.
pub(crate) fn is_shell(path: &str) -> bool {
    path.to_ascii_lowercase().contains(r"\windows\")
}

#[cfg(test)]
mod tests {
    use super::*;

    impl Default for Follower {
        fn default() -> Self {
            Self::new(SLOW_AFTER)
        }
    }

    #[test]
    fn the_launch_screen_hides_launchers_until_the_game_is_ready() {
        let mut f = Follower::default();
        let launcher = seen(None, InFront::Launcher);
        let step = f.step(at(250), launcher);
        assert_eq!(gives_way_to(step, launcher, f.front_since.is_some()), None);

        // A loading picture stays hidden, even with the focus
        let splash = seen(Some(SPLASH), InFront::Game);
        let step = f.step(at(500), splash);
        assert_eq!(gives_way_to(step, splash, f.front_since.is_some()), None);

        // The game appears at once, before it has settled
        let game = seen(Some(GAME), InFront::Game);
        let step = f.step(at(750), game);
        assert_eq!(step, Step::Wait);
        assert_eq!(gives_way_to(step, game, f.front_since.is_some()), Some(Some(GAME.handle)));
    }

    /// What the desk shows after each of these looks: true once Vesper gives way.
    fn on_the_desk<const N: usize>(looks: [(InFront, bool); N]) -> [bool; N] {
        let mut desk = Desk::default();
        looks.map(|(in_front, over_vesper)| desk.gives_way(in_front, over_vesper))
    }

    #[test]
    fn on_the_desk_launchers_stay_hidden_and_the_game_shows_at_once() {
        let launcher = (InFront::Launcher, true);
        assert_eq!(
            on_the_desk([(InFront::Vesper, false), launcher, launcher, (InFront::Game, true)]),
            [false, false, false, true]
        );
    }

    #[test]
    fn on_the_desk_vesper_gives_way_to_what_the_user_opens() {
        let other = (InFront::Other, true);
        assert_eq!(on_the_desk([other, other]), [false, true]);
        // Only passing by
        assert_eq!(on_the_desk([other, (InFront::Vesper, false), other]), [false; 3]);
        // On another screen, it hides nothing and is not hidden
        assert_eq!(on_the_desk([(InFront::Other, false); 3]), [false; 3]);
    }

    #[test]
    fn a_hidden_launcher_gives_the_keyboard_back_each_time_it_takes_it() {
        let mut desk = Desk::default();
        let seen = [false, true, true, false, true].map(|launcher| desk.takes_keyboard_back(launcher));
        assert_eq!(seen, [false, true, false, false, true]);
    }

    #[test]
    fn vesper_never_takes_the_keyboard_from_another_application_of_the_desk() {
        assert!(!may_come_in_front(Hides::Launchers, InFront::Other));
        assert!(may_come_in_front(Hides::Launchers, InFront::Launcher));
        assert!(may_come_in_front(Hides::Everything, InFront::Other));
    }

    #[test]
    fn a_change_of_resolution_is_not_the_end_of_fullscreen() {
        let mut left = LeftExclusive::default();
        let seen = [true, false, true, true, false, false].map(|exclusive| left.look(exclusive));
        assert_eq!(seen, [false, false, false, false, false, true]);
    }

    #[test]
    fn a_launcher_that_waits_is_reported_over_the_launch_screen() {
        let mut f = Follower::default();
        let launcher = seen(None, InFront::Launcher);
        let step = f.step(SLOW_AFTER, launcher);
        assert_eq!(step, Step::Tell(LaunchState::Slow));
        assert_eq!(gives_way_to(step, launcher, false), Some(None));
    }

    const GAME: GameWindow = GameWindow {
        handle: 7,
        fills_screen: true,
    };
    const SPLASH: GameWindow = GameWindow {
        handle: 3,
        fills_screen: false,
    };

    fn seen(window: Option<GameWindow>, in_front: InFront) -> Seen {
        Seen {
            running: window.is_some(),
            window,
            in_front,
            crash: None,
        }
    }

    fn at(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    #[test]
    fn shows_the_game_then_closes_once_it_stays_in_front() {
        let mut f = Follower::default();
        assert_eq!(f.step(at(400), seen(None, InFront::Vesper)), Step::Wait);
        assert_eq!(f.step(at(800), seen(Some(GAME), InFront::Vesper)), Step::Show(7));
        assert_eq!(f.step(at(1200), seen(Some(GAME), InFront::Game)), Step::Wait);
        assert_eq!(
            f.step(at(2600), seen(Some(GAME), InFront::Game)),
            Step::Tell(LaunchState::Front)
        );
        assert_eq!(f.step(at(3000), seen(Some(GAME), InFront::Vesper)), Step::Wait);
        // Its window is replaced, and Vesper is back for a moment
        let other = GameWindow { handle: 9, ..GAME };
        assert_eq!(f.step(at(5000), seen(Some(other), InFront::Vesper)), Step::Show(9));
        assert_eq!(
            f.step(at(15_000), seen(Some(other), InFront::Game)),
            Step::Stop(LaunchState::Ended)
        );
    }

    #[test]
    fn a_loading_picture_is_not_the_game() {
        let mut f = Follower::default();
        assert_eq!(f.step(at(400), seen(Some(SPLASH), InFront::Vesper)), Step::Wait);
        assert_eq!(f.step(at(3000), seen(Some(SPLASH), InFront::Vesper)), Step::Wait);
        assert_eq!(f.step(at(3400), seen(Some(GAME), InFront::Vesper)), Step::Show(7));
        // A game that really runs in a small window is shown too
        let mut f = Follower::default();
        f.step(at(400), seen(Some(SPLASH), InFront::Vesper));
        assert_eq!(f.step(at(5500), seen(Some(SPLASH), InFront::Vesper)), Step::Show(3));
    }

    #[test]
    fn never_covers_what_the_user_opened() {
        let mut f = Follower::default();
        assert_eq!(f.step(at(400), seen(None, InFront::Other)), Step::Wait);
        assert_eq!(
            f.step(at(800), seen(Some(GAME), InFront::Other)),
            Step::Stop(LaunchState::Ended)
        );
    }

    #[test]
    fn says_when_it_is_slow_or_kept_behind() {
        let mut f = Follower::default();
        assert_eq!(
            f.step(at(25_000), seen(None, InFront::Launcher)),
            Step::Tell(LaunchState::Slow)
        );
        assert_eq!(f.step(at(26_000), seen(None, InFront::Launcher)), Step::Wait);
        assert_eq!(f.step(at(30_000), seen(Some(GAME), InFront::Vesper)), Step::Show(7));
        assert_eq!(
            f.step(at(38_500), seen(Some(GAME), InFront::Vesper)),
            Step::Tell(LaunchState::Behind)
        );
        assert_eq!(f.step(at(39_000), seen(Some(GAME), InFront::Vesper)), Step::Wait);
        // Shown at last, on demand
        f.step(at(40_000), seen(Some(GAME), InFront::Game));
        assert_eq!(
            f.step(at(41_500), seen(Some(GAME), InFront::Game)),
            Step::Tell(LaunchState::Front)
        );
    }

    #[test]
    fn lunar_client_has_more_time_before_it_is_called_slow() {
        let mut f = Follower::new(slow_after("lunar:2fda-18"));
        let launcher = seen(None, InFront::Launcher);
        assert_eq!(f.step(at(45_000), launcher), Step::Wait);
        assert_eq!(f.step(at(60_000), launcher), Step::Tell(LaunchState::Slow));

        let mut f = Follower::new(slow_after("steam:1"));
        assert_eq!(f.step(at(25_000), launcher), Step::Tell(LaunchState::Slow));
    }

    #[test]
    fn a_game_that_closes_at_once_has_failed() {
        let mut f = Follower::default();
        let running = Seen {
            running: true,
            ..seen(None, InFront::Vesper)
        };
        f.step(at(400), running);
        assert_eq!(f.step(at(1000), seen(None, InFront::Vesper)), Step::Wait);
        // It was only restarting itself
        f.step(at(9000), running);
        assert_eq!(f.step(at(10_000), seen(None, InFront::Vesper)), Step::Wait);
        assert_eq!(
            f.step(at(25_500), seen(None, InFront::Vesper)),
            Step::Stop(LaunchState::Failed)
        );
    }

    #[test]
    fn a_game_windows_could_not_start_has_failed_at_once() {
        let crashed = Seen { crash: Some(0xC000_0135), ..seen(None, InFront::Vesper) };
        assert_eq!(Follower::default().step(at(250), crashed), Step::Stop(LaunchState::Failed));

        // The file Vesper started has stopped, but the game it opened is there
        let handed_over = Seen { running: true, ..crashed };
        assert_eq!(Follower::default().step(at(250), handed_over), Step::Wait);
    }

    #[test]
    fn knows_the_launchers() {
        assert!(is_launcher(r"C:\Program Files (x86)\Steam\steam.exe"));
        assert!(is_launcher(r"A:\Epic Games\Launcher\Portal\Binaries\Win64\EpicGamesLauncher.exe"));
        assert!(is_launcher(r"C:\Program Files\HoYoPlay\1.6.0\HYP.exe"));
        // Rockstar opens this one first, to update its launcher
        assert!(is_launcher(r"C:\Program Files\Rockstar Games\Launcher\LauncherPatcher.exe"));
        assert!(!is_launcher(r"C:\Program Files\Google\Chrome\Application\chrome.exe"));
        assert!(is_launcher(r"C:\Users\Alice\AppData\Local\Programs\lunarclient\Lunar Client.exe"));
        assert!(!is_launcher(r"C:\Users\Alice\.lunarclient\jre\81e7\zulu25\bin\javaw.exe"));
        assert!(accepts_pointer(r"C:\Program Files (x86)\Steam\steamwebhelper.exe"));
        // Its window opens before Minecraft, and may ask to sign in
        assert!(accepts_pointer(r"C:\Program Files\PrismLauncher\prismlauncher.exe"));
        assert!(!accepts_pointer(r"A:\Jeux\EasyAntiCheat\EasyAntiCheat_EOS.exe"));
        assert!(!accepts_pointer(r"A:\Epic Games\Fortnite\FortniteClient-Win64-Shipping.exe"));
        assert!(is_shell(r"C:\Windows\explorer.exe"));
    }
}
