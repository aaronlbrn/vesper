//! The screen shown while an update takes the place of Vesper, so that the desk is never seen.
//!
//! Vesper cannot replace itself while it is open. Just before leaving, it copies itself next to the installer and
//! starts this copy, which covers the screen, runs the installer, and leaves once the new Vesper is behind it.
//! The bear sleeps where the launch screen of Vesper wakes it up.
//!
//! The same screen covers the desk while Vesper opens with Windows (`cover_the_opening`). No copy is needed then.

use crate::logs;
use base64::Engine;
use serde::{Deserialize, Serialize};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};

/// First argument of the copy; its order follows
const FLAG: &str = "--update-screen";
/// Never the name of Vesper: the installer closes every program that has it
pub const FILE: &str = "ecran.exe";

const SHOWN: &str = "Local\\VesperUpdateScreenShown";
const LEAVE: &str = "Local\\VesperUpdateScreenLeave";

/// The copy must cover the screen before Vesper leaves
const SHOW_PATIENCE: Duration = Duration::from_secs(5);
const CLOSE_PATIENCE: Duration = Duration::from_secs(15);
/// Beyond, the installer is stuck: it is left alone, and the desk is given back
const INSTALL_PATIENCE: Duration = Duration::from_secs(5 * 60);
/// The installer opens Vesper itself. Without news, it is asked again: harmless if it is already there
const OPEN_PATIENCE: Duration = Duration::from_secs(25);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Order {
    installer: PathBuf,
    version: String,
    /// Arguments of the new Vesper
    reopen: Vec<String>,
    /// The Vesper that leaves
    process: u32,
    app: PathBuf,
    /// None: the main screen
    area: Option<Area>,
}

impl Order {
    fn to_arg(&self) -> String {
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(serde_json::to_vec(self).unwrap_or_default())
    }

    fn from_args(args: &[String]) -> Option<Self> {
        let at = args.iter().position(|arg| arg == FLAG)?;
        let json = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(args.get(at + 1)?).ok()?;
        serde_json::from_slice(&json).ok()
    }
}

/// The arguments of Vesper are plain flags; nothing else goes through the command line of the installer.
pub fn plain_flags(args: impl IntoIterator<Item = String>) -> Vec<String> {
    args.into_iter().filter(|a| a.starts_with("--") && !a.contains([' ', '"', '/'])).collect()
}

/// Silent, as an update, then opens Vesper again with these arguments.
pub fn installer_command(installer: &Path, reopen: &[String]) -> Command {
    let mut command = Command::new(installer);
    command.args(["/S", "/UPDATE", "/R", "/ARGS"]).raw_arg(reopen.join(" "));
    command
}

/// Covers the screen and hands the installer over. True: Vesper must leave at once, the installer waits for it.
/// False: nothing has started.
pub fn hand_over(installer: &Path, version: &str, reopen: Vec<String>, area: Option<Area>) -> bool {
    match start(installer, version, reopen, area) {
        Ok(()) => true,
        Err(err) => {
            logs::error(format!("Écran de mise à jour non affiché : {err}"));
            false
        }
    }
}

fn start(installer: &Path, version: &str, reopen: Vec<String>, area: Option<Area>) -> Result<(), String> {
    use windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;
    let app = std::env::current_exe().map_err(|e| e.to_string())?;
    let folder = installer.parent().ok_or("no folder")?;
    let copy = folder.join(FILE);
    std::fs::copy(&app, &copy).map_err(|e| e.to_string())?;
    let shown = Signal::create(SHOWN)?;
    let order = Order {
        installer: installer.to_path_buf(),
        version: version.to_string(),
        reopen: plain_flags(reopen),
        process: std::process::id(),
        app,
        area,
    };
    let mut screen = Command::new(copy)
        .args([FLAG, &order.to_arg()])
        // Its folder would otherwise be the one of Vesper, which must be free
        .current_dir(folder)
        .spawn()
        .map_err(|e| e.to_string())?;
    let _ = unsafe { AllowSetForegroundWindow(screen.id()) };
    if shown.wait(SHOW_PATIENCE) {
        return Ok(());
    }
    // It installs nothing while Vesper is open: it can be stopped safely
    let _ = screen.kill();
    let _ = screen.wait();
    Err("no answer from the copy".to_string())
}

/// This process is the copy. True once its work is over.
pub fn run_if_asked(args: &[String]) -> bool {
    if !args.iter().any(|arg| arg == FLAG) {
        return false;
    }
    if let Some(order) = Order::from_args(args) {
        let language = crate::settings::load_state().0.language;
        crate::official::set_language(if language.is_empty() { crate::lang::of_windows() } else { &language });
        run(order);
    }
    true
}

/// Told by the new Vesper once it can be seen.
pub fn dismiss() {
    if Signal::set_existing(LEAVE) {
        logs::info("Écran d’attente : Vesper est là");
    }
}

/// Whether this Vesper opens behind an update screen, or behind its own.
pub fn is_shown() -> bool {
    Signal::exists(LEAVE)
}

/// If Vesper never shows itself, the desk is given back
const COVER_PATIENCE: Duration = Duration::from_secs(45);

/// Vesper opens with Windows: every screen is covered at once, usually before the desk is there, until `dismiss`.
pub fn cover_the_opening() {
    // After an update, or from a second Vesper which only hands its arguments over
    if is_shown() || is_vesper_open() {
        return;
    }
    let leave = match Signal::create(LEAVE) {
        Ok(leave) => leave,
        Err(err) => return logs::error(format!("Ouverture à découvert : {err}")),
    };
    std::thread::spawn(move || cover(leave, COVER_PATIENCE));
}

fn cover(leave: Signal, patience: Duration) {
    let stage = AtomicU8::new(INSTALLING);
    std::thread::scope(|scope| {
        let stage = &stage;
        scope.spawn(move || {
            if !leave.wait(patience) {
                logs::error("Vesper ne s’est pas montré : le bureau est rendu");
            }
            stage.store(LEAVING, Ordering::SeqCst);
        });
        if let Err(err) = window::show(None, None, stage) {
            logs::error(format!("Ouverture à découvert : {err}"));
        }
    });
}

/// The lock of `tauri-plugin-single-instance`, for the identifier of `tauri.conf.json`.
fn is_vesper_open() -> bool {
    use windows::core::w;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};
    unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, w!("com.vesper.tv-sim")) }
        .map(|lock| {
            let _ = unsafe { CloseHandle(lock) };
        })
        .is_ok()
}

const INSTALLING: u8 = 0;
const FAILED: u8 = 1;
const LEAVING: u8 = 2;

fn run(order: Order) {
    let stage = AtomicU8::new(INSTALLING);
    // Before Vesper leaves: the new one looks for it
    let leave = Signal::create(LEAVE);
    std::thread::scope(|scope| {
        let (order, stage) = (&order, &stage);
        scope.spawn(move || {
            match leave {
                Ok(leave) => install(order, &leave, stage),
                Err(err) => logs::error(format!("Écran de mise à jour : {err}")),
            }
            stage.store(LEAVING, Ordering::SeqCst);
        });
        if let Err(err) = window::show(Some(&order.version), order.area, stage) {
            logs::error(format!("Écran de mise à jour : {err}"));
        }
    });
}

fn install(order: &Order, leave: &Signal, stage: &AtomicU8) {
    if !wait_for_exit(order.process, CLOSE_PATIENCE) {
        logs::error("Vesper ne s’est pas fermé : l’installateur le fermera");
    }
    logs::info(format!("Installation de Vesper {}…", order.version));
    match run_installer(order) {
        Ok(()) => {
            if leave.wait(OPEN_PATIENCE) {
                return;
            }
            logs::error("Le nouveau Vesper ne s’est pas montré");
        }
        Err(Stopped::Stuck) => {
            logs::error("L’installateur ne répond plus");
            give_desk_back();
            return;
        }
        Err(Stopped::Failed(err)) => {
            logs::error(format!("Installation échouée : {err}"));
            stage.store(FAILED, Ordering::SeqCst);
        }
    }
    match Command::new(&order.app).args(&order.reopen).spawn() {
        Ok(_) => {
            leave.wait(OPEN_PATIENCE);
        }
        Err(err) => {
            logs::error(format!("Vesper ne se rouvre pas : {err}"));
            give_desk_back();
        }
    }
}

enum Stopped {
    Failed(String),
    Stuck,
}

fn run_installer(order: &Order) -> Result<(), Stopped> {
    let failed = |err: std::io::Error| Stopped::Failed(err.to_string());
    let mut installer = installer_command(&order.installer, &order.reopen).spawn().map_err(failed)?;
    let since = Instant::now();
    while since.elapsed() < INSTALL_PATIENCE {
        match installer.try_wait().map_err(failed)? {
            Some(status) if status.success() => return Ok(()),
            Some(status) => return Err(Stopped::Failed(status.to_string())),
            None => std::thread::sleep(Duration::from_millis(100)),
        }
    }
    Err(Stopped::Stuck)
}

/// Vesper left the TV on for the next one, which will not come.
fn give_desk_back() {
    if crate::switcher::has_pending_recovery_snapshot() {
        if let Err(err) = crate::switcher::restore_desktop_snapshot() {
            logs::error(format!("Bureau non rendu : {err}"));
        }
    }
}

fn wait_for_exit(process: u32, patience: Duration) -> bool {
    use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_SYNCHRONIZE, false, process) else {
            return true;
        };
        let gone = WaitForSingleObject(handle, patience.as_millis() as u32) == WAIT_OBJECT_0;
        let _ = CloseHandle(handle);
        gone
    }
}

/// A named event of Windows, seen by both programs. Once set, it stays set.
struct Signal(windows::Win32::Foundation::HANDLE);

// A handle of the kernel can be used from any thread
unsafe impl Send for Signal {}

impl Signal {
    fn create(name: &str) -> Result<Self, String> {
        use windows::Win32::System::Threading::{CreateEventW, ResetEvent};
        unsafe {
            let event = CreateEventW(None, true, false, &windows::core::HSTRING::from(name)).map_err(|e| e.to_string())?;
            let _ = ResetEvent(event);
            Ok(Self(event))
        }
    }

    fn open(name: &str) -> Option<Self> {
        use windows::Win32::System::Threading::{OpenEventW, EVENT_MODIFY_STATE};
        unsafe { OpenEventW(EVENT_MODIFY_STATE, false, &windows::core::HSTRING::from(name)) }.ok().map(Self)
    }

    fn exists(name: &str) -> bool {
        Self::open(name).is_some()
    }

    fn set_existing(name: &str) -> bool {
        Self::open(name).is_some_and(|signal| unsafe { windows::Win32::System::Threading::SetEvent(signal.0) }.is_ok())
    }

    fn wait(&self, patience: Duration) -> bool {
        use windows::Win32::Foundation::WAIT_OBJECT_0;
        use windows::Win32::System::Threading::WaitForSingleObject;
        unsafe { WaitForSingleObject(self.0, patience.as_millis() as u32) == WAIT_OBJECT_0 }
    }
}

impl Drop for Signal {
    fn drop(&mut self) {
        let _ = unsafe { windows::Win32::Foundation::CloseHandle(self.0) };
    }
}

mod window {
    use super::painting::{Artist, Canvas};
    use super::{Area, Signal, FAILED, LEAVING, SHOWN};
    use std::sync::atomic::{AtomicU8, Ordering};
    use std::time::{Duration, Instant};
    use windows::core::{w, PCWSTR};
    use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        CreateSolidBrush, GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, UpdateWindow, ValidateRect, HMONITOR, MONITORINFO,
        MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::SystemInformation::GetLocalTime;
    use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
    use windows::Win32::UI::WindowsAndMessaging::*;

    const APPEAR: Duration = Duration::from_millis(250);
    const DISAPPEAR: Duration = Duration::from_millis(600);

    unsafe extern "system" fn on_message(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        match msg {
            // Alt+F4 would show the desk in the middle of the update
            WM_CLOSE => LRESULT(0),
            WM_ERASEBKGND => LRESULT(1),
            WM_PAINT => {
                let _ = ValidateRect(Some(hwnd), None);
                LRESULT(0)
            }
            WM_SETCURSOR => {
                SetCursor(None);
                LRESULT(1)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    /// Same, but Windows paints it: one plain color.
    unsafe extern "system" fn on_plain_message(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        match msg {
            WM_ERASEBKGND | WM_PAINT => DefWindowProcW(hwnd, msg, wparam, lparam),
            _ => on_message(hwnd, msg, wparam, lparam),
        }
    }

    pub(super) const PLAIN: PCWSTR = w!("VesperPlainScreen");

    /// Every screen at once.
    pub(super) fn everywhere() -> Area {
        let size = |index| unsafe { GetSystemMetrics(index) };
        Area {
            x: size(SM_XVIRTUALSCREEN),
            y: size(SM_YVIRTUALSCREEN),
            width: size(SM_CXVIRTUALSCREEN),
            height: size(SM_CYVIRTUALSCREEN),
        }
    }

    /// The sky of the bear without the bear, for all the screens.
    unsafe fn plain_window(instance: HINSTANCE) -> windows::core::Result<HWND> {
        let sky = super::painting::sky_at(GetLocalTime().wHour).base;
        // Windows writes its colors the other way around
        let color = COLORREF((sky & 0xff) << 16 | (sky & 0xff00) | sky >> 16);
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(on_plain_message),
            hInstance: instance,
            lpszClassName: PLAIN,
            hbrBackground: CreateSolidBrush(color),
            ..Default::default()
        });
        let at = everywhere();
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            PLAIN,
            w!("Vesper"),
            WS_POPUP,
            at.x,
            at.y,
            at.width,
            at.height,
            None,
            None,
            Some(instance),
            None,
        )?;
        SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA)?;
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        let _ = UpdateWindow(hwnd);
        Ok(hwnd)
    }

    fn area_of(monitor: HMONITOR) -> Option<Area> {
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool().then(|| {
            let r = info.rcMonitor;
            Area { x: r.left, y: r.top, width: r.right - r.left, height: r.bottom - r.top }
        })
    }

    /// Opacity while coming, then while leaving.
    pub(super) fn opacity(shown_for: Duration, leaving_for: Option<Duration>) -> f32 {
        let coming = (shown_for.as_secs_f32() / APPEAR.as_secs_f32()).min(1.0);
        let leaving = leaving_for.map_or(1.0, |t| (1.0 - t.as_secs_f32() / DISAPPEAR.as_secs_f32()).max(0.0));
        coming * leaving
    }

    /// Returns once the work is over and the screen has faded away. Without a version, Vesper opens with Windows:
    /// nothing is written, and the desk must not be seen for an instant, on any screen.
    pub fn show(version: Option<&str>, area: Option<Area>, stage: &AtomicU8) -> Result<(), String> {
        unsafe { show_window(version, area, stage) }.map_err(|e| e.to_string())
    }

    unsafe fn show_window(version: Option<&str>, area: Option<Area>, stage: &AtomicU8) -> windows::core::Result<()> {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance = GetModuleHandleW(None)?;
        let opening = version.is_none();
        // First: the bear takes a moment to be drawn
        let plain = if opening { Some(plain_window(instance.into())?) } else { None };
        let class = w!("VesperUpdateScreen");
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(on_message),
            hInstance: instance.into(),
            lpszClassName: class,
            ..Default::default()
        });
        let mut area = area
            .or_else(|| area_of(MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY)))
            .unwrap_or(Area { x: 0, y: 0, width: 1920, height: 1080 });
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            class,
            w!("Vesper"),
            WS_POPUP,
            area.x,
            area.y,
            area.width,
            area.height,
            None,
            None,
            Some(instance.into()),
            None,
        )?;
        SetLayeredWindowAttributes(hwnd, COLORREF(0), 0, LWA_ALPHA)?;
        let artist = Artist::new()?;
        let mut canvas = artist.canvas(hwnd, area.width, area.height)?;
        let installing = version.map(|version| tr!("Installation de Vesper {version}…", version)).unwrap_or_default();
        let failed = tr!("La mise à jour n’a pas pu s’installer. Vesper se rouvre…");

        let since = Instant::now();
        let mut leaving: Option<Instant> = None;
        let mut told = false;
        let mut msg = MSG::default();
        let mut last_look = Instant::now();
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        loop {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&msg);
            }
            let stage = stage.load(Ordering::SeqCst);
            if stage == LEAVING && leaving.is_none() {
                leaving = Some(Instant::now());
            }
            // The TV may change its resolution when the new Vesper takes it back
            if last_look.elapsed() > Duration::from_millis(if opening { 50 } else { 200 }) {
                last_look = Instant::now();
                if let Some(now) = area_of(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST)).filter(|now| *now != area) {
                    area = now;
                    SetWindowPos(hwnd, Some(HWND_TOPMOST), now.x, now.y, now.width, now.height, SWP_NOACTIVATE)?;
                    canvas = artist.canvas(hwnd, now.width, now.height)?;
                }
                if let Some(plain) = plain {
                    // The taskbar arrives meanwhile, and wants to be above everything too
                    let stay = SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE;
                    let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, stay);
                    let at = everywhere();
                    let _ = SetWindowPos(plain, Some(hwnd), at.x, at.y, at.width, at.height, SWP_NOACTIVATE);
                }
            }
            let text = if stage == FAILED { &failed } else { &installing };
            if canvas.paint(text, since.elapsed()).is_err() {
                // The graphics card was lost, e.g. by a new driver
                std::thread::sleep(Duration::from_millis(100));
                canvas = artist.canvas(hwnd, area.width, area.height)?;
            }
            let opacity = opacity(since.elapsed(), leaving.map(|t| t.elapsed()));
            SetLayeredWindowAttributes(hwnd, COLORREF(0), (opacity * 255.0) as u8, LWA_ALPHA)?;
            if let (Some(plain), Some(_)) = (plain, leaving) {
                SetLayeredWindowAttributes(plain, COLORREF(0), (opacity * 255.0) as u8, LWA_ALPHA)?;
            }
            if !told && since.elapsed() >= APPEAR {
                told = true;
                Signal::set_existing(SHOWN);
            }
            if leaving.is_some_and(|t| t.elapsed() >= DISAPPEAR) {
                break;
            }
            // Drawing waits for the screen; this one is for when it does not
            std::thread::sleep(Duration::from_millis(4));
        }
        if let Some(plain) = plain {
            let _ = DestroyWindow(plain);
        }
        DestroyWindow(hwnd)
    }

    impl Artist {
        fn canvas(&self, hwnd: HWND, width: i32, height: i32) -> windows::core::Result<Canvas> {
            let hour = unsafe { GetLocalTime() }.wHour;
            Canvas::new(self, self.window_target(hwnd, width as u32, height as u32)?, width as f32, height as f32, hour)
        }
    }
}

mod painting {
    use std::time::Duration;
    use windows::core::{w, Interface, Result, PCWSTR};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Direct2D::Common::*;
    use windows::Win32::Graphics::Direct2D::*;
    use windows::Win32::Graphics::DirectWrite::*;
    use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
    use windows_numerics::{Matrix3x2, Vector2};

    /// The bear and the name are the ones of the launch screen, at the same place
    const PAGE: &str = include_str!("../../src/index.html");
    const SORA: &[u8] = include_bytes!("../../src/assets/fonts/sora.woff2");

    // The colors of `.boot` in styles.css
    const BODY: u32 = 0x2f56cc;
    const SCREEN: u32 = 0x0a1233;
    const EYES: u32 = 0x7f9bea;
    const NAME: u32 = 0xffffff;
    const TEXT: u32 = 0xc9cfda;
    const ACCENT: u32 = 0x7db4ff;
    const GLOW: u32 = 0x487ce8;

    // The sizes of `.boot` in styles.css, in rem
    const BEAR: f32 = 22.0;
    const GAP: f32 = 3.4;
    const NAME_WIDTH: f32 = 20.0;
    const NAME_HEIGHT: f32 = NAME_WIDTH * 705.0 / 3085.0;

    const BAR_WIDTH: f32 = 18.0;
    const BAR_HEIGHT: f32 = 0.3;
    const BAR_LAP: f32 = 2.2;
    const BREATH: f32 = 4.2;

    /// The sky of the launch screen at an hour: `.boot[data-sky]` in styles.css.
    pub(super) struct Sky {
        pub(super) base: u32,
        light: u32,
        strength: f32,
        /// Center, radii and end of the light, as parts of the screen
        center: (f32, f32),
        radii: (f32, f32),
        end: f32,
    }

    pub(super) fn sky_at(hour: u16) -> Sky {
        match hour {
            5..=8 => Sky { base: 0x0f1942, light: 0xa46c98, strength: 0.24, center: (0.5, 1.0), radii: (0.9, 0.8), end: 0.64 },
            9..=17 => Sky { base: 0x0d1840, light: 0x487ce8, strength: 0.22, center: (0.5, 0.15), radii: (0.85, 0.75), end: 0.65 },
            18..=21 => Sky { base: 0x101438, light: 0x8c52b2, strength: 0.24, center: (0.65, 0.95), radii: (0.9, 0.8), end: 0.65 },
            _ => Sky { base: 0x070d26, light: 0x243e94, strength: 0.2, center: (0.5, 0.25), radii: (0.8, 0.7), end: 0.68 },
        }
    }

    /// The first drawing at or after a class in the launch screen.
    pub(super) fn drawing_of(class: &str) -> Option<&'static str> {
        let (_, after) = PAGE.split_once(&format!("class=\"{class}\""))?;
        after.split_once(" d=\"")?.1.split_once('"').map(|(d, _)| d)
    }

    #[derive(Debug, Clone, Copy, PartialEq)]
    pub(super) enum Step {
        Move(f32, f32),
        Line(f32, f32),
        Curve([f32; 4]),
        Close,
    }

    /// The steps of a drawing made of `M`, `L`, `H`, `V`, `Q` and `Z`.
    pub(super) fn steps_of(d: &str) -> Option<Vec<Step>> {
        let mut steps = Vec::new();
        let (mut x, mut y) = (0.0, 0.0);
        let mut rest = d.trim();
        while let Some(command) = rest.chars().next() {
            let after = &rest[command.len_utf8()..];
            let end = after.find(|c: char| c.is_ascii_alphabetic()).unwrap_or(after.len());
            let numbers: Vec<f32> = after[..end].split_whitespace().map(|n| n.parse().ok()).collect::<Option<_>>()?;
            rest = &after[end..];
            let size = match command {
                'M' | 'L' => 2,
                'H' | 'V' => 1,
                'Q' => 4,
                'Z' if numbers.is_empty() => {
                    steps.push(Step::Close);
                    continue;
                }
                _ => return None,
            };
            if numbers.is_empty() || !numbers.len().is_multiple_of(size) {
                return None;
            }
            for (i, n) in numbers.chunks(size).enumerate() {
                match command {
                    'H' => x = n[0],
                    'V' => y = n[0],
                    _ => (x, y) = (n[size - 2], n[size - 1]),
                }
                steps.push(match command {
                    'M' if i == 0 => Step::Move(x, y),
                    'Q' => Step::Curve([n[0], n[1], x, y]),
                    _ => Step::Line(x, y),
                });
            }
        }
        (!steps.is_empty()).then_some(steps)
    }

    /// Where the light of the bar is, in widths of its track: it comes from the left and leaves by the right.
    pub(super) fn light_at(elapsed: Duration) -> f32 {
        let lap = (elapsed.as_secs_f32() / BAR_LAP).fract();
        lap * lap * (3.0 - 2.0 * lap) * 1.8 - 0.4
    }

    /// From 0, breathed out, to 1.
    pub(super) fn breath_at(elapsed: Duration) -> f32 {
        (1.0 - (elapsed.as_secs_f32() / BREATH * std::f32::consts::TAU).cos()) / 2.0
    }

    fn color(rgb: u32, a: f32) -> D2D1_COLOR_F {
        let part = |shift: u32| ((rgb >> shift) & 0xff) as f32 / 255.0;
        D2D1_COLOR_F { r: part(16), g: part(8), b: part(0), a }
    }

    pub struct Artist {
        factory: ID2D1Factory,
        writing: IDWriteFactory,
        /// None: Windows is too old to read it
        sora: Option<IDWriteFontCollection>,
        body: ID2D1PathGeometry,
        screen: ID2D1PathGeometry,
        name: ID2D1PathGeometry,
        round: ID2D1StrokeStyle,
    }

    impl Artist {
        pub fn new() -> Result<Self> {
            unsafe {
                let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
                let writing: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
                let round = factory.CreateStrokeStyle(
                    &D2D1_STROKE_STYLE_PROPERTIES {
                        startCap: D2D1_CAP_STYLE_ROUND,
                        endCap: D2D1_CAP_STYLE_ROUND,
                        ..Default::default()
                    },
                    None,
                )?;
                Ok(Self {
                    body: shape(&factory, "boot-body")?,
                    screen: shape(&factory, "boot-screen")?,
                    name: shape(&factory, "boot-name")?,
                    sora: sora(&writing).inspect_err(|e| crate::logs::error(format!("Police Sora illisible : {e}"))).ok(),
                    writing,
                    factory,
                    round,
                })
            }
        }

        fn properties() -> D2D1_RENDER_TARGET_PROPERTIES {
            // One unit is one pixel, whatever the scaling of Windows
            D2D1_RENDER_TARGET_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            }
        }

        pub fn window_target(&self, hwnd: HWND, width: u32, height: u32) -> Result<ID2D1RenderTarget> {
            let window = D2D1_HWND_RENDER_TARGET_PROPERTIES {
                hwnd,
                pixelSize: D2D_SIZE_U { width, height },
                presentOptions: D2D1_PRESENT_OPTIONS_NONE,
            };
            let mut properties = Self::properties();
            properties.pixelFormat.alphaMode = D2D1_ALPHA_MODE_IGNORE;
            unsafe { self.factory.CreateHwndRenderTarget(&properties, &window) }?.cast()
        }

        #[cfg(test)]
        pub fn picture_target(&self, picture: &windows::Win32::Graphics::Imaging::IWICBitmap) -> Result<ID2D1RenderTarget> {
            unsafe { self.factory.CreateWicBitmapRenderTarget(picture, &Self::properties()) }
        }

        #[cfg(test)]
        pub fn has_sora(&self) -> bool {
            self.sora.is_some()
        }
    }

    /// The font of the interface, as it is delivered with it: nothing is installed in Windows.
    unsafe fn sora(writing: &IDWriteFactory) -> Result<IDWriteFontCollection> {
        let factory: IDWriteFactory5 = writing.cast()?;
        let unpacked = factory.UnpackFontFile(DWRITE_CONTAINER_TYPE_WOFF2, SORA.as_ptr().cast(), SORA.len() as u32)?;
        let size = unpacked.GetFileSize()?;
        let (mut data, mut context) = (std::ptr::null_mut(), std::ptr::null_mut());
        unpacked.ReadFileFragment(&mut data, 0, size, &mut context)?;
        let loader = factory.CreateInMemoryFontFileLoader()?;
        factory.RegisterFontFileLoader(&loader)?;
        // Without an owner, the loader keeps its own copy
        let file = loader.CreateInMemoryFontFileReference(&factory, data, size as u32, None);
        unpacked.ReleaseFileFragment(context);
        let builder = factory.CreateFontSetBuilder()?;
        builder.AddFontFile(&file?)?;
        factory.CreateFontCollectionFromFontSet(&builder.CreateFontSet()?)?.cast()
    }

    unsafe fn shape(factory: &ID2D1Factory, class: &str) -> Result<ID2D1PathGeometry> {
        let geometry = factory.CreatePathGeometry()?;
        let sink = geometry.Open()?;
        // Same rule as SVG: the holes turn the other way
        sink.SetFillMode(D2D1_FILL_MODE_WINDING);
        let at = |x, y| Vector2 { X: x, Y: y };
        let mut open = false;
        for step in drawing_of(class).and_then(steps_of).unwrap_or_default() {
            if open && matches!(step, Step::Move(..) | Step::Close) {
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                open = false;
            }
            match step {
                Step::Move(x, y) => {
                    sink.BeginFigure(at(x, y), D2D1_FIGURE_BEGIN_FILLED);
                    open = true;
                }
                Step::Line(x, y) if open => sink.AddLine(at(x, y)),
                Step::Curve([a, b, x, y]) if open => {
                    sink.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT { point1: at(a, b), point2: at(x, y) })
                }
                _ => {}
            }
        }
        if open {
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        }
        sink.Close()?;
        Ok(geometry)
    }

    pub struct Canvas {
        target: ID2D1RenderTarget,
        body: ID2D1PathGeometry,
        screen: ID2D1PathGeometry,
        name: ID2D1PathGeometry,
        round: ID2D1StrokeStyle,
        letters: IDWriteTextFormat,
        brush: ID2D1SolidColorBrush,
        sky: Sky,
        sky_light: ID2D1RadialGradientBrush,
        glow: ID2D1RadialGradientBrush,
        bar_light: ID2D1LinearGradientBrush,
        width: f32,
        height: f32,
        rem: f32,
    }

    impl Canvas {
        pub fn new(artist: &Artist, target: ID2D1RenderTarget, width: f32, height: f32, hour: u16) -> Result<Self> {
            let rem = (width * 0.01).min(height * 0.017778).max(1.0);
            let sky = sky_at(hour);
            let center = Vector2 { X: width / 2.0, Y: (height - (BEAR + GAP + NAME_HEIGHT) * rem) / 2.0 + BEAR / 2.0 * rem };
            unsafe {
                let stops = |stops: &[(f32, u32, f32)]| {
                    let stops: Vec<_> = stops
                        .iter()
                        .map(|&(position, rgb, a)| D2D1_GRADIENT_STOP { position, color: color(rgb, a) })
                        .collect();
                    target.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
                };
                let radial = |center: Vector2, radii: (f32, f32), stops: &ID2D1GradientStopCollection| {
                    let place = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                        center,
                        gradientOriginOffset: Vector2::default(),
                        radiusX: radii.0,
                        radiusY: radii.1,
                    };
                    target.CreateRadialGradientBrush(&place, None, stops)
                };
                let sora = artist.sora.as_ref();
                let family: PCWSTR = if sora.is_some() { w!("Sora") } else { w!("Segoe UI") };
                let letters = artist.writing.CreateTextFormat(
                    family,
                    sora,
                    DWRITE_FONT_WEIGHT_NORMAL,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    1.5 * rem,
                    w!(""),
                )?;
                letters.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
                Ok(Self {
                    sky_light: radial(
                        Vector2 { X: sky.center.0 * width, Y: sky.center.1 * height },
                        (sky.radii.0 * width, sky.radii.1 * height),
                        &stops(&[(0.0, sky.light, sky.strength), (sky.end, sky.light, 0.0)])?,
                    )?,
                    // Several steps: a straight one shows its edge on a TV
                    glow: radial(
                        center,
                        (BEAR * 1.25 * rem, BEAR * 1.25 * rem),
                        &stops(&[(0.0, GLOW, 0.42), (0.35, GLOW, 0.26), (0.65, GLOW, 0.08), (1.0, GLOW, 0.0)])?,
                    )?,
                    bar_light: target.CreateLinearGradientBrush(
                        &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES::default(),
                        None,
                        &stops(&[(0.0, ACCENT, 0.0), (0.5, ACCENT, 1.0), (1.0, ACCENT, 0.0)])?,
                    )?,
                    brush: target.CreateSolidColorBrush(&color(TEXT, 1.0), None)?,
                    body: artist.body.clone(),
                    screen: artist.screen.clone(),
                    name: artist.name.clone(),
                    round: artist.round.clone(),
                    target,
                    letters,
                    sky,
                    width,
                    height,
                    rem,
                })
            }
        }

        pub fn paint(&self, text: &str, elapsed: Duration) -> Result<()> {
            let Self { target, brush, rem, width, height, .. } = self;
            let (rem, width, height) = (*rem, *width, *height);
            let with = |rgb: u32, a: f32| unsafe {
                brush.SetColor(&color(rgb, a));
                brush
            };
            let everything = D2D_RECT_F { left: 0.0, top: 0.0, right: width, bottom: height };
            let breath = breath_at(elapsed);
            unsafe {
                target.BeginDraw();
                target.SetTransform(&Matrix3x2::identity());
                target.Clear(Some(&color(self.sky.base, 1.0)));
                target.FillRectangle(&everything, &self.sky_light);
                self.glow.SetOpacity(0.65 + 0.35 * breath);
                target.FillRectangle(&everything, &self.glow);

                let top = (height - (BEAR + GAP + NAME_HEIGHT) * rem) / 2.0;
                let scale = BEAR * rem / 532.0;
                // It breathes from its feet, which stay on the ground
                let tall = scale * (1.0 + 0.022 * breath);
                let feet = top + 484.0 * scale;
                target.SetTransform(&Matrix3x2 {
                    M11: scale,
                    M12: 0.0,
                    M21: 0.0,
                    M22: tall,
                    M31: (width - BEAR * rem) / 2.0 + 10.0 * scale,
                    M32: feet - 474.0 * tall,
                });
                target.FillGeometry(&self.screen, with(SCREEN, 1.0), None);
                target.FillGeometry(&self.body, with(BODY, 1.0), None);
                for x in [140.0, 296.0] {
                    let eye = |x| Vector2 { X: x, Y: 274.0 };
                    target.DrawLine(eye(x), eye(x + 76.0), with(EYES, 0.75 + 0.25 * breath), 20.0, &self.round);
                }

                let scale = NAME_WIDTH * rem / 3085.0;
                target.SetTransform(&Matrix3x2 {
                    M11: scale,
                    M12: 0.0,
                    M21: 0.0,
                    M22: scale,
                    M31: (width - NAME_WIDTH * rem) / 2.0 - scale,
                    M32: top + (BEAR + GAP) * rem + 500.0 * scale,
                });
                target.FillGeometry(&self.name, with(NAME, 1.0), None);

                target.SetTransform(&Matrix3x2::identity());
                let text_top = height - 8.6 * rem;
                let place = D2D_RECT_F { left: 0.0, top: text_top, right: width, bottom: text_top + 2.4 * rem };
                target.DrawText(
                    &text.encode_utf16().collect::<Vec<u16>>(),
                    &self.letters,
                    &place,
                    with(TEXT, 1.0),
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                    DWRITE_MEASURING_MODE_NATURAL,
                );

                let left = (width - BAR_WIDTH * rem) / 2.0;
                let bar_top = text_top + 3.4 * rem;
                let track = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left,
                        top: bar_top,
                        right: left + BAR_WIDTH * rem,
                        bottom: bar_top + BAR_HEIGHT * rem,
                    },
                    radiusX: BAR_HEIGHT * rem / 2.0,
                    radiusY: BAR_HEIGHT * rem / 2.0,
                };
                target.FillRoundedRectangle(&track, with(NAME, 0.1));
                let light = left + light_at(elapsed) * BAR_WIDTH * rem;
                self.bar_light.SetStartPoint(Vector2 { X: light - 0.4 * BAR_WIDTH * rem, Y: 0.0 });
                self.bar_light.SetEndPoint(Vector2 { X: light + 0.4 * BAR_WIDTH * rem, Y: 0.0 });
                target.FillRoundedRectangle(&track, &self.bar_light);
                target.EndDraw(None, None)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_order_reaches_the_copy_whole() {
        let order = Order {
            installer: r"C:\Users\Zoé \été\installeur.exe".into(),
            version: "0.15.0".into(),
            reopen: vec!["--tv".into()],
            process: 42,
            app: r"C:\Vesper\vesper.exe".into(),
            area: Some(Area { x: -3840, y: 0, width: 3840, height: 2160 }),
        };
        let args = ["ecran.exe".to_string(), FLAG.to_string(), order.to_arg()];
        assert_eq!(Order::from_args(&args), Some(order));
        assert_eq!(Order::from_args(&args[..2]), None);
        assert!(!run_if_asked(&["vesper.exe".to_string(), "--tv".to_string()]));
    }

    #[test]
    fn only_plain_flags_reach_the_new_vesper() {
        let args = ["--tv", "C:\\jeu.exe", "--a \"b\"", "--x/S"].map(String::from);
        assert_eq!(plain_flags(args), ["--tv"]);
    }

    #[test]
    fn the_installer_is_silent_and_opens_vesper_again() {
        let command = installer_command(Path::new("i.exe"), &["--tv".to_string(), "--foreground".to_string()]);
        let args: Vec<_> = command.get_args().map(|a| a.to_string_lossy().to_string()).collect();
        assert_eq!(args, ["/S", "/UPDATE", "/R", "/ARGS", "--tv --foreground"]);
    }

    #[test]
    fn the_installer_does_not_close_the_screen() {
        let own = format!("{}.exe", env!("CARGO_PKG_NAME"));
        assert_ne!(FILE, own);
    }

    #[test]
    fn a_signal_is_heard_by_the_other_program() {
        let name = format!("Local\\VesperTest{}", std::process::id());
        assert!(!Signal::set_existing(&name), "nobody waits");
        let signal = Signal::create(&name).unwrap();
        assert!(!signal.wait(Duration::ZERO));
        assert!(Signal::exists(&name) && !signal.wait(Duration::ZERO), "looking changes nothing");
        assert!(Signal::set_existing(&name));
        assert!(signal.wait(Duration::ZERO));
        drop(signal);
        assert!(!Signal::exists(&name));
    }

    #[test]
    fn the_bear_and_the_name_are_the_ones_of_the_launch_screen() {
        use painting::Step::*;
        for class in ["boot-body", "boot-screen", "boot-name"] {
            let steps = painting::drawing_of(class).and_then(painting::steps_of).expect(class);
            assert!(steps.len() > 20 && matches!(steps[0], Move(..)), "{class}");
        }
        assert_eq!(
            painting::steps_of("M1 2 3 4H5V-6Q1 2 3 4 5 6 7 8Z"),
            Some(vec![Move(1.0, 2.0), Line(3.0, 4.0), Line(5.0, 4.0), Line(5.0, -6.0), Curve([1.0, 2.0, 3.0, 4.0]), Curve([5.0, 6.0, 7.0, 8.0]), Close])
        );
        assert_eq!(painting::steps_of("M1 2C3 4 5 6 7 8Z"), None, "not a drawing it knows");
    }

    #[test]
    fn the_font_of_the_interface_is_read() {
        assert!(painting::Artist::new().unwrap().has_sora());
    }

    #[test]
    fn the_light_of_the_bar_restarts_out_of_sight() {
        assert!(painting::light_at(Duration::ZERO) <= -0.4);
        assert!(painting::light_at(Duration::from_millis(2199)) > 1.39);
    }

    #[test]
    fn the_screen_fades_in_then_out() {
        let ms = Duration::from_millis;
        assert_eq!(window::opacity(ms(0), None), 0.0);
        assert_eq!(window::opacity(ms(9000), None), 1.0);
        assert_eq!(window::opacity(ms(9000), Some(ms(5000))), 0.0);
    }

    /// On a desk of its own, which nobody sees: the screens of this PC are not covered.
    #[test]
    #[ignore = "ouvre de vraies fenêtres, sur un bureau invisible"]
    fn every_screen_is_covered_until_vesper_is_there() {
        use windows::core::{w, PCWSTR};
        use windows::Win32::Foundation::{HWND, RECT};
        use windows::Win32::UI::WindowsAndMessaging::*;
        #[link(name = "user32")]
        extern "system" {
            fn CreateDesktopW(name: PCWSTR, device: usize, mode: usize, flags: u32, access: u32, security: usize) -> isize;
            fn SetThreadDesktop(desk: isize) -> i32;
        }
        const ALL: u32 = 0x1000_0000;
        let desk = unsafe { CreateDesktopW(w!("VesperTestCover"), 0, 0, 0, ALL, 0) };
        assert_ne!(desk, 0);
        let name = format!("Local\\VesperTestCover{}", std::process::id());
        let leave = Signal::create(&name).unwrap();
        let screen = std::thread::spawn(move || {
            assert_ne!(unsafe { SetThreadDesktop(desk) }, 0);
            cover(leave, Duration::from_secs(20));
        });
        let seen = std::thread::spawn(move || unsafe {
            SetThreadDesktop(desk);
            let find = |class: PCWSTR| FindWindowW(class, PCWSTR::null()).ok();
            let since = Instant::now();
            while find(window::PLAIN).is_none() && since.elapsed() < Duration::from_secs(5) {
                std::thread::sleep(Duration::from_millis(1));
            }
            let covered_in = since.elapsed();
            std::thread::sleep(Duration::from_millis(1500));
            let (plain, bear) = (find(window::PLAIN).expect("plain"), find(w!("VesperUpdateScreen")).expect("bear"));
            let look = |hwnd: HWND| {
                let (mut r, mut alpha) = (RECT::default(), 0u8);
                GetWindowRect(hwnd, &mut r).unwrap();
                GetLayeredWindowAttributes(hwnd, None, Some(&mut alpha), None).unwrap();
                let on_top = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0;
                (Area { x: r.left, y: r.top, width: r.right - r.left, height: r.bottom - r.top }, alpha, on_top)
            };
            let above = GetWindow(bear, GW_HWNDNEXT).ok() == Some(plain);
            (covered_in, look(plain), look(bear), above)
        })
        .join();
        assert!(Signal::set_existing(&name));
        let since = Instant::now();
        screen.join().unwrap();
        let (covered_in, plain, bear, above) = seen.unwrap();
        println!("couvert en {covered_in:?}, {:?}, ours {:?}, parti en {:?}", plain.0, bear.0, since.elapsed());
        assert_eq!(plain, (window::everywhere(), 255, true));
        assert!(bear.1 == 255 && bear.2 && above, "l’ours est devant");
        assert!(since.elapsed() < Duration::from_secs(2));
    }

    /// Draws the screen in a picture, to look at it without covering anything: `VESPER_PICTURE=folder`.
    #[test]
    #[ignore]
    fn paints_a_picture() {
        use windows::Win32::Graphics::Imaging::*;
        use windows::Win32::System::Com::*;
        let folder = PathBuf::from(std::env::var("VESPER_PICTURE").unwrap());
        for (name, width, height, hour, ms) in
            [("nuit", 3840u32, 2160u32, 1, 1100), ("jour", 1920, 1200, 14, 2100), ("soir", 1280, 720, 20, 3000), ("matin", 2560, 1440, 7, 700)]
        {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).unwrap();
                let picture = wic.CreateBitmap(width, height, &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnLoad).unwrap();
                let artist = painting::Artist::new().unwrap();
                let target = artist.picture_target(&picture).unwrap();
                let canvas = painting::Canvas::new(&artist, target, width as f32, height as f32, hour).unwrap();
                canvas.paint("Installation de Vesper 0.15.0…", Duration::from_millis(ms)).unwrap();
                let mut pixels = vec![0u8; (width * height * 4) as usize];
                picture.CopyPixels(std::ptr::null(), width * 4, &mut pixels).unwrap();
                let mut file = b"BM".to_vec();
                file.extend((54 + pixels.len() as u32).to_le_bytes());
                file.extend([0u8; 4]);
                file.extend(54u32.to_le_bytes());
                file.extend(40u32.to_le_bytes());
                file.extend((width as i32).to_le_bytes());
                file.extend((-(height as i32)).to_le_bytes());
                file.extend(1u16.to_le_bytes());
                file.extend(32u16.to_le_bytes());
                file.extend([0u8; 24]);
                file.extend(pixels);
                std::fs::write(folder.join(format!("ecran-{name}.bmp")), file).unwrap();
            }
        }
    }
}
