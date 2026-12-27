//! Themes of the shop: a list and its wallpapers, published in `themes/v1/` of the public repository.
//!
//! GitHub is only asked when the shop opens, or when the wallpaper in place is missing from this PC. A theme is
//! data: colours, choices from a known list and one picture. Nothing in it can run, and what does not follow the
//! rules below never reaches the page.

use ring::digest::{digest, SHA256};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const PUBLISHED: &str = "https://raw.githubusercontent.com/aaronlbrn/vesper/main/themes/v1";
/// The list as it was when this version was made: the shop is never empty, even without internet.
const BUNDLED: &str = include_str!("../../themes/v1/catalog.json");
const MAX_CATALOG_BYTES: u64 = 256 * 1024;
const MAX_WALLPAPER_BYTES: u64 = 3 * 1024 * 1024;
const MAX_THEMES: usize = 200;
const ASK_AGAIN_AFTER: Duration = Duration::from_secs(600);

/// A complete look, as published.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ShopTheme {
    pub id: String,
    /// Language code -> name; English is always there
    pub names: BTreeMap<String, String>,
    pub bg: String,
    pub surface: String,
    pub accent: String,
    pub sounds: String,
    /// "portrait" | "square"
    pub shape: String,
    /// "auto" | "theme" | "game" | "#rrggbb"
    pub outline: String,
    pub frame: String,
    pub backdrop: String,
    /// SHA-256 of the picture, which is also its name; "" for none
    pub wallpaper: String,
    /// How the home screen is arranged; "" keeps the one in place
    pub home: String,
    /// Keeping it needs Vesper Pro
    pub pro: bool,
}

/// How Vesper looks for one player, on top of the colours of their theme.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub shape: String,
    pub outline: String,
    pub frame: String,
    pub backdrop: String,
    /// SHA-256 of a wallpaper of the shop, "own" for the picture of the player, "" for none
    pub wallpaper: String,
    /// The picture this player brought, see `pictures.rs`: it stays while another wallpaper is shown
    pub picture: String,
    pub accent: String,
    /// "covers" | "cinema" | "console" | "grid" | "minimal"
    pub home: String,
    /// The theme taken from the shop, whole: it stays even once gone from there
    pub theme: Option<ShopTheme>,
}

#[derive(Debug, Default)]
struct Catalog {
    revision: u64,
    themes: Vec<ShopTheme>,
}

#[derive(Deserialize)]
struct RawCatalog {
    revision: u64,
    themes: Vec<serde_json::Value>,
}

fn is_color(text: &str) -> bool {
    text.len() == 7 && text.starts_with('#') && text[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn is_wallpaper(name: &str) -> bool {
    name.len() == 64 && name.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

const SHAPES: &[&str] = &["portrait", "square"];
const OUTLINES: &[&str] = &["auto", "theme", "game"];
const FRAMES: &[&str] = &["glow", "thin", "flat"];
const BACKDROPS: &[&str] = &["game", "soft", "color", "wallpaper"];
/// "cinema" needs Vesper Pro: a player can have it, a published theme cannot ask for it.
const HOMES: &[&str] = &["covers", "console", "grid", "minimal"];

fn one_of(value: &str, known: &[&str]) -> bool {
    known.contains(&value)
}

impl Look {
    /// What the page or a file of settings sends: an unknown choice becomes the usual one of Vesper.
    pub fn cleaned(mut self) -> Self {
        let keep = |value: &mut String, right: bool| {
            if !right {
                value.clear();
            }
        };
        let right = one_of(&self.shape, SHAPES);
        keep(&mut self.shape, right);
        let right = one_of(&self.outline, OUTLINES) || is_color(&self.outline);
        keep(&mut self.outline, right);
        let right = one_of(&self.frame, FRAMES);
        keep(&mut self.frame, right);
        // The captures of the player: a published theme cannot ask for them
        let right = one_of(&self.backdrop, BACKDROPS) || self.backdrop == "captures";
        keep(&mut self.backdrop, right);
        let right = self.wallpaper == "own" || is_wallpaper(&self.wallpaper);
        keep(&mut self.wallpaper, right);
        let right = crate::pictures::is_id(&self.picture);
        keep(&mut self.picture, right);
        let right = self.accent == "theme" || is_color(&self.accent);
        keep(&mut self.accent, right);
        let right = one_of(&self.home, HOMES) || self.home == "cinema";
        keep(&mut self.home, right);
        self.theme = self.theme.filter(ShopTheme::is_valid);
        self
    }
}

impl ShopTheme {
    fn is_valid(&self) -> bool {
        let said = |name: &String| (1..=40).contains(&name.chars().count()) && !name.chars().any(char::is_control);
        (1..=32).contains(&self.id.len())
            && self.id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            && self.names.contains_key("en")
            && self.names.iter().all(|(code, name)| code.len() == 2 && said(name))
            && [&self.bg, &self.surface, &self.accent].into_iter().all(|color| is_color(color))
            && one_of(&self.sounds, &["verre", "velours", "bois", "retro"])
            && one_of(&self.shape, SHAPES)
            && (one_of(&self.outline, OUTLINES) || is_color(&self.outline))
            && one_of(&self.frame, FRAMES)
            && one_of(&self.backdrop, BACKDROPS)
            && (self.home.is_empty() || one_of(&self.home, HOMES))
            && if self.backdrop == "wallpaper" { is_wallpaper(&self.wallpaper) } else { self.wallpaper.is_empty() }
    }
}

/// A theme this version does not understand is left out; the others stay.
fn parse(text: &str) -> Option<Catalog> {
    let raw: RawCatalog = serde_json::from_str(text).ok()?;
    let mut ids = HashSet::new();
    let themes: Vec<ShopTheme> = raw
        .themes
        .into_iter()
        .filter_map(|theme| serde_json::from_value::<ShopTheme>(theme).ok())
        .filter(|theme| theme.is_valid() && ids.insert(theme.id.clone()))
        .take(MAX_THEMES)
        .collect();
    (!themes.is_empty()).then_some(Catalog { revision: raw.revision, themes })
}

fn folder() -> PathBuf {
    crate::settings::data_dir().join("themes")
}

/// The last list read, or the one of this version when it is more recent.
fn known_in(folder: &Path) -> Catalog {
    let bundled = parse(BUNDLED).unwrap_or_default();
    match fs::read_to_string(folder.join("catalog.json")).ok().and_then(|text| parse(&text)) {
        Some(kept) if kept.revision >= bundled.revision => kept,
        _ => bundled,
    }
}

pub fn known() -> Vec<ShopTheme> {
    known_in(&folder()).themes
}

fn keep_in(folder: &Path, text: &str) {
    if parse(text).is_none_or(|new| new.revision < known_in(folder).revision) {
        crate::logs::info("Catalogue de thèmes reçu, mais pas gardé : illisible ou plus ancien");
        return;
    }
    if let Err(e) = crate::settings::write_atomic(&folder.join("catalog.json"), text) {
        crate::logs::error(format!("Catalogue de thèmes non enregistré : {e}"));
    }
}

/// The address is fixed, and GitHub never sends elsewhere for these files: a redirection is refused.
fn download(address: &str, limit: u64) -> Result<Vec<u8>, String> {
    let agent = crate::http::client()
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(15)))
        .build()
        .new_agent();
    let mut answer = agent.get(address).call().map_err(|e| e.to_string())?;
    if answer.status().as_u16() != 200 {
        return Err(format!("HTTP {}", answer.status().as_u16()));
    }
    answer.body_mut().with_config().limit(limit).read_to_vec().map_err(|e| e.to_string())
}

/// Asks GitHub for the list, then returns the best one known. Without internet, nothing is said: the shop is there.
pub fn refresh() -> Vec<ShopTheme> {
    static ASKED: Mutex<Option<Instant>> = Mutex::new(None);
    let mut asked = ASKED.lock().unwrap_or_else(|e| e.into_inner());
    if asked.is_none_or(|at| at.elapsed() >= ASK_AGAIN_AFTER) {
        match download(&format!("{PUBLISHED}/catalog.json"), MAX_CATALOG_BYTES).map(String::from_utf8) {
            Ok(Ok(text)) => {
                *asked = Some(Instant::now());
                keep_in(&folder(), &text);
            }
            Ok(Err(e)) => crate::logs::info(format!("Catalogue de thèmes illisible : {e}")),
            Err(e) => crate::logs::info(format!("Catalogue de thèmes non lu : {e}")),
        }
    }
    known()
}

/// The file behind the name of a wallpaper, and nothing else.
pub fn file_of(name: &str) -> Option<PathBuf> {
    is_wallpaper(name).then(|| folder().join(format!("{name}.webp")))
}

fn is_expected(bytes: &[u8], name: &str) -> bool {
    let print: String = digest(&SHA256, bytes).as_ref().iter().map(|b| format!("{b:02x}")).collect();
    print == name && bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP"
}

fn write_wallpaper(file: &Path, bytes: &[u8]) -> std::io::Result<()> {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    let partial = file.with_extension(format!("{}.part", COUNT.fetch_add(1, Ordering::Relaxed)));
    let done = fs::write(&partial, bytes).and_then(|()| fs::rename(&partial, file));
    if done.is_err() {
        let _ = fs::remove_file(&partial);
    }
    done
}

fn published_wallpaper(name: &str) -> Result<Vec<u8>, String> {
    // While developing, a theme is seen before it is published
    #[cfg(debug_assertions)]
    if let Ok(bytes) = fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../themes/v1/wallpapers/{name}.webp"))) {
        return Ok(bytes);
    }
    download(&format!("{PUBLISHED}/wallpapers/{name}.webp"), MAX_WALLPAPER_BYTES)
}

/// Makes sure this wallpaper is on this PC.
pub fn bring_wallpaper(name: &str) -> Result<(), String> {
    let missing = || tr!("Ce fond d’écran n’a pas pu être téléchargé.");
    let file = file_of(name).ok_or_else(missing)?;
    if file.is_file() {
        return Ok(());
    }
    let bytes = published_wallpaper(name).map_err(|e| crate::lang::logged(e, missing()))?;
    if !is_expected(&bytes, name) {
        return Err(crate::lang::logged("empreinte inattendue", missing()));
    }
    write_wallpaper(&file, &bytes).map_err(|e| crate::lang::logged(e, missing()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRINT: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"; // of "abc"

    fn theme(change: impl FnOnce(&mut serde_json::Value)) -> serde_json::Value {
        let mut theme = serde_json::json!({
            "id": "mer", "names": { "en": "Sea", "fr": "Mer" }, "bg": "#000011", "surface": "#111122", "accent": "#88AAFF",
            "sounds": "verre", "shape": "square", "outline": "theme", "frame": "glow", "backdrop": "color"
        });
        change(&mut theme);
        theme
    }

    fn catalog(revision: u64, themes: &[serde_json::Value]) -> String {
        serde_json::json!({ "revision": revision, "themes": themes }).to_string()
    }

    fn ids(text: &str) -> Vec<String> {
        parse(text).map(|c| c.themes.into_iter().map(|t| t.id).collect()).unwrap_or_default()
    }

    fn temp(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("vesper_themes_{}_{tag}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn the_list_of_this_version_is_whole() {
        let raw: serde_json::Value = serde_json::from_str(BUNDLED).unwrap();
        let known = parse(BUNDLED).unwrap();
        assert_eq!(known.themes.len(), raw["themes"].as_array().unwrap().len(), "a theme breaks a rule");
        assert_eq!(known.themes.iter().filter(|t| t.pro).count(), 3);
        for theme in &known.themes {
            assert_eq!(theme.names.len(), 9, "{} in every language", theme.id);
            if theme.wallpaper.is_empty() {
                continue;
            }
            let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../themes/v1/wallpapers").join(format!("{}.webp", theme.wallpaper));
            let bytes = fs::read(file).unwrap();
            assert!(is_expected(&bytes, &theme.wallpaper) && (bytes.len() as u64) < MAX_WALLPAPER_BYTES, "{}", theme.id);
        }
    }

    #[test]
    fn a_wrong_theme_is_left_out_and_the_others_stay() {
        let good = theme(|_| {});
        assert_eq!(ids(&catalog(1, std::slice::from_ref(&good))), ["mer"]);
        assert_eq!(ids(&catalog(1, &[theme(|t| t["home"] = "grid".into())])), ["mer"]);
        let wrong: [fn(&mut serde_json::Value); 16] = [
            |t| t["id"] = "../mer".into(),
            |t| t["id"] = "".into(),
            |t| t["names"] = serde_json::json!({ "fr": "Mer" }),
            |t| t["names"]["en"] = "x".repeat(41).into(),
            |t| t["bg"] = "url(http://a)".into(),
            |t| t["accent"] = "#12345é".into(),
            |t| t["surface"] = "red".into(),
            |t| t["shape"] = "round".into(),
            |t| t["outline"] = "red;}".into(),
            |t| t["frame"] = serde_json::Value::Null,
            |t| t["backdrop"] = "video".into(),
            |t| t["backdrop"] = "wallpaper".into(),
            |t| t["wallpaper"] = "../../settings.json".into(),
            |t| t["sounds"] = 3.into(),
            |t| t["home"] = "spiral".into(),
            |t| t["home"] = "cinema".into(),
        ];
        for (i, change) in wrong.into_iter().enumerate() {
            let other = theme(|t| t["id"] = "autre".into());
            assert_eq!(ids(&catalog(1, &[theme(change), other])), ["autre"], "change {i}");
        }
        assert_eq!(ids(&catalog(1, &[good.clone(), good])), ["mer"], "one theme per id");
        for text in ["", "{}", "<html></html>", r#"{"revision":1,"themes":[]}"#, r#"{"revision":-1,"themes":[1]}"#] {
            assert!(parse(text).is_none(), "{text}");
        }
    }

    #[test]
    fn a_field_of_a_later_version_never_reaches_the_page() {
        let text = catalog(1, &[theme(|t| t["css"] = "body{display:none}".into())]);
        let sent = serde_json::to_string(&parse(&text).unwrap().themes).unwrap();
        assert!(!sent.contains("css") && !sent.contains("display"), "{sent}");
    }

    #[test]
    fn a_look_keeps_only_what_vesper_knows() {
        let theme: ShopTheme = serde_json::from_value(theme(|_| {})).unwrap();
        let right = Look {
            shape: "square".into(),
            outline: "#ff00aa".into(),
            frame: "thin".into(),
            backdrop: "wallpaper".into(),
            wallpaper: PRINT.into(),
            picture: "18f3a".into(),
            accent: "theme".into(),
            home: "cinema".into(),
            theme: Some(theme.clone()),
        };
        assert_eq!(right.clone().cleaned(), right);
        let own = Look { backdrop: "captures".into(), wallpaper: "own".into(), ..Default::default() };
        assert_eq!(own.clone().cleaned(), own);
        let wrong = Look {
            shape: "round".into(),
            outline: "red;}".into(),
            frame: "x".into(),
            backdrop: "../a".into(),
            wallpaper: "own:../a".into(),
            picture: "../../settings".into(),
            accent: "url(a)".into(),
            home: "spiral".into(),
            theme: Some(ShopTheme { bg: "red".into(), ..theme }),
        };
        assert_eq!(wrong.cleaned(), Look::default());
    }

    #[test]
    fn the_most_recent_list_wins() {
        let dir = temp("revision");
        let bundled = parse(BUNDLED).unwrap();
        assert_eq!(known_in(&dir).themes, bundled.themes, "nothing kept yet");
        keep_in(&dir, &catalog(bundled.revision + 1, &[theme(|_| {})]));
        assert_eq!(known_in(&dir).themes[0].id, "mer");
        // An older or broken answer changes nothing
        keep_in(&dir, &catalog(bundled.revision, &[theme(|t| t["id"] = "vieux".into())]));
        keep_in(&dir, "<html>404</html>");
        assert_eq!(known_in(&dir).themes[0].id, "mer");
        // After an update of Vesper, its own list may be ahead of the kept one
        fs::write(dir.join("catalog.json"), catalog(bundled.revision - 1, &[theme(|_| {})])).unwrap();
        assert_eq!(known_in(&dir).themes, bundled.themes);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_wallpaper_is_named_after_what_it_holds() {
        for wrong in ["", "abc", "../settings", &PRINT.to_uppercase(), &format!("{PRINT}0"), &format!("{}/", &PRINT[1..])] {
            assert!(file_of(wrong).is_none(), "{wrong}");
        }
        assert!(file_of(PRINT).unwrap().ends_with(format!("{PRINT}.webp")));
        assert!(!is_expected(b"abc", PRINT), "the right print, but not a picture");
        let picture = b"RIFF\0\0\0\0WEBPVP8 ";
        let print: String = digest(&SHA256, picture).as_ref().iter().map(|b| format!("{b:02x}")).collect();
        assert!(is_expected(picture, &print));
        assert!(!is_expected(b"RIFF\0\0\0\0WEBPVP8X", &print), "changed on the way");

        let dir = temp("wallpaper");
        let file = dir.join("new").join("a.webp");
        write_wallpaper(&file, picture).unwrap();
        write_wallpaper(&file, picture).unwrap();
        assert_eq!(fs::read(&file).unwrap(), picture);
        assert_eq!(fs::read_dir(dir.join("new")).unwrap().count(), 1, "no half-written file left");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    #[ignore = "asks GitHub; read-only"]
    fn the_published_list_can_be_read() {
        let text = String::from_utf8(download(&format!("{PUBLISHED}/catalog.json"), MAX_CATALOG_BYTES).unwrap()).unwrap();
        for theme in parse(&text).unwrap().themes.iter().filter(|t| !t.wallpaper.is_empty()) {
            let bytes = download(&format!("{PUBLISHED}/wallpapers/{}.webp", theme.wallpaper), MAX_WALLPAPER_BYTES).unwrap();
            assert!(is_expected(&bytes, &theme.wallpaper), "{}", theme.id);
        }
    }
}
