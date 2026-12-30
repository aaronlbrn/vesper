//! Global keyboard shortcuts: Ctrl+Alt+T (to the TV), Ctrl+Alt+B (back to the desk), and those chosen in the settings
//! for a clip (Ctrl+Alt+C at first) and a screenshot (none at first).
//!
//! Windows delivers `WM_HOTKEY` to the thread that registered the shortcut, hence a dedicated thread
//! with its own message loop. Switching screens is done on yet another thread, so that the loop never blocks.

use crate::capture_gesture::CreateGesture;
use crate::settings::GlobalTvProfile;
use crate::{capture_in_game, restore_desktop_internal, wake_tv, AppState, CaptureKey};
use serde::Serialize;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;
use std::thread;
use std::time::Instant;
use tauri::{AppHandle, Emitter, Manager};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardLayout, MapVirtualKeyExW, RegisterHotKey, ToUnicodeEx, UnregisterHotKey,
    MAPVK_VK_TO_VSC, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, HOT_KEY_MODIFIERS, VK_CONTROL, VK_LCONTROL, VK_MENU, VK_RMENU, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetMessageW, PeekMessageW, PostThreadMessageW, MSG, PM_NOREMOVE, WM_APP, WM_HOTKEY,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyAction {
    SwitchToTv,
    RestoreDesktop,
    SaveClip,
    TakeScreenshot,
}

/// A key and what is held with it, as in "Ctrl+Alt+C".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Keys {
    modifiers: HOT_KEY_MODIFIERS,
    /// Virtual key code: same value as the upper-case letter or the digit.
    key: u8,
}

const VK_F1: u8 = 0x70;

impl Keys {
    /// `None` for anything that would take a plain letter away from Windows, or close the game.
    fn parse(text: &str) -> Option<Self> {
        let mut parts: Vec<&str> = text.split('+').collect();
        let name = parts.pop()?;
        let mut modifiers = HOT_KEY_MODIFIERS(0);
        for part in parts {
            modifiers |= match part {
                "Ctrl" => MOD_CONTROL,
                "Alt" => MOD_ALT,
                "Shift" => MOD_SHIFT,
                _ => return None,
            };
        }
        let function = name.strip_prefix('F').and_then(|n| n.parse::<u8>().ok()).filter(|n| (1..=12).contains(n));
        let key = match (function, name.as_bytes()) {
            (Some(n), _) => VK_F1 + n - 1,
            (None, [c]) if c.is_ascii_uppercase() || c.is_ascii_digit() => *c,
            _ => return None,
        };
        let has = |wanted: HOT_KEY_MODIFIERS| modifiers.0 & wanted.0 != 0;
        let allowed = if function.is_some() {
            !(has(MOD_ALT) && function == Some(4))
        } else {
            has(MOD_CONTROL) || has(MOD_ALT)
        };
        allowed.then_some(Self { modifiers, key })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Hotkey {
    id: i32,
    keys: Keys,
    label: String,
}

/// What each shortcut does, in the order of their ids, which start at 1.
const ACTIONS: [HotkeyAction; 4] =
    [HotkeyAction::SwitchToTv, HotkeyAction::RestoreDesktop, HotkeyAction::SaveClip, HotkeyAction::TakeScreenshot];

/// The shortcuts to register. One that cannot be read, or that repeats an earlier one, is left out.
fn hotkeys(clip: &str, screenshot: &str) -> Vec<Hotkey> {
    let mut all: Vec<Hotkey> = Vec::new();
    for (id, label) in (1..).zip(["Ctrl+Alt+T", "Ctrl+Alt+B", clip, screenshot]) {
        if let Some(keys) = Keys::parse(label).filter(|keys| all.iter().all(|h| h.keys != *keys)) {
            all.push(Hotkey { id, keys, label: label.to_string() });
        }
    }
    all
}

/// Wakes the message loop after a change of `WANTED`.
const WM_RELOAD: u32 = WM_APP + 1;

/// For `ToUnicodeEx`: an accent the user is about to use is not consumed.
const LEAVE_DEAD_KEYS_ALONE: u32 = 1 << 2;

/// Empty when the shortcuts are turned off
static WANTED: Mutex<Vec<Hotkey>> = Mutex::new(Vec::new());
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

fn wanted_by(profile: &GlobalTvProfile) -> Vec<Hotkey> {
    if profile.global_hotkeys_enabled {
        hotkeys(&profile.clip_keys, &profile.screenshot_keys)
    } else {
        Vec::new()
    }
}

/// Starts the listening thread. Called once, at startup.
pub fn start(app: AppHandle, profile: &GlobalTvProfile) {
    *WANTED.lock().unwrap_or_else(|e| e.into_inner()) = wanted_by(profile);
    thread::spawn(move || message_loop(&app));
}

/// Registers or releases the shortcuts after a change in the settings.
pub fn follow(profile: &GlobalTvProfile) {
    let wanted = wanted_by(profile);
    let before = std::mem::replace(&mut *WANTED.lock().unwrap_or_else(|e| e.into_inner()), wanted.clone());
    if before == wanted {
        return;
    }
    let thread = THREAD_ID.load(Ordering::SeqCst);
    // 0: the loop has not started yet and will read WANTED by itself.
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

    let mut registered: Vec<Hotkey> = Vec::new();
    loop {
        let wanted = WANTED.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if wanted != registered {
            unregister(&registered);
            let (refused, typed) = register(&wanted);
            let warning = conflict_message(&refused, &typed);
            registered = wanted;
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
fn types_a_letter(keys: Keys) -> bool {
    if keys.modifiers.0 & (MOD_CONTROL | MOD_ALT).0 != (MOD_CONTROL | MOD_ALT).0 {
        return false;
    }
    let mut held = [0u8; 256];
    for modifier in [VK_CONTROL, VK_LCONTROL, VK_MENU, VK_RMENU] {
        held[usize::from(modifier.0)] = 0x80;
    }
    if keys.modifiers.0 & MOD_SHIFT.0 != 0 {
        held[usize::from(VK_SHIFT.0)] = 0x80;
    }
    let mut written = [0u16; 8];
    let count = unsafe {
        let layout = GetKeyboardLayout(0);
        let scan = MapVirtualKeyExW(u32::from(keys.key), MAPVK_VK_TO_VSC, Some(layout));
        ToUnicodeEx(u32::from(keys.key), scan, &held, &mut written, LEAVE_DEAD_KEYS_ALONE, Some(layout))
    };
    // Below 0: an accent that waits for its letter.
    count < 0 || (count > 0 && written[0] >= 0x20)
}

/// The shortcuts to take, then the labels of those left to the keyboard.
fn to_register(wanted: &[Hotkey], types_a_letter: impl Fn(Keys) -> bool) -> (Vec<&Hotkey>, Vec<&str>) {
    let (typed, taken): (Vec<_>, Vec<_>) = wanted.iter().partition(|h| types_a_letter(h.keys));
    (taken, typed.iter().map(|h| h.label.as_str()).collect())
}

/// Returns the labels of the shortcuts refused by Windows (already used by another program), then of
/// those that write a letter on this keyboard.
fn register(wanted: &[Hotkey]) -> (Vec<&str>, Vec<&str>) {
    let (taken, typed) = to_register(wanted, types_a_letter);
    let refused = taken
        .into_iter()
        .filter(|h| unsafe {
            RegisterHotKey(None, h.id, h.keys.modifiers | MOD_NOREPEAT, u32::from(h.keys.key)).is_err()
        })
        .map(|h| h.label.as_str())
        .collect();
    (refused, typed)
}

fn unregister(registered: &[Hotkey]) {
    for h in registered {
        unsafe {
            let _ = UnregisterHotKey(None, h.id);
        }
    }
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
    ACTIONS.get(usize::try_from(id).ok()?.checked_sub(1)?).copied()
}

fn label_of(action: HotkeyAction) -> Option<String> {
    let wanted = WANTED.lock().unwrap_or_else(|e| e.into_inner());
    wanted.iter().find(|h| action_for_id(h.id) == Some(action)).map(|h| h.label.clone())
}

/// Going to the TV while already there would reset the settings of the running game and take its focus.
/// Going back to the desk always stays available, as a way out after a crash.
fn should_run(action: HotkeyAction, tv_active: bool, switching: bool) -> bool {
    !switching && !(action == HotkeyAction::SwitchToTv && tv_active)
}

/// Both routines hold the transition guard and report their errors to the interface.
fn run_action(app: &AppHandle, action: HotkeyAction) {
    // Someone is choosing a shortcut: Windows gives this one to Vesper, not to the page
    if crate::pad_test::is_recording(Instant::now()) {
        if let Some(label) = label_of(action) {
            let _ = app.emit("vesper://shortcut-tried", label);
        }
        return;
    }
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
        HotkeyAction::TakeScreenshot => capture_in_game(app, CreateGesture::Screenshot, CaptureKey::Keyboard),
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
        assert_eq!(action_for_id(4), Some(HotkeyAction::TakeScreenshot));
        assert_eq!(action_for_id(5), None);
        assert_eq!(action_for_id(0), None);
        assert_eq!(action_for_id(-1), None);
    }

    #[test]
    fn reads_the_shortcuts_of_the_settings() {
        let keys = |modifiers, key| Some(Keys { modifiers, key });
        assert_eq!(Keys::parse("Ctrl+Alt+C"), keys(MOD_CONTROL | MOD_ALT, b'C'));
        assert_eq!(Keys::parse("Alt+Shift+2"), keys(MOD_ALT | MOD_SHIFT, b'2'));
        assert_eq!(Keys::parse("F9"), keys(HOT_KEY_MODIFIERS(0), 0x78));
        assert_eq!(Keys::parse("Shift+F12"), keys(MOD_SHIFT, 0x7B));
        // A letter typed anywhere, the end of a game, and nonsense
        for bad in ["", "C", "Shift+C", "Alt+F4", "Ctrl+Alt+F4", "F13", "F0", "Ctrl+", "Ctrl", "Win+C", "Ctrl+é", "ctrl+c"] {
            assert_eq!(Keys::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_chosen_shortcuts_never_replace_those_of_vesper() {
        let ids = |clip, screenshot| hotkeys(clip, screenshot).iter().map(|h| h.id).collect::<Vec<_>>();
        assert_eq!(ids("Ctrl+Alt+C", ""), [1, 2, 3]);
        assert_eq!(ids("F8", "F9"), [1, 2, 3, 4]);
        assert_eq!(ids("Ctrl+Alt+T", "F9"), [1, 2, 4]);
        assert_eq!(ids("F9", "F9"), [1, 2, 3], "the clip comes first");
        assert!(wanted_by(&GlobalTvProfile { global_hotkeys_enabled: false, ..Default::default() }).is_empty());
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
        let polish = |keys: Keys| keys.key == b'C';
        let wanted = hotkeys("Ctrl+Alt+C", "");
        let (taken, typed) = to_register(&wanted, polish);
        assert_eq!(taken.iter().map(|h| h.label.as_str()).collect::<Vec<_>>(), ["Ctrl+Alt+T", "Ctrl+Alt+B"]);
        assert_eq!(typed, ["Ctrl+Alt+C"]);
        assert_eq!(to_register(&wanted, |_| false).0.len(), wanted.len());
        assert!(!types_a_letter(Keys::parse("Ctrl+C").unwrap()), "AltGr is both keys");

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
        let letters: String = (b'A'..=b'Z').filter(|k| types_a_letter(Keys { modifiers: MOD_CONTROL | MOD_ALT, key: *k })).map(char::from).collect();
        println!("typed with AltGr: {letters:?}");
    }

    #[test]
    #[ignore = "registers the real shortcuts for an instant; switches nothing"]
    fn real_registration() {
        let wanted = hotkeys("Ctrl+Alt+C", "F9");
        let (refused, typed) = register(&wanted);
        println!("refused: {refused:?}, left to the keyboard: {typed:?}");
        // Same thread, same ids: Windows must refuse them a second time.
        assert_eq!(register(&wanted).0.len(), wanted.len() - typed.len());
        unregister(&wanted);
        println!("refused after release: {:?}", register(&wanted));
        unregister(&wanted);
    }
}
