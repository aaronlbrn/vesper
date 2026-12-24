//! Silent background auto-updater powered by `tauri-plugin-updater` and GitHub Releases.
//!
//! Checks `https://github.com/aaronlbrn/vesper/releases/latest/download/latest.json` shortly
//! after startup, verifies the cryptographic minisign signature against `VESPER_UPDATER_PUBKEY`,
//! downloads the installer silently in the background, and applies it on restart (or immediately
//! when the user clicks "Redémarrer pour mettre à jour"). A PC always turned off with Vesper open never lets it
//! install on quit: the installer is also kept on disk, for the next start.

use crate::{logs, overlay, update_screen};
use base64::Engine;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime};
use tauri::{AppHandle, Emitter, Url};
use tauri_plugin_updater::{Update, UpdaterExt};
use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SHUTTINGDOWN};

pub const UPDATE_ENDPOINT: &str =
    "https://github.com/aaronlbrn/vesper/releases/latest/download/latest.json";

/// Public minisign key injected at release build time via `VESPER_UPDATER_PUBKEY`.
/// Empty in local unsigned dev builds so development and tests never fail.
fn configured_pubkey() -> Option<&'static str> {
    option_env!("VESPER_UPDATER_PUBKEY")
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

pub fn is_configured() -> bool {
    configured_pubkey().is_some()
}

#[derive(Debug, Clone, Serialize)]
pub struct AppUpdateStatus {
    pub current_version: String,
    /// "idle" | "checking" | "downloading" | "ready" | "up_to_date" | "unconfigured" | "error"
    pub state: String,
    pub version: Option<String>,
    pub notes: Option<String>,
    pub progress: Option<u8>,
    pub message: Option<String>,
}

impl AppUpdateStatus {
    fn base(state: &str) -> Self {
        Self {
            current_version: env!("CARGO_PKG_VERSION").to_string(),
            state: state.to_string(),
            version: None,
            notes: None,
            progress: None,
            message: None,
        }
    }
}

static STATUS: OnceLock<Mutex<AppUpdateStatus>> = OnceLock::new();
static PENDING: OnceLock<Mutex<Option<(Update, Vec<u8>)>>> = OnceLock::new();

fn status_lock() -> &'static Mutex<AppUpdateStatus> {
    STATUS.get_or_init(|| Mutex::new(AppUpdateStatus::base("idle")))
}

fn pending_lock() -> &'static Mutex<Option<(Update, Vec<u8>)>> {
    PENDING.get_or_init(|| Mutex::new(None))
}

pub fn current_status() -> AppUpdateStatus {
    status_lock()
        .lock()
        .map(|g| g.clone())
        .unwrap_or_else(|_| AppUpdateStatus::base("idle"))
}

fn publish(app: &AppHandle, next: AppUpdateStatus) -> AppUpdateStatus {
    if let Ok(mut guard) = status_lock().lock() {
        *guard = next.clone();
    }
    let _ = app.emit("vesper://app-update", &next);
    next
}

/// Vesper may stay open for days. Without internet, the next try comes sooner.
fn next_check(state: &str) -> Duration {
    Duration::from_secs(if state == "error" { 3600 } else { 24 * 3600 })
}

/// The installer waiting on disk for the next start.
#[derive(Serialize, Deserialize)]
struct Kept {
    version: String,
    signature: String,
}

fn kept_folder() -> PathBuf {
    crate::settings::data_dir().join("mise-a-jour")
}

const INSTALLER: &str = "installeur.exe";
const KEPT: &str = "installeur.json";
/// Version already tried at a start: an installer that fails must not come back every morning
const TRIED: &str = "essayee.txt";

fn keep(folder: &Path, kept: &Kept, bytes: &[u8]) -> std::io::Result<()> {
    std::fs::create_dir_all(folder)?;
    // The description comes last: without it, a half-written installer is never used
    let _ = std::fs::remove_file(folder.join(KEPT));
    std::fs::write(folder.join(INSTALLER), bytes)?;
    std::fs::write(folder.join(KEPT), serde_json::to_vec(kept)?)
}

fn forget_kept(folder: &Path) {
    for name in [KEPT, INSTALLER, update_screen::FILE] {
        let _ = std::fs::remove_file(folder.join(name));
    }
}

/// The kept installer, if it is newer than this Vesper, untouched since its download and never tried.
/// A new version is tried once.
fn take_kept(folder: &Path, current: &str, pubkey: &str) -> Option<(PathBuf, String)> {
    let described = std::fs::read(folder.join(KEPT)).ok().and_then(|json| serde_json::from_slice::<Kept>(&json).ok());
    let Some(kept) = described else {
        // The installer of the update that has just been done
        forget_kept(folder);
        return None;
    };
    let tried = std::fs::read_to_string(folder.join(TRIED)).unwrap_or_default();
    let path = folder.join(INSTALLER);
    let good = is_newer(&kept.version, current)
        && tried != kept.version
        && std::fs::read(&path).is_ok_and(|bytes| is_signed(&bytes, &kept.signature, pubkey));
    if !good || std::fs::write(folder.join(TRIED), &kept.version).is_err() {
        forget_kept(folder);
        return None;
    }
    let _ = std::fs::remove_file(folder.join(KEPT));
    Some((path, kept.version))
}

/// The installer just downloaded, ready to run. If it fails, the next start must not try it again by itself.
fn put_down(folder: &Path, version: &str, bytes: &[u8]) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(folder)?;
    let _ = std::fs::remove_file(folder.join(KEPT));
    std::fs::write(folder.join(TRIED), version)?;
    let path = folder.join(INSTALLER);
    std::fs::write(&path, bytes)?;
    Ok(path)
}

fn is_newer(version: &str, current: &str) -> bool {
    let parts = |v: &str| -> Option<Vec<u32>> { v.trim_start_matches('v').split('.').map(|p| p.parse().ok()).collect() };
    matches!((parts(version), parts(current)), (Some(new), Some(now)) if new > now)
}

/// The same check as the updater after a download: the file has been on disk since.
fn is_signed(bytes: &[u8], signature: &str, pubkey: &str) -> bool {
    use minisign_verify::{PublicKey, Signature};
    let text = |encoded: &str| {
        let decoded = base64::engine::general_purpose::STANDARD.decode(encoded.trim()).ok()?;
        String::from_utf8(decoded).ok()
    };
    let check = || {
        let key = PublicKey::decode(&text(pubkey)?).ok()?;
        let signature = Signature::decode(&text(signature)?).ok()?;
        key.verify(bytes, &signature, true).ok()
    };
    check().is_some()
}

/// At the start of Vesper, before anything is shown. True: the installer runs and will open the new Vesper,
/// this one must leave at once. `on_screen`: Vesper was about to be seen, so the installation is shown too.
pub fn install_kept_at_start(on_screen: bool) -> bool {
    let Some(pubkey) = configured_pubkey() else {
        return false;
    };
    let Some((installer, version)) = take_kept(&kept_folder(), env!("CARGO_PKG_VERSION"), pubkey) else {
        return false;
    };
    logs::info("Mise à jour gardée depuis la dernière fois : installation avant d’ouvrir Vesper");
    // Then Vesper opens again as it was asked for
    let reopen = update_screen::plain_flags(std::env::args().skip(1));
    if on_screen && update_screen::hand_over(&installer, &version, reopen.clone(), None) {
        return true;
    }
    let started = update_screen::installer_command(&installer, &reopen).spawn();
    if let Err(err) = &started {
        logs::error(format!("Installation au démarrage impossible : {err}"));
    }
    started.is_ok()
}

/// Starts silent update checks: shortly after launch so boot remains instant, then every day.
pub fn start_background_check(app: AppHandle) {
    if configured_pubkey().is_none() {
        let mut st = AppUpdateStatus::base("unconfigured");
        st.message = Some(tr!("Vesper se met à jour tout seul."));
        if let Ok(mut guard) = status_lock().lock() {
            *guard = st;
        }
        return;
    }
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(8));
        loop {
            let _ = tauri::async_runtime::block_on(check_and_download(&app, true));
            let wait = next_check(&current_status().state);
            let checked = SystemTime::now();
            // Looked at every minute: the PC may sleep meanwhile. A game keeps the whole connection
            while checked.elapsed().unwrap_or(wait) < wait || crate::play::is_playing() {
                std::thread::sleep(Duration::from_secs(60));
            }
        }
    });
}

/// Checks GitHub Releases and silently downloads the update bytes in the background if newer.
pub async fn check_and_download(app: &AppHandle, silent: bool) -> Result<AppUpdateStatus, String> {
    if let Ok(guard) = pending_lock().lock() {
        if guard.is_some() {
            return Ok(current_status());
        }
    }

    let Some(pubkey) = configured_pubkey() else {
        let mut st = AppUpdateStatus::base("unconfigured");
        st.message = Some(
            tr!("Cette copie de Vesper a été fabriquée à la main : elle ne se met pas à jour toute seule."),
        );
        return Ok(publish(app, st));
    };

    publish(app, AppUpdateStatus::base("checking"));

    let endpoint = Url::parse(UPDATE_ENDPOINT)
        .map_err(|e| crate::lang::technical(format!("URL de mise à jour invalide : {e}")))?;
    let updater = app
        .updater_builder()
        .endpoints(vec![endpoint])
        .map_err(|e| crate::lang::technical(format!("Configuration de mise à jour invalide : {e}")))?
        .pubkey(pubkey)
        .build()
        .map_err(|e| crate::lang::technical(format!("Impossible d’initialiser le module de mise à jour : {e}")))?;

    let update = match updater.check().await {
        Ok(Some(u)) => u,
        Ok(None) => {
            let mut st = AppUpdateStatus::base("up_to_date");
            st.message = Some(tr!("Vesper est à jour."));
            return Ok(publish(app, st));
        }
        Err(err) => {
            let msg = tr!("Vérification des mises à jour impossible : {err}", err);
            logs::error(&msg);
            let mut st = AppUpdateStatus::base("error");
            st.message = Some(msg.clone());
            publish(app, st);
            return if silent {
                Ok(current_status())
            } else {
                Err(msg)
            };
        }
    };

    let target_version = update.version.clone();
    let notes = update.body.clone();
    logs::info(format!(
        "Mise à jour Vesper {target_version} détectée : téléchargement silencieux…"
    ));

    let mut dl_status = AppUpdateStatus::base("downloading");
    dl_status.version = Some(target_version.clone());
    dl_status.notes = notes.clone();
    dl_status.progress = Some(0);
    publish(app, dl_status);

    let app_prog = app.clone();
    let ver_prog = target_version.clone();
    let notes_prog = notes.clone();
    let mut downloaded_bytes: u64 = 0;
    let mut last_pct: u8 = 0;

    let bytes = match update
        .download(
            move |chunk_len, content_len| {
                downloaded_bytes = downloaded_bytes.saturating_add(chunk_len as u64);
                if let Some(total) = content_len.filter(|&t| t > 0) {
                    let pct = ((downloaded_bytes.saturating_mul(100)) / total).min(100) as u8;
                    if pct >= last_pct.saturating_add(5) || pct == 100 {
                        last_pct = pct;
                        let mut st = AppUpdateStatus::base("downloading");
                        st.version = Some(ver_prog.clone());
                        st.notes = notes_prog.clone();
                        st.progress = Some(pct);
                        publish(&app_prog, st);
                    }
                }
            },
            || {},
        )
        .await
    {
        Ok(b) => b,
        Err(err) => {
            let msg = tr!("Téléchargement de la mise à jour impossible : {err}", err);
            logs::error(&msg);
            let mut st = AppUpdateStatus::base("error");
            st.message = Some(msg.clone());
            publish(app, st);
            return if silent {
                Ok(current_status())
            } else {
                Err(msg)
            };
        }
    };

    let kept = Kept { version: target_version.clone(), signature: update.signature.clone() };
    if let Err(err) = keep(&kept_folder(), &kept, &bytes) {
        logs::error(format!("Mise à jour non gardée pour le prochain démarrage : {err}"));
    }

    if let Ok(mut guard) = pending_lock().lock() {
        *guard = Some((update, bytes));
    }

    let mut ready = AppUpdateStatus::base("ready");
    ready.version = Some(target_version.clone());
    ready.notes = notes;
    ready.progress = Some(100);
    ready.message = Some(tr!("Vesper {target_version} est prête et sera installée au redémarrage.", target_version));
    let published = publish(app, ready);

    overlay::notify(
        app,
        overlay::OverlayNotification::new("update", tr!("Vesper {target_version} prête", target_version))
            .body(tr!("Téléchargée en arrière-plan · Sera appliquée au redémarrage"))
            .duration_ms(6000),
    );

    Ok(published)
}

/// Applies the downloaded update behind the update screen. True: Vesper must leave at once, without giving the TV
/// back, and will open again with `reopen`. False: nothing has changed.
pub fn install_behind_screen(reopen: Vec<String>, area: Option<update_screen::Area>) -> bool {
    let Ok(pending) = pending_lock().lock() else {
        return false;
    };
    let Some((update, bytes)) = pending.as_ref() else {
        return false;
    };
    match put_down(&kept_folder(), &update.version, bytes) {
        Ok(installer) => update_screen::hand_over(&installer, &update.version, reopen, area),
        Err(err) => {
            logs::error(format!("Installateur non écrit : {err}"));
            false
        }
    }
}

/// Applies the downloaded update immediately and restarts Vesper.
pub fn install_downloaded_and_restart(app: &AppHandle) -> Result<(), String> {
    let pending = pending_lock()
        .lock()
        .map_err(crate::lang::technical)?
        .take();
    let Some((update, bytes)) = pending else {
        return Err(tr!("Aucune mise à jour téléchargée en attente."));
    };
    logs::info(format!("Installation de Vesper {}…", update.version));
    update
        .install(bytes)
        .map_err(|e| tr!("Échec de l’installation de la mise à jour : {e}", e))?;
    app.restart();
}

fn windows_is_shutting_down() -> bool {
    unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) != 0 }
}

/// Silently installs a downloaded update when the user quits Vesper so the next launch is updated.
pub fn apply_pending_on_exit() {
    let pending = pending_lock().lock().ok().and_then(|mut g| g.take());
    if let Some((update, bytes)) = pending {
        // Windows would cut the installer short and could leave half of Vesper behind
        if windows_is_shutting_down() {
            logs::info("Le PC s’éteint : la mise à jour attendra le prochain démarrage");
            return;
        }
        logs::info(format!(
            "Application de la mise à jour Vesper {} à la fermeture…",
            update.version
        ));
        // The user is leaving: Vesper must not open again by itself. On success this never returns
        if let Err(err) = update.restart_after_install(false).install(bytes) {
            logs::error(format!("Installation à la fermeture échouée : {err}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "untrusted comment: test\nRWQf6LRCGA9i53mlYecO4IzT51TGPpvWucNSCh1CBM0QTaLn73Y7GFO3";
    const SIGNATURE: &str = "untrusted comment: signature from minisign secret key\nRUQf6LRCGA9i559r3g7V1qNyJDApGip8MfqcadIgT9CuhV3EMhHoN1mGTkUidF/z7SrlQgXdy8ofjb7bNJJylDOocrCo8KLzZwo=\ntrusted comment: timestamp:1633700835\tfile:test\tprehashed\nwLMDjy9FLAuxZ3q4NlEvkgtyhrr0gtTu6KC4KBJdITbbOeAi1zBIYo0v4iTgt8jJpIidRJnp94ABQkJAgAooBQ==";

    #[test]
    fn a_kept_update_is_tried_once_and_only_if_it_is_ours() {
        let encode = |s: &str| base64::engine::general_purpose::STANDARD.encode(s);
        let key = encode(KEY);
        let folder = std::env::temp_dir().join(format!("vesper-update-{}", std::process::id()));
        let kept = |version: &str| Kept { version: version.into(), signature: encode(SIGNATURE) };

        assert_eq!(take_kept(&folder, "1.0.0", &key), None, "nothing kept");
        keep(&folder, &kept("1.0.1"), b"changed").unwrap();
        assert_eq!(take_kept(&folder, "1.0.0", &key), None, "changed on disk");
        assert!(!folder.join(INSTALLER).exists());
        keep(&folder, &kept("1.0.0"), b"test").unwrap();
        assert_eq!(take_kept(&folder, "1.0.0", &key), None, "already installed");

        keep(&folder, &kept("1.0.1"), b"test").unwrap();
        assert_eq!(take_kept(&folder, "1.0.0", &key), Some((folder.join(INSTALLER), "1.0.1".to_string())));
        assert_eq!(take_kept(&folder, "1.0.1", &key), None, "done");
        assert!(!folder.join(INSTALLER).exists(), "nothing is left behind");
        keep(&folder, &kept("1.0.1"), b"test").unwrap();
        assert_eq!(take_kept(&folder, "1.0.0", &key), None, "it failed the first time");
        keep(&folder, &kept("1.0.2"), b"test").unwrap();
        assert!(take_kept(&folder, "1.0.0", &key).is_some(), "the next version has its chance");

        assert_eq!(put_down(&folder, "1.0.3", b"test").unwrap(), folder.join(INSTALLER));
        assert_eq!(take_kept(&folder, "1.0.0", &key), None, "asked by the user, never again by itself");
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn versions_are_compared_as_numbers() {
        assert!(is_newer("0.13.10", "0.13.9"));
        assert!(!is_newer("0.13.0", "0.13.0"));
        assert!(!is_newer("0.9.0", "0.13.0"));
        assert!(!is_newer("abc", "0.13.0"));
    }

    #[test]
    fn endpoint_uses_https_github_releases() {
        assert!(UPDATE_ENDPOINT.starts_with("https://github.com/"));
        assert!(UPDATE_ENDPOINT.ends_with("/latest.json"));
    }

    #[test]
    fn initial_status_reports_package_version() {
        let st = AppUpdateStatus::base("idle");
        assert_eq!(st.current_version, env!("CARGO_PKG_VERSION"));
        assert_eq!(st.state, "idle");
    }

    #[test]
    fn a_vesper_left_open_still_finds_the_updates() {
        assert_eq!(next_check("up_to_date"), Duration::from_secs(24 * 3600));
        assert!(next_check("error") < next_check("ready"));
    }

    // An inverted check would silently stop every update applied on quit.
    #[test]
    fn a_normal_session_is_not_taken_for_a_shutdown() {
        assert!(!windows_is_shutting_down());
    }
}
