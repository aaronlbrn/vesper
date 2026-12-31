//! Clips and screenshots of the running game.

use super::game::bring_game_back;
use crate::capture_gesture::CreateGesture;
use crate::*;
use std::path::PathBuf;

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
    drop(recorded);
    listen_to_share(app);
}

/// The Share button is only for Vesper during a game, and if it was asked for.
fn listen_to_share(app: &AppHandle) {
    let asked = app.state::<AppState>().persisted.lock().is_ok_and(|p| p.global_profile.clip_share_button);
    let in_game = RECORDED.lock().unwrap_or_else(|e| e.into_inner()).is_some();
    share_button::listen(asked && in_game);
}

pub(crate) fn stop_recording(title: &str) {
    let mut recorded = RECORDED.lock().unwrap_or_else(|e| e.into_inner());
    if recorded.as_deref() == Some(title) {
        *recorded = None;
        clips::set_active(false, None, None);
        share_button::listen(false);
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
        let mut folders = folders_of(&profile, default_folder(&app));
        clips::configure(clips::ClipOptions {
            enabled: profile.clips_enabled,
            seconds: profile.clips_seconds,
            height: profile.clips_height,
            folder: folders.remove(0),
            others: folders,
            ..Default::default()
        });
        listen_to_share(&app);
    });
}

/// Folders remembered besides the one in use.
const OLD_FOLDERS: usize = 8;

/// The folder of new clips, then Videos\Vesper, then those chosen before. Never empty.
fn folders_of(profile: &settings::GlobalTvProfile, default: PathBuf) -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> = Vec::new();
    let chosen = (!profile.clips_folder.is_empty()).then(|| PathBuf::from(&profile.clips_folder));
    let old = profile.clips_old_folders.iter().map(PathBuf::from);
    for folder in chosen.into_iter().chain([default]).chain(old) {
        if !folders.iter().any(|f| clips::same_folder(f, &folder)) {
            folders.push(folder);
        }
    }
    folders
}

fn clips_folders(app: &AppHandle) -> Vec<PathBuf> {
    let profile = app.state::<AppState>().persisted.lock().map(|p| p.global_profile.clone()).unwrap_or_default();
    folders_of(&profile, default_folder(app))
}

/// The folder of this clip. One already gone is looked for in the first: the message is the usual one.
fn folder_of(app: &AppHandle, id: &str) -> PathBuf {
    let mut folders = clips_folders(app);
    let found = clips::folder_of(&folders, id).cloned();
    found.unwrap_or_else(|| folders.remove(0))
}

/// `folder` empty: back to Videos\Vesper. The one left is remembered for its clips.
fn change_folder(profile: &mut settings::GlobalTvProfile, folder: String) {
    let left = std::mem::replace(&mut profile.clips_folder, folder);
    let now = PathBuf::from(&profile.clips_folder);
    let old = &mut profile.clips_old_folders;
    old.retain(|f| !clips::same_folder(Path::new(f), Path::new(&left)) && !clips::same_folder(Path::new(f), &now));
    if !left.is_empty() && !clips::same_folder(Path::new(&left), &now) {
        old.insert(0, left);
        old.truncate(OLD_FOLDERS);
    }
}

/// Where new clips go.
#[derive(Debug, Clone, Serialize)]
pub struct ClipsPlace {
    pub folder: String,
    /// Not Videos\Vesper
    pub chosen: bool,
    /// Its drive is not there: meanwhile, clips go to `instead`
    pub missing: bool,
    pub instead: String,
}

fn place(app: &AppHandle) -> ClipsPlace {
    let default = default_folder(app);
    let folder = clips_folders(app).remove(0);
    let chosen = !clips::same_folder(&folder, &default);
    ClipsPlace {
        chosen,
        missing: chosen && !folder.is_dir(),
        folder: folder.to_string_lossy().into_owned(),
        instead: default.to_string_lossy().into_owned(),
    }
}

fn save_folder(app: &AppHandle, folder: String) -> Result<ClipsPlace, String> {
    {
        let state = app.state::<AppState>();
        let mut guard = state.persisted.lock().map_err(crate::lang::technical)?;
        let mut new = guard.clone();
        change_folder(&mut new.global_profile, folder);
        save_state(&new)?;
        *guard = new;
    }
    configure_clips(app);
    Ok(place(app))
}

#[tauri::command(async)]
pub(crate) fn clips_place(app: AppHandle) -> ClipsPlace {
    place(&app)
}

/// Asks for the folder of new clips. None when the user gives up.
#[tauri::command]
pub(crate) async fn clips_choose_folder(app: AppHandle) -> Result<Option<ClipsPlace>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let picked = {
            let _ptr_guard = crate::pointer::DialogPointerGuard::enter(&app);
            app.dialog().file().set_title(tr!("Choisir le dossier des clips")).blocking_pick_folder()
        };
        let Some(picked) = picked else {
            return Ok(None);
        };
        let picked = picked.into_path().map_err(crate::lang::technical)?;
        let folder = clips::folder_for(&picked, &clips_folders(&app));
        if !clips::is_writable(&folder) {
            return Err(tr!("Vesper ne peut rien enregistrer dans ce dossier. Choisissez-en un autre."));
        }
        let is_default = clips::same_folder(&folder, &default_folder(&app));
        let kept = if is_default { String::new() } else { folder.to_string_lossy().into_owned() };
        save_folder(&app, kept).map(Some)
    })
    .await
    .map_err(crate::lang::technical)?
}

#[tauri::command(async)]
pub(crate) fn clips_default_folder(app: AppHandle) -> Result<ClipsPlace, String> {
    save_folder(&app, String::new())
}

fn default_folder(app: &AppHandle) -> PathBuf {
    app.path()
        .video_dir()
        .map(|videos| videos.join("Vesper"))
        .unwrap_or_else(|_| clips::ClipOptions::default().folder)
}

/// Where the gesture came from: the message names what to press again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CaptureKey {
    Pad,
    Keyboard,
}

/// When clips were last offered to someone who has them off
static OFFERED: Mutex<Option<Instant>> = Mutex::new(None);
/// Time to do it again after the message, which turns clips on
const OFFER_LASTS: Duration = Duration::from_secs(15);
/// Some games use this button: they are not interrupted at every press
const OFFER_REMINDER: Duration = Duration::from_secs(600);

#[derive(Debug, PartialEq, Eq)]
enum Offer {
    Show,
    Accept,
    Quiet,
}

/// Only what the message asks for accepts: a button held by a game must never turn clips on.
fn offer(gesture: CreateGesture, key: CaptureKey, since: Option<Duration>) -> Offer {
    match since {
        Some(t) if t <= OFFER_LASTS && gesture == CreateGesture::Clip => Offer::Accept,
        Some(t) if t < OFFER_REMINDER && key == CaptureKey::Pad => Offer::Quiet,
        _ => Offer::Show,
    }
}

/// Brand whose button names are shown: the one chosen in the settings, or the controller in use.
fn shown_pad(button_style: &str) -> &'static str {
    if button_style.starts_with("playstation") {
        "playstation"
    } else if button_style.starts_with("nintendo") {
        "nintendo"
    } else if button_style.starts_with("xbox") {
        "xbox"
    } else {
        gamepad::current_brand().unwrap_or("xbox")
    }
}

/// Clips are off: says so, and turns them on if asked again.
fn offer_clips(app: &AppHandle, gesture: CreateGesture, key: CaptureKey, chosen: &GlobalTvProfile) {
    let answer = {
        let mut offered = OFFERED.lock().unwrap_or_else(|e| e.into_inner());
        let answer = offer(gesture, key, offered.map(|t| t.elapsed()));
        if answer == Offer::Show {
            *offered = Some(Instant::now());
        }
        answer
    };
    // The page turns them into words: "Create twice"
    let vars = [
        ("pad", shown_pad(&chosen.button_style)),
        ("clip", chosen.clip_pad.as_str()),
        ("image", chosen.screenshot_pad.as_str()),
        ("keys", chosen.clip_keys.as_str()),
    ];
    let message = match answer {
        Offer::Quiet => return,
        Offer::Show => {
            let body = match key {
                CaptureKey::Pad => "clips.off_pad",
                CaptureKey::Keyboard => "clips.off_kb",
            };
            overlay::OverlayNotification::new("clip", "")
                .translated("clips.off_title", Some(body), &vars)
                .duration_ms(8000)
        }
        Offer::Accept => match enable_clips(app) {
            Ok(()) => {
                let body = match key {
                    CaptureKey::Pad => "clips.on_pad",
                    CaptureKey::Keyboard => "clips.on_kb",
                };
                overlay::OverlayNotification::new("clip", "")
                    .translated("clips.on_title", Some(body), &vars)
                    .duration_ms(7000)
            }
            Err(e) => {
                logs::error(format!("Clips non activés : {e}"));
                volume::notify(false);
                overlay::OverlayNotification::new("error", "")
                    .body(e)
                    .translated("clips.failed_title", None, &[])
            }
        },
    };
    overlay::notify(app, message);
}

fn enable_clips(app: &AppHandle) -> Result<(), String> {
    let status = clips::status();
    if !status.available {
        return Err(status.message);
    }
    {
        let state = app.state::<AppState>();
        let mut persisted = state.persisted.lock().map_err(|_| "State lock poisoned".to_string())?;
        persisted.global_profile.clips_enabled = true;
        if let Err(e) = save_state(&persisted) {
            persisted.global_profile.clips_enabled = false;
            return Err(e);
        }
    }
    *OFFERED.lock().unwrap_or_else(|e| e.into_inner()) = None;
    // The page sends its whole profile back at the next change
    let _ = app.emit_to("tv", "vesper://clips-enabled", ());
    configure_clips(app);
    Ok(())
}

/// One of the two gestures of the settings, or its keyboard shortcut, during a game.
/// The game keeps the screen: a message and a sound tell how it went.
pub(crate) fn capture_in_game(app: &AppHandle, gesture: CreateGesture, key: CaptureKey) {
    let app = app.clone();
    // Waits for a recording that is starting: not on the thread that reads the controller
    std::thread::spawn(move || {
        if !RECORDED.lock().is_ok_and(|recorded| recorded.is_some()) {
            // On the desk, the button of the controller is not for Vesper; the shortcut is
            if key == CaptureKey::Keyboard {
                volume::notify(false);
                overlay::notify(
                    &app,
                    overlay::OverlayNotification::new("clip", "").translated(
                        "clips.no_game_title",
                        Some("clips.no_game_body"),
                        &[],
                    ),
                );
            }
            return;
        }
        let Ok(chosen) = app.state::<AppState>().persisted.lock().map(|p| p.global_profile.clone()) else {
            return;
        };
        if !chosen.clips_enabled {
            offer_clips(&app, gesture, key, &chosen);
            return;
        }
        let saved = match gesture {
            CreateGesture::Clip => clips::save_clip(),
            CreateGesture::Screenshot => clips::screenshot(),
        };
        match &saved {
            Ok(clip) => overlay::notify(&app, saved_message(clip)),
            Err(e) => {
                logs::error(format!("Clip : {e}"));
                let failed = match gesture {
                    CreateGesture::Clip => overlay::OverlayNotification::new("error", "")
                        .translated("clips.failed_title", None, &[]),
                    CreateGesture::Screenshot => overlay::OverlayNotification::new("error", "")
                        .translated("clips.failed_image_title", None, &[]),
                };
                overlay::notify(&app, failed.body(e));
            }
        }
        volume::notify(saved.is_ok());
        let _ = app.emit("vesper://clip", saved);
    });
}

fn saved_message(clip: &clips::Clip) -> overlay::OverlayNotification {
    let message = if clip.kind == "video" {
        let secs = (clip.duration_ms.unwrap_or(0) / 1000).max(1);
        let length = if secs < 60 {
            format!("{secs} s")
        } else if secs.is_multiple_of(60) {
            format!("{} min", secs / 60)
        } else {
            format!("{} min {:02} s", secs / 60, secs % 60)
        };
        overlay::OverlayNotification::new("clip", "")
            .translated("clips.saved_video_title", None, &[])
            .body(format!("{} · {length}", clip.game))
    } else {
        overlay::OverlayNotification::new("clip", "")
            .translated("clips.saved_image_title", None, &[])
            .body(&clip.game)
    };
    message.thumb(clip.thumb.clone())
}

#[tauri::command(async)]
pub(crate) fn clips_status() -> clips::ClipStatus {
    clips::status()
}

#[tauri::command(async)]
pub(crate) fn clips_list(app: AppHandle) -> Vec<clips::Clip> {
    clips::list(&clips_folders(&app))
}

#[tauri::command(async)]
pub(crate) fn clip_save() -> Result<clips::Clip, String> {
    clips::save_clip()
}

/// The game has to be back on screen first: the picture is the one of the whole screen.
#[tauri::command(async)]
pub(crate) fn clip_screenshot(app: AppHandle) -> Result<clips::Clip, String> {
    if !bring_game_back(&app) {
        return Err(tr!("Impossible de revenir au jeu : il a peut-être été fermé."));
    }
    std::thread::sleep(Duration::from_millis(900));
    if gamepad::is_vesper_foreground() {
        return Err(tr!("Le jeu n’est pas revenu à l’écran : rien n’a été enregistré."));
    }
    let saved = clips::screenshot();
    if let Ok(clip) = &saved {
        overlay::notify(&app, saved_message(clip));
    }
    volume::notify(saved.is_ok());
    saved
}

#[tauri::command(async)]
pub(crate) fn clip_delete(id: String, app: AppHandle) -> Result<(), String> {
    clips::delete(&folder_of(&app, &id), &id)
}

/// Keeps a part of a clip as a new one: the first stays until someone deletes it.
#[tauri::command(async)]
pub(crate) fn clip_trim(id: String, start_ms: u64, end_ms: u64, app: AppHandle) -> Result<clips::Clip, String> {
    pro::require_pro()?;
    clips::trim(&folder_of(&app, &id), &id, start_ms, end_ms)
}

#[tauri::command(async)]
pub(crate) fn clip_reveal(id: String, app: AppHandle) -> Result<(), String> {
    clips::reveal(&folder_of(&app, &id), &id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use CaptureKey::{Keyboard, Pad};
    use CreateGesture::{Clip, Screenshot};

    #[test]
    fn clips_turned_off_are_offered_once_then_turned_on_if_asked_again() {
        let after = |secs| Some(Duration::from_secs(secs));
        assert_eq!(offer(Clip, Pad, None), Offer::Show);
        assert_eq!(offer(Clip, Pad, after(3)), Offer::Accept);
        assert_eq!(offer(Clip, Keyboard, after(3)), Offer::Accept);
        // A game that uses the button: neither turned on by accident, nor told every time
        assert_eq!(offer(Screenshot, Pad, None), Offer::Show);
        assert_eq!(offer(Screenshot, Pad, after(3)), Offer::Quiet);
        assert_eq!(offer(Clip, Pad, after(60)), Offer::Quiet);
        assert_eq!(offer(Clip, Pad, after(601)), Offer::Show);
        // The shortcut is only pressed on purpose
        assert_eq!(offer(Clip, Keyboard, after(60)), Offer::Show);
    }

    #[test]
    fn earlier_clips_stay_in_sight_after_another_folder_is_chosen() {
        let videos = || PathBuf::from(r"C:\Videos\Vesper");
        let mut profile = settings::GlobalTvProfile::default();
        assert_eq!(folders_of(&profile, videos()), [videos()]);
        change_folder(&mut profile, r"E:\Clips".into());
        change_folder(&mut profile, r"F:\Vesper".into());
        assert_eq!(folders_of(&profile, videos()), [PathBuf::from(r"F:\Vesper"), videos(), PathBuf::from(r"E:\Clips")]);
        // Back to the first, however it is written: neither twice nor forgotten
        change_folder(&mut profile, r"e:\clips\".into());
        assert_eq!(profile.clips_old_folders, [r"F:\Vesper"]);
        change_folder(&mut profile, r"E:\Clips".into());
        assert_eq!(profile.clips_old_folders, [r"F:\Vesper"]);
        change_folder(&mut profile, String::new());
        assert_eq!(profile.clips_old_folders, [r"E:\Clips", r"F:\Vesper"]);
        assert_eq!(folders_of(&profile, videos())[0], videos());
        for n in 0..20 {
            change_folder(&mut profile, format!(r"G:\{n}"));
        }
        assert_eq!(profile.clips_old_folders.len(), OLD_FOLDERS);
    }

    #[test]
    fn the_message_names_the_buttons_chosen_in_the_settings() {
        assert_eq!(shown_pad("playstation_color"), "playstation");
        assert_eq!(shown_pad("nintendo_color"), "nintendo");
        assert_eq!(shown_pad("xbox"), "xbox");
    }
}
