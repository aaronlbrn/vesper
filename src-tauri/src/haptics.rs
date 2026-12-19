//! Short, gentle UI haptic feedback for PlayStation (HID) and Xbox (XInput) controllers.
//!
//! Only plays while Vesper itself is in the foreground. PlayStation output reports follow
//! Linux `drivers/hid/hid-playstation.c` and set only the rumble motor bits so lightbars,
//! player LEDs, mute LEDs and adaptive triggers are never altered.

use crate::playstation::{Model, Transport};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};
use std::thread;
use std::time::Duration;

const PS_OUTPUT_CRC32_SEED: u8 = 0xA2;

const DS_OUTPUT_REPORT_USB: u8 = 0x02;
const DS_OUTPUT_REPORT_USB_SIZE: usize = 48;
const DS_OUTPUT_REPORT_BT: u8 = 0x31;
const DS_OUTPUT_REPORT_BT_SIZE: usize = 78;
const DS_OUTPUT_TAG: u8 = 0x10;
/// `DS_OUTPUT_VALID_FLAG0_COMPATIBLE_VIBRATION (0x01) | DS_OUTPUT_VALID_FLAG0_HAPTICS_SELECT (0x02)`.
const DS_VALID_FLAG0_RUMBLE_ONLY: u8 = 0x03;

const DS4_OUTPUT_REPORT_USB: u8 = 0x05;
const DS4_OUTPUT_REPORT_USB_SIZE: usize = 32;
const DS4_OUTPUT_REPORT_BT: u8 = 0x11;
const DS4_OUTPUT_REPORT_BT_SIZE: usize = 78;
/// `DS4_OUTPUT_HWCTL_HID (0x80) | DS4_OUTPUT_HWCTL_CRC32 (0x40)`.
const DS4_HWCTL_HID_CRC32: u8 = 0xC0;
/// `DS4_OUTPUT_VALID_FLAG0_MOTOR (0x01)` only (LED and blink bits remain 0).
const DS4_VALID_FLAG0_MOTOR_ONLY: u8 = 0x01;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Haptic {
    Move,
    Confirm,
    Back,
    Error,
    Success,
}

impl Haptic {
    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "move" => Some(Self::Move),
            "confirm" => Some(Self::Confirm),
            "back" => Some(Self::Back),
            "error" => Some(Self::Error),
            "success" => Some(Self::Success),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PulseStep {
    /// Low-frequency / left motor strength (0..=255).
    strong: u8,
    /// High-frequency / right motor strength (0..=255).
    weak: u8,
    /// Active pulse duration in milliseconds.
    on_ms: u64,
    /// Pause after stopping before the next step (0 if final step).
    off_ms: u64,
}

fn pattern_for(kind: Haptic) -> &'static [PulseStep] {
    match kind {
        Haptic::Move => &[PulseStep {
            strong: 0,
            weak: 40,
            on_ms: 12,
            off_ms: 0,
        }],
        Haptic::Confirm => &[PulseStep {
            strong: 30,
            weak: 95,
            on_ms: 24,
            off_ms: 0,
        }],
        Haptic::Back => &[PulseStep {
            strong: 45,
            weak: 50,
            on_ms: 20,
            off_ms: 0,
        }],
        Haptic::Error => &[
            PulseStep {
                strong: 90,
                weak: 110,
                on_ms: 35,
                off_ms: 55,
            },
            PulseStep {
                strong: 90,
                weak: 110,
                on_ms: 35,
                off_ms: 0,
            },
        ],
        Haptic::Success => &[
            PulseStep {
                strong: 20,
                weak: 65,
                on_ms: 20,
                off_ms: 40,
            },
            PulseStep {
                strong: 50,
                weak: 115,
                on_ms: 35,
                off_ms: 0,
            },
        ],
    }
}

/// Updates a running IEEE 802.3 CRC-32 state (reflected polynomial 0xEDB88320).
fn crc32_update(mut crc: u32, bytes: &[u8]) -> u32 {
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    crc
}

/// Standard IEEE 802.3 CRC-32 (used directly by tests to verify against the standard check vector).
#[cfg(test)]
fn crc32_ieee(bytes: &[u8]) -> u32 {
    !crc32_update(0xFFFF_FFFF, bytes)
}

/// IEEE 802.3 CRC-32 with a leading seed byte (0xA2 for PlayStation Bluetooth output reports).
fn crc32_with_seed(seed: u8, data: &[u8]) -> u32 {
    let crc = crc32_update(0xFFFF_FFFF, &[seed]);
    !crc32_update(crc, data)
}

/// DualSense USB output report (0x02, 48 bytes), setting only the motor bits.
fn build_dualsense_usb_report(weak: u8, strong: u8) -> [u8; DS_OUTPUT_REPORT_USB_SIZE] {
    let mut buf = [0u8; DS_OUTPUT_REPORT_USB_SIZE];
    buf[0] = DS_OUTPUT_REPORT_USB;
    buf[1] = DS_VALID_FLAG0_RUMBLE_ONLY;
    buf[2] = 0x00;
    buf[3] = weak;
    buf[4] = strong;
    buf
}

/// DualSense Bluetooth output report (0x31, 78 bytes, CRC-32 with seed 0xA2), motor bits only.
fn build_dualsense_bt_report(weak: u8, strong: u8, seq: u8) -> [u8; DS_OUTPUT_REPORT_BT_SIZE] {
    let mut buf = [0u8; DS_OUTPUT_REPORT_BT_SIZE];
    buf[0] = DS_OUTPUT_REPORT_BT;
    buf[1] = (seq & 0x0F) << 4;
    buf[2] = DS_OUTPUT_TAG;
    buf[3] = DS_VALID_FLAG0_RUMBLE_ONLY;
    buf[4] = 0x00;
    buf[5] = weak;
    buf[6] = strong;
    let crc = crc32_with_seed(PS_OUTPUT_CRC32_SEED, &buf[..74]);
    buf[74..78].copy_from_slice(&crc.to_le_bytes());
    buf
}

/// DualShock 4 USB output report (0x05, 32 bytes), motor bit only.
fn build_dualshock4_usb_report(weak: u8, strong: u8) -> [u8; DS4_OUTPUT_REPORT_USB_SIZE] {
    let mut buf = [0u8; DS4_OUTPUT_REPORT_USB_SIZE];
    buf[0] = DS4_OUTPUT_REPORT_USB;
    buf[1] = DS4_VALID_FLAG0_MOTOR_ONLY;
    buf[4] = weak;
    buf[5] = strong;
    buf
}

/// DualShock 4 Bluetooth output report (0x11, 78 bytes, CRC-32 with seed 0xA2), motor bit only.
fn build_dualshock4_bt_report(weak: u8, strong: u8) -> [u8; DS4_OUTPUT_REPORT_BT_SIZE] {
    let mut buf = [0u8; DS4_OUTPUT_REPORT_BT_SIZE];
    buf[0] = DS4_OUTPUT_REPORT_BT;
    buf[1] = DS4_HWCTL_HID_CRC32;
    buf[2] = 0x00;
    buf[3] = DS4_VALID_FLAG0_MOTOR_ONLY;
    buf[6] = weak;
    buf[7] = strong;
    let crc = crc32_with_seed(PS_OUTPUT_CRC32_SEED, &buf[..74]);
    buf[74..78].copy_from_slice(&crc.to_le_bytes());
    buf
}

/// Builds the exact HID output payload for a PlayStation controller, padded to `min_len` if Windows
/// declares a larger `OutputReportByteLength`.
fn build_ps_report(
    model: Model,
    transport: Transport,
    weak: u8,
    strong: u8,
    seq: u8,
    min_len: usize,
) -> Vec<u8> {
    let mut out = match (model, transport) {
        (Model::DualSense, Transport::Usb) => build_dualsense_usb_report(weak, strong).to_vec(),
        (Model::DualSense, Transport::Bluetooth) => {
            build_dualsense_bt_report(weak, strong, seq).to_vec()
        }
        (Model::DualShock4, Transport::Usb) => build_dualshock4_usb_report(weak, strong).to_vec(),
        (Model::DualShock4, Transport::Bluetooth) => {
            build_dualshock4_bt_report(weak, strong).to_vec()
        }
    };
    if min_len > out.len() {
        out.resize(min_len, 0);
    }
    out
}

/// Maps 0..=255 motor intensity to XInput's 0..=65535 range.
fn xinput_motor_speed(value: u8) -> u16 {
    u16::from(value) * 257
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SelectedBackend {
    PlayStation,
    Xbox,
}

/// Chooses which controller backend to rumble based on the last controller used.
fn choose_backend(
    last_brand: Option<&str>,
    has_ps: bool,
    has_xbox: bool,
) -> Option<SelectedBackend> {
    match last_brand {
        Some("playstation") => {
            if has_ps {
                Some(SelectedBackend::PlayStation)
            } else if has_xbox {
                Some(SelectedBackend::Xbox)
            } else {
                None
            }
        }
        _ => {
            if has_xbox {
                Some(SelectedBackend::Xbox)
            } else if has_ps {
                Some(SelectedBackend::PlayStation)
            } else {
                None
            }
        }
    }
}

trait RumbleSink {
    fn set_motors(&mut self, weak: u8, strong: u8) -> Result<(), ()>;
}

/// Executes a haptic pattern on `sink`, stopping early if `wait` reports an interruption
/// (replacement request, disabled, or Vesper left foreground). Always sends `(0, 0)` at the end,
/// even after a write error or interruption.
fn execute_pattern<S, W>(kind: Haptic, sink: &mut S, mut wait_for: W)
where
    S: RumbleSink,
    W: FnMut(Duration) -> bool,
{
    let steps = pattern_for(kind);
    for (idx, step) in steps.iter().enumerate() {
        if sink.set_motors(step.weak, step.strong).is_err() {
            break;
        }
        let interrupted = wait_for(Duration::from_millis(step.on_ms));
        if interrupted {
            break;
        }
        if step.off_ms > 0 && idx + 1 < steps.len() {
            if sink.set_motors(0, 0).is_err() {
                break;
            }
            if wait_for(Duration::from_millis(step.off_ms)) {
                break;
            }
        }
    }
    let _ = sink.set_motors(0, 0);
}

static ENABLED: AtomicBool = AtomicBool::new(true);

struct Mailbox {
    pending: Mutex<Option<Haptic>>,
    wake: Condvar,
}

impl Mailbox {
    fn new() -> Self {
        Self {
            pending: Mutex::new(None),
            wake: Condvar::new(),
        }
    }

    fn post(&self, kind: Haptic) {
        let mut guard = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        *guard = Some(kind);
        self.wake.notify_one();
    }

    fn clear_and_wake(&self) {
        let mut guard = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        *guard = None;
        self.wake.notify_one();
    }

    fn take_blocking(&self) -> Haptic {
        let mut guard = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if let Some(kind) = guard.take() {
                return kind;
            }
            guard = self.wake.wait(guard).unwrap_or_else(|e| e.into_inner());
        }
    }

    /// Waits up to `dur`; returns `true` if a new request arrived or haptics should stop early.
    fn wait_interruptible(&self, dur: Duration) -> bool {
        if !ENABLED.load(Ordering::Relaxed) || !crate::gamepad::is_vesper_foreground() {
            return true;
        }
        let guard = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        if guard.is_some() {
            return true;
        }
        let (guard, _) = self
            .wake
            .wait_timeout(guard, dur)
            .unwrap_or_else(|e| e.into_inner());
        guard.is_some()
            || !ENABLED.load(Ordering::Relaxed)
            || !crate::gamepad::is_vesper_foreground()
    }
}

static MAILBOX: OnceLock<Mailbox> = OnceLock::new();
static WORKER_STARTED: OnceLock<()> = OnceLock::new();

fn mailbox() -> &'static Mailbox {
    MAILBOX.get_or_init(Mailbox::new)
}

fn ensure_worker() {
    WORKER_STARTED.get_or_init(|| {
        let _ = thread::Builder::new()
            .name("vesper-haptics".to_string())
            .spawn(worker_loop);
    });
}

fn worker_loop() {
    let mb = mailbox();
    loop {
        let kind = mb.take_blocking();
        if !ENABLED.load(Ordering::Relaxed) || !crate::gamepad::is_vesper_foreground() {
            continue;
        }
        let Some(mut target) = native::resolve_target() else {
            continue;
        };
        execute_pattern(kind, &mut target, |dur| mb.wait_interruptible(dur));
    }
}

/// Enables or disables UI haptics globally.
pub fn set_enabled(enabled: bool) {
    ENABLED.store(enabled, Ordering::Relaxed);
    if !enabled {
        if let Some(mb) = MAILBOX.get() {
            mb.clear_and_wake();
        }
    }
}

pub fn is_enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

/// Queues a short haptic pulse without blocking. Newer requests replace pending ones.
/// Does nothing when haptics are disabled or Vesper is not in the foreground.
pub fn play(kind: Haptic) {
    if !ENABLED.load(Ordering::Relaxed) || !crate::gamepad::is_vesper_foreground() {
        return;
    }
    ensure_worker();
    mailbox().post(kind);
}

/// Releases any cached write handle for a disconnected PlayStation HID device.
pub(crate) fn on_hid_disconnected(path: &str) {
    native::close_writer(path);
}

#[cfg(windows)]
mod native {
    use super::*;
    use crate::playstation::ActivePadInfo;
    use std::collections::HashMap;
    use windows::core::{Owned, PCWSTR};
    use windows::Win32::Foundation::{GENERIC_WRITE, HANDLE};
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, WriteFile, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE,
        OPEN_EXISTING,
    };
    use windows::Win32::UI::Input::XboxController::{XInputSetState, XINPUT_VIBRATION};

    struct HidWriter {
        handle: Owned<HANDLE>,
        seq: u8,
    }

    // Handle is only ever used under the WRITERS mutex.
    unsafe impl Send for HidWriter {}

    impl HidWriter {
        fn open(path: &str) -> Option<Self> {
            let path_w: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
            unsafe {
                let handle = CreateFileW(
                    PCWSTR(path_w.as_ptr()),
                    GENERIC_WRITE.0,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    None,
                    OPEN_EXISTING,
                    FILE_FLAGS_AND_ATTRIBUTES(0),
                    None,
                )
                .ok()?;
                Some(Self {
                    handle: Owned::new(handle),
                    seq: 0,
                })
            }
        }

        fn next_seq(&mut self) -> u8 {
            let cur = self.seq;
            self.seq = (self.seq + 1) & 0x0F;
            cur
        }

        fn write(&self, report: &[u8]) -> Result<(), ()> {
            let mut written = 0u32;
            unsafe { WriteFile(*self.handle, Some(report), Some(&mut written), None) }
                .map_err(|_| ())
        }
    }

    static WRITERS: OnceLock<Mutex<HashMap<String, HidWriter>>> = OnceLock::new();

    fn writers() -> std::sync::MutexGuard<'static, HashMap<String, HidWriter>> {
        WRITERS
            .get_or_init(Default::default)
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }

    pub(super) fn close_writer(path: &str) {
        if let Some(lock) = WRITERS.get() {
            lock.lock().unwrap_or_else(|e| e.into_inner()).remove(path);
        }
    }

    pub(super) enum Target {
        PlayStation(ActivePadInfo),
        Xbox(u32),
    }

    pub(super) fn resolve_target() -> Option<Target> {
        let ps = crate::playstation::active_pad();
        let xbox = crate::gamepad::last_active_xinput_slot();
        match choose_backend(
            crate::gamepad::current_brand(),
            ps.is_some(),
            xbox.is_some(),
        )? {
            SelectedBackend::PlayStation => ps.map(Target::PlayStation),
            SelectedBackend::Xbox => xbox.map(Target::Xbox),
        }
    }

    impl RumbleSink for Target {
        fn set_motors(&mut self, weak: u8, strong: u8) -> Result<(), ()> {
            match self {
                Target::PlayStation(info) => {
                    let mut map = writers();
                    if !map.contains_key(&info.path) {
                        let Some(writer) = HidWriter::open(&info.path) else {
                            return Err(());
                        };
                        map.insert(info.path.clone(), writer);
                    }
                    let Some(writer) = map.get_mut(&info.path) else {
                        return Err(());
                    };
                    let seq = writer.next_seq();
                    let report = build_ps_report(
                        info.model,
                        info.transport,
                        weak,
                        strong,
                        seq,
                        info.output_report_len,
                    );
                    if writer.write(&report).is_err() {
                        map.remove(&info.path);
                        return Err(());
                    }
                    Ok(())
                }
                Target::Xbox(slot) => {
                    let vib = XINPUT_VIBRATION {
                        wLeftMotorSpeed: xinput_motor_speed(strong),
                        wRightMotorSpeed: xinput_motor_speed(weak),
                    };
                    let res = unsafe { XInputSetState(*slot, &vib) };
                    if res == 0 {
                        Ok(())
                    } else {
                        Err(())
                    }
                }
            }
        }
    }
}

#[cfg(not(windows))]
mod native {
    use super::*;

    pub(super) struct Target;

    pub(super) fn close_writer(_path: &str) {}

    pub(super) fn resolve_target() -> Option<Target> {
        None
    }

    impl RumbleSink for Target {
        fn set_motors(&mut self, _weak: u8, _strong: u8) -> Result<(), ()> {
            Err(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_haptic_names() {
        assert_eq!(Haptic::from_name("move"), Some(Haptic::Move));
        assert_eq!(Haptic::from_name("Confirm"), Some(Haptic::Confirm));
        assert_eq!(Haptic::from_name("BACK"), Some(Haptic::Back));
        assert_eq!(Haptic::from_name("error"), Some(Haptic::Error));
        assert_eq!(Haptic::from_name("success"), Some(Haptic::Success));
        assert_eq!(Haptic::from_name("unknown"), None);
        assert_eq!(Haptic::from_name(""), None);
    }

    #[test]
    fn crc32_matches_known_ieee_vector_and_sony_seed() {
        // Universal IEEE 802.3 CRC-32 check value
        assert_eq!(crc32_ieee(b"123456789"), 0xCBF4_3926);

        // Seeded CRC-32 must equal IEEE CRC-32 of [seed, ..data]
        let payload = b"123456789";
        let mut combined = vec![PS_OUTPUT_CRC32_SEED];
        combined.extend_from_slice(payload);
        assert_eq!(
            crc32_with_seed(PS_OUTPUT_CRC32_SEED, payload),
            crc32_ieee(&combined)
        );
        // Pin the concrete seeded check value for [0xA2, '1'..'9'] (verified against zlib.crc32)
        assert_eq!(crc32_with_seed(PS_OUTPUT_CRC32_SEED, payload), 0x63DA_9F12);
    }

    #[test]
    fn dualsense_usb_report_sets_only_motor_bits() {
        let r = build_dualsense_usb_report(40, 90);
        assert_eq!(r.len(), 48);
        assert_eq!(r[0], 0x02);
        assert_eq!(r[1], 0x03); // COMPATIBLE_VIBRATION | HAPTICS_SELECT only
        assert_eq!(r[2], 0x00); // valid_flag1 = 0 (lightbar/LEDs untouched)
        assert_eq!(r[3], 40); // motor_right (weak)
        assert_eq!(r[4], 90); // motor_left (strong)
                              // All remaining bytes (adaptive triggers, valid_flag2, lightbar RGB) must be 0
        assert!(r[5..].iter().all(|&b| b == 0));

        // Stop report still sets valid_flag0 = 0x03 with zeroed motors
        let stop = build_dualsense_usb_report(0, 0);
        assert_eq!(&stop[..5], &[0x02, 0x03, 0x00, 0x00, 0x00]);
        assert!(stop[5..].iter().all(|&b| b == 0));
    }

    #[test]
    fn dualsense_bt_report_has_exact_layout_and_valid_crc32() {
        let r = build_dualsense_bt_report(40, 90, 5);
        assert_eq!(r.len(), 78);
        assert_eq!(r[0], 0x31);
        assert_eq!(r[1], 0x50); // seq 5 in high nibble, 0 in low nibble
        assert_eq!(r[2], 0x10); // DS_OUTPUT_TAG
        assert_eq!(r[3], 0x03); // valid_flag0: motors only
        assert_eq!(r[4], 0x00); // valid_flag1: 0 (no lightbar/LED changes)
        assert_eq!(r[5], 40); // motor_right (weak)
        assert_eq!(r[6], 90); // motor_left (strong)
        assert!(r[7..74].iter().all(|&b| b == 0));

        // Independent IEEE CRC-32 check value for [0xA2, ..r[..74]] (verified against zlib.crc32)
        assert_eq!(&r[74..78], &0x363C_5314u32.to_le_bytes());
        let expected_crc = crc32_with_seed(0xA2, &r[..74]);
        assert_eq!(&r[74..78], &expected_crc.to_le_bytes());

        // Sequence wraps modulo 16
        let r_wrap = build_dualsense_bt_report(0, 0, 0x13);
        assert_eq!(r_wrap[1], 0x30);
    }

    #[test]
    fn dualshock4_usb_and_bt_reports_set_only_motor_bit_and_crc() {
        let usb = build_dualshock4_usb_report(55, 80);
        assert_eq!(usb.len(), 32);
        assert_eq!(usb[0], 0x05);
        assert_eq!(usb[1], 0x01); // MOTOR bit only (LED 0x02 and blink 0x04 are 0)
        assert_eq!(usb[2], 0x00);
        assert_eq!(usb[3], 0x00);
        assert_eq!(usb[4], 55); // motor_right
        assert_eq!(usb[5], 80); // motor_left
        assert!(usb[6..].iter().all(|&b| b == 0));

        let bt = build_dualshock4_bt_report(55, 80);
        assert_eq!(bt.len(), 78);
        assert_eq!(bt[0], 0x11);
        assert_eq!(bt[1], 0xC0); // HWCTL_HID | HWCTL_CRC32
        assert_eq!(bt[2], 0x00);
        assert_eq!(bt[3], 0x01); // MOTOR bit only
        assert_eq!(bt[4], 0x00);
        assert_eq!(bt[5], 0x00);
        assert_eq!(bt[6], 55); // motor_right
        assert_eq!(bt[7], 80); // motor_left
        assert!(bt[8..74].iter().all(|&b| b == 0));
        // Independent IEEE CRC-32 check value for [0xA2, ..bt[..74]] (verified against zlib.crc32)
        assert_eq!(&bt[74..78], &0xC415_5BF6u32.to_le_bytes());
        let expected_crc = crc32_with_seed(0xA2, &bt[..74]);
        assert_eq!(&bt[74..78], &expected_crc.to_le_bytes());

        // Padding for larger Windows OutputReportByteLength keeps CRC at 74..78
        let padded = build_ps_report(Model::DualShock4, Transport::Bluetooth, 55, 80, 0, 334);
        assert_eq!(padded.len(), 334);
        assert_eq!(&padded[..78], &bt);
        assert!(padded[78..].iter().all(|&b| b == 0));
    }

    #[test]
    fn xinput_scaling_and_backend_selection() {
        assert_eq!(xinput_motor_speed(0), 0);
        assert_eq!(xinput_motor_speed(255), 65535);
        assert_eq!(
            choose_backend(Some("playstation"), true, true),
            Some(SelectedBackend::PlayStation)
        );
        assert_eq!(
            choose_backend(Some("xbox"), true, true),
            Some(SelectedBackend::Xbox)
        );
        assert_eq!(
            choose_backend(Some("playstation"), false, true),
            Some(SelectedBackend::Xbox)
        );
        assert_eq!(
            choose_backend(Some("xbox"), true, false),
            Some(SelectedBackend::PlayStation)
        );
        assert_eq!(choose_backend(None, false, false), None);
    }

    #[derive(Default)]
    struct MockSink {
        calls: Vec<(u8, u8)>,
        fail_on_call: Option<usize>,
    }

    impl RumbleSink for MockSink {
        fn set_motors(&mut self, weak: u8, strong: u8) -> Result<(), ()> {
            let idx = self.calls.len();
            self.calls.push((weak, strong));
            if self.fail_on_call == Some(idx) {
                Err(())
            } else {
                Ok(())
            }
        }
    }

    #[test]
    fn execute_pattern_always_stops_motors_including_on_error_and_interrupt() {
        // Normal double pulse (Error)
        let mut sink = MockSink::default();
        let mut waits = Vec::new();
        execute_pattern(Haptic::Error, &mut sink, |d| {
            waits.push(d.as_millis() as u64);
            false
        });
        assert_eq!(sink.calls, vec![(110, 90), (0, 0), (110, 90), (0, 0)]);
        assert_eq!(waits, vec![35, 55, 35]);

        // Interrupted during first pulse: stops immediately without second pulse
        let mut sink = MockSink::default();
        execute_pattern(Haptic::Error, &mut sink, |_| true);
        assert_eq!(sink.calls, vec![(110, 90), (0, 0)]);

        // Write error on first pulse: still attempts to send (0, 0) stop
        let mut sink = MockSink {
            calls: Vec::new(),
            fail_on_call: Some(0),
        };
        execute_pattern(Haptic::Confirm, &mut sink, |_| false);
        assert_eq!(sink.calls, vec![(95, 30), (0, 0)]);
    }

    #[test]
    fn mailbox_replaces_older_pending_request() {
        let mb = Mailbox::new();
        mb.post(Haptic::Move);
        mb.post(Haptic::Confirm);
        mb.post(Haptic::Error);
        assert_eq!(mb.take_blocking(), Haptic::Error);
    }
}
