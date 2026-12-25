//! Durations of the games, and the collections of the user.

use crate::*;
use std::collections::HashMap;

#[tauri::command(async)]
pub(crate) fn durations_known(state: State<'_, AppState>) -> HashMap<String, durations::GameDuration> {
    let games = state
        .library
        .lock()
        .map(|lib| lib.games.clone())
        .unwrap_or_default();
    durations::known_with_builtin(&games)
}

#[tauri::command]
pub(crate) async fn game_duration(
    game_id: String,
    title: String,
    app: AppHandle,
) -> Result<durations::GameDuration, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let account = app
            .state::<AppState>()
            .persisted
            .lock()
            .map_err(|_| "State lock poisoned".to_string())?
            .igdb
            .clone();
        if !account.is_complete() {
            return Err(tr!("Ajoutez d’abord vos identifiants IGDB."));
        }
        durations::find(&game_id, stores::search_title(&game_id, &title), &account)
    })
    .await
    .map_err(crate::lang::technical)?
}

/// Saved only once IGDB accepts the pair. An incomplete account is kept as is.
#[tauri::command]
pub(crate) async fn save_igdb_account(
    client_id: String,
    client_secret: String,
    app: AppHandle,
) -> Result<settings::IgdbAccount, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let trimmed_secret = client_secret.trim();
        let resolved_secret = if trimmed_secret == settings::SECRET_SET_MARKER {
            state
                .persisted
                .lock()
                .map_err(|_| "State lock poisoned".to_string())?
                .igdb
                .client_secret
                .clone()
        } else {
            trimmed_secret.to_string()
        };
        let account = settings::IgdbAccount {
            client_id: client_id.trim().to_string(),
            client_secret: resolved_secret,
        };
        if account.is_complete() {
            durations::check(&account)?;
        }
        let mut guard = state
            .persisted
            .lock()
            .map_err(|_| "State lock poisoned".to_string())?;
        guard.igdb = account.clone();
        save_state(&guard)?;
        Ok(account.redacted())
    })
    .await
    .map_err(crate::lang::technical)?
}

#[tauri::command(async)]
pub(crate) fn open_howlongtobeat(game_id: String, title: String) -> Result<(), String> {
    let title = stores::search_title(&game_id, &title);
    stores::open_uri(&durations::howlongtobeat_page(title))
}

#[tauri::command]
pub(crate) fn save_collections(
    collections: Vec<settings::Collection>,
    state: State<'_, AppState>,
) -> Result<Vec<settings::Collection>, String> {
    let mut guard = state
        .persisted
        .lock()
        .map_err(|_| "State lock poisoned".to_string())?;
    let cleaned = settings::clean_collections(collections);
    if cleaned.len() > pro::FREE_COLLECTIONS_LIMIT && cleaned.len() > guard.collections.len() {
        pro::require_pro()?;
    }
    guard.collections = cleaned;
    save_state(&guard)?;
    Ok(guard.collections.clone())
}
