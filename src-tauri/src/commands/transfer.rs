//! Settings exported to a file and brought back, see `transfer.rs`.

use crate::transfer::{Page, Transfer};
use crate::*;

/// The file chosen, until the user confirms.
static PICKED: Mutex<Option<Transfer>> = Mutex::new(None);

fn picked() -> std::sync::MutexGuard<'static, Option<Transfer>> {
    PICKED.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Serialize)]
pub(crate) struct PickedSettings {
    exported_at: u64,
    has_keys: bool,
    /// Shown to the user, who takes them or not
    programs: Vec<transfer::Brought>,
}

fn now_unix() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Replaces what the page keeps, see `page_store.rs`.
#[tauri::command(async)]
pub(crate) fn save_page(page: Page, state: State<'_, AppState>) -> Result<(), String> {
    page_store::check(&page)?;
    let mut persisted = state.persisted.lock().map_err(crate::lang::technical)?;
    if persisted.page == page {
        return Ok(());
    }
    persisted.page = page;
    save_state(&persisted)
}

/// `day` names the file. Returns false when the user gives up.
#[tauri::command]
pub(crate) async fn export_settings(app: AppHandle, page: Page, password: String, day: String) -> Result<bool, String> {
    pro::require_pro()?;
    tauri::async_runtime::spawn_blocking(move || {
        let settings = app
            .state::<AppState>()
            .persisted
            .lock()
            .map_err(crate::lang::technical)?
            .clone();
        let text = transfer::export(&settings, page, play::sessions(), &password, now_unix())?;
        let _ptr_guard = crate::pointer::DialogPointerGuard::enter(&app);
        let chosen = app
            .dialog()
            .file()
            .set_title(tr!("Exporter les réglages"))
            .set_file_name(format!("vesper-settings-{day}.json"))
            .add_filter("Vesper", &["json"])
            .blocking_save_file();
        let Some(file) = chosen else {
            return Ok(false);
        };
        let path = file.into_path().map_err(crate::lang::technical)?;
        std::fs::write(&path, text)
            .map_err(|e| crate::lang::logged(e, tr!("Impossible d’écrire le fichier à cet endroit.")))?;
        Ok(true)
    })
    .await
    .map_err(crate::lang::technical)?
}

/// Reads the file chosen, and changes nothing yet. None when the user gives up.
#[tauri::command]
pub(crate) async fn pick_settings_file(app: AppHandle) -> Result<Option<PickedSettings>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let _ptr_guard = crate::pointer::DialogPointerGuard::enter(&app);
        let chosen = app
            .dialog()
            .file()
            .set_title(tr!("Importer des réglages"))
            .add_filter("Vesper", &["json"])
            .blocking_pick_file();
        let Some(file) = chosen else {
            return Ok(None);
        };
        let path = file.into_path().map_err(crate::lang::technical)?;
        let unreadable = || tr!("Impossible de lire ce fichier.");
        let size = std::fs::metadata(&path).map_err(|e| crate::lang::logged(e, unreadable()))?.len();
        if size > transfer::MAX_BYTES {
            return Err(unreadable());
        }
        let text = std::fs::read_to_string(&path).map_err(|e| crate::lang::logged(e, unreadable()))?;
        let read = transfer::read(&text)?;
        let programs = {
            let state = app.state::<AppState>();
            let names: std::collections::HashMap<String, String> = {
                let library = state.library.lock().map_err(crate::lang::technical)?;
                library.games.iter().map(|g| (g.id.clone(), g.title.clone())).collect()
            };
            let here = state.persisted.lock().map_err(crate::lang::technical)?;
            read.brings(&here, |id| names.get(id).cloned(), |path| Path::new(path).is_file())
        };
        let told = PickedSettings { exported_at: read.exported_at, has_keys: read.has_keys(), programs };
        *picked() = Some(read);
        Ok(Some(told))
    })
    .await
    .map_err(crate::lang::technical)?
}

/// Replaces the settings with those of the file chosen. `page` is what the page keeps now, for the copy of
/// before; returns what it must keep instead. `programs`: the user takes those told by `pick_settings_file`.
#[tauri::command]
pub(crate) async fn import_settings(app: AppHandle, password: String, page: Page, programs: bool) -> Result<Page, String> {
    pro::require_pro()?;
    tauri::async_runtime::spawn_blocking(move || {
        let file = picked().clone().ok_or_else(|| crate::lang::technical("Aucun fichier de réglages choisi"))?;
        let outputs: Vec<String> = probe_hardware().audio_outputs.into_iter().map(|o| o.id).collect();
        let state = app.state::<AppState>();
        let profile = {
            let mut guard = state.persisted.lock().map_err(crate::lang::technical)?;
            let mut new = file.settings_for(&guard, &password, programs, &outputs, |path| Path::new(path).is_file())?;
            let before = transfer::export(&guard, page, play::sessions(), "", now_unix())?;
            settings::write_atomic(&transfer::backup_path(), &before)
                .map_err(|e| crate::lang::logged(e, tr!("La copie de vos réglages actuels a échoué : rien n’a changé.")))?;
            play::add_sessions(file.sessions(now_unix()))
                .map_err(|e| tr!("Vos réglages ne sont pas enregistrés : {e}", e))?;
            let saved = file.save_pictures(&mut new);
            if let Err(err) = save_state(&new) {
                saved.iter().for_each(|id| pictures::forget(id));
                return Err(err);
            }
            let old = std::mem::replace(&mut *guard, new);
            transfer::picture_ids(&old).iter().for_each(|id| pictures::forget(id));
            guard.global_profile.clone()
        };
        *picked() = None;
        super::tv::apply_choices(&app, &profile);
        // Games added by hand, hidden or renamed: the page starts again with them
        if let Err(err) = super::system::renew_library(&state) {
            logs::error(format!("Jeux non relus après l’import : {err}"));
        }
        Ok(file.page)
    })
    .await
    .map_err(crate::lang::technical)?
}
