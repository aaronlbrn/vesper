//! Short, gentle UI haptic feedback for PlayStation (HID) and Xbox (XInput) controllers.
//!
//! Only plays while Vesper itself is in the foreground. PlayStation output reports follow
//! Linux `drivers/hid/hid-playstation.c`. Rumble reports set only the motor bits, so they never
//! alter lightbars, player LEDs, mute LEDs or adaptive triggers.
//!
//! The optional DualSense menu effects (lightbar colour with smooth RGB fade, low-battery breathing,
//! player indicator LEDs, and mute LED) use their own reports and are given back as soon as Vesper
//! leaves the foreground. The adaptive triggers are never touched.

use crate::playstation::{ActivePadInfo, Model, Transport};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

const PS_OUTPUT_CRC32_SEED: u8 = 0xA2;

const DS_OUTPUT_REPORT_USB: u8 = 0x02;
const DS_OUTPUT_REPORT_USB_SIZE: usize = 48;
const DS_OUTPUT_REPORT_BT: u8 = 0x31;
const DS_OUTPUT_REPORT_BT_SIZE: usize = 78;
const DS_OUTPUT_TAG: u8 = 0x10;
/// `DS_OUTPUT_VALID_FLAG0_COMPATIBLE_VIBRATION (0x01) | DS_OUTPUT_VALID_FLAG0_HAPTICS_SELECT (0x02)`.
const DS_VALID_FLAG0_RUMBLE_ONLY: u8 = 0x03;
/// `DS_OUTPUT_VALID_FLAG1_MIC_MUTE_LED_CONTROL_ENABLE`.
const DS_VALID_FLAG1_MUTE_LED: u8 = 0x01;
/// `DS_OUTPUT_VALID_FLAG1_LIGHTBAR_CONTROL_ENABLE`.
const DS_VALID_FLAG1_LIGHTBAR: u8 = 0x04;
/// `DS_OUTPUT_VALID_FLAG1_PLAYER_INDICATOR_CONTROL_ENABLE`.
const DS_VALID_FLAG1_PLAYER_LEDS: u8 = 0x10;
/// `DS_OUTPUT_VALID_FLAG2_LIGHTBAR_SETUP_CONTROL_ENABLE`.
const DS_VALID_FLAG2_LIGHTBAR_SETUP: u8 = 0x02;
/// `DS_OUTPUT_LIGHTBAR_SETUP_LIGHT_OUT`.
const DS_LIGHTBAR_SETUP_LIGHT_OUT: u8 = 0x02;

// Offsets inside `struct dualsense_output_report_common`, which starts at byte 1 (USB) or 3 (BT).
const DS_COMMON_USB: usize = 1;
const DS_COMMON_BT: usize = 3;
const DS_COMMON_LEN: usize = 47;
const DS_VALID_FLAG1: usize = 1;
const DS_MUTE_LED: usize = 8;
const DS_VALID_FLAG2: usize = 38;
const DS_LIGHTBAR_SETUP: usize = 41;
const DS_PLAYER_LEDS: usize = 43;
const DS_LIGHTBAR_RED: usize = 44;

type Rgb = (u8, u8, u8);
/// Colour left on the lightbar when Vesper gives the controller back.
const DS_NEUTRAL_RGB: Rgb = (125, 180, 255);
const DS_LOW_BATTERY_RGB: Rgb = (255, 140, 20);
const DS_LOW_BATTERY_DIM_RGB: Rgb = (78, 36, 4);
/// How often the worker checks that Vesper is still in front while effects are wanted.
const EFFECTS_POLL: Duration = Duration::from_millis(250);
/// Cadence during smooth RGB transitions or low-battery amber breathing.
const EFFECTS_ANIM_POLL: Duration = Duration::from_millis(40);
/// Max channel delta per animation step (~6–8 steps for a full 255 transition = ~240 ms).
const RGB_FADE_STEP: u8 = 36;
const LOW_BATTERY_CYCLE_MS: f32 = 2400.0;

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
    /// A game starts: slow rising rumble.
    Launch,
    /// A trophy is unlocked: crisp tap, then a stronger pulse.
    Trophy,
    /// The end of a list: very short thud.
    Limit,
}

impl Haptic {
    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "move" => Some(Self::Move),
            "confirm" => Some(Self::Confirm),
            "back" => Some(Self::Back),
            "error" => Some(Self::Error),
            "success" => Some(Self::Success),
            "launch" => Some(Self::Launch),
            "trophy" => Some(Self::Trophy),
            "limit" => Some(Self::Limit),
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
        // No pause between the steps: the rumble swells instead of pulsing
        Haptic::Launch => &[
            PulseStep {
                strong: 35,
                weak: 0,
                on_ms: 110,
                off_ms: 0,
            },
            PulseStep {
                strong: 65,
                weak: 15,
                on_ms: 130,
                off_ms: 0,
            },
            PulseStep {
                strong: 105,
                weak: 35,
                on_ms: 180,
                off_ms: 0,
            },
        ],
        Haptic::Trophy => &[
            PulseStep {
                strong: 0,
                weak: 80,
                on_ms: 16,
                off_ms: 60,
            },
            PulseStep {
                strong: 85,
                weak: 140,
                on_ms: 60,
                off_ms: 0,
            },
        ],
        Haptic::Limit => &[PulseStep {
            strong: 55,
            weak: 20,
            on_ms: 14,
            off_ms: 0,
        }],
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

/// One change to a DualSense, sent in a report of its own that leaves everything else alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DsEffect {
    /// Over Bluetooth the firmware keeps the lightbar to itself until it is told to let go.
    LightbarSetup,
    Lightbar(Rgb),
    /// 5 white LEDs under the touchpad (bitmask in bits 0..5).
    PlayerLeds(u8),
    /// Orange mic mute LED: 0 = off, 1 = solid, 2 = pulsing.
    MuteLed(u8),
}

/// Bitmask for the 5 DualSense player LEDs (matches Linux `hid-playstation.c` patterns).
pub(crate) fn player_led_mask(slot: u8) -> u8 {
    match slot {
        1 => 0x04,
        2 => 0x0A,
        3 => 0x15,
        4 => 0x1B,
        _ => 0x00,
    }
}

/// Moves one channel smoothly towards `target` by at most `max_step`.
fn step_channel(from: u8, to: u8, max_step: u8) -> u8 {
    if from < to {
        from.saturating_add(max_step).min(to)
    } else {
        from.saturating_sub(max_step).max(to)
    }
}

/// One animation step between two RGB colours for smooth DualSense lightbar fades.
fn step_rgb(from: Rgb, to: Rgb) -> Rgb {
    (
        step_channel(from.0, to.0, RGB_FADE_STEP),
        step_channel(from.1, to.1, RGB_FADE_STEP),
        step_channel(from.2, to.2, RGB_FADE_STEP),
    )
}

/// Smooth sine-wave breathing amber for low battery (`phase_ms` wraps every `LOW_BATTERY_CYCLE_MS`).
fn low_battery_pulse_rgb(phase_ms: u64) -> Rgb {
    let t = (phase_ms as f32 % LOW_BATTERY_CYCLE_MS) / LOW_BATTERY_CYCLE_MS;
    let wave = 0.5 - 0.5 * (t * std::f32::consts::TAU).cos();
    let lerp = |a: u8, b: u8| -> u8 { (f32::from(a) + (f32::from(b) - f32::from(a)) * wave).round() as u8 };
    (
        lerp(DS_LOW_BATTERY_DIM_RGB.0, DS_LOW_BATTERY_RGB.0),
        lerp(DS_LOW_BATTERY_DIM_RGB.1, DS_LOW_BATTERY_RGB.1),
        lerp(DS_LOW_BATTERY_DIM_RGB.2, DS_LOW_BATTERY_RGB.2),
    )
}

impl DsEffect {
    /// Content of `struct dualsense_output_report_common`. The motor bits always stay 0.
    fn common(self) -> [u8; DS_COMMON_LEN] {
        let mut c = [0u8; DS_COMMON_LEN];
        match self {
            Self::LightbarSetup => {
                c[DS_VALID_FLAG2] = DS_VALID_FLAG2_LIGHTBAR_SETUP;
                c[DS_LIGHTBAR_SETUP] = DS_LIGHTBAR_SETUP_LIGHT_OUT;
            }
            Self::Lightbar((r, g, b)) => {
                c[DS_VALID_FLAG1] = DS_VALID_FLAG1_LIGHTBAR;
                c[DS_LIGHTBAR_RED..DS_LIGHTBAR_RED + 3].copy_from_slice(&[r, g, b]);
            }
            Self::PlayerLeds(mask) => {
                c[DS_VALID_FLAG1] = DS_VALID_FLAG1_PLAYER_LEDS;
                c[DS_PLAYER_LEDS] = mask & 0x1F;
            }
            Self::MuteLed(mode) => {
                c[DS_VALID_FLAG1] = DS_VALID_FLAG1_MUTE_LED;
                c[DS_MUTE_LED] = mode.min(2);
            }
        }
        c
    }
}

/// DualSense effect report, padded to `min_len` like `build_ps_report`.
fn build_ds_effect_report(
    effect: DsEffect,
    transport: Transport,
    seq: u8,
    min_len: usize,
) -> Vec<u8> {
    let common = effect.common();
    let mut out = match transport {
        Transport::Usb => {
            let mut buf = vec![0u8; DS_OUTPUT_REPORT_USB_SIZE];
            buf[0] = DS_OUTPUT_REPORT_USB;
            buf[DS_COMMON_USB..DS_COMMON_USB + DS_COMMON_LEN].copy_from_slice(&common);
            buf
        }
        Transport::Bluetooth => {
            let mut buf = vec![0u8; DS_OUTPUT_REPORT_BT_SIZE];
            buf[0] = DS_OUTPUT_REPORT_BT;
            buf[1] = (seq & 0x0F) << 4;
            buf[2] = DS_OUTPUT_TAG;
            buf[DS_COMMON_BT..DS_COMMON_BT + DS_COMMON_LEN].copy_from_slice(&common);
            let crc = crc32_with_seed(PS_OUTPUT_CRC32_SEED, &buf[..74]);
            buf[74..78].copy_from_slice(&crc.to_le_bytes());
            buf
        }
    };
    if min_len > out.len() {
        out.resize(min_len, 0);
    }
    out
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

/// Menu effects on a DualSense. `None`: never asked for, so never touched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DsEffects {
    rgb: Option<Rgb>,
    low_battery_pulse: bool,
    player_leds: Option<u8>,
    mute_led: Option<u8>,
}

impl DsEffects {
    const NONE: Self = Self {
        rgb: None,
        low_battery_pulse: false,
        player_leds: None,
        mute_led: None,
    };

    fn is_empty(self) -> bool {
        self.rgb.is_none()
            && !self.low_battery_pulse
            && self.player_leds.is_none()
            && self.mute_led.is_none()
    }
}

/// What a controller was really given, to be undone later.
#[derive(Debug, Clone, PartialEq, Eq)]
struct AppliedEffects {
    pad: ActivePadInfo,
    effects: DsEffects,
}

/// Brings `pad` to the `wanted` effects, sending only what changes. A controller that is no longer
/// the active one, or for which nothing is wanted any more, gets its neutral state back first.
/// When `smooth` is true and a previous RGB was already set on the same pad, moves one smooth step
/// towards `wanted.rgb`. Failed writes are not recorded, so they are tried again next time.
fn reconcile_effects_step<F>(
    applied: &mut Option<AppliedEffects>,
    pad: Option<ActivePadInfo>,
    wanted: DsEffects,
    smooth: bool,
    mut send: F,
) where
    F: FnMut(&ActivePadInfo, DsEffect) -> Result<(), ()>,
{
    let pad = pad.filter(|_| !wanted.is_empty());
    let kept = |a: &AppliedEffects| pad.as_ref().is_some_and(|p| p.path == a.pad.path);
    if let Some(old) = applied.take_if(|a| !kept(a)) {
        if old.effects.rgb.is_some() {
            let _ = send(&old.pad, DsEffect::Lightbar(DS_NEUTRAL_RGB));
        }
        if old.effects.mute_led.is_some_and(|m| m != 0) {
            let _ = send(&old.pad, DsEffect::MuteLed(0));
        }
        if old.effects.player_leds.is_some() {
            let _ = send(&old.pad, DsEffect::PlayerLeds(player_led_mask(1)));
        }
    }
    let Some(pad) = pad else {
        return;
    };

    let current = applied.get_or_insert_with(|| AppliedEffects {
        pad,
        effects: DsEffects::NONE,
    });
    if let Some(target_rgb) = wanted.rgb.filter(|_| current.effects.rgb != wanted.rgb) {
        let next_rgb = match (smooth, current.effects.rgb) {
            (true, Some(from)) => step_rgb(from, target_rgb),
            _ => target_rgb,
        };
        let needs_setup =
            current.effects.rgb.is_none() && current.pad.transport == Transport::Bluetooth;
        let ready = !needs_setup || send(&current.pad, DsEffect::LightbarSetup).is_ok();
        if ready && send(&current.pad, DsEffect::Lightbar(next_rgb)).is_ok() {
            current.effects.rgb = Some(next_rgb);
        }
    }
    if let Some(mask) = wanted
        .player_leds
        .filter(|_| current.effects.player_leds != wanted.player_leds)
    {
        if send(&current.pad, DsEffect::PlayerLeds(mask)).is_ok() {
            current.effects.player_leds = Some(mask);
        }
    }
    if let Some(mode) = wanted
        .mute_led
        .filter(|_| current.effects.mute_led != wanted.mute_led)
    {
        if send(&current.pad, DsEffect::MuteLed(mode)).is_ok() {
            current.effects.mute_led = Some(mode);
        }
    }
}

#[cfg(test)]
fn reconcile_effects<F>(
    applied: &mut Option<AppliedEffects>,
    pad: Option<ActivePadInfo>,
    wanted: DsEffects,
    send: F,
) where
    F: FnMut(&ActivePadInfo, DsEffect) -> Result<(), ()>,
{
    reconcile_effects_step(applied, pad, wanted, false, send);
}

static DS_EFFECTS_ENABLED: AtomicBool = AtomicBool::new(true);
static DS_WANTED: Mutex<DsEffects> = Mutex::new(DsEffects::NONE);
static DS_APPLIED: Mutex<Option<AppliedEffects>> = Mutex::new(None);
static PULSE_ORIGIN: OnceLock<Instant> = OnceLock::new();

fn ds_wanted() -> std::sync::MutexGuard<'static, DsEffects> {
    DS_WANTED.lock().unwrap_or_else(|e| e.into_inner())
}

fn ds_applied() -> std::sync::MutexGuard<'static, Option<AppliedEffects>> {
    DS_APPLIED.lock().unwrap_or_else(|e| e.into_inner())
}

/// Effects to show right now: none when they are disabled or when Vesper is not in front.
fn effects_allowed_now() -> DsEffects {
    let mut wanted = *ds_wanted();
    let allowed = !wanted.is_empty()
        && DS_EFFECTS_ENABLED.load(Ordering::Relaxed)
        && crate::gamepad::is_vesper_foreground();
    if !allowed {
        return DsEffects::NONE;
    }
    if wanted.low_battery_pulse {
        let elapsed = PULSE_ORIGIN.get_or_init(Instant::now).elapsed().as_millis() as u64;
        wanted.rgb = Some(low_battery_pulse_rgb(elapsed));
    }
    wanted
}

/// Runs on the worker only, so that no caller ever waits for a controller.
fn sync_effects() {
    let wanted = effects_allowed_now();
    let pad = if wanted.is_empty() {
        None
    } else {
        crate::playstation::active_pad().filter(|p| p.model == Model::DualSense)
    };
    let smooth = !wanted.low_battery_pulse;
    reconcile_effects_step(&mut ds_applied(), pad, wanted, smooth, |pad, effect| {
        let res = native::write_ps_report(pad, |seq| {
            build_ds_effect_report(effect, pad.transport, seq, pad.output_report_len)
        });
        if res.is_ok() && matches!(effect, DsEffect::LightbarSetup) {
            thread::sleep(Duration::from_millis(20));
        }
        res
    });
}

/// `None` when nothing has to be watched: the worker then sleeps until it is asked something.
fn effects_poll() -> Option<Duration> {
    let wanted = *ds_wanted();
    let active = DS_EFFECTS_ENABLED.load(Ordering::Relaxed) && !wanted.is_empty();
    let applied = ds_applied();
    if !active && applied.is_none() {
        return None;
    }
    let animating = active
        && crate::gamepad::is_vesper_foreground()
        && (wanted.low_battery_pulse
            || applied
                .as_ref()
                .is_some_and(|a| a.effects.rgb.is_some() && a.effects.rgb != wanted.rgb));
    Some(if animating {
        EFFECTS_ANIM_POLL
    } else {
        EFFECTS_POLL
    })
}

static ENABLED: AtomicBool = AtomicBool::new(true);

struct Mailbox {
    pending: Mutex<Option<Haptic>>,
    /// The DualSense effects changed. Only written while `pending` is locked.
    effects_changed: AtomicBool,
    wake: Condvar,
}

impl Mailbox {
    fn new() -> Self {
        Self {
            pending: Mutex::new(None),
            effects_changed: AtomicBool::new(false),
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

    fn post_effects(&self) {
        let _guard = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        self.effects_changed.store(true, Ordering::Relaxed);
        self.wake.notify_one();
    }

    /// Waits for a haptic. Returns `None` when the effects changed or `timeout` elapsed first.
    fn take_next(&self, timeout: Option<Duration>) -> Option<Haptic> {
        let idle = |pending: &mut Option<Haptic>| {
            pending.is_none() && !self.effects_changed.load(Ordering::Relaxed)
        };
        let guard = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        let mut guard = match timeout {
            Some(dur) => {
                self.wake
                    .wait_timeout_while(guard, dur, idle)
                    .unwrap_or_else(|e| e.into_inner())
                    .0
            }
            None => self
                .wake
                .wait_while(guard, idle)
                .unwrap_or_else(|e| e.into_inner()),
        };
        self.effects_changed.store(false, Ordering::Relaxed);
        guard.take()
    }

    #[cfg(test)]
    fn take_blocking(&self) -> Haptic {
        loop {
            if let Some(kind) = self.take_next(None) {
                return kind;
            }
        }
    }

    /// Waits up to `dur`; returns `true` if a new request arrived or haptics should stop early.
    fn wait_interruptible(&self, dur: Duration) -> bool {
        if !ENABLED.load(Ordering::Relaxed) || !crate::gamepad::is_vesper_foreground() {
            return true;
        }
        let guard = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        // A change of the DualSense effects must not cut the pulse short
        let (guard, _) = self
            .wake
            .wait_timeout_while(guard, dur, |pending| {
                pending.is_none() && ENABLED.load(Ordering::Relaxed)
            })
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
        if let Some(kind) = mb.take_next(effects_poll()) {
            play_now(mb, kind);
        }
        sync_effects();
    }
}

fn play_now(mb: &Mailbox, kind: Haptic) {
    if !ENABLED.load(Ordering::Relaxed) || !crate::gamepad::is_vesper_foreground() {
        return;
    }
    if let Some(mut target) = native::resolve_target() {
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

/// Answers a gesture made without seeing Vesper, which may be behind a game or on a screen turned off.
pub fn signal(kind: Haptic) {
    if !ENABLED.load(Ordering::Relaxed) {
        return;
    }
    thread::spawn(move || {
        if let Some(mut target) = native::resolve_target() {
            execute_pattern(kind, &mut target, |dur| {
                thread::sleep(dur);
                false
            });
        }
    });
}

/// Enables or disables the DualSense menu effects. Turning them off gives the controller back at
/// once; turning them on again restores the last effects asked for.
pub fn set_dualsense_effects_enabled(enabled: bool) {
    DS_EFFECTS_ENABLED.store(enabled, Ordering::Relaxed);
    if enabled && *ds_wanted() != DsEffects::NONE {
        ensure_worker();
    }
    wake_for_effects();
}

pub fn is_dualsense_effects_enabled() -> bool {
    DS_EFFECTS_ENABLED.load(Ordering::Relaxed)
}

/// Colour the lightbar takes while Vesper is in front (breathing amber when the battery is low),
/// plus optional player indicator LEDs (1..=4) and mic mute LED (0 = off, 1 = solid, 2 = pulse).
/// Does not block: the worker fades smoothly and applies to a controller connected later too.
pub fn set_dualsense_lightbar(
    r: u8,
    g: u8,
    b: u8,
    low_battery_pulse: bool,
    player_slot: Option<u8>,
    mute_led: Option<u8>,
) {
    let rgb = if low_battery_pulse {
        DS_LOW_BATTERY_RGB
    } else {
        (r, g, b)
    };
    want_effects(|wanted| {
        wanted.rgb = Some(rgb);
        wanted.low_battery_pulse = low_battery_pulse;
        if let Some(slot) = player_slot {
            wanted.player_leds = Some(player_led_mask(slot));
        }
        if let Some(mode) = mute_led {
            wanted.mute_led = Some(mode.min(2));
        }
    });
}

/// Forgets the effects asked for and gives the controller back: neutral lightbar.
/// Does not block, and writes nothing to a controller that Vesper did not change.
pub fn reset_dualsense_effects() {
    *ds_wanted() = DsEffects::NONE;
    wake_for_effects();
}

fn want_effects(change: impl FnOnce(&mut DsEffects)) {
    change(&mut ds_wanted());
    if DS_EFFECTS_ENABLED.load(Ordering::Relaxed) {
        ensure_worker();
        mailbox().post_effects();
    }
}

/// Without a worker nothing was ever written, so there is nothing to undo.
fn wake_for_effects() {
    if WORKER_STARTED.get().is_some() {
        mailbox().post_effects();
    }
}

/// Releases any cached write handle for a disconnected PlayStation HID device, and forgets its
/// effects: they are sent again if it comes back.
pub(crate) fn on_hid_disconnected(path: &str) {
    native::close_writer(path);
    let _ = ds_applied().take_if(|a| a.pad.path == path);
}

#[cfg(windows)]
mod native {
    use super::*;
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

    /// Sends the report made by `build` from the next sequence number.
    pub(super) fn write_ps_report(
        info: &ActivePadInfo,
        build: impl FnOnce(u8) -> Vec<u8>,
    ) -> Result<(), ()> {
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
        let report = build(writer.next_seq());
        if writer.write(&report).is_err() {
            map.remove(&info.path);
            return Err(());
        }
        Ok(())
    }

    impl RumbleSink for Target {
        fn set_motors(&mut self, weak: u8, strong: u8) -> Result<(), ()> {
            match self {
                Target::PlayStation(info) => write_ps_report(info, |seq| {
                    build_ps_report(
                        info.model,
                        info.transport,
                        weak,
                        strong,
                        seq,
                        info.output_report_len,
                    )
                }),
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

    pub(super) fn write_ps_report(
        _info: &ActivePadInfo,
        _build: impl FnOnce(u8) -> Vec<u8>,
    ) -> Result<(), ()> {
        Err(())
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
        assert_eq!(Haptic::from_name("launch"), Some(Haptic::Launch));
        assert_eq!(Haptic::from_name("Trophy"), Some(Haptic::Trophy));
        assert_eq!(Haptic::from_name("limit"), Some(Haptic::Limit));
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

    #[test]
    fn mailbox_wakes_for_effects_without_losing_a_haptic() {
        let mb = Mailbox::new();
        mb.post_effects();
        assert_eq!(mb.take_next(None), None);
        // The change was consumed: only the timeout ends this wait
        assert_eq!(mb.take_next(Some(Duration::from_millis(1))), None);

        mb.post(Haptic::Trophy);
        mb.post_effects();
        assert_eq!(mb.take_next(None), Some(Haptic::Trophy));
    }

    #[test]
    fn launch_rises_trophy_is_a_double_pulse_and_limit_is_short() {
        let launch = pattern_for(Haptic::Launch);
        assert_eq!(launch.len(), 3);
        assert!(launch.windows(2).all(|w| w[0].strong < w[1].strong));

        let trophy = pattern_for(Haptic::Trophy);
        assert_eq!(trophy.len(), 2);
        assert!(trophy[0].off_ms > 0, "the two pulses must be told apart");
        assert!(trophy[0].strong < trophy[1].strong && trophy[0].weak < trophy[1].weak);

        assert_eq!(
            pattern_for(Haptic::Limit),
            [PulseStep {
                strong: 55,
                weak: 20,
                on_ms: 14,
                off_ms: 0
            }]
        );

        let mut sink = MockSink::default();
        execute_pattern(Haptic::Launch, &mut sink, |_| false);
        assert_eq!(sink.calls, vec![(0, 35), (15, 65), (35, 105), (0, 0)]);
    }

    /// Every byte must be 0, except the ones listed.
    fn assert_only(report: &[u8], expected: &[(usize, u8)]) {
        for (i, &b) in report.iter().enumerate() {
            let want = expected.iter().find(|(at, _)| *at == i).map_or(0, |e| e.1);
            assert_eq!(b, want, "byte {i}");
        }
    }

    fn assert_bt_crc(report: &[u8]) {
        let mut seeded = vec![0xA2];
        seeded.extend_from_slice(&report[..74]);
        assert_eq!(&report[74..78], &crc32_ieee(&seeded).to_le_bytes());
    }

    #[test]
    fn dualsense_lightbar_reports_touch_only_the_lightbar() {
        let effect = DsEffect::Lightbar((10, 20, 30));
        let usb = build_ds_effect_report(effect, Transport::Usb, 0, 0);
        assert_eq!(usb.len(), 48);
        assert_only(&usb, &[(0, 0x02), (2, 0x04), (45, 10), (46, 20), (47, 30)]);

        let bt = build_ds_effect_report(effect, Transport::Bluetooth, 5, 0);
        assert_eq!(bt.len(), 78);
        assert_only(
            &bt[..74],
            &[
                (0, 0x31),
                (1, 0x50),
                (2, 0x10),
                (4, 0x04),
                (47, 10),
                (48, 20),
                (49, 30),
            ],
        );
        assert_bt_crc(&bt);

        let setup = build_ds_effect_report(DsEffect::LightbarSetup, Transport::Bluetooth, 0, 0);
        assert_only(
            &setup[..74],
            &[(0, 0x31), (2, 0x10), (41, 0x02), (44, 0x02)],
        );
        assert_bt_crc(&setup);

        // Windows may declare longer reports: the CRC stays where it is
        let padded = build_ds_effect_report(effect, Transport::Bluetooth, 5, 547);
        assert_eq!(padded.len(), 547);
        assert_eq!(&padded[..78], &bt[..]);
        assert!(padded[78..].iter().all(|&b| b == 0));
    }

    #[test]
    fn effects_are_sent_once_and_given_back() {
        let pad = |path: &str, transport| ActivePadInfo {
            path: path.to_string(),
            model: Model::DualSense,
            transport,
            output_report_len: 0,
        };
        let usb = pad("usb", Transport::Usb);
        let bt = pad("bt", Transport::Bluetooth);
        let wanted = DsEffects {
            rgb: Some((1, 2, 3)),
            ..DsEffects::NONE
        };
        let mut applied = None;
        let mut run = |pad: Option<&ActivePadInfo>, wanted, works: bool| {
            let mut sent = Vec::new();
            reconcile_effects(&mut applied, pad.cloned(), wanted, |p, effect| {
                sent.push((p.path.clone(), effect));
                if works {
                    Ok(())
                } else {
                    Err(())
                }
            });
            sent
        };
        let to = |path: &str, effect| (path.to_string(), effect);
        let color = DsEffect::Lightbar((1, 2, 3));
        let neutral = DsEffect::Lightbar(DS_NEUTRAL_RGB);

        // Nothing was changed: nothing to give back
        assert!(run(None, DsEffects::NONE, true).is_empty());
        // A failed write is tried again, a successful one is not repeated
        assert_eq!(run(Some(&usb), wanted, false).len(), 1);
        assert_eq!(run(Some(&usb), wanted, true), [to("usb", color)]);
        assert!(run(Some(&usb), wanted, true).is_empty());
        // Another controller takes over
        assert_eq!(
            run(Some(&bt), wanted, true),
            [
                to("usb", neutral),
                to("bt", DsEffect::LightbarSetup),
                to("bt", color)
            ]
        );
        // Vesper leaves the foreground: given back once
        assert_eq!(run(Some(&bt), DsEffects::NONE, true), [to("bt", neutral)]);
        assert!(run(None, DsEffects::NONE, true).is_empty());
    }

    #[test]
    fn dualsense_smooth_fade_pulse_player_and_mute_leds() {
        // Player LEDs & mute LED offsets follow Linux hid-playstation.c
        let p2 = build_ds_effect_report(DsEffect::PlayerLeds(player_led_mask(2)), Transport::Usb, 0, 0);
        assert_only(&p2, &[(0, 0x02), (2, 0x10), (44, 0x0A)]);
        let mute = build_ds_effect_report(DsEffect::MuteLed(1), Transport::Usb, 0, 0);
        assert_only(&mute, &[(0, 0x02), (2, 0x01), (9, 0x01)]);

        // Smooth fade steps cleanly towards target without overshooting
        assert_eq!(step_rgb((0, 100, 250), (200, 100, 10)), (36, 100, 214));
        assert_eq!(step_rgb((190, 100, 20), (200, 100, 10)), (200, 100, 10));

        // Low-battery breathing amber cycles between dim and bright
        let low = low_battery_pulse_rgb(0);
        let peak = low_battery_pulse_rgb((LOW_BATTERY_CYCLE_MS / 2.0) as u64);
        assert_eq!(low, DS_LOW_BATTERY_DIM_RGB);
        assert_eq!(peak, DS_LOW_BATTERY_RGB);

        // Smooth reconcile moves one step per tick, and restores mute/player LEDs on exit
        let usb = ActivePadInfo {
            path: "usb".to_string(),
            model: Model::DualSense,
            transport: Transport::Usb,
            output_report_len: 0,
        };
        let mut applied = None;
        let mut sent = Vec::new();
        let first = DsEffects {
            rgb: Some((0, 0, 0)),
            low_battery_pulse: false,
            player_leds: Some(player_led_mask(2)),
            mute_led: Some(1),
        };
        reconcile_effects_step(&mut applied, Some(usb.clone()), first, true, |_, eff| {
            sent.push(eff);
            Ok(())
        });
        assert_eq!(
            sent,
            vec![
                DsEffect::Lightbar((0, 0, 0)),
                DsEffect::PlayerLeds(0x0A),
                DsEffect::MuteLed(1)
            ]
        );

        sent.clear();
        let next = DsEffects {
            rgb: Some((100, 0, 0)),
            ..first
        };
        reconcile_effects_step(&mut applied, Some(usb.clone()), next, true, |_, eff| {
            sent.push(eff);
            Ok(())
        });
        assert_eq!(sent, vec![DsEffect::Lightbar((36, 0, 0))]);

        // Leaving foreground resets lightbar, clears mute LED and restores player 1 LED
        sent.clear();
        reconcile_effects_step(&mut applied, None, DsEffects::NONE, true, |_, eff| {
            sent.push(eff);
            Ok(())
        });
        assert_eq!(
            sent,
            vec![
                DsEffect::Lightbar(DS_NEUTRAL_RGB),
                DsEffect::MuteLed(0),
                DsEffect::PlayerLeds(0x04)
            ]
        );
    }
}
