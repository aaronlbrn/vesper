//! The programs running on this PC, looked at once for everyone.
//!
//! The launch, the play time, the return to the home screen and the clips each follow a game. They all read
//! the same list, refreshed when it is too old, instead of each asking Windows about every program.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Process {
    pub(crate) pid: u32,
    pub(crate) parent: u32,
    pub(crate) path: String,
}

/// Good enough for whoever looks every few seconds.
pub(crate) const SHARED: Duration = Duration::from_millis(1500);

struct Observer {
    last: Mutex<Option<(Instant, Arc<Vec<Process>>)>>,
}

static OBSERVER: Observer = Observer { last: Mutex::new(None) };

impl Observer {
    /// The lock is kept while Windows answers: two watchers at once wait for one look, not two.
    fn list(&self, max_age: Duration, now: Instant, look: impl FnOnce() -> Vec<Process>) -> Arc<Vec<Process>> {
        let mut last = self.last.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, list)) = last.as_ref() {
            if now.saturating_duration_since(*at) < max_age {
                return Arc::clone(list);
            }
        }
        let list = Arc::new(look());
        *last = Some((now, Arc::clone(&list)));
        list
    }
}

/// Programs running now, Vesper excepted.
pub(crate) fn now() -> Arc<Vec<Process>> {
    recent(Duration::ZERO)
}

/// Programs running at most `max_age` ago, Vesper excepted.
pub(crate) fn recent(max_age: Duration) -> Arc<Vec<Process>> {
    OBSERVER.list(max_age, Instant::now(), look)
}

#[cfg(windows)]
fn look() -> Vec<Process> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };

    let mut found = Vec::new();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return found;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Process32FirstW(snap, &mut entry).is_ok();
        while more {
            let pid = entry.th32ProcessID;
            if pid > 4 && pid != std::process::id() {
                if let Some(path) = crate::running_game::process_path(pid) {
                    found.push(Process { pid, parent: entry.th32ParentProcessID, path });
                }
            }
            more = Process32NextW(snap, &mut entry).is_ok();
        }
        let _ = CloseHandle(snap);
    }
    found
}

#[cfg(not(windows))]
fn look() -> Vec<Process> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn watchers_share_one_look_until_it_is_too_old() {
        let observer = Observer { last: Mutex::new(None) };
        let start = Instant::now();
        let mut looks = 0;
        let mut ask = |max_age, after| {
            observer.list(max_age, start + Duration::from_millis(after), || {
                looks += 1;
                vec![Process { pid: looks, parent: 0, path: String::new() }]
            })[0]
                .pid
        };
        assert_eq!(ask(SHARED, 0), 1);
        assert_eq!(ask(SHARED, 900), 1, "the second watcher asks Windows nothing");
        assert_eq!(ask(Duration::ZERO, 950), 2, "closing a game needs the truth of the moment");
        assert_eq!(ask(SHARED, 1000), 2, "which then serves the others");
        assert_eq!(ask(SHARED, 2600), 3);
    }

    #[cfg(windows)]
    #[test]
    fn this_pc_has_programs_and_vesper_is_not_among_them() {
        let all = now();
        assert!(!all.is_empty());
        assert!(all.iter().all(|p| p.pid != std::process::id() && !p.path.is_empty()));
    }
}
