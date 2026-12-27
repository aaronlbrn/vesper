//! Vesper opening with Windows.
//!
//! Windows starts the applications of `Run` one after the other, behind all those already there: up to a minute and
//! a half after the session has opened. When Vesper is what the PC is turned on for, a scheduled task opens it
//! instead, at once. `Run` stays for Vesper waiting near the clock, and wherever Windows refuses the task.

#[cfg(windows)]
const RUN_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
#[cfg(windows)]
const VALUE_NAME: &str = "Vesper";
/// Windows runs these once at the next start, then forgets them.
#[cfg(windows)]
const RUN_ONCE_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\RunOnce";
#[cfg(windows)]
const DESK_VALUE_NAME: &str = "VesperBureau";

/// Not `--desktop`, which Sunshine also uses: at the opening of a session, going to the TV comes first.
pub const DESK_BACK: &str = "--desk-back";

/// How Vesper starts when Windows logs in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutostartMode {
    Disabled,
    /// Starts hidden in the Windows system tray (`--tray`).
    Tray,
    /// Starts directly in fullscreen in the foreground (`--foreground`).
    Foreground,
    /// Same, then goes to the TV (`--tv`).
    Tv,
}

impl AutostartMode {
    pub fn from_flags(start_with_windows: bool, start_in_foreground: bool, start_on_tv: bool) -> Self {
        match (start_with_windows, start_in_foreground, start_on_tv) {
            (false, ..) => Self::Disabled,
            (true, false, _) => Self::Tray,
            (true, true, false) => Self::Foreground,
            (true, true, true) => Self::Tv,
        }
    }

    /// Someone is waiting for Vesper in front of the screen.
    fn is_on_screen(self) -> bool {
        matches!(self, Self::Foreground | Self::Tv)
    }

    pub fn cli_arg(self) -> Option<&'static str> {
        match self {
            Self::Disabled => None,
            Self::Tray => Some("--tray"),
            Self::Foreground => Some("--foreground"),
            Self::Tv => Some("--tv"),
        }
    }
}

pub fn parse_run_command(command: Option<&str>) -> AutostartMode {
    let Some(cmd) = command.map(str::trim).filter(|s| !s.is_empty()) else {
        return AutostartMode::Disabled;
    };
    let has = |flag: &str| cmd.split_whitespace().any(|tok| tok.eq_ignore_ascii_case(flag));
    if has("--tray") {
        AutostartMode::Tray
    } else if has("--tv") {
        AutostartMode::Tv
    } else {
        AutostartMode::Foreground
    }
}

pub fn current_mode() -> AutostartMode {
    #[cfg(windows)]
    {
        use crate::stores::win_reg::read_string;
        use windows::Win32::System::Registry::HKEY_CURRENT_USER;
        task::mode().unwrap_or_else(|| {
            let cmd = read_string(HKEY_CURRENT_USER, RUN_SUBKEY, VALUE_NAME);
            parse_run_command(cmd.as_deref())
        })
    }
    #[cfg(not(windows))]
    {
        AutostartMode::Disabled
    }
}

/// Vesper opens on screen, but behind the other applications of the session.
pub fn is_queued() -> bool {
    #[cfg(windows)]
    {
        task::mode().is_none() && current_mode().is_on_screen()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Turned off in the Task Manager: an odd first byte.
#[cfg(windows)]
fn is_turned_off_in_windows(approved: Option<&[u8]>) -> bool {
    approved.and_then(<[u8]>::first).is_some_and(|b| b & 1 == 1)
}

/// What an earlier version wrote in `Run` for this very file, and that Windows still follows.
#[cfg(windows)]
fn mode_to_hasten(command: Option<&str>, exe: &str, approved: Option<&[u8]>) -> Option<AutostartMode> {
    let mode = parse_run_command(command);
    let ours = command.is_some_and(|c| c.to_lowercase().contains(&format!("\"{}\"", exe.to_lowercase())));
    (mode.is_on_screen() && ours && !is_turned_off_in_windows(approved)).then_some(mode)
}

/// For those who chose it with an earlier version: Vesper no longer waits for the others from the next start.
#[cfg(windows)]
pub fn leave_the_queue() {
    use crate::stores::win_reg::{read_binary, read_string};
    use windows::Win32::System::Registry::HKEY_CURRENT_USER;
    const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
    let command = read_string(HKEY_CURRENT_USER, RUN_SUBKEY, VALUE_NAME);
    let approved = read_binary(HKEY_CURRENT_USER, APPROVED, VALUE_NAME);
    let Ok(exe) = std::env::current_exe() else { return };
    if let Some(mode) = mode_to_hasten(command.as_deref(), &exe.to_string_lossy(), approved.as_deref()) {
        match set_autostart_mode(mode) {
            Ok(()) => crate::logs::info("Vesper s’ouvrira dès l’allumage, sans attendre les autres applications"),
            Err(err) => crate::logs::error(format!("Démarrage de Vesper inchangé : {err}")),
        }
    }
}

#[cfg(not(windows))]
pub fn leave_the_queue() {}

/// Vesper leaves this PC.
pub fn forget() {
    #[cfg(windows)]
    if let Err(err) = task::remove() {
        crate::logs::error(err);
    }
}

pub fn is_autostart_enabled() -> bool {
    current_mode() != AutostartMode::Disabled
}

pub fn set_autostart_mode(mode: AutostartMode) -> Result<(), String> {
    #[cfg(windows)]
    {
        if mode.is_on_screen() {
            match task::register(mode) {
                // Only one of the two: Vesper would be opened twice
                Ok(()) => return set_command(RUN_SUBKEY, VALUE_NAME, None),
                Err(err) => crate::logs::error(format!("Ouverture dès l’allumage refusée, Run à la place : {err}")),
            }
        }
        task::remove()?;
        set_command(RUN_SUBKEY, VALUE_NAME, mode.cli_arg())
    }
    #[cfg(not(windows))]
    {
        let _ = mode;
        Ok(())
    }
}

pub fn set_autostart(enabled: bool) -> Result<(), String> {
    set_autostart_mode(if enabled {
        AutostartMode::Tray
    } else {
        AutostartMode::Disabled
    })
}

/// After a power cut in TV mode, Vesper gives the desk back as soon as the session opens.
pub fn give_desk_back_at_next_start(enabled: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        set_command(RUN_ONCE_SUBKEY, DESK_VALUE_NAME, enabled.then_some(DESK_BACK))
    }
    #[cfg(not(windows))]
    {
        let _ = enabled;
        Ok(())
    }
}

/// The scheduled task. Made with ordinary rights: Windows asks nothing.
#[cfg(windows)]
mod task {
    use super::{parse_run_command, AutostartMode};
    use crate::admin_games::{find_task, hash, is_literal, service, user, xml_text, Com};
    use windows::core::{Interface, BSTR};
    use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND};
    use windows::Win32::System::TaskScheduler::{IExecAction, TASK_CREATE_OR_UPDATE, TASK_LOGON_INTERACTIVE_TOKEN};
    use windows::Win32::System::Variant::VARIANT;

    /// One for each account of the PC. Not in the folder of the games, which only an administrator can write to.
    fn name(user: &str) -> String {
        format!("Vesper ouverture {:016x}", hash(user))
    }

    /// `None`: no task, or one turned off in Windows.
    pub fn mode() -> Option<AutostartMode> {
        let _com = Com::start();
        mode_of(&name(&user()))
    }

    fn mode_of(name: &str) -> Option<AutostartMode> {
        let task = find_task(name).ok()?;
        unsafe {
            if !task.Enabled().ok()?.as_bool() {
                return None;
            }
            let action: IExecAction = task.Definition().ok()?.Actions().ok()?.get_Item(1).ok()?.cast().ok()?;
            let mut arguments = BSTR::new();
            action.Arguments(&mut arguments).ok()?;
            Some(parse_run_command(Some(&arguments.to_string())))
        }
    }

    pub fn register(mode: AutostartMode) -> Result<(), String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?.to_string_lossy().into_owned();
        register_as(&name(&user()), &exe, mode)
    }

    fn register_as(name: &str, exe: &str, mode: AutostartMode) -> Result<(), String> {
        if !is_literal(exe) {
            return Err("le chemin de Vesper contient un signe que Windows remplacerait".into());
        }
        let _com = Com::start();
        let none = VARIANT::default();
        unsafe {
            service()
                .and_then(|s| s.GetFolder(&BSTR::from(r"\")))
                .and_then(|folder| {
                    folder.RegisterTask(
                        &BSTR::from(name),
                        &BSTR::from(xml(&user(), exe, mode.cli_arg().unwrap_or_default())),
                        TASK_CREATE_OR_UPDATE.0,
                        &none,
                        &none,
                        TASK_LOGON_INTERACTIVE_TOKEN,
                        &none,
                    )
                })
                .map_err(|e| e.message())?;
        }
        if mode_of(name) == Some(mode) {
            Ok(())
        } else {
            Err("la tâche relue n’est pas celle demandée".into())
        }
    }

    pub fn remove() -> Result<(), String> {
        let _com = Com::start();
        remove_named(&name(&user()))
    }

    fn remove_named(name: &str) -> Result<(), String> {
        let removed = unsafe {
            service().and_then(|s| s.GetFolder(&BSTR::from(r"\"))).and_then(|f| f.DeleteTask(&BSTR::from(name), 0))
        };
        match removed {
            Err(e) if ![ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND].iter().any(|none| e.code() == none.to_hresult()) => {
                crate::logs::error(format!("Tâche d’ouverture non retirée : {}", e.message()));
                Err(tr!("Windows a refusé de changer le démarrage de Vesper."))
            }
            _ => Ok(()),
        }
    }

    /// Without these settings, a task stops on battery, ends after three days and runs at a low priority.
    fn xml(user: &str, exe: &str, argument: &str) -> String {
        let dir = std::path::Path::new(exe).parent().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default();
        format!(
            r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Author>Vesper</Author></RegistrationInfo>
  <Triggers><LogonTrigger><Enabled>true</Enabled><UserId>{user}</UserId></LogonTrigger></Triggers>
  <Principals><Principal id="Author"><UserId>{user}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>Parallel</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <Enabled>true</Enabled>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>5</Priority>
  </Settings>
  <Actions Context="Author"><Exec><Command>{exe}</Command><Arguments>{argument}</Arguments><WorkingDirectory>{dir}</WorkingDirectory></Exec></Actions>
</Task>
"#,
            user = xml_text(user),
            exe = xml_text(exe),
            dir = xml_text(&dir),
        )
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn the_task_waits_for_nothing_and_never_ends() {
            let xml = xml(r"PC\Léa & co", r"C:\Jeux & co\vesper.exe", "--tv");
            assert!(xml.contains(r"<LogonTrigger><Enabled>true</Enabled><UserId>PC\Léa &amp; co</UserId></LogonTrigger>"));
            assert!(xml.contains(r"<Command>C:\Jeux &amp; co\vesper.exe</Command><Arguments>--tv</Arguments>"));
            assert!(xml.contains(r"<WorkingDirectory>C:\Jeux &amp; co</WorkingDirectory>"));
            assert!(xml.contains("<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>") && !xml.contains("<Delay>"));
            assert_ne!(name(r"PC\a"), name(r"PC\b"), "chaque compte a la sienne");
        }

        #[test]
        #[ignore = "crée une tâche Windows le temps du test"]
        fn a_real_task_is_kept_read_back_and_removed() {
            let _com = Com::start();
            let name = "Vesper essai ouverture";
            let exe = r"C:\Windows\System32\cmd.exe";
            let tv = register_as(name, exe, AutostartMode::Tv);
            let here = register_as(name, exe, AutostartMode::Foreground);
            let read = mode_of(name);
            let removed = remove_named(name);
            assert_eq!((tv, here, read), (Ok(()), Ok(()), Some(AutostartMode::Foreground)));
            assert_eq!((removed, mode_of(name)), (Ok(()), None));
            assert_eq!(remove_named(name), Ok(()), "rien à retirer");
        }
    }
}

#[cfg(windows)]
const EXPLORER_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Serialize";
/// Windows holds back the applications of the session until it is idle. At 0, it opens them at once.
#[cfg(windows)]
const DELAYS: [&str; 2] = ["StartupDelayInMSec", "WaitForIdleState"];

/// Does Windows open the applications of the session without waiting?
pub fn opens_at_once() -> bool {
    #[cfg(windows)]
    {
        no_delay(EXPLORER_SUBKEY)
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Holds for every application of the session, not only Vesper.
pub fn set_opens_at_once(enabled: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        set_no_delay(EXPLORER_SUBKEY, enabled)
    }
    #[cfg(not(windows))]
    {
        let _ = enabled;
        Ok(())
    }
}

#[cfg(windows)]
fn no_delay(subkey: &str) -> bool {
    use windows::Win32::System::Registry::HKEY_CURRENT_USER;
    DELAYS
        .iter()
        .all(|name| crate::stores::win_reg::read_dword(HKEY_CURRENT_USER, subkey, name) == Some(0))
}

#[cfg(windows)]
fn set_no_delay(subkey: &str, enabled: bool) -> Result<(), String> {
    use windows::core::HSTRING;
    use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows::Win32::System::Registry::{RegDeleteKeyValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_DWORD};

    let zero = 0u32;
    let subkey = HSTRING::from(subkey);
    for name in DELAYS {
        let name = HSTRING::from(name);
        let result = unsafe {
            if enabled {
                RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    &subkey,
                    &name,
                    REG_DWORD.0,
                    Some((&raw const zero).cast()),
                    size_of::<u32>() as u32,
                )
            } else {
                RegDeleteKeyValueW(HKEY_CURRENT_USER, &subkey, &name)
            }
        };
        if result != ERROR_SUCCESS && result != ERROR_FILE_NOT_FOUND {
            return Err(tr!("Windows a refusé de changer le démarrage de Vesper."));
        }
    }
    Ok(())
}

/// Registers Vesper with this argument, or removes it.
#[cfg(windows)]
fn set_command(subkey: &str, value: &str, argument: Option<&str>) -> Result<(), String> {
    {
        use windows::core::PCWSTR;
        use windows::Win32::Foundation::ERROR_SUCCESS;
        use windows::Win32::System::Registry::{
            RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegSetValueExW, HKEY,
            HKEY_CURRENT_USER, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ,
        };

        let sub_w: Vec<u16> = subkey
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let val_w: Vec<u16> = value
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();

        unsafe {
            let mut hkey = HKEY::default();
            if RegCreateKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(sub_w.as_ptr()),
                Some(0),
                None,
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE,
                None,
                &mut hkey,
                None,
            ) != ERROR_SUCCESS
            {
                return Err(tr!("Windows a refusé de changer le démarrage de Vesper."));
            }

            let res = if let Some(argument) = argument {
                let exe = std::env::current_exe()
                    .map_err(|e| crate::lang::technical(format!("Chemin de l'exécutable introuvable : {e}")))?;
                let cmd = format!("\"{}\" {argument}", exe.to_string_lossy());
                let cmd_u16: Vec<u16> = cmd.encode_utf16().chain(std::iter::once(0)).collect();
                let bytes: Vec<u8> = cmd_u16
                    .iter()
                    .flat_map(|&u| u.to_le_bytes())
                    .collect();
                let st = RegSetValueExW(
                    hkey,
                    PCWSTR(val_w.as_ptr()),
                    Some(0),
                    REG_SZ,
                    Some(&bytes),
                );
                if st == ERROR_SUCCESS {
                    Ok(())
                } else {
                    Err(tr!("Windows a refusé de changer le démarrage de Vesper."))
                }
            } else {
                let _ = RegDeleteValueW(hkey, PCWSTR(val_w.as_ptr()));
                Ok(())
            };

            let _ = RegCloseKey(hkey);
            res
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_registry_run_commands() {
        assert_eq!(parse_run_command(None), AutostartMode::Disabled);
        assert_eq!(parse_run_command(Some("")), AutostartMode::Disabled);
        assert_eq!(
            parse_run_command(Some(r#""C:\Program Files\Vesper\vesper.exe" --tray"#)),
            AutostartMode::Tray
        );
        assert_eq!(
            parse_run_command(Some(r#""C:\Program Files\Vesper\vesper.exe" --foreground"#)),
            AutostartMode::Foreground
        );
        assert_eq!(
            parse_run_command(Some(r#""C:\Program Files\Vesper\vesper.exe""#)),
            AutostartMode::Foreground
        );
        assert_eq!(
            parse_run_command(Some(r#""C:\Program Files\Vesper\vesper.exe" --tv"#)),
            AutostartMode::Tv
        );
    }

    #[cfg(windows)]
    #[test]
    fn the_wait_at_startup_can_be_turned_off_and_back_on() {
        use windows::core::w;
        use windows::Win32::System::Registry::{RegDeleteTreeW, HKEY_CURRENT_USER};
        const TEST: &str = "Software\\VesperTestDemarrage";
        assert!(set_no_delay(TEST, false).is_ok(), "rien à enlever");
        assert!(!no_delay(TEST));
        let turned_off = set_no_delay(TEST, true).is_ok() && no_delay(TEST);
        let restored = set_no_delay(TEST, false).is_ok() && !no_delay(TEST);
        let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, w!("Software\\VesperTestDemarrage")) };
        assert!(turned_off && restored);
    }

    #[cfg(windows)]
    #[test]
    fn only_what_is_still_wanted_leaves_the_queue() {
        let exe = r"C:\Vesper\vesper.exe";
        let run = |arg: &str| format!("\"C:\\vesper\\Vesper.exe\" {arg}");
        assert_eq!(mode_to_hasten(Some(&run("--tv")), exe, None), Some(AutostartMode::Tv));
        assert_eq!(mode_to_hasten(Some(&run("--foreground")), exe, Some(&[2, 0])), Some(AutostartMode::Foreground));
        assert_eq!(mode_to_hasten(Some(&run("--tv")), exe, Some(&[3, 0])), None, "coupé dans le Gestionnaire des tâches");
        assert_eq!(mode_to_hasten(Some(&run("--tray")), exe, None), None, "près de l’horloge, rien ne presse");
        assert_eq!(mode_to_hasten(Some(&run("--tv")), r"D:\essai\vesper.exe", None), None, "un autre Vesper");
        assert_eq!(mode_to_hasten(None, exe, None), None);
    }

    #[test]
    fn maps_profile_flags_to_autostart_mode() {
        assert_eq!(AutostartMode::from_flags(false, false, false), AutostartMode::Disabled);
        assert_eq!(AutostartMode::from_flags(false, true, true), AutostartMode::Disabled);
        assert_eq!(AutostartMode::from_flags(true, false, true), AutostartMode::Tray);
        assert_eq!(AutostartMode::from_flags(true, true, false), AutostartMode::Foreground);
        assert_eq!(AutostartMode::from_flags(true, true, true), AutostartMode::Tv);
        assert_eq!(AutostartMode::Disabled.cli_arg(), None);
        assert_eq!(AutostartMode::Tray.cli_arg(), Some("--tray"));
        assert_eq!(AutostartMode::Foreground.cli_arg(), Some("--foreground"));
        assert_eq!(AutostartMode::Tv.cli_arg(), Some("--tv"));
    }
}
