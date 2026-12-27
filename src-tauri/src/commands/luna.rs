//! Amazon Luna: its games, and the window they are played in.

use crate::switcher::WatchTarget;
use crate::*;

/// The game whose page is open, and its window
static OPEN: Mutex<Option<(String, WatchTarget)>> = Mutex::new(None);

fn open_page() -> Option<(String, WatchTarget)> {
    let open = OPEN.lock().unwrap_or_else(|e| e.into_inner()).clone();
    open.filter(|(_, target)| !switcher::find_game_pids(target).is_empty())
}

/// Same name as an installed game: the running one must be told from the other.
fn running_title(title: &str) -> String {
    format!("{title} (Luna)")
}

#[tauri::command]
pub(crate) async fn luna_games() -> Result<Vec<luna::LunaGame>, String> {
    tauri::async_runtime::spawn_blocking(luna::games).await.map_err(lang::technical)?
}

/// Opens the page of this game where Vesper is, or comes back to it. The controller goes straight to Luna.
#[tauri::command]
pub(crate) async fn launch_luna_game(game_id: String, close_running: bool, app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || launch(&game_id, close_running, &app))
        .await
        .map_err(lang::technical)?
}

fn launch(game_id: &str, close_running: bool, app: &AppHandle) -> Result<(), String> {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let game = luna::find(game_id).ok_or_else(|| tr!("Jeu introuvable."))?;
    let url = luna::page_url(&game).ok_or_else(|| tr!("Ce jeu ne peut pas être ouvert depuis Vesper."))?;
    let title = running_title(&game.title);
    let state = app.state::<AppState>();

    over_game::note_window_before_launch(app);
    let open = open_page();
    if open.as_ref().is_some_and(|(id, _)| id == game_id) && commands::game::bring_game_back(app) {
        return Ok(());
    }
    // One sign-in, so one window: a second one would join the first and nothing would tell when it closes
    let on_tv = open.as_ref().is_some_and(|(_, target)| state.watchdog.running_target().as_ref() == Some(target));
    let mut replacing = None;
    if on_tv || (close_running && state.watchdog.is_game_running()) {
        replacing = Some(commands::game::Replacing::close(app)?);
    } else if close_running {
        commands::game::close_unfollowed(&state)?;
    }
    if let Some((_, target)) = open_page() {
        if !running_game::close(&target) {
            return Err(commands::game::still_open("Amazon Luna"));
        }
    }

    haptics::reset_dualsense_effects();
    let (pid, exe) = media_apps::open_game_page("luna", "Amazon Luna", &url)?;
    let target = WatchTarget::Process { pid, exe };
    *OPEN.lock().unwrap_or_else(|e| e.into_inner()) = Some((game_id.to_string(), target.clone()));
    pointer::stream_opened(pid);
    logs::info(format!("Amazon Luna : {} (PID {pid})", game.title));

    if let Ok(mut last) = state.launch_target.lock() {
        *last = Some(target.clone());
    }
    // A browser never looks like a game: known here, the PS button finds it
    if let Ok(mut external) = state.external_game.lock() {
        *external = Some(ExternalGame { title: title.clone(), target: target.clone(), hwnd: 0, media: true });
    }
    play::follow(app, game_id.to_string(), title.clone(), target.clone(), Some("Amazon Luna".to_string()), String::new());
    if state.tv_mode_active.load(Ordering::SeqCst) {
        if let Ok(mut active) = state.active_game_title.lock() {
            *active = Some(title.clone());
        }
        let profile = state.persisted.lock().map_err(lang::technical)?.global_profile.clone();
        spawn_game_watchdog(app.clone(), target, title, profile, false, Arc::clone(&state.watchdog));
        if let Some(replacing) = replacing.as_mut() {
            replacing.done = true;
        }
    }
    if gamepad::poll_all_controllers().connected {
        overlay::notify(
            app,
            overlay::OverlayNotification::new("pad", tr!("La manette commande {app}", app = "Amazon Luna"))
                .body(tr!("Pour vous connecter à Amazon : bouton PS ou Guide, puis Manette, puis la souris."))
                .duration_ms(9000),
        );
    }
    tell_tv_status(app);
    Ok(())
}
