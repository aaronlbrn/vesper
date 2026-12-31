//! GeForce NOW: games the player already owns, played on a PC NVIDIA lends, in the GeForce NOW app.
//!
//! The list of games is public: no account, no key. Vesper never reads the NVIDIA account nor its plan, which stay
//! in the app. NVIDIA does not sell games: only the ones found in the player's own stores are ever shown.
//!
//! Nothing says how long this list will keep its shape, so any failure keeps the last one.

use crate::settings::{data_dir, write_atomic};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// How its games are told from the installed ones: `gfn:steam:100358911`, the store they are owned in first
pub const PREFIX: &str = "gfn:";
const LIST: &str = "https://api-prod.nvidia.com/services/gfngames/v1/gameList";
const IMAGES: &str = "https://img.nvidiagrid.net/apps/";

/// NVIDIA adds games once a week
const FRESH: u64 = 24 * 3600;
/// 750 games each, 9 pages at the end of 2026
const MAX_PAGES: usize = 40;

/// The stores Vesper reads, under the names NVIDIA gives them
const STORES: &[(&str, &[&str])] = &[
    ("steam", &["STEAM"]),
    ("epic", &["EPIC"]),
    ("gog", &["GOG"]),
    ("xbox", &["XBOX"]),
    ("ubisoft", &["UPLAY"]),
    ("ea", &["EA_APP", "ORIGIN"]),
    ("battlenet", &["BATTLENET"]),
];

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct GfnGame {
    /// The same for every store
    id: String,
    title: String,
    /// Ends of addresses, all under `IMAGES`
    cover: Option<String>,
    hero: Option<String>,
    variants: Vec<Variant>,
}

/// The game as one store sells it: this is what the app starts.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Variant {
    id: String,
    store: String,
    short_name: String,
    /// On Steam only
    steam_app: Option<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Catalogue {
    language: String,
    checked: u64,
    games: Vec<GfnGame>,
}

/// A game of the player, installed or not.
#[derive(Debug, Clone, Deserialize)]
pub struct GfnOwned {
    pub id: String,
    pub title: String,
}

/// A game of the player that GeForce NOW can start.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GfnMatch {
    pub id: String,
    pub title: String,
    pub cover: Option<String>,
    pub hero: Option<String>,
    /// Every copy of the player, in the order they were given
    pub owned: Vec<String>,
}

/// One reading at a time: two would ask for the same thing.
static READING: Mutex<()> = Mutex::new(());

fn path() -> PathBuf {
    data_dir().join("gfn.json")
}

fn load() -> Catalogue {
    fs::read_to_string(path())
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

/// The app, `None` when it is not on this PC. It says itself where it is, for its own links.
pub fn installed() -> Option<PathBuf> {
    #[cfg(windows)]
    let told = crate::stores::win_reg::read_string(
        windows::Win32::System::Registry::HKEY_CURRENT_USER,
        r"Software\Classes\GeForceNOW\Shell\Open\Command",
        "",
    )
    .and_then(|command| program_of(&command));
    #[cfg(not(windows))]
    let told: Option<PathBuf> = None;
    let usual = || {
        let local = std::env::var_os("LOCALAPPDATA")?;
        Some(PathBuf::from(local).join(r"NVIDIA Corporation\GeForceNOW\CEF\GeForceNOW.exe"))
    };
    told.filter(|exe| exe.is_file()).or_else(|| usual().filter(|exe| exe.is_file()))
}

/// `"C:\…\GeForceNOW.exe" "%1"`
fn program_of(command: &str) -> Option<PathBuf> {
    let exe = command.trim().strip_prefix('"')?.split('"').next()?;
    exe.to_ascii_lowercase().ends_with(r"\geforcenow.exe").then(|| PathBuf::from(exe))
}

/// Slow when the list must be read again: never on the main thread. Nothing is asked without the app.
pub fn games(owned: &[GfnOwned]) -> Result<Vec<GfnMatch>, String> {
    if installed().is_none() || owned.is_empty() {
        return Ok(Vec::new());
    }
    let _reading = READING.lock().unwrap_or_else(|e| e.into_inner());
    let known = load();
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let (_, _, market, language) = crate::official::locale_api_params();
    let language = locale_of(language);
    if known.language == language && !known.games.is_empty() && is_fresh(known.checked, now) {
        return Ok(matches(&known.games, owned));
    }
    let agent: ureq::Agent = crate::http::client().timeout_global(Some(Duration::from_secs(20))).build().into();
    match read_all(|after| ask(&agent, country_of(market), &language, after)) {
        Some(games) => {
            let catalogue = Catalogue { language, checked: now, games };
            if let Ok(json) = serde_json::to_string(&catalogue) {
                let _ = write_atomic(&path(), &json);
            }
            Ok(matches(&catalogue.games, owned))
        }
        // In the previous language, or a little old: better than nothing
        None if !known.games.is_empty() => Ok(matches(&known.games, owned)),
        None => Err(tr!("GeForce NOW ne répond pas. Réessayez plus tard.")),
    }
}

/// A clock set back must not keep an old list for ever.
fn is_fresh(checked: u64, now: u64) -> bool {
    checked <= now && now - checked < FRESH
}

/// `fr-fr` to `fr_FR`
fn locale_of(language: &str) -> String {
    match language.split_once('-') {
        Some((language, country)) => format!("{}_{}", language.to_lowercase(), country.to_uppercase()),
        None => language.to_string(),
    }
}

/// NVIDIA has no list for mainland China: the nearest one, in the same language
fn country_of(market: &str) -> &str {
    if market == "CN" { "HK" } else { market }
}

fn ask(agent: &ureq::Agent, country: &str, language: &str, after: &str) -> Option<String> {
    let after = if after.is_empty() { String::new() } else { format!(r#" after:"{after}""#) };
    let query = format!(
        r#"{{ apps(country:"{country}" language:"{language}"{after}) {{ pageInfo {{ endCursor hasNextPage }} items {{ id title images {{ GAME_BOX_ART HERO_IMAGE }} variants {{ id appStore shortName storeUrl }} }} }} }}"#
    );
    // The query itself, not wrapped in JSON: this is what this address expects
    let mut answer = agent.post(LIST).header("Content-Type", "application/json").send(query).ok()?;
    answer.body_mut().read_to_string().ok()
}

/// Everything or nothing: with half a list, games would come and go.
fn read_all(mut get: impl FnMut(&str) -> Option<String>) -> Option<Vec<GfnGame>> {
    let (mut games, mut seen, mut after) = (Vec::new(), HashSet::new(), String::new());
    for _ in 0..MAX_PAGES {
        let (page, next) = parse_page(&get(&after)?)?;
        games.extend(page.into_iter().filter(|g| seen.insert(g.id.clone())));
        match next {
            None => return (!games.is_empty()).then_some(games),
            Some(next) if next == after => return None,
            Some(next) => after = next,
        }
    }
    None
}

/// The games of a page, and where the next one starts.
fn parse_page(body: &str) -> Option<(Vec<GfnGame>, Option<String>)> {
    let mut answer: Value = serde_json::from_str(body).ok()?;
    let apps = answer["data"]["apps"].take();
    let games = apps["items"].as_array()?.iter().filter_map(parse_game).collect();
    let next = if apps["pageInfo"]["hasNextPage"].as_bool()? {
        let cursor = apps["pageInfo"]["endCursor"].as_str()?;
        let is_plain = !cursor.is_empty() && cursor.bytes().all(|b| b.is_ascii_alphanumeric() || b"+/=-_".contains(&b));
        Some(is_plain.then(|| cursor.to_string())?)
    } else {
        None
    };
    Some((games, next))
}

fn parse_game(item: &Value) -> Option<GfnGame> {
    let title = item["title"].as_str()?.trim();
    let variants: Vec<Variant> = item["variants"]
        .as_array()?
        .iter()
        .filter_map(|variant| {
            let store = variant["appStore"].as_str()?;
            STORES.iter().any(|(_, names)| names.contains(&store)).then_some(())?;
            Some(Variant {
                id: variant["id"].as_str()?.to_string(),
                store: store.to_string(),
                short_name: variant["shortName"].as_str().unwrap_or_default().to_string(),
                steam_app: variant["storeUrl"].as_str().and_then(steam_app),
            })
        })
        .collect();
    let image = |kind: &str| item["images"][kind].as_str()?.strip_prefix(IMAGES).filter(|end| is_image(end)).map(str::to_string);
    (!title.is_empty() && !variants.is_empty()).then(|| GfnGame {
        id: item["id"].as_str().unwrap_or_default().to_string(),
        title: title.to_string(),
        cover: image("GAME_BOX_ART"),
        hero: image("HERO_IMAGE"),
        variants,
    })
}

fn is_image(end: &str) -> bool {
    !end.is_empty() && end.bytes().all(|b| b.is_ascii_alphanumeric() || b"/._-".contains(&b))
}

/// NVIDIA makes any size of its pictures.
fn sized(end: &str, width: u32) -> Option<String> {
    is_image(end).then(|| format!("{IMAGES}{end};f=webp;w={width}"))
}

/// `https://store.steampowered.com/app/1086940?utm_source=nvidia`
fn steam_app(url: &str) -> Option<String> {
    let number: String = url.split_once("steampowered.com/app/")?.1.chars().take_while(char::is_ascii_digit).collect();
    (!number.is_empty()).then_some(number)
}

/// Stores do not write a name the same way: « PAYDAY 2 », « Cyberpunk 2077® »
fn plain(title: &str) -> String {
    title.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// The games of the player among those of GeForce NOW, once each, whatever the number of stores they own it in.
fn matches(games: &[GfnGame], owned: &[GfnOwned]) -> Vec<GfnMatch> {
    let mut by_app: HashMap<&str, (usize, usize)> = HashMap::new();
    let mut by_name: HashMap<String, Vec<usize>> = HashMap::new();
    for (place, game) in games.iter().enumerate() {
        by_name.entry(plain(&game.title)).or_default().push(place);
        for (n, variant) in game.variants.iter().enumerate() {
            if let Some(app) = &variant.steam_app {
                by_app.entry(app).or_insert((place, n));
            }
        }
    }
    let mut found: Vec<GfnMatch> = Vec::new();
    let mut places: HashMap<usize, usize> = HashMap::new();
    for copy in owned {
        let Some((store, id)) = copy.id.split_once(':') else { continue };
        let Some((_, names)) = STORES.iter().find(|(ours, _)| *ours == store) else { continue };
        let by_title = || {
            let name = Some(plain(&copy.title)).filter(|name| !name.is_empty())?;
            by_name.get(&name)?.iter().find_map(|place| {
                let sold = games[*place].variants.iter().position(|v| names.contains(&v.store.as_str()))?;
                Some((*place, sold))
            })
        };
        let steam = if store == "steam" { by_app.get(id).copied() } else { None };
        let Some((place, n)) = steam.or_else(by_title) else { continue };
        if let Some(known) = places.get(&place) {
            found[*known].owned.push(copy.id.clone());
            continue;
        }
        let game = &games[place];
        places.insert(place, found.len());
        found.push(GfnMatch {
            id: format!("{PREFIX}{store}:{}", game.variants[n].id),
            title: game.title.clone(),
            cover: game.cover.as_deref().and_then(|end| sized(end, 400)),
            hero: game.hero.as_deref().and_then(|end| sized(end, 1280)),
            owned: vec![copy.id.clone()],
        });
    }
    found
}

/// What the app needs to start a game.
#[derive(Debug, Clone, PartialEq)]
pub struct Chosen {
    pub title: String,
    game: String,
    variant: String,
    short_name: String,
}

/// A game of the last list, by the id the interface knows.
pub fn find(game_id: &str) -> Option<Chosen> {
    choose(load().games, game_id)
}

fn choose(games: Vec<GfnGame>, game_id: &str) -> Option<Chosen> {
    let (_, id) = game_id.strip_prefix(PREFIX)?.split_once(':')?;
    games.into_iter().find_map(|game| {
        let variant = game.variants.into_iter().find(|v| v.id == id)?;
        Some(Chosen { title: game.title, game: game.id, variant: variant.id, short_name: variant.short_name })
    })
}

/// The same argument as in the shortcuts the app makes. `None`: the file on this PC was changed by hand.
pub fn argument(chosen: &Chosen) -> Option<String> {
    let is_number = !chosen.variant.is_empty() && chosen.variant.bytes().all(|b| b.is_ascii_digit());
    let is_plain = |text: &str| text.bytes().all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b));
    // Often missing, and the app does without
    let short_name = Some(chosen.short_name.as_str()).filter(|name| is_plain(name)).unwrap_or_default();
    (is_number && is_plain(&chosen.game)).then(|| {
        format!(
            "--url-route=#?cmsId={}&launchSource=External&shortName={short_name}&parentGameId={}",
            chosen.variant, chosen.game
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn item(id: &str, title: &str, variants: Value) -> Value {
        json!({
            "id": id, "title": title, "variants": variants,
            "images": { "GAME_BOX_ART": format!("{IMAGES}{id}/ZZ/BOX_01.jpg"), "HERO_IMAGE": null }
        })
    }

    fn page(items: Vec<Value>, next: Option<&str>) -> String {
        json!({"data": {"apps": {"items": items, "pageInfo": {"endCursor": next.unwrap_or("Nw=="), "hasNextPage": next.is_some()}}}}).to_string()
    }

    fn catalogue() -> Vec<GfnGame> {
        let steam = |id: &str, app: u32| json!({"id": id, "appStore": "STEAM", "shortName": null, "storeUrl": format!("https://store.steampowered.com/app/{app}?utm_source=nvidia")});
        let other = |id: &str, store: &str| json!({"id": id, "appStore": store, "shortName": "short_name", "storeUrl": "https://example.com"});
        let body = page(
            vec![
                item("aaa-1", "Cyberpunk 2077®", json!([other("11", "GOG"), steam("12", 1091500), other("13", "EPIC")])),
                item("aaa-2", "PAYDAY 2", json!([steam("21", 218620)])),
                item("aaa-3", "Only at NVIDIA", json!([other("31", "NV_BUNDLE")])),
            ],
            None,
        );
        parse_page(&body).unwrap().0
    }

    fn owned(id: &str, title: &str) -> GfnOwned {
        GfnOwned { id: id.into(), title: title.into() }
    }

    fn found(copies: &[(&str, &str)]) -> Vec<(String, Vec<String>)> {
        let copies: Vec<_> = copies.iter().map(|(id, title)| owned(id, title)).collect();
        matches(&catalogue(), &copies).into_iter().map(|m| (m.id, m.owned)).collect()
    }

    #[test]
    fn a_page_gives_the_games_of_the_stores_vesper_knows() {
        let games = catalogue();
        assert_eq!(games.iter().map(|g| g.title.as_str()).collect::<Vec<_>>(), ["Cyberpunk 2077®", "PAYDAY 2"]);
        assert_eq!(games[0].cover.as_deref(), Some("aaa-1/ZZ/BOX_01.jpg"));
        assert_eq!(games[0].variants[1].steam_app.as_deref(), Some("1091500"));
        for other in ["", "<html>", "{}", r#"{"errors":[{"message":"Forbidden"}],"data":{"apps":null}}"#] {
            assert!(parse_page(other).is_none(), "{other}");
        }
    }

    #[test]
    fn a_steam_game_is_known_by_its_number_whatever_its_name() {
        assert_eq!(found(&[("steam:1091500", "サイバーパンク2077")]), [("gfn:steam:12".into(), vec!["steam:1091500".into()])]);
    }

    #[test]
    fn elsewhere_the_name_and_the_store_must_both_be_right() {
        assert_eq!(found(&[("epic:Ginger", "Cyberpunk 2077")]), [("gfn:epic:13".into(), vec!["epic:Ginger".into()])]);
        // Owned on Epic, but GeForce NOW only plays the one of Steam
        assert!(found(&[("epic:x", "PAYDAY 2")]).is_empty());
        for copy in [("manual:1", "PAYDAY 2"), ("emu-switch:1", "PAYDAY 2"), ("steam", "PAYDAY 2"), ("gog:1", "™"), ("xbox:1", "Cyberpunk 2077")] {
            assert!(found(&[copy]).is_empty(), "{copy:?}");
        }
    }

    #[test]
    fn a_game_owned_twice_is_shown_once_from_the_first_store() {
        assert_eq!(
            found(&[("gog:1", "Cyberpunk 2077"), ("steam:218620", "PAYDAY 2"), ("steam:1091500", "Cyberpunk 2077")]),
            [("gfn:gog:11".into(), vec!["gog:1".into(), "steam:1091500".into()]), ("gfn:steam:21".into(), vec!["steam:218620".into()])]
        );
    }

    #[test]
    fn a_missing_page_gives_nothing_rather_than_half_a_list() {
        let first = || page(vec![item("aaa-1", "A", json!([{"id": "1", "appStore": "STEAM"}]))], Some("NzUw"));
        let last = || page(vec![item("aaa-1", "A", json!([{"id": "1", "appStore": "STEAM"}])), item("aaa-2", "B", json!([{"id": "2", "appStore": "GOG"}]))], None);
        let all = read_all(|after| Some(if after.is_empty() { first() } else { last() })).unwrap();
        assert_eq!(all.iter().map(|g| g.title.as_str()).collect::<Vec<_>>(), ["A", "B"]);
        assert!(read_all(|after| after.is_empty().then(first)).is_none());
        // The same page for ever
        assert!(read_all(|_| Some(first())).is_none());
        assert!(read_all(|_| Some(page(vec![], None))).is_none());
        assert!(parse_page(&page(vec![], Some("\") { id }"))).is_none(), "nothing of the answer goes into the next question");
    }

    #[test]
    fn the_app_gets_the_argument_of_its_own_shortcuts() {
        let chosen = choose(catalogue(), "gfn:epic:13").unwrap();
        assert_eq!(chosen.title, "Cyberpunk 2077®");
        assert_eq!(argument(&chosen).as_deref(), Some("--url-route=#?cmsId=13&launchSource=External&shortName=short_name&parentGameId=aaa-1"));
        let steam = choose(catalogue(), "gfn:steam:12").unwrap();
        assert_eq!(argument(&steam).as_deref(), Some("--url-route=#?cmsId=12&launchSource=External&shortName=&parentGameId=aaa-1"));
        for unknown in ["gfn:steam:99", "gfn:12", "luna:12", ""] {
            assert_eq!(choose(catalogue(), unknown), None, "{unknown}");
        }
    }

    #[test]
    fn a_file_changed_by_hand_starts_nothing_else() {
        let chosen = |variant: &str, game: &str, short: &str| Chosen { title: "A".into(), game: game.into(), variant: variant.into(), short_name: short.into() };
        for (variant, game) in [("", "aaa"), ("12 --other", "aaa"), ("12&x=1", "aaa"), ("12", "aaa\" --other"), ("12", "a b")] {
            assert_eq!(argument(&chosen(variant, game, "")), None, "{variant} {game}");
        }
        assert!(argument(&chosen("12", "aaa", "a\" --other")).unwrap().contains("shortName=&"));
    }

    #[test]
    fn pictures_only_come_from_nvidia() {
        let mut game = item("aaa-1", "A", json!([{"id": "1", "appStore": "STEAM"}]));
        game["images"]["GAME_BOX_ART"] = json!("https://example.com/a.jpg");
        assert_eq!(parse_game(&game).unwrap().cover, None);
        assert_eq!(sized("a/ZZ/b.jpg", 400).as_deref(), Some("https://img.nvidiagrid.net/apps/a/ZZ/b.jpg;f=webp;w=400"));
        assert_eq!(sized("a\"><b.jpg", 400), None);
    }

    #[test]
    fn the_app_is_found_from_its_own_links() {
        let exe = r"C:\Users\Alice\AppData\Local\NVIDIA Corporation\GeForceNOW\CEF\GeForceNOW.exe";
        assert_eq!(program_of(&format!(r#""{exe}" "%1""#)), Some(PathBuf::from(exe)));
        for other in ["", r"C:\other.exe", r#""C:\Windows\System32\cmd.exe" /c GeForceNOW.exe"#] {
            assert_eq!(program_of(other), None, "{other}");
        }
    }

    #[test]
    fn languages_are_written_as_nvidia_does_and_the_list_gets_old() {
        assert_eq!(locale_of("fr-fr"), "fr_FR");
        assert!(is_fresh(1000, 1000 + FRESH - 1));
        assert!(!is_fresh(1000, 1000 + FRESH));
        assert!(!is_fresh(2000, 1000), "clock set back");
    }

    /// `cargo test -- --ignored --nocapture the_real_list_of_geforce_now`
    #[test]
    #[ignore = "asks NVIDIA; read-only"]
    fn the_real_list_of_geforce_now_is_understood() {
        let agent: ureq::Agent = crate::http::client().timeout_global(Some(Duration::from_secs(20))).build().into();
        println!("app: {:?}", installed());
        // Every language of Vesper, at the same time
        let locales = [("US", "en-us"), ("FR", "fr-fr"), ("ES", "es-es"), ("DE", "de-de"), ("IT", "it-it"), ("BR", "pt-br"), ("RU", "ru-ru"), ("JP", "ja-jp"), ("CN", "zh-cn")];
        std::thread::scope(|scope| {
            for (country, language) in locales {
                let agent = &agent;
                scope.spawn(move || {
                    let start = std::time::Instant::now();
                    let first = ask(agent, country_of(country), &locale_of(language), "").and_then(|body| parse_page(&body));
                    println!("{language}: {:?} games in the first page, {:?}", first.as_ref().map(|(g, _)| g.len()), start.elapsed());
                    assert!(first.is_some_and(|(games, next)| games.len() > 300 && next.is_some()), "{language}");
                });
            }
        });
        let start = std::time::Instant::now();
        let games = read_all(|after| ask(&agent, "FR", "fr_FR", after)).unwrap();
        let bytes = serde_json::to_string(&games).unwrap().len();
        println!("{} games in {:?}, {} KB kept", games.len(), start.elapsed(), bytes / 1024);
        let mine = matches(&games, &[owned("steam:1091500", "x"), owned("gog:1", "Baldur's Gate 3")]);
        println!("{mine:?}\n{:?}", argument(&choose(games.clone(), &mine[0].id).unwrap()));
        let library: Vec<_> = crate::stores::owned::games().into_iter().map(|g| owned(&g.id, &g.title)).collect();
        println!("{} games owned on this PC, {} on GeForce NOW", library.len(), matches(&games, &library).len());
        assert!(games.len() > 3000 && mine.len() == 2);
    }
}
