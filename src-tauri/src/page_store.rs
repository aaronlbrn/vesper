//! What the page likes to keep: theme, sounds, sort of the library, night mode… Saved with the other settings, and
//! handed to the page before its first line runs, so that it opens as it was left.

use crate::transfer::Page;
use tauri::plugin::{Builder, TauriPlugin};
use tauri::Runtime;

/// Far above what the page writes: a mistake must not fill the settings file.
const MAX_BYTES: usize = 64 * 1024;

pub fn check(page: &Page) -> Result<(), String> {
    let bytes: usize = page.iter().map(|(key, value)| key.len() + value.len()).sum();
    if bytes > MAX_BYTES || page.keys().any(|key| !key.starts_with("vesper.")) {
        return Err(crate::lang::technical("Goûts de la page refusés"));
    }
    Ok(())
}

/// Only for the main page: the other windows open later, and would bring back what has changed since.
fn script(page: &Page) -> String {
    let json = serde_json::to_string(page).unwrap_or_else(|_| "{}".into());
    format!(
        "if (location.hostname === 'tauri.localhost' && ['/', '/index.html'].includes(location.pathname)) window.__VESPER_PAGE__ = {json};"
    )
}

pub fn init<R: Runtime>(page: &Page) -> TauriPlugin<R> {
    Builder::new("vesper-page").js_init_script(script(page)).build()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_receives_its_own_words_back() {
        let page: Page = [("vesper.prefs".to_string(), r#"{"accent":"</script>'\"","n":1}"#.to_string())].into();
        let script = script(&page);
        let json = script.split_once("__VESPER_PAGE__ = ").unwrap().1.trim_end_matches(';');
        assert_eq!(serde_json::from_str::<Page>(json).unwrap(), page);
    }

    #[test]
    fn anything_else_is_refused() {
        let one = |key: &str, value: String| -> Page { [(key.to_string(), value)].into() };
        assert!(check(&one("vesper.prefs", "{}".into())).is_ok());
        assert!(check(&one("other", "{}".into())).is_err());
        assert!(check(&one("vesper.prefs", "x".repeat(MAX_BYTES))).is_err());
    }

    /// Opens a small window for a moment: `cargo test -- --ignored the_real_page`
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn the_real_page_has_them_before_its_first_line_and_the_other_windows_do_not() {
        use std::sync::mpsc::channel;
        use std::time::Duration;
        use tauri::{Listener, WebviewUrl, WebviewWindowBuilder};

        let page: Page = [("vesper.prefs".to_string(), r#"{"saver":"black","mark":"é\"</script>"}"#.to_string())].into();
        let mut context = tauri::generate_context!();
        context.config_mut().identifier = "com.vesper.tv.page-test".into();
        context.config_mut().app.windows.clear();
        let app = tauri::Builder::<tauri::Wry>::default().any_thread().plugin(init(&page)).build(context).unwrap();
        let (tx, rx) = channel();
        let mut started = false;
        app.run_return(move |app, event| {
            if started || !matches!(event, tauri::RunEvent::Ready) {
                return;
            }
            started = true;
            let (said, hears) = channel::<String>();
            app.listen_any("page-test", move |event| {
                let _ = said.send(event.payload().to_string());
            });
            for (label, file) in [("tv", "index.html"), (crate::overlay::OVERLAY_LABEL, "overlay.html")] {
                WebviewWindowBuilder::new(app, label, WebviewUrl::App(file.into()))
                    .inner_size(320.0, 200.0)
                    .focused(false)
                    .initialization_script(
                        "addEventListener('load', () => setTimeout(() => __TAURI__.event.emit('page-test', \
                         [location.pathname, window.__VESPER_PAGE__ ?? null, localStorage.getItem('vesper.prefs')]), 1500))",
                    )
                    .build()
                    .unwrap();
            }
            let (app, tx) = (app.clone(), tx.clone());
            std::thread::spawn(move || {
                let told: Vec<_> = (0..2).filter_map(|_| hears.recv_timeout(Duration::from_secs(20)).ok()).collect();
                let _ = tx.send(told);
                app.exit(0);
            });
        });
        let told = rx.recv().unwrap();
        println!("{told:#?}");
        let of = |name: &str| -> serde_json::Value {
            let line = told.iter().find(|line| line.contains(name)).expect("the page answers");
            serde_json::from_str(line).unwrap()
        };
        let main = told.iter().find(|line| !line.contains("overlay")).expect("the main page answers");
        let main: serde_json::Value = serde_json::from_str(main).unwrap();
        assert_eq!(main[1]["vesper.prefs"], page["vesper.prefs"].as_str());
        assert_eq!(main[2], page["vesper.prefs"].as_str(), "kept where the page reads it");
        assert!(of("overlay")[1].is_null());
    }
}
