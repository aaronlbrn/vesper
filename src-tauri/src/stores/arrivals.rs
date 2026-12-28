//! Games installed since Vesper knows this PC: they come first in "Continue" until they are started.
//! A disk plugged in again, or a shop read for the first time, brings back games that are not new.

use super::{is_console_game, path_created_unix, recompute_store_summaries, xbox, DetectedGame, LibraryPayload};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// An older folder was already there: its shop, or its disk, has only just been found.
const RECENT: u64 = 7 * 24 * 3600;
/// A folder written to more recently than this is still being filled.
const QUIET: Duration = Duration::from_secs(20);
/// Enough to see a download at work, without reading a whole game.
const MAX_ENTRIES: usize = 3000;
const MAX_DEPTH: usize = 4;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Known {
    /// When Vesper first saw it, or saw it installed again
    at: u64,
    /// Not started since
    new: bool,
    /// Still on this PC at the last search
    here: bool,
}

type Book = HashMap<String, Known>;

/// `None` until the file is read.
static BOOK: Mutex<Option<Book>> = Mutex::new(None);

fn file() -> PathBuf {
    crate::settings::data_dir().join("arrivees.json")
}

/// `None` the very first time: every game found is then already known.
fn read(path: &Path) -> Option<Book> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

fn write(path: &Path, book: &Book) {
    let written = serde_json::to_string(book)
        .map_err(std::io::Error::from)
        .and_then(|json| crate::settings::write_atomic(path, &json));
    if let Err(err) = written {
        crate::logs::error(format!("Jeux installés non notés : {err}"));
    }
}

fn arrivals_of(book: &Book) -> HashMap<String, u64> {
    book.iter()
        .filter(|(_, known)| known.new && known.here)
        .map(|(id, known)| (id.clone(), known.at))
        .collect()
}

/// Added by hand, console games and Minecraft profiles are not installed by a shop.
fn is_installed(game: &DetectedGame) -> bool {
    !matches!(game.store_id.as_str(), "manual" | "prism" | "lunar") && !is_console_game(&game.store_id)
}

struct Facts<'a> {
    now: u64,
    created: &'a dyn Fn(&DetectedGame) -> Option<u64>,
    finished: &'a dyn Fn(&DetectedGame) -> bool,
}

/// Writes the games found in the book. Returns those still being installed.
fn sort_out(book: &mut Book, first_time: bool, games: &[DetectedGame], facts: &Facts) -> HashSet<String> {
    let mut unfinished = HashSet::new();
    let mut found = HashSet::new();
    for game in games.iter().filter(|g| is_installed(g)) {
        let known = book.get(&game.id);
        if known.is_some_and(|k| k.here) {
            found.insert(game.id.clone());
            continue;
        }
        let created = (facts.created)(game);
        let new = !first_time
            && created.is_some_and(|at| at + RECENT > facts.now && known.is_none_or(|k| at > k.at));
        if new && !(facts.finished)(game) {
            unfinished.insert(game.id.clone());
            continue;
        }
        found.insert(game.id.clone());
        match book.get_mut(&game.id) {
            Some(known) if !new => known.here = true,
            _ => {
                book.insert(game.id.clone(), Known { at: facts.now, new, here: true });
            }
        }
    }
    for (id, known) in book.iter_mut() {
        known.here = found.contains(id);
    }
    unfinished
}

/// Written to just now, by a download or an installer.
fn is_being_written(dir: &Path) -> bool {
    let mut left = MAX_ENTRIES;
    let mut folders = vec![(dir.to_path_buf(), 0)];
    while let Some((folder, depth)) = folders.pop() {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            if left == 0 {
                return false;
            }
            left -= 1;
            let Ok(meta) = entry.metadata() else { continue };
            if meta.modified().is_ok_and(|at| at.elapsed().is_ok_and(|since| since < QUIET)) {
                return true;
            }
            if meta.is_dir() && depth < MAX_DEPTH {
                folders.push((entry.path(), depth + 1));
            }
        }
    }
    false
}

fn is_finished(game: &DetectedGame) -> bool {
    if crate::updates::current().iter().any(|u| u.new_install && u.game_id == game.id) {
        return false;
    }
    match game.store_id.as_str() {
        // These say it themselves: a game being installed is not among those found
        "steam" | "epic" | "amazon" => true,
        "xbox" if !xbox::is_registered(&game.id) => false,
        _ => !is_being_written(Path::new(&game.install_dir)),
    }
}

/// Says which games are new, and takes out those still being installed.
pub fn note(library: &mut LibraryPayload) {
    let mut kept = BOOK.lock().unwrap_or_else(|e| e.into_inner());
    let known = kept.take().or_else(|| read(&file()));
    let first_time = known.is_none();
    let before = known.unwrap_or_default();
    let mut book = before.clone();
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let facts = Facts { now, created: &|g| path_created_unix(Path::new(&g.install_dir)), finished: &is_finished };
    let unfinished = sort_out(&mut book, first_time, &library.games, &facts);
    if first_time || book != before {
        write(&file(), &book);
    }
    if !unfinished.is_empty() {
        library.games.retain(|g| !unfinished.contains(&g.id));
        recompute_store_summaries(library);
    }
    library.arrivals = arrivals_of(&book);
    *kept = Some(book);
}

/// Before any search, for the games of last time.
pub fn current() -> HashMap<String, u64> {
    let mut kept = BOOK.lock().unwrap_or_else(|e| e.into_inner());
    if kept.is_none() {
        *kept = read(&file());
    }
    kept.as_ref().map(arrivals_of).unwrap_or_default()
}

/// Started once: it is no longer new.
pub fn launched(id: &str) {
    let mut kept = BOOK.lock().unwrap_or_else(|e| e.into_inner());
    let Some(book) = kept.as_mut() else { return };
    if let Some(known) = book.get_mut(id).filter(|k| k.new) {
        known.new = false;
        write(&file(), book);
    }
}

#[cfg(test)]
mod tests {
    use super::super::launcher_common::{installed_game, temp_game_dir};
    use super::super::LaunchTarget;
    use super::*;

    const NOW: u64 = 1_800_000_000;
    const HOUR: u64 = 3600;

    fn game(id: &str) -> DetectedGame {
        let (store, key) = id.split_once(':').unwrap();
        let target = LaunchTarget::ProtocolUri { uri: "x://".into() };
        installed_game(store, store, key, key.into(), String::new(), target)
    }

    fn look(book: &mut Book, ids: &[&str], now: u64, created: Option<u64>, finished: bool) -> HashSet<String> {
        let games: Vec<_> = ids.iter().map(|id| game(id)).collect();
        sort_out(book, false, &games, &Facts { now, created: &|_| created, finished: &|_| finished })
    }

    #[test]
    fn the_first_time_every_game_is_already_known() {
        let mut book = Book::new();
        let facts = Facts { now: NOW, created: &|_| Some(NOW - HOUR), finished: &|_| false };
        assert!(sort_out(&mut book, true, &[game("steam:1")], &facts).is_empty());
        assert!(arrivals_of(&book).is_empty());
        assert!(book["steam:1"].here);
    }

    #[test]
    fn a_game_installed_since_is_new_and_keeps_its_date() {
        let mut book = Book::new();
        look(&mut book, &["steam:1"], NOW, Some(NOW - HOUR), true);
        look(&mut book, &["steam:1"], NOW + HOUR, Some(NOW - HOUR), true);
        assert_eq!(arrivals_of(&book), HashMap::from([("steam:1".to_string(), NOW)]));
    }

    #[test]
    fn a_shop_or_a_disk_just_found_brings_nothing_new() {
        let mut book = Book::new();
        look(&mut book, &["gog:1"], NOW, Some(NOW - RECENT - HOUR), true);
        look(&mut book, &["ea:2"], NOW, None, true);
        assert!(arrivals_of(&book).is_empty());
    }

    #[test]
    fn a_disk_unplugged_then_back_is_not_an_installation() {
        let mut book = Book::new();
        look(&mut book, &["steam:1"], NOW, Some(NOW - RECENT * 2), true);
        look(&mut book, &[], NOW + HOUR, None, true);
        assert!(!book["steam:1"].here);
        look(&mut book, &["steam:1"], NOW + 2 * HOUR, Some(NOW - RECENT * 2), true);
        assert!(arrivals_of(&book).is_empty());
        assert!(book["steam:1"].here);
    }

    #[test]
    fn a_game_installed_again_is_new_again() {
        let mut book = Book::new();
        look(&mut book, &["steam:1"], NOW, Some(NOW - RECENT * 2), true);
        look(&mut book, &[], NOW + HOUR, None, true);
        look(&mut book, &["steam:1"], NOW + 3 * HOUR, Some(NOW + 2 * HOUR), true);
        assert_eq!(arrivals_of(&book)["steam:1"], NOW + 3 * HOUR);
    }

    #[test]
    fn a_new_game_taken_off_the_pc_is_no_longer_announced() {
        let mut book = Book::new();
        look(&mut book, &["steam:1"], NOW, Some(NOW), true);
        look(&mut book, &[], NOW + HOUR, None, true);
        assert!(arrivals_of(&book).is_empty());
    }

    #[test]
    fn a_game_still_being_installed_waits() {
        let mut book = Book::new();
        assert!(look(&mut book, &["xbox:1"], NOW, Some(NOW), false).contains("xbox:1"));
        assert!(book.is_empty());
        assert!(look(&mut book, &["xbox:1"], NOW + 60, Some(NOW), true).is_empty());
        assert_eq!(arrivals_of(&book)["xbox:1"], NOW + 60);
        // An update of a known game never hides it
        assert!(look(&mut book, &["xbox:1"], NOW + HOUR, Some(NOW), false).is_empty());
    }

    #[test]
    fn games_no_shop_installed_are_left_alone() {
        let mut book = Book::new();
        assert!(look(&mut book, &["manual:1", "emu-snes:2", "lunar:3", "prism:4"], NOW, Some(NOW), false).is_empty());
        assert!(book.is_empty());
    }

    #[test]
    fn a_folder_being_filled_is_seen_then_left_alone() {
        let dir = temp_game_dir("arrivals");
        std::fs::create_dir_all(dir.join("data")).unwrap();
        std::fs::write(dir.join("data").join("a.pak"), b"x").unwrap();
        assert!(is_being_written(&dir));
        assert!(!is_being_written(&dir.join("absent")));
        let book = Book::from([("steam:1".to_string(), Known { at: 1, new: true, here: true })]);
        write(&dir.join("b.json"), &book);
        assert_eq!(read(&dir.join("b.json")), Some(book));
        assert_eq!(read(&dir.join("absent.json")), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Reads the games of this PC, writes nothing: `cargo test -- --ignored --nocapture the_games_of_this_pc`
    #[test]
    #[ignore]
    fn the_games_of_this_pc() {
        let look = || super::super::scan_all_stores(&HashMap::new(), None, &[], &[], &Default::default(), &[]).games;
        look();
        let started = std::time::Instant::now();
        let games = look();
        println!("{} games in {} ms", games.len(), started.elapsed().as_millis());
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
        let mut book = Book::new();
        let started = std::time::Instant::now();
        let facts = Facts { now, created: &|g| path_created_unix(Path::new(&g.install_dir)), finished: &is_finished };
        let unfinished = sort_out(&mut book, false, &games, &facts);
        println!("sorted in {} ms", started.elapsed().as_millis());
        for game in games.iter().filter(|g| is_installed(g)) {
            let days = path_created_unix(Path::new(&game.install_dir)).map(|at| now.saturating_sub(at) / 86400);
            let registered = game.store_id != "xbox" || xbox::is_registered(&game.id);
            println!("{:40} {days:?} days, registered {registered}, new {}, unfinished {}", game.id,
                book.get(&game.id).is_some_and(|k| k.new), unfinished.contains(&game.id));
        }
    }
}
