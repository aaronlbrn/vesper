//! Windows keeps quiet on the TV: no notification over the game, no sticky keys window after five presses
//! of Shift.
//!
//! What Windows had is written to a file before anything changes, as for the desk in `switcher.rs`: after a
//! crash, the next start gives it back. Only what Vesper changed is given back, and only if nobody changed
//! it since.
//!
//! No public function turns the notifications of other programs off. The switch of the Settings app is
//! `ToastEnabled`, read by the notification service of the session when it starts: it is started again after
//! each change. The sticky keys follow « Disabling Shortcut Keys in Games » (Microsoft), without
//! `SPIF_UPDATEINIFILE`: Windows forgets that change by itself when the session closes.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};
use std::thread;

/// Shortcut on, and window asking whether to use it
const STICKY_ON: u32 = 1;
const STICKY_SHORTCUT: u32 = 4 | 8;

/// What Vesper changes in Windows.
trait System {
    /// `None`: never set, which means on
    fn toasts(&self) -> Result<Option<u32>, String>;
    fn set_toasts(&self, value: Option<u32>) -> Result<(), String>;
    /// Flags of `STICKYKEYS`
    fn sticky_keys(&self) -> Result<u32, String>;
    fn set_sticky_keys(&self, flags: u32) -> Result<(), String>;
}

/// What has to be given back. Absent for what Vesper left alone.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Before {
    toasts: Option<Toasts>,
    /// Bits of the shortcut that were on
    sticky_shortcut: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Toasts {
    value: Option<u32>,
}

struct Quiet<S> {
    system: S,
    file: PathBuf,
    /// Since this start of Vesper
    active: bool,
}

impl<S: System> Quiet<S> {
    fn apply(&mut self, quiet: bool) {
        if quiet == self.active && (quiet || !self.file.exists()) {
            return;
        }
        // Also what a crash left behind, before looking at what Windows has
        if let Err(err) = self.give_back() {
            crate::logs::error(format!("Windows silencieux, état d’avant non rendu : {err}"));
            return;
        }
        self.active = false;
        if quiet {
            match self.hush() {
                Ok(()) => self.active = true,
                Err(err) => crate::logs::error(format!("Windows silencieux impossible : {err}")),
            }
        }
    }

    fn hush(&self) -> Result<(), String> {
        let toasts = self.system.toasts()?;
        let sticky = self.system.sticky_keys()?;
        let shortcut = sticky & STICKY_SHORTCUT;
        let before = Before {
            toasts: (toasts != Some(0)).then_some(Toasts { value: toasts }),
            // Someone who needs the sticky keys keeps their shortcut
            sticky_shortcut: (sticky & STICKY_ON == 0 && shortcut != 0).then_some(shortcut),
        };
        if before == Before::default() {
            crate::logs::info("Windows silencieux : il l’était déjà");
            return Ok(());
        }
        let json = serde_json::to_string_pretty(&before).map_err(|e| e.to_string())?;
        crate::settings::write_atomic(&self.file, &json).map_err(|e| e.to_string())?;
        if before.sticky_shortcut.is_some() {
            self.system.set_sticky_keys(sticky & !STICKY_SHORTCUT)?;
        }
        if before.toasts.is_some() {
            self.system.set_toasts(Some(0))?;
        }
        crate::logs::info(format!("Windows silencieux : {before:?}"));
        Ok(())
    }

    /// The file stays until everything is back, so that the next start can try again.
    fn give_back(&self) -> Result<(), String> {
        let json = match fs::read_to_string(&self.file) {
            Ok(json) => json,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(err) => return Err(err.to_string()),
        };
        // Written in one go: unreadable, it says nothing that could be given back
        let before: Before = serde_json::from_str(&json).unwrap_or_default();
        // One failure does not prevent the other
        let sticky = self.give_sticky_keys_back(&before);
        self.give_toasts_back(&before)?;
        sticky?;
        fs::remove_file(&self.file).map_err(|e| e.to_string())?;
        crate::logs::info("Windows a retrouvé ses notifications et ses touches rémanentes d’avant");
        Ok(())
    }

    fn give_sticky_keys_back(&self, before: &Before) -> Result<(), String> {
        let Some(shortcut) = before.sticky_shortcut else {
            return Ok(());
        };
        let now = self.system.sticky_keys()?;
        // Otherwise Windows forgot our change, or the user made theirs
        if now & STICKY_SHORTCUT == 0 {
            self.system.set_sticky_keys(now | shortcut)?;
        }
        Ok(())
    }

    fn give_toasts_back(&self, before: &Before) -> Result<(), String> {
        let Some(toasts) = &before.toasts else {
            return Ok(());
        };
        if self.system.toasts()? == Some(0) {
            self.system.set_toasts(toasts.value)?;
        }
        Ok(())
    }
}

static QUIET: LazyLock<Mutex<Quiet<windows_system::Windows>>> = LazyLock::new(|| {
    Mutex::new(Quiet {
        system: windows_system::Windows,
        file: crate::settings::data_dir().join("windows_quiet.json"),
        active: false,
    })
});
static WANTED: AtomicBool = AtomicBool::new(false);

fn settle() {
    // Read under the lock: the last one asked for wins, whatever the order of the threads
    let mut quiet = QUIET.lock().unwrap_or_else(|e| e.into_inner());
    quiet.apply(WANTED.load(Ordering::SeqCst));
}

/// To be called each time the TV comes or goes. In the background: the service takes a moment.
pub fn follow(quiet: bool) {
    WANTED.store(quiet, Ordering::SeqCst);
    thread::spawn(settle);
}

/// Vesper is about to leave: returns once Windows has everything back.
pub fn give_back_now() {
    WANTED.store(false, Ordering::SeqCst);
    settle();
}

#[cfg(windows)]
mod windows_system {
    use super::System;
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::time::{Duration, Instant};
    use windows::core::{w, Error, Owned, PCWSTR, PWSTR};
    use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SERVICE_ALREADY_RUNNING, WIN32_ERROR};
    use windows::Win32::System::Registry::{
        RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_DWORD, RRF_RT_REG_DWORD,
    };
    use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
    use windows::Win32::System::Services::{
        ControlService, EnumServicesStatusExW, OpenSCManagerW, OpenServiceW, QueryServiceStatus, StartServiceW,
        ENUM_SERVICE_STATUS_PROCESSW, SC_ENUM_PROCESS_INFO, SC_HANDLE, SC_MANAGER_CONNECT,
        SC_MANAGER_ENUMERATE_SERVICE, SERVICE_ACTIVE, SERVICE_CONTROL_STOP, SERVICE_QUERY_STATUS, SERVICE_START,
        SERVICE_STATUS, SERVICE_STOP, SERVICE_STOPPED, SERVICE_WIN32,
    };
    use windows::Win32::UI::Accessibility::{STICKYKEYS, STICKYKEYS_FLAGS};
    use windows::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPI_GETSTICKYKEYS, SPI_SETSTICKYKEYS, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    };

    const KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\PushNotifications");
    const VALUE: PCWSTR = w!("ToastEnabled");
    /// One for each open session, named `WpnUserService_` and a number
    const SERVICE: &str = "WpnUserService_";
    const STOP_TIMEOUT: Duration = Duration::from_secs(5);

    pub struct Windows;

    fn done(status: WIN32_ERROR) -> Result<(), String> {
        status.ok().map_err(|e| e.to_string())
    }

    impl System for Windows {
        fn toasts(&self) -> Result<Option<u32>, String> {
            let mut value = 0u32;
            let mut size = size_of::<u32>() as u32;
            let status = unsafe {
                RegGetValueW(
                    HKEY_CURRENT_USER,
                    KEY,
                    VALUE,
                    RRF_RT_REG_DWORD,
                    None,
                    Some((&raw mut value).cast()),
                    Some(&mut size),
                )
            };
            if status == ERROR_FILE_NOT_FOUND {
                return Ok(None);
            }
            done(status).map(|()| Some(value))
        }

        fn set_toasts(&self, value: Option<u32>) -> Result<(), String> {
            done(unsafe {
                match value {
                    Some(value) => {
                        let data = (&raw const value).cast::<c_void>();
                        RegSetKeyValueW(HKEY_CURRENT_USER, KEY, VALUE, REG_DWORD.0, Some(data), size_of::<u32>() as u32)
                    }
                    None => RegDeleteKeyValueW(HKEY_CURRENT_USER, KEY, VALUE),
                }
            })?;
            // The value is right: without the service, it only counts from the next session
            if let Err(err) = restart_service() {
                crate::logs::error(format!("Service de notifications non relancé : {err}"));
            }
            Ok(())
        }

        fn sticky_keys(&self) -> Result<u32, String> {
            let mut keys = STICKYKEYS { cbSize: size_of::<STICKYKEYS>() as u32, ..Default::default() };
            unsafe {
                SystemParametersInfoW(SPI_GETSTICKYKEYS, keys.cbSize, Some((&raw mut keys).cast()), Default::default())
            }
            .map_err(|e| e.to_string())?;
            Ok(keys.dwFlags.0)
        }

        fn set_sticky_keys(&self, flags: u32) -> Result<(), String> {
            let mut keys = STICKYKEYS { cbSize: size_of::<STICKYKEYS>() as u32, dwFlags: STICKYKEYS_FLAGS(flags) };
            // Nothing is written in the profile of the user
            let for_this_session = SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0);
            unsafe {
                SystemParametersInfoW(SPI_SETSTICKYKEYS, keys.cbSize, Some((&raw mut keys).cast()), for_this_session)
            }
            .map_err(|e| e.to_string())
        }
    }

    /// Notification service of this session. Its name and nothing else is looked at.
    pub(super) fn service_name(manager: SC_HANDLE) -> Result<Vec<u16>, String> {
        let mut needed = 0u32;
        let mut count = 0u32;
        // Aligned for the structures at its beginning, 256 KiB is the most Windows gives at once
        let mut buffer = vec![0u64; 32 * 1024];
        let mut resume = 0u32;
        let session_of = |pid: u32| {
            let mut session = u32::MAX;
            unsafe { ProcessIdToSessionId(pid, &mut session) }.is_ok().then_some(session)
        };
        let ours = session_of(std::process::id());
        unsafe {
            let bytes = std::slice::from_raw_parts_mut(buffer.as_mut_ptr().cast::<u8>(), buffer.len() * 8);
            EnumServicesStatusExW(
                manager,
                SC_ENUM_PROCESS_INFO,
                SERVICE_WIN32,
                SERVICE_ACTIVE,
                Some(bytes),
                &mut needed,
                &mut count,
                Some(&mut resume),
                PCWSTR::null(),
            )
            .map_err(|e| e.to_string())?;
            let services =
                std::slice::from_raw_parts(buffer.as_ptr().cast::<ENUM_SERVICE_STATUS_PROCESSW>(), count as usize);
            services
                .iter()
                .find(|s| {
                    wide(s.lpServiceName).is_some_and(|name| name.starts_with(SERVICE))
                        && session_of(s.ServiceStatusProcess.dwProcessId) == ours
                })
                .map(|s| s.lpServiceName.as_wide().iter().copied().chain([0]).collect())
                .ok_or_else(|| "absent".to_string())
        }
    }

    unsafe fn wide(text: PWSTR) -> Option<String> {
        (!text.is_null()).then(|| text.to_string().ok()).flatten()
    }

    pub(super) fn manager() -> Result<Owned<SC_HANDLE>, String> {
        unsafe {
            OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_CONNECT | SC_MANAGER_ENUMERATE_SERVICE)
                .map(|handle| Owned::new(handle))
                .map_err(|e| e.to_string())
        }
    }

    /// Windows lets the user in front of the screen do it, without administrator rights.
    fn restart_service() -> Result<(), String> {
        let text = |e: Error| e.to_string();
        let manager = manager()?;
        let name = service_name(*manager)?;
        unsafe {
            let access = SERVICE_STOP | SERVICE_START | SERVICE_QUERY_STATUS;
            let service = Owned::new(OpenServiceW(*manager, PCWSTR(name.as_ptr()), access).map_err(text)?);
            let mut status = SERVICE_STATUS::default();
            ControlService(*service, SERVICE_CONTROL_STOP, &mut status).map_err(text)?;
            let since = Instant::now();
            while status.dwCurrentState != SERVICE_STOPPED && since.elapsed() < STOP_TIMEOUT {
                std::thread::sleep(Duration::from_millis(50));
                QueryServiceStatus(*service, &mut status).map_err(text)?;
            }
            // Never left stopped: Windows would have no notification at all until the next session
            let start = || match StartServiceW(*service, None) {
                Err(err) if err.code() == ERROR_SERVICE_ALREADY_RUNNING.to_hresult() => Ok(()),
                other => other,
            };
            let mut started = start();
            for _ in 0..10 {
                if started.is_ok() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(300));
                started = start();
            }
            started.map_err(text)
        }
    }
}

#[cfg(not(windows))]
mod windows_system {
    pub struct Windows;

    impl super::System for Windows {
        fn toasts(&self) -> Result<Option<u32>, String> {
            Ok(Some(0))
        }
        fn set_toasts(&self, _value: Option<u32>) -> Result<(), String> {
            Ok(())
        }
        fn sticky_keys(&self) -> Result<u32, String> {
            Ok(0)
        }
        fn set_sticky_keys(&self, _flags: u32) -> Result<(), String> {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;
    use std::sync::atomic::AtomicU64;

    /// Never the real Windows: these tests run on the PC of whoever works on Vesper.
    #[derive(Default)]
    struct Fake {
        toasts: Cell<Option<u32>>,
        sticky: Cell<u32>,
        broken: Cell<bool>,
        changes: RefCell<Vec<String>>,
        /// Was the file there at each change?
        file: RefCell<PathBuf>,
        noted_first: Cell<bool>,
    }

    impl Fake {
        fn change(&self, what: String) -> Result<(), String> {
            if self.broken.get() {
                return Err("refused".into());
            }
            self.noted_first.set(self.noted_first.get() && self.file.borrow().is_file());
            self.changes.borrow_mut().push(what);
            Ok(())
        }
    }

    impl System for Rc<Fake> {
        fn toasts(&self) -> Result<Option<u32>, String> {
            Ok(self.toasts.get())
        }
        fn set_toasts(&self, value: Option<u32>) -> Result<(), String> {
            self.change(format!("toasts {value:?}"))?;
            self.toasts.set(value);
            Ok(())
        }
        fn sticky_keys(&self) -> Result<u32, String> {
            Ok(self.sticky.get())
        }
        fn set_sticky_keys(&self, flags: u32) -> Result<(), String> {
            self.change(format!("sticky {flags}"))?;
            self.sticky.set(flags);
            Ok(())
        }
    }

    /// Flags of a Windows that nobody has touched: available, shortcut, window and sound
    const DEFAULT_STICKY: u32 = 0x1FE;

    struct Pc {
        windows: Rc<Fake>,
        quiet: Quiet<Rc<Fake>>,
    }

    impl Pc {
        fn new(toasts: Option<u32>, sticky: u32) -> Self {
            static COUNT: AtomicU64 = AtomicU64::new(0);
            let number = COUNT.fetch_add(1, Ordering::Relaxed);
            let file = std::env::temp_dir().join(format!("vesper_quiet_{}_{number}.json", std::process::id()));
            let windows = Rc::new(Fake {
                toasts: Cell::new(toasts),
                sticky: Cell::new(sticky),
                file: RefCell::new(file.clone()),
                noted_first: Cell::new(true),
                ..Default::default()
            });
            Self { quiet: Quiet { system: Rc::clone(&windows), file, active: false }, windows }
        }

        /// Vesper crashed, then starts again.
        fn restart_vesper(&mut self) {
            self.quiet = Quiet { system: Rc::clone(&self.windows), file: self.quiet.file.clone(), active: false };
        }

        fn state(&self) -> (Option<u32>, u32) {
            (self.windows.toasts.get(), self.windows.sticky.get())
        }

        fn changes(&self) -> Vec<String> {
            self.windows.changes.take()
        }
    }

    impl Drop for Pc {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.quiet.file);
        }
    }

    #[test]
    fn windows_is_quiet_on_the_tv_then_exactly_as_before() {
        for before in [None, Some(1)] {
            let mut pc = Pc::new(before, DEFAULT_STICKY);
            pc.quiet.apply(true);
            assert_eq!(pc.state(), (Some(0), DEFAULT_STICKY & !12));
            assert!(pc.windows.noted_first.get(), "written down before the first change");
            pc.changes();
            // Coming back from a game, changing the picture…
            pc.quiet.apply(true);
            assert!(pc.changes().is_empty());
            pc.quiet.apply(false);
            assert_eq!(pc.state(), (before, DEFAULT_STICKY));
            assert!(!pc.quiet.file.exists());
            pc.changes();
            pc.quiet.apply(false);
            assert!(pc.changes().is_empty());
        }
    }

    #[test]
    fn what_was_already_off_is_left_alone() {
        let mut pc = Pc::new(Some(0), DEFAULT_STICKY & !12);
        pc.quiet.apply(true);
        assert!(!pc.quiet.file.exists());
        pc.quiet.apply(false);
        assert!(pc.changes().is_empty());

        // Only the notifications were off
        let mut pc = Pc::new(Some(0), DEFAULT_STICKY);
        pc.quiet.apply(true);
        pc.quiet.apply(false);
        assert_eq!(pc.state(), (Some(0), DEFAULT_STICKY));
        assert!(pc.changes().iter().all(|c| c.starts_with("sticky")));

        // Someone uses the sticky keys: their shortcut stays
        let mut pc = Pc::new(None, DEFAULT_STICKY | STICKY_ON);
        pc.quiet.apply(true);
        assert_eq!(pc.state(), (Some(0), DEFAULT_STICKY | STICKY_ON));
    }

    #[test]
    fn a_crash_gives_everything_back_at_the_next_start() {
        let mut pc = Pc::new(None, DEFAULT_STICKY);
        pc.quiet.apply(true);
        pc.restart_vesper();
        pc.quiet.apply(false);
        assert_eq!(pc.state(), (None, DEFAULT_STICKY));

        // The session was closed too: Windows gave the sticky keys back by itself
        pc.quiet.apply(true);
        pc.restart_vesper();
        pc.windows.sticky.set(DEFAULT_STICKY);
        pc.changes();
        pc.quiet.apply(false);
        assert_eq!(pc.state(), (None, DEFAULT_STICKY));
        assert_eq!(pc.changes(), ["toasts None"]);

        // Straight back to the TV: what counts is still the state of before the crash
        pc.quiet.apply(true);
        pc.restart_vesper();
        pc.quiet.apply(true);
        assert_eq!(pc.state().0, Some(0));
        pc.quiet.apply(false);
        assert_eq!(pc.state(), (None, DEFAULT_STICKY));
    }

    #[test]
    fn a_change_made_by_the_user_meanwhile_wins() {
        let mut pc = Pc::new(None, DEFAULT_STICKY);
        pc.quiet.apply(true);
        pc.windows.toasts.set(Some(1));
        pc.windows.sticky.set(4);
        pc.changes();
        pc.quiet.apply(false);
        assert_eq!(pc.state(), (Some(1), 4));
        assert!(pc.changes().is_empty());
        assert!(!pc.quiet.file.exists());
    }

    #[test]
    fn a_refusal_of_windows_is_tried_again_later() {
        let mut pc = Pc::new(Some(1), DEFAULT_STICKY);
        pc.quiet.apply(true);
        pc.windows.broken.set(true);
        pc.quiet.apply(false);
        assert_eq!(pc.state().0, Some(0));
        assert!(pc.quiet.file.exists(), "kept for the next try");
        pc.windows.broken.set(false);
        pc.quiet.apply(false);
        assert_eq!(pc.state(), (Some(1), DEFAULT_STICKY));

        // Refused from the start: nothing changed, nothing to give back
        let mut pc = Pc::new(Some(1), DEFAULT_STICKY);
        pc.windows.broken.set(true);
        pc.quiet.apply(true);
        pc.windows.broken.set(false);
        pc.quiet.apply(false);
        assert_eq!(pc.state(), (Some(1), DEFAULT_STICKY));
    }

    #[test]
    fn a_damaged_file_blocks_nothing() {
        let mut pc = Pc::new(Some(1), DEFAULT_STICKY);
        fs::write(&pc.quiet.file, "{").unwrap();
        pc.quiet.apply(false);
        assert!(!pc.quiet.file.exists());
        assert_eq!(pc.state(), (Some(1), DEFAULT_STICKY));
    }

    /// Only reads: nothing is changed in Windows. To be run by hand.
    #[test]
    #[ignore]
    #[cfg(windows)]
    fn finds_what_it_needs_in_this_windows() {
        let windows = windows_system::Windows;
        println!("ToastEnabled {:?}, sticky keys {:#x}", windows.toasts(), windows.sticky_keys().unwrap());
        let manager = windows_system::manager().unwrap();
        println!("{}", String::from_utf16_lossy(&windows_system::service_name(*manager).unwrap()));
    }
}
