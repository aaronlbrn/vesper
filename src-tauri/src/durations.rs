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
    ureq::Agent::config_builder()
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
        .map_err(|_| "IGDB ne répond pas : vérifiez la connexion internet.".to_string())?;
    if !answer.status().is_success() {
        return Err("IGDB refuse ces identifiants : vérifiez l’ID client et le secret.".to_string());
    }
    let body = answer
        .body_mut()
        .read_to_string()
        .map_err(|_| "Réponse d’IGDB illisible.".to_string())?;
    let json: Value = serde_json::from_str(&body).map_err(|_| "Réponse d’IGDB illisible.".to_string())?;
    let token = json["access_token"]
        .as_str()
        .ok_or("Réponse d’IGDB illisible.")?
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
        .map_err(|_| "IGDB ne répond pas : vérifiez la connexion internet.".to_string())?;
    let status = answer.status().as_u16();
    if status == 401 {
        *TOKEN.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
    if !answer.status().is_success() {
        return Err(format!("IGDB a refusé la recherche ({status})."));
    }
    let text = answer
        .body_mut()
        .read_to_string()
        .map_err(|_| "Réponse d’IGDB illisible.".to_string())?;
    serde_json::from_str(&text).map_err(|_| "Réponse d’IGDB illisible.".to_string())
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

/// Only the very same name, or one of its other names: a wrong duration is worse than none.
fn same_game(title: &str, games: &Value) -> Vec<u64> {
    let wanted = plain(title);
    let is_it = |name: &Value| name["name"].as_str().is_some_and(|n| plain(n) == wanted);
    let found = games.as_array().map(Vec::as_slice).unwrap_or_default();
    let ids = |keep: &dyn Fn(&Value) -> bool| -> Vec<u64> {
        found.iter().filter(|g| keep(g) && !has_no_end(g)).filter_map(|g| g["id"].as_u64()).collect()
    };
    let by_name = ids(&|g| is_it(g));
    if !by_name.is_empty() {
        return by_name;
    }
    ids(&|g| g["alternative_names"].as_array().is_some_and(|all| all.iter().any(is_it)))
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

/// Page of the game on HowLongToBeat, for the browser.
pub fn howlongtobeat_page(title: &str) -> String {
    format!(
        "https://howlongtobeat.com/?q={}",
        crate::covers::url_encode(&search_text(title))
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
    fn nothing_found_is_asked_again_sooner() {
        let none = GameDuration { title: "A".into(), checked: 100, ..Default::default() };
        assert!(none.is_fresh("A", 100 + DAY));
        assert!(!none.is_fresh("A", 100 + 15 * DAY));
        assert!(!none.is_fresh("B", 100));
    }

    /// VESPER_IGDB_ID and VESPER_IGDB_SECRET: files holding the key. Nothing is saved.
    #[test]
    #[ignore = "asks IGDB about the games of this PC"]
    fn real_durations() {
        let read = |name: &str| fs::read_to_string(std::env::var(name).unwrap()).unwrap().trim().to_string();
        let account = IgdbAccount { client_id: read("VESPER_IGDB_ID"), client_secret: read("VESPER_IGDB_SECRET") };
        check(&account).unwrap();
        let persisted = crate::settings::load_state().0;
        let mut library = crate::stores::scan_all_stores(&HashMap::new(), None, &persisted.manual_games, &persisted.hidden_game_ids, &persisted.emulation);
        crate::stores::apply_custom_titles(&mut library, &persisted.custom_titles);
        for game in library.games.iter().filter(|g| !g.hidden) {
            println!("{} => {:?}", game.title, ask(&game.title, &account).map(|d| [d.main, d.extra, d.full].map(|s| s as f32 / 3600.0)));
            std::thread::sleep(Duration::from_millis(600));
        }
    }
}
