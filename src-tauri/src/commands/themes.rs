//! The shop of themes, see `themes.rs`.

use crate::*;
use themes::ShopTheme;

/// What this PC already knows, at once.
#[tauri::command]
pub(crate) fn theme_catalog() -> Vec<ShopTheme> {
    themes::known()
}

/// The same after asking GitHub: only when the shop opens.
#[tauri::command(async)]
pub(crate) fn refresh_theme_catalog() -> Vec<ShopTheme> {
    themes::refresh()
}

/// Downloads a wallpaper that is not on this PC yet. The page then shows `vesper-art/wallpaper/<name>`.
#[tauri::command(async)]
pub(crate) fn bring_wallpaper(name: String) -> Result<(), String> {
    themes::bring_wallpaper(&name)
}
