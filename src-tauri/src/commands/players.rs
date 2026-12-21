//! Players of this PC.

use crate::*;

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

#[tauri::command]
pub(crate) fn save_player(player: settings::Player, state: State<'_, AppState>) -> Result<PersistedState, String> {
    change(&state, |s| s.save_player(player))
}

#[tauri::command]
pub(crate) fn switch_player(id: String, state: State<'_, AppState>) -> Result<PersistedState, String> {
    change(&state, |s| s.switch_player(&id))
}

#[tauri::command]
pub(crate) fn remove_player(id: String, state: State<'_, AppState>) -> Result<PersistedState, String> {
    change(&state, |s| s.remove_player(&id))
}
