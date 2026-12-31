//! The price of a game on sale (deals.rs) in the other stores: Steam, GOG and Epic Games, on sale there or not.
//!
//! A game is found by its exact name, in English since GOG has no other. When in doubt a store is left out: a wrong
//! price is worse than none.

use crate::covers::{title_words, url_encode};
use crate::deals::{hundredths, known_deals, percent_off, read_epic, Deal, EPIC_LIST, GOG_LIST};
use crate::free_games::{is_slug, now, steam_items, text, STEAM};
use crate::official::get_json;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

/// Its code is with the website
const EPIC_PRICE: &str = "https://playvesper.app/api/epic-price";
const STORES: [&str; 3] = ["steam", "gog", "epic"];
/// Going back to a game asks nothing again
const KEPT: u64 = 1800;

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct StorePrice {
    /// As in `Deal`: it opens the page of this store
    pub id: String,
    pub store: String,
    /// In hundredths, in the currency of the deals
    pub price: u64,
    pub full_price: u64,
    /// 0: not on sale
    pub off: u32,
    /// Only the price may be shown, see `Deal`
    pub discreet: bool,
    pub until: Option<u64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Prices {
    /// The cheapest first
    pub list: Vec<StorePrice>,
    /// Stores that did not answer. One that does not sell the game is in neither
    pub silent: Vec<String>,
}

/// What a store says: `Err` when it does not answer.
type Answer = Result<Option<StorePrice>, ()>;

struct Asked {
    at: u64,
    country: String,
    prices: Prices,
}

static ASKED: Mutex<Option<HashMap<String, Asked>>> = Mutex::new(None);
/// Name of the page of the games found on GOG, by ID: the address needs it
static GOG_PAGES: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

/// Asks the network: never on the main thread.
pub fn prices(id: &str) -> Result<Prices, String> {
    let (deals, country, language) = known_deals();
    let unknown = || tr!("Ce jeu ne peut pas être ouvert depuis Vesper.");
    let deal = deals.list.iter().find(|d| d.id == id).ok_or_else(unknown)?;
    if let Some(asked) = lock(&ASKED).get_or_insert_default().get(id) {
        if asked.country == country && now() < asked.at + KEPT {
            return Ok(asked.prices.clone());
        }
    }
    let agent: ureq::Agent = crate::http::client().timeout_global(Some(Duration::from_secs(10))).build().into();
    let shop = Shop { agent: &agent, country: &country, currency: &deals.currency, epic: EPIC_PRICE };
    let title = shop.english_title(deal, &language);
    let answers = std::thread::scope(|scope| {
        let asks = STORES.map(|store| {
            let (shop, title, list) = (&shop, &title, &deals.list);
            scope.spawn(move || match listed(list, store, deal, title) {
                Some(price) => Ok(Some(price)),
                None => shop.ask(store, title),
            })
        });
        asks.map(|ask| ask.join().unwrap_or(Err(())))
    });
    let prices = compare(&deal.store, answers);
    if prices.silent.is_empty() {
        lock(&ASKED).get_or_insert_default().insert(id.to_string(), Asked { at: now(), country, prices: prices.clone() });
    }
    Ok(prices)
}

fn lock<T>(of: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    of.lock().unwrap_or_else(|e| e.into_inner())
}

/// Name of the page of a game found on GOG since Vesper started.
pub(crate) fn gog_page(id: &str) -> Option<String> {
    lock(&GOG_PAGES).as_ref()?.get(id).cloned()
}

/// The cheapest first. At the same price, the store the player came from, then the order of STORES.
fn compare(from: &str, answers: [Answer; 3]) -> Prices {
    let mut prices = Prices::default();
    for (store, answer) in STORES.into_iter().zip(answers) {
        match answer {
            Ok(price) => prices.list.extend(price),
            Err(()) => prices.silent.push(store.to_string()),
        }
    }
    prices.list.sort_by_key(|p| (p.price, p.store != from));
    prices
}

/// The very same name, whatever the case, accents or signs. Only some stores write "Standard Edition".
fn name_key(title: &str) -> String {
    let words = title_words(title).concat();
    words.strip_suffix("standardedition").map(str::to_string).unwrap_or(words)
}

/// The lists of the shop already know many prices.
fn listed(list: &[Deal], store: &str, deal: &Deal, english: &str) -> Option<StorePrice> {
    let names = [name_key(&deal.title), name_key(english)];
    let found = if store == deal.store { Some(deal) } else { list.iter().find(|d| d.store == store && names.contains(&name_key(&d.title))) };
    found.map(|d| StorePrice {
        id: d.id.clone(),
        store: store.to_string(),
        price: d.price,
        full_price: d.full_price,
        off: d.off,
        discreet: d.discreet,
        until: d.until,
    })
}

struct Shop<'a> {
    agent: &'a ureq::Agent,
    country: &'a str,
    currency: &'a str,
    /// EPIC_PRICE
    epic: &'a str,
}

impl Shop<'_> {
    /// Without an answer, the title in the language of the player: often the same.
    fn english_title(&self, deal: &Deal, language: &str) -> String {
        let english = || match deal.id.split_once(':')? {
            ("steam", id) if language != "en" => {
                let items = steam_items(self.agent, &[id.parse().ok()?], "english", self.country, serde_json::json!({}))?;
                text(&items.first()?["name"])
            }
            ("epic", _) if language != "en" => {
                let deals = read_epic(self.agent, EPIC_LIST, self.country, "en")?;
                deals.list.into_iter().find(|d| d.id == deal.id).map(|d| d.title)
            }
            _ => None,
        };
        english().unwrap_or_else(|| deal.title.clone())
    }

    fn ask(&self, store: &str, title: &str) -> Answer {
        // The stores look for the words as they are written
        let words = url_encode(title.replace(['™', '®', '©'], "").trim());
        match store {
            "steam" => self.ask_steam(&words, title),
            "gog" => self.ask_gog(&words, title),
            _ => self.ask_epic(&words),
        }
    }

    fn ask_steam(&self, words: &str, title: &str) -> Answer {
        let country = self.country;
        let found = get_json(self.agent, &format!("{STEAM}/api/storesearch/?term={words}&cc={country}&l=english"))?;
        let Some(id) = steam_id(&found, title, self.currency) else {
            return Ok(None);
        };
        let items = steam_items(self.agent, &[id], "english", country, serde_json::json!({})).ok_or(())?;
        Ok(items.first().and_then(steam_price))
    }

    fn ask_gog(&self, words: &str, title: &str) -> Answer {
        let (country, currency) = (self.country, self.currency);
        let url = format!(
            "{GOG_LIST}?limit=20&query=like:{words}&productType=in:game,pack&countryCode={country}&currencyCode={currency}&locale=en-US"
        );
        let found = get_json(self.agent, &url)?;
        let products = found["products"].as_array().ok_or(())?;
        let Some((price, page)) = products.iter().find_map(|product| gog_price(product, title, currency)) else {
            return Ok(None);
        };
        lock(&GOG_PAGES).get_or_insert_default().insert(price.id.clone(), page);
        Ok(Some(price))
    }

    /// The website looks for the very same name itself.
    fn ask_epic(&self, words: &str) -> Answer {
        let found = get_json(self.agent, &format!("{}?country={}&title={words}", self.epic, self.country))?;
        let games = found["games"].as_array().ok_or(())?;
        Ok(games.first().filter(|_| found["currency"].as_str() == Some(self.currency)).and_then(epic_price))
    }
}

fn steam_id(found: &Value, title: &str, currency: &str) -> Option<u32> {
    let wanted = name_key(title);
    let same = |item: &&Value| {
        item["type"].as_str() == Some("app")
            && item["price"]["currency"].as_str() == Some(currency)
            && item["name"].as_str().is_some_and(|name| name_key(name) == wanted)
    };
    found["items"].as_array()?.iter().find(same)?["id"].as_u64()?.try_into().ok()
}

fn steam_price(item: &Value) -> Option<StorePrice> {
    let offer = &item["best_purchase_option"];
    let cents = |field: &str| offer[field].as_str()?.parse::<u64>().ok();
    let price = cents("final_price_in_cents")?;
    let on_sale = offer["price_cannot_be_displayed_as_discount"].as_bool() != Some(true);
    let full_price = cents("original_price_in_cents").filter(|_| on_sale).unwrap_or(price);
    let until = offer["active_discounts"][0]["discount_end_date"].as_u64().filter(|&date| date > 0);
    let discreet = offer["hide_discount_pct_for_compliance"].as_bool() == Some(true);
    priced(StorePrice { id: format!("steam:{}", item["appid"].as_u64()?), store: "steam".into(), price, full_price, discreet, until, off: 0 })
}

/// With the name of its page.
fn gog_price(product: &Value, title: &str, currency: &str) -> Option<(StorePrice, String)> {
    let page = text(&product["slug"]).filter(|slug| is_slug(slug))?;
    let id = text(&product["id"]).filter(|id| id.bytes().all(|b| b.is_ascii_digit()))?;
    let money = &product["price"]["finalMoney"];
    if name_key(product["title"].as_str()?) != name_key(title) || money["currency"].as_str() != Some(currency) {
        return None;
    }
    let price = hundredths(money["amount"].as_str()?)?;
    let full_price = hundredths(product["price"]["baseMoney"]["amount"].as_str()?)?;
    let price = StorePrice { id: format!("gog:{id}"), store: "gog".into(), price, full_price, ..StorePrice::default() };
    Some((priced(price)?, page))
}

fn epic_price(game: &Value) -> Option<StorePrice> {
    let page = text(&game["page"]).filter(|page| is_slug(page))?;
    priced(StorePrice {
        id: format!("epic:{page}"),
        store: "epic".into(),
        price: game["price"].as_u64()?,
        full_price: game["full_price"].as_u64()?,
        until: game["until"].as_u64(),
        ..StorePrice::default()
    })
}

/// A price of zero is a gift or a demo. Without a discount, there is no end to tell.
fn priced(mut found: StorePrice) -> Option<StorePrice> {
    found.full_price = found.full_price.max(found.price);
    found.off = percent_off(found.price, found.full_price);
    found.until = found.until.filter(|_| found.off > 0);
    (found.price > 0).then_some(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn price(store: &str, price: u64) -> StorePrice {
        StorePrice { id: format!("{store}:1"), store: store.into(), price, full_price: 5999, ..StorePrice::default() }
    }

    #[test]
    fn the_cheapest_is_first_then_the_store_the_player_came_from() {
        let stores = |p: &Prices| p.list.iter().map(|p| p.store.clone()).collect::<Vec<_>>();
        let sold = |store: &str, cents| Ok(Some(price(store, cents)));
        assert_eq!(stores(&compare("steam", [sold("steam", 579), sold("gog", 589), sold("epic", 559)])), ["epic", "steam", "gog"]);
        assert_eq!(stores(&compare("epic", [sold("steam", 1499), Ok(None), sold("epic", 1499)])), ["epic", "steam"]);
        let silent = compare("steam", [sold("steam", 1499), Err(()), Ok(None)]);
        assert_eq!((stores(&silent), silent.silent), (vec!["steam".to_string()], vec!["gog".to_string()]));
    }

    #[test]
    fn only_the_very_same_name_is_the_same_game() {
        assert_eq!(name_key("EA SPORTS FC™ 27"), name_key("Ea Sports FC 27"));
        assert_eq!(name_key("Need for Speed™ Unbound Standard Edition"), name_key("Need for Speed Unbound"));
        assert_eq!(name_key("God of War Ragnarök"), name_key("God of War: Ragnarok"));
        assert_ne!(name_key("Hello Neighbor"), name_key("Hello Neighbor 2"));
        assert_ne!(name_key("Cyberpunk 2077"), name_key("Cyberpunk 2077: Ultimate Edition"));
    }

    #[test]
    fn the_lists_of_the_shop_are_used_first() {
        let deal = |id: &str, title: &str, price| Deal {
            id: id.into(),
            store: id.split(':').next().unwrap().into(),
            title: title.into(),
            price,
            ..Deal::default()
        };
        let list = [
            deal("steam:1", "Hogwarts Legacy : L'Héritage de Poudlard", 599),
            deal("epic:hogwarts", "Hogwarts Legacy", 499),
            deal("epic:other", "Hogwarts Legacy 2", 1),
        ];
        let find = |store| listed(&list, store, &list[0], "Hogwarts Legacy").map(|p| (p.id, p.price));
        assert_eq!(find("steam"), Some(("steam:1".into(), 599)));
        assert_eq!(find("epic"), Some(("epic:hogwarts".into(), 499)));
        assert_eq!(find("gog"), None);
    }

    #[test]
    fn steam_is_read_with_or_without_a_discount() {
        let found = json!({ "items": [
            { "type": "app", "id": 2, "name": "Hades II", "price": { "currency": "EUR" } },
            { "type": "app", "id": 3, "name": "Hades" },
            { "type": "app", "id": 1145360, "name": "Hades", "price": { "currency": "EUR" } }
        ] });
        assert_eq!(steam_id(&found, "HADES", "EUR"), Some(1_145_360));
        assert_eq!(steam_id(&found, "Hades", "USD"), None, "another currency");
        let item = |offer: Value| steam_price(&json!({ "appid": 1, "best_purchase_option": offer }));
        let full = item(json!({ "final_price_in_cents": "2450" })).unwrap();
        assert_eq!((full.price, full.full_price, full.off, full.until), (2450, 2450, 0, None));
        let sale = item(json!({
            "final_price_in_cents": "612", "original_price_in_cents": "2450", "hide_discount_pct_for_compliance": true,
            "active_discounts": [{ "discount_end_date": 9 }]
        }));
        let sale = sale.unwrap();
        assert_eq!((sale.price, sale.off, sale.discreet, sale.until), (612, 75, true, Some(9)));
        assert_eq!(item(Value::Null), None, "free, or not sold any more");
    }

    #[test]
    fn gog_and_epic_are_read_with_or_without_a_discount() {
        let gog = |title: &str, amount: &str| {
            let product = json!({
                "id": "12", "slug": "hello_neighbor", "title": title,
                "price": { "finalMoney": { "amount": amount, "currency": "EUR" }, "baseMoney": { "amount": "29.49", "currency": "EUR" } }
            });
            gog_price(&product, "Hello Neighbor", "EUR").map(|(p, page)| (p.id, p.price, p.off, page))
        };
        assert_eq!(gog("Hello Neighbor", "5.89"), Some(("gog:12".into(), 589, 80, "hello_neighbor".into())));
        assert_eq!(gog("Hello Neighbor", "29.49").unwrap().2, 0);
        assert_eq!(gog("Hello Neighbor 2", "5.89"), None);
        assert_eq!(gog("Hello Neighbor", "0.00"), None, "a demo");
        let epic = |page: &str| epic_price(&json!({ "page": page, "price": 559, "full_price": 2799, "until": 9 }));
        assert_eq!(epic("hello-neighbor").map(|p| (p.id, p.off, p.until)), Some(("epic:hello-neighbor".into(), 80, Some(9))));
        assert_eq!(epic("../account"), None);
    }

    #[test]
    #[ignore = "asks the real stores; read-only"]
    fn the_real_prices() {
        let agent: ureq::Agent = crate::http::client().timeout_global(Some(Duration::from_secs(10))).build().into();
        // `VESPER_EPIC_PRICE`: the relay on this PC, before it goes online
        let epic = std::env::var("VESPER_EPIC_PRICE").unwrap_or_else(|_| EPIC_PRICE.to_string());
        let shop = Shop { agent: &agent, country: "FR", currency: "EUR", epic: &epic };
        for (title, sold) in [
            ("Hello Neighbor", 3),
            ("Dungeon Keeper™ 2", 3),
            ("Cyberpunk 2077", 3),
            ("Baldur's Gate 3", 2),
            ("Alan Wake 2", 1),
            ("God of War Ragnarök", 2),
            ("Need for Speed™ Unbound", 2),
            ("Hades", 2),
        ] {
            let prices = compare("steam", STORES.map(|store| shop.ask(store, title)));
            println!("{title}: {:?} {:?}", prices.list.iter().map(|p| (&p.id, p.price, p.off)).collect::<Vec<_>>(), prices.silent);
            assert!(prices.silent.is_empty() && prices.list.len() >= sold, "{title}");
        }
    }
}
