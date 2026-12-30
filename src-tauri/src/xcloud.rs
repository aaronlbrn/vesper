//! Xbox Cloud Gaming: the games a Game Pass plan lets play online, in a browser window of their own.
//!
//! Only for a subscriber: the plan comes from the Xbox app (gamepass.rs), and « PC Game Pass » does not have it.
//! The games come from the same public lists as the Game Pass: no account, no key. Vesper never reads the sign-in,
//! which stays between the browser and Microsoft.

use crate::gamepass::{self, Lookup, PassGame};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

/// How its games are told from the installed ones: `xcloud:9P2S2QVRB97N`
pub const PREFIX: &str = "xcloud:";
/// How its pages are told from the ones of Microsoft
pub const PAGES: crate::pointer::StreamSite = crate::pointer::StreamSite { name: "xbox", address: "xbox.com" };

const ALL: &str = "29a81209-df6f-41fd-a528-2ae6b91f719c";
/// Name of Ultimate, the widest plan, in what each game says of the cloud. Without it, the game must be bought.
const INCLUDED: &str = "GPULTIMATE";
const FILE: &str = "xbox-cloud.json";

/// One reading at a time: two would ask for the same thing.
static READING: Mutex<()> = Mutex::new(());

/// Slow when the list must be read again: never on the main thread. Empty where Microsoft does not offer it.
pub fn games() -> Result<Vec<PassGame>, String> {
    let _reading = READING.lock().unwrap_or_else(|e| e.into_inner());
    gamepass::kept(FILE, read).ok_or_else(|| tr!("Xbox Cloud Gaming ne répond pas. Réessayez plus tard."))
}

fn read() -> Option<Vec<PassGame>> {
    let xbox = Lookup::new();
    let ids = xbox.list(ALL)?;
    if ids.is_empty() {
        return Some(Vec::new());
    }
    // Without them, a plan would look empty
    let premium = xbox.list(gamepass::PREMIUM)?.into_iter().collect();
    let essential = xbox.list(gamepass::ESSENTIAL)?.into_iter().collect();
    let details = xbox.products(&ids, "PCLowAmber0")?;
    let offers = xbox.products(&ids, "MobileLowAmber0")?;
    let games = build(&ids, &premium, &essential, &details, &offers);
    (!games.is_empty()).then_some(games)
}

fn build(
    ids: &[String],
    premium: &HashSet<String>,
    essential: &HashSet<String>,
    details: &HashMap<String, Value>,
    offers: &HashMap<String, Value>,
) -> Vec<PassGame> {
    ids.iter()
        .filter(|id| {
            offers
                .get(*id)
                .and_then(|offer| offer["xCloudPrograms"].as_array())
                .is_some_and(|plans| plans.iter().any(|plan| plan.as_str() == Some(INCLUDED)))
        })
        .filter_map(|id| {
            let mut game = gamepass::parse_game(id, details.get(id)?)?;
            game.size = 0; // nothing to download
            game.plans = [("essential", essential.contains(id)), ("premium", premium.contains(id)), ("ultimate", true)]
                .into_iter()
                .filter(|(_, included)| *included)
                .map(|(plan, _)| plan.to_string())
                .collect();
            Some(game)
        })
        .collect()
}

/// A game of the last list, by the id the interface knows.
pub fn find(game_id: &str) -> Option<PassGame> {
    let id = game_id.strip_prefix(PREFIX)?;
    gamepass::last_known(FILE).into_iter().find(|g| g.id == id)
}

/// The page that starts the game. Only an address made here is ever opened. `None`: the file on this PC was
/// changed by hand.
pub fn page_url(game: &PassGame) -> Option<String> {
    gamepass::is_product_id(&game.id).then(|| format!("https://play.xbox.com/stream/{}/{}", game.id, slug_of(&game.title)))
}

/// Only for show: Xbox finds the game by its number.
fn slug_of(title: &str) -> String {
    let words: Vec<String> = title
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_ascii_lowercase)
        .collect();
    if words.is_empty() { "game".to_string() } else { words.join("-") }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn id(n: u8) -> String {
        format!("9AAAAAAAAAA{n}")
    }

    fn game(id: &str, title: &str) -> PassGame {
        PassGame { id: id.to_string(), title: title.to_string(), ..PassGame::default() }
    }

    #[test]
    fn a_plan_only_has_the_games_it_includes() {
        let detail = |n: u8| (id(n), json!({"productKind": "GAME", "title": format!("Jeu {n}"), "availablePlatforms": ["XboxOne"], "maxDownloadSizeInBytes": 5}));
        let offer = |n: u8, plans: &[&str]| (id(n), json!({"xCloudPrograms": plans}));
        let ids: Vec<String> = (1..=5).map(id).collect();
        let games = build(
            &ids,
            &[id(1), id(2), id(4)].into(),
            &[id(1)].into(),
            &(1..=4).map(detail).collect(),
            &[offer(1, &["GPULTIMATE", "DIA"]), offer(2, &["GPULTIMATE"]), offer(3, &["GPULTIMATE"]), offer(4, &["CALLISTO", "DIA"]), offer(5, &["GPULTIMATE"])].into(),
        );
        let told: Vec<_> = games.iter().map(|g| (g.title.as_str(), g.plans.join(" "))).collect();
        // The 4 must be bought, nothing is known of the 5. A console game plays online all the same.
        assert_eq!(told, [("Jeu 1", "essential premium ultimate".into()), ("Jeu 2", "premium ultimate".into()), ("Jeu 3", "ultimate".to_string())]);
        assert!(games.iter().all(|g| g.size == 0));
    }

    #[test]
    fn only_a_page_of_xbox_can_be_opened() {
        let url = |id: &str, title: &str| page_url(&game(id, title));
        assert_eq!(url("BT5P2X999VH2", "Fortnite").as_deref(), Some("https://play.xbox.com/stream/BT5P2X999VH2/fortnite"));
        assert_eq!(url("BT5P2X999VH2", "Assassin's Creed® IV: ../?x=1").as_deref(), Some("https://play.xbox.com/stream/BT5P2X999VH2/assassin-s-creed-iv-x-1"));
        assert_eq!(url("BT5P2X999VH2", "龍が如く").as_deref(), Some("https://play.xbox.com/stream/BT5P2X999VH2/game"));
        for bad in ["", "9P2S", "9P2S2QVRB97N/..", "9P2S2QVRB97N?x=1"] {
            assert_eq!(url(bad, "Jeu"), None, "{bad}");
        }
    }

    /// `cargo test -- --ignored --nocapture the_real_cloud_list`
    #[test]
    #[ignore = "asks Microsoft; read-only"]
    fn the_real_cloud_list_is_understood() {
        let games = read().expect("list");
        let count = |plan: &str| games.iter().filter(|g| g.plans.iter().any(|p| p == plan)).count();
        println!(
            "{} games, {} premium, {} essential, {} without cover, first page {:?}",
            games.len(),
            count("premium"),
            count("essential"),
            games.iter().filter(|g| g.cover.is_none()).count(),
            page_url(&games[0]),
        );
        assert!(count("ultimate") > 300 && count("premium") > 100 && count("essential") > 20);
        if let Some(out) = std::env::var_os("XCLOUD_OUT") {
            std::fs::write(out, serde_json::to_string(&games).unwrap()).unwrap();
        }
    }
}
