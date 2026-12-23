//! Silent background auto-updater powered by `tauri-plugin-updater` and GitHub Releases.
//!
//! Checks `https://github.com/aaronlbrn/vesper/releases/latest/download/latest.json` shortly
//! after startup, verifies the cryptographic minisign signature against `VESPER_UPDATER_PUBKEY`,
//! downloads the installer silently in the background, and applies it on restart (or immediately
//! when the user clicks "Redémarrer pour mettre à jour").

use crate::{logs, overlay};
use serde::Serialize;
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
            logs::info("Le PC s’éteint : la mise à jour attendra la prochaine fermeture");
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
