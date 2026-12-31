//! Xbox Cloud Gaming: its games, and the page they are played in.

use crate::commands::stream::{self, Place, Stream};
use crate::*;

/// Asked only for a subscriber whose plan has it.
#[tauri::command]
pub(crate) async fn xcloud_games() -> Result<Vec<gamepass::PassGame>, String> {
    tauri::async_runtime::spawn_blocking(xcloud::games).await.map_err(lang::technical)?
}

#[tauri::command]
pub(crate) async fn launch_xcloud_game(game_id: String, close_running: bool, app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || stream::launch(page_of(game_id)?, close_running, &app))
        .await
        .map_err(lang::technical)?
}

fn page_of(game_id: String) -> Result<Stream, String> {
    let game = xcloud::find(&game_id).ok_or_else(|| tr!("Jeu introuvable."))?;
    let url = xcloud::page_url(&game).ok_or_else(|| tr!("Ce jeu ne peut pas être ouvert depuis Vesper."))?;
    Ok(Stream {
        game_id,
        title: game.title,
        service: "Xbox Cloud Gaming",
        mark: "Xbox Cloud",
        place: Place::Page { profile: "xbox_cloud", url, pages: xcloud::PAGES },
        sign_in_help: tr!("Pour vous connecter à Microsoft : bouton PS ou Guide, puis Manette, puis la souris."),
    })
}
