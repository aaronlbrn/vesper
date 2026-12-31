//! Games played on another computer, in a page of the browser (Amazon Luna, Xbox Cloud Gaming) or in an app
//! (GeForce NOW). One at a time, followed like a game.

use crate::switcher::WatchTarget;
use crate::*;
use std::path::PathBuf;

/// The game whose page or app is open, its service and its window
static OPEN: Mutex<Option<(String, &'static str, WatchTarget)>> = Mutex::new(None);

pub(crate) struct Stream {
    pub(crate) game_id: String,
    pub(crate) title: String,
    /// « Amazon Luna »
    pub(crate) service: &'static str,
    /// Short name, after the title: an installed game can have the same one
    pub(crate) mark: &'static str,
    pub(crate) place: Place,
    pub(crate) sign_in_help: String,
}

/// Where the game is played
pub(crate) enum Place {
    Page {
        /// Folder of the browser that keeps its sign-in
        profile: &'static str,
        url: String,
        pages: pointer::StreamSite,
    },
    App {
        exe: PathBuf,
        argument: String,
    },
}

/// Several programs of the app take turns while a game starts: all those of its folder are the game.
fn target_of_app(exe: &Path) -> WatchTarget {
    WatchTarget::Folder(exe.parent().unwrap_or(exe).to_string_lossy().into_owned())
}

/// The program that shows the game, only there while one is played.
fn player_of_app(exe: &Path) -> String {
    exe.with_file_name("GeForceNOWStreamer.exe").to_string_lossy().into_owned()
}

/// Another game was started in the same app: its programs are still there, but they play something else.
pub(crate) fn is_replaced(game_id: &str, target: &WatchTarget) -> bool {
    let open = OPEN.lock().unwrap_or_else(|e| e.into_inner());
    open.as_ref().is_some_and(|(id, _, now)| replaces(id, now, game_id, target))
}

fn replaces(now_id: &str, now: &WatchTarget, game_id: &str, target: &WatchTarget) -> bool {
    now_id != game_id && now == target
}

fn open_page() -> Option<(String, &'static str, WatchTarget)> {
    let open = OPEN.lock().unwrap_or_else(|e| e.into_inner()).clone();
    open.filter(|(_, _, target)| !switcher::find_game_pids(target).is_empty())
}

/// Opens this game where Vesper is, or comes back to it. The controller goes straight to it.
pub(crate) fn launch(stream: Stream, close_running: bool, app: &AppHandle) -> Result<(), String> {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let Stream { game_id, service, .. } = stream;
    let title = format!("{} ({})", stream.title, stream.mark);
    let state = app.state::<AppState>();

    over_game::note_window_before_launch(app);
    let open = open_page();
    if open.as_ref().is_some_and(|(id, _, _)| *id == game_id) && commands::game::bring_game_back(app) {
        launch::already_in_front(app, &format!("media:{game_id}"));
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
    let in_app = matches!(stream.place, Place::App { .. });
    let target = match stream.place {
        Place::Page { profile, url, pages } => {
            let (pid, exe) = media_apps::open_game_page(profile, service, &url)?;
            pointer::stream_opened(pid, pages);
            WatchTarget::Process { pid, exe }
        }
        Place::App { exe, argument } => {
            let target = target_of_app(&exe);
            // It does not start a game while its window is open. Opened without Vesper, it may be playing one:
            // only closed then if the user has agreed to close what is open
            if running_game::window(&target) != 0 {
                let is_playing = !switcher::find_game_pids(&WatchTarget::ExactExe(player_of_app(&exe))).is_empty();
                if (is_playing && !close_running) || !running_game::close(&target) {
                    return Err(commands::game::still_open(service));
                }
            }
            std::process::Command::new(&exe)
                .arg(argument)
                .current_dir(exe.parent().unwrap_or(&exe))
                .spawn()
                .map_err(|e| tr!("Impossible d’ouvrir {app} : {e}", app = service, e))?;
            target
        }
    };
    *OPEN.lock().unwrap_or_else(|e| e.into_inner()) = Some((game_id.clone(), service, target.clone()));
    logs::info(format!("{service} : {}", stream.title));

    if let Ok(mut last) = state.launch_target.lock() {
        *last = Some(target.clone());
    }
    // A browser never looks like a game: known here, the PS button finds it
    if let Ok(mut external) = state.external_game.lock() {
        *external = Some(ExternalGame { title: title.clone(), target: target.clone(), hwnd: 0, media: true });
    }
    if in_app {
        // It takes a while to show something: the launch screen stays until then
        launch::follow(app, format!("media:{game_id}"), title.clone(), target.clone(), None, false);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_another_game_in_the_same_app_replaces_the_first() {
        let app = target_of_app(Path::new(r"C:\NVIDIA Corporation\GeForceNOW\CEF\GeForceNOW.exe"));
        assert_eq!(app, WatchTarget::Folder(r"C:\NVIDIA Corporation\GeForceNOW\CEF".into()));
        let page = |pid| WatchTarget::Process { pid, exe: "msedge.exe".into() };
        assert!(replaces("gfn:steam:2", &app, "gfn:steam:1", &app));
        assert!(!replaces("gfn:steam:1", &app, "gfn:steam:1", &app), "the same game");
        assert!(!replaces("luna:B", &page(2), "luna:A", &page(1)), "each page tells by itself when it closes");
        assert!(!replaces("luna:B", &page(2), "gfn:steam:1", &app));
    }
}
