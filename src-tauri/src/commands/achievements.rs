//! Achievements.

use crate::*;

pub(crate) fn achievement_accounts(state: &AppState) -> Result<achievements::AchievementAccounts, String> {
    let guard = state
        .persisted
        .lock()
        .map_err(|_| "State lock poisoned".to_string())?;
    Ok(achievements::AchievementAccounts {
        retro: guard.retro_account.clone(),
        xbox: guard.xbox_account.clone(),
        epic: guard.epic_account.clone(),
    })
}

#[tauri::command]
pub(crate) async fn achievements_overview(
    online: bool,
    app: AppHandle,
) -> Result<achievements::Overview, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let accounts = achievement_accounts(&state)?;
        let games = state
            .library
            .lock()
            .map_err(|_| "Library lock poisoned".to_string())?
            .games
            .clone();
        Ok(achievements::overview(&games, &accounts, online))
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
        let accounts = achievement_accounts(&app.state::<AppState>())?;
        achievements::game_achievements(&key, &accounts)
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
        let state = app.state::<AppState>();
        let trimmed_key = api_key.trim();
        let resolved_key = if trimmed_key == settings::SECRET_SET_MARKER {
            state
                .persisted
                .lock()
                .map_err(|_| "State lock poisoned".to_string())?
                .retro_account
                .api_key
                .clone()
        } else {
            trimmed_key.to_string()
        };
        let mut account = settings::RetroAccount {
            user: user.trim().to_string(),
            api_key: resolved_key,
        };
        if account.is_complete() {
            account.user = achievements::check_retro_account(&account)?;
        }
        let mut guard = state
            .persisted
            .lock()
            .map_err(|_| "State lock poisoned".to_string())?;
        guard.retro_account = account.clone();
        save_state(&guard)?;
        Ok(account.redacted())
    })
    .await
    .map_err(|e| format!("Erreur tâche interne : {e}"))?
}

/// Validates and saves the OpenXBL API key for native Xbox achievements.
#[tauri::command]
pub(crate) async fn save_xbox_account(
    api_key: String,
    app: AppHandle,
) -> Result<settings::XboxAccount, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let trimmed_key = api_key.trim();
        let resolved_key = if trimmed_key == settings::SECRET_SET_MARKER {
            state
                .persisted
                .lock()
                .map_err(|_| "State lock poisoned".to_string())?
                .xbox_account
                .api_key
                .clone()
        } else {
            trimmed_key.to_string()
        };
        let account = settings::XboxAccount {
            api_key: resolved_key,
        };
        if account.is_complete() {
            let _ = achievements::check_xbox_account(&account)?;
        }
        let mut guard = state
            .persisted
            .lock()
            .map_err(|_| "State lock poisoned".to_string())?;
        guard.xbox_account = account.clone();
        save_state(&guard)?;
        Ok(account.redacted())
    })
    .await
    .map_err(|e| format!("Erreur tâche interne : {e}"))?
}

/// Validates and saves the 32-char Epic Account ID for native Epic Games achievements.
#[tauri::command]
pub(crate) async fn save_epic_account(
    account_id: String,
    app: AppHandle,
) -> Result<settings::EpicAccount, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let mut account = settings::EpicAccount {
            account_id: account_id.trim().to_string(),
        };
        if account.is_complete() {
            account.account_id = achievements::check_epic_account(&account)?;
        }
        let mut guard = state
            .persisted
            .lock()
            .map_err(|_| "State lock poisoned".to_string())?;
        guard.epic_account = account.clone();
        save_state(&guard)?;
        Ok(account)
    })
    .await
    .map_err(|e| format!("Erreur tâche interne : {e}"))?
}
