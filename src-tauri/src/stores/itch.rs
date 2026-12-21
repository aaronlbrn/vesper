//! itch.io desktop app connector (`%APPDATA%\itch\db\butler.db`).
//!
//! Copies `butler.db` (plus optional `-wal`/`-shm` sidecars) to a temporary directory
//! cleaned up on Drop so we never lock or touch the live itch.io database.

use super::launcher_common::{clean_title, installed_game, native_dir, title_from_dir};
use super::{DetectedGame, LaunchTarget, StoreConnector, TempSqliteCopy};
use rusqlite::Connection;
use std::collections::{HashMap, HashSet};
use std::env;
use std::path::{Path, PathBuf};

pub struct ItchConnector;

impl StoreConnector for ItchConnector {
    fn id(&self) -> &'static str {
        "itch"
    }

    fn name(&self) -> &'static str {
        "itch.io"
    }

    fn scan(&self) -> Vec<DetectedGame> {
        let Some(appdata) = env::var_os("APPDATA") else {
            return Vec::new();
        };
        let itch_root = PathBuf::from(appdata).join("itch");
        let db_dir = itch_root.join("db");
        let default_apps_dir = itch_root.join("apps");
        scan_butler_db(&db_dir, Some(&default_apps_dir))
    }
}

struct CaveRow {
    cave_id: String,
    install_folder_name: String,
    install_location_id: Option<String>,
    title: Option<String>,
    cover_url: Option<String>,
}

fn table_columns(db: &Connection, table: &str) -> HashSet<String> {
    let mut cols = HashSet::new();
    let sql = format!("PRAGMA table_info({table})");
    let Ok(mut stmt) = db.prepare(&sql) else {
        return cols;
    };
    let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(1)) else {
        return cols;
    };
    for name in rows.flatten() {
        cols.insert(name.to_ascii_lowercase());
    }
    cols
}

fn load_install_locations(db: &Connection) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let cols = table_columns(db, "install_locations");
    if !cols.contains("id") || !cols.contains("path") {
        return map;
    }
    let Ok(mut stmt) = db.prepare("SELECT CAST(id AS TEXT), path FROM install_locations") else {
        return map;
    };
    let Ok(rows) = stmt.query_map([], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?))
    }) else {
        return map;
    };
    for (id, path) in rows.flatten() {
        if let Some(p) = path.map(|s| native_dir(&s)).filter(|s| !s.is_empty()) {
            map.insert(id, p);
        }
    }
    map
}

fn query_caves(db: &Connection) -> Vec<CaveRow> {
    let cave_cols = table_columns(db, "caves");
    if !cave_cols.contains("id") || !cave_cols.contains("install_folder_name") {
        return Vec::new();
    }

    let game_cols = table_columns(db, "games");
    let has_games_join = cave_cols.contains("game_id") && game_cols.contains("id");
    let has_loc_id = cave_cols.contains("install_location_id");
    let has_title = has_games_join && game_cols.contains("title");
    let has_cover = has_games_join && game_cols.contains("cover_url");

    let loc_expr = if has_loc_id {
        "CAST(c.install_location_id AS TEXT)"
    } else {
        "NULL"
    };
    let title_expr = if has_title { "g.title" } else { "NULL" };
    let cover_expr = if has_cover { "g.cover_url" } else { "NULL" };
    let join_clause = if has_games_join {
        "LEFT JOIN games g ON c.game_id = g.id"
    } else {
        ""
    };

    let sql = format!(
        "SELECT CAST(c.id AS TEXT), c.install_folder_name, {loc_expr}, {title_expr}, {cover_expr}
         FROM caves c
         {join_clause}"
    );

    let Ok(mut stmt) = db.prepare(&sql) else {
        return Vec::new();
    };
    let Ok(rows) = stmt.query_map([], |r| {
        Ok(CaveRow {
            cave_id: r.get::<_, String>(0)?,
            install_folder_name: r.get::<_, Option<String>>(1)?.unwrap_or_default(),
            install_location_id: r.get::<_, Option<String>>(2)?,
            title: r.get::<_, Option<String>>(3)?,
            cover_url: r.get::<_, Option<String>>(4)?,
        })
    }) else {
        return Vec::new();
    };

    rows.flatten().collect()
}

pub(crate) fn scan_butler_db(db_dir: &Path, default_apps_dir: Option<&Path>) -> Vec<DetectedGame> {
    let Some(copy) = TempSqliteCopy::open(db_dir, "butler.db") else {
        return Vec::new();
    };
    let Some(db) = copy.conn() else {
        return Vec::new();
    };

    let locations = load_install_locations(db);
    let caves = query_caves(db);

    let mut seen = HashSet::new();
    let mut games = Vec::new();

    for cave in caves {
        let cave_id = cave.cave_id.trim();
        let folder = cave.install_folder_name.trim();
        if cave_id.is_empty() || folder.is_empty() || !seen.insert(cave_id.to_string()) {
            continue;
        }

        let install_path = if Path::new(folder).is_absolute() {
            PathBuf::from(folder)
        } else if let Some(base) = cave
            .install_location_id
            .as_deref()
            .and_then(|id| locations.get(id))
        {
            Path::new(base).join(folder)
        } else if let Some(apps_dir) = default_apps_dir {
            apps_dir.join(folder)
        } else {
            continue;
        };

        if !install_path.is_dir() {
            continue;
        }

        let install_dir = native_dir(&install_path.to_string_lossy());
        let title = cave
            .title
            .as_deref()
            .map(clean_title)
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| title_from_dir(&install_dir));

        let mut game = installed_game(
            "itch",
            "itch.io",
            cave_id,
            title,
            install_dir,
            LaunchTarget::ProtocolUri {
                uri: format!("itch://caves/{cave_id}/launch"),
            },
        );
        game.remote_cover_url = cave
            .cover_url
            .map(|u| u.trim().to_string())
            .filter(|u| u.starts_with("http://") || u.starts_with("https://"));

        games.push(game);
    }

    games
}

#[cfg(test)]
mod tests {
    use super::super::launcher_common::temp_game_dir;
    use super::*;
    use std::fs;

    #[test]
    fn scans_butler_db_with_install_locations_and_covers() {
        let root = temp_game_dir("itch");
        let apps_dir = root.join("apps");
        let game_dir = apps_dir.join("celeste-classic");
        fs::create_dir_all(&game_dir).unwrap();

        let db_path = root.join("butler.db");
        let conn = Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE install_locations (id TEXT PRIMARY KEY, path TEXT);
             CREATE TABLE games (id INTEGER PRIMARY KEY, title TEXT, cover_url TEXT);
             CREATE TABLE caves (
                 id TEXT PRIMARY KEY,
                 game_id INTEGER,
                 install_folder_name TEXT,
                 install_location_id TEXT
             );",
        )
        .unwrap();
        conn.execute(
            "INSERT INTO install_locations (id, path) VALUES (?1, ?2)",
            ("default", apps_dir.to_string_lossy().as_ref()),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO games (id, title, cover_url) VALUES (42, 'Celeste™ Classic', 'https://img.itch.zone/a.png')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO games (id, title, cover_url) VALUES (99, 'Missing Game', NULL)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO caves (id, game_id, install_folder_name, install_location_id)
             VALUES ('cave-abc', 42, 'celeste-classic', 'default')",
            [],
        )
        .unwrap();
        // Missing directory on disk -> must be skipped
        conn.execute(
            "INSERT INTO caves (id, game_id, install_folder_name, install_location_id)
             VALUES ('cave-missing', 99, 'does-not-exist', 'default')",
            [],
        )
        .unwrap();
        drop(conn);

        let games = scan_butler_db(&root, None);
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].id, "itch:cave-abc");
        assert_eq!(games[0].store_id, "itch");
        assert_eq!(games[0].store_name, "itch.io");
        assert_eq!(games[0].title, "Celeste Classic");
        assert_eq!(
            games[0].remote_cover_url.as_deref(),
            Some("https://img.itch.zone/a.png")
        );
        assert_eq!(
            games[0].launch_target,
            LaunchTarget::ProtocolUri {
                uri: "itch://caves/cave-abc/launch".to_string(),
            }
        );

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn handles_minimal_butler_schema_without_install_locations_or_cover_url() {
        let root = temp_game_dir("itch_min");
        let default_apps = root.join("apps");
        let game_dir = default_apps.join("TinyRouge");
        fs::create_dir_all(&game_dir).unwrap();

        let db_path = root.join("butler.db");
        let conn = Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE games (id INTEGER PRIMARY KEY, title TEXT);
             CREATE TABLE caves (id TEXT PRIMARY KEY, game_id INTEGER, install_folder_name TEXT);",
        )
        .unwrap();
        conn.execute(
            "INSERT INTO caves (id, game_id, install_folder_name) VALUES ('c1', 1, 'TinyRouge')",
            [],
        )
        .unwrap();
        drop(conn);

        let games = scan_butler_db(&root, Some(&default_apps));
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].id, "itch:c1");
        assert_eq!(games[0].title, "Tiny Rouge");
        assert!(games[0].remote_cover_url.is_none());

        let _ = fs::remove_dir_all(root);
    }
}
