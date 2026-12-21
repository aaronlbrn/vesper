//! PS5-style living-room Multimedia apps (YouTube TV, Stremio, Plex, Jellyfin, Twitch, Netflix, Crunchyroll).
//!
//! Automatically detects native desktop installations when present and otherwise launches a clean
//! borderless fullscreen `--app` window (Edge or Chrome) with an isolated per-app profile so
//! logins persist and Vesper can track/resume/close the app cleanly via the PS/Guide button.

use serde::Serialize;
use std::collections::HashMap;
use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

const YOUTUBE_TV_UA: &str = "Mozilla/5.0 (SMART-TV; LINUX; Tizen 6.0) AppleWebKit/537.36 (KHTML, like Gecko) 85.0.4183.93/6.0 TV Safari/537.36";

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
}

struct MediaAppSpec {
    id: &'static str,
    name: &'static str,
    tagline: &'static str,
    accent: &'static str,
    default_url: &'static str,
    configurable_url: bool,
    tv_user_agent: bool,
    native_candidates: &'static [&'static str],
    native_args: &'static [&'static str],
}

const CATALOG: &[MediaAppSpec] = &[
    MediaAppSpec {
        id: "youtube_tv",
        name: "YouTube TV",
        tagline: "Interface TV 10-foot navigable à la manette",
        accent: "#ff3b30",
        default_url: "https://www.youtube.com/tv",
        configurable_url: false,
        tv_user_agent: true,
        native_candidates: &[],
        native_args: &[],
    },
    MediaAppSpec {
        id: "stremio",
        name: "Stremio",
        tagline: "Films, séries et extensions en plein écran",
        accent: "#7b5bf5",
        default_url: "https://web.stremio.com",
        configurable_url: false,
        tv_user_agent: false,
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
        tagline: "Votre médiathèque cinéma à la maison",
        accent: "#e5a00d",
        default_url: "https://app.plex.tv",
        configurable_url: true,
        tv_user_agent: false,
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
        tagline: "Serveur média libre et local",
        accent: "#00a4dc",
        default_url: "http://localhost:8096",
        configurable_url: true,
        tv_user_agent: false,
        native_candidates: &[
            "%PROGRAMFILES%\\Jellyfin\\Jellyfin Media Player\\JellyfinMediaPlayer.exe",
            "%LOCALAPPDATA%\\Programs\\Jellyfin\\Jellyfin Media Player\\JellyfinMediaPlayer.exe",
        ],
        native_args: &["--fullscreen"],
    },
    MediaAppSpec {
        id: "twitch",
        name: "Twitch",
        tagline: "Streams en direct et rediffusions",
        accent: "#9146ff",
        default_url: "https://www.twitch.tv",
        configurable_url: false,
        tv_user_agent: false,
        native_candidates: &[],
        native_args: &[],
    },
    MediaAppSpec {
        id: "netflix",
        name: "Netflix",
        tagline: "Séries, films et documentaires",
        accent: "#e50914",
        default_url: "https://www.netflix.com",
        configurable_url: false,
        tv_user_agent: false,
        native_candidates: &[],
        native_args: &[],
    },
    MediaAppSpec {
        id: "crunchyroll",
        name: "Crunchyroll",
        tagline: "Anime en simulcast et catalogue VOSTFR",
        accent: "#f47521",
        default_url: "https://www.crunchyroll.com",
        configurable_url: false,
        tv_user_agent: false,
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

fn find_chromium_browser() -> Option<PathBuf> {
    const BROWSERS: &[&str] = &[
        "%PROGRAMFILES(X86)%\\Microsoft\\Edge\\Application\\msedge.exe",
        "%PROGRAMFILES%\\Microsoft\\Edge\\Application\\msedge.exe",
        "%PROGRAMFILES%\\Google\\Chrome\\Application\\chrome.exe",
        "%PROGRAMFILES(X86)%\\Google\\Chrome\\Application\\chrome.exe",
        "%LOCALAPPDATA%\\Google\\Chrome\\Application\\chrome.exe",
    ];
    find_native_exe(BROWSERS)
}

/// Validates a custom media app URL (only `http://` or `https://`).
pub fn sanitize_media_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    let lower = trimmed.to_ascii_lowercase();
    if !lower.starts_with("http://") && !lower.starts_with("https://") {
        return Err("L’adresse doit commencer par http:// ou https://.".to_string());
    }
    if trimmed.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err("L’adresse contient des caractères invalides.".to_string());
    }
    Ok(trimmed.to_string())
}

pub fn list_media_apps(custom_urls: &HashMap<String, String>) -> Vec<MediaAppItem> {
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
                tagline: spec.tagline.to_string(),
                accent: spec.accent.to_string(),
                url,
                default_url: spec.default_url.to_string(),
                configurable_url: spec.configurable_url,
                installed: native.is_some(),
                launch_kind: if native.is_some() {
                    "native".to_string()
                } else {
                    "web".to_string()
                },
                native_path: native.map(|p| p.to_string_lossy().into_owned()),
            }
        })
        .collect()
}

pub struct LaunchedMediaApp {
    pub name: String,
    pub pid: u32,
    pub exe_path: String,
    pub install_dir: Option<String>,
    /// True when launched as a non-TV web page (Netflix, Twitch, Crunchyroll, web Plex/Jellyfin)
    /// that benefits from Vesper's automatic gamepad Media Remote mode.
    pub needs_media_remote: bool,
}

fn media_profile_dir(app_id: &str) -> PathBuf {
    let base = env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(env::temp_dir);
    base.join("com.vesper.tv").join("media-profiles").join(app_id)
}

pub fn launch_media_app_process(
    app_id: &str,
    custom_urls: &HashMap<String, String>,
) -> Result<LaunchedMediaApp, String> {
    let spec = CATALOG
        .iter()
        .find(|s| s.id == app_id)
        .ok_or_else(|| format!("Application multimédia inconnue : {app_id}"))?;

    // 1. Prefer native desktop application when installed
    if let Some(exe) = find_native_exe(spec.native_candidates) {
        let mut cmd = Command::new(&exe);
        cmd.args(spec.native_args);
        if let Some(dir) = exe.parent() {
            cmd.current_dir(dir);
        }
        let child = cmd
            .spawn()
            .map_err(|e| format!("Impossible de lancer {} : {e}", spec.name))?;
        let install_dir = exe.parent().map(|p| p.to_string_lossy().into_owned());
        return Ok(LaunchedMediaApp {
            name: spec.name.to_string(),
            pid: child.id(),
            exe_path: exe.to_string_lossy().into_owned(),
            install_dir,
            needs_media_remote: false,
        });
    }

    // 2. Otherwise launch a dedicated borderless fullscreen Edge/Chrome app window
    let browser = find_chromium_browser().ok_or_else(|| {
        "Microsoft Edge ou Chrome est requis pour ouvrir les applications web en plein écran."
            .to_string()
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

    let child = cmd
        .spawn()
        .map_err(|e| format!("Impossible d’ouvrir {} : {e}", spec.name))?;

    Ok(LaunchedMediaApp {
        name: spec.name.to_string(),
        pid: child.id(),
        exe_path: browser.to_string_lossy().into_owned(),
        install_dir: Path::new(&browser)
            .parent()
            .map(|p| p.to_string_lossy().into_owned()),
        needs_media_remote: !spec.tv_user_agent,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_contains_expected_living_room_apps() {
        let apps = list_media_apps(&HashMap::new());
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
        let apps = list_media_apps(&urls);
        let jf = apps.iter().find(|a| a.id == "jellyfin").unwrap();
        assert_eq!(jf.url, "http://192.168.1.50:8096");
    }
}
