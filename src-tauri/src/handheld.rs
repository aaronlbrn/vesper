//! Handheld PC support (ROG Ally, Legion Go, MSI Claw, Windows laptops):
//! - Native PC battery telemetry via Win32 `GetSystemPowerStatus`
//! - Native display brightness control via WMI (`WmiMonitorBrightness` / `WmiMonitorBrightnessMethods`)
//!   with DXVA2 DDC/CI fallback for supported monitors.

use serde::Serialize;

/// Minimum brightness allowed through Vesper so a user can never accidentally black out a handheld screen.
pub const MIN_BRIGHTNESS: u8 = 5;
pub const MAX_BRIGHTNESS: u8 = 100;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct SystemBattery {
    pub present: bool,
    pub percent: u8,
    pub charging: bool,
    pub plugged_in: bool,
    pub power_saver: bool,
    pub remaining_minutes: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct BrightnessState {
    pub supported: bool,
    pub percent: u8,
}

pub fn clamp_brightness(percent: u8) -> u8 {
    percent.clamp(MIN_BRIGHTNESS, MAX_BRIGHTNESS)
}

pub fn battery() -> SystemBattery {
    native::battery()
}

pub fn get_brightness() -> BrightnessState {
    native::get_brightness()
}

pub fn set_brightness(percent: u8) -> Result<BrightnessState, String> {
    native::set_brightness(clamp_brightness(percent))
}

#[cfg(windows)]
mod native {
    use super::*;
    use windows::core::{w, BSTR, PCWSTR};
    use windows::Win32::System::Variant::{
        VARIANT, VT_I2, VT_I4, VT_UI1, VT_UI2, VT_UI4,
    };
    use windows::Win32::Devices::Display::{
        DestroyPhysicalMonitors, GetMonitorBrightness, GetNumberOfPhysicalMonitorsFromHMONITOR,
        GetPhysicalMonitorsFromHMONITOR, SetMonitorBrightness, PHYSICAL_MONITOR,
    };
    use windows::Win32::Foundation::{POINT, RPC_E_CHANGED_MODE};
    use windows::Win32::Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTOPRIMARY};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoSetProxyBlanket, CoUninitialize, CLSCTX_INPROC_SERVER,
        COINIT_MULTITHREADED, EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE,
    };
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    use windows::Win32::System::Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE};
    use windows::Win32::System::Wmi::{
        IWbemClassObject, IWbemLocator, IWbemServices, WbemLocator, WBEM_FLAG_FORWARD_ONLY,
        WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_INFINITE,
    };

    pub fn battery() -> SystemBattery {
        let mut status = SYSTEM_POWER_STATUS::default();
        if unsafe { GetSystemPowerStatus(&mut status) }.is_err() {
            return SystemBattery::default();
        }
        // BatteryFlag 128 = No system battery; 255 = Unknown status; BatteryLifePercent 255 = Unknown
        let no_battery = (status.BatteryFlag & 128) != 0
            || status.BatteryFlag == 255
            || status.BatteryLifePercent == 255;
        if no_battery {
            return SystemBattery::default();
        }
        let percent = status.BatteryLifePercent.min(100);
        let charging = (status.BatteryFlag & 8) != 0;
        let plugged_in = status.ACLineStatus == 1;
        let power_saver = (status.SystemStatusFlag & 1) != 0;
        let remaining_minutes = (!plugged_in && !charging && status.BatteryLifeTime != u32::MAX)
            .then_some(status.BatteryLifeTime / 60);

        SystemBattery {
            present: true,
            percent,
            charging,
            plugged_in,
            power_saver,
            remaining_minutes,
        }
    }

    struct ComGuard(bool);
    impl ComGuard {
        fn init() -> Result<Self, String> {
            let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            if hr.is_ok() {
                Ok(Self(true))
            } else if hr == RPC_E_CHANGED_MODE {
                Ok(Self(false))
            } else {
                Err(tr!("La luminosité de cet écran ne se règle pas d’ici."))
            }
        }
    }
    impl Drop for ComGuard {
        fn drop(&mut self) {
            if self.0 {
                unsafe { CoUninitialize() };
            }
        }
    }

    fn connect_wmi() -> Result<IWbemServices, String> {
        unsafe {
            let locator: IWbemLocator =
                CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)
                    .map_err(|_| tr!("La luminosité de cet écran ne se règle pas d’ici."))?;
            let services = locator
                .ConnectServer(
                    &BSTR::from("ROOT\\WMI"),
                    &BSTR::new(),
                    &BSTR::new(),
                    &BSTR::new(),
                    0,
                    &BSTR::new(),
                    None,
                )
                .map_err(|_| tr!("La luminosité de cet écran ne se règle pas d’ici."))?;
            let _ = CoSetProxyBlanket(
                &services,
                RPC_C_AUTHN_WINNT,
                RPC_C_AUTHZ_NONE,
                PCWSTR::null(),
                RPC_C_AUTHN_LEVEL_CALL,
                RPC_C_IMP_LEVEL_IMPERSONATE,
                None,
                EOAC_NONE,
            );
            Ok(services)
        }
    }

    fn first_wmi_instance(services: &IWbemServices, wql: &str) -> Option<IWbemClassObject> {
        unsafe {
            let enumerator = services
                .ExecQuery(
                    &BSTR::from("WQL"),
                    &BSTR::from(wql),
                    WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
                    None,
                )
                .ok()?;
            let mut objs: [Option<IWbemClassObject>; 1] = [None];
            let mut returned = 0u32;
            let _ = enumerator.Next(WBEM_INFINITE, &mut objs, &mut returned);
            if returned > 0 {
                objs[0].take()
            } else {
                None
            }
        }
    }

    fn wmi_get_brightness() -> Option<u8> {
        let _com = ComGuard::init().ok()?;
        let services = connect_wmi().ok()?;
        let obj = first_wmi_instance(&services, "SELECT CurrentBrightness FROM WmiMonitorBrightness")?;
        let mut val = VARIANT::default();
        unsafe { obj.Get(w!("CurrentBrightness"), 0, &mut val, None, None) }.ok()?;
        let raw = unsafe {
            let inner = &val.Anonymous.Anonymous;
            match inner.vt {
                VT_UI1 => inner.Anonymous.bVal,
                VT_I2 => inner.Anonymous.iVal.clamp(0, 100) as u8,
                VT_UI2 => inner.Anonymous.uiVal.min(100) as u8,
                VT_I4 => inner.Anonymous.lVal.clamp(0, 100) as u8,
                VT_UI4 => inner.Anonymous.ulVal.min(100) as u8,
                _ => return None,
            }
        };
        Some(raw.min(100))
    }

    fn wmi_set_brightness(percent: u8) -> Result<(), String> {
        let _com = ComGuard::init()?;
        let services = connect_wmi()?;
        let instance = first_wmi_instance(
            &services,
            "SELECT __RELPATH FROM WmiMonitorBrightnessMethods",
        )
        .ok_or_else(|| tr!("La luminosité de cet écran ne se règle pas d’ici."))?;

        let mut relpath_var = VARIANT::default();
        unsafe { instance.Get(w!("__RELPATH"), 0, &mut relpath_var, None, None) }
            .map_err(|_| tr!("La luminosité de cet écran ne se règle pas d’ici."))?;
        let relpath = BSTR::try_from(&relpath_var)
            .map_err(|_| tr!("La luminosité de cet écran ne se règle pas d’ici."))?;

        let mut class_obj: Option<IWbemClassObject> = None;
        unsafe {
            services.GetObject(
                &BSTR::from("WmiMonitorBrightnessMethods"),
                Default::default(),
                None,
                Some(&mut class_obj),
                None,
            )
        }
        .map_err(|_| tr!("La luminosité de cet écran ne se règle pas d’ici."))?;
        let class_obj = class_obj.ok_or_else(|| tr!("La luminosité de cet écran ne se règle pas d’ici."))?;

        let mut in_sig: Option<IWbemClassObject> = None;
        unsafe { class_obj.GetMethod(w!("WmiSetBrightness"), 0, &mut in_sig, std::ptr::null_mut()) }
            .map_err(|_| tr!("La luminosité de cet écran ne se règle pas d’ici."))?;
        let in_sig = in_sig.ok_or_else(|| tr!("La luminosité de cet écran ne se règle pas d’ici."))?;

        let in_params = unsafe { in_sig.SpawnInstance(0) }
            .map_err(|_| tr!("La luminosité de cet écran ne se règle pas d’ici."))?;

        let timeout_var = VARIANT::from(0u32);
        let level_var = VARIANT::from(percent);
        unsafe {
            in_params
                .Put(w!("Timeout"), 0, &timeout_var, 0)
                .map_err(|_| tr!("La luminosité de cet écran ne se règle pas d’ici."))?;
            in_params
                .Put(w!("Brightness"), 0, &level_var, 0)
                .map_err(|_| tr!("La luminosité de cet écran ne se règle pas d’ici."))?;
            services
                .ExecMethod(
                    &relpath,
                    &BSTR::from("WmiSetBrightness"),
                    Default::default(),
                    None,
                    &in_params,
                    None,
                    None,
                )
                .map_err(|_| tr!("La luminosité de cet écran ne se règle pas d’ici."))?;
        }
        Ok(())
    }

    fn dxva2_get_brightness() -> Option<u8> {
        unsafe {
            let hmon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
            let mut count = 0u32;
            if GetNumberOfPhysicalMonitorsFromHMONITOR(hmon, &mut count).is_err() || count == 0 {
                return None;
            }
            let mut mons = vec![PHYSICAL_MONITOR::default(); count as usize];
            if GetPhysicalMonitorsFromHMONITOR(hmon, &mut mons).is_err() {
                return None;
            }
            let mut min = 0u32;
            let mut cur = 0u32;
            let mut max = 0u32;
            let ok = GetMonitorBrightness(mons[0].hPhysicalMonitor, &mut min, &mut cur, &mut max) != 0;
            let _ = DestroyPhysicalMonitors(&mons);
            if !ok || max <= min {
                return None;
            }
            let pct = ((cur.saturating_sub(min) as f64 / (max - min) as f64) * 100.0).round();
            Some(pct.clamp(0.0, 100.0) as u8)
        }
    }

    fn dxva2_set_brightness(percent: u8) -> Result<(), String> {
        unsafe {
            let hmon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
            let mut count = 0u32;
            GetNumberOfPhysicalMonitorsFromHMONITOR(hmon, &mut count)
                .map_err(|_| tr!("La luminosité de cet écran ne se règle pas d’ici."))?;
            if count == 0 {
                return Err(tr!("La luminosité de cet écran ne se règle pas d’ici."));
            }
            let mut mons = vec![PHYSICAL_MONITOR::default(); count as usize];
            GetPhysicalMonitorsFromHMONITOR(hmon, &mut mons)
                .map_err(|_| tr!("La luminosité de cet écran ne se règle pas d’ici."))?;
            let mut min = 0u32;
            let mut cur = 0u32;
            let mut max = 0u32;
            let res = if GetMonitorBrightness(mons[0].hPhysicalMonitor, &mut min, &mut cur, &mut max) != 0
                && max > min
            {
                let target = min + (((max - min) as f64 * (percent as f64 / 100.0)).round() as u32);
                if SetMonitorBrightness(mons[0].hPhysicalMonitor, target.clamp(min, max)) != 0 {
                    Ok(())
                } else {
                    Err(tr!("La luminosité de cet écran ne se règle pas d’ici."))
                }
            } else {
                Err(tr!("La luminosité de cet écran ne se règle pas d’ici."))
            };
            let _ = DestroyPhysicalMonitors(&mons);
            res
        }
    }

    pub fn get_brightness() -> BrightnessState {
        if let Some(pct) = wmi_get_brightness().or_else(dxva2_get_brightness) {
            BrightnessState {
                supported: true,
                percent: pct,
            }
        } else {
            BrightnessState {
                supported: false,
                percent: 100,
            }
        }
    }

    pub fn set_brightness(percent: u8) -> Result<BrightnessState, String> {
        if wmi_set_brightness(percent).is_ok() || dxva2_set_brightness(percent).is_ok() {
            Ok(BrightnessState {
                supported: true,
                percent,
            })
        } else {
            Err(tr!("La luminosité de cet écran ne se règle pas d’ici."))
        }
    }
}

#[cfg(not(windows))]
mod native {
    use super::*;

    pub fn battery() -> SystemBattery {
        SystemBattery::default()
    }
    pub fn get_brightness() -> BrightnessState {
        BrightnessState {
            supported: false,
            percent: 100,
        }
    }
    pub fn set_brightness(_percent: u8) -> Result<BrightnessState, String> {
        Err(tr!("La luminosité de cet écran ne se règle pas d’ici."))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamps_brightness_to_safe_visible_range() {
        assert_eq!(clamp_brightness(0), MIN_BRIGHTNESS);
        assert_eq!(clamp_brightness(3), MIN_BRIGHTNESS);
        assert_eq!(clamp_brightness(50), 50);
        assert_eq!(clamp_brightness(100), 100);
        assert_eq!(clamp_brightness(250), 100);
    }

    #[test]
    fn battery_query_returns_sane_values() {
        let bat = battery();
        assert!(bat.percent <= 100);
        if !bat.present {
            assert_eq!(bat.remaining_minutes, None);
        }
    }
}
