pub mod amazon;
pub mod arrivals;
pub mod battlenet;
pub mod ea;
pub mod epic;
pub(crate) mod epic_launcher;
pub mod gog;
pub mod heroic;
pub mod hoyoplay;
pub mod itch;
pub mod last;
pub(crate) mod launcher_common;
pub mod lunar;
pub mod manual;
pub mod minecraft;
pub mod own_launcher;
pub mod owned;
pub mod playnite;
pub mod recomp;
pub mod riot;
pub mod rockstar;
pub mod steam;
pub mod steam_owned;
pub mod ubisoft;
pub mod uninstall;
pub mod xbox;

use crate::artwork_protocol::game_art_url;
use crate::covers::ArtKind;
use crate::emulation::{self, EmulationSettings};
use crate::game_exit::GameExit;
use crate::settings::ManualGameEntry;
use crate::switcher::{normalize_windows_path, process_path_matches_folder};
use base64::Engine;
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant, UNIX_EPOCH};

/// Temporary copy of a SQLite database (plus optional `-wal` and `-shm` sidecars),
/// deleted automatically on drop so store connectors never lock live launcher databases.
pub(crate) struct TempSqliteCopy {
    db: Option<Connection>,
    dir: PathBuf,
}

impl Drop for TempSqliteCopy {
    fn drop(&mut self) {
        self.db = None;
        let _ = fs::remove_dir_all(&self.dir);
    }
}

impl TempSqliteCopy {
    pub(crate) fn open(folder: &Path, filename: &str) -> Option<Self> {
        let src = folder.join(filename);
        if !src.is_file() {
            return None;
        }
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("vesper-store-db-{}-{n}", std::process::id()));
        fs::create_dir_all(&dir).ok()?;
        let mut copy = Self { db: None, dir };
        fs::copy(&src, copy.dir.join(filename)).ok()?;
        for suffix in ["-wal", "-shm"] {
            let side = format!("{filename}{suffix}");
            let side_src = folder.join(&side);
            if side_src.is_file() {
                let _ = fs::copy(&side_src, copy.dir.join(&side));
            }
        }
        // Open read-write on our private temp copy so SQLite can cleanly recover a WAL if present.
        copy.db = Connection::open_with_flags(
            copy.dir.join(filename),
            OpenFlags::SQLITE_OPEN_READ_WRITE,
        )
        .ok();
        copy.db.as_ref()?;
        Some(copy)
    }

    pub(crate) fn conn(&self) -> Option<&Connection> {
        self.db.as_ref()
    }
}

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;
pub(crate) const MAX_COVER_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LaunchTarget {
    ProtocolUri {
        uri: String,
    },
    Executable {
        path: String,
        args: Vec<String>,
        working_dir: Option<String>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetectedGame {
    pub id: String,
    pub store_id: String,
    pub store_name: String,
    pub title: String,
    pub install_dir: String,
    pub launch_target: LaunchTarget,
    #[serde(skip_serializing)]
    pub cover_path: Option<String>,
    #[serde(skip_serializing)]
    pub remote_cover_url: Option<String>,
    pub cover_data_url: Option<String>,
    /// No cover was found anywhere: `cover_data_url` is then the icon of the game, if it has one.
    #[serde(default)]
    pub cover_missing: bool,
    pub hero_data_url: Option<String>,
    pub logo_data_url: Option<String>,
    pub square_data_url: Option<String>,
    #[serde(default)]
    pub details: Option<crate::official::GameDetails>,
    pub last_played_unix: u64,
    #[serde(default)]
    pub hidden: bool,
}

impl DetectedGame {
    /// Name to look for online: pictures, details, durations.
    pub fn search_title(&self) -> &str {
        search_title(&self.id, &self.title)
    }
}

/// Number of a game sold by Steam. A game added to Steam by hand has none, and only its name says what it is.
pub fn steam_appid(game_id: &str) -> Option<&str> {
    game_id.strip_prefix("steam:").filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
}

/// Same as `DetectedGame::search_title`, when only the id and the title are at hand.
/// A Minecraft instance or profile is named after its version or by its player, which no shop knows.
pub fn search_title<'a>(game_id: &str, title: &'a str) -> &'a str {
    if game_id.starts_with("prism:") || game_id.starts_with("lunar:") {
        "Minecraft"
    } else if game_id == recomp::COOP_ID {
        recomp::POKOPIA
    } else {
        title
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoreSummary {
    pub id: String,
    pub name: String,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibraryPayload {
    pub games: Vec<DetectedGame>,
    pub stores: Vec<StoreSummary>,
    pub playnite_installed: bool,
    pub playnite_path: Option<String>,
    /// Games installed and not started since, with the date they came. See `arrivals`.
    #[serde(default)]
    pub arrivals: HashMap<String, u64>,
}

/// Trait implemented by every store integration (Steam, Epic Games, Xbox, GOG, etc.).
/// Adding a new launcher only requires implementing this trait and registering it in `registered_connectors()`.
pub trait StoreConnector: Send + Sync {
    fn id(&self) -> &'static str;
    fn name(&self) -> &'static str;
    fn scan(&self) -> Vec<DetectedGame>;
}

pub fn registered_connectors() -> Vec<Box<dyn StoreConnector>> {
    vec![
        Box::new(steam::SteamConnector),
        Box::new(epic::EpicConnector),
        Box::new(xbox::XboxConnector),
        Box::new(gog::GogConnector),
        Box::new(amazon::AmazonConnector),
        Box::new(itch::ItchConnector),
        // After the shops above, which also sell games using these launchers: see `drop_resold_games`.
        Box::new(heroic::HeroicConnector),
        Box::new(ea::EaConnector),
        Box::new(ubisoft::UbisoftConnector),
        Box::new(battlenet::BattleNetConnector),
        Box::new(riot::RiotConnector),
        Box::new(rockstar::RockstarConnector),
        Box::new(hoyoplay::HoYoPlayConnector),
        Box::new(own_launcher::OwnLauncherConnector),
        Box::new(minecraft::PrismConnector),
        Box::new(lunar::LunarConnector),
    ]
}

pub fn populate_game_covers(game: &mut DetectedGame) {
    // User-chosen cover image on a manual game takes priority over cached store/SGDB grids.
    if game.store_id == "manual" {
        if let Some(ref p) = game.cover_path {
            if let Some(url) = game_art_url(Path::new(p), ArtKind::Poster) {
                game.cover_data_url = Some(url);
            }
        }
    }

    // 1. Prefer the pictures saved by Vesper
    let cached = |kind| {
        crate::covers::cached_art_file(&game.id, kind).and_then(|f| game_art_url(&f, kind))
    };
    let (poster, hero, logo) = (
        cached(ArtKind::Poster),
        cached(ArtKind::Hero),
        cached(ArtKind::Logo),
    );
    if game.cover_data_url.is_none() {
        game.cover_data_url = poster;
    }
    game.hero_data_url = hero;
    game.logo_data_url = logo;
    game.square_data_url = cached(ArtKind::Square);

    // 2. Otherwise the local store picture, then the wide one saved by earlier versions
    if game.cover_data_url.is_none() {
        game.cover_data_url = game
            .cover_path
            .as_deref()
            .and_then(|p| game_art_url(Path::new(p), ArtKind::Poster))
            .or_else(|| {
                crate::covers::cached_cover_file_for_id(&game.id)
                    .and_then(|f| game_art_url(&f, ArtKind::Poster))
            });
    }

    // 3. Looked for everywhere, without finding one: the icon of the game
    game.cover_missing = game.cover_data_url.is_none() && crate::covers::is_cover_missing(game);
    if game.cover_missing {
        game.cover_data_url = crate::covers::icon_cover_url(&game.id);
    }
}

pub fn sort_games_in_place(games: &mut [DetectedGame]) {
    games.sort_by(|a, b| {
        b.last_played_unix
            .cmp(&a.last_played_unix)
            .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
    });
}

/// Steam and Microsoft do not sell console games: one of the same name there would be another game.
pub fn is_console_game(store_id: &str) -> bool {
    store_id == recomp::STORE_ID || emulation::is_emulated(store_id)
}

/// Recomputes visible (non-hidden) game counts per store summary.
pub fn recompute_store_summaries(library: &mut LibraryPayload) {
    for summary in &mut library.stores {
        summary.count = library
            .games
            .iter()
            .filter(|g| !g.hidden && g.store_id == summary.id)
            .count();
    }
}

/// Applies hidden IDs to a library and refreshes per-store visible counts.
pub fn apply_hidden_ids(library: &mut LibraryPayload, hidden_game_ids: &[String]) {
    let hidden_set: HashSet<&str> = hidden_game_ids.iter().map(|s| s.as_str()).collect();
    for game in &mut library.games {
        game.hidden = hidden_set.contains(game.id.as_str());
    }
    recompute_store_summaries(library);
}

/// A game bought on Steam or Epic may also be known by its publisher's launcher (EA, Ubisoft, Riot…).
/// Only the copy of the shop scanned first is kept, as it knows how to start the game.
fn drop_resold_games(detected: &mut Vec<DetectedGame>, already_found: &[DetectedGame]) {
    detected.retain(|game| {
        let dir = normalize_windows_path(&game.install_dir);
        dir.is_empty()
            || !already_found.iter().any(|other| {
                normalize_windows_path(&other.install_dir) == dir
                    || process_path_matches_folder(&dir, &other.install_dir)
            })
    });
}

/// A game of the Rockstar launcher added to Steam by hand is not sold by Steam: its own store keeps it.
/// Returns whether Steam lost some.
fn drop_steam_shortcuts_to(launcher_games: &[DetectedGame], found: &mut Vec<DetectedGame>) -> bool {
    let before = found.len();
    found.retain(|game| {
        let dir = normalize_windows_path(&game.install_dir);
        !game.id.starts_with("steam:shortcut_")
            || dir.is_empty()
            || !launcher_games.iter().any(|other| {
                normalize_windows_path(&other.install_dir) == dir
                    || process_path_matches_folder(&dir, &other.install_dir)
            })
    });
    found.len() != before
}

/// The running game is known by its title, and Prism may have the same version of Minecraft as Lunar.
fn tell_minecrafts_apart(detected: &mut [DetectedGame], already_found: &[DetectedGame]) {
    for game in detected.iter_mut().filter(|g| g.store_id == "lunar") {
        if already_found.iter().any(|other| other.title == game.title) {
            game.title.push_str(" (Lunar)");
        }
    }
}

/// Adds what Vesper knows about a game to what its shop says.
fn complete_game(
    game: &mut DetectedGame,
    hidden: &HashSet<&str>,
    local_last_played: &HashMap<String, u64>,
    details: &mut HashMap<String, crate::official::GameDetails>,
) {
    game.hidden = hidden.contains(game.id.as_str());
    if let Some(&played) = local_last_played.get(&game.id) {
        game.last_played_unix = game.last_played_unix.max(played);
    }
    populate_game_covers(game);
    game.details = details.remove(&game.id);
}

/// Emulated games with one "shop" per console.
fn scan_emulated(
    settings: &EmulationSettings,
    hidden: &HashSet<&str>,
    local_last_played: &HashMap<String, u64>,
    details: &mut HashMap<String, crate::official::GameDetails>,
) -> (Vec<DetectedGame>, Vec<StoreSummary>) {
    let mut games = emulation::scan_games(settings);
    let mut stores: Vec<StoreSummary> = Vec::new();
    for game in &mut games {
        complete_game(game, hidden, local_last_played, details);
        let visible = usize::from(!game.hidden);
        match stores.iter_mut().find(|s| s.id == game.store_id) {
            Some(store) => store.count += visible,
            None => stores.push(StoreSummary {
                id: game.store_id.clone(),
                name: game.store_name.clone(),
                count: visible,
            }),
        }
    }
    (games, stores)
}

/// Looks for the emulated games again, the rest of the library stays as it is.
pub fn refresh_emulated(library: &mut LibraryPayload, persisted: &crate::settings::PersistedState) {
    let hidden = persisted.hidden_game_ids.iter().map(String::as_str).collect();
    let (games, stores) = scan_emulated(
        &persisted.emulation,
        &hidden,
        &persisted.local_last_played,
        &mut crate::covers::cached_details(),
    );
    library.games.retain(|g| !emulation::is_emulated(&g.store_id));
    library.stores.retain(|s| !emulation::is_emulated(&s.id));
    library.games.extend(games);
    library.stores.extend(stores);
    apply_custom_titles(library, &persisted.custom_titles);
}

/// Names given by the user replace those of the shops and of the files.
pub fn apply_custom_titles(library: &mut LibraryPayload, titles: &HashMap<String, String>) {
    /// Names the renamed games had when they were found
    static ORIGINAL: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(Default::default);
    let mut original = ORIGINAL.lock().unwrap_or_else(|e| e.into_inner());
    for game in &mut library.games {
        if let Some(title) = titles.get(&game.id) {
            if *title != game.title {
                let found = std::mem::replace(&mut game.title, title.clone());
                original.entry(game.id.clone()).or_insert(found);
            }
        } else if let Some(title) = original.remove(&game.id) {
            game.title = title;
        }
    }
    sort_games_in_place(&mut library.games);
}


pub fn scan_all_stores(
    local_last_played: &HashMap<String, u64>,
    custom_playnite_path: Option<&str>,
    manual_games: &[ManualGameEntry],
    hidden_game_ids: &[String],
    emulated: &EmulationSettings,
    watched_folders: &[String],
) -> LibraryPayload {
    let mut connectors = registered_connectors();
    connectors.push(Box::new(recomp::RecompConnector::new(watched_folders)));
    connectors.push(Box::new(manual::ManualConnector::new(manual_games.to_vec())));

    let hidden_set: HashSet<&str> = hidden_game_ids.iter().map(|s| s.as_str()).collect();
    let mut details = crate::covers::cached_details();
    let mut stores = Vec::with_capacity(connectors.len());
    let mut all_games = Vec::new();
    let started = Instant::now();
    let mut slowest = (Duration::ZERO, "");

    for connector in connectors {
        let since = Instant::now();
        let mut detected = connector.scan();
        slowest = slowest.max((since.elapsed(), connector.id()));
        if connector.id() == "rockstar" && drop_steam_shortcuts_to(&detected, &mut all_games) {
            if let Some(steam) = stores.iter_mut().find(|s: &&mut StoreSummary| s.id == "steam") {
                steam.count = all_games.iter().filter(|g| !g.hidden && g.store_id == "steam").count();
            }
        }
        if connector.id() != "manual" {
            drop_resold_games(&mut detected, &all_games);
        }
        if ["hoyoplay", own_launcher::STORE_ID].contains(&connector.id()) {
            hoyoplay::drop_games_of_epic(&mut detected, &all_games);
        }
        if connector.id() == recomp::STORE_ID {
            recomp::drop_added_by_hand(&mut detected, manual_games);
        }
        tell_minecrafts_apart(&mut detected, &all_games);

        for game in &mut detected {
            complete_game(game, &hidden_set, local_last_played, &mut details);
        }

        let visible_count = detected.iter().filter(|g| !g.hidden).count();
        stores.push(StoreSummary {
            id: connector.id().to_string(),
            name: connector.name().to_string(),
            count: visible_count,
        });

        all_games.extend(detected);
    }

    let (games, consoles) =
        scan_emulated(emulated, &hidden_set, local_last_played, &mut details);
    all_games.extend(games);
    stores.extend(consoles);

    sort_games_in_place(&mut all_games);
    // Looked for every half minute: only a change is worth a line in the journal
    static LAST_COUNT: AtomicUsize = AtomicUsize::new(usize::MAX);
    if LAST_COUNT.swap(all_games.len(), Ordering::Relaxed) != all_games.len() {
        crate::logs::info(format!(
            "{} jeux trouvés en {} ms ; le plus long : {} ({} ms)",
            all_games.len(),
            started.elapsed().as_millis(),
            slowest.1,
            slowest.0.as_millis()
        ));
    }

    let playnite_path = playnite::detect_playnite_fullscreen(custom_playnite_path);
    LibraryPayload {
        games: all_games,
        stores,
        playnite_installed: playnite_path.is_some(),
        playnite_path,
        arrivals: HashMap::new(),
    }
}

/// What really starts: the file, its arguments and its folder, once a shortcut is followed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecutableLaunch {
    pub exe: String,
    pub args: Vec<String>,
    pub dir: String,
}

impl ExecutableLaunch {
    pub fn command_line(&self) -> String {
        manual::format_windows_command_line(&self.args)
    }
}

pub fn resolve_executable(path: &str, args: &[String], working_dir: Option<&str>) -> Result<ExecutableLaunch, String> {
    let requested = Path::new(path);
    if !requested.is_file() {
        return Err(tr!("Fichier introuvable : {path}. Le jeu a peut-être été déplacé ou supprimé.", path));
    }

    let (actual_exe, actual_args, actual_wd) = if manual::is_lnk_path(requested) {
        let resolved = manual::resolve_lnk_shortcut(requested)?;
        let target_path = Path::new(&resolved.target_path);
        if !target_path.is_file() {
            return Err(tr!(
                "La cible du raccourci est introuvable : {path}. Le jeu a peut-être été déplacé ou supprimé.",
                path = resolved.target_path
            ));
        }
        if !manual::is_exe_path(target_path) {
            return Err(tr!(
                "Le raccourci ne pointe pas vers un exécutable (.exe) : {path}.",
                path = resolved.target_path
            ));
        }
        let eff_args = if args.is_empty() {
            resolved
                .arguments
                .as_deref()
                .map(manual::parse_command_args)
                .unwrap_or_default()
        } else {
            args.to_vec()
        };
        let eff_wd = working_dir
            .map(str::to_string)
            .filter(|d| !d.trim().is_empty())
            .or(resolved.working_dir);
        (resolved.target_path, eff_args, eff_wd)
    } else if manual::is_exe_path(requested) {
        (path.to_string(), args.to_vec(), working_dir.map(str::to_string))
    } else {
        return Err(tr!("Format non pris en charge : choisissez un fichier .exe ou un raccourci .lnk."));
    };

    let dir = actual_wd
        .filter(|d| Path::new(d).is_dir())
        .or_else(|| Path::new(&actual_exe).parent().map(|d| d.display().to_string()))
        .unwrap_or_default();
    Ok(ExecutableLaunch { exe: actual_exe, args: actual_args, dir })
}

/// The file of a game started by Vesper itself.
#[derive(Debug)]
pub struct Started {
    /// The actual executable, once a shortcut is resolved: the one the watchdog tracks
    pub exe: String,
    pub exit: Option<GameExit>,
}

/// Launches a game target. `None` when a store starts the game.
pub fn launch_game_target(target: &LaunchTarget, game_id: &str) -> Result<Option<Started>, String> {
    match target {
        LaunchTarget::ProtocolUri { uri } => {
            if !is_allowed_uri(uri) {
                return Err(crate::lang::technical(format!("Protocole de boutique non pris en charge : {uri}")));
            }
            open_uri(uri)?;
            Ok(None)
        }
        LaunchTarget::Executable {
            path,
            args,
            working_dir,
        } => {
            let launch = resolve_executable(path, args, working_dir.as_deref())?;
            // Allowed once for all by the player: Windows does not ask again
            match crate::admin_games::run(game_id, &launch) {
                Some(Ok(run)) => return Ok(Some(Started { exe: launch.exe, exit: Some(GameExit::Task(run)) })),
                Some(Err(e)) => crate::logs::error(e),
                None => {}
            }
            let exe_path = Path::new(&launch.exe);
            let dir = Some(Path::new(&launch.dir)).filter(|d| d.is_dir());
            let mut cmd = Command::new(exe_path);
            cmd.args(&launch.args);
            if let Some(dir) = dir {
                cmd.current_dir(dir);
            }

            match crate::game_exit::spawn(&mut cmd) {
                Ok(child) => Ok(Some(Started { exe: launch.exe, exit: Some(GameExit::Started(child)) })),
                Err(e) => {
                    // Windows ERROR_ELEVATION_REQUIRED (740): retry via ShellExecuteExW("runas")
                    #[cfg(windows)]
                    if e.raw_os_error() == Some(740) {
                        let exit = shell_execute_elevated(exe_path, &launch.args, dir)?;
                        return Ok(Some(Started { exe: launch.exe, exit }));
                    }
                    Err(tr!("Impossible de lancer le jeu : {e}", e))
                }
            }
        }
    }
}

#[cfg(windows)]
fn shell_execute_elevated(
    exe_path: &Path,
    args: &[String],
    working_dir: Option<&Path>,
) -> Result<Option<GameExit>, String> {
    use std::os::windows::io::{FromRawHandle, OwnedHandle};
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_CANCELLED};
    use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let verb_w: Vec<u16> = "runas\0".encode_utf16().collect();
    let file_w: Vec<u16> = exe_path
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let params_str = manual::format_windows_command_line(args);
    let params_w: Vec<u16> = params_str
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let dir_w: Option<Vec<u16>> = working_dir.map(|d| {
        d.to_string_lossy()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect()
    });

    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: PCWSTR(verb_w.as_ptr()),
        lpFile: PCWSTR(file_w.as_ptr()),
        lpParameters: if params_str.is_empty() { PCWSTR::null() } else { PCWSTR(params_w.as_ptr()) },
        lpDirectory: dir_w.as_ref().map_or(PCWSTR::null(), |v| PCWSTR(v.as_ptr())),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    match unsafe { ShellExecuteExW(&mut info) } {
        Ok(()) if info.hProcess.is_invalid() => Ok(None),
        // Vesper owns this handle from now on
        Ok(()) => Ok(Some(GameExit::Elevated(unsafe { OwnedHandle::from_raw_handle(info.hProcess.0) }))),
        Err(e) if [ERROR_CANCELLED, ERROR_ACCESS_DENIED].iter().any(|known| e.code() == known.to_hresult()) => {
            Err(tr!("Lancement annulé : l’autorisation de Windows n’a pas été donnée."))
        }
        Err(e) => Err(tr!("Impossible de lancer le jeu : {e}", e = e.message())),
    }
}

/// `explorer.exe` only serves `shell:` paths: it parses `=` and `,` as its own switches, so a store
/// link with a query string (Epic, EA) would open the Documents folder instead of the game.
#[cfg(windows)]
pub(crate) fn open_uri(uri: &str) -> Result<(), String> {
    use windows::core::{w, PCWSTR};
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    if uri.to_ascii_lowercase().starts_with("shell:") {
        return Command::new("explorer.exe")
            .arg(uri)
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map(|_| ())
            .map_err(|e| tr!("Impossible de lancer le jeu : {e}", e));
    }

    let uri_w: Vec<u16> = uri.encode_utf16().chain(std::iter::once(0)).collect();
    let code = unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let res = ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(uri_w.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
        if com.is_ok() {
            CoUninitialize();
        }
        res.0 as isize
    };
    match code {
        33.. => Ok(()),
        // SE_ERR_NOASSOC / SE_ERR_ASSOCINCOMPLETE
        27 | 31 => Err(
            tr!("La boutique de ce jeu n’est pas installée sur ce PC."),
        ),
        _ => Err(tr!("Impossible de lancer le jeu (code {code}).", code)),
    }
}

#[cfg(not(windows))]
pub(crate) fn open_uri(_uri: &str) -> Result<(), String> {
    Err("Lancement disponible uniquement sous Windows.".to_string())
}

fn is_allowed_uri(uri: &str) -> bool {
    let lower = uri.to_ascii_lowercase();
    lower.starts_with("steam://")
        || lower.starts_with("com.epicgames.launcher://")
        || lower.starts_with("goggalaxy://")
        || lower.starts_with("ms-xbl-")
        || lower.starts_with("shell:appsfolder\\")
        || lower.starts_with("origin2://game/launch?")
        || lower.starts_with("uplay://launch/")
        || lower.starts_with("itch://caves/")
        || lower.starts_with("amazon-games://play/")
        || lower.starts_with("heroic://launch/")
}

pub fn path_mtime_unix(path: &Path) -> u64 {
    fs::metadata(path)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// `None` when the folder is unknown or gone.
pub fn path_created_unix(path: &Path) -> Option<u64> {
    let created = fs::metadata(path).ok()?.created().ok()?;
    Some(created.duration_since(UNIX_EPOCH).ok()?.as_secs())
}

pub fn image_file_to_data_url(path: &Path) -> Option<String> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_COVER_BYTES {
        return None;
    }
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    let mime = match ext.as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        _ => return None,
    };
    let bytes = fs::read(path).ok()?;
    let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
    Some(format!("data:{mime};base64,{b64}"))
}

#[cfg(windows)]
pub mod win_reg {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, RegQueryValueExW, HKEY, KEY_READ, REG_SZ,
        REG_EXPAND_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_DWORD,
    };

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn has_key(root: HKEY, subkey: &str) -> bool {
        unsafe {
            let sub_w = to_wide(subkey);
            let mut hkey = HKEY::default();
            let found = RegOpenKeyExW(root, PCWSTR(sub_w.as_ptr()), Some(0), KEY_READ, &mut hkey)
                == ERROR_SUCCESS;
            if found {
                let _ = RegCloseKey(hkey);
            }
            found
        }
    }

    pub fn read_dword(root: HKEY, subkey: &str, value_name: &str) -> Option<u32> {
        let (sub_w, val_w) = (to_wide(subkey), to_wide(value_name));
        let mut value = 0u32;
        let mut size = size_of::<u32>() as u32;
        let status = unsafe {
            RegGetValueW(
                root,
                PCWSTR(sub_w.as_ptr()),
                PCWSTR(val_w.as_ptr()),
                RRF_RT_REG_DWORD,
                None,
                Some((&raw mut value).cast()),
                Some(&mut size),
            )
        };
        (status == ERROR_SUCCESS).then_some(value)
    }

    /// Up to 64 bytes.
    pub fn read_binary(root: HKEY, subkey: &str, value_name: &str) -> Option<Vec<u8>> {
        let (sub_w, val_w) = (to_wide(subkey), to_wide(value_name));
        let mut value = vec![0u8; 64];
        let mut size = value.len() as u32;
        let status = unsafe {
            RegGetValueW(
                root,
                PCWSTR(sub_w.as_ptr()),
                PCWSTR(val_w.as_ptr()),
                RRF_RT_REG_BINARY,
                None,
                Some(value.as_mut_ptr().cast()),
                Some(&mut size),
            )
        };
        (status == ERROR_SUCCESS).then(|| {
            value.truncate(size as usize);
            value
        })
    }

    pub fn read_string(root: HKEY, subkey: &str, value_name: &str) -> Option<String> {
        unsafe {
            let sub_w = to_wide(subkey);
            let mut hkey = HKEY::default();
            if RegOpenKeyExW(root, PCWSTR(sub_w.as_ptr()), Some(0), KEY_READ, &mut hkey)
                != ERROR_SUCCESS
            {
                return None;
            }

            let val_w = to_wide(value_name);
            let mut kind = Default::default();
            let mut byte_len: u32 = 0;
            let status = RegQueryValueExW(
                hkey,
                PCWSTR(val_w.as_ptr()),
                None,
                Some(&mut kind),
                None,
                Some(&mut byte_len),
            );
            if status != ERROR_SUCCESS || (kind != REG_SZ && kind != REG_EXPAND_SZ) || byte_len < 2
            {
                let _ = RegCloseKey(hkey);
                return None;
            }

            let mut buf = vec![0u8; byte_len as usize];
            let status2 = RegQueryValueExW(
                hkey,
                PCWSTR(val_w.as_ptr()),
                None,
                Some(&mut kind),
                Some(buf.as_mut_ptr()),
                Some(&mut byte_len),
            );
            let _ = RegCloseKey(hkey);
            if status2 != ERROR_SUCCESS {
                return None;
            }

            let u16_slice: Vec<u16> = buf
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .take_while(|&ch| ch != 0)
                .collect();
            let s = String::from_utf16_lossy(&u16_slice).trim().to_string();
            if s.is_empty() { None } else { Some(s) }
        }
    }

    pub fn list_subkeys(root: HKEY, subkey: &str) -> Vec<String> {
        let mut out = Vec::new();
        unsafe {
            let sub_w = to_wide(subkey);
            let mut hkey = HKEY::default();
            if RegOpenKeyExW(root, PCWSTR(sub_w.as_ptr()), Some(0), KEY_READ, &mut hkey)
                != ERROR_SUCCESS
            {
                return out;
            }

            let mut index: u32 = 0;
            loop {
                let mut name_buf = vec![0u16; 260];
                let mut name_len = name_buf.len() as u32;
                let res = RegEnumKeyExW(
                    hkey,
                    index,
                    Some(windows::core::PWSTR(name_buf.as_mut_ptr())),
                    &mut name_len,
                    None,
                    None,
                    None,
                    None,
                );
                if res != ERROR_SUCCESS {
                    break;
                }
                let name = String::from_utf16_lossy(&name_buf[..name_len as usize]);
                out.push(name);
                index += 1;
            }
            let _ = RegCloseKey(hkey);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_game(id: &str, store_id: &str, store_name: &str, title: &str) -> DetectedGame {
        DetectedGame {
            id: id.to_string(),
            store_id: store_id.to_string(),
            store_name: store_name.to_string(),
            title: title.to_string(),
            install_dir: String::new(),
            launch_target: LaunchTarget::ProtocolUri {
                uri: "steam://rungameid/1".to_string(),
            },
            cover_path: None,
            remote_cover_url: None,
            cover_data_url: None,
            cover_missing: false,
            hero_data_url: None,
            square_data_url: None,
            logo_data_url: None,
            details: None,
            last_played_unix: 0,
            hidden: false,
        }
    }

    #[test]
    fn hiding_and_unhiding_games_updates_flags_and_store_counts() {
        let mut lib = LibraryPayload {
            games: vec![
                sample_game("steam:1", "steam", "Steam", "Game A"),
                sample_game("steam:2", "steam", "Steam", "Game B"),
                sample_game("manual:celeste-1", "manual", "Ajoutés", "Celeste"),
            ],
            stores: vec![
                StoreSummary {
                    id: "steam".to_string(),
                    name: "Steam".to_string(),
                    count: 2,
                },
                StoreSummary {
                    id: "manual".to_string(),
                    name: "Ajoutés".to_string(),
                    count: 1,
                },
            ],
            playnite_installed: false,
            playnite_path: None,
            arrivals: HashMap::new(),
        };

        apply_hidden_ids(&mut lib, &["steam:1".to_string(), "manual:celeste-1".to_string()]);
        assert!(lib.games[0].hidden);
        assert!(!lib.games[1].hidden);
        assert!(lib.games[2].hidden);
        assert_eq!(lib.stores[0].count, 1);
        assert_eq!(lib.stores[1].count, 0);

        apply_hidden_ids(&mut lib, &[]);
        assert!(lib.games.iter().all(|g| !g.hidden));
        assert_eq!(lib.stores[0].count, 2);
        assert_eq!(lib.stores[1].count, 1);
    }

    #[test]
    fn only_launch_uris_of_known_stores_are_allowed() {
        for uri in [
            "steam://rungameid/1",
            "origin2://game/launch?offerIds=16425884",
            "uplay://launch/6100/0",
            "itch://caves/cave-123/launch",
            "amazon-games://play/amzn1.adg.product.123",
            "heroic://launch/legendary/Min",
        ] {
            assert!(is_allowed_uri(uri), "{uri}");
        }
        for uri in [
            "uplay://uninstall/6100",
            "origin2://library/open",
            "itch://uninstall/1",
            "heroic://settings",
            "https://x.test",
            "cmd.exe",
        ] {
            assert!(!is_allowed_uri(uri), "{uri}");
        }
    }

    #[test]
    fn renamed_games_get_their_name_back() {
        let mut library = LibraryPayload {
            games: vec![sample_game("test:renamed", "x", "X", "POKEMON_B")],
            stores: Vec::new(),
            playnite_installed: false,
            playnite_path: None,
            arrivals: HashMap::new(),
        };
        library.games[0].title = "POKEMON_B".to_string();
        let named = |title: &str| HashMap::from([("test:renamed".to_string(), title.to_string())]);
        for title in ["Pokémon Noir", "Pokémon Version Noire"] {
            apply_custom_titles(&mut library, &named(title));
            assert_eq!(library.games[0].title, title);
        }
        apply_custom_titles(&mut library, &HashMap::new());
        assert_eq!(library.games[0].title, "POKEMON_B");
    }

    #[test]
    fn a_rockstar_game_added_to_steam_by_hand_stays_with_rockstar() {
        let game = |id: &str, dir: &str| DetectedGame {
            install_dir: dir.into(),
            ..sample_game(id, id.split(':').next().unwrap(), "", "Jeu")
        };
        let mut found = vec![
            game("steam:shortcut_red-dead-redemption-2", r"D:\Jeux\Red Dead Redemption 2"),
            game("steam:shortcut_autre", r"D:\Jeux\Autre"),
            // Really bought on Steam
            game("steam:271590", r"D:\Steam\GTAV"),
        ];
        let mut detected = vec![
            game("rockstar:rdr2", r"d:\jeux\Red Dead Redemption 2\"),
            game("rockstar:gta5", r"D:\Steam\GTAV"),
        ];
        assert!(drop_steam_shortcuts_to(&detected, &mut found));
        drop_resold_games(&mut detected, &found);
        let ids: Vec<&str> = found.iter().chain(&detected).map(|g| g.id.as_str()).collect();
        assert_eq!(ids, ["steam:shortcut_autre", "steam:271590", "rockstar:rdr2"]);
        assert!(!drop_steam_shortcuts_to(&detected, &mut found));
    }

    #[test]
    fn games_resold_by_another_shop_are_listed_once() {
        let at = |id: &str, dir: &str| DetectedGame {
            install_dir: dir.to_string(),
            ..sample_game(id, "x", "X", id)
        };
        let found = [
            at("epic:valorant", r"A:\Epic Games\VALORANT"),
            at("steam:unknown_dir", ""),
        ];
        let mut detected = vec![
            at(
                "riot:valorant.live",
                r"A:\Epic Games\VALORANT\Riot Games\VALORANT\live",
            ),
            at("ea:1", r"a:\epic games\valorant\"),
            at("ea:2", r"A:\Epic Games\VALORANT 2"),
            at("ea:3", ""),
        ];
        drop_resold_games(&mut detected, &found);
        let ids: Vec<&str> = detected.iter().map(|g| g.id.as_str()).collect();
        assert_eq!(ids, ["ea:2", "ea:3"]);
    }

    #[test]
    fn the_same_minecraft_in_two_launchers_has_two_titles() {
        let found = [
            sample_game("prism:26.3", "prism", "Prism Launcher", "Minecraft 26.3"),
            sample_game("steam:1", "steam", "Steam", "Skyblock"),
        ];
        let mut detected = vec![
            sample_game("lunar:a", "lunar", "Lunar Client", "Minecraft 26.3"),
            sample_game("lunar:b", "lunar", "Lunar Client", "Minecraft 1.8.9"),
        ];
        tell_minecrafts_apart(&mut detected, &found);
        let titles: Vec<&str> = detected.iter().map(|g| g.title.as_str()).collect();
        assert_eq!(titles, ["Minecraft 26.3 (Lunar)", "Minecraft 1.8.9"]);

        // Same game sold by two shops: not concerned
        let mut epic = vec![sample_game("epic:1", "epic", "Epic Games", "Skyblock")];
        tell_minecrafts_apart(&mut epic, &found);
        assert_eq!(epic[0].title, "Skyblock");
    }

    #[test]
    #[ignore = "reads the launchers installed on this PC; read-only"]
    fn real_installed_games() {
        let lib = scan_all_stores(&HashMap::new(), None, &[], &[], &EmulationSettings::default(), &[]);
        for g in &lib.games {
            println!("{} | {} | {} | {:?}", g.id, g.title, g.install_dir, g.launch_target);
        }
    }

    #[test]
    fn emulated_games_are_grouped_by_console_and_refreshed_alone() {
        let dir = std::env::temp_dir().join(format!("vesper_emulated_{}", std::process::id()));
        let roms = dir.join("DS");
        fs::create_dir_all(&roms).unwrap();
        let emulator = dir.join("melonDS.exe");
        fs::write(&emulator, b"x").unwrap();
        fs::write(roms.join("Mario Kart DS.nds"), vec![0u8; 4096]).unwrap();
        let mut persisted = crate::settings::PersistedState::default();
        persisted
            .emulation
            .emulators
            .insert("ds".to_string(), emulator.to_string_lossy().to_string());
        persisted.emulation.folders = vec![roms.to_string_lossy().to_string()];

        let mut lib = LibraryPayload {
            games: vec![sample_game("steam:1", "steam", "Steam", "Game A")],
            stores: Vec::new(),
            playnite_installed: false,
            playnite_path: None,
            arrivals: HashMap::new(),
        };
        // Twice: nothing must be listed two times
        refresh_emulated(&mut lib, &persisted);
        refresh_emulated(&mut lib, &persisted);
        assert_eq!(lib.games.len(), 2);
        assert_eq!(lib.stores.len(), 1);
        assert_eq!((lib.stores[0].id.as_str(), lib.stores[0].count), ("emu-ds", 1));

        persisted.emulation.folders.clear();
        refresh_emulated(&mut lib, &persisted);
        assert_eq!(lib.games.len(), 1);
        assert!(lib.stores.is_empty());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn launch_missing_executable_returns_clear_french_error() {
        let err = launch_game_target(&LaunchTarget::Executable {
            path: r"Z:\does_not_exist\missing_game.exe".to_string(),
            args: Vec::new(),
            working_dir: None,
        }, "manual:1")
        .unwrap_err();
        assert!(err.contains("introuvable"));
    }
}
