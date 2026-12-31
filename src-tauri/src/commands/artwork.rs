//! Pictures of the games.

use crate::*;

/// Keeps the key, or forgets it when empty, and looks for the pictures it brings.
fn keep_sgdb_key(key: &str, app: AppHandle) -> Result<PersistedState, String> {
    let state = app.state::<AppState>();
    let key = Some(key.trim().to_string()).filter(|k| !k.is_empty());
    let updated = {
        let mut guard = state
            .persisted
            .lock()
            .map_err(|_| "State lock poisoned".to_string())?;
        guard.global_profile.steamgriddb_api_key = key.clone();
        save_state(&guard)?;
        guard.redacted_for_frontend()
    };

    if key.is_some() {
        covers::spawn_artwork_refresh(app.clone(), Arc::clone(&state.library), key, true);
    }

    Ok(updated)
}

#[tauri::command]
pub(crate) fn save_steamgriddb_key(api_key: String, app: AppHandle) -> Result<PersistedState, String> {
    keep_sgdb_key(&api_key, app)
}

/// The key is created on their page, outside Vesper.
#[tauri::command(async)]
pub(crate) fn open_steamgriddb_page(with_pad: bool, app: AppHandle) -> Result<(), String> {
    stores::open_uri(covers::SGDB_KEY_PAGE)?;
    if with_pad {
        let _ = pointer::set_active(&app, true);
    }
    Ok(())
}

/// The key just copied from their page: too long to type with a controller.
#[tauri::command]
pub(crate) async fn paste_steamgriddb_key(app: AppHandle) -> Result<PersistedState, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let copied = clipboard::text().unwrap_or_default();
        let key = covers::sgdb_key_in(&copied)
            .ok_or_else(|| tr!("Aucune clé copiée. Sur la page de SteamGridDB, copiez votre clé, puis revenez ici."))?;
        covers::check_sgdb_key(key)?;
        keep_sgdb_key(key, app)
    })
    .await
    .map_err(crate::lang::technical)?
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
                .ok_or_else(|| tr!("Jeu introuvable."))?
        };

        list_sgdb_artworks_for_game(&api_key, &game)
    })
    .await
    .map_err(crate::lang::technical)?
}

#[tauri::command]
pub(crate) async fn apply_sgdb_artwork(
    game_id: String,
    kind: String,
    url: String,
    app: AppHandle,
) -> Result<CoverReadyEvent, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let kind = ArtKind::parse(&kind).ok_or_else(|| crate::lang::technical("Type d'image inconnu."))?;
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
    .map_err(crate::lang::technical)?
}

/// Picks a local image file and applies it as poster, hero or logo for any game.
#[tauri::command]
pub(crate) async fn pick_local_artwork(
    game_id: String,
    kind: String,
    app: AppHandle,
) -> Result<Option<CoverReadyEvent>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let parsed = ArtKind::parse(&kind).ok_or_else(|| crate::lang::technical("Type d’image inconnu."))?;
        let dialog_title = match parsed {
            ArtKind::Poster | ArtKind::Square | ArtKind::Tile => tr!("Choisir une jaquette"),
            ArtKind::Hero => tr!("Choisir un fond d’écran"),
            ArtKind::Logo => tr!("Choisir un logo"),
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
            .map_err(|_| crate::lang::technical("Chemin d’image non valide."))?;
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
    .map_err(crate::lang::technical)?
}

/// This player shows square covers, or not any more. The missing ones are then looked for.
#[tauri::command]
pub(crate) fn want_square_covers(on: bool, app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    if covers::want_squares(on) {
        let key = state.persisted.lock().map_err(crate::lang::technical)?.global_profile.steamgriddb_api_key.clone();
        covers::spawn_artwork_refresh(app, Arc::clone(&state.library), key, false);
    }
    Ok(())
}

/// The games no cover was found for, each given only once: the page then invites the player to choose one.
#[tauri::command(async)]
pub(crate) fn take_missing_covers(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    let missing = {
        let library = state.library.lock().map_err(crate::lang::technical)?;
        library.games.iter().filter(|g| g.cover_missing && !g.hidden).map(|g| g.id.clone()).collect()
    };
    Ok(covers::take_untold(missing))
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

fn sanitize_theme_id(id: &str) -> String {
    id.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// Returns a `vesper-art` audio URL for a local per-game theme (`.mp3`, `.ogg`, `.wav`), if present.
#[tauri::command(async)]
pub(crate) fn game_theme_audio(game_id: String, state: State<'_, AppState>) -> Option<String> {
    let dir = covers::covers_cache_dir();
    let stem = format!("{}_theme", sanitize_theme_id(&game_id));
    for ext in ["mp3", "ogg", "wav"] {
        let candidate = dir.join(format!("{stem}.{ext}"));
        if candidate.is_file() {
            if let Some(url) = artwork_protocol::audio_url_for_file(&candidate) {
                return Some(url);
            }
        }
    }
    let install_dir = state
        .library
        .lock()
        .ok()
        .and_then(|lib| lib.games.iter().find(|g| g.id == game_id).map(|g| g.install_dir.clone()))
        .unwrap_or_default();
    if !install_dir.trim().is_empty() {
        let base = std::path::PathBuf::from(install_dir);
        for ext in ["mp3", "ogg", "wav"] {
            let candidate = base.join(format!("theme.{ext}"));
            if candidate.is_file() {
                if let Some(url) = artwork_protocol::audio_url_for_file(&candidate) {
                    return Some(url);
                }
            }
        }
    }
    None
}

/// Picks a local `.mp3`/`.ogg`/`.wav` file and saves it as the game's home theme music.
#[tauri::command]
pub(crate) async fn pick_game_theme_audio(
    game_id: String,
    app: AppHandle,
) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let _ptr_guard = crate::pointer::DialogPointerGuard::enter(&app);
        let picked = app
            .dialog()
            .file()
            .set_title(tr!("Choisir une musique"))
            .add_filter("Audio", &["mp3", "ogg", "wav"])
            .blocking_pick_file();
        let Some(file_path) = picked else {
            return Ok(None);
        };
        let path_buf = file_path
            .into_path()
            .map_err(|_| crate::lang::technical("Chemin audio non valide."))?;
        let ext = path_buf
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .filter(|e| matches!(e.as_str(), "mp3" | "ogg" | "wav"))
            .ok_or_else(|| tr!("Format audio non pris en charge (MP3, OGG ou WAV)."))?;
        let meta = std::fs::metadata(&path_buf).map_err(|_| tr!("Impossible de lire le fichier audio."))?;
        if meta.len() == 0 || meta.len() > artwork_protocol::MAX_AUDIO_BYTES {
            return Err(tr!("Le fichier audio doit faire entre 1 octet et 15 Mo."));
        }
        let dir = covers::covers_cache_dir();
        let _ = std::fs::create_dir_all(&dir);
        let stem = format!("{}_theme", sanitize_theme_id(&game_id));
        for old_ext in ["mp3", "ogg", "wav"] {
            let old = dir.join(format!("{stem}.{old_ext}"));
            if old.exists() {
                let _ = std::fs::remove_file(old);
            }
        }
        let dest = dir.join(format!("{stem}.{ext}"));
        std::fs::copy(&path_buf, &dest)
            .map_err(|e| tr!("Impossible d’enregistrer le thème musical : {e}", e))?;
        Ok(artwork_protocol::audio_url_for_file(&dest))
    })
    .await
    .map_err(crate::lang::technical)?
}
