//! Steam: `appmanifest_*.acf`.

use super::*;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct SteamUpdateManifest {
    pub(super) appid: String,
    pub(super) name: String,
    pub(super) state_flags: u32,
    pub(super) bytes_to_download: u64,
    pub(super) bytes_downloaded: u64,
    pub(super) bytes_to_stage: u64,
    pub(super) bytes_staged: u64,
    pub(super) buildid: u64,
    pub(super) target_build_id: u64,
    pub(super) scheduled_auto_update: u64,
}

impl SteamUpdateManifest {
    pub(super) fn has_newer_target_build(&self) -> bool {
        self.target_build_id != 0 && self.target_build_id != self.buildid
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum AcfParseResult {
    Complete(SteamUpdateManifest),
    Incomplete,
}

/// Parses a Steam `appmanifest_*.acf` while verifying balanced braces so partial writes
/// are rejected rather than misread.
pub(super) fn parse_steam_acf_update_manifest(content: &str) -> AcfParseResult {
    let mut appid: Option<String> = None;
    let mut name: Option<String> = None;
    let mut state_flags: Option<u32> = None;
    let mut bytes_to_download: u64 = 0;
    let mut bytes_downloaded: u64 = 0;
    let mut bytes_to_stage: u64 = 0;
    let mut bytes_staged: u64 = 0;
    let mut buildid: u64 = 0;
    let mut target_build_id: u64 = 0;
    let mut scheduled_auto_update: u64 = 0;

    let mut depth: usize = 0;
    let mut seen_open = false;
    let mut in_quotes = false;
    let mut escaped = false;

    for line in content.lines() {
        let line_start_depth = depth;
        if line_start_depth == 1 && !in_quotes {
            let tokens = steam::extract_quoted_tokens(line);
            if tokens.len() >= 2 {
                let key = tokens[0].as_str();
                let val = tokens[1].as_str();
                match key {
                    "appid" if !val.is_empty() => appid = Some(val.to_string()),
                    "name" if !val.is_empty() => name = Some(val.to_string()),
                    "StateFlags" => {
                        let Ok(parsed) = val.parse::<u32>() else {
                            return AcfParseResult::Incomplete;
                        };
                        state_flags = Some(parsed);
                    }
                    "BytesToDownload" => bytes_to_download = val.parse::<u64>().unwrap_or(0),
                    "BytesDownloaded" => bytes_downloaded = val.parse::<u64>().unwrap_or(0),
                    "BytesToStage" => bytes_to_stage = val.parse::<u64>().unwrap_or(0),
                    "BytesStaged" => bytes_staged = val.parse::<u64>().unwrap_or(0),
                    "buildid" => buildid = val.parse::<u64>().unwrap_or(0),
                    "TargetBuildID" => target_build_id = val.parse::<u64>().unwrap_or(0),
                    "ScheduledAutoUpdate" => {
                        scheduled_auto_update = val.parse::<u64>().unwrap_or(0);
                    }
                    _ => {}
                }
            }
        }

        for ch in line.chars() {
            if in_quotes {
                if escaped {
                    escaped = false;
                } else if ch == '\\' {
                    escaped = true;
                } else if ch == '"' {
                    in_quotes = false;
                }
                continue;
            }
            match ch {
                '"' => in_quotes = true,
                '{' => {
                    seen_open = true;
                    depth += 1;
                }
                '}' => {
                    if depth == 0 {
                        return AcfParseResult::Incomplete;
                    }
                    depth -= 1;
                }
                _ => {}
            }
        }
    }

    if !seen_open || depth != 0 || in_quotes {
        return AcfParseResult::Incomplete;
    }

    let (Some(appid), Some(name), Some(state_flags)) = (appid, name, state_flags) else {
        return AcfParseResult::Incomplete;
    };

    AcfParseResult::Complete(SteamUpdateManifest {
        appid,
        name,
        state_flags,
        bytes_to_download,
        bytes_downloaded,
        bytes_to_stage,
        bytes_staged,
        buildid,
        target_build_id,
        scheduled_auto_update,
    })
}

pub(super) fn steam_manifest_to_update(m: &SteamUpdateManifest) -> Option<GameUpdate> {
    if steam::is_excluded_steam_tool(&m.appid, &m.name) {
        return None;
    }

    let f = m.state_flags;
    if f == 0 || (f & STEAM_STATE_UNINSTALLING) != 0 {
        return None;
    }
    if (f & STEAM_STATE_BACKUP_RUNNING) != 0 && (f & STEAM_INTERESTING_MASK) == 0 {
        return None;
    }
    // Installed and up-to-date (4), running (4|64), or plain uninstalled (1): never report.
    if (f & STEAM_INTERESTING_MASK) == 0 {
        return None;
    }

    let dl_remaining = m.bytes_to_download > 0 && m.bytes_downloaded < m.bytes_to_download;
    let has_dl = (f & STEAM_STATE_DOWNLOADING) != 0;
    let has_install = (f & STEAM_INSTALLING_MASK) != 0;
    let fully_installed = (f & STEAM_STATE_FULLY_INSTALLED) != 0;

    let state = if (f & STEAM_STATE_UPDATE_PAUSED) != 0 {
        UpdateState::Paused
    } else if has_dl && (!has_install || dl_remaining) {
        UpdateState::Downloading
    } else if has_install {
        UpdateState::Installing
    } else if (f & STEAM_STATE_UPDATE_RUNNING) != 0 {
        if m.bytes_to_stage > 0 && !dl_remaining {
            UpdateState::Installing
        } else {
            UpdateState::Downloading
        }
    } else if (f & STEAM_STATE_UPDATE_STOPPING) != 0 {
        UpdateState::Paused
    } else if (f & STEAM_STATE_UPDATE_STARTED) != 0 {
        if fully_installed
            && m.scheduled_auto_update > 0
            && m.bytes_downloaded == 0
            && m.bytes_staged == 0
        {
            UpdateState::Available
        } else {
            UpdateState::Queued
        }
    } else if !fully_installed {
        UpdateState::Queued
    } else {
        // Installed game with UpdateRequired / FilesMissing / FilesCorrupt (e.g. StateFlags = 6).
        // `TargetBuildID != buildid` or `ScheduledAutoUpdate > 0` typically accompany a waiting update.
        let _ = m.has_newer_target_build();
        UpdateState::Available
    };

    let new_install = !fully_installed && (m.buildid == 0 || (f & STEAM_STATE_UNINSTALLED) != 0);
    let (downloaded, total, progress) = steam_progress(state, m);

    Some(GameUpdate {
        game_id: format!("steam:{}", m.appid),
        store: "steam".to_string(),
        title: m.name.clone(),
        state,
        progress,
        downloaded,
        total,
        speed: None,
        new_install,
    })
}

pub(super) fn steam_progress(
    state: UpdateState,
    m: &SteamUpdateManifest,
) -> (Option<u64>, Option<u64>, Option<f32>) {
    let ratio = |done: u64, total: u64| -> f32 {
        ((done.min(total) as f64) / (total as f64)).clamp(0.0, 1.0) as f32
    };

    match state {
        UpdateState::Installing => {
            if m.bytes_to_stage > 0 {
                let done = m.bytes_staged.min(m.bytes_to_stage);
                (
                    Some(done),
                    Some(m.bytes_to_stage),
                    Some(ratio(done, m.bytes_to_stage)),
                )
            } else if m.bytes_to_download > 0 {
                let done = m.bytes_downloaded.min(m.bytes_to_download);
                (
                    Some(done),
                    Some(m.bytes_to_download),
                    Some(ratio(done, m.bytes_to_download)),
                )
            } else {
                (None, None, None)
            }
        }
        UpdateState::Available => {
            if m.bytes_to_download > 0 {
                if m.bytes_downloaded > 0 {
                    let done = m.bytes_downloaded.min(m.bytes_to_download);
                    (
                        Some(done),
                        Some(m.bytes_to_download),
                        Some(ratio(done, m.bytes_to_download)),
                    )
                } else {
                    (None, Some(m.bytes_to_download), None)
                }
            } else {
                (None, None, None)
            }
        }
        UpdateState::Downloading | UpdateState::Paused | UpdateState::Queued => {
            if m.bytes_to_download > 0 {
                let done = m.bytes_downloaded.min(m.bytes_to_download);
                (
                    Some(done),
                    Some(m.bytes_to_download),
                    Some(ratio(done, m.bytes_to_download)),
                )
            } else if m.bytes_to_stage > 0 {
                let done = m.bytes_staged.min(m.bytes_to_stage);
                (
                    Some(done),
                    Some(m.bytes_to_stage),
                    Some(ratio(done, m.bytes_to_stage)),
                )
            } else {
                (None, None, None)
            }
        }
    }
}
