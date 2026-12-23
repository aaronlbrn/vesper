//! Players of this PC, and what they write about their games.

use crate::*;
use std::collections::HashMap;

fn change(
    state: &AppState,
    run: impl FnOnce(&mut PersistedState) -> Result<(), String>,
) -> Result<PersistedState, String> {
    let mut guard = state
        .persisted
        .lock()
        .map_err(|_| "State lock poisoned".to_string())?;
    run(&mut guard)?;
    save_state(&guard)?;
    Ok(guard.redacted_for_frontend())
}

/// The picture this player brought, if they did not pick a drawing or a cover.
fn picture_of(state: &AppState, player: &str) -> Option<String> {
    let guard = state.persisted.lock().ok()?;
    let player = guard.players.iter().find(|p| p.id == player)?;
    pictures::id_of_avatar(player.avatar.as_deref()).map(str::to_string)
}

#[tauri::command]
pub(crate) fn save_player(player: settings::Player, state: State<'_, AppState>) -> Result<PersistedState, String> {
    let id = player.id.clone();
    let before = picture_of(&state, &id);
    let saved = change(&state, |s| s.save_player(player))?;
    if let Some(old) = before.filter(|old| picture_of(&state, &id).as_ref() != Some(old)) {
        pictures::forget(&old);
    }
    Ok(saved)
}

#[tauri::command]
pub(crate) fn switch_player(id: String, state: State<'_, AppState>) -> Result<PersistedState, String> {
    change(&state, |s| s.switch_player(&id))
}

#[tauri::command]
pub(crate) fn remove_player(id: String, state: State<'_, AppState>) -> Result<PersistedState, String> {
    let picture = picture_of(&state, &id);
    let left = change(&state, |s| s.remove_player(&id))?;
    if let Some(picture) = picture {
        pictures::forget(&picture);
    }
    moments::forget_player(&id);
    Ok(left)
}

/// How the player who plays arranged the home screen and the media apps.
#[tauri::command]
pub(crate) fn save_layout(layout: settings::Layout, state: State<'_, AppState>) -> Result<(), String> {
    change(&state, |s| {
        s.layout = layout.cleaned();
        Ok(())
    })
    .map(drop)
}

#[tauri::command]
pub(crate) fn save_game_meta(
    player_id: String,
    game_id: String,
    meta: settings::GameMeta,
    state: State<'_, AppState>,
) -> Result<(), String> {
    change(&state, |s| s.set_game_meta(&player_id, &game_id, meta)).map(drop)
}

/// Notes the page kept by itself, before settings.json had them.
#[tauri::command]
pub(crate) fn import_game_meta(
    meta: HashMap<String, HashMap<String, settings::GameMeta>>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    change(&state, |s| {
        s.import_game_meta(meta);
        Ok(())
    })
    .map(drop)
}
