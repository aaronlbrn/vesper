//! The screen shown while an update takes the place of Vesper, so that the desk is never seen.
//!
//! Vesper cannot replace itself while it is open. Just before leaving, it copies itself next to the installer and
//! starts this copy, which covers the screen, runs the installer, and leaves once the new Vesper is behind it.
//! The bear sleeps where the launch screen of Vesper wakes it up.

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
        logs::info("Écran de mise à jour : Vesper est là");
    }
}

/// Whether this Vesper opens behind an update screen.
pub fn is_shown() -> bool {
    Signal::exists(LEAVE)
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
        if let Err(err) = window::show(&order.version, order.area, stage) {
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
    use windows::core::w;
    use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, ValidateRect, HMONITOR, MONITORINFO,
        MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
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

    /// Returns once the work is over and the screen has faded away.
    pub fn show(version: &str, area: Option<Area>, stage: &AtomicU8) -> Result<(), String> {
        unsafe { show_window(version, area, stage) }.map_err(|e| e.to_string())
    }

    unsafe fn show_window(version: &str, area: Option<Area>, stage: &AtomicU8) -> windows::core::Result<()> {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance = GetModuleHandleW(None)?;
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
        let installing = tr!("Installation de Vesper {version}…", version);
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
            if last_look.elapsed() > Duration::from_millis(200) {
                last_look = Instant::now();
                if let Some(now) = area_of(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST)).filter(|now| *now != area) {
                    area = now;
                    SetWindowPos(hwnd, Some(HWND_TOPMOST), now.x, now.y, now.width, now.height, SWP_NOACTIVATE)?;
                    canvas = artist.canvas(hwnd, now.width, now.height)?;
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
        DestroyWindow(hwnd)
    }

    impl Artist {
        fn canvas(&self, hwnd: HWND, width: i32, height: i32) -> windows::core::Result<Canvas> {
            Canvas::new(self, self.window_target(hwnd, width as u32, height as u32)?, width as f32, height as f32)
        }
    }
}

mod painting {
    use std::time::Duration;
    use windows::core::{w, Interface, Result};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Direct2D::Common::*;
    use windows::Win32::Graphics::Direct2D::*;
    use windows::Win32::Graphics::DirectWrite::*;
    use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
    use windows_numerics::{Matrix3x2, Vector2};

    /// The bear is the one of the launch screen, at the same place
    const PAGE: &str = include_str!("../../src/index.html");

    // The colors of `.boot` in styles.css
    const SKY: u32 = 0x0d1840;
    const BODY: u32 = 0x2f56cc;
    const SCREEN: u32 = 0x0a1233;
    const EYES: u32 = 0x7f9bea;
    const TEXT: u32 = 0xf5f6f8;
    const TRACK: u32 = 0x24336b;
    const BAR: u32 = 0x7db4ff;

    // The sizes of `.boot` in styles.css, in rem
    const BEAR: f32 = 22.0;
    const GAP: f32 = 3.4;
    const NAME: f32 = 20.0 * 705.0 / 3085.0;
    const BAR_WIDTH: f32 = 20.0;
    const BAR_HEIGHT: f32 = 0.45;
    const BAR_LAP: f32 = 1.8;

    /// The drawing of a class in the launch screen.
    pub(super) fn drawing_of(class: &str) -> Option<&'static str> {
        let (_, after) = PAGE.split_once(&format!("class=\"{class}\" d=\""))?;
        after.split_once('"').map(|(d, _)| d)
    }

    /// The lines of a drawing made of `M`, `L` and `Z` only.
    pub(super) fn outlines(d: &str) -> Option<Vec<Vec<(f32, f32)>>> {
        let mut all: Vec<Vec<(f32, f32)>> = Vec::new();
        for step in d.split_inclusive(['M', 'L', 'Z']).collect::<Vec<_>>().windows(2) {
            let command = step[0].chars().last()?;
            let numbers = step[1].trim_end_matches(['M', 'L', 'Z']).trim();
            if command == 'Z' {
                continue;
            }
            let (x, y) = numbers.split_once(' ')?;
            let point = (x.parse().ok()?, y.trim().parse().ok()?);
            if command == 'M' {
                all.push(Vec::new());
            }
            all.last_mut()?.push(point);
        }
        (!all.is_empty()).then_some(all)
    }

    /// Where the bar starts and ends, from 0 to 1: it crosses its track, slower at both ends.
    pub(super) fn bar_at(elapsed: Duration) -> (f32, f32) {
        let lap = (elapsed.as_secs_f32() / BAR_LAP).fract();
        let eased = lap * lap * (3.0 - 2.0 * lap);
        let start = eased * 1.35 - 0.35;
        (start.max(0.0), (start + 0.35).min(1.0))
    }

    fn color(rgb: u32) -> D2D1_COLOR_F {
        let part = |shift: u32| ((rgb >> shift) & 0xff) as f32 / 255.0;
        D2D1_COLOR_F { r: part(16), g: part(8), b: part(0), a: 1.0 }
    }

    pub struct Artist {
        factory: ID2D1Factory,
        writing: IDWriteFactory,
        body: ID2D1PathGeometry,
        screen: ID2D1PathGeometry,
        round: ID2D1StrokeStyle,
    }

    impl Artist {
        pub fn new() -> Result<Self> {
            unsafe {
                let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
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
                    writing: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?,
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
    }

    unsafe fn shape(factory: &ID2D1Factory, class: &str) -> Result<ID2D1PathGeometry> {
        let geometry = factory.CreatePathGeometry()?;
        let sink = geometry.Open()?;
        // Same rule as SVG: the holes turn the other way
        sink.SetFillMode(D2D1_FILL_MODE_WINDING);
        for line in drawing_of(class).and_then(outlines).unwrap_or_default() {
            let points: Vec<Vector2> = line.iter().map(|&(x, y)| Vector2 { X: x, Y: y }).collect();
            sink.BeginFigure(points[0], D2D1_FIGURE_BEGIN_FILLED);
            sink.AddLines(&points[1..]);
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        }
        sink.Close()?;
        Ok(geometry)
    }

    pub struct Canvas {
        target: ID2D1RenderTarget,
        body: ID2D1PathGeometry,
        screen: ID2D1PathGeometry,
        round: ID2D1StrokeStyle,
        letters: IDWriteTextFormat,
        brush: ID2D1SolidColorBrush,
        width: f32,
        height: f32,
        rem: f32,
    }

    impl Canvas {
        pub fn new(artist: &Artist, target: ID2D1RenderTarget, width: f32, height: f32) -> Result<Self> {
            let rem = (width * 0.01).min(height * 0.017778).max(1.0);
            unsafe {
                let letters = artist.writing.CreateTextFormat(
                    w!("Segoe UI"),
                    None,
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    1.9 * rem,
                    w!(""),
                )?;
                letters.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
                Ok(Self {
                    brush: target.CreateSolidColorBrush(&color(TEXT), None)?,
                    body: artist.body.clone(),
                    screen: artist.screen.clone(),
                    round: artist.round.clone(),
                    target,
                    letters,
                    width,
                    height,
                    rem,
                })
            }
        }

        pub fn paint(&self, text: &str, elapsed: Duration) -> Result<()> {
            let Self { target, brush, rem, width, .. } = self;
            let (rem, width) = (*rem, *width);
            let with = |rgb: u32| unsafe {
                brush.SetColor(&color(rgb));
                brush
            };
            unsafe {
                target.BeginDraw();
                target.SetTransform(&Matrix3x2::identity());
                target.Clear(Some(&color(SKY)));

                let top = (self.height - (BEAR + GAP + NAME) * rem) / 2.0;
                let scale = BEAR * rem / 532.0;
                target.SetTransform(&Matrix3x2 {
                    M11: scale,
                    M12: 0.0,
                    M21: 0.0,
                    M22: scale,
                    M31: (width - BEAR * rem) / 2.0 + 10.0 * scale,
                    M32: top + 10.0 * scale,
                });
                target.FillGeometry(&self.screen, with(SCREEN), None);
                target.FillGeometry(&self.body, with(BODY), None);
                for x in [140.0, 296.0] {
                    let eye = |x| Vector2 { X: x, Y: 274.0 };
                    target.DrawLine(eye(x), eye(x + 76.0), with(EYES), 20.0, &self.round);
                }

                target.SetTransform(&Matrix3x2::identity());
                let text_top = top + (BEAR + GAP) * rem;
                let place = D2D_RECT_F { left: 0.0, top: text_top, right: width, bottom: text_top + 3.0 * rem };
                target.DrawText(
                    &text.encode_utf16().collect::<Vec<u16>>(),
                    &self.letters,
                    &place,
                    with(TEXT),
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                    DWRITE_MEASURING_MODE_NATURAL,
                );

                let bar = |from: f32, to: f32| {
                    let left = (width - BAR_WIDTH * rem) / 2.0;
                    let top = text_top + 4.4 * rem;
                    D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: left + from * BAR_WIDTH * rem,
                            top,
                            right: left + to * BAR_WIDTH * rem,
                            bottom: top + BAR_HEIGHT * rem,
                        },
                        radiusX: BAR_HEIGHT * rem / 2.0,
                        radiusY: BAR_HEIGHT * rem / 2.0,
                    }
                };
                target.FillRoundedRectangle(&bar(0.0, 1.0), with(TRACK));
                let (from, to) = bar_at(elapsed);
                target.FillRoundedRectangle(&bar(from, to), with(BAR));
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
    fn the_bear_is_the_one_of_the_launch_screen() {
        for class in ["boot-body", "boot-screen"] {
            let lines = painting::drawing_of(class).and_then(painting::outlines).expect(class);
            assert!(lines.iter().all(|line| line.len() > 20), "{class}");
            assert!(lines.iter().flatten().all(|(x, y)| (0.0..=512.0).contains(x) && (0.0..=512.0).contains(y)));
        }
        assert_eq!(painting::outlines("M1 2L3 4Z"), Some(vec![vec![(1.0, 2.0), (3.0, 4.0)]]));
        assert_eq!(painting::outlines("M1 2Q3 4 5 6Z"), None, "curves are not drawn");
    }

    #[test]
    fn the_bar_stays_in_its_track() {
        for ms in (0..4000).step_by(7) {
            let (from, to) = painting::bar_at(Duration::from_millis(ms));
            assert!(0.0 <= from && from <= to && to <= 1.0, "{ms} ms: {from} {to}");
        }
    }

    #[test]
    fn the_screen_fades_in_then_out() {
        let ms = Duration::from_millis;
        assert_eq!(window::opacity(ms(0), None), 0.0);
        assert_eq!(window::opacity(ms(9000), None), 1.0);
        assert_eq!(window::opacity(ms(9000), Some(ms(5000))), 0.0);
    }

    /// Draws the screen in a picture, to look at it without covering anything: `VESPER_PICTURE=folder`.
    #[test]
    #[ignore]
    fn paints_a_picture() {
        use windows::Win32::Graphics::Imaging::*;
        use windows::Win32::System::Com::*;
        let folder = PathBuf::from(std::env::var("VESPER_PICTURE").unwrap());
        for (name, width, height) in [("4k", 3840u32, 2160u32), ("1200p", 1920, 1200), ("720p", 1280, 720)] {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).unwrap();
                let picture = wic.CreateBitmap(width, height, &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnLoad).unwrap();
                let artist = painting::Artist::new().unwrap();
                let target = artist.picture_target(&picture).unwrap();
                let canvas = painting::Canvas::new(&artist, target, width as f32, height as f32).unwrap();
                canvas.paint("Installation de Vesper 0.15.0…", Duration::from_millis(900)).unwrap();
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
