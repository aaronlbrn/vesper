//! Windows opening the session by itself, so that the power button leads to Vesper without a keyboard.
//!
//! Vesper only shows the way: the password is typed in Windows' own window, never here. Whether Windows asks for it
//! on waking is the one thing changed from here, once Windows has allowed it.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct SignIn {
    /// Windows opens the session without asking for anything
    pub automatic: bool,
    /// Windows was told to open the session of this other account, or of one that does not exist: it fails, shows a
    /// second account on the sign-in page and asks for the password again
    pub wrong_account: Option<String>,
    /// Only Windows Hello is accepted: Windows then hides the box that has to be unticked
    pub hello_only: bool,
    /// Windows opens the applications of the session without waiting
    pub at_once: bool,
    /// Vesper waits behind the other applications of the session
    pub queued: bool,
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
    let read = |name: &str| read_string(HKEY_LOCAL_MACHINE, LOGON, name);
    let on = read("AutoAdminLogon").as_deref() == Some("1");
    let wrong_account = on
        .then(|| read("DefaultUserName").unwrap_or_default())
        .filter(|name| is_wrong(name, whose(&full_name(&read("DefaultDomainName").unwrap_or_default(), name))));
    SignIn {
        automatic: on && wrong_account.is_none(),
        wrong_account,
        hello_only: read_dword(HKEY_LOCAL_MACHINE, HELLO, "DevicePasswordLessBuildVersion") == Some(2),
        at_once: crate::autostart::opens_at_once(),
        queued: crate::autostart::is_queued(),
        asks_on_waking: asks_on_waking(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Whose {
    /// This session
    Mine,
    Another,
    Nobody,
    /// Windows could not say, as for a company account away from its network
    Unknown,
}

/// As Windows writes it. A dot or nothing stands for this PC.
fn full_name(domain: &str, name: &str) -> String {
    if domain.is_empty() || domain == "." || name.contains('\\') {
        name.to_string()
    } else {
        format!(r"{domain}\{name}")
    }
}

/// Only when it is certain: an e-mail address can open a Microsoft account without Windows naming it here.
fn is_wrong(name: &str, whose: Whose) -> bool {
    match whose {
        Whose::Another => true,
        Whose::Nobody => !name.contains('@'),
        Whose::Mine | Whose::Unknown => false,
    }
}

#[cfg(windows)]
fn whose(account: &str) -> Whose {
    use windows::core::{HSTRING, PWSTR};
    use windows::Win32::Foundation::{CloseHandle, ERROR_NONE_MAPPED, HANDLE};
    use windows::Win32::Security::{
        EqualSid, GetTokenInformation, LookupAccountNameW, TokenUser, PSID, SID_NAME_USE, TOKEN_QUERY, TOKEN_USER,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    if account.is_empty() {
        return Whose::Nobody;
    }
    // Aligned for the structures Windows writes there
    let (mut found, mut mine) = ([0u64; 32], [0u64; 32]);
    let mut domain = [0u16; 256];
    let (mut found_size, mut domain_size) = (size_of_val(&found) as u32, domain.len() as u32);
    let found_sid = PSID(found.as_mut_ptr().cast());
    unsafe {
        if let Err(err) = LookupAccountNameW(
            None,
            &HSTRING::from(account),
            Some(found_sid),
            &mut found_size,
            Some(PWSTR(domain.as_mut_ptr())),
            &mut domain_size,
            &mut SID_NAME_USE::default(),
        ) {
            return if err.code() == ERROR_NONE_MAPPED.to_hresult() { Whose::Nobody } else { Whose::Unknown };
        }
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return Whose::Unknown;
        }
        let (room, mut used) = (size_of_val(&mine) as u32, 0);
        let read = GetTokenInformation(token, TokenUser, Some(mine.as_mut_ptr().cast()), room, &mut used);
        let _ = CloseHandle(token);
        if read.is_err() {
            return Whose::Unknown;
        }
        let me = (*mine.as_ptr().cast::<TOKEN_USER>()).User.Sid;
        if EqualSid(found_sid, me).is_ok() { Whose::Mine } else { Whose::Another }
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
    fn the_account_windows_opens_is_told_apart_from_the_others() {
        let me = std::env::var("USERNAME").unwrap();
        let pc = std::env::var("USERDOMAIN").unwrap();
        assert_eq!(whose(&full_name(&pc, &me)), Whose::Mine);
        assert_eq!(whose(&full_name(".", &me)), Whose::Mine);
        // The PC itself has an identity too, which is no one's session
        assert_eq!(whose(&format!(r"{pc}\")), Whose::Another);
        assert_eq!(whose(&full_name(&pc, "vesper absent")), Whose::Nobody);
        assert_eq!(whose(""), Whose::Nobody);
    }

    #[test]
    fn a_wrong_account_is_only_told_when_certain() {
        assert!(is_wrong("Invité", Whose::Another) && is_wrong("Lea", Whose::Nobody));
        assert!(!is_wrong("lea@exemple.fr", Whose::Nobody), "un compte Microsoft peut s’ouvrir par son adresse");
        assert!(is_wrong("lea@exemple.fr", Whose::Another));
        assert!(!is_wrong("Lea", Whose::Mine) && !is_wrong("Lea", Whose::Unknown));
        assert_eq!(full_name("PC", "Lea"), r"PC\Lea");
        assert_eq!(full_name(".", "Lea"), "Lea");
        assert_eq!(full_name("PC", r"AUTRE\Lea"), r"AUTRE\Lea");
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
