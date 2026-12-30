//! Achievements of the EA app. EA gives no public access to them: Vesper asks the service the EA app itself uses,
//! once the player has signed in on EA's own page, in a window that Vesper only opens.
//!
//! The password is never seen here. What is kept, encrypted with the other keys, is the pair of cookies that holds the
//! session, and nothing else of that window stays on the PC.

use crate::achievements::{number, parse_date, Achievement, FetchError};
use crate::covers::normalize_alnum;
use crate::settings::EaAccount;
use crate::stores::{launcher_common::clean_title, DetectedGame};
use serde_json::{json, Map, Value};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

/// The account page of EA's site, which asks to sign in first and comes back once it is done. EA signs nobody in for the client of `TOKEN` ("Service limitations apply" after the
/// password), but still lends that access to someone signed in here.
const SIGN_IN: &str = "https://myaccount.ea.com/am/ui/account-information";
const TOKEN: &str = "https://accounts.ea.com/connect/auth?client_id=ORIGIN_JS_SDK&response_type=token\
     &redirect_uri=nucleus:rest&prompt=none";
/// Where the session is sent: its cookies are only given for this path, not for the root of the site
const ACCOUNTS: &str = "https://accounts.ea.com/connect/auth";
const GRAPHQL: &str = "https://service-aggregation-layer.juno.ea.com/graphql";
/// Cookies that hold the session, `remid` being the one that lasts
const COOKIES: [&str; 2] = ["remid", "sid"];
const LABEL: &str = "ea-sign-in";
const LOOK: Duration = Duration::from_millis(500);
const SIGN_IN_TIME: Duration = Duration::from_secs(15 * 60);
/// Games asked for in one request
const TOGETHER: usize = 10;

const WHO: &str = "query { me { player { psd displayName } } }";
const OWNED: &str = "query G($l: Locale!) { me { ownedGameProducts(locale: $l entitlementEnabled: false \
     storefronts: [EA] type: [DIGITAL_FULL_GAME, PACKAGED_FULL_GAME] platforms: [PC] paging: { limit: 9999 }) \
     { items { originOfferId product { name baseItem { title gameType } } } } } }";

/* ---------------------------------- Session ---------------------------------- */

/// The access EA lends for a few hours, and the cookies as EA last renewed them.
#[derive(Clone)]
struct Access {
    player: String,
    session: String,
    token: String,
    until: Instant,
}

static ACCESS: Mutex<Option<Access>> = Mutex::new(None);

fn access() -> std::sync::MutexGuard<'static, Option<Access>> {
    ACCESS.lock().unwrap_or_else(|e| e.into_inner())
}

fn agent() -> ureq::Agent {
    crate::http::client()
        .timeout_global(Some(Duration::from_secs(20)))
        .max_redirects(0)
        .max_redirects_will_error(false)
        .build()
        .new_agent()
}

/// "remid=…; sid=…", from the cookies of EA.
fn session_of<'a>(cookies: impl Iterator<Item = (&'a str, &'a str)> + Clone) -> String {
    COOKIES
        .iter()
        .filter_map(|name| {
            let (_, value) = cookies.clone().filter(|(n, v)| n == name && !v.is_empty()).last()?;
            Some(format!("{name}={value}"))
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// The session once EA has answered: it renews its cookies from time to time, and the old ones then stop working.
fn renewed(session: &str, set_cookies: &[String]) -> String {
    let pairs: Vec<(&str, &str)> = session
        .split("; ")
        .chain(set_cookies.iter().filter_map(|c| c.split(';').next()))
        .filter_map(|pair| pair.trim().split_once('='))
        .collect();
    session_of(pairs.into_iter())
}

fn ask_token(agent: &ureq::Agent, session: &str) -> Result<(String, String, Duration), FetchError> {
    let mut resp = agent
        .get(TOKEN)
        .header("Cookie", session)
        .call()
        .map_err(|_| FetchError::Unreachable)?;
    let set: Vec<String> = resp
        .headers()
        .get_all("set-cookie")
        .iter()
        .filter_map(|v| v.to_str().ok().map(str::to_string))
        .collect();
    let sent_to = resp.headers().get("location").and_then(|v| v.to_str().ok()).and_then(answer_in_address);
    let json = match sent_to {
        Some(json) => json,
        None => {
            let body = resp.body_mut().read_to_string().map_err(|_| FetchError::Unreachable)?;
            serde_json::from_str(&body).map_err(|_| FetchError::Unreachable)?
        }
    };
    let (token, lasts) = read_token(&json)?;
    Ok((token, renewed(session, &set), lasts))
}

/// EA answers on its page, or in the address it redirects to: "nucleus:rest#access_token=…&expires_in=…".
fn answer_in_address(address: &str) -> Option<Value> {
    let (_, answer) = address.strip_prefix("nucleus:rest")?.split_once(['#', '?'])?;
    let fields = answer.split('&').filter_map(|pair| pair.split_once('='));
    Some(Value::Object(fields.map(|(name, value)| (name.to_string(), value.into())).collect()))
}

fn read_token(json: &Value) -> Result<(String, Duration), FetchError> {
    if let Some(token) = json["access_token"].as_str().filter(|t| !t.is_empty()) {
        let secs = number(&json["expires_in"]).unwrap_or(1800.0).clamp(0.0, 86_400.0);
        // Asked again a little before the end
        return Ok((token.to_string(), Duration::from_secs((secs as u64).saturating_sub(120))));
    }
    // EA answers 200 here, with "login_required" once the session is over
    Err(if json["error"].is_string() { FetchError::Refused } else { FetchError::Unreachable })
}

fn token(agent: &ureq::Agent, account: &EaAccount) -> Result<String, FetchError> {
    let mut held = access();
    let known = held.as_ref().filter(|a| a.player == account.player);
    if let Some(access) = known.filter(|a| a.until > Instant::now()) {
        return Ok(access.token.clone());
    }
    let session = known.map_or(&account.session, |a| &a.session).clone();
    let (token, session, lasts) = ask_token(agent, &session)?;
    *held = Some(Access { player: account.player.clone(), session, token: token.clone(), until: Instant::now() + lasts });
    Ok(token)
}

/// The cookies to keep in place of those of `account`, when EA has renewed them.
pub(crate) fn renewed_session(account: &EaAccount) -> Option<String> {
    access()
        .as_ref()
        .filter(|a| a.player == account.player && a.session != account.session)
        .map(|a| a.session.clone())
}

pub(crate) fn forget() {
    *access() = None;
}

/// Whose session this is.
fn identify(session: &str) -> Result<EaAccount, FetchError> {
    let agent = agent();
    let (token, session, lasts) = ask_token(&agent, session)?;
    let player = graphql(&agent, &token, WHO, json!({}))?["data"]["me"]["player"].take();
    let text = |name: &str| player[name].as_str().unwrap_or_default().trim().to_string();
    let account = EaAccount { name: text("displayName"), player: text("psd"), session };
    if account.player.is_empty() {
        return Err(FetchError::Unreachable);
    }
    *access() = Some(Access {
        player: account.player.clone(),
        session: account.session.clone(),
        token,
        until: Instant::now() + lasts,
    });
    Ok(account)
}

/* ---------------------------------- Sign-in window ---------------------------------- */

fn open_window(app: &AppHandle) -> Result<tauri::WebviewWindow, String> {
    let url = SIGN_IN.parse().map_err(crate::lang::technical)?;
    let mut builder = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::External(url))
        .title(tr!("Connexion à EA"))
        .inner_size(560.0, 780.0)
        .center()
        // Nothing of EA's page stays on the PC
        .incognito(true)
        .on_navigation(|url| matches!(url.scheme(), "https" | "about" | "blob" | "data"));
    // WebView2 refuses a second window whose browser options differ from the first one's
    let main = app.config().app.windows.first();
    if let Some(args) = main.and_then(|w| w.additional_browser_args.as_deref()) {
        builder = builder.additional_browser_args(args);
    }
    // In front of Vesper, even in full screen
    #[cfg(windows)]
    if let Some(tv) = app.get_webview_window("tv") {
        builder = builder.parent(&tv).map_err(crate::lang::technical)?;
    }
    builder.build().map_err(crate::lang::technical)
}

/// The account page itself, which EA only shows once signed in.
fn is_signed_in_page(url: &tauri::Url) -> bool {
    url.host_str() == Some("myaccount.ea.com") && url.path().starts_with("/am/ui/")
}

/// Opens EA's page and waits for the player to sign in. `None` when the window was closed before.
pub(crate) fn sign_in(app: &AppHandle) -> Result<Option<EaAccount>, String> {
    if let Some(window) = app.get_webview_window(LABEL) {
        let _ = window.set_focus();
        return Ok(None);
    }
    let _pointer = crate::pointer::DialogPointerGuard::enter_with(
        app,
        tr!("Connexion à EA"),
        tr!("Stick gauche : curseur · Valider : clic"),
    );
    let window = open_window(app)?;
    let _ = window.set_focus();
    let accounts = ACCOUNTS.parse::<tauri::Url>().map_err(crate::lang::technical)?;
    let start = Instant::now();
    let mut refused = String::new();
    let mut failures = 0;
    while start.elapsed() < SIGN_IN_TIME {
        std::thread::sleep(LOOK);
        if app.get_webview_window(LABEL).is_none() {
            return Ok(None);
        }
        let Ok(cookies) = window.cookies_for_url(accounts.clone()) else { continue };
        let session = session_of(cookies.iter().map(|c| (c.name(), c.value())));
        let signed_in = window.url().is_ok_and(|url| is_signed_in_page(&url));
        if !signed_in && (!session.contains("remid=") || session == refused) {
            continue;
        }
        let problem = if session.is_empty() {
            "no session"
        } else {
            match identify(&session) {
                Ok(account) => {
                    let _ = window.destroy();
                    return Ok(Some(account));
                }
                Err(FetchError::Refused) => "refused",
                Err(FetchError::Unreachable) => "no answer",
            }
        };
        // Names only: the values open the account
        let names: Vec<&str> = cookies.iter().map(|c| c.name()).collect();
        crate::logs::info(format!("EA : {problem}, page du compte={signed_in}, cookies={names:?}"));
        if signed_in {
            failures += 1;
        }
        if failures >= 4 {
            let _ = window.destroy();
            return Err(tr!("EA a bien ouvert votre compte, mais ne donne pas accès à vos succès. Réessayez plus tard."));
        }
        if problem == "refused" {
            refused = session;
        }
        // Tried again a little later
        std::thread::sleep(LOOK * 4);
    }
    let _ = window.destroy();
    Ok(None)
}

/* ---------------------------------- Achievements ---------------------------------- */

fn graphql(agent: &ureq::Agent, token: &str, query: &str, variables: Value) -> Result<Value, FetchError> {
    let body = json!({ "query": query, "variables": variables }).to_string();
    let mut resp = agent
        .post(GRAPHQL)
        .header("Authorization", &format!("Bearer {token}"))
        .header("Content-Type", "application/json")
        .send(&body)
        .map_err(|e| match e {
            ureq::Error::StatusCode(401 | 403) => FetchError::Refused,
            _ => FetchError::Unreachable,
        })?;
    let text = resp.body_mut().read_to_string().map_err(|_| FetchError::Unreachable)?;
    serde_json::from_str(&text).map_err(|_| FetchError::Unreachable)
}

/// EA only wants the country: "FR", "US", "JP".
fn locale() -> &'static str {
    let (_, _, _, language) = crate::official::locale_api_params();
    language.rsplit('-').next().unwrap_or("US")
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct EaGame {
    pub offer: String,
    pub title: String,
    pub library_id: Option<String>,
    pub list: Vec<Achievement>,
}

/// Installed games: the EA app names a folder after the one of the game, and one inside after its offer.
fn installed_offers(install_data: &Path, library: &[DetectedGame]) -> Vec<EaGame> {
    let mut out = Vec::new();
    for game in library.iter().filter(|g| g.store_id == "ea") {
        let Some(folder) = Path::new(&game.install_dir).file_name() else { continue };
        for entry in fs::read_dir(install_data.join(folder)).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if let Some(offer) = name.strip_prefix("base-").filter(|o| !o.is_empty()) {
                out.push(EaGame {
                    offer: offer.to_string(),
                    title: game.title.clone(),
                    library_id: Some(game.id.clone()),
                    list: Vec::new(),
                });
            }
        }
    }
    out
}

fn install_data() -> PathBuf {
    std::env::var_os("ProgramData")
        .map_or_else(|| PathBuf::from(r"C:\ProgramData"), PathBuf::from)
        .join(r"EA Desktop\InstallData")
}

fn parse_owned(json: &Value) -> Vec<EaGame> {
    json["data"]["me"]["ownedGameProducts"]["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| {
            let product = &item["product"];
            let base = &product["baseItem"];
            if base["gameType"].as_str() != Some("BASE_GAME") {
                return None;
            }
            let offer = item["originOfferId"].as_str().filter(|o| !o.is_empty())?;
            let title = [&base["title"], &product["name"]]
                .iter()
                .find_map(|t| t.as_str().map(clean_title).filter(|t| !t.is_empty()))?;
            Some(EaGame { offer: offer.to_string(), title, library_id: None, list: Vec::new() })
        })
        .collect()
}

/// `(query, variables)` for the achievements of several games at once.
fn lists_query(offers: &[&str], player: &str) -> (String, Value) {
    let mut variables = Map::new();
    variables.insert("p".into(), player.into());
    variables.insert("l".into(), locale().into());
    let (mut names, mut parts) = (String::new(), String::new());
    for (i, offer) in offers.iter().enumerate() {
        variables.insert(format!("o{i}"), (*offer).into());
        names += &format!(", $o{i}: String!");
        parts += &format!(
            " g{i}: achievements(offerId: $o{i}, playerPsd: $p, showHidden: true, locale: $l) \
             {{ id achievements {{ id name description howTo awardCount date points isHidden }} }}"
        );
    }
    (format!("query A($p: String!, $l: Locale!{names}) {{{parts} }}"), Value::Object(variables))
}

/// `(name of the sets, achievements)`. Two editions of a game share the same sets.
fn parse_sets(sets: &Value) -> (String, Vec<Achievement>) {
    let sets = || sets.as_array().into_iter().flatten();
    let name = sets().filter_map(|s| s["id"].as_str()).collect::<Vec<_>>().join("+");
    let list = sets()
        .flat_map(|s| s["achievements"].as_array().into_iter().flatten())
        .filter_map(|a| {
            let text = |name: &str| a[name].as_str().map(str::trim).filter(|t| !t.is_empty());
            let unlocked = number(&a["awardCount"]).is_some_and(|n| n > 0.0);
            Some(Achievement {
                api_id: text("id").unwrap_or_default().to_string(),
                title: text("name")?.to_string(),
                description: text("description").or_else(|| text("howTo")).unwrap_or_default().to_string(),
                icon: None,
                unlocked,
                unlocked_at: if unlocked { text("date").map_or(0, parse_date) } else { 0 },
                rarity: None,
                points: number(&a["points"]).filter(|p| *p > 0.0).map(|p| p as u32),
                hidden: a["isHidden"].as_bool().unwrap_or(false),
            })
        })
        .collect();
    (name, list)
}

/// `None` for a game EA does not answer for. One of those can lose the whole request: it is then cut in two.
fn read_lists(
    offers: &[&str],
    ask: &dyn Fn(&[&str]) -> Result<Value, FetchError>,
) -> Result<Vec<Option<(String, Vec<Achievement>)>>, FetchError> {
    let json = ask(offers)?;
    if json["data"].is_object() {
        return Ok((0..offers.len())
            .map(|i| Some(&json["data"][format!("g{i}")]).filter(|sets| sets.is_array()).map(parse_sets))
            .collect());
    }
    if json["errors"][0]["extensions"]["code"] == "UNAUTHENTICATED" {
        return Err(FetchError::Refused);
    }
    if offers.len() < 2 {
        return Ok(vec![None; offers.len()]);
    }
    let (first, second) = offers.split_at(offers.len() / 2);
    let mut lists = read_lists(first, ask)?;
    lists.extend(read_lists(second, ask)?);
    Ok(lists)
}

/// Installed games first, then the others of the account, each once.
fn each_once(installed: Vec<EaGame>, owned: Vec<EaGame>) -> Vec<EaGame> {
    let mut seen = HashSet::new();
    installed.into_iter().chain(owned).filter(|g| seen.insert(g.offer.clone())).collect()
}

/// Games with achievements, without those never started and not installed.
fn keep_games(games: Vec<EaGame>, lists: Vec<Option<(String, Vec<Achievement>)>>, library: &[DetectedGame]) -> Vec<EaGame> {
    let mut seen = HashSet::new();
    games
        .into_iter()
        .zip(lists)
        .filter_map(|(game, found)| {
            let (sets, list) = found?;
            let installed = game.library_id.is_some()
                || library.iter().any(|g| g.store_id == "ea" && normalize_alnum(&g.title) == normalize_alnum(&game.title));
            let wanted = !list.is_empty() && (installed || list.iter().any(|a| a.unlocked));
            (wanted && seen.insert(sets)).then_some(EaGame { list, ..game })
        })
        .collect()
}

pub(crate) fn fetch(account: &EaAccount, library: &[DetectedGame]) -> Result<Vec<EaGame>, FetchError> {
    let agent = agent();
    let token = token(&agent, account)?;
    let owned = graphql(&agent, &token, OWNED, json!({ "l": locale() }))?;
    let games = each_once(installed_offers(&install_data(), library), parse_owned(&owned));
    let offers: Vec<&str> = games.iter().map(|g| g.offer.as_str()).collect();
    let mut lists = Vec::new();
    for part in offers.chunks(TOGETHER) {
        lists.extend(read_lists(part, &|offers| {
            let (query, variables) = lists_query(offers, &account.player);
            graphql(&agent, &token, &query, variables)
        })?);
    }
    if !lists.is_empty() && lists.iter().all(Option::is_none) {
        return Err(FetchError::Unreachable);
    }
    Ok(keep_games(games, lists, library))
}

/// The achievements of one game.
pub(crate) fn fetch_one(account: &EaAccount, offer: &str) -> Result<Vec<Achievement>, FetchError> {
    let agent = agent();
    let token = token(&agent, account)?;
    let (query, variables) = lists_query(&[offer], &account.player);
    let json = graphql(&agent, &token, &query, variables)?;
    let sets = &json["data"]["g0"];
    if sets.is_array() { Ok(parse_sets(sets).1) } else { Err(FetchError::Unreachable) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(offer: &str, title: &str) -> EaGame {
        EaGame { offer: offer.into(), title: title.into(), library_id: None, list: Vec::new() }
    }

    fn installed(id: &str, title: &str, dir: &str) -> DetectedGame {
        DetectedGame {
            id: id.into(),
            store_id: "ea".into(),
            store_name: "EA App".into(),
            title: title.into(),
            install_dir: dir.into(),
            launch_target: crate::stores::LaunchTarget::ProtocolUri { uri: String::new() },
            cover_path: None,
            remote_cover_url: None,
            cover_data_url: None,
            cover_missing: false,
            hero_data_url: None,
            logo_data_url: None,
            square_data_url: None,
            details: None,
            last_played_unix: 0,
            hidden: false,
        }
    }

    fn sets(id: &str, awards: &[u32]) -> Value {
        let list: Vec<Value> = awards
            .iter()
            .enumerate()
            .map(|(i, n)| {
                json!({"id": i.to_string(), "name": format!("Succès {i}"), "description": "", "howTo": " Gagner ",
                       "awardCount": n, "date": "2026-12-24T13:12:29.000Z", "points": 25, "isHidden": false})
            })
            .collect();
        json!([{"id": id, "achievements": list}])
    }

    #[test]
    fn keeps_only_the_cookies_of_the_session() {
        let cookies = [("_ga", "x"), ("sid", "S"), ("remid", ""), ("remid", "R=1")];
        assert_eq!(session_of(cookies.into_iter()), "remid=R=1; sid=S");
        assert_eq!(session_of([("_ga", "x")].into_iter()), "");
    }

    #[test]
    fn follows_the_cookies_ea_renews() {
        let set = ["sid=S2; Path=/; Secure".to_string(), "other=1".to_string()];
        assert_eq!(renewed("remid=R1; sid=S1", &set), "remid=R1; sid=S2");
        assert_eq!(renewed("remid=R1; sid=S1", &["remid=R2; HttpOnly".into()]), "remid=R2; sid=S1");
        assert_eq!(renewed("remid=R1", &[]), "remid=R1");
    }

    #[test]
    fn tells_a_finished_session_from_a_silent_service() {
        let (token, lasts) = read_token(&json!({"access_token": "T", "expires_in": "3600"})).ok().unwrap();
        assert_eq!((token.as_str(), lasts.as_secs()), ("T", 3480));
        // What EA really answers without a session
        let over = json!({"error_code": "login_required", "error": "login_required", "error_number": "102100"});
        assert!(matches!(read_token(&over), Err(FetchError::Refused)));
        assert!(matches!(read_token(&json!({})), Err(FetchError::Unreachable)));
    }

    #[test]
    fn reads_the_games_of_the_account_without_their_extensions() {
        let owned = parse_owned(&json!({"data": {"me": {"ownedGameProducts": {"items": [
            {"originOfferId": "Origin.SFT.1", "product": {"name": "FC 27 Ultimate", "baseItem": {"title": "EA SPORTS FC™ 27", "gameType": "BASE_GAME"}}},
            {"originOfferId": "Origin.SFT.2", "product": {"name": "It Takes Two", "baseItem": {"title": null, "gameType": "BASE_GAME"}}},
            {"originOfferId": "Origin.SFT.3", "product": {"name": "Pack", "baseItem": {"title": "Pack", "gameType": "EXPANSION"}}},
            {"originOfferId": null, "product": null}
        ]}}}}));
        assert_eq!(owned, [game("Origin.SFT.1", "EA SPORTS FC 27"), game("Origin.SFT.2", "It Takes Two")]);
    }

    #[test]
    fn reads_achievements() {
        let (name, list) = parse_sets(&sets("193634_194908_50844", &[2, 0]));
        assert_eq!((name.as_str(), list.len()), ("193634_194908_50844", 2));
        assert!(list[0].unlocked && list[0].unlocked_at == parse_date("2026-12-24T13:12:29"));
        assert_eq!((list[0].description.as_str(), list[0].points), ("Gagner", Some(25)));
        // The date of one still locked means nothing
        assert_eq!((list[1].unlocked, list[1].unlocked_at), (false, 0));
    }

    #[test]
    fn asks_for_several_games_without_writing_them_in_the_query() {
        let (query, variables) = lists_query(&["a\"b", "c"], "42");
        assert!(query.starts_with("query A($p: String!, $l: Locale!, $o0: String!, $o1: String!) { g0: achievements("));
        assert!(!query.contains("a\"b"));
        assert_eq!((&variables["o0"], &variables["o1"], &variables["p"]), (&json!("a\"b"), &json!("c"), &json!("42")));
    }

    #[test]
    fn one_unknown_game_does_not_hide_the_others() {
        let ask = |offers: &[&str]| -> Result<Value, FetchError> {
            if offers.contains(&"bad") {
                return Ok(json!({"data": null, "errors": [{"message": "Not found"}]}));
            }
            let data: Map<String, Value> =
                offers.iter().enumerate().map(|(i, o)| (format!("g{i}"), sets(o, &[1]))).collect();
            Ok(json!({ "data": data }))
        };
        let lists = read_lists(&["a", "bad", "b", "c"], &ask).ok().unwrap();
        let names: Vec<_> = lists.iter().map(|l| l.as_ref().map(|(name, _)| name.as_str())).collect();
        assert_eq!(names, [Some("a"), None, Some("b"), Some("c")]);

        let over = |_: &[&str]| Ok(json!({"data": null, "errors": [{"extensions": {"code": "UNAUTHENTICATED"}}]}));
        assert!(matches!(read_lists(&["a", "b"], &over), Err(FetchError::Refused)));
    }

    #[test]
    fn a_game_shows_once_and_only_if_played_or_installed() {
        let library = [installed("ea:1", "It Takes Two", r"C:\Jeux\ItTakesTwo")];
        let games = vec![game("fc", "FC 27"), game("fc-ultimate", "FC 27 Ultimate"), game("itt", "It Takes Two"), game("never", "Anthem"), game("none", "Vide")];
        let found = [sets("FC", &[1, 0]), sets("FC", &[1, 0]), sets("ITT", &[0]), sets("ANT", &[0]), json!([])];
        let lists = found.iter().map(|s| Some(parse_sets(s))).collect();
        let kept: Vec<String> = keep_games(games, lists, &library).into_iter().map(|g| g.offer).collect();
        assert_eq!(kept, ["fc", "itt"]);
    }

    #[test]
    fn finds_the_offer_of_an_installed_game() {
        let root = std::env::temp_dir().join(format!("vesper-ea-offers-{}", std::process::id()));
        fs::create_dir_all(root.join("Jedi Survivor").join("base-Origin.SFT.50.0001331")).unwrap();
        fs::create_dir_all(root.join("FIFA 22").join("base-Origin.SFT.50.0001309")).unwrap();
        let library = [installed("ea:7", "STAR WARS Jedi: Survivor", r"D:\EA Games\Jedi Survivor")];
        let offers = installed_offers(&root, &library);
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(offers.len(), 1, "a game removed from the PC is left out");
        assert_eq!((offers[0].offer.as_str(), offers[0].library_id.as_deref()), ("Origin.SFT.50.0001331", Some("ea:7")));
        // The same one in the account does not come twice
        let once = each_once(offers, vec![game("Origin.SFT.50.0001331", "Jedi"), game("x", "X")]);
        assert_eq!(once.len(), 2);
        assert_eq!(once[0].library_id.as_deref(), Some("ea:7"));
    }

    #[test]
    fn reads_the_answer_in_the_address_too() {
        let read = |address: &str| read_token(&answer_in_address(address).unwrap());
        let (token, lasts) = read("nucleus:rest#access_token=QVQx&token_type=Bearer&expires_in=3720").ok().unwrap();
        assert_eq!((token.as_str(), lasts.as_secs()), ("QVQx", 3600));
        assert!(matches!(read("nucleus:rest?error=login_required"), Err(FetchError::Refused)));
        assert!(answer_in_address("https://signin.ea.com/p/juno/login?fid=x").is_none());
    }

    #[test]
    fn knows_when_the_sign_in_is_over() {
        let past = |url: &str| is_signed_in_page(&url.parse().unwrap());
        for signing in [
            "https://myaccount.ea.com/am/callback/authorization?code=abc&state=x",
            "https://accounts.ea.com/connect/auth?client_id=AM_SERVER_WEB_APP",
            "https://signin.ea.com/p/juno/login?fid=abc",
            "https://www.ea.com/",
            "https://notmyaccount.ea.com/am/ui/account-information",
            "about:blank",
        ] {
            assert!(!past(signing), "{signing}");
        }
        assert!(past(SIGN_IN));
        assert!(past("https://myaccount.ea.com/am/ui/account-information?lang=fr"));
    }

    /// Opens EA's page for a few seconds, without signing in: `cargo test -- --ignored the_real_window`
    #[cfg(windows)]
    #[test]
    #[ignore = "opens a window"]
    fn the_real_window_shows_eas_page_and_gives_its_cookies() {
        let mut context = tauri::generate_context!();
        context.config_mut().identifier = "com.vesper.tv.ea-test".into();
        let windows = &mut context.config_mut().app.windows;
        windows[0].visible = true;
        let app = tauri::Builder::<tauri::Wry>::default().any_thread().build(context).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let mut started = false;
        app.run_return(move |app, event| {
            if started || !matches!(event, tauri::RunEvent::Ready) {
                return;
            }
            started = true;
            let (app, tx) = (app.clone(), tx.clone());
            std::thread::spawn(move || {
                let window = open_window(&app).unwrap();
                let accounts: tauri::Url = ACCOUNTS.parse().unwrap();
                std::thread::sleep(Duration::from_secs(8));
                let url = window.url().unwrap();
                assert!(!url.as_str().contains("ORIGIN_JS_SDK"), "EA signs nobody in for this client");
                let host = url.host_str().unwrap_or_default().to_string();
                let cookies = window.cookies_for_url(accounts).unwrap();
                let names: Vec<String> = cookies.iter().map(|c| c.name().to_string()).collect();
                let session = session_of(cookies.iter().map(|c| (c.name(), c.value())));
                let reach = window.eval("document.title = String(typeof window.__VESPER_PAGE__)").is_ok();
                let _ = window.destroy();
                let _ = tx.send((host, names, session, reach));
                std::thread::sleep(Duration::from_millis(500));
                let gone = app.get_webview_window(LABEL).is_none();
                println!("window gone: {gone}");
                app.exit(0);
            });
        });
        let (host, names, session, reach) = rx.recv().unwrap();
        println!("{host} {names:?}, session kept: {}, page answers: {reach}", !session.is_empty());
        assert_eq!(host, "signin.ea.com");
        assert!(!session.contains("remid="), "nobody is signed in");
    }

    #[test]
    #[ignore = "asks EA, without an account; read-only"]
    fn ea_still_understands_these_questions() {
        let agent = agent();
        assert!(matches!(ask_token(&agent, "sid=none"), Err(FetchError::Refused)));
        let (query, variables) = lists_query(&["a", "b"], "1");
        // A question it does not understand is answered 200: refused means understood
        for (query, variables) in [(WHO, json!({})), (OWNED, json!({ "l": locale() })), (&query, variables)] {
            assert!(matches!(graphql(&agent, "none", query, variables), Err(FetchError::Refused)), "{query}");
        }
    }
}
