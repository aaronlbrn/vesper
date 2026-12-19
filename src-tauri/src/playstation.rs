//! Direct HID reading of PlayStation controllers (DualSense, DualSense Edge, DualShock 4), USB and Bluetooth.
//!
//! XInput does not know these controllers, and Windows.Gaming.Input may list them without delivering
//! anything while Vesper is in the background. HID reports arrive in every case, PS button included.
//! Devices are opened read-only and shared, and never reconfigured: games keep seeing them as usual.

use crate::gamepad::PadButtons;

const VENDOR_SONY: u16 = 0x054C;
const USB_REPORT_LEN: usize = 64;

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

#[cfg(windows)]
pub(crate) use reader::{poll, start};

#[cfg(windows)]
mod reader {
    use super::*;
    use std::collections::HashMap;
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

    /// Last known buttons of each open controller, by HID path. Over Bluetooth a report may be sent only
    /// when something changes, so a state stays valid until the next one or the disconnection.
    static PADS: OnceLock<Mutex<HashMap<String, PadButtons>>> = OnceLock::new();

    fn pads() -> MutexGuard<'static, HashMap<String, PadButtons>> {
        PADS.get_or_init(Default::default)
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }

    /// Combined state of every PlayStation controller; `connected` is false when none can be read.
    pub(crate) fn poll() -> PadButtons {
        let mut out = PadButtons::default();
        for pad in pads().values() {
            out.merge(pad);
        }
        out
    }

    /// Looks for controllers in the background, with one blocking reader thread per controller.
    pub(crate) fn start() {
        thread::spawn(|| loop {
            for path in sony_hid_paths() {
                if pads().contains_key(&path) {
                    continue;
                }
                if let Some(device) = Device::open(&path) {
                    pads().insert(path.clone(), device.idle());
                    thread::spawn(move || {
                        while let Some(report) = device.read() {
                            if let Some(state) =
                                parse_report(device.model, &report, device.report_len)
                            {
                                pads().insert(path.clone(), state);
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
