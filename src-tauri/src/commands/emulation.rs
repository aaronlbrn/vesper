//! Emulators and their games.

use crate::*;

/// Saves the emulation settings and looks for the games they give.
pub(crate) fn apply_emulation(
    app: &AppHandle,
    change: impl FnOnce(&mut PersistedState),
) -> Result<LibrarySettingsUpdate, String> {
    let state = app.state::<AppState>();
    let settings = {
        let mut persisted = state
            .persisted
            .lock()
            .map_err(|_| "State lock poisoned".to_string())?;
        change(&mut persisted);
        save_state(&persisted)?;
        persisted.clone()
    };
    let library = {
        let mut lib = state
            .library
            .lock()
            .map_err(|_| "Library lock poisoned".to_string())?;
        refresh_emulated(&mut lib, &settings);
        lib.clone()
    };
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
}

#[tauri::command]
pub(crate) async fn emulation_search(app: AppHandle) -> Result<LibrarySettingsUpdate, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let found = emulation::Found::search(&emulation::fixed_drives());
        apply_emulation(&app, |persisted| {
            persisted.emulation.choose_missing(&found.emulators);
            persisted.emulation_found = found;
        })
    })
    .await
    .map_err(|e| format!("Erreur tâche interne : {e}"))?
}

fn validate_emulator_exe_path(path: &str) -> Result<(), String> {
    let trimmed = path.trim();
    if trimmed.is_empty()
        || trimmed.chars().any(|c| c.is_control())
        || !trimmed.to_ascii_lowercase().ends_with(".exe")
    {
        return Err("Chemin d’émulateur non valide (un fichier .exe est attendu).".to_string());
    }
    Ok(())
}

#[tauri::command]
pub(crate) async fn save_emulation(
    settings: emulation::EmulationSettings,
    app: AppHandle,
) -> Result<LibrarySettingsUpdate, String> {
    for path in settings.emulators.values().chain(settings.per_game.values()) {
        validate_emulator_exe_path(path)?;
    }
    tauri::async_runtime::spawn_blocking(move || {
        apply_emulation(&app, |persisted| persisted.emulation = settings)
    })
    .await
    .map_err(|e| format!("Erreur tâche interne : {e}"))?
}

#[tauri::command]
pub(crate) async fn pick_emulator(app: AppHandle) -> Result<Option<emulation::FoundEmulator>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let _ptr_guard = crate::pointer::DialogPointerGuard::enter(&app);
        let picked = app
            .dialog()
            .file()
            .set_title("Choisir un émulateur")
            .add_filter("Émulateurs", &["exe"])
            .blocking_pick_file();
        let Some(file) = picked else {
            return Ok(None);
        };
        let path = file
            .into_path()
            .map_err(|_| "Chemin de fichier non valide.".to_string())?;
        emulation::emulator_for(&path.to_string_lossy())
            .map(Some)
            .ok_or_else(|| "Cet émulateur n’est pas pris en charge par Vesper.".to_string())
    })
    .await
    .map_err(|e| format!("Erreur tâche interne : {e}"))?
}
