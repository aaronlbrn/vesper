//! Games added, hidden or renamed, and watched folders.

use super::system::spawn_watched_candidates_scan;
use crate::*;

/// Games of the Steam, Epic and GOG libraries, installed or not.
#[tauri::command]
pub(crate) async fn owned_games() -> Result<Vec<stores::steam_owned::OwnedGame>, String> {
    tauri::async_runtime::spawn_blocking(stores::owned::games)
        .await
        .map_err(crate::lang::technical)
}

/// The store asks where to install: the controller becomes a mouse when it is being used.
#[tauri::command(async)]
pub(crate) fn install_owned_game(
    game_id: String,
    with_pad: bool,
    app: AppHandle,
) -> Result<(), String> {
    let uri = stores::owned::install_uri(&game_id)?;
    stores::open_uri(&uri)?;
    if with_pad {
        let _ = pointer::set_active(&app, true);
    }
    Ok(())
}

/// Game Pass plan of this PC's player, as the Xbox app knows it. `None` without a subscription.
#[tauri::command(async)]
pub(crate) fn game_pass_plan() -> Option<&'static str> {
    gamepass::plan()
}

/// PC games of the Game Pass. Asked only for a subscriber.
#[tauri::command]
pub(crate) async fn game_pass_games() -> Result<Vec<gamepass::PassGame>, String> {
    tauri::async_runtime::spawn_blocking(gamepass::games)
        .await
        .map_err(crate::lang::technical)?
}

/// Installing or subscribing happens on the page of the game, outside Vesper. Returns what opened.
#[tauri::command(async)]
pub(crate) fn open_game_pass_page(
    product_id: String,
    with_pad: bool,
    app: AppHandle,
) -> Result<&'static str, String> {
    let xbox_app = gamepass::has_xbox_app();
    stores::open_uri(&gamepass::page_uri(&product_id, xbox_app)?)?;
    if with_pad {
        let _ = pointer::set_active(&app, true);
    }
    Ok(if xbox_app { "Xbox" } else { "Microsoft Store" })
}

/// Paid games Epic Games and Steam give away at this moment. Not asked when the player hides them.
#[tauri::command]
pub(crate) async fn free_games() -> Result<Vec<free_games::FreeGame>, String> {
    tauri::async_runtime::spawn_blocking(free_games::games)
        .await
        .map_err(crate::lang::technical)?
}

/// The game is claimed on the page of its store, outside Vesper.
#[tauri::command(async)]
pub(crate) fn open_free_game_page(game_id: String, with_pad: bool, app: AppHandle) -> Result<(), String> {
    stores::open_uri(&free_games::page_uri(&game_id, free_games::has_steam())?)?;
    if with_pad {
        let _ = pointer::set_active(&app, true);
    }
    Ok(())
}

/// Games on sale on Steam, GOG and Epic Games. Asked only once the player opens their tab.
#[tauri::command]
pub(crate) async fn deals() -> Result<deals::Deals, String> {
    tauri::async_runtime::spawn_blocking(deals::deals)
        .await
        .map_err(crate::lang::technical)?
}

/// Addresses where the logo of a game on sale may be.
#[tauri::command]
pub(crate) async fn deal_logos(game_id: String) -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || deals::logos_of(&game_id))
        .await
        .map_err(crate::lang::technical)
}

/// The price of a game on sale in the other stores.
#[tauri::command]
pub(crate) async fn deal_prices(game_id: String) -> Result<deal_prices::Prices, String> {
    tauri::async_runtime::spawn_blocking(move || deal_prices::prices(&game_id))
        .await
        .map_err(crate::lang::technical)?
}

/// The game is bought on the page of its store, outside Vesper.
#[tauri::command(async)]
pub(crate) fn open_deal_page(game_id: String, with_pad: bool, app: AppHandle) -> Result<(), String> {
    stores::open_uri(&deals::page_of(&game_id)?)?;
    if with_pad {
        let _ = pointer::set_active(&app, true);
    }
    Ok(())
}

#[tauri::command]
pub(crate) async fn pick_game_file(app: AppHandle) -> Result<Option<PickedGameFile>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let _ptr_guard = crate::pointer::DialogPointerGuard::enter(&app);
        let picked = app
            .dialog()
            .file()
            .set_title(tr!("Choisir un jeu (.exe ou .lnk)"))
            .add_filter(tr!("Jeux et raccourcis"), &["exe", "lnk"])
            .blocking_pick_file();

        let Some(file_path) = picked else {
            return Ok(None);
        };
        let path_buf = file_path
            .into_path()
            .map_err(|_| crate::lang::technical("Chemin de fichier non valide."))?;

        let suggested_title = suggest_title_from_path(&path_buf);
        let (suggested_arguments, suggested_working_dir) = if is_lnk_path(&path_buf) {
            match resolve_lnk_shortcut(&path_buf) {
                Ok(resolved) => (resolved.arguments, resolved.working_dir),
                Err(_) => (None, None),
            }
        } else {
            (None, None)
        };

        Ok(Some(PickedGameFile {
            path: path_buf.to_string_lossy().to_string(),
            suggested_title,
            suggested_arguments,
            suggested_working_dir,
        }))
    })
    .await
    .map_err(crate::lang::technical)?
}

#[tauri::command]
pub(crate) async fn pick_cover_image(app: AppHandle) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let _ptr_guard = crate::pointer::DialogPointerGuard::enter(&app);
        let picked = app
            .dialog()
            .file()
            .set_title(tr!("Choisir une jaquette"))
            .add_filter("Images", &["png", "jpg", "jpeg", "webp", "bmp"])
            .blocking_pick_file();

        let Some(file_path) = picked else {
            return Ok(None);
        };
        let path_buf = file_path
            .into_path()
            .map_err(|_| crate::lang::technical("Chemin d’image non valide."))?;
        Ok(Some(path_buf.to_string_lossy().to_string()))
    })
    .await
    .map_err(crate::lang::technical)?
}

#[tauri::command]
pub(crate) async fn pick_watched_folder(app: AppHandle) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let _ptr_guard = crate::pointer::DialogPointerGuard::enter(&app);
        let picked = app
            .dialog()
            .file()
            .set_title(tr!("Choisir un dossier de jeux à analyser"))
            .blocking_pick_folder();

        let Some(folder_path) = picked else {
            return Ok(None);
        };
        let path_buf = folder_path
            .into_path()
            .map_err(|_| crate::lang::technical("Chemin de dossier non valide."))?;
        Ok(Some(path_buf.to_string_lossy().to_string()))
    })
    .await
    .map_err(crate::lang::technical)?
}

#[tauri::command]
pub(crate) async fn add_manual_game(
    input: ManualGameInput,
    app: AppHandle,
) -> Result<LibrarySettingsUpdate, String> {
    add_manual_games_batch(vec![input], app).await
}

#[tauri::command]
pub(crate) async fn add_manual_games_batch(
    inputs: Vec<ManualGameInput>,
    app: AppHandle,
) -> Result<LibrarySettingsUpdate, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if inputs.is_empty() {
            return Err(tr!("Aucun jeu sélectionné."));
        }

        let mut validated = Vec::with_capacity(inputs.len());
        for raw in &inputs {
            validated.push(validate_manual_game_input(raw)?);
        }

        let state = app.state::<AppState>();
        let mut new_entries = Vec::with_capacity(validated.len());

        let (updated_settings, sgdb_key) = {
            let mut persisted = state
                .persisted
                .lock()
                .map_err(|_| "State lock poisoned".to_string())?;

            for item in validated {
                let existing_ids: Vec<String> = persisted
                    .manual_games
                    .iter()
                    .map(|g| g.id.clone())
                    .collect();
                let id = generate_manual_game_id(&item.title, &existing_ids);
                let entry = ManualGameEntry {
                    id,
                    title: item.title,
                    exe_path: item.exe_path,
                    arguments: item.arguments,
                    working_dir: item.working_dir,
                    cover_path: item.cover_path,
                    install_dir: item.install_dir,
                };
                persisted.manual_games.push(entry.clone());
                new_entries.push(entry);
            }

            save_state(&persisted)?;
            let key = persisted.global_profile.steamgriddb_api_key.clone();
            (persisted.redacted_for_frontend(), key)
        };

        let updated_library = {
            let mut lib = state
                .library
                .lock()
                .map_err(|_| "Library lock poisoned".to_string())?;
            for entry in &new_entries {
                let mut detected = manual_entry_to_detected_game(entry);
                populate_game_covers(&mut detected);
                lib.games.push(detected);
            }
            sort_games_in_place(&mut lib.games);
            recompute_store_summaries(&mut lib);
            lib.clone()
        };
        spawn_watched_candidates_scan(&app);

        covers::spawn_artwork_refresh(
            app.clone(),
            Arc::clone(&state.library),
            sgdb_key,
            false,
        );

        Ok(LibrarySettingsUpdate {
            library: updated_library,
            settings: updated_settings,
        })
    })
    .await
    .map_err(crate::lang::technical)?
}

#[tauri::command]
pub(crate) async fn update_manual_game(
    id: String,
    input: ManualGameInput,
    app: AppHandle,
) -> Result<LibrarySettingsUpdate, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let valid = validate_manual_game_input(&input)?;
        let state = app.state::<AppState>();

        let (updated_entry, updated_settings, sgdb_key) = {
            let mut persisted = state
                .persisted
                .lock()
                .map_err(|_| "State lock poisoned".to_string())?;
            let entry = persisted
                .manual_games
                .iter_mut()
                .find(|m| m.id == id)
                .ok_or_else(|| tr!("Jeu introuvable."))?;
            // The form does not show the install folder: keep it as long as the game is the same file.
            let same_file = normalize_windows_path(&entry.exe_path)
                == normalize_windows_path(&valid.exe_path);
            entry.install_dir = match valid.install_dir {
                None if same_file => entry.install_dir.take(),
                dir => dir,
            };
            entry.title = valid.title;
            entry.exe_path = valid.exe_path;
            entry.arguments = valid.arguments;
            entry.working_dir = valid.working_dir;
            entry.cover_path = valid.cover_path;
            let cloned_entry = entry.clone();
            save_state(&persisted)?;
            let key = persisted.global_profile.steamgriddb_api_key.clone();
            (cloned_entry, persisted.redacted_for_frontend(), key)
        };

        let updated_library = {
            let mut lib = state
                .library
                .lock()
                .map_err(|_| "Library lock poisoned".to_string())?;
            covers::recheck_artwork(&updated_entry.id);
            let mut rebuilt = manual_entry_to_detected_game(&updated_entry);
            if let Some(&ts) = updated_settings.local_last_played.get(&updated_entry.id) {
                rebuilt.last_played_unix = ts;
            }
            rebuilt.hidden = updated_settings.hidden_game_ids.contains(&updated_entry.id);
            populate_game_covers(&mut rebuilt);

            if let Some(existing) = lib.games.iter_mut().find(|g| g.id == updated_entry.id) {
                *existing = rebuilt;
            } else {
                lib.games.push(rebuilt);
            }
            sort_games_in_place(&mut lib.games);
            recompute_store_summaries(&mut lib);
            lib.clone()
        };
        spawn_watched_candidates_scan(&app);

        covers::spawn_artwork_refresh(
            app.clone(),
            Arc::clone(&state.library),
            sgdb_key,
            false,
        );

        Ok(LibrarySettingsUpdate {
            library: updated_library,
            settings: updated_settings,
        })
    })
    .await
    .map_err(crate::lang::technical)?
}

#[tauri::command]
pub(crate) async fn remove_manual_game(
    id: String,
    app: AppHandle,
) -> Result<LibrarySettingsUpdate, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();

        let updated_settings = {
            let mut persisted = state
                .persisted
                .lock()
                .map_err(|_| "State lock poisoned".to_string())?;
            let before = persisted.manual_games.len();
            persisted.manual_games.retain(|m| m.id != id);
            if persisted.manual_games.len() == before {
                return Err(tr!("Jeu introuvable."));
            }
            persisted.game_overrides.remove(&id);
            persisted.game_launch.remove(&id);
            persisted.hidden_game_ids.retain(|hid| hid != &id);
            persisted.set_favorite(&id, false);
            persisted.local_last_played.remove(&id);
            save_state(&persisted)?;
            persisted.redacted_for_frontend()
        };

        let updated_library = {
            let mut lib = state
                .library
                .lock()
                .map_err(|_| "Library lock poisoned".to_string())?;
            lib.games.retain(|g| g.id != id);
            recompute_store_summaries(&mut lib);
            lib.clone()
        };
        spawn_watched_candidates_scan(&app);

        Ok(LibrarySettingsUpdate {
            library: updated_library,
            settings: updated_settings,
        })
    })
    .await
    .map_err(crate::lang::technical)?
}

#[tauri::command]
pub(crate) async fn set_game_hidden(
    game_id: String,
    hidden: bool,
    app: AppHandle,
) -> Result<LibrarySettingsUpdate, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();

        let updated_settings = {
            let mut persisted = state
                .persisted
                .lock()
                .map_err(|_| "State lock poisoned".to_string())?;
            if hidden {
                if !persisted.hidden_game_ids.contains(&game_id) {
                    persisted.hidden_game_ids.push(game_id.clone());
                }
            } else {
                persisted.hidden_game_ids.retain(|id| id != &game_id);
            }
            save_state(&persisted)?;
            persisted.redacted_for_frontend()
        };

        let updated_library = {
            let mut lib = state
                .library
                .lock()
                .map_err(|_| "Library lock poisoned".to_string())?;
            apply_hidden_ids(&mut lib, &updated_settings.hidden_game_ids);
            lib.clone()
        };

        Ok(LibrarySettingsUpdate {
            library: updated_library,
            settings: updated_settings,
        })
    })
    .await
    .map_err(crate::lang::technical)?
}

#[tauri::command]
pub(crate) fn set_game_favorite(
    game_id: String,
    favorite: bool,
    state: State<'_, AppState>,
) -> Result<PersistedState, String> {
    let mut guard = state
        .persisted
        .lock()
        .map_err(|_| "State lock poisoned".to_string())?;
    guard.set_favorite(&game_id, favorite);
    save_state(&guard)?;
    Ok(guard.redacted_for_frontend())
}

/// Name shown instead of the one found, also used to look for pictures. Empty: back to the one found.
#[tauri::command]
pub(crate) async fn set_game_title(
    game_id: String,
    title: String,
    app: AppHandle,
) -> Result<LibrarySettingsUpdate, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let title: String = title.trim().chars().take(100).collect();
        let settings = {
            let mut persisted = state
                .persisted
                .lock()
                .map_err(|_| "State lock poisoned".to_string())?;
            if title.is_empty() {
                persisted.custom_titles.remove(&game_id);
            } else {
                persisted.custom_titles.insert(game_id.clone(), title);
            }
            save_state(&persisted)?;
            persisted.clone()
        };
        let library = {
            let mut lib = state
                .library
                .lock()
                .map_err(|_| "Library lock poisoned".to_string())?;
            apply_custom_titles(&mut lib, &settings.custom_titles);
            lib.clone()
        };
        covers::recheck_artwork(&game_id);
        covers::spawn_artwork_refresh(
            app.clone(),
            Arc::clone(&state.library),
            settings.global_profile.steamgriddb_api_key.clone(),
            false,
        );
        Ok(LibrarySettingsUpdate {
            library,
            settings: settings.redacted_for_frontend(),
        })
    })
    .await
    .map_err(crate::lang::technical)?
}

#[tauri::command]
pub(crate) async fn unhide_all_games(app: AppHandle) -> Result<LibrarySettingsUpdate, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let updated_settings = {
            let mut persisted = state
                .persisted
                .lock()
                .map_err(|_| "State lock poisoned".to_string())?;
            persisted.hidden_game_ids.clear();
            save_state(&persisted)?;
            persisted.redacted_for_frontend()
        };

        let updated_library = {
            let mut lib = state
                .library
                .lock()
                .map_err(|_| "Library lock poisoned".to_string())?;
            apply_hidden_ids(&mut lib, &[]);
            lib.clone()
        };

        Ok(LibrarySettingsUpdate {
            library: updated_library,
            settings: updated_settings,
        })
    })
    .await
    .map_err(crate::lang::technical)?
}

#[tauri::command]
pub(crate) async fn add_watched_folder(folder: String, app: AppHandle) -> Result<PersistedState, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let valid_folder = validate_watched_folder(&folder)?;
        let norm_new = normalize_windows_path(&valid_folder);
        let state = app.state::<AppState>();

        let mut persisted = state
            .persisted
            .lock()
            .map_err(|_| "State lock poisoned".to_string())?;
        let exists = persisted
            .watched_folders
            .iter()
            .any(|f| normalize_windows_path(f) == norm_new);
        if !exists {
            persisted.watched_folders.push(valid_folder);
            save_state(&persisted)?;
            spawn_watched_candidates_scan(&app);
        }
        Ok(persisted.redacted_for_frontend())
    })
    .await
    .map_err(crate::lang::technical)?
}

#[tauri::command]
pub(crate) async fn remove_watched_folder(folder: String, app: AppHandle) -> Result<PersistedState, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let norm_target = normalize_windows_path(&folder);
        let state = app.state::<AppState>();

        let mut persisted = state
            .persisted
            .lock()
            .map_err(|_| "State lock poisoned".to_string())?;
        persisted
            .watched_folders
            .retain(|f| normalize_windows_path(f) != norm_target);
        save_state(&persisted)?;
        spawn_watched_candidates_scan(&app);
        Ok(persisted.redacted_for_frontend())
    })
    .await
    .map_err(crate::lang::technical)?
}

#[tauri::command]
pub(crate) async fn scan_watched_folder(
    folder: String,
    app: AppHandle,
) -> Result<FolderScanResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let valid_folder = validate_watched_folder(&folder)?;
        let state = app.state::<AppState>();

        let known_games = {
            let lib = state
                .library
                .lock()
                .map_err(|_| "Library lock poisoned".to_string())?;
            lib.games.clone()
        };
        let watched_folders = {
            let persisted = state
                .persisted
                .lock()
                .map_err(|_| "State lock poisoned".to_string())?;
            persisted.watched_folders.clone()
        };

        scan_folder_for_candidates(Path::new(&valid_folder), &known_games, &watched_folders)
    })
    .await
    .map_err(crate::lang::technical)?
}
