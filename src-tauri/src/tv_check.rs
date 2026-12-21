//! « Garder cette image ? » : picture settings never seen on the TV must be confirmed, or the desk comes back.
//! The countdown is held here and not by the interface, which nobody can see when the screen stays black.

use crate::settings::{save_state, GameTvOverride, GlobalTvProfile};
use crate::switcher::EffectiveTvSettings;
use crate::{emit_tv_error, logs, restore_desktop_internal, AppState};
use serde::Serialize;
use std::sync::atomic::Ordering;
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

const DELAY: Duration = Duration::from_secs(15);
/// Settings remembered as good: the usual ones, and those of a few games
const REMEMBERED: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Waiting,
    Kept,
    Refused,
}

struct Check {
    /// Changes with each question: an old countdown must not act on a new one
    turn: u64,
    settings: String,
    outcome: Outcome,
}

static CHECK: Mutex<Check> = Mutex::new(Check {
    turn: 0,
    settings: String::new(),
    outcome: Outcome::Kept,
});
static ANSWERED: Condvar = Condvar::new();

fn check() -> MutexGuard<'static, Check> {
    CHECK.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Debug, Clone, Serialize)]
struct TvCheckEvent {
    /// 0: the question is over
    seconds: u64,
}

fn tell(app: &AppHandle, seconds: u64) {
    let _ = app.emit("vesper://tv-check", TvCheckEvent { seconds });
}

/// What can leave the TV black: neither the sound nor the scaling.
fn fingerprint(profile: &GlobalTvProfile, game_ov: Option<&GameTvOverride>) -> String {
    let eff = EffectiveTvSettings::from_profile(profile, game_ov);
    format!(
        "{}|{}|{}|{}|{}",
        eff.target_display.to_lowercase(),
        eff.multi_monitor_mode,
        eff.resolution,
        eff.refresh_hz,
        eff.hdr_mode
    )
}

fn remember(known: &mut Vec<String>, settings: &str) {
    known.retain(|k| k != settings);
    known.push(settings.to_string());
    let extra = known.len().saturating_sub(REMEMBERED);
    known.drain(..extra);
}

/// Ends the question being asked. False when there is none.
fn answer(outcome: Outcome) -> Option<String> {
    let mut check = check();
    if check.outcome != Outcome::Waiting {
        return None;
    }
    check.outcome = outcome;
    ANSWERED.notify_all();
    Some(check.settings.clone())
}

/// Called once the TV shows these settings. Asks nothing if they have already been seen working.
pub fn begin(app: &AppHandle, profile: &GlobalTvProfile, game_ov: Option<&GameTvOverride>) {
    // Moonlight: nobody is in front of the virtual screen yet
    if profile.is_stream() {
        cancel(app);
        return;
    }
    let settings = fingerprint(profile, game_ov);
    let known = app
        .state::<AppState>()
        .persisted
        .lock()
        .map(|p| p.confirmed_tv_settings.contains(&settings))
        .unwrap_or(false);
    if known {
        if answer(Outcome::Kept).is_some() {
            tell(app, 0);
        }
        return;
    }
    let turn = {
        let mut check = check();
        if check.outcome == Outcome::Waiting && check.settings == settings {
            return;
        }
        check.turn += 1;
        check.settings = settings;
        check.outcome = Outcome::Waiting;
        // The countdown of the previous question stops
        ANSWERED.notify_all();
        check.turn
    };
    logs::info("Télé : réglages d’image à confirmer");
    tell(app, DELAY.as_secs());
    let app = app.clone();
    std::thread::spawn(move || {
        if expired(turn, DELAY) {
            give_desk_back(&app);
        }
    });
}

/// Waits for the answer. True when nobody gave one in time.
fn expired(turn: u64, delay: Duration) -> bool {
    let end = Instant::now() + delay;
    let mut check = check();
    loop {
        if check.turn != turn || check.outcome != Outcome::Waiting {
            return false;
        }
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            check.outcome = Outcome::Refused;
            ANSWERED.notify_all();
            return true;
        }
        check = ANSWERED
            .wait_timeout(check, left)
            .unwrap_or_else(|e| e.into_inner())
            .0;
    }
}

fn give_desk_back(app: &AppHandle) {
    tell(app, 0);
    let state = app.state::<AppState>();
    // Another switch may be going on
    for _ in 0..40 {
        if !state.transition_in_progress.load(Ordering::SeqCst) {
            break;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    if !state.tv_mode_active.load(Ordering::SeqCst) {
        return;
    }
    // A failure is told by the restore itself
    if restore_desktop_internal(app, false).is_ok() {
        emit_tv_error(
            app,
            "Image de la télé non confirmée : le Bureau est de retour. Vérifiez l’entrée HDMI, ou choisissez une autre résolution dans Réglages.",
        );
    }
}

/// « Garder »: these settings will not be asked about again.
pub fn keep(app: &AppHandle) -> Result<(), String> {
    let settings =
        answer(Outcome::Kept).ok_or_else(|| "Le Bureau est déjà en train de revenir".to_string())?;
    tell(app, 0);
    let state = app.state::<AppState>();
    let mut persisted = state
        .persisted
        .lock()
        .map_err(|_| "State lock poisoned".to_string())?;
    remember(&mut persisted.confirmed_tv_settings, &settings);
    save_state(&persisted)
}

/// The desk is back, or the settings are no longer in use: nothing left to ask.
pub fn cancel(app: &AppHandle) {
    if answer(Outcome::Refused).is_some() {
        tell(app, 0);
    }
}

/// A game starts only once its picture is known to be visible: it would hide the question.
pub fn wait() -> Result<(), String> {
    let mut check = check();
    let turn = check.turn;
    let mut asked = false;
    while check.turn == turn && check.outcome == Outcome::Waiting {
        asked = true;
        check = ANSWERED.wait(check).unwrap_or_else(|e| e.into_inner());
    }
    if asked && (check.turn != turn || check.outcome == Outcome::Refused) {
        return Err("Jeu non lancé : l’image de la télé n’a pas été confirmée.".to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask() -> u64 {
        let mut check = check();
        check.turn += 1;
        check.settings = "tv".into();
        check.outcome = Outcome::Waiting;
        check.turn
    }

    /// One test only: the question is shared by the whole process
    #[test]
    fn without_an_answer_the_desk_comes_back() {
        let turn = ask();
        assert!(expired(turn, Duration::from_millis(20)));
        assert_eq!(answer(Outcome::Kept), None, "trop tard pour garder");
        assert!(wait().is_ok(), "plus rien à attendre");

        let turn = ask();
        assert_eq!(answer(Outcome::Kept), Some("tv".into()));
        assert!(!expired(turn, Duration::from_millis(20)));

        // The countdown of an old question leaves the new one alone
        let old = ask();
        ask();
        assert!(!expired(old, Duration::ZERO));
        assert_eq!(check().outcome, Outcome::Waiting);

        // A game waits for the answer
        let game = std::thread::spawn(wait);
        std::thread::sleep(Duration::from_millis(50));
        assert!(!game.is_finished());
        answer(Outcome::Refused);
        assert!(game.join().unwrap().is_err());

        ask();
        let game = std::thread::spawn(wait);
        std::thread::sleep(Duration::from_millis(50));
        answer(Outcome::Kept);
        assert!(game.join().unwrap().is_ok());
    }

    #[test]
    fn only_what_can_hide_the_picture_is_asked_again() {
        let profile = GlobalTvProfile::default();
        let known = fingerprint(&profile, None);
        let changed = |edit: fn(&mut GlobalTvProfile)| {
            let mut new = profile.clone();
            edit(&mut new);
            fingerprint(&new, None) != known
        };
        assert!(changed(|p| p.resolution = "1920x1080".into()));
        assert!(changed(|p| p.refresh_hz = 120));
        assert!(changed(|p| p.hdr_mode = "on".into()));
        assert!(changed(|p| p.target_display = "autre".into()));
        assert!(!changed(|p| p.audio_device_id = "keep".into()));
        assert!(!changed(|p| p.button_style = "xbox".into()));

        let game = GameTvOverride { refresh_hz: Some(120), ..Default::default() };
        assert_ne!(fingerprint(&profile, Some(&game)), known);
    }

    #[test]
    fn forgets_the_oldest_settings_first() {
        let mut known = Vec::new();
        for i in 0..REMEMBERED + 3 {
            remember(&mut known, &i.to_string());
        }
        remember(&mut known, "5");
        assert_eq!(known.len(), REMEMBERED);
        assert_eq!(known.first().unwrap(), "3");
        assert_eq!(known.last().unwrap(), "5");
    }
}
