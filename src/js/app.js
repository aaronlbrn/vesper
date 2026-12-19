/* Vesper — Interface Mode Télé (Tauri v2 + Manette Native Rust + Boutiques Steam/Epic/Xbox/GOG) */
(function () {
  'use strict';

  /* Aperçu de secours uniquement si ouvert hors Tauri dans un simple navigateur */
  const BROWSER_DEMO_GAMES = [
    { id: 'steam:1245620', store_id: 'steam', store_name: 'Steam', title: 'Elden Ring', cover_data_url: 'assets/game_elden.jpg', last_played_unix: 1734301200 },
    { id: 'gog:1423049311', store_id: 'gog', store_name: 'GOG', title: 'Cyberpunk 2077', cover_data_url: 'assets/game_cyber.jpg', last_played_unix: 1734200000 },
    { id: 'epic:alanwake2', store_id: 'epic', store_name: 'Epic Games', title: 'Alan Wake 2', cover_data_url: 'assets/game_alan.jpg', last_played_unix: 1734100000 },
    { id: 'steam:1145350', store_id: 'steam', store_name: 'Steam', title: 'Hades II', cover_data_url: 'assets/game_hades.jpg', last_played_unix: 1734050000 },
    { id: 'xbox:ForzaHorizon5', store_id: 'xbox', store_name: 'Xbox', title: 'Forza Horizon 5', cover_data_url: 'assets/game_rocket.jpg', last_played_unix: 1733950000 },
    { id: 'steam:1086940', store_id: 'steam', store_name: 'Steam', title: 'Baldur’s Gate 3', cover_data_url: 'assets/game_bg3.jpg', last_played_unix: 1733850000 }
  ];

  const BUTTON_STYLE_MODES = [
    'xbox',
    'xbox_color',
    'playstation',
    'playstation_color',
    'auto',
    'auto_color'
  ];

  const BUTTON_STYLE_LABELS = {
    xbox: 'Xbox (Blanc)',
    xbox_color: 'Xbox (Couleur)',
    playstation: 'PlayStation (Blanc)',
    playstation_color: 'PlayStation (Couleur)',
    auto: 'Auto selon manette (Blanc)',
    auto_color: 'Auto selon manette (Couleur)'
  };

  const PEGI_LOGOS = { 3: '3.svg', 7: '7.svg', 12: '12.svg', 16: '16.svg', 18: '18.svg', '!': 'parental.png' };

  const SETTINGS_KEYS = {
    ArrowLeft: 'left',
    ArrowRight: 'right',
    ArrowUp: 'up',
    ArrowDown: 'down',
    Enter: 'confirm',
    ' ': 'confirm',
    Escape: 'cancel',
    Backspace: 'cancel',
    PageUp: 'lt',
    PageDown: 'rt',
    b: 'cancel',
    m: 'menu',
    q: 'lb',
    '[': 'lb',
    e: 'rb',
    ']': 'rb'
  };

  const PROFILE_KEY = 'vesper.profile';
  // Images de profil fournies avec Vesper (src/assets/avatars)
  const AVATARS = [
    'renard', 'chat', 'chouette', 'panda', 'loup', 'ours-polaire', 'pieuvre', 'grenouille', 'dragon',
    'robot', 'astronaute', 'ninja', 'fantome', 'sorcier', 'champignon', 'dinosaure', 'requin', 'pingouin'
  ];
  const PROFILE_COLORS = [
    { name: 'Bleu', value: '#7db4ff' },
    { name: 'Vert', value: '#6fd3a5' },
    { name: 'Jaune', value: '#f2c14e' },
    { name: 'Corail', value: '#ff9478' },
    { name: 'Gris', value: '#c9cfda' }
  ];
  const LIBRARY_SORTS = [
    { id: 'recent', label: 'Récents d’abord' },
    { id: 'name', label: 'De A à Z' },
    { id: 'played', label: 'Les plus joués' }
  ];
  const STANDARD_RESOLUTIONS = ['native', '3840x2160', '2560x1440', '1920x1080'];
  const DPI_OPTIONS = [0, 100, 125, 150, 175, 200, 225];

  const hasTauri = Boolean(window.__TAURI__ && window.__TAURI__.core);

  const state = {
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
      mute_notifications: true,
      after_game_close: 'vesper_tv',
      custom_playnite_path: null,
      steamgriddb_api_key: null,
      setup_completed: false,
      guide_wake_enabled: true,
      global_hotkeys_enabled: true,
      start_with_windows: false,
      desktop_launch_mode: 'ask'
    },
    hotkeyWarning: null,
    setupOpen: false,
    setupStep: 0, // 0: Écran, 1: Résolution, 2: Hz, 3: HDR, 4: Prêt
    setupFocusIndex: 0,
    tvStatus: {
      tv_mode_active: false,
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
    quickMenu: { open: false, page: 'main', index: 0, resumeTitle: null, volume: null },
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

  function saveProfile() {
    try {
      localStorage.setItem(PROFILE_KEY, JSON.stringify(state.profile));
    } catch (_) {}
  }

  async function invokeBackend(cmd, args) {
    if (!hasTauri) return null;
    return window.__TAURI__.core.invoke(cmd, args);
  }

  function showToast(msg, isError) {
    const el = document.getElementById('toast');
    el.textContent = msg;
    el.classList.toggle('error', Boolean(isError));
    el.classList.add('visible');
    if (isError) feedback('error');
    if (state.toastTimer) clearTimeout(state.toastTimer);
    // Le temps de le lire depuis le canapé
    const shown = Math.min(14000, Math.max(isError ? 7000 : 3600, 2200 + String(msg).length * 70));
    state.toastTimer = setTimeout(() => el.classList.remove('visible'), shown);
  }

  // Son et petite vibration des menus
  function feedback(kind) {
    const { menu_sounds: sounds, menu_vibrations: vibrations } = state.globalProfile;
    if (sounds !== false) window.VesperSounds.play(kind);
    if (hasTauri && state.usingPad && vibrations !== false) {
      invokeBackend('pad_haptic', { kind: kind === 'tab' ? 'move' : kind }).catch(() => {});
    }
  }

  // Ce qui est choisi à l'écran : si rien ne change, rien ne sonne
  function focusSignature() {
    const { settings: st, quickMenu: qm, launchModeModal: launch, confirmModal: confirm, libraryModal: library } = state;
    return JSON.stringify([
      [state.screen, state.zone, state.headerIndex, state.homeRowId, state.selectedIndex, state.activeFilter],
      [qm.open, qm.page, qm.index],
      [st.mode, st.category, st.row, st.zone, st.playerFocus, st.picker && [st.picker.kind, st.picker.index]],
      [launch.open, launch.focusIndex, confirm.open, confirm.focusIndex],
      [library.open, library.tab, library.focusIndex],
      [state.setupOpen, state.setupStep, state.setupFocusIndex],
      state.launching && state.launching.focus
    ]);
  }

  const FEEDBACK_OF = {
    confirm: 'confirm',
    menu: 'confirm',
    guide: 'confirm',
    north: 'confirm',
    west: 'confirm',
    cancel: 'back',
    lb: 'tab',
    rb: 'tab',
    lt: 'tab',
    rt: 'tab'
  };

  function withFeedback(action, run) {
    const before = focusSignature();
    const typing = window.VesperKeyboard.isOpen();
    run();
    if (action === 'confirm' || typing || focusSignature() !== before) feedback(FEEDBACK_OF[action] || 'move');
  }

  function setBusy(message) {
    state.busyMessage = message || null;
    const overlay = document.getElementById('busyOverlay');
    const msgEl = document.getElementById('busyMessage');
    if (overlay && msgEl) {
      if (state.busyMessage) {
        msgEl.textContent = state.busyMessage;
        overlay.classList.add('visible');
        overlay.setAttribute('aria-hidden', 'false');
      } else {
        overlay.classList.remove('visible');
        overlay.setAttribute('aria-hidden', 'true');
      }
    }
    renderHeader();
    const recBtn = document.getElementById('btnRecoverDesktop');
    if (recBtn) recBtn.disabled = Boolean(state.busyMessage);
    const playBtn = document.getElementById('btnPlay');
    if (playBtn) playBtn.disabled = Boolean(state.busyMessage);
  }

  function getVisibleGames() {
    return state.games.filter((g) => !g.hidden);
  }

  function getHiddenGames() {
    return state.games.filter((g) => Boolean(g.hidden));
  }

  function updateClock() {
    const now = new Date();
    document.getElementById('clock').textContent =
      `${String(now.getHours()).padStart(2, '0')}:${String(now.getMinutes()).padStart(2, '0')}`;
  }

  function refreshGlyphs() {
    window.VesperGlyphs.applyAll(state.globalProfile.button_style, state.detectedPadBrand);
  }

  function isFavorite(gameId) {
    return state.favoriteGameIds.includes(gameId);
  }

  // Minuscules sans accents, pour que « pokemon » trouve « Pokémon »
  function normalizeText(text) {
    return String(text)
      .normalize('NFD')
      .replace(/[\u0300-\u036f]/g, '')
      .replace(/[’`]/g, "'")
      .toLowerCase();
  }

  function getSearchWords() {
    return normalizeText(state.searchQuery).split(/\s+/).filter(Boolean);
  }

  const isEmulated = (game) => game.store_id.startsWith('emu-');
  const byTitle = (a, b) => a.title.localeCompare(b.title, 'fr', { numeric: true, sensitivity: 'base' });
  const HOME_RECENT = 12;

  // Rangées de l'accueil : les derniers jeux puis tous ceux du PC, les favoris, et une rangée par console
  function getHomeRows() {
    const games = getVisibleGames(); // déjà du plus récent au plus ancien
    const recent = games.filter((g) => g.last_played_unix > 0).slice(0, HOME_RECENT);
    const others = games.filter((g) => !isEmulated(g) && !recent.includes(g)).sort(byTitle);
    const rows = [
      { id: 'main', label: 'Récents et jeux PC', games: [...recent, ...others] },
      { id: 'favorites', label: 'Favoris', games: games.filter((g) => isFavorite(g.id)) }
    ];
    const consoles = new Map();
    games.filter(isEmulated).forEach((g) => {
      if (!consoles.has(g.store_id)) consoles.set(g.store_id, { id: g.store_id, label: g.store_name, games: [] });
      consoles.get(g.store_id).games.push(g);
    });
    const order = (row) => state.stores.findIndex((s) => s.id === row.id);
    rows.push(...Array.from(consoles.values()).sort((a, b) => order(a) - order(b)));
    consoles.forEach((row) => row.games.sort(byTitle));
    return rows.filter((row) => row.games.length);
  }

  function homeRowIndex(rows) {
    return Math.max(0, rows.findIndex((row) => row.id === state.homeRowId));
  }

  function sortLibrary(list) {
    if (state.librarySort === 'name') return list.slice().sort(byTitle);
    if (state.librarySort === 'played') return list.slice().sort((a, b) => playedSeconds(b.id) - playedSeconds(a.id));
    return list;
  }

  function getVisibleItems() {
    const visible = getVisibleGames();
    const words = getSearchWords();
    const home = state.screen === 'home';
    let list = visible;
    if (home) {
      const rows = getHomeRows();
      list = rows.length ? rows[homeRowIndex(rows)].games : [];
    } else if (state.activeFilter === 'favorites') {
      list = visible.filter((g) => isFavorite(g.id));
    } else if (state.activeFilter !== 'all') {
      list = visible.filter((g) => g.store_id === state.activeFilter);
    }
    if (!home) list = sortLibrary(list);
    if (!home && words.length) {
      list = list.filter((g) => {
        const haystack = normalizeText(`${g.title} ${g.store_name}`);
        return words.every((w) => haystack.includes(w));
      });
    }

    return list.map((g) => ({
      kind: 'game',
      game: g,
      cover: g.cover_data_url || g.hero_data_url || null,
      hero: g.hero_data_url || g.cover_data_url || null
    }));
  }

  function formatRes(res) {
    if (!res || res === 'native') return 'Résolution native';
    return res.replace('x', '×');
  }

  function formatHz(hz) {
    if (!hz || hz === 0) return 'Hz natifs';
    return `${hz} Hz`;
  }

  function formatHdr(hdr) {
    if (hdr === 'on') return 'HDR Oui';
    if (hdr === 'off') return 'HDR Non (SDR)';
    return 'HDR Inchangé';
  }

  function findAudioName(id) {
    if (!id || id === 'keep') return 'Son actuel conservé';
    if (id === 'tv_auto') return 'Son de la télé (automatique)';
    const found = state.hardware.audio_outputs.find((a) => a.id === id);
    return found ? found.name : 'Sortie audio personnalisée';
  }

  function findDisplay(id) {
    const found = state.hardware.displays.find((d) => d.id === id);
    if (found) return found;
    if (id && id !== 'primary') {
      // Ne jamais afficher un autre écran à la place d'une télé débranchée
      return {
        id,
        label: `${state.globalProfile.target_display_name || 'Télé'} (non détectée)`,
        is_missing: true,
        resolutions: [],
        refresh_rates: []
      };
    }
    return state.hardware.displays.find((d) => d.is_primary) || state.hardware.displays[0];
  }

  function availableResolutions() {
    const disp = findDisplay(state.globalProfile.target_display);
    const set = new Set(['native']);
    if (disp && Array.isArray(disp.resolutions)) {
      disp.resolutions.forEach((r) => set.add(r));
    }
    STANDARD_RESOLUTIONS.forEach((r) => set.add(r));
    return Array.from(set);
  }

  function availableRefreshRates() {
    const disp = findDisplay(state.globalProfile.target_display);
    const set = new Set([0]);
    if (disp && Array.isArray(disp.refresh_rates)) {
      disp.refresh_rates.forEach((hz) => set.add(hz));
    }
    [144, 120, 60, 30].forEach((hz) => set.add(hz));
    const arr = Array.from(set).filter((v) => v > 0).sort((a, b) => b - a);
    return [0, ...arr];
  }

  function effectivePresetForGame(gameId) {
    const gp = state.globalProfile;
    const ov = state.gameOverrides[gameId] || {};
    const res = ov.resolution || gp.resolution;
    const hz = ov.refresh_hz != null ? ov.refresh_hz : gp.refresh_hz;
    const hdr = ov.hdr_mode || gp.hdr_mode;
    const audio = ov.audio_device_id || gp.audio_device_id;
    const hasCustom =
      ov.resolution != null ||
      ov.refresh_hz != null ||
      ov.hdr_mode != null ||
      ov.audio_device_id != null;

    return {
      text: `${formatRes(res)} · ${formatHz(hz)} · ${formatHdr(hdr)} · ${findAudioName(audio)}`,
      shortHz: hz === 0 ? 'Auto Hz' : `${hz} Hz`,
      hasCustom
    };
  }

  let backdropTimer = null;

  // Le fond attend la fin d'un défilement rapide : les grandes images passées au vol ne sont pas chargées
  function showBackdrop(src) {
    clearTimeout(backdropTimer);
    if (!isMovingFast()) {
      swapBackdrop(src);
      return;
    }
    backdropTimer = setTimeout(() => swapBackdrop(src), 220);
  }

  function swapBackdrop(src) {
    const a = document.getElementById('bgA');
    const b = document.getElementById('bgB');
    if (!src) {
      a.classList.remove('active');
      b.classList.remove('active');
      return;
    }
    const next = state.bgSlotA ? b : a;
    const prev = state.bgSlotA ? a : b;
    if (prev.getAttribute('src') === src && prev.classList.contains('active')) return;
    next.setAttribute('src', src);
    next.classList.add('active');
    prev.classList.remove('active');
    state.bgSlotA = !state.bgSlotA;
  }

  // Onglets affichés : les boutiques sans jeu restent cachées, sauf celle déjà ouverte
  function getStoreFilters() {
    const visible = getVisibleGames();
    const favorites = visible.filter((g) => isFavorite(g.id)).length;
    return [
      { id: 'all', label: `Tous (${visible.length})` },
      { id: 'favorites', label: `Favoris (${favorites})` },
      ...state.stores
        .filter((s) => s.count > 0 || s.id === state.activeFilter)
        .map((s) => ({ id: s.id, label: `${s.name} (${s.count})` }))
    ];
  }

  let renderedTabs = null;

  function renderStoreTabs() {
    const list = document.getElementById('storeTabList');
    const html = getStoreFilters()
      .map(({ id, label }) => {
        const active = id === state.activeFilter;
        return `<button type="button" class="store-tab ${active ? 'active' : ''}" role="tab" aria-selected="${active}" data-filter="${escapeHtml(id)}">${escapeHtml(label)}</button>`;
      })
      .join('');
    if (renderedTabs !== html) {
      renderedTabs = html;
      list.innerHTML = html;
    }
    if (state.screen !== 'library') return;
    const active = list.querySelector('.active');
    list.scrollLeft = active.offsetLeft - list.offsetLeft - (list.clientWidth - active.offsetWidth) / 2;
  }

  function cycleLibrarySort() {
    const index = LIBRARY_SORTS.findIndex((s) => s.id === state.librarySort);
    state.librarySort = LIBRARY_SORTS[(index + 1) % LIBRARY_SORTS.length].id;
    try {
      localStorage.setItem('vesper.library.sort', state.librarySort);
    } catch (_) {}
    state.selectedIndex = 0;
    renderStage();
  }

  function renderAddGameBadge() {
    const count = state.watchedCandidates.count;
    const badge = document.getElementById('addGameBadge');
    badge.hidden = count === 0;
    badge.textContent = count > 99 ? '99+' : String(count);
    document.getElementById('btnAddGame').title = count
      ? `${count} nouveau(x) jeu(x) trouvé(s) dans vos dossiers surveillés`
      : 'Ajouter un jeu sans lanceur, analyser un dossier ou gérer les jeux masqués';
  }

  function renderHeader() {
    const inHeader = state.zone === 'header';
    document.querySelectorAll('[data-screen]').forEach((btn) => {
      const active = btn.getAttribute('data-screen') === state.screen;
      btn.classList.toggle('active', active);
      btn.setAttribute('aria-current', active ? 'page' : 'false');
    });
    getHeaderButtons().forEach((btn, idx) => {
      btn.classList.toggle('nav-focus', inHeader && idx === state.headerIndex);
    });
    document.querySelector('.tv-stage').classList.toggle('header-focus', inHeader);

    const avatar = document.getElementById('btnProfile');
    const face = avatarHtml();
    // Sans recréer l'image à chaque déplacement
    if (avatar.dataset.face !== face) {
      avatar.dataset.face = face;
      avatar.innerHTML = face;
    }
    avatar.style.background = state.profile.color;
    document.getElementById('btnMusic').hidden = !state.music.installed;
    const updatesBtn = document.getElementById('btnUpdates');
    updatesBtn.hidden = !state.updates.length;
    updatesBtn.textContent = `Mises à jour (${state.updates.length})`;
    avatar.title = `Profil de ${state.profile.name}`;
    avatar.setAttribute('aria-label', avatar.title);

    const sortBtn = document.getElementById('btnSort');
    sortBtn.hidden = state.screen !== 'library';
    sortBtn.textContent = LIBRARY_SORTS.find((s) => s.id === state.librarySort).label;

    renderStoreTabs();
    renderAddGameBadge();

    const isTv = Boolean(state.tvStatus && state.tvStatus.tv_mode_active);
    const switchBtn = document.getElementById('btnToggleTvMode');
    switchBtn.textContent = state.busyMessage || (isTv ? 'Rendre au Bureau' : 'Passer sur la Télé');
    switchBtn.classList.toggle('active-tv', isTv);
    switchBtn.disabled = Boolean(state.busyMessage);

    document
      .getElementById('recoveryBanner')
      .classList.toggle('visible', Boolean(state.tvStatus && state.tvStatus.pending_crash_recovery));
  }

  function getHeaderButtons() {
    const recovery = document.querySelector('.recovery-banner.visible [data-nav]');
    return Array.from(document.querySelectorAll('#tvHeader [data-nav]:not([hidden])')).concat(recovery || []);
  }

  function avatarSrc(avatar) {
    if (!avatar) return null;
    if (avatar.startsWith('game:')) {
      const game = state.games.find((g) => g.id === avatar.slice(5));
      return (game && game.cover_data_url) || null;
    }
    return AVATARS.includes(avatar) ? `assets/avatars/${avatar}.svg` : null;
  }

  // Image du profil, ou l'initiale du nom
  function avatarHtml() {
    const src = avatarSrc(state.profile.avatar);
    return src
      ? `<img src="${escapeHtml(src)}" alt="" />`
      : escapeHtml((state.profile.name.trim()[0] || 'J').toUpperCase());
  }

  function avatarChoices() {
    const drawn = AVATARS.map((name) => ({ value: name, thumb: avatarSrc(name) }));
    const games = getVisibleGames()
      .filter((g) => g.cover_data_url)
      .slice(0, 24)
      .map((g) => ({ value: `game:${g.id}`, thumb: g.cover_data_url, label: g.title }));
    return [{ value: null, label: 'Initiale du nom' }, ...drawn, ...games];
  }

  /* =========================================================
     MUSIQUE (SPOTIFY — LECTEUR STYLE APPLE)
     ========================================================= */

  const MUSIC_ICONS = {
    play: '<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M8 5.5v13a1 1 0 0 0 1.5.86l10.5-6.5a1 1 0 0 0 0-1.72L9.5 4.64A1 1 0 0 0 8 5.5z"/></svg>',
    pause: '<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><rect x="6" y="5" width="4.2" height="14" rx="1.2"/><rect x="13.8" y="5" width="4.2" height="14" rx="1.2"/></svg>',
    prev: '<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M21 6.5v11a.8.8 0 0 1-1.25.66L12 13v4.5a.8.8 0 0 1-1.25.66l-8-5.5a.8.8 0 0 1 0-1.32l8-5.5A.8.8 0 0 1 12 6.5V11l7.75-5.16A.8.8 0 0 1 21 6.5z"/></svg>',
    next: '<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M3 6.5v11a.8.8 0 0 0 1.25.66L12 13v4.5a.8.8 0 0 0 1.25.66l8-5.5a.8.8 0 0 0 0-1.32l-8-5.5A.8.8 0 0 0 12 6.5V11L4.25 5.84A.8.8 0 0 0 3 6.5z"/></svg>',
    volLow: '<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M4 9.5h3l4-3.5v12l-4-3.5H4z"/></svg>',
    volHigh: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" aria-hidden="true"><path d="M4 9.5h3l4-3.5v12l-4-3.5H4z" fill="currentColor" stroke="none"/><path d="M15 9a4 4 0 0 1 0 6M17.5 6.5a7.5 7.5 0 0 1 0 11"/></svg>',
    note: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 18V5l11-2v13"/><circle cx="6" cy="18" r="3"/><circle cx="17" cy="16" r="3"/></svg>',
    lyrics: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 5.5A2.5 2.5 0 0 1 6.5 3h11A2.5 2.5 0 0 1 20 5.5v8a2.5 2.5 0 0 1-2.5 2.5H10l-4.5 4v-4h0A1.5 1.5 0 0 1 4 14.5z"/><path d="M8 8h8M8 11.5h5"/></svg>',
    playlists: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 6h13M3 12h13M3 18h8"/><path d="m16 15 5 3-5 3z" fill="currentColor" stroke="none"/></svg>'
  };

  let musicTimer = null;
  let musicProgressTimer = null;

  function formatDuration(ms) {
    const totalSec = Math.max(0, Math.floor((ms || 0) / 1000));
    const h = Math.floor(totalSec / 3600);
    const m = Math.floor((totalSec % 3600) / 60);
    const s = totalSec % 60;
    const pad = (n) => String(n).padStart(2, '0');
    return h > 0 ? `${h}:${pad(m)}:${pad(s)}` : `${m}:${pad(s)}`;
  }

  function currentMusicPositionMs() {
    const { now, syncedAt } = state.music;
    if (!now) return 0;
    let pos = now.position_ms || 0;
    if (now.playing && syncedAt) {
      pos += Math.max(0, Date.now() - syncedAt);
    }
    if (now.duration_ms > 0) pos = Math.min(pos, now.duration_ms);
    return pos;
  }

  // Le morceau en cours n'est suivi que lorsqu'il est affiché
  function musicIsShown() {
    return (state.quickMenu.open && state.quickMenu.page === 'music') || state.settings.mode === 'music';
  }

  function isMusicPlayerCategory() {
    return state.settings.mode === 'music' && state.settings.category === 0;
  }

  function currentLyricsKey(now) {
    if (!now || !now.title || !now.artist) return null;
    return `${now.artist}\0${now.title}\0${now.album || ''}`;
  }

  function lyricsBodyHtml() {
    const { music } = state;
    if (!music.now) return '<div class="lyrics-msg">Rien en lecture</div>';
    if (music.lyricsLoading) return '<div class="lyrics-msg">Recherche des paroles…</div>';
    const data = music.lyricsData;
    if (!data || !data.found) {
      return '<div class="lyrics-msg">Paroles introuvables<small>Aucune parole synchronisée pour ce titre.</small></div>';
    }
    if (data.instrumental) {
      return '<div class="lyrics-msg">Morceau instrumental</div>';
    }
    if (Array.isArray(data.lines) && data.lines.length) {
      const pos = currentMusicPositionMs();
      let active = -1;
      for (let i = 0; i < data.lines.length; i++) {
        if (data.lines[i].time_ms <= pos + 180) active = i;
        else break;
      }
      music.activeLyricIndex = active;
      return data.lines
        .map((line, idx) => {
          const cls = ['lyric-line'];
          if (idx === active) cls.push('active');
          else if (idx < active) cls.push('past');
          if (!line.text) cls.push('empty');
          return `<div class="${cls.join(' ')}" data-lyric-idx="${idx}">${line.text ? escapeHtml(line.text) : '•••'}</div>`;
        })
        .join('');
    }
    if (data.plain) {
      return `<div class="lyrics-plain">${escapeHtml(data.plain)}</div>`;
    }
    return '<div class="lyrics-msg">Paroles introuvables</div>';
  }

  function renderLyricsPanel() {
    const el = document.getElementById('appleLyrics');
    if (!el) return;
    el.innerHTML = lyricsBodyHtml();
    scrollToActiveLyric('auto');
  }

  // Seul le panneau des paroles défile, jamais l'écran autour
  function scrollToActiveLyric(behavior) {
    const panel = document.getElementById('appleLyrics');
    const line = panel && panel.querySelector('.lyric-line.active');
    if (!line) return;
    const offset = line.getBoundingClientRect().top - panel.getBoundingClientRect().top;
    panel.scrollTo({ top: panel.scrollTop + offset - (panel.clientHeight - line.offsetHeight) / 2, behavior });
  }

  function updateActiveLyricLine(posMs) {
    const { music } = state;
    if (!music.showLyrics || !isMusicPlayerCategory()) return;
    const data = music.lyricsData;
    if (!data || !Array.isArray(data.lines) || !data.lines.length) return;
    const container = document.getElementById('appleLyrics');
    if (!container) return;
    let active = -1;
    for (let i = 0; i < data.lines.length; i++) {
      if (data.lines[i].time_ms <= posMs + 180) active = i;
      else break;
    }
    const shown = music.activeLyricIndex;
    if (active === shown) return;
    // La position relue dans Windows peut reculer un peu : ne pas revenir une ligne en arrière pour ça
    if (active === shown - 1 && data.lines[shown] && data.lines[shown].time_ms - posMs < 900) return;
    music.activeLyricIndex = active;
    container.querySelectorAll('.lyric-line').forEach((el, idx) => {
      el.classList.toggle('active', idx === active);
      el.classList.toggle('past', idx < active);
    });
    if (active >= 0) scrollToActiveLyric('smooth');
    else container.scrollTo({ top: 0, behavior: 'smooth' });
  }

  async function loadMusicLyrics(force) {
    const { music } = state;
    if (!music.showLyrics || !isMusicPlayerCategory() || !music.now) return;
    const key = currentLyricsKey(music.now);
    if (!key) {
      music.lyricsKey = null;
      music.lyricsData = null;
      music.lyricsLoading = false;
      renderLyricsPanel();
      return;
    }
    if (!force && key === music.lyricsKey && (music.lyricsData || music.lyricsLoading)) return;
    music.lyricsKey = key;
    music.lyricsData = null;
    music.lyricsLoading = true;
    music.activeLyricIndex = -1;
    renderLyricsPanel();
    if (!hasTauri) {
      music.lyricsLoading = false;
      renderLyricsPanel();
      return;
    }
    try {
      const res = await invokeBackend('music_lyrics', {
        title: music.now.title || '',
        artist: music.now.artist || '',
        album: music.now.album || '',
        durationMs: music.now.duration_ms || 0
      });
      if (music.lyricsKey !== key) return;
      music.lyricsData = res;
    } catch (_) {
      if (music.lyricsKey !== key) return;
      music.lyricsData = { found: false, instrumental: false, lines: [], plain: null };
    } finally {
      if (music.lyricsKey === key) {
        music.lyricsLoading = false;
        renderLyricsPanel();
      }
    }
  }

  function toggleLyricsView() {
    state.music.showLyrics = !state.music.showLyrics;
    try {
      localStorage.setItem('vesper.music.lyrics', state.music.showLyrics ? '1' : '0');
    } catch (_) {}
    renderSettings();
    if (state.music.showLyrics) loadMusicLyrics(false);
    syncMusicProgressTicker();
  }

  function updateMusicProgressDom() {
    if (!musicIsShown()) {
      clearInterval(musicProgressTimer);
      musicProgressTimer = null;
      return;
    }
    const { now } = state.music;
    if (!now) return;
    const pos = currentMusicPositionMs();
    const dur = now.duration_ms || 0;
    const pct = dur > 0 ? Math.min(100, (pos * 100) / dur) : 0;
    const posStr = formatDuration(pos);
    const durStr = dur > 0 ? formatDuration(dur) : '--:--';
    document.querySelectorAll('[data-music-fill]').forEach((el) => {
      el.style.width = `${pct}%`;
    });
    document.querySelectorAll('[data-music-pos]').forEach((el) => {
      el.textContent = posStr;
    });
    document.querySelectorAll('[data-music-dur]').forEach((el) => {
      el.textContent = durStr;
    });
    updateActiveLyricLine(pos);
  }

  function syncMusicProgressTicker() {
    if (musicProgressTimer) {
      clearInterval(musicProgressTimer);
      musicProgressTimer = null;
    }
    if (musicIsShown() && state.music.now && state.music.now.playing) {
      const interval = state.music.showLyrics && isMusicPlayerCategory() ? 200 : 500;
      musicProgressTimer = setInterval(updateMusicProgressDom, interval);
    }
  }

  function applyMusicState(music) {
    if (!music) return;
    const prevKey = currentLyricsKey(state.music.now);
    // La position avance toute seule : elle ne doit pas reconstruire l'écran, qui perdrait le défilement
    const shown = () =>
      JSON.stringify([state.music.installed, state.music.now && { ...state.music.now, position_ms: 0 }, state.music.volume]);
    const before = shown();
    Object.assign(state.music, music);
    state.music.syncedAt = Date.now();
    const nextKey = currentLyricsKey(state.music.now);
    if (nextKey !== prevKey) {
      state.music.lyricsKey = null;
      state.music.lyricsData = null;
      state.music.activeLyricIndex = -1;
    }
    syncMusicProgressTicker();
    if (shown() === before) {
      updateMusicProgressDom();
      return;
    }
    renderHeader();
    if (state.quickMenu.open) renderQuickMenu();
    if (state.settings.mode === 'music') {
      if (isMusicPlayerCategory()) {
        renderSettings();
        if (state.music.showLyrics) loadMusicLyrics(false);
      } else {
        document.getElementById('settingsHead').innerHTML = settingsHeadHtml();
      }
    }
  }

  async function refreshMusic() {
    clearTimeout(musicTimer);
    if (!hasTauri) {
      syncMusicProgressTicker();
      return;
    }
    try {
      applyMusicState(await invokeBackend('music_state'));
    } catch (_) {}
    clearTimeout(musicTimer);
    if (musicIsShown()) musicTimer = setTimeout(refreshMusic, 1500);
  }

  async function musicCommand(command, args) {
    try {
      applyMusicState(await invokeBackend(command, args));
    } catch (err) {
      showToast(String(err), true);
    }
  }

  function nowPlayingHtml() {
    const { now } = state.music;
    if (!now) return '';
    const pos = currentMusicPositionMs();
    const dur = now.duration_ms || 0;
    const share = dur > 0 ? Math.min(100, (pos * 100) / dur) : 0;
    return `
      <div class="now-playing ${now.playing ? '' : 'is-paused'}">
        <span class="now-art">${now.art ? `<img src="${escapeHtml(now.art)}" alt="" />` : MUSIC_ICONS.note}</span>
        <div class="now-text">
          <strong>${escapeHtml(now.title || 'Sans titre')}</strong>
          <span>${escapeHtml([now.artist, now.album].filter(Boolean).join(' · '))}</span>
          <div class="apple-progress compact">
            <div class="apple-bar"><i data-music-fill style="width:${share}%"></i></div>
            <div class="apple-times"><span data-music-pos>${formatDuration(pos)}</span><span data-music-dur>${dur > 0 ? formatDuration(dur) : '--:--'}</span></div>
          </div>
        </div>
      </div>`;
  }

  function applePlayerHtml() {
    const { now, volume } = state.music;
    const focus = state.settings.zone === 'rows' ? state.settings.playerFocus || 'toggle' : null;
    if (!now) {
      return `
        <div class="apple-player empty">
          <div class="apple-art">${MUSIC_ICONS.note}</div>
          <div class="apple-info">
            <span class="apple-source">Spotify</span>
            <h3 class="apple-title">Rien en lecture</h3>
            <p class="apple-artist">Lancez Spotify ou choisissez une playlist à gauche.</p>
            <div class="apple-empty-actions">
              <button type="button" class="apple-open-btn ${focus === 'open' ? 'focused-row' : ''}" data-player-action="open">Ouvrir Spotify</button>
            </div>
          </div>
        </div>`;
    }
    const pos = currentMusicPositionMs();
    const dur = now.duration_ms || 0;
    const share = dur > 0 ? Math.min(100, (pos * 100) / dur) : 0;
    const volHtml =
      volume == null
        ? ''
        : `
        <div class="apple-volume ${focus === 'volume' ? 'focused-row' : ''}" data-player-action="volume" role="slider" aria-label="Volume Spotify" aria-valuemin="0" aria-valuemax="100" aria-valuenow="${volume}">
          <span class="apple-vol-icon">${MUSIC_ICONS.volLow}</span>
          <div class="apple-bar"><i style="width:${volume}%"></i></div>
          <span class="apple-vol-icon">${MUSIC_ICONS.volHigh}</span>
          <span class="apple-vol-val mono">${volume} %</span>
        </div>`;
    const showLyrics = Boolean(state.music.showLyrics);
    return `
      <div class="apple-player ${now.playing ? '' : 'is-paused'} ${showLyrics ? 'has-lyrics' : ''}">
        <div class="apple-deck">
          <div class="apple-art">${now.art ? `<img src="${escapeHtml(now.art)}" alt="" />` : MUSIC_ICONS.note}</div>
          <div class="apple-info">
            <span class="apple-source">Spotify</span>
            <h3 class="apple-title">${escapeHtml(now.title || 'Sans titre')}</h3>
            <p class="apple-artist">${escapeHtml(now.artist || '')}</p>
            ${now.album ? `<p class="apple-album">${escapeHtml(now.album)}</p>` : ''}
            <div class="apple-progress">
              <div class="apple-bar"><i data-music-fill style="width:${share}%"></i></div>
              <div class="apple-times"><span data-music-pos>${formatDuration(pos)}</span><span data-music-dur>${dur > 0 ? formatDuration(dur) : '--:--'}</span></div>
            </div>
            <div class="apple-controls">
              <button type="button" class="apple-btn ${focus === 'previous' ? 'focused-row' : ''}" data-player-action="previous" aria-label="Piste précédente">${MUSIC_ICONS.prev}</button>
              <button type="button" class="apple-btn primary ${focus === 'toggle' ? 'focused-row' : ''}" data-player-action="toggle" aria-label="${now.playing ? 'Pause' : 'Lecture'}">${now.playing ? MUSIC_ICONS.pause : MUSIC_ICONS.play}</button>
              <button type="button" class="apple-btn ${focus === 'next' ? 'focused-row' : ''}" data-player-action="next" aria-label="Piste suivante">${MUSIC_ICONS.next}</button>
              <button type="button" class="apple-btn pill ${showLyrics ? 'active-toggle' : ''} ${focus === 'lyrics' ? 'focused-row' : ''}" data-player-action="lyrics" aria-label="Paroles" aria-pressed="${showLyrics}">${MUSIC_ICONS.lyrics}<span>Paroles</span></button>
            </div>
            ${volHtml}
          </div>
        </div>
        ${showLyrics ? `<div id="appleLyrics" class="apple-lyrics">${lyricsBodyHtml()}</div>` : ''}
      </div>`;
  }

  function runApplePlayerAction(action) {
    if (action === 'open') {
      showToast('Ouverture de Spotify…');
      musicCommand('music_open');
    } else if (action === 'lyrics') {
      toggleLyricsView();
    } else if (action === 'previous' || action === 'toggle' || action === 'next') {
      musicCommand('music_control', { action });
    }
  }

  function handleApplePlayerNav(action) {
    const st = state.settings;
    const { now, volume } = state.music;
    if (!now) {
      if (action === 'left' || action === 'cancel') {
        st.zone = 'categories';
        renderSettings();
      } else if (action === 'confirm') {
        runApplePlayerAction('open');
      }
      return;
    }
    const order = ['previous', 'toggle', 'next', 'lyrics'];
    let cur = st.playerFocus || 'toggle';
    if (!order.includes(cur) && cur !== 'volume') cur = 'toggle';
    if (cur === 'volume') {
      if (action === 'left') musicCommand('music_volume', { delta: -VOLUME_STEP });
      else if (action === 'right') musicCommand('music_volume', { delta: VOLUME_STEP });
      else if (action === 'up') {
        st.playerFocus = 'toggle';
        renderSettings();
      } else if (action === 'cancel') {
        st.zone = 'categories';
        renderSettings();
      }
      return;
    }
    const idx = order.indexOf(cur);
    if (action === 'left') {
      if (idx > 0) {
        st.playerFocus = order[idx - 1];
        renderSettings();
      } else {
        st.zone = 'categories';
        renderSettings();
      }
    } else if (action === 'right') {
      if (idx < order.length - 1) {
        st.playerFocus = order[idx + 1];
        renderSettings();
      }
    } else if (action === 'down') {
      if (volume != null) {
        st.playerFocus = 'volume';
        renderSettings();
      }
    } else if (action === 'confirm') {
      runApplePlayerAction(cur);
    } else if (action === 'cancel') {
      st.zone = 'categories';
      renderSettings();
    }
  }

  function getMusicItems() {
    const { now, volume } = state.music;
    const playlists = {
      label: 'Playlists',
      sub: 'Lecteur & playlists',
      icon: MUSIC_ICONS.playlists,
      run: () => openSettings('music', null, 1)
    };
    if (!now) {
      return [
        {
          label: 'Ouvrir Spotify',
          sub: 'En arrière-plan',
          icon: MUSIC_ICONS.play,
          keepOpen: true,
          run: () => {
            showToast('Ouverture de Spotify…');
            musicCommand('music_open');
          }
        },
        playlists
      ];
    }
    const control = (action) => () => musicCommand('music_control', { action });
    return [
      {
        label: 'Précédent',
        sub: 'Morceau d’avant',
        icon: MUSIC_ICONS.prev,
        transport: true,
        keepOpen: true,
        run: control('previous')
      },
      {
        label: now.playing ? 'Pause' : 'Lecture',
        sub: now.playing ? 'En cours' : 'En pause',
        icon: now.playing ? MUSIC_ICONS.pause : MUSIC_ICONS.play,
        transport: true,
        primary: true,
        keepOpen: true,
        run: control('toggle')
      },
      {
        label: 'Suivant',
        sub: 'Morceau d’après',
        icon: MUSIC_ICONS.next,
        transport: true,
        keepOpen: true,
        run: control('next')
      },
      ...(volume == null
        ? []
        : [
            {
              label: 'Volume',
              sub: `${volume} %`,
              icon: MUSIC_ICONS.volHigh,
              level: volume,
              adjust: (delta) => musicCommand('music_volume', { delta: delta * VOLUME_STEP }),
              keepOpen: true,
              run: () => {}
            }
          ]),
      playlists
    ];
  }

  async function loadMusicScreen() {
    if (!hasTauri) return;
    const { music } = state;
    refreshMusic();
    try {
      music.account = await invokeBackend('spotify_account');
      if (state.settings.mode === 'music') refreshSettings();
      if (!music.account.connected) return;
      music.loading = true;
      refreshMusicSettings();
      music.playlists = await invokeBackend('spotify_playlists');
      music.account.error = null;
    } catch (err) {
      if (music.account) music.account.error = String(err);
    } finally {
      music.loading = false;
      refreshMusicSettings();
    }
  }

  function refreshMusicSettings() {
    if (state.settings.mode === 'music') refreshSettings();
  }

  async function connectSpotify() {
    const { music } = state;
    if (music.connecting) {
      await invokeBackend('spotify_cancel');
      return;
    }
    music.connecting = true;
    refreshMusicSettings();
    showToast('Terminez la connexion dans le navigateur.');
    try {
      music.account = await invokeBackend('spotify_connect');
      showToast('Spotify est connecté.');
    } catch (err) {
      showToast(String(err), true);
    } finally {
      music.connecting = false;
      refreshMusicSettings();
    }
    if (music.account && music.account.connected) await loadMusicScreen();
  }

  async function playPlaylist(playlist) {
    showToast(`Lecture de ${playlist.name}…`);
    await musicCommand('spotify_play', { uri: playlist.uri });
    if (Array.isArray(state.music.playlists)) {
      state.music.playlists = [
        playlist,
        ...state.music.playlists.filter((p) => p.uri !== playlist.uri)
      ];
      refreshMusicSettings();
    }
  }

  function getMusicSettings() {
    const { account, playlists, loading, connecting } = state.music;
    const connected = Boolean(account && account.connected);
    const note = !connected
      ? 'Connectez Spotify dans Compte pour voir vos playlists ici. Sans compte, vous pouvez déjà piloter Spotify dans Lecteur ou depuis le menu PS.'
      : account.error || (loading && !playlists ? 'Recherche de vos playlists…' : playlists && !playlists.length ? 'Aucune playlist.' : '');
    const accountRows = [
      {
        label: 'Client ID Spotify',
        hint: 'À créer sur developer.spotify.com avec votre compte Premium',
        text: account && account.client_id ? 'Enregistré' : 'Aucun',
        input: {
          current: (account && account.client_id) || '',
          maxLength: 32,
          note: `32 caractères. Dans l’application créée sur developer.spotify.com, déclarez l’adresse de retour ${
            (account && account.redirect_uri) || ''
          }`,
          save: async (value) => {
            state.music.account = await invokeBackend('spotify_set_client_id', { id: value });
            state.music.playlists = null;
          }
        }
      }
    ];
    if (account && account.client_id && !connected) {
      accountRows.push({
        label: connecting ? 'Annuler la connexion' : 'Se connecter',
        hint: connecting ? 'En attente du navigateur…' : 'Ouvre la page de Spotify dans votre navigateur',
        run: connectSpotify
      });
    }
    if (connected) {
      accountRows.push({
        label: 'Se déconnecter',
        hint: account.name ? `Connecté avec ${account.name}` : 'Connecté',
        danger: true,
        run: async () => {
          state.music.account = await invokeBackend('spotify_disconnect');
          state.music.playlists = null;
          renderSettings();
        }
      });
    }
    return [
      { label: 'Lecteur', player: true, rows: [] },
      {
        label: 'Playlists',
        note,
        rows: ((connected && playlists) || []).map((p) => ({
          label: p.name,
          hint: [p.owner, p.tracks ? plural(p.tracks, 'titre') : ''].filter(Boolean).join(' · '),
          cover: p.image || '',
          run: () => playPlaylist(p)
        }))
      },
      { label: 'Compte', rows: accountRows }
    ];
  }

  /* =========================================================
     JEUX ÉMULÉS
     ========================================================= */

  async function saveEmulation(change) {
    const { emulation } = state;
    const settings = JSON.parse(JSON.stringify(emulation.settings));
    change(settings);
    const update = await invokeBackend('save_emulation', { settings });
    applyLibrarySettingsUpdate(update);
    if (state.settings.mode) renderSettings();
  }

  async function searchEmulation() {
    const { emulation } = state;
    if (emulation.searching) return;
    emulation.searching = true;
    refreshSettings();
    try {
      const update = await invokeBackend('emulation_search');
      applyLibrarySettingsUpdate(update);
      const { emulators, folders } = emulation.found;
      showToast(`${plural(emulators.length, 'émulateur')} et ${plural(folders.length, 'dossier')} de jeux trouvés.`);
    } catch (err) {
      showToast(String(err), true);
    } finally {
      emulation.searching = false;
      if (state.settings.mode === 'global') refreshSettings();
    }
  }

  function getEmulationRows() {
    const { settings, found, systems, searching } = state.emulation;
    const nameOf = (id) => (systems.find((s) => s.id === id) || { name: id }).name;
    const same = (a, b) => a.toLowerCase() === b.toLowerCase();
    const rows = [
      {
        label: searching ? 'Recherche en cours…' : 'Chercher mes émulateurs et mes jeux',
        hint: 'Parcourt les disques de ce PC, sans rien modifier',
        run: searchEmulation
      }
    ];
    systems.forEach(({ id, name }) => {
      const chosen = settings.emulators[id] || '';
      const choices = found.emulators.filter((e) => e.systems.includes(id));
      if (chosen && !choices.some((e) => same(e.path, chosen))) {
        choices.push({ name: chosen.split('\\').pop(), path: chosen });
      }
      const count = state.stores.find((s) => s.id === `emu-${id}`);
      const inFolders = found.folders.some((f) => f.systems.includes(id));
      if (!choices.length && !inFolders) return;
      rows.push({
        label: name,
        hint: !choices.length
          ? 'Des jeux sont là, mais aucun émulateur n’a été trouvé'
          : count && count.count
            ? plural(count.count, 'jeu').replace(/jeus$/, 'jeux')
            : 'Aucun jeu pour le moment',
        value: chosen,
        options: [
          ...choices.map((e) => ({ value: e.path, label: e.name, sub: e.path })),
          { value: '', label: 'Aucun', sub: 'Ne pas afficher ces jeux' }
        ],
        choose: (path) =>
          saveEmulation((s) => {
            // Vide : un choix, que la prochaine recherche respecte
            s.emulators[id] = path;
          })
      });
    });
    const folders = found.folders.slice();
    settings.folders.forEach((path) => {
      if (!folders.some((f) => same(f.path, path))) folders.unshift({ path, count: 0, systems: [] });
    });
    folders.forEach((folder) => {
      const on = settings.folders.some((path) => same(path, folder.path));
      rows.push({
        label: folder.path,
        hint: folder.count
          ? `${plural(folder.count, 'fichier')}, ${folder.systems.map(nameOf).join(', ')}`
          : 'Dossier ajouté à la main',
        toggle: true,
        value: on,
        run: () =>
          saveEmulation((s) => {
            s.folders = s.folders.filter((path) => !same(path, folder.path));
            if (!on) s.folders.push(folder.path);
          })
      });
    });
    rows.push(
      {
        label: 'Ajouter un dossier de jeux…',
        run: async () => {
          const path = await invokeBackend('pick_watched_folder');
          if (path) await saveEmulation((s) => s.folders.push(path));
        }
      },
      {
        label: 'Ajouter un émulateur…',
        run: async () => {
          const emulator = await invokeBackend('pick_emulator');
          if (!emulator) return;
          await saveEmulation((s) => {
            emulator.systems.forEach((id) => {
              s.emulators[id] = emulator.path;
            });
          });
          showToast(`${emulator.name} : ${emulator.systems.map(nameOf).join(', ')}.`);
        }
      }
    );
    return rows;
  }

  // Batterie de la manette, quand elle la donne
  const LOW_BATTERY = 15;

  async function refreshBattery() {
    if (!hasTauri) return;
    let battery = null;
    try {
      battery = await invokeBackend('pad_battery');
    } catch (_) {}
    const isLow = (b) => Boolean(b && !b.charging && b.percent <= LOW_BATTERY);
    if (isLow(battery) && !isLow(state.padBattery)) {
      showToast(`Batterie de la manette faible (${battery.percent} %) : branchez-la.`, true);
    }
    state.padBattery = battery;
    const el = document.getElementById('padBattery');
    el.hidden = !battery;
    if (!battery) return;
    el.classList.toggle('low', isLow(battery));
    el.querySelector('i').style.width = `${battery.percent}%`;
    el.querySelector('span').textContent = batteryText(battery);
  }

  function batteryText(battery) {
    return `${battery.percent} %${battery.charging ? ', en charge' : ''}`;
  }

  // Aide des boutons en bas d'une fenêtre, avec les icônes de la manette utilisée
  function padHintsHtml(hints) {
    return `<span class="pad-hints">${hints
      .map(
        ([buttons, label]) =>
          `<span>${buttons
            .split(' ')
            .map((b) => `<span class="pad-glyph" data-pad-btn="${b}"></span>`)
            .join('')}${label}</span>`
      )
      .join('')}</span>`;
  }

  // Clavier à l'écran pour remplir un champ avec la manette
  function openKeyboardFor(input, { onConfirm, onClose } = {}) {
    document.body.classList.add('keyboard-open');
    input.classList.add('typing');
    const done = (next) => () => {
      document.body.classList.remove('keyboard-open');
      input.classList.remove('typing');
      if (next) next();
    };
    window.VesperKeyboard.open({
      value: input.value,
      maxLength: input.maxLength > 0 ? input.maxLength : null,
      secret: input.type === 'password',
      onInput: (value) => {
        input.value = value;
        input.scrollLeft = input.scrollWidth;
        input.dispatchEvent(new Event('input', { bubbles: true }));
      },
      onConfirm: done(onConfirm),
      onClose: done(onClose)
    });
    refreshGlyphs();
    input.scrollIntoView({ block: 'center' });
  }

  function closeKeyboard() {
    if (window.VesperKeyboard.isOpen()) window.VesperKeyboard.handle('cancel');
  }

  function showScreen(screen) {
    state.screen = screen;
    state.zone = 'cards';
    state.selectedIndex = 0;
    state.homeRowId = null;
    state.rowIndexes = {};
    if (screen === 'home' && state.searchQuery) {
      document.getElementById('librarySearch').value = '';
      state.searchQuery = '';
    }
    renderStage();
  }

  function openSearch() {
    if (state.screen !== 'library') {
      state.activeFilter = 'all';
      showScreen('library');
    }
    const search = document.getElementById('librarySearch');
    if (state.usingPad) {
      state.zone = 'cards';
      renderHeader();
      openKeyboardFor(search);
      return;
    }
    search.focus();
    search.select();
  }

  // Dernier choix affiché : le même jeu reste choisi quand la liste bouge autour de lui
  let shownChoice = { view: '', index: 0, id: null };

  function keepChoice(items) {
    const view = [state.screen, state.homeRowId, state.activeFilter, state.searchQuery, state.librarySort].join('|');
    const { index, id } = shownChoice;
    if (view === shownChoice.view && index === state.selectedIndex && id) {
      const now = items.findIndex((item) => item.game.id === id);
      if (now >= 0) state.selectedIndex = now;
    }
    state.selectedIndex = Math.max(0, Math.min(items.length - 1, state.selectedIndex));
    const chosen = items[state.selectedIndex];
    shownChoice = { view, index: state.selectedIndex, id: chosen ? chosen.game.id : null };
  }

  let lastMove = -1000;
  let previousMove = -2000;
  const isMovingFast = () => lastMove - previousMove < 200 && performance.now() - lastMove < 200;

  function renderRowNames() {
    const rows = state.screen === 'home' ? getHomeRows() : [];
    const index = homeRowIndex(rows);
    const row = rows[index];
    document.getElementById('rowName').hidden = !row;
    if (row) {
      document.getElementById('rowTitle').textContent = row.label;
      document.getElementById('rowCount').textContent = `${state.selectedIndex + 1} / ${row.games.length}`;
    }
    const next = rows[index + 1];
    const peek = document.getElementById('nextRow');
    peek.hidden = !next;
    if (!next) return;
    const covers = next.games.slice(0, 10).map((g) => g.cover_data_url);
    const shown = [next.id, ...covers].join('|');
    if (peek.dataset.shown === shown) return;
    peek.dataset.shown = shown;
    peek.innerHTML = `<span class="next-row-name">${escapeHtml(next.label)}</span><span class="next-row-cards">${covers
      .map((src) => (src ? `<img src="${escapeHtml(src)}" alt="" />` : '<i></i>'))
      .join('')}</span>`;
  }

  // Haut / bas à l'accueil. Chaque rangée se souvient de son jeu
  function changeHomeRow(delta) {
    const rows = getHomeRows();
    const index = homeRowIndex(rows);
    const next = rows[index + delta];
    if (!next) return false;
    state.rowIndexes[rows[index].id] = state.selectedIndex;
    state.homeRowId = next.id;
    state.selectedIndex = state.rowIndexes[next.id] || 0;
    renderStage();
    if (!isMovingFast()) {
      document
        .getElementById('gameRail')
        .animate([{ transform: `translateY(${delta * 4}rem)`, opacity: 0 }, { transform: 'none', opacity: 1 }], {
          duration: 220,
          easing: 'cubic-bezier(0.22, 1, 0.36, 1)'
        });
    }
    return true;
  }

  function renderStage() {
    const items = getVisibleItems();
    keepChoice(items);
    renderHeader();
    renderRowNames();

    const library = state.screen === 'library';
    document.querySelector('.tv-stage').classList.toggle('library-mode', library);
    document.querySelector('.backdrop').classList.toggle('dimmed', library);
    const rail = document.getElementById('gameRail');
    document.querySelector('.hero').style.display = items.length ? '' : 'none';

    if (items.length === 0) {
      clearTimeout(backdropTimer);
      swapBackdrop(null);
      renderedCards = null;
      renderEmptyLibrary(rail);
      return;
    }

    const current = items[state.selectedIndex];
    showBackdrop(current.hero || current.cover);
    renderHero(current);
    const sameView = renderedCards && renderedCards.view === shownChoice.view;
    renderCards(rail, items);
    const behavior = sameView && !isMovingFast() ? 'smooth' : 'instant';

    if (library) {
      const selectedEl = rail.querySelector('.poster.selected');
      if (selectedEl) selectedEl.scrollIntoView({ behavior, block: 'nearest' });
    } else {
      // Calculé et non mesuré : les jaquettes changent de largeur pendant l'animation
      const rem = parseFloat(getComputedStyle(document.documentElement).fontSize);
      const railStyle = getComputedStyle(rail);
      const step =
        (parseFloat(railStyle.getPropertyValue('--card')) +
          parseFloat(railStyle.getPropertyValue('--card-gap'))) *
        rem;
      rail.scrollTo({ left: Math.max(0, state.selectedIndex - 1) * step, behavior });
    }

    refreshGlyphs();
  }

  function renderEmptyLibrary(rail) {
    const manualTab = state.screen === 'library' && state.activeFilter === 'manual';
    const text = state.searchQuery
      ? `Aucun jeu ne correspond à « ${state.searchQuery} ».`
      : state.screen === 'library' && state.activeFilter === 'favorites'
        ? 'Aucun favori pour le moment. Ouvrez les Options d’un jeu pour l’épingler ici.'
        : manualTab
          ? 'Aucun jeu ajouté pour le moment.'
          : 'Aucun jeu installé trouvé sur ce PC.';
    rail.innerHTML = `
      <div class="empty-box">
        <span>${escapeHtml(text)}</span>
        <button type="button" class="btn-secondary btn-compact" id="btnEmptyAction"><span class="pad-glyph" data-pad-btn="confirm"></span>${
          state.searchQuery ? 'Effacer la recherche' : 'Ajouter un jeu'
        }</button>
      </div>
    `;
    document.getElementById('btnEmptyAction').onclick = () => {
      if (state.searchQuery) clearSearch();
      else openAddGame();
    };
    refreshGlyphs();
  }

  function renderHero(current) {
    const logo = document.getElementById('heroLogo');
    const title = document.getElementById('heroTitle');
    const store = document.getElementById('heroStore');
    const name = current.game.title;
    // Le logo remplace le nom ; dans la bibliothèque le nom reste en texte, sur une ligne
    const logoSrc = state.screen === 'home' ? current.game.logo_data_url : null;

    logo.hidden = !logoSrc;
    title.hidden = Boolean(logoSrc);
    title.textContent = name;
    logo.alt = logoSrc ? name : '';
    if (logoSrc) {
      if (logo.getAttribute('src') !== logoSrc) logo.setAttribute('src', logoSrc);
    } else {
      logo.removeAttribute('src');
    }

    store.textContent = current.game.store_name;
    document.getElementById('heroOverrideTag').hidden = !effectivePresetForGame(current.game.id).hasCustom;
    const starting = state.launching && state.launching.id === current.game.id;
    document.getElementById('btnPlayLabel').textContent = starting ? 'Démarrage…' : 'Jouer';
    document.getElementById('btnPlay').classList.toggle('starting', Boolean(starting));
    document.getElementById('btnGameOptions').style.display = '';
    renderHeroDetails();
    renderHeroUpdate();
  }

  function renderHeroDetails() {
    const current = getVisibleItems()[state.selectedIndex];
    document.getElementById('heroDetails').innerHTML =
      current && current.kind === 'game' ? detailsHtml(current.game) : '';
  }

  function detailsHtml(game) {
    const progress = achievementsOfGame(game.id);
    const played = playedSeconds(game.id);
    const achievements = [
      played >= 60 && `${formatPlayed(played)} de jeu`,
      progress && `${progress.unlocked} succès sur ${progress.total}`
    ]
      .filter(Boolean)
      .map((text) => `<p class="details-sub">${text}</p>`)
      .join('');
    const d = game.details;
    if (!d) return achievements;
    const line = [...(d.genres || []), d.year].filter(Boolean).join(' · ');
    const notices = [
      d.online_interactions && 'Interactions en ligne',
      d.in_game_purchases && 'Achats intégrés'
    ].filter(Boolean);
    const pegi = PEGI_LOGOS[d.pegi]
      ? `<img class="pegi" src="assets/pegi/${PEGI_LOGOS[d.pegi]}" alt="${
          d.pegi === '!' ? 'PEGI, accord parental recommandé' : `PEGI ${d.pegi}`
        }" />`
      : '';
    return `
      <div class="details-top">
        ${pegi}
        <div>
          <strong>${escapeHtml(line)}</strong>
          <span class="details-sub">${escapeHtml(d.developer || d.publisher || '')}</span>
        </div>
      </div>
      ${d.description ? `<p class="details-text">${escapeHtml(d.description)}</p>` : ''}
      ${notices.length ? `<p class="details-sub">${notices.join(' · ')}</p>` : ''}
      ${achievements}
    `;
  }

  // Contenu des cartes affichées : se déplacer dans une grande bibliothèque ne doit pas tout recréer
  let renderedCards = null;

  function renderCards(rail, items) {
    const cards = items.map((item) => [item.game.id, item.game.title, isFavorite(item.game.id), item.cover]);
    const before = renderedCards && renderedCards.cards;
    const sameGames = before && before.length === cards.length && cards.every((card, i) => card[0] === before[i][0]);
    if (!sameGames) {
      rail.innerHTML = items.map(cardHtml).join('');
    } else {
      // Une jaquette qui arrive ne change que sa carte
      cards.forEach((card, i) => {
        if (!card.every((value, k) => value === before[i][k])) rail.children[i].outerHTML = cardHtml(items[i], i);
      });
    }
    renderedCards = { cards, view: shownChoice.view };
    const old = rail.querySelector('.poster.selected');
    const chosen = rail.children[state.selectedIndex];
    if (old && old !== chosen) {
      old.classList.remove('selected');
      old.setAttribute('aria-selected', 'false');
    }
    chosen.classList.add('selected');
    chosen.setAttribute('aria-selected', 'true');
    decorateUpdates();
  }

  function cardHtml(item, idx) {
    const name = item.game.title;
    const picture = item.cover
      ? `<img class="poster-img" src="${escapeHtml(item.cover)}" alt="" loading="lazy" decoding="async" />`
      : `<span class="poster-name">${escapeHtml(name)}</span>`;
    const star = isFavorite(item.game.id)
      ? `<svg class="poster-fav" viewBox="0 0 24 24" fill="currentColor" role="img" aria-label="Favori"><path d="M12 2.6l2.9 5.9 6.5.9-4.7 4.6 1.1 6.5L12 17.4l-5.8 3.1 1.1-6.5L2.6 9.4l6.5-.9z"></path></svg>`
      : '';
    return `<button type="button" class="poster" data-idx="${idx}" role="option" aria-selected="false" tabindex="-1" aria-label="${escapeHtml(name)}">${picture}${star}</button>`;
  }

  // Prochaine carte dans la direction demandée. Gauche/droite bouclent ; haut/bas s'arrêtent aux bords.
  function nextCardIndex(direction, index, count, columns) {
    if (direction === 'right') return (index + 1) % count;
    if (direction === 'left') return (index - 1 + count) % count;
    if (direction === 'up') return index - columns >= 0 ? index - columns : index;
    if (index + columns < count) return index + columns;
    // Dernière ligne incomplète : on y descend quand même, sur sa dernière carte
    const onLastRow = Math.floor(index / columns) === Math.floor((count - 1) / columns);
    return onLastRow ? index : count - 1;
  }

  function moveSelection(direction) {
    previousMove = lastMove;
    lastMove = performance.now();
    if (state.zone === 'header') {
      const count = getHeaderButtons().length;
      if (direction === 'down') state.zone = 'cards';
      else if (direction === 'right') state.headerIndex = (state.headerIndex + 1) % count;
      else if (direction === 'left') state.headerIndex = (state.headerIndex - 1 + count) % count;
      renderHeader();
      return;
    }

    const count = getVisibleItems().length;
    const library = state.screen === 'library';
    const columns = library
      ? getComputedStyle(document.getElementById('gameRail')).gridTemplateColumns.split(' ').length
      : 1;
    if (!library && direction === 'down') {
      changeHomeRow(1);
      return;
    }
    if (!library && direction === 'up' && changeHomeRow(-1)) return;
    // Au-dessus des jaquettes : l'en-tête, sur l'écran actuel
    if (direction === 'up' && (!library || !count || state.selectedIndex < columns)) {
      state.zone = 'header';
      state.headerIndex = library ? 1 : 0;
      renderHeader();
      return;
    }
    if (!count) return;
    const next = nextCardIndex(direction, state.selectedIndex, count, columns);
    if (next === state.selectedIndex) return;
    // Un bouton maintenu s'arrête au bout au lieu de repartir de l'autre côté
    if (isMovingFast() && Math.abs(next - state.selectedIndex) > columns) return;
    state.selectedIndex = next;
    renderStage();
  }

  // L2 / R2 : une page de jaquettes à la fois
  function movePage(delta) {
    const count = getVisibleItems().length;
    if (!count) return;
    state.zone = 'cards';
    const rail = document.getElementById('gameRail');
    let step = 6;
    if (state.screen === 'library') {
      const columns = getComputedStyle(rail).gridTemplateColumns.split(' ').length;
      const card = rail.querySelector('.poster').getBoundingClientRect().height;
      step = columns * Math.max(1, Math.floor(rail.clientHeight / card));
    }
    state.selectedIndex = Math.max(0, Math.min(count - 1, state.selectedIndex + delta * step));
    renderStage();
  }

  // A / ✕ / Entrée : bouton de l'en-tête, ou jeu choisi
  function confirmFocus() {
    if (state.zone === 'header') {
      const btn = getHeaderButtons()[state.headerIndex];
      if (btn && !btn.disabled) btn.click();
      return;
    }
    activatePrimaryAction();
  }

  // B / ○ / Échap : un cran en arrière, jusqu'au menu rapide
  function goBack() {
    if (state.zone === 'header') {
      state.zone = 'cards';
      renderHeader();
    } else if (state.searchQuery) clearSearch();
    else if (state.screen === 'library') showScreen('home');
    else openQuickMenu();
  }

  /* =========================================================
     MENU RAPIDE (BOUTON PS / GUIDE)
     ========================================================= */

  function getQuickItems() {
    const gp = state.globalProfile;
    const isTv = Boolean(state.tvStatus && state.tvStatus.tv_mode_active);
    const { page, resumeTitle, volume } = state.quickMenu;
    if (page === 'power') return getPowerItems(isTv);
    if (page === 'music') return getMusicItems();
    if (page === 'sound') return getSoundItems();
    if (page === 'output') return getOutputItems();
    if (page === 'pad') return getPadItems();
    if (page === 'clips') return getClipItems();
    const items = [];
    if (state.tvStatus && state.tvStatus.pending_crash_recovery) {
      items.push({ label: 'Restaurer', sub: 'Remettre le Bureau en place', run: recoverDesktop });
    }
    if (resumeTitle) {
      items.push(
        { label: 'Reprendre', sub: resumeTitle, run: resumeGame },
        { label: 'Fermer le jeu', sub: resumeTitle, run: () => confirmCloseGame(resumeTitle) }
      );
    }
    items.push(
      { label: 'Accueil', sub: 'Retour aux jeux', run: () => showScreen('home') },
      isTv
        ? { label: 'Bureau', sub: 'Rallumer les écrans', run: toggleTvModeHardware }
        : { label: 'Télé', sub: 'Image et son sur la télé', run: toggleTvModeHardware },
      {
        label: 'Son',
        sub: !volume ? 'Volumes et sortie' : volume.muted ? 'Son coupé' : `${volume.percent} %`,
        ...(volume && {
          level: volume.muted ? 0 : volume.percent,
          adjust: (delta) => changeVolume('change_volume', { delta: delta * VOLUME_STEP })
        }),
        keepOpen: true,
        run: () => showQuickPage('sound')
      },
      ...(state.music.installed
        ? [
            {
              label: 'Musique',
              sub: state.music.now ? state.music.now.title : 'Spotify',
              keepOpen: true,
              run: () => showQuickPage('music')
            }
          ]
        : []),
      ...(resumeTitle || gp.clips_enabled
        ? [
            {
              label: 'Clips',
              sub: resumeTitle && gp.clips_enabled ? `Garder les ${clipLength()}` : 'Vidéos et captures',
              keepOpen: Boolean(resumeTitle),
              run: () => (resumeTitle ? showQuickPage('clips') : openClips())
            }
          ]
        : []),
      ...(state.updates.length
        ? [{ label: 'Mises à jour', sub: updatesSummary(), run: () => openSettings('updates') }]
        : []),
      // Pendant un jeu, la place va à ce qui sert en jouant
      ...(resumeTitle
        ? []
        : [
            {
              label: 'Image',
              sub: `${formatRes(gp.resolution)}, ${formatHz(gp.refresh_hz)}`,
              run: () => openSettings('global', 'resolution')
            }
          ]),
      {
        label: 'Manette',
        sub: state.padBattery
          ? `Batterie ${batteryText(state.padBattery)}`
          : BUTTON_STYLE_LABELS[gp.button_style] || 'Auto',
        keepOpen: true,
        run: () => showQuickPage('pad')
      },
      {
        label: 'Arrêt',
        sub: 'Veille, quitter',
        keepOpen: true,
        run: () => showQuickPage('power')
      }
    );
    return items;
  }

  /* Clips et captures (clips/) */

  function clipLength() {
    const seconds = state.globalProfile.clips_seconds || 60;
    return seconds < 60 ? `${seconds} dernières secondes` : seconds === 60 ? '60 dernières secondes' : `${seconds / 60} dernières minutes`;
  }

  function getClipItems() {
    const { clips_enabled: enabled } = state.globalProfile;
    return [
      enabled
        ? { label: 'Enregistrer le clip', sub: `Les ${clipLength()}`, keepOpen: true, run: saveClip }
        : {
            label: 'Activer les clips',
            sub: 'Pour garder les meilleurs moments',
            run: () => openSettings('global', 'clips')
          },
      { label: 'Prendre une capture', sub: 'Revient au jeu, puis prend l’image', run: takeScreenshot },
      { label: 'Voir mes clips', sub: 'Vidéos et captures', run: openClips }
    ];
  }

  async function saveClip() {
    showToast('Enregistrement du clip…');
    try {
      clipSaved(await invokeBackend('clip_save'));
    } catch (err) {
      showToast(String(err), true);
    }
  }

  async function takeScreenshot() {
    try {
      clipSaved(await invokeBackend('clip_screenshot'));
    } catch (err) {
      showToast(String(err), true);
    }
  }

  function clipSaved(clip) {
    if (!clip) return;
    if (state.clips) state.clips = [clip, ...state.clips.filter((c) => c.id !== clip.id)];
    if (state.settings.mode === 'clips') renderSettings();
    showToast(clip.kind === 'video' ? `Clip enregistré : ${formatDuration(clip.duration_ms / 1000)}.` : 'Capture enregistrée.');
  }

  async function openClips() {
    openSettings('clips');
    try {
      state.clips = (await invokeBackend('clips_list')) || [];
    } catch (err) {
      state.clips = [];
      showToast(String(err), true);
    }
    if (state.settings.mode === 'clips') refreshSettings();
  }

  function formatDuration(seconds) {
    const total = Math.round(seconds || 0);
    return `${Math.floor(total / 60)}:${String(total % 60).padStart(2, '0')}`;
  }

  function formatMoment(unix) {
    return new Date(unix * 1000).toLocaleString('fr-FR', {
      day: 'numeric',
      month: 'long',
      hour: '2-digit',
      minute: '2-digit'
    });
  }

  function getClipSettings() {
    const { clips } = state;
    const part = (label, list) => ({
      label: `${label} (${list.length})`,
      rows: list.map((clip) => ({
        label: clip.game,
        hint: formatMoment(clip.created),
        wide: clip.thumb || '',
        text: clip.kind === 'video' ? formatDuration(clip.duration_ms / 1000) : formatBytes(clip.size),
        run: () => openViewer(clip.id)
      }))
    });
    if (!clips) return [{ label: 'Clips', note: 'Recherche des clips…', rows: [] }];
    const parts = [
      part('Vidéos', clips.filter((c) => c.kind === 'video')),
      part('Captures', clips.filter((c) => c.kind === 'image'))
    ].filter((p) => p.rows.length);
    if (parts.length) return parts;
    return [
      {
        label: 'Clips',
        note: state.globalProfile.clips_enabled
          ? 'Aucun clip pour le moment. En jeu, gardez le bouton Create appuyé une seconde, ou passez par le bouton PS.'
          : 'Aucun clip pour le moment. L’enregistrement est désactivé.',
        rows: [{ label: 'Réglages des clips', run: () => openSettings('global', 'clips') }]
      }
    ];
  }

  function openViewer(id) {
    state.viewer = { id };
    renderViewer();
  }

  function closeViewer() {
    if (!state.viewer) return;
    state.viewer = null;
    const el = document.getElementById('clipViewer');
    el.classList.remove('open');
    el.innerHTML = ''; // arrête la vidéo
  }

  // Les clips de la même sorte, dans l'ordre de la liste
  function viewerClips() {
    const clip = state.clips.find((c) => c.id === state.viewer.id);
    return { clip, list: clip ? state.clips.filter((c) => c.kind === clip.kind) : [] };
  }

  function renderViewer() {
    const { clip } = viewerClips();
    if (!clip) {
      closeViewer();
      return;
    }
    const isVideo = clip.kind === 'video';
    const el = document.getElementById('clipViewer');
    el.innerHTML = `
      ${
        isVideo
          ? `<video src="${escapeHtml(clip.path)}" poster="${escapeHtml(clip.thumb || '')}" autoplay></video>`
          : `<img src="${escapeHtml(clip.path)}" alt="Capture de ${escapeHtml(clip.game)}" />`
      }
      <div class="clip-bar">
        <div class="clip-title"><strong>${escapeHtml(clip.game)}</strong><span>${formatMoment(clip.created)}</span></div>
        ${isVideo ? '<div class="clip-progress"><span class="set-bar"><span></span></span><span class="clip-time"></span></div>' : ''}
        ${padHintsHtml([
          ...(isVideo ? [['confirm', 'Lecture, pause'], ['dpad', 'Reculer, avancer']] : []),
          ['lb rb', 'Précédent, suivant'],
          ['north', 'Ouvrir le dossier'],
          ['west', 'Supprimer'],
          ['cancel', 'Retour']
        ])}
      </div>`;
    el.classList.add('open');
    const video = el.querySelector('video');
    if (video) {
      const total = () => (Number.isFinite(video.duration) ? video.duration : clip.duration_ms / 1000) || 0;
      const show = () => {
        el.querySelector('.set-bar span').style.width = `${total() ? (video.currentTime * 100) / total() : 0}%`;
        el.querySelector('.clip-time').textContent = `${formatDuration(video.currentTime)} / ${formatDuration(total())}`;
      };
      video.ontimeupdate = show;
      video.onloadedmetadata = show;
      video.onerror = () => showToast('Cette vidéo ne peut pas être lue ici. Elle reste dans le dossier Vidéos, Vesper.', true);
      const bar = () => el.classList.toggle('playing', !video.paused);
      video.onplay = bar;
      video.onpause = bar;
      video.onclick = () => viewerAction('confirm');
      show();
    }
    refreshGlyphs();
  }

  function viewerAction(action) {
    const { clip, list } = viewerClips();
    const video = document.querySelector('#clipViewer video');
    if (action === 'cancel') closeViewer();
    else if (action === 'confirm' && video) {
      if (video.paused) video.play().catch(() => {});
      else video.pause();
    } else if ((action === 'left' || action === 'right') && video) {
      video.currentTime = Math.max(0, video.currentTime + (action === 'right' ? 5 : -5));
    } else if (['lb', 'rb', 'lt', 'rt', 'left', 'right'].includes(action)) {
      const next = list[list.indexOf(clip) + (['rb', 'rt', 'right'].includes(action) ? 1 : -1)];
      if (next) openViewer(next.id);
    } else if (action === 'north') {
      invokeBackend('clip_reveal', { id: clip.id }).catch((err) => showToast(String(err), true));
    } else if (action === 'west') {
      if (video) video.pause();
      openConfirmModal({
        title: clip.kind === 'video' ? 'Supprimer ce clip ?' : 'Supprimer cette capture ?',
        message: 'Le fichier va dans la corbeille de Windows.',
        confirmLabel: 'Supprimer',
        onConfirm: () => deleteClip(clip)
      });
    }
  }

  async function deleteClip(clip) {
    closeViewer(); // Windows refuse de supprimer une vidéo en cours de lecture
    try {
      await invokeBackend('clip_delete', { id: clip.id });
      state.clips = state.clips.filter((c) => c.id !== clip.id);
    } catch (err) {
      showToast(String(err), true);
    }
    if (state.settings.mode === 'clips') refreshSettings();
  }

  /* Temps de jeu (play.rs) */

  async function loadPlayTime() {
    try {
      const play = await invokeBackend('play_time');
      if (!play) return;
      state.play = play;
      renderHeroDetails();
      if (state.settings.mode === 'profile') refreshSettings();
    } catch (_) {}
  }

  // Steam compte aussi ce qui est joué sans Vesper : le plus grand des deux est le bon
  function playedSeconds(gameId) {
    const followed = state.play.sessions.reduce((sum, s) => sum + (s.game_id === gameId ? s.seconds : 0), 0);
    return Math.max(followed, state.play.shops[gameId] || 0);
  }

  function formatPlayed(seconds) {
    const minutes = Math.floor(seconds / 60);
    if (minutes < 60) return `${minutes} min`;
    const hours = Math.floor(minutes / 60);
    return hours < 10 && minutes % 60 ? `${hours} h ${String(minutes % 60).padStart(2, '0')}` : `${hours.toLocaleString('fr-FR')} h`;
  }

  function playedThisWeek() {
    const since = Date.now() / 1000 - 7 * 24 * 3600;
    return state.play.sessions.reduce((sum, s) => sum + (s.start >= since ? s.seconds : 0), 0);
  }

  function getPlayTimeRows() {
    const last = new Map();
    state.play.sessions.forEach((s) => last.set(s.game_id, s));
    // Un jeu désinstallé garde son temps de jeu
    const gone = [...last.values()].filter((s) => !state.games.some((g) => g.id === s.game_id));
    return [...state.games, ...gone.map((s) => ({ id: s.game_id, title: s.title }))]
      .map((game) => ({ game, seconds: playedSeconds(game.id) }))
      .filter(({ seconds }) => seconds >= 60)
      .sort((a, b) => b.seconds - a.seconds)
      .map(({ game, seconds }) => {
        const session = last.get(game.id);
        return {
          label: game.title,
          hint: session ? `Dernière partie : ${formatPlayed(session.seconds)}, le ${formatMoment(session.start)}` : '',
          poster: game.cover_data_url || '',
          text: formatPlayed(seconds)
        };
      });
  }

  function getPadItems() {
    return [
      {
        label: state.pointer ? 'Arrêter la souris' : 'Souris à la manette',
        sub: 'Pour les fenêtres des boutiques',
        run: () => setPointer(!state.pointer)
      },
      { label: 'Réglages de la manette', sub: 'Boutons, sons, vibrations', run: () => openSettings('global', 'buttons') }
    ];
  }

  const POINTER_HELP = 'Stick gauche : souris. Croix : clic. Stick droit : défiler. Bouton PS : revenir à Vesper.';

  // Jamais dans un jeu : le mode s'arrête de lui-même quand un jeu ou Vesper passe devant
  async function setPointer(on) {
    try {
      // Afficher la fenêtre qui attend met aussi la souris en marche
      await (on ? invokeBackend('show_launcher') : invokeBackend('set_pointer', { on: false }));
      if (on) showToast(POINTER_HELP);
    } catch (err) {
      showToast(String(err), true);
    }
  }

  /* Son : volume général, sortie, puis chaque application */

  function getSoundItems() {
    const { volume, sound } = state.quickMenu;
    const current = sound && sound.outputs.find((o) => o.current);
    return [
      {
        label: 'Volume général',
        sub: !volume ? 'Indisponible' : volume.muted ? 'Son coupé' : `${volume.percent} %`,
        ...(volume && {
          level: volume.muted ? 0 : volume.percent,
          adjust: (delta) => changeVolume('change_volume', { delta: delta * VOLUME_STEP }),
          confirmLabel: volume.muted ? 'Remettre le son' : 'Couper le son'
        }),
        keepOpen: true,
        run: () => changeVolume('toggle_mute')
      },
      {
        label: 'Sortie',
        sub: current ? current.name : 'Recherche…',
        confirmLabel: 'Changer de sortie',
        keepOpen: true,
        run: () => sound && showQuickPage('output')
      },
      ...((sound && sound.sessions) || []).map((app) => ({
        label: app.name,
        sub: app.muted ? 'Son coupé' : `${app.volume} %`,
        level: app.muted ? 0 : app.volume,
        adjust: (delta) => changeAppSound('sound_app_volume', { id: app.id, delta: delta * VOLUME_STEP }),
        confirmLabel: app.muted ? 'Remettre le son' : 'Couper le son',
        keepOpen: true,
        run: () => changeAppSound('sound_app_mute', { id: app.id })
      }))
    ];
  }

  function getOutputItems() {
    const { sound } = state.quickMenu;
    return sound.outputs.map((output) => ({
      label: output.name,
      sub: output.current ? 'Utilisée en ce moment' : 'Envoyer le son ici',
      keepOpen: true,
      run: () => selectSoundOutput(output)
    }));
  }

  async function loadSound() {
    const menu = state.quickMenu;
    try {
      const sound = await invokeBackend('sound_mixer');
      if (!sound || state.quickMenu !== menu) return;
      menu.sound = sound;
    } catch (err) {
      showToast(String(err), true);
    }
    if (menu.open) renderQuickMenu();
  }

  async function changeAppSound(command, args) {
    const menu = state.quickMenu;
    try {
      const app = await invokeBackend(command, args);
      if (!app || !menu.sound) return;
      menu.sound.sessions = menu.sound.sessions.map((s) => (s.id === app.id ? { ...s, ...app, kind: s.kind } : s));
      if (menu.open) renderQuickMenu();
    } catch (err) {
      // L'application s'est fermée entre-temps
      showToast(String(err), true);
      loadSound();
    }
  }

  async function selectSoundOutput(output) {
    try {
      await invokeBackend('sound_select_output', { id: output.id });
      showToast(`Son envoyé sur ${output.name}.`);
      if (state.quickMenu.open) showQuickPage('sound');
      const volume = await invokeBackend('get_volume');
      state.quickMenu.volume = volume || state.quickMenu.volume;
      if (state.quickMenu.open) renderQuickMenu();
    } catch (err) {
      showToast(String(err), true);
    }
  }

  /* Téléchargements et mises à jour des jeux, suivis en direct (updates.rs) */

  const UPDATE_LABELS = {
    queued: 'En attente',
    downloading: 'Téléchargement',
    paused: 'En pause',
    installing: 'Installation',
    available: 'Mise à jour disponible'
  };
  const isUpdating = (update) => update.state === 'downloading' || update.state === 'installing';

  // Un même jeu peut être connu par deux boutiques : le nom les rapproche
  function gameOfUpdate(update) {
    const title = normalizeText(update.title);
    return (
      state.games.find((g) => g.id === update.game_id) ||
      state.games.find((g) => !isEmulated(g) && normalizeText(g.title) === title) ||
      null
    );
  }

  function updateOfGame(game) {
    return state.updates.find((u) => gameOfUpdate(u) === game) || null;
  }

  function formatBytes(bytes) {
    const units = ['o', 'Ko', 'Mo', 'Go', 'To'];
    let value = bytes;
    let unit = 0;
    while (value >= 1000 && unit < units.length - 1) {
      value /= 1000;
      unit += 1;
    }
    return `${value.toLocaleString('fr-FR', { maximumFractionDigits: value < 10 && unit > 1 ? 1 : 0 })} ${units[unit]}`;
  }

  function remainingTime({ downloaded, total, speed }) {
    if (!speed || !total || downloaded == null || downloaded >= total) return '';
    const minutes = Math.ceil((total - downloaded) / speed / 60);
    if (minutes < 60) return `${minutes} min`;
    return `${Math.floor(minutes / 60)} h ${String(minutes % 60).padStart(2, '0')}`;
  }

  function updateText(update) {
    const percent = update.progress == null ? '' : `${Math.floor(update.progress * 100)} %`;
    const speed = update.state === 'downloading' && update.speed ? `${formatBytes(update.speed)}/s` : '';
    const left = update.state === 'downloading' ? remainingTime(update) : '';
    return [UPDATE_LABELS[update.state], percent, speed, left && `encore ${left}`].filter(Boolean).join(' · ');
  }

  function updatesSummary() {
    const active = state.updates.filter(isUpdating);
    if (!active.length) return plural(state.updates.length, 'jeu').replace(/jeus$/, 'jeux');
    const [first] = active;
    const percent = first.progress == null ? UPDATE_LABELS[first.state] : `${Math.floor(first.progress * 100)} %`;
    return `${first.title} : ${percent}`;
  }

  // Sur la jaquette : une barre pendant le téléchargement, sinon un mot
  function decorateUpdates() {
    document.querySelectorAll('#gameRail .poster-update').forEach((el) => el.remove());
    if (!state.updates.length) return;
    const items = getVisibleItems();
    const cards = document.getElementById('gameRail').children;
    state.updates.forEach((update) => {
      const game = gameOfUpdate(update);
      const index = game ? items.findIndex((item) => item.game === game) : -1;
      if (index < 0 || !cards[index]) return;
      const share = update.progress == null ? null : Math.floor(update.progress * 100);
      const word = share != null && update.state !== 'available' ? `${share} %` : update.state === 'available' ? 'Mise à jour' : UPDATE_LABELS[update.state];
      cards[index].insertAdjacentHTML(
        'beforeend',
        `<span class="poster-update">${escapeHtml(word)}${
          share != null && update.state !== 'available' ? `<i><b style="width:${share}%"></b></i>` : ''
        }</span>`
      );
    });
  }

  function renderHeroUpdate() {
    const current = getVisibleItems()[state.selectedIndex];
    const update = current && updateOfGame(current.game);
    const tag = document.getElementById('heroUpdate');
    tag.hidden = !update;
    tag.textContent = update ? updateText(update) : '';
  }

  function applyUpdates(updates) {
    const before = state.updates;
    state.updates = updates || [];
    const done = before.filter((old) => isUpdating(old) && !state.updates.some((u) => u.game_id === old.game_id));
    done.forEach((old) => showToast(old.new_install ? `${old.title} est installé.` : `${old.title} est à jour.`));
    renderHeader();
    decorateUpdates();
    renderHeroUpdate();
    if (state.quickMenu.open && state.quickMenu.page === 'main') renderQuickMenu();
    if (state.settings.mode === 'updates') renderSettings();
    if (done.some((old) => old.new_install)) refreshLibraryQuietly();
  }

  // Un jeu vient d'être installé : il rejoint la bibliothèque tout seul
  async function refreshLibraryQuietly() {
    try {
      const payload = await invokeBackend('rescan_library');
      if (payload) applyLibrarySettingsUpdate(payload);
    } catch (_) {}
  }

  async function openStoreDownloads(update) {
    const store = state.stores.find((s) => s.id === update.store);
    try {
      await invokeBackend('open_store_downloads', { store: update.store });
      if (state.usingPad) await invokeBackend('set_pointer', { on: true });
      showToast(`Ouverture de ${store ? store.name : 'la boutique'}… ${state.usingPad ? POINTER_HELP : ''}`);
    } catch (err) {
      showToast(String(err), true);
    }
  }

  function getUpdatesSettings() {
    return [
      {
        label: 'Mises à jour',
        note: state.updates.length
          ? 'Vesper lit l’avancement des boutiques. Pour lancer ou arrêter un téléchargement, ouvrez la boutique.'
          : 'Aucun téléchargement en cours. Steam, Epic Games et Riot sont suivis en direct.',
        rows: state.updates.map((update) => {
          const game = gameOfUpdate(update);
          const size = update.total ? formatBytes(update.total) : '';
          return {
            label: update.title,
            hint: [updateText(update), size].filter(Boolean).join(' · '),
            poster: game ? game.cover_data_url || '' : null,
            share: update.state === 'available' ? null : update.progress,
            run: () => openStoreDownloads(update)
          };
        })
      }
    ];
  }

  function getPowerItems(isTv) {
    const screens = isTv ? 'Vos écrans de bureau seront d’abord rallumés. ' : '';
    const game = state.quickMenu.resumeTitle
      ? `${state.quickMenu.resumeTitle} est encore ouvert : enregistrez votre partie avant. `
      : '';
    const power = (action, title, confirmLabel) => () =>
      openConfirmModal({
        title,
        message: `${game}${screens}`.trim() || 'Vous pourrez annuler en restant sur cette page.',
        confirmLabel,
        onConfirm: () => runPowerAction(action)
      });
    return [
      {
        label: 'Mettre en veille',
        sub: 'Le PC se met en veille',
        run: power('sleep', 'Mettre le PC en veille ?', 'Mettre en veille')
      },
      {
        label: 'Éteindre le PC',
        sub: 'Arrêt de Windows',
        run: power('shut_down', 'Éteindre le PC ?', 'Éteindre')
      },
      {
        label: 'Réduire Vesper',
        sub: 'Vesper attend la manette',
        run: minimizeToDesktop
      },
      {
        label: 'Quitter Vesper',
        sub: 'Fermer l’application',
        run: () =>
        openConfirmModal({
          title: 'Quitter Vesper ?',
          message: isTv
            ? 'Vos écrans de bureau seront rallumés avant la fermeture.'
            : 'Le bouton PS / Guide ne pourra plus ouvrir Vesper tant qu’il sera fermé.',
          confirmLabel: 'Quitter',
          onConfirm: quitVesper
        })
      }
    ];
  }

  function showQuickPage(page) {
    state.quickMenu.page = page;
    state.quickMenu.index = page === 'music' && state.music.now ? 1 : 0;
    renderQuickMenu();
    syncMusicProgressTicker();
    if (page === 'music') refreshMusic();
    if (page === 'sound') loadSound();
  }

  async function runPowerAction(action) {
    if (!hasTauri) {
      showToast('Action simulée (aperçu)');
      return;
    }
    setBusy(action === 'sleep' ? 'Mise en veille…' : 'Arrêt du PC…');
    try {
      await invokeBackend('power_action', { action });
    } catch (err) {
      showToast(String(err), true);
    } finally {
      setBusy(null);
    }
  }

  const VOLUME_STEP = 5;

  async function changeVolume(command, args) {
    try {
      const volume = await invokeBackend(command, args);
      state.quickMenu.volume = volume || null;
    } catch (err) {
      showToast(String(err), true);
    }
    if (state.quickMenu.open) renderQuickMenu();
  }

  function confirmCloseGame(title, force) {
    openConfirmModal({
      title: force ? `${title} est toujours ouvert` : `Fermer ${title} ?`,
      message: force
        ? 'Il attend peut-être une réponse de votre part : annulez puis choisissez Reprendre pour le voir. Forcer la fermeture fait perdre ce qui n’est pas enregistré.'
        : 'Enregistrez votre partie avant : ce qui ne l’est pas peut être perdu.',
      confirmLabel: force ? 'Forcer la fermeture' : 'Fermer le jeu',
      onConfirm: async () => {
        if (!hasTauri) {
          showToast('Fermeture simulée (aperçu)');
          return;
        }
        setBusy(`Fermeture de ${title}…`);
        let closed = true;
        try {
          closed = await invokeBackend('close_game', { force: Boolean(force) });
        } catch (err) {
          showToast(String(err), true);
        } finally {
          setBusy(null);
        }
        if (!closed) confirmCloseGame(title, true);
      }
    });
  }

  async function recoverDesktop() {
    if (!hasTauri || state.busyMessage) return;
    setBusy('Retour au Bureau…');
    try {
      state.tvStatus = await invokeBackend('restore_desktop_now');
      state.zone = 'cards';
      renderStage();
      showToast('État du bureau restauré.');
    } catch (err) {
      showToast(String(err), true);
    } finally {
      setBusy(null);
    }
  }

  async function openQuickMenu() {
    state.quickMenu = { open: true, page: 'main', index: 0, resumeTitle: null, volume: null };
    renderQuickMenu();
    document.getElementById('quickMenu').classList.add('open');
    if (!hasTauri) return;
    const menu = state.quickMenu;
    refreshBattery();
    refreshMusic();
    // Chaque réponse arrive quand elle peut, sans déplacer un choix déjà fait
    const fill = async (command, apply) => {
      try {
        const answer = await invokeBackend(command);
        if (!answer || state.quickMenu !== menu) return;
        apply(answer);
        if (menu.open) renderQuickMenu();
      } catch (_) {}
    };
    fill('get_volume', (volume) => {
      menu.volume = volume;
    });
    fill('game_screen_rate', (hz) => {
      showToast(
        `Ce jeu a fait passer la télé à ${hz} Hz : choisissez « Fenêtré plein écran » dans ses réglages vidéo.`,
        true
      );
    });
    fill('resumable_game', (title) => {
      const item = menu.page === 'main' && menu.index > 0 ? getQuickItems()[menu.index] : null;
      menu.resumeTitle = title;
      if (item) menu.index = getQuickItems().findIndex((i) => i.label === item.label);
    });
  }

  function closeQuickMenu() {
    state.quickMenu.open = false;
    document.getElementById('quickMenu').classList.remove('open');
    syncMusicProgressTicker();
  }

  function renderQuickMenu() {
    const items = getQuickItems();
    const isMusic = state.quickMenu.page === 'music';
    // La musique change toute seule : le nombre de choix aussi
    state.quickMenu.index = Math.min(state.quickMenu.index, items.length - 1);
    const panel = document.querySelector('#quickMenu .quick-panel');
    if (panel) {
      panel.classList.toggle('quick-music', isMusic);
      const art = isMusic && state.music.now && state.music.now.art ? `url("${state.music.now.art}")` : 'none';
      panel.style.setProperty('--music-art', art);
    }
    document.getElementById('quickMenuTop').innerHTML = isMusic ? nowPlayingHtml() : '';
    document.getElementById('quickMenuItems').innerHTML = items
      .map((item, idx) => {
        const level =
          item.level === undefined ? '' : `<span class="quick-level"><i style="width:${item.level}%"></i></span>`;
        const icon = item.icon ? `<span class="quick-icon">${item.icon}</span>` : '';
        const cls = [
          'quick-item',
          idx === state.quickMenu.index ? 'focused-row' : '',
          item.transport ? 'quick-transport' : '',
          item.primary ? 'quick-primary' : ''
        ]
          .filter(Boolean)
          .join(' ');
        return `<button type="button" class="${cls}" data-quick="${idx}">${icon}<span class="quick-label">${escapeHtml(item.label)}</span><small>${escapeHtml(item.sub)}</small>${level}</button>`;
      })
      .join('');
    const current = items[state.quickMenu.index];
    document.getElementById('quickMenuHints').innerHTML = `${
      current && current.adjust ? '<span>Haut et bas pour régler</span>' : ''
    }${padHintsHtml([
      ['confirm', (current && current.confirmLabel) || 'Choisir'],
      ['cancel', state.quickMenu.page === 'main' ? 'Fermer' : 'Retour']
    ])}`;
    refreshGlyphs();
    syncMusicProgressTicker();
  }

  // Directions dans le menu rapide, à la manette comme au clavier
  function quickMenuDirection(direction) {
    const item = getQuickItems()[state.quickMenu.index];
    const vertical = direction === 'up' || direction === 'down';
    if (vertical && item && item.adjust) item.adjust(direction === 'up' ? 1 : -1);
    else moveQuickMenu(direction === 'left' || direction === 'up' ? -1 : 1);
  }

  function quickMenuBack() {
    const { page } = state.quickMenu;
    if (page === 'main') closeQuickMenu();
    else showQuickPage(page === 'output' ? 'sound' : 'main');
  }

  function moveQuickMenu(delta) {
    const count = getQuickItems().length;
    state.quickMenu.index = (state.quickMenu.index + delta + count) % count;
    renderQuickMenu();
  }

  function runQuickItem(index) {
    const item = getQuickItems()[index];
    if (!item) return;
    if (item.keepOpen) state.quickMenu.index = index;
    else closeQuickMenu();
    item.run();
  }

  // Bouton PS : ouvre le menu, ou le referme en rendant la main au jeu en cours
  function toggleQuickMenu() {
    if (state.quickMenu.open) {
      const resume = Boolean(state.quickMenu.resumeTitle);
      closeQuickMenu();
      if (resume) resumeGame();
      return;
    }
    if (
      state.launchModeModal.open ||
      state.confirmModal.open ||
      state.libraryModal.open ||
      state.setupOpen
    ) {
      return;
    }
    closeKeyboard();
    closeSettings();
    openQuickMenu();
  }

  async function resumeGame() {
    try {
      await invokeBackend('resume_game');
    } catch (err) {
      showToast(String(err), true);
    }
  }

  async function quitVesper() {
    if (!hasTauri) {
      showToast('Fermeture simulée (aperçu)');
      return;
    }
    try {
      await invokeBackend('quit_vesper');
    } catch (err) {
      showToast(String(err), true);
    }
  }

  function setSearchQuery(query) {
    state.searchQuery = query.trim();
    state.selectedIndex = 0;
    renderStage();
  }

  function clearSearch() {
    const input = document.getElementById('librarySearch');
    input.value = '';
    input.blur();
    setSearchQuery('');
  }

  function escapeHtml(str) {
    return String(str)
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;')
      .replace(/'/g, '&#39;');
  }

  async function executeLaunchGame(g, targetMode) {
    if (!g) return;
    if (!hasTauri) {
      if (targetMode === 'tv') {
        state.tvStatus.tv_mode_active = true;
        renderStage();
      }
      const where = targetMode === 'tv' || state.tvStatus.tv_mode_active ? 'sur la Télé' : 'sur le Bureau';
      showToast(`Aperçu navigateur : lancement simulé de ${g.title} ${where}`);
      return;
    }
    // Un appui de trop ne relance pas le jeu pendant qu'il démarre
    if (state.launching && (state.launching.pending || state.launching.id === g.id)) return;
    const launching = { id: g.id, pending: true, message: null, focus: 0 };
    state.launching = launching;
    renderLaunchScreen();
    renderStage();

    try {
      const updatedLib = await invokeBackend('launch_installed_game', {
        gameId: g.id,
        targetMode: targetMode || null
      });
      launching.pending = false;
      if (updatedLib && Array.isArray(updatedLib.games)) {
        state.games = updatedLib.games;
        state.selectedIndex = 0;
        state.homeRowId = null;
        renderStage();
      }
    } catch (err) {
      if (state.launching === launching) closeLaunchScreen();
      showToast(String(err), true);
    }
  }

  /* Écran de lancement : du bouton Jouer jusqu'au jeu affiché */

  const LAUNCH_CHOICES = [
    { label: 'Afficher ce qui attend', run: showLauncher },
    { label: 'Revenir à Vesper', run: leaveLaunch }
  ];

  function renderLaunchScreen() {
    const { launching } = state;
    const screen = document.getElementById('launchScreen');
    const game = launching && state.games.find((g) => g.id === launching.id);
    screen.classList.toggle('open', Boolean(game));
    screen.setAttribute('aria-hidden', String(!game));
    if (!game) return;
    const image = game.hero_data_url || game.cover_data_url;
    const choices = launching.message
      ? `<div class="launch-choices">${LAUNCH_CHOICES.map(
          ({ label }, idx) =>
            `<button type="button" class="btn-secondary ${idx === launching.focus ? 'focused-row' : ''}" data-launch="${idx}">${label}</button>`
        ).join('')}</div>`
      : '';
    screen.innerHTML = `
      ${image ? `<img class="launch-image" src="${escapeHtml(image)}" alt="" />` : ''}
      <div class="launch-content">
        ${
          game.logo_data_url
            ? `<img class="launch-logo" src="${escapeHtml(game.logo_data_url)}" alt="${escapeHtml(game.title)}" />`
            : `<h2>${escapeHtml(game.title)}</h2>`
        }
        <p class="launch-state"><span class="busy-spinner" aria-hidden="true"></span>Démarrage…</p>
        ${launching.message ? `<p class="launch-message">${escapeHtml(launching.message)}</p>` : ''}
        ${choices}
      </div>
      <div class="launch-hints">${padHintsHtml(
        launching.message ? [['confirm', 'Choisir'], ['cancel', 'Revenir à Vesper']] : [['cancel', 'Revenir à Vesper']]
      )}</div>`;
    refreshGlyphs();
  }

  function closeLaunchScreen() {
    if (!state.launching) return;
    state.launching = null;
    renderLaunchScreen();
    renderStage();
  }

  // Le jeu continue de démarrer, mais ne passera plus devant tout seul
  function leaveLaunch() {
    if (!state.launching) return;
    invokeBackend('leave_launch').catch(() => {});
    closeLaunchScreen();
  }

  async function showLauncher() {
    try {
      await invokeBackend('show_launcher');
      showToast(POINTER_HELP);
    } catch (err) {
      showToast(String(err), true);
    }
  }

  function launchScreenAction(action) {
    const { launching } = state;
    if (action === 'cancel') leaveLaunch();
    else if (!launching.message) return;
    else if (action === 'confirm') LAUNCH_CHOICES[launching.focus].run();
    else if (['left', 'right', 'up', 'down'].includes(action)) {
      launching.focus = 1 - launching.focus;
      renderLaunchScreen();
    }
  }

  function applyLaunchState({ game_id: id, state: step, message }) {
    const { launching } = state;
    if (!launching || launching.id !== id) return;
    if (step === 'front' || step === 'ended' || step === 'failed') {
      closeLaunchScreen();
      if (message) showToast(message, true);
    } else if (step !== 'starting') {
      if (!launching.message) launching.focus = 0;
      launching.message = message;
      renderLaunchScreen();
    }
  }

  function openLaunchModeModal(kind, game) {
    state.launchModeModal = {
      open: true,
      kind,
      game: game || null,
      focusIndex: 0
    };
    renderLaunchModeModal();
    document.getElementById('launchModeModal').classList.add('open');
  }

  function closeLaunchModeModal() {
    state.launchModeModal.open = false;
    state.launchModeModal.kind = null;
    state.launchModeModal.game = null;
    document.getElementById('launchModeModal').classList.remove('open');
  }

  async function confirmLaunchModeChoice(mode) {
    const { kind, game } = state.launchModeModal;
    closeLaunchModeModal();
    if (kind === 'game' && game) {
      await executeLaunchGame(game, mode);
    }
  }

  function renderLaunchModeModal() {
    const body = document.getElementById('launchModeModalBody');
    const lm = state.launchModeModal;
    const gp = state.globalProfile;
    const disp = findDisplay(gp.target_display);
    const dispName = disp ? disp.label.split(' — ')[0] : 'Télé';
    const title = `Lancer « ${lm.game ? lm.game.title : ''} »`;
    const sub = 'Vous êtes actuellement sur le Bureau. Où voulez-vous jouer\u00a0?';
    const tvDesc = `${dispName} · ${effectivePresetForGame(lm.game.id).text}`;

    body.innerHTML = `
      <div>
        <h2 class="setup-title" style="margin-top: 0;">${escapeHtml(title)}</h2>
        <p class="setup-sub">${escapeHtml(sub)}</p>
      </div>
      <div class="setup-options">
        <button type="button" class="setup-choice ${lm.focusIndex === 0 ? 'focused-row' : ''}" id="btnLaunchChoiceTv">
          <div>
            <div style="font-weight: 600; font-size: 0.96rem;">Lancer sur la Télé</div>
            <div style="font-size: 0.78rem; color: var(--ink-muted); margin-top: 0.15rem;">${escapeHtml(tvDesc)}</div>
          </div>
          <span class="setup-badge ok">Télé</span>
        </button>
        <button type="button" class="setup-choice ${lm.focusIndex === 1 ? 'focused-row' : ''}" id="btnLaunchChoiceDesktop">
          <div>
            <div style="font-weight: 600; font-size: 0.96rem;">Lancer sur le Bureau</div>
            <div style="font-size: 0.78rem; color: var(--ink-muted); margin-top: 0.15rem;">Conserve vos écrans et votre sortie audio actuels</div>
          </div>
          <span class="setup-badge">Bureau</span>
        </button>
      </div>
      <div class="modal-footer" style="margin-top: 1rem;">
        ${padHintsHtml([['confirm', 'Valider'], ['cancel', 'Annuler']])}
        <div class="modal-footer-actions">
          <button type="button" class="btn-secondary btn-compact" id="btnLaunchChoiceCancel">Annuler</button>
        </div>
      </div>
    `;

    document.getElementById('btnLaunchChoiceTv').onclick = () => confirmLaunchModeChoice('tv');
    document.getElementById('btnLaunchChoiceDesktop').onclick = () => confirmLaunchModeChoice('desktop');
    document.getElementById('btnLaunchChoiceCancel').onclick = closeLaunchModeModal;
    refreshGlyphs();
  }

  async function activatePrimaryAction() {
    if (state.busyMessage) return;
    const items = getVisibleItems();
    const current = items[state.selectedIndex];
    if (!current) {
      const emptyAction = document.getElementById('btnEmptyAction');
      if (emptyAction) emptyAction.click();
      return;
    }

    const g = current.game;
    if (state.tvStatus && state.tvStatus.tv_mode_active) {
      await executeLaunchGame(g, null);
      return;
    }

    const modePref = state.globalProfile.desktop_launch_mode || 'ask';
    if (modePref === 'tv' || modePref === 'desktop') {
      await executeLaunchGame(g, modePref);
    } else {
      openLaunchModeModal('game', g);
    }
  }

  /* =========================================================
     ÉCRANS, SON ET MANETTES DÉTECTÉS
     ========================================================= */

  function applyHardware(hardware) {
    if (!hardware) return;
    if (Array.isArray(hardware.displays) && hardware.displays.length) {
      state.hardware.displays = hardware.displays;
    }
    if (Array.isArray(hardware.audio_outputs) && hardware.audio_outputs.length) {
      state.hardware.audio_outputs = hardware.audio_outputs;
    }
    state.hardware.xinput_controllers = hardware.xinput_controllers || 0;
  }

  let hardwareRequest = 0;

  // Voit un écran ou une sortie audio branché(e) depuis l'ouverture de Vesper
  async function refreshHardware() {
    if (!hasTauri) return;
    const request = ++hardwareRequest;
    try {
      const hardware = await invokeBackend('refresh_hardware');
      if (request !== hardwareRequest) return;
      const before = JSON.stringify(state.hardware);
      const focusedChoice = state.setupOpen ? getSetupStepChoices()[state.setupFocusIndex] : null;
      applyHardware(hardware);
      if (JSON.stringify(state.hardware) === before) return;

      renderHeader();
      if (state.settings.mode === 'global') refreshSettings();
      if (state.setupOpen) {
        // La liste a pu changer d'ordre : le même choix reste sélectionné
        const idx = focusedChoice
          ? getSetupStepChoices().findIndex((c) => c.title === focusedChoice.title)
          : -1;
        if (idx >= 0) state.setupFocusIndex = idx;
        renderSetupWizard();
      }
    } catch (err) {
      showToast(String(err), true);
    }
  }

  /* =========================================================
     RÉGLAGES, OPTIONS D'UN JEU ET PROFIL (PLEIN ÉCRAN)
     Catégories à gauche, réglages à droite, choix dans un panneau
     ========================================================= */

  const AFTER_CLOSE_OPTIONS = [
    { value: 'vesper_tv', label: 'Revenir à Vesper sur la télé' },
    { value: 'restore_desktop', label: 'Revenir au Bureau' }
  ];
  const DESKTOP_LAUNCH_OPTIONS = [
    { value: 'ask', label: 'Demander à chaque fois' },
    { value: 'tv', label: 'Toujours sur la télé' },
    { value: 'desktop', label: 'Toujours sur le Bureau' }
  ];
  const DESK_SCREENS_OPTIONS = [
    { value: 'tv_only', label: 'Éteints', sub: 'Seule la télé reste allumée' },
    { value: 'tv_primary', label: 'Allumés', sub: 'La télé devient l’écran principal' },
    { value: 'extend', label: 'Inchangés', sub: 'La télé s’ajoute aux écrans du bureau' }
  ];
  const HDR_OPTIONS = [
    { value: 'on', label: 'Activé' },
    { value: 'off', label: 'Désactivé' },
    { value: 'keep', label: 'Ne pas modifier' }
  ];
  const ARTWORK_KINDS = {
    poster: { list: 'grids', cols: 3, max: 24 },
    hero: { list: 'heroes', cols: 1, max: 12 },
    logo: { list: 'logos', cols: 2, max: 16 },
    avatar: { cols: 4 }
  };
  const EMPTY_OVERRIDE = {
    resolution: null,
    refresh_hz: null,
    hdr_mode: null,
    audio_device_id: null,
    vrr_fullscreen_hint: null
  };

  const resolutionOptions = () => availableResolutions().map((r) => ({ value: r, label: formatRes(r) }));
  const audioOptions = () =>
    ['tv_auto', 'keep', ...state.hardware.audio_outputs.map((a) => a.id)].map((id) => ({
      value: id,
      label: findAudioName(id)
    }));

  function displayOptions() {
    const current = findDisplay(state.globalProfile.target_display);
    const list = state.hardware.displays.slice();
    if (current && current.is_missing) list.unshift(current);
    return list.map((d) => ({
      value: d.id,
      label: d.label,
      sub: d.is_missing ? null : `${d.current_width}×${d.current_height}, ${d.current_hz} Hz`
    }));
  }

  function getGlobalSettings() {
    const gp = state.globalProfile;
    const display = findDisplay(gp.target_display);
    const setting = (key, rest) => ({
      value: gp[key],
      set: (value) => {
        gp[key] = value;
      },
      ...rest
    });
    const found = state.watchedCandidates.count;
    const hidden = getHiddenGames().length;
    return [
      {
        label: 'Télé',
        note: 'Utilisé quand Vesper passe sur la télé. Chaque jeu peut avoir ses propres réglages.',
        rows: [
          {
            id: 'display',
            label: 'Écran de la télé',
            value: display && display.id,
            options: displayOptions(),
            set: (id) => {
              const d = state.hardware.displays.find((x) => x.id === id);
              if (!d) return; // télé débranchée : garder son nom
              gp.target_display = id;
              gp.target_display_name = d.name;
            }
          },
          setting('multi_monitor_mode', { label: 'Écrans du bureau pendant le jeu', options: DESK_SCREENS_OPTIONS }),
          setting('audio_device_id', { id: 'audio', label: 'Sortie du son', options: audioOptions() }),
          setting('resolution', { id: 'resolution', label: 'Résolution', options: resolutionOptions() }),
          setting('refresh_hz', {
            label: 'Fréquence',
            options: availableRefreshRates().map((hz) => ({ value: hz, label: hz ? `${hz} Hz` : 'Celle de la télé' }))
          }),
          setting('hdr_mode', { label: 'HDR', options: HDR_OPTIONS }),
          setting('dpi_scale', {
            label: 'Taille du texte de Windows',
            options: DPI_OPTIONS.map((v) => ({ value: v, label: v ? `${v} %` : 'Ne pas modifier' }))
          }),
          {
            label: 'Refaire la configuration de la télé',
            run: () => {
              closeSettings();
              openSetupWizard();
            }
          }
        ]
      },
      {
        label: 'Manette et raccourcis',
        rows: [
          setting('button_style', {
            id: 'buttons',
            label: 'Boutons affichés',
            options: BUTTON_STYLE_MODES.map((v) => ({ value: v, label: BUTTON_STYLE_LABELS[v] }))
          }),
          setting('guide_wake_enabled', {
            label: 'Ouvrir Vesper avec la manette',
            hint: 'Bouton PS ou Guide, ou L1 + R1 + Menu, quand Vesper est en veille',
            toggle: true
          }),
          setting('menu_sounds', { label: 'Sons des menus', toggle: true }),
          setting('menu_vibrations', {
            label: 'Vibrations dans les menus',
            hint: 'Seulement dans Vesper : les jeux gardent leurs propres vibrations',
            toggle: true
          }),
          setting('global_hotkeys_enabled', {
            label: 'Raccourcis clavier',
            hint:
              gp.global_hotkeys_enabled && state.hotkeyWarning
                ? state.hotkeyWarning
                : 'Ctrl + Alt + T pour la télé, Ctrl + Alt + B pour le Bureau',
            toggle: true
          })
        ]
      },
      {
        label: 'Lancement',
        rows: [
          setting('desktop_launch_mode', {
            label: 'Jeu lancé depuis le Bureau',
            value: gp.desktop_launch_mode || 'ask',
            options: DESKTOP_LAUNCH_OPTIONS
          }),
          setting('after_game_close', { label: 'Quand un jeu se ferme', options: AFTER_CLOSE_OPTIONS }),
          setting('start_with_windows', {
            label: 'Démarrer avec Windows',
            hint: 'Vesper reste en veille près de l’horloge',
            toggle: true
          }),
          { label: 'Activer ou quitter le plein écran', hint: 'Aussi avec la touche F11', run: toggleFullscreenWindow }
        ]
      },
      {
        label: 'Clips',
        note: state.clipStatus && !state.clipStatus.available ? state.clipStatus.message : '',
        rows: [
          setting('clips_enabled', {
            id: 'clips',
            label: 'Garder les derniers instants de jeu',
            hint: 'Tout l’écran du jeu, en mémoire : rien n’est écrit tant que vous n’enregistrez pas de clip',
            toggle: true
          }),
          setting('clips_seconds', {
            label: 'Durée d’un clip',
            options: [30, 60, 120, 300].map((v) => ({ value: v, label: v < 60 ? `${v} s` : `${v / 60} min` }))
          }),
          setting('clips_height', {
            label: 'Qualité',
            options: [
              { value: 1080, label: '1080p' },
              { value: 1440, label: '1440p' },
              { value: 2160, label: '4K' }
            ]
          }),
          { label: 'Voir mes clips', hint: 'En jeu : bouton Create gardé appuyé une seconde, ou bouton PS puis Clips', run: openClips }
        ]
      },
      {
        label: 'Émulation',
        note: 'Vos jeux de consoles, lancés avec les émulateurs de ce PC.',
        rows: getEmulationRows()
      },
      {
        label: 'Bibliothèque',
        rows: [
          {
            label: 'Actualiser les jeux et les images',
            run: () => {
              closeSettings();
              rescanAllStores();
            }
          },
          {
            label: 'Ajouter des jeux',
            hint: found
              ? `${found} trouvé${found > 1 ? 's' : ''} dans vos dossiers surveillés`
              : 'Un jeu sans launcher, ou tout un dossier',
            run: () => {
              closeSettings();
              openAddGame();
            }
          },
          {
            label: 'Jeux masqués',
            text: hidden ? String(hidden) : 'Aucun',
            run: () => {
              closeSettings();
              openLibraryModal('hidden', null);
            }
          },
          {
            id: 'sgdb',
            label: 'Clé SteamGridDB',
            hint: 'Pour les titres dessinés, les jaquettes manquantes et le choix des images',
            text: gp.steamgriddb_api_key ? 'Enregistrée' : 'Aucune',
            input: {
              secret: true,
              current: gp.steamgriddb_api_key || '',
              note: 'Clé gratuite sur steamgriddb.com, dans Preferences puis API. Elle reste sur ce PC. Laissez vide pour l’effacer.',
              save: saveSgdbKey
            }
          }
        ]
      }
    ];
  }

  async function saveSgdbKey(key) {
    await invokeBackend('save_steamgriddb_key', { apiKey: key });
    state.globalProfile.steamgriddb_api_key = key || null;
    showToast(key ? 'Clé enregistrée. Recherche des titres et des images…' : 'Clé effacée.');
  }

  function getGameSettings(game) {
    const gp = state.globalProfile;
    const ov = state.gameOverrides[game.id] || {};
    const progress = achievementsOfGame(game.id);
    const setting = (key, label, options, byDefault) => ({
      label,
      value: ov[key] == null ? null : ov[key],
      options: [{ value: null, label: 'Comme dans Réglages', sub: byDefault }, ...options],
      set: (value) => {
        state.gameOverrides[game.id] = { ...EMPTY_OVERRIDE, ...ov, [key]: value };
      }
    });

    const display = [
      setting('resolution', 'Résolution', resolutionOptions(), formatRes(gp.resolution)),
      setting(
        'refresh_hz',
        'Fréquence',
        availableRefreshRates()
          .filter((hz) => hz > 0)
          .map((hz) => ({ value: hz, label: `${hz} Hz` })),
        gp.refresh_hz ? `${gp.refresh_hz} Hz` : 'Celle de la télé'
      ),
      setting('hdr_mode', 'HDR', HDR_OPTIONS, (HDR_OPTIONS.find((o) => o.value === gp.hdr_mode) || HDR_OPTIONS[2]).label),
      setting('audio_device_id', 'Sortie du son', audioOptions(), findAudioName(gp.audio_device_id))
    ];
    if (effectivePresetForGame(game.id).hasCustom) {
      display.push({
        label: 'Tout remettre comme dans Réglages',
        run: () =>
          changeSetting(() => {
            delete state.gameOverrides[game.id];
          })
      });
    }

    const images = gp.steamgriddb_api_key
      ? [
          { label: 'Changer la jaquette', artwork: 'poster' },
          { label: 'Changer le fond d’écran', artwork: 'hero' },
          { label: 'Changer le titre dessiné', artwork: 'logo' }
        ]
      : [
          {
            label: 'Choisir d’autres images',
            hint: 'Demande une clé SteamGridDB gratuite',
            run: () => openSettings('global', 'sgdb')
          }
        ];
    images.push({
      label: 'Revenir aux images automatiques',
      hint: 'Images officielles, mises à jour avec les événements du jeu',
      run: () => resetArtwork(game)
    });

    const library = [
      {
        label: 'Favori',
        toggle: true,
        value: isFavorite(game.id),
        run: () => setGameFavorite(game, !isFavorite(game.id))
      }
    ];
    if (isEmulated(game)) {
      const { settings: emu, found } = state.emulation;
      const system = game.store_id.slice(4);
      const options = found.emulators
        .filter((e) => e.systems.includes(system))
        .map((e) => ({ value: e.path, label: e.name, sub: e.path }));
      const usual = emu.emulators[system] || '';
      const usualName = (options.find((o) => o.value === usual) || { label: usual.split('\\').pop() }).label;
      library.push({
        label: 'Émulateur',
        value: (emu.per_game || {})[game.id] || '',
        options: [{ value: '', label: 'Comme dans Réglages', sub: usualName }, ...options],
        choose: (path) =>
          saveEmulation((s) => {
            s.per_game = s.per_game || {};
            if (path) s.per_game[game.id] = path;
            else delete s.per_game[game.id];
          })
      });
    }
    if (game.store_id !== 'manual') {
      library.push({
        label: 'Nom affiché',
        hint: 'Sert aussi à chercher les images',
        text: game.title,
        input: {
          current: game.title,
          maxLength: 100,
          note: 'Laissez vide pour revenir au nom d’origine. Les fichiers du jeu ne changent pas.',
          save: async (title) => {
            if (title === game.title) return;
            applyLibrarySettingsUpdate(await invokeBackend('set_game_title', { gameId: game.id, title }));
            showToast(title ? 'Nom enregistré. Recherche des images…' : 'Nom d’origine rétabli.');
          }
        }
      });
    } else {
      library.push({
        label: 'Modifier ce jeu',
        hint: 'Nom, emplacement, arguments ou jaquette',
        run: () => {
          closeSettings();
          openLibraryModal('form', game.id);
        }
      });
    }
    library.push({
      label: 'Masquer ce jeu',
      hint: 'Il se retrouve dans Réglages, Bibliothèque, Jeux masqués',
      run: () => hideGameFromVesper(game)
    });
    if (game.store_id === 'manual') {
      library.push({
        label: 'Retirer de Vesper',
        hint: 'Aucun fichier n’est supprimé du disque',
        danger: true,
        run: () => openRemoveManualConfirm(game)
      });
    }

    return [
      {
        label: 'Image et son',
        note: 'Appliqué à Windows avant le lancement de ce jeu. Les réglages du jeu ne changent pas.',
        rows: display
      },
      { label: 'Images du jeu', rows: images },
      { label: 'Bibliothèque', rows: library },
      ...(progress
        ? [{ label: 'Succès', rows: [{ label: 'Voir les succès', progress, run: () => openAchievements(progress) }] }]
        : [])
    ];
  }

  async function resetArtwork(game) {
    try {
      await invokeBackend('reset_game_artwork', { gameId: game.id });
      showToast(`Recherche des images officielles de ${game.title}…`);
    } catch (err) {
      showToast(String(err), true);
    }
  }

  /* Profil et succès */

  const plural = (n, word) => `${n.toLocaleString('fr-FR')} ${word}${n > 1 ? 's' : ''}`;

  function formatUnlockDate(unix) {
    if (!unix) return 'Débloqué';
    return new Date(unix * 1000).toLocaleDateString('fr-FR', { day: 'numeric', month: 'short', year: 'numeric' });
  }

  let achievementsRequest = 0;

  // D'abord ce qui est sur le PC, puis ce qui vient d'internet
  async function loadAchievements() {
    if (!hasTauri) return;
    const request = ++achievementsRequest;
    try {
      for (const online of [false, true]) {
        const overview = await invokeBackend('achievements_overview', { online });
        if (request !== achievementsRequest) return;
        state.achievements = overview;
        renderHeroDetails();
        if (state.settings.mode === 'profile') refreshSettings();
      }
    } catch (err) {
      if (state.settings.mode === 'profile') showToast(String(err), true);
    }
  }

  function achievementsOfGame(gameId) {
    const list = (state.achievements && state.achievements.games) || [];
    return list.find((g) => g.library_id === gameId) || null;
  }

  function achievementGameRow(progress) {
    const game = state.games.find((g) => g.id === progress.library_id);
    return {
      label: progress.title,
      hint: progress.source,
      poster: (game && game.cover_data_url) || progress.image || '',
      progress,
      run: () => openAchievements(progress)
    };
  }

  function getProfileSettings() {
    const data = state.achievements;
    const games = data ? data.games : [];
    const loading = data ? '' : 'Recherche des succès…';
    return [
      {
        label: 'Derniers succès',
        note: loading || (data.recent.length ? '' : 'Vos prochains succès apparaîtront ici.'),
        rows: (data ? data.recent : []).map((a) => ({
          label: a.title,
          hint: [a.game_title, a.description].filter(Boolean).join(' · '),
          icon: a.icon || '',
          text: formatUnlockDate(a.unlocked_at),
          run: () => {
            const progress = games.find((g) => g.key === a.game_key);
            if (progress) openAchievements(progress);
          }
        }))
      },
      {
        label: 'Succès par jeu',
        note: loading || (games.length ? '' : 'Aucun succès trouvé. Les comptes pris en charge sont dans Comptes.'),
        rows: games.map(achievementGameRow)
      },
      {
        label: 'Temps de jeu',
        note: getPlayTimeRows().length
          ? 'Jeux lancés depuis Vesper. Pour Steam, le total est celui de Steam.'
          : 'Le temps passé dans les jeux lancés depuis Vesper apparaîtra ici.',
        rows: getPlayTimeRows()
      },
      { label: 'Comptes', rows: getAccountRows() },
      {
        label: 'Image et nom',
        note: 'Ce profil reste sur ce PC.',
        rows: [
          {
            id: 'avatar',
            label: 'Image de profil',
            hint: 'Un dessin ou la jaquette d’un de vos jeux',
            artwork: 'avatar',
            images: avatarChoices,
            choose: (image) => {
              state.profile.avatar = image.value;
              saveProfile();
              renderHeader();
              if (state.settings.mode) renderSettings();
            }
          },
          {
            label: 'Nom',
            text: state.profile.name,
            input: {
              current: state.profile.name,
              maxLength: 24,
              note: '24 caractères au plus.',
              save: (name) => {
                state.profile.name = name || 'Joueur';
                saveProfile();
              }
            }
          },
          {
            label: 'Couleur',
            hint: 'Derrière l’initiale de votre nom',
            value: state.profile.color,
            options: PROFILE_COLORS.map((c) => ({ value: c.value, label: c.name, color: c.value })),
            set: (value) => {
              state.profile.color = value;
            }
          }
        ]
      }
    ];
  }

  function getAccountRows() {
    const data = state.achievements || {};
    const { user, api_key: key } = state.retroAccount;
    const rows = [
      {
        label: 'RetroAchievements',
        hint: data.retro_error || 'Succès des jeux rétro joués dans un émulateur compatible',
        text: user || 'Ajouter un nom',
        input: {
          current: user,
          note: 'Votre nom sur retroachievements.org.',
          save: (value) => saveRetroAccount(value, key)
        }
      },
      {
        label: 'Clé RetroAchievements',
        hint: 'Sur retroachievements.org, dans les réglages du compte, partie Keys',
        text: key ? 'Enregistrée' : 'Aucune',
        input: {
          secret: true,
          current: key,
          note: 'Clé « Web API ». Elle permet seulement de lire vos succès et reste sur ce PC.',
          save: (value) => saveRetroAccount(user, value)
        }
      }
    ];
    if (user || key) {
      rows.push({ label: 'Déconnecter RetroAchievements', danger: true, run: () => saveRetroAccount('', '').then(refreshSettings) });
    }
    rows.push(
      {
        label: 'Steam',
        hint: 'Lu directement dans les fichiers de Steam',
        text: data.steam_found ? 'Connecté' : 'Non trouvé'
      },
      {
        label: 'Epic, EA, Xbox et GOG',
        hint: 'Repris de l’extension Playnite Achievements, après son actualisation dans Playnite',
        text: data.playnite_found ? 'Connecté' : 'Extension non trouvée'
      }
    );
    return rows;
  }

  async function saveRetroAccount(user, apiKey) {
    if (user && apiKey) showToast('Vérification auprès de RetroAchievements…');
    const account = await invokeBackend('save_retro_account', { user, apiKey });
    state.retroAccount = account || { user, api_key: apiKey };
    if (user && apiKey) showToast('RetroAchievements est connecté.');
    else if (user || apiKey) showToast(user ? 'Nom enregistré. Ajoutez maintenant la clé.' : 'Clé enregistrée. Ajoutez maintenant le nom.');
    loadAchievements();
  }

  // Tous les succès d'un jeu ; Retour ramène à l'écran d'où l'on vient
  async function openAchievements(progress) {
    const view = {
      mode: 'achievements',
      progress,
      list: null,
      category: 0,
      row: 0,
      zone: 'rows',
      picker: null,
      back: state.settings
    };
    state.settings = view;
    renderSettings();
    document.getElementById('settingsRows').scrollTop = 0;
    try {
      view.list = (await invokeBackend('game_achievements', { key: progress.key })) || [];
    } catch (err) {
      view.list = [];
      view.error = String(err);
    }
    if (state.settings === view) renderSettings();
  }

  function achievementRow(a) {
    const secret = a.hidden && !a.unlocked;
    const rarity = a.rarity ? `${a.rarity.toLocaleString('fr-FR', { maximumFractionDigits: 1 })} % des joueurs` : '';
    return {
      label: secret ? 'Succès caché' : a.title,
      hint: [secret ? 'Continuez à jouer pour le découvrir' : a.description, a.points && plural(a.points, 'point')]
        .filter(Boolean)
        .join(' · '),
      icon: a.icon || '',
      text: a.unlocked ? formatUnlockDate(a.unlocked_at) : rarity
    };
  }

  function getAchievementCategories() {
    const { list, error } = state.settings;
    if (!list) return [{ label: 'Succès', note: 'Recherche des succès…', rows: [] }];
    const part = (label, unlocked) => {
      const found = list.filter((a) => a.unlocked === unlocked);
      return { label: `${label} (${found.length})`, rows: found.map(achievementRow) };
    };
    const parts = [part('Débloqués', true), part('À débloquer', false)].filter((c) => c.rows.length);
    return parts.length ? parts : [{ label: 'Succès', note: error || 'Aucun succès pour ce jeu.', rows: [] }];
  }

  function gameTitleHtml(title, logo) {
    const text = escapeHtml(title);
    return logo ? `<h2><img src="${escapeHtml(logo)}" alt="${text}" /></h2>` : `<h2>${text}</h2>`;
  }

  function profileHeadHtml() {
    const { name, color } = state.profile;
    const data = state.achievements;
    let lines = '';
    if (data) {
      const unlocked = data.games.reduce((sum, g) => sum + g.unlocked, 0);
      const complete = data.games.filter((g) => g.total && g.unlocked >= g.total).length;
      const played = data.games.filter((g) => g.unlocked).length;
      lines = `<p>${unlocked.toLocaleString('fr-FR')} succès dans ${played} jeu${played > 1 ? 'x' : ''}</p>`;
      if (complete) lines += `<p>${complete} jeu${complete > 1 ? 'x terminés' : ' terminé'} à 100 %</p>`;
      if (data.retro_user) lines += `<p>${plural(data.retro_points, 'point')} RetroAchievements</p>`;
    }
    const week = playedThisWeek();
    if (week >= 60) lines += `<p>${formatPlayed(week)} de jeu ces 7 derniers jours</p>`;
    return `
      <span class="settings-avatar" style="background:${color}">${avatarHtml()}</span>
      <h2>${escapeHtml(name)}</h2>
      ${lines}
    `;
  }

  function progressHtml({ unlocked, total, text }) {
    const share = total ? Math.min(100, (unlocked * 100) / total) : 0;
    return `<span class="set-progress"><span class="set-bar"><span style="width:${share}%"></span></span><span class="set-count">${text || `${unlocked} / ${total}`}</span></span>`;
  }

  function settingsGame() {
    return state.games.find((g) => g.id === state.settings.gameId) || null;
  }

  function getSettingsCategories() {
    const st = state.settings;
    if (st.mode === 'global') return getGlobalSettings();
    if (st.mode === 'profile') return getProfileSettings();
    if (st.mode === 'achievements') return getAchievementCategories();
    if (st.mode === 'music') return getMusicSettings();
    if (st.mode === 'updates') return getUpdatesSettings();
    if (st.mode === 'clips') return getClipSettings();
    const game = settingsGame();
    return game ? getGameSettings(game) : [];
  }

  function getSettingsRows() {
    const category = getSettingsCategories()[state.settings.category];
    return category ? category.rows : [];
  }

  // `rowId` : réglage à présélectionner ; `initialCategory` : onglet à ouvrir
  function openSettings(mode, rowId, initialCategory) {
    let gameId = null;
    if (mode === 'game') {
      const cur = getVisibleItems()[state.selectedIndex];
      if (!cur || cur.kind !== 'game') return;
      gameId = cur.game.id;
    }
    const cat = typeof initialCategory === 'number' ? initialCategory : 0;
    state.settings = {
      mode,
      gameId,
      category: cat,
      row: 0,
      zone: mode === 'updates' || mode === 'clips' || (mode === 'music' && cat === 0) ? 'rows' : 'categories',
      playerFocus: state.music.now ? 'toggle' : 'open',
      picker: null
    };
    if (rowId) {
      getSettingsCategories().forEach((category, c) => {
        const row = category.rows.findIndex((r) => r.id === rowId);
        if (row >= 0) Object.assign(state.settings, { category: c, row, zone: 'rows' });
      });
    }
    renderSettings();
    renderSettingsPicker();
    document.body.classList.add('settings-open');
    if (mode === 'global') {
      refreshHardware();
      refreshClipStatus();
    }
    if (mode === 'profile') loadAchievements();
    if (mode === 'music') loadMusicScreen();
  }

  // Dit si la carte graphique sait enregistrer
  async function refreshClipStatus() {
    try {
      state.clipStatus = await invokeBackend('clips_status');
    } catch (_) {
      return;
    }
    if (state.settings.mode === 'global') refreshSettings();
  }

  function closeSettings() {
    closeViewer();
    state.settings.mode = null;
    state.settings.picker = null;
    document.getElementById('settingsPicker').classList.remove('open');
    document.body.classList.remove('settings-open');
    const view = document.getElementById('settingsView');
    if (view) {
      view.classList.remove('music-view', 'music-player-open');
      view.style.setProperty('--music-art', 'none');
    }
    syncMusicProgressTicker();
    if (document.activeElement) document.activeElement.blur();
  }

  // Un cran en arrière : l'écran d'où viennent les succès d'un jeu, sinon la fin des réglages
  function leaveSettings() {
    const { back } = state.settings;
    if (!back) {
      closeSettings();
      return;
    }
    state.settings = back;
    renderSettings();
  }

  function settingsHeadHtml() {
    const { mode, progress } = state.settings;
    if (mode === 'global') return '<h2>Réglages</h2>';
    if (mode === 'updates') return '<h2>Mises à jour</h2>';
    if (mode === 'clips') return '<h2>Clips</h2>';
    if (mode === 'profile') return profileHeadHtml();
    if (mode === 'music') return isMusicPlayerCategory() ? '<h2>Musique</h2>' : `<h2>Musique</h2>${nowPlayingHtml()}`;
    const game = mode === 'game' ? settingsGame() : state.games.find((g) => g.id === progress.library_id);
    const title = gameTitleHtml(game ? game.title : progress.title, game && game.logo_data_url);
    return mode === 'game' ? title : `${title}<p>${escapeHtml(progress.source)}</p><p>${progressHtml(progress)}</p>`;
  }

  function settingsRowHtml(row, idx) {
    let end = '';
    if (row.toggle) {
      end = '<span class="switch" aria-hidden="true"></span>';
    } else if (row.progress) {
      end = progressHtml(row.progress);
    } else if (row.share != null) {
      end = progressHtml({ unlocked: row.share * 100, total: 100, text: `${Math.floor(row.share * 100)} %` });
    } else {
      const option = row.options && row.options.find((o) => o.value === row.value);
      const text = row.options ? (option ? option.label : 'Non défini') : row.text;
      if (text) end = `<span class="set-value">${escapeHtml(text)}</span>`;
    }
    const shape = row.wide != null ? 'wide' : row.poster != null ? 'poster' : row.cover != null ? 'cover' : row.icon != null ? 'icon' : '';
    const image = row.wide || row.poster || row.cover || row.icon;
    const thumb = shape
      ? `<span class="set-thumb ${shape}">${image ? `<img src="${escapeHtml(image)}" alt="" loading="lazy" />` : ''}</span>`
      : '';
    return `
      <button type="button" class="set-row ${row.danger ? 'danger' : ''}" data-row="${idx}" ${
        row.toggle ? `role="switch" aria-checked="${Boolean(row.value)}"` : ''
      }>
        ${thumb}
        <span class="set-label">${escapeHtml(row.label)}${row.hint ? `<small>${escapeHtml(row.hint)}</small>` : ''}</span>
        ${end}
      </button>`;
  }

  function renderSettings() {
    const st = state.settings;
    const categories = getSettingsCategories();
    if (!categories.length) {
      closeSettings(); // le jeu n'est plus dans la bibliothèque
      return;
    }
    st.category = Math.min(st.category, categories.length - 1);
    const category = categories[st.category];
    st.row = Math.max(0, Math.min(st.row, category.rows.length - 1));

    const view = document.getElementById('settingsView');
    if (view) {
      const isMusic = st.mode === 'music';
      const art = isMusic && state.music.now && state.music.now.art ? `url("${state.music.now.art}")` : 'none';
      view.classList.toggle('music-view', isMusic);
      view.classList.toggle('music-player-open', Boolean(category.player));
      view.style.setProperty('--music-art', art);
    }

    document.getElementById('settingsHead').innerHTML = settingsHeadHtml();
    document.getElementById('settingsCategories').innerHTML =
      categories.length > 1
        ? categories
            .map((c, idx) => `<button type="button" class="set-category" data-category="${idx}">${escapeHtml(c.label)}</button>`)
            .join('')
        : '';
    document.getElementById('settingsRows').innerHTML = category.player
      ? applePlayerHtml()
      : (category.note ? `<p class="set-note">${escapeHtml(category.note)}</p>` : '') +
        category.rows.map(settingsRowHtml).join('');
    document.getElementById('settingsBumpers').hidden = categories.length < 2;
    focusSettings();
    refreshGlyphs();
    syncMusicProgressTicker();
    if (category.player && state.music.showLyrics) {
      loadMusicLyrics(false);
      scrollToActiveLyric('auto');
    }
  }

  // Un écran, une sortie audio ou un raccourci a changé : garder le choix en cours et la saisie
  function refreshSettings() {
    const { picker, row } = state.settings;
    const options = () => getSettingsRows()[row].options || [];
    renderSettings();
    if (!picker || picker.kind !== 'list') return;
    picker.index = Math.min(picker.index, options().length - 1);
    renderSettingsPicker();
  }

  function focusSettings() {
    const st = state.settings;
    document.querySelectorAll('.set-category').forEach((el, idx) => {
      el.classList.toggle('active', idx === st.category);
      el.classList.toggle('focused-row', st.zone === 'categories' && idx === st.category);
    });
    document.querySelectorAll('.set-row').forEach((el, idx) => {
      const focused = st.zone === 'rows' && idx === st.row;
      el.classList.toggle('focused-row', focused);
      if (focused) el.scrollIntoView({ block: 'nearest' });
    });
  }

  function showSettingsCategory(index, zone) {
    const count = getSettingsCategories().length;
    Object.assign(state.settings, { category: (index + count) % count, row: 0, zone });
    renderSettings();
    document.getElementById('settingsRows').scrollTop = 0;
  }

  // Applique un réglage et l'enregistre ; en cas d'échec, l'affichage revient à ce qui est enregistré
  async function changeSetting(apply) {
    const { mode, gameId } = state.settings;
    const before = JSON.stringify([state.globalProfile, state.gameOverrides]);
    apply();
    try {
      if (mode === 'profile') {
        saveProfile();
      } else if (mode === 'global') {
        await invokeBackend('save_global_profile', { profile: state.globalProfile });
      } else {
        await invokeBackend('save_game_tv_override', {
          gameId,
          overrideCfg: state.gameOverrides[gameId] || EMPTY_OVERRIDE
        });
      }
    } catch (err) {
      [state.globalProfile, state.gameOverrides] = JSON.parse(before);
      showToast(String(err), true);
    }
    renderStage();
    if (state.settings.mode) renderSettings();
  }

  async function activateSettingsRow(index) {
    const st = state.settings;
    const row = getSettingsRows()[index];
    if (!row) return;
    st.zone = 'rows';
    st.row = index;
    focusSettings();
    if (row.run) {
      try {
        await row.run();
      } catch (err) {
        showToast(String(err), true);
      }
    } else if (row.toggle) await changeSetting(() => row.set(!row.value));
    else if (row.options || row.artwork || row.input) openSettingsPicker(row);
  }

  /* Panneau de choix : liste, images ou saisie */

  function openSettingsPicker(row) {
    const kind = row.options ? 'list' : row.artwork ? 'artwork' : 'input';
    const picker = {
      kind,
      artwork: row.artwork,
      index: kind === 'list' ? Math.max(0, row.options.findIndex((o) => o.value === row.value)) : 0,
      cols: kind === 'artwork' ? ARTWORK_KINDS[row.artwork].cols : 1,
      images: row.images ? row.images() : null
    };
    if (row.images) {
      picker.index = Math.max(0, picker.images.findIndex((i) => i.value === state.profile.avatar));
    }
    state.settings.picker = picker;
    renderSettingsPicker();
    if (kind === 'artwork' && !picker.images) loadArtworkChoices(picker);
  }

  function closeSettingsPicker() {
    state.settings.picker = null;
    renderSettingsPicker();
  }

  async function loadArtworkChoices(picker) {
    const st = state.settings;
    const isOpen = () => state.settings === st && st.picker === picker;
    try {
      st.artworks = st.artworks || (await invokeBackend('list_sgdb_artworks', { gameId: st.gameId })) || {};
    } catch (err) {
      if (isOpen()) {
        closeSettingsPicker();
        showToast(String(err), true);
      }
      return;
    }
    const { list, max } = ARTWORK_KINDS[picker.artwork];
    picker.images = (st.artworks[list] || []).slice(0, max);
    if (isOpen()) renderSettingsPicker();
  }

  function pickerBodyHtml(row, picker) {
    if (picker.kind === 'input') {
      const { secret, current, maxLength, note } = row.input;
      return `
        <input id="settingsInput" class="set-input" type="${secret ? 'password' : 'text'}" aria-label="${escapeHtml(row.label)}"
          autocomplete="off" spellcheck="false" ${maxLength ? `maxlength="${maxLength}"` : ''} value="${escapeHtml(current)}" />
        <p class="set-note">${escapeHtml(note)}</p>
        <button type="button" class="btn-play" data-pick="0">Enregistrer</button>
      `;
    }
    if (picker.kind === 'artwork') {
      if (!picker.images) return '<p class="set-note">Recherche des images…</p>';
      if (!picker.images.length) return '<p class="set-note">Aucune image trouvée sur SteamGridDB pour ce jeu.</p>';
      return `<div class="pick-images" data-kind="${picker.artwork}">${picker.images
        .map(
          (img, idx) =>
            `<button type="button" class="pick-image" data-pick="${idx}" aria-label="${escapeHtml(img.label || `Image ${idx + 1}`)}">${
              img.thumb
                ? `<img src="${escapeHtml(img.thumb)}" alt="" loading="lazy" />`
                : `<span style="background:${state.profile.color}">${escapeHtml((state.profile.name.trim()[0] || 'J').toUpperCase())}</span>`
            }</button>`
        )
        .join('')}</div>`;
    }
    return row.options
      .map((o, idx) => {
        const current = o.value === row.value;
        return `
          <button type="button" class="pick-option" data-pick="${idx}" aria-pressed="${current}">
            ${o.color ? `<span class="swatch" style="background:${o.color}"></span>` : ''}
            <span class="set-label">${escapeHtml(o.label)}${o.sub ? `<small>${escapeHtml(o.sub)}</small>` : ''}</span>
            ${
              current
                ? '<svg class="pick-check" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" aria-hidden="true"><path d="M5 12.5l4.5 4.5L19 7.5"/></svg>'
                : ''
            }
          </button>`;
      })
      .join('');
  }

  function renderSettingsPicker() {
    const { picker, row: index } = state.settings;
    document.getElementById('settingsPicker').classList.toggle('open', Boolean(picker));
    if (!picker) {
      const input = document.getElementById('settingsInput');
      if (input) input.blur();
      return;
    }
    const row = getSettingsRows()[index];
    document.getElementById('settingsPickerTitle').textContent = row.label;
    document.getElementById('settingsPickerBody').innerHTML = pickerBodyHtml(row, picker);
    focusSettingsPicker();
    const input = document.getElementById('settingsInput');
    if (input) {
      input.focus();
      input.select();
      if (state.usingPad) {
        openKeyboardFor(input, {
          onConfirm: () => confirmSettingsPicker(0),
          onClose: closeSettingsPicker
        });
      }
    }
  }

  function focusSettingsPicker() {
    document.querySelectorAll('#settingsPickerBody [data-pick]').forEach((el, idx) => {
      const focused = idx === state.settings.picker.index;
      el.classList.toggle('focused-row', focused);
      if (focused) el.scrollIntoView({ block: 'nearest' });
    });
  }

  async function confirmSettingsPicker(index) {
    const { picker, gameId, row: rowIndex } = state.settings;
    const row = getSettingsRows()[rowIndex];
    if (picker.kind === 'list') {
      const option = row.options[index];
      closeSettingsPicker();
      if (!option || option.value === row.value) return;
      if (!row.choose) {
        await changeSetting(() => row.set(option.value));
        return;
      }
      try {
        await row.choose(option.value);
      } catch (err) {
        showToast(String(err), true);
      }
      return;
    }
    if (picker.kind === 'input') {
      const value = document.getElementById('settingsInput').value.trim();
      closeSettingsPicker();
      try {
        await row.input.save(value);
      } catch (err) {
        showToast(String(err), true);
      }
      renderHeader();
      if (state.settings.mode) renderSettings();
      return;
    }
    const image = picker.images && picker.images[index];
    if (!image) return;
    closeSettingsPicker();
    if (row.choose) {
      row.choose(image);
      return;
    }
    showToast('Téléchargement de l’image…');
    try {
      await invokeBackend('apply_sgdb_artwork', { gameId, kind: picker.artwork, url: image.url });
      showToast('Image enregistrée. Elle ne changera plus toute seule.');
    } catch (err) {
      showToast(String(err), true);
    }
  }

  function moveSettingsPicker(action) {
    const { picker } = state.settings;
    const { cols, index } = picker;
    const last = document.querySelectorAll('#settingsPickerBody [data-pick]').length - 1;
    if (action === 'left' && index % cols === 0) {
      if (picker.kind === 'list') closeSettingsPicker();
      return;
    }
    if (action === 'right' && index % cols === cols - 1) return;
    let next = index + { left: -1, right: 1, up: -cols, down: cols }[action];
    // Dernière ligne incomplète : aller à la dernière image
    if (action === 'down' && next > last && Math.floor(index / cols) < Math.floor(last / cols)) next = last;
    if (next < 0 || next > last) return;
    picker.index = next;
    focusSettingsPicker();
  }

  // L2 / R2 dans une longue liste
  function jumpSettingsRows(delta) {
    const st = state.settings;
    const { picker } = st;
    if (picker) {
      const last = document.querySelectorAll('#settingsPickerBody [data-pick]').length - 1;
      if (last < 0 || picker.kind === 'input') return;
      picker.index = Math.max(0, Math.min(last, picker.index + delta));
      focusSettingsPicker();
    } else if (st.zone === 'rows' && !isMusicPlayerCategory()) {
      st.row = Math.max(0, Math.min(getSettingsRows().length - 1, st.row + delta));
      focusSettings();
    }
  }

  // Manette et clavier
  function settingsAction(action) {
    const st = state.settings;
    if (action === 'menu') {
      closeSettings();
      return;
    }
    const isArrow = ['left', 'right', 'up', 'down'].includes(action);
    if (action === 'lt' || action === 'rt') {
      jumpSettingsRows(action === 'rt' ? 8 : -8);
      return;
    }
    if (st.picker) {
      if (action === 'cancel') closeSettingsPicker();
      else if (action === 'confirm') confirmSettingsPicker(st.picker.index);
      else if (isArrow) moveSettingsPicker(action);
      return;
    }
    const hasCategories = getSettingsCategories().length > 1;
    if (action === 'lb' || action === 'rb') {
      if (hasCategories) showSettingsCategory(st.category + (action === 'rb' ? 1 : -1), st.zone);
    } else if (st.zone === 'categories') {
      if (action === 'up') showSettingsCategory(st.category - 1, 'categories');
      else if (action === 'down') showSettingsCategory(st.category + 1, 'categories');
      else if (action === 'cancel') leaveSettings();
      else if (action === 'right' || action === 'confirm') {
        if (isMusicPlayerCategory()) {
          st.zone = 'rows';
          st.playerFocus = state.music.now ? 'toggle' : 'open';
          renderSettings();
        } else if (getSettingsRows().length) {
          st.zone = 'rows';
          focusSettings();
        }
      }
    } else if (isMusicPlayerCategory()) {
      handleApplePlayerNav(action);
    } else if (action === 'up' || action === 'down') {
      const count = getSettingsRows().length;
      if (!count) return;
      st.row = (st.row + (action === 'down' ? 1 : -1) + count) % count;
      focusSettings();
    } else if (action === 'confirm') {
      activateSettingsRow(st.row);
    } else if (hasCategories && (action === 'left' || (action === 'cancel' && !st.back))) {
      st.zone = 'categories';
      focusSettings();
    } else if (action === 'cancel') {
      leaveSettings();
    }
  }

  function switchStoreFilter(delta) {
    const filters = getStoreFilters().map((f) => f.id);
    const idx = filters.indexOf(state.activeFilter);
    state.activeFilter = filters[(idx + delta + filters.length) % filters.length];
    state.selectedIndex = 0;
    renderStage();
  }

  async function toggleFullscreenWindow() {
    if (hasTauri && window.__TAURI__.window) {
      try {
        const win = window.__TAURI__.window.getCurrentWindow();
        const isFs = await win.isFullscreen();
        await win.setFullscreen(!isFs);
        return;
      } catch (_) {}
    }
    if (!document.fullscreenElement) {
      document.documentElement.requestFullscreen().catch(() => {});
    } else {
      document.exitFullscreen().catch(() => {});
    }
  }

  async function toggleTvModeHardware() {
    if (state.busyMessage) return;
    if (!hasTauri) {
      state.tvStatus.tv_mode_active = !state.tvStatus.tv_mode_active;
      renderStage();
      showToast(state.tvStatus.tv_mode_active ? 'Mode Télé activé (aperçu)' : 'Bureau restauré (aperçu)');
      return;
    }
    const restoring = Boolean(state.tvStatus.tv_mode_active);
    setBusy(restoring ? 'Retour au Bureau…' : 'Passage sur la Télé…');
    try {
      if (restoring) {
        const status = await invokeBackend('restore_desktop_now');
        state.tvStatus = status;
        renderStage();
        showToast(status.last_actions.join(' · ') || 'Bureau restauré.');
      } else {
        const status = await invokeBackend('activate_tv_mode');
        state.tvStatus = status;
        renderStage();
        showToast(status.last_actions.join(' · ') || 'Mode Télé activé.');
      }
    } catch (err) {
      showToast(String(err), true);
    } finally {
      setBusy(null);
    }
  }

  async function minimizeToDesktop() {
    if (state.busyMessage) return;
    if (hasTauri) {
      const restoring = Boolean(state.tvStatus && state.tvStatus.tv_mode_active);
      if (restoring) setBusy('Retour au Bureau…');
      try {
        await invokeBackend('hide_to_tray');
        return;
      } catch (err) {
        showToast(String(err), true);
        return;
      } finally {
        if (restoring) setBusy(null);
      }
    }
    showToast('Mis en veille dans la barre des tâches');
  }

  async function rescanAllStores() {
    if (state.busyMessage) return;
    if (!hasTauri) {
      showToast('Aperçu navigateur : détection active dans l’application Windows');
      return;
    }
    try {
      showToast('Analyse de toutes vos boutiques…');
      const payload = await invokeBackend('rescan_library');
      applyBootstrap(payload);
      showToast(`${getVisibleGames().length} jeux installés détectés.`);
    } catch (err) {
      showToast(String(err), true);
    }
  }

  /* =========================================================
     JEUX AJOUTÉS, DOSSIERS SURVEILLÉS, JEUX MASQUÉS & CONFIRMATION
     ========================================================= */

  function applyLibrarySettingsUpdate(update) {
    if (!update) return;
    if (update.library) {
      state.games = update.library.games || [];
      state.stores = update.library.stores || [];
      state.playniteInstalled = Boolean(update.library.playnite_installed);
      state.playnitePath = update.library.playnite_path || null;
    }
    if (update.settings) {
      if (update.settings.global_profile) {
        state.globalProfile = Object.assign(state.globalProfile, update.settings.global_profile);
      }
      state.gameOverrides = update.settings.game_overrides || {};
      state.manualGames = update.settings.manual_games || [];
      state.hiddenGameIds = update.settings.hidden_game_ids || [];
      state.favoriteGameIds = update.settings.favorite_game_ids || [];
      state.watchedFolders = update.settings.watched_folders || [];
      applyEmulation(update.settings);
    }
    renderStage();
  }

  async function setGameFavorite(game, favorite) {
    try {
      if (hasTauri) {
        const settings = await invokeBackend('set_game_favorite', { gameId: game.id, favorite });
        state.favoriteGameIds = settings.favorite_game_ids || [];
      } else {
        state.favoriteGameIds = state.favoriteGameIds.filter((id) => id !== game.id);
        if (favorite) state.favoriteGameIds.push(game.id);
      }
    } catch (err) {
      showToast(String(err), true);
      return;
    }
    renderStage();
    if (state.settings.mode === 'game') renderSettings();
    showToast(favorite ? `${game.title} épinglé en favori.` : `${game.title} retiré des favoris.`);
  }

  async function hideGameFromVesper(game) {
    if (!game) return;
    if (!hasTauri) {
      game.hidden = true;
      closeSettings();
      renderStage();
      showToast(`${game.title} masqué (aperçu).`);
      return;
    }
    try {
      const update = await invokeBackend('set_game_hidden', { gameId: game.id, hidden: true });
      applyLibrarySettingsUpdate(update);
      closeSettings();
      showToast(`${game.title} masqué. Retrouvez-le dans « Ajouter → Jeux masqués ».`);
    } catch (err) {
      showToast(String(err), true);
    }
  }

  function openConfirmModal({ title, message, confirmLabel, onConfirm }) {
    state.confirmModal = {
      open: true,
      title,
      message,
      confirmLabel: confirmLabel || 'Confirmer',
      focusIndex: 0,
      onConfirm
    };
    renderConfirmModal();
    document.getElementById('confirmModal').classList.add('open');
  }

  function closeConfirmModal() {
    state.confirmModal.open = false;
    state.confirmModal.onConfirm = null;
    document.getElementById('confirmModal').classList.remove('open');
  }

  function renderConfirmModal() {
    const body = document.getElementById('confirmModalBody');
    const cm = state.confirmModal;
    body.innerHTML = `
      <div>
        <h2 class="setup-title" style="margin-top: 0;">${escapeHtml(cm.title)}</h2>
        <p class="setup-sub">${escapeHtml(cm.message)}</p>
      </div>
      <div class="modal-footer" style="margin-top: 1rem; justify-content: flex-end;">
        <div class="modal-footer-actions">
          <button type="button" class="btn-secondary btn-compact ${cm.focusIndex === 0 ? 'focused-row' : ''}" id="btnConfirmCancel">Annuler</button>
          <button type="button" class="btn-danger ${cm.focusIndex === 1 ? 'focused-row' : ''}" id="btnConfirmOk">${escapeHtml(cm.confirmLabel)}</button>
        </div>
      </div>
    `;
    document.getElementById('btnConfirmCancel').onclick = closeConfirmModal;
    document.getElementById('btnConfirmOk').onclick = async () => {
      const fn = cm.onConfirm;
      closeConfirmModal();
      if (fn) await fn();
    };
  }

  function openRemoveManualConfirm(game) {
    openConfirmModal({
      title: `Retirer « ${game.title} » de Vesper ?`,
      message: 'Le jeu sera retiré de votre bibliothèque Vesper. Aucun fichier ne sera supprimé de votre disque.',
      confirmLabel: 'Retirer de Vesper',
      onConfirm: async () => {
        if (!hasTauri) {
          state.games = state.games.filter((g) => g.id !== game.id);
          closeSettings();
          renderStage();
          showToast(`${game.title} retiré de Vesper (aperçu).`);
          return;
        }
        try {
          const update = await invokeBackend('remove_manual_game', { id: game.id });
          applyLibrarySettingsUpdate(update);
          closeSettings();
          showToast(`${game.title} retiré de Vesper (fichiers conservés sur le disque).`);
        } catch (err) {
          showToast(String(err), true);
        }
      }
    });
  }

  // Les nouveautés trouvées en tâche de fond sont prêtes à être ajoutées d'un seul clic
  function openAddGame() {
    openLibraryModal(state.watchedCandidates.count ? 'folders' : 'form', null);
  }

  function showWatchedCandidates() {
    const lm = state.libraryModal;
    const found = state.watchedCandidates;
    const known = lm.scanResult && lm.scanResult.allFolders
      ? new Set(lm.scanResult.candidates.map((c) => c.exe_path))
      : new Set();
    found.candidates.forEach((c) => {
      // Une case décochée par l'utilisateur le reste
      if (!known.has(c.exe_path)) lm.selectedCandidates[c.exe_path] = true;
    });
    lm.scanResult = {
      folder: 'tous les dossiers surveillés',
      allFolders: true,
      candidates: found.candidates.slice(),
      truncated: found.truncated
    };
  }

  function applyWatchedCandidates(found) {
    state.watchedCandidates = found;
    renderAddGameBadge();
    const lm = state.libraryModal;
    if (!lm.open || lm.tab !== 'folders' || lm.scanningFolder) return;
    if (lm.scanResult ? lm.scanResult.allFolders : found.count) {
      // La liste change de longueur : le même bouton garde le focus
      const actionAt = (el) => el && el.getAttribute('data-modal-action');
      const focused = actionAt(getLibraryModalActionElements()[lm.focusIndex]);
      showWatchedCandidates();
      renderLibraryModal();
      const idx = getLibraryModalActionElements().findIndex((el) => actionAt(el) === focused);
      if (idx >= 0) {
        lm.focusIndex = idx;
        applyLibraryModalFocus();
      }
    }
  }

  function openLibraryModal(tab, editingManualId) {
    const lm = state.libraryModal;
    lm.open = true;
    lm.tab = tab || 'form';
    lm.editingId = editingManualId || null;
    lm.focusIndex = 0;

    if (lm.editingId) {
      const existing = state.manualGames.find((m) => m.id === lm.editingId);
      if (existing) {
        lm.form = {
          title: existing.title || '',
          exePath: existing.exe_path || '',
          arguments: existing.arguments || '',
          workingDir: existing.working_dir || '',
          coverPath: existing.cover_path || ''
        };
      }
    } else if (lm.tab === 'form') {
      lm.form = {
        title: '',
        exePath: '',
        arguments: '',
        workingDir: '',
        coverPath: ''
      };
    } else if (lm.tab === 'folders' && state.watchedCandidates.count) {
      lm.scanResult = null;
      lm.selectedCandidates = {};
      showWatchedCandidates();
    }

    renderLibraryModal();
    document.getElementById('libraryModal').classList.add('open');
    if (lm.scanResult && lm.scanResult.allFolders) {
      lm.focusIndex = Math.max(
        0,
        getLibraryModalActionElements().findIndex((el) => el.id === 'btnAddSelectedCandidates')
      );
      applyLibraryModalFocus();
    }
  }

  // Quitter la modification d'un jeu ne doit pas laisser un formulaire d'ajout prérempli (doublon)
  function leaveManualEdit() {
    const lm = state.libraryModal;
    if (!lm.editingId) return;
    lm.editingId = null;
    lm.form = { title: '', exePath: '', arguments: '', workingDir: '', coverPath: '' };
  }

  function closeLibraryModal() {
    state.libraryModal.open = false;
    document.getElementById('libraryModal').classList.remove('open');
  }

  function syncLibraryFormFromDom() {
    const f = state.libraryModal.form;
    const elTitle = document.getElementById('manualTitleInput');
    const elExe = document.getElementById('manualExeInput');
    const elArgs = document.getElementById('manualArgsInput');
    const elWd = document.getElementById('manualWdInput');
    const elCover = document.getElementById('manualCoverInput');
    if (elTitle) f.title = elTitle.value;
    if (elExe) f.exePath = elExe.value;
    if (elArgs) f.arguments = elArgs.value;
    if (elWd) f.workingDir = elWd.value;
    if (elCover) f.coverPath = elCover.value;
  }

  function formatSizeMb(bytes) {
    if (!bytes || bytes < 1024) return '< 0,1 Mo';
    const mb = bytes / (1024 * 1024);
    return `${mb.toFixed(mb >= 10 ? 0 : 1).replace('.', ',')} Mo`;
  }

  function getLibraryModalActionElements() {
    return Array.from(document.querySelectorAll('#libraryModalBody [data-modal-action]'));
  }

  function applyLibraryModalFocus() {
    const els = getLibraryModalActionElements();
    if (!els.length) return;
    if (state.libraryModal.focusIndex >= els.length) {
      state.libraryModal.focusIndex = els.length - 1;
    }
    if (state.libraryModal.focusIndex < 0) {
      state.libraryModal.focusIndex = 0;
    }
    els.forEach((el, idx) => {
      el.classList.toggle('focused-row', idx === state.libraryModal.focusIndex);
    });
    const target = els[state.libraryModal.focusIndex];
    if (target) {
      target.scrollIntoView({ behavior: 'smooth', block: 'nearest' });
    }
  }

  function renderLibraryModal() {
    const body = document.getElementById('libraryModalBody');
    const lm = state.libraryModal;
    const hiddenGames = getHiddenGames();
    const isEditing = Boolean(lm.editingId);

    let html = `
      <div class="modal-header">
        <div>
          <h2 class="setup-title" style="margin-top: 0;">${isEditing ? 'Modifier un jeu ajouté' : 'Bibliothèque &amp; Jeux sans lanceur'}</h2>
          <p class="setup-sub">Ajoutez vos jeux .exe ou raccourcis .lnk, analysez un dossier ou réaffichez des jeux masqués.</p>
        </div>
        <button type="button" class="btn-secondary btn-compact" id="btnCloseLibModalTop">Fermer</button>
      </div>
      <div class="modal-tabs" role="tablist">
        <button type="button" class="modal-tab ${lm.tab === 'form' ? 'active' : ''}" data-lib-tab="form">${isEditing ? 'Modifier le jeu' : 'Ajouter un jeu'}</button>
        <button type="button" class="modal-tab ${lm.tab === 'folders' ? 'active' : ''}" data-lib-tab="folders">Dossiers surveillés (${state.watchedFolders.length})</button>
        <button type="button" class="modal-tab ${lm.tab === 'hidden' ? 'active' : ''}" data-lib-tab="hidden">Jeux masqués (${hiddenGames.length})</button>
      </div>
    `;

    if (lm.tab === 'form') {
      const f = lm.form;
      html += `
        <div class="modal-form">
          <div class="form-field">
            <label class="form-label" for="manualExeInput">Fichier du jeu (.exe ou .lnk)</label>
            <div class="form-row">
              <input type="text" id="manualExeInput" data-modal-action="type-exe" class="form-input mono" placeholder="Ex. D:\\Jeux\\Celeste\\Celeste.exe" value="${escapeHtml(f.exePath)}" />
              <button type="button" class="btn-secondary btn-compact" id="btnPickGameFile" data-modal-action="pick-exe">Parcourir…</button>
            </div>
          </div>

          <div class="form-field">
            <label class="form-label" for="manualTitleInput">Nom du jeu</label>
            <input type="text" id="manualTitleInput" data-modal-action="type-title" class="form-input" placeholder="Nom affiché dans Vesper" value="${escapeHtml(f.title)}" />
          </div>

          <div class="form-field">
            <label class="form-label" for="manualArgsInput">Arguments de lancement (optionnel)</label>
            <input type="text" id="manualArgsInput" data-modal-action="type-args" class="form-input mono" placeholder='Ex. -fullscreen -skipintro --profile "Salon"' value="${escapeHtml(f.arguments)}" />
          </div>

          <div class="form-field">
            <label class="form-label" for="manualWdInput">Dossier de travail (optionnel — automatique par défaut)</label>
            <input type="text" id="manualWdInput" data-modal-action="type-wd" class="form-input mono" placeholder="Laisser vide pour utiliser le dossier du jeu" value="${escapeHtml(f.workingDir)}" />
          </div>

          <div class="form-field">
            <label class="form-label" for="manualCoverInput">Image de jaquette personnalisée (optionnel — prioritaire sur SteamGridDB)</label>
            <div class="form-row">
              <input type="text" id="manualCoverInput" data-modal-action="type-cover" class="form-input mono" placeholder="PNG, JPG, WEBP ou BMP (4 Mo max)" value="${escapeHtml(f.coverPath)}" />
              <button type="button" class="btn-secondary btn-compact" id="btnPickCoverFile" data-modal-action="pick-cover">Choisir une image…</button>
              ${f.coverPath ? '<button type="button" class="btn-secondary btn-compact" id="btnClearCoverFile" data-modal-action="clear-cover">Effacer</button>' : ''}
            </div>
          </div>
        </div>
        <div class="modal-footer">
          ${padHintsHtml([['lb rb', 'Onglets'], ['confirm', 'Choisir'], ['cancel', 'Fermer']])}
          <div class="modal-footer-actions">
            <button type="button" class="btn-secondary btn-compact" id="btnCancelManualForm" data-modal-action="cancel">Annuler</button>
            <button type="button" class="btn-play" style="height: 2.45rem; padding: 0 1.2rem; font-size: 0.86rem;" id="btnSubmitManualForm" data-modal-action="submit">
              ${isEditing ? 'Enregistrer' : 'Ajouter le jeu'}
            </button>
          </div>
        </div>
      `;
    } else if (lm.tab === 'folders') {
      const scan = lm.scanResult;
      const selectedCount = scan
        ? scan.candidates.filter((c) => Boolean(lm.selectedCandidates[c.exe_path])).length
        : 0;

      html += `
        <div class="modal-section-head">
          <p class="modal-note">Choisissez un dossier (ex. <span class="mono">D:\\Jeux</span>) : Vesper propose les jeux détectés et n’ajoute rien sans votre validation.</p>
          <button type="button" class="btn-secondary btn-compact" id="btnPickWatchedFolder" data-modal-action="pick-folder" ${lm.scanningFolder ? 'disabled' : ''}>
            ${lm.scanningFolder ? 'Analyse en cours…' : '+ Choisir un dossier…'}
          </button>
        </div>
      `;

      if (state.watchedFolders.length) {
        html += `<div class="setting-group-title" style="padding: 0; margin-top: 1rem;">Dossiers mémorisés</div><div class="modal-list">`;
        state.watchedFolders.forEach((folder, idx) => {
          const isScanning = lm.scanningFolder === folder;
          html += `
            <div class="modal-list-item">
              <div class="modal-item-main">
                <div class="modal-item-title mono">${escapeHtml(folder)}</div>
              </div>
              <div class="modal-item-actions">
                <button type="button" class="btn-secondary btn-compact" data-scan-folder-idx="${idx}" data-modal-action="scan-folder-${idx}" ${lm.scanningFolder ? 'disabled' : ''}>
                  ${isScanning ? 'Analyse…' : 'Analyser'}
                </button>
                <button type="button" class="btn-secondary btn-compact" data-remove-folder-idx="${idx}" data-modal-action="remove-folder-${idx}" ${lm.scanningFolder ? 'disabled' : ''}>
                  Retirer
                </button>
              </div>
            </div>
          `;
        });
        html += `</div>`;
      } else {
        html += `<p class="modal-note" style="margin-top: 0.9rem;">Aucun dossier mémorisé pour le moment.</p>`;
      }

      if (scan) {
        html += `
          <div class="modal-section-head" style="margin-top: 1.2rem;">
            <div>
              <div class="setting-group-title" style="padding: 0; margin: 0;">Candidats proposés — <span class="mono">${escapeHtml(scan.folder)}</span></div>
              ${scan.truncated ? '<p class="modal-note">Analyse limitée aux premiers fichiers du dossier pour rester rapide.</p>' : ''}
            </div>
            ${scan.candidates.length ? `
              <div class="modal-item-actions">
                <button type="button" class="btn-secondary btn-compact" id="btnTickAllCandidates" data-modal-action="tick-all">Tout cocher</button>
                <button type="button" class="btn-secondary btn-compact" id="btnUntickAllCandidates" data-modal-action="untick-all">Tout décocher</button>
              </div>
            ` : ''}
          </div>
        `;

        if (!scan.candidates.length) {
          html += `<p class="modal-note" style="margin-top: 0.65rem;">Aucun nouveau jeu trouvé dans ce dossier (les jeux déjà présents dans Vesper et les utilitaires sont ignorés).</p>`;
        } else {
          html += `<div class="modal-list">`;
          scan.candidates.forEach((c, idx) => {
            const checked = Boolean(lm.selectedCandidates[c.exe_path]);
            html += `
              <button type="button" class="candidate-row" data-cand-idx="${idx}" data-modal-action="cand-${idx}" role="checkbox" aria-checked="${checked}">
                <span class="candidate-check ${checked ? 'checked' : ''}">${checked ? '✓' : ''}</span>
                <div class="modal-item-main">
                  <div class="modal-item-title">${escapeHtml(c.title)}</div>
                  <div class="modal-item-sub mono">${escapeHtml(c.exe_path)} · ${escapeHtml(formatSizeMb(c.size_bytes))}</div>
                </div>
              </button>
            `;
          });
          html += `</div>`;
        }
      }

      html += `
        <div class="modal-footer">
          ${padHintsHtml([['lb rb', 'Onglets'], ['confirm', 'Valider'], ['cancel', 'Fermer']])}
          <div class="modal-footer-actions">
            <button type="button" class="btn-secondary btn-compact" id="btnCloseFoldersFooter" data-modal-action="close-folders">Fermer</button>
            ${scan && scan.candidates.length ? `
              <button type="button" class="btn-play" style="height: 2.45rem; padding: 0 1.2rem; font-size: 0.86rem;" id="btnAddSelectedCandidates" data-modal-action="add-selected" ${selectedCount === 0 ? 'disabled' : ''}>
                Ajouter la sélection (${selectedCount})
              </button>
            ` : ''}
          </div>
        </div>
      `;
    } else if (lm.tab === 'hidden') {
      html += `
        <div class="modal-section-head">
          <p class="modal-note">Les jeux masqués restent installés sur votre PC et n’apparaissent plus dans l’accueil Télé.</p>
          ${hiddenGames.length > 1 ? '<button type="button" class="btn-secondary btn-compact" id="btnUnhideAll" data-modal-action="unhide-all">Tout réafficher</button>' : ''}
        </div>
      `;

      if (!hiddenGames.length) {
        html += `<p class="modal-note" style="margin-top: 1rem;">Aucun jeu masqué. Pour masquer un jeu, ouvrez « Réglages télé du jeu ».</p>`;
      } else {
        html += `<div class="modal-list">`;
        hiddenGames.forEach((g, idx) => {
          html += `
            <div class="modal-list-item">
              <div class="modal-item-main">
                <div class="modal-item-title">${escapeHtml(g.title)}</div>
                <div class="modal-item-sub">${escapeHtml(g.store_name)}</div>
              </div>
              <div class="modal-item-actions">
                <button type="button" class="btn-secondary btn-compact" data-unhide-id="${escapeHtml(g.id)}" data-modal-action="unhide-${idx}">Réafficher</button>
              </div>
            </div>
          `;
        });
        html += `</div>`;
      }

      html += `
        <div class="modal-footer">
          ${padHintsHtml([['lb rb', 'Onglets'], ['confirm', 'Valider'], ['cancel', 'Fermer']])}
          <button type="button" class="btn-secondary btn-compact" id="btnCloseHiddenFooter" data-modal-action="close-hidden">Fermer</button>
        </div>
      `;
    }

    body.innerHTML = html;

    refreshGlyphs();

    const btnTopClose = document.getElementById('btnCloseLibModalTop');
    if (btnTopClose) btnTopClose.onclick = closeLibraryModal;

    body.querySelectorAll('[data-lib-tab]').forEach((tabBtn) => {
      tabBtn.onclick = () => {
        if (lm.tab === 'form') syncLibraryFormFromDom();
        lm.tab = tabBtn.getAttribute('data-lib-tab');
        if (lm.tab !== 'form') leaveManualEdit();
        lm.focusIndex = 0;
        renderLibraryModal();
      };
    });

    if (lm.tab === 'form') {
      const btnPickExe = document.getElementById('btnPickGameFile');
      if (btnPickExe) {
        btnPickExe.onclick = async () => {
          syncLibraryFormFromDom();
          if (!hasTauri) {
            showToast('Sélecteur natif disponible dans l’application Windows.');
            return;
          }
          try {
            const picked = await invokeBackend('pick_game_file');
            if (picked) {
              lm.form.exePath = picked.path || '';
              if (!lm.form.title.trim() && picked.suggested_title) {
                lm.form.title = picked.suggested_title;
              }
              if (!lm.form.arguments.trim() && picked.suggested_arguments) {
                lm.form.arguments = picked.suggested_arguments;
              }
              if (!lm.form.workingDir.trim() && picked.suggested_working_dir) {
                lm.form.workingDir = picked.suggested_working_dir;
              }
              renderLibraryModal();
            }
          } catch (err) {
            showToast(String(err), true);
          }
        };
      }

      const btnPickCover = document.getElementById('btnPickCoverFile');
      if (btnPickCover) {
        btnPickCover.onclick = async () => {
          syncLibraryFormFromDom();
          if (!hasTauri) {
            showToast('Sélecteur natif disponible dans l’application Windows.');
            return;
          }
          try {
            const path = await invokeBackend('pick_cover_image');
            if (path) {
              lm.form.coverPath = path;
              renderLibraryModal();
            }
          } catch (err) {
            showToast(String(err), true);
          }
        };
      }

      const btnClearCover = document.getElementById('btnClearCoverFile');
      if (btnClearCover) {
        btnClearCover.onclick = () => {
          syncLibraryFormFromDom();
          lm.form.coverPath = '';
          renderLibraryModal();
        };
      }

      const btnCancel = document.getElementById('btnCancelManualForm');
      if (btnCancel) btnCancel.onclick = closeLibraryModal;

      const btnSubmit = document.getElementById('btnSubmitManualForm');
      if (btnSubmit) {
        btnSubmit.onclick = async () => {
          syncLibraryFormFromDom();
          const input = {
            title: (lm.form.title || '').trim(),
            exe_path: (lm.form.exePath || '').trim(),
            arguments: (lm.form.arguments || '').trim() || null,
            working_dir: (lm.form.workingDir || '').trim() || null,
            cover_path: (lm.form.coverPath || '').trim() || null,
            install_dir: null
          };
          if (!hasTauri) {
            showToast('Ajout de jeu disponible dans l’application Windows.');
            return;
          }
          try {
            const update = lm.editingId
              ? await invokeBackend('update_manual_game', { id: lm.editingId, input })
              : await invokeBackend('add_manual_game', { input });
            applyLibrarySettingsUpdate(update);
            const savedTitle = input.title;
            const wasEdit = Boolean(lm.editingId);
            closeLibraryModal();
            if (!wasEdit) {
              state.screen = 'library';
              state.activeFilter = 'manual';
              state.selectedIndex = 0;
              renderStage();
            }
            showToast(wasEdit ? `« ${savedTitle} » mis à jour.` : `« ${savedTitle} » ajouté à Vesper.`);
          } catch (err) {
            showToast(String(err), true);
          }
        };
      }
    } else if (lm.tab === 'folders') {
      const scanFolder = async (folder) => {
        if (!hasTauri) return;
        lm.scanningFolder = folder;
        renderLibraryModal();
        try {
          const result = await invokeBackend('scan_watched_folder', { folder });
          lm.scanResult = result;
          lm.selectedCandidates = {};
          if (result.candidates.length) {
            showToast(`${result.candidates.length} candidat(s) proposé(s) — cochez ceux à ajouter.`);
          } else {
            showToast('Aucun nouveau jeu détecté dans ce dossier.');
          }
        } catch (err) {
          showToast(String(err), true);
        } finally {
          lm.scanningFolder = null;
          renderLibraryModal();
        }
      };

      const btnPickFolder = document.getElementById('btnPickWatchedFolder');
      if (btnPickFolder) {
        btnPickFolder.onclick = async () => {
          if (!hasTauri) {
            showToast('Analyse de dossier disponible dans l’application Windows.');
            return;
          }
          try {
            const folder = await invokeBackend('pick_watched_folder');
            if (!folder) return;
            const updatedSettings = await invokeBackend('add_watched_folder', { folder });
            if (updatedSettings) {
              state.watchedFolders = updatedSettings.watched_folders || [];
            }
            await scanFolder(folder);
          } catch (err) {
            showToast(String(err), true);
          }
        };
      }

      body.querySelectorAll('[data-scan-folder-idx]').forEach((btn) => {
        btn.onclick = () => {
          const idx = Number(btn.getAttribute('data-scan-folder-idx'));
          const folder = state.watchedFolders[idx];
          if (folder) scanFolder(folder);
        };
      });

      body.querySelectorAll('[data-remove-folder-idx]').forEach((btn) => {
        btn.onclick = async () => {
          const idx = Number(btn.getAttribute('data-remove-folder-idx'));
          const folder = state.watchedFolders[idx];
          if (!folder || !hasTauri) return;
          try {
            const updatedSettings = await invokeBackend('remove_watched_folder', { folder });
            state.watchedFolders = (updatedSettings && updatedSettings.watched_folders) || [];
            if (lm.scanResult && lm.scanResult.folder === folder) {
              lm.scanResult = null;
              lm.selectedCandidates = {};
            }
            renderLibraryModal();
            showToast('Dossier retiré de la liste (aucun fichier supprimé).');
          } catch (err) {
            showToast(String(err), true);
          }
        };
      });

      const btnTickAll = document.getElementById('btnTickAllCandidates');
      if (btnTickAll && lm.scanResult) {
        btnTickAll.onclick = () => {
          lm.scanResult.candidates.forEach((c) => {
            lm.selectedCandidates[c.exe_path] = true;
          });
          renderLibraryModal();
        };
      }

      const btnUntickAll = document.getElementById('btnUntickAllCandidates');
      if (btnUntickAll) {
        btnUntickAll.onclick = () => {
          lm.selectedCandidates = {};
          renderLibraryModal();
        };
      }

      body.querySelectorAll('[data-cand-idx]').forEach((rowBtn) => {
        rowBtn.onclick = () => {
          if (!lm.scanResult) return;
          const idx = Number(rowBtn.getAttribute('data-cand-idx'));
          const cand = lm.scanResult.candidates[idx];
          if (!cand) return;
          lm.selectedCandidates[cand.exe_path] = !lm.selectedCandidates[cand.exe_path];
          renderLibraryModal();
        };
      });

      const btnAddSelected = document.getElementById('btnAddSelectedCandidates');
      if (btnAddSelected && lm.scanResult) {
        btnAddSelected.onclick = async () => {
          const chosen = lm.scanResult.candidates.filter((c) => Boolean(lm.selectedCandidates[c.exe_path]));
          if (!chosen.length || !hasTauri) return;
          const inputs = chosen.map((c) => ({
            title: c.title,
            exe_path: c.exe_path,
            arguments: null,
            working_dir: null,
            cover_path: null,
            install_dir: c.install_dir || null
          }));
          try {
            const update = await invokeBackend('add_manual_games_batch', { inputs });
            applyLibrarySettingsUpdate(update);
            const addedSet = new Set(chosen.map((c) => c.exe_path));
            lm.scanResult.candidates = lm.scanResult.candidates.filter((c) => !addedSet.has(c.exe_path));
            lm.selectedCandidates = {};
            renderLibraryModal();
            showToast(`${chosen.length} jeu(x) ajouté(s) à Vesper.`);
          } catch (err) {
            showToast(String(err), true);
          }
        };
      }

      const btnCloseFolders = document.getElementById('btnCloseFoldersFooter');
      if (btnCloseFolders) btnCloseFolders.onclick = closeLibraryModal;
    } else if (lm.tab === 'hidden') {
      const btnUnhideAll = document.getElementById('btnUnhideAll');
      if (btnUnhideAll) {
        btnUnhideAll.onclick = async () => {
          if (!hasTauri) return;
          try {
            const update = await invokeBackend('unhide_all_games');
            applyLibrarySettingsUpdate(update);
            renderLibraryModal();
            showToast('Tous les jeux masqués ont été réaffichés.');
          } catch (err) {
            showToast(String(err), true);
          }
        };
      }

      body.querySelectorAll('[data-unhide-id]').forEach((btn) => {
        btn.onclick = async () => {
          const gameId = btn.getAttribute('data-unhide-id');
          if (!gameId || !hasTauri) return;
          try {
            const update = await invokeBackend('set_game_hidden', { gameId, hidden: false });
            applyLibrarySettingsUpdate(update);
            renderLibraryModal();
            showToast('Jeu réaffiché dans votre bibliothèque.');
          } catch (err) {
            showToast(String(err), true);
          }
        };
      });

      const btnCloseHidden = document.getElementById('btnCloseHiddenFooter');
      if (btnCloseHidden) btnCloseHidden.onclick = closeLibraryModal;
    }

    applyLibraryModalFocus();
  }

  /* =========================================================
     ASSISTANT PREMIÈRE UTILISATION (1 SEULE FOIS)
     ========================================================= */

  function openSetupWizard() {
    state.setupOpen = true;
    state.setupStep = 0;
    state.setupFocusIndex = 0;
    renderSetupWizard();
    document.getElementById('setupModal').classList.add('open');
    refreshHardware();
  }

  function closeSetupWizard() {
    state.setupOpen = false;
    document.getElementById('setupModal').classList.remove('open');
  }

  function getSetupStepChoices() {
    const gp = state.globalProfile;
    if (state.setupStep === 0) {
      return state.hardware.displays.map((d) => ({
        title: d.label,
        sub: `${d.current_width}×${d.current_height} · ${d.current_hz} Hz`,
        badge: d.is_active ? (d.is_primary ? 'Principal' : 'Actif') : 'Déconnecté / Virtuel',
        badgeOk: !d.is_active,
        apply: () => {
          gp.target_display = d.id;
          gp.target_display_name = d.name;
          state.setupStep = 1;
          state.setupFocusIndex = 0;
        }
      }));
    }
    if (state.setupStep === 1) {
      return availableResolutions().map((r) => ({
        title: formatRes(r),
        sub: r === '3840x2160' ? '4K Ultra HD' : r === '2560x1440' ? 'QHD 1440p' : r === '1920x1080' ? 'Full HD 1080p' : 'Laisser la résolution par défaut',
        badge: gp.resolution === r ? 'Sélectionné' : '',
        badgeOk: gp.resolution === r,
        apply: () => {
          gp.resolution = r;
          state.setupStep = 2;
          state.setupFocusIndex = 0;
        }
      }));
    }
    if (state.setupStep === 2) {
      return availableRefreshRates().map((hz) => ({
        title: hz === 0 ? 'Fréquence native de la télé' : `${hz} Hz`,
        sub: hz >= 120 ? 'Très fluide (HDMI 2.1 / Écran rapide)' : hz === 60 ? 'Standard téléviseur' : 'Fréquence supportée',
        badge: gp.refresh_hz === hz ? 'Sélectionné' : '',
        badgeOk: gp.refresh_hz === hz,
        apply: () => {
          gp.refresh_hz = hz;
          state.setupStep = 3;
          state.setupFocusIndex = 0;
        }
      }));
    }
    if (state.setupStep === 3) {
      return [
        {
          title: 'Oui — Activer le HDR',
          sub: 'Active automatiquement HDR10 sur la télé et le recoupe au retour bureau',
          badge: 'Recommandé OLED',
          badgeOk: true,
          apply: () => {
            gp.hdr_mode = 'on';
            state.setupStep = 4;
            state.setupFocusIndex = 0;
          }
        },
        {
          title: 'Non — Rester en SDR',
          sub: 'Force le mode SDR standard sur la télé',
          badge: '',
          badgeOk: false,
          apply: () => {
            gp.hdr_mode = 'off';
            state.setupStep = 4;
            state.setupFocusIndex = 0;
          }
        },
        {
          title: 'Ne pas modifier',
          sub: 'Garde le réglage HDR actuel de Windows',
          badge: '',
          badgeOk: false,
          apply: () => {
            gp.hdr_mode = 'keep';
            state.setupStep = 4;
            state.setupFocusIndex = 0;
          }
        }
      ];
    }
    if (state.setupStep === 4) {
      const audioChoices = state.hardware.audio_outputs.map((a) => ({
        title: a.name,
        sub: a.is_default ? 'Sortie Windows actuelle par défaut' : 'Sortie audio détectée sur ce PC',
        badge: gp.audio_device_id === a.id ? 'Sélectionné' : (a.is_default ? 'Actuel' : ''),
        badgeOk: gp.audio_device_id === a.id,
        apply: () => {
          gp.audio_device_id = a.id;
          state.setupStep = 5;
          state.setupFocusIndex = 0;
        }
      }));
      audioChoices.unshift({
        title: 'Son de la télé (automatique)',
        sub: 'Vesper trouve la sortie de votre télé dès qu’elle s’allume, même si elle est éteinte maintenant',
        badge: gp.audio_device_id === 'tv_auto' ? 'Sélectionné' : 'Recommandé',
        badgeOk: true,
        apply: () => {
          gp.audio_device_id = 'tv_auto';
          state.setupStep = 5;
          state.setupFocusIndex = 0;
        }
      });
      audioChoices.push({
        title: 'Ne pas changer le son',
        sub: 'Garde la sortie audio actuelle de Windows',
        badge: gp.audio_device_id === 'keep' ? 'Sélectionné' : '',
        badgeOk: gp.audio_device_id === 'keep',
        apply: () => {
          gp.audio_device_id = 'keep';
          state.setupStep = 5;
          state.setupFocusIndex = 0;
        }
      });
      return audioChoices;
    }
    return [
      {
        title: 'Passer sur la Télé maintenant',
        sub: 'Enregistre ces choix et bascule immédiatement l’affichage sur votre Télé',
        badge: '1 clic',
        badgeOk: true,
        apply: async () => {
          gp.setup_completed = true;
          if (hasTauri) {
            await invokeBackend('save_global_profile', { profile: gp }).catch(() => {});
          }
          closeSetupWizard();
          renderStage();
          await toggleTvModeHardware();
        }
      },
      {
        title: 'Enregistrer et rester sur cet écran',
        sub: 'Vous n’aurez plus besoin d’ouvrir les réglages : cliquez sur « Passer sur la Télé » quand vous voudrez',
        badge: '',
        badgeOk: false,
        apply: async () => {
          gp.setup_completed = true;
          if (hasTauri) {
            await invokeBackend('save_global_profile', { profile: gp }).catch(() => {});
          }
          closeSetupWizard();
          renderStage();
          showToast('Télé configurée. Tout se modifie dans Réglages.');
        }
      }
    ];
  }

  function renderSetupWizard() {
    const body = document.getElementById('setupBody');
    const choices = getSetupStepChoices();
    if (state.setupFocusIndex >= choices.length) {
      state.setupFocusIndex = Math.max(0, choices.length - 1);
    }

    const titles = [
      ['Étape 1 sur 5', 'Quel est l’écran de votre Télé ?', 'Tous vos écrans Windows apparaissent ici, y compris les écrans virtuels ou actuellement déconnectés.'],
      ['Étape 2 sur 5', 'Quelle résolution sur la Télé ?', 'Sera appliquée automatiquement à chaque passage Bureau → Télé.'],
      ['Étape 3 sur 5', 'Quelle fréquence (Hz) ?', 'Choisissez le taux de rafraîchissement souhaité sur votre Télé.'],
      ['Étape 4 sur 5', 'Activer le HDR sur la Télé ?', 'Vous pourrez toujours ajuster ce choix jeu par jeu plus tard si besoin.'],
      ['Étape 5 sur 5', 'Quelle sortie audio pour la Télé ?', 'Vesper basculera automatiquement le son sur cette sortie puis remettra votre casque/enceintes au retour bureau.'],
      ['Configuration terminée', 'Votre passage Bureau → Télé est prêt', `${(findDisplay(state.globalProfile.target_display) || {}).label || 'Télé'} · ${formatRes(state.globalProfile.resolution)} · ${formatHz(state.globalProfile.refresh_hz)} · ${formatHdr(state.globalProfile.hdr_mode)} · ${findAudioName(state.globalProfile.audio_device_id)}`]
    ];
    const [prog, heading, sub] = titles[state.setupStep] || titles[0];

    let html = `
      <div>
        <div class="setup-progress mono">${escapeHtml(prog)}</div>
        <h2 class="setup-title">${escapeHtml(heading)}</h2>
        <p class="setup-sub">${escapeHtml(sub)}</p>
      </div>
      <div class="setup-options">
    `;

    choices.forEach((c, idx) => {
      html += `
        <button type="button" class="setup-choice ${idx === state.setupFocusIndex ? 'focused-row' : ''}" data-sidx="${idx}">
          <div>
            <div style="font-weight: 600; font-size: 0.94rem;">${escapeHtml(c.title)}</div>
            <div style="font-size: 0.78rem; color: var(--ink-muted); margin-top: 0.15rem;">${escapeHtml(c.sub)}</div>
          </div>
          ${c.badge ? `<span class="setup-badge ${c.badgeOk ? 'ok' : ''}">${escapeHtml(c.badge)}</span>` : ''}
        </button>
      `;
    });

    html += `</div><div class="setup-footer">`;
    if (state.setupStep > 0) {
      html += `<button type="button" class="btn-secondary" style="height: 2.4rem; font-size: 0.82rem;" id="btnSetupPrev"><span class="pad-glyph" data-pad-btn="cancel"></span>Retour</button>`;
    } else {
      html += `<button type="button" class="btn-secondary" style="height: 2.4rem; font-size: 0.82rem;" id="btnSetupRefreshDisplays"><span class="pad-glyph" data-pad-btn="north"></span>Actualiser les écrans</button>`;
    }
    html += `${padHintsHtml([['confirm', 'Valider']])}</div>`;

    body.innerHTML = html;
    refreshGlyphs();

    body.querySelectorAll('.setup-choice').forEach((btn) => {
      btn.onclick = async () => {
        const idx = Number(btn.getAttribute('data-sidx'));
        state.setupFocusIndex = idx;
        await choices[idx].apply();
        if (state.setupOpen) renderSetupWizard();
      };
    });

    const prevBtn = document.getElementById('btnSetupPrev');
    if (prevBtn) {
      prevBtn.onclick = () => {
        state.setupStep = Math.max(0, state.setupStep - 1);
        state.setupFocusIndex = 0;
        renderSetupWizard();
      };
    }

    const refBtn = document.getElementById('btnSetupRefreshDisplays');
    if (refBtn) {
      refBtn.onclick = async () => {
        await refreshHardware();
        showToast('Écrans et sorties audio actualisés.');
      };
    }
  }

  /* Routeur d'action manette unifié (appelé par Rust `vesper://pad` ET en secours par Web Gamepad API) */
  function dispatchControllerAction(action, brand) {
    if (brand && state.detectedPadBrand !== brand) {
      state.detectedPadBrand = brand;
      refreshGlyphs();
    }
    if (action === 'connected') {
      refreshBattery();
      return;
    }
    if (state.busyMessage) return;

    state.usingPad = true;
    document.getElementById('librarySearch').blur();
    withFeedback(action, () => runPadAction(action));
  }

  function runPadAction(action) {
    if (action === 'guide') {
      leaveLaunch();
      toggleQuickMenu();
      return;
    }
    if (state.launching) {
      launchScreenAction(action);
      return;
    }
    if (state.viewer && !state.confirmModal.open) {
      viewerAction(action);
      return;
    }
    if (window.VesperKeyboard.handle(action)) {
      if (window.VesperKeyboard.isOpen()) refreshGlyphs();
      return;
    }

    if (state.launchModeModal.open) {
      if (action === 'cancel') {
        closeLaunchModeModal();
      } else if (action === 'up' || action === 'down' || action === 'left' || action === 'right') {
        state.launchModeModal.focusIndex = state.launchModeModal.focusIndex === 0 ? 1 : 0;
        renderLaunchModeModal();
      } else if (action === 'confirm') {
        confirmLaunchModeChoice(state.launchModeModal.focusIndex === 0 ? 'tv' : 'desktop');
      }
      return;
    }

    if (state.confirmModal.open) {
      if (action === 'cancel') {
        closeConfirmModal();
      } else if (action === 'left' || action === 'right' || action === 'up' || action === 'down') {
        state.confirmModal.focusIndex = state.confirmModal.focusIndex === 0 ? 1 : 0;
        renderConfirmModal();
      } else if (action === 'confirm') {
        const btn = document.getElementById(
          state.confirmModal.focusIndex === 1 ? 'btnConfirmOk' : 'btnConfirmCancel'
        );
        if (btn) btn.click();
      }
      return;
    }

    if (state.libraryModal.open) {
      const modalTabs = ['form', 'folders', 'hidden'];
      if (action === 'cancel') {
        closeLibraryModal();
      } else if (action === 'lb' || action === 'rb') {
        if (state.libraryModal.tab === 'form') syncLibraryFormFromDom();
        const curIdx = modalTabs.indexOf(state.libraryModal.tab);
        const delta = action === 'rb' ? 1 : -1;
        state.libraryModal.tab = modalTabs[(curIdx + delta + modalTabs.length) % modalTabs.length];
        if (state.libraryModal.tab !== 'form') leaveManualEdit();
        state.libraryModal.focusIndex = 0;
        renderLibraryModal();
      } else if (action === 'down' || action === 'right') {
        const els = getLibraryModalActionElements();
        if (els.length) {
          state.libraryModal.focusIndex = (state.libraryModal.focusIndex + 1) % els.length;
          applyLibraryModalFocus();
        }
      } else if (action === 'up' || action === 'left') {
        const els = getLibraryModalActionElements();
        if (els.length) {
          state.libraryModal.focusIndex = (state.libraryModal.focusIndex - 1 + els.length) % els.length;
          applyLibraryModalFocus();
        }
      } else if (action === 'confirm') {
        const els = getLibraryModalActionElements();
        const target = els[state.libraryModal.focusIndex];
        if (target && target.tagName === 'INPUT') openKeyboardFor(target);
        else if (target && !target.disabled) target.click();
      }
      return;
    }

    if (state.setupOpen) {
      const choices = getSetupStepChoices();
      if (action === 'down' && choices.length) {
        state.setupFocusIndex = (state.setupFocusIndex + 1) % choices.length;
        renderSetupWizard();
      } else if (action === 'up' && choices.length) {
        state.setupFocusIndex = (state.setupFocusIndex - 1 + choices.length) % choices.length;
        renderSetupWizard();
      } else if (action === 'confirm' && choices[state.setupFocusIndex]) {
        Promise.resolve(choices[state.setupFocusIndex].apply()).then(() => {
          if (state.setupOpen) renderSetupWizard();
        });
      } else if (action === 'north' && state.setupStep === 0) {
        document.getElementById('btnSetupRefreshDisplays').click();
      } else if (action === 'cancel' && state.setupStep > 0) {
        state.setupStep -= 1;
        state.setupFocusIndex = 0;
        renderSetupWizard();
      }
      return;
    }

    if (state.quickMenu.open) {
      if (action === 'cancel') quickMenuBack();
      else if (['left', 'right', 'up', 'down'].includes(action)) quickMenuDirection(action);
      else if (action === 'confirm') runQuickItem(state.quickMenu.index);
      return;
    }

    if (state.settings.mode) {
      settingsAction(action);
      return;
    }

    if (action === 'menu') openSettings('global');
    else if (['left', 'right', 'up', 'down'].includes(action)) moveSelection(action);
    else if (action === 'confirm') confirmFocus();
    else if (action === 'cancel') goBack();
    else if (state.screen === 'home' && (action === 'lb' || action === 'rb')) showScreen('library');
    else if (state.screen === 'library' && action === 'lb') {
      // Avant le premier filtre, il y a l'écran Jeux
      if (state.activeFilter === 'all') showScreen('home');
      else switchStoreFilter(-1);
    } else if (state.screen === 'library' && action === 'rb') switchStoreFilter(1);
    else if (action === 'north') openSettings('game');
    else if (action === 'west') openSearch();
    else if (action === 'lt' || action === 'rt') movePage(action === 'rt' ? 1 : -1);
  }

  function bindEvents() {
    document.querySelectorAll('[data-screen]').forEach((btn) => {
      btn.onclick = () => showScreen(btn.getAttribute('data-screen'));
    });
    document.getElementById('btnSearch').onclick = openSearch;
    document.getElementById('btnSort').onclick = cycleLibrarySort;
    document.getElementById('nextRow').onclick = () => changeHomeRow(1);
    document.getElementById('btnOpenSettings').onclick = () => openSettings('global');
    document.getElementById('btnProfile').onclick = () => openSettings('profile');
    document.getElementById('btnUpdates').onclick = () => openSettings('updates');
    document.getElementById('btnMusic').onclick = () => openSettings('music');
    document.getElementById('btnGameOptions').onclick = () => openSettings('game');
    // Entrée agit sur le choix de Vesper, pas sur le dernier bouton cliqué à la souris
    document.querySelector('.tv-stage').addEventListener('click', (e) => {
      const btn = e.target.closest('button');
      if (btn) btn.blur();
    });
    document.getElementById('launchScreen').onclick = (e) => {
      const choice = e.target.closest('[data-launch]');
      if (choice) LAUNCH_CHOICES[Number(choice.getAttribute('data-launch'))].run();
    };
    document.getElementById('quickMenu').onclick = (e) => {
      const item = e.target.closest('[data-quick]');
      if (item) runQuickItem(Number(item.getAttribute('data-quick')));
      else closeQuickMenu();
    };

    // Image introuvable ou hors ligne : garder la case vide
    document.getElementById('settingsRows').addEventListener('error', (e) => e.target.remove(), true);
    document.getElementById('settingsView').onclick = (e) => {
      const btn = e.target.closest('button');
      if (btn) btn.blur();
      const { picker } = state.settings;
      if (picker) {
        const pick = e.target.closest('[data-pick]');
        if (pick) confirmSettingsPicker(Number(pick.getAttribute('data-pick')));
        else if (!e.target.closest('.settings-picker-panel')) closeSettingsPicker();
      } else if (e.target.closest('[data-player-action]')) {
        const target = e.target.closest('[data-player-action]');
        const act = target.getAttribute('data-player-action');
        state.settings.zone = 'rows';
        state.settings.playerFocus = act;
        if (act === 'volume') {
          const rect = target.getBoundingClientRect();
          const delta = e.clientX - rect.left < rect.width / 2 ? -VOLUME_STEP : VOLUME_STEP;
          musicCommand('music_volume', { delta });
        } else {
          runApplePlayerAction(act);
        }
      } else if (!btn) {
        return;
      } else if (btn.id === 'btnSettingsBack') {
        leaveSettings();
      } else if (btn.hasAttribute('data-category')) {
        showSettingsCategory(Number(btn.getAttribute('data-category')), 'categories');
      } else if (btn.hasAttribute('data-row')) {
        activateSettingsRow(Number(btn.getAttribute('data-row')));
      }
    };
    document.getElementById('libraryModal').onclick = (e) => {
      if (e.target && e.target.id === 'libraryModal') closeLibraryModal();
    };
    document.getElementById('confirmModal').onclick = (e) => {
      if (e.target && e.target.id === 'confirmModal') closeConfirmModal();
    };
    document.getElementById('launchModeModal').onclick = (e) => {
      if (e.target && e.target.id === 'launchModeModal') closeLaunchModeModal();
    };

    document.getElementById('btnPlay').onclick = activatePrimaryAction;

    document.getElementById('btnAddGame').onclick = openAddGame;
    document.getElementById('btnToggleTvMode').onclick = toggleTvModeHardware;
    document.getElementById('btnRecoverDesktop').onclick = recoverDesktop;

    document.getElementById('storeTabList').addEventListener('click', (e) => {
      const tab = e.target.closest('[data-filter]');
      if (!tab) return;
      state.activeFilter = tab.getAttribute('data-filter');
      state.selectedIndex = 0;
      renderStage();
    });
    document.getElementById('gameRail').addEventListener('click', (e) => {
      const card = e.target.closest('.poster');
      if (!card) return;
      const idx = Number(card.getAttribute('data-idx'));
      state.zone = 'cards';
      if (state.selectedIndex === idx) {
        activatePrimaryAction();
      } else {
        state.selectedIndex = idx;
        renderStage();
      }
    });
    const search = document.getElementById('librarySearch');
    search.addEventListener('input', () => setSearchQuery(search.value));
    search.addEventListener('keydown', (e) => {
      if (e.key === 'Escape') {
        clearSearch();
      } else if (e.key === 'Enter' || e.key === 'ArrowDown') {
        search.blur(); // les flèches et Entrée agissent alors sur les résultats
      } else if (e.ctrlKey && e.key.toLowerCase() === 'f') {
        search.select();
      } else {
        return;
      }
      e.preventDefault();
      e.stopPropagation();
    });

    // Le vrai clavier prend le relais de celui à l'écran, sans perdre le texte
    window.addEventListener(
      'keydown',
      (e) => {
        state.usingPad = false;
        if (!window.VesperKeyboard.isOpen()) return;
        const input = document.querySelector('.typing');
        if (e.key === 'Escape' || !input) closeKeyboard();
        else {
          window.VesperKeyboard.close();
          document.body.classList.remove('keyboard-open');
          input.classList.remove('typing');
          input.focus();
        }
        if (e.key === 'Escape') {
          e.preventDefault();
          e.stopPropagation();
        }
      },
      true
    );
    window.addEventListener('mousemove', (e) => {
      // L'apparition d'une fenêtre envoie des mouvements nuls
      if (e.movementX || e.movementY) state.usingPad = false;
    });

    window.addEventListener('keydown', (e) => {
      if (state.busyMessage) {
        e.preventDefault();
        return;
      }
      if (document.activeElement && document.activeElement.tagName === 'INPUT') {
        if (e.key === 'Escape') {
          document.activeElement.blur();
          if (state.launchModeModal.open) closeLaunchModeModal();
          else if (state.confirmModal.open) closeConfirmModal();
          else if (state.libraryModal.open) closeLibraryModal();
          else if (state.settings.picker) closeSettingsPicker();
        } else if (e.key === 'Enter' && document.activeElement.id === 'settingsInput') {
          e.preventDefault();
          confirmSettingsPicker(0);
        }
        return;
      }
      if (e.key === 'F11') {
        e.preventDefault();
        toggleFullscreenWindow();
        return;
      }

      if (state.launching) {
        e.preventDefault();
        const action = SETTINGS_KEYS[e.key];
        if (action) withFeedback(action, () => launchScreenAction(action));
        return;
      }

      if (state.viewer && !state.confirmModal.open) {
        e.preventDefault();
        const action = e.key === 'Delete' ? 'west' : SETTINGS_KEYS[e.key];
        if (action) withFeedback(action, () => viewerAction(action));
        return;
      }

      if (state.launchModeModal.open) {
        if (e.key === 'Escape') {
          e.preventDefault();
          closeLaunchModeModal();
        } else if (
          e.key === 'ArrowUp' ||
          e.key === 'ArrowDown' ||
          e.key === 'ArrowLeft' ||
          e.key === 'ArrowRight'
        ) {
          e.preventDefault();
          state.launchModeModal.focusIndex = state.launchModeModal.focusIndex === 0 ? 1 : 0;
          renderLaunchModeModal();
        } else if (e.key === 'Enter' || e.key === ' ') {
          e.preventDefault();
          confirmLaunchModeChoice(state.launchModeModal.focusIndex === 0 ? 'tv' : 'desktop');
        }
        return;
      }

      if (state.confirmModal.open) {
        if (e.key === 'Escape') {
          e.preventDefault();
          closeConfirmModal();
        } else if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') {
          e.preventDefault();
          state.confirmModal.focusIndex = state.confirmModal.focusIndex === 0 ? 1 : 0;
          renderConfirmModal();
        } else if (e.key === 'Enter') {
          e.preventDefault();
          const btn = document.getElementById(
            state.confirmModal.focusIndex === 1 ? 'btnConfirmOk' : 'btnConfirmCancel'
          );
          if (btn) btn.click();
        }
        return;
      }

      if (state.libraryModal.open) {
        if (e.key === 'Escape') {
          e.preventDefault();
          closeLibraryModal();
        }
        return;
      }

      if (state.setupOpen) {
        const choices = getSetupStepChoices();
        if (e.key === 'ArrowDown' && choices.length) {
          e.preventDefault();
          state.setupFocusIndex = (state.setupFocusIndex + 1) % choices.length;
          renderSetupWizard();
        } else if (e.key === 'ArrowUp' && choices.length) {
          e.preventDefault();
          state.setupFocusIndex = (state.setupFocusIndex - 1 + choices.length) % choices.length;
          renderSetupWizard();
        } else if ((e.key === 'Enter' || e.key === ' ') && choices[state.setupFocusIndex]) {
          e.preventDefault();
          Promise.resolve(choices[state.setupFocusIndex].apply()).then(() => {
            if (state.setupOpen) renderSetupWizard();
          });
        } else if ((e.key === 'Escape' || e.key === 'Backspace') && state.setupStep > 0) {
          e.preventDefault();
          state.setupStep -= 1;
          state.setupFocusIndex = 0;
          renderSetupWizard();
        }
        return;
      }

      if (state.quickMenu.open) {
        e.preventDefault();
        if (e.key === 'Escape' || e.key === 'Backspace') quickMenuBack();
        else if (e.key.startsWith('Arrow')) quickMenuDirection(e.key.slice(5).toLowerCase());
        else if (e.key === 'Enter' || e.key === ' ') runQuickItem(state.quickMenu.index);
        return;
      }

      if (state.settings.mode) {
        if (e.ctrlKey || e.altKey || e.metaKey) return;
        const action = SETTINGS_KEYS[e.key.length === 1 ? e.key.toLowerCase() : e.key];
        e.preventDefault();
        if (action) withFeedback(action, () => settingsAction(action));
        return;
      }

      if (e.key === '/' || (e.ctrlKey && !e.altKey && e.key.toLowerCase() === 'f')) {
        e.preventDefault();
        openSearch();
        return;
      }
      // Ctrl+Alt+B, Ctrl+R… ne sont pas les raccourcis à une lettre ci-dessous
      if ((e.ctrlKey || e.altKey || e.metaKey) && !e.getModifierState('AltGraph')) return;

      const arrows = { ArrowLeft: 'left', ArrowRight: 'right', ArrowUp: 'up', ArrowDown: 'down' };
      if (arrows[e.key]) {
        e.preventDefault();
        withFeedback(arrows[e.key], () => moveSelection(arrows[e.key]));
      } else if (e.key === 'PageDown' || e.key === 'PageUp') {
        e.preventDefault();
        withFeedback('rt', () => movePage(e.key === 'PageDown' ? 1 : -1));
      } else if (state.screen === 'library' && (e.key.toLowerCase() === 'q' || e.key === '[')) {
        switchStoreFilter(-1);
      } else if (state.screen === 'library' && (e.key.toLowerCase() === 'e' || e.key === ']')) {
        switchStoreFilter(1);
      } else if (e.key === 'Enter') {
        e.preventDefault();
        confirmFocus();
      } else if (e.key.toLowerCase() === 'y') {
        openSettings('game');
      } else if (e.key === 'Tab' || e.key.toLowerCase() === 'm') {
        e.preventDefault();
        openSettings('global');
      } else if (e.key === 'Escape' || e.key.toLowerCase() === 'b') {
        goBack();
      }
    });

    // Écoute des événements natifs envoyés par Rust (manettes & jaquettes téléchargées en tâche de fond)
    if (hasTauri && window.__TAURI__.event) {
      window.__TAURI__.event.listen('vesper://pad', (ev) => {
        if (ev && ev.payload) {
          dispatchControllerAction(ev.payload.action, ev.payload.brand);
        }
      });

      window.__TAURI__.event.listen('vesper://pointer', (ev) => {
        state.pointer = Boolean(ev && ev.payload && ev.payload.active);
        if (state.quickMenu.open) renderQuickMenu();
      });

      window.__TAURI__.event.listen('vesper://played', loadPlayTime);

      window.__TAURI__.event.listen('vesper://clip', (ev) => {
        if (!ev || !ev.payload) return;
        if (ev.payload.Ok) clipSaved(ev.payload.Ok);
        else if (ev.payload.Err) showToast(ev.payload.Err, true);
      });

      window.__TAURI__.event.listen('vesper://updates', (ev) => {
        if (ev) applyUpdates(ev.payload);
      });

      window.__TAURI__.event.listen('vesper://launch', (ev) => {
        if (ev && ev.payload) applyLaunchState(ev.payload);
      });

      window.__TAURI__.event.listen('vesper://guide-over-game', () => {
        closeLaunchScreen();
        if (!state.quickMenu.open) toggleQuickMenu();
      });

      window.__TAURI__.event.listen('vesper://cover-ready', (ev) => {
        if (!ev || !ev.payload) return;
        const { game_id, cover_data_url, hero_data_url, logo_data_url, details } = ev.payload;
        const target = state.games.find((g) => g.id === game_id);
        if (target) {
          if (cover_data_url) target.cover_data_url = cover_data_url;
          if (hero_data_url) target.hero_data_url = hero_data_url;
          if (logo_data_url) target.logo_data_url = logo_data_url;
          if (details) target.details = details;
          renderSoon(game_id);
        }
      });

      window.__TAURI__.event.listen('vesper://tv-state', (ev) => {
        if (!ev || !ev.payload) return;
        state.tvStatus = ev.payload;
        renderStage();
        if (ev.payload.last_actions && ev.payload.last_actions.length) {
          showToast(ev.payload.last_actions[0]);
        }
      });

      window.__TAURI__.event.listen('vesper://tv-audio', (ev) => {
        if (!ev || !ev.payload) return;
        showToast(ev.payload.message, !ev.payload.ok);
      });

      window.__TAURI__.event.listen('vesper://watched-candidates', (ev) => {
        if (ev && ev.payload) applyWatchedCandidates(ev.payload);
      });

      window.__TAURI__.event.listen('vesper://hotkeys', (ev) => {
        if (!ev || !ev.payload) return;
        state.hotkeyWarning = ev.payload.warning || null;
        if (state.hotkeyWarning) showToast(state.hotkeyWarning, true);
        if (state.settings.mode === 'global') refreshSettings();
      });

      window.__TAURI__.event.listen('vesper://tv-busy', (ev) => {
        if (!ev || !ev.payload) return;
        setBusy(ev.payload.busy ? (ev.payload.message || 'Changement en cours…') : null);
      });

      window.__TAURI__.event.listen('vesper://tv-error', (ev) => {
        if (!ev || !ev.payload || !ev.payload.message) return;
        showToast(ev.payload.message, true);
      });
    }
  }

  // Les jaquettes arrivent par dizaines : un seul affichage pour toutes celles d'un même instant
  let renderTimer = null;
  let settingsToRender = false;
  function renderSoon(gameId) {
    if (state.settings.mode === 'game' && state.settings.gameId === gameId) settingsToRender = true;
    if (renderTimer) return;
    renderTimer = setTimeout(() => {
      renderTimer = null;
      renderStage();
      if (settingsToRender && state.settings.mode === 'game' && !state.settings.picker) renderSettings();
      settingsToRender = false;
    }, 250);
  }

  /* Boucle Web Gamepad API conservée uniquement pour l'aperçu hors Tauri */
  const gpPrev = {};
  function pollBrowserGamepadFallback() {
    if (!hasTauri) {
      const pads = navigator.getGamepads ? navigator.getGamepads() : [];
      const pad = pads && (pads[0] || pads[1] || pads[2] || pads[3]);
      if (pad) {
        const idLow = (pad.id || '').toLowerCase();
        const brand =
          idLow.includes('054c') || idLow.includes('dualsense') || idLow.includes('dualshock') || idLow.includes('playstation')
            ? 'playstation'
            : 'xbox';
        const b = pad.buttons;
        const axX = pad.axes[0] || 0;
        const axY = pad.axes[1] || 0;
        const cur = {
          confirm: Boolean(b[0] && b[0].pressed),
          cancel: Boolean(b[1] && b[1].pressed),
          west: Boolean(b[2] && b[2].pressed),
          north: Boolean(b[3] && b[3].pressed),
          lb: Boolean(b[4] && b[4].pressed),
          rb: Boolean(b[5] && b[5].pressed),
          lt: Boolean(b[6] && b[6].pressed),
          rt: Boolean(b[7] && b[7].pressed),
          menu: Boolean((b[9] && b[9].pressed) || (b[16] && b[16].pressed)),
          up: Boolean((b[12] && b[12].pressed) || axY < -0.55),
          down: Boolean((b[13] && b[13].pressed) || axY > 0.55),
          left: Boolean((b[14] && b[14].pressed) || axX < -0.55),
          right: Boolean((b[15] && b[15].pressed) || axX > 0.55)
        };
        Object.keys(cur).forEach((k) => {
          if (cur[k] && !gpPrev[k]) dispatchControllerAction(k, brand);
          gpPrev[k] = cur[k];
        });
      }
      requestAnimationFrame(pollBrowserGamepadFallback);
    }
  }

  function applyEmulation(settings) {
    if (settings.emulation) state.emulation.settings = settings.emulation;
    if (settings.emulation_found) state.emulation.found = settings.emulation_found;
  }

  function applyBootstrap(payload) {
    if (!payload) return;
    if (payload.library) {
      state.games = payload.library.games || [];
      state.stores = payload.library.stores || [];
      state.playniteInstalled = Boolean(payload.library.playnite_installed);
      state.playnitePath = payload.library.playnite_path || null;
    }
    applyHardware(payload.hardware);
    state.hotkeyWarning = payload.hotkey_warning || null;
    if (payload.settings) {
      if (payload.settings.global_profile) {
        state.globalProfile = Object.assign(state.globalProfile, payload.settings.global_profile);
      }
      state.gameOverrides = payload.settings.game_overrides || {};
      state.manualGames = payload.settings.manual_games || [];
      state.hiddenGameIds = payload.settings.hidden_game_ids || [];
      state.favoriteGameIds = payload.settings.favorite_game_ids || [];
      state.watchedFolders = payload.settings.watched_folders || [];
      state.retroAccount = payload.settings.retro_account || state.retroAccount;
      applyEmulation(payload.settings);
    }
    if (payload.emulation_systems) state.emulation.systems = payload.emulation_systems;
    if (payload.tv_status) {
      state.tvStatus = payload.tv_status;
    }
    if (payload.pad_brand) state.detectedPadBrand = payload.pad_brand;
    refreshGlyphs();
    renderStage();
    loadAchievements();
    if (payload.settings_from_backup) {
      showToast('Le fichier des réglages était abîmé : Vesper a repris sa dernière copie.', true);
    }
    if (!state.globalProfile.setup_completed && !state.setupOpen) {
      openSetupWizard();
    }
  }

  async function init() {
    updateClock();
    setInterval(updateClock, 15000);
    bindEvents();
    refreshGlyphs();

    if (hasTauri) {
      try {
        const payload = await invokeBackend('get_bootstrap_state');
        applyBootstrap(payload);
        refreshMusic();
        refreshBattery();
        loadPlayTime();
        applyUpdates(await invokeBackend('game_updates'));
        setInterval(refreshBattery, 60000);
      } catch (err) {
        showToast(`Erreur au chargement : ${err}`, true);
        renderStage();
      }
    } else {
      state.games = BROWSER_DEMO_GAMES;
      state.stores = [
        { id: 'steam', name: 'Steam', count: 3 },
        { id: 'epic', name: 'Epic Games', count: 1 },
        { id: 'xbox', name: 'Xbox', count: 1 },
        { id: 'gog', name: 'GOG', count: 1 },
        { id: 'manual', name: 'Ajoutés', count: 0 }
      ];
      state.playniteInstalled = true;
      renderStage();
      requestAnimationFrame(pollBrowserGamepadFallback);
    }
  }

  init();
})();
