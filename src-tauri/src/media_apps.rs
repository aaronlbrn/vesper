//! PS5-style living-room Multimedia apps (YouTube TV, Stremio, Plex, Netflix, Disney+, Prime Video…).
//!
//! Automatically detects native desktop installations when present and otherwise launches a clean
//! borderless fullscreen window of the default browser with an isolated per-app profile so
//! logins persist and Vesper can track/resume/close the app cleanly via the PS/Guide button.

use serde::Serialize;
use crate::pointer::PointerProfile;
use crate::settings::MediaSite;
use crate::switcher::{pids_where, process_path_matches_target, WatchTarget};
use std::collections::HashMap;
use std::env;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// YouTube only opens its TV interface to TV clients, and sends small thumbnails to old ones (a 2020 Samsung TV
/// got 320×180). This is the format of Cobalt, the browser of the YouTube app on TVs, under Vesper's own name.
const YOUTUBE_TV_UA: &str = concat!(
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) Cobalt/27.lts.3.1040976-gold (unlike Gecko) ",
    "v8/13.8.258.54-jit gles Starboard/18, Vesper_DESKTOP_x8664_2026/",
    env!("CARGO_PKG_VERSION"),
    " (Vesper, Windows)"
);

#[derive(Debug, Clone, Serialize)]
pub struct MediaAppItem {
    pub id: String,
    pub name: String,
    pub tagline: String,
    pub accent: String,
    pub url: String,
    pub default_url: String,
    pub configurable_url: bool,
    pub installed: bool,
    /// `"native"` when a native desktop app is found, otherwise `"web"`
    pub launch_kind: String,
    pub native_path: Option<String>,
    /// See `control_of`
    pub control: &'static str,
    /// It needs Google Chrome, or a browser that can replace it, and this PC has none
    pub needs_chrome: bool,
    /// Added by the user: see `MediaSite`
    pub custom: bool,
    /// See `MediaSite::image`
    pub image: String,
    /// See `MediaSite::on_discord`
    pub on_discord: bool,
}

/// How the controller drives an app. `None`: installed apps are left to handle it themselves.
fn pad_profile(spec: &MediaAppSpec, installed: bool) -> Option<PointerProfile> {
    match (installed, spec.tv_user_agent) {
        (true, _) => spec.keys_when_installed.then_some(PointerProfile::AppRemote),
        (false, true) => Some(PointerProfile::TvRemote),
        (false, false) => Some(PointerProfile::MediaRemote),
    }
}

/// The same, for the interface: `"remote"`, `"mouse"` or `"app"`
fn control_of(spec: &MediaAppSpec, installed: bool) -> &'static str {
    match pad_profile(spec, installed) {
        None => "app",
        Some(PointerProfile::TvRemote) => "remote",
        Some(_) => "mouse",
    }
}

struct MediaAppSpec<'a> {
    id: &'a str,
    name: &'a str,
    tagline: &'static str,
    accent: &'static str,
    default_url: &'a str,
    configurable_url: bool,
    tv_user_agent: bool,
    /// Driven by Vesper even when installed: see `PointerProfile::AppRemote`
    keys_when_installed: bool,
    native_candidates: &'static [&'static str],
    native_args: &'static [&'static str],
}

const CATALOG: &[MediaAppSpec] = &[
    MediaAppSpec {
        id: "youtube_tv",
        name: "YouTube TV",
        tagline: fr!("YouTube comme sur une télé"),
        accent: "#ff3b30",
        default_url: "https://www.youtube.com/tv",
        configurable_url: false,
        tv_user_agent: true,
        keys_when_installed: false,
        native_candidates: &[],
        native_args: &[],
    },
    MediaAppSpec {
        id: "stremio",
        name: "Stremio",
        tagline: fr!("Films, séries et extensions en plein écran"),
        accent: "#7b5bf5",
        default_url: "https://web.stremio.com",
        configurable_url: false,
        tv_user_agent: false,
        keys_when_installed: true,
        native_candidates: &[
            "%LOCALAPPDATA%\\Programs\\LNV\\Stremio-4\\stremio.exe",
            "%LOCALAPPDATA%\\Programs\\Stremio\\stremio.exe",
            "%LOCALAPPDATA%\\Programs\\Stremio\\stremio-shell-ng.exe",
            "%PROGRAMFILES%\\Stremio\\stremio.exe",
            "%PROGRAMFILES(X86)%\\Stremio\\stremio.exe",
        ],
        native_args: &["--fullscreen"],
    },
    MediaAppSpec {
        id: "plex",
        name: "Plex",
        tagline: fr!("Votre médiathèque cinéma à la maison"),
        accent: "#e5a00d",
        default_url: "https://app.plex.tv",
        configurable_url: true,
        tv_user_agent: false,
        keys_when_installed: false,
        native_candidates: &[
            "%PROGRAMFILES%\\Plex\\Plex HTPC\\Plex HTPC.exe",
            "%PROGRAMFILES%\\Plex\\Plex\\Plex.exe",
            "%LOCALAPPDATA%\\Programs\\Plex\\Plex HTPC\\Plex HTPC.exe",
        ],
        native_args: &["--fullscreen"],
    },
    MediaAppSpec {
        id: "jellyfin",
        name: "Jellyfin",
        tagline: fr!("Serveur média libre et local"),
        accent: "#00a4dc",
        default_url: "http://localhost:8096",
        configurable_url: true,
        tv_user_agent: false,
        keys_when_installed: false,
        native_candidates: &[
            "%PROGRAMFILES%\\Jellyfin\\Jellyfin Media Player\\JellyfinMediaPlayer.exe",
            "%LOCALAPPDATA%\\Programs\\Jellyfin\\Jellyfin Media Player\\JellyfinMediaPlayer.exe",
        ],
        native_args: &["--fullscreen"],
    },
    MediaAppSpec {
        id: "twitch",
        name: "Twitch",
        tagline: fr!("Streams en direct et rediffusions"),
        accent: "#9146ff",
        default_url: "https://www.twitch.tv",
        configurable_url: false,
        tv_user_agent: false,
        keys_when_installed: false,
        native_candidates: &[],
        native_args: &[],
    },
    MediaAppSpec {
        id: "netflix",
        name: "Netflix",
        tagline: fr!("Séries, films et documentaires"),
        accent: "#e50914",
        default_url: "https://www.netflix.com",
        configurable_url: false,
        tv_user_agent: false,
        keys_when_installed: false,
        native_candidates: &[],
        native_args: &[],
    },
    MediaAppSpec {
        id: "crunchyroll",
        name: "Crunchyroll",
        tagline: fr!("Anime dès leur sortie, sous-titrés"),
        accent: "#f47521",
        default_url: "https://www.crunchyroll.com",
        configurable_url: false,
        tv_user_agent: false,
        keys_when_installed: false,
        native_candidates: &[],
        native_args: &[],
    },
    MediaAppSpec {
        id: "disney_plus",
        name: "Disney+",
        tagline: fr!("Disney, Pixar, Marvel et Star Wars"),
        accent: "#1a6dff",
        default_url: "https://www.disneyplus.com",
        configurable_url: false,
        tv_user_agent: false,
        keys_when_installed: false,
        native_candidates: &[],
        native_args: &[],
    },
    MediaAppSpec {
        id: "prime_video",
        name: "Prime Video",
        tagline: fr!("Films, séries et sport avec Prime"),
        accent: "#1399ff",
        default_url: "https://www.primevideo.com",
        configurable_url: false,
        tv_user_agent: false,
        keys_when_installed: false,
        native_candidates: &[],
        native_args: &[],
    },
    MediaAppSpec {
        id: "canal_plus",
        name: "Canal+",
        tagline: fr!("Chaînes en direct, films, séries et sport"),
        accent: "#d8d8d8",
        default_url: "https://www.canalplus.com",
        configurable_url: false,
        tv_user_agent: false,
        keys_when_installed: false,
        native_candidates: &[],
        native_args: &[],
    },
];

fn expand_env_path(template: &str) -> Option<PathBuf> {
    let mut out = String::with_capacity(template.len() + 32);
    let mut rest = template;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let Some(end) = after.find('%') else {
            out.push('%');
            rest = after;
            break;
        };
        let var = &after[..end];
        let val = env::var(var).ok()?;
        out.push_str(&val);
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    Some(PathBuf::from(out))
}

fn find_native_exe(candidates: &[&str]) -> Option<PathBuf> {
    candidates
        .iter()
        .filter_map(|tpl| expand_env_path(tpl))
        .find(|p| p.is_file())
}

const EDGE: &[&str] = &[
    "%PROGRAMFILES(X86)%\\Microsoft\\Edge\\Application\\msedge.exe",
    "%PROGRAMFILES%\\Microsoft\\Edge\\Application\\msedge.exe",
];
const CHROME: &[&str] = &[
    "%PROGRAMFILES%\\Google\\Chrome\\Application\\chrome.exe",
    "%PROGRAMFILES(X86)%\\Google\\Chrome\\Application\\chrome.exe",
    "%LOCALAPPDATA%\\Google\\Chrome\\Application\\chrome.exe",
];

const OTHER_CHROMIUM: &[&str] = &[
    "%PROGRAMFILES%\\BraveSoftware\\Brave-Browser\\Application\\brave.exe",
    "%PROGRAMFILES(X86)%\\BraveSoftware\\Brave-Browser\\Application\\brave.exe",
    "%LOCALAPPDATA%\\BraveSoftware\\Brave-Browser\\Application\\brave.exe",
    "%LOCALAPPDATA%\\Vivaldi\\Application\\vivaldi.exe",
    "%PROGRAMFILES%\\Vivaldi\\Application\\vivaldi.exe",
];
/// Opera and Opera GX ignore `--app` and open their own start page instead of the site. They only suit
/// YouTube TV, whose page Vesper opens itself: see `tv_page`.
const OPERA: &[&str] = &[
    "%LOCALAPPDATA%\\Programs\\Opera\\opera.exe",
    "%LOCALAPPDATA%\\Programs\\Opera GX\\opera.exe",
];

fn browser_name(exe: &Path) -> String {
    crate::launch::stem(&exe.to_string_lossy())
}

/// The program Windows opens web links with.
#[cfg(windows)]
fn default_browser() -> Option<PathBuf> {
    use windows::core::{w, PWSTR};
    use windows::Win32::UI::Shell::{AssocQueryStringW, ASSOCF_IS_PROTOCOL, ASSOCSTR_EXECUTABLE};
    let mut path = [0u16; 1024];
    let mut len = path.len() as u32;
    unsafe {
        AssocQueryStringW(
            ASSOCF_IS_PROTOCOL,
            ASSOCSTR_EXECUTABLE,
            w!("https"),
            w!("open"),
            Some(PWSTR(path.as_mut_ptr())),
            &mut len,
        )
    }
    .ok()
    .ok()?;
    let end = path.iter().position(|&c| c == 0)?;
    Some(PathBuf::from(String::from_utf16_lossy(&path[..end]))).filter(|exe| exe.is_file())
}

#[cfg(not(windows))]
fn default_browser() -> Option<PathBuf> {
    None
}

/// The default browser, or an installed one when it is unknown to Vesper or cannot show a TV interface: Firefox
/// takes no `--user-agent`, and Edge ignores it on youtube.com, which then sends the desktop site. Opera shows
/// nothing else: see `OPERA`.
fn pick_browser(
    tv_user_agent: bool,
    default: Option<PathBuf>,
    mut find: impl FnMut(&str) -> Option<PathBuf>,
) -> Option<PathBuf> {
    let suits = |exe: &PathBuf| {
        let name = browser_name(exe);
        let unsuited: &[&str] = if tv_user_agent { &["msedge", "firefox"] } else { &["opera"] };
        crate::launch::is_browser(&name) && !unsuited.contains(&name.as_str())
    };
    let (first, last) = if tv_user_agent { (&[][..], OPERA) } else { (EDGE, &[][..]) };
    default
        .filter(suits)
        .or_else(|| first.iter().chain(CHROME).chain(OTHER_CHROMIUM).chain(last).find_map(|path| find(path)))
}

/// Luna and Xbox play in Chrome and Edge: Edge is on every PC, whatever the default browser is.
fn pick_chromium(default: Option<PathBuf>, mut find: impl FnMut(&str) -> Option<PathBuf>) -> Option<PathBuf> {
    default
        .filter(|exe| matches!(browser_name(exe).as_str(), "msedge" | "chrome"))
        .or_else(|| EDGE.iter().chain(CHROME).chain(OTHER_CHROMIUM).find_map(|path| find(path)))
}

/// Browsers cannot read each other's profiles. The plain name goes to the browser Vesper always used before
/// it followed the default one, so that its sign-ins are still there.
fn profile_name(app_id: &str, tv_user_agent: bool, browser: &Path) -> String {
    let name = browser_name(browser);
    if name == if tv_user_agent { "chrome" } else { "msedge" } {
        app_id.to_string()
    } else {
        format!("{app_id}.{name}")
    }
}

/// Without it a new Firefox profile opens its welcome pages over the site.
const FIREFOX_PREFS: &str = r#"user_pref("browser.aboutwelcome.enabled", false);
user_pref("browser.shell.checkDefaultBrowser", false);
user_pref("browser.startup.homepage_override.mstone", "ignore");
user_pref("datareporting.policy.dataSubmissionPolicyBypassNotification", true);
user_pref("datareporting.policy.firstRunURL", "");
user_pref("termsofuse.bypassNotification", true);
user_pref("media.eme.enabled", true);
"#;

/// The site alone, in full screen, with a profile of its own.
fn site_command(browser: &Path, url: &str, profile: &Path) -> Command {
    let mut cmd = Command::new(browser);
    if browser_name(browser) == "firefox" {
        cmd.args(["-no-remote", "-profile"]).arg(profile).args(["-kiosk", url]);
    } else {
        cmd.arg(format!("--app={url}"))
            .arg("--start-fullscreen")
            .arg("--no-first-run")
            .arg("--no-default-browser-check")
            .arg("--disable-features=Translate")
            .arg(format!("--user-data-dir={}", profile.display()));
    }
    cmd
}

/// Firefox starts through a first process that hands over to the real one and leaves.
fn firefox_pid(child: &mut Child) -> u32 {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(5) {
        if matches!(child.try_wait(), Ok(Some(_))) {
            return crate::switcher::child_of(child.id()).unwrap_or(child.id());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    child.id()
}

/// Validates a custom media app URL (only `http://` or `https://`).
pub fn sanitize_media_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    let lower = trimmed.to_ascii_lowercase();
    if !lower.starts_with("http://") && !lower.starts_with("https://") {
        return Err(tr!("L’adresse doit commencer par http:// ou https://."));
    }
    if trimmed.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(tr!("L’adresse contient des caractères invalides."));
    }
    Ok(trimmed.to_string())
}

/// The address of a site as people say it: `arte.tv` is enough.
pub fn site_url(raw: &str) -> Result<String, String> {
    let typed = raw.trim();
    let incomplete = || tr!("Adresse incomplète. Exemple : arte.tv");
    let full = if typed.contains("://") {
        typed.to_string()
    } else {
        let host = typed.split(['/', ':', '?', '#']).next().unwrap_or_default();
        let at_home = !host.contains('.') || host.parse::<std::net::Ipv4Addr>().is_ok();
        if !host.contains('.') && host != "localhost" && !typed.contains(':') {
            return Err(incomplete());
        }
        format!("{}://{typed}", if at_home { "http" } else { "https" })
    };
    let clean = sanitize_media_url(&full)?;
    tauri::Url::parse(&clean).map_err(|_| incomplete())?;
    Ok(clean)
}

fn site_host(url: &str) -> String {
    let host = tauri::Url::parse(url).ok().and_then(|u| u.host_str().map(str::to_string)).unwrap_or_default();
    host.strip_prefix("www.").map(str::to_string).unwrap_or(host)
}

/// Changes the site that has this id, or adds it under `new_id`, and returns it.
pub fn put_site(sites: &mut Vec<MediaSite>, site: MediaSite, new_id: String) -> Result<&mut MediaSite, String> {
    let url = site_url(&site.url)?;
    let name: String = site.name.trim().chars().take(60).collect();
    if name.is_empty() {
        return Err(tr!("Donnez un nom à ce site."));
    }
    let image = if crate::pictures::is_id(&site.image) { site.image } else { String::new() };
    let place = sites.iter().position(|known| known.id == site.id).unwrap_or_else(|| {
        sites.push(MediaSite { id: new_id, ..Default::default() });
        sites.len() - 1
    });
    let known = &mut sites[place];
    (known.name, known.url, known.image, known.on_discord) = (name, url, image, site.on_discord);
    Ok(known)
}

const SITE_COLORS: [&str; 8] = ["#3b6fe0", "#c2415d", "#2f8f6b", "#8a55d0", "#c9702b", "#2a8ca8", "#b0408f", "#6b7a2f"];

fn site_spec(site: &MediaSite) -> MediaAppSpec<'_> {
    let sum: usize = site_host(&site.url).bytes().map(usize::from).sum();
    MediaAppSpec {
        id: &site.id,
        name: &site.name,
        tagline: "",
        accent: SITE_COLORS[sum % SITE_COLORS.len()],
        default_url: &site.url,
        configurable_url: false,
        tv_user_agent: false,
        keys_when_installed: false,
        native_candidates: &[],
        native_args: &[],
    }
}

/// The sign-in and the cookies of a site no longer wanted, in every browser it was opened with.
pub fn forget_site(id: &str) {
    if let Err(err) = forget_profiles(&media_profiles(), id) {
        if err.kind() != std::io::ErrorKind::NotFound {
            crate::logs::error(format!("Site retiré, connexion non effacée : {err}"));
        }
    }
}

fn forget_profiles(base: &Path, id: &str) -> std::io::Result<()> {
    let of_browser = format!("{id}.");
    for entry in std::fs::read_dir(base)?.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name == id || name.starts_with(&of_browser) {
            std::fs::remove_dir_all(entry.path())?;
        }
    }
    Ok(())
}

pub fn list_media_apps(custom_urls: &HashMap<String, String>, sites: &[MediaSite]) -> Vec<MediaAppItem> {
    let added = sites.iter().map(|site| {
        let spec = site_spec(site);
        MediaAppItem {
            id: site.id.clone(),
            name: site.name.clone(),
            tagline: site_host(&site.url),
            accent: spec.accent.to_string(),
            url: site.url.clone(),
            default_url: site.url.clone(),
            configurable_url: false,
            installed: false,
            control: control_of(&spec, false),
            launch_kind: "web".to_string(),
            native_path: None,
            needs_chrome: false,
            custom: true,
            image: site.image.clone(),
            on_discord: site.on_discord,
        }
    });
    CATALOG
        .iter()
        .map(|spec| {
            let native = find_native_exe(spec.native_candidates);
            let url = custom_urls
                .get(spec.id)
                .filter(|u| !u.trim().is_empty())
                .cloned()
                .unwrap_or_else(|| spec.default_url.to_string());
            MediaAppItem {
                id: spec.id.to_string(),
                name: spec.name.to_string(),
                tagline: crate::lang::text(spec.tagline).to_string(),
                accent: spec.accent.to_string(),
                url,
                default_url: spec.default_url.to_string(),
                configurable_url: spec.configurable_url,
                installed: native.is_some(),
                control: control_of(spec, native.is_some()),
                launch_kind: if native.is_some() {
                    "native".to_string()
                } else {
                    "web".to_string()
                },
                needs_chrome: native.is_none()
                    && spec.tv_user_agent
                    && pick_browser(true, default_browser(), |path| find_native_exe(&[path])).is_none(),
                native_path: native.map(|p| p.to_string_lossy().into_owned()),
                custom: false,
                image: String::new(),
                on_discord: false,
            }
        })
        .chain(added)
        .collect()
}

pub struct LaunchedMediaApp {
    pub name: String,
    pub pid: u32,
    pub exe_path: String,
    pub control: &'static str,
    pub pad_profile: Option<PointerProfile>,
    pub in_browser: bool,
    /// Its window was still there: nothing was started
    pub already_open: bool,
    /// Added by the user: its name stays on this PC, unless `MediaSite::on_discord`
    pub custom: bool,
}

/// Browser processes opened for each app, to come back to them instead of opening a second window
static OPENED: Mutex<Option<HashMap<String, (u32, String)>>> = Mutex::new(None);

pub fn still_open(app_id: &str) -> Option<(u32, String)> {
    let opened = OPENED.lock().unwrap_or_else(|e| e.into_inner());
    let (pid, exe) = opened.as_ref()?.get(app_id)?.clone();
    let target = crate::switcher::WatchTarget::Process {
        pid,
        exe: exe.clone(),
    };
    (!crate::switcher::find_game_pids(&target).is_empty()).then_some((pid, exe))
}

fn media_profiles() -> PathBuf {
    let base = env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(env::temp_dir);
    base.join("com.vesper.tv").join("media-profiles")
}

/// The new Stremio stops with an error on any option it does not know, `--fullscreen` included.
fn native_args_for(spec: &MediaAppSpec, exe: &Path) -> &'static [&'static str] {
    let new_stremio = exe
        .file_stem()
        .is_some_and(|name| name.eq_ignore_ascii_case("stremio-shell-ng"));
    if new_stremio {
        &[]
    } else {
        spec.native_args
    }
}

/// Did it stop at once with an error? Leaving without one is normal: it was already open.
fn failed_at_start(child: &mut Child) -> bool {
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(700) {
        if let Ok(Some(status)) = child.try_wait() {
            return !status.success();
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

/// An app already open shows its window and the new process stops at once: the one to follow is the first.
fn running_pid(child: &mut Child, exe: &Path) -> u32 {
    if matches!(child.try_wait(), Ok(Some(_))) {
        let target = WatchTarget::ExactExe(exe.to_string_lossy().into_owned());
        let same = |path: &str| process_path_matches_target(path, &target);
        if let Some(pid) = pids_where(same).first() {
            return *pid;
        }
    }
    child.id()
}

pub fn launch_media_app_process(
    app_id: &str,
    custom_urls: &HashMap<String, String>,
    sites: &[MediaSite],
) -> Result<LaunchedMediaApp, String> {
    let site = sites.iter().find(|s| s.id == app_id).map(site_spec);
    let custom = site.is_some();
    let spec = CATALOG
        .iter()
        .find(|s| s.id == app_id)
        .or(site.as_ref())
        .ok_or_else(|| crate::lang::technical(format!("Application multimédia inconnue : {app_id}")))?;

    // 1. Prefer native desktop application when installed
    if let Some(exe) = find_native_exe(spec.native_candidates) {
        let mut cmd = Command::new(&exe);
        cmd.args(native_args_for(spec, &exe));
        if let Some(dir) = exe.parent() {
            cmd.current_dir(dir);
        }
        let mut child = cmd
            .spawn()
            .map_err(|e| tr!("Impossible d’ouvrir {app} : {e}", app = spec.name, e))?;
        if failed_at_start(&mut child) {
            return Err(tr!("{app} s’est fermé aussitôt ouvert.", app = spec.name));
        }
        return Ok(LaunchedMediaApp {
            name: spec.name.to_string(),
            pid: running_pid(&mut child, &exe),
            exe_path: exe.to_string_lossy().into_owned(),
            control: control_of(spec, true),
            pad_profile: pad_profile(spec, true),
            in_browser: false,
            already_open: false,
            custom,
        });
    }

    let control = control_of(spec, false);
    if let Some((pid, exe_path)) = still_open(spec.id) {
        return Ok(LaunchedMediaApp {
            name: spec.name.to_string(),
            pid,
            exe_path,
            control,
            pad_profile: pad_profile(spec, false),
            in_browser: true,
            already_open: true,
            custom,
        });
    }

    // 2. Otherwise launch a dedicated borderless fullscreen browser window
    let browser = pick_browser(spec.tv_user_agent, default_browser(), |path| find_native_exe(&[path])).ok_or_else(|| {
        if spec.tv_user_agent {
            tr!("{app} a besoin de Google Chrome : Edge ouvre le site pour ordinateur.", app = spec.name)
        } else {
            tr!("Microsoft Edge ou Chrome est requis pour ouvrir les applications web en plein écran.")
        }
    })?;

    let url = custom_urls
        .get(spec.id)
        .filter(|u| !u.trim().is_empty())
        .map(String::as_str)
        .unwrap_or(spec.default_url);
    let clean_url = sanitize_media_url(url)?;
    let profile_dir = media_profiles().join(profile_name(spec.id, spec.tv_user_agent, &browser));
    let _ = std::fs::create_dir_all(&profile_dir);
    let firefox = browser_name(&browser) == "firefox";
    if firefox {
        let _ = std::fs::write(profile_dir.join("user.js"), FIREFOX_PREFS);
    }

    let mut cmd = site_command(&browser, &clean_url, &profile_dir);

    if spec.tv_user_agent {
        cmd.arg(format!("--user-agent={YOUTUBE_TV_UA}"));
    }

    let started = if spec.tv_user_agent {
        crate::tv_page::spawn(&mut cmd, clean_url)
    } else {
        cmd.spawn()
    };
    let mut child = started.map_err(|e| tr!("Impossible d’ouvrir {app} : {e}", app = spec.name, e))?;

    let pid = if firefox { firefox_pid(&mut child) } else { child.id() };
    let exe_path = browser.to_string_lossy().into_owned();
    OPENED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_default()
        .insert(spec.id.to_string(), (pid, exe_path.clone()));
    Ok(LaunchedMediaApp {
        name: spec.name.to_string(),
        pid,
        exe_path,
        control,
        pad_profile: pad_profile(spec, false),
        in_browser: true,
        already_open: false,
        custom,
    })
}

/// Opens a page that handles the controller itself, in full screen, with a profile that keeps its sign-in.
/// `name` is the one told in an error.
pub fn open_game_page(profile: &str, name: &str, url: &str) -> Result<(u32, String), String> {
    let browser = pick_chromium(default_browser(), |path| find_native_exe(&[path]))
        .ok_or_else(|| tr!("Microsoft Edge ou Chrome est requis pour ouvrir les applications web en plein écran."))?;
    let folder = media_profiles().join(profile_name(profile, false, &browser));
    let _ = std::fs::create_dir_all(&folder);
    let child = site_command(&browser, &sanitize_media_url(url)?, &folder)
        .arg("--autoplay-policy=no-user-gesture-required") // the game starts without a click, and its sound with it
        .spawn()
        .map_err(|e| tr!("Impossible d’ouvrir {app} : {e}", app = name, e))?;
    Ok((child.id(), browser.to_string_lossy().into_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_new_stremio_refuses_unknown_options() {
        let stremio = CATALOG.iter().find(|s| s.id == "stremio").unwrap();
        assert!(native_args_for(stremio, Path::new(r"C:\Stremio\stremio-shell-ng.exe")).is_empty());
        assert_eq!(native_args_for(stremio, Path::new(r"C:\Stremio-4\stremio.exe")), ["--fullscreen"]);
        let plex = CATALOG.iter().find(|s| s.id == "plex").unwrap();
        assert_eq!(native_args_for(plex, Path::new(r"C:\Plex\Plex HTPC.exe")), ["--fullscreen"]);
    }

    #[cfg(windows)]
    #[test]
    fn an_app_that_stops_at_once_with_an_error_is_not_opened() {
        let run = |code: &str| {
            let mut child = Command::new("cmd").args(["/C", "exit", code]).spawn().unwrap();
            failed_at_start(&mut child)
        };
        assert!(run("2"));
        // Already open: the new process hands over to the first one and leaves
        assert!(!run("0"));
    }

    #[test]
    fn catalog_contains_expected_living_room_apps() {
        let apps = list_media_apps(&HashMap::new(), &[]);
        let ids: Vec<&str> = apps.iter().map(|a| a.id.as_str()).collect();
        for expected in [
            "youtube_tv",
            "stremio",
            "plex",
            "jellyfin",
            "twitch",
            "netflix",
            "crunchyroll",
            "disney_plus",
            "prime_video",
            "canal_plus",
        ] {
            assert!(ids.contains(&expected), "missing {expected}");
        }
    }

    #[test]
    fn each_app_says_how_the_controller_drives_it() {
        let apps = list_media_apps(&HashMap::new(), &[]);
        let control = |id: &str| apps.iter().find(|a| a.id == id).unwrap().control;
        assert_eq!(control("youtube_tv"), "remote");
        assert_eq!(control("netflix"), "mouse");
        let profile = |id: &str| pad_profile(CATALOG.iter().find(|s| s.id == id).unwrap(), true);
        assert_eq!(profile("plex"), None, "an installed app handles the controller itself");
        assert_eq!(profile("stremio"), Some(PointerProfile::AppRemote));
        let stremio = CATALOG.iter().find(|s| s.id == "stremio").unwrap();
        assert_eq!(control_of(stremio, true), "mouse");
        assert_eq!(control_of(stremio, false), "mouse");
    }

    #[test]
    fn youtube_sees_a_recent_tv() {
        assert!(YOUTUBE_TV_UA.contains("Cobalt/"), "{YOUTUBE_TV_UA}");
    }

    /// The browser chosen on a PC that has `installed`, as the name of its program
    fn chosen(tv: bool, default: Option<&str>, installed: &[&str]) -> Option<String> {
        let default = default.map(|name| PathBuf::from(format!(r"D:\Mine\{name}.exe")));
        let found = pick_browser(tv, default, |path| {
            installed.iter().any(|name| path.ends_with(&format!("\\{name}.exe"))).then(|| PathBuf::from(path))
        })?;
        Some(crate::launch::stem(&found.to_string_lossy()))
    }

    #[test]
    fn sites_open_in_the_default_browser() {
        for name in ["firefox", "chrome", "brave", "vivaldi", "msedge"] {
            assert_eq!(chosen(false, Some(name), &["msedge", "chrome"]).as_deref(), Some(name));
        }
        // Unknown to Vesper, or none: it could not be opened in full screen
        assert_eq!(chosen(false, Some("openwith"), &["msedge", "chrome"]).as_deref(), Some("msedge"));
        assert_eq!(chosen(false, None, &["chrome"]).as_deref(), Some("chrome"));
        assert_eq!(chosen(false, None, &[]), None);
    }

    #[test]
    fn opera_opens_youtube_tv_only() {
        assert_eq!(chosen(false, Some("opera"), &["msedge", "opera"]).as_deref(), Some("msedge"));
        assert_eq!(chosen(false, Some("opera"), &["opera", "brave"]).as_deref(), Some("brave"));
        assert_eq!(chosen(false, Some("opera"), &["opera"]), None);
        assert_eq!(chosen(true, Some("opera"), &["msedge", "chrome"]).as_deref(), Some("opera"));
        assert_eq!(chosen(true, Some("msedge"), &["msedge", "opera"]).as_deref(), Some("opera"));
    }

    #[test]
    fn luna_opens_in_edge_or_chrome_only() {
        let chosen = |default: &str, installed: &[&str]| {
            let found = pick_chromium(Some(PathBuf::from(format!(r"D:\Mine\{default}.exe"))), |path| {
                installed.iter().any(|name| path.ends_with(&format!("\\{name}.exe"))).then(|| PathBuf::from(path))
            })?;
            Some(crate::launch::stem(&found.to_string_lossy()))
        };
        assert_eq!(chosen("chrome", &["msedge"]).as_deref(), Some("chrome"));
        assert_eq!(chosen("firefox", &["chrome", "msedge"]).as_deref(), Some("msedge"));
        assert_eq!(chosen("firefox", &["brave"]).as_deref(), Some("brave"));
        assert_eq!(chosen("opera", &["opera"]), None);
        assert_eq!(chosen("firefox", &[]), None);
    }

    #[test]
    fn youtube_tv_opens_in_the_default_browser_only_when_it_can() {
        assert_eq!(chosen(true, Some("brave"), &["chrome"]).as_deref(), Some("brave"));
        // Edge replaces the TV identity on youtube.com, Firefox has no such option
        for name in ["msedge", "firefox"] {
            assert_eq!(chosen(true, Some(name), &["msedge", "chrome"]).as_deref(), Some("chrome"));
            assert_eq!(chosen(true, Some(name), &["msedge", "brave"]).as_deref(), Some("brave"));
            assert_eq!(chosen(true, Some(name), &["msedge"]), None);
        }
    }

    #[test]
    fn browsers_never_share_a_profile_and_known_sign_ins_are_kept() {
        let folder = |tv, exe: &str| profile_name("app", tv, Path::new(exe));
        assert_eq!(folder(false, r"C:\msedge.exe"), "app");
        assert_eq!(folder(true, r"C:\chrome.exe"), "app");
        assert_eq!(folder(false, r"C:\chrome.exe"), "app.chrome");
        assert_eq!(folder(true, r"C:\brave.exe"), "app.brave");
        assert_eq!(folder(false, r"C:\firefox.exe"), "app.firefox");
    }

    #[test]
    fn a_forgotten_site_leaves_no_sign_in_in_any_browser() {
        let base = env::temp_dir().join(format!("vesper-forget-{}", std::process::id()));
        for name in ["site-1", "site-1.chrome", "site-1.firefox", "site-10", "site-10.chrome"] {
            std::fs::create_dir_all(base.join(name)).unwrap();
        }
        forget_profiles(&base, "site-1").unwrap();
        let mut left: Vec<_> = std::fs::read_dir(&base).unwrap().map(|e| e.unwrap().file_name()).collect();
        left.sort();
        std::fs::remove_dir_all(&base).unwrap();
        assert_eq!(left, ["site-10", "site-10.chrome"]);
    }

    #[test]
    fn firefox_opens_full_screen_with_its_own_profile() {
        let args = |exe: &str| -> Vec<String> {
            let cmd = site_command(Path::new(exe), "https://arte.tv", Path::new("P"));
            cmd.get_args().map(|a| a.to_string_lossy().into_owned()).collect()
        };
        assert_eq!(args(r"C:\firefox.exe"), ["-no-remote", "-profile", "P", "-kiosk", "https://arte.tv"]);
        assert!(args(r"C:\brave.exe").contains(&"--app=https://arte.tv".to_string()));
    }

    /// Opens Firefox for a few seconds (hidden, it does not hand over): `VESPER_FIREFOX=…\\firefox.exe cargo test -- --ignored the_firefox_followed`
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn the_firefox_followed_is_the_one_that_stays_open() {
        let exe = PathBuf::from(env::var_os("VESPER_FIREFOX").expect("VESPER_FIREFOX"));
        let profile = env::temp_dir().join(format!("vesper-firefox-{}", std::process::id()));
        std::fs::create_dir_all(&profile).unwrap();
        std::fs::write(profile.join("user.js"), FIREFOX_PREFS).unwrap();
        let mut child = site_command(&exe, "about:blank", &profile).spawn().unwrap();
        let pid = firefox_pid(&mut child);
        std::thread::sleep(Duration::from_secs(4));
        let target = WatchTarget::Process { pid, exe: exe.to_string_lossy().into_owned() };
        let open = crate::switcher::find_game_pids(&target);
        let _ = Command::new("taskkill").args(["/F", "/T", "/PID", &pid.to_string()]).output();
        std::thread::sleep(Duration::from_secs(1));
        let _ = std::fs::remove_dir_all(profile);
        assert_eq!(open, [pid]);
        assert_ne!(pid, child.id());
    }

    /// `cargo test -- --ignored --nocapture the_default_browser`
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn the_default_browser_is_found() {
        let found = default_browser();
        println!("{found:?}");
        assert!(found.is_some());
    }

    #[test]
    fn sanitizes_media_urls_and_rejects_bad_schemes() {
        assert_eq!(
            sanitize_media_url("  http://192.168.1.20:8096  ").unwrap(),
            "http://192.168.1.20:8096"
        );
        assert_eq!(sanitize_media_url("").unwrap(), "");
        assert!(sanitize_media_url("javascript:alert(1)").is_err());
        assert!(sanitize_media_url("file:///C:/Windows").is_err());
        assert!(sanitize_media_url("https://example.com/a b").is_err());
    }

    #[test]
    fn applies_custom_url_override() {
        let mut urls = HashMap::new();
        urls.insert("jellyfin".to_string(), "http://192.168.1.50:8096".to_string());
        let apps = list_media_apps(&urls, &[]);
        let jf = apps.iter().find(|a| a.id == "jellyfin").unwrap();
        assert_eq!(jf.url, "http://192.168.1.50:8096");
    }

    #[test]
    fn a_site_is_typed_as_people_say_it() {
        assert_eq!(site_url(" arte.tv ").unwrap(), "https://arte.tv");
        assert_eq!(site_url("www.france.tv/series").unwrap(), "https://www.france.tv/series");
        assert_eq!(site_url("http://example.com").unwrap(), "http://example.com");
        // At home, there is no certificate
        assert_eq!(site_url("192.168.1.20:8096").unwrap(), "http://192.168.1.20:8096");
        assert_eq!(site_url("nas:5000/video").unwrap(), "http://nas:5000/video");
        assert_eq!(site_url("localhost").unwrap(), "http://localhost");
        for wrong in ["", "  ", "arte", "arte tv", "javascript:alert(1)", "file:///C:/Windows", "https://"] {
            assert!(site_url(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn a_site_is_added_then_changed() {
        let site = |id: &str, name: &str, url: &str| MediaSite { id: id.into(), name: name.into(), url: url.into(), ..Default::default() };
        let mut sites = Vec::new();
        put_site(&mut sites, site("", " Arte ", "arte.tv"), "site-1".into()).unwrap();
        assert_eq!(sites, [site("site-1", "Arte", "https://arte.tv")]);
        put_site(&mut sites, site("site-1", "Arte Concert", "arte.tv/concert"), "site-2".into()).unwrap();
        assert_eq!(sites, [site("site-1", "Arte Concert", "https://arte.tv/concert")]);
        // The id becomes a folder name: only Vesper chooses it
        put_site(&mut sites, site("..\\autre", "Nom", "example.com"), "site-3".into()).unwrap();
        assert_eq!(sites[1].id, "site-3");
        // Its picture too: any other name is refused
        for (image, kept) in [("18f3a", "18f3a"), ("..\\secret", ""), ("", "")] {
            let wanted = MediaSite { image: image.into(), ..site("site-3", "Nom", "example.com") };
            assert_eq!(put_site(&mut sites, wanted, "site-4".into()).unwrap().image, kept);
        }
        // Hidden from Discord until the user says otherwise
        assert!(!sites[1].on_discord);
        let shown = MediaSite { on_discord: true, ..site("site-3", "Nom", "example.com") };
        assert!(put_site(&mut sites, shown, "site-4".into()).unwrap().on_discord);
        assert!(put_site(&mut sites, site("", " ", "arte.tv"), "site-4".into()).is_err());
        assert_eq!(sites.len(), 2);
    }

    #[test]
    fn a_site_follows_the_apps_and_is_driven_like_a_mouse() {
        let sites = [MediaSite { id: "site-1".into(), name: "Arte".into(), url: "https://www.arte.tv/fr".into(), image: "18f3a".into(), on_discord: true }];
        let apps = list_media_apps(&HashMap::new(), &sites);
        assert_eq!(apps.len(), CATALOG.len() + 1);
        let arte = apps.last().unwrap();
        assert_eq!((arte.name.as_str(), arte.tagline.as_str(), arte.control), ("Arte", "arte.tv", "mouse"));
        assert!(arte.custom && !apps[0].custom);
        assert_eq!((arte.image.as_str(), apps[0].image.as_str()), ("18f3a", ""));
        assert!(arte.on_discord && !apps[0].on_discord);
    }
}
