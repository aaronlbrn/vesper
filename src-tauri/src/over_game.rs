//! The menu of the Guide / PS button drawn over the game or desktop: Vesper's own window is see-through,
//! the game or desktop stays visible behind it. Only public window functions are used, the game itself is never touched.

use crate::running_game;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, Position, Size};

/// The interface answers in a few milliseconds; a page that is stuck must not block the button.
const READY_TIMEOUT: Duration = Duration::from_millis(250);
const LOOK: Duration = Duration::from_millis(150);
/// Ignore transient focus loss right after opening the desktop overlay (while gaining focus).
const DESKTOP_BLUR_GRACE: Duration = Duration::from_millis(600);

static READY: AtomicBool = AtomicBool::new(false);
/// Menu being shown. Opening another one, or leaving, stops the previous watch.
static SHOWN: AtomicU64 = AtomicU64::new(0);
/// Keeps Vesper in the `HWND_TOPMOST` band while the quick menu is open over a game/desktop.
static PINNED: AtomicBool = AtomicBool::new(false);
static PIN_GEN: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone)]
struct DesktopOverlay {
    opened_at: Instant,
    prev_fg: isize,
    was_visible: bool,
    was_minimized: bool,
    was_fullscreen: bool,
    prev_pos: Option<(i32, i32)>,
    prev_size: Option<(u32, u32)>,
}

static DESKTOP_OVERLAY: Mutex<Option<DesktopOverlay>> = Mutex::new(None);

/// Vesper filled the screen when it opened the game or media app now running.
static WAS_FULLSCREEN: AtomicBool = AtomicBool::new(false);

impl DesktopOverlay {
    /// The menu puts Vesper in fullscreen for itself: undone only if Vesper was in a window before,
    /// minimised or hidden included. Otherwise it would come back in a window the next time.
    fn leaves_fullscreen(&self) -> bool {
        !self.was_fullscreen
    }
}

fn remember_fullscreen(on: bool) {
    WAS_FULLSCREEN.store(on, Ordering::SeqCst);
}

fn take_remembered_fullscreen() -> bool {
    WAS_FULLSCREEN.swap(false, Ordering::SeqCst)
}

/// To be called when Vesper opens a game or a media app.
pub fn note_window_before_launch(app: &AppHandle) {
    remember_fullscreen(
        app.get_webview_window("tv")
            .and_then(|win| win.is_fullscreen().ok())
            .unwrap_or(false),
    );
}

/// What Vesper had opened was closed from its menu: Vesper is back as it was before.
pub fn restore_window_after_close(app: &AppHandle) {
    if take_remembered_fullscreen() {
        crate::show_vesper_fullscreen(app, false);
    }
}

/// Can this game be seen behind Vesper? To be asked while the game is still in front.
pub fn can_show_behind(app: &AppHandle, game: isize) -> bool {
    game != 0
        && !running_game::exclusive_fullscreen()
        && running_game::owns_front(game)
        && is_behind(app, game)
}

/// The game covers the screen of Vesper. False once Windows has minimised or closed it.
fn is_behind(app: &AppHandle, game: isize) -> bool {
    let Some(vesper) = app.get_webview_window("tv").and_then(|w| w.hwnd().ok()) else {
        return false;
    };
    running_game::covers_screen(game)
        && running_game::monitor_of(game) == running_game::monitor_of(vesper.0 as isize)
}

/// To be called before telling the interface to become see-through.
pub fn prepare(app: &AppHandle) {
    READY.store(false, Ordering::SeqCst);
    if let Some(win) = app.get_webview_window("tv") {
        crate::rest::wake(&win);
    }
}

/// The interface has drawn its menu without its background.
pub fn interface_is_ready() {
    READY.store(true, Ordering::SeqCst);
}

/// Otherwise the home screen would flash over the game.
pub fn wait_for_interface() {
    let start = Instant::now();
    while !READY.load(Ordering::SeqCst) && start.elapsed() < READY_TIMEOUT {
        thread::sleep(Duration::from_millis(4));
    }
}

/// Some games minimise themselves when they lose the focus: the interface takes its background back,
/// so that the Windows desktop is never seen.
pub fn watch(app: &AppHandle, game: isize) {
    let turn = SHOWN.fetch_add(1, Ordering::SeqCst) + 1;
    let app = app.clone();
    thread::spawn(move || loop {
        thread::sleep(LOOK);
        if SHOWN.load(Ordering::SeqCst) != turn {
            return;
        }
        if !is_behind(&app, game) {
            unpin_on_top(&app);
            let _ = app.emit_to("tv", "vesper://over-game", false);
            return;
        }
    });
}

/// The menu is closed, or Vesper shows its own background again.
pub fn stop() {
    SHOWN.fetch_add(1, Ordering::SeqCst);
}

pub fn is_pinned() -> bool {
    PINNED.load(Ordering::SeqCst)
}

pub fn pin_gen() -> u64 {
    PIN_GEN.load(Ordering::SeqCst)
}

/// Pins Vesper above borderless/topmost games while the quick menu is open.
pub fn pin_on_top(app: &AppHandle) -> u64 {
    PINNED.store(true, Ordering::SeqCst);
    let gen = PIN_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    if let Some(win) = app.get_webview_window("tv") {
        let _ = win.set_always_on_top(true);
    }
    gen
}

/// Releases the topmost pin once the quick menu closes or promotes to a normal screen.
pub fn unpin_on_top(app: &AppHandle) {
    let was_pinned = PINNED.swap(false, Ordering::SeqCst);
    PIN_GEN.fetch_add(1, Ordering::SeqCst);
    if was_pinned {
        if let Some(win) = app.get_webview_window("tv") {
            let _ = win.set_always_on_top(false);
            if let Ok(hwnd) = win.hwnd() {
                running_game::stop_covering(hwnd.0 as isize);
            }
        }
    }
}

/// Shows Vesper's quick menu as a transparent borderless overlay on the active desktop monitor,
/// remembering the window's prior state so dismissing restores everything cleanly.
pub fn enter_desktop_overlay(app: &AppHandle, prev_fg: isize) {
    let Some(win) = app.get_webview_window("tv") else {
        return;
    };
    let (mx, my) = running_game::active_monitor_origin(prev_fg);
    {
        let mut guard = DESKTOP_OVERLAY.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(existing) = guard.as_mut() {
            existing.opened_at = Instant::now();
        } else {
            let was_visible = win.is_visible().unwrap_or(false);
            let was_minimized = win.is_minimized().unwrap_or(false);
            let was_fullscreen = win.is_fullscreen().unwrap_or(false);
            let (prev_pos, prev_size) = if !was_fullscreen && !was_minimized {
                (
                    win.outer_position().ok().map(|p| (p.x, p.y)),
                    win.outer_size().ok().map(|s| (s.width, s.height)),
                )
            } else {
                (None, None)
            };
            *guard = Some(DesktopOverlay {
                opened_at: Instant::now(),
                prev_fg,
                was_visible,
                was_minimized,
                was_fullscreen,
                prev_pos,
                prev_size,
            });
            crate::logs::info(format!(
                "Menu sur le Bureau : fenêtre visible={was_visible}, réduite={was_minimized}, plein écran={was_fullscreen}"
            ));
        }
    }

    if win.is_minimized().unwrap_or(false) {
        let _ = win.unminimize();
    }
    if win.is_fullscreen().unwrap_or(false) {
        let _ = win.set_fullscreen(false);
    }
    let _ = win.set_position(Position::Physical(PhysicalPosition::new(mx, my)));
    let _ = win.set_fullscreen(true);
    pin_on_top(app);
    crate::bring_vesper_to_front_pinned(app);
}

fn restore_window_rect(win: &tauri::WebviewWindow, saved: &DesktopOverlay) {
    if let Some((x, y)) = saved.prev_pos {
        let _ = win.set_position(Position::Physical(PhysicalPosition::new(x, y)));
    }
    if let Some((w, h)) = saved.prev_size {
        let _ = win.set_size(Size::Physical(PhysicalSize::new(w, h)));
    }
}

/// Closes the desktop overlay and returns the window and focus to what the user had before.
pub fn dismiss_desktop_overlay(app: &AppHandle) -> bool {
    let Some(saved) = DESKTOP_OVERLAY
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take()
    else {
        return false;
    };
    let state = app.state::<crate::AppState>();
    if state.tv_mode_active.load(Ordering::SeqCst) {
        unpin_on_top(app);
        return false;
    }
    unpin_on_top(app);
    if let Some(win) = app.get_webview_window("tv") {
        if !saved.was_visible {
            let _ = win.hide();
        } else if saved.was_minimized {
            let _ = win.minimize();
        }
        if saved.leaves_fullscreen() {
            let _ = win.set_fullscreen(false);
            restore_window_rect(&win, &saved);
        }
    }
    let game = crate::commands::game::running_game_window(&state);
    if game != 0 {
        if let Some(hwnd) = app.get_webview_window("tv").and_then(|w| w.hwnd().ok()) {
            running_game::put_behind(hwnd.0 as isize, game);
        }
        crate::foreground::bring_back(game);
    } else if saved.prev_fg != 0 {
        crate::foreground::bring_back(saved.prev_fg);
    }
    true
}

/// User picked a full Vesper screen (Home, Profile, Settings…) from the desktop overlay:
/// leave the fullscreen overlay and show Vesper's normal desktop window.
pub fn promote_desktop_overlay(app: &AppHandle) {
    unpin_on_top(app);
    let Some(saved) = DESKTOP_OVERLAY
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take()
    else {
        return;
    };
    if app
        .state::<crate::AppState>()
        .tv_mode_active
        .load(Ordering::SeqCst)
    {
        return;
    }
    if let Some(win) = app.get_webview_window("tv") {
        if saved.leaves_fullscreen() {
            let _ = win.set_fullscreen(false);
            restore_window_rect(&win, &saved);
        }
        let _ = win.show();
        let _ = win.set_focus();
    }
}

/// Discards any pending desktop overlay state (e.g. when entering TV/Stream mode).
pub fn clear_desktop_overlay(app: &AppHandle) {
    unpin_on_top(app);
    let _ = DESKTOP_OVERLAY
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take();
}

/// True when the desktop overlay has settled and losing window focus should dismiss it.
pub fn desktop_overlay_ready_to_blur() -> bool {
    DESKTOP_OVERLAY
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .is_some_and(|d| d.opened_at.elapsed() >= DESKTOP_BLUR_GRACE)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn overlay(was_visible: bool, was_minimized: bool, was_fullscreen: bool) -> DesktopOverlay {
        DesktopOverlay {
            opened_at: Instant::now(),
            prev_fg: 0,
            was_visible,
            was_minimized,
            was_fullscreen,
            prev_pos: None,
            prev_size: None,
        }
    }

    #[test]
    fn closing_the_menu_never_takes_away_the_fullscreen_vesper_had() {
        for visible in [true, false] {
            for minimized in [true, false] {
                assert!(!overlay(visible, minimized, true).leaves_fullscreen());
                assert!(overlay(visible, minimized, false).leaves_fullscreen());
            }
        }
    }

    #[test]
    fn fullscreen_comes_back_once_after_what_was_opened_from_it() {
        remember_fullscreen(true);
        assert!(take_remembered_fullscreen());
        assert!(!take_remembered_fullscreen(), "only once");
        remember_fullscreen(false);
        assert!(!take_remembered_fullscreen());
    }
}
