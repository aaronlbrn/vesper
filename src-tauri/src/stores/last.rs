//! The games found last time, shown at once at startup while the shops are looked at again.
//! Games added by hand are not kept here: the settings already have them.

use super::{apply_custom_titles, complete_game, manual, recompute_store_summaries};
use super::{DetectedGame, LaunchTarget, LibraryPayload, StoreSummary};
use crate::settings::PersistedState;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const MANUAL: &str = "manual";

#[derive(Serialize, Deserialize)]
struct KeptGame {
    id: String,
    store_id: String,
    store_name: String,
    title: String,
    install_dir: String,
    launch_target: LaunchTarget,
    cover_path: Option<String>,
    last_played_unix: u64,
}

impl From<&DetectedGame> for KeptGame {
    fn from(game: &DetectedGame) -> Self {
        Self {
            id: game.id.clone(),
            store_id: game.store_id.clone(),
            store_name: game.store_name.clone(),
            title: game.title.clone(),
            install_dir: game.install_dir.clone(),
            launch_target: game.launch_target.clone(),
            cover_path: game.cover_path.clone(),
            last_played_unix: game.last_played_unix,
        }
    }
}

impl From<KeptGame> for DetectedGame {
    fn from(kept: KeptGame) -> Self {
        Self {
            id: kept.id,
            store_id: kept.store_id,
            store_name: kept.store_name,
            title: kept.title,
            install_dir: kept.install_dir,
            launch_target: kept.launch_target,
            cover_path: kept.cover_path,
            remote_cover_url: None,
            cover_data_url: None,
            cover_missing: false,
            hero_data_url: None,
            square_data_url: None,
            logo_data_url: None,
            details: None,
            last_played_unix: kept.last_played_unix,
            hidden: false,
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Kept {
    games: Vec<KeptGame>,
    stores: Vec<StoreSummary>,
    playnite_installed: bool,
    playnite_path: Option<String>,
}

fn file() -> PathBuf {
    crate::settings::data_dir().join("jeux.json")
}

/// To be called with the names given by the shops, before those chosen by the user.
pub fn save(library: &LibraryPayload) {
    if let Err(err) = save_to(&file(), library) {
        crate::logs::error(format!("Jeux trouvés non gardés pour le prochain démarrage : {err}"));
    }
}

/// `None` the first time, or when the file cannot be read: the search is then waited for, as before.
pub fn load(persisted: &PersistedState) -> Option<LibraryPayload> {
    load_from(&file(), persisted)
}

fn save_to(path: &Path, library: &LibraryPayload) -> std::io::Result<()> {
    let kept = Kept {
        games: library.games.iter().filter(|g| g.store_id != MANUAL).map(KeptGame::from).collect(),
        stores: library.stores.clone(),
        playnite_installed: library.playnite_installed,
        playnite_path: library.playnite_path.clone(),
    };
    let json = serde_json::to_string(&kept)?;
    // Looked for every half minute: most of the time, nothing has changed
    if std::fs::read_to_string(path).is_ok_and(|now| now == json) {
        return Ok(());
    }
    crate::settings::write_atomic(path, &json)
}

fn load_from(path: &Path, persisted: &PersistedState) -> Option<LibraryPayload> {
    let kept: Kept = serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()?;
    if kept.games.is_empty() {
        return None;
    }
    let mut games: Vec<DetectedGame> = kept.games.into_iter().map(DetectedGame::from).collect();
    games.extend(persisted.manual_games.iter().map(manual::manual_entry_to_detected_game));

    let hidden = persisted.hidden_game_ids.iter().map(String::as_str).collect();
    let mut details = crate::covers::cached_details();
    for game in &mut games {
        complete_game(game, &hidden, &persisted.local_last_played, &mut details);
    }
    let mut library = LibraryPayload {
        games,
        stores: kept.stores,
        playnite_installed: kept.playnite_installed,
        playnite_path: kept.playnite_path,
        arrivals: super::arrivals::current(),
    };
    recompute_store_summaries(&mut library);
    apply_custom_titles(&mut library, &persisted.custom_titles);
    Some(library)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::ManualGameEntry;

    fn game(id: &str, title: &str, played: u64) -> DetectedGame {
        DetectedGame {
            id: id.into(),
            store_id: id.split(':').next().unwrap().into(),
            store_name: "Shop".into(),
            title: title.into(),
            install_dir: format!(r"C:\Games\{title}"),
            launch_target: LaunchTarget::ProtocolUri { uri: format!("steam://rungameid/{title}") },
            cover_path: Some(r"C:\nowhere\cover.jpg".into()),
            remote_cover_url: None,
            cover_data_url: Some("vesper-art://gone".into()),
            cover_missing: false,
            hero_data_url: None,
            square_data_url: None,
            logo_data_url: None,
            details: None,
            last_played_unix: played,
            hidden: false,
        }
    }

    fn test_file(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("vesper_last_{name}_{}.json", std::process::id()))
    }

    #[test]
    fn last_games_come_back_with_the_settings_of_today() {
        let path = test_file("round");
        let library = LibraryPayload {
            games: vec![game("steam:1", "One", 10), game("steam:2", "Two", 20), game("manual:gone", "Removed", 0)],
            stores: vec![
                StoreSummary { id: "steam".into(), name: "Steam".into(), count: 2 },
                StoreSummary { id: "manual".into(), name: "Ajoutés".into(), count: 1 },
            ],
            playnite_installed: true,
            playnite_path: Some(r"C:\Playnite".into()),
            arrivals: Default::default(),
        };
        save_to(&path, &library).unwrap();

        let mut persisted = PersistedState::default();
        persisted.hidden_game_ids = vec!["steam:2".into()];
        persisted.custom_titles.insert("steam:1".into(), "My One".into());
        persisted.local_last_played.insert("steam:1".into(), 500);
        persisted.manual_games = vec![ManualGameEntry {
            id: "manual:new".into(),
            title: "Added since".into(),
            exe_path: r"C:\nowhere\new.exe".into(),
            arguments: None,
            working_dir: None,
            cover_path: None,
            install_dir: None,
        }];
        let back = load_from(&path, &persisted).unwrap();
        let _ = std::fs::remove_file(&path);

        let seen: Vec<_> = back.games.iter().map(|g| (g.id.as_str(), g.title.as_str(), g.hidden)).collect();
        assert_eq!(
            seen,
            [("steam:1", "My One", false), ("steam:2", "Two", true), ("manual:new", "Added since", false)]
        );
        assert_eq!(back.games[0].last_played_unix, 500);
        assert_eq!(back.games[0].launch_target, library.games[0].launch_target);
        assert_eq!(back.games[0].cover_data_url, None, "addresses of pictures change at each start");
        let counts: Vec<_> = back.stores.iter().map(|s| (s.id.as_str(), s.count)).collect();
        assert_eq!(counts, [("steam", 1), ("manual", 1)]);
        assert!(back.playnite_installed);
    }

    #[test]
    fn a_missing_empty_or_damaged_file_gives_nothing() {
        let path = test_file("bad");
        let nobody = PersistedState::default();
        assert!(load_from(&path, &nobody).is_none());
        for content in ["", "{\"games\":", r#"{"games":[],"stores":[],"playnite_installed":false,"playnite_path":null}"#] {
            std::fs::write(&path, content).unwrap();
            assert!(load_from(&path, &nobody).is_none(), "{content}");
        }
        let _ = std::fs::remove_file(&path);
    }
}
