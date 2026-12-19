//! Volume, mixer and sound outputs.

use crate::*;

#[tauri::command(async)]
pub(crate) fn get_volume() -> Result<volume::VolumeState, String> {
    volume::current()
}

#[tauri::command(async)]
pub(crate) fn change_volume(delta: i32) -> Result<volume::VolumeState, String> {
    volume::change(delta)
}

#[tauri::command(async)]
pub(crate) fn toggle_mute() -> Result<volume::VolumeState, String> {
    volume::toggle_mute()
}

#[derive(Serialize)]
pub(crate) struct SoundMixer {
    sessions: Vec<mixer::AppSound>,
    outputs: Vec<mixer::SoundOutput>,
}

/// Volume of each application, and the outputs that can be chosen.
#[tauri::command(async)]
pub(crate) fn sound_mixer(state: State<'_, AppState>) -> Result<SoundMixer, String> {
    let game = state
        .watchdog
        .running_target()
        .and_then(|target| switcher::find_game_pids(&target).first().copied());
    Ok(SoundMixer {
        sessions: mixer::sessions(game)?,
        outputs: mixer::outputs()?,
    })
}

#[tauri::command(async)]
pub(crate) fn sound_app_volume(id: String, delta: i32) -> Result<mixer::AppSound, String> {
    mixer::change(&id, delta)
}

#[tauri::command(async)]
pub(crate) fn sound_app_mute(id: String) -> Result<mixer::AppSound, String> {
    mixer::toggle_mute(&id)
}

/// Until the next change of screen, this output is kept, even when a game closes.
#[tauri::command(async)]
pub(crate) fn sound_select_output(id: String) -> Result<mixer::SoundOutput, String> {
    mixer::select_output(&id)
}
