//! Parties jouées : how long each game ran, and the replay buffer that lives as long as the game.
//! Only the presence of the game's processes is looked at.

use crate::running_game;
use crate::settings::{data_dir, write_atomic};
use crate::switcher::{find_game_pids, WatchTarget};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter};

const POLL: Duration = Duration::from_secs(3);
const START_TIMEOUT: Duration = Duration::from_secs(600);
/// Games restart themselves, and launchers close a few seconds before the game appears.
const GONE_AFTER: Duration = Duration::from_secs(15);
/// What a power cut may lose.
const SAVE_EVERY: u64 = 60;
/// Shorter than this, the game was only opened.
const MIN_SECONDS: u64 = 60;

/// One time a game was played.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    pub game_id: String,
    pub title: String,
    /// Seconds since 1970
    pub start: u64,
    pub seconds: u64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Journal {
    sessions: Vec<Session>,
}

impl Journal {
    /// The session being played is written again as it grows.
    fn record(&mut self, session: &Session) {
        let same = |s: &&mut Session| s.game_id == session.game_id && s.start == session.start;
        match self.sessions.iter_mut().rev().find(same) {
            Some(known) => known.seconds = session.seconds,
            None => self.sessions.push(session.clone()),
        }
    }
}

/// Read once, then kept in memory.
static JOURNAL: LazyLock<Mutex<Journal>> = LazyLock::new(|| Mutex::new(load(&journal_path())));
/// Games being followed, so that one started twice is counted once
static FOLLOWED: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Default::default);

/// Games seen running at this moment, on the TV or at the desk
static PLAYING: AtomicUsize = AtomicUsize::new(0);

struct Playing;

impl Playing {
    fn begin() -> Self {
        PLAYING.fetch_add(1, Ordering::SeqCst);
        Self
    }
}

impl Drop for Playing {
    fn drop(&mut self) {
        PLAYING.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Is a game started from Vesper running?
pub fn is_playing() -> bool {
    PLAYING.load(Ordering::SeqCst) > 0
}

fn journal_path() -> PathBuf {
    data_dir().join("parties.json")
}

/// A damaged file is set aside, never overwritten.
fn load(path: &Path) -> Journal {
    let Ok(raw) = fs::read_to_string(path) else {
        return Journal::default();
    };
    serde_json::from_str(&raw).unwrap_or_else(|_| {
        let _ = fs::copy(path, path.with_extension("damaged.json"));
        Journal::default()
    })
}

fn save(session: &Session) {
    let mut journal = JOURNAL.lock().unwrap_or_else(|e| e.into_inner());
    journal.record(session);
    if let Ok(json) = serde_json::to_string(&*journal) {
        let _ = write_atomic(&journal_path(), &json);
    }
}

/// Time played, for the interface.
#[derive(Debug, Clone, Serialize)]
pub struct PlayTime {
    /// Sessions followed by Vesper, oldest first
    pub sessions: Vec<Session>,
    /// Game id -> seconds counted by the shop itself, which also knows what was played without Vesper
    pub shops: HashMap<String, u64>,
}

pub fn play_time() -> PlayTime {
    PlayTime {
        sessions: JOURNAL
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .sessions
            .clone(),
        shops: crate::stores::steam::play_time(),
    }
}

/// Counts what happened between two looks. The computer may have slept in between.
fn add_time(seconds: &mut Duration, elapsed: Duration) {
    if elapsed <= POLL * 4 {
        *seconds += elapsed;
    }
}

/// Follows the game just started until it closes.
pub fn follow(app: &AppHandle, game_id: String, title: String, target: WatchTarget) {
    let (WatchTarget::Folder(path) | WatchTarget::ExactExe(path)) = &target;
    if path.trim().is_empty() {
        return; // nothing tells what the game is
    }
    let is_new = FOLLOWED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(game_id.clone());
    if !is_new {
        return;
    }
    let app = app.clone();
    thread::spawn(move || {
        play(&app, &game_id, &title, &target);
        FOLLOWED
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&game_id);
    });
}

fn play(app: &AppHandle, game_id: &str, title: &str, target: &WatchTarget) {
    let asked = Instant::now();
    while find_game_pids(target).is_empty() {
        if asked.elapsed() >= START_TIMEOUT {
            return;
        }
        thread::sleep(POLL);
    }

    crate::logs::info(format!("Jeu en cours : {title}"));
    let _playing = Playing::begin();
    let mut session = Session {
        game_id: game_id.to_string(),
        title: title.to_string(),
        start: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs()),
        seconds: 0,
    };
    let mut played = Duration::ZERO;
    let mut saved = 0;
    let mut last_look = Instant::now();
    let mut gone_since: Option<Instant> = None;
    loop {
        thread::sleep(POLL);
        let pids = find_game_pids(target);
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
        }
    }
    crate::stop_recording(title);
    crate::logs::info(format!("Jeu fermé : {title} ({} s)", session.seconds));
    if session.seconds >= MIN_SECONDS {
        save(&session);
    }
    let _ = app.emit("vesper://played", ());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(start: u64, seconds: u64) -> Session {
        Session {
            game_id: "steam:1".to_string(),
            title: "Jeu".to_string(),
            start,
            seconds,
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
    fn a_sleeping_computer_does_not_play() {
        let mut played = Duration::ZERO;
        add_time(&mut played, Duration::from_secs(3));
        add_time(&mut played, Duration::from_secs(8 * 3600));
        assert_eq!(played, Duration::from_secs(3));
    }

    #[test]
    fn a_damaged_file_is_set_aside() {
        let dir = std::env::temp_dir().join(format!("vesper_play_test_{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("parties.json");
        fs::write(&path, "{\"sessions\": [").unwrap();
        assert!(load(&path).sessions.is_empty());
        assert!(dir.join("parties.damaged.json").exists());
        fs::remove_dir_all(dir).unwrap();
    }
}
