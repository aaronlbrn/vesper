/* État de l’interface et profil local */
import './page-store.js'; // avant la première lecture
import { invokeBackend } from './backend.js';
import { LIBRARY_SORTS, PROFILE_COLORS, PROFILE_KEY } from './constants.js';
import { t } from './i18n.js';
import type { AppState, PlayerLooks } from './types.js';
import type { EmulationSettings } from './backend-types.js';

export const hasTauri = Boolean(window.__TAURI__ && window.__TAURI__.core);

/** Le premier joueur de ce PC */
export const OWNER = 'owner';

export const state: AppState = {
  games: [],
  stores: [],
  hardware: {
    // Vides tant que Windows n'a pas répondu
    displays: [],
    audio_outputs: [],
    xinput_controllers: 0
  },
  globalProfile: {
    button_style: 'auto',
    target_display: 'primary',
    target_display_name: null,
    multi_monitor_mode: 'tv_only',
    resolution: 'native',
    refresh_hz: 0,
    hdr_mode: 'keep',
    dpi_scale: 0,
    audio_device_id: 'tv_auto',
    idle_sleep: false,
    after_game_close: 'vesper_tv',
    custom_playnite_path: null,
    steamgriddb_api_key: null,
    setup_completed: false,
    desktop_only: false,
    handheld_mode: false,
    tour_completed: false,
    guide_wake_enabled: true,
    guide_hold_switcher: true, // garder PS appuyé : le sélecteur de jeux
    tv_on_pad: false, // passer sur la télé quand une manette s'allume
    quiet_windows: false, // ni notifications de Windows ni touches rémanentes en mode Télé
    global_hotkeys_enabled: true,
    start_with_windows: false,
    start_in_foreground: false,
    start_on_tv: false,
    desktop_launch_mode: 'ask',
    moments_enabled: true,
    message_scale: 100,
    tv_margin: 0,
    show_game_pass: true, // le catalogue, pour un abonné
    show_xcloud: true, // Xbox Cloud Gaming, si la formule le permet
    show_luna: false, // rien ne dit qui est abonné : à demander
    show_gfn: false, // GeForce NOW, si son application est sur ce PC : à demander
    show_free_games: true, // les jeux offerts par Epic Games et Steam
    show_deals: false, // l'onglet Boutique : éteint par défaut
    menu_sounds: true,
    menu_vibrations: true,
    dualsense_effects: true,
    overlay_notifications: true,
    discord_rpc_enabled: true,
    discord_in_menus: true,
    music_app: '',
    show_whats_new: true,
    last_seen_version: null, // dernière version dont les nouveautés ont été vues, voir whats-new.ts
    stream_profile: {
      target_display: '',
      target_display_name: null,
      resolution: 'native',
      refresh_hz: 0,
      hdr_mode: 'keep',
      audio_device_id: 'keep',
      turn_off_desk_screens: true,
      exclude_from_desktop: true
    }
  },
  hotkeyWarning: null,
  setupOpen: false,
  setupStep: 'mode', // la première question, puis 'pad' et 'pair' sans manette, 'tv', 'switch', 'sound', 'power' et, si on veut, 'signin' ; « Régler moi-même » : 'display', 'resolution', 'hz', 'hdr', 'audio', 'done'
  setupFocusIndex: 0,
  setupTrail: [], // étapes déjà passées, pour revenir
  setupTv: null, // écran proposé, quand le premier n'était pas le bon
  setupOnTv: false,
  setupToast: null, // à dire une fois l'assistant fini
  signIn: { automatic: false, wrong_account: null, hello_only: false, at_once: false, queued: false }, // ouverture de session, voir power-on.ts
  tvStatus: {
    tv_mode_active: false,
    stream_mode_active: false,
    pending_crash_recovery: false,
    active_game_title: null,
    last_actions: []
  },
  gameOverrides: {},
  manualGames: [],
  hiddenGameIds: [],
  favoriteGameIds: [],
  layout: { rows: [], favorites_sort: '', orders: {}, hidden_media: [], hidden_dock: [], hidden_rows: [], banner: '', banner_picture: '', banner_position: '', showcase: [] }, // rangées et ordres choisis, voir arrange.ts
  gameLaunch: null, // arguments et programmes du dernier jeu regardé, voir game-launch.ts
  adminAccess: null, // { id, needed, allowed, possible, mouse_only } du dernier jeu regardé, voir admin-access.ts
  arrange: null, // en train de ranger : { screen, layout d'avant, homeRowId, index, moves }
  arrivals: {},
  watchedFolders: [],
  watchedCandidates: { count: 0, candidates: [], truncated: false },
  busyMessage: null,
  libraryModal: {
    open: false,
    tab: 'form', // 'form' | 'folders' | 'hidden'
    editingId: null,
    focusIndex: 0,
    moreOpen: false,
    form: {
      title: '',
      exePath: '',
      arguments: '',
      workingDir: '',
      coverPath: ''
    },
    scanningFolder: null,
    scanResult: null,
    selectedCandidates: {}
  },
  confirmModal: {
    open: false,
    title: '',
    message: '',
    confirmLabel: 'Confirmer',
    focusIndex: 0,
    onConfirm: null
  },
  launchModeModal: {
    open: false,
    kind: null, // 'game', 'version', 'store', 'admin' ou 'tv-sound'
    game: null,
    outputs: [],
    focusIndex: 0
  },
  detectedPadBrand: null, // 'xbox' | 'playstation' | 'nintendo' | null
  padBattery: null, // { percent, charging, rough } ; rough : quatre niveaux seulement
  pads: [], // toutes les manettes reliées, chacune avec sa batterie
  padConflicts: [], // [{ id, app_name, detail, advice }] (DS4Windows, Steam Big Picture…)
  bluetooth: { loaded: false, available: true, loading: false, scanning: false, busyAddress: null, devices: [], nearby: [] },
  systemBattery: null, // { present, percent, charging, plugged_in, power_saver, remaining_minutes }
  brightness: { supported: false, percent: 100 },
  libraryFilters: { status: '', collection: '', genre: '', duration: '', controller: '', unplayed: false },
  storage: { loading: false, loaded: false, data: null, drive: 'all', mode: 'games', focusIndex: 0 },
  cloudFilters: { show: '' }, // onglet « Xbox Cloud Gaming » ; show : '' | 'favorites'
  gfnFilters: { show: '' }, // onglet « GeForce NOW », comme Luna
  lunaFilters: { show: '' }, // onglet « Amazon Luna » ; show : '' | 'favorites'
  passFilters: { show: '', genre: '' }, // onglet « Game Pass » ; show : '' | 'new' | 'leaving'
  ownedStore: '', // boutique affichée dans « À installer », '' : toutes
  filterDrawer: { open: false, focusIndex: 0, picker: null }, // picker : { rowId, index }, liste de choix ouverte
  batchMode: false,
  batchSelectedIds: new Set(),
  pendingUndo: null,
  appUpdate: { current_version: '1.4.0', state: 'idle', version: null, notes: null, progress: null, message: null },
  pro: { active: false, edition: null, key_hint: null, issued: null },
  tour: { open: false, step: 0 },
  held: false, // la direction reçue vient d'une touche maintenue
  usingPad: false, // dernière action faite à la manette : les champs ouvrent le clavier à l'écran
  tvCheck: null, // « Garder cette image ? » : { end, focus }, voir tv-check.ts
  nightLight: null, // la Veilleuse, allumée depuis le Centre de contrôle : { startedAt, endsAt, dimming }, voir idle.ts
  goodNight: null, // veille, arrêt ou redémarrage qu'on peut encore annuler, voir good-night.ts
  loading: 'loading', // jeux : 'loading' | 'ready' | 'error'
  loadError: null,
  emptyFocus: 0, // bouton choisi quand il n'y a aucun jeu à afficher
  launching: null, // { id, pending, message, focus } : jeu en cours de démarrage, voir launch.rs
  screen: 'home', // 'home' (jeux récents) | 'library' (tous les jeux) | 'media' (media-apps.ts) | 'deals' (deals.ts)
  mediaApps: { index: 0, list: [], editing: false, showHidden: false }, // editing : une adresse est en train d'être tapée
  zone: 'cards', // 'cards' | 'header' | 'moment' | 'dock' (les menus de l'accueil Console)
  headerIndex: 0,
  homeDock: 0,
  overGame: false, // le jeu est visible derrière le Centre de contrôle, voir over-game.ts
  quickMenu: { open: false, page: 'main', zone: 'dock', index: 0, dockIndex: 0, cardIndex: 0, resumeTitle: null, fromGame: false, volume: null, session: null, nextAchievements: null, edit: null },
  profile: loadProfile(),
  passPlan: null, // abonnement Game Pass lu dans l'application Xbox : 'pc' | 'essential' | 'premium' | 'ultimate'
  passGames: [], // catalogue du Game Pass, voir game-pass.ts
  cloudGames: [], // jeux de Xbox Cloud Gaming, voir xcloud.ts
  lunaGames: [], // jeux d'Amazon Luna, voir luna.ts
  gfnGames: [], // jeux du joueur sur GeForce NOW, voir gfn.ts
  gfnInstalled: false,
  freeGames: [], // jeux offerts par les boutiques, voir free-games.ts
  deals: { currency: '', list: [], status: '', error: '', shelf: 'top', indexes: {} }, // jeux en promotion, voir deals.ts
  ownedGames: [], // jeux possédés (Steam, Epic, GOG), installés ou non, voir owned.ts
  achievements: null, // { games, recent, retro_user… }, voir achievements.rs
  retroAccount: { user: '', api_key: '' },
  xboxAccount: { api_key: '' },
  epicAccount: { account_id: '', off: false },
  eaAccount: { name: '', player: '', session: '' },
  igdb: { client_id: '', client_secret: '' },
  durations: {}, // jeu -> { main, extra, full } en secondes (durations.rs)
  collections: [], // { id, name, game_ids }
  night: null, // mode nuit : { from, to }, volumes avant et pendant
  players: [], // { id, name, color, avatar, theme, look }, celui qui joue compris
  who: null, // écran « Qui joue ? » : { index, pad, power, over }
  locked: false,
  gifts: null, // liste des jeux offerts : { index, id }
  dealSheet: null, // les prix d'une offre de la Boutique, voir deal-prices.ts
  year: null, // bilan de l'année affiché : { index, pages }
  padTest: false, // le test de la manette est ouvert
  gesture: null, // le choix d'un geste : { kind, found, bad, warn, focus }, voir gesture-recorder.ts
  shop: null, // la boutique de thèmes : { index, tried, wall }, voir theme-shop.ts
  themes: [], // son catalogue
  galaxy: null, // « Votre galaxie » : { index }, la planète choisie
  emulation: {
    settings: { emulators: {}, folders: [] } as unknown as EmulationSettings,
    found: { emulators: [], folders: [] },
    systems: [], // { id, name }
    searching: false
  },
  music: {
    installed: false,
    spotify_installed: false,
    apps: [], // celles que Vesper peut ouvrir, Spotify d'abord
    searching_apps: false,
    now: null, // morceau en cours (tous lecteurs hors navigateurs)
    syncedAt: 0,
    volume: null,
    account: null, // { client_id, connected, name, error }
    playlists: null,
    loading: false,
    connecting: false,
    showLyrics: (() => {
      try {
        return localStorage.getItem('vesper.music.lyrics') !== '0';
      } catch (_) {
        return true;
      }
    })(),
    lyricsKey: null,
    lyricsData: null,
    lyricsLoading: false,
    activeLyricIndex: -1
  },
  play: { sessions: [], shops: {}, playnite: [] }, // temps de jeu (play.rs)
  clips: null, // clips et captures, du plus récent au plus ancien
  clipStatus: null,
  clipsPlace: null, // où vont les prochains clips
  viewer: null, // clip affiché en grand
  pointer: false, // la manette sert de souris dans les boutiques
  powerTimer: null, // { action, until, endsAt } : veille ou arrêt prévu
  updates: [], // téléchargements et mises à jour des boutiques
  activeFilter: 'all',
  searchQuery: '',
  selectedIndex: 0,
  bgSlotA: true,
  settings: {
    mode: null, // 'global' | 'game' | 'profile' | 'achievements' | null
    gameId: null,
    category: 0,
    row: 0,
    zone: 'categories', // 'categories' | 'rows'
    picker: null // { kind: 'list' | 'artwork' | 'input', artwork, index, cols, images }
  },
  gameHub: {
    open: false,
    gameId: null,
    focusIndex: 0,
    editingNote: false,
    picker: null // choix du statut : { index }
  },
  moments: {}, // jeu -> { url, at } : dernière image de la partie, voir moments.ts
  gameMeta: {}, // statut, note et durées par jeu, voir game-meta.ts
  toastTimer: null,
  homeRowId: null, // rangée affichée à l'accueil, la première par défaut
  rowIndexes: {}, // dernier jeu choisi dans chaque rangée
  librarySort: loadLibrarySort()!
};

function loadLibrarySort() {
  try {
    const saved = localStorage.getItem('vesper.library.sort');
    return LIBRARY_SORTS.some((s) => s.id === saved) ? saved : 'recent';
  } catch (_) {
    return 'recent';
  }
}

// Profil local : rien n'est envoyé en ligne
function loadProfile() {
  const profile: PlayerLooks = { id: OWNER, name: t('profile.default_name'), color: PROFILE_COLORS[0].value, avatar: null, theme: null, look: null };
  try {
    const saved = JSON.parse(localStorage.getItem(PROFILE_KEY)!) || {};
    if (typeof saved.name === 'string' && saved.name.trim()) profile.name = saved.name;
    if (PROFILE_COLORS.some((c) => c.value === saved.color)) profile.color = saved.color;
    for (const key of ['id', 'avatar', 'theme'] as const) if (typeof saved[key] === 'string') profile[key] = saved[key];
    if (saved.look && typeof saved.look === 'object') profile.look = saved.look;
  } catch (_) {}
  return profile;
}

/** Enregistre le joueur en cours, ici et dans la liste des joueurs */
export function saveProfile() {
  rememberProfile();
  const known = state.players.find((p) => p.id === state.profile.id);
  if (!known) return;
  Object.assign(known, state.profile);
  invokeBackend('save_player', { player: { ...state.profile } }).catch(() => {});
}

export function rememberProfile() {
  try {
    localStorage.setItem(PROFILE_KEY, JSON.stringify(state.profile));
  } catch (_) {}
}
