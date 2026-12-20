//! The menu of the Guide / PS button drawn over the game: Vesper's own window is see-through, the game stays
//! visible behind it. Only public window functions are used, the game itself is never touched.

use crate::running_game;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

/// The interface answers in a few milliseconds; a page that is stuck must not block the button.
const READY_TIMEOUT: Duration = Duration::from_millis(250);
const LOOK: Duration = Duration::from_millis(150);

static READY: AtomicBool = AtomicBool::new(false);
/// Menu being shown. Opening another one, or leaving, stops the previous watch.
static SHOWN: AtomicU64 = AtomicU64::new(0);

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
pub fn prepare() {
    READY.store(false, Ordering::SeqCst);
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
            let _ = app.emit_to("tv", "vesper://over-game", false);
            return;
        }
    });
}

/// The menu is closed, or Vesper shows its own background again.
pub fn stop() {
    SHOWN.fetch_add(1, Ordering::SeqCst);
}
