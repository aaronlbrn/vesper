//! « Vous en étiez là » : the last picture of each game, shown by the interface to pick it up again.
//! Taken when the user asks for Vesper, and now and then for a game closed from its own menu.
//! They stay in Vesper's folder: one file for each game and player.

use crate::play::{self, Scene};
use crate::settings::{data_dir, OWNER};
use crate::{clips, logs, running_game, switcher, AppState};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

/// Between two pictures of a game that goes on
pub const EVERY: Duration = Duration::from_secs(600);
/// The first one comes sooner: a short game must have its own
pub const FIRST: Duration = Duration::from_secs(120);
/// Never wider than the end-of-game card, even on a 4K TV
const WIDTH: u32 = 1920;

static BUSY: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Serialize)]
pub struct Moment {
    pub game_id: String,
    pub url: String,
    /// Seconds since 1970
    pub at: u64,
}

fn root() -> PathBuf {
    data_dir().join("moments")
}

/// Ids hold characters that Windows refuses in a file name.
fn file_name(id: &str) -> String {
    let safe: String = id
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .take(60)
        .collect();
    format!("{safe}-{:016x}", crate::emulation::fnv1a_64(id.as_bytes()))
}

fn path_of(root: &Path, player: &str, game_id: &str) -> PathBuf {
    let player = if player.is_empty() { OWNER } else { player };
    root.join(file_name(player)).join(format!("{}.jpg", file_name(game_id)))
}

fn read(path: &Path, game_id: &str) -> Option<Moment> {
    Some(Moment {
        game_id: game_id.to_string(),
        url: crate::artwork_protocol::artwork_url_for_file(path)?,
        at: crate::stores::path_mtime_unix(path),
    })
}

pub fn list(player: &str, game_ids: impl Iterator<Item = String>) -> Vec<Moment> {
    let root = root();
    game_ids
        .filter_map(|id| read(&path_of(&root, player, &id), &id))
        .collect()
}

/// The user no longer wants them: nothing is kept.
pub fn forget_all() -> Result<(), String> {
    remove(&root())
}

pub fn forget_player(player: &str) {
    let _ = remove(&root().join(file_name(player)));
}

fn remove(dir: &Path) -> Result<(), String> {
    match fs::remove_dir_all(dir) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(tr!("Impossible d’effacer les images des parties : {e}", e))
        }
        _ => Ok(()),
    }
}

/// The guide button goes down: the menu is not there yet.
pub fn take_before_menu(app: &AppHandle) {
    if play::is_playing() {
        take(app, None);
    }
}

/// Now and then, during the game. Windows 10 frames what it captures: it would be seen.
pub fn take_during(app: &AppHandle, scene: Scene) {
    if clips::capture_is_discreet() {
        take(app, Some(scene));
    }
}

fn is_enabled(app: &AppHandle) -> bool {
    app.state::<AppState>()
        .persisted
        .lock()
        .is_ok_and(|p| p.global_profile.moments_enabled)
}

/// Without a scene, the game being played: finding it takes time, so the caller does not wait.
fn take(app: &AppHandle, scene: Option<Scene>) {
    if !is_enabled(app) || BUSY.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    thread::spawn(move || {
        // The page of Luna may be the one where Amazon asks for an address and a password
        let scene = scene.or_else(play::current_scene).filter(|s| !s.game_id.starts_with(crate::luna::PREFIX));
        if let Some(scene) = scene {
            match capture(&scene) {
                // Turned off while the picture was being written
                Ok(_) if !is_enabled(&app) => {
                    let _ = forget_all();
                }
                Ok(Some(moment)) => {
                    let _ = app.emit_to("tv", "vesper://moment", moment);
                }
                Ok(None) => {}
                Err(err) => logs::info(format!("Image de la partie : {err}")),
            }
        }
        BUSY.store(false, Ordering::SeqCst);
    });
}

fn capture(scene: &Scene) -> Result<Option<Moment>, String> {
    let pids = switcher::find_game_pids(&scene.target);
    let Some(window) = running_game::main_window(&pids).filter(|w| w.fills_screen) else {
        return Ok(None);
    };
    // Only the game, never what is in front of it
    let is_alone = || running_game::front_window() == window.handle;
    if !is_alone() {
        return Ok(None);
    }
    let picture = clips::grab_screen(running_game::monitor_of(window.handle))?;
    if !is_alone() || is_blank(&picture.bgra) {
        return Ok(None);
    }
    let path = path_of(&root(), &scene.player, &scene.game_id);
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    // Never a half-written picture on screen
    let tmp = path.with_extension("tmp");
    clips::save_jpeg(&picture, WIDTH, &tmp)?;
    fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
    Ok(read(&path, &scene.game_id))
}

/// A black screen between two scenes, or a protected one, is not a memory.
fn is_blank(bgra: &[u8]) -> bool {
    let (mut darkest, mut lightest) = (255u8, 0u8);
    for px in bgra.as_chunks::<4>().0.iter().step_by(997) {
        let light = px[0].max(px[1]).max(px[2]);
        darkest = darkest.min(light);
        lightest = lightest.max(light);
    }
    lightest.saturating_sub(darkest) < 24
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_player_and_game_has_its_own_file() {
        let root = Path::new("R");
        let mine = path_of(root, "", "steam:1");
        assert_eq!(mine, path_of(root, OWNER, "steam:1"));
        assert_ne!(mine, path_of(root, "p-2", "steam:1"));
        assert_ne!(path_of(root, "", "a:b"), path_of(root, "", "a_b"));
        let name = path_of(root, "", r"manual:C:\Jeux\é?.exe");
        let name = name.file_name().unwrap().to_string_lossy().to_string();
        assert!(!name.contains(['\\', ':', '?']), "{name}");
    }

    #[test]
    fn a_black_screen_is_not_kept() {
        let black = [0u8, 0, 0, 255].repeat(20_000);
        assert!(is_blank(&black));
        let mut scene = black.clone();
        scene[..40_000].fill(200);
        assert!(!is_blank(&scene));
        assert!(is_blank(&[]));
    }

    #[test]
    fn what_is_not_there_is_not_listed_and_forgetting_twice_is_fine() {
        let dir = std::env::temp_dir().join(format!("vesper_moments_{}", std::process::id()));
        assert!(read(&path_of(&dir, "", "steam:1"), "steam:1").is_none());
        fs::create_dir_all(dir.join("a")).unwrap();
        assert!(remove(&dir).is_ok());
        assert!(!dir.exists());
        assert!(remove(&dir).is_ok());
    }
}
