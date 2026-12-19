//! Window and processes of the game being watched: going back to it, closing it.

use crate::switcher::{find_game_pids, WatchTarget};
use std::thread;
use std::time::{Duration, Instant};

const CLOSE_TIMEOUT: Duration = Duration::from_secs(8);

/// Main window of the game, 0 when it has none (yet).
pub fn window(target: &WatchTarget) -> isize {
    let pids = find_game_pids(target);
    if pids.is_empty() {
        return 0;
    }
    largest(&native::windows_of(&pids))
}

/// Window of a game that is starting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameWindow {
    pub handle: isize,
    pub fills_screen: bool,
}

/// Window to show for these processes: one that fills its screen first, then the largest.
pub fn main_window(pids: &[u32]) -> Option<GameWindow> {
    if pids.is_empty() {
        return None;
    }
    let mut windows = native::windows_of(pids);
    windows.retain(|(_, area)| *area > 0);
    if let Some(&(handle, _)) = windows.iter().find(|(h, _)| native::fills_screen(*h)) {
        return Some(GameWindow {
            handle,
            fills_screen: true,
        });
    }
    Some(largest(&windows))
        .filter(|handle| *handle != 0)
        .map(|handle| GameWindow {
            handle,
            fills_screen: false,
        })
}

pub(crate) use crate::switcher::pids_where;
pub use native::{front_pid, monitor_of, process_path, put_in_front};

/// Often in fullscreen, without being games
const NOT_GAMES: &[&str] = &[
    "vlc", "mpc-hc", "mpc-hc64", "mpc-be", "mpc-be64", "mpv", "mpvnet", "potplayer", "potplayermini",
    "potplayermini64", "wmplayer", "microsoft.media.player", "video.ui", "kodi", "plex", "plex htpc",
    "stremio", "stremio-shell-ng", "jellyfinmediaplayer", "jellyfin desktop", "spotify", "discord", "powerpnt", "obs64",
];

fn may_be_a_game(path: &str) -> bool {
    !crate::launch::accepts_pointer(path) && !NOT_GAMES.contains(&crate::launch::stem(path).as_str())
}

/// Does a game, even one started without Vesper, fill the screen in front? Launchers, browsers, video
/// players and the Windows desktop are not games.
pub fn is_game_in_front() -> bool {
    native::front_fills_screen()
        && native::process_path(front_pid()).is_none_or(|path| may_be_a_game(&path))
}

/// Splash screens and tool windows are smaller than the game itself.
fn largest(windows: &[(isize, i64)]) -> isize {
    windows
        .iter()
        .max_by_key(|(_, area)| *area)
        .map_or(0, |(handle, _)| *handle)
}

/// Asks the game to close, like its own close button. Returns whether it did: it may be asking to save.
pub fn close(target: &WatchTarget) -> bool {
    let pids = find_game_pids(target);
    for (handle, _) in native::windows_of(&pids) {
        native::ask_to_close(handle);
    }
    wait_for_exit(target)
}

/// Ends the game without letting it save.
pub fn kill(target: &WatchTarget) -> Result<(), String> {
    for pid in find_game_pids(target) {
        native::terminate(pid);
    }
    if wait_for_exit(target) {
        Ok(())
    } else {
        Err("Windows a refusé de fermer ce jeu : fermez-le depuis le jeu lui-même.".to_string())
    }
}

fn wait_for_exit(target: &WatchTarget) -> bool {
    let start = Instant::now();
    loop {
        if find_game_pids(target).is_empty() {
            return true;
        }
        if start.elapsed() >= CLOSE_TIMEOUT {
            return false;
        }
        thread::sleep(Duration::from_millis(400));
    }
}

#[cfg(windows)]
mod native {
    use windows::core::{BOOL, PWSTR};
    use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, TerminateProcess, PROCESS_NAME_FORMAT,
        PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, EnumWindows, GetForegroundWindow, GetWindow, GetWindowLongW,
        GetWindowPlacement, GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindowVisible, PostMessageW,
        SetForegroundWindow, ShowWindowAsync, GW_OWNER, GWL_STYLE, SW_RESTORE, WINDOWPLACEMENT,
        WM_CLOSE, WS_CAPTION,
    };

    /// Process of the window in front, 0 when there is none.
    pub fn front_pid() -> u32 {
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid)) };
        pid
    }

    pub fn process_path(pid: u32) -> Option<String> {
        unsafe {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let mut buf = [0u16; 512];
            let mut len = buf.len() as u32;
            let found = QueryFullProcessImageNameW(
                process,
                PROCESS_NAME_FORMAT(0),
                PWSTR(buf.as_mut_ptr()),
                &mut len,
            );
            let _ = CloseHandle(process);
            found.ok()?;
            Some(String::from_utf16_lossy(&buf[..len as usize]))
        }
    }

    /// Nearly the whole screen. A game that lost its exclusive fullscreen is minimised by Windows.
    /// Screen showing this window.
    pub fn monitor_of(handle: isize) -> isize {
        unsafe { MonitorFromWindow(HWND(handle as *mut _), MONITOR_DEFAULTTONEAREST).0 as isize }
    }

    pub fn fills_screen(handle: isize) -> bool {
        let hwnd = HWND(handle as *mut _);
        unsafe {
            if IsIconic(hwnd).as_bool() {
                return true;
            }
            let mut window = RECT::default();
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            if GetWindowRect(hwnd, &mut window).is_err()
                || !GetMonitorInfoW(monitor, &mut info).as_bool()
            {
                return false;
            }
            let area = |r: &RECT| i64::from(r.right - r.left) * i64::from(r.bottom - r.top);
            area(&window) * 10 >= area(&info.rcMonitor) * 8
        }
    }

    /// The window in front covers its whole screen, without title bar: a maximised window has one.
    pub fn front_fills_screen() -> bool {
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.0.is_null() || GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0 {
                return false;
            }
            let mut window = RECT::default();
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            if GetWindowRect(hwnd, &mut window).is_err()
                || !GetMonitorInfoW(monitor, &mut info).as_bool()
            {
                return false;
            }
            let screen = info.rcMonitor;
            window.left <= screen.left
                && window.top <= screen.top
                && window.right >= screen.right
                && window.bottom >= screen.bottom
        }
    }

    /// Asks Windows, then looks at what is really in front.
    pub fn put_in_front(handle: isize) -> bool {
        let hwnd = HWND(handle as *mut _);
        unsafe {
            if IsIconic(hwnd).as_bool() {
                // Without waiting for the game, which may be busy loading
                let _ = ShowWindowAsync(hwnd, SW_RESTORE);
            }
            let _ = BringWindowToTop(hwnd);
            let _ = SetForegroundWindow(hwnd);
            std::thread::sleep(std::time::Duration::from_millis(80));
            GetForegroundWindow() == hwnd
        }
    }

    struct Search<'a> {
        pids: &'a [u32],
        found: Vec<(isize, i64)>,
    }

    /// Visible top-level windows of these processes, with their area when not minimised.
    pub fn windows_of(pids: &[u32]) -> Vec<(isize, i64)> {
        let mut search = Search {
            pids,
            found: Vec::new(),
        };
        unsafe {
            let _ = EnumWindows(Some(collect), LPARAM(&mut search as *mut Search as isize));
        }
        search.found
    }

    unsafe extern "system" fn collect(hwnd: HWND, param: LPARAM) -> BOOL {
        let search = &mut *(param.0 as *mut Search);
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let owned = GetWindow(hwnd, GW_OWNER).is_ok_and(|owner| !owner.0.is_null());
        if search.pids.contains(&pid) && IsWindowVisible(hwnd).as_bool() && !owned {
            let mut placement = WINDOWPLACEMENT {
                length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
                ..Default::default()
            };
            let _ = GetWindowPlacement(hwnd, &mut placement);
            let r = placement.rcNormalPosition;
            let area = i64::from(r.right - r.left) * i64::from(r.bottom - r.top);
            search.found.push((hwnd.0 as isize, area));
        }
        true.into()
    }

    pub fn ask_to_close(handle: isize) {
        unsafe {
            let _ = PostMessageW(Some(HWND(handle as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }

    pub fn terminate(pid: u32) {
        unsafe {
            if let Ok(process) = OpenProcess(PROCESS_TERMINATE, false, pid) {
                let _ = TerminateProcess(process, 1);
                let _ = CloseHandle(process);
            }
        }
    }
}

#[cfg(not(windows))]
mod native {
    pub fn windows_of(_pids: &[u32]) -> Vec<(isize, i64)> {
        Vec::new()
    }
    pub fn front_pid() -> u32 {
        0
    }
    pub fn process_path(_pid: u32) -> Option<String> {
        None
    }
    pub fn monitor_of(_handle: isize) -> isize {
        0
    }
    pub fn fills_screen(_handle: isize) -> bool {
        false
    }
    pub fn front_fills_screen() -> bool {
        false
    }
    pub fn put_in_front(_handle: isize) -> bool {
        false
    }
    pub fn ask_to_close(_handle: isize) {}
    pub fn terminate(_pid: u32) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn videos_and_browsers_in_fullscreen_are_not_games() {
        for app in ["vlc", "Discord", "chrome", "explorer", "Microsoft.Media.Player"] {
            assert!(!may_be_a_game(&format!(r"C:\Apps\{app}.exe")), "{app}");
        }
        assert!(may_be_a_game(r"D:\Games\Hades\Hades2.exe"));
    }

    #[test]
    fn the_game_is_its_largest_window() {
        assert_eq!(largest(&[(1, 400), (2, 8_294_400), (3, 0)]), 2);
        assert_eq!(largest(&[]), 0);
    }

    #[test]
    fn nothing_to_close_for_a_game_that_is_not_there() {
        let target = WatchTarget::Folder(r"C:\vesper-no-such-folder".to_string());
        assert_eq!(window(&target), 0);
        assert!(close(&target));
        assert!(kill(&target).is_ok());
    }
}
