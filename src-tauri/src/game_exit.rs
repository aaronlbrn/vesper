//! How the file Vesper started has ended. A game Windows cannot even start never shows up among the running
//! programs: only its exit code tells that it has failed, and why.

use crate::admin_games::TaskRun;
use std::process::{Child, Command};

/// What was started, to know how it ends.
#[derive(Debug)]
pub enum GameExit {
    Started(Child),
    #[cfg(windows)]
    Elevated(std::os::windows::io::OwnedHandle),
    Task(TaskRun),
}

impl GameExit {
    /// The error that stopped it. `None` while it runs, and when it left by itself: many games hand over
    /// to a launcher, or start themselves again.
    pub fn crash(&mut self) -> Option<u32> {
        let code = match self {
            GameExit::Started(child) => child.try_wait().ok()??.code()?.cast_unsigned(),
            #[cfg(windows)]
            GameExit::Elevated(process) => exit_code(process)?,
            GameExit::Task(run) => run.exit_code()?,
        };
        is_crash(code).then_some(code)
    }
}

/// Errors of Windows itself (`0xC…`). A game may leave with any other number, -1 included.
fn is_crash(code: u32) -> bool {
    code >> 28 == 0xC
}

/// A file the game needs is missing, or is not the right one.
fn lacks_a_file(code: u32) -> bool {
    // DLL not found, ordinal not found, entry point not found, wrong kind of image
    matches!(code, 0xC000_0135 | 0xC000_0138 | 0xC000_0139 | 0xC000_007B)
}

pub fn reason(title: &str, crash: u32) -> String {
    let code = format!("0x{crash:08X}");
    if lacks_a_file(crash) {
        tr!("Il manque un fichier à {title}, ou il n’a pas la bonne version. Réinstallez le jeu ou Microsoft Visual C++ (erreur {code}).", title, code)
    } else {
        tr!("{title} s’est arrêté pendant son démarrage (erreur {code}).", title, code)
    }
}

#[cfg(windows)]
fn exit_code(process: &std::os::windows::io::OwnedHandle) -> Option<u32> {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::{HANDLE, STILL_ACTIVE};
    use windows::Win32::System::Threading::GetExitCodeProcess;

    let mut code = 0;
    unsafe { GetExitCodeProcess(HANDLE(process.as_raw_handle()), &mut code) }.ok()?;
    (code != STILL_ACTIVE.0.cast_unsigned()).then_some(code)
}

/// Starts a game without the error window of Windows: behind the launch screen, out of reach of a controller,
/// it would keep the game half alive. Vesper tells the reason itself.
pub fn spawn(command: &mut Command) -> std::io::Result<Child> {
    #[cfg(windows)]
    let _quiet = QuietErrors::start();
    command.spawn()
}

/// A program receives this choice from the one that starts it.
#[cfg(windows)]
struct QuietErrors(windows::Win32::System::Diagnostics::Debug::THREAD_ERROR_MODE);

#[cfg(windows)]
impl QuietErrors {
    fn start() -> Self {
        use windows::Win32::System::Diagnostics::Debug::{GetErrorMode, SetErrorMode, SEM_FAILCRITICALERRORS};
        unsafe {
            let before = windows::Win32::System::Diagnostics::Debug::THREAD_ERROR_MODE(GetErrorMode());
            SetErrorMode(before | SEM_FAILCRITICALERRORS);
            QuietErrors(before)
        }
    }
}

#[cfg(windows)]
impl Drop for QuietErrors {
    fn drop(&mut self) {
        unsafe { windows::Win32::System::Diagnostics::Debug::SetErrorMode(self.0) };
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

    /// A small program of Windows that asks for a file that does not exist.
    #[cfg(windows)]
    pub(crate) fn game_without_its_file(dir: &Path) -> PathBuf {
        let mut bytes = std::fs::read(r"C:\Windows\System32\where.exe").unwrap();
        let name = b"msvcrt.dll";
        let at = bytes.windows(name.len()).position(|w| w == name).unwrap();
        bytes[at..at + name.len()].copy_from_slice(b"absent.dll");
        std::fs::create_dir_all(dir).unwrap();
        let exe = dir.join("faux jeu.exe");
        std::fs::write(&exe, bytes).unwrap();
        exe
    }

    #[cfg(windows)]
    fn crash_within(exit: &mut GameExit, time: Duration) -> Option<u32> {
        let start = Instant::now();
        while start.elapsed() < time {
            if let Some(code) = exit.crash() {
                return Some(code);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        None
    }

    #[cfg(windows)]
    #[test]
    fn a_game_without_its_file_is_known_at_once() {
        let dir = std::env::temp_dir().join(format!("vesper-exit-{}", std::process::id()));
        let exe = game_without_its_file(&dir);
        let child = spawn(&mut Command::new(&exe)).unwrap();
        let mut exit = GameExit::Started(child);
        let crash = crash_within(&mut exit, Duration::from_secs(5));
        if let GameExit::Started(child) = &mut exit {
            let _ = child.kill();
            let _ = child.wait();
        }
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(crash, Some(0xC000_0135));
    }

    #[cfg(windows)]
    #[test]
    fn a_game_that_leaves_by_itself_has_not_crashed() {
        for code in ["0", "1", "-1"] {
            let mut child = Command::new("cmd").args(["/C", "exit", code]).spawn().unwrap();
            child.wait().unwrap();
            assert_eq!(GameExit::Started(child).crash(), None, "{code}");
        }
    }

    #[test]
    fn only_the_errors_of_windows_are_crashes() {
        assert!([0xC000_0005, 0xC000_0135, 0xC000_0409].into_iter().all(is_crash));
        assert!(![0, 1, 259, 0x0004_1301, 0x8000_0003, u32::MAX].into_iter().any(is_crash));
    }

    #[test]
    fn the_reason_tells_what_to_do_about_a_missing_file() {
        assert!(reason("Jeu", 0xC000_0135).contains("Visual C++"));
        let other = reason("Jeu", 0xC000_0005);
        assert!(!other.contains("Visual C++"));
        assert!(other.contains("Jeu") && other.contains("0xC0000005"));
    }
}
