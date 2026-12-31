//! GeForce NOW: the games of the player it can start, and the app they are played in.

use crate::commands::stream::{self, Place, Stream};
use crate::*;

/// The app is on this PC. Without it, nothing of GeForce NOW is shown.
#[tauri::command(async)]
pub(crate) fn gfn_installed() -> bool {
    gfn::installed().is_some()
}

/// `owned`: the games of the player, installed or not. Asked only once GeForce NOW is turned on.
#[tauri::command]
pub(crate) async fn gfn_games(owned: Vec<gfn::GfnOwned>) -> Result<Vec<gfn::GfnMatch>, String> {
    tauri::async_runtime::spawn_blocking(move || gfn::games(&owned)).await.map_err(lang::technical)?
}

#[tauri::command]
pub(crate) async fn launch_gfn_game(game_id: String, close_running: bool, app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || stream::launch(app_of(game_id)?, close_running, &app))
        .await
        .map_err(lang::technical)?
}

fn app_of(game_id: String) -> Result<Stream, String> {
    let exe = gfn::installed().ok_or_else(|| tr!("L’application GeForce NOW n’est plus sur ce PC."))?;
    let game = gfn::find(&game_id).ok_or_else(|| tr!("Jeu introuvable."))?;
    let argument = gfn::argument(&game).ok_or_else(|| tr!("Ce jeu ne peut pas être ouvert depuis Vesper."))?;
    Ok(Stream {
        game_id,
        title: game.title,
        service: "GeForce NOW",
        mark: "GeForce NOW",
        place: Place::App { exe, argument },
        sign_in_help: tr!("Pour vous connecter à NVIDIA : bouton PS ou Guide, puis Manette, puis la souris."),
    })
}
