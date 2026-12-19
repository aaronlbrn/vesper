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
    use windows::core::BOOL;
    use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, WPARAM};
    use windows::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindow, GetWindowPlacement, GetWindowThreadProcessId, IsWindowVisible,
        PostMessageW, GW_OWNER, WINDOWPLACEMENT, WM_CLOSE,
    };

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
    pub fn ask_to_close(_handle: isize) {}
    pub fn terminate(_pid: u32) {}
}

#[cfg(test)]
mod tests {
    use super::*;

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
