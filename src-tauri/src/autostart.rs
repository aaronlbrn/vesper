#[cfg(windows)]
const RUN_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
#[cfg(windows)]
const VALUE_NAME: &str = "Vesper";
/// Windows runs these once at the next start, then forgets them.
#[cfg(windows)]
const RUN_ONCE_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\RunOnce";
#[cfg(windows)]
const DESK_VALUE_NAME: &str = "VesperBureau";

/// How Vesper starts when Windows logs in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutostartMode {
    Disabled,
    /// Starts hidden in the Windows system tray (`--tray`).
    Tray,
    /// Starts directly in fullscreen in the foreground (`--foreground`).
    Foreground,
}

impl AutostartMode {
    pub fn from_flags(start_with_windows: bool, start_in_foreground: bool) -> Self {
        if !start_with_windows {
            Self::Disabled
        } else if start_in_foreground {
            Self::Foreground
        } else {
            Self::Tray
        }
    }

    pub fn cli_arg(self) -> Option<&'static str> {
        match self {
            Self::Disabled => None,
            Self::Tray => Some("--tray"),
            Self::Foreground => Some("--foreground"),
        }
    }
}

pub fn parse_run_command(command: Option<&str>) -> AutostartMode {
    let Some(cmd) = command.map(str::trim).filter(|s| !s.is_empty()) else {
        return AutostartMode::Disabled;
    };
    if cmd
        .split_whitespace()
        .any(|tok| tok.eq_ignore_ascii_case("--tray"))
    {
        AutostartMode::Tray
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
        set_command(RUN_ONCE_SUBKEY, DESK_VALUE_NAME, enabled.then_some("--desktop"))
    }
    #[cfg(not(windows))]
    {
        let _ = enabled;
        Ok(())
    }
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
    }

    #[test]
    fn maps_profile_flags_to_autostart_mode() {
        assert_eq!(AutostartMode::from_flags(false, false), AutostartMode::Disabled);
        assert_eq!(AutostartMode::from_flags(false, true), AutostartMode::Disabled);
        assert_eq!(AutostartMode::from_flags(true, false), AutostartMode::Tray);
        assert_eq!(
            AutostartMode::from_flags(true, true),
            AutostartMode::Foreground
        );
        assert_eq!(AutostartMode::Disabled.cli_arg(), None);
        assert_eq!(AutostartMode::Tray.cli_arg(), Some("--tray"));
        assert_eq!(AutostartMode::Foreground.cli_arg(), Some("--foreground"));
    }
}
