//! Amazon Games app connector (`%LOCALAPPDATA%\Amazon Games\Data\Games\Sql\GameInstallInfo.sqlite`).
//!
//! Reads a temporary copy of `GameInstallInfo.sqlite` (cleaned up on Drop) so we never lock the live DB.

use super::launcher_common::{clean_title, installed_game, native_dir, title_from_dir};
use super::{DetectedGame, LaunchTarget, StoreConnector, TempSqliteCopy};
use std::collections::HashSet;
use std::env;
use std::path::{Path, PathBuf};

pub struct AmazonConnector;

impl StoreConnector for AmazonConnector {
    fn id(&self) -> &'static str {
        "amazon"
    }

    fn name(&self) -> &'static str {
        "Amazon Games"
    }

    fn scan(&self) -> Vec<DetectedGame> {
        let Some(local_appdata) = env::var_os("LOCALAPPDATA") else {
            return Vec::new();
        };
        let db_dir = PathBuf::from(local_appdata)
            .join("Amazon Games")
            .join("Data")
            .join("Games")
            .join("Sql");
        scan_amazon_db(&db_dir)
    }
}

pub(crate) fn scan_amazon_db(db_dir: &Path) -> Vec<DetectedGame> {
    let Some(copy) = TempSqliteCopy::open(db_dir, "GameInstallInfo.sqlite") else {
        return Vec::new();
    };
    let Some(db) = copy.conn() else {
        return Vec::new();
    };

    let Ok(mut stmt) = db.prepare(
        "SELECT CAST(Id AS TEXT), ProductTitle, InstallDirectory
         FROM DbSet
         WHERE Installed = 1",
    ) else {
        return Vec::new();
    };

    let Ok(rows) = stmt.query_map([], |r| {
        Ok((
            r.get::<_, Option<String>>(0)?,
            r.get::<_, Option<String>>(1)?,
            r.get::<_, Option<String>>(2)?,
        ))
    }) else {
        return Vec::new();
    };

    let mut seen = HashSet::new();
    let mut games = Vec::new();

    for (id_opt, title_opt, dir_opt) in rows.flatten() {
        let id = id_opt.unwrap_or_default();
        let id = id.trim();
        let install_dir = dir_opt.map(|d| native_dir(&d)).unwrap_or_default();
        if id.is_empty()
            || install_dir.is_empty()
            || !Path::new(&install_dir).is_dir()
            || !seen.insert(id.to_string())
        {
            continue;
        }

        let title = title_opt
            .as_deref()
            .map(clean_title)
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| title_from_dir(&install_dir));

        games.push(installed_game(
            "amazon",
            "Amazon Games",
            id,
            title,
            install_dir,
            LaunchTarget::ProtocolUri {
                uri: format!("amazon-games://play/{id}"),
            },
        ));
    }

    games
}

#[cfg(test)]
mod tests {
    use super::super::launcher_common::temp_game_dir;
    use super::*;
    use rusqlite::Connection;
    use std::fs;

    #[test]
    fn scans_installed_games_from_amazon_sqlite() {
        let root = temp_game_dir("amazon");
        let installed_dir = root.join("FalloutNewVegas");
        let uninstalled_dir = root.join("OldGame");
        fs::create_dir_all(&installed_dir).unwrap();
        fs::create_dir_all(&uninstalled_dir).unwrap();

        let db_path = root.join("GameInstallInfo.sqlite");
        let conn = Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE DbSet (
                 Id TEXT PRIMARY KEY,
                 ProductTitle TEXT,
                 InstallDirectory TEXT,
                 Installed INTEGER
             );",
        )
        .unwrap();
        conn.execute(
            "INSERT INTO DbSet (Id, ProductTitle, InstallDirectory, Installed)
             VALUES ('amzn1.adg.product.123', 'Fallout: New Vegas®', ?1, 1)",
            [installed_dir.to_string_lossy().as_ref()],
        )
        .unwrap();
        // Not installed -> must be ignored
        conn.execute(
            "INSERT INTO DbSet (Id, ProductTitle, InstallDirectory, Installed)
             VALUES ('amzn1.adg.product.456', 'Old Game', ?1, 0)",
            [uninstalled_dir.to_string_lossy().as_ref()],
        )
        .unwrap();
        // Missing install directory -> must be ignored
        conn.execute(
            "INSERT INTO DbSet (Id, ProductTitle, InstallDirectory, Installed)
             VALUES ('amzn1.adg.product.789', 'Ghost Game', ?1, 1)",
            [root.join("NonExistent").to_string_lossy().as_ref()],
        )
        .unwrap();
        drop(conn);

        let games = scan_amazon_db(&root);
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].id, "amazon:amzn1.adg.product.123");
        assert_eq!(games[0].store_id, "amazon");
        assert_eq!(games[0].store_name, "Amazon Games");
        assert_eq!(games[0].title, "Fallout: New Vegas");
        assert_eq!(
            games[0].launch_target,
            LaunchTarget::ProtocolUri {
                uri: "amazon-games://play/amzn1.adg.product.123".to_string(),
            }
        );

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn returns_empty_when_sqlite_missing() {
        let root = temp_game_dir("amazon_empty");
        assert!(scan_amazon_db(&root).is_empty());
        let _ = fs::remove_dir_all(root);
    }
}
