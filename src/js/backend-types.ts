/* Écrit par scripts/rust-types.ts à partir du moteur (src-tauri) : ne pas modifier, relancer « npm run types » */

/** `T`, dont les champs `K` sont complétés par le moteur s'ils manquent */
type WithDefaults<T, K extends keyof T> = Omit<T, K> & Partial<Pick<T, K>>;

/** spotify.rs */
export interface Account {
  client_id: string;
  connected: boolean;
  name: string | null;
  error: string | null;
}

/** achievements.rs */
export interface Achievement {
  title: string;
  description: string;
  icon: string | null;
  unlocked: boolean;
  unlocked_at: number;
  rarity: number | null;
  points: number | null;
  hidden: boolean;
}

/** play.rs */
export interface ActiveSessionInfo {
  game_id: string;
  title: string;
  start_unix: number;
  elapsed_seconds: number;
}

/** admin_games.rs */
export interface AdminAccess {
  needed: boolean;
  allowed: boolean;
  possible: boolean;
  mouse_only: boolean;
}

/** mixer.rs */
export interface AppSound {
  id: string;
  name: string;
  volume: number;
  muted: boolean;
  kind: SoundKind;
}

/** app_update.rs */
export interface AppUpdateStatus {
  current_version: string;
  state: string;
  version: string | null;
  notes: string | null;
  progress: number | null;
  message: string | null;
}

/** hardware.rs */
export interface AudioOutputInfo {
  id: string;
  name: string;
  is_default: boolean;
  is_unplugged: boolean;
}

/** bluetooth.rs */
export interface BluetoothDeviceItem {
  address: string;
  name: string;
  kind: string;
  connected: boolean;
  paired: boolean;
}

/** bluetooth.rs */
export interface BluetoothSnapshot {
  available: boolean;
  devices: BluetoothDeviceItem[];
}

/** lib.rs */
export interface BootstrapPayload {
  library: LibraryPayload;
  library_is_last: boolean;
  hardware: HardwareSnapshot;
  settings: PersistedState;
  tv_status: TvModeStatus;
  hotkey_warning: string | null;
  pad_brand: string | null;
  emulation_systems: EmulationSystem[];
  settings_from_backup: boolean;
  pro: ProStatus;
}

/** handheld.rs */
export interface BrightnessState {
  supported: boolean;
  percent: number;
}

/** transfer.rs */
export interface Brought {
  title: string;
  path: string;
}

/** clips.rs */
export interface Clip {
  id: string;
  game: string;
  kind: string;
  path: string;
  created: number;
  duration_ms: number | null;
  size: number;
  thumb: string | null;
}

/** clips.rs */
export interface ClipStatus {
  available: boolean;
  enabled: boolean;
  recording: boolean;
  buffered_seconds: number;
  message: string;
  share_button: boolean;
}

/** commands/clips.rs */
export interface ClipsPlace {
  folder: string;
  chosen: boolean;
  missing: boolean;
  instead: string;
}

/** player_code.rs */
export interface Code {
  digits: string;
  wrong: number;
  wait_until: number;
  drops_at: number;
}

/** player_code.rs */
export interface CodeAnswer {
  open: boolean;
  left: number;
  wait: number;
  kept: boolean;
  settings: PersistedState | null;
}

/** settings.rs */
export interface Collection {
  id: string;
  name: string;
  game_ids: string[];
}

/** covers.rs */
export interface CoverReadyEvent {
  game_id: string;
  cover_data_url: string | null;
  cover_missing: boolean;
  hero_data_url: string | null;
  logo_data_url: string | null;
  square_data_url: string | null;
  details: GameDetails | null;
}

/** deals.rs */
export interface Deal {
  id: string;
  store: string;
  title: string;
  card: string | null;
  hero: string | null;
  price: number;
  full_price: number;
  off: number;
  discreet: boolean;
  liked: number;
  until: number | null;
  about: string | null;
  genres: string[];
  page: string;
}

/** deals.rs */
export interface Deals {
  currency: string;
  list: Deal[];
}

/** stores.rs */
export interface DetectedGame {
  id: string;
  store_id: string;
  store_name: string;
  title: string;
  install_dir: string;
  launch_target: LaunchTarget;
  cover_data_url: string | null;
  cover_missing: boolean;
  hero_data_url: string | null;
  logo_data_url: string | null;
  square_data_url: string | null;
  details: GameDetails | null;
  last_played_unix: number;
  hidden: boolean;
}

/** hardware.rs */
export interface DisplayInfo {
  id: string;
  gdi_name: string;
  name: string;
  label: string;
  is_primary: boolean;
  is_active: boolean;
  current_width: number;
  current_height: number;
  current_hz: number;
  resolutions: string[];
  refresh_rates: number[];
}

/** pictures.rs */
export interface Drawn {
  poster: string;
  wide: string | null;
}

/** storage.rs */
export interface DriveSpace {
  drive: string;
  total_bytes: number;
  free_bytes: number;
}

/** storage.rs */
export interface DriveSummary {
  drive: string;
  label: string;
  total_bytes: number;
  free_bytes: number;
  games_bytes: number;
}

/** settings.rs */
export interface EaAccount {
  name: string;
  player: string;
  session: string;
}

/** emulation.rs */
export interface EmulationSettings {
  emulators: Record<string, string>;
  folders: string[];
  per_game: Record<string, string>;
}

/** lib.rs */
export interface EmulationSystem {
  id: string;
  name: string;
}

/** settings.rs */
export interface EpicAccount {
  account_id: string;
  off: boolean;
}

/** stores/manual.rs */
export interface FolderCandidate {
  exe_path: string;
  title: string;
  install_dir: string | null;
  size_bytes: number;
}

/** stores/manual.rs */
export interface FolderScanResult {
  folder: string;
  candidates: FolderCandidate[];
  truncated: boolean;
}

/** emulation.rs */
export interface Found {
  emulators: FoundEmulator[];
  folders: FoundFolder[];
}

/** emulation.rs */
export interface FoundEmulator {
  name: string;
  path: string;
  systems: string[];
}

/** emulation.rs */
export interface FoundFolder {
  path: string;
  count: number;
  systems: string[];
}

/** free_games.rs */
export interface FreeGame {
  id: string;
  store: string;
  title: string;
  cover: string | null;
  since: number;
  until: number | null;
}

/** official.rs */
export interface GameDetails {
  pegi: string | null;
  genres: string[];
  developer: string | null;
  publisher: string | null;
  year: number | null;
  description: string | null;
  in_game_purchases: boolean;
  online_interactions: boolean;
  controller_support: string | null;
  local_coop: boolean;
  metacritic: number | null;
  steam_review_score: number | null;
  steam_review_desc: string | null;
  screenshots: string[];
}

/** durations.rs */
export interface GameDuration {
  title: string;
  main: number;
  extra: number;
  full: number;
  checked: number;
}

/** game_launch.rs */
export interface GameLaunch {
  arguments: string;
  before: string;
  after: string;
}

/** game_launch.rs */
export interface GameLaunchInfo extends GameLaunch {
  takes_arguments: boolean;
}

/** official.rs */
export interface GameMedia {
  trailer_url: string | null;
  screenshots: string[];
}

/** settings.rs */
export interface GameMeta {
  status?: string;
  note?: string;
  times?: Record<string, number>;
  rating?: number | null;
  completed_at?: number | null;
  added_seconds?: number;
  title?: string;
}

/** achievements.rs */
export interface GameProgress {
  key: string;
  title: string;
  source: string;
  total: number;
  unlocked: number;
  percent: number | null;
  last_unlock: number;
  image: string | null;
  library_id: string | null;
}

/** storage.rs */
export interface GameStorageItem {
  game_id: string;
  title: string;
  store_id: string;
  store_name: string;
  install_dir: string;
  drive: string;
  bytes: number;
  cover_data_url: string | null;
}

/** settings.rs */
export interface GameTvOverride {
  resolution: string | null;
  refresh_hz: number | null;
  hdr_mode: string | null;
  audio_device_id: string | null;
  vrr_fullscreen_hint: boolean | null;
}

/** updates.rs */
export interface GameUpdate {
  game_id: string;
  store: string;
  title: string;
  state: UpdateState;
  progress: number | null;
  downloaded: number | null;
  total: number | null;
  speed: number | null;
  new_install: boolean;
}

/** gfn.rs */
export interface GfnMatch {
  id: string;
  title: string;
  cover: string | null;
  hero: string | null;
  owned: string[];
}

/** gfn.rs */
export interface GfnOwned {
  id: string;
  title: string;
}

/** settings.rs */
export interface GlobalTvProfile {
  button_style: string;
  target_display: string;
  target_display_name: string | null;
  multi_monitor_mode: string;
  resolution: string;
  refresh_hz: number;
  hdr_mode: string;
  dpi_scale: number;
  audio_device_id: string;
  after_game_close: string;
  custom_playnite_path: string | null;
  steamgriddb_api_key: string | null;
  setup_completed: boolean;
  desktop_only: boolean;
  handheld_mode: boolean;
  tour_completed: boolean;
  guide_wake_enabled: boolean;
  guide_hold_switcher: boolean;
  tv_on_pad: boolean;
  quiet_windows: boolean;
  global_hotkeys_enabled: boolean;
  start_with_windows: boolean;
  start_in_foreground: boolean;
  start_on_tv: boolean;
  desktop_launch_mode: string;
  menu_sounds: boolean;
  menu_vibrations: boolean;
  dualsense_effects: boolean;
  overlay_notifications: boolean;
  message_scale: number;
  tv_margin: number;
  moments_enabled: boolean;
  show_game_pass: boolean;
  show_xcloud: boolean;
  show_luna: boolean;
  show_gfn: boolean;
  show_free_games: boolean;
  show_deals: boolean;
  clips_enabled: boolean;
  clips_seconds: number;
  clips_height: number;
  clips_folder: string;
  clips_old_folders: string[];
  idle_sleep: boolean;
  clip_pad: string;
  screenshot_pad: string;
  clip_keys: string;
  screenshot_keys: string;
  clip_share_button: boolean;
  stream_profile: StreamProfile;
  discord_rpc_enabled: boolean;
  discord_in_menus: boolean;
  music_app: string;
  show_whats_new: boolean;
  last_seen_version: string | null;
  profile_version: number;
}

/** lib.rs */
export interface GuideEvent {
  title: string | null;
  over_game: boolean;
  desktop_overlay: boolean;
  page: string | null;
}

/** hardware.rs */
export interface HardwareSnapshot {
  displays: DisplayInfo[];
  audio_outputs: AudioOutputInfo[];
  xinput_controllers: number;
}

/** hotkeys.rs */
export interface HotkeysEvent {
  warning: string | null;
}

/** settings.rs */
export interface IgdbAccount {
  client_id: string;
  client_secret: string;
}

/** app_keyboard.rs */
export interface Input {
  text: string | null;
  key: string | null;
}

/** audio.rs */
export interface LateSwitch {
  ok: boolean;
  message: string;
  choose: boolean;
}

/** launch.rs */
export interface LaunchEvent {
  game_id: string;
  state: LaunchState;
  message: string | null;
}

/** launch.rs */
export type LaunchState = 'starting' | 'slow' | 'behind' | 'front' | 'failed' | 'ended';

/** stores.rs */
export type LaunchTarget = { kind: 'protocol_uri'; uri: string; } | { kind: 'executable'; path: string; args: string[]; working_dir: string | null; };

/** settings.rs */
export interface Layout {
  rows: string[];
  favorites_sort: string;
  orders: Record<string, string[]>;
  hidden_media: string[];
  hidden_dock: string[];
  hidden_rows: string[];
  banner: string;
  banner_picture: string;
  banner_position: string;
  showcase: string[];
}

/** stores.rs */
export interface LibraryPayload {
  games: DetectedGame[];
  stores: StoreSummary[];
  playnite_installed: boolean;
  playnite_path: string | null;
  arrivals: Record<string, number>;
}

/** lib.rs */
export interface LibrarySettingsUpdate {
  library: LibraryPayload;
  settings: PersistedState;
}

/** themes.rs */
export interface Look {
  shape: string;
  outline: string;
  frame: string;
  backdrop: string;
  wallpaper: string;
  picture: string;
  accent: string;
  home: string;
  theme: ShopTheme | null;
}

/** luna.rs */
export interface LunaGame {
  id: string;
  slug: string;
  title: string;
  description: string | null;
  cover: string | null;
  hero: string | null;
  tiny: string | null;
}

/** lyrics.rs */
export interface LyricLine {
  time_ms: number;
  text: string;
}

/** lyrics.rs */
export interface LyricsResult {
  found: boolean;
  instrumental: boolean;
  lines: LyricLine[];
  plain: string | null;
}

/** settings.rs */
export interface ManualGameEntry {
  id: string;
  title: string;
  exe_path: string;
  arguments: string | null;
  working_dir: string | null;
  cover_path: string | null;
  install_dir: string | null;
}

/** stores/manual.rs */
export interface ManualGameInput {
  title: string;
  exe_path: string;
  arguments: string | null;
  working_dir: string | null;
  cover_path: string | null;
  install_dir: string | null;
}

/** media_apps.rs */
export interface MediaAppItem {
  id: string;
  name: string;
  tagline: string;
  accent: string;
  url: string;
  default_url: string;
  configurable_url: boolean;
  installed: boolean;
  launch_kind: string;
  native_path: string | null;
  control: string;
  needs_chrome: boolean;
  custom: boolean;
  image: string;
  on_discord: boolean;
}

/** settings.rs */
export interface MediaSite {
  id: string;
  name: string;
  url: string;
  image: string;
  on_discord: boolean;
}

/** app_keyboard.rs */
export interface Message extends Partial<View> {
  action: string;
}

/** moments.rs */
export interface Moment {
  game_id: string;
  url: string;
  at: number;
}

/** music_apps.rs */
export interface MusicApp {
  id: string;
  name: string;
}

/** commands/music.rs */
export interface MusicState {
  installed: boolean;
  spotify_installed: boolean;
  apps: MusicApp[];
  searching_apps: boolean;
  now: NowPlaying | null;
  volume: number | null;
}

/** media.rs */
export interface NowPlaying {
  title: string;
  artist: string;
  album: string;
  playing: boolean;
  art: string | null;
  position_ms: number;
  duration_ms: number;
  can_next: boolean;
  can_previous: boolean;
  app_name: string;
  is_spotify: boolean;
}

/** stores/uninstall.rs */
export type Opened = 'uninstaller' | 'store' | 'removed';

/** overlay.rs */
export interface OverlayNotification {
  kind: string;
  title: string;
  body: string | null;
  thumb: string | null;
  duration_ms: number | null;
  until_closed: string | null;
  text: TranslatedText | null;
  sound: string | null;
}

/** achievements.rs */
export interface Overview {
  games: GameProgress[];
  recent: RecentUnlock[];
  year_count: number;
  year_rarest: RecentUnlock | null;
  steam_found: boolean;
  galaxy_found: boolean;
  playnite_found: boolean;
  retro_user: string | null;
  retro_points: number;
  retro_error: string | null;
  xbox_gamertag: string | null;
  xbox_gamerscore: number;
  xbox_error: string | null;
  epic_connected: boolean;
  epic_launcher_id: string | null;
  epic_error: string | null;
  ea_error: string | null;
}

/** stores/steam_owned.rs */
export interface OwnedGame {
  id: string;
  store_id: string;
  store_name: string;
  title: string;
  cover_data_url: string | null;
}

/** playstation.rs */
export interface PadBattery {
  percent: number;
  charging: boolean;
  rough: boolean;
}

/** gamepad.rs */
export interface PadConflict {
  id: string;
  app_name: string;
  detail: string;
  advice: string;
}

/** gamepad.rs */
export interface PadEventPayload {
  action: string;
  brand: string;
  repeat: boolean;
}

/** gamepad.rs */
export interface PadLevel {
  id: string;
  name: string;
  battery: PadBattery | null;
  can_turn_off: boolean;
}

/** pad_test.rs */
export interface PadState {
  connected: boolean;
  brand: string;
  dpad_up: boolean;
  dpad_down: boolean;
  dpad_left: boolean;
  dpad_right: boolean;
  confirm: boolean;
  cancel: boolean;
  west: boolean;
  north: boolean;
  lb: boolean;
  rb: boolean;
  create: boolean;
  menu: boolean;
  guide: boolean;
  l3: boolean;
  r3: boolean;
  touchpad: boolean | null;
  mute: boolean | null;
  lx: number;
  ly: number;
  rx: number;
  ry: number;
  lt: number;
  rt: number;
}

/** transfer.rs */
export type Page = Record<string, string>;

/** gamepass.rs */
export interface PassGame {
  id: string;
  package: string;
  title: string;
  cover: string | null;
  hero: string | null;
  description: string | null;
  genres: string[];
  developer: string | null;
  year: number | null;
  pegi: string | null;
  local_coop: boolean;
  size: number;
  plans: string[];
  is_new: boolean;
  is_leaving: boolean;
  since: string | null;
  until: string | null;
}

/** settings.rs */
export interface PersistedState {
  global_profile: GlobalTvProfile;
  language: string;
  page: Page;
  game_overrides: Record<string, GameTvOverride>;
  game_launch: Record<string, GameLaunch>;
  local_last_played: Record<string, number>;
  manual_games: ManualGameEntry[];
  hidden_game_ids: string[];
  favorite_game_ids: string[];
  watched_folders: string[];
  custom_titles: Record<string, string>;
  media_app_urls: Record<string, string>;
  media_sites: MediaSite[];
  retro_account: RetroAccount;
  xbox_account: XboxAccount;
  epic_account: EpicAccount;
  ea_account: EaAccount;
  igdb: IgdbAccount;
  collections: Collection[];
  layout: Layout;
  players: Player[];
  active_player: string;
  game_meta: Record<string, Record<string, GameMeta>>;
  emulation: EmulationSettings;
  emulation_found: Found;
  confirmed_tv_settings: string[];
}

/** stores/manual.rs */
export interface PickedGameFile {
  path: string;
  suggested_title: string;
  suggested_arguments: string | null;
  suggested_working_dir: string | null;
}

/** commands/transfer.rs */
export interface PickedSettings {
  exported_at: number;
  has_keys: boolean;
  programs: Brought[];
}

/** play.rs */
export interface PlayTime {
  sessions: Session[];
  shops: Record<string, StoreTimes>;
  names?: Record<string, string>;
  playnite: Session[];
}

/** settings.rs */
export interface Player {
  id: string;
  name: string;
  color: string;
  avatar: string | null;
  theme: string | null;
  look: Look | null;
  favorite_game_ids: string[];
  collections: Collection[];
  layout: Layout;
  code: Code;
}

/** spotify.rs */
export interface Playlist {
  uri: string;
  name: string;
  owner: string;
  image: string | null;
  tracks: number;
}

/** pointer.rs */
export interface PointerEventPayload {
  active: boolean;
  profile: string;
}

/** power_timer.rs */
export interface PowerTimer {
  action: string;
  until: string;
  seconds_left: number | null;
}

/** deal_prices.rs */
export interface Prices {
  list: StorePrice[];
  silent: string[];
}

/** pro.rs */
export interface ProStatus {
  active: boolean;
  edition: string | null;
  key_hint: string | null;
  issued: string | null;
}

/** achievements.rs */
export interface RecentUnlock extends Achievement {
  game_key: string;
  game_title: string;
}

/** settings.rs */
export interface RetroAccount {
  user: string;
  api_key: string;
}

/** play.rs */
export interface Session {
  game_id: string;
  title: string;
  start: number;
  seconds: number;
  player?: string;
}

/** play.rs */
export interface SessionEndedEvent {
  game_id: string;
  title: string;
  start_unix: number;
  seconds: number;
}

/** covers.rs */
export interface SgdbArtworkChoice {
  url: string;
  thumb: string;
  width: number;
  height: number;
}

/** covers.rs */
export interface SgdbChoicesPayload {
  grids: SgdbArtworkChoice[];
  heroes: SgdbArtworkChoice[];
  logos: SgdbArtworkChoice[];
  squares: SgdbArtworkChoice[];
  current_poster: string | null;
  current_hero: string | null;
  current_logo: string | null;
  current_square: string | null;
}

/** themes.rs */
export interface ShopTheme {
  id: string;
  names: Record<string, string>;
  bg: string;
  surface: string;
  accent: string;
  sounds: string;
  shape: string;
  outline: string;
  frame: string;
  backdrop: string;
  wallpaper: string;
  home: string;
  pro: boolean;
}

/** sign_in.rs */
export interface SignIn {
  automatic: boolean;
  wrong_account: string | null;
  hello_only: boolean;
  at_once: boolean;
  queued: boolean;
  asks_on_waking: boolean | null;
}

/** mixer.rs */
export type SoundKind = 'game' | 'music' | 'voice' | 'system' | 'app';

/** commands/sound.rs */
export interface SoundMixer {
  sessions: AppSound[];
  outputs: SoundOutput[];
}

/** mixer.rs */
export interface SoundOutput {
  id: string;
  name: string;
  current: boolean;
}

/** commands/music.rs */
export interface SpotifyAccount extends Account {
  redirect_uri: string;
}

/** sign_in.rs */
export type Step = 'options' | 'accounts';

/** storage.rs */
export interface StorageOverview {
  total_games_bytes: number;
  drives: DriveSummary[];
  games: GameStorageItem[];
}

/** deal_prices.rs */
export interface StorePrice {
  id: string;
  store: string;
  price: number;
  full_price: number;
  off: number;
  discreet: boolean;
  until: number | null;
}

/** stores.rs */
export interface StoreSummary {
  id: string;
  name: string;
  count: number;
}

/** playtime_sources.rs */
export type StoreTimes = Record<string, number>;

/** settings.rs */
export interface StreamProfile {
  target_display: string;
  target_display_name: string | null;
  resolution: string;
  refresh_hz: number;
  hdr_mode: string;
  audio_device_id: string;
  turn_off_desk_screens: boolean;
  exclude_from_desktop: boolean;
}

/** commands/tv.rs */
export interface SunshineCommands {
  exe_path: string;
  do_command: string;
  undo_command: string;
}

/** handheld.rs */
export interface SystemBattery {
  present: boolean;
  percent: number;
  charging: boolean;
  plugged_in: boolean;
  power_saver: boolean;
  remaining_minutes: number | null;
}

/** overlay.rs */
export interface TranslatedText {
  title: string;
  body: string | null;
  vars: Record<string, string>;
}

/** lib.rs */
export interface TvBusyEvent {
  busy: boolean;
  message: string;
}

/** tv_check.rs */
export interface TvCheckEvent {
  seconds: number;
}

/** lib.rs */
export interface TvErrorEvent {
  message: string;
}

/** switcher.rs */
export interface TvModeStatus {
  tv_mode_active: boolean;
  stream_mode_active: boolean;
  pending_crash_recovery: boolean;
  active_game_title: string | null;
  last_actions: string[];
}

/** updates.rs */
export type UpdateState = 'queued' | 'downloading' | 'paused' | 'installing' | 'available';

/** app_keyboard.rs */
export interface View {
  lang: string;
  button_style: string;
  brand: string;
}

/** volume.rs */
export interface VolumeState {
  percent: number;
  muted: boolean;
}

/** power_timer.rs */
export interface Warning {
  title: string;
  body: string;
}

/** stores/manual.rs */
export interface WatchedCandidates {
  count: number;
  candidates: FolderCandidate[];
  truncated: boolean;
}

/** settings.rs */
export interface XboxAccount {
  api_key: string;
}

/** Commandes du moteur : ce qu'elles demandent et ce qu'elles répondent */
export interface Commands {
  achievements_overview: { args: { online: boolean }; result: Overview };
  activate_stream_mode: { args: undefined; result: TvModeStatus };
  activate_tv_mode: { args: undefined; result: TvModeStatus };
  active_session_info: { args: undefined; result: ActiveSessionInfo | null };
  add_manual_game: { args: { input: WithDefaults<ManualGameInput, 'arguments' | 'working_dir' | 'cover_path' | 'install_dir'> }; result: LibrarySettingsUpdate };
  add_manual_games_batch: { args: { inputs: ManualGameInput[] }; result: LibrarySettingsUpdate };
  add_watched_folder: { args: { folder: string }; result: PersistedState };
  admin_access: { args: { gameId: string }; result: AdminAccess };
  app_keyboard_input: { args: { input: Partial<Input> }; result: null };
  app_keyboard_ready: { args: undefined; result: View | null };
  app_update_status: { args: undefined; result: AppUpdateStatus };
  apply_sgdb_artwork: { args: { gameId: string; kind: string; url: string }; result: CoverReadyEvent };
  bluetooth_connect: { args: { address: string; kind?: string | null }; result: string };
  bluetooth_disconnect: { args: { address: string }; result: string };
  bluetooth_list: { args: undefined; result: BluetoothSnapshot };
  bluetooth_pair: { args: { address: string }; result: string };
  bluetooth_remove: { args: { address: string }; result: string };
  bluetooth_scan: { args: undefined; result: BluetoothSnapshot };
  bring_wallpaper: { args: { name: string }; result: null };
  cancel_power_timer: { args: undefined; result: null };
  change_volume: { args: { delta: number }; result: VolumeState };
  check_app_update: { args: undefined; result: AppUpdateStatus };
  clear_game_program: { args: { gameId: string; after: boolean }; result: GameLaunchInfo };
  clip_delete: { args: { id: string }; result: null };
  clip_reveal: { args: { id: string }; result: null };
  clip_save: { args: undefined; result: Clip };
  clip_screenshot: { args: undefined; result: Clip };
  clip_trim: { args: { id: string; startMs: number; endMs: number }; result: Clip };
  clips_choose_folder: { args: undefined; result: ClipsPlace | null };
  clips_default_folder: { args: undefined; result: ClipsPlace };
  clips_list: { args: undefined; result: Clip[] };
  clips_place: { args: undefined; result: ClipsPlace };
  clips_status: { args: undefined; result: ClipStatus };
  close_game: { args: { force: boolean; title?: string | null }; result: boolean };
  deal_logos: { args: { gameId: string }; result: string[] };
  deal_prices: { args: { gameId: string }; result: Prices };
  deals: { args: undefined; result: Deals };
  discord_set_screen: { args: { screen: string }; result: null };
  dismiss_desktop_overlay: { args: undefined; result: boolean };
  drive_space: { args: undefined; result: DriveSpace[] };
  durations_known: { args: undefined; result: Record<string, GameDuration> };
  ea_sign_in: { args: undefined; result: EaAccount | null };
  ea_sign_out: { args: undefined; result: null };
  emulation_search: { args: undefined; result: LibrarySettingsUpdate };
  export_settings: { args: { page: Page; password: string; day: string }; result: boolean };
  forget_moments: { args: undefined; result: null };
  forget_player_code: { args: undefined; result: PersistedState };
  free_games: { args: undefined; result: FreeGame[] };
  game_achievements: { args: { key: string }; result: Achievement[] };
  game_disk_size: { args: { gameId: string }; result: number };
  game_duration: { args: { gameId: string; title: string }; result: GameDuration };
  game_launch: { args: { gameId: string }; result: GameLaunchInfo };
  game_media: { args: { gameId: string }; result: GameMedia };
  game_moments: { args: undefined; result: Moment[] };
  game_pass_games: { args: undefined; result: PassGame[] };
  game_pass_plan: { args: undefined; result: string | null };
  game_screen_rate: { args: undefined; result: number | null };
  game_theme_audio: { args: { gameId: string }; result: string | null };
  game_trailer: { args: { gameId: string }; result: string | null };
  game_updates: { args: undefined; result: GameUpdate[] };
  get_bootstrap_state: { args: undefined; result: BootstrapPayload };
  get_brightness: { args: undefined; result: BrightnessState };
  get_volume: { args: undefined; result: VolumeState };
  gfn_games: { args: { owned: GfnOwned[] }; result: GfnMatch[] };
  gfn_installed: { args: undefined; result: boolean };
  hide_to_tray: { args: undefined; result: null };
  import_game_meta: { args: { meta: Record<string, Record<string, GameMeta>> }; result: null };
  import_settings: { args: { password: string; page: Page; programs: boolean }; result: Page };
  install_app_update: { args: undefined; result: null };
  install_owned_game: { args: { gameId: string; withPad: boolean }; result: null };
  installed_launchers: { args: undefined; result: string[] };
  keep_tv_settings: { args: undefined; result: null };
  launch_gfn_game: { args: { gameId: string; closeRunning: boolean }; result: null };
  launch_installed_game: { args: { gameId: string; targetMode?: string | null; closeRunning?: boolean | null }; result: LibraryPayload };
  launch_luna_game: { args: { gameId: string; closeRunning: boolean }; result: null };
  launch_media_app: { args: { appId: string }; result: string };
  launch_xcloud_game: { args: { gameId: string; closeRunning: boolean }; result: null };
  leave_launch: { args: undefined; result: null };
  list_sgdb_artworks: { args: { gameId: string }; result: SgdbChoicesPayload };
  log_frontend_error: { args: { message: string }; result: null };
  look_for_games: { args: undefined; result: LibraryPayload };
  luna_games: { args: undefined; result: LunaGame[] };
  media_apps_list: { args: undefined; result: MediaAppItem[] };
  music_control: { args: { action: string }; result: MusicState };
  music_lyrics: { args: { title: string; artist: string; album: string; durationMs: number }; result: LyricsResult };
  music_open: { args: { appId: string; withPad: boolean }; result: MusicState };
  music_state: { args: undefined; result: MusicState };
  music_volume: { args: { delta: number }; result: MusicState };
  open_bluetooth_settings: { args: undefined; result: null };
  open_deal_page: { args: { gameId: string; withPad: boolean }; result: null };
  open_download_page: { args: { program: string }; result: null };
  open_free_game_page: { args: { gameId: string; withPad: boolean }; result: null };
  open_game_folder: { args: { installDir: string }; result: null };
  open_game_pass_page: { args: { productId: string; withPad: boolean }; result: string };
  open_howlongtobeat: { args: { gameId: string; title: string }; result: null };
  open_launcher: { args: { store: string }; result: null };
  open_logs: { args: undefined; result: null };
  open_media_apps: { args: undefined; result: string[] };
  open_own_launcher: { args: { gameId: string }; result: null };
  open_pcgamingwiki: { args: { title: string }; result: null };
  open_player: { args: { id: string; code: string }; result: CodeAnswer };
  open_report_page: { args: undefined; result: null };
  open_sign_in: { args: { step: Step }; result: null };
  open_steamgriddb_page: { args: { withPad: boolean }; result: null };
  open_store_downloads: { args: { store: string }; result: null };
  over_game_state: { args: { shown: boolean }; result: null };
  overlay_ready: { args: undefined; result: OverlayNotification[] };
  owned_games: { args: undefined; result: OwnedGame[] };
  pad_battery: { args: undefined; result: PadBattery | null };
  pad_conflicts: { args: undefined; result: PadConflict[] };
  pad_dualsense_lightbar: { args: { r: number; g: number; b: number; lowBattery?: boolean | null; playerSlot?: number | null; muteLed?: number | null }; result: null };
  pad_haptic: { args: { kind: string }; result: null };
  pad_levels: { args: undefined; result: PadLevel[] };
  pad_test: { args: { on: boolean; gesture?: boolean | null }; result: null };
  pad_turn_off: { args: undefined; result: number };
  paste_steamgriddb_key: { args: undefined; result: PersistedState };
  pc_has_slept: { args: undefined; result: boolean };
  pick_cover_image: { args: undefined; result: string | null };
  pick_emulator: { args: undefined; result: FoundEmulator | null };
  pick_game_file: { args: undefined; result: PickedGameFile | null };
  pick_game_program: { args: { gameId: string; after: boolean }; result: GameLaunchInfo | null };
  pick_game_theme_audio: { args: { gameId: string }; result: string | null };
  pick_local_artwork: { args: { gameId: string; kind: string }; result: CoverReadyEvent | null };
  pick_picture: { args: undefined; result: ArrayBuffer };
  pick_settings_file: { args: undefined; result: PickedSettings | null };
  pick_watched_folder: { args: undefined; result: string | null };
  play_time: { args: undefined; result: PlayTime };
  power_action: { args: { action: string }; result: null };
  power_timer: { args: undefined; result: PowerTimer | null };
  pro_activate: { args: { key: string }; result: ProStatus };
  pro_deactivate: { args: undefined; result: null };
  pro_status: { args: undefined; result: ProStatus };
  problem_report: { args: undefined; result: string };
  quit_vesper: { args: undefined; result: null };
  refresh_hardware: { args: undefined; result: HardwareSnapshot };
  refresh_theme_catalog: { args: undefined; result: ShopTheme[] };
  remove_manual_game: { args: { id: string }; result: LibrarySettingsUpdate };
  remove_media_site: { args: { id: string }; result: MediaAppItem[] };
  remove_player: { args: { id: string }; result: PersistedState };
  remove_watched_folder: { args: { folder: string }; result: PersistedState };
  rescan_library: { args: undefined; result: BootstrapPayload };
  reset_game_artwork: { args: { gameId: string }; result: null };
  restore_desktop_now: { args: undefined; result: TvModeStatus };
  resumable_game: { args: undefined; result: string | null };
  resume_game: { args: undefined; result: null };
  save_avatar_picture: { args: { picture: Partial<Drawn> }; result: string };
  save_banner_picture: { args: { picture: Partial<Drawn> }; result: string };
  save_collections: { args: { collections: Collection[] }; result: Collection[] };
  save_emulation: { args: { settings: Partial<EmulationSettings> }; result: LibrarySettingsUpdate };
  save_epic_account: { args: { accountId?: string | null }; result: EpicAccount };
  save_game_meta: { args: { playerId: string; gameId: string; meta: Partial<GameMeta> }; result: null };
  save_game_tv_override: { args: { gameId: string; overrideCfg: WithDefaults<GameTvOverride, 'resolution' | 'refresh_hz' | 'hdr_mode' | 'audio_device_id' | 'vrr_fullscreen_hint'> }; result: PersistedState };
  save_global_profile: { args: { profile: WithDefaults<GlobalTvProfile, 'target_display_name' | 'custom_playnite_path' | 'steamgriddb_api_key' | 'setup_completed' | 'desktop_only' | 'handheld_mode' | 'tour_completed' | 'guide_wake_enabled' | 'guide_hold_switcher' | 'tv_on_pad' | 'quiet_windows' | 'global_hotkeys_enabled' | 'start_with_windows' | 'start_in_foreground' | 'start_on_tv' | 'desktop_launch_mode' | 'menu_sounds' | 'menu_vibrations' | 'dualsense_effects' | 'overlay_notifications' | 'message_scale' | 'tv_margin' | 'moments_enabled' | 'show_game_pass' | 'show_xcloud' | 'show_luna' | 'show_gfn' | 'show_free_games' | 'show_deals' | 'clips_enabled' | 'clips_seconds' | 'clips_height' | 'clips_folder' | 'clips_old_folders' | 'idle_sleep' | 'clip_pad' | 'screenshot_pad' | 'clip_keys' | 'screenshot_keys' | 'clip_share_button' | 'stream_profile' | 'discord_rpc_enabled' | 'discord_in_menus' | 'music_app' | 'show_whats_new' | 'last_seen_version' | 'profile_version'> }; result: PersistedState };
  save_igdb_account: { args: { clientId: string; clientSecret: string }; result: IgdbAccount };
  save_layout: { args: { layout: Partial<Layout> }; result: null };
  save_media_app_url: { args: { appId: string; url: string }; result: MediaAppItem[] };
  save_media_site: { args: { site: Partial<MediaSite>; picture?: Drawn | null }; result: MediaAppItem[] };
  save_page: { args: { page: Page }; result: null };
  save_player: { args: { player: Partial<Player> }; result: PersistedState };
  save_retro_account: { args: { user: string; apiKey: string }; result: RetroAccount };
  save_steamgriddb_key: { args: { apiKey: string }; result: PersistedState };
  save_wallpaper_picture: { args: { picture: Partial<Drawn> }; result: string };
  save_xbox_account: { args: { apiKey: string }; result: XboxAccount };
  save_year_review_png: { args: { year: number; dataUrl: string }; result: string };
  scan_watched_folder: { args: { folder: string }; result: FolderScanResult };
  scanned_library: { args: undefined; result: LibraryPayload };
  set_admin_access: { args: { gameId: string; allowed: boolean }; result: AdminAccess };
  set_app_locale: { args: { locale: string }; result: null };
  set_asks_on_waking: { args: { enabled: boolean }; result: null };
  set_brightness: { args: { percent: number }; result: BrightnessState };
  set_game_arguments: { args: { gameId: string; arguments: string }; result: GameLaunchInfo };
  set_game_favorite: { args: { gameId: string; favorite: boolean }; result: PersistedState };
  set_game_hidden: { args: { gameId: string; hidden: boolean }; result: LibrarySettingsUpdate };
  set_game_title: { args: { gameId: string; title: string }; result: LibrarySettingsUpdate };
  set_opens_at_once: { args: { enabled: boolean }; result: null };
  set_player_code: { args: { id: string; current: string; code: string }; result: CodeAnswer };
  set_pointer: { args: { on: boolean }; result: boolean };
  set_power_timer: { args: { action: string; until: string; minutes?: number | null; warning: Warning }; result: null };
  show_launcher: { args: undefined; result: boolean };
  sign_in_state: { args: undefined; result: SignIn };
  sound_app_mute: { args: { id: string }; result: AppSound };
  sound_app_volume: { args: { id: string; delta: number }; result: AppSound };
  sound_mixer: { args: undefined; result: SoundMixer };
  sound_select_output: { args: { id: string }; result: SoundOutput };
  spotify_account: { args: undefined; result: SpotifyAccount };
  spotify_cancel: { args: undefined; result: null };
  spotify_connect: { args: undefined; result: SpotifyAccount };
  spotify_disconnect: { args: undefined; result: SpotifyAccount };
  spotify_play: { args: { uri: string }; result: MusicState };
  spotify_playlists: { args: undefined; result: Playlist[] };
  spotify_set_client_id: { args: { id: string }; result: SpotifyAccount };
  start_idle_sleep: { args: undefined; result: boolean };
  storage_overview: { args: undefined; result: StorageOverview };
  stream_sunshine_commands: { args: undefined; result: SunshineCommands };
  switch_player: { args: { id: string }; result: PersistedState };
  system_battery: { args: undefined; result: SystemBattery };
  take_missing_covers: { args: undefined; result: string[] };
  test_overlay_notification: { args: undefined; result: null };
  theme_catalog: { args: undefined; result: ShopTheme[] };
  toggle_mute: { args: undefined; result: VolumeState };
  unhide_all_games: { args: undefined; result: LibrarySettingsUpdate };
  uninstall_game: { args: { gameId: string }; result: Opened };
  until_uncovered: { args: undefined; result: null };
  update_manual_game: { args: { id: string; input: WithDefaults<ManualGameInput, 'arguments' | 'working_dir' | 'cover_path' | 'install_dir'> }; result: LibrarySettingsUpdate };
  want_square_covers: { args: { on: boolean }; result: null };
  xcloud_games: { args: undefined; result: PassGame[] };
}

/** Événements envoyés par le moteur */
export interface BackendEvents {
  'vesper://achievement': null;
  'vesper://app-keyboard': Message;
  'vesper://app-update': AppUpdateStatus;
  'vesper://clip': { Ok?: Clip; Err?: string };
  'vesper://clips-enabled': null;
  'vesper://cover-ready': CoverReadyEvent;
  'vesper://desktop-overlay-dismissed': null;
  'vesper://guide-over-game': GuideEvent;
  'vesper://hotkeys': HotkeysEvent;
  'vesper://launch': LaunchEvent;
  'vesper://moment': Moment;
  'vesper://notify': OverlayNotification;
  'vesper://notify-close': string;
  'vesper://over-game': boolean;
  'vesper://overlay-notify': OverlayNotification;
  'vesper://pad': PadEventPayload;
  'vesper://pad-state': PadState;
  'vesper://pc-woke': null;
  'vesper://played': null;
  'vesper://pointer': PointerEventPayload;
  'vesper://power-timer': PowerTimer | null;
  'vesper://session-ended': SessionEndedEvent;
  'vesper://shortcut-tried': string;
  'vesper://tv-audio': LateSwitch;
  'vesper://tv-busy': TvBusyEvent;
  'vesper://tv-check': TvCheckEvent;
  'vesper://tv-error': TvErrorEvent;
  'vesper://tv-state': TvModeStatus;
  'vesper://updates': GameUpdate[];
  'vesper://watched-candidates': WatchedCandidates;
}
