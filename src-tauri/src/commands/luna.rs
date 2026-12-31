//! Amazon Luna: its games, and the page they are played in.

use crate::commands::stream::{self, Place, Stream};
use crate::*;

#[tauri::command]
pub(crate) async fn luna_games() -> Result<Vec<luna::LunaGame>, String> {
    tauri::async_runtime::spawn_blocking(luna::games).await.map_err(lang::technical)?
}

#[tauri::command]
pub(crate) async fn launch_luna_game(game_id: String, close_running: bool, app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || stream::launch(page_of(game_id)?, close_running, &app))
        .await
        .map_err(lang::technical)?
}

fn page_of(game_id: String) -> Result<Stream, String> {
    let game = luna::find(&game_id).ok_or_else(|| tr!("Jeu introuvable."))?;
    let url = luna::page_url(&game).ok_or_else(|| tr!("Ce jeu ne peut pas être ouvert depuis Vesper."))?;
    Ok(Stream {
        game_id,
        title: game.title,
        service: "Amazon Luna",
        mark: "Luna",
        place: Place::Page { profile: "luna", url, pages: luna::PAGES },
        sign_in_help: tr!("Pour vous connecter à Amazon : bouton PS ou Guide, puis Manette, puis la souris."),
    })
}
