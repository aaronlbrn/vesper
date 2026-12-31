//! Games that need administrator rights, started without Windows asking each time.
//!
//! Windows shows its question on a screen no ordinary application can reach, and a PlayStation controller
//! does nothing there. So it is asked once: a scheduled task is created for the game, with these rights,
//! and Vesper only has to run it. The task starts this file with these arguments and nothing else, and only
//! an administrator can change it.

use crate::stores::ExecutableLaunch;
use serde::Serialize;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct AdminAccess {
    /// Windows will ask before it starts
    pub needed: bool,
    pub allowed: bool,
    /// False without an administrator account, or when Windows never asks
    pub possible: bool,
    /// « Play » is pressed in a launcher with these rights: Windows lets the controller do nothing there
    pub mouse_only: bool,
}

const FOLDER: &str = r"\Vesper";

/// Stable from one version to the next, unlike the hasher of the standard library (FNV-1a).
pub(crate) fn hash(text: &str) -> u64 {
    text.bytes()
        .fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3))
}

fn task_path(user: &str, game_id: &str) -> String {
    format!(r"{FOLDER}\Jeu {:016x}", hash(&format!("{user}\n{game_id}")))
}

fn is_ours(task: &str) -> bool {
    task.strip_prefix("Jeu ").is_some_and(|id| id.len() == 16 && id.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// For `cmd.exe`, so that Windows asks only once for all the games. `None`: nothing to remove.
fn removal_command(schtasks: &str, tasks: &[String]) -> Option<String> {
    let orders: Vec<String> = tasks
        .iter()
        .filter(|task| is_ours(task))
        .map(|task| format!(r#"{schtasks} /Delete /F /TN "{FOLDER}\{task}""#))
        .collect();
    (!orders.is_empty()).then(|| format!(r#"/c "{}""#, orders.join(" & ")))
}

pub(crate) fn xml_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

/// The Task Scheduler replaces %NAME% and $(Arg0): the game would not start as written.
pub(crate) fn is_literal(text: &str) -> bool {
    !text.contains('%') && !text.contains("$(")
}

/// Without these settings, a task stops on battery, ends after three days and runs at a low priority.
fn task_xml(user: &str, title: &str, launch: &ExecutableLaunch, run_level: &str) -> String {
    let arguments = launch.command_line();
    let arguments = if arguments.is_empty() {
        String::new()
    } else {
        format!("<Arguments>{}</Arguments>", xml_text(&arguments))
    };
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Author>Vesper</Author><Description>{title}</Description></RegistrationInfo>
  <Triggers />
  <Principals><Principal id="Author"><UserId>{user}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>{run_level}</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>Parallel</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowHardTerminate>true</AllowHardTerminate>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <Enabled>true</Enabled>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>5</Priority>
  </Settings>
  <Actions Context="Author"><Exec><Command>{command}</Command>{arguments}<WorkingDirectory>{dir}</WorkingDirectory></Exec></Actions>
</Task>
"#,
        title = xml_text(&tr!("{title} : lancé par Vesper avec les droits administrateur", title)),
        user = xml_text(user),
        command = xml_text(&launch.exe),
        dir = xml_text(&launch.dir),
    )
}

/// Does this manifest ask for administrator rights? Comments do not count: the usual template lists every choice.
fn manifest_asks(manifest: &[u8]) -> bool {
    let text: String = manifest.iter().filter(|b| **b != 0).map(|b| b.to_ascii_lowercase() as char).collect();
    let mut rest = text.as_str();
    let mut kept = String::new();
    while let Some(start) = rest.find("<!--") {
        kept.push_str(&rest[..start]);
        rest = rest[start..].find("-->").map_or("", |end| &rest[start + end + 3..]);
    }
    kept.push_str(rest);
    kept.contains("requireadministrator") || kept.contains("highestavailable")
}

#[cfg(windows)]
pub use native::{access, access_of_launcher, allow, elevated, forget, forget_all, run, stop, system_tool, TaskRun};
#[cfg(windows)]
pub(crate) use native::{find_task, service, user, Com};

#[cfg(windows)]
mod native {
    use super::*;
    use std::io::{Read, Write};
    use std::os::windows::fs::OpenOptionsExt;
    use std::path::Path;
    use windows::core::{Interface, BSTR, PCWSTR};
    use windows::Win32::Foundation::{CloseHandle, FreeLibrary, ERROR_CANCELLED, HANDLE};
    use windows::Win32::Security::{
        GetTokenInformation, TokenElevationType, TokenElevationTypeLimited, TOKEN_ELEVATION_TYPE, TOKEN_QUERY,
    };
    use windows::Win32::Storage::FileSystem::FILE_SHARE_READ;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
    };
    use windows::Win32::System::LibraryLoader::{
        FindResourceW, LoadLibraryExW, LoadResource, LockResource, SizeofResource, LOAD_LIBRARY_AS_DATAFILE,
    };
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
    use windows::Win32::System::TaskScheduler::{
        IExecAction, IRegisteredTask, ITaskService, TaskScheduler, TASK_RUNLEVEL_HIGHEST, TASK_RUNLEVEL_LUA,
        TASK_STATE_RUNNING,
    };
    use windows::Win32::System::Threading::{
        GetCurrentProcess, GetExitCodeProcess, OpenProcessToken, WaitForSingleObject, INFINITE,
    };
    use windows::Win32::System::Variant::VARIANT;
    use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
    use windows::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, GetForegroundWindow, ASFW_ANY, SW_HIDE};

    pub(crate) struct Com(bool);

    impl Com {
        pub(crate) fn start() -> Self {
            // Refused when this thread already uses the other model, which suits the Task Scheduler as well
            Com(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
        }
    }

    impl Drop for Com {
        fn drop(&mut self) {
            if self.0 {
                unsafe { CoUninitialize() };
            }
        }
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub(crate) fn user() -> String {
        let name = |key: &str| std::env::var(key).unwrap_or_default();
        format!(r"{}\{}", name("USERDOMAIN"), name("USERNAME"))
    }

    pub(crate) fn service() -> windows::core::Result<ITaskService> {
        unsafe {
            let service: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
            let none = VARIANT::default();
            service.Connect(&none, &none, &none, &none)?;
            Ok(service)
        }
    }

    pub(crate) fn find_task(path: &str) -> windows::core::Result<IRegisteredTask> {
        unsafe { service()?.GetFolder(&BSTR::from(r"\"))?.GetTask(&BSTR::from(path.trim_start_matches('\\'))) }
    }

    /// The task as Windows knows it: this file, these arguments, this folder, and these rights.
    fn starts(task: &IRegisteredTask, launch: &ExecutableLaunch, highest: bool) -> windows::core::Result<bool> {
        unsafe {
            let definition = task.Definition()?;
            let mut level = TASK_RUNLEVEL_LUA;
            definition.Principal()?.RunLevel(&mut level)?;
            let actions = definition.Actions()?;
            let mut count = 0;
            actions.Count(&mut count)?;
            let action: IExecAction = actions.get_Item(1)?.cast()?;
            let (mut path, mut arguments, mut dir) = (BSTR::new(), BSTR::new(), BSTR::new());
            action.Path(&mut path)?;
            action.Arguments(&mut arguments)?;
            action.WorkingDirectory(&mut dir)?;
            Ok(count == 1
                && task.Enabled()?.as_bool()
                && (level == TASK_RUNLEVEL_HIGHEST) == highest
                && path == launch.exe
                && arguments == launch.command_line()
                && dir == launch.dir)
        }
    }

    fn is_allowed(game_id: &str, launch: &ExecutableLaunch) -> bool {
        find_task(&task_path(&user(), game_id))
            .and_then(|task| starts(&task, launch, true))
            .unwrap_or(false)
    }

    pub fn access(game_id: &str, launch: &ExecutableLaunch) -> AdminAccess {
        let _com = Com::start();
        AdminAccess {
            needed: needs_admin(&launch.exe),
            allowed: is_allowed(game_id, launch),
            possible: windows_asks(),
            mouse_only: false,
        }
    }

    /// For a game started from its launcher. Never allowed once for all: a launcher that has these rights without
    /// needing them would only shut the controller out.
    pub fn access_of_launcher(launch: &ExecutableLaunch) -> AdminAccess {
        let needed = needs_admin(&launch.exe);
        // With the same rights as the launcher, Vesper may click there
        let equal = unsafe { windows::Win32::UI::Shell::IsUserAnAdmin() }.as_bool();
        AdminAccess { needed, mouse_only: needed && !equal, ..Default::default() }
    }

    /// An administrator whose programs start with ordinary rights: the usual account of a home PC.
    fn windows_asks() -> bool {
        unsafe {
            let mut token = HANDLE::default();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
                return false;
            }
            let mut kind = TOKEN_ELEVATION_TYPE::default();
            let mut size = 0;
            let read = GetTokenInformation(
                token,
                TokenElevationType,
                Some((&raw mut kind).cast()),
                size_of::<TOKEN_ELEVATION_TYPE>() as u32,
                &mut size,
            );
            let _ = CloseHandle(token);
            read.is_ok() && kind == TokenElevationTypeLimited
        }
    }

    /// Asked by the game itself, or by its « Run as administrator » box in Windows.
    fn needs_admin(exe: &str) -> bool {
        const LAYERS: &str = r"Software\Microsoft\Windows NT\CurrentVersion\AppCompatFlags\Layers";
        [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE].iter().any(|root| {
            crate::stores::win_reg::read_string(*root, LAYERS, exe)
                .is_some_and(|flags| flags.to_ascii_uppercase().contains("RUNASADMIN"))
        }) || manifest(exe).is_some_and(|m| manifest_asks(&m))
    }

    fn manifest(exe: &str) -> Option<Vec<u8>> {
        const RT_MANIFEST: PCWSTR = PCWSTR(24 as *const u16);
        const FIRST: PCWSTR = PCWSTR(std::ptr::without_provenance(1));
        let path = wide(exe);
        unsafe {
            let module = LoadLibraryExW(PCWSTR(path.as_ptr()), None, LOAD_LIBRARY_AS_DATAFILE).ok()?;
            let found = FindResourceW(Some(module), FIRST, RT_MANIFEST);
            let bytes = (!found.is_invalid())
                .then(|| {
                    let size = SizeofResource(Some(module), found) as usize;
                    let data = LockResource(LoadResource(Some(module), found).ok()?).cast::<u8>();
                    (!data.is_null() && size > 0).then(|| std::slice::from_raw_parts(data, size).to_vec())
                })
                .flatten();
            let _ = FreeLibrary(module);
            bytes
        }
    }

    /// Starts the game if it was allowed exactly as it is launched now. `None`: start it the usual way.
    pub fn run(game_id: &str, launch: &ExecutableLaunch) -> Option<Result<TaskRun, String>> {
        let _com = Com::start();
        let path = task_path(&user(), game_id);
        let task = find_task(&path).ok()?;
        if !starts(&task, launch, true).unwrap_or(false) {
            return None;
        }
        let before = last_run(&task);
        Some(run_task(&task).map(|()| TaskRun::new(path, before)))
    }

    /// A game started by its task.
    #[derive(Debug)]
    pub struct TaskRun {
        path: String,
        /// When it had run before: Windows keeps that result until this run is over
        before: f64,
        last_seen: Option<u32>,
    }

    impl TaskRun {
        fn new(path: String, before: f64) -> Self {
            Self { path, before, last_seen: None }
        }

        /// `None` until the game has stopped. Windows may say 0 for an instant before the real code: what it says
        /// counts once it has said it twice in a row.
        pub fn exit_code(&mut self) -> Option<u32> {
            let seen = self.result();
            let before = std::mem::replace(&mut self.last_seen, seen);
            seen.filter(|_| seen == before)
        }

        fn result(&self) -> Option<u32> {
            let _com = Com::start();
            let task = find_task(&self.path).ok()?;
            unsafe {
                let over = last_run(&task) != self.before && task.State().ok()? != TASK_STATE_RUNNING;
                over.then(|| task.LastTaskResult().ok().map(i32::cast_unsigned))?
            }
        }
    }

    fn last_run(task: &IRegisteredTask) -> f64 {
        unsafe { task.LastRunTime() }.unwrap_or_default()
    }

    fn run_task(task: &IRegisteredTask) -> Result<(), String> {
        unsafe {
            // Windows starts the game, not Vesper: without this it could open behind
            let _ = AllowSetForegroundWindow(ASFW_ANY);
            task.Run(&VARIANT::default())
                .map(|_| ())
                .map_err(|e| tr!("Impossible de lancer le jeu avec les droits administrateur : {e}", e = e.message()))
        }
    }

    /// Ends the games started here with one of these files: Vesper has no right to close them by itself.
    pub fn stop(exes: &[String]) {
        let _com = Com::start();
        let ended = || -> windows::core::Result<()> {
            unsafe {
                let tasks = service()?.GetFolder(&BSTR::from(FOLDER))?.GetTasks(0)?;
                for i in 1..=tasks.Count()? {
                    let task = tasks.get_Item(&VARIANT::from(i))?;
                    let action: IExecAction = task.Definition()?.Actions()?.get_Item(1)?.cast()?;
                    let mut path = BSTR::new();
                    action.Path(&mut path)?;
                    if exes.iter().any(|exe| exe.eq_ignore_ascii_case(&path.to_string())) {
                        task.Stop(0)?;
                    }
                }
                Ok(())
            }
        };
        if let Err(e) = ended() {
            crate::logs::info(format!("Aucune tâche de jeu arrêtée : {}", e.message()));
        }
    }

    /// Windows asks its question here, for the last time.
    pub fn allow(game_id: &str, title: &str, launch: &ExecutableLaunch) -> Result<(), String> {
        if !windows_asks() {
            return Err(tr!("Il faut un compte Windows administrateur."));
        }
        if ![&launch.exe, &launch.dir, &launch.command_line()].iter().all(|text| is_literal(text)) {
            return Err(tr!("Le chemin ou les options de ce jeu contiennent un signe que Windows remplacerait (% ou $)."));
        }
        let path = task_path(&user(), game_id);
        let xml = task_xml(&user(), title, launch, "HighestAvailable");
        register(&xml, |file| elevated_schtasks(&format!(r#"/Create /F /TN "{path}" /XML "{}""#, file.display())))?;
        let _com = Com::start();
        if is_allowed(game_id, launch) {
            Ok(())
        } else {
            Err(tr!("Windows n’a pas gardé cette autorisation."))
        }
    }

    /// The file cannot change between its writing and its reading by Windows with full rights.
    pub(super) fn register(xml: &str, run: impl FnOnce(&Path) -> Result<(), String>) -> Result<(), String> {
        let failed = |e: std::io::Error| tr!("Impossible de préparer l’autorisation : {e}", e);
        let file = std::env::temp_dir().join(format!("vesper-tache-{}.xml", std::process::id()));
        let bytes: Vec<u8> = std::iter::once(0xfeff).chain(xml.encode_utf16()).flat_map(u16::to_le_bytes).collect();
        let result = (|| {
            std::fs::File::create(&file).and_then(|mut f| f.write_all(&bytes)).map_err(failed)?;
            let mut held = std::fs::OpenOptions::new()
                .read(true)
                .share_mode(FILE_SHARE_READ.0)
                .open(&file)
                .map_err(failed)?;
            let mut written = Vec::new();
            held.read_to_end(&mut written).map_err(failed)?;
            if written != bytes {
                return Err(crate::lang::technical("Impossible de préparer l’autorisation : le fichier a changé."));
            }
            run(&file)
        })();
        let _ = std::fs::remove_file(&file);
        result
    }

    pub fn forget(game_id: &str) -> Result<(), String> {
        let path = task_path(&user(), game_id);
        let _com = Com::start();
        if find_task(&path).is_err() {
            return Ok(());
        }
        elevated_schtasks(&format!(r#"/Delete /F /TN "{path}""#))
    }

    /// Vesper leaves this PC: no game keeps these rights. Windows asks once, only if there are any.
    pub fn forget_all() -> Result<(), String> {
        let _com = Com::start();
        let names = || -> windows::core::Result<Vec<String>> {
            unsafe {
                let tasks = service()?.GetFolder(&BSTR::from(FOLDER))?.GetTasks(0)?;
                (1..=tasks.Count()?).map(|i| Ok(tasks.get_Item(&VARIANT::from(i))?.Name()?.to_string())).collect()
            }
        };
        // No folder: no game was ever allowed
        match removal_command(&system_tool("schtasks.exe"), &names().unwrap_or_default()) {
            Some(command) => saved(elevated("cmd.exe", &command)?),
            None => Ok(()),
        }
    }

    fn elevated_schtasks(arguments: &str) -> Result<(), String> {
        saved(elevated("schtasks.exe", arguments)?)
    }

    fn saved(code: u32) -> Result<(), String> {
        if code == 0 {
            Ok(())
        } else {
            Err(tr!("Windows a refusé d’enregistrer cette autorisation (code {code}).", code))
        }
    }

    /// Windows' own tool, asked for by its full path so that no other program can take its place.
    pub fn system_tool(name: &str) -> String {
        let mut dir = [0u16; 260];
        let length = unsafe { GetSystemDirectoryW(Some(&mut dir)) } as usize;
        format!(r"{}\{name}", String::from_utf16_lossy(&dir[..length]))
    }

    /// Windows asks first. Gives the exit code of the tool.
    pub fn elevated(tool: &str, arguments: &str) -> Result<u32, String> {
        let tool = wide(&system_tool(tool));
        let (verb, parameters) = (wide("runas"), wide(arguments));
        let mut info = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS,
            // Behind no window, the question would wait in the taskbar
            hwnd: unsafe { GetForegroundWindow() },
            lpVerb: PCWSTR(verb.as_ptr()),
            lpFile: PCWSTR(tool.as_ptr()),
            lpParameters: PCWSTR(parameters.as_ptr()),
            nShow: SW_HIDE.0,
            ..Default::default()
        };
        unsafe {
            ShellExecuteExW(&mut info).map_err(|e| {
                if e.code() == ERROR_CANCELLED.to_hresult() {
                    tr!("Autorisation refusée : rien n’a changé.")
                } else {
                    tr!("Windows n’a pas pu demander l’autorisation : {e}", e = e.message())
                }
            })?;
            let mut code = 1;
            WaitForSingleObject(info.hProcess, INFINITE);
            let _ = GetExitCodeProcess(info.hProcess, &mut code);
            let _ = CloseHandle(info.hProcess);
            Ok(code)
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// The real Task Scheduler, with ordinary rights so that Windows asks nothing. The task is removed.
        #[test]
        #[ignore = "crée une tâche Windows le temps du test"]
        fn a_real_task_starts_the_file_in_its_folder_and_can_be_stopped() {
            let dir = std::env::temp_dir().join("vesper tâche é & test");
            std::fs::create_dir_all(&dir).unwrap();
            let out = dir.join("fait.txt");
            let _ = std::fs::remove_file(&out);
            let exe = dir.join("jeu test.exe");
            std::fs::copy(r"C:\Windows\System32\cmd.exe", &exe).unwrap();
            let launch = ExecutableLaunch {
                exe: exe.display().to_string(),
                args: ["/c", "cd>fait.txt&", "ping", "-n", "8", "127.0.0.1"].map(String::from).to_vec(),
                dir: dir.display().to_string(),
            };
            let _com = Com::start();
            let name = r"\Vesper essai automatique";
            let schtasks = |args: &[&str]| {
                std::process::Command::new(r"C:\Windows\System32\schtasks.exe").args(args).output().unwrap()
            };
            register(&task_xml(&user(), "Essai", &launch, "LeastPrivilege"), |file| {
                let done = schtasks(&["/Create", "/F", "/TN", name, "/XML", &file.display().to_string()]);
                assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
                Ok(())
            })
            .unwrap();
            let check = || {
                let task = find_task(name).unwrap();
                assert!(starts(&task, &launch, false).unwrap());
                assert!(!starts(&task, &launch, true).unwrap(), "sans les droits, ce n’est pas une autorisation");
                let other = ExecutableLaunch { args: vec!["/k".into()], ..launch.clone() };
                assert!(!starts(&task, &other, false).unwrap());
                run_task(&task).unwrap();
                std::thread::sleep(std::time::Duration::from_secs(3));
                let running = unsafe { task.GetInstances(0).unwrap().Count().unwrap() };
                unsafe { task.Stop(0).unwrap() };
                std::thread::sleep(std::time::Duration::from_secs(2));
                (running, unsafe { task.GetInstances(0).unwrap().Count().unwrap() })
            };
            let counts = std::panic::catch_unwind(std::panic::AssertUnwindSafe(check));
            schtasks(&["/Delete", "/F", "/TN", name]);
            let wrote = std::fs::read(&out);
            std::thread::sleep(std::time::Duration::from_millis(500));
            let _ = std::fs::remove_dir_all(&dir);
            assert_eq!(counts.unwrap(), (1, 0));
            assert!(wrote.is_ok(), "le jeu doit démarrer dans son dossier");
        }

        /// The game is repaired, then broken again: the result of the time before must not be taken for this one.
        #[test]
        #[ignore = "crée une tâche Windows le temps du test"]
        fn a_real_task_tells_how_the_game_ended() {
            let dir = std::env::temp_dir().join("vesper essai fin");
            let exe = crate::game_exit::tests::game_without_its_file(&dir);
            let launch = ExecutableLaunch {
                exe: exe.display().to_string(),
                args: Vec::new(),
                dir: dir.display().to_string(),
            };
            let _com = Com::start();
            let name = r"\Vesper essai de fin";
            let schtasks = |args: &[&str]| {
                std::process::Command::new(r"C:\Windows\System32\schtasks.exe").args(args).output().unwrap()
            };
            register(&task_xml(&user(), "Essai", &launch, "LeastPrivilege"), |file| {
                let done = schtasks(&["/Create", "/F", "/TN", name, "/XML", &file.display().to_string()]);
                assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
                Ok(())
            })
            .unwrap();
            let broken = std::fs::read(&exe).unwrap();
            let repaired = std::fs::read(r"C:\Windows\System32\where.exe").unwrap();
            let run_with = |file: &[u8]| {
                std::fs::write(&exe, file).unwrap();
                let task = find_task(name).unwrap();
                let mut run = TaskRun::new(name.to_string(), last_run(&task));
                let too_soon = run.exit_code().or_else(|| run.exit_code());
                run_task(&task).unwrap();
                let start = std::time::Instant::now();
                let mut code = None;
                while code.is_none() && start.elapsed().as_secs() < 10 {
                    std::thread::sleep(std::time::Duration::from_millis(250));
                    code = run.exit_code();
                }
                println!("{code:x?} en {:?}", start.elapsed());
                std::thread::sleep(std::time::Duration::from_millis(1500));
                (too_soon, code)
            };
            let seen = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                [&broken, &repaired, &broken, &repaired].map(|file| run_with(file))
            }));
            schtasks(&["/End", "/TN", name]);
            schtasks(&["/Delete", "/F", "/TN", name]);
            let _ = std::fs::remove_dir_all(&dir);
            let (crash, usual) = ((None, Some(0xC000_0135)), (None, Some(2)));
            assert_eq!(seen.unwrap(), [crash, usual, crash, usual]);
        }

        #[test]
        fn windows_tools_that_need_rights_are_recognized() {
            assert!(needs_admin(r"C:\Windows\regedit.exe"));
            assert!(!needs_admin(r"C:\Windows\System32\notepad.exe"));
            assert!(!needs_admin(r"C:\nulle\part.exe"));
        }
    }
}

#[cfg(not(windows))]
mod other {
    use super::*;
    pub fn access(_: &str, _: &ExecutableLaunch) -> AdminAccess {
        AdminAccess::default()
    }
    pub fn access_of_launcher(_: &ExecutableLaunch) -> AdminAccess {
        AdminAccess::default()
    }
    pub fn allow(_: &str, _: &str, _: &ExecutableLaunch) -> Result<(), String> {
        Err("Disponible uniquement sous Windows.".to_string())
    }
    pub fn forget(_: &str) -> Result<(), String> {
        Ok(())
    }
    pub fn forget_all() -> Result<(), String> {
        Ok(())
    }
    #[derive(Debug)]
    pub struct TaskRun;
    impl TaskRun {
        pub fn exit_code(&mut self) -> Option<u32> {
            None
        }
    }
    pub fn run(_: &str, _: &ExecutableLaunch) -> Option<Result<TaskRun, String>> {
        None
    }
    pub fn stop(_: &[String]) {}
}
#[cfg(not(windows))]
pub use other::{access, access_of_launcher, allow, forget, forget_all, run, stop, TaskRun};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_game_and_each_windows_account_has_its_own_task() {
        let path = task_path(r"PC\moi", "manual:1");
        assert_eq!(path, task_path(r"PC\moi", "manual:1"));
        assert_ne!(path, task_path(r"PC\moi", "manual:2"));
        assert_ne!(path, task_path(r"PC\autre", "manual:1"));
        assert!(path.starts_with(r"\Vesper\Jeu ") && !path.contains(':'));
    }

    // Run with full rights: a task planted there by another program must not add its own words
    #[test]
    fn only_the_tasks_of_vesper_are_removed_with_it() {
        let ours = task_path("moi", "manual:1");
        let (_, name) = ours.rsplit_once('\\').unwrap();
        let names = [name, "autre", r#"Jeu 1" & calc & ""#, "Jeu 00000000000000gg", "Jeu 0123456789abcdef"].map(String::from);
        assert_eq!(
            removal_command(r"C:\Windows\System32\schtasks.exe", &names).unwrap(),
            format!(
                r#"/c "C:\Windows\System32\schtasks.exe /Delete /F /TN "\Vesper\{name}" & C:\Windows\System32\schtasks.exe /Delete /F /TN "\Vesper\Jeu 0123456789abcdef"""#
            )
        );
        assert_eq!(removal_command("schtasks.exe", &["autre".to_string()]), None);
    }

    #[test]
    fn a_title_or_a_path_cannot_add_anything_to_the_task() {
        let launch = ExecutableLaunch {
            exe: r"C:\Jeux\A & B\jeu.exe".into(),
            args: vec!["</Arguments><Exec>".into(), "un mot".into()],
            dir: r"C:\Jeux\A & B".into(),
        };
        let xml = task_xml("PC\\moi", "Tom & <Jerry>\n", &launch, "HighestAvailable");
        assert_eq!(xml.matches("<Exec>").count(), 1);
        assert!(xml.contains(r"<Command>C:\Jeux\A &amp; B\jeu.exe</Command>"));
        assert!(xml.contains("&lt;/Arguments&gt;&lt;Exec&gt; &quot;un mot&quot;</Arguments>"));
        assert!(xml.contains("Tom &amp; &lt;Jerry&gt;"));
        assert!(!is_literal("%TEMP%") && !is_literal("$(Arg0)") && is_literal(r"C:\Jeux\$ 100"));
    }

    #[test]
    fn only_the_manifest_that_really_asks_counts() {
        let level = |l: &str| format!(r#"<requestedExecutionLevel level="{l}" uiAccess="false"/>"#);
        assert!(manifest_asks(level("requireAdministrator").as_bytes()));
        assert!(manifest_asks(level("highestAvailable").as_bytes()));
        let template = format!("<!-- {} --> {}", level("requireAdministrator"), level("asInvoker"));
        assert!(!manifest_asks(template.as_bytes()));
        let wide: Vec<u8> = level("requireAdministrator").encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert!(manifest_asks(&wide));
        assert!(!manifest_asks(b"<!-- requireAdministrator"));
    }
}
