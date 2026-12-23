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
    GetKeyboardLayout, MapVirtualKeyExW, RegisterHotKey, ToUnicodeEx, UnregisterHotKey,
    MAPVK_VK_TO_VSC, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, VK_CONTROL, VK_LCONTROL, VK_MENU, VK_RMENU,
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

/// For `ToUnicodeEx`: an accent the user is about to use is not consumed.
const LEAVE_DEAD_KEYS_ALONE: u32 = 1 << 2;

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
            let (refused, typed) = if wanted { register() } else { unregister() };
            registered = wanted;
            let warning = conflict_message(&refused, &typed);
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

/// Windows takes AltGr for Ctrl+Alt: does this keyboard write something with AltGr and this key?
fn types_a_letter(key: u8) -> bool {
    let mut held = [0u8; 256];
    for modifier in [VK_CONTROL, VK_LCONTROL, VK_MENU, VK_RMENU] {
        held[usize::from(modifier.0)] = 0x80;
    }
    let mut written = [0u16; 8];
    let count = unsafe {
        let layout = GetKeyboardLayout(0);
        let scan = MapVirtualKeyExW(u32::from(key), MAPVK_VK_TO_VSC, Some(layout));
        ToUnicodeEx(u32::from(key), scan, &held, &mut written, LEAVE_DEAD_KEYS_ALONE, Some(layout))
    };
    // Below 0: an accent that waits for its letter.
    count < 0 || (count > 0 && written[0] >= 0x20)
}

/// The shortcuts to take, then the labels of those left to the keyboard.
fn to_register(types_a_letter: impl Fn(u8) -> bool) -> (Vec<&'static Hotkey>, Vec<&'static str>) {
    let (typed, taken): (Vec<_>, Vec<_>) = HOTKEYS.iter().partition(|h| types_a_letter(h.key));
    (taken, typed.iter().map(|h| h.label).collect())
}

/// Returns the labels of the shortcuts refused by Windows (already used by another program), then of
/// those that write a letter on this keyboard.
fn register() -> (Vec<&'static str>, Vec<&'static str>) {
    let (taken, typed) = to_register(types_a_letter);
    let refused = taken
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
        .collect();
    (refused, typed)
}

fn unregister() -> (Vec<&'static str>, Vec<&'static str>) {
    for h in &HOTKEYS {
        unsafe {
            let _ = UnregisterHotKey(None, h.id);
        }
    }
    (Vec::new(), Vec::new())
}

fn conflict_message(refused: &[&str], typed: &[&str]) -> Option<String> {
    let refused = match refused {
        [] => None,
        [one] => Some(tr!("{one} est déjà utilisé par une autre application", one)),
        many => Some(tr!("{keys} sont déjà utilisés par une autre application", keys = many.join(" + "))),
    };
    let typed = (!typed.is_empty()).then(|| {
        tr!("Votre clavier écrit déjà une lettre avec {keys} : Vesper n’y touche pas", keys = typed.join(" + "))
    });
    let said: Vec<String> = refused.into_iter().chain(typed).collect();
    (!said.is_empty()).then(|| said.join(". "))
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
        assert_eq!(conflict_message(&[], &[]), None);
        assert_eq!(
            conflict_message(&["Ctrl+Alt+T"], &[]).unwrap(),
            "Ctrl+Alt+T est déjà utilisé par une autre application"
        );
        assert_eq!(
            conflict_message(&["A", "B"], &[]).unwrap(),
            "A + B sont déjà utilisés par une autre application"
        );
    }

    /// Windows takes AltGr for Ctrl+Alt: on a Polish keyboard, the clip shortcut would eat every « ć ».
    #[test]
    fn a_letter_typed_with_altgr_stays_with_the_keyboard() {
        let polish = |key: u8| key == b'C';
        let (taken, typed) = to_register(polish);
        assert_eq!(taken.iter().map(|h| h.label).collect::<Vec<_>>(), ["Ctrl+Alt+T", "Ctrl+Alt+B"]);
        assert_eq!(typed, ["Ctrl+Alt+C"]);
        assert_eq!(to_register(|_| false).0.len(), HOTKEYS.len());

        assert_eq!(
            conflict_message(&[], &typed).unwrap(),
            "Votre clavier écrit déjà une lettre avec Ctrl+Alt+C : Vesper n’y touche pas"
        );
        assert_eq!(
            conflict_message(&["Ctrl+Alt+T"], &typed).unwrap(),
            "Ctrl+Alt+T est déjà utilisé par une autre application. Votre clavier écrit déjà une lettre avec Ctrl+Alt+C : Vesper n’y touche pas"
        );
    }

    #[test]
    #[ignore = "reads the keyboard layout of this computer; changes nothing"]
    fn real_letters_typed_with_altgr() {
        let letters: String = (b'A'..=b'Z').filter(|k| types_a_letter(*k)).map(char::from).collect();
        println!("typed with AltGr: {letters:?}");
    }

    #[test]
    #[ignore = "registers the real shortcuts for an instant; switches nothing"]
    fn real_registration() {
        let (refused, typed) = register();
        println!("refused: {refused:?}, left to the keyboard: {typed:?}");
        // Same thread, same ids: Windows must refuse them a second time.
        assert_eq!(register().0.len(), HOTKEYS.len() - typed.len());
        unregister();
        println!("refused after release: {:?}", register());
        unregister();
    }
}
