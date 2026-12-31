//! Tauri commands for the PS5-style Multimedia tab.

use crate::media_apps::{
    forget_site, launch_media_app_process, list_media_apps, put_site, sanitize_media_url, still_open, MediaAppItem,
};
use crate::pointer::PointerProfile;
use crate::settings::MediaSite;
use crate::switcher::WatchTarget;
use crate::{discord_rpc, logs, pictures, running_game, settings, switcher, AppState, ExternalGame};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use tauri::{AppHandle, State};

/// Opened again, an app is the last one; it is never there twice.
fn remember_open(open: &mut Vec<(String, WatchTarget)>, title: &str, target: &WatchTarget) {
    open.retain(|(_, known)| known != target);
    open.push((title.to_string(), target.clone()));
}

/// Media apps Vesper opened that still have a window, the last one at the end.
pub(crate) fn open_media(state: &AppState) -> Vec<(String, WatchTarget, isize)> {
    let Ok(mut open) = state.open_media.lock() else {
        return Vec::new();
    };
    open.retain(|(_, target)| !switcher::find_game_pids(target).is_empty());
    open.iter()
        .map(|(title, target)| (title.clone(), target.clone(), running_game::window(target)))
        .filter(|(_, _, window)| *window != 0)
        .collect()
}

/// Titles of the media apps `close_game` can close, the last one opened first.
#[tauri::command(async)]
pub(crate) fn open_media_apps(state: State<'_, AppState>) -> Vec<String> {
    open_media(&state).into_iter().rev().map(|(title, _, _)| title).collect()
}

#[tauri::command]
pub fn media_apps_list(state: State<'_, AppState>) -> Result<Vec<MediaAppItem>, String> {
    let (urls, sites) = {
        let p = state.persisted.lock().map_err(crate::lang::technical)?;
        (p.media_app_urls.clone(), p.media_sites.clone())
    };
    Ok(list_media_apps(&urls, &sites))
}

/// Adds a website to the media apps, or changes the one that has this id. `picture` becomes its cover;
/// without it, the site keeps the one it names.
#[tauri::command]
pub fn save_media_site(
    site: MediaSite,
    picture: Option<pictures::Drawn>,
    state: State<'_, AppState>,
) -> Result<Vec<MediaAppItem>, String> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    let mut persisted = state.persisted.lock().map_err(crate::lang::technical)?;
    let before = persisted.media_sites.iter().find(|s| s.id == site.id).map(|s| s.image.clone()).unwrap_or_default();
    // Nothing changes if the address, the name or the picture is refused
    let mut sites = persisted.media_sites.clone();
    let saved = put_site(&mut sites, site, format!("site-{now}"))?;
    if let Some(picture) = picture {
        saved.image = pictures::save(&picture)?;
    }
    let replaced = saved.image != before;
    persisted.media_sites = sites;
    settings::save_state(&persisted)?;
    if replaced {
        pictures::forget(&before);
    }
    Ok(list_media_apps(&persisted.media_app_urls, &persisted.media_sites))
}

/// Takes a website away, and forgets its sign-in.
#[tauri::command]
pub async fn remove_media_site(id: String, state: State<'_, AppState>) -> Result<Vec<MediaAppItem>, String> {
    let (left, removed) = {
        let mut persisted = state.persisted.lock().map_err(crate::lang::technical)?;
        let place = persisted.media_sites.iter().position(|s| s.id == id);
        if let Some(place) = place {
            if still_open(&id).is_some() {
                return Err(tr!("Fermez d’abord {app}.", app = persisted.media_sites[place].name));
            }
            let gone = persisted.media_sites.remove(place);
            settings::save_state(&persisted)?;
            pictures::forget(&gone.image);
        }
        (list_media_apps(&persisted.media_app_urls, &persisted.media_sites), place.is_some())
    };
    // Only an id of the list ever becomes a folder to delete
    if removed {
        let _ = tauri::async_runtime::spawn_blocking(move || forget_site(&id)).await;
    }
    Ok(left)
}

#[tauri::command]
pub fn save_media_app_url(
    app_id: String,
    url: String,
    state: State<'_, AppState>,
) -> Result<Vec<MediaAppItem>, String> {
    let clean = sanitize_media_url(&url)?;
    let mut persisted = state
        .persisted
        .lock()
        .map_err(crate::lang::technical)?;
    if clean.is_empty() {
        persisted.media_app_urls.remove(&app_id);
    } else {
        persisted.media_app_urls.insert(app_id, clean);
    }
    settings::save_state(&persisted)?;
    Ok(list_media_apps(&persisted.media_app_urls, &persisted.media_sites))
}

#[tauri::command]
pub async fn launch_media_app(
    app_id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let (urls, sites, global_profile) = {
        let p = state
            .persisted
            .lock()
            .map_err(crate::lang::technical)?;
        (p.media_app_urls.clone(), p.media_sites.clone(), p.global_profile.clone())
    };

    crate::over_game::note_window_before_launch(&app);
    let site = sites.iter().find(|s| s.id == app_id).cloned();
    let opened_id = app_id.clone();
    let launched = tauri::async_runtime::spawn_blocking(move || {
        launch_media_app_process(&opened_id, &urls, &sites)
    })
    .await
    .map_err(|e| crate::lang::technical(format!("Lancement multimédia interrompu : {e}")))??;

    // The browser may also be the one used every day: only the process just opened is followed and closed
    let target = if launched.in_browser {
        WatchTarget::Process {
            pid: launched.pid,
            exe: launched.exe_path.clone(),
        }
    } else {
        WatchTarget::ExactExe(launched.exe_path.clone())
    };

    let followed = target.clone();

    // Like a game: at the desk nothing tells when it closes, and the title would stay
    if state.tv_mode_active.load(Ordering::SeqCst) {
        if let Ok(mut guard) = state.active_game_title.lock() {
            *guard = Some(launched.name.clone());
        }
    }
    if let Ok(mut guard) = state.launch_target.lock() {
        *guard = Some(target.clone());
    }
    if let Ok(mut guard) = state.external_game.lock() {
        *guard = Some(ExternalGame {
            title: launched.name.clone(),
            target: target.clone(),
            hwnd: 0,
            media: true,
        });
    }

    if let Ok(mut open) = state.open_media.lock() {
        remember_open(&mut open, &launched.name, &target);
    }

    // Track in TV watchdog when TV mode is active so closing the media app brings Vesper back.
    if state.tv_mode_active.load(Ordering::SeqCst) {
        crate::switcher::spawn_game_watchdog(
            app.clone(),
            target,
            launched.name.clone(),
            global_profile,
            false,
            Arc::clone(&state.watchdog),
        );
    }

    if launched.pad_profile == Some(PointerProfile::AppRemote) {
        crate::pointer::make_fullscreen(launched.pid);
    }
    if let Some(profile) = launched.pad_profile {
        if let Err(err) = crate::pointer::drive_media(&app, launched.pid, profile) {
            logs::error(format!("Télécommande média : {err}"));
        } else if crate::gamepad::poll_all_controllers().connected {
            crate::overlay::notify(
                &app,
                crate::overlay::OverlayNotification::new(
                    "pad",
                    tr!("La manette commande {app}", app = launched.name),
                )
                .body(match profile {
                    PointerProfile::TvRemote => tr!("Flèches ou stick G : choisir · Croix/A : valider · Rond/B : retour · Carré/X : pause · R3 : clavier · L2/R2 : volume"),
                    PointerProfile::AppRemote if !crate::playstation::poll_missed_by_browsers().connected => tr!("Cette manette est lue par l’application : activez « prise en charge de la manette de jeu » dans ses réglages"),
                    PointerProfile::AppRemote => tr!("Stick D : curseur · Croix : clic · Stick G : défiler · Rond : retour · Carré : pause · Triangle : plein écran · R3 : clavier · L2/R2 : volume"),
                    _ => tr!("Stick G : curseur · Valider : clic · Carré/X : pause · Triangle/Y : plein écran · Retour : page préc. · R3 : clavier · L2/R2 : volume"),
                })
                .duration_ms(7500),
            );
        }
    }

    if launched.already_open {
        crate::commands::game::bring_game_back(&app);
    }

    // A site chosen by the user is nobody else's business: Discord names it only if they agreed, the problem report never
    let shown = match &site {
        None => discord_rpc::Media::App(&app_id),
        Some(site) if site.on_discord => discord_rpc::Media::Site(&site.url),
        Some(_) => discord_rpc::Media::Hidden,
    };
    discord_rpc::media_opened(&launched.name, shown, followed);
    logs::info(format!(
        "Multimédia : {} lancé (PID {}, manette={})",
        if launched.custom { "site ajouté" } else { &launched.name },
        launched.pid,
        launched.control
    ));
    Ok(launched.name)
}

/// The page of the keyboard shown over media apps is loaded.
#[tauri::command]
pub(crate) fn app_keyboard_ready(app: AppHandle) -> Option<crate::app_keyboard::View> {
    crate::app_keyboard::ready(&app)
}

/// What the keyboard shown over a media app types in it.
#[tauri::command]
pub(crate) fn app_keyboard_input(input: crate::app_keyboard::Input, app: AppHandle) {
    crate::app_keyboard::input(&app, input);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_media_app_stays_known_when_another_one_opens() {
        let youtube = WatchTarget::Process { pid: 1, exe: "chrome.exe".into() };
        let stremio = WatchTarget::ExactExe("stremio.exe".into());
        let mut open = Vec::new();
        let titles = |open: &[(String, WatchTarget)]| open.iter().map(|(t, _)| t.clone()).collect::<Vec<_>>();
        remember_open(&mut open, "YouTube TV", &youtube);
        remember_open(&mut open, "Stremio", &stremio);
        assert_eq!(titles(&open), ["YouTube TV", "Stremio"]);
        remember_open(&mut open, "YouTube TV", &youtube);
        assert_eq!(titles(&open), ["Stremio", "YouTube TV"]);
    }
}
