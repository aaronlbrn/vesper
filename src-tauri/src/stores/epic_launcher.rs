//! Reads the log of the new Epic Games launcher (`com.epicgames.eglv2`, autumn 2026).
//!
//! That launcher no longer writes the `Pending` manifests and staging folders of the old one.
//! Its log is the only local place that names the updates waiting and the state of each game.
//! The format is not documented: an unknown line is ignored, never an error.

use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// Logs replayed on first read: the launcher checks every game seconds after it starts,
/// the previous sessions only matter when the last one was too short or offline.
const REPLAYED_LOGS: usize = 3;
/// The launcher writes every few seconds while downloading. Silent for longer: it was closed.
const SILENCE: Duration = Duration::from_secs(60);

/// Data folder of the new launcher, or `None` when only the old one is installed.
pub(crate) fn locate_data_dir() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    #[cfg(windows)]
    if let Some(dir) = super::win_reg::read_string(
        windows::Win32::System::Registry::HKEY_CURRENT_USER,
        "Software\\Epic Games\\EpicGamesLauncher",
        "AppDataPath",
    ) {
        candidates.push(PathBuf::from(dir));
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        candidates.push(PathBuf::from(local).join("com.epicgames.eglv2"));
    }
    candidates.into_iter().find(|dir| dir.join("logs").is_dir())
}

pub(crate) fn catalog_path(data_dir: &Path) -> PathBuf {
    data_dir.join("cache").join("prod").join("catalog-cache.json")
}

/// Games in `installations.jsonl`, as `(install folder, manifest)` in the format of the old `.item` files.
/// Each line replaces the previous one of the same installation; the last one may be half written.
pub(crate) fn installed_manifests(data_dir: &Path) -> Vec<(PathBuf, String)> {
    let Ok(raw) = fs::read_to_string(data_dir.join("installations.jsonl")) else {
        return Vec::new();
    };
    let mut latest: BTreeMap<String, Value> = BTreeMap::new();
    for line in raw.lines() {
        let Ok(record) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if let Some(id) = record["installationId"].as_str() {
            latest.insert(id.to_string(), record);
        }
    }
    latest
        .into_values()
        // An add-on names the installation of its game
        .filter(|r| r["deleted"].as_bool() != Some(true) && r["parentInstallationId"].is_null())
        .filter_map(|r| {
            let text = |key: &str| r[key].as_str().unwrap_or_default();
            let dir = PathBuf::from(text("dir"));
            // During an update, the game is there and `version` is the one installed. A first install
            // has no `version` yet, a removal has no `pendingVersion`.
            let updating = !text("version").is_empty() && !text("pendingVersion").is_empty();
            let manifest = json!({
                "DisplayName": dir.file_name()?.to_string_lossy(),
                "InstallLocation": text("dir"),
                "LaunchExecutable": text("launchExecutable"),
                "AppName": text("artifactId"),
                "AppVersionString": text("version"),
                "CatalogNamespace": text("namespace"),
                "CatalogItemId": text("itemId"),
                "bIsIncompleteInstall": r["complete"].as_bool() == Some(false) && !updating,
            });
            Some((dir, manifest.to_string()))
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Activity {
    Queued,
    Downloading,
    Paused,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct AppStatus {
    pub item_id: String,
    pub activity: Option<Activity>,
    /// The game was not installed before this download.
    pub new_install: bool,
    /// Version installed when the launcher found a newer one.
    pub outdated_version: Option<String>,
}

#[derive(Default)]
pub(crate) struct LauncherLog {
    path: Option<PathBuf>,
    offset: u64,
    last_growth: Option<SystemTime>,
    apps: HashMap<String, AppStatus>,
}

impl LauncherLog {
    /// Reads what was added since the last call. Keys are Epic app names.
    pub(crate) fn poll(&mut self, data_dir: &Path, now: SystemTime) -> HashMap<String, AppStatus> {
        for path in self.logs_to_read(&data_dir.join("logs")) {
            self.read_new_lines(&path, now);
        }

        let silent = self.last_growth.is_none_or(|at| {
            now.duration_since(at).is_ok_and(|age| age > SILENCE)
        });
        let mut apps = self.apps.clone();
        if silent {
            for app in apps.values_mut().filter(|a| a.activity.is_some()) {
                app.activity = Some(Activity::Paused);
            }
        }
        apps
    }

    /// The current log, then any newer one. Names carry the date, so they sort by age.
    fn logs_to_read(&self, dir: &Path) -> Vec<PathBuf> {
        let Ok(entries) = fs::read_dir(dir) else {
            return Vec::new();
        };
        let mut logs: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
                    n.starts_with("EpicGamesLauncher_") && n.ends_with(".log")
                })
            })
            .collect();
        logs.sort();
        match &self.path {
            Some(current) => logs.retain(|p| p >= current),
            None => {
                logs.drain(..logs.len().saturating_sub(REPLAYED_LOGS));
            }
        }
        logs
    }

    fn read_new_lines(&mut self, path: &Path, now: SystemTime) {
        let Ok(mut file) = File::open(path) else {
            return;
        };
        let Ok(meta) = file.metadata() else {
            return;
        };
        let first_read = self.path.as_deref() != Some(path);
        if first_read {
            // A new log is a new session: whatever was running stopped with the previous one
            for app in self.apps.values_mut().filter(|a| a.activity.is_some()) {
                app.activity = Some(Activity::Paused);
            }
            self.path = Some(path.to_path_buf());
            self.offset = 0;
            self.last_growth = meta.modified().ok();
        } else if meta.len() < self.offset {
            // Rolled over: the launcher started the same file again
            self.offset = 0;
        }
        if meta.len() == self.offset || file.seek(SeekFrom::Start(self.offset)).is_err() {
            return;
        }
        if !first_read {
            self.last_growth = Some(now);
        }

        let mut reader = BufReader::new(file);
        let mut line = Vec::new();
        loop {
            line.clear();
            match reader.read_until(b'\n', &mut line) {
                // A line still being written is read again next time
                Ok(read) if read > 0 && line.ends_with(b"\n") => self.offset += read as u64,
                _ => break,
            }
            self.apply_line(&String::from_utf8_lossy(&line));
        }
    }

    fn apply_line(&mut self, line: &str) {
        let Some((message, rest)) = line.trim_end().rsplit_once(" category=") else {
            return;
        };
        let Some((category, fields)) = rest.split_once(' ') else {
            return;
        };
        if !matches!(
            category,
            "Download.UpdateAvailable" | "Download.UpdateCheckUpToDate" | "Library.ProductStateChanged"
        ) {
            return;
        }
        // app_id=<namespace>:<item>:<app>
        let Some(app_id) = fields
            .strip_prefix("app_id=")
            .and_then(|f| f.split(' ').next())
        else {
            return;
        };
        let mut parts = app_id.split(':').skip(1);
        let (Some(item_id), Some(app_name)) = (parts.next(), parts.next()) else {
            return;
        };

        let app = self.apps.entry(app_name.to_string()).or_default();
        app.item_id = item_id.to_string();
        match category {
            "Download.UpdateAvailable" => {
                app.outdated_version = fields
                    .split_once("installed_version=")
                    .and_then(|(_, v)| v.split_once(" available_version="))
                    .map(|(v, _)| v.trim().to_string());
            }
            "Download.UpdateCheckUpToDate" => app.outdated_version = None,
            _ => {
                let Some((old, new)) = message
                    .rsplit_once("old_state=")
                    .and_then(|(_, states)| states.split_once(" new_state="))
                else {
                    return;
                };
                if new == "CanInstall" {
                    self.apps.remove(app_name);
                    return;
                }
                if old == "Some(CanInstall)" || matches!(new, "Installing" | "CanResumeInstall") {
                    app.new_install = true;
                }
                app.activity = match new {
                    "Queued" => Some(Activity::Queued),
                    "Updating" | "Installing" => Some(Activity::Downloading),
                    _ if new == "Paused" || new.starts_with("CanResume") => Some(Activity::Paused),
                    _ => None,
                };
                if new == "CanLaunch" {
                    app.new_install = false;
                    if matches!(old, "Some(Updating)" | "Some(Installing)") {
                        app.outdated_version = None;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::Write;

    const AMONG: &str = "33956b:729a86:9631";

    pub(crate) fn available(app_id: &str, installed: &str, latest: &str) -> String {
        format!("2026-12-19T08:30:39.317903Z DEBUG eglv2_lib::download::manager::update_check: src\\download\\manager\\update_check.rs:936: Update available category=Download.UpdateAvailable app_id={app_id} installed_version={installed} available_version={latest}\n")
    }

    pub(crate) fn up_to_date(app_id: &str, version: &str) -> String {
        format!("2026-12-19T08:30:39.317903Z DEBUG eglv2_lib::download::manager::update_check: src\\download\\manager\\update_check.rs:978: Update check: remote build version matches installed (no update) category=Download.UpdateCheckUpToDate app_id={app_id} installed_version={version} available_version={version} build_label=Live\n")
    }

    pub(crate) fn transition(app_id: &str, old: &str, new: &str) -> String {
        format!("2026-12-17T16:46:06.216938Z  INFO eglv2_lib::product_state: src\\product_state.rs:444: ProductState transition old_state={old} new_state={new} category=Library.ProductStateChanged app_id={app_id}\n")
    }

    fn temp_data_dir(tag: &str) -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "vesper_epic_{tag}_{}_{nonce}",
            std::process::id()
        ));
        fs::create_dir_all(dir.join("logs")).unwrap();
        dir
    }

    fn append(path: &Path, text: &str) {
        fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .unwrap()
            .write_all(text.as_bytes())
            .unwrap();
    }

    #[test]
    fn follows_an_update_from_found_to_done() {
        let dir = temp_data_dir("follow");
        let log_path = dir.join("logs").join("EpicGamesLauncher_2026-12-19_08-30-32.log");
        append(&log_path, &transition(AMONG, "None", "CanLaunch"));
        append(&log_path, &available(AMONG, "7489 beta", "7793"));
        append(&log_path, &transition(AMONG, "Some(CanLaunch)", "Update"));

        let mut log = LauncherLog::default();
        let now = SystemTime::now();
        let app = log.poll(&dir, now)["9631"].clone();
        assert_eq!(app.item_id, "729a86");
        assert_eq!(app.outdated_version.as_deref(), Some("7489 beta"));
        assert_eq!(app.activity, None);

        // Half a line: nothing changes until the launcher finishes writing it
        let line = transition(AMONG, "Some(Update)", "Updating");
        let (start, end) = line.split_at(line.len() - 10);
        append(&log_path, start);
        assert_eq!(log.poll(&dir, now)["9631"].activity, None);
        append(&log_path, end);
        assert_eq!(log.poll(&dir, now)["9631"].activity, Some(Activity::Downloading));

        // Launcher closed in the middle of the download
        let later = now + SILENCE * 2;
        assert_eq!(log.poll(&dir, later)["9631"].activity, Some(Activity::Paused));

        append(&log_path, &transition(AMONG, "Some(Updating)", "CanLaunch"));
        let app = log.poll(&dir, later)["9631"].clone();
        assert_eq!((app.activity, app.outdated_version), (None, None));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn survives_rollover_and_new_sessions() {
        let dir = temp_data_dir("sessions");
        let first = dir.join("logs").join("EpicGamesLauncher_2026-12-17_16-45-57.log");
        append(&first, &"noise without category\n".repeat(50));
        append(&first, &transition("ns:item:New", "Some(CanInstall)", "Queued"));
        append(&first, &transition("ns:item:New", "Some(Queued)", "Installing"));
        let mut log = LauncherLog::default();
        let now = SystemTime::now();
        let app = log.poll(&dir, now)["New"].clone();
        assert!(app.new_install);
        assert_eq!(app.activity, Some(Activity::Downloading));

        // Same name, shorter file
        fs::write(&first, format!("--- log rolled over\n{}", available(AMONG, "1", "2"))).unwrap();
        assert!(log.poll(&dir, now)["9631"].outdated_version.is_some());

        // New session: downloads stopped, the check says the game is up to date
        let second = dir.join("logs").join("EpicGamesLauncher_2026-12-19_08-30-32.log");
        append(&second, &up_to_date(AMONG, "2"));
        let apps = log.poll(&dir, now);
        assert_eq!(apps["New"].activity, Some(Activity::Paused));
        assert_eq!(apps["9631"].outdated_version, None);

        // Uninstalled: forgotten
        append(&second, &transition("ns:item:New", "Some(Uninstalling)", "CanInstall"));
        assert!(!log.poll(&dir, now).contains_key("New"));
        let _ = fs::remove_dir_all(dir);
    }
}
