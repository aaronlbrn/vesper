/* Types de l'interface. Ceux du moteur sont dans backend-types.ts, écrit à partir du code Rust */
import type { YearReview } from './year.js';
import type {
  Achievement, AppUpdateStatus, AudioOutputInfo, BluetoothDeviceItem, BrightnessState, Clip, ClipsPlace, ClipStatus,
  Code, GuideEvent, Collection, DisplayInfo, DriveSpace, EmulationSettings, EmulationSystem, EaAccount, EpicAccount, Found, FolderScanResult, GameDetails,
  GameDuration, GameMeta, GameProgress, GameTvOverride, GameUpdate, GlobalTvProfile, IgdbAccount, LaunchTarget, Layout,
  GfnMatch, Deal, FreeGame, Look, LunaGame, LyricsResult, ManualGameEntry, MediaAppItem, MusicState, OwnedGame, Overview, PadBattery, PadConflict, GameLaunchInfo, PadLevel, PassGame, PlayTime,
  Playlist, ProStatus, RetroAccount, SgdbChoicesPayload, ShopTheme, SignIn, SoundMixer, SpotifyAccount, StoreSummary, SystemBattery, TvModeStatus,
  StorePrice, VolumeState, WatchedCandidates, XboxAccount, ActiveSessionInfo
} from './backend-types.js';

/* Manette */

export type PadBrand = 'xbox' | 'playstation' | 'nintendo' | (string & {});
export type ButtonStyle = string;
export type Direction = 'left' | 'right' | 'up' | 'down';
/** Bouton et ce qu'il fait, dans la barre du bas */
export type PadHint = string[];

export interface KeyLabels {
  enter: string;
  escape: string;
  del: string;
  arrows: string;
  pgup: string;
  pgdn: string;
}

export interface KeyboardRecent {
  label: string;
  clear: string;
  items: string[];
  onClear(): void;
}

export interface KeyboardOptions {
  value?: string | null;
  maxLength?: number | string | null;
  secret?: boolean;
  address?: boolean;
  search?: boolean;
  recent?: KeyboardRecent | null;
  onKey?: ((key: KeyboardKey) => void) | null;
  onInput?: ((value: string, cursor: number) => void) | null;
  onCursor?: ((cursor: number) => void) | null;
  onConfirm?: ((value: string) => void) | null;
  onClose?: (() => void) | null;
}

/** Une touche envoyée tout de suite : un caractère, ou une touche */
export type KeyboardKey = { text: string } | { key: string };

export interface SoundHow {
  pan?: number;
  pitch?: number;
  always?: boolean;
  volume?: number; // à la place du volume choisi
}

/* Jeux */

/** Un jeu à l'écran : installé, à installer (`copies`) ou dans le catalogue du Game Pass (`pass`) */
export interface Game {
  id: string;
  store_id: string;
  store_name: string;
  title: string;
  install_dir?: string;
  launch_target?: LaunchTarget;
  cover_data_url?: string | null;
  /** Aucune jaquette n'existe : `cover_data_url` est l'icône du jeu, s'il en a une */
  cover_missing?: boolean;
  hero_data_url?: string | null;
  logo_data_url?: string | null;
  square_data_url?: string | null;
  details?: Partial<GameDetails> | null;
  last_played_unix?: number;
  hidden?: boolean;
  /** Versions de Minecraft regroupées sous cette jaquette */
  versions?: Game[];
  copies?: OwnedGame[];
  pass?: PassGame;
}

/** Un jeu possédé, une jaquette pour toutes les boutiques qui l'ont */
export interface MissingGame extends OwnedGame, Pick<Game, 'square_data_url' | 'hero_data_url' | 'logo_data_url' | 'details' | 'versions' | 'pass'> {
  copies: OwnedGame[];
}

export interface PassEntry extends Game {
  details: Partial<GameDetails> & { genres: string[] };
  copies: OwnedGame[];
  pass: PassGame;
}

/** Un jeu d'Amazon Luna, joué sans l'installer */
export interface LunaEntry extends Game {
  luna: LunaGame;
  /** Il l'est aussi sur ce PC */
  installed: boolean;
}

/** Un jeu de Xbox Cloud Gaming ou de GeForce NOW, joué sans l'installer */
export interface CloudEntry extends Game {
  /** Il l'est aussi sur ce PC */
  installed: boolean;
}

interface ShownGame<K extends string, G extends Game> {
  kind: K;
  game: G;
  cover: string | null;
  hero: string | null;
}

/** 'game' : installé ; 'owned' : à installer ; 'pass' : dans le catalogue du Game Pass ; 'luna' : sur Amazon Luna ;
    'xcloud' : sur Xbox Cloud Gaming ; 'gfn' : sur GeForce NOW */
export type GameItem = ShownGame<'game', Game> | ShownGame<'owned', MissingGame> | ShownGame<'pass', PassEntry> | ShownGame<'luna', LunaEntry> | ShownGame<'xcloud', CloudEntry> | ShownGame<'gfn', CloudEntry>;

export interface SeeAllItem {
  kind: 'see-all';
  rowId: string;
  count: number;
  more: number;
  game?: undefined;
  cover?: undefined;
  hero?: undefined;
}

export type VisibleItem = GameItem | SeeAllItem;

/** Une rangée de l'accueil */
export interface HomeRow {
  id: string;
  kind?: GameItem['kind'];
  label?: string;
  games: Game[];
  totalCount: number;
}

/* Réglages */

/** Le type exact d'une valeur est celui de sa ligne : la liste mélange textes, nombres et oui/non */
// eslint-disable-next-line @typescript-eslint/no-explicit-any
export type SettingValue = any;

export interface ThemeSpec {
  id: string;
  readonly name: string;
  bg: string;
  surface: string;
  accent: string;
  sounds: string;
}

export interface ThemeScene {
  theme?: ThemeSpec;
  image?: string | null | false;
  backdrop?: string;
  frame?: string;
  shape?: string;
  look?: string;
  /** Sinon ceux du joueur */
  accent?: string;
  outline?: string;
  /** De vraies jaquettes à la place des carrés gris */
  covers?: string[];
  info?: string;
}

export interface SettingsOption {
  value: SettingValue;
  label: string;
  sub?: string | null;
  color?: string;
  wheel?: boolean;
  scene?: ThemeScene;
  level?: SettingsLevel;
  /** Demande Vesper Pro : il se regarde, mais ne se garde pas */
  locked?: boolean;
}

export interface SettingsInput {
  current?: string;
  maxLength?: number;
  note?: string;
  secret?: boolean;
  hasSaved?: boolean;
  address?: boolean;
  action?: string;
  save(value: string): unknown;
}

export interface SettingsLevel {
  html(): string;
  nudge(action: string): unknown;
  drag?: ((event: PointerEvent) => void) | null;
  save?: boolean;
}

export interface PickerImage {
  value?: string | null;
  url?: string;
  thumb?: string | null;
  label?: string;
}

export interface ProgressLike {
  unlocked: number;
  total: number;
  percent?: number | null;
  text?: string;
}

export interface SettingsRow {
  id?: string;
  label: string;
  hint?: string | null;
  text?: string | null;
  note?: string | null;
  group?: string;
  grid?: number;
  live?: boolean | 'left' | 'right';
  value?: SettingValue;
  options?: SettingsOption[];
  toggle?: boolean;
  /** Ouvre une autre page : un « › » le dit */
  page?: boolean;
  danger?: boolean;
  artwork?: ArtworkKind;
  images?: () => PickerImage[];
  input?: SettingsInput;
  level?: SettingsLevel;
  progress?: ProgressLike;
  share?: number | null;
  wide?: string | null;
  poster?: string | null;
  cover?: string | null;
  icon?: string | null;
  badge?: string;
  chosen?: boolean;
  game?: Game | null;
  run?(): unknown;
  set?(value: SettingValue): void;
  choose?(value: SettingValue): unknown;
  preview?(value: SettingValue): void;
  cancelPreview?(): void;
}

export interface SettingsCategory {
  id?: string;
  icon?: string;
  label: string;
  note?: string;
  rows: SettingsRow[];
  html?: string;
  next?: (index: number, action: string) => number | null;
  onFocus?: (row: number) => void;
  example?: boolean;
  player?: boolean;
  storage?: boolean;
}

export type ArtworkKind = 'poster' | 'hero' | 'logo' | 'square' | 'avatar';

export interface SettingsPicker {
  kind: 'list' | 'artwork' | 'input' | 'level';
  asked: SettingsRow | null;
  artwork?: ArtworkKind;
  index: number;
  cols: number;
  images: PickerImage[] | null;
  currentUrl?: string | null;
  value?: SettingValue;
  level?: SettingsLevel;
  live?: boolean | 'left' | 'right';
  preview: ((value: SettingValue) => void) | null | undefined;
  cancelPreview: (() => void) | null | undefined;
  previewed: boolean;
}

export interface SettingsPickState {
  kind: 'finished' | 'banner' | 'showcase';
  ids: string[];
}

/** Écran des réglages, ou un de ceux qui ont la même forme (profil, musique, succès, clips…) */
export interface SettingsView {
  mode: string | null;
  page?: string | null;
  gameId?: string | null;
  pick?: SettingsPickState | null;
  category: number;
  row: number;
  zone: string;
  /** Page « search » : la phrase tapée, et les réglages trouvés (settings-search.ts) */
  query?: string;
  found?: string[];
  playerFocus?: string;
  picker: SettingsPicker | null;
  /** L'écran d'où l'on vient */
  back?: SettingsView | null;
  artworks?: Partial<SgdbChoicesPayload>;
  progress?: GameProgress;
  list?: Achievement[] | null;
  error?: string;
}

/* Centre de contrôle */

export interface QuickItem {
  label: string;
  id?: string;
  pageId?: string;
  sub?: string | null;
  note?: string | null;
  icon?: string;
  iconClass?: string;
  cover?: string | null;
  initial?: string;
  section?: string | null;
  level?: number;
  danger?: boolean;
  apart?: boolean;
  inert?: boolean;
  transport?: boolean;
  primary?: boolean;
  keepOpen?: boolean;
  toGame?: boolean;
  activeDot?: boolean;
  hasNews?: boolean;
  useful?: boolean;
  avatar?: boolean;
  badge?: string;
  battery?: PadBattery | null;
  confirmLabel?: string | null;
  run?(): unknown;
  held?(): unknown;
  adjust?(delta: number): unknown;
  setPercent?(percent: number): unknown;
}

export interface DockItem extends QuickItem {
  id: string;
  run(): unknown;
}

export interface QuickCard {
  id: string;
  eyebrow: string;
  title: string;
  sub?: string | null;
  tone?: string;
  art?: string | null;
  progress?: number | null;
  musicProgress?: number | null;
  confirmLabel?: string;
  keepOpen?: boolean;
  toGame?: boolean;
  label?: undefined;
  run(): unknown;
}

export interface QuickMenuState {
  open: boolean;
  page: string;
  zone: string;
  index: number;
  dockIndex: number;
  cardIndex: number;
  dockIds?: string[];
  pressedShort?: boolean;
  resumeTitle: string | null;
  /** Applications du Multimédia encore ouvertes, la dernière en premier */
  openMedia?: string[];
  fromGame: boolean;
  fromDesktopOverlay?: boolean;
  volume: VolumeState | null;
  session: ActiveSessionInfo | null;
  nextAchievements: { gameKey: string; list: Achievement[] } | null;
  drives?: DriveSpace[] | null;
  sound?: SoundMixer | null;
  /** On range la barre : l'icône tenue, et ce qu'il faut remettre si on annule */
  edit: { id: string; layout: Layout } | null;
}

/* Messages et fenêtres */

export interface NotificationLike {
  kind?: string;
  title?: string;
  body?: string | null;
  thumb?: string | null;
  duration_ms?: number | null;
  until_closed?: string | null;
  text?: { title: string; body?: string | null; vars?: Record<string, string> } | null;
  sound?: string | null;
  actionLabel?: string;
  actionGlyph?: string | null;
  onAction?: () => unknown;
}

export interface ToastExtra {
  kind?: string;
  title?: string;
  body?: string;
  thumb?: string | null;
  actionLabel?: string;
  onAction?: () => unknown;
}

export interface ConfirmOptions {
  title: string;
  message?: string;
  items?: string[] | null;
  confirmLabel?: string;
  cancelLabel?: string;
  /** Rien ne sera perdu : le bouton n'est pas rouge */
  isSafe?: boolean;
  onConfirm?: (() => unknown) | null;
  onCancel?: (() => unknown) | null;
}

/* Assistant du premier démarrage */

/** « Comment allez-vous jouer ? » */
export type UsageMode = 'desktop' | 'handheld' | 'tv';

export interface SetupChoice {
  title: string;
  sub?: string;
  badge?: string;
  badgeOk?: boolean;
  apply(): unknown;
}

export interface SetupQuestion {
  icon: string;
  look?: string;
  name?: string | null;
  heading: string;
  ways?: [who: string, how: string][];
  control?: string;
  sub: string;
  vars?: TextVars;
  busy?: boolean;
}

/* Textes */

export type TextVars = Record<string, unknown>;

/* Matériel */

/** Une télé réglée puis débranchée n'a plus que son nom */
export type KnownDisplay = Partial<DisplayInfo> & Pick<DisplayInfo, 'id' | 'label' | 'resolutions' | 'refresh_rates'> & { is_missing?: boolean };

/* Joueurs */

export interface PlayerLooks {
  id: string;
  name: string;
  color: string;
  avatar: string | null;
  theme: string | null;
  look: Look | null;
  /** Sans ses chiffres, que le moteur garde */
  code?: Code;
}

/** Le pavé de chiffres. `waitUntil` : après trop d'essais */
export interface CodePad {
  player: string;
  goal: 'open' | 'set' | 'change' | 'remove';
  step: 'open' | 'old' | 'new' | 'again';
  index: number;
  typed: string;
  old: string;
  first: string;
  error: string;
  waitUntil: number;
  busy: boolean;
}

/* Stockage */

export interface StorageGame {
  game_id: string;
  title: string;
  store_id: string;
  store_name: string;
  size_bytes: number;
  drive: string;
  install_dir: string;
  cover_data_url: string;
}

export interface StorageDrive {
  mount: string;
  label: string;
  total_bytes: number;
  free_bytes: number;
  used_bytes: number;
  games_bytes: number;
  game_count: number;
}

export interface StorageData {
  drives: StorageDrive[];
  games: StorageGame[];
  total_games_bytes: number;
}

export interface StorageState {
  loading: boolean;
  loaded: boolean;
  data: StorageData | null;
  drive: string;
  mode: string;
  focusIndex: number;
  focusZone?: string;
  topIndex?: number;
  error?: string | null;
}

/* Accueil */

export interface ArrangeState {
  screen: string;
  layout: Layout;
  homeRowId: string | null;
  index: number;
  moves: number;
}

export interface LibraryFilters {
  status: string;
  collection: string;
  genre: string;
  duration: string;
  controller: string;
  unplayed: boolean;
}

export interface LaunchingState {
  id: string;
  title?: string;
  pending?: boolean;
  failed?: boolean;
  message?: string | null;
  focus: number;
  /** Une application multimédia, et comment la relancer */
  app?: AppToLaunch;
  again?(): unknown;
  targetMode?: string | null;
}

/** Ce que l'écran de lancement montre d'une application */
export interface AppToLaunch extends Partial<Pick<Game, 'logo_data_url' | 'hero_data_url' | 'cover_data_url'>> {
  id: string;
  title: string;
  image: string;
  poster: string;
  /** Le moteur dit quand elle est à l'écran, comme pour un jeu */
  followed?: boolean;
}

export interface GameForm {
  title: string;
  exePath: string;
  arguments: string;
  workingDir: string;
  coverPath: string;
  installDir?: string | null;
}

/** Clip de Vesper, ou une image ou une vidéo venue d'ailleurs (boutique) */
export interface ViewerState {
  id?: string;
  external?: boolean;
  kind?: string;
  src?: string;
  title?: string;
  caption?: string;
  /** Les adresses des images voisines */
  gallery?: string[] | null;
  index?: number;
  /** La partie d'un clip à garder, en secondes */
  trim?: { start: number; end: number; busy?: boolean };
}

export interface PowerTimerState {
  action: string;
  until: string;
  endsAt: number | null;
}

/** Tout ce que l'interface sait et montre, voir state.ts */
export interface AppState {
  games: Game[];
  stores: StoreSummary[];
  playniteInstalled?: boolean;
  playnitePath?: string | null;
  hardware: { displays: DisplayInfo[]; audio_outputs: AudioOutputInfo[]; xinput_controllers: number };
  globalProfile: GlobalProfile;
  hotkeyWarning: string | null;
  setupOpen: boolean;
  setupStep: string;
  setupFocusIndex: number;
  setupTrail: string[];
  setupTv: string | null;
  setupOnTv: boolean;
  setupToast: string | null;
  signIn: Omit<SignIn, 'asks_on_waking'> & Partial<Pick<SignIn, 'asks_on_waking'>>;
  tvStatus: TvModeStatus;
  gameOverrides: Record<string, GameTvOverride>;
  manualGames: ManualGameEntry[];
  hiddenGameIds: string[];
  favoriteGameIds: string[];
  layout: Layout;
  gameLaunch: (GameLaunchInfo & { id: string }) | null;
  adminAccess: { id: string; needed?: boolean; allowed?: boolean; possible?: boolean; mouse_only?: boolean } | null;
  arrange: ArrangeState | null;
  /** Jeux installés et pas encore lancés : la date de leur arrivée, voir arrivals.ts */
  arrivals: Record<string, number>;
  watchedFolders: string[];
  watchedCandidates: WatchedCandidates;
  busyMessage: string | null;
  libraryModal: {
    open: boolean;
    tab: string;
    editingId: string | null;
    focusIndex: number;
    form: GameForm;
    /** « Plus d'options » est déplié */
    moreOpen: boolean;
    scanningFolder: string | null;
    scanResult: (FolderScanResult & { allFolders?: boolean }) | null;
    selectedCandidates: Record<string, boolean>;
  };
  confirmModal: ConfirmOptions & { open: boolean; focusIndex: number };
  launchModeModal: LaunchModal;
  detectedPadBrand: PadBrand | null;
  padBattery: PadBattery | null;
  pads: PadLevel[];
  padConflicts: PadConflict[];
  bluetooth: BluetoothState;
  systemBattery: SystemBattery | null;
  brightness: BrightnessState;
  libraryFilters: LibraryFilters;
  storage: StorageState;
  passFilters: { show: string; genre: string };
  cloudFilters: { show: string };
  lunaFilters: { show: string };
  gfnFilters: { show: string };
  ownedStore: string;
  filterDrawer: { open: boolean; focusIndex: number; picker: { rowId: string; index: number } | null };
  batchMode: boolean;
  batchSelectedIds: Set<string>;
  pendingUndo: { run(): unknown; expires: number; card: HTMLElement | null } | null;
  appUpdate: AppUpdateStatus;
  pro: ProStatus;
  tour: { open: boolean; step: number };
  held: boolean;
  usingPad: boolean;
  tvCheck: { end: number; focus: number } | null;
  nightLight: { startedAt: number; endsAt: number; dimming: boolean } | null;
  goodNight: { run: () => unknown; action: string; note: string; startedAt: number; end: number; asleepAt: number } | null;
  loading: string;
  loadError: string | null;
  emptyFocus: number;
  launching: LaunchingState | null;
  screen: string;
  mediaApps: { index: number; list: MediaAppItem[]; editing: boolean; showHidden: boolean };
  zone: string;
  headerIndex: number;
  homeDock: number;
  overGame: boolean;
  quickMenu: QuickMenuState;
  profile: PlayerLooks;
  passPlan: string | null;
  passGames: PassGame[];
  cloudGames: PassGame[];
  lunaGames: LunaGame[];
  gfnGames: GfnMatch[];
  gfnInstalled: boolean;
  freeGames: FreeGame[];
  /** `indexes` : l'offre choisie dans chaque rayon */
  deals: { currency: string; list: Deal[]; status: '' | 'loading' | 'error'; error: string; shelf: string; indexes: Record<string, number> };
  ownedGames: OwnedGame[];
  achievements: Overview | null;
  retroAccount: RetroAccount;
  xboxAccount: XboxAccount;
  epicAccount: EpicAccount;
  eaAccount: EaAccount;
  igdb: IgdbAccount;
  durations: Record<string, GameDuration>;
  collections: Collection[];
  night: { from: number | null; to: number | null; until?: number } | null;
  players: PlayerLooks[];
  /** `over` : ouvert, verrouillé, par-dessus un jeu ou le Bureau */
  who: { index: number; pad: CodePad | null; power: { index: number; game: string } | null; over: GuideEvent | null } | null;
  /** Le profil attend son code, voir player-lock.ts */
  locked: boolean;
  /** La liste des jeux offerts, ouverte */
  gifts: { index: number; id: string } | null;
  /** `moved` : le joueur a déjà choisi une boutique */
  dealSheet: { offer: Deal; prices: StorePrice[]; silent: string[]; searching: boolean; index: number; moved: boolean } | null;
  year: YearState | null;
  /** `tried` : le thème qu'on essaie sur l'accueil. `wall` : le fond choisi, quand leur rangée est ouverte */
  shop: { index: number; tried: string | null; wall: number | null } | null;
  themes: ShopTheme[];
  galaxy: { index: number } | null;
  padTest: boolean;
  gesture: { kind: 'clip' | 'image'; found: { pad?: string; keys?: string } | null; bad: string; warn: string; focus: number } | null;
  emulation: { settings: EmulationSettings; found: Found; systems: EmulationSystem[]; searching: boolean };
  music: MusicPlayer;
  play: PlayTime;
  clips: Clip[] | null;
  clipStatus: ClipStatus | null;
  clipsPlace: ClipsPlace | null;
  viewer: ViewerState | null;
  pointer: boolean;
  powerTimer: PowerTimerState | null;
  updates: GameUpdate[];
  activeFilter: string;
  searchQuery: string;
  selectedIndex: number;
  bgSlotA: boolean;
  settings: SettingsView;
  gameHub: { open: boolean; gameId: string | null; focusIndex: number; editingNote: boolean; picker: { index: number } | null };
  moments: Record<string, { url: string; at: number }>;
  gameMeta: Record<string, GameMeta>;
  toastTimer: ReturnType<typeof setTimeout> | null;
  homeRowId: string | null;
  rowIndexes: Record<string, number>;
  librarySort: string;
}

/** Les réglages des clips et la version du profil ne viennent que du moteur */
type FromEngine = 'clips_enabled' | 'clips_seconds' | 'clips_height' | 'clips_folder' | 'clips_old_folders' | 'clip_pad' | 'screenshot_pad' | 'clip_keys' | 'screenshot_keys' | 'clip_share_button' | 'profile_version';
export type GlobalProfile = Omit<GlobalTvProfile, FromEngine> & Partial<Pick<GlobalTvProfile, FromEngine>>;

export interface LaunchModal {
  open: boolean;
  kind: string | null;
  game: Game | null;
  outputs: { id: string; name: string }[];
  focusIndex: number;
  always?: boolean;
}

/** Les choix d'illustrations d'un jeu. Sans liste : la photo de profil, qui a les siennes */
export interface ArtworkSpec {
  list?: 'grids' | 'heroes' | 'logos' | 'squares';
  currentKey?: 'current_poster' | 'current_hero' | 'current_logo' | 'current_square';
  cols: number;
  max?: number;
}

export interface BluetoothState {
  loaded: boolean;
  available: boolean;
  loading: boolean;
  scanning: boolean;
  busyAddress: string | null;
  devices: BluetoothDeviceItem[];
  nearby: BluetoothDeviceItem[];
}

export interface MusicPlayer extends MusicState {
  syncedAt: number;
  account: SpotifyAccount | null;
  playlists: Playlist[] | null;
  loading: boolean;
  connecting: boolean;
  showLyrics: boolean;
  lyricsKey: string | null;
  lyricsData: LyricsResult | null;
  lyricsLoading: boolean;
  activeLyricIndex: number;
}

export interface YearPage {
  html: string;
  image?: string | null;
  cover?: string | null;
  isCard?: boolean;
}

export interface YearState {
  index: number;
  pages: YearPage[];
  review: YearReview;
}

