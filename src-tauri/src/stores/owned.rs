//! Games owned but not installed, from every store whose library can be read on this PC, without any
//! key or account to give.
//!
//! - Steam: see `steam_owned`.
//! - Epic: its launcher (`com.epicgames.eglv2`) keeps the library of each account, and a catalogue that tells
//!   games from add-ons. Without it, GOG Galaxy when it is linked to Epic.
//! - GOG: GOG Galaxy.
//! - Rockstar: the games its launcher has already installed here, see `rockstar`.
//! - HoYoPlay: the games its launcher knows here, all free, see `hoyoplay`.

use super::steam_owned::{self, OwnedGame};
use super::{epic, epic_launcher, hoyoplay, rockstar, TempSqliteCopy};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

const NOT_INSTALLABLE: &str = fr!("Ce jeu ne peut pas être installé depuis Vesper.");
const GALAXY_DB: &str = "galaxy-2.0.db";

/// Games of every library, installed or not. Slow: never on the main thread.
pub fn games() -> Vec<OwnedGame> {
    let galaxy = galaxy_dir();
    let from_galaxy = |store| galaxy.as_deref().map(|dir| galaxy_games_cached(dir, store));
    let mut games = steam_owned::games();
    games.extend(
        epic_launcher::locate_data_dir()
            .and_then(|dir| epic_games(&dir))
            .or_else(|| from_galaxy("epic"))
            .unwrap_or_default(),
    );
    games.extend(from_galaxy("gog").unwrap_or_default());
    games.extend(rockstar::owned_games(&games));
    games.extend(hoyoplay::owned_games());
    games
}

/// Address that opens the store on the installation of this game.
pub fn install_uri(game_id: &str) -> Result<String, String> {
    let library = || {
        epic_launcher::locate_data_dir()
            .and_then(|dir| epic_library(&dir))
            .unwrap_or_default()
    };
    install_uri_with(game_id, library)
}

fn install_uri_with(
    game_id: &str,
    epic_library: impl FnOnce() -> Vec<EpicItem>,
) -> Result<String, String> {
    match game_id.split_once(':') {
        Some(("gog", id)) if !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) => {
            Ok(format!("goggalaxy://openGameView/{id}"))
        }
        Some(("epic", app))
            if !app.is_empty()
                && app.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b)) =>
        {
            let item = epic_library().into_iter().find(|item| item.app == app);
            let (namespace, id) = item.map(|i| (i.namespace, i.id)).unwrap_or_default();
            Ok(epic::build_epic_install_uri(&namespace, &id, app))
        }
        Some(("steam", _)) => steam_owned::install_uri(game_id),
        Some(("rockstar", id)) => {
            rockstar::install_uri(id).ok_or_else(|| crate::lang::text(NOT_INSTALLABLE).to_string())
        }
        Some(("hoyoplay", key)) => {
            hoyoplay::install_uri(key).ok_or_else(|| crate::lang::text(NOT_INSTALLABLE).to_string())
        }
        _ => Err(crate::lang::text(NOT_INSTALLABLE).to_string()),
    }
}

fn game(store: &str, id: &str, title: &str, cover: Option<String>) -> OwnedGame {
    let (store_id, store_name) = if store == "epic" {
        ("epic", "Epic Games")
    } else {
        ("gog", "GOG")
    };
    OwnedGame {
        id: format!("{store_id}:{id}"),
        store_id,
        store_name,
        title: title.trim().to_string(),
        cover_data_url: cover,
    }
}

/// Stores file the music sold with a game among the games.
fn is_soundtrack(title: &str) -> bool {
    title.to_lowercase().contains("soundtrack")
}

// ---------------------------------------------------------------------------
// Epic
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct EpicItem {
    namespace: String,
    id: String,
    app: String,
}

fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

/// Folder name and library of the account in use: the launcher keeps one file per account, and only
/// refreshes this one.
fn newest_epic_library(data_dir: &Path) -> Option<(String, Value)> {
    let accounts = data_dir.join("cache").join("prod").join("account");
    fs::read_dir(accounts)
        .ok()?
        .flatten()
        .filter_map(|account| {
            let library = read_json(&account.path().join("library-cache.json"))?;
            Some((account.file_name().to_string_lossy().into_owned(), library))
        })
        .filter(|(_, library)| library["items"].is_array())
        .max_by_key(|(_, library)| library["cachedAt"].as_u64().unwrap_or(0))
}

/// ID of the Epic account this PC uses, without asking for anything: the launcher names a folder after it.
/// The registry also knows it, with the old launcher too.
pub(crate) fn epic_account() -> Option<String> {
    let in_registry = || {
        #[cfg(windows)]
        return super::win_reg::read_string(
            windows::Win32::System::Registry::HKEY_CURRENT_USER,
            "Software\\Epic Games\\Unreal Engine\\Identifiers",
            "AccountId",
        )
        .and_then(|id| as_epic_account(&id));
        #[cfg(not(windows))]
        None
    };
    epic_launcher::locate_data_dir()
        .and_then(|dir| epic_account_in(&dir))
        .or_else(in_registry)
}

fn epic_account_in(data_dir: &Path) -> Option<String> {
    newest_epic_library(data_dir).and_then(|(id, _)| as_epic_account(&id))
}

fn as_epic_account(id: &str) -> Option<String> {
    (id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())).then(|| id.to_ascii_lowercase())
}

fn epic_library(data_dir: &Path) -> Option<Vec<EpicItem>> {
    let (_, newest) = newest_epic_library(data_dir)?;
    let text = |value: &Value| value.as_str().unwrap_or_default().to_string();
    Some(
        newest["items"]
            .as_array()?
            .iter()
            .filter(|item| item["owned"].as_bool() != Some(false))
            .map(|item| EpicItem {
                namespace: text(&item["appId"]["namespaceId"]),
                id: text(&item["appId"]["itemId"]),
                app: text(&item["appId"]["appName"]),
            })
            .filter(|item| !item.id.is_empty() && !item.app.is_empty())
            .collect(),
    )
}

/// `None` when this launcher has no library here.
fn epic_games(data_dir: &Path) -> Option<Vec<OwnedGame>> {
    let library = epic_library(data_dir)?;
    let catalogue = read_json(&epic_launcher::catalog_path(data_dir))?;
    let mut seen = HashSet::new();
    Some(
        library
            .iter()
            .filter_map(|owned| {
                let item = &catalogue["items"][&owned.id]["item"];
                let title = item["title"].as_str().filter(|t| !t.trim().is_empty())?;
                (is_epic_game(item) && !is_soundtrack(title) && seen.insert(&owned.app))
                    .then(|| game("epic", &owned.app, title, epic_cover(item)))
            })
            .collect(),
    )
}

/// Add-ons say which game they belong to, or are filed as such; engines and tools are not games.
fn is_epic_game(item: &Value) -> bool {
    let categories: Vec<&str> = item["categories"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|category| category["path"].as_str())
        .collect();
    categories.contains(&"games") && !is_epic_addon(item)
}

/// Add-ons, and the parts a game is made of: "Fortnite Battle Royale".
pub(crate) fn is_epic_addon(item: &Value) -> bool {
    !item["mainGameItem"].is_null()
        || item["categories"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|category| category["path"].as_str())
            .any(|path| path.starts_with("addons"))
}

/// Tall picture, asked at the size of a poster: the original weighs ten times more.
fn epic_cover(item: &Value) -> Option<String> {
    let images = item["keyImages"].as_array()?;
    let url = ["DieselGameBoxTall", "OfferImageTall"].iter().find_map(|kind| {
        images
            .iter()
            .find(|image| image["type"].as_str() == Some(kind))?["url"]
            .as_str()
    })?;
    if !url.starts_with("https://") {
        return None;
    }
    let url = url.replace(' ', "%20");
    Some(if url.contains('?') { url } else { format!("{url}?w=600&resize=1") })
}

// ---------------------------------------------------------------------------
// GOG Galaxy
// ---------------------------------------------------------------------------

fn galaxy_dir() -> Option<PathBuf> {
    let dir = PathBuf::from(std::env::var_os("ProgramData")?).join(r"GOG.com\Galaxy\storage");
    dir.join(GALAXY_DB).is_file().then_some(dir)
}

type Stamp = [Option<(SystemTime, u64)>; 2];
type GalaxyCache = HashMap<&'static str, (Stamp, Vec<OwnedGame>)>;

/// The whole database is copied to be read: only when Galaxy wrote in it.
fn galaxy_games_cached(dir: &Path, store: &'static str) -> Vec<OwnedGame> {
    static CACHE: Mutex<Option<GalaxyCache>> = Mutex::new(None);
    let stamp: Stamp = [GALAXY_DB.to_string(), format!("{GALAXY_DB}-wal")].map(|name| {
        let meta = fs::metadata(dir.join(name)).ok()?;
        Some((meta.modified().ok()?, meta.len()))
    });
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let cache = cache.get_or_insert_default();
    match cache.get(store) {
        Some((known, games)) if *known == stamp => games.clone(),
        _ => {
            let games = galaxy_games(dir, store);
            cache.insert(store, (stamp, games.clone()));
            games
        }
    }
}

/// Games of one store in the library of Galaxy, without add-ons nor those hidden there.
fn galaxy_games(dir: &Path, store: &str) -> Vec<OwnedGame> {
    let read = || -> Option<Vec<OwnedGame>> {
        let copy = TempSqliteCopy::open(dir, GALAXY_DB)?;
        let db = copy.conn()?;
        let mut pieces = db
            .prepare(
                "SELECT DISTINCT lr.releaseKey, t.type, p.value
                 FROM LibraryReleases lr
                 JOIN GamePieces p ON p.releaseKey = lr.releaseKey
                 JOIN GamePieceTypes t ON t.id = p.gamePieceTypeId
                 LEFT JOIN LicensedReleases l ON l.libraryId = lr.id
                 LEFT JOIN ReleaseProperties r ON r.releaseKey = lr.releaseKey
                 LEFT JOIN UserReleaseProperties u
                   ON u.releaseKey = lr.releaseKey AND u.userId = lr.userId
                 WHERE substr(lr.releaseKey, 1, length(?1)) = ?1
                   AND t.type IN ('title', 'originalTitle', 'originalImages')
                   AND COALESCE(l.isOwned, 1) = 1
                   AND COALESCE(r.isDlc, 0) = 0
                   AND COALESCE(r.isVisibleInLibrary, 1) = 1
                   AND COALESCE(u.isHidden, 0) = 0",
            )
            .ok()?;
        let prefix = format!("{store}_");
        let rows = pieces
            .query_map([&prefix], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })
            .ok()?;

        #[derive(Default)]
        struct Release {
            title: String,
            original_title: String,
            cover: Option<String>,
        }
        let mut releases: HashMap<String, Release> = HashMap::new();
        for (key, kind, value) in rows.flatten() {
            let Ok(value) = serde_json::from_str::<Value>(&value) else {
                continue;
            };
            let release = releases.entry(key[prefix.len()..].to_string()).or_default();
            let title = || value["title"].as_str().unwrap_or_default().trim().to_string();
            match kind.as_str() {
                "title" => release.title = title(),
                "originalTitle" => release.original_title = title(),
                _ => {
                    release.cover = value["verticalCover"]
                        .as_str()
                        .filter(|url| url.starts_with("https://"))
                        .map(str::to_string);
                }
            }
        }
        Some(
            releases
                .into_iter()
                .filter_map(|(id, release)| {
                    let title = if release.title.is_empty() {
                        release.original_title
                    } else {
                        release.title
                    };
                    // Galaxy does not know the add-ons and tests of Epic as such, but has no picture of them
                    let unknown = store == "epic" && release.cover.is_none();
                    (!title.is_empty() && !unknown && !is_soundtrack(&title))
                        .then(|| game(store, &id, &title, release.cover))
                })
                .collect(),
        )
    };
    read().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("vesper-owned-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn write(&self, path: &str, value: &Value) {
            let path = self.0.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, value.to_string()).unwrap();
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn entry(id: &str, owned: bool) -> Value {
        json!({"appId": {"namespaceId": format!("ns{id}"), "itemId": id, "appName": format!("App{id}")}, "owned": owned})
    }

    fn item(title: &str, categories: &[&str], main: Value) -> Value {
        let categories: Vec<Value> = categories.iter().map(|path| json!({"path": path})).collect();
        json!({"item": {"title": title, "categories": categories, "mainGameItem": main, "keyImages": [
            {"type": "DieselGameBox", "url": "https://cdn1.epicgames.com/wide.jpg"},
            {"type": "DieselGameBoxTall", "url": "https://cdn1.epicgames.com/tall one.jpg"},
        ]}})
    }

    fn titles(games: &[OwnedGame]) -> Vec<&str> {
        let mut titles: Vec<&str> = games.iter().map(|g| g.title.as_str()).collect();
        titles.sort_unstable();
        titles
    }

    #[test]
    fn epic_shows_the_games_of_the_account_in_use() {
        let dir = Folder::new("epic");
        let ids = ["1", "2", "3", "4", "5"];
        let mut mine: Vec<Value> = ids.iter().map(|id| entry(id, true)).collect();
        mine.extend([entry("1", true), entry("6", false), entry("7", true)]);
        dir.write("cache/prod/account/me/library-cache.json", &json!({"cachedAt": 20, "items": mine}));
        dir.write(
            "cache/prod/account/before/library-cache.json",
            &json!({"cachedAt": 10, "items": [entry("8", true)]}),
        );
        let games = ["games", "applications"];
        dir.write(
            "cache/prod/catalog-cache.json",
            &json!({"items": {
                "1": item("Control", &games, Value::Null),
                "2": item("Control: The Foundation", &["addons"], Value::Null),
                "3": item("Artbook", &games, json!({"id": "1"})),
                "4": item("Unreal Engine", &["engines"], Value::Null),
                "5": item("Q.U.B.E. 2 Soundtrack", &games, Value::Null),
                "6": item("Refunded", &games, Value::Null),
                "8": item("Someone else's", &games, Value::Null),
            }}),
        );
        let games = epic_games(&dir.0).unwrap();
        assert_eq!(titles(&games), ["Control"]);
        assert_eq!((games[0].id.as_str(), games[0].store_name), ("epic:App1", "Epic Games"));
        assert_eq!(
            games[0].cover_data_url.as_deref(),
            Some("https://cdn1.epicgames.com/tall%20one.jpg?w=600&resize=1")
        );
    }

    #[test]
    fn epic_tells_which_account_is_in_use() {
        let (mine, other) = ("0123456789abcdef0123456789ABCDEF", "f".repeat(32));
        let library = |at: u64| json!({"cachedAt": at, "items": []});
        let dir = Folder::new("epic-account");
        assert_eq!(epic_account_in(&dir.0), None);
        dir.write("cache/prod/account/not-an-id/library-cache.json", &library(5));
        assert_eq!(epic_account_in(&dir.0), None, "a folder that is not an account ID");
        dir.write(&format!("cache/prod/account/{other}/library-cache.json"), &library(10));
        dir.write(&format!("cache/prod/account/{mine}/library-cache.json"), &library(20));
        assert_eq!(epic_account_in(&dir.0).as_deref(), Some(mine.to_ascii_lowercase().as_str()));
    }

    #[test]
    #[ignore = "needs the Epic launcher, signed in"]
    fn finds_the_epic_account_of_this_pc() {
        assert!(epic_account().is_some());
    }

    #[test]
    fn epic_without_a_library_leaves_the_place_to_galaxy() {
        let dir = Folder::new("epic-none");
        assert!(epic_games(&dir.0).is_none());
        dir.write("cache/prod/account/me/library-cache.json", &json!("unreadable"));
        assert!(epic_games(&dir.0).is_none());
    }

    #[test]
    fn galaxy_shows_each_store_without_addons_or_hidden_games() {
        let dir = Folder::new("galaxy");
        let db = rusqlite::Connection::open(dir.0.join(GALAXY_DB)).unwrap();
        db.execute_batch(
            r#"CREATE TABLE LibraryReleases (id INTEGER, userId INTEGER, releaseKey TEXT);
             CREATE TABLE LicensedReleases (libraryId INTEGER, isOwned BOOLEAN);
             CREATE TABLE ReleaseProperties (releaseKey TEXT, isDlc INTEGER, isVisibleInLibrary INTEGER);
             CREATE TABLE UserReleaseProperties (userId INTEGER, releaseKey TEXT, isHidden BOOLEAN);
             CREATE TABLE GamePieceTypes (id INTEGER, type TEXT);
             CREATE TABLE GamePieces (releaseKey TEXT, gamePieceTypeId INTEGER, value TEXT);
             INSERT INTO GamePieceTypes VALUES (1, 'title'), (2, 'originalTitle'), (3, 'originalImages');
             INSERT INTO LibraryReleases VALUES (1, 9, 'gog_10'), (2, 9, 'gog_11'), (3, 9, 'gog_12'),
               (4, 9, 'gog_13'), (5, 9, 'gog_14'), (6, 9, 'epic_Sugar'), (7, 9, 'epic_Staging'), (8, 9, 'gogo_1');
             INSERT INTO LicensedReleases VALUES (1, 1), (5, 0);
             INSERT INTO ReleaseProperties VALUES ('gog_11', 1, 1), ('gog_12', 0, 0);
             INSERT INTO UserReleaseProperties VALUES (9, 'gog_13', 1);
             INSERT INTO GamePieces SELECT releaseKey, 1, '{"title":"T ' || releaseKey || ' "}' FROM LibraryReleases;
             INSERT INTO GamePieces VALUES ('gog_10', 2, '{"title":"Original"}'),
               ('gog_10', 3, '{"verticalCover":"https://images.gog.com/a.webp"}'),
               ('epic_Sugar', 3, '{"verticalCover":"https://images.gog.com/b.webp"}'),
               ('epic_Staging', 3, '{"verticalCover":null}');"#,
        )
        .unwrap();
        drop(db);
        let gog = galaxy_games(&dir.0, "gog");
        assert_eq!(titles(&gog), ["T gog_10"]);
        assert_eq!((gog[0].id.as_str(), gog[0].store_name), ("gog:10", "GOG"));
        assert_eq!(gog[0].cover_data_url.as_deref(), Some("https://images.gog.com/a.webp"));
        assert_eq!(titles(&galaxy_games(&dir.0, "epic")), ["T epic_Sugar"]);
    }

    #[test]
    fn each_store_opens_its_own_installation() {
        let library = || {
            vec![EpicItem { namespace: "ns".into(), id: "it".into(), app: "Sugar".into() }]
        };
        let uri = |id| install_uri_with(id, library);
        assert_eq!(uri("steam:620").unwrap(), "steam://install/620");
        assert_eq!(uri("gog:1423049311").unwrap(), "goggalaxy://openGameView/1423049311");
        assert_eq!(
            uri("epic:Sugar").unwrap(),
            "com.epicgames.launcher://apps/ns%3Ait%3ASugar?action=install"
        );
        assert_eq!(uri("rockstar:rdr2").unwrap(), "rockstar://");
        assert!(uri("hoyoplay:genshin_impact").unwrap().starts_with("hyp-"));
        // Known from Galaxy only
        assert_eq!(
            uri("epic:Potoo").unwrap(),
            "com.epicgames.launcher://apps/Potoo?action=install"
        );
        for bad in ["gog:", "gog:1/../2", "epic:", "epic:a?action=uninstall", "epic:a b", "rockstar:", "rockstar:x", "hoyoplay:", "hoyoplay:x", "xbox:1", "620"] {
            assert!(uri(bad).is_err(), "{bad}");
        }
    }

    #[test]
    #[ignore = "reads the real Epic and GOG libraries of this PC; read-only"]
    fn real_pc_owned_games() {
        let epic = epic_launcher::locate_data_dir().and_then(|dir| epic_games(&dir));
        println!("Epic launcher: {:?}", epic.as_ref().map(Vec::len));
        let dir = galaxy_dir().unwrap();
        for store in ["gog", "epic"] {
            let games = galaxy_games(&dir, store);
            let covers = games.iter().filter(|g| g.cover_data_url.is_some()).count();
            println!("Galaxy {store}: {} games, {covers} covers", games.len());
        }
        assert!(epic.is_some_and(|games| !games.is_empty()));
    }
}
