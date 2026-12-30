//! Games played in a page of the browser: Amazon Luna, Xbox Cloud Gaming. One page at a time, followed like a game.

use crate::switcher::WatchTarget;
use crate::*;

/// The game whose page is open, its service and its window
static OPEN: Mutex<Option<(String, &'static str, WatchTarget)>> = Mutex::new(None);

pub(crate) struct Stream {
    pub(crate) game_id: String,
    pub(crate) title: String,
    /// « Amazon Luna »
    pub(crate) service: &'static str,
    /// Short name, after the title: an installed game can have the same one
    pub(crate) mark: &'static str,
    /// Folder of the browser that keeps its sign-in
    pub(crate) profile: &'static str,
    pub(crate) url: String,
    pub(crate) pages: pointer::StreamSite,
    pub(crate) sign_in_help: String,
}

fn open_page() -> Option<(String, &'static str, WatchTarget)> {
    let open = OPEN.lock().unwrap_or_else(|e| e.into_inner()).clone();
    open.filter(|(_, _, target)| !switcher::find_game_pids(target).is_empty())
}

/// Opens the page of this game where Vesper is, or comes back to it. The controller goes straight to the page.
pub(crate) fn launch(stream: Stream, close_running: bool, app: &AppHandle) -> Result<(), String> {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let Stream { game_id, service, .. } = stream;
    let title = format!("{} ({})", stream.title, stream.mark);
    let state = app.state::<AppState>();

    over_game::note_window_before_launch(app);
    let open = open_page();
    if open.as_ref().is_some_and(|(id, _, _)| *id == game_id) && commands::game::bring_game_back(app) {
        return Ok(());
    }
    // One sign-in, so one window: a second one would join the first and nothing would tell when it closes
    let on_tv = open.as_ref().is_some_and(|(_, _, target)| state.watchdog.running_target().as_ref() == Some(target));
    let mut replacing = None;
    if on_tv || (close_running && state.watchdog.is_game_running()) {
        replacing = Some(commands::game::Replacing::close(app)?);
    } else if close_running {
        commands::game::close_unfollowed(&state)?;
    }
    if let Some((_, other, target)) = open_page() {
        if !running_game::close(&target) {
            return Err(commands::game::still_open(other));
        }
    }

    haptics::reset_dualsense_effects();
    let (pid, exe) = media_apps::open_game_page(stream.profile, service, &stream.url)?;
    let target = WatchTarget::Process { pid, exe };
    *OPEN.lock().unwrap_or_else(|e| e.into_inner()) = Some((game_id.clone(), service, target.clone()));
    pointer::stream_opened(pid, stream.pages);
    logs::info(format!("{service} : {} (PID {pid})", stream.title));

    if let Ok(mut last) = state.launch_target.lock() {
        *last = Some(target.clone());
    }
    // A browser never looks like a game: known here, the PS button finds it
    if let Ok(mut external) = state.external_game.lock() {
        *external = Some(ExternalGame { title: title.clone(), target: target.clone(), hwnd: 0, media: true });
    }
    play::follow(app, game_id, title.clone(), target.clone(), Some(service.to_string()), String::new());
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
            overlay::OverlayNotification::new("pad", tr!("La manette commande {app}", app = service))
                .body(stream.sign_in_help)
                .duration_ms(9000),
        );
    }
    tell_tv_status(app);
    Ok(())
}
