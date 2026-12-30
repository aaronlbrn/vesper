//! Amazon Luna: the games Amazon streams, played in a browser window of their own.
//!
//! Nothing on the PC tells who has a subscription, so nothing is asked to Luna until its setting is turned on.
//! The list comes from the public pages of the site: no account, no key, and Vesper never reads the sign-in,
//! which stays between the browser and Amazon. These pages do not tell which plan a game needs either.
//!
//! Nothing says how long these pages will stay as they are, so any failure keeps the last list.

use crate::settings::{data_dir, write_atomic};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// How its games are told from the installed ones: `luna:B0GFWDM8NP`
pub const PREFIX: &str = "luna:";
/// How its pages are told from the ones of Amazon
pub const PAGES: crate::pointer::StreamSite = crate::pointer::StreamSite { name: "luna", address: "luna.amazon" };
/// Sends by itself to the site of the country, on the same page
const SITE: &str = "https://luna.amazon.com";
const IMAGES: &str = "https://m.media-amazon.com/images/I/";

/// The list changes a few times a month
const FRESH: u64 = 12 * 3600;
/// Some pages did not answer: asked again sooner
const RETRY: u64 = 3600;
const READERS: usize = 6;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LunaGame {
    /// Amazon product, `B0GFWDM8NP`
    pub id: String,
    /// Name in the address of its page
    pub slug: String,
    pub title: String,
    pub description: Option<String>,
    /// Wide picture with the title drawn on it: Luna has no upright one
    pub cover: Option<String>,
    pub hero: Option<String>,
    /// The same, very small: once stretched, it is a blurred background that costs nothing
    pub tiny: Option<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Catalogue {
    language: String,
    /// When to read the list again
    next: u64,
    games: Vec<LunaGame>,
}

/// One reading at a time: two would ask for the same thing.
static READING: Mutex<()> = Mutex::new(());

fn path() -> PathBuf {
    data_dir().join("luna.json")
}

fn load() -> Catalogue {
    fs::read_to_string(path())
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Slow when the list must be read again: never on the main thread.
pub fn games() -> Result<Vec<LunaGame>, String> {
    let _reading = READING.lock().unwrap_or_else(|e| e.into_inner());
    let known = load();
    let language = crate::official::current_language();
    let same_language = known.language == language;
    if same_language && !known.games.is_empty() && is_fresh(known.next, now()) {
        return Ok(known.games);
    }
    let agent: ureq::Agent = crate::http::client().timeout_global(Some(Duration::from_secs(20))).build().into();
    let site = site_in(language);
    let get = |address: &str| crate::covers::get_text(&agent, &format!("{site}{address}")).ok();
    let listed = get("/sitemap.xml").map(|map| listed_games(&map)).unwrap_or_default();
    if listed.is_empty() {
        // In the previous language, or a little old: better than nothing
        return if known.games.is_empty() {
            Err(tr!("Amazon Luna ne répond pas. Réessayez plus tard."))
        } else {
            Ok(known.games)
        };
    }
    let games = complete(listed, if same_language { &known.games } else { &[] }, get);
    let missing = games.iter().any(|g| g.cover.is_none());
    let catalogue = Catalogue {
        language: language.to_string(),
        next: now() + if missing { RETRY } else { FRESH },
        games,
    };
    if let Ok(json) = serde_json::to_string(&catalogue) {
        let _ = write_atomic(&path(), &json);
    }
    Ok(catalogue.games)
}

/// A clock set back must not keep an old list for ever.
fn is_fresh(next: u64, now: u64) -> bool {
    now < next && next - now <= FRESH
}

/// The site whose texts are in the language of Vesper, when Luna has one.
fn site_in(language: &str) -> &'static str {
    match language.get(..2).unwrap_or_default() {
        "fr" => "https://luna.amazon.fr",
        "de" => "https://luna.amazon.de",
        "es" => "https://luna.amazon.es",
        "it" => "https://luna.amazon.it",
        _ => SITE,
    }
}

/// A game Luna listed, by the id the interface knows.
pub fn find(game_id: &str) -> Option<LunaGame> {
    let id = game_id.strip_prefix(PREFIX)?;
    load().games.into_iter().find(|g| g.id == id)
}

/// Luna presses its own Play button: the controller cannot reach it, a game only listens once it has started.
/// Signed out or without the right plan, that button is another one, and nothing is pressed.
const START: &str = "?autoplay=1&target=browser";

/// Only an address made here is ever opened. `None`: the file on this PC was changed by hand.
pub fn page_url(game: &LunaGame) -> Option<String> {
    (is_product_id(&game.id) && is_slug(&game.slug)).then(|| format!("{SITE}{}{START}", address_of(game)))
}

fn address_of(game: &LunaGame) -> String {
    format!("/game/{}/{}", game.slug, game.id)
}

fn is_product_id(id: &str) -> bool {
    (8..=16).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn is_slug(slug: &str) -> bool {
    !slug.is_empty() && slug.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// The games of the site map, under a name made from their address until their page is read.
fn listed_games(map: &str) -> Vec<LunaGame> {
    let mut seen = HashSet::new();
    map.split("<loc>")
        .skip(1)
        .filter_map(|rest| {
            let address = rest.split("</loc>").next()?.trim();
            let (slug, id) = address.split_once("/game/")?.1.trim_end_matches('/').split_once('/')?;
            (is_slug(slug) && is_product_id(id) && seen.insert(id.to_string())).then(|| LunaGame {
                id: id.to_string(),
                slug: slug.to_string(),
                title: title_from(slug),
                ..LunaGame::default()
            })
        })
        .collect()
}

fn title_from(slug: &str) -> String {
    slug.split('-')
        .filter(|word| !word.is_empty())
        .map(|word| word[..1].to_uppercase() + &word[1..])
        .collect::<Vec<_>>()
        .join(" ")
}

/// Fills in each game: what is known stays, only the pages of the others are read.
fn complete(listed: Vec<LunaGame>, known: &[LunaGame], get: impl Fn(&str) -> Option<String> + Sync) -> Vec<LunaGame> {
    let known: HashMap<&str, &LunaGame> = known.iter().filter(|g| g.cover.is_some()).map(|g| (g.id.as_str(), g)).collect();
    let next = AtomicUsize::new(0);
    let found: Mutex<HashMap<usize, LunaGame>> = Mutex::default();
    std::thread::scope(|scope| {
        for _ in 0..READERS {
            scope.spawn(|| loop {
                let place = next.fetch_add(1, Ordering::Relaxed);
                let Some(game) = listed.get(place) else { break };
                let full = match known.get(game.id.as_str()) {
                    Some(known) => LunaGame { slug: game.slug.clone(), ..(*known).clone() },
                    None => match get(&address_of(game)) {
                        Some(page) => read_page(game, &page),
                        None => continue,
                    },
                };
                found.lock().unwrap_or_else(|e| e.into_inner()).insert(place, full);
            });
        }
    });
    let mut found = found.into_inner().unwrap_or_else(|e| e.into_inner());
    listed.into_iter().enumerate().map(|(place, game)| found.remove(&place).unwrap_or(game)).collect()
}

/// What a page tells to search engines. A game that left has the page of the site itself: nothing is taken from it.
fn read_page(game: &LunaGame, page: &str) -> LunaGame {
    let told = page
        .split_once("application/ld+json")
        .and_then(|(_, rest)| rest.split_once('>')?.1.split_once("</script>"))
        .and_then(|(json, _)| serde_json::from_str::<Value>(json).ok())
        .filter(|told| told["@type"].as_str() == Some("VideoGame"));
    let Some(told) = told else {
        return game.clone();
    };
    let picture = page
        .split_once("property=\"og:image\" content=\"")
        .and_then(|(_, rest)| rest.split('"').next());
    let sized = |width: u32| picture.and_then(|url| resized(url, width));
    LunaGame {
        title: told["name"].as_str().map(str::trim).filter(|t| !t.is_empty()).unwrap_or(&game.title).to_string(),
        description: told["description"].as_str().and_then(crate::official::shorten),
        cover: sized(600),
        hero: sized(960),
        tiny: sized(32),
        ..game.clone()
    }
}

/// Amazon makes any size of its pictures: the original weighs a megabyte, for each game.
fn resized(url: &str, width: u32) -> Option<String> {
    let (name, kind) = url.strip_prefix(IMAGES)?.split_once('.')?;
    let kind = kind.rsplit('.').next()?;
    let is_plain = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_alphanumeric() || b"+-_%".contains(&b));
    (is_plain(name) && is_plain(kind)).then(|| format!("{IMAGES}{name}._SX{width}_.{kind}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAP: &str = r#"<?xml version="1.0"?><urlset>
        <url><loc>https://luna.amazon.fr/about</loc></url>
        <url><loc>https://luna.amazon.fr/game/alan-wake-2/B0GFWDM8NP</loc></url>
        <url><loc>https://luna.amazon.fr/game/draw--guess/B0CW7B4R8P/</loc></url>
        <url><loc>https://luna.amazon.fr/game/fortnite</loc></url>
        <url><loc>https://luna.amazon.fr/games/lego-star-wars</loc></url>
        <url><loc>https://luna.amazon.fr/game/../B0CW7B4R99</loc></url>
        <url><loc>https://luna.amazon.fr/game/alan-wake-2/B0GFWDM8NP</loc></url></urlset>"#;

    fn page(name: &str) -> String {
        format!(
            r#"<html><script type="application/ld+json" data-react-helmet="true">{{"@type":"VideoGame","name":"{name}","description":"Une enquête.\nLa suite."}}</script>
            <meta property="og:image" content="https://m.media-amazon.com/images/I/A1CkVKK3f2L.png" data-react-helmet="true"></html>"#
        )
    }

    #[test]
    fn the_site_map_gives_each_game_once() {
        let games = listed_games(MAP);
        let told: Vec<_> = games.iter().map(|g| (g.id.as_str(), g.slug.as_str(), g.title.as_str())).collect();
        assert_eq!(told, [("B0GFWDM8NP", "alan-wake-2", "Alan Wake 2"), ("B0CW7B4R8P", "draw--guess", "Draw Guess")]);
        assert!(listed_games("<html>Accueil</html>").is_empty());
        assert!(listed_games("").is_empty());
    }

    #[test]
    fn a_page_gives_the_real_name_and_light_pictures() {
        let game = &listed_games(MAP)[1];
        let full = read_page(game, &page(r"Draw \u0026 Guess"));
        assert_eq!(full.title, "Draw & Guess");
        assert_eq!(full.description.as_deref(), Some("Une enquête."));
        assert_eq!(full.cover.as_deref(), Some("https://m.media-amazon.com/images/I/A1CkVKK3f2L._SX600_.png"));
        assert_eq!((&full.id, &full.slug), (&game.id, &game.slug));
        // A game that left, a page that asks for a proof of being human
        for other in ["<title>Amazon Luna</title>", "", r#"<script type="application/ld+json">{"@type":"WebSite","name":"Luna"}</script>"#] {
            assert_eq!(&read_page(game, other), game);
        }
    }

    #[test]
    fn pictures_only_come_from_amazon() {
        assert_eq!(resized("https://exemple.com/images/I/a.png", 600), None);
        assert_eq!(resized("https://m.media-amazon.com/images/I/a\"><b.png", 600), None);
        assert_eq!(resized("https://m.media-amazon.com/images/I/a._SX9_.jpg", 32).as_deref(), Some("https://m.media-amazon.com/images/I/a._SX32_.jpg"));
    }

    #[test]
    fn only_new_games_and_unread_ones_are_asked_again() {
        let asked = Mutex::new(Vec::new());
        let known = [LunaGame { title: "Alan Wake 2".into(), cover: Some("x".into()), id: "B0GFWDM8NP".into(), ..LunaGame::default() }];
        let games = complete(listed_games(MAP), &known, |address| {
            asked.lock().unwrap().push(address.to_string());
            None
        });
        assert_eq!(*asked.lock().unwrap(), ["/game/draw--guess/B0CW7B4R8P"]);
        assert_eq!(games[0].cover.as_deref(), Some("x"));
        assert_eq!(games[0].slug, "alan-wake-2");
        // Its page did not answer: the game is there all the same, in its place
        assert_eq!((games[1].title.as_str(), &games[1].cover), ("Draw Guess", &None));
    }

    #[test]
    fn only_a_page_of_luna_can_be_opened() {
        let game = |slug: &str, id: &str| LunaGame { slug: slug.into(), id: id.into(), ..LunaGame::default() };
        assert_eq!(page_url(&game("alan-wake-2", "B0GFWDM8NP")).as_deref(), Some("https://luna.amazon.com/game/alan-wake-2/B0GFWDM8NP?autoplay=1&target=browser"));
        for (slug, id) in [("..", "B0GFWDM8NP"), ("a/b", "B0GFWDM8NP"), ("a", "B0"), ("a", "B0GFWDM8NP?x=1"), ("", "B0GFWDM8NP"), ("a b", "B0GFWDM8NP")] {
            assert_eq!(page_url(&game(slug, id)), None, "{slug}/{id}");
        }
    }

    #[test]
    fn the_list_is_read_again_in_time_even_with_a_clock_set_back() {
        assert!(is_fresh(1000, 900));
        assert!(!is_fresh(1000, 1000));
        assert!(!is_fresh(10 * FRESH, 900));
    }

    /// `cargo test -- --ignored --nocapture the_real_list`
    #[test]
    #[ignore = "asks the real site; read-only"]
    fn the_real_list_of_luna_is_understood() {
        let agent: ureq::Agent = crate::http::client().timeout_global(Some(Duration::from_secs(20))).build().into();
        let get = |address: &str| crate::covers::get_text(&agent, &format!("https://luna.amazon.fr{address}")).ok();
        let start = std::time::Instant::now();
        let games = complete(listed_games(&get("/sitemap.xml").unwrap()), &[], get);
        let read = games.iter().filter(|g| g.cover.is_some()).count();
        println!("{} jeux, {read} pages lues en {:?}", games.len(), start.elapsed());
        for game in games.iter().take(5).chain(games.iter().filter(|g| g.cover.is_none())) {
            println!("{game:?}");
        }
        assert!(games.len() > 20 && read * 10 > games.len() * 9);
    }
}
