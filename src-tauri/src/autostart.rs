#[cfg(windows)]
const RUN_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
#[cfg(windows)]
const VALUE_NAME: &str = "Vesper";

pub fn is_autostart_enabled() -> bool {
    #[cfg(windows)]
    {
        use crate::stores::win_reg::read_string;
        use windows::Win32::System::Registry::HKEY_CURRENT_USER;
        read_string(HKEY_CURRENT_USER, RUN_SUBKEY, VALUE_NAME).is_some()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

pub fn set_autostart(enabled: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        use windows::core::PCWSTR;
        use windows::Win32::Foundation::ERROR_SUCCESS;
        use windows::Win32::System::Registry::{
            RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
            KEY_SET_VALUE, REG_SZ,
        };

        let sub_w: Vec<u16> = RUN_SUBKEY
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let val_w: Vec<u16> = VALUE_NAME
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();

        unsafe {
            let mut hkey = HKEY::default();
            if RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(sub_w.as_ptr()),
                Some(0),
                KEY_SET_VALUE,
                &mut hkey,
            ) != ERROR_SUCCESS
            {
                return Err("Impossible d'ouvrir la clé Run du registre Windows.".to_string());
            }

            let res = if enabled {
                let exe = std::env::current_exe()
                    .map_err(|e| format!("Chemin de l'exécutable introuvable : {e}"))?;
                let cmd = format!("\"{}\" --tray", exe.to_string_lossy());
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
    #[cfg(not(windows))]
    {
        let _ = enabled;
        Ok(())
    }
}
