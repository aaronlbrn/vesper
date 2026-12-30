//! The Share button of the Xbox Series controllers. XInput does not know it: only GameInput does, a runtime of
//! Microsoft that recent games install. Vesper uses it if it is there and ships nothing.
//!
//! Windows may take its own picture with this button (Game Bar): the setting is off until someone asks for it.

use crate::capture_gesture::CreateGesture;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// As on the console: a press takes a picture, held keeps a clip.
const HOLD: Duration = Duration::from_millis(700);

static CHANGES: Mutex<Vec<(bool, Instant)>> = Mutex::new(Vec::new());

/// Presses and releases since the last look, oldest first.
pub(crate) fn changes() -> Vec<(bool, Instant)> {
    std::mem::take(&mut *CHANGES.lock().unwrap_or_else(|e| e.into_inner()))
}

#[derive(Default)]
pub(crate) struct Press {
    since: Option<Instant>,
}

impl Press {
    pub(crate) fn update(&mut self, changes: &[(bool, Instant)], now: Instant) -> Option<CreateGesture> {
        let mut asked = None;
        for (down, at) in changes {
            match (down, self.since) {
                (true, None) => self.since = Some(*at),
                (false, Some(since)) => {
                    self.since = None;
                    asked = Some(if *at - since < HOLD { CreateGesture::Screenshot } else { CreateGesture::Clip });
                }
                _ => {}
            }
        }
        if self.since.is_some_and(|since| now - since >= HOLD) {
            self.since = None;
            asked = Some(CreateGesture::Clip);
        }
        asked
    }

    pub(crate) fn is_busy(&self) -> bool {
        self.since.is_some()
    }
}

/// Can this PC read the button?
pub(crate) fn is_available() -> bool {
    #[cfg(windows)]
    return native::is_available();
    #[cfg(not(windows))]
    false
}

/// Listened to during a game only, and only if asked for.
pub(crate) fn listen(on: bool) {
    #[cfg(windows)]
    if let Err(e) = native::listen(on) {
        crate::logs::error(format!("Bouton Share : {e}"));
    }
    #[cfg(not(windows))]
    let _ = on;
}

/// GameInput has no Rust binding: the interface below is version 3 of GameInput.h (MIT), the last one where the Share
/// button can be asked for alone. Version 4 claims the Guide button with it, which Vesper and Steam already read.
#[cfg(windows)]
mod native {
    use super::CHANGES;
    use std::ffi::c_void;
    use std::path::PathBuf;
    use std::sync::Mutex;
    use std::time::Instant;
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
    use windows_core::{interface, s, w, IUnknown, IUnknown_Vtbl, Interface, HRESULT};

    const SHARE: u32 = 2;
    const ENABLE_BACKGROUND_SHARE_BUTTON: u32 = 0x100;

    type Raw = *mut c_void;
    type SystemButtonCallback = unsafe extern "system" fn(u64, Raw, Raw, u64, u32, u32);

    #[interface("20EFC1C7-5D9A-43BA-B26F-B807FA48609C")]
    unsafe trait IGameInput: IUnknown {
        fn get_current_timestamp(&self) -> u64;
        fn get_current_reading(&self, kind: u32, device: Raw, reading: *mut Raw) -> HRESULT;
        fn get_next_reading(&self, reference: Raw, kind: u32, device: Raw, reading: *mut Raw) -> HRESULT;
        fn get_previous_reading(&self, reference: Raw, kind: u32, device: Raw, reading: *mut Raw) -> HRESULT;
        fn register_reading_callback(&self, device: Raw, kind: u32, context: Raw, callback: Raw, token: *mut u64) -> HRESULT;
        fn register_device_callback(&self, device: Raw, kind: u32, status: u32, enumeration: u32, context: Raw, callback: Raw, token: *mut u64) -> HRESULT;
        fn register_system_button_callback(&self, device: Raw, buttons: u32, context: Raw, callback: SystemButtonCallback, token: *mut u64) -> HRESULT;
        fn register_keyboard_layout_callback(&self, device: Raw, context: Raw, callback: Raw, token: *mut u64) -> HRESULT;
        fn stop_callback(&self, token: u64);
        fn unregister_callback(&self, token: u64) -> bool;
        fn create_dispatcher(&self, dispatcher: *mut Raw) -> HRESULT;
        fn find_device_from_id(&self, id: Raw, device: *mut Raw) -> HRESULT;
        fn find_device_from_platform_string(&self, value: Raw, device: *mut Raw) -> HRESULT;
        fn set_focus_policy(&self, policy: u32);
    }

    struct Listening {
        input: IGameInput,
        token: u64,
    }

    // GameInput is free-threaded: its calls may come from any thread
    unsafe impl Send for Listening {}

    static LISTENING: Mutex<Option<Listening>> = Mutex::new(None);

    /// The runtime games install, in the folder of Windows only: never one found elsewhere.
    fn runtime() -> Option<PathBuf> {
        let system = PathBuf::from(std::env::var_os("SystemRoot")?).join("System32");
        Some(system.join("GameInputRedist.dll")).filter(|dll| dll.is_file())
    }

    pub(super) fn is_available() -> bool {
        runtime().is_some()
    }

    unsafe extern "system" fn on_share(_token: u64, _context: Raw, _device: Raw, _at: u64, now: u32, before: u32) {
        if (now ^ before) & SHARE != 0 {
            CHANGES.lock().unwrap_or_else(|e| e.into_inner()).push((now & SHARE != 0, Instant::now()));
        }
    }

    pub(super) fn listen(on: bool) -> Result<(), String> {
        let mut listening = LISTENING.lock().unwrap_or_else(|e| e.into_inner());
        if on == listening.is_some() {
            return Ok(());
        }
        if let Some(old) = listening.take() {
            unsafe { old.input.unregister_callback(old.token) };
            CHANGES.lock().unwrap_or_else(|e| e.into_inner()).clear();
            return Ok(());
        }
        if !is_available() {
            return Ok(());
        }
        *listening = Some(start().map_err(|e| e.to_string())?);
        Ok(())
    }

    fn start() -> windows_core::Result<Listening> {
        type Initialize = unsafe extern "system" fn(*const windows_core::GUID, *mut Raw) -> HRESULT;
        unsafe {
            // Kept loaded: its threads outlive the last interface
            let dll = LoadLibraryExW(w!("GameInputRedist.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)?;
            let initialize = GetProcAddress(dll, s!("GameInputInitialize")).ok_or_else(windows_core::Error::from_thread)?;
            let initialize: Initialize = std::mem::transmute(initialize);
            let mut raw: Raw = std::ptr::null_mut();
            initialize(&IGameInput::IID, &mut raw).ok()?;
            let input = IGameInput::from_raw(raw);
            input.set_focus_policy(ENABLE_BACKGROUND_SHARE_BUTTON);
            let mut token = 0;
            input
                .register_system_button_callback(std::ptr::null_mut(), SHARE, std::ptr::null_mut(), on_share, &mut token)
                .ok()?;
            Ok(Listening { input, token })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_takes_a_picture_and_a_long_one_keeps_a_clip() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut press = Press::default();
        assert_eq!(press.update(&[(true, at(0))], at(10)), None);
        assert!(press.is_busy());
        assert_eq!(press.update(&[(false, at(200))], at(210)), Some(CreateGesture::Screenshot));
        // Both between two looks
        assert_eq!(press.update(&[(true, at(300)), (false, at(330))], at(345)), Some(CreateGesture::Screenshot));
        // Held: the clip does not wait for the release, which then says nothing
        assert_eq!(press.update(&[(true, at(1000))], at(1000)), None);
        assert_eq!(press.update(&[], at(1700)), Some(CreateGesture::Clip));
        assert_eq!(press.update(&[(false, at(2500))], at(2500)), None);
        assert_eq!(press.update(&[], at(4000)), None);
    }

    /// Needs the GameInput runtime: `cargo test share_button -- --ignored --nocapture`, and Share pressed meanwhile
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn real_share_button() {
        assert!(is_available());
        native::listen(true).expect("GameInput listens");
        native::listen(true).expect("twice is once");
        std::thread::sleep(Duration::from_secs(3));
        println!("pressed: {:?}", changes());
        native::listen(false).expect("GameInput stops");
        native::listen(true).expect("GameInput listens again");
        native::listen(false).expect("GameInput stops again");
    }
}
