//! System sleep and graceful shutdown through Win32 power APIs.

use windows::core::{Error, Owned, PCWSTR};
use windows::Win32::Foundation::{GetLastError, ERROR_NOT_ALL_ASSIGNED, HANDLE, LUID};
use windows::Win32::Security::{
    AdjustTokenPrivileges, LookupPrivilegeValueW, LUID_AND_ATTRIBUTES, SE_PRIVILEGE_ENABLED,
    SE_SHUTDOWN_NAME, TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY,
};
use windows::Win32::System::Power::SetSuspendState;
use windows::Win32::System::Shutdown::{
    ExitWindowsEx, EWX_POWEROFF, EWX_REBOOT, EWX_SHUTDOWN, EXIT_WINDOWS_FLAGS,
    SHTDN_REASON_FLAG_PLANNED, SHTDN_REASON_MAJOR_OTHER, SHTDN_REASON_MINOR_OTHER,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

fn enable_shutdown_privilege() -> Result<(), String> {
    unsafe {
        let mut raw_token = HANDLE::default();
        OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
            &mut raw_token,
        )
        .map_err(|e| crate::lang::technical(format!("Impossible d’accéder aux privilèges du processus : {e}")))?;
        let token = Owned::new(raw_token);

        let mut luid = LUID::default();
        LookupPrivilegeValueW(PCWSTR::null(), SE_SHUTDOWN_NAME, &mut luid)
            .map_err(|e| crate::lang::technical(format!("Privilège d’alimentation Windows introuvable : {e}")))?;

        let privileges = TOKEN_PRIVILEGES {
            PrivilegeCount: 1,
            Privileges: [LUID_AND_ATTRIBUTES {
                Luid: luid,
                Attributes: SE_PRIVILEGE_ENABLED,
            }],
        };

        AdjustTokenPrivileges(*token, false, Some(&privileges), 0, None, None).map_err(|e| {
            crate::lang::technical(format!("Impossible d’activer le privilège d’alimentation Windows : {e}"))
        })?;

        // AdjustTokenPrivileges can succeed without assigning every requested privilege.
        if GetLastError() == ERROR_NOT_ALL_ASSIGNED {
            return Err(
                tr!("Windows n’a pas accepté de mettre en veille ou d’éteindre le PC."),
            );
        }
    }
    Ok(())
}

/// Puts the PC into sleep mode (not hibernation).
pub fn sleep() -> Result<(), String> {
    enable_shutdown_privilege()?;
    // hibernate = false (sleep), force = false, disable_wake_event = false
    let ok = unsafe { SetSuspendState(false, false, false) };
    if ok {
        Ok(())
    } else {
        let err = Error::from_thread();
        Err(tr!("Impossible de mettre le PC en veille : {err}", err))
    }
}

/// Requests a normal Windows shutdown without forcing applications to close.
pub fn shut_down() -> Result<(), String> {
    enable_shutdown_privilege()?;
    leave_windows(EWX_SHUTDOWN | EWX_POWEROFF).map_err(|e| tr!("Impossible d’éteindre le PC : {e}", e))
}

/// Requests a normal Windows restart without forcing applications to close.
pub fn restart() -> Result<(), String> {
    enable_shutdown_privilege()?;
    leave_windows(EWX_REBOOT).map_err(|e| tr!("Impossible de redémarrer le PC : {e}", e))
}

fn leave_windows(flags: EXIT_WINDOWS_FLAGS) -> windows::core::Result<()> {
    let reason =
        SHTDN_REASON_MAJOR_OTHER | SHTDN_REASON_MINOR_OTHER | SHTDN_REASON_FLAG_PLANNED;
    unsafe { ExitWindowsEx(flags, reason) }
}

/// Windows leaves the screen on as long as this is kept, on the thread that made it.
pub struct ScreenOn(());

impl ScreenOn {
    pub fn keep() -> Self {
        use windows::Win32::System::Power::{
            SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED,
        };
        unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED) };
        Self(())
    }
}

impl Drop for ScreenOn {
    fn drop(&mut self) {
        use windows::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS};
        unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
    }
}

/// Whether a program asks Windows to keep the screen on: every video player does.
pub fn is_screen_wanted() -> bool {
    use windows::Win32::System::Power::{CallNtPowerInformation, SystemExecutionState, ES_DISPLAY_REQUIRED};
    let mut wanted = 0u32;
    let code = unsafe {
        CallNtPowerInformation(
            SystemExecutionState,
            None,
            0,
            Some((&raw mut wanted).cast()),
            size_of::<u32>() as u32,
        )
    };
    code.is_ok() && wanted & ES_DISPLAY_REQUIRED.0 != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_that_keeps_the_screen_on_is_seen() {
        let screen = ScreenOn::keep();
        let seen = is_screen_wanted();
        drop(screen);
        assert!(seen);
    }
}
