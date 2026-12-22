//! On-screen keyboard shown over a media app (Stremio, Netflix, YouTube TV…).
//!
//! Its window never takes the focus: the text field of the app keeps it. The controller is read by
//! `pointer.rs`, which sends each press here; the page answers with what to type.

use crate::pointer::{self, KeyboardKey};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

pub(crate) const LABEL: &str = "keyboard";
const EVENT: &str = "vesper://app-keyboard";
/// The keyboard of keyboard.css is just under 22 rem tall, and 1 rem = 1 % of the width of its window
const HEIGHT_OF_WIDTH: f64 = 0.22;

static OPEN: AtomicBool = AtomicBool::new(false);
/// Kind of controller that opened it, for the icons of its buttons
static BRAND: Mutex<&'static str> = Mutex::new("");

/// What the page needs to look like the rest of Vesper.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct View {
    lang: &'static str,
    button_style: String,
    brand: &'static str,
}

#[derive(Debug, Clone, Default, Serialize)]
struct Message {
    action: &'static str,
    #[serde(flatten)]
    view: Option<View>,
}

/// One answer of the page: a character, or a key.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(crate) struct Input {
    text: Option<String>,
    key: Option<String>,
}

pub(crate) fn is_open() -> bool {
    OPEN.load(Ordering::SeqCst)
}

fn view(app: &AppHandle) -> View {
    let button_style = app
        .state::<crate::AppState>()
        .persisted
        .lock()
        .map(|p| p.global_profile.button_style.clone())
        .unwrap_or_default();
    View {
        lang: crate::official::current_language(),
        button_style,
        brand: *BRAND.lock().unwrap_or_else(|e| e.into_inner()),
    }
}

/// Creates the hidden window while the app starts, so that the first opening is immediate.
pub(crate) fn prepare(app: &AppHandle) {
    let app_ui = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Err(err) = ensure_window(&app_ui) {
            crate::logs::error(format!("Clavier : {err}"));
        }
    });
}

pub(crate) fn open(app: &AppHandle, brand: &'static str) {
    *BRAND.lock().unwrap_or_else(|e| e.into_inner()) = brand;
    OPEN.store(true, Ordering::SeqCst);
    let app_ui = app.clone();
    let _ = app.run_on_main_thread(move || {
        if !is_open() {
            return;
        }
        match ensure_window(&app_ui) {
            Ok(window) => {
                #[cfg(windows)]
                if let Ok(hwnd) = window.hwnd() {
                    crate::overlay::show_over_front_app(hwnd.0 as isize, |screen, cursor| {
                        rect_on(screen, cursor)
                    });
                }
                send(&app_ui, "open", Some(view(&app_ui)));
            }
            Err(err) => {
                OPEN.store(false, Ordering::SeqCst);
                crate::logs::error(format!("Clavier : {err}"));
            }
        }
    });
}

/// A button pressed while it is open.
pub(crate) fn press(app: &AppHandle, action: &'static str) {
    send(app, action, None);
}

pub(crate) fn close(app: &AppHandle) {
    if OPEN.swap(false, Ordering::SeqCst) {
        send(app, "close", None);
        hide(app);
    }
}

/// The media app is closed: its keyboard is not kept in memory.
pub(crate) fn discard(app: &AppHandle) {
    OPEN.store(false, Ordering::SeqCst);
    let app_ui = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(window) = app_ui.get_webview_window(LABEL) {
            let _ = window.destroy();
        }
    });
}

fn send(app: &AppHandle, action: &'static str, view: Option<View>) {
    let _ = app.emit_to(LABEL, EVENT, Message { action, view });
}

fn hide(app: &AppHandle) {
    let app_ui = app.clone();
    let _ = app.run_on_main_thread(move || {
        #[cfg(windows)]
        if let Some(hwnd) = app_ui.get_webview_window(LABEL).and_then(|w| w.hwnd().ok()) {
            if !is_open() {
                crate::overlay::hide_window(hwnd.0 as isize);
            }
        }
    });
}

/// The page is loaded: opened meanwhile, it shows itself now.
pub(crate) fn ready(app: &AppHandle) -> Option<View> {
    is_open().then(|| view(app))
}

pub(crate) fn input(app: &AppHandle, input: Input) {
    if !is_open() {
        return;
    }
    match (input.text.as_deref(), input.key.as_deref()) {
        (Some(text), _) => pointer::type_in_media_app(app, KeyboardKey::Text(text)),
        (_, Some("backspace")) => pointer::type_in_media_app(app, KeyboardKey::Backspace),
        (_, Some("enter")) => {
            pointer::type_in_media_app(app, KeyboardKey::Enter);
            OPEN.store(false, Ordering::SeqCst);
            hide(app);
        }
        _ => {
            OPEN.store(false, Ordering::SeqCst);
            hide(app);
        }
    }
}

fn ensure_window(app: &AppHandle) -> Result<tauri::WebviewWindow, String> {
    if let Some(window) = app.get_webview_window(LABEL) {
        return Ok(window);
    }
    let builder = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("keyboard.html".into()))
        .title("Vesper — Clavier")
        .inner_size(1280.0, 1280.0 * HEIGHT_OF_WIDTH);
    crate::overlay::build_over_apps(app, builder)
}

/// Where to put the keyboard on a screen `(left, top, right, bottom)`: at the bottom, or at the top when
/// the cursor, so most likely the text field, would be under it.
fn rect_on(
    (left, top, right, bottom): (i32, i32, i32, i32),
    cursor: Option<(i32, i32)>,
) -> (i32, i32, i32, i32) {
    let height = bottom - top;
    // An ultra-wide screen would get a huge keyboard
    let width = (right - left).min(height * 16 / 9);
    let tall = (f64::from(width) * HEIGHT_OF_WIDTH).round() as i32;
    let x = left + (right - left - width) / 2;
    let under = cursor.is_some_and(|(cx, cy)| {
        (left..right).contains(&cx) && (bottom - tall..bottom).contains(&cy)
    });
    (x, if under { top } else { bottom - tall }, width, tall)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keyboard_leaves_the_text_field_visible() {
        let screen = (0, 0, 1920, 1080);
        assert_eq!(rect_on(screen, None), (0, 658, 1920, 422));
        assert_eq!(rect_on(screen, Some((900, 200))), (0, 658, 1920, 422));
        assert_eq!(rect_on(screen, Some((900, 800))), (0, 0, 1920, 422), "field under it");
        assert_eq!(rect_on(screen, Some((2500, 800))).1, 658, "cursor on another screen");
    }

    #[test]
    fn it_keeps_its_size_on_other_screens() {
        assert_eq!(rect_on((0, 0, 3840, 2160), None), (0, 1315, 3840, 845));
        assert_eq!(rect_on((0, 0, 3440, 1440), None), (440, 877, 2560, 563));
        assert_eq!(rect_on((-1920, 0, 0, 1080), None).0, -1920);
    }

    #[test]
    fn a_press_says_only_what_the_page_needs() {
        let press = serde_json::to_value(Message { action: "left", view: None }).unwrap();
        assert_eq!(press, serde_json::json!({"action": "left"}));
        let view = View { lang: "de", button_style: "auto".into(), brand: "playstation" };
        let open = serde_json::to_value(Message { action: "open", view: Some(view) }).unwrap();
        assert_eq!(
            open,
            serde_json::json!({"action": "open", "lang": "de", "button_style": "auto", "brand": "playstation"})
        );
    }

    /// The real page in its real window, outside the screen: `cargo test -- --ignored the_page_types`
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn the_page_types_what_the_controller_presses() {
        use std::time::Duration;
        let mut context = tauri::generate_context!();
        context.config_mut().identifier = "com.vesper.tv.keyboard-test".into();
        let (typed, answers) = std::sync::mpsc::channel::<String>();
        let app = tauri::Builder::<tauri::Wry>::default()
            .any_thread()
            .invoke_handler(move |invoke| {
                if invoke.message.webview().label() != LABEL {
                    return false;
                }
                let _ = typed.send(format!("{} {:?}", invoke.message.command(), invoke.message.payload()));
                invoke.resolver.resolve(());
                true
            })
            .build(context)
            .unwrap();
        let (result, seen) = std::sync::mpsc::channel();
        let mut started = false;
        let mut answers = Some(answers);
        app.run_return(move |app, event| {
            if started || !matches!(event, tauri::RunEvent::Ready) {
                return;
            }
            started = true;
            let (app, answers, result) = (app.clone(), answers.take().unwrap(), result.clone());
            std::thread::spawn(move || {
                let next = || answers.recv_timeout(Duration::from_secs(10)).unwrap_or_default();
                let app_ui = app.clone();
                let _ = app.run_on_main_thread(move || {
                    let window = ensure_window(&app_ui).unwrap();
                    let hwnd = window.hwnd().unwrap().0 as isize;
                    crate::overlay::show_over_front_app(hwnd, |_, _| (-9000, -9000, 1280, 307));
                });
                let mut log = vec![next()];
                let view = View { lang: "fr", button_style: "auto".into(), brand: "playstation" };
                send(&app, "open", Some(view));
                press(&app, "right");
                press(&app, "confirm");
                log.push(next());
                // Drawn only if the window counts as visible
                let window = app.get_webview_window(LABEL).unwrap();
                let _ = window.eval(
                    "requestAnimationFrame(() => window.__TAURI__.core.invoke('app_keyboard_input', { input: { key: document.visibilityState + document.querySelector('.vesper-keyboard.open').offsetHeight } }))",
                );
                log.push(next());
                let _ = result.send(log);
                app.exit(0);
            });
        });
        let log = seen.recv().unwrap();
        assert!(log[0].starts_with("app_keyboard_ready"), "{log:?}");
        assert!(log[1].contains(r#""text": String("z")"#), "{log:?}");
        assert!(log[2].contains("visible"), "{log:?}");
        println!("{log:?}");
    }
}
