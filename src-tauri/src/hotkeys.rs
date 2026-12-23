//! Global keyboard shortcuts: Ctrl+Alt+T (to the TV), Ctrl+Alt+B (back to the desk) and Ctrl+Alt+C (clip).
//!
//! Windows delivers `WM_HOTKEY` to the thread that registered the shortcut, hence a dedicated thread
//! with its own message loop. Switching screens is done on yet another thread, so that the loop never blocks.

use crate::gamepad::CreateGesture;
use crate::{capture_in_game, restore_desktop_internal, wake_tv, AppState, CaptureKey};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Mutex;
use std::thread;
use tauri::{AppHandle, Emitter, Manager};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetMessageW, PeekMessageW, PostThreadMessageW, MSG, PM_NOREMOVE, WM_APP, WM_HOTKEY,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyAction {
    SwitchToTv,
    RestoreDesktop,
    SaveClip,
}

struct Hotkey {
    id: i32,
    /// Virtual key code: same value as the upper-case letter.
    key: u8,
    label: &'static str,
    action: HotkeyAction,
}

const HOTKEYS: [Hotkey; 3] = [
    Hotkey {
        id: 1,
        key: b'T',
        label: "Ctrl+Alt+T",
        action: HotkeyAction::SwitchToTv,
    },
    Hotkey {
        id: 2,
        key: b'B',
        label: "Ctrl+Alt+B",
        action: HotkeyAction::RestoreDesktop,
    },
    Hotkey {
        id: 3,
        key: b'C',
        label: "Ctrl+Alt+C",
        action: HotkeyAction::SaveClip,
    },
];

/// Wakes the message loop after a change of `ENABLED`.
const WM_RELOAD: u32 = WM_APP + 1;

static ENABLED: AtomicBool = AtomicBool::new(false);
static THREAD_ID: AtomicU32 = AtomicU32::new(0);
static WARNING: Mutex<Option<String>> = Mutex::new(None);

#[derive(Debug, Clone, Serialize)]
pub struct HotkeysEvent {
    /// Shortcuts that could not be registered, `None` when everything works.
    pub warning: Option<String>,
}

pub fn warning() -> Option<String> {
    WARNING.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Starts the listening thread. Called once, at startup.
pub fn start(app: AppHandle, enabled: bool) {
    ENABLED.store(enabled, Ordering::SeqCst);
    thread::spawn(move || message_loop(&app));
}

/// Registers or releases the shortcuts after a change in the settings.
pub fn set_enabled(enabled: bool) {
    if ENABLED.swap(enabled, Ordering::SeqCst) == enabled {
        return;
    }
    let thread = THREAD_ID.load(Ordering::SeqCst);
    // 0: the loop has not started yet and will read ENABLED by itself.
    if thread != 0 {
        unsafe {
            let _ = PostThreadMessageW(thread, WM_RELOAD, Default::default(), Default::default());
        }
    }
}

fn message_loop(app: &AppHandle) {
    let mut msg = MSG::default();
    unsafe {
        // Creates the message queue, so that PostThreadMessageW works as soon as the id is known.
        let _ = PeekMessageW(&mut msg, None, WM_APP, WM_APP, PM_NOREMOVE);
        THREAD_ID.store(GetCurrentThreadId(), Ordering::SeqCst);
    }

    let mut registered = false;
    loop {
        let wanted = ENABLED.load(Ordering::SeqCst);
        if wanted != registered {
            let refused = if wanted { register() } else { unregister() };
            registered = wanted;
            let warning = conflict_message(&refused);
            *WARNING.lock().unwrap_or_else(|e| e.into_inner()) = warning.clone();
            let _ = app.emit("vesper://hotkeys", HotkeysEvent { warning });
        }

        // 0 = WM_QUIT, -1 = error
        if unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 <= 0 {
            break;
        }
        if msg.message == WM_HOTKEY {
            if let Some(action) = action_for_id(msg.wParam.0 as i32) {
                let app = app.clone();
                thread::spawn(move || run_action(&app, action));
            }
        }
    }
}

/// Returns the labels of the shortcuts refused by Windows (already used by another program).
fn register() -> Vec<&'static str> {
    HOTKEYS
        .iter()
        .filter(|h| unsafe {
            RegisterHotKey(
                None,
                h.id,
                MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                u32::from(h.key),
            )
            .is_err()
        })
        .map(|h| h.label)
        .collect()
}

fn unregister() -> Vec<&'static str> {
    for h in &HOTKEYS {
        unsafe {
            let _ = UnregisterHotKey(None, h.id);
        }
    }
    Vec::new()
}

fn conflict_message(refused: &[&str]) -> Option<String> {
    match refused {
        [] => None,
        [one] => Some(tr!("{one} est déjà utilisé par une autre application", one)),
        many => Some(tr!("{keys} sont déjà utilisés par une autre application", keys = many.join(" + "))),
    }
}

fn action_for_id(id: i32) -> Option<HotkeyAction> {
    HOTKEYS.iter().find(|h| h.id == id).map(|h| h.action)
}

/// Going to the TV while already there would reset the settings of the running game and take its focus.
/// Going back to the desk always stays available, as a way out after a crash.
fn should_run(action: HotkeyAction, tv_active: bool, switching: bool) -> bool {
    !switching && !(action == HotkeyAction::SwitchToTv && tv_active)
}

/// Both routines hold the transition guard and report their errors to the interface.
fn run_action(app: &AppHandle, action: HotkeyAction) {
    let state = app.state::<AppState>();
    let tv_active = state.tv_mode_active.load(Ordering::SeqCst);
    let switching = state.transition_in_progress.load(Ordering::SeqCst);
    if !should_run(action, tv_active, switching) {
        return;
    }
    match action {
        HotkeyAction::SwitchToTv => wake_tv(app),
        // As from the tray, Vesper leaves with the TV; a window opened on the desk stays there.
        HotkeyAction::RestoreDesktop => {
            let _ = restore_desktop_internal(app, tv_active);
        }
        HotkeyAction::SaveClip => capture_in_game(app, CreateGesture::Clip, CaptureKey::Keyboard),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_windows_messages_to_actions() {
        assert_eq!(action_for_id(1), Some(HotkeyAction::SwitchToTv));
        assert_eq!(action_for_id(2), Some(HotkeyAction::RestoreDesktop));
        assert_eq!(action_for_id(3), Some(HotkeyAction::SaveClip));
        assert_eq!(action_for_id(4), None);
    }

    #[test]
    fn never_disturbs_a_running_switch_or_tv_session() {
        use HotkeyAction::*;
        assert!(should_run(SwitchToTv, false, false));
        assert!(!should_run(SwitchToTv, true, false));
        assert!(should_run(RestoreDesktop, true, false));
        assert!(should_run(RestoreDesktop, false, false));
        assert!(!should_run(SwitchToTv, false, true));
        assert!(!should_run(RestoreDesktop, true, true));
        assert!(should_run(SaveClip, true, false));
        assert!(should_run(SaveClip, false, false));
    }

    #[test]
    fn explains_shortcuts_taken_by_another_program() {
        assert_eq!(conflict_message(&[]), None);
        assert_eq!(
            conflict_message(&["Ctrl+Alt+T"]).unwrap(),
            "Ctrl+Alt+T est déjà utilisé par une autre application"
        );
        assert_eq!(
            conflict_message(&["A", "B"]).unwrap(),
            "A + B sont déjà utilisés par une autre application"
        );
    }

    #[test]
    #[ignore = "registers the real shortcuts for an instant; switches nothing"]
    fn real_registration() {
        println!("refused: {:?}", register());
        // Same thread, same ids: Windows must refuse them a second time.
        assert_eq!(register().len(), HOTKEYS.len());
        unregister();
        println!("refused after release: {:?}", register());
        unregister();
    }
}
