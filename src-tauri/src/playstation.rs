//! Direct HID reading of PlayStation controllers (DualSense, DualSense Edge, DualShock 4), USB and Bluetooth.
//!
//! XInput does not know these controllers, and Windows.Gaming.Input may list them without delivering
//! anything while Vesper is in the background. HID reports arrive in every case, PS button included.
//! Devices are opened read-only and shared, and never reconfigured: games keep seeing them as usual.

use crate::gamepad::PadButtons;
use serde::Serialize;

const VENDOR_SONY: u16 = 0x054C;
const USB_REPORT_LEN: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct PadBattery {
    pub percent: u8,
    pub charging: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Model {
    DualSense,
    DualShock4,
}

fn model_for(vendor: u16, product: u16) -> Option<Model> {
    match (vendor, product) {
        (VENDOR_SONY, 0x0CE6 | 0x0DF2) => Some(Model::DualSense),
        (VENDOR_SONY, 0x05C4 | 0x09CC | 0x0BA0) => Some(Model::DualShock4),
        _ => None,
    }
}

/// `max_len` is the input report length declared by the device: 64 over USB, larger over Bluetooth.
/// Returns `None` for reports that do not describe the buttons.
fn parse_report(model: Model, report: &[u8], max_len: usize) -> Option<PadButtons> {
    // (offset of the sticks, offset of the three button bytes)
    let (sticks, buttons) = match (model, *report.first()?) {
        (Model::DualSense, 0x01) if max_len == USB_REPORT_LEN => (1, 8),
        (Model::DualSense, 0x31) => (2, 9),
        (Model::DualShock4, 0x11) => (3, 7),
        // Compact report used over Bluetooth until an application asks for the full one, and DS4 over USB
        (_, 0x01) => (1, 5),
        _ => return None,
    };
    let (x, y) = (*report.get(sticks)?, *report.get(sticks + 1)?);
    let [face, shoulder, system] = *report.get(buttons..buttons + 3)? else {
        return None;
    };
    // 0 = up, then clockwise; 8 = released
    let hat = face & 0x0F;

    Some(PadButtons {
        connected: true,
        brand: "playstation",
        up: matches!(hat, 7 | 0 | 1) || y < 60,
        right: matches!(hat, 1..=3) || x > 196,
        down: matches!(hat, 3..=5) || y > 196,
        left: matches!(hat, 5..=7) || x < 60,
        west: face & 0x10 != 0,
        confirm: face & 0x20 != 0,
        cancel: face & 0x40 != 0,
        north: face & 0x80 != 0,
        lb: shoulder & 0x01 != 0,
        rb: shoulder & 0x02 != 0,
        menu: shoulder & 0x30 != 0,
        guide: system & 0x01 != 0,
    })
}

/// Decodes battery level and charging state from full HID input reports.
/// Offsets and bitfields follow Linux `drivers/hid/hid-playstation.c`.
/// Compact Bluetooth `0x01` reports carry no battery byte and return `None`.
fn parse_battery(model: Model, report: &[u8], max_len: usize) -> Option<PadBattery> {
    match (model, *report.first()?) {
        // DualSense USB (0x01, 64 B): status[0] is at 1 + 52 = 53
        (Model::DualSense, 0x01) if max_len == USB_REPORT_LEN => {
            decode_dualsense_battery(*report.get(53)?)
        }
        // DualSense BT full (0x31): status[0] is at 2 + 52 = 54
        (Model::DualSense, 0x31) => decode_dualsense_battery(*report.get(54)?),
        // DualShock 4 USB (0x01, 64 B): status[0] is at 1 + 29 = 30
        (Model::DualShock4, 0x01) if max_len == USB_REPORT_LEN => {
            decode_dualshock4_battery(*report.get(30)?)
        }
        // DualShock 4 BT full (0x11): status[0] is at 3 + 29 = 32
        (Model::DualShock4, 0x11) => decode_dualshock4_battery(*report.get(32)?),
        _ => None,
    }
}

fn decode_dualsense_battery(status0: u8) -> Option<PadBattery> {
    let level = status0 & 0x0F;
    match status0 >> 4 {
        0x0 => Some(PadBattery {
            percent: (level * 10 + 5).min(100),
            charging: false,
        }),
        0x1 => Some(PadBattery {
            percent: (level * 10 + 5).min(100),
            charging: true,
        }),
        0x2 => Some(PadBattery {
            percent: 100,
            charging: false,
        }),
        _ => None,
    }
}

fn decode_dualshock4_battery(status0: u8) -> Option<PadBattery> {
    let cable = status0 & 0x10 != 0;
    let level = status0 & 0x0F;
    match (cable, level) {
        (false, 0..=10) => Some(PadBattery {
            percent: (level * 10 + 5).min(100),
            charging: false,
        }),
        (true, 0..=10) => Some(PadBattery {
            percent: (level * 10 + 5).min(100),
            charging: true,
        }),
        (true, 11) => Some(PadBattery {
            percent: 100,
            charging: false,
        }),
        _ => None,
    }
}

fn select_active_battery(
    pads: impl IntoIterator<Item = (u64, Option<PadBattery>)>,
) -> Option<PadBattery> {
    pads.into_iter()
        .max_by_key(|&(last_input, battery)| (last_input, battery.is_some()))
        .and_then(|(_, battery)| battery)
}

#[cfg(windows)]
pub(crate) use reader::{poll, start};
#[cfg(windows)]
pub use reader::battery;

#[cfg(not(windows))]
pub fn battery() -> Option<PadBattery> {
    None
}

#[cfg(windows)]
mod reader {
    use super::*;
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::{Mutex, MutexGuard, OnceLock};
    use std::thread;
    use std::time::Duration;
    use windows::core::{Owned, PCWSTR};
    use windows::Win32::Devices::DeviceAndDriverInstallation::{
        CM_Get_Device_Interface_ListW, CM_Get_Device_Interface_List_SizeW,
        CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CR_SUCCESS,
    };
    use windows::Win32::Devices::HumanInterfaceDevice::{
        HidD_FreePreparsedData, HidD_GetAttributes, HidD_GetHidGuid, HidD_GetPreparsedData,
        HidP_GetCaps, HIDD_ATTRIBUTES, HIDP_CAPS, HIDP_STATUS_SUCCESS, PHIDP_PREPARSED_DATA,
    };
    use windows::Win32::Foundation::{GENERIC_READ, HANDLE};
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, ReadFile, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE,
        OPEN_EXISTING,
    };

    struct PadState {
        buttons: PadButtons,
        battery: Option<PadBattery>,
        last_input: u64,
    }

    /// Last known state of each open controller, by HID path. Over Bluetooth a report may be sent only
    /// when something changes, so a state stays valid until the next one or the disconnection.
    static PADS: OnceLock<Mutex<HashMap<String, PadState>>> = OnceLock::new();
    static INPUT_SEQ: AtomicU64 = AtomicU64::new(0);

    fn pads() -> MutexGuard<'static, HashMap<String, PadState>> {
        PADS.get_or_init(Default::default)
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }

    /// Combined state of every PlayStation controller; `connected` is false when none can be read.
    pub(crate) fn poll() -> PadButtons {
        let mut out = PadButtons::default();
        for pad in pads().values() {
            out.merge(&pad.buttons);
        }
        out
    }

    /// Last known battery state of the active PlayStation controller, or `None` if disconnected or unknown.
    pub fn battery() -> Option<PadBattery> {
        select_active_battery(pads().values().map(|p| (p.last_input, p.battery)))
    }

    /// Looks for controllers in the background, with one blocking reader thread per controller.
    pub(crate) fn start() {
        thread::spawn(|| loop {
            for path in sony_hid_paths() {
                if pads().contains_key(&path) {
                    continue;
                }
                if let Some(device) = Device::open(&path) {
                    let idle = PadState {
                        buttons: device.idle(),
                        battery: None,
                        last_input: 0,
                    };
                    pads().insert(path.clone(), idle);
                    thread::spawn(move || {
                        while let Some(report) = device.read() {
                            if let Some(buttons) =
                                parse_report(device.model, &report, device.report_len)
                            {
                                let bat = parse_battery(device.model, &report, device.report_len);
                                let pressed = buttons.any_pressed();
                                let mut guard = pads();
                                if let Some(entry) = guard.get_mut(&path) {
                                    entry.buttons = buttons;
                                    entry.battery = bat;
                                    if pressed {
                                        entry.last_input =
                                            INPUT_SEQ.fetch_add(1, Ordering::Relaxed) + 1;
                                    }
                                }
                            }
                        }
                        // Unplugged or switched off
                        pads().remove(&path);
                    });
                }
            }
            thread::sleep(Duration::from_millis(1500));
        });
    }

    pub(super) fn sony_hid_paths() -> Vec<String> {
        unsafe {
            let hid = HidD_GetHidGuid();
            let flags = CM_GET_DEVICE_INTERFACE_LIST_PRESENT;
            let mut len = 0u32;
            if CM_Get_Device_Interface_List_SizeW(&mut len, &hid, PCWSTR::null(), flags)
                != CR_SUCCESS
            {
                return Vec::new();
            }
            let mut buf = vec![0u16; len as usize];
            if CM_Get_Device_Interface_ListW(&hid, PCWSTR::null(), &mut buf, flags) != CR_SUCCESS {
                return Vec::new();
            }
            buf.split(|&c| c == 0)
                .map(String::from_utf16_lossy)
                // "vid_054c" over USB, "vid&0002054c" over Bluetooth
                .filter(|p| p.to_ascii_lowercase().contains("054c"))
                .collect()
        }
    }

    pub(super) struct Device {
        handle: Owned<HANDLE>,
        pub(super) model: Model,
        pub(super) report_len: usize,
    }

    // The handle is only ever used by the reader thread it is moved to.
    unsafe impl Send for Device {}

    impl Device {
        pub(super) fn open(path: &str) -> Option<Self> {
            let path_w: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
            unsafe {
                let handle = Owned::new(
                    CreateFileW(
                        PCWSTR(path_w.as_ptr()),
                        GENERIC_READ.0,
                        FILE_SHARE_READ | FILE_SHARE_WRITE,
                        None,
                        OPEN_EXISTING,
                        FILE_FLAGS_AND_ATTRIBUTES(0),
                        None,
                    )
                    .ok()?,
                );
                let mut attrs = HIDD_ATTRIBUTES {
                    Size: std::mem::size_of::<HIDD_ATTRIBUTES>() as u32,
                    ..Default::default()
                };
                if !HidD_GetAttributes(*handle, &mut attrs) {
                    return None;
                }
                let model = model_for(attrs.VendorID, attrs.ProductID)?;

                let mut data = PHIDP_PREPARSED_DATA::default();
                if !HidD_GetPreparsedData(*handle, &mut data) {
                    return None;
                }
                let mut caps = HIDP_CAPS::default();
                let status = HidP_GetCaps(data, &mut caps);
                HidD_FreePreparsedData(data);
                // Generic desktop / gamepad
                if status != HIDP_STATUS_SUCCESS || (caps.UsagePage, caps.Usage) != (1, 5) {
                    return None;
                }
                Some(Self {
                    handle,
                    model,
                    report_len: caps.InputReportByteLength as usize,
                })
            }
        }

        fn idle(&self) -> PadButtons {
            PadButtons {
                connected: true,
                brand: "playstation",
                ..Default::default()
            }
        }

        /// Waits for the next report. `None` once the controller is gone.
        pub(super) fn read(&self) -> Option<Vec<u8>> {
            let mut buf = vec![0u8; self.report_len];
            let mut read = 0u32;
            unsafe { ReadFile(*self.handle, Some(&mut buf), Some(&mut read), None) }.ok()?;
            buf.truncate(read as usize);
            Some(buf)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(len: usize, id: u8, sticks: usize, buttons: usize, b: [u8; 3]) -> Vec<u8> {
        let mut r = vec![0u8; len];
        r[0] = id;
        r[sticks..sticks + 4].fill(128);
        r[buttons..buttons + 3].copy_from_slice(&b);
        r
    }

    #[test]
    fn reads_the_same_buttons_from_every_report_format() {
        // Cross + D-pad right, R1 + Options, PS
        let b = [0x22, 0x22, 0x01];
        for (name, model, max_len, r) in [
            ("DualSense USB", Model::DualSense, 64, report(64, 0x01, 1, 8, b)),
            ("DualSense BT", Model::DualSense, 78, report(78, 0x31, 2, 9, b)),
            ("DualSense BT compact", Model::DualSense, 78, report(78, 0x01, 1, 5, b)),
            ("DualSense BT compact, 10 bytes", Model::DualSense, 78, report(10, 0x01, 1, 5, b)),
            ("DualShock 4 USB", Model::DualShock4, 64, report(64, 0x01, 1, 5, b)),
            ("DualShock 4 BT", Model::DualShock4, 547, report(78, 0x11, 3, 7, b)),
        ] {
            let p = parse_report(model, &r, max_len).expect(name);
            assert!(p.confirm && p.right && p.rb && p.menu && p.guide, "{name}");
            assert!(!p.cancel && !p.west && !p.north && !p.lb, "{name}");
            assert!(!p.left && !p.up && !p.down, "{name}");
            assert_eq!(p.brand, "playstation");
        }
    }

    #[test]
    fn idle_controller_presses_nothing() {
        let r = report(64, 0x01, 1, 8, [0x08, 0, 0]);
        let p = parse_report(Model::DualSense, &r, 64).unwrap();
        assert!(p.connected && !p.any_pressed());
    }

    #[test]
    fn left_stick_navigates() {
        let mut r = report(64, 0x01, 1, 8, [0x08, 0, 0]);
        (r[1], r[2]) = (0, 255);
        let p = parse_report(Model::DualSense, &r, 64).unwrap();
        assert!(p.left && p.down && !p.right && !p.up);
    }

    #[test]
    fn ignores_unknown_devices_and_truncated_reports() {
        assert_eq!(model_for(0x054C, 0x0CE6), Some(Model::DualSense));
        assert_eq!(model_for(0x045E, 0x0B13), None);
        assert!(parse_report(Model::DualSense, &[], 64).is_none());
        assert!(parse_report(Model::DualSense, &[0x01, 1, 2], 64).is_none());
        assert!(parse_report(Model::DualSense, &[0x05; 64], 64).is_none());
    }

    #[test]
    fn decodes_dualsense_usb_and_bt_full_battery() {
        // DualSense USB (0x01, 64 B): status[0] at offset 53
        let mut usb = vec![0u8; 64];
        usb[0] = 0x01;
        usb[53] = 0x05; // discharging, level 5 -> 55%
        assert_eq!(
            parse_battery(Model::DualSense, &usb, 64),
            Some(PadBattery {
                percent: 55,
                charging: false
            })
        );
        usb[53] = 0x10; // charging, level 0 -> 5%
        assert_eq!(
            parse_battery(Model::DualSense, &usb, 64),
            Some(PadBattery {
                percent: 5,
                charging: true
            })
        );
        usb[53] = 0x1A; // charging, level 10 -> 100%
        assert_eq!(
            parse_battery(Model::DualSense, &usb, 64),
            Some(PadBattery {
                percent: 100,
                charging: true
            })
        );
        usb[53] = 0x20; // full -> 100%, not charging
        assert_eq!(
            parse_battery(Model::DualSense, &usb, 64),
            Some(PadBattery {
                percent: 100,
                charging: false
            })
        );
        for err in [0xA0, 0xB0, 0xF0] {
            usb[53] = err;
            assert_eq!(parse_battery(Model::DualSense, &usb, 64), None);
        }

        // DualSense BT full (0x31, 78 B): status[0] at offset 54
        let mut bt = vec![0u8; 78];
        bt[0] = 0x31;
        bt[54] = 0x08; // discharging, level 8 -> 85%
        assert_eq!(
            parse_battery(Model::DualSense, &bt, 78),
            Some(PadBattery {
                percent: 85,
                charging: false
            })
        );
        bt[54] = 0x13; // charging, level 3 -> 35%
        assert_eq!(
            parse_battery(Model::DualSense, &bt, 78),
            Some(PadBattery {
                percent: 35,
                charging: true
            })
        );
    }

    #[test]
    fn decodes_dualshock4_usb_and_bt_full_battery() {
        // DualShock 4 USB (0x01, 64 B): status[0] at offset 30
        let mut usb = vec![0u8; 64];
        usb[0] = 0x01;
        usb[30] = 0x00; // no cable, level 0 -> 5%
        assert_eq!(
            parse_battery(Model::DualShock4, &usb, 64),
            Some(PadBattery {
                percent: 5,
                charging: false
            })
        );
        usb[30] = 0x0A; // no cable, level 10 -> 100%
        assert_eq!(
            parse_battery(Model::DualShock4, &usb, 64),
            Some(PadBattery {
                percent: 100,
                charging: false
            })
        );
        usb[30] = 0x14; // cable connected (bit 4), level 4 -> 45% charging
        assert_eq!(
            parse_battery(Model::DualShock4, &usb, 64),
            Some(PadBattery {
                percent: 45,
                charging: true
            })
        );
        usb[30] = 0x1B; // cable connected, level 11 -> full
        assert_eq!(
            parse_battery(Model::DualShock4, &usb, 64),
            Some(PadBattery {
                percent: 100,
                charging: false
            })
        );
        // Errors (14, 15 with cable) and invalid unplugged level (11 without cable)
        for bad in [0x0B, 0x1E, 0x1F] {
            usb[30] = bad;
            assert_eq!(parse_battery(Model::DualShock4, &usb, 64), None);
        }

        // DualShock 4 BT full (0x11, 78 B, max_len 547): status[0] at offset 32
        let mut bt = vec![0u8; 78];
        bt[0] = 0x11;
        bt[32] = 0x07; // no cable, level 7 -> 75%
        assert_eq!(
            parse_battery(Model::DualShock4, &bt, 547),
            Some(PadBattery {
                percent: 75,
                charging: false
            })
        );
        bt[32] = 0x12; // cable connected, level 2 -> 25% charging
        assert_eq!(
            parse_battery(Model::DualShock4, &bt, 547),
            Some(PadBattery {
                percent: 25,
                charging: true
            })
        );
    }

    #[test]
    fn compact_bt_and_truncated_reports_return_no_battery() {
        // DualSense BT compact (0x01 with max_len 78)
        let mut ds_compact = vec![0xFFu8; 78];
        ds_compact[0] = 0x01;
        assert_eq!(parse_battery(Model::DualSense, &ds_compact, 78), None);
        assert_eq!(parse_battery(Model::DualSense, &ds_compact[..10], 78), None);

        // DualShock 4 BT compact (0x01 with max_len 547)
        let mut ds4_compact = vec![0xFFu8; 64];
        ds4_compact[0] = 0x01;
        assert_eq!(parse_battery(Model::DualShock4, &ds4_compact, 547), None);

        // Truncated full reports (1 byte short of the status byte)
        assert_eq!(parse_battery(Model::DualSense, &[], 64), None);
        let mut short_ds_usb = vec![0u8; 53];
        short_ds_usb[0] = 0x01;
        assert_eq!(parse_battery(Model::DualSense, &short_ds_usb, 64), None);

        let mut short_ds_bt = vec![0u8; 54];
        short_ds_bt[0] = 0x31;
        assert_eq!(parse_battery(Model::DualSense, &short_ds_bt, 78), None);

        let mut short_ds4_usb = vec![0u8; 30];
        short_ds4_usb[0] = 0x01;
        assert_eq!(parse_battery(Model::DualShock4, &short_ds4_usb, 64), None);

        let mut short_ds4_bt = vec![0u8; 32];
        short_ds4_bt[0] = 0x11;
        assert_eq!(parse_battery(Model::DualShock4, &short_ds4_bt, 547), None);
    }

    #[test]
    fn picks_battery_from_the_active_controller() {
        let a = PadBattery {
            percent: 85,
            charging: false,
        };
        let b = PadBattery {
            percent: 25,
            charging: true,
        };
        assert_eq!(select_active_battery([]), None);
        assert_eq!(select_active_battery([(0, Some(a))]), Some(a));
        assert_eq!(select_active_battery([(0, None), (0, Some(a))]), Some(a));
        assert_eq!(select_active_battery([(1, Some(a)), (2, Some(b))]), Some(b));
        assert_eq!(select_active_battery([(2, Some(a)), (1, Some(b))]), Some(a));
        assert_eq!(select_active_battery([(1, Some(a)), (2, None)]), None);
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "needs a connected PlayStation controller; read-only"]
    fn real_controller() {
        for path in reader::sony_hid_paths() {
            let Some(device) = reader::Device::open(&path) else {
                println!("not a readable gamepad: {path}");
                continue;
            };
            println!("{:?} report_len={}", device.model, device.report_len);
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                while let Some(r) = device.read() {
                    let state = parse_report(device.model, &r, device.report_len);
                    if tx.send((r, state)).is_err() {
                        break;
                    }
                }
            });
            let (mut count, mut last) = (0, None);
            let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
            while let Some(left) = end.checked_duration_since(std::time::Instant::now()) {
                let Ok(v) = rx.recv_timeout(left) else { break };
                count += 1;
                last = Some(v);
            }
            println!("{count} reports in 5 s");
            if let Some((r, state)) = last {
                println!("len={} first={:02x?}\n{state:?}", r.len(), &r[..12.min(r.len())]);
            }
        }
    }
}
