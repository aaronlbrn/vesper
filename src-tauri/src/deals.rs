//! Games on sale on Steam, GOG and Epic Games, at the price of the player's country.
//!
//! Steam and GOG are read on their own public lists, well liked games only. Epic Games has no such list: its best sellers
//! come from egdata.app through playvesper.app, which keeps the key egdata asks for, and nobody rates them there. No
//! account, no key here, only a country and a language are sent. Buying happens on the page of the store.
//!
//! Nothing says how long these lists will stay as they are, so a store that fails keeps its last answer.

use crate::free_games::{epic_image, has_steam, is_fresh, is_slug, now, page_uri, steam_ids, steam_items, text, FRESH, LATE, RETRY, STEAM};
use crate::settings::{data_dir, write_atomic};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

pub(crate) const GOG_LIST: &str = "https://catalog.gog.com/v1/catalog";
/// What GOG knows of a game, in every store
const GOG_GAMES: &str = "https://gamesdb.gog.com/platforms/gog/external_releases";
const GOG_PAGE: &str = "https://www.gog.com/game/";
/// Its code is with the website
pub(crate) const EPIC_LIST: &str = "https://playvesper.app/api/epic-deals";
/// Best sellers read in each store. Steam refuses more than 100 at once
const COUNT: usize = 100;
/// Below, it is not worth a card
const LEAST_OFF: u32 = 10;
/// Percentage of players who recommend the game, and how many must have said so
const LEAST_LIKED: u64 = 70;
const LEAST_REVIEWS: u64 = 50;

/// The shelves of the shop: the number of the tag on Steam. GOG uses these very names, and has none for "coop"
const GENRES: [(&str, u64); 7] =
    [("action", 19), ("adventure", 21), ("rpg", 122), ("strategy", 9), ("simulation", 599), ("horror", 1667), ("coop", 1685)];

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Deal {
    /// `steam:620` or `gog:1207658924`, as once installed; Epic: the name of its page, `epic:alan-wake-2`
    pub id: String,
    /// `steam`, `gog` or `epic`
    pub store: String,
    pub title: String,
    /// Wide picture with the name of the game on it, for its card
    pub card: Option<String>,
    /// Wider still and without the name, behind everything
    pub hero: Option<String>,
    /// In hundredths, even for a currency that has none
    pub price: u64,
    pub full_price: u64,
    /// Percentage taken off
    pub off: u32,
    /// The law of some countries asks Steam to show neither the percentage nor the price before
    pub discreet: bool,
    /// Players who recommend it, out of 100. 0: unknown, as on Epic
    pub liked: u32,
    pub until: Option<u64>,
    pub about: Option<String>,
    /// Among GENRES
    pub genres: Vec<String>,
    /// Name of its page on GOG
    pub page: String,
}

/// Best sellers first, store after store.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Deals {
    /// `EUR`. All the prices are in this one
    pub currency: String,
    pub list: Vec<Deal>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Catalogue {
    language: String,
    country: String,
    /// When to read the lists again
    next: u64,
    deals: Deals,
}

/// One reading at a time: two would ask for the same thing.
static READING: Mutex<()> = Mutex::new(());

fn path() -> PathBuf {
    data_dir().join("deals.json")
}

fn load() -> Catalogue {
    fs::read_to_string(path())
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

/// The deals of this moment. Slow when the lists must be read again: never on the main thread.
pub fn deals() -> Result<Deals, String> {
    let _reading = READING.lock().unwrap_or_else(|e| e.into_inner());
    let known = load();
    let language = crate::official::current_language();
    let country = country();
    let now = now();
    let same_place = known.language == language && known.country == country;
    if same_place && is_fresh(known.next, now) {
        return Ok(current(known.deals, now));
    }
    // Prices of another country are of no use
    let known = if same_place { known.deals } else { Deals::default() };
    let agent: ureq::Agent = crate::http::client().timeout_global(Some(Duration::from_secs(20))).build().into();
    let (steam, gog, epic) = std::thread::scope(|scope| {
        let epic = scope.spawn(|| read_epic(&agent, EPIC_LIST, &country, language));
        let steam = read_steam(&agent, &country);
        let currency = steam.as_ref().map_or(known.currency.as_str(), |s| s.currency.as_str());
        let gog = read_gog(&agent, &country, currency);
        (steam, gog, epic.join().ok().flatten())
    });
    let stores = [("steam", steam), ("gog", gog), ("epic", epic)];
    let answers = stores.iter().filter(|(_, answer)| answer.is_some()).count();
    if answers == 0 {
        let deals = current(known, now);
        return if deals.list.is_empty() {
            Err(tr!("Les boutiques ne répondent pas. Réessayez plus tard."))
        } else {
            Ok(deals)
        };
    }
    let all_answered = answers == stores.len();
    let deals = merge(known, stores);
    let catalogue = Catalogue {
        language: language.to_string(),
        country,
        next: next_reading(&deals.list, now, all_answered),
        deals,
    };
    if let Ok(json) = serde_json::to_string(&catalogue) {
        let _ = write_atomic(&path(), &json);
    }
    Ok(current(catalogue.deals, now))
}

/// The last lists read, with their country and language. Asks nothing.
pub(crate) fn known_deals() -> (Deals, String, String) {
    let known = load();
    (known.deals, known.country, known.language)
}

fn current(mut deals: Deals, now: u64) -> Deals {
    deals.list.retain(|d| d.until.is_none_or(|until| now < until));
    deals
}

/// `None`: this store did not answer, what it said last stays. Prices in two currencies could not be compared: those of
/// the first store are kept.
fn merge(known: Deals, stores: [(&str, Option<Deals>); 3]) -> Deals {
    let mut all = Deals::default();
    for (store, answer) in stores {
        let deals = answer.unwrap_or_else(|| Deals {
            currency: known.currency.clone(),
            list: known.list.iter().filter(|d| d.store == store).cloned().collect(),
        });
        if all.list.is_empty() {
            all = deals;
        } else if all.currency == deals.currency {
            all.list.extend(deals.list);
        }
    }
    all
}

/// Right after the first one ends: most sales end at the same hour.
fn next_reading(deals: &[Deal], now: u64, all_answered: bool) -> u64 {
    let usual = now + if all_answered { FRESH } else { RETRY };
    deals
        .iter()
        .filter_map(|d| d.until)
        .filter(|&until| until > now)
        .map(|until| until + LATE)
        .fold(usual, u64::min)
}

/// The country set in Windows: prices follow it, not the language. Without it, the one of the language.
fn country() -> String {
    region().unwrap_or_else(|| crate::official::locale_api_params().1.to_string())
}

#[cfg(windows)]
fn region() -> Option<String> {
    let mut name = [0u16; 16];
    let length = unsafe { windows::Win32::Globalization::GetUserDefaultGeoName(&mut name) };
    country_code(&String::from_utf16_lossy(name.get(..usize::try_from(length).ok()?.checked_sub(1)?)?))
}

#[cfg(not(windows))]
fn region() -> Option<String> {
    None
}

/// Windows also has regions that are no country: `001` is the world.
fn country_code(region: &str) -> Option<String> {
    (region.len() == 2 && region.bytes().all(|b| b.is_ascii_uppercase())).then(|| region.to_string())
}

/* ---------- Steam ---------- */

fn read_steam(agent: &ureq::Agent, country: &str) -> Option<Deals> {
    let language = crate::official::locale_api_params().0;
    let search = format!(
        "{STEAM}/search/results/?filter=topsellers&specials=1&category1=998&infinite=1&count={COUNT}&cc={country}&l={language}"
    );
    let found = crate::official::get_json(agent, &search).ok()?;
    let ids = steam_ids(found["results_html"].as_str()?, LEAST_OFF);
    let Some(first) = ids.first() else {
        return Some(Deals::default());
    };
    // The list of prices does not say their currency
    let price = format!("{STEAM}/api/appdetails?appids={first}&filters=price_overview&cc={country}");
    let price = crate::official::get_json(agent, &price).ok()?;
    let currency = text(&price[first.to_string()]["data"]["price_overview"]["currency"])?;
    // Players put many tags on a game: only the first ones describe it
    let data = serde_json::json!({
        "include_assets": true, "include_reviews": true, "include_basic_info": true, "include_tag_count": 8
    });
    let items = steam_items(agent, &ids, language, country, data)?;
    Some(Deals { currency, list: items.iter().filter_map(steam_deal).collect() })
}

fn steam_deal(item: &Value) -> Option<Deal> {
    const GAME: u64 = 0; // 4: add-on
    const FOR_ADULTS: [u64; 2] = [3, 4];
    let for_adults = item["content_descriptorids"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|kind| kind.as_u64().is_some_and(|kind| FOR_ADULTS.contains(&kind)));
    let offer = &item["best_purchase_option"];
    if item["type"].as_u64() != Some(GAME) || for_adults || offer["price_cannot_be_displayed_as_discount"].as_bool() == Some(true) {
        return None;
    }
    let cents = |field: &str| offer[field].as_str()?.parse::<u64>().ok();
    let reviews = &item["reviews"]["summary_filtered"];
    let image = |names: &[&str]| crate::official::steam_asset(&item["assets"], names).map(|image| image.url);
    let id = item["appid"].as_u64()?;
    worth_showing(Deal {
        id: format!("steam:{id}"),
        store: "steam".to_string(),
        title: text(&item["name"])?,
        card: image(&["main_capsule", "header_2x", "header"]),
        hero: image(&["library_hero", "main_capsule_2x"]),
        price: cents("final_price_in_cents")?,
        full_price: cents("original_price_in_cents")?,
        off: offer["discount_pct"].as_u64()?.try_into().ok()?,
        discreet: offer["hide_discount_pct_for_compliance"].as_bool() == Some(true),
        liked: liked(reviews["percent_positive"].as_u64()?, reviews["review_count"].as_u64()?)?,
        until: offer["active_discounts"][0]["discount_end_date"].as_u64().filter(|&date| date > 0),
        about: text(&item["basic_info"]["short_description"]),
        genres: genres(&item["tags"], |tag, (_, number)| tag["tagid"].as_u64() == Some(number)),
        page: String::new(),
    })
}

fn genres(found: &Value, is: impl Fn(&Value, (&str, u64)) -> bool) -> Vec<String> {
    let found = found.as_array().map(Vec::as_slice).unwrap_or_default();
    GENRES.iter().filter(|genre| found.iter().any(|one| is(one, **genre))).map(|(name, _)| name.to_string()).collect()
}

/// A price of zero is a gift, not a sale: free_games.rs tells about it.
fn worth_showing(deal: Deal) -> Option<Deal> {
    (deal.off >= LEAST_OFF && deal.price > 0 && deal.price < deal.full_price).then_some(deal)
}

/// As the stores do: 1499 instead of 5999 is 75%.
pub(crate) fn percent_off(price: u64, full_price: u64) -> u32 {
    (100.0 - price as f64 * 100.0 / full_price as f64).round() as u32
}

fn liked(percent: u64, reviews: u64) -> Option<u32> {
    (reviews >= LEAST_REVIEWS && (LEAST_LIKED..=100).contains(&percent)).then_some(percent as u32)
}

/* ---------- GOG ---------- */

fn read_gog(agent: &ureq::Agent, country: &str, currency: &str) -> Option<Deals> {
    let currency = if currency.is_empty() { "USD" } else { currency };
    // In some languages, its list is empty. Only the titles depend on it
    let url = format!(
        "{GOG_LIST}?limit={COUNT}&order=desc:bestselling&discounted=eq:true&productType=in:game,pack&countryCode={country}&currencyCode={currency}&locale=en-US"
    );
    parse_gog(&crate::official::get_json(agent, &url).ok()?)
}

/// `None` when the answer is not the list. GOG answers in dollars when it does not know the currency.
fn parse_gog(answer: &Value) -> Option<Deals> {
    let products = answer["products"].as_array()?;
    let currency = products.first().and_then(|p| text(&p["price"]["finalMoney"]["currency"])).unwrap_or_default();
    Some(Deals { currency, list: products.iter().filter_map(gog_deal).collect() })
}

fn gog_deal(product: &Value) -> Option<Deal> {
    let slug = text(&product["slug"]).filter(|slug| is_slug(slug))?;
    let id = text(&product["id"]).filter(|id| id.bytes().all(|b| b.is_ascii_digit()))?;
    let price = &product["price"];
    let picture = |field: &str| text(&product[field]).filter(|url| url.starts_with("https://images.gog-statics.com/"));
    worth_showing(Deal {
        id: format!("gog:{id}"),
        store: "gog".to_string(),
        title: text(&product["title"])?,
        card: picture("coverHorizontal").map(|url| gog_card(&url)),
        hero: picture("galaxyBackgroundImage").or_else(|| picture("coverHorizontal")),
        price: hundredths(price["finalMoney"]["amount"].as_str()?)?,
        full_price: hundredths(price["baseMoney"]["amount"].as_str()?)?,
        off: price["discount"].as_str()?.trim_matches(['-', '%']).parse().ok()?,
        discreet: false,
        // Out of 50: five stars and one decimal
        liked: liked(product["reviewsRating"].as_u64()? * 2, product["reviewsCount"].as_u64()?)?,
        until: None,
        about: None,
        genres: genres(&product["genres"], |genre, (name, _)| genre["slug"].as_str() == Some(name)),
        page: slug,
    })
}

/// The original weighs two megabytes: GOG also makes it 639 pixels wide.
fn gog_card(url: &str) -> String {
    match url.rsplit_once('.') {
        Some((name, "png" | "jpg")) => format!("{name}_product_card_v2_mobile_slider_639.jpg"),
        _ => url.to_string(),
    }
}

/// "17.99" or "790"
pub(crate) fn hundredths(amount: &str) -> Option<u64> {
    let amount: f64 = amount.parse().ok()?;
    (0.0..1e12).contains(&amount).then(|| (amount * 100.0).round() as u64)
}

/* ---------- Epic Games ---------- */

pub(crate) fn read_epic(agent: &ureq::Agent, list: &str, country: &str, language: &str) -> Option<Deals> {
    parse_epic(&crate::official::get_json(agent, &format!("{list}?country={country}&language={language}")).ok()?)
}

fn parse_epic(answer: &Value) -> Option<Deals> {
    let games = answer["games"].as_array()?;
    Some(Deals { currency: text(&answer["currency"]).unwrap_or_default(), list: games.iter().filter_map(epic_deal).collect() })
}

fn epic_deal(game: &Value) -> Option<Deal> {
    let page = text(&game["page"]).filter(|page| is_slug(page))?;
    let (price, full_price) = (game["price"].as_u64()?, game["full_price"].as_u64()?);
    let picture = |size| epic_image(game["picture"].as_str()?, size);
    worth_showing(Deal {
        id: format!("epic:{page}"),
        store: "epic".to_string(),
        title: text(&game["title"])?,
        card: picture("w=640"),
        hero: picture("w=1920"),
        price,
        full_price,
        off: percent_off(price, full_price),
        discreet: false,
        liked: 0,
        until: game["until"].as_u64(),
        about: text(&game["about"]),
        genres: genres(&game["genres"], |genre, (name, _)| genre.as_str() == Some(name)),
        page: String::new(),
    })
}

/* ---------- Logo ---------- */

/// Where the logo of this game may be, the likeliest first. Steam alone has them with nothing behind: GOG often knows
/// the number of its games there; the others are found by their exact title.
pub fn logos_of(id: &str) -> Vec<String> {
    let agent: ureq::Agent = crate::http::client().timeout_global(Some(Duration::from_secs(10))).build().into();
    let by_title = || {
        let title = load().deals.list.into_iter().find(|d| d.id == id)?.title;
        crate::covers::lookup_steam_appid_by_title(&agent, &title).ok()?
    };
    let mut on_steam: Vec<u64> = match id.split_once(':') {
        Some(("steam", number)) => number.parse().into_iter().collect(),
        Some(("gog", number)) if number.bytes().all(|b| b.is_ascii_digit()) => {
            crate::official::get_json(&agent, &format!("{GOG_GAMES}/{number}")).map_or_else(|()| Vec::new(), |game| steam_numbers(&game))
        }
        _ => Vec::new(),
    };
    if on_steam.is_empty() {
        on_steam.extend(by_title());
    }
    on_steam.into_iter().map(crate::official::steam_logo_url).collect()
}

/// A few: a game can have several editions there.
fn steam_numbers(game: &Value) -> Vec<u64> {
    let releases = game["game"]["releases"].as_array().map(Vec::as_slice).unwrap_or_default();
    let on_steam = releases.iter().filter(|release| release["platform_id"].as_str() == Some("steam"));
    on_steam.filter_map(|release| release["external_id"].as_str()?.parse().ok()).take(4).collect()
}

/* ---------- Page of the game ---------- */

/// Where the player buys this game. Only an address made here is ever opened.
pub fn page_of(id: &str) -> Result<String, String> {
    if id.starts_with("steam:") || id.starts_with("epic:") {
        return page_uri(id, has_steam());
    }
    load()
        .deals
        .list
        .iter()
        .find(|d| d.id == id)
        .and_then(gog_page)
        .or_else(|| crate::deal_prices::gog_page(id).map(|page| format!("{GOG_PAGE}{page}")))
        .ok_or_else(|| tr!("Ce jeu ne peut pas être ouvert depuis Vesper."))
}

/// GOG itself goes to the page in the language of the player.
fn gog_page(deal: &Deal) -> Option<String> {
    (deal.store == "gog" && is_slug(&deal.page)).then(|| format!("{GOG_PAGE}{}", deal.page))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// 31 December 2026, 08:00 UTC
    const NOW: u64 = 1_798_704_000;

    fn deal(store: &str, until: Option<u64>) -> Deal {
        Deal { id: format!("{store}:1"), store: store.into(), until, ..Deal::default() }
    }

    fn list(currency: &str, stores: &[&str]) -> Deals {
        Deals { currency: currency.into(), list: stores.iter().map(|s| deal(s, None)).collect() }
    }

    fn steam_item() -> Value {
        json!({
            "appid": 1091500, "type": 0, "name": "Cyberpunk 2077", "content_descriptorids": [1, 2, 5],
            "reviews": { "summary_filtered": { "review_count": 920463, "percent_positive": 87 } },
            "basic_info": { "short_description": " Un JDR en monde ouvert. " },
            "assets": {
                "asset_url_format": "steam/apps/1091500/${FILENAME}?t=1",
                "main_capsule": "a/capsule_616x353.jpg", "library_hero": "b/library_hero.jpg"
            },
            "tags": [{ "tagid": 122, "weight": 900 }, { "tagid": 4182, "weight": 800 }, { "tagid": 19, "weight": 700 }],
            "best_purchase_option": {
                "final_price_in_cents": "1799", "original_price_in_cents": "5999", "discount_pct": 70,
                "active_discounts": [{ "discount_end_date": NOW + 60 }], "hide_discount_pct_for_compliance": true
            }
        })
    }

    fn gog_product() -> Value {
        json!({
            "id": "1207658930", "slug": "the_witcher_2", "title": "The Witcher 2",
            "coverHorizontal": "https://images.gog-statics.com/a.png", "genres": [{ "name": "Role-playing", "slug": "rpg" }, { "slug": "fantasy" }],
            "galaxyBackgroundImage": "https://images.gog-statics.com/b.jpg",
            "price": {
                "discount": "-85%",
                "finalMoney": { "amount": "2.99", "currency": "EUR" }, "baseMoney": { "amount": "19.99", "currency": "EUR" }
            },
            "reviewsRating": 47, "reviewsCount": 14642
        })
    }

    #[test]
    fn a_game_on_sale_on_steam_is_read_with_its_price() {
        let deal = steam_deal(&steam_item()).unwrap();
        assert_eq!((deal.id.as_str(), deal.price, deal.full_price, deal.off, deal.liked), ("steam:1091500", 1799, 5999, 70, 87));
        assert!(deal.discreet, "Steam hides the percentage there");
        assert_eq!((deal.until, deal.about.as_deref()), (Some(NOW + 60), Some("Un JDR en monde ouvert.")));
        assert!(deal.card.unwrap().ends_with("/steam/apps/1091500/a/capsule_616x353.jpg?t=1"));
        assert_eq!(deal.genres, ["action", "rpg"]);
        assert!(deal.hero.unwrap().contains("library_hero.jpg"));
    }

    #[test]
    fn what_is_not_a_good_deal_on_steam_is_left_out() {
        let with = |path: &str, value: Value| {
            let mut item = steam_item();
            *item.pointer_mut(path).unwrap() = value;
            steam_deal(&item).is_some()
        };
        assert!(with("/name", json!("Jeu")));
        assert!(!with("/type", json!(4)), "add-on");
        assert!(!with("/content_descriptorids", json!([3])), "for adults");
        assert!(!with("/reviews/summary_filtered/percent_positive", json!(49)));
        assert!(!with("/reviews/summary_filtered/review_count", json!(12)));
        assert!(!with("/best_purchase_option/discount_pct", json!(5)));
        assert!(!with("/best_purchase_option/final_price_in_cents", json!("0")), "a gift");
        assert!(!with("/best_purchase_option", Value::Null), "always free");
    }

    #[test]
    fn a_game_on_sale_on_gog_is_read_with_its_price() {
        let deals = parse_gog(&json!({ "products": [gog_product()] })).unwrap();
        assert_eq!(deals.currency, "EUR");
        let deal = &deals.list[0];
        assert_eq!((deal.id.as_str(), deal.price, deal.full_price, deal.off, deal.liked), ("gog:1207658930", 299, 1999, 85, 94));
        assert_eq!(gog_page(deal).unwrap(), "https://www.gog.com/game/the_witcher_2");
        assert_eq!(deal.card.as_deref(), Some("https://images.gog-statics.com/a_product_card_v2_mobile_slider_639.jpg"));
        assert_eq!(deal.genres, ["rpg"]);
        assert!(parse_gog(&json!({ "error": 1 })).is_none(), "not the list");
        assert_eq!(hundredths("790"), Some(79000));
        assert_eq!(hundredths("-1"), None);
    }

    #[test]
    fn only_what_gog_says_properly_is_kept() {
        let with = |field: &str, value: Value| {
            let mut product = gog_product();
            product[field] = value;
            gog_deal(&product)
        };
        assert!(with("slug", json!("../account")).is_none());
        assert!(with("id", json!("1/2")).is_none());
        assert!(with("reviewsRating", json!(30)).is_none());
        assert_eq!(with("coverHorizontal", json!("https://bad.example/a.jpg")).unwrap().card, None);
    }

    #[test]
    fn a_game_on_sale_on_epic_is_read_with_its_price() {
        let with = |field: &str, value: Value| {
            let mut game = json!({
                "page": "alan-wake-2", "title": "Alan Wake 2", "about": "Une histoire sombre", "until": NOW + 60,
                "picture": "https://cdn1.epicgames.com/offer/a b.jpg", "price": 1499, "full_price": 5999, "genres": ["action", "sport"]
            });
            game[field] = value;
            parse_epic(&json!({ "currency": "EUR", "games": [game] })).unwrap().list.pop()
        };
        let deal = with("title", json!("Alan Wake 2")).unwrap();
        assert_eq!((deal.id.as_str(), deal.price, deal.off, deal.liked, deal.until), ("epic:alan-wake-2", 1499, 75, 0, Some(NOW + 60)));
        assert_eq!(page_of(&deal.id).unwrap(), "https://store.epicgames.com/p/alan-wake-2");
        assert_eq!(deal.card.as_deref(), Some("https://cdn1.epicgames.com/offer/a%20b.jpg?w=640&quality=medium&resize=1"));
        assert_eq!(deal.genres, ["action"]);
        assert!(with("page", json!("../account")).is_none());
        assert!(with("price", json!(0)).is_none(), "a gift");
        assert!(with("full_price", json!(0)).is_none());
        assert_eq!(with("picture", json!("https://bad.example/a.jpg")).unwrap().card, None);
        assert!(parse_epic(&json!({ "error": "egdata" })).is_none(), "not the list");
    }

    #[test]
    fn a_logo_comes_from_steam_wherever_the_game_is_sold() {
        assert!(logos_of("steam:620")[0].ends_with("/steam/apps/620/logo.png"));
        for bad in ["steam:../a", "gog:1/2", "epic:unknown-game-of-the-tests", "xbox:1", ""] {
            assert!(logos_of(bad).is_empty(), "{bad}");
        }
        let game = json!({ "game": { "releases": [
            { "platform_id": "origin", "external_id": "OFB-EAST:1" }, { "platform_id": "steam", "external_id": "20920" },
            { "platform_id": "steam", "external_id": "../x" }
        ] } });
        assert_eq!(steam_numbers(&game), [20920]);
        assert!(steam_numbers(&json!({ "error": 1 })).is_empty());
    }

    #[test]
    #[ignore = "asks the real stores; read-only"]
    fn the_real_logos() {
        println!("{:?}", logos_of("gog:1207658930"));
        assert!(logos_of("gog:1207658930")[0].ends_with("/steam/apps/20920/logo.png"));
    }

    #[test]
    fn a_silent_store_keeps_its_last_deals_and_two_currencies_are_never_mixed() {
        let known = || list("EUR", &["steam", "gog", "epic"]);
        let after = |known, steam, gog, epic| merge(known, [("steam", steam), ("gog", gog), ("epic", epic)]);
        let stores = |deals: Deals| deals.list.into_iter().map(|d| d.store).collect::<Vec<_>>();
        assert_eq!(stores(after(known(), Some(list("EUR", &["steam", "steam"])), None, None)), ["steam", "steam", "gog", "epic"]);
        assert_eq!(stores(after(known(), None, Some(list("EUR", &[])), Some(list("EUR", &["epic", "epic"])))), ["steam", "epic", "epic"]);
        let mixed = after(known(), Some(list("CHF", &["steam"])), Some(list("USD", &["gog"])), Some(list("CHF", &["epic"])));
        assert_eq!(stores(mixed), ["steam", "epic"]);
        let alone = after(Deals::default(), None, Some(list("USD", &["gog"])), None);
        assert_eq!((alone.currency.as_str(), alone.list.len()), ("USD", 1));
    }

    #[test]
    fn the_lists_are_read_again_when_a_sale_ends() {
        assert_eq!(next_reading(&[], NOW, true), NOW + FRESH);
        assert_eq!(next_reading(&[], NOW, false), NOW + RETRY);
        assert_eq!(next_reading(&[deal("steam", Some(NOW + 600)), deal("steam", Some(NOW - 5))], NOW, true), NOW + 600 + LATE);
        let ended = Deals { currency: "EUR".into(), list: vec![deal("steam", Some(NOW)), deal("gog", None)] };
        assert_eq!(current(ended, NOW).list.len(), 1);
    }

    #[test]
    fn the_country_is_the_one_of_windows() {
        assert_eq!(country_code("BE").as_deref(), Some("BE"));
        for bad in ["001", "", "be", "B&"] {
            assert_eq!(country_code(bad), None, "{bad}");
        }
        #[cfg(windows)]
        assert_eq!(country().len(), 2);
    }

    #[test]
    #[ignore = "asks the real stores; read-only"]
    fn the_real_deals() {
        let agent: ureq::Agent = crate::http::client().timeout_global(Some(Duration::from_secs(20))).build().into();
        println!("Windows: {:?}", region());
        // `VESPER_EPIC_DEALS`: the relay on this PC, before it goes online
        let relay = std::env::var("VESPER_EPIC_DEALS").unwrap_or_else(|_| EPIC_LIST.to_string());
        for (language, country) in [("fr", "FR"), ("en", "GB"), ("de", "CH"), ("ja", "JP"), ("pt", "BR")] {
            crate::official::set_language(language);
            let steam = read_steam(&agent, country).unwrap();
            let gog = read_gog(&agent, country, &steam.currency).unwrap();
            let epic = read_epic(&agent, &relay, country, language).unwrap();
            for (store, deals) in [("Steam", &steam), ("GOG", &gog), ("Epic", &epic)] {
                println!("{country}: {store} {} {}\n {:?}", deals.list.len(), deals.currency, deals.list[0]);
            }
            assert_eq!(epic.currency, steam.currency);
            assert!(epic.list.iter().all(|d| d.card.is_some() && page_of(&d.id).is_ok()));
            // Outside the big sales, few best sellers of Epic are on sale
            assert!(steam.list.len() > 20 && gog.list.len() > 20 && !epic.list.is_empty());
            assert!(steam.list.iter().filter(|d| d.card.is_some() && d.hero.is_some()).count() * 10 > steam.list.len() * 9);
            for (genre, _) in GENRES {
                let count = |deals: &Deals| deals.list.iter().filter(|d| d.genres.iter().any(|g| g == genre)).count();
                println!(" {genre}: Steam {}, GOG {}, Epic {}", count(&steam), count(&gog), count(&epic));
            }
        }
    }
}
