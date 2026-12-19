use std::env;
use std::path::PathBuf;

pub fn detect_playnite_fullscreen(custom_path: Option<&str>) -> Option<String> {
    if let Some(custom) = custom_path {
        let trimmed = custom.trim();
        if !trimmed.is_empty() && PathBuf::from(trimmed).is_file() {
            return Some(trimmed.to_string());
        }
    }

    let mut candidates = Vec::new();
    if let Ok(local_app_data) = env::var("LOCALAPPDATA") {
        candidates.push(
            PathBuf::from(local_app_data)
                .join("Playnite")
                .join("Playnite.FullscreenApp.exe"),
        );
    }
    if let Ok(app_data) = env::var("APPDATA") {
        candidates.push(
            PathBuf::from(app_data)
                .join("Playnite")
                .join("Playnite.FullscreenApp.exe"),
        );
    }
    candidates.push(PathBuf::from(r"C:\Playnite\Playnite.FullscreenApp.exe"));

    candidates
        .into_iter()
        .find(|p| p.is_file())
        .map(|p| p.to_string_lossy().to_string())
}
