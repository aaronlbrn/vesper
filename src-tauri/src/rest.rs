//! Out of sight, Vesper gives its memory back: WebView2 is never told that its window is hidden, minimised or
//! behind a game, and would keep the page running with all its pictures. The page is frozen as it is, and goes on
//! where it was.
//! Most of the video memory stays with the graphics process of WebView2, whatever the page does (327 MB, then 281).

#[cfg(windows)]
use std::cell::Cell;
#[cfg(windows)]
use std::time::Instant;
use std::time::Duration;
use tauri::WebviewWindow;

/// Long enough to come back at once from a short absence, and for the page to finish what it was doing.
const BEFORE_REST: Duration = Duration::from_secs(10);
/// Started near the clock, the page still has to load the library.
const BEFORE_FIRST_REST: Duration = Duration::from_secs(45);
/// Behind a game that fills the screen, Vesper is often wanted again at once: a launcher, a loading screen.
const BEFORE_REST_BEHIND: Duration = Duration::from_secs(30);
/// Nothing tells a window that another one covers it, or has just left: it has to look.
#[cfg(windows)]
const LOOK: Duration = Duration::from_secs(1);
#[cfg(windows)]
const LOOK_AT_REST: Duration = Duration::from_millis(200);
/// WebView2 frees what it can by itself first.
#[cfg(windows)]
const BEFORE_TRIM: Duration = Duration::from_secs(3);

/// To be called once for each window, from the main thread.
#[cfg(windows)]
pub fn follow(window: &WebviewWindow) {
    follow_after(window, Delays { first: BEFORE_FIRST_REST, away: BEFORE_REST, behind: BEFORE_REST_BEHIND });
}

/// Time out of sight before the page rests.
#[cfg(windows)]
#[derive(Clone, Copy)]
struct Delays {
    first: Duration,
    /// Hidden or minimised
    away: Duration,
    /// Behind another application that fills the screen
    behind: Duration,
}

/// Since when the window has been behind another one.
#[cfg(windows)]
#[derive(Default)]
struct Behind(Cell<Option<Instant>>);

#[cfg(windows)]
impl Behind {
    /// Has it lasted this long?
    fn lasts(&self, is_behind: bool, now: Instant, delay: Duration) -> bool {
        let since = is_behind.then(|| self.0.get().unwrap_or(now));
        self.0.set(since);
        since.is_some_and(|since| now - since >= delay)
    }

    fn forget(&self) {
        self.0.set(None);
    }
}

#[cfg(windows)]
fn follow_after(window: &WebviewWindow, delays: Delays) {
    let Ok(hwnd) = window.hwnd() else { return };
    let hwnd = hwnd.0 as isize;
    let _ = window.with_webview(move |webview| {
        if let Err(err) = win32::follow(hwnd, webview.controller(), webview.environment(), delays) {
            crate::logs::error(format!("Repos : {err}"));
        }
    });
}

/// The page is needed before its window is shown.
#[cfg(windows)]
pub fn wake(window: &WebviewWindow) {
    if let Ok(hwnd) = window.hwnd() {
        win32::ask_to_wake(hwnd.0 as isize);
    }
}

#[cfg(not(windows))]
pub fn follow(_window: &WebviewWindow) {}

#[cfg(not(windows))]
pub fn wake(_window: &WebviewWindow) {}

#[cfg(windows)]
mod win32 {
    use super::{Behind, Delays, LOOK, LOOK_AT_REST};
    use crate::running_game::is_out_of_sight;
    use std::cell::Cell;
    use std::time::{Duration, Instant};
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2Controller, ICoreWebView2Environment, ICoreWebView2Environment8, ICoreWebView2_19,
        ICoreWebView2_3, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
    };
    use webview2_com::TrySuspendCompletedHandler;
    use windows::core::{Interface, Result, BOOL};
    use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::Threading::{
        GetCurrentProcess, OpenProcess, SetProcessWorkingSetSize, PROCESS_QUERY_LIMITED_INFORMATION,
        PROCESS_SET_QUOTA,
    };
    use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
    use windows::Win32::UI::WindowsAndMessaging::{
        IsIconic, IsWindowVisible, KillTimer, SendMessageTimeoutW, SetTimer, SMTO_ABORTIFHUNG, WA_INACTIVE,
        WM_ACTIVATE, WM_APP, WM_NCDESTROY, WM_SHOWWINDOW, WM_SIZE, WM_TIMER,
    };

    /// Also the id of the timer: "REST"
    const ID: usize = 0x5245_5354;
    /// Timer that looks at what covers the window: "LOOK"
    const LOOK_ID: usize = 0x4C4F_4F4B;
    const WM_WAKE: u32 = WM_APP + 0x2E5;

    struct Page {
        controller: ICoreWebView2Controller,
        environment: ICoreWebView2Environment,
        resting: Cell<bool>,
        behind: Behind,
        delays: Delays,
    }

    pub fn follow(
        raw: isize,
        controller: ICoreWebView2Controller,
        environment: ICoreWebView2Environment,
        delays: Delays,
    ) -> Result<()> {
        let hwnd = HWND(raw as *mut _);
        let page = Page { controller, environment, resting: Cell::new(false), behind: Behind::default(), delays };
        let page = Box::into_raw(Box::new(page));
        unsafe {
            if !SetWindowSubclass(hwnd, Some(watch), ID, page as usize).as_bool() {
                drop(Box::from_raw(page));
                return Err(windows::core::Error::from_thread());
            }
            if is_away(hwnd) {
                rest_in(hwnd, delays.first);
            }
            look_every(hwnd, LOOK);
        }
        Ok(())
    }

    pub fn ask_to_wake(raw: isize) {
        unsafe {
            SendMessageTimeoutW(HWND(raw as *mut _), WM_WAKE, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 200, None);
        }
    }

    unsafe fn is_away(hwnd: HWND) -> bool {
        !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool()
    }

    /// Starts the wait again if it was already running.
    unsafe fn rest_in(hwnd: HWND, delay: Duration) {
        SetTimer(Some(hwnd), ID, delay.as_millis() as u32, None);
    }

    unsafe fn look_every(hwnd: HWND, delay: Duration) {
        SetTimer(Some(hwnd), LOOK_ID, delay.as_millis() as u32, None);
    }

    /// Every way to hide, minimise or show the window goes through here, from Vesper or from Windows.
    unsafe extern "system" fn watch(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        _id: usize,
        page: usize,
    ) -> LRESULT {
        // Freed only below, with the window
        let state = &*(page as *const Page);
        match msg {
            // Sent before the window is on screen
            WM_SHOWWINDOW if wparam.0 != 0 && !IsIconic(hwnd).as_bool() => {
                let _ = KillTimer(Some(hwnd), ID);
                state.wake();
            }
            WM_SHOWWINDOW => rest_in(hwnd, state.delays.away),
            // In front again, sometimes without having been hidden: before anything is drawn
            WM_ACTIVATE if wparam.0 as u32 & 0xFFFF != WA_INACTIVE && !is_away(hwnd) => {
                let _ = KillTimer(Some(hwnd), ID);
                state.wake();
            }
            WM_SIZE if is_away(hwnd) => {
                if !state.resting.get() {
                    rest_in(hwnd, state.delays.away);
                }
            }
            WM_SIZE => {
                let _ = KillTimer(Some(hwnd), ID);
                state.wake();
            }
            WM_WAKE => {
                state.wake();
                if is_away(hwnd) {
                    rest_in(hwnd, state.delays.away);
                }
                return LRESULT(1);
            }
            WM_TIMER if wparam.0 == ID => {
                let _ = KillTimer(Some(hwnd), ID);
                if state.resting.get() {
                    let _ = state.trim();
                } else if is_away(hwnd) {
                    state.rest();
                    rest_in(hwnd, super::BEFORE_TRIM);
                }
                return LRESULT(0);
            }
            WM_TIMER if wparam.0 == LOOK_ID => {
                state.look(hwnd);
                return LRESULT(0);
            }
            WM_NCDESTROY => {
                let _ = RemoveWindowSubclass(hwnd, Some(watch), ID);
                drop(Box::from_raw(page as *mut Page));
            }
            _ => {}
        }
        DefSubclassProc(hwnd, msg, wparam, lparam)
    }

    impl Page {
        /// A game that fills the screen hides Vesper as well as anything, and needs the memory more.
        unsafe fn look(&self, hwnd: HWND) {
            if is_away(hwnd) {
                self.behind.forget();
                return;
            }
            let is_behind = is_out_of_sight(hwnd.0 as isize);
            let lasts = self.behind.lasts(is_behind, Instant::now(), self.delays.behind);
            if lasts && !self.resting.get() {
                self.rest();
                rest_in(hwnd, super::BEFORE_TRIM);
                look_every(hwnd, LOOK_AT_REST);
            } else if !is_behind && self.resting.get() {
                let _ = KillTimer(Some(hwnd), ID);
                self.wake();
            } else if !self.resting.get() {
                look_every(hwnd, LOOK);
            }
        }

        fn rest(&self) {
            if self.resting.replace(true) {
                return;
            }
            if let Err(err) = unsafe { self.try_rest() } {
                crate::logs::error(format!("Repos : {err}"));
            }
        }

        fn wake(&self) {
            self.behind.forget();
            if !self.resting.replace(false) {
                return;
            }
            if let Err(err) = unsafe { self.try_wake() } {
                crate::logs::error(format!("Réveil : {err}"));
            }
        }

        unsafe fn try_rest(&self) -> Result<()> {
            // WebView2 only freezes a page that is not shown
            self.controller.SetIsVisible(false)?;
            let core = self.controller.CoreWebView2()?;
            if let Ok(core) = core.cast::<ICoreWebView2_19>() {
                core.SetMemoryUsageTargetLevel(COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW)?;
            }
            core.cast::<ICoreWebView2_3>()?.TrySuspend(&TrySuspendCompletedHandler::create(Box::new(|_, _| Ok(()))))
        }

        /// What Vesper and WebView2 no longer touch goes back to Windows, for the game. What they still use
        /// comes back by itself.
        unsafe fn trim(&self) -> Result<()> {
            let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
            let processes = self.environment.cast::<ICoreWebView2Environment8>()?.GetProcessInfos()?;
            let mut count = 0;
            processes.Count(&mut count)?;
            for i in 0..count {
                let mut pid = 0;
                processes.GetValueAtIndex(i)?.ProcessId(&mut pid)?;
                let access = PROCESS_SET_QUOTA | PROCESS_QUERY_LIMITED_INFORMATION;
                if let Ok(process) = OpenProcess(access, false, pid as u32) {
                    let _ = SetProcessWorkingSetSize(process, usize::MAX, usize::MAX);
                    let _ = CloseHandle(process);
                }
            }
            Ok(())
        }

        unsafe fn try_wake(&self) -> Result<()> {
            // First: a page that stays invisible would be worse than one that stays light
            self.controller.SetIsVisible(true)?;
            let core = self.controller.CoreWebView2()?;
            let sleeper = core.cast::<ICoreWebView2_3>()?;
            let mut suspended = BOOL::default();
            sleeper.IsSuspended(&mut suspended)?;
            if suspended.as_bool() {
                sleeper.Resume()?;
            }
            if let Ok(core) = core.cast::<ICoreWebView2_19>() {
                core.SetMemoryUsageTargetLevel(COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL)?;
            }
            Ok(())
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::sync::mpsc::{channel, Receiver};
    use std::time::Instant;
    use tauri::{AppHandle, Listener, Manager, WebviewUrl, WebviewWindowBuilder};
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_3;
    use windows::core::{Interface, BOOL};

    #[test]
    fn the_wait_behind_a_game_starts_again_each_time_vesper_is_seen() {
        let (start, delay) = (Instant::now(), Duration::from_secs(30));
        let at = |seconds| start + Duration::from_secs(seconds);
        let behind = Behind::default();
        assert!(!behind.lasts(true, at(0), delay));
        assert!(!behind.lasts(true, at(29), delay));
        assert!(behind.lasts(true, at(30), delay));
        assert!(!behind.lasts(false, at(31), delay));
        assert!(!behind.lasts(true, at(32), delay), "a loading screen left for a moment");
        assert!(behind.lasts(true, at(62), delay));
        behind.forget();
        assert!(!behind.lasts(true, at(63), delay), "woken for the menu of the PS button");
    }

    fn suspended(window: &WebviewWindow) -> bool {
        let (tx, rx) = channel();
        let _ = window.with_webview(move |w| unsafe {
            let mut is = BOOL::default();
            let core = w.controller().CoreWebView2().unwrap().cast::<ICoreWebView2_3>().unwrap();
            core.IsSuspended(&mut is).unwrap();
            let _ = tx.send(is.as_bool());
        });
        rx.recv_timeout(Duration::from_secs(5)).unwrap()
    }

    /// Asks the page to answer, and gives the time it took.
    fn answers(window: &WebviewWindow, said: &Receiver<()>, patience: Duration) -> Option<Duration> {
        while said.try_recv().is_ok() {}
        let start = Instant::now();
        window.eval("requestAnimationFrame(() => window.__TAURI__.event.emit('rest-test'))").unwrap();
        said.recv_timeout(patience).ok().map(|()| start.elapsed())
    }

    fn scenario(app: &AppHandle, window: &WebviewWindow) {
        let (tx, said) = channel();
        app.listen_any("rest-test", move |_| {
            let _ = tx.send(());
        });
        let second = Duration::from_secs(1);
        let pause = || std::thread::sleep(Duration::from_millis(2500));
        pause();
        assert!(answers(window, &said, 5 * second).is_some(), "the page works");

        window.hide().unwrap();
        assert!(!suspended(window), "not at once");
        pause();
        assert!(suspended(window), "hidden");
        assert!(answers(window, &said, second).is_none(), "frozen");
        assert!(suspended(window), "a message does not wake it");
        window.show().unwrap();
        assert!(!suspended(window), "shown");
        assert!(said.recv_timeout(second).is_ok(), "what was said meanwhile is not lost");

        window.minimize().unwrap();
        pause();
        assert!(suspended(window), "minimised");
        window.unminimize().unwrap();
        assert!(answers(window, &said, second).is_some(), "restored");

        window.hide().unwrap();
        pause();
        std::thread::sleep(BEFORE_TRIM);
        wake(window);
        let time = answers(window, &said, second).expect("needed before it is shown");
        println!("woken in {time:?}");
        assert!(time < Duration::from_millis(250), "the Guide button does not wait longer: {time:?}");
        pause();
        assert!(suspended(window), "not shown in the end");
        window.show().unwrap();
        assert!(answers(window, &said, second).is_some());

        let game = Game::start();
        pause();
        std::thread::sleep(BEFORE_TRIM);
        assert!(suspended(window), "behind another application");
        wake(window);
        let time = answers(window, &said, second).expect("the menu of the PS button, over the game");
        println!("woken behind a game in {time:?}");
        assert!(time < Duration::from_millis(250), "the PS button does not wait longer: {time:?}");
        pause();
        assert!(suspended(window), "the game goes on");
        window.set_focus().unwrap();
        let time = answers(window, &said, second).expect("Vesper comes back in front");
        println!("in front again in {time:?}");
        std::thread::sleep(second);
        assert!(!suspended(window), "the game is still there, but Vesper is in front");
        drop(game);

        let game = Game::start();
        pause();
        assert!(suspended(window), "a second game");
        while said.try_recv().is_ok() {}
        window.eval("requestAnimationFrame(() => window.__TAURI__.event.emit('rest-test'))").unwrap();
        let start = Instant::now();
        drop(game);
        assert!(said.recv_timeout(2 * second).is_ok(), "seen again once the game has gone");
        println!("seen again {:?} after the game was closed", start.elapsed());
    }

    /// A black window over the whole screen, from another program. Closed with the test, even a failed one.
    struct Game(std::process::Child);

    impl Game {
        fn start() -> Self {
            use std::os::windows::process::CommandExt;
            const NO_CONSOLE: u32 = 0x0800_0000;
            let script = "Add-Type -AssemblyName System.Windows.Forms; $f = New-Object Windows.Forms.Form; \
                $f.FormBorderStyle = 'None'; $f.BackColor = 'Black'; $f.StartPosition = 'Manual'; \
                $f.Bounds = [Windows.Forms.Screen]::PrimaryScreen.Bounds; $f.TopMost = $true; \
                $t = New-Object Windows.Forms.Timer; $t.Interval = 20000; $t.Add_Tick({ $f.Close() }); $t.Start(); \
                $f.Add_Shown({ [Console]::Out.WriteLine($f.Handle) }); [Windows.Forms.Application]::Run($f)";
            let mut game = std::process::Command::new("powershell")
                .args(["-NoProfile", "-Command", script])
                .creation_flags(NO_CONSOLE)
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::null())
                .spawn()
                .map(Self)
                .unwrap();
            let mut handle = String::new();
            let mut said = std::io::BufReader::new(game.0.stdout.as_mut().unwrap());
            std::io::BufRead::read_line(&mut said, &mut handle).unwrap();
            // As Vesper does with the game it has just started
            crate::running_game::put_in_front(handle.trim().parse().unwrap());
            assert_ne!(crate::running_game::front_pid(), std::process::id(), "Vesper gives the front away");
            game
        }
    }

    impl Drop for Game {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    /// Opens a small window for a few seconds: `cargo test -- --ignored a_page_out_of_sight`
    #[test]
    #[ignore]
    fn a_page_out_of_sight_rests_and_wakes() {
        let mut context = tauri::generate_context!();
        context.config_mut().identifier = "com.vesper.tv.rest-test".into();
        context.config_mut().app.windows.clear();
        let app = tauri::Builder::<tauri::Wry>::default().any_thread().build(context).unwrap();
        let (tx, rx) = channel();
        let mut started = false;
        app.run_return(move |app, event| {
            if started || !matches!(event, tauri::RunEvent::Ready) {
                return;
            }
            started = true;
            let window = WebviewWindowBuilder::new(app, "tv", WebviewUrl::App("overlay.html".into()))
                .inner_size(320.0, 200.0)
                .focused(false)
                .build()
                .unwrap();
            let second = Duration::from_secs(1);
            follow_after(&window, Delays { first: second, away: second, behind: second });
            let (app, tx) = (app.clone(), tx.clone());
            std::thread::spawn(move || {
                let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| scenario(&app, &window)));
                let _ = tx.send(done.is_ok());
                let _ = app.get_webview_window("tv").map(|w| w.destroy());
                app.exit(0);
            });
        });
        assert!(rx.recv().unwrap(), "see the message above");
    }
}
