//! Games a store gives away for a while: paid games, to keep once claimed. Not the ones that are always free,
//! nor free weekends, nor add-ons.
//!
//! Epic Games and Steam are read on their own public lists: no account, no key, only a country and a language are
//! sent. Claiming happens on the page of the store: Steam forbids any program from doing it for the player.
//!
//! Nothing says how long these lists will stay as they are, so a store that fails keeps its last answer.

use crate::settings::{data_dir, write_atomic};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const EPIC_LIST: &str = "https://store-site-backend-static.ak.epicgames.com/freeGamesPromotions";
const EPIC_SITE: &str = "https://store.epicgames.com/p/";
const EPIC_BUNDLES: &str = "bundles/";
pub(crate) const STEAM: &str = "https://store.steampowered.com";
/// Games in the answer of Steam: real gifts are never that many
const STEAM_COUNT: usize = 50;

pub(crate) const FRESH: u64 = 6 * 3600;
/// A store did not answer: asked again sooner
pub(crate) const RETRY: u64 = 1800;
/// The lists take a moment to follow when a gift starts or ends
pub(crate) const LATE: u64 = 60;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FreeGame {
    /// `steam:620` as once installed; Epic: the name of its page, `epic:the-survivalists-a43bfc`
    pub id: String,
    /// `epic` or `steam`
    pub store: String,
    pub title: String,
    pub cover: Option<String>,
    /// Seconds since 1970. In the future for a gift already announced
    pub since: u64,
    pub until: Option<u64>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Catalogue {
    language: String,
    /// When to read the lists again
    next: u64,
    games: Vec<FreeGame>,
}

/// One reading at a time: two would ask for the same thing.
static READING: Mutex<()> = Mutex::new(());

fn path() -> PathBuf {
    data_dir().join("free-games.json")
}

fn load() -> Catalogue {
    fs::read_to_string(path())
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

pub(crate) fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// The gifts of this moment. Slow when the lists must be read again: never on the main thread.
pub fn games() -> Result<Vec<FreeGame>, String> {
    let _reading = READING.lock().unwrap_or_else(|e| e.into_inner());
    let known = load();
    let language = crate::official::current_language();
    let now = now();
    if known.language == language && is_fresh(known.next, now) {
        return Ok(current(known.games, now));
    }
    let agent: ureq::Agent = crate::http::client().timeout_global(Some(Duration::from_secs(20))).build().into();
    let (epic, steam) = (read_epic(&agent, now), read_steam(&agent));
    if epic.is_none() && steam.is_none() {
        let games = current(known.games, now);
        return if games.is_empty() {
            Err(tr!("Les boutiques ne répondent pas. Réessayez plus tard."))
        } else {
            Ok(games)
        };
    }
    let all_answered = epic.is_some() && steam.is_some();
    let games = merge(known.games, epic, steam);
    let catalogue = Catalogue {
        language: language.to_string(),
        next: next_reading(&games, now, all_answered),
        games,
    };
    if let Ok(json) = serde_json::to_string(&catalogue) {
        let _ = write_atomic(&path(), &json);
    }
    Ok(current(catalogue.games, now))
}

/// A clock set back must not keep an old list for ever.
pub(crate) fn is_fresh(next: u64, now: u64) -> bool {
    now < next && next - now <= FRESH + LATE
}

fn current(games: Vec<FreeGame>, now: u64) -> Vec<FreeGame> {
    games
        .into_iter()
        .filter(|g| g.since <= now && g.until.is_none_or(|until| now < until))
        .collect()
}

/// `None`: this store did not answer, what it said last stays.
fn merge(known: Vec<FreeGame>, epic: Option<Vec<FreeGame>>, steam: Option<Vec<FreeGame>>) -> Vec<FreeGame> {
    let (old_epic, old_steam): (Vec<_>, Vec<_>) = known.into_iter().partition(|g| g.store == "epic");
    let mut games = epic.unwrap_or(old_epic);
    games.extend(steam.unwrap_or(old_steam));
    games
}

/// Right after the next gift starts or ends: Epic gives another one at that very moment.
fn next_reading(games: &[FreeGame], now: u64, all_answered: bool) -> u64 {
    let usual = now + if all_answered { FRESH } else { RETRY };
    games
        .iter()
        .flat_map(|g| [Some(g.since), g.until])
        .flatten()
        .filter(|&date| date > now)
        .map(|date| date + LATE)
        .fold(usual, u64::min)
}

/* ---------- Epic Games ---------- */

fn read_epic(agent: &ureq::Agent, now: u64) -> Option<Vec<FreeGame>> {
    let (_, _, country, language) = crate::official::locale_api_params();
    let url = format!("{EPIC_LIST}?locale={language}&country={country}&allowCountries={country}");
    parse_epic(&crate::official::get_json(agent, &url).ok()?, now)
}

/// `None` when the answer is not the list.
fn parse_epic(answer: &Value, now: u64) -> Option<Vec<FreeGame>> {
    let all = answer["data"]["Catalog"]["searchStore"]["elements"].as_array()?;
    Some(all.iter().filter_map(|offer| epic_gift(offer, now)).collect())
}

fn epic_gift(offer: &Value, now: u64) -> Option<FreeGame> {
    let has_category = |name: &str| {
        offer["categories"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|c| c["path"].as_str())
            .any(|path| path.split('/').next() == Some(name))
    };
    let kind = offer["offerType"].as_str().unwrap_or_default();
    if matches!(kind, "DLC" | "ADD_ON") || has_category("addons") {
        return None;
    }
    let (since, until) = epic_dates(&offer["promotions"], now)?;
    // A mystery game has no page yet: it shows up once Epic unveils it
    let slug = epic_slug(offer)?;
    let page = if kind == "BUNDLE" || has_category("bundles") { format!("{EPIC_BUNDLES}{slug}") } else { slug };
    let title = text(&offer["title"])?;
    let image = |kinds: &[&str], size: &str| {
        let all = offer["keyImages"].as_array()?;
        kinds.iter().find_map(|kind| {
            let url = all.iter().find(|i| i["type"].as_str() == Some(kind))?["url"].as_str()?;
            epic_image(url, size)
        })
    };
    Some(FreeGame {
        id: format!("epic:{page}"),
        store: "epic".to_string(),
        cover: image(&["OfferImageTall", "DieselStoreFrontTall"], "w=600&h=800"),
        title,
        since,
        until: Some(until),
    })
}

/// The first promotion that costs nothing and is not over, started or announced.
fn epic_dates(promotions: &Value, now: u64) -> Option<(u64, u64)> {
    ["promotionalOffers", "upcomingPromotionalOffers"]
        .iter()
        .flat_map(|list| promotions[*list].as_array().into_iter().flatten())
        .flat_map(|group| group["promotionalOffers"].as_array().into_iter().flatten())
        // What is left to pay, in percent
        .filter(|p| p["discountSetting"]["discountPercentage"].as_f64() == Some(0.0))
        .filter_map(|p| {
            let date = |field: &str| p[field].as_str().map(crate::achievements::parse_date).filter(|&d| d > 0);
            Some((date("startDate")?, date("endDate")?))
        })
        .find(|&(_, until)| now < until)
}

fn epic_slug(offer: &Value) -> Option<String> {
    [
        &offer["productSlug"],
        &offer["offerMappings"][0]["pageSlug"],
        &offer["catalogNs"]["mappings"][0]["pageSlug"],
    ]
    .into_iter()
    .filter_map(|slug| slug.as_str()?.split('/').next())
    .find(|slug| is_slug(slug))
    .map(str::to_string)
}

/// Epic makes any size of its pictures: the original weighs several megabytes.
pub(crate) fn epic_image(url: &str, size: &str) -> Option<String> {
    let host = url.strip_prefix("https://")?.split('/').next()?;
    host.ends_with(".epicgames.com").then(|| {
        let plain = url.split('?').next().unwrap_or(url).replace(' ', "%20");
        format!("{plain}?{size}&quality=medium&resize=1")
    })
}

pub(crate) fn is_slug(slug: &str) -> bool {
    !slug.is_empty() && slug.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
}

pub(crate) fn text(value: &Value) -> Option<String> {
    value.as_str().map(str::trim).filter(|t| !t.is_empty()).map(str::to_string)
}

/* ---------- Steam ---------- */

fn read_steam(agent: &ureq::Agent) -> Option<Vec<FreeGame>> {
    let (language, country, _, _) = crate::official::locale_api_params();
    let search = format!(
        "{STEAM}/search/results/?maxprice=free&specials=1&infinite=1&count={STEAM_COUNT}&cc={country}&l={language}"
    );
    let found = crate::official::get_json(agent, &search).ok()?;
    let ids = steam_ids(found["results_html"].as_str()?, 100);
    if ids.is_empty() {
        return Some(Vec::new());
    }
    let items = steam_items(agent, &ids, language, country, serde_json::json!({ "include_assets": true }))?;
    Some(items.iter().filter_map(steam_gift).collect())
}

/// What Steam says of these games. `data`: the parts wanted besides their name and price.
pub(crate) fn steam_items(agent: &ureq::Agent, ids: &[u32], language: &str, country: &str, data: Value) -> Option<Vec<Value>> {
    let request = serde_json::json!({
        "ids": ids.iter().map(|id| serde_json::json!({ "appid": id })).collect::<Vec<_>>(),
        "context": { "language": language, "country_code": country },
        "data_request": data,
    });
    let url = format!(
        "https://api.steampowered.com/IStoreBrowseService/GetItems/v1?input_json={}",
        crate::covers::url_encode(&request.to_string())
    );
    let mut answer = crate::official::get_json(agent, &url).ok()?;
    match answer["response"]["store_items"].take() {
        Value::Array(items) => Some(items),
        _ => None,
    }
}

/// Games of a page of results with at least this percentage off. Steam lists what is only cheaper among the gifts too.
pub(crate) fn steam_ids(html: &str, least_off: u32) -> Vec<u32> {
    let number = |text: &str| text.split('"').next()?.parse::<u32>().ok();
    html.split("data-ds-appid=\"")
        .skip(1)
        .filter(|row| row.split("data-discount=\"").nth(1).and_then(number).is_some_and(|off| off >= least_off))
        .filter_map(number)
        .collect()
}

fn steam_gift(item: &Value) -> Option<FreeGame> {
    const GAME: u64 = 0; // 4: add-on
    let offer = &item["best_purchase_option"];
    let is_kept = offer["is_free_to_keep"].as_bool() == Some(true) || offer["discount_pct"].as_u64() == Some(100);
    if item["type"].as_u64() != Some(GAME) || !is_kept {
        return None;
    }
    let image = |names: &[&str]| crate::official::steam_asset(&item["assets"], names).map(|image| image.url);
    Some(FreeGame {
        id: format!("steam:{}", item["appid"].as_u64()?),
        store: "steam".to_string(),
        title: text(&item["name"])?,
        cover: image(&["library_capsule_2x", "library_capsule"]),
        since: 0,
        until: offer["free_to_keep_ends"]
            .as_u64()
            .or_else(|| offer["active_discounts"][0]["discount_end_date"].as_u64())
            .filter(|&date| date > 0),
    })
}

/* ---------- Page of the game ---------- */

/// Where the player claims this game. Only an address made here is ever opened.
///
/// Epic opens in the browser: in the new Epic launcher (0.134 and after), the pages of games often fail to show.
pub fn page_uri(game_id: &str, steam_app: bool) -> Result<String, String> {
    match game_id.split_once(':') {
        Some(("steam", id)) if !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) => Ok(if steam_app {
            format!("steam://store/{id}")
        } else {
            format!("{STEAM}/app/{id}")
        }),
        Some(("epic", page)) if is_slug(page.strip_prefix(EPIC_BUNDLES).unwrap_or(page)) => Ok(match page.strip_prefix(EPIC_BUNDLES) {
            Some(slug) => format!("https://store.epicgames.com/{EPIC_BUNDLES}{slug}"),
            None => format!("{EPIC_SITE}{page}"),
        }),
        _ => Err(tr!("Ce jeu ne peut pas être ouvert depuis Vesper.")),
    }
}

#[cfg(windows)]
pub fn has_steam() -> bool {
    use windows::Win32::System::Registry::HKEY_CLASSES_ROOT;
    crate::stores::win_reg::has_key(HKEY_CLASSES_ROOT, "steam")
}

#[cfg(not(windows))]
pub fn has_steam() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// 30 December 2026, 08:00 UTC
    const NOW: u64 = 1_798_617_600;

    fn promotion(start: &str, end: &str, left_to_pay: u32) -> Value {
        json!([{ "promotionalOffers": [{
            "startDate": start, "endDate": end,
            "discountSetting": { "discountType": "PERCENTAGE", "discountPercentage": left_to_pay }
        }] }])
    }

    fn offer(slug: &str) -> Value {
        json!({
            "title": "The Survivalists",
            "offerType": "OTHERS",
            "productSlug": slug,
            "categories": [{ "path": "freegames" }, { "path": "games" }],
            "keyImages": [
                { "type": "OfferImageTall", "url": "https://cdn1.epicgames.com/a/tall image.png" }
            ],
            "promotions": {
                "promotionalOffers": promotion("2026-12-29T16:00:00.000Z", "2026-12-30T16:00:00.000Z", 0),
                "upcomingPromotionalOffers": []
            }
        })
    }

    fn gift(store: &str, since: u64, until: Option<u64>) -> FreeGame {
        FreeGame { id: format!("{store}:x"), store: store.into(), title: "x".into(), since, until, ..FreeGame::default() }
    }

    #[test]
    fn a_game_epic_gives_is_read_with_its_dates() {
        let game = epic_gift(&offer("the-survivalists-a43bfc/home"), NOW).unwrap();
        assert_eq!(game.id, "epic:the-survivalists-a43bfc");
        assert_eq!((game.since, game.until), (NOW - 16 * 3600, Some(NOW + 8 * 3600)));
        assert_eq!(game.cover.unwrap(), "https://cdn1.epicgames.com/a/tall%20image.png?w=600&h=800&quality=medium&resize=1");
        assert_eq!(epic_image("https://bad.example/tall.png", "w=600"), None, "never a picture from elsewhere");
    }

    #[test]
    fn what_epic_does_not_give_is_left_out() {
        let with = |field: &str, value: Value| {
            let mut offer = offer("jeu");
            offer[field] = value;
            epic_gift(&offer, NOW)
        };
        assert!(with("title", json!("Jeu")).is_some());
        assert!(with("productSlug", json!("[]")).is_none(), "mystery game");
        assert!(with("offerType", json!("ADD_ON")).is_none());
        assert!(with("categories", json!([{ "path": "addons/durable" }])).is_none());
        assert!(with("promotions", Value::Null).is_none(), "always free");
        let ended = promotion("2026-12-20T16:00:00.000Z", "2026-12-21T16:00:00.000Z", 0);
        assert!(with("promotions", json!({ "promotionalOffers": ended })).is_none());
        let cheaper = promotion("2026-12-29T16:00:00.000Z", "2026-12-31T16:00:00.000Z", 50);
        assert!(with("promotions", json!({ "promotionalOffers": cheaper })).is_none());
        assert!(parse_epic(&json!({ "errors": [] }), NOW).is_none(), "not the list");
    }

    #[test]
    fn an_announced_game_waits_for_its_day() {
        let mut soon = offer("jeu");
        soon["promotions"] = json!({
            "promotionalOffers": [],
            "upcomingPromotionalOffers": promotion("2026-12-30T16:00:00.000Z", "2026-12-31T16:00:00.000Z", 0)
        });
        let game = epic_gift(&soon, NOW).unwrap();
        assert!(current(vec![game.clone()], NOW).is_empty());
        assert_eq!(current(vec![game], NOW + 8 * 3600).len(), 1);
    }

    #[test]
    fn steam_gives_only_whole_games_that_cost_nothing() {
        let row = |id: &str, off: u32| format!(r#"<a href="x" data-ds-appid="{id}" class="y"><div data-discount="{off}"></div></a>"#);
        let page = [row("24010", 80), row("620", 100), row("1,2", 100)].concat();
        assert_eq!(steam_ids(&page, 100), [620]);
        assert_eq!(steam_ids(&page, 80), [24010, 620]);
        assert_eq!(steam_ids(&page, 81), [620]);

        let item = |kind: u32, offer: Value| json!({
            "appid": 620, "type": kind, "name": "Portal 2", "best_purchase_option": offer,
            "assets": { "asset_url_format": "steam/apps/620/${FILENAME}?t=1", "library_capsule": "a/library_capsule.jpg" }
        });
        let free = json!({ "discount_pct": 100, "is_free_to_keep": true, "free_to_keep_ends": NOW + 60 });
        let game = steam_gift(&item(0, free.clone())).unwrap();
        assert_eq!((game.id.as_str(), game.until), ("steam:620", Some(NOW + 60)));
        assert!(game.cover.unwrap().ends_with("/steam/apps/620/a/library_capsule.jpg?t=1"));
        assert!(steam_gift(&item(4, free)).is_none(), "add-on");
        assert!(steam_gift(&item(0, json!({ "discount_pct": 80 }))).is_none());
        assert!(steam_gift(&item(0, Value::Null)).is_none(), "always free");
    }

    #[test]
    fn a_silent_store_keeps_its_last_gifts() {
        let known = || vec![gift("epic", 0, None), gift("steam", 0, None)];
        let stores = |games: Vec<FreeGame>| games.into_iter().map(|g| g.store).collect::<Vec<_>>();
        assert_eq!(stores(merge(known(), Some(vec![]), None)), ["steam"]);
        assert_eq!(stores(merge(known(), None, Some(vec![]))), ["epic"]);
    }

    #[test]
    fn the_lists_are_read_again_when_a_gift_changes() {
        let ends = |after: u64| [gift("epic", 0, Some(NOW + after))];
        assert_eq!(next_reading(&[], NOW, true), NOW + FRESH);
        assert_eq!(next_reading(&[], NOW, false), NOW + RETRY);
        assert_eq!(next_reading(&ends(3600), NOW, true), NOW + 3600 + LATE);
        assert_eq!(next_reading(&ends(9 * 3600), NOW, true), NOW + FRESH);
        assert_eq!(next_reading(&[gift("epic", NOW + 600, None)], NOW, true), NOW + 600 + LATE);
        assert!(is_fresh(NOW + FRESH, NOW) && !is_fresh(NOW, NOW));
        assert!(!is_fresh(NOW + 10 * FRESH, NOW), "clock set back");
    }

    #[test]
    fn only_pages_of_the_stores_are_opened() {
        let page = |id: &str| page_uri(id, true).ok();
        assert_eq!(page("steam:620").unwrap(), "steam://store/620");
        assert_eq!(page_uri("steam:620", false).unwrap(), "https://store.steampowered.com/app/620");
        assert_eq!(page("epic:the-survivalists-a43bfc").unwrap(), "https://store.epicgames.com/p/the-survivalists-a43bfc");
        assert_eq!(page("epic:bundles/two-games").unwrap(), "https://store.epicgames.com/bundles/two-games");
        for bad in ["steam:", "steam:6/../x", "epic:", "epic:a/b", "epic:../x", "epic:bundles/", "epic:a?b", "gog:1", "620"] {
            assert!(page(bad).is_none(), "{bad}");
        }
    }

    #[test]
    #[ignore = "asks the real stores; read-only"]
    fn the_real_gifts() {
        let agent: ureq::Agent = crate::http::client().timeout_global(Some(Duration::from_secs(20))).build().into();
        for language in ["fr", "en", "zh"] {
            crate::official::set_language(language);
            println!("{language}\n Epic: {:#?}\n Steam: {:#?}", read_epic(&agent, now()).unwrap(), read_steam(&agent).unwrap());
        }
    }
}
