//! Windows opening the session by itself, so that the power button leads to Vesper without a keyboard.
//!
//! Vesper only shows the way: the password is typed in Windows' own window, never here. Whether Windows asks for it
//! on waking is the one thing changed from here, once Windows has allowed it.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct SignIn {
    /// Windows opens the session without asking for anything
    pub automatic: bool,
    /// Only Windows Hello is accepted: Windows then hides the box that has to be unticked
    pub hello_only: bool,
    /// Windows opens the applications of the session without waiting
    pub at_once: bool,
    /// The PC wakes up on the sign-in page, where a controller is of no use. `None` when unknown
    pub asks_on_waking: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    /// Sign-in options: Windows Hello, and the password on waking
    Options,
    /// The accounts, where the password at startup is turned off
    Accounts,
}

#[cfg(windows)]
pub fn state() -> SignIn {
    use crate::stores::win_reg::{read_dword, read_string};
    use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;
    const LOGON: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon";
    const HELLO: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\PasswordLess\Device";
    SignIn {
        automatic: read_string(HKEY_LOCAL_MACHINE, LOGON, "AutoAdminLogon").as_deref() == Some("1"),
        hello_only: read_dword(HKEY_LOCAL_MACHINE, HELLO, "DevicePasswordLessBuildVersion") == Some(2),
        at_once: crate::autostart::opens_at_once(),
        asks_on_waking: asks_on_waking(),
    }
}

/// Where the PCs that never sleep deeply keep the same choice, in seconds. At its maximum: never
#[cfg(windows)]
const AWAY: (&str, &str) = (r"Control Panel\Desktop", "DelayLockInterval");

#[cfg(windows)]
fn never_asks_when_away() -> bool {
    use windows::Win32::System::Registry::HKEY_CURRENT_USER;
    crate::stores::win_reg::read_dword(HKEY_CURRENT_USER, AWAY.0, AWAY.1) == Some(u32::MAX)
}

#[cfg(windows)]
fn asks_on_waking() -> Option<bool> {
    if never_asks_when_away() {
        return Some(false);
    }
    let (plugged, battery) = console_lock()?;
    Some(plugged || (battery && has_battery()))
}

/// Without a battery, what Windows would do on one means nothing.
#[cfg(windows)]
fn has_battery() -> bool {
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    const NO_BATTERY: u8 = 128;
    let mut status = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut status) }.is_ok() && status.BatteryFlag & NO_BATTERY == 0
}

/// Whether the current power plan asks on waking: plugged in, then on battery.
#[cfg(windows)]
fn console_lock() -> Option<(bool, bool)> {
    use windows::core::GUID;
    use windows::Win32::Foundation::{LocalFree, ERROR_SUCCESS, HLOCAL};
    use windows::Win32::System::Power::{PowerGetActiveScheme, PowerReadACValueIndex, PowerReadDCValueIndex};
    const NO_SUBGROUP: GUID = GUID::from_u128(0xfea3413e_7e05_4911_9a71_700331f1c294);
    const CONSOLE_LOCK: GUID = GUID::from_u128(0x0e796bdb_100d_47d6_a2d5_f7d2daa51f51);
    unsafe {
        let mut scheme = std::ptr::null_mut();
        if PowerGetActiveScheme(None, &mut scheme) != ERROR_SUCCESS || scheme.is_null() {
            return None;
        }
        let (mut plugged, mut battery) = (0u32, 0u32);
        let (group, setting) = (Some(&NO_SUBGROUP as *const GUID), Some(&CONSOLE_LOCK as *const GUID));
        let read = PowerReadACValueIndex(None, Some(scheme), group, setting, &mut plugged) == ERROR_SUCCESS
            && PowerReadDCValueIndex(None, Some(scheme), group, setting, &mut battery) == 0;
        let _ = LocalFree(Some(HLOCAL(scheme.cast())));
        read.then_some((plugged != 0, battery != 0))
    }
}

/// For `cmd.exe`, so that Windows asks for permission only once.
fn waking_command(powercfg: &str, asks: bool) -> String {
    let value = u8::from(asks);
    let set = |power: &str| format!("{powercfg} /set{power}valueindex SCHEME_CURRENT SUB_NONE CONSOLELOCK {value}");
    format!(r#"/c "{} && {} && {powercfg} /setactive SCHEME_CURRENT""#, set("ac"), set("dc"))
}

/// Windows asks for permission first, on a screen where a controller is of no use.
#[cfg(windows)]
pub fn set_asks_on_waking(asks: bool) -> Result<(), String> {
    use crate::admin_games::{elevated, system_tool};
    let refused = |err: String| {
        crate::logs::error(format!("Mot de passe au réveil : {err}"));
        tr!("Windows n’a pas changé ce réglage.")
    };
    if console_lock() != Some((asks, asks)) {
        let code = elevated("cmd.exe", &waking_command(&system_tool("powercfg.exe"), asks))?;
        if code != 0 {
            return Err(refused(format!("code {code}")));
        }
    }
    if never_asks_when_away() == asks {
        set_away(if asks { 0 } else { u32::MAX }).map_err(refused)?;
    }
    if asks_on_waking() == Some(asks) {
        Ok(())
    } else {
        Err(refused("relu sans changement".into()))
    }
}

#[cfg(windows)]
fn set_away(seconds: u32) -> Result<(), String> {
    use windows::core::HSTRING;
    use windows::Win32::System::Registry::{RegSetKeyValueW, HKEY_CURRENT_USER, REG_DWORD};
    let (subkey, name) = (HSTRING::from(AWAY.0), HSTRING::from(AWAY.1));
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            &subkey,
            &name,
            REG_DWORD.0,
            Some((&raw const seconds).cast()),
            size_of::<u32>() as u32,
        )
    }
    .ok()
    .map_err(|err| err.to_string())
}

#[cfg(windows)]
pub fn open(step: Step) -> Result<(), String> {
    use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
    let opened = match step {
        Step::Options => crate::stores::open_uri("ms-settings:signinoptions"),
        Step::Accounts => {
            // By its full path, so that no other program can take its place
            let mut dir = [0u16; 260];
            let length = unsafe { GetSystemDirectoryW(Some(&mut dir)) } as usize;
            crate::stores::open_uri(&format!(r"{}\netplwiz.exe", String::from_utf16_lossy(&dir[..length])))
        }
    };
    opened.map_err(|err| {
        crate::logs::error(format!("Page de connexion de Windows : {err}"));
        tr!("Windows n’a pas ouvert cette page.")
    })
}

#[cfg(not(windows))]
pub fn state() -> SignIn {
    SignIn::default()
}

#[cfg(not(windows))]
pub fn set_asks_on_waking(_asks: bool) -> Result<(), String> {
    Err("Disponible uniquement sous Windows.".to_string())
}

#[cfg(not(windows))]
pub fn open(_step: Step) -> Result<(), String> {
    Err("Disponible uniquement sous Windows.".to_string())
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn reads_numbers_and_texts_from_the_registry() {
        use crate::stores::win_reg::{read_dword, read_string};
        use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;
        const VERSION: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
        assert!(read_dword(HKEY_LOCAL_MACHINE, VERSION, "CurrentMajorVersionNumber").is_some_and(|v| v >= 10));
        assert_eq!(read_dword(HKEY_LOCAL_MACHINE, VERSION, "ProductName"), None, "un texte n’est pas un nombre");
        assert_eq!(read_dword(HKEY_LOCAL_MACHINE, VERSION, "VesperAbsent"), None);
        assert!(read_string(HKEY_LOCAL_MACHINE, VERSION, "ProductName").is_some());
        let _ = state();
    }

    #[test]
    #[ignore = "shows what Windows asks for on this PC; changes nothing"]
    fn real_sign_in() {
        println!("{:?}", state());
    }

    #[test]
    fn the_password_on_waking_is_changed_plugged_in_and_on_battery() {
        assert_eq!(
            waking_command("powercfg.exe", false),
            r#"/c "powercfg.exe /setacvalueindex SCHEME_CURRENT SUB_NONE CONSOLELOCK 0 && powercfg.exe /setdcvalueindex SCHEME_CURRENT SUB_NONE CONSOLELOCK 0 && powercfg.exe /setactive SCHEME_CURRENT""#
        );
        assert_eq!(waking_command("p", true).matches("CONSOLELOCK 1").count(), 2);
    }

    #[test]
    fn steps_come_from_the_interface_by_name() {
        assert_eq!(serde_json::from_str::<Step>(r#""options""#).unwrap(), Step::Options);
        assert_eq!(serde_json::from_str::<Step>(r#""accounts""#).unwrap(), Step::Accounts);
        assert!(serde_json::from_str::<Step>(r#""cmd.exe""#).is_err());
    }
}
