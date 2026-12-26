//! TV mode and its settings.

use super::clips::configure_clips;
use crate::*;

/// What a change of settings must do to a TV that is already on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct TvChange {
    sound: bool,
    /// Resolution, refresh rate, HDR, scaling
    picture: bool,
    /// Which screens are on
    screens: bool,
}

impl TvChange {
    fn between(old: &GlobalTvProfile, new: &GlobalTvProfile) -> Self {
        Self {
            sound: old.audio_device_id != new.audio_device_id,
            picture: (&old.resolution, old.refresh_hz, &old.hdr_mode, old.dpi_scale)
                != (&new.resolution, new.refresh_hz, &new.hdr_mode, new.dpi_scale),
            screens: (&old.target_display, &old.multi_monitor_mode)
                != (&new.target_display, &new.multi_monitor_mode),
        }
    }

    fn merge(self, other: Self) -> Self {
        Self {
            sound: self.sound || other.sound,
            picture: self.picture || other.picture,
            screens: self.screens || other.screens,
        }
    }
}

/// Applies changed settings to the TV, once the user has stopped going through the values.
pub(crate) fn schedule_tv_change(app: &AppHandle, change: TvChange) {
    static PENDING: Mutex<(u64, TvChange)> = Mutex::new((0, TvChange {
        sound: false,
        picture: false,
        screens: false,
    }));

    if change == TvChange::default() || !app.state::<AppState>().tv_mode_active.load(Ordering::SeqCst) {
        return;
    }
    let turn = {
        let mut pending = PENDING.lock().unwrap_or_else(|e| e.into_inner());
        pending.0 += 1;
        pending.1 = pending.1.merge(change);
        pending.0
    };
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(800));
        // Another switch may be going on
        for _ in 0..40 {
            if !app.state::<AppState>().transition_in_progress.load(Ordering::SeqCst) {
                break;
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        let change = {
            let mut pending = PENDING.lock().unwrap_or_else(|e| e.into_inner());
            if pending.0 != turn {
                return;
            }
            std::mem::take(&mut pending.1)
        };
        apply_tv_change(&app, change);
    });
}

pub(crate) fn apply_tv_change(app: &AppHandle, change: TvChange) {
    let state = app.state::<AppState>();
    let Ok(base_profile) = state.persisted.lock().map(|p| p.global_profile.clone()) else {
        return;
    };
    let in_stream = state.stream_mode_active.load(Ordering::SeqCst);
    let profile = if in_stream {
        match base_profile.for_stream() {
            Ok(p) => p,
            Err(_) => return,
        }
    } else {
        base_profile
    };
    let tell = |notes: switcher::Notes| {
        let _ = app.emit("vesper://tv-state", current_tv_status(&state, notes.told()));
    };
    let game_running = state.watchdog.phase() != WatchdogPhase::Idle;

    if game_running || !(change.picture || change.screens) {
        let mut notes = switcher::Notes::default();
        if change.picture || change.screens {
            // A game does not like its screen changing under it
            notes.tell(tr!("L’image changera à la fermeture du jeu"));
        }
        if change.sound && state.tv_mode_active.load(Ordering::SeqCst) {
            if let Some(done) = switcher::apply_tv_audio(&profile) {
                notes.usual(done);
            }
        }
        tell(notes);
        return;
    }

    let Ok(_guard) =
        TransitionGuard::try_acquire(&state.transition_in_progress, app, &tr!("Réglage de la Télé…"))
    else {
        return;
    };
    if !state.tv_mode_active.load(Ordering::SeqCst) {
        return;
    }
    // Turning desk screens on again, or changing TV, starts from the desk
    let result = if change.screens {
        restore_desktop_snapshot().and_then(|_| {
            state.tv_mode_active.store(false, Ordering::SeqCst);
            enter_tv_mode(&profile, None)
        })
    } else {
        enter_tv_mode(&profile, None)
    };
    match result {
        Ok(notes) => {
            state.tv_mode_active.store(true, Ordering::SeqCst);
            position_window_on_tv(app, &profile);
            tell(notes);
            tv_check::begin(app, &profile, None);
        }
        Err(err) => {
            if !state.tv_mode_active.load(Ordering::SeqCst) {
                if let Some(win) = app.get_webview_window("tv") {
                    let _ = win.set_fullscreen(false);
                }
            }
            tell(switcher::Notes::default());
            emit_tv_error(app, &err);
        }
    }
}

/// Tells each part of the engine what the user chose for it.
pub(crate) fn apply_choices(app: &AppHandle, profile: &GlobalTvProfile) {
    haptics::set_enabled(profile.menu_vibrations);
    haptics::set_dualsense_effects_enabled(profile.dualsense_effects);
    hotkeys::set_enabled(profile.global_hotkeys_enabled);
    discord_rpc::configure(profile);
    let state = app.state::<AppState>();
    let on_tv = state.tv_mode_active.load(Ordering::SeqCst) && !state.stream_mode_active.load(Ordering::SeqCst);
    quiet_windows::follow(on_tv && profile.wants_quiet_windows());
    configure_clips(app);
}

#[tauri::command]
pub(crate) fn save_global_profile(
    profile: GlobalTvProfile,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<PersistedState, String> {
    let mut guard = state
        .persisted
        .lock()
        .map_err(|_| "State lock poisoned".to_string())?;

    let old_mode = autostart::AutostartMode::from_flags(
        guard.global_profile.start_with_windows,
        guard.global_profile.start_in_foreground,
        guard.global_profile.start_on_tv,
    );
    let new_mode = autostart::AutostartMode::from_flags(
        profile.start_with_windows,
        profile.start_in_foreground,
        profile.start_on_tv,
    );
    if old_mode != new_mode {
        autostart::set_autostart_mode(new_mode)?;
    }

    let change = if state.stream_mode_active.load(Ordering::SeqCst) {
        match (guard.global_profile.for_stream(), profile.for_stream()) {
            (Ok(old), Ok(new)) => TvChange::between(&old, &new),
            _ => TvChange::default(),
        }
    } else {
        TvChange::between(&guard.global_profile, &profile)
    };
    if change.sound {
        mixer::clear_manual_choice();
    }
    // Never overwrite or receive real API secrets through generic profile saves
    let existing = std::mem::replace(&mut guard.global_profile, profile);
    guard.global_profile.steamgriddb_api_key = existing.steamgriddb_api_key;
    // Files are read and deleted there: only the folder window decides
    guard.global_profile.clips_folder = existing.clips_folder;
    guard.global_profile.clips_old_folders = existing.clips_old_folders;
    save_state(&guard)?;
    apply_choices(&app, &guard.global_profile);
    schedule_tv_change(&app, change);
    Ok(guard.redacted_for_frontend())
}

#[tauri::command]
pub(crate) fn save_game_tv_override(
    game_id: String,
    override_cfg: GameTvOverride,
    state: State<'_, AppState>,
) -> Result<PersistedState, String> {
    let mut guard = state
        .persisted
        .lock()
        .map_err(|_| "State lock poisoned".to_string())?;
    if override_cfg.is_empty() {
        guard.game_overrides.remove(&game_id);
    } else {
        guard.game_overrides.insert(game_id, override_cfg);
    }
    save_state(&guard)?;
    Ok(guard.redacted_for_frontend())
}

#[tauri::command]
pub(crate) async fn activate_tv_mode(app: AppHandle) -> Result<TvModeStatus, String> {
    tauri::async_runtime::spawn_blocking(move || activate_tv_mode_internal(&app))
        .await
        .map_err(crate::lang::technical)?
}

/// The user sees the TV: these picture settings are good.
#[tauri::command]
pub(crate) fn keep_tv_settings(app: AppHandle) -> Result<(), String> {
    tv_check::keep(&app)
}

#[tauri::command]
pub(crate) async fn activate_stream_mode(app: AppHandle) -> Result<TvModeStatus, String> {
    tauri::async_runtime::spawn_blocking(move || activate_stream_mode_internal(&app))
        .await
        .map_err(crate::lang::technical)?
}

#[derive(Debug, Serialize)]
pub(crate) struct SunshineCommands {
    pub exe_path: String,
    pub do_command: String,
    pub undo_command: String,
}

#[tauri::command]
pub(crate) fn stream_sunshine_commands() -> SunshineCommands {
    let exe_path = std::env::current_exe()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| "vesper.exe".to_string());
    SunshineCommands {
        do_command: format!("\"{exe_path}\" --stream"),
        undo_command: format!("\"{exe_path}\" --desktop"),
        exe_path,
    }
}

#[tauri::command]
pub(crate) async fn restore_desktop_now(app: AppHandle) -> Result<TvModeStatus, String> {
    tauri::async_runtime::spawn_blocking(move || restore_desktop_internal(&app, false))
        .await
        .map_err(crate::lang::technical)?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_settings_of_the_tv_touch_the_tv() {
        let old = GlobalTvProfile::default();
        let change = |edit: fn(&mut GlobalTvProfile)| {
            let mut new = old.clone();
            edit(&mut new);
            TvChange::between(&old, &new)
        };
        assert_eq!(change(|p| p.button_style = "xbox".into()), TvChange::default());
        assert_eq!(
            change(|p| p.audio_device_id = "keep".into()),
            TvChange { sound: true, ..Default::default() }
        );
        assert_eq!(
            change(|p| p.refresh_hz = 60).merge(change(|p| p.multi_monitor_mode = "extend".into())),
            TvChange { picture: true, screens: true, sound: false }
        );
    }
}
