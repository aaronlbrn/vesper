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
    /// Monitor device path (`\\?\DISPLAY#...`) or "primary"
    pub target_display: String,
    /// Name of the TV, shown while it is not detected
    #[serde(default)]
    pub target_display_name: Option<String>,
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
    /// Audio device id, "tv_auto" (output of the target display) or "keep"
    pub audio_device_id: String,
    /// Silence Windows notifications while in TV mode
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
    /// Format of this profile, see `migrate_profile`
    #[serde(default)]
    pub profile_version: u32,
}

const PROFILE_VERSION: u32 = 1;

fn default_true() -> bool {
    true
}

impl Default for GlobalTvProfile {
    fn default() -> Self {
        Self {
            button_style: "xbox".to_string(),
            target_display: "primary".to_string(),
            target_display_name: None,
            multi_monitor_mode: "tv_only".to_string(),
            resolution: "3840x2160".to_string(),
            refresh_hz: 120,
            hdr_mode: "on".to_string(),
            dpi_scale: 150,
            audio_device_id: crate::audio::TV_AUTO.to_string(),
            mute_notifications: true,
            after_game_close: "vesper_tv".to_string(),
            custom_playnite_path: None,
            steamgriddb_api_key: None,
            setup_completed: false,
            guide_wake_enabled: true,
            start_with_windows: false,
            profile_version: PROFILE_VERSION,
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
    /// Some(true) | Some(false) | None (inherit)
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

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PersistedState {
    pub global_profile: GlobalTvProfile,
    #[serde(default)]
    pub game_overrides: HashMap<String, GameTvOverride>,
    #[serde(default)]
    pub local_last_played: HashMap<String, u64>,
}

/// Version 0 stored the TV as a GDI name (`\\.\DISPLAY3`), which does not identify a screen, could not
/// offer the sound of a sleeping TV, and worked around both by keeping the desk screens on.
/// `find_by_gdi` returns the `(device path, name)` of the screen this name was shown for.
/// Returns true when the profile changed.
pub fn migrate_profile(
    profile: &mut GlobalTvProfile,
    find_by_gdi: impl FnOnce(&str) -> Option<(String, String)>,
) -> bool {
    if profile.profile_version >= PROFILE_VERSION {
        return false;
    }
    if profile.target_display.starts_with(r"\\.\") {
        // TV not reachable: try again at the next start.
        let Some((path, name)) = find_by_gdi(&profile.target_display) else {
            return false;
        };
        profile.target_display = path;
        profile.target_display_name = Some(name);
        profile.multi_monitor_mode = "tv_only".to_string();
        profile.audio_device_id = crate::audio::TV_AUTO.to_string();
    }
    profile.profile_version = PROFILE_VERSION;
    true
}

pub fn data_dir() -> PathBuf {
    let base = env::var("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."));
    base.join("com.vesper.tv")
}

pub fn settings_file_path() -> PathBuf {
    data_dir().join("settings.json")
}

/// Writes through a temporary file, so that a crash never leaves a truncated file.
pub fn write_atomic(path: &Path, content: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, content)?;
    fs::rename(tmp, path)
}

pub fn load_state() -> PersistedState {
    let path = settings_file_path();
    let Ok(raw) = fs::read_to_string(path) else {
        return PersistedState::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

pub fn save_state(state: &PersistedState) -> Result<(), String> {
    let json = serde_json::to_string_pretty(state)
        .map_err(|e| format!("Failed to serialize settings: {e}"))?;
    write_atomic(&settings_file_path(), &json).map_err(|e| format!("Failed to write settings file: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_global_profile_has_valid_button_and_hdr_values() {
        let p = GlobalTvProfile::default();
        assert_eq!(p.button_style, "xbox");
        assert_eq!(p.hdr_mode, "on");
        assert_eq!(p.refresh_hz, 120);
    }

    #[test]
    fn migrates_a_profile_using_a_gdi_name_once() {
        let mut raw = serde_json::to_value(GlobalTvProfile::default()).unwrap();
        let obj = raw.as_object_mut().unwrap();
        obj.remove("profile_version");
        obj.remove("target_display_name");
        obj.insert("target_display".into(), r"\\.\DISPLAY3".into());
        obj.insert("multi_monitor_mode".into(), "tv_primary".into());
        obj.insert("audio_device_id".into(), "realtek".into());
        let mut p: GlobalTvProfile = serde_json::from_value(raw).unwrap();

        assert!(!migrate_profile(&mut p, |_| None), "TV unplugged: untouched");
        assert_eq!(p.target_display, r"\\.\DISPLAY3");

        let tv = || Some((r"\\?\DISPLAY#HEC0030#x".to_string(), "HISENSE".to_string()));
        assert!(migrate_profile(&mut p, |_| tv()));
        assert_eq!(p.target_display, r"\\?\DISPLAY#HEC0030#x");
        assert_eq!(p.target_display_name.as_deref(), Some("HISENSE"));
        assert_eq!(p.multi_monitor_mode, "tv_only");
        assert_eq!(p.audio_device_id, "tv_auto");

        // Later choices of the user are never overwritten.
        p.multi_monitor_mode = "extend".to_string();
        assert!(!migrate_profile(&mut p, |_| tv()));
        assert_eq!(p.multi_monitor_mode, "extend");
    }

    #[test]
    fn detects_empty_game_override() {
        let mut ov = GameTvOverride::default();
        assert!(ov.is_empty());
        ov.refresh_hz = Some(60);
        assert!(!ov.is_empty());
    }
}
