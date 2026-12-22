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
        let cmd = read_string(HKEY_CURRENT_USER, RUN_SUBKEY, VALUE_NAME);
        parse_run_command(cmd.as_deref())
    }
    #[cfg(not(windows))]
    {
        AutostartMode::Disabled
    }
}

pub fn is_autostart_enabled() -> bool {
    current_mode() != AutostartMode::Disabled
}

pub fn set_autostart_mode(mode: AutostartMode) -> Result<(), String> {
    #[cfg(windows)]
    {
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
            return Err("Windows a refusé de changer l’attente au démarrage.".to_string());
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
                return Err("Impossible d'ouvrir la clé Run du registre Windows.".to_string());
            }

            let res = if let Some(argument) = argument {
                let exe = std::env::current_exe()
                    .map_err(|e| format!("Chemin de l'exécutable introuvable : {e}"))?;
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
                    Err("Impossible d'enregistrer Vesper au démarrage de Windows.".to_string())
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
