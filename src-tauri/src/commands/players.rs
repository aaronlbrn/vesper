//! Players of this PC, and what they write about their games.

use crate::*;
use crate::player_code::CodeAnswer;
use std::collections::HashMap;

fn change(
    state: &AppState,
    run: impl FnOnce(&mut PersistedState) -> Result<(), String>,
) -> Result<PersistedState, String> {
    let mut guard = state
        .persisted
        .lock()
        .map_err(|_| "State lock poisoned".to_string())?;
    run(&mut guard)?;
    save_state(&guard)?;
    Ok(guard.redacted_for_frontend())
}

/// The pictures this player brought: their profile picture, their wallpaper and their banner.
fn pictures_of(state: &AppState, player: &str) -> Vec<String> {
    let Ok(guard) = state.persisted.lock() else { return Vec::new() };
    let playing = (guard.active_player() == player).then_some(&guard.layout);
    let known = guard.players.iter().find(|p| p.id == player);
    let banner = playing.and_then(transfer::banner_of);
    known.into_iter().flat_map(transfer::pictures_of_player).chain(banner).map(str::to_string).collect()
}

#[tauri::command]
pub(crate) fn save_player(player: settings::Player, state: State<'_, AppState>) -> Result<PersistedState, String> {
    let id = player.id.clone();
    let before = pictures_of(&state, &id);
    let saved = change(&state, |s| s.save_player(player))?;
    let kept = pictures_of(&state, &id);
    before.iter().filter(|old| !kept.contains(old)).for_each(|old| pictures::forget(old));
    Ok(saved)
}

#[tauri::command]
pub(crate) fn switch_player(id: String, state: State<'_, AppState>) -> Result<PersistedState, String> {
    change(&state, |s| {
        if id != s.active_player() && s.is_player_locked(&id, now()) {
            return Err(tr!("Ce profil est protégé par un code."));
        }
        s.switch_player(&id)
    })
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Wrong codes are saved too: opening Vesper again does not shorten the wait.
fn answer(
    state: &AppState,
    run: impl FnOnce(&mut PersistedState) -> Result<CodeAnswer, String>,
) -> Result<CodeAnswer, String> {
    let mut answer = CodeAnswer::default();
    let settings = change(state, |s| {
        answer = run(s)?;
        Ok(())
    })?;
    Ok(CodeAnswer { settings: answer.open.then_some(settings), ..answer })
}

#[tauri::command]
pub(crate) fn open_player(id: String, code: String, state: State<'_, AppState>) -> Result<CodeAnswer, String> {
    answer(&state, |s| s.open_player(&id, &code, now()))
}

/// `code` empty: removes it.
#[tauri::command]
pub(crate) fn set_player_code(
    id: String,
    current: String,
    code: String,
    state: State<'_, AppState>,
) -> Result<CodeAnswer, String> {
    answer(&state, |s| s.set_player_code(&id, &current, &code, now()))
}

/// The owner forgot their code: Windows says whether it is them. Without a PIN on this PC, the code leaves in a day.
#[tauri::command]
pub(crate) async fn forget_player_code(app: AppHandle) -> Result<PersistedState, String> {
    let window = app.get_webview_window("tv").and_then(|w| w.hwnd().ok()).map_or(0, |h| h.0 as isize);
    let proven = tauri::async_runtime::spawn_blocking(move || {
        player_code::ask_windows(window, &tr!("Retirer le code de votre profil Vesper"))
    })
    .await
    .map_err(lang::technical)??;
    change(&app.state::<AppState>(), |s| match proven {
        Some(false) => Ok(()),
        _ => s.forget_owner_code(proven == Some(true), now()),
    })
}

#[tauri::command]
pub(crate) fn remove_player(id: String, state: State<'_, AppState>) -> Result<PersistedState, String> {
    let pictures = pictures_of(&state, &id);
    let left = change(&state, |s| s.remove_player(&id))?;
    pictures.iter().for_each(|picture| pictures::forget(picture));
    moments::forget_player(&id);
    Ok(left)
}

/// How the player who plays arranged the home screen, the media apps and their profile. Forgets the banner
/// another one replaces.
#[tauri::command]
pub(crate) fn save_layout(layout: settings::Layout, state: State<'_, AppState>) -> Result<(), String> {
    let mut before = settings::Layout::default();
    let mut replaced = false;
    change(&state, |s| {
        before = std::mem::replace(&mut s.layout, layout.cleaned());
        replaced = before.banner_picture != s.layout.banner_picture;
        Ok(())
    })?;
    if replaced {
        pictures::forget(&before.banner_picture);
    }
    Ok(())
}

#[tauri::command]
pub(crate) fn save_game_meta(
    player_id: String,
    game_id: String,
    meta: settings::GameMeta,
    state: State<'_, AppState>,
) -> Result<(), String> {
    change(&state, |s| s.set_game_meta(&player_id, &game_id, meta)).map(drop)
}

/// Notes the page kept by itself, before settings.json had them.
#[tauri::command]
pub(crate) fn import_game_meta(
    meta: HashMap<String, HashMap<String, settings::GameMeta>>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    change(&state, |s| {
        s.import_game_meta(meta);
        Ok(())
    })
    .map(drop)
}
