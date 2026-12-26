//! Lightweight PlayStation-style notification overlay displayed over games and desktop
//! without DirectX injection or stealing focus (`WS_EX_NOACTIVATE | WS_EX_TRANSPARENT`).

use crate::{gamepad, logs, playstation, AppState};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

pub const OVERLAY_LABEL: &str = "overlay";
const DEFAULT_DURATION_MS: u64 = 4500;
const MIN_DURATION_MS: u64 = 2000;
const MAX_DURATION_MS: u64 = 10000;
const HIDE_GRACE_MS: u64 = 650;
const MAX_PENDING: usize = 5;
/// One alert for each, the lowest first
const LOW_BATTERY: [u8; 2] = [10, 20];
const LOW_BATTERY_REARM: u8 = 30;

/// Texts of the interface, read in its language instead of `title` and `body`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TranslatedText {
    pub title: String,
    #[serde(default)]
    pub body: Option<String>,
    /// `pad`, the brand of the controller, also gives `{create}`
    #[serde(default)]
    pub vars: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct OverlayNotification {
    /// Visual category: "info" | "success" | "warning" | "error" | "clip" | "battery" | "music" | "audio" | "update" | "pad" | "tv" | "trophy"
    pub kind: String,
    pub title: String,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub thumb: Option<String>,
    #[serde(default)]
    pub duration_ms: Option<u64>,
    /// Stays until `close` is called with this name
    #[serde(default)]
    pub until_closed: Option<String>,
    #[serde(default)]
    pub text: Option<TranslatedText>,
    /// Optional custom menu sound recipe (e.g. "padConnect", "padDisconnect")
    #[serde(default)]
    pub sound: Option<String>,
}

impl OverlayNotification {
    pub fn new(kind: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            kind: kind.into(),
            title: title.into(),
            body: None,
            thumb: None,
            duration_ms: None,
            until_closed: None,
            text: None,
            sound: None,
        }
    }

    pub fn sound(mut self, name: impl Into<String>) -> Self {
        self.sound = Some(name.into());
        self
    }

    /// Without `body`, the one already given stays.
    pub fn translated(mut self, title: &str, body: Option<&str>, vars: &[(&str, &str)]) -> Self {
        self.text = Some(TranslatedText {
            title: title.to_string(),
            body: body.map(str::to_string),
            vars: vars.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
        });
        self
    }

    pub fn until_closed(mut self, name: &str) -> Self {
        self.until_closed = Some(name.to_string());
        self
    }

    pub fn body(mut self, body: impl Into<String>) -> Self {
        let text = body.into();
        if !text.trim().is_empty() {
            self.body = Some(text);
        }
        self
    }

    pub fn thumb(mut self, thumb: Option<String>) -> Self {
        self.thumb = thumb.filter(|s| !s.trim().is_empty());
        self
    }

    pub fn duration_ms(mut self, ms: u64) -> Self {
        self.duration_ms = Some(clamp_duration(ms));
        self
    }
}

pub fn clamp_duration(ms: u64) -> u64 {
    ms.clamp(MIN_DURATION_MS, MAX_DURATION_MS)
}

static OVERLAY_READY: AtomicBool = AtomicBool::new(false);
static HIDE_GEN: AtomicU64 = AtomicU64::new(0);
/// A message waits for something: the window stays
static HELD: AtomicBool = AtomicBool::new(false);
static PENDING: Mutex<Vec<OverlayNotification>> = Mutex::new(Vec::new());
const MAX_OVERLAY_RETRIES: u8 = 2;

/// Pre-creates the hidden overlay window at startup, while the desktop is idle: the first message is not late.
pub fn prewarm(app: AppHandle) {
    std::thread::spawn(move || {
        for delay_ms in [1200u64, 3000, 6000] {
            std::thread::sleep(Duration::from_millis(delay_ms));
            if app.get_webview_window(OVERLAY_LABEL).is_some() {
                return;
            }
            let app_ui = app.clone();
            let (tx, rx) = std::sync::mpsc::channel();
            let scheduled = app.run_on_main_thread(move || {
                let ok = ensure_overlay_window(&app_ui).is_ok();
                let _ = tx.send(ok);
            });
            if scheduled.is_err() {
                return;
            }
            if rx.recv_timeout(Duration::from_secs(5)).unwrap_or(false) {
                return;
            }
        }
    });
}

/// Sends a notification to the right place:
/// - If Vesper's main window is in front, renders inside the main UI.
/// - Otherwise, if overlay notifications are enabled, shows the click-through overlay over the active monitor.
pub fn notify(app: &AppHandle, notif: OverlayNotification) {
    if gamepad::is_vesper_foreground() {
        let _ = app.emit_to("tv", "vesper://notify", &notif);
        return;
    }
    let enabled = app
        .state::<AppState>()
        .persisted
        .lock()
        .map(|p| p.global_profile.overlay_notifications)
        .unwrap_or(true);
    if !enabled {
        return;
    }
    show_on_overlay(app, notif);
}

/// What the message was waiting for has happened.
pub fn close(app: &AppHandle, name: &str) {
    let _ = app.emit("vesper://notify-close", name);
    let mut pending = PENDING.lock().unwrap_or_else(|e| e.into_inner());
    pending.retain(|n| n.until_closed.as_deref() != Some(name));
    drop(pending);
    if HELD.swap(false, Ordering::SeqCst) {
        let gen = HIDE_GEN.fetch_add(1, Ordering::SeqCst) + 1;
        hide_later(app, gen, HIDE_GRACE_MS);
    }
}

/// Explicitly displays a notification on the Windows overlay (used by the Settings test button).
pub fn notify_overlay_now(app: &AppHandle, notif: OverlayNotification) {
    show_on_overlay(app, notif);
}

/// Called by `overlay.ts` once its listener is registered; returns any notifications queued during startup.
pub fn mark_ready_and_drain() -> Vec<OverlayNotification> {
    OVERLAY_READY.store(true, Ordering::SeqCst);
    let mut guard = PENDING.lock().unwrap_or_else(|e| e.into_inner());
    std::mem::take(&mut *guard)
}

fn show_on_overlay(app: &AppHandle, mut notif: OverlayNotification) {
    let scale = app
        .state::<AppState>()
        .persisted
        .lock()
        .map_or(100, |p| p.global_profile.message_scale.clamp(100, 200));
    let duration = clamp_duration(notif.duration_ms.unwrap_or(DEFAULT_DURATION_MS));
    notif.duration_ms = Some(duration * u64::from(scale) / 100);
    show_on_overlay_attempt(app, notif, 0);
}

fn show_on_overlay_attempt(app: &AppHandle, notif: OverlayNotification, attempt: u8) {
    let duration = notif.duration_ms.unwrap_or(DEFAULT_DURATION_MS);
    let held = notif.until_closed.is_some();
    if held {
        HELD.store(true, Ordering::SeqCst);
    }
    let gen = HIDE_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let app_for_ui = app.clone();
    let app_for_hide = app.clone();
    let notif_for_retry = notif.clone();

    let _ = app.run_on_main_thread(move || {
        let win = match ensure_overlay_window(&app_for_ui) {
            Ok(w) => w,
            Err(err) => {
                if attempt < MAX_OVERLAY_RETRIES {
                    let retry_app = app_for_ui.clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_millis(650));
                        show_on_overlay_attempt(&retry_app, notif_for_retry, attempt + 1);
                    });
                } else {
                    logs::error(format!("Overlay : {err}"));
                }
                return;
            }
        };

        #[cfg(windows)]
        if let Ok(hwnd) = win.hwnd() {
            let cut = tv_margin(&app_for_ui);
            let on_tv = app_for_ui.state::<AppState>().tv_mode_active.load(Ordering::SeqCst);
            show_over_front_app(hwnd.0 as isize, |screen, _| {
                let (left, top, right, bottom) = inside_margin(screen, cut);
                overlay_rect_for_monitor(left, top, right, bottom, seen_from_afar(screen, on_tv))
            });
        }

        if OVERLAY_READY.load(Ordering::SeqCst) {
            let _ = app_for_ui.emit_to(OVERLAY_LABEL, "vesper://overlay-notify", &notif);
        } else {
            let mut pending = PENDING.lock().unwrap_or_else(|e| e.into_inner());
            if pending.len() >= MAX_PENDING {
                pending.remove(0);
            }
            pending.push(notif);
        }
    });

    if !held {
        hide_later(&app_for_hide, gen, duration + HIDE_GRACE_MS);
    }
}

/// Hides the window, unless a message came since or one of them still waits.
fn hide_later(app: &AppHandle, gen: u64, after_ms: u64) {
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(after_ms));
        let app_hide = app.clone();
        let _ = app.run_on_main_thread(move || {
            if HIDE_GEN.load(Ordering::SeqCst) != gen || HELD.load(Ordering::SeqCst) {
                return;
            }
            if let Some(win) = app_hide.get_webview_window(OVERLAY_LABEL) {
                #[cfg(windows)]
                if let Ok(hwnd) = win.hwnd() {
                    win32::hide(hwnd.0 as isize);
                    return;
                }
                let _ = win.hide();
            }
        });
    });
}

fn ensure_overlay_window(app: &AppHandle) -> Result<tauri::WebviewWindow, String> {
    if let Some(win) = app.get_webview_window(OVERLAY_LABEL) {
        return Ok(win);
    }
    OVERLAY_READY.store(false, Ordering::SeqCst);
    let builder = WebviewWindowBuilder::new(
        app,
        OVERLAY_LABEL,
        WebviewUrl::App("overlay.html".into()),
    )
    .title("Vesper — Notifications")
    .inner_size(440.0, 320.0);
    build_over_apps(app, builder)
}

/// Hidden, transparent window that stays over other apps, never takes the focus and lets clicks through.
pub(crate) fn build_over_apps<'a>(
    app: &AppHandle,
    mut builder: WebviewWindowBuilder<'a, tauri::Wry, AppHandle>,
) -> Result<tauri::WebviewWindow, String> {
    // WebView2 refuses (0x8007139F) a second window whose browser options differ from the first one's
    let main_window = app.config().app.windows.first();
    if let Some(args) = main_window.and_then(|w| w.additional_browser_args.as_deref()) {
        builder = builder.additional_browser_args(args);
    }
    let win = builder
    .transparent(true)
    .decorations(false)
    .shadow(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .resizable(false)
    .focused(false)
    .visible(false)
    .build()
    .map_err(|e| e.to_string())?;
    let _ = win.set_ignore_cursor_events(true);
    #[cfg(windows)]
    if let Ok(hwnd) = win.hwnd() {
        win32::apply_stealth_styles(hwnd.0 as isize);
    }
    Ok(win)
}

/// Shows such a window on the screen of the app in front. `place` gets this screen and the cursor.
#[cfg(windows)]
pub(crate) fn show_over_front_app(
    raw_hwnd: isize,
    place: impl Fn((i32, i32, i32, i32), Option<(i32, i32)>) -> (i32, i32, i32, i32),
) {
    win32::configure_and_show(raw_hwnd, place);
}

#[cfg(windows)]
pub(crate) fn hide_window(raw_hwnd: isize) {
    win32::hide(raw_hwnd);
}

/// Edges the TV cuts, in thousandths of the screen. None at the desk.
fn tv_margin(app: &AppHandle) -> u32 {
    let state = app.state::<AppState>();
    if !state.tv_mode_active.load(Ordering::SeqCst) {
        return 0;
    }
    let margin = state.persisted.lock().map_or(0, |p| p.global_profile.tv_margin);
    margin.min(80)
}

fn inside_margin((left, top, right, bottom): (i32, i32, i32, i32), margin: u32) -> (i32, i32, i32, i32) {
    let part = |size: i32| size * margin as i32 / 1000;
    let (x, y) = (part(right - left), part(bottom - top));
    (left + x, top + y, right - x, bottom - y)
}

/// Share of the screen the window takes. `notifications.css` divides it by as many `rem`: 1 rem is 1 % of the screen, as in the app
const WIDTH_SHARE: f64 = 0.28;
/// Messages grow by as much on a screen seen from afar
const AFAR_SCALE: f64 = 1.25;

/// The TV, or a 4K screen: usually a large one, away from the player.
fn seen_from_afar((_, top, _, bottom): (i32, i32, i32, i32), on_tv: bool) -> bool {
    on_tv || bottom - top >= 2160
}

/// Computes the top-right physical rectangle `(x, y, width, height)` for the overlay on a given monitor.
/// Everything follows the screen, whatever its resolution. An ultrawide one counts as 16:9.
pub fn overlay_rect_for_monitor(left: i32, top: i32, right: i32, bottom: i32, afar: bool) -> (i32, i32, i32, i32) {
    let mon_w = (right - left).max(640);
    let mon_h = (bottom - top).max(480);
    let base = f64::from(mon_w).min(f64::from(mon_h) * 16.0 / 9.0);
    let width = (base * WIDTH_SHARE * if afar { AFAR_SCALE } else { 1.0 }).round().max(380.0) as i32;
    let height = (f64::from(width) * 0.85).round() as i32;
    // The window already keeps room for the shadow of its messages
    let margin = (base * 0.013).round() as i32;
    let x = (right - width - margin).max(left);
    let y = top + margin;
    (x, y, width.min(mon_w), height.min(mon_h))
}

#[derive(Debug, Default)]
struct BatteryAlertState {
    /// Last level announced
    told: Option<u8>,
    /// Already low the last time
    was_low: bool,
}

impl BatteryAlertState {
    /// Returns the battery once at 20 %, then once at 10 %, while discharging.
    fn update(&mut self, battery: Option<playstation::PadBattery>) -> Option<playstation::PadBattery> {
        let Some(bat) = battery else {
            *self = Self::default();
            return None;
        };
        if bat.charging || bat.percent >= LOW_BATTERY_REARM {
            *self = Self::default();
            return None;
        }
        let level = LOW_BATTERY.into_iter().find(|l| bat.percent <= *l)?;
        // Just turned on, an Xbox controller may be called empty for a moment
        if !std::mem::replace(&mut self.was_low, true) && bat.rough {
            return None;
        }
        if self.told.is_some_and(|told| told <= level) {
            return None;
        }
        self.told = Some(level);
        Some(bat)
    }
}

/// Follows each controller on its own: the second one going flat must not hide behind the first.
/// The same as in the menus (controller-help.ts).
const PAD_BATTERY_IMAGE: &str = "assets/notifications/pad-battery.svg";

#[derive(Debug, Default)]
struct PadAlerts(HashMap<String, BatteryAlertState>);

impl PadAlerts {
    /// The controllers to speak about now.
    fn update(&mut self, pads: Vec<gamepad::PadLevel>) -> Vec<(gamepad::PadLevel, playstation::PadBattery)> {
        self.0.retain(|id, _| pads.iter().any(|p| p.id == *id));
        pads.into_iter()
            .filter_map(|pad| {
                let low = self.0.entry(pad.id.clone()).or_default().update(pad.battery)?;
                Some((pad, low))
            })
            .collect()
    }
}

/// Lightweight background monitor for in-game battery alerts (controller + PC/handheld battery).
pub fn start_monitors(app: AppHandle) {
    std::thread::spawn(move || {
        let mut pad_alerts = PadAlerts::default();
        let mut pc_battery_state = BatteryAlertState::default();
        loop {
            std::thread::sleep(Duration::from_secs(25));
            let pads = gamepad::pad_levels();
            let several = pads.len() > 1;
            for (pad, bat) in pad_alerts.update(pads) {
                if !gamepad::is_vesper_foreground() {
                    let advice = if bat.rough {
                        tr!("Rechargez-la ou changez ses piles")
                    } else {
                        tr!("{percent} % restants · Branchez la manette", percent = bat.percent)
                    };
                    notify(
                        &app,
                        OverlayNotification::new(
                            "battery",
                            if bat.percent <= LOW_BATTERY[0] {
                                tr!("Manette presque vide")
                            } else {
                                tr!("Batterie de la manette faible")
                            },
                        )
                        .body(if several { format!("{} · {advice}", pad.name) } else { advice })
                        .thumb(Some(PAD_BATTERY_IMAGE.to_string()))
                        .duration_ms(6000),
                    );
                }
            }
            let sys_bat = crate::handheld::battery();
            let sys_sample = sys_bat.present.then_some(playstation::PadBattery {
                percent: sys_bat.percent,
                charging: sys_bat.charging || sys_bat.plugged_in,
                rough: false,
            });
            if let Some(bat) = pc_battery_state.update(sys_sample) {
                notify(
                    &app,
                    OverlayNotification::new(
                        "battery",
                        if bat.percent <= LOW_BATTERY[0] {
                            tr!("Batterie du PC presque vide")
                        } else {
                            tr!("Batterie du PC faible")
                        },
                    )
                    .body(tr!("{percent} % restants · Branchez le chargeur", percent = bat.percent))
                    .duration_ms(6500),
                );
            }
        }
    });
}

#[cfg(windows)]
mod win32 {
    use std::mem::size_of;
    use windows::Win32::Foundation::{HWND, POINT};
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetCursorPos, GetForegroundWindow, GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, ShowWindow,
        GWL_EXSTYLE, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOOWNERZORDER, SWP_SHOWWINDOW, SW_HIDE,
        WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
    };

    fn as_hwnd(raw: isize) -> HWND {
        HWND(raw as *mut _)
    }

    pub fn apply_stealth_styles(raw_hwnd: isize) {
        let hwnd = as_hwnd(raw_hwnd);
        unsafe {
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let desired = (ex & !(WS_EX_APPWINDOW.0 as isize))
                | (WS_EX_NOACTIVATE.0 as isize)
                | (WS_EX_TRANSPARENT.0 as isize)
                | (WS_EX_TOOLWINDOW.0 as isize)
                | (WS_EX_TOPMOST.0 as isize);
            if desired != ex {
                let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, desired);
            }
        }
    }

    pub fn configure_and_show(
        raw_hwnd: isize,
        place: impl Fn((i32, i32, i32, i32), Option<(i32, i32)>) -> (i32, i32, i32, i32),
    ) {
        apply_stealth_styles(raw_hwnd);
        let hwnd = as_hwnd(raw_hwnd);
        unsafe {
            let fg = GetForegroundWindow();
            let monitor = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            let screen = if GetMonitorInfoW(monitor, &mut info).as_bool() {
                let r = info.rcMonitor;
                (r.left, r.top, r.right, r.bottom)
            } else {
                (0, 0, 1920, 1080)
            };
            let mut point = POINT::default();
            let cursor = GetCursorPos(&mut point).is_ok().then_some((point.x, point.y));
            let (x, y, w, h) = place(screen, cursor);

            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                x,
                y,
                w,
                h,
                SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOOWNERZORDER,
            );
        }
    }

    pub fn hide(raw_hwnd: isize) {
        unsafe {
            let _ = ShowWindow(as_hwnd(raw_hwnd), SW_HIDE);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::playstation::PadBattery;

    #[test]
    fn battery_alerts_at_20_then_10_and_rearm_when_charged() {
        let mut s = BatteryAlertState::default();
        let mut at = |percent, charging| s.update(Some(PadBattery { percent, charging, rough: false })).map(|b| b.percent);
        assert_eq!(at(40, false), None);
        assert_eq!(at(20, false), Some(20));
        assert_eq!(at(15, false), None);
        assert_eq!(at(10, false), Some(10));
        assert_eq!(at(5, false), None);
        assert_eq!(at(20, false), None, "la mesure remonte un peu : rien de nouveau");
        assert_eq!(at(5, true), None);
        assert_eq!(at(5, false), Some(5));
        assert_eq!(at(60, false), None);
        assert_eq!(at(15, false), Some(15));
        s.update(None);
        let mut at = |percent| s.update(Some(PadBattery { percent, charging: false, rough: false }));
        assert!(at(12).is_some());
    }

    #[test]
    fn each_controller_has_its_own_alerts() {
        let pad = |id: &str, percent| gamepad::PadLevel {
            id: id.into(),
            name: id.into(),
            battery: Some(PadBattery { percent, charging: false, rough: false }),
            can_turn_off: false,
        };
        let mut alerts = PadAlerts::default();
        let mut told = |pads| alerts.update(pads).into_iter().map(|(p, _)| p.id).collect::<Vec<_>>();
        assert_eq!(told(vec![pad("a", 15), pad("b", 80)]), ["a"]);
        assert_eq!(told(vec![pad("a", 15), pad("b", 20)]), ["b"], "the first one was already said");
        assert!(told(vec![pad("b", 20)]).is_empty());
        assert_eq!(told(vec![pad("a", 15), pad("b", 20)]), ["a"], "back after being turned off");
    }

    /// Windows may call an Xbox controller empty for a moment after it is turned on.
    #[test]
    fn a_rough_level_must_be_seen_twice() {
        let mut s = BatteryAlertState::default();
        let mut at = |percent| s.update(Some(PadBattery { percent, charging: false, rough: true })).map(|b| b.percent);
        assert_eq!(at(5), None);
        assert_eq!(at(100), None);
        assert_eq!(at(20), None);
        assert_eq!(at(20), Some(20));
        assert_eq!(at(20), None);
        assert_eq!(at(5), Some(5), "it was already low");
    }

    #[test]
    fn overlay_rect_places_top_right_for_1080p_4k_and_negative_monitor() {
        let (x, y, w, h) = overlay_rect_for_monitor(0, 0, 1920, 1080, false);
        assert_eq!((w, h), (538, 457));
        assert_eq!(x, 1920 - w - 25);
        assert_eq!(y, 25);

        let (x4, y4, w4, h4) = overlay_rect_for_monitor(0, 0, 3840, 2160, true);
        assert_eq!((w4, h4), (1344, 1142), "a quarter larger than on a 1080p desk");
        assert_eq!(x4, 3840 - 1344 - 50);
        assert_eq!(y4, 50);

        let (_, _, wide, _) = overlay_rect_for_monitor(0, 0, 3440, 1440, false);
        assert_eq!(wide, 717, "as on a 2560 x 1440 screen");

        let (xn, yn, wn, _hn) = overlay_rect_for_monitor(-1920, 0, 0, 1080, false);
        assert!(xn < 0 && xn + wn < 0);
        assert_eq!(yn, 25);
    }

    #[test]
    fn messages_are_larger_on_the_tv_and_in_4k() {
        assert!(seen_from_afar((0, 0, 3840, 2160), false));
        assert!(seen_from_afar((0, 0, 1920, 1080), true));
        assert!(!seen_from_afar((0, 0, 2560, 1440), false));
    }

    #[test]
    fn messages_stay_inside_what_the_tv_shows() {
        assert_eq!(inside_margin((0, 0, 1920, 1080), 0), (0, 0, 1920, 1080));
        assert_eq!(inside_margin((-1000, 0, 0, 1000), 50), (-950, 50, -50, 950));
    }

    /// Opens both windows, hidden: `cargo test -- --ignored the_overlay_opens_next_to`
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn the_overlay_opens_next_to_the_main_window() {
        let mut context = tauri::generate_context!();
        context.config_mut().identifier = "com.vesper.tv.overlay-test".into();
        let app = tauri::Builder::<tauri::Wry>::default()
            .any_thread()
            .build(context)
            .unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        app.run_return(move |app, event| {
            if let tauri::RunEvent::Ready = event {
                assert!(app.get_webview_window("tv").is_some());
                let (tx, app_ui) = (tx.clone(), app.clone());
                let _ = app.run_on_main_thread(move || {
                    let _ = tx.send(ensure_overlay_window(&app_ui).map(|_| ()));
                    app_ui.exit(0);
                });
            }
        });
        assert_eq!(rx.recv().unwrap(), Ok(()));
    }

    #[test]
    fn duration_is_clamped_to_sensible_bounds() {
        assert_eq!(clamp_duration(200), MIN_DURATION_MS);
        assert_eq!(clamp_duration(4500), 4500);
        assert_eq!(clamp_duration(60000), MAX_DURATION_MS);
    }
}
