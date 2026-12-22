//! Windows opening the session by itself, so that the power button leads to Vesper without a keyboard.
//!
//! Vesper only shows the way: the password is typed in Windows' own window, never here.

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

#[cfg(windows)]
fn asks_on_waking() -> Option<bool> {
    use crate::stores::win_reg::read_dword;
    use windows::core::GUID;
    use windows::Win32::Foundation::{LocalFree, ERROR_SUCCESS, HLOCAL};
    use windows::Win32::System::Power::{PowerGetActiveScheme, PowerReadACValueIndex};
    use windows::Win32::System::Registry::HKEY_CURRENT_USER;
    const NO_SUBGROUP: GUID = GUID::from_u128(0xfea3413e_7e05_4911_9a71_700331f1c294);
    const CONSOLE_LOCK: GUID = GUID::from_u128(0x0e796bdb_100d_47d6_a2d5_f7d2daa51f51);

    // Where the PCs that never sleep deeply keep the same choice
    if read_dword(HKEY_CURRENT_USER, r"Control Panel\Desktop", "DelayLockInterval") == Some(u32::MAX) {
        return Some(false);
    }
    unsafe {
        let mut scheme = std::ptr::null_mut();
        if PowerGetActiveScheme(None, &mut scheme) != ERROR_SUCCESS || scheme.is_null() {
            return None;
        }
        let mut asks = 0u32;
        let read = PowerReadACValueIndex(
            None,
            Some(scheme),
            Some(&NO_SUBGROUP),
            Some(&CONSOLE_LOCK),
            &mut asks,
        );
        let _ = LocalFree(Some(HLOCAL(scheme.cast())));
        (read == ERROR_SUCCESS).then_some(asks != 0)
    }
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
        "Windows n’a pas ouvert cette page.".to_string()
    })
}

#[cfg(not(windows))]
pub fn state() -> SignIn {
    SignIn::default()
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
    fn steps_come_from_the_interface_by_name() {
        assert_eq!(serde_json::from_str::<Step>(r#""options""#).unwrap(), Step::Options);
        assert_eq!(serde_json::from_str::<Step>(r#""accounts""#).unwrap(), Step::Accounts);
        assert!(serde_json::from_str::<Step>(r#""cmd.exe""#).is_err());
    }
}
