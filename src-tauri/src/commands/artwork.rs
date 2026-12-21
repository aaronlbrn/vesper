//! Pictures of the games.

use crate::*;

#[tauri::command]
pub(crate) fn save_steamgriddb_key(
    api_key: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<PersistedState, String> {
    let trimmed = api_key.trim().to_string();
    let updated = {
        let mut guard = state
            .persisted
            .lock()
            .map_err(|_| "State lock poisoned".to_string())?;
        guard.global_profile.steamgriddb_api_key = if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.clone())
        };
        save_state(&guard)?;
        guard.redacted_for_frontend()
    };

    if !trimmed.is_empty() {
        covers::spawn_artwork_refresh(
            app,
            Arc::clone(&state.library),
            Some(trimmed),
            true,
        );
    }

    Ok(updated)
}

#[tauri::command]
pub(crate) async fn list_sgdb_artworks(game_id: String, app: AppHandle) -> Result<SgdbChoicesPayload, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let api_key = {
            let guard = state
                .persisted
                .lock()
                .map_err(|_| "State lock poisoned".to_string())?;
            guard
                .global_profile
                .steamgriddb_api_key
                .clone()
                .unwrap_or_default()
        };
        let game = {
            let lib = state
                .library
                .lock()
                .map_err(|_| "Library lock poisoned".to_string())?;
            lib.games
                .iter()
                .find(|g| g.id == game_id)
                .cloned()
                .ok_or_else(|| "Jeu introuvable.".to_string())?
        };

        list_sgdb_artworks_for_game(&api_key, &game)
    })
    .await
    .map_err(|e| format!("Erreur tâche interne : {e}"))?
}

#[tauri::command]
pub(crate) async fn apply_sgdb_artwork(
    game_id: String,
    kind: String,
    url: String,
    app: AppHandle,
) -> Result<CoverReadyEvent, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let kind = ArtKind::parse(&kind).ok_or_else(|| "Type d'image inconnu.".to_string())?;
        let ev = apply_chosen_artwork(&game_id, kind, &url)?;
        let state = app.state::<AppState>();
        if let Ok(mut lib) = state.library.lock() {
            if let Some(target) = lib.games.iter_mut().find(|g| g.id == game_id) {
                ev.apply_to(target);
                if kind == ArtKind::Poster && target.store_id == "manual" {
                    target.cover_path = None;
                }
            }
        }
        if kind == ArtKind::Poster {
            if let Ok(mut persisted) = state.persisted.lock() {
                if let Some(entry) = persisted.manual_games.iter_mut().find(|m| m.id == game_id) {
                    if entry.cover_path.is_some() {
                        entry.cover_path = None;
                        let _ = save_state(&persisted);
                    }
                }
            }
        }
        let _ = app.emit("vesper://cover-ready", ev.clone());
        Ok(ev)
    })
    .await
    .map_err(|e| format!("Erreur tâche interne : {e}"))?
}

/// Picks a local image file and applies it as poster, hero or logo for any game.
#[tauri::command]
pub(crate) async fn pick_local_artwork(
    game_id: String,
    kind: String,
    app: AppHandle,
) -> Result<Option<CoverReadyEvent>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let parsed = ArtKind::parse(&kind).ok_or_else(|| "Type d’image inconnu.".to_string())?;
        let dialog_title = match parsed {
            ArtKind::Poster => "Choisir une jaquette locale",
            ArtKind::Hero => "Choisir un fond d’écran local",
            ArtKind::Logo => "Choisir un logo local",
        };
        let _ptr_guard = crate::pointer::DialogPointerGuard::enter(&app);
        let picked = app
            .dialog()
            .file()
            .set_title(dialog_title)
            .add_filter("Images", &["png", "jpg", "jpeg", "webp", "bmp"])
            .blocking_pick_file();
        let Some(file_path) = picked else {
            return Ok(None);
        };
        let path_buf = file_path
            .into_path()
            .map_err(|_| "Chemin d’image non valide.".to_string())?;
        let ev = covers::apply_local_artwork(&game_id, parsed, &path_buf)?;
        let state = app.state::<AppState>();
        if let Ok(mut lib) = state.library.lock() {
            if let Some(target) = lib.games.iter_mut().find(|g| g.id == game_id) {
                ev.apply_to(target);
            }
        }
        let _ = app.emit("vesper://cover-ready", ev.clone());
        Ok(Some(ev))
    })
    .await
    .map_err(|e| format!("Erreur tâche interne : {e}"))?
}

/// Forgets the pictures chosen by hand: the official ones come back, and follow their updates again.
#[tauri::command]
pub(crate) fn reset_game_artwork(app: AppHandle, state: State<'_, AppState>, game_id: String) -> Result<(), String> {
    let key = state
        .persisted
        .lock()
        .map_err(|_| "State lock poisoned".to_string())?
        .global_profile
        .steamgriddb_api_key
        .clone();
    covers::unpin_artwork(&game_id);
    covers::spawn_artwork_refresh(app.clone(), Arc::clone(&state.library), key, false);
    Ok(())
}
