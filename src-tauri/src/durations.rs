//! How long games take to finish, from the official IGDB service (free key of the user).
//! HowLongToBeat itself forbids automatic reading: its page is only opened in the browser, on request.
//! Nothing but the title of the game is sent.

use crate::covers::title_words;
use crate::settings::{data_dir, write_atomic, IgdbAccount};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[path = "durations_builtin.rs"]
mod builtin;

const TOKEN_URL: &str = "https://id.twitch.tv/oauth2/token";
const API: &str = "https://api.igdb.com/v4";
const DAY: u64 = 24 * 3600;
/// Averages move slowly; a game without any may get some.
const KEEP: u64 = 90 * DAY;
const KEEP_NOTHING: u64 = 14 * DAY;

/// In seconds, 0 when unknown.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GameDuration {
    /// Title the answer is for: another name asks again
    pub title: String,
    pub main: u64,
    pub extra: u64,
    pub full: u64,
    pub checked: u64,
}

impl GameDuration {
    fn is_fresh(&self, title: &str, now: u64) -> bool {
        let known = self.main + self.extra + self.full > 0;
        self.title == title && now < self.checked + if known { KEEP } else { KEEP_NOTHING }
    }
}

type Known = HashMap<String, GameDuration>;
static KNOWN: LazyLock<Mutex<Known>> = LazyLock::new(|| {
    Mutex::new(
        fs::read_to_string(path())
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default(),
    )
});
static TOKEN: Mutex<Option<(String, String, Instant)>> = Mutex::new(None);

fn path() -> PathBuf {
    data_dir().join("durees.json")
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

pub fn known() -> Known {
    KNOWN.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// From memory, or from IGDB when it is missing or old.
pub fn find(game_id: &str, title: &str, account: &IgdbAccount) -> Result<GameDuration, String> {
    // The curated HowLongToBeat table beats IGDB, whose few votes often leave holes or odd numbers
    if let Some(curated) = builtin_duration(title).filter(|b| b.main > 0) {
        return Ok(curated);
    }
    if let Some(found) = known().get(game_id).filter(|d| d.is_fresh(title, now())) {
        return Ok(found.clone());
    }
    let mut found = ask(title, account)?;
    found.title = title.to_string();
    found.checked = now();
    let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    known.insert(game_id.to_string(), found.clone());
    if let Ok(json) = serde_json::to_string(&*known) {
        let _ = write_atomic(&path(), &json);
    }
    Ok(found)
}

fn agent() -> ureq::Agent {
    crate::http::client()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(9)))
        .build()
        .new_agent()
}

/// Accepted by Twitch, which runs IGDB, or the reason why not.
pub fn check(account: &IgdbAccount) -> Result<(), String> {
    token(account).map(|_| ())
}

fn token(account: &IgdbAccount) -> Result<String, String> {
    let mut kept = TOKEN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((client, token, until)) = kept.as_ref() {
        if *client == account.client_id && Instant::now() < *until {
            return Ok(token.clone());
        }
    }
    let mut answer = agent()
        .post(TOKEN_URL)
        .send_form([
            ("client_id", account.client_id.as_str()),
            ("client_secret", account.client_secret.as_str()),
            ("grant_type", "client_credentials"),
        ])
        .map_err(|_| tr!("IGDB ne répond pas : vérifiez la connexion internet."))?;
    if !answer.status().is_success() {
        return Err(tr!("IGDB refuse ces identifiants : vérifiez l’ID client et le secret."));
    }
    let body = answer
        .body_mut()
        .read_to_string()
        .map_err(|_| tr!("Réponse d’IGDB illisible."))?;
    let json: Value = serde_json::from_str(&body).map_err(|_| tr!("Réponse d’IGDB illisible."))?;
    let token = json["access_token"]
        .as_str()
        .ok_or_else(|| tr!("Réponse d’IGDB illisible."))?
        .to_string();
    let lasts = json["expires_in"].as_u64().unwrap_or(3600).clamp(120, 30 * DAY);
    *kept = Some((
        account.client_id.clone(),
        token.clone(),
        Instant::now() + Duration::from_secs(lasts - 60),
    ));
    Ok(token)
}

fn query(endpoint: &str, body: &str, account: &IgdbAccount) -> Result<Value, String> {
    let token = token(account)?;
    let mut answer = agent()
        .post(format!("{API}/{endpoint}"))
        .header("Client-ID", &account.client_id)
        .header("Authorization", &format!("Bearer {token}"))
        .send(body)
        .map_err(|_| tr!("IGDB ne répond pas : vérifiez la connexion internet."))?;
    let status = answer.status().as_u16();
    if status == 401 {
        *TOKEN.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
    if !answer.status().is_success() {
        return Err(tr!("IGDB a refusé la recherche ({status}).", status));
    }
    let text = answer
        .body_mut()
        .read_to_string()
        .map_err(|_| tr!("Réponse d’IGDB illisible."))?;
    serde_json::from_str(&text).map_err(|_| tr!("Réponse d’IGDB illisible."))
}

fn ask(title: &str, account: &IgdbAccount) -> Result<GameDuration, String> {
    let title = without_port_note(title);
    let found = ask_exactly(title, account)?;
    if found.main + found.extra > 0 {
        return Ok(found);
    }
    // Both versions of a Pokémon game are as long
    match twin(title) {
        Some(other) => {
            let same = ask_exactly(&other, account)?;
            Ok(if same.main + same.extra > 0 { same } else { found })
        }
        None => Ok(found),
    }
}

fn ask_exactly(title: &str, account: &IgdbAccount) -> Result<GameDuration, String> {
    let words = title_words(title).join(" ");
    let searched = if is_pokemon(&words) { words } else { search_text(title) };
    if searched.is_empty() {
        return Ok(GameDuration::default());
    }
    let games = query(
        "games",
        &format!("search \"{searched}\"; fields name,alternative_names.name,game_modes.name; limit 30;"),
        account,
    )?;
    let ids = same_game(title, &games);
    if ids.is_empty() {
        return Ok(GameDuration::default());
    }
    let list = ids.iter().map(u64::to_string).collect::<Vec<_>>().join(",");
    let times = query(
        "game_time_to_beats",
        &format!("fields hastily,normally,completely,count,game_id; where game_id = ({list});"),
        account,
    )?;
    Ok(sensible(best_times(&times)))
}

fn is_pokemon(words: &str) -> bool {
    words.split(' ').any(|w| w == "pokemon")
}

/// "Pokopia - Switch 1 port with…": what follows the dash tells about the file, not the game.
fn without_port_note(title: &str) -> &str {
    match title.split_once(" - ") {
        Some((name, note)) if note.to_lowercase().split_whitespace().any(|w| matches!(w, "port" | "mod" | "patch")) => name,
        _ => title,
    }
}

fn twin(title: &str) -> Option<String> {
    const PAIRS: [(&str, &str); 13] = [
        ("red", "blue"),
        ("gold", "silver"),
        ("ruby", "sapphire"),
        ("firered", "leafgreen"),
        ("diamond", "pearl"),
        ("heartgold", "soulsilver"),
        ("black", "white"),
        ("x", "y"),
        ("sun", "moon"),
        ("sword", "shield"),
        ("brilliant", "shining"),
        ("scarlet", "violet"),
        ("pikachu", "eevee"),
    ];
    let words = title_words(title);
    if !words.iter().any(|w| w == "pokemon") {
        return None;
    }
    let other = |word: &String| {
        PAIRS.iter().find_map(|(a, b)| match word.as_str() {
            w if w == *a => Some(b.to_string()),
            w if w == *b => Some(a.to_string()),
            _ => None,
        })
    };
    words
        .iter()
        .any(|w| other(w).is_some())
        .then(|| words.iter().map(|w| other(w).unwrap_or_else(|| w.clone())).collect::<Vec<_>>().join(" "))
}

/// Online games have no end: players answer anything from 3 to 12 000 hours.
fn has_no_end(game: &Value) -> bool {
    let modes: Vec<&str> = game["game_modes"].as_array().into_iter().flatten().filter_map(|v| v["name"].as_str()).collect();
    modes == ["Multiplayer"] || modes.contains(&"Battle Royale")
}

/// Few players answer for some games: what contradicts the rest is left out.
fn sensible(mut d: GameDuration) -> GameDuration {
    let close = |a: u64, b: u64| a * 4 <= b * 5;
    let absurd = |a: u64, b: u64| b > 0 && a > b * 10;
    // No story takes that long: Rocket League is said to
    if d.main > 110 * 3600 || d.main + d.extra == 0 || absurd(d.main, d.extra) || absurd(d.extra, d.full) || (d.full > 0 && d.main > d.full) {
        return GameDuration::default();
    }
    if d.extra > 0 && d.main > d.extra {
        if close(d.main, d.extra) {
            std::mem::swap(&mut d.main, &mut d.extra);
        } else {
            d.extra = 0;
        }
    }
    if d.full > 0 && d.extra > d.full {
        if close(d.extra, d.full) {
            std::mem::swap(&mut d.extra, &mut d.full);
        } else {
            d.extra = 0;
        }
    }
    d
}

/// The query is a small language: quotes and backslashes must not get in.
fn search_text(title: &str) -> String {
    title
        .chars()
        .filter(|c| !matches!(c, '®' | '™' | '©'))
        .map(|c| if c.is_alphanumeric() || matches!(c, '\'' | '’' | '&' | '!' | '.') { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Letters and digits only, without accents nor "Version", French Pokémon names in English.
fn plain(title: &str) -> String {
    title_words(title).concat()
}

/// The key of a title in the built-in table: the very same name, whatever the case, accents or signs.
pub(crate) fn normalized_match_key(title: &str) -> String {
    plain(title)
}

/// Marketing words that tell about the edition sold, not about the game.
/// Lower case, ASCII except for the curly apostrophe.
const EDITION_SUFFIXES: &[&str] = &[
    "game of the year edition",
    "game of the year",
    "goty edition",
    "goty",
    "definitive edition",
    "enhanced edition",
    "director's cut",
    "director\u{2019}s cut",
    "directors cut",
    "complete edition",
    "ultimate edition",
    "digital deluxe edition",
    "deluxe edition",
    "special edition",
    "anniversary edition",
    "remastered",
    "remaster",
    "hd remaster",
    "standard edition",
    "royal edition",
    "gold edition",
    "premium edition",
    "pc edition",
    "windows edition",
];

/// "Skyrim (Special Edition)" => "Skyrim", "Doom - GOTY" => "Doom". Never leaves an empty title.
pub(crate) fn strip_edition_suffixes(title: &str) -> String {
    let is_separator = |c: char| {
        c.is_whitespace() || matches!(c, '-' | ':' | '\u{2013}' | '\u{2014}' | '(' | ')' | '[' | ']' | ',' | '™' | '®' | '©')
    };
    let mut current = title.trim().trim_end_matches(is_separator).to_string();
    loop {
        let lower = current.to_ascii_lowercase();
        // The longest one: "Game of the Year Edition" before "Edition"-less "Game of the Year"
        let cut = EDITION_SUFFIXES
            .iter()
            .filter(|suffix| {
                lower.ends_with(**suffix)
                    && current[..current.len() - suffix.len()]
                        .chars()
                        .next_back()
                        .is_some_and(|c| !c.is_alphanumeric())
            })
            .map(|suffix| suffix.len())
            .max();
        let Some(len) = cut else { break };
        let rest = current[..current.len() - len].trim_end_matches(is_separator);
        if rest.is_empty() {
            break;
        }
        current = rest.to_string();
    }
    if current.is_empty() {
        title.to_string()
    } else {
        current
    }
}

/// Roman numerals that cannot be mistaken for a word.
fn roman_number(word: &str) -> Option<&'static str> {
    Some(match word {
        "ii" => "2",
        "iii" => "3",
        "iv" => "4",
        "vi" => "6",
        "vii" => "7",
        "viii" => "8",
        "ix" => "9",
        "xi" => "11",
        "xii" => "12",
        "xiii" => "13",
        "xiv" => "14",
        "xv" => "15",
        "xvi" => "16",
        _ => return None,
    })
}

/// Like `plain`, without the edition and with Roman numerals as digits ("GTA V" is "GTA 5").
/// "V" and "X" alone are numbers only after another word, and never in "Pokémon X" nor "Mega Man X".
pub(crate) fn relaxed_key(title: &str) -> String {
    let words = title_words(&strip_edition_suffixes(title));
    if is_pokemon(&words.join(" ")) {
        return words.concat();
    }
    let mut key = String::new();
    for (i, word) in words.iter().enumerate() {
        let word = word.as_str();
        let number = if i == 0 {
            None
        } else {
            match word {
                "v" | "x" if words[i - 1] == "man" => None,
                "v" => Some("5"),
                "x" => Some("10"),
                _ => roman_number(word),
            }
        };
        key.push_str(number.unwrap_or(word));
    }
    key
}

/// "Hollow Knight: Silksong" => "Hollow Knight". `None` when there is nothing worth looking for before.
fn main_title(title: &str) -> Option<&str> {
    let cut = [title.find(':'), title.find(" - "), title.find(" \u{2013} ")]
        .into_iter()
        .flatten()
        .min()?;
    let main = title[..cut].trim();
    (main.chars().filter(|c| c.is_alphanumeric()).count() >= 4).then_some(main)
}

/// Only the very same name, or one of its other names: a wrong duration is worse than none.
/// The name is read as written first, then without edition and with numbers as digits.
fn same_game(title: &str, games: &Value) -> Vec<u64> {
    let found = games.as_array().map(Vec::as_slice).unwrap_or_default();
    let ids = |keep: &dyn Fn(&Value) -> bool| -> Vec<u64> {
        found.iter().filter(|g| keep(g) && !has_no_end(g)).filter_map(|g| g["id"].as_u64()).collect()
    };
    let is_it = |name: &Value, key: fn(&str) -> String, wanted: &str| {
        !wanted.is_empty() && name["name"].as_str().is_some_and(|n| key(n) == wanted)
    };
    let keys: [(fn(&str) -> String, String); 2] = [(plain, plain(title)), (relaxed_key, relaxed_key(title))];

    for (key, wanted) in &keys {
        let by_name = ids(&|g| is_it(g, *key, wanted.as_str()));
        if !by_name.is_empty() {
            return by_name;
        }
    }
    for (key, wanted) in &keys {
        let by_other_name =
            ids(&|g| g["alternative_names"].as_array().is_some_and(|all| all.iter().any(|n| is_it(n, *key, wanted.as_str()))));
        if !by_other_name.is_empty() {
            return by_other_name;
        }
    }
    // "Game: Subtitle" the shop adds: the game alone, if it is the only one of that name
    if !is_pokemon(&title_words(title).join(" ")) {
        if let Some(main) = main_title(title) {
            let wanted = relaxed_key(main);
            let alone = ids(&|g| is_it(g, relaxed_key, wanted.as_str()));
            if alone.len() == 1 {
                return alone;
            }
        }
    }
    Vec::new()
}

/// Several games may share a name: the one most players answered for.
fn best_times(times: &Value) -> GameDuration {
    let seconds = |t: &Value, key: &str| t[key].as_u64().unwrap_or(0);
    times
        .as_array()
        .into_iter()
        .flatten()
        .max_by_key(|t| seconds(t, "count"))
        .map(|t| GameDuration {
            main: seconds(t, "hastily"),
            extra: seconds(t, "normally"),
            full: seconds(t, "completely"),
            ..Default::default()
        })
        .unwrap_or_default()
}

/// Durations known without any account, for the games of the built-in table.
/// The title is looked for as written, then without edition and with numbers as digits, then by its twin (Pokémon).
pub fn builtin_duration(title: &str) -> Option<GameDuration> {
    let title = without_port_note(title);
    let find = |name: &str| {
        builtin::lookup(&normalized_match_key(name)).or_else(|| builtin::lookup(&relaxed_key(name)))
    };
    let (main, extra, full) = find(title).or_else(|| twin(title).and_then(|other| find(&other)))?;
    // Constant timestamp so fillDurations() recognises unchanged built-in entries without throttling 600ms per game
    Some(GameDuration { title: title.to_string(), main, extra, full, checked: 1 })
}

/// Everything IGDB gave, completed with the built-in table for the games that have no duration yet.
/// Nothing is saved: the table is not an answer of IGDB, and it may grow with the next version.
pub fn known_with_builtin(games: &[crate::stores::DetectedGame]) -> HashMap<String, GameDuration> {
    with_builtin(known(), games)
}

fn with_builtin(mut all: Known, games: &[crate::stores::DetectedGame]) -> Known {
    for game in games {
        let builtin = builtin_duration(game.search_title());
        // A complete curated entry wins over IGDB (few votes: holes, odd numbers); otherwise it only fills gaps
        let curated = builtin.as_ref().is_some_and(|b| b.main > 0);
        let has_one = all.get(&game.id).is_some_and(|d| d.main + d.extra + d.full > 0);
        if has_one && !curated {
            continue;
        }
        if let Some(found) = builtin {
            all.insert(game.id.clone(), found);
        }
    }
    all
}

/// What is typed in the HowLongToBeat search: no port note nor edition, and Pokémon in English
/// ("Pokémon Argent SoulSilver" => "pokemon soulsilver").
fn howlongtobeat_query(title: &str) -> String {
    let title = strip_edition_suffixes(without_port_note(title));
    let words = title_words(&title);
    if is_pokemon(&words.join(" ")) {
        words.join(" ")
    } else {
        search_text(&title)
    }
}

/// Page of the game on HowLongToBeat, for the browser.
pub fn howlongtobeat_page(title: &str) -> String {
    format!(
        "https://howlongtobeat.com/?q={}",
        crate::covers::url_encode(&howlongtobeat_query(title))
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_the_same_name_is_accepted() {
        let games = json!([
            { "id": 1, "name": "Slime Rancher 2" },
            { "id": 2, "name": "Slime Rancher", "alternative_names": [{ "name": "SR" }] },
            { "id": 3, "name": "Pokémon Shield", "alternative_names": [{ "name": "Pokémon Bouclier" }] }
        ]);
        assert_eq!(same_game("SLIME RANCHER®", &games), [2]);
        assert_eq!(same_game("Pokemon - Bouclier", &games), [3]);
        assert!(same_game("Slime", &games).is_empty());
    }

    #[test]
    fn the_game_with_most_answers_wins() {
        let times = json!([
            { "hastily": 10, "count": 1 },
            { "hastily": 36000, "normally": 72000, "completely": 108000, "count": 40 }
        ]);
        let best = best_times(&times);
        assert_eq!((best.main, best.extra, best.full), (36000, 72000, 108000));
        assert_eq!(best_times(&json!([])), GameDuration::default());
    }

    #[test]
    fn french_pokemon_games_are_found() {
        let games = json!([
            { "id": 1, "name": "Pokémon White Version 2" },
            { "id": 2, "name": "Pokémon White Version" }
        ]);
        assert_eq!(same_game("Pokemon - Version Blanche", &games), [2]);
        assert_eq!(same_game("Pokemon - Version Blanche 2", &games), [1]);
        assert_eq!(twin("Pokémon - Version Perle").as_deref(), Some("pokemon diamond"));
        assert_eq!(twin("Pokemon Brilliant Diamond").as_deref(), Some("pokemon shining pearl"));
        assert_eq!(twin("Pokemon Legends Arceus"), None);
        assert_eq!(twin("Red Dead Redemption"), None);
        assert_eq!(without_port_note("Pokemon Pokopia - Switch 1 port with X"), "Pokemon Pokopia");
        assert_eq!(without_port_note("Pokemon - Version Perle"), "Pokemon - Version Perle");
    }

    #[test]
    fn games_without_an_end_have_no_duration() {
        let games = json!([
            { "id": 1, "name": "Fortnite", "game_modes": [{ "name": "Multiplayer" }, { "name": "Battle Royale" }] },
            { "id": 2, "name": "Fortnite", "game_modes": [{ "name": "Multiplayer" }] }
        ]);
        assert!(same_game("Fortnite", &games).is_empty());
        let times = |main, extra, full| {
            let d = sensible(GameDuration { main, extra, full, ..Default::default() });
            (d.main, d.extra, d.full)
        };
        assert_eq!(times(10, 20, 30), (10, 20, 30));
        assert_eq!(times(42, 40, 0), (40, 42, 0), "presque pareil : remis dans l'ordre");
        assert_eq!(times(150, 85, 750), (150, 0, 750));
        assert_eq!(times(3, 810, 25), (0, 0, 0));
        assert_eq!(times(3000 * 3600, 0, 0), (0, 0, 0));
    }

    #[test]
    fn a_title_cannot_change_the_query() {
        assert_eq!(search_text("Jeu\"; fields *; \\"), "Jeu fields");
        assert_eq!(
            howlongtobeat_page("It Takes Two & co"),
            "https://howlongtobeat.com/?q=It%20Takes%20Two%20%26%20co"
        );
    }

    #[test]
    fn howlongtobeat_search_is_generalised_for_pokemon() {
        let page = |t: &str| howlongtobeat_page(t);
        let q = |w: &str| format!("https://howlongtobeat.com/?q={w}");
        assert_eq!(page("Pokémon Argent SoulSilver"), q("pokemon%20soulsilver"));
        assert_eq!(page("Pokémon - Version Argent SoulSilver"), q("pokemon%20soulsilver"));
        assert_eq!(page("Pokémon - Version Blanche 2"), q("pokemon%20white%202"));
        assert_eq!(page("Pokémon Bouclier"), q("pokemon%20shield"));
        assert_eq!(page("Skyrim (Special Edition)"), q("Skyrim"));
        assert_eq!(page("It Takes Two & co"), q("It%20Takes%20Two%20%26%20co"));
    }

    #[test]
    fn a_curated_duration_replaces_a_sparse_igdb_one() {
        let title = "Pokémon Argent SoulSilver";
        let game = |id: &str, title: &str| crate::stores::DetectedGame {
            id: id.to_string(),
            store_id: "test".to_string(),
            store_name: "test".to_string(),
            title: title.to_string(),
            install_dir: String::new(),
            launch_target: crate::stores::LaunchTarget::ProtocolUri { uri: "test://1".to_string() },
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
        };
        let sparse = GameDuration { title: title.into(), extra: 24 * 3600, checked: now(), ..Default::default() };
        let full = GameDuration { title: "Elden Ring".into(), main: 3600, extra: 7200, full: 10800, checked: now() };
        let mut known = Known::new();
        known.insert("ss".into(), sparse);
        known.insert("er".into(), full);
        let all = with_builtin(known, &[game("ss", title), game("er", "Elden Ring")]);
        let d = &all["ss"];
        assert_eq!((d.main, d.extra, d.full), (36 * 3600, 70 * 3600 + 1800, 211 * 3600));
        // Curated beats IGDB for every curated game
        let d = &all["er"];
        assert_eq!((d.main, d.extra, d.full), (600 * 360, 1000 * 360, 1350 * 360));
    }

    #[test]
    fn nothing_found_is_asked_again_sooner() {
        let none = GameDuration { title: "A".into(), checked: 100, ..Default::default() };
        assert!(none.is_fresh("A", 100 + DAY));
        assert!(!none.is_fresh("A", 100 + 15 * DAY));
        assert!(!none.is_fresh("B", 100));
    }

    #[test]
    fn editions_are_not_part_of_the_name() {
        assert_eq!(strip_edition_suffixes("The Witcher 3: Wild Hunt - Game of the Year Edition"), "The Witcher 3: Wild Hunt");
        assert_eq!(strip_edition_suffixes("Skyrim (Special Edition)"), "Skyrim");
        assert_eq!(strip_edition_suffixes("DOOM Eternal DELUXE EDITION"), "DOOM Eternal");
        assert_eq!(strip_edition_suffixes("Death Stranding: Director\u{2019}s Cut"), "Death Stranding");
        assert_eq!(strip_edition_suffixes("Control - Ultimate Edition"), "Control");
        assert_eq!(strip_edition_suffixes("Prey: Digital Deluxe Edition"), "Prey");
        assert_eq!(strip_edition_suffixes("Tomb Raider GOTY"), "Tomb Raider");
        assert_eq!(strip_edition_suffixes("Mass Effect Legendary Edition"), "Mass Effect Legendary Edition");
        // Not the end of a word, and never nothing
        assert_eq!(strip_edition_suffixes("Photogoty"), "Photogoty");
        assert_eq!(strip_edition_suffixes("Remastered"), "Remastered");
    }

    #[test]
    fn roman_numbers_are_digits_but_not_letters_of_a_name() {
        assert_eq!(relaxed_key("Grand Theft Auto V"), "grandtheftauto5");
        assert_eq!(relaxed_key("Grand Theft Auto V"), relaxed_key("Grand Theft Auto 5"));
        assert_eq!(relaxed_key("Final Fantasy X"), "finalfantasy10");
        assert_eq!(relaxed_key("FINAL FANTASY VII REMAKE"), "finalfantasy7remake");
        assert_eq!(relaxed_key("Hades II"), relaxed_key("Hades 2"));
        assert_eq!(relaxed_key("Diablo IV - Standard Edition"), "diablo4");
        assert_eq!(relaxed_key("Devil May Cry V"), relaxed_key("Devil May Cry 5"));
        assert_eq!(relaxed_key("Pokémon X"), "pokemonx");
        assert_eq!(relaxed_key("Pokémon - Version Y"), "pokemony");
        assert_eq!(relaxed_key("Mega Man X"), "megamanx");
        assert_eq!(relaxed_key("V Rising"), "vrising");
        assert_eq!(relaxed_key("Resident Evil Village"), "residentevilvillage");
    }

    #[test]
    fn names_are_compared_without_edition_and_with_digits() {
        let games = json!([
            { "id": 1, "name": "Grand Theft Auto V" },
            { "id": 2, "name": "Skyrim" },
            { "id": 3, "name": "Zork", "alternative_names": [{ "name": "Hades II" }] }
        ]);
        assert_eq!(same_game("Grand Theft Auto 5", &games), [1]);
        assert_eq!(same_game("Skyrim Special Edition", &games), [2]);
        assert_eq!(same_game("Hades 2", &games), [3]);
        assert!(same_game("Grand Theft Auto", &games).is_empty());
    }

    #[test]
    fn a_subtitle_is_dropped_only_for_a_lone_game() {
        let one = json!([{ "id": 7, "name": "Hollow Knight" }, { "id": 9, "name": "Hollow Knight Plush" }]);
        assert_eq!(same_game("Hollow Knight: Voidheart", &one), [7]);
        assert_eq!(same_game("Hollow Knight - Voidheart", &one), [7]);
        let two = json!([{ "id": 7, "name": "Hollow Knight" }, { "id": 8, "name": "Hollow Knight" }]);
        assert!(same_game("Hollow Knight: Voidheart", &two).is_empty());
        let online = json!([
            { "id": 7, "name": "Hollow Knight", "game_modes": [{ "name": "Multiplayer" }] },
            { "id": 8, "name": "Hollow Knight" }
        ]);
        assert_eq!(same_game("Hollow Knight: Voidheart", &online), [8]);
        // The title is exact first
        let exact = json!([{ "id": 1, "name": "Hollow Knight" }, { "id": 2, "name": "Hollow Knight: Silksong" }]);
        assert_eq!(same_game("Hollow Knight: Silksong", &exact), [2]);
        // Too short to be a name, and Pokémon have their own rules
        assert!(same_game("Up: Down", &json!([{ "id": 1, "name": "Up" }])).is_empty());
        assert!(same_game("Pokemon: Something", &json!([{ "id": 1, "name": "Pokémon" }])).is_empty());
    }

    #[test]
    fn well_known_games_have_a_duration_without_any_account() {
        let elden = builtin_duration("ELDEN RING").unwrap();
        assert_eq!((elden.main, elden.extra, elden.full), (600 * 360, 1000 * 360, 1350 * 360));
        assert_eq!(elden.title, "ELDEN RING");
        assert!(elden.checked > 0);
        // Edition and numbers written the way a shop writes them
        assert!(builtin_duration("Grand Theft Auto 5").is_some());
        assert_eq!(
            builtin_duration("The Elder Scrolls V: Skyrim Special Edition").map(|d| d.main),
            builtin_duration("The Elder Scrolls V: Skyrim").map(|d| d.main)
        );
        assert!(builtin_duration("The Elder Scrolls V: Skyrim Special Edition").is_some());
        assert!(builtin_duration("Final Fantasy VII Remake Intergrade").is_none());
        // French names of the Pokémon games
        assert!(builtin_duration("Pokémon - Version Bleue").is_some());
        assert!(builtin_duration("Pokemon Epee").is_some());
        assert!(builtin_duration("A Game Nobody Made").is_none());
        assert!(builtin_duration("").is_none());
    }

    /// VESPER_IGDB_ID and VESPER_IGDB_SECRET: files holding the key. Nothing is saved.
    #[test]
    #[ignore = "asks IGDB about the games of this PC"]
    fn real_durations() {
        let read = |name: &str| fs::read_to_string(std::env::var(name).unwrap()).unwrap().trim().to_string();
        let account = IgdbAccount { client_id: read("VESPER_IGDB_ID"), client_secret: read("VESPER_IGDB_SECRET") };
        check(&account).unwrap();
        let persisted = crate::settings::load_state().0;
        let mut library = crate::stores::scan_all_stores(&HashMap::new(), None, &persisted.manual_games, &persisted.hidden_game_ids, &persisted.emulation, &persisted.watched_folders);
        crate::stores::apply_custom_titles(&mut library, &persisted.custom_titles);
        for game in library.games.iter().filter(|g| !g.hidden) {
            println!("{} => {:?}", game.title, ask(&game.title, &account).map(|d| [d.main, d.extra, d.full].map(|s| s as f32 / 3600.0)));
            std::thread::sleep(Duration::from_millis(600));
        }
    }
}
