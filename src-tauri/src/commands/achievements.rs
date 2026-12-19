//! Achievements.

use crate::*;

pub(crate) fn retro_account(state: &AppState) -> Result<settings::RetroAccount, String> {
    let guard = state
        .persisted
        .lock()
        .map_err(|_| "State lock poisoned".to_string())?;
    Ok(guard.retro_account.clone())
}

#[tauri::command]
pub(crate) async fn achievements_overview(
    online: bool,
    app: AppHandle,
) -> Result<achievements::Overview, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let retro = retro_account(&state)?;
        let games = state
            .library
            .lock()
            .map_err(|_| "Library lock poisoned".to_string())?
            .games
            .clone();
        Ok(achievements::overview(&games, &retro, online))
    })
    .await
    .map_err(|e| format!("Erreur tâche interne : {e}"))?
}

#[tauri::command]
pub(crate) async fn game_achievements(
    key: String,
    app: AppHandle,
) -> Result<Vec<achievements::Achievement>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let retro = retro_account(&app.state::<AppState>())?;
        achievements::game_achievements(&key, &retro)
    })
    .await
    .map_err(|e| format!("Erreur tâche interne : {e}"))?
}

/// Saved only once RetroAchievements accepts the pair. An incomplete account is kept as is.
#[tauri::command]
pub(crate) async fn save_retro_account(
    user: String,
    api_key: String,
    app: AppHandle,
) -> Result<settings::RetroAccount, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut account = settings::RetroAccount {
            user: user.trim().to_string(),
            api_key: api_key.trim().to_string(),
        };
        if account.is_complete() {
            account.user = achievements::check_retro_account(&account)?;
        }
        let state = app.state::<AppState>();
        let mut guard = state
            .persisted
            .lock()
            .map_err(|_| "State lock poisoned".to_string())?;
        guard.retro_account = account.clone();
        save_state(&guard)?;
        Ok(account)
    })
    .await
    .map_err(|e| format!("Erreur tâche interne : {e}"))?
}
