//! Pictures brought by the user, see `pictures.rs`.

use crate::*;

const MAX_ORIGINAL: u64 = 20 * 1024 * 1024;

/// Opens the Windows file picker and returns the bytes of the chosen picture, none when the user gives up.
#[tauri::command]
pub(crate) async fn pick_picture(app: AppHandle) -> Result<tauri::ipc::Response, String> {
    let bytes = tauri::async_runtime::spawn_blocking(move || {
        let _ptr_guard = crate::pointer::DialogPointerGuard::enter(&app);
        let picked = app
            .dialog()
            .file()
            .set_title(tr!("Choisir une image"))
            .add_filter("Images", &["png", "jpg", "jpeg", "webp", "bmp", "gif"])
            .blocking_pick_file();
        let Some(file) = picked else {
            return Ok(Vec::new());
        };
        let path = file.into_path().map_err(|_| crate::lang::technical("Chemin d’image non valide."))?;
        let meta = std::fs::metadata(&path).map_err(|_| tr!("Fichier image introuvable."))?;
        if meta.len() == 0 {
            return Err(tr!("L’image est illisible."));
        }
        if meta.len() > MAX_ORIGINAL {
            return Err(tr!("L’image doit faire moins de 20 Mo."));
        }
        std::fs::read(&path).map_err(|e| crate::lang::logged(e, tr!("L’image est illisible.")))
    })
    .await
    .map_err(crate::lang::technical)??;
    Ok(tauri::ipc::Response::new(bytes))
}

/// Keeps a profile picture, and returns its id. `save_player` then forgets the one it replaces.
#[tauri::command(async)]
pub(crate) fn save_avatar_picture(picture: pictures::Drawn) -> Result<String, String> {
    pictures::save(&picture)
}

/// Same for the banner of a player: a small copy for the menus in `poster`, the whole of it in `wide`.
/// `save_layout` then forgets the one it replaces.
#[tauri::command(async)]
pub(crate) fn save_banner_picture(picture: pictures::Drawn) -> Result<String, String> {
    pictures::save(&picture)
}

/// Same for the wallpaper of a player: a small copy for the menus in `poster`, the whole of it in `wide`.
#[tauri::command(async)]
pub(crate) fn save_wallpaper_picture(picture: pictures::Drawn) -> Result<String, String> {
    pro::require_pro()?;
    pictures::save(&picture)
}
