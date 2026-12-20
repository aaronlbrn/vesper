/* État de l’interface et profil local */
import { GAME_HUB_META_KEY, LIBRARY_SORTS, PROFILE_COLORS, PROFILE_KEY } from './constants.js';

export const hasTauri = Boolean(window.__TAURI__ && window.__TAURI__.core);

export const state = {
  games: [],
  stores: [],
  hardware: {
    displays: [
      {
        id: 'primary',
        name: 'Télé Salon',
        label: 'Télé Salon HDMI 2.1',
        is_primary: true,
        current_width: 3840,
        current_height: 2160,
        current_hz: 120,
        resolutions: ['3840x2160', '2560x1440', '1920x1080'],
        refresh_rates: [120, 60, 30]
      }
    ],
    audio_outputs: [
      { id: 'default_hdmi', name: 'TV / Ampli HDMI', is_default: true },
      { id: 'headset', name: 'Casque sans-fil', is_default: false }
    ],
    xinput_controllers: 0
  },
  globalProfile: {
    button_style: 'auto',
    target_display: 'primary',
    target_display_name: null,
    multi_monitor_mode: 'tv_only',
    resolution: '3840x2160',
    refresh_hz: 120,
    hdr_mode: 'on',
    dpi_scale: 150,
    audio_device_id: 'tv_auto',
    after_game_close: 'vesper_tv',
    custom_playnite_path: null,
    steamgriddb_api_key: null,
    setup_completed: false,
    guide_wake_enabled: true,
    global_hotkeys_enabled: true,
    start_with_windows: false,
    desktop_launch_mode: 'ask',
    overlay_notifications: true,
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
  setupStep: 0, // 0: Écran, 1: Résolution, 2: Hz, 3: HDR, 4: Prêt
  setupFocusIndex: 0,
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
  watchedFolders: [],
  watchedCandidates: { count: 0, candidates: [], truncated: false },
  busyMessage: null,
  libraryModal: {
    open: false,
    tab: 'form', // 'form' | 'folders' | 'hidden'
    editingId: null,
    focusIndex: 0,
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
    kind: null, // 'game' | 'playnite'
    game: null,
    focusIndex: 0
  },
  detectedPadBrand: null, // 'xbox' | 'playstation' | null
  padBattery: null, // { percent, charging }, inconnue sur beaucoup de manettes
  usingPad: false, // dernière action faite à la manette : les champs ouvrent le clavier à l'écran
  launching: null, // { id, pending, message, focus } : jeu en cours de démarrage, voir launch.rs
  screen: 'home', // 'home' (jeux récents) | 'library' (tous les jeux)
  zone: 'cards', // 'cards' | 'header'
  headerIndex: 0,
  overGame: false, // le jeu est visible derrière le Centre de contrôle, voir over-game.js
  quickMenu: { open: false, page: 'main', zone: 'dock', index: 0, dockIndex: 0, cardIndex: 0, resumeTitle: null, volume: null },
  profile: loadProfile(),
  achievements: null, // { games, recent, retro_user… }, voir achievements.rs
  retroAccount: { user: '', api_key: '' },
  emulation: {
    settings: { emulators: {}, folders: [] },
    found: { emulators: [], folders: [] },
    systems: [], // { id, name }
    searching: false
  },
  music: {
    installed: false,
    now: null, // morceau en cours, null quand Spotify est fermé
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
  play: { sessions: [], shops: {} }, // temps de jeu (play.rs)
  clips: null, // clips et captures, du plus récent au plus ancien
  clipStatus: null,
  viewer: null, // clip affiché en grand
  pointer: false, // la manette sert de souris dans les boutiques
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
    editingNote: false
  },
  gameMeta: loadGameMeta(),
  toastTimer: null,
  homeRowId: null, // rangée affichée à l'accueil, la première par défaut
  rowIndexes: {}, // dernier jeu choisi dans chaque rangée
  librarySort: loadLibrarySort()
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
  const profile = { name: 'Joueur', color: PROFILE_COLORS[0].value, avatar: null };
  try {
    const saved = JSON.parse(localStorage.getItem(PROFILE_KEY)) || {};
    if (typeof saved.name === 'string' && saved.name.trim()) profile.name = saved.name;
    if (PROFILE_COLORS.some((c) => c.value === saved.color)) profile.color = saved.color;
    if (typeof saved.avatar === 'string') profile.avatar = saved.avatar;
  } catch (_) {}
  return profile;
}

export function saveProfile() {
  try {
    localStorage.setItem(PROFILE_KEY, JSON.stringify(state.profile));
  } catch (_) {}
}

function loadGameMeta() {
  try {
    const saved = JSON.parse(localStorage.getItem(GAME_HUB_META_KEY));
    return saved && typeof saved === 'object' ? saved : {};
  } catch (_) {
    return {};
  }
}

export function saveGameMeta() {
  try {
    localStorage.setItem(GAME_HUB_META_KEY, JSON.stringify(state.gameMeta));
  } catch (_) {}
}
