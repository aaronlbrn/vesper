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
pub use native::{
    active_monitor_origin, covers_screen, cover_everything, exclusive_fullscreen, front_pid,
    front_window, fill_screen, framed_window, is_covered_by_other_window, is_out_of_sight, is_shown, is_too_small, monitor_of,
    owns_front, process_path, put_behind, put_in_front, remove_frame, stop_covering, window_title,
};

/// Often in fullscreen, without being games
const NOT_GAMES: &[&str] = &[
    "vlc", "mpc-hc", "mpc-hc64", "mpc-be", "mpc-be64", "mpv", "mpvnet", "potplayer", "potplayermini",
    "potplayermini64", "wmplayer", "microsoft.media.player", "video.ui", "kodi", "plex", "plex htpc",
    "stremio", "stremio-shell-ng", "jellyfinmediaplayer", "jellyfin desktop", "spotify", "discord", "powerpnt", "obs64",
];

fn may_be_a_game(path: &str) -> bool {
    !crate::launch::accepts_pointer(path)
        && !crate::launch::is_shell(path)
        && !NOT_GAMES.contains(&crate::launch::stem(path).as_str())
}

/// Does a game, even one started without Vesper, fill the screen in front? Launchers, browsers, video
/// players and the Windows desktop are not games.
pub fn is_game_in_front() -> bool {
    let pid = native::front_pid();
    pid != 0
        && pid != std::process::id()
        && native::front_fills_screen()
        && native::process_path(pid).is_none_or(|path| may_be_a_game(&path))
}

/// Does anything but Vesper and the Windows desktop fill the screen in front: a game, a film, a call?
pub fn is_app_filling_screen() -> bool {
    let pid = native::front_pid();
    pid != 0
        && pid != std::process::id()
        && native::front_fills_screen()
        && !native::process_path(pid).is_some_and(|path| crate::launch::is_shell(&path))
}

/// Foreground fullscreen game (even started outside Vesper): `(hwnd, exe_path, fallback_title)`.
pub fn foreground_game() -> Option<(isize, String, String)> {
    let pid = native::front_pid();
    if pid == 0 || pid == std::process::id() || !native::front_fills_screen() {
        return None;
    }
    let path = native::process_path(pid)?;
    if !may_be_a_game(&path) {
        return None;
    }
    let hwnd = native::front_window();
    if hwnd == 0 {
        return None;
    }
    let title = native::window_title(hwnd)
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| {
            std::path::Path::new(&path)
                .file_stem()
                .map(|s| s.to_string_lossy().trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| tr!("Jeu"))
        });
    Some((hwnd, path, title))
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
    let windows = native::windows_of(&pids);
    for (handle, _) in &windows {
        native::ask_to_close(*handle);
    }
    if stays_in_tray(target) {
        // Time to leave by itself, when its settings say so
        thread::sleep(Duration::from_millis(1500));
        let pids = find_game_pids(target);
        if native::windows_of(&pids).is_empty() {
            pids.into_iter().for_each(native::terminate);
        }
    }
    if wait_for_exit(target) {
        return true;
    }
    let pids = find_game_pids(target);
    if !is_stuck_without_window(target, !windows.is_empty(), !native::windows_of(&pids).is_empty()) {
        return false;
    }
    pids.into_iter().for_each(native::terminate);
    wait_for_exit(target)
}

/// Closing its window only hides it near the clock
fn stays_in_tray(target: &WatchTarget) -> bool {
    matches!(target, WatchTarget::ExactExe(exe)
        if matches!(crate::launch::stem(exe).as_str(), "stremio" | "stremio-shell-ng"))
}

/// Ends the game without letting it save.
pub fn kill(target: &WatchTarget) -> Result<(), String> {
    let pids = find_game_pids(target);
    let exes: Vec<String> = pids.iter().filter_map(|pid| native::process_path(*pid)).collect();
    pids.into_iter().for_each(native::terminate);
    if !find_game_pids(target).is_empty() {
        crate::admin_games::stop(&exes);
    }
    if wait_for_exit(target) {
        Ok(())
    } else {
        Err(tr!("Windows a refusé de fermer ce jeu : fermez-le depuis le jeu lui-même."))
    }
}

/// Minecraft 1.8 in Lunar Client loses its window when Windows asks it to close, and runs on without it.
/// GeForce NOW can do the same, and would not start another game.
fn is_stuck_without_window(target: &WatchTarget, had_window: bool, has_window: bool) -> bool {
    let may_be_stuck = matches!(target, WatchTarget::Folder(dir)
        if [r"\.lunarclient", r"\geforcenow\cef"].iter().any(|end| dir.to_ascii_lowercase().ends_with(end)));
    may_be_stuck && had_window && !has_window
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
    use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, POINT, RECT, WPARAM};
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, TerminateProcess, PROCESS_NAME_FORMAT,
        PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, EnumWindows, GetClassNameW, GetCursorPos, GetForegroundWindow, GetWindow,
        GetWindowLongW, GetWindowPlacement, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId,
        IsIconic, IsWindow, IsWindowVisible, PostMessageW, SetForegroundWindow, SetWindowPos,
        ShowWindowAsync, GW_HWNDPREV, GW_OWNER, GWL_EXSTYLE, GWL_STYLE, HWND_NOTOPMOST,
        HWND_TOPMOST, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
        SW_RESTORE, SetWindowLongW, WINDOWPLACEMENT, WM_CLOSE, WS_CAPTION, WS_EX_LAYERED, WS_EX_NOACTIVATE,
        WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_THICKFRAME,
    };
    use windows::Win32::UI::Shell::{SHQueryUserNotificationState, QUNS_RUNNING_D3D_FULL_SCREEN};

    /// A game that owns the screen: Windows minimises it as soon as something else comes in front.
    pub fn exclusive_fullscreen() -> bool {
        unsafe { SHQueryUserNotificationState() }.is_ok_and(|s| s == QUNS_RUNNING_D3D_FULL_SCREEN)
    }

    /// Is the window in front one of the program that has this window?
    pub fn owns_front(handle: isize) -> bool {
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(HWND(handle as *mut _), Some(&mut pid)) };
        pid != 0 && pid == front_pid()
    }

    /// The window is there, not minimised, and leaves nothing of its screen uncovered.
    pub fn covers_screen(handle: isize) -> bool {
        let hwnd = HWND(handle as *mut _);
        unsafe {
            if !IsWindow(Some(hwnd)).as_bool() || !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
                return false;
            }
        }
        covers(hwnd)
    }

    /// Is it there, not minimised, but smaller than its screen?
    pub fn is_too_small(handle: isize) -> bool {
        let hwnd = HWND(handle as *mut _);
        let shown = unsafe { IsWindowVisible(hwnd).as_bool() && !IsIconic(hwnd).as_bool() };
        shown && !covers(hwnd)
    }

    /// Gives this window the size of its screen, without moving it above or below the others.
    pub fn fill_screen(handle: isize) {
        let hwnd = HWND(handle as *mut _);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        unsafe {
            let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            if !GetMonitorInfoW(monitor, &mut info).as_bool() {
                return;
            }
            let r = info.rcMonitor;
            let (width, height) = (r.right - r.left, r.bottom - r.top);
            let _ = SetWindowPos(hwnd, None, r.left, r.top, width, height, SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }

    /// Place of a window with a title bar that takes at least a quarter of its screen, without filling it.
    /// Smaller ones are messages or launchers.
    pub fn framed_window(handle: isize) -> Option<[i32; 4]> {
        let hwnd = HWND(handle as *mut _);
        if handle == 0 || !is_too_small(handle) {
            return None;
        }
        let mut r = RECT::default();
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        unsafe {
            let framed = GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0;
            let owned = GetWindow(hwnd, GW_OWNER).is_ok_and(|owner| !owner.0.is_null());
            let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            if !framed
                || owned
                || GetWindowRect(hwnd, &mut r).is_err()
                || !GetMonitorInfoW(monitor, &mut info).as_bool()
            {
                return None;
            }
        }
        let area = |r: &RECT| i64::from(r.right - r.left) * i64::from(r.bottom - r.top);
        (area(&r) * 4 >= area(&info.rcMonitor)).then_some([r.left, r.top, r.right, r.bottom])
    }

    /// Takes the title bar and the borders away, from the outside: nothing is touched inside the game.
    pub fn remove_frame(handle: isize) {
        let hwnd = HWND(handle as *mut _);
        unsafe {
            let style = GetWindowLongW(hwnd, GWL_STYLE) as u32 & !(WS_CAPTION.0 | WS_THICKFRAME.0);
            SetWindowLongW(hwnd, GWL_STYLE, style as i32);
            let keep = SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED;
            let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0, keep);
        }
    }

    fn covers(hwnd: HWND) -> bool {
        let mut window = RECT::default();
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        unsafe {
            let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            if GetWindowRect(hwnd, &mut window).is_err() || !GetMonitorInfoW(monitor, &mut info).as_bool() {
                return false;
            }
        }
        let screen = info.rcMonitor;
        window.left <= screen.left
            && window.top <= screen.top
            && window.right >= screen.right
            && window.bottom >= screen.bottom
    }

    fn is_cloaked(hwnd: HWND) -> bool {
        let mut cloaked: u32 = 0;
        unsafe {
            DwmGetWindowAttribute(
                hwnd,
                DWMWA_CLOAKED,
                &mut cloaked as *mut u32 as *mut _,
                std::mem::size_of::<u32>() as u32,
            )
            .is_ok()
                && cloaked != 0
        }
    }

    /// True when another process's visible fullscreen window sits above `handle` in Z-order on the same
    /// monitor (e.g. a game in front of Vesper while Windows kept foreground focus on Vesper).
    pub fn is_covered_by_other_window(handle: isize) -> bool {
        is_covered_by(handle, |ex| {
            let is_tool = (ex & WS_EX_TOOLWINDOW.0) != 0;
            let is_click_through = (ex & WS_EX_TRANSPARENT.0) != 0 && (ex & WS_EX_NOACTIVATE.0) != 0;
            !is_tool && !is_click_through
        })
    }

    /// Nothing of this window can be seen, for sure: the display of another program drawn over the screen, which may
    /// be see-through, does not count, and neither does anything while the user is in Vesper.
    pub fn is_out_of_sight(handle: isize) -> bool {
        let may_be_see_through = WS_EX_TOOLWINDOW.0 | WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0;
        front_pid() != std::process::id() && is_covered_by(handle, |ex| ex & may_be_see_through == 0)
    }

    /// `counts`: does a window with this extended style hide what is behind it?
    fn is_covered_by(handle: isize, counts: impl Fn(u32) -> bool) -> bool {
        if handle == 0 {
            return false;
        }
        let target = HWND(handle as *mut _);
        let my_pid = std::process::id();
        unsafe {
            if !IsWindow(Some(target)).as_bool() {
                return false;
            }
            let target_mon = MonitorFromWindow(target, MONITOR_DEFAULTTONEAREST);
            let mut cur = GetWindow(target, GW_HWNDPREV);
            while let Ok(above) = cur {
                if above.0.is_null() {
                    break;
                }
                let mut pid = 0u32;
                GetWindowThreadProcessId(above, Some(&mut pid));
                if pid != 0
                    && pid != my_pid
                    && IsWindowVisible(above).as_bool()
                    && !IsIconic(above).as_bool()
                    && counts(GetWindowLongW(above, GWL_EXSTYLE) as u32)
                    && !is_cloaked(above)
                    && MonitorFromWindow(above, MONITOR_DEFAULTTONEAREST) == target_mon
                    && covers(above)
                {
                    return true;
                }
                cur = GetWindow(above, GW_HWNDPREV);
            }
        }
        false
    }

    /// Neither closed near the clock nor minimised.
    pub fn is_shown(handle: isize) -> bool {
        let hwnd = HWND(handle as *mut _);
        unsafe { IsWindowVisible(hwnd).as_bool() && !IsIconic(hwnd).as_bool() }
    }

    /// Keeps this window above all the others, without giving it the focus.
    pub fn cover_everything(handle: isize) {
        move_to(handle, HWND_TOPMOST);
    }

    pub fn stop_covering(handle: isize) {
        move_to(handle, HWND_NOTOPMOST);
    }

    /// Stops covering, right behind this window: it may have the focus without being above Vesper.
    pub fn put_behind(handle: isize, front: isize) {
        let front = HWND(front as *mut _);
        let on_top = unsafe { GetWindowLongW(front, GWL_EXSTYLE) } as u32 & WS_EX_TOPMOST.0 != 0;
        move_to(handle, HWND_NOTOPMOST);
        if !on_top {
            move_to(handle, front);
        }
    }

    fn move_to(handle: isize, place: HWND) {
        unsafe {
            let _ = SetWindowPos(
                HWND(handle as *mut _),
                Some(place),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }

    pub fn front_window() -> isize {
        unsafe { GetForegroundWindow() }.0 as isize
    }

    pub fn window_title(handle: isize) -> Option<String> {
        if handle == 0 {
            return None;
        }
        let mut buf = [0u16; 256];
        let len = unsafe { GetWindowTextW(HWND(handle as *mut _), &mut buf) };
        if len <= 0 {
            return None;
        }
        let text = String::from_utf16_lossy(&buf[..len as usize]).trim().to_string();
        (!text.is_empty()).then_some(text)
    }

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
            covers(hwnd)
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

    /// Origin (x, y) of the monitor the user is currently looking at: the foreground app's monitor,
    /// or the cursor's monitor when the desktop shell itself has focus.
    pub fn active_monitor_origin(prev_fg: isize) -> (i32, i32) {
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let use_window = if prev_fg != 0 {
            let hwnd = HWND(prev_fg as *mut _);
            let mut buf = [0u16; 64];
            let len = unsafe { GetClassNameW(hwnd, &mut buf) } as usize;
            let class = String::from_utf16_lossy(&buf[..len]);
            !matches!(
                class.as_str(),
                "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
            )
        } else {
            false
        };
        unsafe {
            let monitor = if use_window {
                MonitorFromWindow(HWND(prev_fg as *mut _), MONITOR_DEFAULTTONEAREST)
            } else {
                let mut pt = POINT::default();
                let _ = GetCursorPos(&mut pt);
                MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST)
            };
            if GetMonitorInfoW(monitor, &mut info).as_bool() {
                return (info.rcMonitor.left, info.rcMonitor.top);
            }
        }
        (0, 0)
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
    pub fn front_window() -> isize {
        0
    }
    pub fn window_title(_handle: isize) -> Option<String> {
        None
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
    pub fn exclusive_fullscreen() -> bool {
        false
    }
    pub fn owns_front(_handle: isize) -> bool {
        false
    }
    pub fn covers_screen(_handle: isize) -> bool {
        false
    }
    pub fn is_too_small(_handle: isize) -> bool {
        false
    }
    pub fn fill_screen(_handle: isize) {}
    pub fn framed_window(_handle: isize) -> Option<[i32; 4]> {
        None
    }
    pub fn remove_frame(_handle: isize) {}
    pub fn is_out_of_sight(_handle: isize) -> bool {
        false
    }
    pub fn is_shown(_handle: isize) -> bool {
        false
    }
    pub fn is_covered_by_other_window(_handle: isize) -> bool {
        false
    }
    pub fn cover_everything(_handle: isize) {}
    pub fn stop_covering(_handle: isize) {}
    pub fn put_behind(_handle: isize, _front: isize) {}
    pub fn put_in_front(_handle: isize) -> bool {
        false
    }
    pub fn active_monitor_origin(_prev_fg: isize) -> (i32, i32) {
        (0, 0)
    }
    pub fn ask_to_close(_handle: isize) {}
    pub fn terminate(_pid: u32) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_stremio_is_known_to_hide_instead_of_closing() {
        let exe = |path: &str| WatchTarget::ExactExe(path.to_string());
        assert!(stays_in_tray(&exe(r"C:\Programs\Stremio\stremio-shell-ng.exe")));
        assert!(!stays_in_tray(&exe(r"C:\Plex\Plex.exe")));
        assert!(!stays_in_tray(&WatchTarget::Folder(r"C:\Games\Stremio".to_string())));
    }

    #[test]
    fn only_lunar_client_and_geforce_now_are_ended_once_their_window_has_gone() {
        let gfn = WatchTarget::Folder(r"C:\Users\Alice\AppData\Local\NVIDIA Corporation\GeForceNOW\CEF".to_string());
        assert!(is_stuck_without_window(&gfn, true, false));
        assert!(!is_stuck_without_window(&gfn, true, true));
        let lunar = WatchTarget::Folder(r"C:\Users\Alice\.lunarclient".to_string());
        assert!(is_stuck_without_window(&lunar, true, false));
        // It may be saving, or asking something
        assert!(!is_stuck_without_window(&lunar, true, true));
        // Still starting: nothing tells that it is stuck
        assert!(!is_stuck_without_window(&lunar, false, false));
        let other = WatchTarget::Folder(r"C:\Games\Hades".to_string());
        assert!(!is_stuck_without_window(&other, true, false));
    }

    #[test]
    fn videos_and_browsers_in_fullscreen_are_not_games() {
        for app in ["vlc", "Discord", "chrome", "explorer", "Microsoft.Media.Player"] {
            assert!(!may_be_a_game(&format!(r"C:\Apps\{app}.exe")), "{app}");
        }
        assert!(may_be_a_game(r"D:\Games\Hades\Hades2.exe"));
    }

    /// Opens two small windows for a moment: `cargo test -- --ignored windows_change_places`
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn windows_change_places() {
        use windows::core::w;
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, GetWindow, GW_HWNDNEXT, WINDOW_EX_STYLE, WS_POPUP, WS_VISIBLE,
        };
        let open = || unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0), w!("STATIC"), w!("Vesper test"), WS_POPUP | WS_VISIBLE,
                40, 40, 60, 60, None, None, None, None,
            )
            .unwrap()
        };
        let is_above = |a: windows::Win32::Foundation::HWND, b| {
            let mut next = unsafe { GetWindow(a, GW_HWNDNEXT) };
            while let Ok(w) = next {
                if w == b {
                    return true;
                }
                next = unsafe { GetWindow(w, GW_HWNDNEXT) };
            }
            false
        };
        let (vesper, game) = (open(), open());
        let (v, g) = (vesper.0 as isize, game.0 as isize);
        assert!(is_above(game, vesper));
        cover_everything(v);
        assert!(is_above(vesper, game), "the launch screen hides the others");
        put_behind(v, g);
        assert!(is_above(game, vesper), "the game is uncovered");
        cover_everything(g);
        cover_everything(v);
        put_behind(v, g);
        assert!(is_above(game, vesper), "even when it stays on top of everything");
        stop_covering(g);
        cover_everything(v);
        stop_covering(v);
        assert!(is_above(vesper, game), "a message to read stays visible");
        assert!(!covers_screen(g));
        unsafe {
            let _ = DestroyWindow(vesper);
            let _ = DestroyWindow(game);
        }
        assert!(!covers_screen(g));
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
