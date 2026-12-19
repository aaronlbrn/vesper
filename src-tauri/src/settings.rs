use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

/// Global TV profile applied when switching from Desktop to TV.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GlobalTvProfile {
    /// "auto" | "xbox" | "playstation"
    pub button_style: String,
    /// Target Windows display id (e.g. "\\\\.\\DISPLAY2") or "primary"
    pub target_display: String,
    /// "tv_only" | "tv_primary" | "extend"
    pub multi_monitor_mode: String,
    /// "native" | "3840x2160" | "2560x1440" | "1920x1080"
    pub resolution: String,
    /// 0 = native monitor Hz, or explicit Hz (30, 59, 60, 100, 120, 144, 165, 240)
    pub refresh_hz: u32,
    /// "on" | "off" | "keep"
    pub hdr_mode: String,
    /// 0 = keep current DPI, or 100 | 125 | 150 | 175 | 200 | 225
    pub dpi_scale: u32,
    /// Audio device id or "keep"
    pub audio_device_id: String,
    /// Legacy compatibility field (kept for existing settings.json files)
    #[serde(default = "default_true")]
    pub mute_notifications: bool,
    /// "vesper_tv" | "restore_desktop"
    pub after_game_close: String,
    /// Optional custom path to Playnite.FullscreenApp.exe
    pub custom_playnite_path: Option<String>,
    /// Optional local-only SteamGridDB API key (never committed to repo)
    #[serde(default)]
    pub steamgriddb_api_key: Option<String>,
    /// True once the one-time first-launch TV setup wizard has been completed
    #[serde(default)]
    pub setup_completed: bool,
    /// Wake Vesper & switch to TV when pressing Xbox Guide / PS button in the background
    #[serde(default = "default_true")]
    pub guide_wake_enabled: bool,
    /// Start Vesper silently in the Windows tray at login
    #[serde(default)]
    pub start_with_windows: bool,
}

fn default_true() -> bool {
    true
}

impl Default for GlobalTvProfile {
    fn default() -> Self {
        Self {
            button_style: "xbox".to_string(),
            target_display: "primary".to_string(),
            multi_monitor_mode: "tv_only".to_string(),
            resolution: "3840x2160".to_string(),
            refresh_hz: 120,
            hdr_mode: "on".to_string(),
            dpi_scale: 150,
            audio_device_id: "keep".to_string(),
            mute_notifications: true,
            after_game_close: "vesper_tv".to_string(),
            custom_playnite_path: None,
            steamgriddb_api_key: None,
            setup_completed: false,
            guide_wake_enabled: true,
            start_with_windows: false,
        }
    }
}

/// Optional per-game TV overrides (`None` means inherit from `GlobalTvProfile`).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct GameTvOverride {
    pub resolution: Option<String>,
    pub refresh_hz: Option<u32>,
    /// Some("on") | Some("off") | Some("keep") | None (inherit)
    pub hdr_mode: Option<String>,
    pub audio_device_id: Option<String>,
    /// Legacy compatibility field (kept for existing settings.json files)
    #[serde(default)]
    pub vrr_fullscreen_hint: Option<bool>,
}

impl GameTvOverride {
    pub fn is_empty(&self) -> bool {
        self.resolution.is_none()
            && self.refresh_hz.is_none()
            && self.hdr_mode.is_none()
            && self.audio_device_id.is_none()
            && self.vrr_fullscreen_hint.is_none()
    }
}

/// Persisted user-added game without a store launcher (.exe or .lnk).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ManualGameEntry {
    pub id: String,
    pub title: String,
    pub exe_path: String,
    #[serde(default)]
    pub arguments: Option<String>,
    #[serde(default)]
    pub working_dir: Option<String>,
    #[serde(default)]
    pub cover_path: Option<String>,
    #[serde(default)]
    pub install_dir: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PersistedState {
    pub global_profile: GlobalTvProfile,
    #[serde(default)]
    pub game_overrides: HashMap<String, GameTvOverride>,
    #[serde(default)]
    pub local_last_played: HashMap<String, u64>,
    #[serde(default)]
    pub manual_games: Vec<ManualGameEntry>,
    #[serde(default)]
    pub hidden_game_ids: Vec<String>,
    #[serde(default)]
    pub watched_folders: Vec<String>,
}

pub fn settings_file_path() -> PathBuf {
    let base = env::var("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."));
    base.join("com.vesper.tv").join("settings.json")
}

pub fn load_state_from_path(path: &Path) -> PersistedState {
    let Ok(raw) = fs::read_to_string(path) else {
        return PersistedState::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

pub fn save_state_to_path(path: &Path, state: &PersistedState) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Impossible de créer le dossier des réglages : {e}"))?;
    }
    let json = serde_json::to_string_pretty(state)
        .map_err(|e| format!("Impossible de sérialiser les réglages : {e}"))?;
    fs::write(path, json).map_err(|e| format!("Impossible d'écrire settings.json : {e}"))
}

pub fn load_state() -> PersistedState {
    load_state_from_path(&settings_file_path())
}

pub fn save_state(state: &PersistedState) -> Result<(), String> {
    save_state_to_path(&settings_file_path(), state)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_file(name: &str) -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir()
            .join(format!("vesper_settings_test_{}_{}", std::process::id(), nonce))
            .join(name)
    }

    #[test]
    fn default_global_profile_has_valid_button_and_hdr_values() {
        let p = GlobalTvProfile::default();
        assert_eq!(p.button_style, "xbox");
        assert_eq!(p.hdr_mode, "on");
        assert_eq!(p.refresh_hz, 120);
    }

    #[test]
    fn detects_empty_game_override() {
        let mut ov = GameTvOverride::default();
        assert!(ov.is_empty());
        ov.refresh_hz = Some(60);
        assert!(!ov.is_empty());
    }

    #[test]
    fn deserializes_legacy_settings_json_without_new_fields() {
        let legacy_json = r#"{
            "global_profile": {
                "button_style": "playstation",
                "target_display": "\\\\.\\DISPLAY2",
                "multi_monitor_mode": "tv_only",
                "resolution": "3840x2160",
                "refresh_hz": 120,
                "hdr_mode": "on",
                "dpi_scale": 150,
                "audio_device_id": "keep",
                "mute_notifications": true,
                "after_game_close": "vesper_tv",
                "custom_playnite_path": null
            },
            "game_overrides": {
                "steam:1245620": {
                    "resolution": "2560x1440",
                    "refresh_hz": 60,
                    "hdr_mode": "off",
                    "audio_device_id": null,
                    "vrr_fullscreen_hint": true
                }
            },
            "local_last_played": {
                "steam:1245620": 1734301200
            }
        }"#;

        let parsed: PersistedState =
            serde_json::from_str(legacy_json).expect("legacy settings.json must parse");
        assert_eq!(parsed.global_profile.button_style, "playstation");
        assert!(parsed.global_profile.mute_notifications);
        assert!(parsed.global_profile.guide_wake_enabled);
        assert_eq!(
            parsed
                .game_overrides
                .get("steam:1245620")
                .and_then(|o| o.vrr_fullscreen_hint),
            Some(true)
        );
        assert!(parsed.manual_games.is_empty());
        assert!(parsed.hidden_game_ids.is_empty());
        assert!(parsed.watched_folders.is_empty());
    }

    #[test]
    fn persists_manual_games_hidden_ids_and_watched_folders_round_trip() {
        let path = unique_temp_file("settings.json");
        let mut state = PersistedState::default();
        state.manual_games.push(ManualGameEntry {
            id: "manual:celeste-1".to_string(),
            title: "Celeste".to_string(),
            exe_path: r"D:\Jeux\Celeste\Celeste.exe".to_string(),
            arguments: Some(r#"-fullscreen --profile "Salon 1""#.to_string()),
            working_dir: Some(r"D:\Jeux\Celeste".to_string()),
            cover_path: Some(r"D:\Images\celeste.png".to_string()),
            install_dir: Some(r"D:\Jeux\Celeste".to_string()),
        });
        state.hidden_game_ids.push("steam:999".to_string());
        state.watched_folders.push(r"D:\Jeux".to_string());

        save_state_to_path(&path, &state).expect("save to temp dir");
        let loaded = load_state_from_path(&path);

        assert_eq!(loaded.manual_games, state.manual_games);
        assert_eq!(loaded.hidden_game_ids, vec!["steam:999".to_string()]);
        assert_eq!(loaded.watched_folders, vec![r"D:\Jeux".to_string()]);

        if let Some(dir) = path.parent() {
            let _ = fs::remove_dir_all(dir);
        }
    }
}
