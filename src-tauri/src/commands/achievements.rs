//! Achievements.

use crate::*;

pub(crate) fn achievement_accounts(state: &AppState) -> Result<achievements::AchievementAccounts, String> {
    let epic_launcher = stores::owned::epic_account();
    let guard = state
        .persisted
        .lock()
        .map_err(|_| "State lock poisoned".to_string())?;
    Ok(achievements::AchievementAccounts {
        retro: guard.retro_account.clone(),
        xbox: guard.xbox_account.clone(),
        epic: guard.epic_account.or_launcher(epic_launcher.clone()),
        epic_launcher,
        ea: guard.ea_account.clone(),
    })
}

/// EA renews its session from time to time: the old one would no longer open anything at the next start.
pub(crate) fn keep_ea_session(state: &AppState) {
    let Ok(mut guard) = state.persisted.lock() else { return };
    if let Some(session) = ea_account::renewed_session(&guard.ea_account) {
        guard.ea_account.session = session;
        let _ = save_state(&guard);
    }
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
        let overview = achievements::overview(&games, &accounts, online);
        keep_ea_session(&state);
        Ok(overview)
    })
    .await
    .map_err(crate::lang::technical)?
}

#[tauri::command]
pub(crate) async fn game_achievements(
    key: String,
    app: AppHandle,
) -> Result<Vec<achievements::Achievement>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let list = achievements::game_achievements(&key, &achievement_accounts(&state)?);
        keep_ea_session(&state);
        list
    })
    .await
    .map_err(crate::lang::technical)?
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
    .map_err(crate::lang::technical)?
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
    .map_err(crate::lang::technical)?
}

/// Epic account whose achievements are read: a 32-character ID, nothing for none, `None` for the one of the
/// Epic launcher.
#[tauri::command]
pub(crate) async fn save_epic_account(
    account_id: Option<String>,
    app: AppHandle,
) -> Result<settings::EpicAccount, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let mut account = settings::EpicAccount {
            off: account_id.as_deref().is_some_and(|id| id.trim().is_empty()),
            account_id: account_id.unwrap_or_default(),
        };
        if account.is_complete() {
            account.account_id = achievements::check_epic_account(&account)?;
            // The one Vesper found, confirmed: it keeps following the launcher
            if stores::owned::epic_account().as_ref() == Some(&account.account_id) {
                account.account_id.clear();
            }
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
    .map_err(crate::lang::technical)?
}

/// Opens EA's sign-in page. `None` when the player closed it without signing in.
#[tauri::command]
pub(crate) async fn ea_sign_in(app: AppHandle) -> Result<Option<settings::EaAccount>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let Some(account) = ea_account::sign_in(&app)? else { return Ok(None) };
        let state = app.state::<AppState>();
        let mut guard = state.persisted.lock().map_err(|_| "State lock poisoned".to_string())?;
        guard.ea_account = account.clone();
        save_state(&guard)?;
        Ok(Some(account.redacted()))
    })
    .await
    .map_err(crate::lang::technical)?
}

#[tauri::command]
pub(crate) async fn ea_sign_out(app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let mut guard = state.persisted.lock().map_err(|_| "State lock poisoned".to_string())?;
        guard.ea_account = Default::default();
        ea_account::forget();
        save_state(&guard)
    })
    .await
    .map_err(crate::lang::technical)?
}
