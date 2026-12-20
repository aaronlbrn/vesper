//! Clips and screenshots of the running game.

use super::game::bring_game_back;
use crate::*;

/// Game whose last seconds are kept, to save them as a clip. The first one shown keeps its place.
pub(crate) static RECORDED: Mutex<Option<String>> = Mutex::new(None);

pub(crate) fn record_game(app: &AppHandle, title: &str, monitor: isize) {
    let mut recorded = RECORDED.lock().unwrap_or_else(|e| e.into_inner());
    if recorded.as_deref().is_some_and(|t| t != title) {
        return;
    }
    if recorded.is_none() {
        // The game is there: the controller belongs to it
        let _ = pointer::set_active(app, false);
    }
    *recorded = Some(title.to_string());
    clips::set_active(true, Some(title.to_string()), Some(monitor));
}

pub(crate) fn stop_recording(title: &str) {
    let mut recorded = RECORDED.lock().unwrap_or_else(|e| e.into_inner());
    if recorded.as_deref() == Some(title) {
        *recorded = None;
        clips::set_active(false, None, None);
    }
}

/// Starting and stopping the recording takes a moment: never on the thread of the interface.
pub(crate) fn configure_clips(app: &AppHandle) {
    static ORDER: Mutex<()> = Mutex::new(());
    let app = app.clone();
    std::thread::spawn(move || {
        let _order = ORDER.lock().unwrap_or_else(|e| e.into_inner());
        let Ok(profile) = app
            .state::<AppState>()
            .persisted
            .lock()
            .map(|p| p.global_profile.clone())
        else {
            return;
        };
        clips::configure(clips::ClipOptions {
            enabled: profile.clips_enabled,
            seconds: profile.clips_seconds,
            height: profile.clips_height,
            folder: clips_folder(&app),
            ..Default::default()
        });
    });
}

pub(crate) fn clips_folder(app: &AppHandle) -> std::path::PathBuf {
    app.path()
        .video_dir()
        .map(|videos| videos.join("Vesper"))
        .unwrap_or_else(|_| clips::ClipOptions::default().folder)
}

/// Create held during a game. Nothing is drawn over the game: a sound tells how it went.
pub(crate) fn save_clip_in_game(app: &AppHandle) {
    let app = app.clone();
    // Waits for a recording that is starting: not on the thread that reads the controller
    std::thread::spawn(move || {
        let recording = RECORDED.lock().is_ok_and(|recorded| recorded.is_some());
        let enabled = app
            .state::<AppState>()
            .persisted
            .lock()
            .is_ok_and(|p| p.global_profile.clips_enabled);
        if !recording || !enabled {
            return;
        }
        let saved = clips::save_clip();
        match &saved {
            Ok(clip) => {
                let secs = (clip.duration_ms.unwrap_or(0) / 1000).max(1);
                let dur = if secs < 60 {
                    format!("{secs} s")
                } else if secs % 60 == 0 {
                    format!("{} min", secs / 60)
                } else {
                    format!("{} min {:02} s", secs / 60, secs % 60)
                };
                overlay::notify(
                    &app,
                    overlay::OverlayNotification::new("clip", "Clip enregistré")
                        .body(format!("{} · {dur}", clip.game))
                        .thumb(clip.thumb.clone()),
                );
            }
            Err(e) => {
                logs::error(format!("Clip : {e}"));
                overlay::notify(
                    &app,
                    overlay::OverlayNotification::new("error", "Clip impossible").body(e),
                );
            }
        }
        volume::notify(saved.is_ok());
        let _ = app.emit("vesper://clip", saved);
    });
}

#[tauri::command(async)]
pub(crate) fn clips_status() -> clips::ClipStatus {
    clips::status()
}

#[tauri::command(async)]
pub(crate) fn clips_list(app: AppHandle) -> Vec<clips::Clip> {
    clips::list(&clips_folder(&app))
}

#[tauri::command(async)]
pub(crate) fn clip_save() -> Result<clips::Clip, String> {
    clips::save_clip()
}

/// The game has to be back on screen first: the picture is the one of the whole screen.
#[tauri::command(async)]
pub(crate) fn clip_screenshot(app: AppHandle) -> Result<clips::Clip, String> {
    if !bring_game_back(&app) {
        return Err("Impossible de revenir au jeu : il a peut-être été fermé.".to_string());
    }
    std::thread::sleep(Duration::from_millis(900));
    if gamepad::is_vesper_foreground() {
        return Err("Le jeu n’est pas revenu à l’écran : rien n’a été enregistré.".to_string());
    }
    let saved = clips::screenshot();
    if let Ok(clip) = &saved {
        overlay::notify(
            &app,
            overlay::OverlayNotification::new("clip", "Capture enregistrée")
                .body(&clip.game)
                .thumb(clip.thumb.clone()),
        );
    }
    volume::notify(saved.is_ok());
    saved
}

#[tauri::command(async)]
pub(crate) fn clip_delete(id: String, app: AppHandle) -> Result<(), String> {
    clips::delete(&clips_folder(&app), &id)
}

#[tauri::command(async)]
pub(crate) fn clip_reveal(id: String, app: AppHandle) -> Result<(), String> {
    clips::reveal(&clips_folder(&app), &id)
}
