//! PS5-style living-room Multimedia apps (YouTube TV, Stremio, Plex, Jellyfin, Twitch, Netflix, Crunchyroll).
//!
//! Automatically detects native desktop installations when present and otherwise launches a clean
//! borderless fullscreen `--app` window (Edge or Chrome) with an isolated per-app profile so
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
    /// It only opens with Google Chrome, which is not on this PC
    pub needs_chrome: bool,
    /// Added by the user: see `MediaSite`
    pub custom: bool,
    /// See `MediaSite::image`
    pub image: String,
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

/// Edge has its own list of identities per site and ignores `--user-agent` on youtube.com, which then
/// sends the desktop site: a TV interface needs Chrome.
fn pick_browser(
    tv_user_agent: bool,
    mut find: impl FnMut(&str) -> Option<PathBuf>,
) -> Option<PathBuf> {
    let edge = if tv_user_agent { &[][..] } else { EDGE };
    edge.iter().chain(CHROME).find_map(|path| find(path))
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
    (known.name, known.url, known.image) = (name, url, image);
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

/// The sign-in and the cookies of a site no longer wanted.
pub fn forget_site(id: &str) {
    if let Err(err) = std::fs::remove_dir_all(media_profile_dir(id)) {
        if err.kind() != std::io::ErrorKind::NotFound {
            crate::logs::error(format!("Site retiré, connexion non effacée : {err}"));
        }
    }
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
                    && pick_browser(true, |path| find_native_exe(&[path])).is_none(),
                native_path: native.map(|p| p.to_string_lossy().into_owned()),
                custom: false,
                image: String::new(),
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
    /// Added by the user: its name stays on this PC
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

fn media_profile_dir(app_id: &str) -> PathBuf {
    let base = env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(env::temp_dir);
    base.join("com.vesper.tv").join("media-profiles").join(app_id)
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

    // 2. Otherwise launch a dedicated borderless fullscreen Edge/Chrome app window
    let browser = pick_browser(spec.tv_user_agent, |path| find_native_exe(&[path])).ok_or_else(|| {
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
    let profile_dir = media_profile_dir(spec.id);
    let _ = std::fs::create_dir_all(&profile_dir);

    let mut cmd = Command::new(&browser);
    cmd.arg(format!("--app={clean_url}"))
        .arg("--start-fullscreen")
        .arg("--no-first-run")
        .arg("--no-default-browser-check")
        .arg("--disable-features=Translate")
        .arg(format!("--user-data-dir={}", profile_dir.display()));

    if spec.tv_user_agent {
        cmd.arg(format!("--user-agent={YOUTUBE_TV_UA}"));
    }

    let started = if spec.tv_user_agent {
        crate::tv_page::spawn(&mut cmd, clean_url)
    } else {
        cmd.spawn()
    };
    let child = started.map_err(|e| tr!("Impossible d’ouvrir {app} : {e}", app = spec.name, e))?;

    let exe_path = browser.to_string_lossy().into_owned();
    OPENED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_default()
        .insert(spec.id.to_string(), (child.id(), exe_path.clone()));
    Ok(LaunchedMediaApp {
        name: spec.name.to_string(),
        pid: child.id(),
        exe_path,
        control,
        pad_profile: pad_profile(spec, false),
        in_browser: true,
        already_open: false,
        custom,
    })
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

    #[test]
    fn youtube_tv_never_opens_in_edge() {
        // Edge replaces the TV identity on youtube.com: the desktop site opens instead
        let everything = |_: &str| Some(PathBuf::from("found"));
        let only_edge = |path: &str| path.contains("Edge").then(|| PathBuf::from(path));
        let only_chrome = |path: &str| path.contains("Chrome").then(|| PathBuf::from(path));

        let mut asked = Vec::new();
        pick_browser(true, |path| {
            asked.push(path.to_string());
            everything(path)
        });
        assert!(asked[0].contains("Chrome"), "{asked:?}");
        assert!(pick_browser(true, only_edge).is_none());
        assert!(pick_browser(true, only_chrome).is_some());

        assert!(pick_browser(false, only_edge).is_some());
        assert!(pick_browser(false, only_chrome).is_some());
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
        assert!(put_site(&mut sites, site("", " ", "arte.tv"), "site-4".into()).is_err());
        assert_eq!(sites.len(), 2);
    }

    #[test]
    fn a_site_follows_the_apps_and_is_driven_like_a_mouse() {
        let sites = [MediaSite { id: "site-1".into(), name: "Arte".into(), url: "https://www.arte.tv/fr".into(), image: "18f3a".into() }];
        let apps = list_media_apps(&HashMap::new(), &sites);
        assert_eq!(apps.len(), CATALOG.len() + 1);
        let arte = apps.last().unwrap();
        assert_eq!((arte.name.as_str(), arte.tagline.as_str(), arte.control), ("Arte", "arte.tv", "mouse"));
        assert!(arte.custom && !apps[0].custom);
        assert_eq!((arte.image.as_str(), apps[0].image.as_str()), ("18f3a", ""));
    }
}
