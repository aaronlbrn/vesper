//! Music screen and Spotify account.

use crate::*;

#[derive(Serialize)]
pub(crate) struct MusicState {
    installed: bool,
    spotify_installed: bool,
    /// Those Vesper can open, the one it takes without a choice first
    apps: Vec<music_apps::MusicApp>,
    /// More may come: Windows is still listing its applications
    searching_apps: bool,
    now: Option<media::NowPlaying>,
    volume: Option<u32>,
}

impl MusicState {
    fn read() -> Self {
        let spotify_installed = media::is_installed();
        let (apps, searching_apps) = music_apps::installed(spotify_installed);
        let now = media::now_playing();
        let volume = media::app_volume();
        Self {
            installed: !apps.is_empty() || now.is_some(),
            spotify_installed,
            apps,
            searching_apps,
            now,
            volume,
        }
    }

    /// Spotify takes a moment to report what it was just asked.
    fn read_soon() -> Self {
        std::thread::sleep(Duration::from_millis(250));
        Self::read()
    }
}

/// Starts Spotify behind Vesper, which stays in front of the window that appears.
pub(crate) fn open_spotify(app: &AppHandle) -> Result<(), String> {
    media::open()?;
    let app = app.clone();
    std::thread::spawn(move || {
        for _ in 0..40 {
            std::thread::sleep(Duration::from_millis(200));
            if media::is_spotify_window(foreground::current()) {
                focus_vesper(&app);
            }
        }
    });
    Ok(())
}

pub(crate) fn focus_vesper(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("tv") {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
    }
}

#[tauri::command(async)]
pub(crate) fn music_state() -> MusicState {
    MusicState::read()
}

/// Spotify stays behind Vesper, which has its playlists. In the others the music is chosen in their own
/// window: it comes in front, and the controller becomes a mouse when it is being used.
#[tauri::command(async)]
pub(crate) fn music_open(app_id: String, with_pad: bool, app: AppHandle) -> Result<MusicState, String> {
    if app_id == music_apps::SPOTIFY {
        open_spotify(&app)?;
    } else {
        music_apps::open(&app_id)?;
        if with_pad {
            let _ = pointer::set_active(&app, true);
        }
    }
    Ok(MusicState::read_soon())
}

#[tauri::command(async)]
pub(crate) fn music_control(action: String) -> Result<MusicState, String> {
    media::control(&action)?;
    Ok(MusicState::read_soon())
}

#[tauri::command(async)]
pub(crate) fn music_volume(delta: i32) -> Result<MusicState, String> {
    media::change_app_volume(delta)?;
    Ok(MusicState::read())
}

#[tauri::command]
pub(crate) async fn music_lyrics(
    title: String,
    artist: String,
    album: String,
    duration_ms: u64,
) -> Result<lyrics::LyricsResult, String> {
    tauri::async_runtime::spawn_blocking(move || lyrics::fetch(&title, &artist, &album, duration_ms))
        .await
        .map_err(crate::lang::technical)
}

#[derive(Serialize)]
pub(crate) struct SpotifyAccount {
    #[serde(flatten)]
    account: spotify::Account,
    redirect_uri: &'static str,
}

impl From<spotify::Account> for SpotifyAccount {
    fn from(account: spotify::Account) -> Self {
        Self {
            account,
            redirect_uri: spotify::REDIRECT_URI,
        }
    }
}

#[tauri::command(async)]
pub(crate) fn spotify_account() -> SpotifyAccount {
    spotify::account().into()
}

#[tauri::command(async)]
pub(crate) fn spotify_set_client_id(id: String) -> Result<SpotifyAccount, String> {
    spotify::set_client_id(&id).map(Into::into)
}

/// Waits for the user in the browser, for a few minutes at most.
#[tauri::command]
pub(crate) async fn spotify_connect(app: AppHandle) -> Result<SpotifyAccount, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let account = spotify::connect()?;
        focus_vesper(&app);
        Ok(account.into())
    })
    .await
    .map_err(crate::lang::technical)?
}

#[tauri::command]
pub(crate) fn spotify_cancel() {
    spotify::cancel_connect();
}

#[tauri::command(async)]
pub(crate) fn spotify_disconnect() -> SpotifyAccount {
    spotify::disconnect().into()
}

#[tauri::command]
pub(crate) async fn spotify_playlists() -> Result<Vec<spotify::Playlist>, String> {
    tauri::async_runtime::spawn_blocking(spotify::playlists)
        .await
        .map_err(crate::lang::technical)?
}

#[tauri::command]
pub(crate) async fn spotify_play(uri: String, app: AppHandle) -> Result<MusicState, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if media::now_playing().is_none() {
            open_spotify(&app)?;
        }
        spotify::play(&uri)?;
        Ok(MusicState::read_soon())
    })
    .await
    .map_err(crate::lang::technical)?
}
