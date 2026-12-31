use crate::player_code::Code;
use crate::themes::Look;
use crate::{logs, secrets};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Dedicated profile for Sunshine / Moonlight streaming sessions on a virtual display.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StreamProfile {
    /// Monitor device path (`\\?\DISPLAY#...`) of the virtual display, or empty when not set.
    #[serde(default)]
    pub target_display: String,
    /// Friendly name shown when the virtual display is disconnected.
    #[serde(default)]
    pub target_display_name: Option<String>,
    /// "native" | "3840x2160" | "2560x1440" | "1920x1080"
    #[serde(default = "default_stream_resolution")]
    pub resolution: String,
    /// 0 = native monitor Hz, or explicit Hz (60, 90, 120, 144, 165, 240)
    #[serde(default = "default_stream_hz")]
    pub refresh_hz: u32,
    /// "on" | "off" | "keep"
    #[serde(default = "default_stream_hdr")]
    pub hdr_mode: String,
    /// Audio device id, "tv_auto" or "keep"
    #[serde(default = "default_stream_audio")]
    pub audio_device_id: String,
    /// Turn off physical desk screens while streaming.
    #[serde(default = "default_true")]
    pub turn_off_desk_screens: bool,
    /// Never include the virtual stream display in the Desktop snapshot.
    #[serde(default = "default_true")]
    pub exclude_from_desktop: bool,
}

fn default_stream_resolution() -> String {
    "native".to_string()
}

fn default_stream_hz() -> u32 {
    0
}

fn default_stream_hdr() -> String {
    "keep".to_string()
}

fn default_stream_audio() -> String {
    "keep".to_string()
}

impl Default for StreamProfile {
    fn default() -> Self {
        Self {
            target_display: String::new(),
            target_display_name: None,
            resolution: default_stream_resolution(),
            refresh_hz: default_stream_hz(),
            hdr_mode: default_stream_hdr(),
            audio_device_id: default_stream_audio(),
            turn_off_desk_screens: true,
            exclude_from_desktop: true,
        }
    }
}

/// Global TV profile applied when switching from Desktop to TV.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GlobalTvProfile {
    /// "auto" | "xbox" | "playstation" | "nintendo", each also with "_color"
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
    /// Use Vesper purely as a desktop launcher, hiding TV-switching UI and prompts
    #[serde(default)]
    pub desktop_only: bool,
    /// Handheld PC console mode (ROG Ally, Legion Go, MSI Claw): 7-8" touch-friendly UI, PC battery & brightness
    #[serde(default)]
    pub handheld_mode: bool,
    /// True once the interactive post-setup home tour has been completed or skipped
    #[serde(default)]
    pub tour_completed: bool,
    /// Wake Vesper & switch to TV when pressing Xbox Guide / PS button in the background
    #[serde(default = "default_true")]
    pub guide_wake_enabled: bool,
    /// PS held for a moment opens the game switcher (PlayStation controllers only: Windows uses it on Xbox)
    #[serde(default = "default_true")]
    pub guide_hold_switcher: bool,
    /// Go to the TV as soon as a controller turns on. Off at first: some controllers wake up on their own
    #[serde(default)]
    pub tv_on_pad: bool,
    /// No Windows notification nor sticky keys window in TV mode, everything back as it was afterwards
    #[serde(default)]
    pub quiet_windows: bool,
    /// Ctrl+Alt+T (to the TV) and Ctrl+Alt+B (back to the desk) work from any application
    #[serde(default = "default_true")]
    pub global_hotkeys_enabled: bool,
    /// Start Vesper automatically when Windows logs in
    #[serde(default)]
    pub start_with_windows: bool,
    /// When starting with Windows, open Vesper directly in fullscreen in the foreground
    /// instead of staying silently in the system tray
    #[serde(default)]
    pub start_in_foreground: bool,
    /// When opening in the foreground with Windows, go to the TV as well
    #[serde(default)]
    pub start_on_tv: bool,
    /// Behavior when launching a game while on Desktop: "ask" | "tv" | "desktop"
    #[serde(default = "default_desktop_launch_mode")]
    pub desktop_launch_mode: String,
    /// Sounds of the menus
    #[serde(default = "default_true")]
    pub menu_sounds: bool,
    /// Vibrations of the controller in the menus
    #[serde(default = "default_true")]
    pub menu_vibrations: bool,
    /// Optional DualSense menu effects (Lightbar RGB while Vesper is in front)
    #[serde(default = "default_true")]
    pub dualsense_effects: bool,
    /// Lightweight PlayStation-style notifications shown over games and desktop
    #[serde(default = "default_true")]
    pub overlay_notifications: bool,
    /// How long messages stay, in percent: 100 | 150 | 200
    #[serde(default = "default_message_scale")]
    pub message_scale: u32,
    /// Space left on each side for a TV that cuts the edges, in thousandths of the screen: 0 to 80
    #[serde(default)]
    pub tv_margin: u32,
    /// Keeps the last picture of each game, to show where it was left (moments.rs)
    #[serde(default = "default_true")]
    pub moments_enabled: bool,
    /// Game Pass catalogue, for a subscriber only (gamepass.rs)
    #[serde(default = "default_true")]
    pub show_game_pass: bool,
    /// Xbox Cloud Gaming (xcloud.rs), for a subscriber whose plan has it only
    #[serde(default = "default_true")]
    pub show_xcloud: bool,
    /// Amazon Luna catalogue (luna.rs): nothing on the PC tells who has a subscription, so off until asked for
    #[serde(default)]
    pub show_luna: bool,
    /// Games of the player that GeForce NOW can start (gfn.rs). Nothing is asked to NVIDIA until it is turned on
    #[serde(default)]
    pub show_gfn: bool,
    /// Games Epic Games and Steam give away (free_games.rs)
    #[serde(default = "default_true")]
    pub show_free_games: bool,
    /// Games on sale on Steam, GOG and Epic Games, in their own tab (deals.rs). Off until turned on
    #[serde(default)]
    pub show_deals: bool,
    /// Keeps the last seconds of each game, to save them as a clip
    #[serde(default)]
    pub clips_enabled: bool,
    #[serde(default = "default_clip_seconds")]
    pub clips_seconds: u32,
    /// Height of the clips: 1080 | 1440 | 2160
    #[serde(default = "default_clip_height")]
    pub clips_height: u32,
    /// Where new clips go. Empty: Videos\Vesper. Only `clips_choose_folder` changes it
    #[serde(default)]
    pub clips_folder: String,
    /// Folders chosen before: the gallery still shows their clips
    #[serde(default)]
    pub clips_old_folders: Vec<String>,
    /// The PC goes to sleep after an hour without anyone, see `power_timer::start_idle`
    #[serde(default)]
    pub idle_sleep: bool,
    /// What keeps a clip on the controller, see `capture_gesture`. Earlier versions had three choices for both gestures
    #[serde(default = "default_clip_pad", alias = "clip_gesture")]
    pub clip_pad: String,
    /// What takes a picture on the controller
    #[serde(default = "default_screenshot_pad")]
    pub screenshot_pad: String,
    /// The same on the keyboard, see `hotkeys`: "Ctrl+Alt+C", or nothing
    #[serde(default = "default_clip_keys")]
    pub clip_keys: String,
    #[serde(default)]
    pub screenshot_keys: String,
    /// The Share button of the Xbox Series controllers too, see `share_button`
    #[serde(default)]
    pub clip_share_button: bool,
    /// Dedicated Sunshine / Moonlight streaming profile (virtual display)
    #[serde(default)]
    pub stream_profile: StreamProfile,
    /// Talk to the Discord application of this PC, see `discord_rpc`
    #[serde(default = "default_true")]
    pub discord_rpc_enabled: bool,
    /// Show Vesper itself while its menus are on screen, not only the games
    #[serde(default = "default_true")]
    pub discord_in_menus: bool,
    /// Application the music screen opens, see `music_apps`. Empty: the first one found
    #[serde(default)]
    pub music_app: String,
    /// After an update, say its biggest additions once
    #[serde(default = "default_true")]
    pub show_whats_new: bool,
    /// Last version whose additions were seen, see `whats-new.ts`
    #[serde(default)]
    pub last_seen_version: Option<String>,
    /// Format of this profile, see `migrate_profile`
    #[serde(default)]
    pub profile_version: u32,
}

const PROFILE_VERSION: u32 = 2;

fn default_true() -> bool {
    true
}

fn default_message_scale() -> u32 {
    100
}

fn default_clip_seconds() -> u32 {
    60
}

fn default_clip_height() -> u32 {
    1080
}

fn default_clip_pad() -> String {
    crate::capture_gesture::DEFAULT_CLIP.to_string()
}

fn default_screenshot_pad() -> String {
    crate::capture_gesture::DEFAULT_SCREENSHOT.to_string()
}

fn default_clip_keys() -> String {
    "Ctrl+Alt+C".to_string()
}

fn default_desktop_launch_mode() -> String {
    "ask".to_string()
}

impl Default for GlobalTvProfile {
    fn default() -> Self {
        Self {
            button_style: "auto".to_string(),
            target_display: "primary".to_string(),
            target_display_name: None,
            multi_monitor_mode: "tv_only".to_string(),
            resolution: "native".to_string(),
            refresh_hz: 0,
            hdr_mode: "keep".to_string(),
            dpi_scale: 0,
            audio_device_id: crate::audio::TV_AUTO.to_string(),
            after_game_close: "vesper_tv".to_string(),
            custom_playnite_path: None,
            steamgriddb_api_key: None,
            setup_completed: false,
            desktop_only: false,
            handheld_mode: false,
            tour_completed: false,
            guide_wake_enabled: true,
            guide_hold_switcher: true,
            tv_on_pad: false,
            quiet_windows: false,
            global_hotkeys_enabled: true,
            start_with_windows: false,
            start_in_foreground: false,
            start_on_tv: false,
            desktop_launch_mode: default_desktop_launch_mode(),
            menu_sounds: true,
            menu_vibrations: true,
            dualsense_effects: true,
            overlay_notifications: true,
            message_scale: default_message_scale(),
            tv_margin: 0,
            moments_enabled: true,
            show_game_pass: true,
            show_xcloud: true,
            show_luna: false,
            show_gfn: false,
            show_free_games: true,
            show_deals: false,
            clips_enabled: false,
            clips_seconds: default_clip_seconds(),
            clips_height: default_clip_height(),
            clips_folder: String::new(),
            clips_old_folders: Vec::new(),
            idle_sleep: false,
            clip_pad: default_clip_pad(),
            screenshot_pad: default_screenshot_pad(),
            clip_keys: default_clip_keys(),
            screenshot_keys: String::new(),
            clip_share_button: false,
            stream_profile: StreamProfile::default(),
            discord_rpc_enabled: true,
            discord_in_menus: true,
            music_app: String::new(),
            show_whats_new: true,
            last_seen_version: None,
            profile_version: PROFILE_VERSION,
        }
    }
}

impl GlobalTvProfile {
    /// A file of an earlier version named both gestures of the controller with one word.
    pub fn name_gestures(&mut self) {
        if let Some((clip, screenshot)) = crate::capture_gesture::from_earlier_version(&self.clip_pad) {
            self.clip_pad = clip.to_string();
            self.screenshot_pad = screenshot.to_string();
        }
    }

    /// Builds an effective profile targeting the configured Moonlight virtual display.
    pub fn for_stream(&self) -> Result<GlobalTvProfile, String> {
        let sp = &self.stream_profile;
        if sp.target_display.trim().is_empty() {
            return Err(
                tr!("Aucun écran virtuel choisi : configurez-le dans Réglages, Streaming (Moonlight)"),
            );
        }
        let mut p = self.clone();
        p.target_display = sp.target_display.clone();
        p.target_display_name = sp.target_display_name.clone();
        p.multi_monitor_mode = if sp.turn_off_desk_screens {
            "tv_only".to_string()
        } else {
            "tv_primary".to_string()
        };
        p.resolution = sp.resolution.clone();
        p.refresh_hz = sp.refresh_hz;
        p.hdr_mode = sp.hdr_mode.clone();
        p.audio_device_id = sp.audio_device_id.clone();
        Ok(p)
    }

    /// Was this profile made by `for_stream`?
    pub fn is_stream(&self) -> bool {
        let stream = self.stream_profile.target_display.trim();
        !stream.is_empty() && self.target_display == self.stream_profile.target_display
    }

    /// Not for a virtual display: after a power cut there, nothing would start Vesper again to give Windows
    /// its notifications back.
    pub fn wants_quiet_windows(&self) -> bool {
        self.quiet_windows && !self.is_stream()
    }

    /// Device path of the virtual display to exclude from desktop snapshots, when enabled.
    pub fn excluded_desktop_display(&self) -> Option<&str> {
        let sp = &self.stream_profile;
        (sp.exclude_from_desktop && !sp.target_display.trim().is_empty())
            .then_some(sp.target_display.as_str())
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

/// RetroAchievements account. The key only allows reading, and stays on this PC.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RetroAccount {
    pub user: String,
    pub api_key: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct XboxAccount {
    pub api_key: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EpicAccount {
    /// Typed by hand. Empty: the account of the Epic launcher, see `or_launcher`
    pub account_id: String,
    /// The player does not want Epic achievements
    pub off: bool,
}

/// EA account, connected on EA's own page. The session opens the account: it never leaves this PC, not even in an export.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EaAccount {
    pub name: String,
    /// Identifier EA wants to give achievements
    pub player: String,
    pub session: String,
}

/// Marker sent to the WebView so it knows a secret is stored without ever seeing the plaintext value.
pub const SECRET_SET_MARKER: &str = "__VESPER_SECRET_SET__";

fn redact_secret(value: &str) -> String {
    if value.trim().is_empty() {
        String::new()
    } else {
        SECRET_SET_MARKER.to_string()
    }
}

fn sanitize_hex_color(color: &str) -> String {
    let c = color.trim();
    if c.len() == 7 && c.starts_with('#') && c[1..].bytes().all(|b| b.is_ascii_hexdigit()) {
        c.to_string()
    } else if c.is_empty() {
        String::new()
    } else {
        "#7db4ff".to_string()
    }
}

impl RetroAccount {
    pub fn is_complete(&self) -> bool {
        !self.user.is_empty() && !self.api_key.is_empty()
    }

    pub fn redacted(&self) -> Self {
        Self {
            user: self.user.clone(),
            api_key: redact_secret(&self.api_key),
        }
    }
}

impl XboxAccount {
    pub fn is_complete(&self) -> bool {
        !self.api_key.trim().is_empty()
    }

    pub fn redacted(&self) -> Self {
        Self {
            api_key: redact_secret(&self.api_key),
        }
    }
}

impl EpicAccount {
    /// The account to read: the chosen one, or else the one of the Epic launcher.
    pub fn or_launcher(&self, found: Option<String>) -> Self {
        let mut account = self.clone();
        if !account.off && !account.is_complete() {
            account.account_id = found.unwrap_or_default();
        }
        account
    }

    pub fn is_complete(&self) -> bool {
        !self.account_id.trim().is_empty()
    }
}

impl EaAccount {
    pub fn is_complete(&self) -> bool {
        !self.player.is_empty() && !self.session.is_empty()
    }

    pub fn redacted(&self) -> Self {
        Self {
            name: self.name.clone(),
            player: String::new(),
            session: redact_secret(&self.session),
        }
    }
}

/// Free IGDB key (a Twitch application), for the durations of the games.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct IgdbAccount {
    pub client_id: String,
    pub client_secret: String,
}

impl IgdbAccount {
    pub fn is_complete(&self) -> bool {
        !self.client_id.is_empty() && !self.client_secret.is_empty()
    }

    pub fn redacted(&self) -> Self {
        Self {
            client_id: self.client_id.clone(),
            client_secret: redact_secret(&self.client_secret),
        }
    }
}

/// Website added to the media apps, opened in full screen like them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MediaSite {
    pub id: String,
    pub name: String,
    pub url: String,
    /// Cover chosen by the user, see `pictures.rs`. Empty: the initial of the name
    pub image: String,
    /// Friends see its name and its icon on Discord. Otherwise it stays on this PC
    pub on_discord: bool,
}

/// Row of the home screen made by the user.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Collection {
    pub id: String,
    pub name: String,
    pub game_ids: Vec<String>,
}

/// One name, one collection, each game once.
pub fn clean_collections(list: Vec<Collection>) -> Vec<Collection> {
    let mut out: Vec<Collection> = Vec::new();
    for mut c in list.into_iter().take(40) {
        c.name = c.name.trim().chars().take(40).collect();
        if c.id.trim().is_empty() || c.name.is_empty() || out.iter().any(|o| o.id == c.id) {
            continue;
        }
        let mut seen = std::collections::HashSet::new();
        c.game_ids.retain(|id| seen.insert(id.clone()));
        out.push(c);
    }
    out
}

/// The first player of this PC. Games noted before there were several players are theirs.
pub const OWNER: &str = "owner";

/// Someone who plays on this PC: what they look like, and what they left aside while another one plays.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Player {
    pub id: String,
    pub name: String,
    pub color: String,
    pub avatar: Option<String>,
    pub theme: Option<String>,
    /// Covers, outline and background; none for a player saved before they could be chosen
    pub look: Option<Look>,
    /// Kept here only while someone else plays
    pub favorite_game_ids: Vec<String>,
    pub collections: Vec<Collection>,
    pub layout: Layout,
    /// Asked before opening this profile
    pub code: Code,
}

const MAX_PLAYERS: usize = 8;

/// How a player arranged the home screen and the media apps. Empty = Vesper's own order.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layout {
    /// Home rows, first to last; a row that is not listed keeps its usual place after them
    pub rows: Vec<String>,
    /// "" (last played) | "name" | "custom"
    pub favorites_sort: String,
    /// Row id ("favorites", "main", "media", "dock" for the Control Center, a console, a collection) -> ids in the chosen order
    pub orders: HashMap<String, Vec<String>>,
    /// Media apps this player does not want to see
    pub hidden_media: Vec<String>,
    /// Icons of the Control Center this player does not want to see
    pub hidden_dock: Vec<String>,
    /// Home rows this player does not want to see
    pub hidden_rows: Vec<String>,
    /// Game whose picture sits behind the name of this player, "own" for the one they brought, "" for none
    pub banner: String,
    /// The banner this player brought, see `pictures.rs`: it stays while a game is shown
    pub banner_picture: String,
    /// The part of the banner that stays in view: "" (middle) | "start" (top or left) | "end" (bottom or right)
    pub banner_position: String,
    /// Games this player is proud of, shown on their profile: 3 at most
    pub showcase: Vec<String>,
}

impl Layout {
    /// The page sends it whole: nothing endless or repeated may reach the settings file.
    pub fn cleaned(mut self) -> Self {
        fn unique(ids: &mut Vec<String>, max: usize) {
            let mut seen = std::collections::HashSet::new();
            ids.retain(|id| !id.trim().is_empty() && id.len() <= 512 && seen.insert(id.clone()));
            ids.truncate(max);
        }
        unique(&mut self.rows, 200);
        unique(&mut self.hidden_media, 200);
        unique(&mut self.hidden_dock, 50);
        unique(&mut self.hidden_rows, 200);
        unique(&mut self.showcase, 3);
        if self.banner.len() > 512 {
            self.banner.clear();
        }
        if !crate::pictures::is_id(&self.banner_picture) {
            self.banner_picture.clear();
        }
        if !matches!(self.banner_position.as_str(), "start" | "end") {
            self.banner_position.clear();
        }
        if !matches!(self.favorites_sort.as_str(), "name" | "custom") {
            self.favorites_sort.clear();
        }
        self.orders.retain(|_, ids| {
            unique(ids, 5000);
            !ids.is_empty()
        });
        self
    }
}

/// What a player wrote about a game.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GameMeta {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub status: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// "main" | "extra" | "full" -> seconds
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    pub times: HashMap<String, u64>,
    /// Personal rating 1..=5 stars
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rating: Option<u8>,
    /// Unix timestamp when marked completed / platinum
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completed_at: Option<u64>,
    /// What the playtime typed by hand adds to the one that was counted, or takes from it
    #[serde(skip_serializing_if = "is_zero")]
    pub added_seconds: i64,
    /// Kept with a finished game, which stays on the wall once it is not on this PC
    #[serde(skip_serializing_if = "String::is_empty")]
    pub title: String,
}

/// No playtime typed by hand goes further than this.
const MAX_ADDED_SECONDS: i64 = 100_000 * 3600;

fn is_zero(seconds: &i64) -> bool {
    *seconds == 0
}

impl GameMeta {
    fn cleaned(mut self) -> Self {
        self.status = self.status.trim().chars().take(20).collect();
        self.note = self.note.trim().chars().take(240).collect();
        self.times.retain(|kind, seconds| matches!(kind.as_str(), "main" | "extra" | "full") && *seconds > 0);
        self.rating = self.rating.filter(|&r| (1..=5).contains(&r));
        self.completed_at = self.completed_at.filter(|&t| t > 0);
        self.added_seconds = self.added_seconds.clamp(-MAX_ADDED_SECONDS, MAX_ADDED_SECONDS);
        self.title = self.title.trim().chars().take(200).collect();
        self
    }

    fn is_empty(&self) -> bool {
        self.status.is_empty()
            && self.note.is_empty()
            && self.times.is_empty()
            && self.rating.is_none()
            && self.completed_at.is_none()
            && self.added_seconds == 0
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PersistedState {
    pub global_profile: GlobalTvProfile,
    /// Language of the interface the last time, for what is said before it opens. Empty: the one of Windows
    #[serde(default)]
    pub language: String,
    /// See `page_store`
    #[serde(default)]
    pub page: crate::transfer::Page,
    #[serde(default)]
    pub game_overrides: HashMap<String, GameTvOverride>,
    /// Game id -> arguments and programs added to its start
    #[serde(default)]
    pub game_launch: HashMap<String, crate::game_launch::GameLaunch>,
    #[serde(default)]
    pub local_last_played: HashMap<String, u64>,
    #[serde(default)]
    pub manual_games: Vec<ManualGameEntry>,
    #[serde(default)]
    pub hidden_game_ids: Vec<String>,
    #[serde(default)]
    pub favorite_game_ids: Vec<String>,
    #[serde(default)]
    pub watched_folders: Vec<String>,
    /// Game id -> name given by the user
    #[serde(default)]
    pub custom_titles: HashMap<String, String>,
    /// Media app id -> custom URL (e.g. Jellyfin local server)
    #[serde(default)]
    pub media_app_urls: HashMap<String, String>,
    #[serde(default)]
    pub media_sites: Vec<MediaSite>,
    #[serde(default)]
    pub retro_account: RetroAccount,
    #[serde(default)]
    pub xbox_account: XboxAccount,
    #[serde(default)]
    pub epic_account: EpicAccount,
    #[serde(default)]
    pub ea_account: EaAccount,
    #[serde(default)]
    pub igdb: IgdbAccount,
    #[serde(default)]
    pub collections: Vec<Collection>,
    /// Of the player who plays, like the two above
    #[serde(default)]
    pub layout: Layout,
    #[serde(default)]
    pub players: Vec<Player>,
    /// Empty: the owner
    #[serde(default)]
    pub active_player: String,
    /// Player id -> game id -> status, note and durations written by hand
    #[serde(default)]
    pub game_meta: HashMap<String, HashMap<String, GameMeta>>,
    #[serde(default)]
    pub emulation: crate::emulation::EmulationSettings,
    /// What the last search found, offered in the settings
    #[serde(default)]
    pub emulation_found: crate::emulation::Found,
    /// Picture settings the user has seen working on the TV, see tv_check.rs
    #[serde(default)]
    pub confirmed_tv_settings: Vec<String>,
}

impl PersistedState {
    fn keys_mut(&mut self) -> impl Iterator<Item = &mut String> {
        self.global_profile
            .steamgriddb_api_key
            .iter_mut()
            .chain(std::iter::once(&mut self.retro_account.api_key))
            .chain(std::iter::once(&mut self.xbox_account.api_key))
            .chain(std::iter::once(&mut self.ea_account.session))
            .chain(std::iter::once(&mut self.igdb.client_secret))
            .chain(self.players.iter_mut().map(|p| &mut p.code.digits))
            .filter(|key| !key.is_empty())
    }

    fn has_plain_keys(&mut self) -> bool {
        self.keys_mut().any(|key| !secrets::is_sealed(key))
    }

    /// Decrypts the keys once read. One that belongs to another PC or user is forgotten.
    fn open_keys(&mut self) {
        for key in self.keys_mut() {
            *key = secrets::open(key).unwrap_or_else(|e| {
                logs::error(e);
                String::new()
            });
        }
        self.global_profile.steamgriddb_api_key.take_if(|key| key.is_empty());
    }

    /// Returns a copy safe to send over IPC to the WebView: API secrets are replaced by `SECRET_SET_MARKER`.
    pub fn redacted_for_frontend(&self) -> Self {
        let mut out = self.clone();
        out.global_profile.steamgriddb_api_key = out
            .global_profile
            .steamgriddb_api_key
            .as_deref()
            .filter(|k| !k.trim().is_empty())
            .map(|_| SECRET_SET_MARKER.to_string());
        out.retro_account = out.retro_account.redacted();
        out.xbox_account = out.xbox_account.redacted();
        out.ea_account = out.ea_account.redacted();
        out.igdb = out.igdb.redacted();
        out.players.iter_mut().for_each(|p| p.code.redact());
        out.page.clear(); // the page already has it
        out
    }

    pub fn active_player(&self) -> &str {
        if self.active_player.is_empty() { OWNER } else { &self.active_player }
    }

    /// Adds a player, or changes how one looks.
    pub fn save_player(&mut self, player: Player) -> Result<(), String> {
        let name: String = player.name.trim().chars().take(24).collect();
        if player.id.trim().is_empty() || name.is_empty() {
            return Err(tr!("Il faut un nom."));
        }
        let color = sanitize_hex_color(&player.color);
        let look = player.look.map(Look::cleaned);
        let full = self.players.len() >= MAX_PLAYERS;
        match self.players.iter_mut().find(|p| p.id == player.id) {
            Some(known) => {
                known.name = name;
                known.color = color;
                known.avatar = player.avatar;
                known.theme = player.theme;
                known.look = look;
            }
            None if full => {
                return Err(tr!("Vesper garde {count} joueurs au plus.", count = MAX_PLAYERS));
            }
            None => self.players.push(Player { name, color, look, favorite_game_ids: Vec::new(), collections: Vec::new(), layout: Layout::default(), code: Code::default(), ..player }),
        }
        Ok(())
    }

    /// Favorites and collections follow the player.
    pub fn switch_player(&mut self, id: &str) -> Result<(), String> {
        if id == self.active_player() {
            return Ok(());
        }
        if !self.players.iter().any(|p| p.id == id) {
            return Err(tr!("Ce joueur n’existe plus."));
        }
        let leaving = self.active_player().to_string();
        let favorites = std::mem::take(&mut self.favorite_game_ids);
        let collections = std::mem::take(&mut self.collections);
        let layout = std::mem::take(&mut self.layout);
        match self.players.iter_mut().find(|p| p.id == leaving) {
            Some(p) => {
                p.favorite_game_ids = favorites;
                p.collections = collections;
                p.layout = layout;
            }
            None => self.players.insert(0, Player {
                id: leaving,
                name: tr!("Joueur"),
                favorite_game_ids: favorites,
                collections,
                layout,
                ..Default::default()
            }),
        }
        if let Some(p) = self.players.iter_mut().find(|p| p.id == id) {
            self.favorite_game_ids = std::mem::take(&mut p.favorite_game_ids);
            self.collections = std::mem::take(&mut p.collections);
            self.layout = std::mem::take(&mut p.layout);
        }
        self.active_player = id.to_string();
        Ok(())
    }

    /// The owner stays; the one playing gives the place back to the owner first.
    pub fn remove_player(&mut self, id: &str) -> Result<(), String> {
        if id == OWNER {
            return Err(tr!("Le premier joueur ne peut pas être supprimé."));
        }
        if id == self.active_player() {
            self.switch_player(OWNER)?;
        }
        self.players.retain(|p| p.id != id);
        self.game_meta.remove(id);
        Ok(())
    }

    /// Settings read from a file someone gave: the same rules as what is typed in Vesper.
    pub fn checked(mut self) -> Self {
        let mut seen = std::collections::HashSet::new();
        self.players.retain(|p| !p.id.trim().is_empty() && !p.name.trim().is_empty() && seen.insert(p.id.clone()));
        self.players.truncate(MAX_PLAYERS);
        for player in &mut self.players {
            player.name = player.name.trim().chars().take(24).collect();
            player.color = sanitize_hex_color(&player.color);
            player.look = player.look.take().map(Look::cleaned);
            player.collections = clean_collections(std::mem::take(&mut player.collections));
            player.layout = std::mem::take(&mut player.layout).cleaned();
        }
        if !self.knows_player(&self.active_player) {
            self.active_player.clear();
        }
        self.collections = clean_collections(self.collections);
        self.layout = self.layout.cleaned();
        for (player, games) in std::mem::take(&mut self.game_meta) {
            for (game, meta) in games {
                let _ = self.set_game_meta(&player, &game, meta);
            }
        }
        for site in std::mem::take(&mut self.media_sites) {
            let id = site.id.clone();
            if !id.is_empty() {
                let _ = crate::media_apps::put_site(&mut self.media_sites, site, id);
            }
        }
        self.media_app_urls.retain(|_, url| crate::media_apps::sanitize_media_url(url).is_ok_and(|clean| !clean.is_empty()));
        self
    }

    fn knows_player(&self, id: &str) -> bool {
        id == OWNER || self.players.iter().any(|p| p.id == id)
    }

    /// An empty entry erases what was written about the game.
    pub fn set_game_meta(&mut self, player: &str, game_id: &str, meta: GameMeta) -> Result<(), String> {
        if !self.knows_player(player) {
            return Err(tr!("Ce joueur n’existe plus."));
        }
        let games = self.game_meta.entry(player.to_string()).or_default();
        let meta = meta.cleaned();
        if meta.is_empty() {
            games.remove(game_id);
        } else {
            games.insert(game_id.to_string(), meta);
        }
        Ok(())
    }

    /// Notes kept by the page before they were saved here. What is already here wins, and every player
    /// given gets an entry, so that the page knows they were taken.
    pub fn import_game_meta(&mut self, meta: HashMap<String, HashMap<String, GameMeta>>) {
        for (player, games) in meta {
            if !self.knows_player(&player) {
                continue;
            }
            let known = self.game_meta.entry(player).or_default();
            for (id, entry) in games {
                let entry = entry.cleaned();
                if !entry.is_empty() {
                    known.entry(id).or_insert(entry);
                }
            }
        }
    }

    pub fn set_favorite(&mut self, game_id: &str, favorite: bool) {
        self.favorite_game_ids.retain(|id| id != game_id);
        if favorite {
            self.favorite_game_ids.push(game_id.to_string());
        }
    }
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
    // Version 1 always started with the Xbox icons, whatever the controller.
    if profile.button_style == "xbox" {
        profile.button_style = "auto".to_string();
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

/// Writes through a temporary file, so that neither a crash nor a power cut leaves a truncated file.
pub fn write_atomic(path: &Path, content: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("tmp");
    let mut file = fs::File::create(&tmp)?;
    file.write_all(content.as_bytes())?;
    // On the disk before it takes the name of the other one: otherwise a power cut can leave it full of zeros
    file.sync_all()?;
    drop(file);
    fs::rename(tmp, path)
}

/// Where the settings of this run come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadedFrom {
    File,
    /// The file was damaged or gone: the copy of an earlier start was used
    Backup,
    Nothing,
}

pub fn backup_path(path: &Path) -> PathBuf {
    path.with_extension("backup.json")
}

/// Every start that reads valid settings keeps a copy of them. Damaged settings are set aside, never
/// overwritten, and that copy is used instead.
pub fn load_state_from_path(path: &Path) -> (PersistedState, LoadedFrom) {
    let read = |path: &Path| {
        let raw = fs::read_to_string(path).ok()?;
        let mut state = serde_json::from_str::<PersistedState>(&raw).ok()?;
        state.global_profile.name_gestures();
        Some((raw, state))
    };
    let backup = backup_path(path);
    if let Some((raw, mut state)) = read(path) {
        let had_plain_keys = state.has_plain_keys();
        state.open_keys();
        match to_json(&state) {
            Ok(sealed) if had_plain_keys => {
                // Written by an earlier version: neither file keeps a readable key
                let _ = write_atomic(&backup, &sealed);
                let _ = write_atomic(path, &sealed);
            }
            _ => {
                let _ = write_atomic(&backup, &raw);
            }
        }
        return (state, LoadedFrom::File);
    }
    if path.exists() {
        let _ = fs::copy(path, path.with_extension("damaged.json"));
    }
    match read(&backup) {
        Some((_, mut state)) => {
            state.open_keys();
            (state, LoadedFrom::Backup)
        }
        None => (PersistedState::default(), LoadedFrom::Nothing),
    }
}

/// Content of the file: the keys are encrypted there, and only there.
fn to_json(state: &PersistedState) -> Result<String, String> {
    let mut state = state.clone();
    for key in state.keys_mut() {
        match secrets::seal(key) {
            Ok(sealed) => *key = sealed,
            Err(e) => {
                logs::error(format!("Chiffrement DPAPI impossible : {e}"));
                return Err(tr!("Vos réglages ne sont pas enregistrés : {e}", e));
            }
        }
    }
    serde_json::to_string_pretty(&state)
        .map_err(|e| crate::lang::technical(format!("Impossible de sérialiser les réglages : {e}")))
}

pub fn save_state_to_path(path: &Path, state: &PersistedState) -> Result<(), String> {
    let json = to_json(state)?;
    write_atomic(path, &json).map_err(|e| tr!("Vos réglages ne sont pas enregistrés : {e}", e))
}

pub fn load_state() -> (PersistedState, LoadedFrom) {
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
    fn favorites_and_collections_follow_the_player() {
        let player = |id: &str, name: &str| Player { id: id.into(), name: name.into(), ..Default::default() };
        let mut s = PersistedState::default();
        s.favorite_game_ids = vec!["a".into()];
        s.collections = vec![Collection { id: "c".into(), name: "C".into(), game_ids: vec![] }];
        s.save_player(player(OWNER, "Un")).unwrap();
        s.save_player(player("p2", "Deux")).unwrap();
        assert!(s.save_player(player("p3", "  ")).is_err());

        s.switch_player("p2").unwrap();
        assert!(s.favorite_game_ids.is_empty() && s.collections.is_empty());
        s.set_favorite("b", true);
        s.save_player(Player { color: "#fff".into(), ..player(OWNER, "Un bis") }).unwrap();
        s.switch_player(OWNER).unwrap();
        assert_eq!(s.favorite_game_ids, ["a"]);
        assert_eq!(s.collections.len(), 1);
        s.switch_player("p2").unwrap();
        assert_eq!(s.favorite_game_ids, ["b"]);
        assert!(s.switch_player("nobody").is_err());
        assert_eq!(s.favorite_game_ids, ["b"]);

        assert!(s.remove_player(OWNER).is_err());
        s.remove_player("p2").unwrap();
        assert_eq!(s.active_player(), OWNER);
        assert_eq!(s.favorite_game_ids, ["a"]);
        assert_eq!(s.players.len(), 1);
    }

    #[test]
    fn the_layout_follows_the_player_and_is_cleaned() {
        let mut s = PersistedState::default();
        s.save_player(Player { id: "p2".into(), name: "Deux".into(), ..Default::default() }).unwrap();
        let sent = Layout {
            rows: vec!["favorites".into(), "recent".into(), "favorites".into(), " ".into()],
            favorites_sort: "autre".into(),
            orders: HashMap::from([("favorites".into(), vec!["b".into(), "a".into(), "b".into()]), ("media".into(), vec![])]),
            hidden_media: vec!["netflix".into(), "netflix".into(), "".into()],
            hidden_dock: vec!["night".into(), "night".into()],
            hidden_rows: vec!["main".into(), "main".into()],
            banner: "x".repeat(600),
            banner_picture: "../../settings".into(),
            banner_position: "autre".into(),
            showcase: ["a", "b", "b", "c", "d"].map(String::from).to_vec(),
        };
        s.layout = sent.cleaned();
        assert_eq!(s.layout.rows, ["favorites", "recent"]);
        assert_eq!(s.layout.favorites_sort, "");
        assert_eq!(s.layout.orders.len(), 1);
        assert_eq!(s.layout.orders["favorites"], ["b", "a"]);
        assert_eq!(s.layout.hidden_media, ["netflix"]);
        assert_eq!(s.layout.hidden_dock, ["night"]);
        assert_eq!(s.layout.hidden_rows, ["main"]);
        assert_eq!(s.layout.banner, "");
        assert_eq!(s.layout.banner_picture, "");
        assert_eq!(s.layout.banner_position, "");
        let own = Layout { banner: "own".into(), banner_picture: "18f3a".into(), banner_position: "end".into(), ..Default::default() };
        assert_eq!(own.clone().cleaned(), own);
        assert_eq!(s.layout.showcase, ["a", "b", "c"]);

        let mine = s.layout.clone();
        s.switch_player("p2").unwrap();
        assert_eq!(s.layout, Layout::default());
        s.switch_player(OWNER).unwrap();
        assert_eq!(s.layout, mine);
    }

    #[test]
    fn notes_belong_to_a_player_and_an_import_never_overwrites_them() {
        let note = |text: &str| GameMeta { note: text.into(), ..Default::default() };
        let mut s = PersistedState::default();
        s.save_player(Player { id: "p2".into(), name: "Deux".into(), ..Default::default() }).unwrap();
        s.set_game_meta(OWNER, "steam:1", note("  ici  ")).unwrap();
        assert!(s.set_game_meta("nobody", "steam:1", note("x")).is_err());

        let old = GameMeta {
            status: "playing".into(),
            times: HashMap::from([("main".into(), 3600), ("extra".into(), 0), ("autre".into(), 5)]),
            ..Default::default()
        };
        s.import_game_meta(HashMap::from([
            (OWNER.to_string(), HashMap::from([("steam:1".into(), note("ancienne")), ("steam:2".into(), old)])),
            ("p2".to_string(), HashMap::new()),
            ("nobody".to_string(), HashMap::from([("steam:1".into(), note("perdue"))])),
        ]));
        assert_eq!(s.game_meta[OWNER]["steam:1"].note, "ici");
        assert_eq!(s.game_meta[OWNER]["steam:2"].times, HashMap::from([("main".to_string(), 3600)]));
        let away = GameMeta { status: "completed".into(), title: " Spider-Man ".into(), ..Default::default() };
        s.set_game_meta(OWNER, "epic:be23", away).unwrap();
        assert_eq!(s.game_meta[OWNER]["epic:be23"].title, "Spider-Man");
        assert!(s.game_meta["p2"].is_empty() && !s.game_meta.contains_key("nobody"));

        // Read back from the file, and still there while someone else plays
        let path = unique_temp_file("settings.json");
        s.switch_player("p2").unwrap();
        save_state_to_path(&path, &s).unwrap();
        let (mut loaded, _) = load_state_from_path(&path);
        assert_eq!(loaded.game_meta, s.game_meta);
        let _ = fs::remove_dir_all(path.parent().unwrap());

        // A playtime typed by hand is enough to keep the entry, and may be lower than what was counted
        let typed = GameMeta { added_seconds: -3600, ..Default::default() };
        loaded.set_game_meta(OWNER, "manual:1", typed.clone()).unwrap();
        assert_eq!(loaded.game_meta[OWNER]["manual:1"], typed);
        assert_eq!(serde_json::to_string(&typed).unwrap(), r#"{"added_seconds":-3600}"#);
        loaded.set_game_meta(OWNER, "steam:1", GameMeta::default()).unwrap();
        assert!(!loaded.game_meta[OWNER].contains_key("steam:1"));
        loaded.remove_player("p2").unwrap();
        assert!(!loaded.game_meta.contains_key("p2"));
    }

    #[test]
    fn default_global_profile_has_valid_button_and_hdr_values() {
        let p = GlobalTvProfile::default();
        assert_eq!(p.button_style, "auto");
        assert_eq!(p.hdr_mode, "keep");
        assert_eq!(p.resolution, "native");
        assert_eq!(p.refresh_hz, 0);
        assert_eq!(p.desktop_launch_mode, "ask");
        assert!(!p.handheld_mode);
        assert!(!p.tour_completed);
    }

    #[test]
    fn redacts_secrets_for_frontend_and_validates_player_color() {
        let mut s = PersistedState::default();
        s.global_profile.steamgriddb_api_key = Some("real-sgdb".into());
        s.retro_account = RetroAccount { user: "alice".into(), api_key: "real-retro".into() };
        s.igdb = IgdbAccount { client_id: "cid".into(), client_secret: "real-igdb".into() };
        let red = s.redacted_for_frontend();
        assert_eq!(red.global_profile.steamgriddb_api_key.as_deref(), Some(SECRET_SET_MARKER));
        assert_eq!(red.retro_account.user, "alice");
        assert_eq!(red.retro_account.api_key, SECRET_SET_MARKER);
        assert_eq!(red.igdb.client_id, "cid");
        assert_eq!(red.igdb.client_secret, SECRET_SET_MARKER);

        s.save_player(Player {
            id: OWNER.into(),
            name: "Alice".into(),
            color: "red; background-image: url(evil)".into(),
            ..Default::default()
        }).unwrap();
        assert_eq!(s.players[0].color, "#7db4ff");
    }

    #[test]
    fn the_look_belongs_to_the_player_and_is_checked() {
        let mut s = PersistedState::default();
        let look = |shape: &str| Some(Look { shape: shape.into(), picture: "18f3a".into(), ..Default::default() });
        let player = |look| Player { id: OWNER.into(), name: "A".into(), look, ..Default::default() };
        s.save_player(player(None)).unwrap();
        assert_eq!(s.players[0].look, None, "a player of an earlier version chose nothing yet");
        s.save_player(player(look("square"))).unwrap();
        assert_eq!(s.players[0].look, look("square"));
        s.save_player(player(look("url(evil)"))).unwrap();
        assert_eq!(s.players[0].look, look(""));
        s.players[0].look = look("x");
        assert_eq!(s.checked().players[0].look, look(""), "a file someone gave follows the same rules");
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

        let tv = || Some((r"\\?\DISPLAY#TV0001#x".to_string(), "LIVINGROOM_TV".to_string()));
        assert!(migrate_profile(&mut p, |_| tv()));
        assert_eq!(p.target_display, r"\\?\DISPLAY#TV0001#x");
        assert_eq!(p.target_display_name.as_deref(), Some("LIVINGROOM_TV"));
        assert_eq!(p.multi_monitor_mode, "tv_only");
        assert_eq!(p.audio_device_id, "tv_auto");

        // Later choices of the user are never overwritten.
        p.button_style = "xbox".to_string();
        p.multi_monitor_mode = "extend".to_string();
        assert!(!migrate_profile(&mut p, |_| tv()));
        assert_eq!(p.multi_monitor_mode, "extend");
        assert_eq!(p.button_style, "xbox");
    }

    #[test]
    fn epic_uses_the_account_of_its_launcher_unless_told_otherwise() {
        let found = || Some("a".repeat(32));
        let id = |account: &EpicAccount| account.or_launcher(found()).account_id;
        // Settings from before: no ID means that nothing was chosen
        let before: EpicAccount = serde_json::from_str(r#"{"account_id":""}"#).unwrap();
        assert_eq!(id(&before), "a".repeat(32));
        assert!(!before.or_launcher(None).is_complete());

        assert_eq!(id(&EpicAccount { account_id: "b".repeat(32), off: false }), "b".repeat(32), "typed by hand");
        assert!(!EpicAccount { off: true, ..Default::default() }.or_launcher(found()).is_complete(), "signed out");
    }

    #[test]
    fn the_gesture_chosen_in_an_earlier_version_is_kept() {
        let read = |gesture: Option<&str>| {
            let mut raw = serde_json::to_value(GlobalTvProfile::default()).unwrap();
            let obj = raw.as_object_mut().unwrap();
            for key in ["clip_pad", "screenshot_pad", "clip_keys", "screenshot_keys"] {
                obj.remove(key);
            }
            if let Some(gesture) = gesture {
                obj.insert("clip_gesture".into(), gesture.into());
            }
            let mut p: GlobalTvProfile = serde_json::from_value(raw).unwrap();
            p.name_gestures();
            assert_eq!((p.clip_keys.as_str(), p.screenshot_keys.as_str()), ("Ctrl+Alt+C", ""));
            (p.clip_pad, p.screenshot_pad)
        };
        let both = |clip: &str, image: &str| (clip.to_string(), image.to_string());
        assert_eq!(read(None), both("twice:create", "hold:create"));
        assert_eq!(read(Some("double")), both("twice:create", "hold:create"));
        assert_eq!(read(Some("hold")), both("hold:create", "twice:create"));
        assert_eq!(read(Some("sticks")), both("hold:l3+r3", "hold:create"));
    }

    #[test]
    fn version_1_icons_follow_the_controller() {
        let mut p = GlobalTvProfile {
            profile_version: 1,
            button_style: "xbox".to_string(),
            multi_monitor_mode: "tv_primary".to_string(),
            ..Default::default()
        };
        assert!(migrate_profile(&mut p, |_| None));
        assert_eq!(p.button_style, "auto");
        assert_eq!(p.multi_monitor_mode, "tv_primary");
    }

    #[test]
    fn damaged_settings_come_back_from_the_copy() {
        let path = unique_temp_file("settings.json");
        assert_eq!(load_state_from_path(&path).1, LoadedFrom::Nothing);

        let mut state = PersistedState::default();
        state.set_favorite("steam:1", true);
        save_state_to_path(&path, &state).unwrap();
        assert_eq!(load_state_from_path(&path).1, LoadedFrom::File);

        fs::write(&path, "{\"global_prof").unwrap();
        for _ in 0..2 {
            let (loaded, from) = load_state_from_path(&path);
            assert_eq!(from, LoadedFrom::Backup);
            assert_eq!(loaded.favorite_game_ids, vec!["steam:1".to_string()]);
        }
        let aside = fs::read_to_string(path.with_extension("damaged.json")).unwrap();
        assert_eq!(aside, "{\"global_prof");
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn keys_are_encrypted_in_both_files_and_readable_in_memory() {
        let path = unique_temp_file("settings.json");
        let mut state = PersistedState::default();
        state.global_profile.steamgriddb_api_key = Some("sgdb-secret".to_string());
        state.retro_account.api_key = "retro-secret".to_string();
        state.ea_account.session = "ea-secret".to_string();
        // File of an earlier version
        write_atomic(&path, &serde_json::to_string(&state).unwrap()).unwrap();

        for _ in 0..2 {
            let (loaded, from) = load_state_from_path(&path);
            assert_eq!(from, LoadedFrom::File);
            assert_eq!(loaded.global_profile.steamgriddb_api_key.as_deref(), Some("sgdb-secret"));
            assert_eq!(loaded.retro_account.api_key, "retro-secret");
            assert_eq!(loaded.ea_account.session, "ea-secret");
            for file in [&path, &backup_path(&path)] {
                assert!(!fs::read_to_string(file).unwrap().contains("-secret"));
            }
            save_state_to_path(&path, &loaded).unwrap();
        }
        // Damaged: the copy gives readable keys too
        fs::write(&path, "{").unwrap();
        let (loaded, from) = load_state_from_path(&path);
        assert_eq!(from, LoadedFrom::Backup);
        assert_eq!(loaded.retro_account.api_key, "retro-secret");
        let _ = fs::remove_dir_all(path.parent().unwrap());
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
        assert!(parsed.global_profile.guide_wake_enabled);
        assert_eq!(parsed.global_profile.desktop_launch_mode, "ask");
        assert!(parsed.global_profile.global_hotkeys_enabled);
        assert!(!parsed.global_profile.show_deals);
        assert!(!GlobalTvProfile::default().show_deals);
        assert_eq!(
            parsed
                .game_overrides
                .get("steam:1245620")
                .and_then(|o| o.vrr_fullscreen_hint),
            Some(true)
        );
        assert!(parsed.manual_games.is_empty());
        assert!(parsed.hidden_game_ids.is_empty());
        assert!(parsed.favorite_game_ids.is_empty());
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
        state.set_favorite("steam:1", true);
        state.set_favorite("epic:2", true);
        state.set_favorite("steam:1", true);
        state.set_favorite("epic:2", false);

        save_state_to_path(&path, &state).expect("save to temp dir");
        let (loaded, from) = load_state_from_path(&path);
        assert_eq!(from, LoadedFrom::File);

        assert_eq!(loaded.manual_games, state.manual_games);
        assert_eq!(loaded.hidden_game_ids, vec!["steam:999".to_string()]);
        assert_eq!(loaded.favorite_game_ids, vec!["steam:1".to_string()]);
        assert_eq!(loaded.watched_folders, vec![r"D:\Jeux".to_string()]);

        if let Some(dir) = path.parent() {
            let _ = fs::remove_dir_all(dir);
        }
    }
}
