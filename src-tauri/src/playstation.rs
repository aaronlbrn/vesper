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
    /// One of four levels, not a measure: Xbox controllers say no more
    pub rough: bool,
}

impl PadBattery {
    /// Same words as the interface (`batteryText`).
    pub fn text(&self) -> String {
        let percent = self.percent;
        match percent {
            _ if !self.rough && self.charging => tr!("{percent} % (en charge)", percent),
            _ if !self.rough => tr!("{percent} %", percent),
            81.. => tr!("batterie pleine"),
            31..=80 => tr!("batterie moyenne"),
            11..=30 => tr!("batterie faible"),
            _ => tr!("batterie presque vide"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Model {
    DualSense,
    DualShock4,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Transport {
    Usb,
    Bluetooth,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ActivePadInfo {
    pub(crate) path: String,
    pub(crate) model: Model,
    pub(crate) transport: Transport,
    pub(crate) output_report_len: usize,
}

fn normalize_u8_axis(v: u8) -> f32 {
    if v >= 128 {
        f32::from(v - 128) / 127.0
    } else {
        -(f32::from(128 - v) / 128.0)
    }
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
    // (offset of the four stick bytes, offset of the three button bytes, offset of L2/R2 analog bytes)
    let (sticks, buttons, triggers) = match (model, *report.first()?) {
        (Model::DualSense, 0x01) if max_len == USB_REPORT_LEN => (1, 8, 5),
        (Model::DualSense, 0x31) => (2, 9, 6),
        (Model::DualShock4, 0x11) => (3, 7, 10),
        // Compact report used over Bluetooth until an application asks for the full one, and DS4 over USB
        (_, 0x01) => (1, 5, 8),
        _ => return None,
    };
    let [x, y, rx, ry] = *report.get(sticks..sticks + 4)? else {
        return None;
    };
    let [face, shoulder, system] = *report.get(buttons..buttons + 3)? else {
        return None;
    };
    let lt = report
        .get(triggers)
        .map(|&v| f32::from(v) / 255.0)
        .unwrap_or_else(|| if shoulder & 0x04 != 0 { 1.0 } else { 0.0 });
    let rt = report
        .get(triggers + 1)
        .map(|&v| f32::from(v) / 255.0)
        .unwrap_or_else(|| if shoulder & 0x08 != 0 { 1.0 } else { 0.0 });
    // 0 = up, then clockwise; 8 = released
    let hat = face & 0x0F;
    let dpad_up = matches!(hat, 7 | 0 | 1);
    let dpad_right = matches!(hat, 1..=3);
    let dpad_down = matches!(hat, 3..=5);
    let dpad_left = matches!(hat, 5..=7);

    Some(PadButtons {
        connected: true,
        brand: "playstation",
        up: dpad_up || y < 60,
        right: dpad_right || x > 196,
        down: dpad_down || y > 196,
        left: dpad_left || x < 60,
        dpad_up,
        dpad_right,
        dpad_down,
        dpad_left,
        west: face & 0x10 != 0,
        confirm: face & 0x20 != 0,
        cancel: face & 0x40 != 0,
        north: face & 0x80 != 0,
        lb: shoulder & 0x01 != 0,
        rb: shoulder & 0x02 != 0,
        create: shoulder & 0x10 != 0,
        menu: shoulder & 0x20 != 0,
        guide: system & 0x01 != 0,
        l3: shoulder & 0x40 != 0,
        r3: shoulder & 0x80 != 0,
        touchpad: Some(system & 0x02 != 0),
        // The compact report counts there instead
        mute: (model == Model::DualSense && buttons != 5).then_some(system & 0x04 != 0),
        lx: normalize_u8_axis(x),
        ly: -normalize_u8_axis(y),
        rx: normalize_u8_axis(rx),
        ry: -normalize_u8_axis(ry),
        lt,
        rt,
    })
}

/// Vibration or the light bar switches a Bluetooth DualSense to its full report, until it is turned off.
/// Chromium decodes that one for the DualShock 4 only: browsers, and apps made with them, see a
/// controller that never moves.
fn browsers_miss(model: Model, report: &[u8]) -> bool {
    model == Model::DualSense && report.first() == Some(&0x31)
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
            rough: false,
        }),
        0x1 => Some(PadBattery {
            percent: (level * 10 + 5).min(100),
            charging: true,
            rough: false,
        }),
        0x2 => Some(PadBattery {
            percent: 100,
            charging: false,
            rough: false,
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
            rough: false,
        }),
        (true, 0..=10) => Some(PadBattery {
            percent: (level * 10 + 5).min(100),
            charging: true,
            rough: false,
        }),
        (true, 11) => Some(PadBattery {
            percent: 100,
            charging: false,
            rough: false,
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

fn select_active_pad(
    pads: impl IntoIterator<Item = (u64, ActivePadInfo)>,
) -> Option<ActivePadInfo> {
    pads.into_iter()
        .max_by_key(|(last_input, _)| *last_input)
        .map(|(_, info)| info)
}

impl Model {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::DualSense => "DualSense",
            Self::DualShock4 => "DualShock 4",
        }
    }
}

/// One controller among those connected
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct KnownPad {
    pub(crate) id: String,
    pub(crate) model: Model,
    pub(crate) transport: Transport,
    pub(crate) battery: Option<PadBattery>,
}

#[cfg(windows)]
pub use reader::battery;
#[cfg(windows)]
pub(crate) use reader::{active_pad, known_pads, connected, poll, poll_missed_by_browsers, start, turn_off, watch_closely};

#[cfg(not(windows))]
pub(crate) fn poll_missed_by_browsers() -> PadButtons {
    PadButtons::default()
}

#[cfg(not(windows))]
pub(crate) fn watch_closely() {}

#[cfg(not(windows))]
pub(crate) fn active_pad() -> Option<ActivePadInfo> {
    None
}

#[cfg(not(windows))]
pub(crate) fn known_pads() -> Vec<KnownPad> {
    Vec::new()
}

#[cfg(not(windows))]
pub(crate) fn connected() -> usize {
    0
}

#[cfg(not(windows))]
pub(crate) fn turn_off() -> usize {
    0
}

#[cfg(not(windows))]
pub fn battery() -> Option<PadBattery> {
    None
}

/// What a batch of reports says, oldest first.
struct Batch<'a> {
    /// Everything pressed at any moment of the batch: a short press is seen like a long one
    held: PadButtons,
    /// How the controller was left
    last: PadButtons,
    last_report: &'a [u8],
}

fn read_batch(model: Model, reports: &[u8], report_len: usize) -> Option<Batch<'_>> {
    let mut batch: Option<Batch> = None;
    for report in reports.chunks(report_len.max(1)) {
        let Some(buttons) = parse_report(model, report, report_len) else { continue };
        let mut held = batch.map_or_else(PadButtons::default, |b| b.held);
        held.merge(&buttons);
        batch = Some(Batch { held, last: buttons, last_report: report });
    }
    batch
}

/// "a1b2c3d4e5f6", the serial number of a Bluetooth controller, is its address.
fn bluetooth_address(serial: &str) -> Option<u64> {
    let digits: String = serial.chars().filter(char::is_ascii_hexdigit).collect();
    (digits.len() == 12)
        .then(|| u64::from_str_radix(&digits, 16).ok())
        .flatten()
        .filter(|address| *address != 0)
}

#[cfg(windows)]
mod reader {
    use super::*;
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::{Mutex, MutexGuard, OnceLock};
    use std::thread;
    use std::time::{Duration, Instant};
    use windows::core::{Owned, PCWSTR};
    use windows::Win32::Devices::DeviceAndDriverInstallation::{
        CM_Get_Device_Interface_ListW, CM_Get_Device_Interface_List_SizeW,
        CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CR_SUCCESS,
    };
    use windows::Win32::Devices::HumanInterfaceDevice::{
        HidD_FreePreparsedData, HidD_GetAttributes, HidD_GetHidGuid, HidD_GetPreparsedData,
        HidD_GetSerialNumberString, HidD_SetNumInputBuffers, HidP_GetCaps, HIDD_ATTRIBUTES, HIDP_CAPS, HIDP_STATUS_SUCCESS, PHIDP_PREPARSED_DATA,
    };
    use windows::Win32::Foundation::{GENERIC_READ, HANDLE};
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, ReadFile, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE,
        OPEN_EXISTING,
    };

    struct PadState {
        model: Model,
        transport: Transport,
        output_report_len: usize,
        buttons: PadButtons,
        battery: Option<PadBattery>,
        last_input: u64,
        /// See `browsers_miss`
        browsers_miss_it: bool,
    }

    /// Last known state of each open controller, by HID path. Over Bluetooth a report may be sent only
    /// when something changes, so a state stays valid until the next one or the disconnection.
    static PADS: OnceLock<Mutex<HashMap<String, PadState>>> = OnceLock::new();
    static INPUT_SEQ: AtomicU64 = AtomicU64::new(0);

    /// A DualSense sends up to 800 reports per second, even when nobody touches it. Out of the menus, they are
    /// read together: the listener only looks every 45 ms.
    const UNWATCHED_PAUSE: Duration = Duration::from_millis(40);
    /// Reports kept by Windows meanwhile. Beyond, the oldest are lost.
    const KEPT_REPORTS: u32 = 64;
    static WATCHED: Mutex<Option<Instant>> = Mutex::new(None);
    /// Longer than the slowest look of those who call `watch_closely`.
    const WATCHED_FOR: Duration = Duration::from_millis(250);

    fn pads() -> MutexGuard<'static, HashMap<String, PadState>> {
        PADS.get_or_init(Default::default)
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }

    /// How many controllers answer
    pub(crate) fn connected() -> usize {
        pads().values().filter(|p| p.buttons.connected).count()
    }

    /// Combined state of every PlayStation controller; `connected` is false when none can be read.
    pub(crate) fn poll() -> PadButtons {
        let mut out = PadButtons::default();
        for pad in pads().values() {
            out.merge(&pad.buttons);
        }
        out
    }

    /// Same as `poll`, only for the controllers a Chromium page gets nothing from.
    pub(crate) fn poll_missed_by_browsers() -> PadButtons {
        let mut out = PadButtons::default();
        for pad in pads().values().filter(|pad| pad.browsers_miss_it) {
            out.merge(&pad.buttons);
        }
        out
    }

    /// Last known battery state of the active PlayStation controller, or `None` if disconnected or unknown.
    pub fn battery() -> Option<PadBattery> {
        select_active_battery(pads().values().map(|p| (p.last_input, p.battery)))
    }

    /// Every controller that answers, always in the same order.
    pub(crate) fn known_pads() -> Vec<KnownPad> {
        let mut all: Vec<KnownPad> = pads()
            .iter()
            .filter(|(_, p)| p.buttons.connected)
            .map(|(path, p)| KnownPad { id: path.clone(), model: p.model, transport: p.transport, battery: p.battery })
            .collect();
        all.sort_by(|a, b| a.id.cmp(&b.id));
        all
    }

    /// Info for the most recently used connected PlayStation controller.
    pub(crate) fn active_pad() -> Option<ActivePadInfo> {
        select_active_pad(pads().iter().map(|(path, p)| {
            (
                p.last_input,
                ActivePadInfo {
                    path: path.clone(),
                    model: p.model,
                    transport: p.transport,
                    output_report_len: p.output_report_len,
                },
            )
        }))
    }

    fn update(path: &str, change: impl FnOnce(&mut PadState)) {
        if let Some(pad) = pads().get_mut(path) {
            change(pad);
        }
    }

    /// Someone looks at the controllers closely: every report counts, as soon as it comes.
    pub(crate) fn watch_closely() {
        *WATCHED.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
    }

    fn is_watched() -> bool {
        WATCHED.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|at| at.elapsed() < WATCHED_FOR)
    }

    /// Looks for controllers in the background, with one blocking reader thread per controller.
    pub(crate) fn start() {
        thread::spawn(|| loop {
            for path in sony_hid_paths() {
                if pads().contains_key(&path) {
                    continue;
                }
                if let Some(device) = Device::open(&path) {
                    let transport = if device.report_len == USB_REPORT_LEN {
                        Transport::Usb
                    } else {
                        Transport::Bluetooth
                    };
                    let idle = PadState {
                        model: device.model,
                        transport,
                        output_report_len: device.output_report_len,
                        buttons: device.idle(),
                        battery: None,
                        last_input: 0,
                        browsers_miss_it: false,
                    };
                    pads().insert(path.clone(), idle);
                    thread::spawn(move || {
                        let mut buf = device.buffer();
                        while let Some(reports) = device.read(&mut buf) {
                            let Some(batch) = read_batch(device.model, reports, device.report_len) else {
                                continue;
                            };
                            update(&path, |pad| {
                                if batch.held.any_pressed() {
                                    pad.last_input = INPUT_SEQ.fetch_add(1, Ordering::Relaxed) + 1;
                                }
                                pad.buttons = batch.held;
                                pad.battery = parse_battery(device.model, batch.last_report, device.report_len);
                                pad.browsers_miss_it = browsers_miss(device.model, batch.last_report);
                            });
                            if !is_watched() {
                                thread::sleep(UNWATCHED_PAUSE);
                            }
                            // Over Bluetooth, the next report may only come with the next press
                            update(&path, |pad| pad.buttons = batch.last);
                        }
                        // Unplugged or switched off
                        pads().remove(&path);
                        crate::haptics::on_hid_disconnected(&path);
                    });
                }
            }
            thread::sleep(Duration::from_millis(1500));
        });
    }

    /// Cuts the Bluetooth link of every PlayStation controller, which turns them off.
    pub(crate) fn turn_off() -> usize {
        let wireless: Vec<String> = pads()
            .iter()
            .filter(|(_, p)| p.transport == Transport::Bluetooth)
            .map(|(path, _)| path.clone())
            .collect();
        wireless
            .iter()
            .filter_map(|path| Device::open(path)?.address())
            .filter(|address| disconnect(*address))
            .count()
    }

    fn disconnect(address: u64) -> bool {
        use windows::Win32::Devices::Bluetooth::{
            BluetoothFindFirstRadio, BluetoothFindRadioClose, BLUETOOTH_FIND_RADIO_PARAMS,
        };
        use windows::Win32::System::IO::DeviceIoControl;
        const IOCTL_BTH_DISCONNECT_DEVICE: u32 = 0x0041_000C;
        let params = BLUETOOTH_FIND_RADIO_PARAMS {
            dwSize: std::mem::size_of::<BLUETOOTH_FIND_RADIO_PARAMS>() as u32,
        };
        unsafe {
            // Windows drives one Bluetooth radio at a time
            let mut radio = HANDLE::default();
            let Ok(search) = BluetoothFindFirstRadio(&params, &mut radio) else {
                return false;
            };
            let radio = Owned::new(radio);
            let _ = BluetoothFindRadioClose(search);
            let mut written = 0u32;
            DeviceIoControl(
                *radio,
                IOCTL_BTH_DISCONNECT_DEVICE,
                Some(&address as *const u64 as *const _),
                std::mem::size_of::<u64>() as u32,
                None,
                0,
                Some(&mut written),
                None,
            )
            .is_ok()
        }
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
        pub(super) output_report_len: usize,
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
                // Refused, Windows keeps the last 32: enough for most controllers
                HidD_SetNumInputBuffers(*handle, KEPT_REPORTS);
                Some(Self {
                    handle,
                    model,
                    report_len: caps.InputReportByteLength as usize,
                    output_report_len: caps.OutputReportByteLength as usize,
                })
            }
        }

        fn address(&self) -> Option<u64> {
            let mut text = [0u16; 64];
            let size = std::mem::size_of_val(&text) as u32;
            let ok = unsafe { HidD_GetSerialNumberString(*self.handle, text.as_mut_ptr().cast(), size) };
            let end = text.iter().position(|c| *c == 0).unwrap_or(text.len());
            ok.then(|| bluetooth_address(&String::from_utf16_lossy(&text[..end])))
                .flatten()
        }

        fn idle(&self) -> PadButtons {
            PadButtons {
                connected: true,
                brand: "playstation",
                ..Default::default()
            }
        }

        /// Room for every report Windows may keep.
        pub(super) fn buffer(&self) -> Vec<u8> {
            vec![0u8; self.report_len * KEPT_REPORTS as usize]
        }

        /// Every report since the last time, or the next one when there is none yet. `None` once the controller
        /// is gone.
        pub(super) fn read<'a>(&self, buf: &'a mut [u8]) -> Option<&'a [u8]> {
            let mut read = 0u32;
            unsafe { ReadFile(*self.handle, Some(&mut *buf), Some(&mut read), None) }.ok()?;
            buf.get(..read as usize)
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
    fn the_serial_number_is_the_address() {
        assert_eq!(bluetooth_address("a1b2c3d4e5f6"), Some(0xa1b2_c3d4_e5f6));
        assert_eq!(bluetooth_address("A1:B2:C3:D4:E5:F6"), Some(0xa1b2_c3d4_e5f6));
        assert_eq!(bluetooth_address(""), None);
        assert_eq!(bluetooth_address("000000000000"), None);
    }

    #[test]
    fn browsers_only_miss_a_dualsense_in_its_full_bluetooth_report() {
        assert!(browsers_miss(Model::DualSense, &[0x31, 0]));
        assert!(!browsers_miss(Model::DualSense, &[0x01, 0]));
        assert!(!browsers_miss(Model::DualShock4, &[0x11, 0]));
        assert!(!browsers_miss(Model::DualSense, &[]));
    }

    #[test]
    fn reads_the_same_buttons_from_every_report_format() {
        // Cross + D-pad right, R1 + Options, PS
        let b = [0x22, 0x22, 0x01];
        for (name, model, max_len, r) in [
            (
                "DualSense USB",
                Model::DualSense,
                64,
                report(64, 0x01, 1, 8, b),
            ),
            (
                "DualSense BT",
                Model::DualSense,
                78,
                report(78, 0x31, 2, 9, b),
            ),
            (
                "DualSense BT compact",
                Model::DualSense,
                78,
                report(78, 0x01, 1, 5, b),
            ),
            (
                "DualSense BT compact, 10 bytes",
                Model::DualSense,
                78,
                report(10, 0x01, 1, 5, b),
            ),
            (
                "DualShock 4 USB",
                Model::DualShock4,
                64,
                report(64, 0x01, 1, 5, b),
            ),
            (
                "DualShock 4 BT",
                Model::DualShock4,
                547,
                report(78, 0x11, 3, 7, b),
            ),
        ] {
            let p = parse_report(model, &r, max_len).expect(name);
            assert!(p.confirm && p.right && p.rb && p.menu && p.guide, "{name}");
            assert!(!p.cancel && !p.west && !p.north && !p.lb, "{name}");
            assert!(!p.left && !p.up && !p.down, "{name}");
            assert_eq!(p.brand, "playstation");
        }
    }

    #[test]
    fn a_short_press_inside_a_batch_is_seen_then_let_go() {
        let at_rest = report(78, 0x31, 2, 9, [8, 0, 0]);
        let ps = report(78, 0x31, 2, 9, [8, 0, 1]);
        let batch = |reports: &[&Vec<u8>]| {
            let bytes: Vec<u8> = reports.iter().flat_map(|r| r.iter().copied()).collect();
            read_batch(Model::DualSense, &bytes, 78).map(|b| (b.held.guide, b.last.guide))
        };
        assert_eq!(batch(&[&at_rest, &at_rest]), Some((false, false)));
        assert_eq!(batch(&[&at_rest, &ps, &at_rest]), Some((true, false)), "pressed and let go between two looks");
        assert_eq!(batch(&[&at_rest, &ps]), Some((true, true)), "still held");
        assert_eq!(batch(&[&ps, &at_rest]), Some((true, false)));
        let unknown = report(78, 0x05, 2, 9, [8, 0, 1]);
        assert_eq!(batch(&[&ps, &unknown]), Some((true, true)), "a report about something else changes nothing");
        assert_eq!(batch(&[&unknown]), None);
        assert_eq!(batch(&[]), None);
    }

    #[test]
    fn a_compact_report_alone_is_a_batch() {
        let compact = report(10, 0x01, 1, 5, [8, 0, 1]);
        let batch = read_batch(Model::DualSense, &compact, 78).unwrap();
        assert!(batch.last.guide);
        assert_eq!(batch.last_report.len(), 10);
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
        assert!(!p.dpad_left && !p.dpad_down && !p.dpad_right && !p.dpad_up);
        assert_eq!(p.lx, -1.0);
        assert_eq!(p.ly, -1.0);
    }

    #[test]
    fn parses_create_analog_sticks_and_triggers_for_all_formats() {
        struct ReportCase {
            name: &'static str,
            model: Model,
            len: usize,
            max_len: usize,
            id: u8,
            sticks: usize,
            buttons: usize,
            triggers: usize,
        }

        // Create (0x10) distinct from Options (0x20), D-pad up (0x00)
        let b = [0x00, 0x10, 0x00];
        let cases = [
            ReportCase {
                name: "DualSense USB",
                model: Model::DualSense,
                len: 64,
                max_len: 64,
                id: 0x01,
                sticks: 1,
                buttons: 8,
                triggers: 5,
            },
            ReportCase {
                name: "DualSense BT",
                model: Model::DualSense,
                len: 78,
                max_len: 78,
                id: 0x31,
                sticks: 2,
                buttons: 9,
                triggers: 6,
            },
            ReportCase {
                name: "DualSense BT compact",
                model: Model::DualSense,
                len: 10,
                max_len: 78,
                id: 0x01,
                sticks: 1,
                buttons: 5,
                triggers: 8,
            },
            ReportCase {
                name: "DualShock 4 USB",
                model: Model::DualShock4,
                len: 64,
                max_len: 64,
                id: 0x01,
                sticks: 1,
                buttons: 5,
                triggers: 8,
            },
            ReportCase {
                name: "DualShock 4 BT",
                model: Model::DualShock4,
                len: 78,
                max_len: 547,
                id: 0x11,
                sticks: 3,
                buttons: 7,
                triggers: 10,
            },
        ];
        for c in cases {
            let name = c.name;
            let mut r = report(c.len, c.id, c.sticks, c.buttons, b);
            r[c.sticks] = 255; // lx = +1.0
            r[c.sticks + 1] = 0; // ly = +1.0 (up)
            r[c.sticks + 2] = 0; // rx = -1.0
            r[c.sticks + 3] = 255; // ry = -1.0 (down)
            r[c.triggers] = 204; // lt ~= 0.8
            r[c.triggers + 1] = 51; // rt ~= 0.2

            let p = parse_report(c.model, &r, c.max_len).expect(name);
            assert!(p.create && !p.menu, "{name}");
            assert!(
                p.dpad_up && !p.dpad_down && !p.dpad_left && !p.dpad_right,
                "{name}"
            );
            assert!((p.lx - 1.0).abs() < 1e-5, "{name}");
            assert!((p.ly - 1.0).abs() < 1e-5, "{name}");
            assert!((p.rx + 1.0).abs() < 1e-5, "{name}");
            assert!((p.ry + 1.0).abs() < 1e-5, "{name}");
            assert!((p.lt - 0.8).abs() < 0.01, "{name}");
            assert!((p.rt - 0.2).abs() < 0.01, "{name}");
        }
    }

    #[test]
    fn reads_the_stick_clicks() {
        let left = report(64, 0x01, 1, 8, [0x08, 0x40, 0x00]);
        let p = parse_report(Model::DualSense, &left, 64).unwrap();
        assert!(p.l3 && !p.r3);
        let right = report(78, 0x31, 2, 9, [0x08, 0x80, 0x00]);
        let p = parse_report(Model::DualSense, &right, 78).unwrap();
        assert!(p.r3 && !p.l3);
    }

    #[test]
    fn reads_the_touchpad_and_the_mute_button_where_they_are_told() {
        let full = report(64, 0x01, 1, 8, [0x08, 0, 0x06]);
        let p = parse_report(Model::DualSense, &full, 64).unwrap();
        assert_eq!((p.touchpad, p.mute), (Some(true), Some(true)));
        // Over Bluetooth, the compact report has a counter in place of the mute button
        let compact = report(10, 0x01, 1, 5, [0x08, 0, 0x04]);
        let p = parse_report(Model::DualSense, &compact, 78).unwrap();
        assert_eq!((p.touchpad, p.mute), (Some(false), None));
        let old = report(64, 0x01, 1, 5, [0x08, 0, 0x06]);
        let p = parse_report(Model::DualShock4, &old, 64).unwrap();
        assert_eq!((p.touchpad, p.mute), (Some(true), None));
    }

    #[test]
    fn picks_active_pad_by_latest_input() {
        let usb = ActivePadInfo {
            path: "usb".to_string(),
            model: Model::DualSense,
            transport: Transport::Usb,
            output_report_len: 48,
        };
        let bt = ActivePadInfo {
            path: "bt".to_string(),
            model: Model::DualShock4,
            transport: Transport::Bluetooth,
            output_report_len: 78,
        };
        assert_eq!(select_active_pad([]), None);
        assert_eq!(
            select_active_pad([(1, usb.clone()), (5, bt.clone())]),
            Some(bt)
        );
        assert_eq!(
            select_active_pad([
                (9, usb.clone()),
                (
                    5,
                    ActivePadInfo {
                        path: "bt".to_string(),
                        model: Model::DualShock4,
                        transport: Transport::Bluetooth,
                        output_report_len: 78
                    }
                )
            ]),
            Some(usb)
        );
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
                charging: false,
                rough: false,
            })
        );
        usb[53] = 0x10; // charging, level 0 -> 5%
        assert_eq!(
            parse_battery(Model::DualSense, &usb, 64),
            Some(PadBattery {
                percent: 5,
                charging: true,
                rough: false,
            })
        );
        usb[53] = 0x1A; // charging, level 10 -> 100%
        assert_eq!(
            parse_battery(Model::DualSense, &usb, 64),
            Some(PadBattery {
                percent: 100,
                charging: true,
                rough: false,
            })
        );
        usb[53] = 0x20; // full -> 100%, not charging
        assert_eq!(
            parse_battery(Model::DualSense, &usb, 64),
            Some(PadBattery {
                percent: 100,
                charging: false,
                rough: false,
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
                charging: false,
                rough: false,
            })
        );
        bt[54] = 0x13; // charging, level 3 -> 35%
        assert_eq!(
            parse_battery(Model::DualSense, &bt, 78),
            Some(PadBattery {
                percent: 35,
                charging: true,
                rough: false,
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
                charging: false,
                rough: false,
            })
        );
        usb[30] = 0x0A; // no cable, level 10 -> 100%
        assert_eq!(
            parse_battery(Model::DualShock4, &usb, 64),
            Some(PadBattery {
                percent: 100,
                charging: false,
                rough: false,
            })
        );
        usb[30] = 0x14; // cable connected (bit 4), level 4 -> 45% charging
        assert_eq!(
            parse_battery(Model::DualShock4, &usb, 64),
            Some(PadBattery {
                percent: 45,
                charging: true,
                rough: false,
            })
        );
        usb[30] = 0x1B; // cable connected, level 11 -> full
        assert_eq!(
            parse_battery(Model::DualShock4, &usb, 64),
            Some(PadBattery {
                percent: 100,
                charging: false,
                rough: false,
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
                charging: false,
                rough: false,
            })
        );
        bt[32] = 0x12; // cable connected, level 2 -> 25% charging
        assert_eq!(
            parse_battery(Model::DualShock4, &bt, 547),
            Some(PadBattery {
                percent: 25,
                charging: true,
                rough: false,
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
            rough: false,
        };
        let b = PadBattery {
            percent: 25,
            charging: true,
            rough: false,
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
                let mut buf = device.buffer();
                // First the reports one after the other, then what 40 ms of absence leave
                for pause in [0u64, 40] {
                    let (start, mut reads, mut reports, mut most, mut uneven) = (std::time::Instant::now(), 0, 0, 0, 0);
                    let mut last = None;
                    while start.elapsed() < std::time::Duration::from_secs(4) {
                        let Some(bytes) = device.read(&mut buf) else { return };
                        let count = bytes.len().div_ceil(device.report_len);
                        (reads, reports, most) = (reads + 1, reports + count, most.max(count));
                        uneven += usize::from(bytes.len() % device.report_len != 0);
                        let known = bytes.chunks(device.report_len).filter(|r| r[0] == bytes[0]).count();
                        assert_eq!(known, count, "each report starts where the one before ends");
                        last = read_batch(device.model, bytes, device.report_len).map(|b| (b.last, b.last_report[0]));
                        std::thread::sleep(std::time::Duration::from_millis(pause));
                    }
                    let _ = tx.send(format!(
                        "pause {pause} ms: {reads} reads, {reports} reports, at most {most} at once, {uneven} uneven\n{last:?}"
                    ));
                }
            });
            while let Ok(line) = rx.recv_timeout(std::time::Duration::from_secs(10)) {
                println!("{line}");
            }
        }
    }
}
