//! Game Pass catalogue: the PC games of the subscription, those that just came and those about to leave.
//!
//! Only for a subscriber: the plan is read in what the Xbox app keeps on this PC. No account, no key, and
//! nothing of its sign-in is touched.
//!
//! The games come from the public lists the Xbox site and app use: only a country and a language are sent.
//! Nothing says how long these lists will stay as they are, so any failure keeps the last answer.

use crate::settings::{data_dir, write_atomic};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const CATALOG: &str = "https://catalog.gamepass.com";
const PC: &str = "fdd9e2a7-0fee-49f6-ad69-4354098401ff";
/// EA Play, part of PC Game Pass and Ultimate
const EA_PLAY: &str = "1d33fbb9-b895-4732-a8ca-a55c8b99fa2c";
pub(crate) const PREMIUM: &str = "09a72c0d-c466-426a-9580-b78955d8173a";
pub(crate) const ESSENTIAL: &str = "34031711-5a70-4196-bab7-45757dc2294e";
const NEW: &str = "3fdd7f57-7092-4b65-bd40-5a9dac1b2b84";
const LEAVING: &str = "cc7fc951-d00f-410e-9e02-5e4628e04163";

/// The lists change a few times a month
const FRESH: u64 = 12 * 3600;
const BATCH: usize = 200;
const MAX_GENRES: usize = 2;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PassGame {
    /// Microsoft Store product, `9P2S2QVRB97N`
    pub id: String,
    /// Package identity, the end of the id once installed: `xbox:39EA002F.LOMDF`
    pub package: String,
    pub title: String,
    pub cover: Option<String>,
    pub hero: Option<String>,
    pub description: Option<String>,
    pub genres: Vec<String>,
    pub developer: Option<String>,
    pub year: Option<u32>,
    pub pegi: Option<String>,
    pub local_coop: bool,
    pub size: u64,
    /// `pc`, `ultimate`, `premium`, `essential`
    pub plans: Vec<String>,
    pub is_new: bool,
    pub is_leaving: bool,
    /// ISO dates, only for the two lists above
    pub since: Option<String>,
    pub until: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Catalogue {
    language: String,
    checked: u64,
    games: Vec<PassGame>,
}

#[derive(Debug, Default)]
struct Lists {
    pc: Vec<String>,
    ea_play: Vec<String>,
    premium: HashSet<String>,
    essential: HashSet<String>,
    new: Vec<String>,
    leaving: Vec<String>,
}

/// What the Xbox app remembers between two starts
const XBOX_APP_DATA: &str = r"Packages\Microsoft.GamingApp_8wekyb3d8bbwe\LocalState";
const XBOX_APP_CACHE: &str = "AsyncCache.db";
/// Store products of the plans with PC games, the widest first
const PLANS: [(&str, &str); 4] = [
    ("CFQ7TTC0KHS0", "ultimate"),
    ("CFQ7TTC0KGQ8", "pc"),
    ("CFQ7TTC0P85B", "premium"),
    ("CFQ7TTC0K5DJ", "essential"),
];

/// Date of the file, and what it says of each product
static ENTITLEMENTS: Mutex<Option<(SystemTime, Value)>> = Mutex::new(None);

/// Plan of the player signed in to the Xbox app. `None` without a subscription, or without the app.
pub fn plan() -> Option<&'static str> {
    let folder = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join(XBOX_APP_DATA);
    let changed = fs::metadata(folder.join(XBOX_APP_CACHE)).and_then(|m| m.modified()).ok()?;
    let mut known = ENTITLEMENTS.lock().unwrap_or_else(|e| e.into_inner());
    if known.as_ref().is_none_or(|(date, _)| *date != changed) {
        // Busy with its own file: the last answer stays
        if let Some(entitlements) = read_entitlements(&folder) {
            *known = Some((changed, entitlements));
        }
    }
    active_plan(&known.as_ref()?.1, now())
}

fn read_entitlements(folder: &Path) -> Option<Value> {
    let copy = crate::stores::TempSqliteCopy::open(folder, XBOX_APP_CACHE)?;
    let raw = copy.conn()?.query_row(
        "SELECT value FROM AsyncCache WHERE scope = 'entitlement_data' ORDER BY scopeVersion DESC LIMIT 1",
        [],
        |row| row.get::<_, String>(0),
    );
    match raw {
        Ok(raw) => serde_json::from_str(&raw).ok(),
        // Nobody signed in, or signed out
        Err(rusqlite::Error::QueryReturnedNoRows) => Some(Value::Null),
        Err(_) => None,
    }
}

/// An ended subscription stays « Active » there: only its date tells. One that renews itself goes on,
/// even if the Xbox app was not opened since.
fn active_plan(entitlements: &Value, now: u64) -> Option<&'static str> {
    PLANS.iter().find_map(|(product, plan)| {
        let pass = &entitlements[*product]["data"];
        let is_active = pass["status"].as_str().is_some_and(|s| s.eq_ignore_ascii_case("active"));
        let goes_on = pass["autoRenew"].as_bool() == Some(true)
            || pass["endDateUtc"].as_str().is_some_and(|end| crate::achievements::parse_date(end) > now);
        (is_active && goes_on).then_some(*plan)
    })
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// One reading at a time: two would ask for the same thing.
static READING: Mutex<()> = Mutex::new(());

fn load(file: &str) -> Catalogue {
    fs::read_to_string(data_dir().join(file))
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

/// Slow when the lists must be read again: never on the main thread.
pub fn games() -> Result<Vec<PassGame>, String> {
    let _reading = READING.lock().unwrap_or_else(|e| e.into_inner());
    kept("game-pass.json", read_catalogue).ok_or_else(|| tr!("Le catalogue du Game Pass ne répond pas. Réessayez plus tard."))
}

/// The list of this file while it is recent, or a new one. When `read` fails, the last one stays.
pub(crate) fn kept(file: &str, read: impl FnOnce() -> Option<Vec<PassGame>>) -> Option<Vec<PassGame>> {
    let known = load(file);
    let now = now();
    let language = crate::official::current_language();
    if known.language == language && !known.games.is_empty() && is_fresh(known.checked, now) {
        return Some(known.games);
    }
    match read() {
        Some(games) => {
            let catalogue = Catalogue { language: language.to_string(), checked: now, games };
            if let Ok(json) = serde_json::to_string(&catalogue) {
                let _ = write_atomic(&data_dir().join(file), &json);
            }
            Some(catalogue.games)
        }
        // In the previous language, or a little old: better than nothing
        None => (!known.games.is_empty()).then_some(known.games),
    }
}

/// What the last reading of this file gave, whatever its age.
pub(crate) fn last_known(file: &str) -> Vec<PassGame> {
    load(file).games
}

/// A clock set back must not keep an old list for ever.
fn is_fresh(checked: u64, now: u64) -> bool {
    checked <= now && now - checked < FRESH
}

/// The public lists of the Xbox site, for the country and the language of Vesper.
pub(crate) struct Lookup {
    agent: ureq::Agent,
    market: &'static str,
    language: &'static str,
}

impl Lookup {
    pub(crate) fn new() -> Self {
        let agent = crate::http::client().timeout_global(Some(Duration::from_secs(20))).build().into();
        let (_, _, market, language) = crate::official::locale_api_params();
        Self { agent, market, language }
    }

    /// `None` when it does not answer. A list with no game is an answer: not offered in this country.
    pub(crate) fn list(&self, id: &str) -> Option<Vec<String>> {
        let url = format!("{CATALOG}/sigls/v2?id={id}&language={}&market={}", self.language, self.market);
        let answer = crate::official::get_json(&self.agent, &url).ok()?;
        answer.as_array().is_some_and(|lines| !lines.is_empty()).then(|| ids_of(&answer))
    }

    /// Everything or nothing: half a catalogue would pass for games that left.
    pub(crate) fn products(&self, ids: &[String], detail: &str) -> Option<HashMap<String, Value>> {
        let mut all = HashMap::new();
        for batch in ids.chunks(BATCH) {
            let url = format!("{CATALOG}/v3/products?market={}&language={}&hydration={detail}", self.market, self.language);
            let mut answer = self
                .agent
                .post(&url)
                .header("Content-Type", "application/json")
                .header("ms-cv", "0")
                .header("calling-app-name", "Vesper")
                .header("calling-app-version", env!("CARGO_PKG_VERSION"))
                .send(serde_json::json!({ "Products": batch }).to_string())
                .ok()?;
            let body = answer.body_mut().read_to_string().ok()?;
            all.extend(by_id(serde_json::from_str::<Value>(&body).ok()?["Products"].take()));
        }
        Some(all)
    }
}

fn read_catalogue() -> Option<Vec<PassGame>> {
    let mut xbox = Lookup::new();
    // Game Pass is not sold in mainland China: the nearest list, in the same language
    if xbox.market == "CN" {
        xbox.market = "HK";
    }
    let set = |id: &str| -> HashSet<String> { xbox.list(id).unwrap_or_default().into_iter().collect() };
    let lists = Lists {
        pc: xbox.list(PC).filter(|ids| !ids.is_empty())?,
        ea_play: xbox.list(EA_PLAY).unwrap_or_default(),
        premium: set(PREMIUM),
        essential: set(ESSENTIAL),
        new: xbox.list(NEW).unwrap_or_default(),
        leaving: xbox.list(LEAVING).unwrap_or_default(),
    };
    let details = xbox.products(&lists.all(), "PCLowAmber0")?;
    let dated: Vec<String> = lists.new.iter().chain(&lists.leaving).cloned().collect();
    let dates = xbox.products(&dated, "MobileLowAmber0").unwrap_or_default();
    let games = build(&lists, &details, &dates);
    (!games.is_empty()).then_some(games)
}

/// The first line of a list describes it, the others are products.
fn ids_of(answer: &Value) -> Vec<String> {
    answer
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|line| line["id"].as_str())
        .filter(|id| is_product_id(id))
        .map(str::to_string)
        .collect()
}

pub(crate) fn is_product_id(id: &str) -> bool {
    (8..=16).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn by_id(products: Value) -> HashMap<String, Value> {
    match products {
        Value::Object(map) => map.into_iter().collect(),
        _ => HashMap::new(),
    }
}

impl Lists {
    fn all(&self) -> Vec<String> {
        let mut seen = HashSet::new();
        self.pc
            .iter()
            .chain(&self.ea_play)
            .filter(|id| seen.insert(*id))
            .cloned()
            .collect()
    }

    fn plans(&self, id: &str) -> Vec<String> {
        [
            ("essential", self.essential.contains(id)),
            ("premium", self.premium.contains(id)),
            ("pc", true),
            ("ultimate", true),
        ]
        .into_iter()
        .filter(|(_, included)| *included)
        .map(|(plan, _)| plan.to_string())
        .collect()
    }
}

fn build(
    lists: &Lists,
    details: &HashMap<String, Value>,
    dates: &HashMap<String, Value>,
) -> Vec<PassGame> {
    lists
        .all()
        .iter()
        .filter_map(|id| {
            let mut game = parse_product(id, details.get(id)?)?;
            game.plans = lists.plans(id);
            game.is_new = lists.new.contains(id);
            game.is_leaving = lists.leaving.contains(id);
            let passes = || {
                dates
                    .get(id)
                    .and_then(|product| product["passDataByProductId"].as_object())
                    .into_iter()
                    .flat_map(|passes| passes.values())
            };
            // ISO dates sort like text
            let date = |field: &'static str| passes().filter_map(move |pass| pass[field].as_str());
            if game.is_new {
                game.since = date("entryDateUtc").max().map(str::to_string);
            }
            if game.is_leaving {
                game.until = date("exitDateUtc").min().map(str::to_string);
            }
            Some(game)
        })
        .collect()
}

fn text(value: &Value) -> Option<String> {
    value
        .as_str()
        .map(|t| t.replace('\u{a0}', " ").trim().to_string())
        .filter(|t| !t.is_empty())
}

/// `None` for add-ons and for what only a console plays.
fn parse_product(id: &str, product: &Value) -> Option<PassGame> {
    let on_pc = product["availablePlatforms"]
        .as_array()
        .is_some_and(|all| all.iter().any(|p| p.as_str() == Some("PC")));
    on_pc.then(|| parse_game(id, product))?
}

/// The same, whatever plays it.
pub(crate) fn parse_game(id: &str, product: &Value) -> Option<PassGame> {
    if product["productKind"].as_str() != Some("GAME") {
        return None;
    }
    let image = |purposes: &[&str], size: &str| {
        let all = product["artwork"].as_array()?;
        purposes.iter().find_map(|purpose| {
            let uri = all.iter().find(|i| i["purpose"].as_str() == Some(purpose))?["uri"].as_str()?;
            uri.starts_with("https://").then(|| format!("{uri}?{size}&format=jpg"))
        })
    };
    let package = product["alternateIds"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|other| other["idType"].as_str() == Some("PACKAGEFAMILYNAME"))
        .and_then(|other| other["id"].as_str()?.rsplit_once('_'))
        .map(|(package, _publisher)| package.to_string())
        .unwrap_or_default();
    Some(PassGame {
        id: id.to_string(),
        package,
        title: plain_title(&text(&product["title"])?),
        cover: image(&["POSTER", "BOXART"], "w=600&h=900&q=85"),
        hero: image(&["SUPERHEROART", "TITLEDHEROART"], "w=1920&q=85"),
        description: text(&product["shortDescription"])
            .as_deref()
            .and_then(crate::official::shorten),
        genres: product["categories"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(text)
            .take(MAX_GENRES)
            .collect(),
        developer: text(&product["developer"]).or_else(|| text(&product["publisher"])),
        year: product["releaseDate"]
            .as_str()
            .and_then(crate::official::year_in),
        pegi: product["contentRating"]["ratingId"]
            .as_str()
            .and_then(|rating| rating.strip_prefix("PEGI:"))
            .map(|age| age.trim_end_matches('P').to_string())
            .filter(|age| matches!(age.as_str(), "3" | "7" | "12" | "16" | "18" | "!")),
        local_coop: product["capabilities"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|c| matches!(c["name"].as_str(), Some("XblLocalCoop" | "CoopSupportLocal"))),
        size: product["maxDownloadSizeInBytes"].as_u64().unwrap_or(0),
        ..PassGame::default()
    })
}

/// « Fallout 76 (PC) » : every game here is one for this PC.
fn plain_title(title: &str) -> String {
    ["(PC)", "(Windows)"]
        .iter()
        .find_map(|end| title.strip_suffix(end))
        .unwrap_or(title)
        .trim()
        .to_string()
}

/// Page of the game in the Xbox app, or in the Microsoft Store when the app is not there.
pub fn page_uri(id: &str, xbox_app: bool) -> Result<String, String> {
    if !is_product_id(id) {
        return Err(tr!("Ce jeu ne peut pas être ouvert depuis Vesper."));
    }
    Ok(if xbox_app {
        format!("msxbox://game/?productId={id}")
    } else {
        format!("ms-windows-store://pdp/?ProductId={id}")
    })
}

#[cfg(windows)]
pub fn has_xbox_app() -> bool {
    use windows::Win32::System::Registry::HKEY_CLASSES_ROOT;
    crate::stores::win_reg::has_key(HKEY_CLASSES_ROOT, "msxbox")
}

#[cfg(not(windows))]
pub fn has_xbox_app() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn product(title: &str) -> Value {
        json!({
            "productKind": "GAME",
            "title": title,
            "shortDescription": "Un jeu de rôle.",
            "alternateIds": [
                {"idType": "XBOXTITLEID", "id": "2028645063"},
                {"idType": "PACKAGEFAMILYNAME", "id": "39EA002F.LOMDF_n746a19ndrrjg"}
            ],
            "contentRating": {"ratingBoardName": "PEGI", "ratingId": "PEGI:16P"},
            "developer": "SQUARE ENIX",
            "categories": ["Jeux\u{a0}de rôles", "Action", "Classiques"],
            "capabilities": [{"name": "XblLocalCoop"}],
            "artwork": [
                {"uri": "http://bad.example/x", "purpose": "SUPERHEROART"},
                {"uri": "https://store-images.s-microsoft.com/image/p", "purpose": "POSTER"},
                {"uri": "https://store-images.s-microsoft.com/image/t", "purpose": "TITLEDHEROART"}
            ],
            "releaseDate": "2024-09-26T11:00:00Z",
            "availablePlatforms": ["XboxSeriesX", "PC"],
            "maxDownloadSizeInBytes": 10_000_027_648u64
        })
    }

    #[test]
    fn the_plan_is_the_one_still_paid_for() {
        let at = crate::achievements::parse_date("2026-12-22T00:00:00");
        let pass = |end: &str, renews: bool| json!({"type": 2, "data": {"status": "Active", "endDateUtc": end, "autoRenew": renews}});
        let plan = |entitlements: Value| active_plan(&entitlements, at);
        assert_eq!(plan(json!({"CFQ7TTC0KGQ8": pass("2027-01-10T00:00:00", false)})), Some("pc"));
        assert_eq!(plan(json!({"CFQ7TTC0KGQ8": pass("2026-12-10T00:00:00", true)})), Some("pc"), "renewed since");
        assert_eq!(plan(json!({"CFQ7TTC0KGQ8": pass("2024-10-15T00:00:00", false)})), None, "over");
        assert_eq!(
            plan(json!({"CFQ7TTC0K5DJ": pass("2027-01-10T00:00:00", true), "CFQ7TTC0KHS0": pass("2027-01-10T00:00:00", true)})),
            Some("ultimate")
        );
        let mut stopped = pass("2027-01-10T00:00:00", true);
        stopped["data"]["status"] = json!("Suspended");
        assert_eq!(plan(json!({"CFQ7TTC0KHS0": stopped})), None);
        assert_eq!(plan(json!({"CFQ7TTC0KHS0": {"type": 2, "data": null}})), None);
        assert_eq!(plan(Value::Null), None);
    }

    #[test]
    fn the_cache_of_the_xbox_app_is_read() {
        let dir = std::env::temp_dir().join(format!("vesper-xbox-cache-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let db = rusqlite::Connection::open(dir.join(XBOX_APP_CACHE)).unwrap();
        db.execute_batch(
            "CREATE TABLE AsyncCache(scope TEXT NOT NULL, scopeVersion INTEGER NOT NULL, key TEXT NOT NULL, value TEXT NOT NULL, PRIMARY KEY(scope, scopeVersion, key));",
        )
        .unwrap();
        assert_eq!(read_entitlements(&dir), Some(Value::Null), "signed out");
        db.execute(
            "INSERT INTO AsyncCache VALUES('entitlement_data', 1, 'default', ?1)",
            [r#"{"CFQ7TTC0KHS0":{"type":2,"data":null}}"#],
        )
        .unwrap();
        assert!(read_entitlements(&dir).unwrap()["CFQ7TTC0KHS0"]["data"].is_null());
        drop(db);
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(read_entitlements(&dir), None);
    }

    #[test]
    #[ignore = "reads the Xbox app of this PC"]
    fn the_real_plan() {
        println!("app: {}, plan: {:?}", has_xbox_app(), plan());
    }

    #[test]
    fn a_product_becomes_a_game_and_the_rest_is_left_out() {
        let game = parse_product("9P2S2QVRB97N", &product("Legend of Mana (PC)")).unwrap();
        assert_eq!(game.title, "Legend of Mana");
        assert_eq!(game.package, "39EA002F.LOMDF");
        assert_eq!(game.genres, ["Jeux de rôles", "Action"]);
        assert_eq!(game.pegi.as_deref(), Some("16"));
        assert_eq!(game.year, Some(2024));
        assert_eq!(game.size, 10_000_027_648);
        assert!(game.local_coop);
        assert!(game.cover.unwrap().starts_with("https://store-images.s-microsoft.com/image/p?w=600"));
        assert!(game.hero.unwrap().contains("/image/t?"), "never an address without https");

        let mut addon = product("Shattered Space");
        addon["productKind"] = json!("DURABLE");
        assert!(parse_product("9N77PDNB7CWZ", &addon).is_none());
        let mut console = product("Enlisted Xbox One");
        console["availablePlatforms"] = json!(["XboxOne"]);
        assert!(parse_product("9N77PDNB7CWZ", &console).is_none());
        assert!(parse_product("9N77PDNB7CWZ", &json!({"productKind": "GAME"})).is_none());
    }

    #[test]
    fn plans_and_dates_come_from_the_lists() {
        let id = |n: u8| format!("9AAAAAAAAAA{n}");
        let lists = Lists {
            pc: vec![id(1), id(2), id(3)],
            ea_play: vec![id(3), id(4)],
            premium: [id(1)].into(),
            essential: [id(1)].into(),
            new: vec![id(2)],
            leaving: vec![id(1), id(3)],
        };
        let details: HashMap<String, Value> =
            (1..=4).map(|n| (id(n), product(&format!("Jeu {n}")))).collect();
        let dates = HashMap::from([
            (id(1), json!({"passDataByProductId": {
                "A": {"entryDateUtc": "2024-01-01T00:00:00+00:00", "exitDateUtc": "2027-01-15T10:00:00+00:00"},
                "B": {"entryDateUtc": "2024-01-01T00:00:00+00:00", "exitDateUtc": "2027-01-01T10:00:00+00:00"}
            }})),
            (id(2), json!({"passDataByProductId": {
                "A": {"entryDateUtc": "2026-12-15T17:00:00+00:00", "exitDateUtc": null}
            }})),
        ]);
        let games = build(&lists, &details, &dates);
        assert_eq!(games.len(), 4, "one line for a game of two lists");
        assert_eq!(games[0].plans, ["essential", "premium", "pc", "ultimate"]);
        assert_eq!(games[0].until.as_deref(), Some("2027-01-01T10:00:00+00:00"), "the first to end");
        assert_eq!(games[0].since, None);
        assert_eq!(games[1].plans, ["pc", "ultimate"]);
        assert_eq!(games[1].since.as_deref(), Some("2026-12-15T17:00:00+00:00"));
        assert!(games[1].is_new && !games[1].is_leaving);
        assert!(games[2].is_leaving && games[2].until.is_none(), "leaving, without a known date");
    }

    #[test]
    fn a_list_gives_only_product_numbers() {
        let answer = json!([
            {"siglId": PC, "title": "Tous les jeux PC"},
            {"id": "9P2S2QVRB97N"}, {"id": "../../x"}, {"id": 12}, {"id": "9NBLGGH537BL&a=b"}
        ]);
        assert_eq!(ids_of(&answer), ["9P2S2QVRB97N"]);
        assert!(ids_of(&json!({"error": 1})).is_empty());
    }

    #[test]
    fn the_page_opens_in_the_app_or_in_the_store() {
        assert_eq!(page_uri("9P2S2QVRB97N", true).unwrap(), "msxbox://game/?productId=9P2S2QVRB97N");
        assert_eq!(page_uri("9P2S2QVRB97N", false).unwrap(), "ms-windows-store://pdp/?ProductId=9P2S2QVRB97N");
        for bad in ["", "9P2S", "9P2S2QVRB97N&x=1", "9P2S2QVRB97N/..", "steam:620"] {
            assert!(page_uri(bad, true).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_list_is_read_again_twice_a_day() {
        assert!(is_fresh(1_000, 1_000 + FRESH - 1));
        assert!(!is_fresh(1_000, 1_000 + FRESH));
        assert!(!is_fresh(5_000, 1_000), "clock set back");
    }

    #[test]
    #[ignore = "asks Microsoft"]
    fn the_real_lists_answer() {
        let games = read_catalogue().expect("catalogue");
        let count = |test: fn(&PassGame) -> bool| games.iter().filter(|g| test(g)).count();
        println!(
            "{} games, {} new ({} dated), {} leaving ({} dated), {} without cover, {} premium, {} essential",
            games.len(),
            count(|g| g.is_new),
            count(|g| g.since.is_some()),
            count(|g| g.is_leaving),
            count(|g| g.until.is_some()),
            count(|g| g.cover.is_none()),
            count(|g| g.plans.iter().any(|p| p == "premium")),
            count(|g| g.plans.iter().any(|p| p == "essential")),
        );
        assert!(games.len() > 200);
        if let Some(out) = std::env::var_os("GAMEPASS_OUT") {
            fs::write(out, serde_json::to_string(&games).unwrap()).unwrap();
        }
    }
}
