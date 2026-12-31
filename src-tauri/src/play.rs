//! Parties jouées : how long each game ran, and the replay buffer that lives as long as the game.
//! Only the presence of the game's processes is looked at.

use crate::{moments, running_game};
use crate::settings::{backup_path, data_dir, write_atomic};
use crate::switcher::{watch_game_pids, WatchTarget};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};

const POLL: Duration = Duration::from_secs(3);
const START_TIMEOUT: Duration = Duration::from_secs(600);
/// Games restart themselves, and launchers close a few seconds before the game appears.
const GONE_AFTER: Duration = Duration::from_secs(15);
/// What a power cut may lose.
const SAVE_EVERY: u64 = 60;
/// Shorter than this, the game was only opened.
const MIN_SECONDS: u64 = 60;
/// Longer than this in one go, a file from elsewhere is not believed.
const MAX_SECONDS: u64 = 7 * 24 * 3600;

/// One time a game was played.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    pub game_id: String,
    pub title: String,
    /// Seconds since 1970
    pub start: u64,
    pub seconds: u64,
    /// Empty: the owner of this PC
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub player: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Journal {
    sessions: Vec<Session>,
    /// The file is there, but another program held it: it is read again before anything is written over it
    #[serde(skip)]
    unread: bool,
}

impl Session {
    fn is_same(&self, other: &Session) -> bool {
        self.game_id == other.game_id && self.start == other.start
    }

    /// Could this have been played, for a session that comes from a file someone gave?
    pub fn is_plausible(&self, now: u64) -> bool {
        self.start > 0
            && (MIN_SECONDS..=MAX_SECONDS).contains(&self.seconds)
            && self.start.checked_add(self.seconds).is_some_and(|end| end <= now)
    }
}

impl Journal {
    fn knows(&self, session: &Session) -> bool {
        self.sessions.iter().rev().any(|s| s.is_same(session))
    }

    /// The session being played is written again as it grows.
    fn record(&mut self, session: &Session) {
        match self.sessions.iter_mut().rev().find(|s| s.is_same(session)) {
            Some(known) => known.seconds = session.seconds,
            None => self.sessions.push(session.clone()),
        }
    }

    /// Adds the sessions it does not know, oldest first.
    fn merge(&mut self, others: Vec<Session>) {
        for session in others {
            if !self.knows(&session) {
                self.sessions.push(session);
            }
        }
        self.sessions.sort_by_key(|s| s.start);
    }

    /// Reads the file that another program held.
    fn catch_up(&mut self, path: &Path) -> std::io::Result<()> {
        if self.unread {
            let file = open(path)?;
            self.merge(file.sessions);
            self.unread = false;
        }
        Ok(())
    }
}

/// Read once, then kept in memory.
static JOURNAL: LazyLock<Mutex<Journal>> = LazyLock::new(|| Mutex::new(load(&journal_path())));
/// Games being followed, so that one started twice is counted once
static FOLLOWED: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Default::default);

/// Games seen running at this moment, on the TV or at the desk
static PLAYING: AtomicUsize = AtomicUsize::new(0);

#[derive(Debug, Clone)]
struct ActivePlay {
    game_id: String,
    title: String,
    target: WatchTarget,
    /// Seconds since 1970, the same as in the journal
    start_unix: u64,
    player: String,
    /// Console of an emulated game
    console: Option<String>,
}

/// The last game started that still runs, for Discord.
pub struct NowPlaying {
    pub title: String,
    pub start_unix: u64,
    pub console: Option<String>,
}

/// Costs nothing: no process is looked at. The game leaves this list a few seconds after it closes.
pub fn now_playing() -> Option<NowPlaying> {
    let active = ACTIVE_GAMES.lock().unwrap_or_else(|e| e.into_inner());
    active.last().map(|g| NowPlaying {
        title: g.title.clone(),
        start_unix: g.start_unix,
        console: g.console.clone(),
    })
}

/// A game on screen, and whose game it is.
#[derive(Debug, Clone)]
pub struct Scene {
    pub game_id: String,
    pub target: WatchTarget,
    /// Empty: the owner of this PC
    pub player: String,
}

pub fn current_scene() -> Option<Scene> {
    latest_running().map(|g| Scene {
        game_id: g.game_id,
        target: g.target,
        player: g.player,
    })
}

static ACTIVE_GAMES: LazyLock<Mutex<Vec<ActivePlay>>> = LazyLock::new(Default::default);

struct Playing {
    game_id: String,
    target: WatchTarget,
}

impl Playing {
    fn begin(game_id: &str, title: &str, target: &WatchTarget, start_unix: u64, player: &str, console: Option<String>) -> Self {
        PLAYING.fetch_add(1, Ordering::SeqCst);
        let mut active = ACTIVE_GAMES.lock().unwrap_or_else(|e| e.into_inner());
        active.retain(|g| g.game_id != game_id);
        active.push(ActivePlay {
            game_id: game_id.to_string(),
            title: title.to_string(),
            target: target.clone(),
            start_unix,
            player: player.to_string(),
            console,
        });
        Self {
            game_id: game_id.to_string(),
            target: target.clone(),
        }
    }
}

impl Drop for Playing {
    fn drop(&mut self) {
        PLAYING.fetch_sub(1, Ordering::SeqCst);
        ACTIVE_GAMES
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|g| g.game_id != self.game_id || g.target != self.target);
    }
}

/// Is a game started from Vesper running?
pub fn is_playing() -> bool {
    PLAYING.load(Ordering::SeqCst) > 0
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Most recently started Vesper-launched game that is still running (on TV or Desktop).
fn latest_running() -> Option<ActivePlay> {
    let snapshot = ACTIVE_GAMES.lock().unwrap_or_else(|e| e.into_inner()).clone();
    snapshot
        .into_iter()
        .rev()
        .find(|g| !watch_game_pids(&g.target).is_empty())
}

/// Title and target of the most recently started game that is still running.
pub fn current_game() -> Option<(String, WatchTarget)> {
    latest_running().map(|g| (g.title, g.target))
}

/// The game being played, for the interface.
#[derive(Debug, Clone, Serialize)]
pub struct ActiveSessionInfo {
    pub game_id: String,
    pub title: String,
    /// Seconds since 1970
    pub start_unix: u64,
    /// Time since the start, sleep of the computer included
    pub elapsed_seconds: u64,
}

/// Session of the most recently started game that is still running.
pub fn active_session() -> Option<ActiveSessionInfo> {
    latest_running().map(|g| ActiveSessionInfo {
        game_id: g.game_id,
        title: g.title,
        start_unix: g.start_unix,
        elapsed_seconds: now_unix().saturating_sub(g.start_unix),
    })
}

/// Sent as `vesper://session-ended` when a game played long enough to count closes.
#[derive(Debug, Clone, Serialize)]
pub struct SessionEndedEvent {
    pub game_id: String,
    pub title: String,
    /// Seconds since 1970
    pub start_unix: u64,
    /// Time really played
    pub seconds: u64,
}

fn journal_path() -> PathBuf {
    data_dir().join("parties.json")
}

/// An error only when the file is there and cannot be read for now. A damaged file is set aside, and one that is
/// damaged or gone gives way to the copy.
fn open(path: &Path) -> std::io::Result<Journal> {
    match fs::read(path) {
        Ok(raw) => {
            if let Ok(journal) = serde_json::from_slice(&raw) {
                return Ok(journal);
            }
            crate::logs::error("Temps de jeu illisible : la copie de secours est utilisée");
            let _ = fs::copy(path, path.with_extension("damaged.json"));
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    Ok(copy_of(path))
}

fn copy_of(path: &Path) -> Journal {
    fs::read(backup_path(path)).ok().and_then(|raw| serde_json::from_slice(&raw).ok()).unwrap_or_default()
}

fn load(path: &Path) -> Journal {
    match open(path) {
        Ok(journal) => {
            if !backup_path(path).exists() {
                let _ = keep_copy(path, &journal);
            }
            journal
        }
        Err(e) => {
            crate::logs::error(format!("Temps de jeu non lu pour l’instant : {e}"));
            Journal { unread: true, ..copy_of(path) }
        }
    }
}

fn write(path: &Path, journal: &Journal) -> std::io::Result<()> {
    write_atomic(path, &serde_json::to_string(journal)?)
}

/// The copy holds every session but the one being played: that one is all a power cut can take.
fn keep_copy(path: &Path, journal: &Journal) -> std::io::Result<()> {
    if journal.sessions.is_empty() {
        return Ok(());
    }
    write(&backup_path(path), journal)
}

fn save_in(path: &Path, journal: &mut Journal, session: &Session) -> std::io::Result<()> {
    let caught_up = journal.catch_up(path);
    if caught_up.is_ok() && !journal.knows(session) {
        keep_copy(path, journal)?;
    }
    journal.record(session);
    caught_up?;
    write(path, journal)
}

fn add_in(path: &Path, journal: &mut Journal, sessions: Vec<Session>) -> std::io::Result<()> {
    journal.catch_up(path)?;
    keep_copy(path, journal)?;
    journal.merge(sessions);
    write(path, journal)
}

fn save(session: &Session) {
    let mut journal = JOURNAL.lock().unwrap_or_else(|e| e.into_inner());
    if let Err(e) = save_in(&journal_path(), &mut journal, session) {
        crate::logs::error(format!("Temps de jeu non enregistré : {e}"));
    }
}

/// Every session followed by Vesper, oldest first.
pub fn sessions() -> Vec<Session> {
    let mut journal = JOURNAL.lock().unwrap_or_else(|e| e.into_inner());
    let _ = journal.catch_up(&journal_path());
    journal.sessions.clone()
}

/// Sessions of another PC, added to those of this one. Adding the same ones again changes nothing.
pub fn add_sessions(sessions: Vec<Session>) -> std::io::Result<()> {
    if sessions.is_empty() {
        return Ok(());
    }
    add_in(&journal_path(), &mut JOURNAL.lock().unwrap_or_else(|e| e.into_inner()), sessions)
}

/// Time played, for the interface.
#[derive(Debug, Clone, Serialize)]
pub struct PlayTime {
    /// Sessions followed by Vesper, oldest first
    pub sessions: Vec<Session>,
    /// Game id -> shop -> seconds it counted itself, also knowing what was played without Vesper
    pub shops: HashMap<String, crate::playtime_sources::StoreTimes>,
    /// Game id -> title, for those of `shops` that are not on this PC
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    pub names: HashMap<String, String>,
    /// Sessions noted by the Playnite extension "Game Activity", for the review of the year
    pub playnite: Vec<Session>,
}

pub fn play_time(games: &[crate::stores::DetectedGame]) -> PlayTime {
    let launchers = crate::playtime_sources::collect_launcher_playtimes(games);
    PlayTime {
        sessions: sessions(),
        shops: launchers.shops,
        names: launchers.names,
        playnite: playnite_sessions(),
    }
}

const PLAYNITE_ACTIVITY: &str =
    r"Playnite\ExtensionsData\afbb1a0d-04a1-4d0c-9afa-c6e42ca855b4\GameActivity";

/// One file for each game. Read only, oldest session first.
fn playnite_sessions() -> Vec<Session> {
    let Some(appdata) = std::env::var_os("APPDATA") else {
        return Vec::new();
    };
    let Ok(files) = fs::read_dir(PathBuf::from(appdata).join(PLAYNITE_ACTIVITY)) else {
        return Vec::new();
    };
    let mut out: Vec<Session> = files
        .flatten()
        .filter(|f| f.path().extension().is_some_and(|e| e == "json"))
        .filter_map(|f| fs::read_to_string(f.path()).ok())
        .flat_map(|raw| activity_sessions(&raw))
        .collect();
    out.sort_by_key(|s| s.start);
    out
}

fn activity_sessions(raw: &str) -> Vec<Session> {
    let Ok(game) = serde_json::from_str::<serde_json::Value>(raw.trim_start_matches('\u{feff}')) else {
        return Vec::new();
    };
    let title = game["Name"].as_str().unwrap_or_default().trim();
    let id = game["Id"].as_str().unwrap_or_default();
    if title.is_empty() {
        return Vec::new();
    }
    game["Items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| {
            let start = crate::achievements::parse_date(item["DateSession"].as_str()?);
            let seconds = item["ElapsedSeconds"].as_u64()?;
            (start > 0 && seconds >= MIN_SECONDS).then(|| Session {
                game_id: format!("playnite:{id}"),
                title: title.to_string(),
                start,
                seconds,
                player: String::new(),
            })
        })
        .collect()
}

/// Counts what happened between two looks. The computer may have slept in between.
fn add_time(seconds: &mut Duration, elapsed: Duration) {
    if elapsed <= POLL * 4 {
        *seconds += elapsed;
    }
}

/// Follows the game just started until it closes. `console`: the one an emulator stands for.
/// `after`: program to run once the game has closed, empty for none.
pub fn follow(app: &AppHandle, game_id: String, title: String, target: WatchTarget, console: Option<String>, after: String) {
    let (WatchTarget::Folder(path)
    | WatchTarget::ExactExe(path)
    | WatchTarget::JavaOf(path)
    | WatchTarget::Process { exe: path, .. }) = &target;
    if path.trim().is_empty() {
        if !after.is_empty() {
            crate::logs::error(format!("Rien ne dit quand {title} se ferme : {after} n’est pas ouvert"));
        }
        return; // nothing tells what the game is
    }
    let key = follow_key(&game_id, &target);
    let is_new = FOLLOWED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(key.clone());
    if !is_new {
        return;
    }
    let app = app.clone();
    thread::spawn(move || {
        play(&app, &game_id, &title, &target, console);
        if let Err(err) = crate::game_launch::run_after(&after) {
            crate::emit_tv_error(&app, &err);
        }
        FOLLOWED
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&key);
    });
}

/// Played in a page or in an app, not on this PC.
pub fn is_streamed(game_id: &str) -> bool {
    [crate::luna::PREFIX, crate::xcloud::PREFIX, crate::gfn::PREFIX].iter().any(|prefix| game_id.starts_with(prefix))
}

/// Each page of a streamed game is its own window: one closed then opened again at once is a new game, not the one that just ended.
fn follow_key(game_id: &str, target: &WatchTarget) -> String {
    match target {
        WatchTarget::Process { pid, .. } if is_streamed(game_id) => format!("{game_id}#{pid}"),
        _ => game_id.to_string(),
    }
}

/// Whoever plays when the game starts.
fn current_player(app: &AppHandle) -> String {
    app.state::<crate::AppState>()
        .persisted
        .lock()
        .map(|p| p.active_player().to_string())
        .ok()
        .filter(|id| id != crate::settings::OWNER)
        .unwrap_or_default()
}

fn play(app: &AppHandle, game_id: &str, title: &str, target: &WatchTarget, console: Option<String>) {
    let asked = Instant::now();
    while watch_game_pids(target).is_empty() {
        if asked.elapsed() >= START_TIMEOUT {
            return;
        }
        thread::sleep(POLL);
    }

    crate::logs::info(format!("Jeu en cours : {title}"));
    let start = now_unix();
    let player = current_player(app);
    let playing = Playing::begin(game_id, title, target, start, &player, console);
    crate::tell_tv_status(app);
    let mut session = Session {
        game_id: game_id.to_string(),
        title: title.to_string(),
        start,
        seconds: 0,
        player,
    };
    let trophies = crate::achievements::Watch::start(app, game_id, title);
    let mut played = Duration::ZERO;
    let mut saved = 0;
    let mut next_moment = moments::FIRST;
    let mut last_look = Instant::now();
    let mut gone_since: Option<Instant> = None;
    loop {
        thread::sleep(POLL);
        if crate::commands::stream::is_replaced(game_id, target) {
            break;
        }
        let pids = watch_game_pids(target);
        let elapsed = last_look.elapsed();
        last_look = Instant::now();
        if pids.is_empty() {
            if gone_since.get_or_insert(last_look).elapsed() >= GONE_AFTER {
                break;
            }
            continue;
        }
        gone_since = None;
        add_time(&mut played, elapsed);
        session.seconds = played.as_secs();
        if session.seconds >= saved + SAVE_EVERY {
            saved = session.seconds;
            save(&session);
        }
        // The last game shown is the one recorded
        if let Some(window) = running_game::main_window(&pids).filter(|w| w.fills_screen) {
            crate::record_game(app, title, running_game::monitor_of(window.handle));
            if played >= next_moment {
                next_moment = played + moments::EVERY;
                let scene = Scene {
                    game_id: game_id.to_string(),
                    target: target.clone(),
                    player: session.player.clone(),
                };
                moments::take_during(app, scene);
            }
        }
    }
    drop(trophies);
    drop(playing);
    crate::tell_tv_status(app);
    crate::stop_recording(title);
    crate::logs::info(format!("Jeu fermé : {title} ({} s)", session.seconds));
    if session.seconds >= MIN_SECONDS {
        save(&session);
    }
    let _ = app.emit("vesper://played", ());
    if session.seconds >= MIN_SECONDS {
        let _ = app.emit(
            "vesper://session-ended",
            SessionEndedEvent {
                game_id: session.game_id.clone(),
                title: session.title.clone(),
                start_unix: session.start,
                seconds: session.seconds,
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_streaming_page_opened_again_at_once_is_a_new_game() {
        let page = |pid| WatchTarget::Process { pid, exe: "msedge.exe".to_string() };
        assert_ne!(follow_key("luna:B0A", &page(1)), follow_key("luna:B0A", &page(2)));
        assert_eq!(follow_key("luna:B0A", &page(1)), follow_key("luna:B0A", &page(1)));
        assert_ne!(follow_key("xcloud:9A", &page(1)), follow_key("xcloud:9A", &page(2)));
        assert_eq!(follow_key("steam:1", &page(1)), follow_key("steam:1", &page(2)), "any other game started twice is counted once");
    }

    fn session(start: u64, seconds: u64) -> Session {
        Session {
            game_id: "steam:1".to_string(),
            title: "Jeu".to_string(),
            start,
            seconds,
            player: String::new(),
        }
    }

    #[test]
    fn a_session_grows_and_the_next_one_is_added() {
        let mut journal = Journal::default();
        journal.record(&session(100, 60));
        journal.record(&session(100, 120));
        journal.record(&session(900, 60));
        assert_eq!(journal.sessions, [session(100, 120), session(900, 60)]);
    }

    #[test]
    fn reads_the_sessions_of_playnite() {
        let raw = "\u{feff}{\"Name\":\"EA SPORTS FC 26\\n\",\"Id\":\"x\",\"Items\":[\
            {\"DateSession\":\"2026-05-28T21:25:17.4703398Z\",\"ElapsedSeconds\":2491},\
            {\"DateSession\":\"2026-05-28T21:07:17Z\",\"ElapsedSeconds\":14},{}]}";
        let found = activity_sessions(raw);
        assert_eq!(found.len(), 1, "une partie de 14 s ne compte pas");
        assert_eq!((found[0].title.as_str(), found[0].seconds), ("EA SPORTS FC 26", 2491));
        assert!(activity_sessions("abîmé").is_empty());
    }

    #[test]
    fn a_sleeping_computer_does_not_play() {
        let mut played = Duration::ZERO;
        add_time(&mut played, Duration::from_secs(3));
        add_time(&mut played, Duration::from_secs(8 * 3600));
        assert_eq!(played, Duration::from_secs(3));
    }

    /// A folder of its own, gone with the test
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("vesper_play_{name}_{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn journal(&self) -> PathBuf {
            self.0.join("parties.json")
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_damaged_file_is_set_aside_and_the_copy_takes_over() {
        let folder = Folder::new("damaged");
        let path = folder.journal();
        let mut journal = load(&path);
        save_in(&path, &mut journal, &session(100, 60)).unwrap();
        save_in(&path, &mut journal, &session(900, 60)).unwrap();
        save_in(&path, &mut journal, &session(900, 120)).unwrap();
        assert_eq!(load(&path).sessions, [session(100, 60), session(900, 120)]);

        // What a power cut leaves: a truncated file, or one full of zeros
        for damaged in [&b"{\"sessions\": ["[..], &[0u8; 64][..], &[0xff, 0xfe, 0x00][..]] {
            fs::write(&path, damaged).unwrap();
            let journal = load(&path);
            assert_eq!(journal.sessions, [session(100, 60)], "only the session being played is lost");
            assert_eq!(fs::read(folder.0.join("parties.damaged.json")).unwrap(), damaged);
        }
        fs::remove_file(&path).unwrap();
        assert_eq!(load(&path).sessions, [session(100, 60)], "gone");
    }

    #[test]
    fn the_file_of_an_earlier_version_gets_its_copy_at_once() {
        let folder = Folder::new("earlier");
        let path = folder.journal();
        write(&path, &Journal { sessions: vec![session(100, 60)], ..Default::default() }).unwrap();
        load(&path);
        fs::write(&path, "{").unwrap();
        assert_eq!(load(&path).sessions, [session(100, 60)]);
    }

    #[test]
    fn without_a_copy_a_damaged_file_starts_again_from_nothing() {
        let folder = Folder::new("nothing");
        fs::write(folder.journal(), "{").unwrap();
        assert!(load(&folder.journal()).sessions.is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn a_file_held_by_another_program_is_never_overwritten() {
        use std::os::windows::fs::OpenOptionsExt;
        let folder = Folder::new("held");
        let path = folder.journal();
        fs::write(&path, serde_json::to_string(&Journal { sessions: vec![session(100, 60)], ..Default::default() }).unwrap()).unwrap();

        let held = fs::OpenOptions::new().read(true).share_mode(0).open(&path).unwrap();
        let mut journal = load(&path);
        assert!(save_in(&path, &mut journal, &session(900, 60)).is_err());
        drop(held);

        save_in(&path, &mut journal, &session(900, 120)).unwrap();
        assert_eq!(load(&path).sessions, [session(100, 60), session(900, 120)]);
    }

    #[test]
    fn sessions_of_another_pc_are_added_once() {
        let folder = Folder::new("added");
        let path = folder.journal();
        let mut journal = load(&path);
        save_in(&path, &mut journal, &session(500, 60)).unwrap();
        for _ in 0..2 {
            add_in(&path, &mut journal, vec![session(900, 60), session(100, 60), session(500, 30)]).unwrap();
            assert_eq!(load(&path).sessions, [session(100, 60), session(500, 60), session(900, 60)]);
        }
    }

    #[test]
    fn sessions_that_make_no_sense_are_left_out() {
        let now = 10_000_000;
        let odd = [session(0, 60), session(100, 5), session(now + 9, 60), session(100, u64::MAX), session(now - 60, 7200)];
        assert!(odd.iter().all(|s| !s.is_plausible(now)));
        assert!(session(now - 3600, 3600).is_plausible(now));
    }
}
