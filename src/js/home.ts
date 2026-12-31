/* Écrans Jeux et Bibliothèque : jaquettes, fond et déplacements */
import { keepInPage } from './page-store.js';
import { playGameTheme, setAmbienceDucked, stopGameTheme, syncAmbienceVeil } from './ambience.js';
import { applyGameAmbilight, clearGameAmbilight } from './ambilight.js';
import { startLibrary } from './app.js';
import { arrangeHints, renderArrange, rowArrowHtml } from './arrange.js';
import { invokeBackend } from './backend.js';
import { GAME_STATUSES, LIBRARY_SORTS } from './constants.js';
import { openKeyboardFor, padHintsHtml } from './controller-help.js';
import { backToTopDeals, chooseDeal, dealsHints, dealsShown, enterDeals, moveInDeals, openDeal, renderDeals } from './deals.js';
import { effectivePresetForGame } from './displays.js';
import { durationsOf } from './durations.js';
import { bump, refreshGlyphs, sayDone, showToast } from './feedback.js';
import { capitalize, escapeHtml, formatAbout, formatPlayed, formatWhen, normalizeText, pegiHtml } from './format.js';
import { closeGameHub, gameClipsFor, getGameMeta, getGameStatus, openGameHub } from './game-hub.js';
import { getGameRating, renderStarsText, saveGameMeta } from './game-meta.js';
import {
  clearLibraryFilters,
  clearSearch,
  getAvailableGenres,
  forgetHomeRows,
  getHomeRows,
  getVisibleGames,
  getVisibleItems,
  groupMinecraft,
  hasActiveLibraryFilters,
  homeColumns,
  resetLibraryFilters,
  homeRowIndex,
  isFavorite,
  isIconCover,
  isRowHidden,
  isSortedByName,
  minecraftVersion
} from './games.js';
import { fitHeader, focusedHeaderLabel, getHeaderButtons, renderHeader } from './header.js';
import { dockLabel, homeLook, isRail, moveInDock, placeName, pressDock, renderDock, renderSides, showLookOnStage } from './home-looks.js';
import { t, tCount } from './i18n.js';
import { activatePrimaryAction, isRunning } from './launch.js';
import { wallpaperSrc } from './look.js';
import {
  applyLibrarySettingsUpdate,
  forgetSearches,
  openAddGame,
  recentSearches,
  rememberSearch,
  rescanAllStores,
  setGameFavorite,
  switchStoreFilter
} from './library.js';
import { getPassGames, onPassTab, PASS_TAB, passBadge, passGenres, passLine, passNotice } from './game-pass.js';
import { getLunaGames, isLunaRunning, LUNA_TAB, lunaLine, onLunaTab } from './luna.js';
import { getGfnGames, GFN_TAB, gfnLine, isGfnRunning, onGfnTab, onlineCopy } from './gfn.js';
import { CLOUD_TAB, cloudLine, getCloudGames, isCloudRunning, onCloudTab } from './xcloud.js';
import { momentHtml, momentOf, openMoment } from './moments.js';
import { loopStep, nextCardIndex, nextInMosaic } from './navigation.js';
import { chooseMediaApp, launchMediaApp, loadMediaApps, mediaHints, moveMediaSelection, renderMediaStage } from './media-apps.js';
import { chosenOwnedStore, getMissingGames, onOwnedTab, OWNED_TAB, ownedStores, renderOwnedNote, storeNames } from './owned.js';
import { lastPlayed, playedByStore, playedSeconds } from './play-time.js';
import { prefersReducedMotion, prefs } from './prefs.js';
import { achievementsOfGame, isPlatinumProgress } from './profile.js';
import { expectChange } from './new-games.js';
import { isNew } from './arrivals.js';
import { hasTauri, state } from './state.js';
import { applyDensity, areVesperSoundsMuted } from './theme.js';
import { decorateUpdates, renderHeroUpdate } from './updates.js';
import type { CloudEntry, Game, GameItem, HomeRow, LibraryFilters, MissingGame, PadHint, SeeAllItem, SettingValue, SettingsOption, VisibleItem } from './types.js';
import type { Commands } from './backend-types.js';
import type { HomeLook } from './home-looks.js';

const VIRTUAL_THRESHOLD = 60;
const VIRTUAL_OVERSCAN_ROWS = 2;

export function gridColumns(rail: HTMLElement) {
  const cols = getComputedStyle(rail)
    .gridTemplateColumns.split(' ')
    .filter((v) => v && v !== 'none').length;
  return Math.max(1, cols || 7);
}

let backdropTimer: ReturnType<typeof setTimeout> | null = null;
let videoPreviewTimer: ReturnType<typeof setTimeout> | null = null;
let videoAudioFadeTimer: ReturnType<typeof setTimeout> | null = null;
let videoPreviewGameId: string | null = null;
let videoPreviewToken = 0;
let lastHeroGameId: string | null = null;
let heroSince = -1000; // depuis quand ce jeu est montré
const themeAudioCache = new Map();

function canPlayGameAudio() {
  if (!prefs.game_audio || prefs.game_audio === 'off') return false;
  if (areVesperSoundsMuted() || state.night) return false;
  if (state.music && state.music.now && state.music.now.playing) return false;
  return true;
}

function disposeBackdropVideo(video: HTMLVideoElement) {
  video.muted = true;
  if (video.getAttribute('src')) {
    try {
      if (typeof video.pause === 'function') video.pause();
    } catch (_) {}
    video.removeAttribute('src');
    try {
      if (typeof video.load === 'function') video.load();
    } catch (_) {}
  }
}

export function stopBackdropVideo(instant = false) {
  clearTimeout(videoPreviewTimer!);
  videoPreviewTimer = null;
  clearInterval(videoAudioFadeTimer!);
  videoAudioFadeTimer = null;
  videoPreviewGameId = null;
  videoPreviewToken += 1;
  stopGameTheme(instant);
  setAmbienceDucked(false);
  const video = (document.getElementById('bgVideo') as HTMLVideoElement | null);
  if (!video) return;
  video.classList.remove('active');
  const shouldFadeOut =
    !instant &&
    !video.muted &&
    !video.paused &&
    typeof video.volume === 'number' &&
    video.volume > 0.01 &&
    Boolean(video.getAttribute('src'));
  if (!shouldFadeOut) {
    disposeBackdropVideo(video);
    return;
  }
  const token = videoPreviewToken;
  const startVol = video.volume;
  const startAt = Date.now();
  const durationMs = 180;
  videoAudioFadeTimer = setInterval(() => {
    if (token !== videoPreviewToken) {
      clearInterval(videoAudioFadeTimer!);
      videoAudioFadeTimer = null;
      return;
    }
    const progress = Math.min(1, (Date.now() - startAt) / durationMs);
    const remaining = (1 - progress) * (1 - progress);
    try {
      video.volume = Math.max(0, startVol * remaining);
    } catch (_) {}
    if (progress >= 1) {
      clearInterval(videoAudioFadeTimer!);
      videoAudioFadeTimer = null;
      disposeBackdropVideo(video);
    }
  }, 16);
  if (videoAudioFadeTimer && typeof videoAudioFadeTimer.unref === 'function') videoAudioFadeTimer.unref();
}

function fadeVideoAudioIn(video: HTMLVideoElement, token: number) {
  clearInterval(videoAudioFadeTimer!);
  if (!video || !canPlayGameAudio()) return;
  try {
    video.volume = 0;
    video.muted = false;
  } catch (_) {
    return;
  }
  setAmbienceDucked(true);
  const target = 0.28;
  const startAt = Date.now();
  const durationMs = 720;
  videoAudioFadeTimer = setInterval(() => {
    if (token !== videoPreviewToken || !canPlayGameAudio()) {
      clearInterval(videoAudioFadeTimer!);
      videoAudioFadeTimer = null;
      return;
    }
    const progress = Math.min(1, (Date.now() - startAt) / durationMs);
    const eased = progress * progress * (3 - 2 * progress);
    try {
      video.volume = Math.min(target, eased * target);
    } catch (_) {}
    if (progress >= 1) {
      clearInterval(videoAudioFadeTimer!);
      videoAudioFadeTimer = null;
    }
  }, 16);
  if (videoAudioFadeTimer && typeof videoAudioFadeTimer.unref === 'function') videoAudioFadeTimer.unref();
}

async function resolveGameThemeUrl(game: Game) {
  if (!game || !hasTauri) return null;
  if (themeAudioCache.has(game.id)) return themeAudioCache.get(game.id);
  try {
    const url = await invokeBackend('game_theme_audio', { gameId: game.id });
    themeAudioCache.set(game.id, url || null);
    return url || null;
  } catch (_) {
    themeAudioCache.set(game.id, null);
    return null;
  }
}

export function invalidateGameThemeCache(gameId: string) {
  if (gameId) themeAudioCache.delete(gameId);
}

function canPlayBackdropVideo() {
  if (!prefs.video_preview || prefs.backdrop === 'color' || prefs.backdrop === 'wallpaper' || prefersReducedMotion()) return false;
  if (prefs.backdrop === 'captures' && imageCaptures().length > 0) return false;
  if (state.screen !== 'home') return false;
  if (typeof document !== 'undefined' && document.hidden) return false;
  if (
    state.launching ||
    state.settings.mode ||
    state.quickMenu.open ||
    state.gameHub.open ||
    state.viewer ||
    state.setupOpen ||
    state.libraryModal.open ||
    state.confirmModal.open ||
    state.launchModeModal.open ||
    (state.filterDrawer && state.filterDrawer.open) ||
    state.who ||
    state.gifts ||
    state.dealSheet ||
    state.year ||
    state.shop
  ) {
    return false;
  }
  return true;
}

async function resolvePreviewVideoUrl(game: Game) {
  if (!game) return null;
  // Priorité aux clips enregistrés par le joueur sur ce jeu (local, zéro latence)
  const localClip = gameClipsFor(game).find((c) => c.kind === 'video' && c.path);
  if (localClip) return localClip.path;
  if (!hasTauri) return null;
  // Le moteur garde la réponse, sauf quand la boutique n'a pas répondu
  return invokeBackend('game_trailer', { gameId: game.id }).catch(() => null);
}

function scheduleBackdropVideo(item: VisibleItem | null | undefined) {
  const game = item && item.kind === 'game' ? item.game : null;
  const allowVideo = canPlayBackdropVideo();
  const allowTheme =
    state.screen === 'home' &&
    prefs.game_audio === 'theme' &&
    canPlayGameAudio() &&
    !(
      state.launching ||
      state.settings.mode ||
      state.quickMenu.open ||
      state.gameHub.open ||
      state.viewer ||
      state.setupOpen ||
      state.libraryModal.open ||
      state.confirmModal.open ||
      state.launchModeModal.open ||
      (state.filterDrawer && state.filterDrawer.open) ||
      state.who ||
      state.gifts ||
      state.dealSheet ||
      state.year ||
      state.shop
    );
  if (!game || (!allowVideo && !allowTheme)) {
    stopBackdropVideo();
    return;
  }
  if (videoPreviewGameId === game.id) return;
  stopBackdropVideo();
  videoPreviewGameId = game.id;
  const token = ++videoPreviewToken;
  videoPreviewTimer = setTimeout(async () => {
    videoPreviewTimer = null;
    if (token !== videoPreviewToken) return;
    let playingLocalTheme = false;
    if (allowTheme && canPlayGameAudio()) {
      const themeUrl = await resolveGameThemeUrl(game);
      if (themeUrl && token === videoPreviewToken && canPlayGameAudio()) {
        playGameTheme(themeUrl);
        playingLocalTheme = true;
      }
    }
    if (!allowVideo || !canPlayBackdropVideo() || token !== videoPreviewToken) return;
    const url = await resolvePreviewVideoUrl(game);
    if (!url || token !== videoPreviewToken || !canPlayBackdropVideo()) return;
    const video = (document.getElementById('bgVideo') as HTMLVideoElement | null);
    if (!video) return;
    video.muted = true;
    video.loop = true;
    video.oncanplay = () => {
      if (token !== videoPreviewToken || !canPlayBackdropVideo()) return;
      video.classList.add('active');
      if (!playingLocalTheme && (prefs.game_audio === 'preview' || prefs.game_audio === 'theme') && canPlayGameAudio()) {
        fadeVideoAudioIn(video, token);
      }
    };
    video.onerror = () => {
      if (token === videoPreviewToken) {
        video.classList.remove('active');
        video.removeAttribute('src');
      }
    };
    video.setAttribute('src', url);
    try {
      const p = typeof video.play === 'function' ? video.play() : null;
      if (p && typeof p.catch === 'function') p.catch(() => {});
    } catch (_) {}
  }, 1500);
  if (videoPreviewTimer && typeof videoPreviewTimer.unref === 'function') videoPreviewTimer.unref();
}

/* Vos captures en fond d'accueil : une nouvelle à chaque ouverture et toutes les 10 minutes */
export const CAPTURE_ROTATE_MS = 10 * 60 * 1000;
const LAST_CAPTURE_KEY = 'vesper.last_capture_bg';
let captureBg: { path: string | null; timer: ReturnType<typeof setInterval> | null; loading: boolean } = { path: null, timer: null, loading: false };

const imageCaptures = () => (state.clips || []).filter((c) => c && c.kind === 'image' && c.path);

function readLastCapture() {
  try {
    return localStorage.getItem(LAST_CAPTURE_KEY) || null;
  } catch (_) {
    return null;
  }
}

function saveLastCapture(path: string) {
  try {
    localStorage.setItem(LAST_CAPTURE_KEY, path);
  } catch (_) {}
}

function pickCapture(avoid: string | null) {
  const list = imageCaptures();
  if (!list.length) return null;
  if (list.length === 1) {
    saveLastCapture(list[0].path);
    return list[0].path;
  }
  const pool = avoid ? list.filter((c) => c.path !== avoid) : list;
  const chosen = (pool.length ? pool : list)[Math.floor(Math.random() * (pool.length ? pool : list).length)].path;
  saveLastCapture(chosen);
  return chosen;
}

function stopCaptureRotation() {
  if (!captureBg.timer) return;
  clearInterval(captureBg.timer);
  captureBg.timer = null;
}

function ensureCaptureRotation() {
  if (captureBg.timer) return;
  captureBg.timer = setInterval(() => {
    if (prefs.backdrop !== 'captures') {
      stopCaptureRotation();
      return;
    }
    if (state.screen !== 'home' || (typeof document !== 'undefined' && document.hidden)) return;
    const next = pickCapture(captureBg.path);
    if (next && next !== captureBg.path) {
      captureBg.path = next;
      swapBackdrop(next, false);
    }
  }, CAPTURE_ROTATE_MS);
  if (captureBg.timer && typeof captureBg.timer.unref === 'function') captureBg.timer.unref();
}

/** Renvoie la capture à montrer en fond d'accueil, ou null s'il n'y en a aucune (l'image du jeu prend le relais) */
function captureBackdropSrc() {
  if (prefs.backdrop !== 'captures') {
    stopCaptureRotation();
    captureBg.path = null;
    return null;
  }
  if (state.clips === null && hasTauri && !captureBg.loading) {
    captureBg.loading = true;
    invokeBackend('clips_list')
      .then((list) => {
        captureBg.loading = false;
        if (state.clips === null) state.clips = Array.isArray(list) ? list : [];
        if (prefs.backdrop === 'captures' && state.screen === 'home') renderStage();
      })
      .catch(() => {
        captureBg.loading = false;
        if (state.clips === null) state.clips = [];
      });
  }
  const list = imageCaptures();
  if (!list.length) {
    stopCaptureRotation();
    captureBg.path = null;
    return null;
  }
  if (!captureBg.path || !list.some((c) => c.path === captureBg.path)) {
    captureBg.path = pickCapture(readLastCapture());
  }
  ensureCaptureRotation();
  return captureBg.path;
}

/** Réinitialise le choix de capture (nouvelle ouverture ou essais) */
export function resetCaptureBackdrop() {
  stopCaptureRotation();
  captureBg.path = null;
  captureBg.loading = false;
}

// Le fond attend la fin d'un défilement rapide : les grandes images passées au vol ne sont pas chargées
export function showBackdrop(src: string | null | undefined, { capture = false, slide = true } = {}) {
  const backdrop = document.querySelector<HTMLElement>('.backdrop');
  if (backdrop) backdrop.classList.toggle('is-capture', Boolean(capture && src));
  clearTimeout(backdropTimer!);
  if (!isMovingFast()) {
    swapBackdrop(src, slide);
    return;
  }
  backdropTimer = setTimeout(() => swapBackdrop(src, slide), 220);
}

let backdropToken = 0;
let backdropIndex = 0;

/** La nouvelle image arrive du côté où l'on va : vers la droite, elle vient de la droite */
function enterFrom(img: HTMLElement, slide = true) {
  const from = !slide || state.screen === 'library' ? 0 : Math.sign(state.selectedIndex - backdropIndex);
  backdropIndex = state.selectedIndex;
  img.style.transition = 'none';
  img.style.setProperty('--from', String(from));
  void img.offsetWidth; // la place de départ est prise avant que le fondu commence
  img.style.transition = '';
}

function swapBackdrop(src: string | null | undefined, slide = true) {
  const a = (document.getElementById('bgA') as HTMLImageElement | null);
  const b = (document.getElementById('bgB') as HTMLImageElement | null);
  const token = ++backdropToken;
  if (!src) {
    a!.classList.remove('active');
    b!.classList.remove('active');
    return;
  }
  const next = state.bgSlotA ? b : a;
  const prev = state.bgSlotA ? a : b;
  if (prev!.getAttribute('src') === src && prev!.classList.contains('active')) return;

  const commit = () => {
    if (token !== backdropToken) return;
    enterFrom(next!, slide);
    next!.classList.add('active');
    prev!.classList.remove('active');
    state.bgSlotA = !state.bgSlotA;
  };
  const clearBroken = () => {
    if (token !== backdropToken) return;
    next!.classList.remove('active');
    prev!.classList.remove('active');
  };

  if (next!.getAttribute('src') !== src) next!.setAttribute('src', src);
  const isJsdom = typeof navigator !== 'undefined' && /jsdom/i.test(navigator.userAgent || '');
  // Image déjà décodée en cache (ou jsdom) : fondu immédiat ; sinon attendre decode() pour éviter le flash noir
  if (isJsdom || (next!.complete && next!.naturalWidth > 0)) {
    commit();
    return;
  }
  if (typeof next!.decode === 'function') {
    next!.decode().then(commit, () => {
      if (next!.naturalWidth > 0) commit();
      else clearBroken();
    });
  } else {
    next!.onload = commit;
    next!.onerror = clearBroken;
  }
}

// Onglets affichés : les boutiques sans jeu restent cachées, sauf celle déjà ouverte
export function getStoreFilters() {
  const visible = getVisibleGames();
  const favorites = visible.filter((g) => isFavorite(g.id)).length;
  const missing = getMissingGames().length;
  const pass = getPassGames().length;
  const cloud = getCloudGames().length;
  const luna = getLunaGames().length;
  const gfn = getGfnGames().length;
  return [
    { id: 'all', label: t('home.filter_all_count', { count: groupMinecraft(visible).length }) },
    { id: 'favorites', label: t('home.filter_favorites_count', { count: favorites }) },
    ...state.stores
      .filter((s) => s.count > 0 || s.id === state.activeFilter)
      .map((s) => ({ id: s.id, label: `${s.name} (${s.count})` })),
    ...(missing ? [{ id: OWNED_TAB, label: t('owned.tab_count', { count: missing }) }] : []),
    ...(pass ? [{ id: PASS_TAB, label: t('pass.tab', { count: pass }) }] : []),
    ...(cloud ? [{ id: CLOUD_TAB, label: `Xbox Cloud Gaming (${cloud})` }] : []),
    ...(luna ? [{ id: LUNA_TAB, label: `Amazon Luna (${luna})` }] : []),
    ...(gfn ? [{ id: GFN_TAB, label: `GeForce NOW (${gfn})` }] : [])
  ];
}

let renderedTabs: string | null = null;

/** Un onglet qui dépasse s'efface au bord : on voit qu'il y a une suite */
function showMoreTabs({ currentTarget: list }: { currentTarget: EventTarget | null }) {
  (list as HTMLElement).classList.toggle('more-before', (list as HTMLElement).scrollLeft > 1);
  (list as HTMLElement).classList.toggle('more-after', (list as HTMLElement).scrollLeft + (list as HTMLElement).clientWidth < (list as HTMLElement).scrollWidth - 1);
}

export function renderStoreTabs() {
  const list = document.getElementById('storeTabList');
  const html = getStoreFilters()
    .map(({ id, label }) => {
      const active = id === state.activeFilter;
      return `<button type="button" class="store-tab ${active ? 'active' : ''}" role="tab" aria-selected="${active}" data-filter="${escapeHtml(id)}">${escapeHtml(label)}</button>`;
    })
    .join('');
  if (renderedTabs !== html) {
    renderedTabs = html;
    list!.innerHTML = html;
  }
  if (state.screen === 'library') fitStoreTabs();
}

let tabsWatch: ResizeObserver | null = null;

/** L'onglet ouvert au milieu, et un fondu là où la liste continue */
function fitStoreTabs() {
  const list = document.getElementById('storeTabList')!;
  // La Bibliothèque ne s'affiche qu'après ses onglets, et leur place change avec la police ou les boutons L2 et R2
  if (!tabsWatch && typeof ResizeObserver === 'function') {
    tabsWatch = new ResizeObserver(fitStoreTabs);
    tabsWatch.observe(list);
  }
  const active = list.querySelector<HTMLElement>('.active');
  if (active) list.scrollLeft = active.offsetLeft - list.offsetLeft - (list.clientWidth - active.offsetWidth) / 2;
  list.onscroll = showMoreTabs;
  showMoreTabs({ currentTarget: list });
}

export function renderAddGameBadge() {
  const count = state.watchedCandidates.count;
  const badge = document.getElementById('addGameBadge');
  badge!.hidden = count === 0;
  badge!.textContent = count > 99 ? '99+' : String(count);
  (document.getElementById('btnAddGame') as HTMLButtonElement).title = count
    ? tCount(count, 'home.watched_found_title_one', 'home.watched_found_title_many')
    : t('home.add_game_title');
}

// Où l'on en était sur chaque écran, le temps de passer par l'autre
/** Ce qui était choisi sur chaque écran quand on l'a quitté */
const places: Record<string, typeof shownChoice & { homeRowId: string | null; rowIndexes: Record<string, number> }> = {};

/** Le jeu choisi reste celui-ci, où qu'il soit dans la liste affichée */
export function selectGame(id: string) {
  const index = getVisibleItems().findIndex(
    ({ game }) => game && (game.id === id || (game.versions && game.versions.some((v) => v.id === id)))
  );
  if (index >= 0) state.selectedIndex = index;
  return index >= 0;
}

export function forgetPlaces() {
  delete places.home;
  delete places.library;
}

/** Bouton Accueil du Centre de contrôle : l'accueil seul, quoi qu'il y ait eu devant */
export function goHome() {
  const covered = state.gameHub.open || state.filterDrawer.open;
  closeGameHub();
  closeFilterDrawer();
  state.batchMode = false;
  state.batchSelectedIds.clear();
  // Déjà à l'accueil sous une Fiche : on retrouve son jeu. Sinon, un second appui ramène au premier
  if (state.screen === 'home' && covered) renderStage();
  else showScreen('home');
}

/** `fresh` : repartir du début. Sinon l'écran retrouve son jeu, si sa liste est la même */
export function showScreen(screen: string | null, { fresh = false, side = SCREENS.indexOf(screen!) - SCREENS.indexOf(state.screen) } = {}) {
  const { screen: from, homeRowId, rowIndexes } = state;
  if (from !== screen) places[from] = { ...shownChoice, homeRowId, rowIndexes };
  state.screen = screen!;
  state.zone = 'cards';
  if (screen === 'home' && state.searchQuery) {
    (document.getElementById('librarySearch') as HTMLInputElement).value = '';
    state.searchQuery = '';
  }
  const place = fresh || from === screen ? null : places[screen!];
  state.homeRowId = (place && place.homeRowId) || null;
  state.rowIndexes = (place && place.rowIndexes) || {};
  state.selectedIndex = 0;
  if (place && place.view === viewKey() && !(place.id && selectGame(place.id))) state.selectedIndex = place.index;
  if (screen === 'media') loadMediaApps();
  if (screen === 'deals') enterDeals();
  if (window.__TAURI__ && window.__TAURI__.core) {
    invokeBackend('discord_set_screen', { screen: screen! }).catch(() => {});
  }
  renderStage();
  if (from !== screen) slideIn(side, SCREEN_PARTS[screen!]);
}

export function openSearch() {
  if (state.screen !== 'library') {
    // Un filtre laissé là la dernière fois cacherait des jeux sans le dire
    resetLibraryFilters();
    state.activeFilter = 'all';
    showScreen('library');
  }
  const search = (document.getElementById('librarySearch') as HTMLInputElement | null);
  if (state.usingPad) {
    state.zone = 'cards';
    openKeyboardFor(search!, {
      search: true,
      recent: { label: t('library.recent_searches'), clear: t('library.recent_clear'), items: recentSearches(), onClear: forgetSearches },
      // La grille n'a pas la même hauteur avec et sans le clavier
      onConfirm: renderStage,
      onClose: renderStage
    });
    renderStage();
    return;
  }
  search!.focus();
  search!.select();
}

/** La Fiche du jeu choisi, peut-être trouvé par une recherche */
export function openChosenHub() {
  rememberSearch();
  openGameHub();
}

// Dernier choix affiché : le même jeu reste choisi quand la liste bouge autour de lui
let shownChoice: { view: string; index: number; id: string | null } = { view: '', index: 0, id: null };

// L'accueil ne dépend ni des filtres, ni de la recherche, ni du tri
function viewKey() {
  const who = [state.profile.id, state.screen];
  if (state.screen === 'home') return [...who, state.homeRowId].join('|');
  const f = state.libraryFilters || {};
  return [
    ...who,
    state.activeFilter,
    state.searchQuery,
    state.librarySort,
    f.status,
    f.collection,
    f.genre,
    f.duration,
    f.controller,
    f.unplayed,
    state.passFilters.show,
    state.passFilters.genre,
    state.lunaFilters.show,
    state.cloudFilters.show,
    state.gfnFilters.show
  ].join('|');
}

function keepChoice(items: VisibleItem[]) {
  const view = viewKey();
  const { index, id } = shownChoice;
  if (view === shownChoice.view && index === state.selectedIndex && id) {
    const now = items.findIndex((item) => item.game && item.game.id === id);
    if (now >= 0) state.selectedIndex = now;
  }
  state.selectedIndex = Math.max(0, Math.min(items.length - 1, state.selectedIndex));
  const chosen = items[state.selectedIndex];
  shownChoice = { view, index: state.selectedIndex, id: chosen && chosen.game ? chosen.game.id : null };
}

let lastMove = -1000;
let previousMove = -2000;
export const isMovingFast = () => lastMove - previousMove < 200 && performance.now() - lastMove < 200;

const SLIDE_MS = 220;
const SCREEN_PARTS: Record<string, string[]> = {
  home: ['#rowName', '#gameRail', 'main.hero', '#homeDock'],
  library: ['.library-bar', '.stage-rail-wrap', 'main.hero'],
  media: ['#mediaStage'],
  deals: ['#dealsStage']
};
let sliding: Animation[] = [];
let slideStart = -1000;

export const isSliding = () => sliding.length > 0 && performance.now() - slideStart < SLIDE_MS;

// À zéro, l'écran entier passerait par le noir à chaque changement. À 0,75, il garde la moitié de sa lumière
const SLIDE_FROM = 0.75;

/** Ce qui arrive vient du côté du bouton. Des appuis qui s'enchaînent passent tout droit : rien ne se fait attendre */
export function slideIn(delta: number, selectors: string[]) {
  const now = performance.now();
  const rushed = now - slideStart < 250;
  slideStart = now;
  sliding.forEach((move) => move.cancel());
  sliding = [];
  if (!delta || rushed || isMovingFast() || prefersReducedMotion()) return;
  const frames = [{ transform: `translateX(${Math.sign(delta) * 6}rem)`, opacity: SLIDE_FROM }, { transform: 'none', opacity: 1 }];
  sliding = selectors.map((sel) => document.querySelector<HTMLElement>(sel)!.animate(frames, { duration: SLIDE_MS, easing: 'cubic-bezier(0.22, 1, 0.36, 1)' }));
}

const HIDDEN_ICON =
  '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M10.6 5.6A9.7 9.7 0 0 1 12 5.5c5.5 0 9 6.5 9 6.5a16 16 0 0 1-2.6 3.3M6.4 7.2A15.4 15.4 0 0 0 3 12s3.5 6.5 9 6.5a9 9 0 0 0 4.4-1.2M10 10a2.8 2.8 0 0 0 4 4M4 4l16 16"/></svg>';

let rowTabsPlace = ''; // ce pour quoi les onglets des rangées sont centrés

function renderRowNames(items: VisibleItem[] = []) {
  const rows = state.screen === 'home' ? getHomeRows() : [];
  const index = homeRowIndex(rows);
  document.getElementById('rowName')!.hidden = !rows.length;
  // Une rangée masquée n'est là que pendant le rangement
  const masked = (row: HomeRow) => Boolean(state.arrange && isRowHidden(row));
  document.querySelector<HTMLElement>('.tv-stage')!.classList.toggle('row-masked', rows.length > 0 && masked(rows[index]));
  const tabs = document.getElementById('rowTabs');
  const html = rows
    .map(
      (row, i) =>
        rowArrowHtml('lt', state.arrange && i === index && i > 0) +
        `<button type="button" class="row-tab ${i === index ? 'active' : ''} ${masked(row) ? 'is-hidden' : ''}" role="tab" aria-selected="${i === index}" ${masked(row) ? `aria-label="${escapeHtml(t('arrange.row_hidden', { row: row.label }))}"` : ''} data-home-row="${escapeHtml(row.id)}">${masked(row) ? HIDDEN_ICON : ''}${escapeHtml(row.label)}</button>` +
        rowArrowHtml('rt', state.arrange && i === index && i < rows.length - 1)
    )
    .join('');
  if (tabs!.dataset.shown !== html) {
    tabs!.dataset.shown = html;
    tabs!.innerHTML = html;
  }
  const counter = document.getElementById('rowCounter');
  if (counter) {
    const gamesCount = items.filter((it) => it.kind === 'game').length;
    const showCount = state.screen === 'home' && gamesCount > 1 && state.selectedIndex < gamesCount;
    counter.hidden = !showCount;
    if (showCount) counter.textContent = `${state.selectedIndex + 1} / ${gamesCount}`;
  }

  // D'un jeu à l'autre, rien n'a bougé ici : les mesurer recalculerait la page à chaque appui
  tabs!.onscroll = showMoreTabs;
  const root = document.documentElement;
  const place = [html, homeLook(), window.innerWidth, root.className, root.dataset.density, document.fonts?.status, counter?.hidden, counter?.textContent.length].join('|');
  if (place === rowTabsPlace) return;
  const active = tabs!.querySelector<HTMLElement>('.active');
  if (active) tabs!.scrollLeft = active.offsetLeft - tabs!.offsetLeft - (tabs!.clientWidth - active.offsetWidth) / 2;
  showMoreTabs({ currentTarget: tabs });
  rowTabsPlace = tabs!.clientWidth ? place : ''; // cachés, ils n'ont pas encore de place
}

export function chooseHomeRow(id: string | null) {
  const rows = getHomeRows();
  const delta = rows.findIndex((r) => r.id === id) - homeRowIndex(rows);
  if (delta) changeHomeRow(delta);
}

let rowStaggerTimer: ReturnType<typeof setTimeout> | null = null;

// L2 / R2 à l'accueil. Chaque rangée se souvient de son jeu
export function changeHomeRow(delta: number) {
  const rows = getHomeRows();
  const index = homeRowIndex(rows);
  const next = rows[index + delta];
  if (!next) return false;
  state.zone = 'cards';
  state.rowIndexes[rows[index].id] = state.selectedIndex;
  state.homeRowId = next.id;
  state.selectedIndex = state.rowIndexes[next.id] || 0;
  renderStage();
  slideIn(delta, [homeLook() === 'minimal' ? 'main.hero' : '#gameRail']);
  if (!isMovingFast() && !prefersReducedMotion()) {
    const rail = document.getElementById('gameRail');
    if (rail) {
      rail.classList.remove('row-stagger');
      void rail.offsetWidth;
      rail.classList.add('row-stagger');
      clearTimeout(rowStaggerTimer!);
      rowStaggerTimer = setTimeout(() => rail.classList.remove('row-stagger'), 340);
      if (rowStaggerTimer && typeof rowStaggerTimer.unref === 'function') rowStaggerTimer.unref();
    }
  }
  return true;
}

/** La disposition de l'accueil. Cinéma et Minimal montrent l'image du jeu en grand */
function showHomeLook(look: HomeLook, current: VisibleItem | null = null, isCapture = false) {
  showLookOnStage(look);
  fitHeader(); // Console range ses écrans autrement
  const large = look === 'cinema' || look === 'minimal';
  const { classList } = document.querySelector<HTMLElement>('.backdrop')!;
  classList.toggle('cinema', large);
  classList.toggle('minimal', look === 'minimal');
  // Une jaquette étirée sur tout l'écran n'est qu'une couleur d'ambiance
  classList.toggle('from-cover', Boolean(large && !isCapture && current && current.game && !current.game.hero_data_url));
  classList.toggle('from-icon', Boolean(!isCapture && current && current.game && !current.game.hero_data_url && isIconCover(current.game)));
}

export function renderStage() {
  applyDensity();
  forgetHomeRows();
  // Une console disparaît avec son dernier jeu : son onglet ne peut pas rester ouvert
  if (!getStoreFilters().some((f) => f.id === state.activeFilter)) state.activeFilter = 'all';
  // Éteinte pendant qu'elle est ouverte derrière les Réglages
  if (state.screen === 'deals' && !dealsShown()) state.screen = 'home';
  const apart = state.screen === 'media' || state.screen === 'deals'; // leur propre rangée, sans les jeux
  const tvStage = document.querySelector<HTMLElement>('.tv-stage');
  tvStage!.classList.toggle('media-mode', apart);
  if (apart) {
    tvStage!.classList.remove('library-mode');
    document.querySelector<HTMLElement>('.backdrop')!.classList.remove('dimmed', 'is-capture', 'has-wallpaper');
    stopBackdropVideo();
    renderHeader();
    renderStageHints();
    showHomeLook('covers');
  }
  renderMediaStage();
  renderDeals();
  renderArrange();
  if (apart) return;
  const items = getVisibleItems();
  keepChoice(items);
  renderHeader();

  const library = state.screen === 'library';
  const look = homeLook();
  const current = items[state.selectedIndex];
  const captureSrc = !library ? captureBackdropSrc() : null;
  const wallpaper = wallpaperSrc();
  // Ce qui reste derrière tous les jeux. Une image du joueur peut être claire : son voile est plus ferme
  const fixedSrc = wallpaper || captureSrc;
  const veiled = Boolean(captureSrc || (wallpaper && prefs.wallpaper === 'own'));
  tvStage!.classList.toggle('library-mode', library);
  showHomeLook(look, current, Boolean(fixedSrc));
  renderRowNames(items); // la place des noms dépend de ce qui précède
  const backdrop = document.querySelector<HTMLElement>('.backdrop')!;
  backdrop.classList.toggle('dimmed', library);
  backdrop.classList.toggle('has-wallpaper', Boolean(wallpaper));
  renderLibraryTools(items);
  renderLibraryAzBar(items);
  const rail = document.getElementById('gameRail');
  rail!.style.setProperty('--cols', String(homeColumns()));
  document.querySelector<HTMLElement>('.hero')!.style.display = items.length ? '' : 'none';

  if (items.length === 0) {
    clearTimeout(backdropTimer!);
    stopBackdropVideo();
    backdrop.classList.toggle('is-capture', Boolean(wallpaper) && veiled);
    swapBackdrop(wallpaper, false);
    clearGameAmbilight();
    renderedCards = null;
    renderDetailsPeek();
    renderStageHints();
    renderEmptyLibrary(rail!);
    return;
  }

  const gameSrc = current.game ? current.hero || current.cover : null;
  showBackdrop(fixedSrc || gameSrc, { capture: veiled, slide: !fixedSrc });
  applyGameAmbilight(current.game);
  scheduleBackdropVideo(current);
  renderHero(current);
  renderSides(items);
  renderStageHints();
  const sameView = renderedCards && renderedCards.view === shownChoice.view;
  renderCards(rail!, items);
  const behavior = sameView && !isMovingFast() && !prefersReducedMotion() ? 'smooth' : 'instant';

  if (library) {
    const selectedEl = rail!.querySelector<HTMLElement>('.poster.selected');
    if (selectedEl) scrollGrid(rail, selectedEl, behavior);
  } else if (isRail(look) && railPlaced !== items.length) {
    scrollRail(rail!, state.selectedIndex, behavior);
  }
  followChosen();

  refreshGlyphs();
}

/** Première jaquette visible. La rangée reste immobile tant que le choix et ses deux voisines tiennent à l'écran */
export function railFirst(first: number, index: number, count: number, fits: number) {
  const peek = fits >= 3 ? 1 : 0;
  const lowest = index + peek - fits + 1;
  const highest = index - peek;
  return Math.max(0, Math.min(Math.max(lowest, Math.min(first, highest)), count - fits));
}

let railPlaced = -1; // nombre de jaquettes pour lequel la rangée s'est placée avant le dessin (moveSelection)

/** D'une jaquette à la suivante, en pixels */
function railStep(style: CSSStyleDeclaration, rem: number) {
  return (parseFloat(style.getPropertyValue('--card')) + parseFloat(style.getPropertyValue('--card-gap'))) * rem;
}

const remSize = () => parseFloat(getComputedStyle(document.documentElement).fontSize);

/** Accueil Console : le nom reste au-dessus de sa jaquette, même pendant que la rangée défile */
export function followChosen() {
  if (homeLook() !== 'console') return;
  const rail = document.getElementById('gameRail')!;
  placeName(rail, railStep(getComputedStyle(rail), remSize()));
}

/** Calculé et non mesuré : les jaquettes changent de largeur pendant l'animation */
export function scrollRail(rail: HTMLElement, index: number, behavior: ScrollBehavior = isMovingFast() || prefersReducedMotion() ? 'instant' : 'smooth') {
  const rem = remSize();
  const railStyle = getComputedStyle(rail);
  const step = railStep(railStyle, rem);
  const room = rail.clientWidth - 2 * parseFloat(railStyle.paddingLeft) + parseFloat(railStyle.getPropertyValue('--card-gap')) * rem;
  const fits = Math.max(1, Math.floor(room / step) || 1);
  // Pendant un défilement, on part de là où la rangée s'arrêtera
  const first = Math.round((goalOf(rail, 'left') ?? rail.scrollLeft) / step) || 0;
  const left = railFirst(first, index, rail.querySelectorAll<HTMLElement>('.poster').length, fits) * step;
  railGoals.set(rail, { left, until: performance.now() + 700 });
  rail.scrollTo({ left, behavior });
}

/** Où la grille s'arrête : elle ne bouge que si la jaquette et sa marge dépassent en haut ou en bas */
export function gridTop(from: number, { top, height, margin, view, max }: { top: number; height: number; margin: number; view: number; max: number }) {
  const highest = top - margin;
  const lowest = top + height + margin - view;
  return Math.max(0, Math.min(highest, Math.max(lowest, from), max));
}

// Positions sans les transformations : la jaquette grandit pendant que la grille défile
function scrollGrid(rail: HTMLElement | null, el: HTMLElement, behavior: ScrollBehavior) {
  const top = gridTop(goalOf(rail!, 'top') ?? rail!.scrollTop, {
    top: el.offsetTop - (el.offsetParent === rail ? 0 : rail!.offsetTop),
    height: el.offsetHeight,
    margin: parseFloat(getComputedStyle(el).scrollMarginTop) || 0,
    view: rail!.clientHeight,
    max: rail!.scrollHeight - rail!.clientHeight
  });
  scrollDown(rail!, top, behavior);
}

/** De haut en bas : la grille, ou les rangées de la Boutique */
export function scrollDown(list: HTMLElement, top: number, behavior: ScrollBehavior = isMovingFast() || prefersReducedMotion() ? 'instant' : 'smooth') {
  railGoals.set(list, { top, until: performance.now() + 1000 });
  list.scrollTo({ top, behavior });
}

/** Où chaque rangée ou grille s'arrêtera */
let railGoals = new WeakMap<Element, { left?: number; top?: number; until: number }>();

function goalOf(rail: Element, side: 'left' | 'top') {
  const goal = railGoals.get(rail);
  return goal && performance.now() < goal.until ? goal[side] : undefined;
}

/** La molette ou le doigt reprend la main : la rangée ne va plus où on l'envoyait */
export function forgetRailGoal() {
  railGoals = new WeakMap();
}

/** Le doigt a fait défiler les jaquettes : le choix suit, sinon Jouer lancerait un jeu sorti de l'écran.
    Dans une rangée, la deuxième visible : la rangée garde toujours une jaquette avant celle choisie (railFirst) */
export function chooseInView(rail: HTMLElement) {
  const view = rail.getBoundingClientRect();
  const boxes = [...rail.querySelectorAll<HTMLElement>('.poster')].map((el) => ({
    index: Number(el.dataset.idx ?? el.dataset.mediaIdx),
    chosen: el.classList.contains('selected'),
    box: el.getBoundingClientRect()
  }));
  const isIn = (x: number, y: number) => x >= view.left - 1 && x <= view.right + 1 && y >= view.top - 1 && y <= view.bottom + 1;
  const chosen = boxes.find((b) => b.chosen)?.box;
  if (chosen && isIn(chosen.left + chosen.width / 2, chosen.top + chosen.height / 2)) return;
  const seen = boxes.filter(({ box }) => isIn(box.left, box.top) && isIn(box.right, box.bottom));
  if (!seen.length) return;
  const media = state.screen === 'media';
  const from = chosen ? boxes.find((b) => b.chosen)!.index : state.selectedIndex;
  const before = from < seen[0].index;
  let index: number;
  if (state.screen === 'library') {
    const columns = gridColumns(rail);
    const row = Math.floor((before ? seen[0] : seen.at(-1)!).index / columns);
    index = Math.min(row * columns + (from % columns), getVisibleItems().length - 1);
  } else {
    const peek = seen.length >= 3 ? 1 : 0;
    index = (before ? seen[peek] : seen.at(-1 - peek)!).index;
  }
  state.zone = 'cards';
  if (media) chooseMediaApp(index);
  else if (state.screen === 'deals') chooseDeal(rail.dataset.shelf!, index);
  else {
    state.selectedIndex = index;
    renderStage();
  }
}

/** Ce qu'il reste à défiler : le curseur attend la jaquette là où elle s'arrêtera, au lieu de courir après */
export function railOffset(el: HTMLElement) {
  const rail = el.closest('.game-rail');
  // Dans la Boutique, la page descend pendant que sa rangée va de côté
  const list = el.closest('.deals-page') || rail;
  const left = rail ? goalOf(rail, 'left') : undefined;
  const top = list ? goalOf(list, 'top') : undefined;
  return {
    x: left === undefined ? 0 : rail!.scrollLeft - Math.min(left, rail!.scrollWidth - rail!.clientWidth),
    y: top === undefined ? 0 : list!.scrollTop - Math.min(top, list!.scrollHeight - list!.clientHeight)
  };
}

// Rien à afficher : on cherche encore, la recherche a échoué, ou il n'y a vraiment rien
export interface EmptyState {
  title: string;
  text?: string;
  loading?: boolean;
  error?: boolean;
  actions: { label: string; run(): unknown }[];
}

function emptyState(): EmptyState {
  if (state.loading === 'loading') return { title: t('home.empty.loading'), loading: true, actions: [] };
  if (state.loading === 'error') {
    return {
      title: t('home.empty.error_title'),
      text: t('home.empty.error_text', { error: state.loadError }),
      error: true,
      actions: [{ label: t('home.empty.retry'), run: startLibrary }]
    };
  }
  if (state.searchQuery) {
    const narrowed = state.activeFilter !== 'all' || hasActiveLibraryFilters();
    return {
      title: t('home.empty.search_title', { query: state.searchQuery }),
      actions: [
        ...(narrowed ? [{ label: t('home.empty.search_all'), run: searchAllGames }] : []),
        { label: t('home.empty.clear_search'), run: clearSearch }
      ]
    };
  }
  if (state.screen === 'library' && (onPassTab() || onLunaTab() || onCloudTab() || onGfnTab() || hasActiveLibraryFilters())) {
    return {
      title: t('home.empty.filters_title'),
      actions: [{ label: t('home.empty.clear_filters'), run: clearLibraryFilters }]
    };
  }
  const add = { label: t('home.empty.add_game'), run: openAddGame };
  if (state.screen === 'library' && state.activeFilter === 'favorites') {
    return {
      title: t('home.empty.favorites_title'),
      text: t('home.empty.favorites_text'),
      actions: [{ label: t('home.empty.see_all_games'), run: showAllGames }]
    };
  }
  if (state.screen === 'library' && state.activeFilter === 'manual') {
    return { title: t('home.empty.manual_title'), actions: [add] };
  }
  return {
    title: t('home.empty.no_games_title'),
    text: t('home.empty.no_games_text'),
    actions: [...storeActions(), { label: t('home.empty.rescan'), run: rescanAllStores }, add]
  };
}

const LAUNCHERS: Record<string, string> = { steam: 'Steam', epic: 'Epic Games', gog: 'GOG Galaxy', xbox: 'Xbox' };
let launchers: string[] | null = null; // boutiques présentes sur ce PC, demandées la première fois qu'il n'y a aucun jeu

/** Un premier jeu s'installe depuis une boutique : celles de ce PC, sinon Steam à télécharger */
function storeActions() {
  if (!hasTauri) return [];
  if (!launchers) {
    launchers = [];
    invokeBackend('installed_launchers')
      .then((found) => {
        launchers = found && found.length ? found : ['get_steam'];
        renderStage();
      })
      .catch(() => {});
  }
  const open = <K extends keyof Commands>(command: K, args: Commands[K]['args']) => () => {
    expectChange();
    return invokeBackend(command, args).catch((err) => showToast(String(err), true));
  };
  return launchers.map((store) =>
    store === 'get_steam'
      ? { label: t('home.empty.get_steam'), run: open('open_download_page', { program: 'steam' }) }
      : { label: t('home.empty.open_store', { store: LAUNCHERS[store] }), run: open('open_launcher', { store }) }
  );
}

function searchAllGames() {
  state.activeFilter = 'all';
  clearLibraryFilters();
}

function showAllGames() {
  state.activeFilter = 'all';
  state.selectedIndex = 0;
  renderStage();
}

const SLEEPING_BEAR = '<svg class="empty-bear" viewBox="0 0 512 512" aria-hidden="true"><use href="#vesperBear"/></svg>';

/** Le message quand il n'y a rien à montrer. `ghosts` : jaquettes vides pendant qu'on cherche. `focus` : le bouton choisi */
export function emptyHtml({ title, text, loading, error, actions }: EmptyState, ghosts: number, focus = -1) {
  return `
    <div class="empty-box ${loading ? 'is-loading' : ''} ${error ? 'is-error' : ''}" role="${error ? 'alert' : 'status'}">
      ${loading ? '<span class="busy-spinner" aria-hidden="true"></span>' : SLEEPING_BEAR}
      <div class="empty-copy"><strong>${escapeHtml(title)}</strong>${text ? `<p>${escapeHtml(text)}</p>` : ''}</div>
      ${
        actions.length
          ? `<div class="empty-actions">${actions
              .map(
                ({ label }, i) =>
                  `<button type="button" class="${i ? 'btn-secondary' : 'btn-play'} ${i === focus ? 'focused-row' : ''}" data-empty-action="${i}">${label}</button>`
              )
              .join('')}</div>`
          : ''
      }
    </div>${loading ? '<span class="poster poster-ghost" aria-hidden="true"></span>'.repeat(ghosts) : ''}`;
}

function renderEmptyLibrary(rail: HTMLElement) {
  const empty = emptyState();
  const { actions } = empty;
  state.emptyFocus = Math.max(0, Math.min(actions.length - 1, state.emptyFocus));
  rail.innerHTML = emptyHtml(empty, state.screen === 'library' ? 14 : 8, state.emptyFocus);
  rail.querySelectorAll<HTMLElement>('[data-empty-action]').forEach((btn) => {
    btn.onclick = () => actions[Number(btn.getAttribute('data-empty-action'))].run();
  });
  refreshGlyphs();
}

// Accueil : « Hier · 12 h de jeu ». Quand la jauge est à droite, elle donne déjà le temps passé
function playedLine(game: Game) {
  if (state.screen !== 'home') return [];
  const last = lastPlayed(game);
  const played = playedSeconds(game.id);
  const gauge = prefs.home_info === 'full' && homeLook() === 'covers' && durationGoal(game);
  return [
    last > 0 && capitalize(formatWhen(last)),
    played >= 60 && !gauge && t('home.played_time', { time: formatPlayed(played) })
  ];
}

/** « 30 h de jeu · Epic Games · Pas installé » */
function ownedLine(game: MissingGame) {
  const played = playedSeconds(game.id);
  return [played >= 60 && t('home.played_time', { time: formatPlayed(played) }), storeNames(game), t('owned.not_installed')].filter(Boolean).join(' · ');
}

/** Pied de la Bibliothèque : « 48 h de jeu · Hier · Epic Games ». Les versions de Minecraft comptent ensemble */
function libraryLine(game: Game) {
  const times = new Set((game.versions || [game]).map((g) => playedByStore(g.id)));
  const played = [...times].reduce((sum, { total }) => sum + total, 0);
  const last = lastPlayed(game);
  const facts = [
    played >= 60 && t('home.played_time', { time: formatPlayed(played) }),
    last > 0 && capitalize(formatWhen(last))
  ].filter(Boolean);
  return [
    passNotice(game),
    ...(facts.length ? facts : [t('library.never_played')]),
    game.versions ? t('minecraft.versions', { count: game.versions.length }) : game.store_name
  ]
    .filter(Boolean)
    .join(' · ');
}

function storeLine(game: Game) {
  if (state.screen === 'library') return libraryLine(game);
  const minecraft = minecraftVersion(game);
  if (game.versions) {
    const last = lastPlayed(game) && t('minecraft.last_played', { version: `${minecraft!.launcher} ${minecraft!.version}` });
    return [t('minecraft.versions', { count: game.versions.length }), last].filter(Boolean).join(' · ');
  }
  const underLogo = minecraft && state.screen === 'home' && game.logo_data_url;
  return [passNotice(game), ...playedLine(game), underLogo && `Minecraft ${minecraft.version}`, game.store_name].filter(Boolean).join(' · ');
}

// « Vous en étiez là, hier » et la note laissée en partant
function renderHeroNote({ kind, game }: VisibleItem) {
  // Les autres dispositions la laissent à la Fiche : rien ne cache l'image
  const moment = kind === 'game' && state.screen === 'home' && homeLook() === 'covers' && momentOf(game);
  const html = moment ? momentHtml(moment, { note: getGameMeta(game.id).note }) : '';
  const el = document.getElementById('heroNote');
  el!.hidden = !moment;
  if (!moment && state.zone === 'moment') state.zone = 'cards';
  // La vignette ne clignote pas à chaque redessin
  if (el!.dataset.shown !== html) {
    el!.dataset.shown = html;
    el!.innerHTML = html;
    if (moment) el!.querySelector<HTMLButtonElement>('button')!.onclick = openShownMoment;
  }
  markMoment();
}

const momentButton = () => document.querySelector<HTMLElement>('#heroNote:not([hidden]) .moment-picture');

function markMoment() {
  const btn = momentButton();
  if (btn) btn.classList.toggle('focused-row', state.zone === 'moment');
}

/** Sous les jaquettes : la dernière image de la partie, quand il y en a une, ou les menus de l'accueil Console */
function enterZone(zone: string) {
  state.zone = zone;
  markMoment();
  renderDock();
  renderStageHints();
}

function openShownMoment() {
  const current = getVisibleItems()[state.selectedIndex];
  if (current && current.kind === 'game') openMoment(current.game);
}

/** Éditer la note « Où j'en étais » directement depuis la vignette de l'accueil (□) */
export function editMomentNote() {
  const current = getVisibleItems()[state.selectedIndex];
  const game = current && current.kind === 'game' ? current.game : null;
  if (!game) return;
  const el = document.getElementById('heroNote');
  if (!el || el.hidden || (document.getElementById('heroNoteInput') as HTMLInputElement | null)) return;
  const note = getGameMeta(game.id).note || '';
  el.dataset.shown = '';
  el.innerHTML = `<input type="text" id="heroNoteInput" class="hub-note-input hero-note-input" maxlength="240" autocomplete="off" value="${escapeHtml(note)}" placeholder="${escapeHtml(t('hub.note_placeholder'))}" aria-label="${escapeHtml(t('hub.note'))}" />`;
  const input = (document.getElementById('heroNoteInput') as HTMLInputElement | null);
  const cancel = () => {
    el.dataset.shown = '';
    renderStage();
  };
  const save = () => {
    const next = input!.value.trim().slice(0, 240);
    saveGameMeta(game.id, { note: next });
    sayDone(next ? t('hub.note_saved') : t('hub.note_cleared'));
    el.dataset.shown = '';
    renderStage();
  };
  input!.onkeydown = (e) => {
    if (e.key !== 'Enter' && e.key !== 'Escape') return;
    e.preventDefault();
    e.stopPropagation();
    if (e.key === 'Enter') save();
    else cancel();
  };
  if (state.usingPad) openKeyboardFor(input!, { onConfirm: save, onClose: cancel });
  else input!.focus();
}

/** Le jeu choisi est celui qui est ouvert : Reprendre et Fermer vont ensemble */
export function isChosenOpen() {
  const current = getVisibleItems()[state.selectedIndex];
  if (current && current.kind === 'luna') return isLunaRunning(current.game);
  if (current && current.kind === 'gfn') return isGfnRunning(current.game);
  return Boolean(current && current.kind === 'game' && isRunning(current.game));
}

/** Relance une animation. Retirer puis remettre sa classe demanderait un calcul de toute la page :
    deux animations jumelles se relaient (.replay) */
function replay(el: HTMLElement, name: string) {
  el.classList.add(name);
  el.classList.toggle('replay');
}

function renderFavoriteButton({ id }: Game) {
  const button = (document.getElementById('btnGameFavorite') as HTMLButtonElement | null);
  if (!button) return;
  const fav = isFavorite(id);
  button.style.display = '';
  button.classList.toggle('is-fav', fav);
  button.setAttribute('aria-pressed', String(fav));
  const star = button.querySelector<HTMLElement>('.btn-fav-star');
  if (star) star.setAttribute('fill', fav ? 'currentColor' : 'none');
  const label = document.getElementById('btnGameFavoriteLabel');
  if (label) label.textContent = t('hero.favorite');
}

/** Luna, Xbox Cloud Gaming et GeForce NOW : ni Fiche ni options, mais un favori */
const STREAMED = {
  luna: { mark: 'Luna', aria: 'luna.card_aria', line: (g: CloudEntry) => lunaLine(g), running: (g: Game) => isLunaRunning(g) },
  xcloud: { mark: 'Xbox Cloud', aria: 'xcloud.card_aria', line: (g: CloudEntry) => cloudLine(g), running: (g: Game) => isCloudRunning(g) },
  gfn: { mark: 'GeForce NOW', aria: 'gfn.card_aria', line: (g: CloudEntry) => gfnLine(g), running: (g: Game) => isGfnRunning(g) }
};
type StreamedItem = Extract<GameItem, { kind: keyof typeof STREAMED }>;
const isStreamed = (item: VisibleItem | null | undefined): item is StreamedItem => Boolean(item && item.kind in STREAMED);
const streamedLine = (item: StreamedItem) => STREAMED[item.kind].line(item.game);

function renderHero(current: VisibleItem | undefined) {
  document.getElementById('btnCloseGame')!.hidden = !isChosenOpen();
  renderHeroNote(current!);
  const online = onlineCopy(current);
  document.getElementById('btnPlayCloud')!.hidden = !online;
  if (online) document.getElementById('btnPlayCloudLabel')!.textContent = online.label;
  const logo = (document.getElementById('heroLogo') as HTMLImageElement | null);
  const title = document.getElementById('heroTitle');
  const store = document.getElementById('heroStore');
  if (current!.kind === 'see-all') {
    logo!.hidden = true;
    logo!.removeAttribute('src');
    title!.hidden = false;
    title!.textContent = t('home.see_all_title', { count: current!.count });
    store!.textContent = t('home.see_all_sub');
    document.getElementById('heroOverrideTag')!.hidden = true;
    document.getElementById('btnPlayLabel')!.textContent = t('home.see_all_btn');
    (document.getElementById('btnPlay') as HTMLButtonElement).classList.remove('starting');
    (document.getElementById('btnGameOptions') as HTMLButtonElement).style.display = 'none';
    const favBtn = (document.getElementById('btnGameFavorite') as HTMLButtonElement | null);
    if (favBtn) favBtn.style.display = 'none';
    const hubBtn = (document.getElementById('btnGameHub') as HTMLButtonElement | null);
    if (hubBtn) hubBtn.style.display = 'none';
    document.getElementById('heroDetails')!.innerHTML = '';
    renderHeroUpdate();
    renderDetailsPeek();
    return;
  }
  if (current!.kind === 'owned' || current!.kind === 'pass') {
    const pass = current!.kind === 'pass';
    logo!.hidden = true;
    logo!.removeAttribute('src');
    title!.hidden = false;
    title!.textContent = current!.game.title;
    store!.textContent = pass ? passLine(current!.game) : ownedLine(current!.game);
    document.getElementById('heroOverrideTag')!.hidden = true;
    document.getElementById('btnPlayLabel')!.textContent = t('owned.install');
    (document.getElementById('btnPlay') as HTMLButtonElement).classList.remove('starting');
    for (const id of ['btnGameOptions', 'btnGameFavorite', 'btnGameHub']) document.getElementById(id)!.style.display = 'none';
    renderHeroDetails();
    renderHeroUpdate();
    renderDetailsPeek();
    return;
  }
  if (isStreamed(current)) {
    const { game } = current;
    const running = STREAMED[current.kind].running(game);
    logo!.hidden = true;
    logo!.removeAttribute('src');
    title!.hidden = false;
    title!.textContent = game.title;
    store!.textContent = streamedLine(current);
    document.getElementById('heroOverrideTag')!.hidden = true;
    const starting = Boolean(state.launching && state.launching.app && state.launching.app.id === game.id);
    document.getElementById('btnPlayLabel')!.textContent = t(starting ? 'home.play_starting' : running ? 'home.play_resume' : 'hero.play');
    (document.getElementById('btnPlay') as HTMLButtonElement).classList.toggle('starting', starting);
    for (const id of ['btnGameOptions', 'btnGameHub']) document.getElementById(id)!.style.display = 'none';
    renderFavoriteButton(game);
    renderHeroDetails();
    renderHeroUpdate();
    renderDetailsPeek();
    return;
  }
  const hubBtnEl = (document.getElementById('btnGameHub') as HTMLButtonElement | null);
  // À l'accueil habituel, la Fiche s'ouvre vers le bas : la ligne sous le jeu le dit déjà
  const look = homeLook();
  if (hubBtnEl) hubBtnEl.style.display = state.screen === 'home' && look === 'covers' ? 'none' : '';
  const { versions } = current!.game;
  const name = versions ? 'Minecraft' : current!.game.title;
  // Le logo remplace le nom, sauf là où il tient sur une ligne : Bibliothèque, Console et Grille
  const logoSrc = state.screen === 'home' && look !== 'console' && look !== 'grid' ? current!.game.logo_data_url : null;

  logo!.hidden = !logoSrc;
  title!.hidden = Boolean(logoSrc);
  title!.textContent = name;
  logo!.alt = logoSrc ? name : '';
  if (logoSrc) {
    if (logo!.getAttribute('src') !== logoSrc) logo!.setAttribute('src', logoSrc);
  } else {
    logo!.removeAttribute('src');
  }

  document.getElementById('heroStore')!.textContent = storeLine(current!.game);
  document.getElementById('heroOverrideTag')!.hidden = !effectivePresetForGame(current!.game.id).hasCustom;
  const starting = state.launching && state.launching.id === current!.game.id;
  document.getElementById('btnPlayLabel')!.textContent = starting
    ? t('home.play_starting')
    : isRunning(current!.game)
      ? t('home.play_resume')
      : t('hero.play');
  (document.getElementById('btnPlay') as HTMLButtonElement).classList.toggle('starting', Boolean(starting));
  renderFavoriteButton(current!.game);
  (document.getElementById('btnGameOptions') as HTMLButtonElement).style.display = '';
  const heroMain = document.querySelector<HTMLElement>('.hero-main');
  if (heroMain && lastHeroGameId !== current!.game.id) {
    lastHeroGameId = current!.game.id;
    // Les détails attendent qu'on s'arrête sur un jeu (voir .details-enter)
    const details = document.getElementById('heroDetails')!;
    details.classList.toggle('is-single', performance.now() - heroSince > 700);
    heroSince = performance.now();
    replay(details, 'details-enter');
    if (!isMovingFast() && !prefersReducedMotion()) replay(heroMain, 'hero-enter');
  }
  renderHeroDetails();
  renderHeroUpdate();
  renderDetailsPeek();
}

export function renderStageHints() {
  const el = document.getElementById('stageHints');
  if (!el) return;
  const library = state.screen === 'library';
  const search: PadHint = ['l3', t('header.search')];
  const filters: PadHint[] = onOwnedTab() && ownedStores().length < 2 ? [] : [['r3', t('header.filters')]];
  let hints: PadHint[];
  if (document.body.classList.contains('session-open')) hints = [['cancel', t('common.close')]];
  else if (state.arrange) hints = arrangeHints();
  else if (state.zone === 'header') hints = [['confirm', escapeHtml(focusedHeaderLabel()) || t('settings.choose')], ['cancel', t('settings.back')], search];
  else if (state.zone === 'moment') {
    const cur = getVisibleItems()[state.selectedIndex];
    const hasNote = Boolean(cur && cur.game && getGameMeta(cur.game.id).note);
    hints = [['confirm', t('moment.open')], ['west', t(hasNote ? 'session.edit_note' : 'session.leave_note')], ['cancel', t('settings.back')], ['view', t('hero.hub')]];
  }
  else if (state.screen === 'media') hints = mediaHints();
  else if (state.screen === 'deals') hints = dealsHints();
  // Aucun jeu : seuls les boutons du message servent
  else if (!getVisibleItems().length) {
    hints = [
      ...(emptyState().actions.length ? [['confirm', t('settings.choose')] as PadHint] : []),
      search,
      ...(library ? filters : []),
      ['menu', t('header.settings')]
    ];
  } else if (library && state.globalProfile.handheld_mode && !state.batchMode) {
    hints = []; // les grands boutons restent, avec les leurs : cette barre se dessinerait par-dessus
  } else if (library) {
    const current = getVisibleItems()[state.selectedIndex];
    const owned = Boolean(current && current.kind !== 'game');
    const streamed = isStreamed(current);
    const online = onlineCopy(current);
    // À la manette, les boutons du jeu ne sont écrits qu'ici ; ailleurs, ils sont juste au-dessus
    const alone = state.usingPad && !state.batchMode;
    const play = state.batchMode ? t('home.hint.select') : escapeHtml(document.getElementById('btnPlayLabel')!.textContent);
    hints = [
      ['confirm', play],
      ...(alone && (!owned || streamed) ? [['west', t(isChosenOpen() ? 'common.close' : 'hero.favorite')]] : []),
      ...(owned ? [] : [['view', t('hero.hub')]]),
      ...(alone && !owned ? [['north', t('hero.options')]] : []),
      ...(alone && online ? [['north', escapeHtml(online.label)]] : []),
      ...(isSortedByName() ? [['rs', t('home.hint.az_jump')]] : []),
      search,
      ...filters,
      ['menu', t('header.settings')]
    ];
  } else if (homeLook() === 'console' || homeLook() === 'minimal') hints = lookHints();
  else {
    hints = [
      // Rangées, écrans et Fiche montrent déjà leur bouton là où ils sont
      ...(state.selectedIndex < getVisibleItems().filter((item) => item.game).length ? [['confirm', t('arrange.hold'), 'hold']] : []),
      search,
      ['menu', t('header.settings')]
    ];
  }
  const html = padHintsHtml(hints);
  if (el.dataset.shown !== html) {
    el.dataset.shown = html;
    el.innerHTML = html;
    refreshGlyphs();
  }
}

/** Console et Minimal n'ont pas les boutons du jeu : ils sont écrits ici */
function lookHints(): PadHint[] {
  if (state.zone === 'dock') return [['confirm', escapeHtml(dockLabel())], ['cancel', t('settings.back')]];
  const chosen = getVisibleItems()[state.selectedIndex];
  const game = chosen.kind === 'game';
  const online = onlineCopy(chosen);
  const cloud: PadHint[] = online ? [['north', escapeHtml(online.label)]] : [];
  if (homeLook() === 'minimal') {
    return [...(game ? [['north', t('hero.options')], ['dpad_down', t('hero.hub')]] as PadHint[] : cloud), ['dpad_up', t('home.hint.menu')]];
  }
  const play: PadHint = ['confirm', escapeHtml(document.getElementById('btnPlayLabel')!.textContent)];
  if (!game) return [play, ...cloud];
  const open = isChosenOpen();
  return [
    play,
    // Au clavier, F reste le favori : fermer le jeu ouvert a son icône en dessous
    ...(open && !state.usingPad ? [] : [['west', t(open ? 'common.close' : 'hero.favorite')] as PadHint]),
    ['view', t('hero.hub')],
    ['north', t('hero.options')]
  ];
}

// Ligne discrète en bas de l'accueil : ouvre la Fiche du jeu choisi
function renderDetailsPeek() {
  const peek = (document.getElementById('detailsPeek') as HTMLButtonElement | null);
  if (!peek) return;
  const cur = state.screen === 'home' ? getVisibleItems()[state.selectedIndex] : null;
  peek.hidden = !cur;
  if (!cur) return;
  // Pas de Fiche ici (« Voir tout », jeu à installer) : sa place reste, sinon les boutons descendraient
  peek.classList.toggle('is-idle', cur.kind !== 'game');
  const html = `<span class="pad-glyph" data-pad-btn="dpad_down"></span><span>${escapeHtml(t('hero.hub'))}</span>`;
  if (peek.dataset.shown !== html) {
    peek.dataset.shown = html;
    peek.innerHTML = html;
  }
}

/** Temps de jeu, durée, succès ou statut viennent d'arriver : tout ce qui les montre à l'écran se met à jour */
export function refreshGameFacts() {
  const items = getVisibleItems();
  const current = items[state.selectedIndex];
  if (!renderedCards || !current) return;
  if (current.kind === 'game') document.getElementById('heroStore')!.textContent = storeLine(current.game);
  else if (isStreamed(current)) document.getElementById('heroStore')!.textContent = streamedLine(current);
  renderHeroNote(current);
  renderHeroDetails();
  renderCards(document.getElementById('gameRail')!, items);
}

function renderHeroDetails() {
  const current = getVisibleItems()[state.selectedIndex];
  const game = current && (current.kind === 'game' || current.kind === 'pass' || isStreamed(current)) ? current.game : null;
  const info = prefs.home_info;
  const el = document.getElementById('heroDetails')!;
  el.dataset.info = info;
  el.innerHTML = !game || info === 'none' ? '' : info === 'full' ? detailsHtml(game) : shortDetailsHtml(game);
}

export function durationGoal(game: Game) {
  const times = durationsOf(game);
  return (times && (times.main || times.extra || times.full)) || 0;
}

/** `told` : le temps de jeu est déjà écrit juste au-dessus */
export function durationGaugeHtml(game: Game, played: number, { told = false } = {}) {
  const goal = durationGoal(game);
  if (!goal) return '';
  const pct = Math.min(100, Math.round((played * 100) / goal));
  const left = goal - played;
  const done = played >= goal;
  const about = { played: formatPlayed(played), goal: formatAbout(goal), left: formatAbout(left) };
  const label = t(`home.duration.${played < 60 || (done && told) ? 'estimated' : done ? 'done' : told ? 'left' : 'remaining'}`, about);
  return `<div class="hero-duration-gauge ${done ? 'is-done' : ''}">
    <div class="hero-duration-head"><span>${escapeHtml(label)}</span>${played >= 60 && !done ? `<span class="mono">${pct}\u00a0%</span>` : ''}</div>
    <span class="hero-duration-track"><i style="width:${pct}%"></i></span>
  </div>`;
}

/** Les étiquettes d'un jeu, chacune vide si elle n'a rien à dire */
function gamePills(game: Game) {
  const status = getGameStatus(game.id);
  const rating = getGameRating(game.id);
  const d = game.details || {};
  const mcClass = (d.metacritic || 0) >= 75 ? 'is-good' : (d.metacritic || 0) >= 50 ? 'is-mid' : 'is-low';
  return {
    status: status.id && `<span class="hero-status-pill status-${escapeHtml(status.id)}">${escapeHtml(status.label)}</span>`,
    stars:
      rating > 0 &&
      `<span class="hero-meta-pill is-stars" aria-label="${escapeHtml(t('home.rating_aria', { rating }))}">${renderStarsText(rating)}</span>`,
    pad:
      d.controller_support === 'full'
        ? `<span class="hero-meta-pill is-pad">${escapeHtml(t('home.controller_full'))}</span>`
        : d.controller_support === 'partial' && `<span class="hero-meta-pill">${escapeHtml(t('home.controller_partial'))}</span>`,
    coop: d.local_coop && `<span class="hero-meta-pill is-coop">${escapeHtml(t('home.local_coop'))}</span>`,
    metacritic: d.metacritic && `<span class="hero-meta-pill is-mc ${mcClass} mono">Metacritic ${d.metacritic}</span>`,
    steam:
      d.steam_review_score != null &&
      d.steam_review_desc &&
      `<span class="hero-meta-pill">${escapeHtml(d.steam_review_desc)} · ${d.steam_review_score}\u00a0%</span>`
  };
}

/** De quoi choisir, pas plus. Les trois lignes sont toujours là, même vides : rien ne bouge d'un jeu à l'autre */
function shortDetailsHtml(game: Game) {
  const d = game.details || {};
  const { coop, pad, stars, metacritic, steam } = gamePills(game);
  const pills = [coop, pad, stars || metacritic || steam].filter(Boolean).slice(0, 2);
  const genres = (d.genres || []).slice(0, 2).join(' · ');
  const pegi = pegiHtml(d.pegi, 'pegi');
  if (!pills.length && !genres && !pegi && !d.description) return '';
  return `
    <div class="hero-badges-row">${pills.join('')}</div>
    <div class="details-top">${pegi}<strong>${escapeHtml(genres)}</strong></div>
    <p class="details-text">${escapeHtml(d.description || '')}</p>
  `;
}

function detailsHtml(game: Game) {
  const progress = achievementsOfGame(game.id);
  const played = playedSeconds(game.id);
  const d = game.details || {};
  const { status, stars, pad, coop, metacritic, steam } = gamePills(game);
  const pills = [status, stars, pad, coop, metacritic, steam].filter(Boolean);
  const pillsHtml = pills.length ? `<div class="hero-badges-row">${pills.join('')}</div>` : '';
  const gaugeHtml = durationGaugeHtml(game, played);
  const achievements =
    progress && progress.total > 0
      ? `<p class="details-sub">${escapeHtml(t('home.achievements_of', { unlocked: progress.unlocked, total: progress.total }))}</p>`
      : progress && progress.unlocked > 0 && progress.percent != null
        ? `<p class="details-sub">${escapeHtml(t('hub.ach_percent', { pct: progress.percent }))}</p>`
        : '';
  if (!game.details) return `${pillsHtml}${gaugeHtml}${achievements}`;
  const line = [...(d.genres || []), d.year].filter(Boolean).join(' · ');
  const notices = [
    d.online_interactions && t('home.notice.online'),
    d.in_game_purchases && t('home.notice.purchases')
  ].filter(Boolean);
  return `
    ${pillsHtml}
    <div class="details-top">
      ${pegiHtml(d.pegi, 'pegi')}
      <div>
        <strong>${escapeHtml(line)}</strong>
        <span class="details-sub">${escapeHtml(d.developer || d.publisher || '')}</span>
      </div>
    </div>
    ${d.description ? `<p class="details-text">${escapeHtml(d.description)}</p>` : ''}
    ${gaugeHtml}
    ${notices.length ? `<p class="details-sub">${notices.join(' · ')}</p>` : ''}
    ${achievements}
  `;
}

// Contenu des cartes affichées : virtualisé au-delà de 60 jeux en Bibliothèque
let renderedCards: { cards: string[]; frame: string; keys: string[]; view: string; virtual: boolean } | null = null;
let virtualBound = false;
let virtualRaf: number | null = null;

function ensureVirtualScrollListener(rail: HTMLElement) {
  if (virtualBound || !rail) return;
  virtualBound = true;
  rail.addEventListener('scroll', () => {
    if (state.screen !== 'library' || !renderedCards || !renderedCards.virtual) return;
    if (virtualRaf) return;
    virtualRaf = requestAnimationFrame(() => {
      virtualRaf = null;
      const items = getVisibleItems();
      if (state.screen === 'library' && items.length > VIRTUAL_THRESHOLD) {
        renderVirtualCards(rail, items);
      }
    });
  });
}

function renderVirtualCards(rail: HTMLElement, items: VisibleItem[]) {
  const cols = gridColumns(rail);
  const totalRows = Math.ceil(items.length / cols);
  const rem = parseFloat(getComputedStyle(document.documentElement).fontSize) || 16;
  const colW = rail.clientWidth > 0 ? Math.max(120, (rail.clientWidth - (cols - 1) * 1.5 * rem) / cols) : 185;
  const rowH = Math.round(colW * (prefs.shape === 'square' ? 1 : 1.5) + 1.5 * rem);
  const viewH = rail.clientHeight || 800;
  const scrollTop = rail.scrollTop || 0;
  const selectedRow = Math.floor(state.selectedIndex / cols);

  let startRow = Math.max(0, Math.floor(scrollTop / rowH) - VIRTUAL_OVERSCAN_ROWS);
  let endRow = Math.min(totalRows - 1, Math.ceil((scrollTop + viewH) / rowH) + VIRTUAL_OVERSCAN_ROWS);
  if (selectedRow < startRow) startRow = Math.max(0, selectedRow - 1);
  if (selectedRow > endRow) endRow = Math.min(totalRows - 1, selectedRow + 1);

  const startIdx = startRow * cols;
  const endIdx = Math.min(items.length, (endRow + 1) * cols);
  const topPx = startRow * rowH;
  const bottomPx = Math.max(0, (totalRows - 1 - endRow) * rowH);
  drawCards(rail, items.slice(startIdx, endIdx), { virtual: true, first: startIdx, topPx, bottomPx });
}

export const cardAt = (idx: number) => document.querySelector<HTMLElement>(`#gameRail .poster[data-idx="${idx}"]`);

/** Les mêmes jaquettes dans un autre ordre : elles changent de place sans être redessinées, leur image ne clignote pas */
export function placeCards(rail: HTMLElement, cards: Element[]) {
  cards.forEach((card, i) => {
    if (rail.children[i] !== card) rail.insertBefore(card, rail.children[i] || null);
  });
}

function cardFrom(html: string) {
  const box = document.createElement('div');
  box.innerHTML = html;
  return box.firstElementChild as HTMLElement;
}

// Dans la même rangée, seuls les jeux arrivés ou partis changent. Faux si la rangée n'est plus la même
function moveCards(rail: HTMLElement, keys: string[], cards: string[]) {
  const before = renderedCards;
  if (!before || before.virtual || rail.children.length !== before.keys.length || new Set(keys).size !== keys.length) return false;
  const from = keys.map((key) => before.keys.indexOf(key));
  const isSame = before.keys.length === keys.length && !from.includes(-1);
  if (!isSame && (before.view !== shownChoice.view || from.every((i) => i < 0))) return false;
  const old = [...rail.children] as HTMLElement[];
  const numbered = (html: string, idx: number) => html.replace(/ data-idx="\d+"/, ` data-idx="${idx}"`);
  const now = from.map((i, idx) => (i < 0 ? cardFrom(cards[idx]) : old[i]));
  old.forEach((card, i) => from.includes(i) || card.remove());
  placeCards(rail, now);
  now.forEach((card, idx) => (card.dataset.idx = String(idx)));
  before.cards = from.map((i, idx) => (i < 0 ? cards[idx] : numbered(before.cards[i], idx)));
  return true;
}

// Teinte sobre et stable dérivée du titre pour les jeux sans jaquette
export function fallbackHue(title: string) {
  let hash = 2166136261;
  for (const ch of String(title || '')) {
    hash ^= ch.charCodeAt(0);
    hash = Math.imul(hash, 16777619);
  }
  return Math.abs(hash) % 360;
}

// Les jaquettes non encore en cache apparaissent en fondu doux (200 ms) au lieu de claquer
function smoothPosterImages(rail: HTMLElement) {
  const isJsdom = typeof navigator !== 'undefined' && /jsdom/i.test(navigator.userAgent || '');
  if (isJsdom) return;
  for (const img of rail.querySelectorAll<HTMLImageElement>('.poster-img')) {
    if (img.complete || img.dataset.fadeBound) continue;
    img.dataset.fadeBound = '1';
    img.classList.add('is-loading');
    const done = () => img.classList.remove('is-loading');
    img.addEventListener('load', done, { once: true });
    img.addEventListener('error', done, { once: true });
  }
}

// Une jaquette, un favori ou un statut qui arrive ne change que sa carte
function drawCards(rail: HTMLElement, items: VisibleItem[], { virtual = false, first = 0, topPx = 0, bottomPx = 0 } = {}) {
  const cards = items.map((item, i) => cardHtml(item, first + i));
  const keys = items.map((item) => (item.game ? `${item.kind}:${item.game.id}` : item.rowId));
  const frame = [virtual, first, topPx, bottomPx, ...keys].join('|');
  if (renderedCards && (renderedCards.frame === frame || (!virtual && moveCards(rail, keys, cards)))) {
    cards.forEach((html, i) => {
      if (html !== renderedCards!.cards[i]) cardAt(first + i)!.outerHTML = html;
    });
  } else {
    const spacer = (height: number) => (height > 0 ? `<div class="virtual-spacer" style="height:${height}px" aria-hidden="true"></div>` : '');
    rail.innerHTML = `${spacer(topPx)}${cards.join('')}${spacer(bottomPx)}`;
  }
  renderedCards = { cards, frame, keys, view: shownChoice.view, virtual };
  smoothPosterImages(rail);

  const old = rail.querySelector<HTMLElement>('.poster.selected');
  const chosen = cardAt(state.selectedIndex);
  if (old && old !== chosen) {
    old.classList.remove('selected');
    old.setAttribute('aria-selected', 'false');
  }
  if (chosen) {
    chosen.classList.add('selected');
    chosen.setAttribute('aria-selected', 'true');
  }
  decorateUpdates();
}

function renderCards(rail: HTMLElement, items: VisibleItem[]) {
  if (state.screen === 'library' && items.length > VIRTUAL_THRESHOLD) {
    ensureVirtualScrollListener(rail);
    renderVirtualCards(rail, items);
    return;
  }
  drawCards(rail, items);
}

const badgeSign = (path: string) =>
  `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="${path}"/></svg>`;
const CHECK_SIGN = badgeSign('m5 12.5 4.5 4.5L19 7.5');
const CUP_SIGN = badgeSign('M7 4h10v5a5 5 0 0 1-10 0zM7 6H4a3 3 0 0 0 3 4M17 6h3a3 3 0 0 1-3 4M12 14v4M8.5 20h7');

/** Entier sur le jeu choisi ; ailleurs, son signe seul, ou rien : les jaquettes se voient */
const badgeHtml = (look: string, label: string, sign = '', attrs = '') =>
  `<span class="poster-badge ${look}"${attrs}>${sign}<span class="poster-badge-text">${escapeHtml(label)}</span></span>`;

function posterBadgesHtml(game: Game) {
  if (prefs.poster_badges === false || state.batchMode) return '';
  const status = getGameStatus(game.id);
  const progress = achievementsOfGame(game.id);
  const is100 = status.id === 'platinum' || isPlatinumProgress(progress);
  let badge = '';
  // Écrit en entier sur toutes les jaquettes, pas seulement sur celle qu'on choisit
  if (isNew(game)) badge = `<span class="poster-badge is-new is-kept">${escapeHtml(t('home.badge.new'))}</span>`;
  else if (is100) {
    badge = badgeHtml('is-gold mono', '100\u00a0%', CUP_SIGN, ` aria-label="${escapeHtml(t('home.badge.completed_100_aria'))}"`);
  } else if (status.id === 'playing') badge = badgeHtml('is-playing', t('home.badge.playing'));
  else if (status.id === 'completed') badge = badgeHtml('is-done', t('home.badge.completed'), CHECK_SIGN);
  const played = playedSeconds(game.id);
  const times = durationsOf(game);
  const goal = times ? times.main || times.extra || 0 : 0;
  const left = goal - played;
  // Le temps qu'il reste dit déjà que le jeu est en cours : une seule étiquette par jaquette
  if ((!badge || status.id === 'playing') && !is100 && !isNew(game) && played >= 300 && left >= 1800 && !minecraftVersion(game)) {
    badge = badgeHtml('mono', `~${formatAbout(left)}`);
  }
  return badge;
}

const writtenName = ({ title, store_name }: Pick<Game, 'title' | 'store_name'>) =>
  `<span class="poster-name">${escapeHtml(title)}${store_name ? `<small class="poster-fallback-store">${escapeHtml(store_name)}</small>` : ''}</span>`;

/** L'image d'une carte. Carrée : l'image carrée du jeu, sinon sa grande image sous son titre, sinon sa jaquette recadrée */
function cardPicture({ game, cover }: GameItem) {
  const image = (src: string, look = '') => `<img class="poster-img${look}" src="${escapeHtml(src)}" alt="" loading="lazy" decoding="async" />`;
  if (prefs.shape === 'square') {
    const { square_data_url: square, hero_data_url: hero, logo_data_url: logo, title } = game;
    if (square) return image(square);
    // Le moteur en sert une copie réduite : seulement pour les images qu'il garde sur ce PC
    if (hero && hero.startsWith('http://vesper-art.')) {
      const name = logo
        ? `<img class="poster-logo" src="${escapeHtml(logo)}" alt="" loading="lazy" decoding="async" />`
        : `<span class="poster-title">${escapeHtml(title)}</span>`;
      return `${image(`${hero}&tile`, ' is-tile')}${name}`;
    }
    if (cover && !isIconCover(game)) return image(cover, ' is-cropped');
  }
  // Une icône ne dit pas toujours de quel jeu il s'agit
  if (cover && isIconCover(game)) return `${image(cover, ' is-icon')}${writtenName(game)}`;
  return cover ? image(cover) : '';
}

const favoriteStar = ({ id }: Game) =>
  isFavorite(id)
    ? `<svg class="poster-fav" viewBox="0 0 24 24" fill="currentColor" role="img" aria-label="${escapeHtml(t('hero.favorite'))}"><path d="M12 2.6l2.9 5.9 6.5.9-4.7 4.6 1.1 6.5L12 17.4l-5.8 3.1 1.1-6.5L2.6 9.4l6.5-.9z"></path></svg>`
    : '';

/** Luna n'a que des images larges, leur titre dessiné au milieu : entières, sur leur propre flou */
const widePicture = ({ tiny, cover }: { tiny: string | null; cover: string | null }) =>
  cover ? `${tiny ? `<img class="poster-img" src="${escapeHtml(tiny)}" alt="" loading="lazy" decoding="async" />` : ''}<img class="poster-wide" src="${escapeHtml(cover)}" alt="" loading="lazy" decoding="async" />` : '';

function cardHtml(item: VisibleItem, idx: number) {
  if (item.kind === 'see-all') {
    return `<button type="button" class="poster poster-see-all" data-idx="${idx}" data-see-all="${escapeHtml(item.rowId)}" role="option" aria-selected="false" tabindex="-1" aria-label="${escapeHtml(t('home.see_all_aria', { count: item.count }))}"><span class="see-all-count mono">+${item.more}</span><span class="see-all-label">${escapeHtml(t('home.see_all_btn'))}</span></button>`;
  }
  const { versions } = item.game;
  const count = versions && t('minecraft.versions', { count: versions.length });
  const name = versions ? `Minecraft, ${count}` : item.game.title;
  const shown = item.kind === 'luna' ? widePicture(item.game.luna) : cardPicture(item);
  const fallback = !shown;
  const fallbackStyle = fallback ? ` style="--poster-hue:${fallbackHue(name)}"` : '';
  const picture = shown || writtenName({ title: name, store_name: item.game.store_name });
  if (item.kind === 'owned') {
    return `<button type="button" class="poster poster-owned ${fallback ? 'is-fallback' : ''}"${fallbackStyle} data-idx="${idx}" role="option" aria-selected="false" tabindex="-1" aria-label="${escapeHtml(t('owned.card_aria', { title: name }))}">${picture}<svg class="poster-get" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 4v11M7 10.5l5 5 5-5M5 20h14"/></svg></button>`;
  }
  if (item.kind === 'pass') {
    const until = passBadge(item.game);
    const mark = until || (onPassTab() || state.screen === 'home' ? '' : 'Game Pass');
    return `<button type="button" class="poster ${fallback ? 'is-fallback' : ''}"${fallbackStyle} data-idx="${idx}" role="option" aria-selected="false" tabindex="-1" aria-label="${escapeHtml(t('pass.card_aria', { title: name }))}">${picture}${mark && `<span class="poster-marks"><span class="poster-badge is-kept">${escapeHtml(mark)}</span></span>`}</button>`;
  }
  const star = favoriteStar(item.game);
  if (isStreamed(item)) {
    const { mark: service, aria } = STREAMED[item.kind];
    const mark = onLunaTab() || onCloudTab() || onGfnTab() ? (item.game.installed ? t('luna.installed') : '') : service;
    return `<button type="button" class="poster ${fallback ? 'is-fallback' : ''}"${fallbackStyle} data-idx="${idx}" role="option" aria-selected="false" tabindex="-1" aria-label="${escapeHtml(t(aria, { title: name }))}">${picture}${mark && `<span class="poster-marks"><span class="poster-badge is-kept">${escapeHtml(mark)}</span></span>`}${star}</button>`;
  }
  const marks = posterBadgesHtml(item.game);
  const minecraft = !fallback && minecraftVersion(item.game);
  const label = versions ? `<b>${escapeHtml(count)}</b>` : minecraft && `<b>${escapeHtml(minecraft.version)}</b><span>${minecraft.launcher}</span>`;
  const version = minecraft ? `<span class="poster-version" aria-hidden="true">${label}</span>` : '';
  const checked = state.batchMode && state.batchSelectedIds.has(item.game.id);
  const batch = state.batchMode ? `<span class="poster-check ${checked ? 'checked' : ''}" aria-hidden="true">${checked ? '✓' : ''}</span>` : '';
  return `<button type="button" class="poster ${fallback ? 'is-fallback' : ''} ${checked ? 'batch-selected' : ''}"${fallbackStyle} data-idx="${idx}" role="option" aria-selected="false" tabindex="-1" aria-label="${escapeHtml(name)}">${picture}${version}${marks && `<span class="poster-marks">${marks}</span>`}${star}${batch}</button>`;
}

export function openSeeAll(item: SeeAllItem) {
  if (!item || item.kind !== 'see-all') return;
  const rowId = item.rowId;
  state.libraryFilters = { status: '', collection: '', genre: '', duration: '', controller: '', unplayed: false };
  if (rowId.startsWith('pass-')) {
    state.activeFilter = PASS_TAB;
    state.passFilters = { show: rowId.slice(5), genre: '' };
  } else if (rowId === 'favorites') state.activeFilter = 'favorites';
  else if (rowId === 'local_coop') {
    state.activeFilter = 'all';
    state.libraryFilters.controller = 'coop';
  } else if (rowId === 'main') state.activeFilter = 'all';
  else if (state.stores.some((s) => s.id === rowId)) state.activeFilter = rowId;
  else if (state.collections.some((c) => c.id === rowId)) {
    state.activeFilter = 'all';
    state.libraryFilters.collection = rowId;
  } else {
    state.activeFilter = 'all';
  }
  showScreen('library', { fresh: true });
}

function durationFilterLabels() {
  return {
    short: t('home.duration_filter.short'),
    medium: t('home.duration_filter.medium'),
    long: t('home.duration_filter.long')
  };
}

function controllerFilterLabels() {
  return {
    full: t('home.controller_full'),
    any: t('home.controller_filter.any'),
    coop: t('home.local_coop')
  };
}

/** Dans le champ, à chaque lettre : « 12 jeux » */
function renderSearchCount(items: VisibleItem[]) {
  const el = document.getElementById('searchCount')!;
  el.hidden = state.screen !== 'library' || !state.searchQuery;
  el.textContent = el.hidden ? '' : items.length ? tCount(items.length, 'collections.game_count_one', 'collections.game_count_many') : t('library.found_none');
}

function renderLibraryTools(items: VisibleItem[]) {
  renderOwnedNote();
  renderSearchCount(items);
  const el = document.getElementById('libraryTools');
  if (!el) return;
  if (state.screen !== 'library') {
    el.hidden = true;
    return;
  }
  const f: Partial<LibraryFilters> = onOwnedTab() || onPassTab() || onLunaTab() || onCloudTab() || onGfnTab() ? {} : state.libraryFilters || {};
  const durLabels: Record<string, string> = durationFilterLabels();
  const ctrlLabels: Record<string, string> = controllerFilterLabels();
  const chips: { key: string; label: string }[] = [];
  const store = onOwnedTab() && chosenOwnedStore();
  if (store) chips.push({ key: 'store', label: t('home.chip.store', { value: store.name }) });
  if (onPassTab()) {
    const { show, genre } = state.passFilters;
    if (show) chips.push({ key: 'pass-show', label: t(`pass.show_${show}`) });
    if (genre) chips.push({ key: 'pass-genre', label: t('home.chip.genre', { value: genre }) });
  }
  if (onLunaTab() && state.lunaFilters.show) chips.push({ key: 'luna-show', label: t('luna.show_favorites') });
  if (onCloudTab() && state.cloudFilters.show) chips.push({ key: 'cloud-show', label: t('luna.show_favorites') });
  if (onGfnTab() && state.gfnFilters.show) chips.push({ key: 'gfn-show', label: t('luna.show_favorites') });
  if (f.status) {
    const st = GAME_STATUSES.find((s) => s.id === f.status);
    chips.push({ key: 'status', label: t('home.chip.status', { value: st ? st.label : f.status }) });
  }
  if (f.collection) {
    const col = state.collections.find((c) => c.id === f.collection);
    chips.push({ key: 'collection', label: t('home.chip.collection', { value: col ? col.name : f.collection }) });
  }
  if (f.genre) chips.push({ key: 'genre', label: t('home.chip.genre', { value: f.genre }) });
  if (f.duration) chips.push({ key: 'duration', label: t('home.chip.duration', { value: durLabels[f.duration] || f.duration }) });
  if (f.controller) chips.push({ key: 'controller', label: ctrlLabels[f.controller] || f.controller });
  if (f.unplayed) chips.push({ key: 'unplayed', label: t('home.chip.unplayed') });

  if (!chips.length && !state.batchMode) {
    el.hidden = true;
    el.dataset.shown = '';
    el.innerHTML = '';
    return;
  }

  el.hidden = false;
  const selCount = state.batchSelectedIds.size;
  const filtersHtml = chips.length
    ? `<div class="lib-filters">
        ${chips
          .map(
            (c) =>
              `<button type="button" class="lib-chip active" data-remove-filter="${escapeHtml(c.key)}" aria-label="${escapeHtml(t('home.chip.remove_aria', { label: c.label }))}">${escapeHtml(c.label)} <span aria-hidden="true">×</span></button>`
          )
          .join('')}
        ${chips.length > 1 ? `<button type="button" class="lib-chip" data-lib-reset>${escapeHtml(t('home.chip.clear_all'))}</button>` : ''}
      </div>`
    : '';
  const batchHtml = state.batchMode
    ? `<div class="lib-batch-bar">
        <span class="lib-batch-count mono">${escapeHtml(tCount(selCount, 'home.batch.selected_one', 'home.batch.selected_plural'))}</span>
        <button type="button" class="lib-chip" data-batch-action="favorite" ${selCount ? '' : 'disabled'}>${escapeHtml(t('hero.favorite'))}</button>
        <button type="button" class="lib-chip is-danger" data-batch-action="hide" ${selCount ? '' : 'disabled'}>${escapeHtml(t('home.batch.hide'))}</button>
        <button type="button" class="lib-chip" data-batch-action="cancel">${escapeHtml(t('home.batch.done'))}</button>
      </div>`
    : '';

  const html = `${filtersHtml}${batchHtml}`;
  if (el.dataset.shown !== html) {
    el.dataset.shown = html;
    el.innerHTML = html;
  }
}

const AZ_LETTERS = ['#', ...'ABCDEFGHIJKLMNOPQRSTUVWXYZ'.split('')];

function firstLetterOf(title: string) {
  const norm = normalizeText(title).toUpperCase();
  const ch = norm.charAt(0);
  return ch >= 'A' && ch <= 'Z' ? ch : '#';
}

function renderLibraryAzBar(items: VisibleItem[]) {
  const el = document.getElementById('libraryAzBar');
  if (!el) return;
  if (state.screen !== 'library' || !isSortedByName()) {
    el.hidden = true;
    return;
  }
  const present = new Set();
  for (const item of items) {
    if (item.game) present.add(firstLetterOf(item.game.title));
  }
  const letters = AZ_LETTERS.filter((letter) => present.has(letter));
  if (letters.length < 2) {
    el.hidden = true;
    return;
  }
  el.hidden = false;
  const cur = items[state.selectedIndex];
  const curLetter = cur && cur.game ? firstLetterOf(cur.game.title) : '';
  const html = letters
    .map(
      (letter) =>
        `<button type="button" class="az-btn ${letter === curLetter ? 'active' : ''}" data-az="${letter}" aria-label="${escapeHtml(t('home.az_aria_letter', { letter }))}">${letter}</button>`
    )
    .join('');
  if (el.dataset.shown !== html) {
    el.dataset.shown = html;
    el.innerHTML = html;
  }
}

let azHudTimer: ReturnType<typeof setTimeout> | null = null;

function showAzHud(letter: string | null) {
  const hud = document.getElementById('azHud');
  if (!hud || !letter) return;
  hud.textContent = letter;
  hud.classList.add('visible');
  hud.setAttribute('aria-hidden', 'false');
  clearTimeout(azHudTimer!);
  azHudTimer = setTimeout(() => {
    hud.classList.remove('visible');
    hud.setAttribute('aria-hidden', 'true');
  }, 900);
  if (azHudTimer && typeof azHudTimer.unref === 'function') azHudTimer.unref();
}

export function jumpToLetter(letter: string | null) {
  if (state.screen !== 'library') return;
  if (!isSortedByName()) {
    state.librarySort = 'name';
    keepInPage('vesper.library.sort', 'name');
  }
  const items = getVisibleItems();
  const idx = items.findIndex((item) => item.game && firstLetterOf(item.game.title) === letter);
  if (idx >= 0) {
    state.zone = 'cards';
    state.selectedIndex = idx;
    renderStage();
    showAzHud(letter);
  }
}

// « À installer » est toujours par nom, et rien n'est encore connu de ses jeux : il n'y a que leur boutique
function ownedFilterRows(): FilterRow[] {
  return [
    {
      id: 'store',
      label: t('home.drawer.store'),
      options: [
        { value: '', label: t('home.drawer.all_fem') },
        ...ownedStores().map((s) => ({ value: s.id, label: `${s.name} (${s.count})` }))
      ],
      value: state.ownedStore,
      set: (value: SettingValue) => {
        state.ownedStore = value;
      }
    },
    searchFilterRow()
  ];
}

function passFilterRows(): FilterRow[] {
  const row = (id: keyof typeof state.passFilters, label: string, options: SettingsOption[]) => ({
    id,
    label,
    options,
    value: state.passFilters[id],
    set: (value: SettingValue) => {
      state.passFilters[id] = value;
    }
  });
  return [
    row('show', t('pass.show'), [
      { value: '', label: t('pass.show_all') },
      { value: 'new', label: t('pass.show_new') },
      { value: 'leaving', label: t('pass.show_leaving') }
    ]),
    row('genre', t('home.drawer.genre'), [{ value: '', label: t('library.all') }, ...passGenres().map((g) => ({ value: g, label: g }))]),
    searchFilterRow()
  ];
}

/** Luna, Xbox Cloud Gaming et GeForce NOW */
function streamedFilterRows(filters: { show: string }): FilterRow[] {
  return [
    {
      id: 'show',
      label: t('pass.show'),
      options: [
        { value: '', label: t('pass.show_all') },
        { value: 'favorites', label: t('luna.show_favorites') }
      ],
      value: filters.show,
      set: (value: SettingValue) => {
        filters.show = value;
      }
    },
    searchFilterRow()
  ];
}

const searchFilterRow = () => ({
  id: 'search',
  label: t('home.drawer.search_game'),
  text: state.searchQuery || t('home.drawer.keyboard'),
  run: () => {
    closeFilterDrawer();
    openSearch();
  }
});

function getFilterDrawerRows(): FilterRow[] {
  if (onOwnedTab()) return ownedFilterRows();
  if (onPassTab()) return passFilterRows();
  if (onLunaTab()) return streamedFilterRows(state.lunaFilters);
  if (onCloudTab()) return streamedFilterRows(state.cloudFilters);
  if (onGfnTab()) return streamedFilterRows(state.gfnFilters);
  const f = state.libraryFilters || {};
  const genres = getAvailableGenres();
  const filter = (id: keyof LibraryFilters, label: string, options: SettingsOption[]) => ({
    id,
    label,
    options,
    value: f[id] || '',
    set: (value: SettingValue) => {
      state.libraryFilters[id] = value as never;
    }
  });

  const rows: FilterRow[] = [
    {
      id: 'sort',
      label: t('home.drawer.sort_by'),
      options: LIBRARY_SORTS.map((s) => ({ value: s.id, label: s.label })),
      value: state.librarySort,
      set: (value: SettingValue) => {
        state.librarySort = value;
        keepInPage('vesper.library.sort', String(value));
      }
    },
    filter('status', t('home.drawer.status'), [
      { value: '', label: t('library.all') },
      ...GAME_STATUSES.filter((s) => s.id).map((s) => ({ value: s.id, label: s.label }))
    ])
  ];
  if (state.collections.length) {
    rows.push(
      filter('collection', t('home.drawer.collection'), [
        { value: '', label: t('home.drawer.all_fem') },
        ...state.collections.map((c) => ({ value: c.id, label: c.name }))
      ])
    );
  }
  if (genres.length) {
    rows.push(filter('genre', t('home.drawer.genre'), [{ value: '', label: t('library.all') }, ...genres.map((g) => ({ value: g, label: g }))]));
  }
  rows.push(
    filter('duration', t('home.drawer.duration'), [
      { value: '', label: t('home.drawer.all_fem') },
      ...Object.entries(durationFilterLabels()).map(([value, label]) => ({ value, label }))
    ]),
    filter('controller', t('home.drawer.controller'), [
      { value: '', label: t('library.all') },
      ...Object.entries(controllerFilterLabels()).map(([value, label]) => ({ value, label }))
    ]),
    {
      id: 'unplayed',
      label: t('home.drawer.unplayed_only'),
      toggle: true,
      value: Boolean(f.unplayed),
      set: (value: SettingValue) => {
        state.libraryFilters.unplayed = value;
      }
    },
    {
      id: 'batch',
      label: state.batchMode ? t('home.drawer.batch_exit') : t('home.drawer.batch_start'),
      text: state.batchMode ? tCount(state.batchSelectedIds.size, 'home.drawer.batch_chosen_one', 'home.drawer.batch_chosen_many') : t('home.drawer.enable'),
      run: () => {
        runBatchAction(state.batchMode ? 'cancel' : 'start');
        closeFilterDrawer();
      }
    },
    searchFilterRow()
  );
  if (hasActiveLibraryFilters()) {
    rows.push({ id: 'reset', label: t('home.drawer.reset_all'), text: t('home.drawer.clear'), run: clearLibraryFilters });
  }
  return rows;
}

/** Une ligne du panneau de filtres */
interface FilterRow {
  id: string;
  label: string;
  options?: SettingsOption[];
  value?: SettingValue;
  text?: string;
  toggle?: boolean;
  set?(value: SettingValue): void;
  run?(): unknown;
}

function setFilterRow(row: FilterRow, value: SettingValue) {
  row.set!(value);
  state.selectedIndex = 0;
  renderStage();
}

// La ligne dont la liste de choix est ouverte
function pickedFilterRow(rows: FilterRow[]) {
  const { picker } = state.filterDrawer;
  return picker && rows.find((r) => r.id === picker.rowId);
}

export function openFilterDrawer() {
  if (onOwnedTab() && ownedStores().length < 2) return; // une seule boutique : rien à filtrer
  if (state.screen !== 'library') showScreen('library');
  state.filterDrawer = { open: true, focusIndex: 0, picker: null };
  syncAmbienceVeil();
  renderFilterDrawer();
}

export function closeFilterDrawer() {
  if (!state.filterDrawer.open) return;
  state.filterDrawer.open = false;
  state.filterDrawer.picker = null;
  syncAmbienceVeil();
  const el = document.getElementById('libraryFilterDrawer');
  if (el) {
    el.classList.remove('open');
    el.setAttribute('aria-hidden', 'true');
  }
  renderStage();
}

export function renderFilterDrawer() {
  const el = document.getElementById('libraryFilterDrawer');
  if (!el) return;
  if (!state.filterDrawer.open) {
    el.classList.remove('open');
    el.setAttribute('aria-hidden', 'true');
    return;
  }
  const rows = getFilterDrawerRows();
  const drawer = state.filterDrawer;
  drawer.focusIndex = Math.max(0, Math.min(rows.length - 1, drawer.focusIndex));
  const picked = pickedFilterRow(rows);
  const total = getVisibleItems().length;
  // Les mêmes lignes et le même panneau que dans les Réglages
  const valueHtml = (r: FilterRow) => {
    if (r.toggle) return '<span class="switch" aria-hidden="true"></span>';
    const text = r.options ? `‹ ${(r.options.find((o) => o.value === r.value) || r.options[0]).label} ›` : r.text;
    return `<span class="set-value">${escapeHtml(text)}</span>`;
  };
  const check =
    '<svg class="pick-check" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" aria-hidden="true"><path d="M5 12.5l4.5 4.5L19 7.5"/></svg>';
  const optionHtml = (o: SettingsOption, idx: number) => {
    const current = o.value === picked!.value;
    return `<button type="button" class="pick-option filter-drawer-row ${idx === drawer.picker!.index ? 'focused-row' : ''}" data-filter-option="${idx}" role="option" aria-selected="${current}">
            <span class="set-label">${escapeHtml(o.label)}</span>${current ? check : ''}
          </button>`;
  };
  const rowHtml = (r: FilterRow, idx: number) => `<button type="button" class="set-row filter-drawer-row ${idx === drawer.focusIndex ? 'focused-row' : ''}" data-filter-row="${idx}"${r.toggle ? ` role="switch" aria-checked="${r.value}"` : ''}>
            <span class="set-label">${escapeHtml(r.label)}</span>
            ${valueHtml(r)}
          </button>`;
  const hints: PadHint[] = picked
    ? [['confirm', t('settings.choose')]]
    : [
        ['dpad', t('home.drawer.hint_change')],
        ['confirm', rows[drawer.focusIndex].options ? t('home.drawer.hint_see_list') : t('home.drawer.hint_validate')]
      ];
  // Même liste redessinée : elle garde sa position
  const view = picked ? picked.id : 'rows';
  const before = el.querySelector<HTMLElement>('.filter-drawer-list');
  const scrollTop = before && before.dataset.view === view ? before.scrollTop : 0;
  el.querySelector<HTMLElement>('.filter-drawer-panel')!.innerHTML = `
    <h3>${escapeHtml(picked ? picked.label : t('home.drawer.title'))}</h3>
    <p class="filter-drawer-sub mono">${escapeHtml(tCount(total, 'home.drawer.shown_one', 'home.drawer.shown_plural'))}</p>
    <div class="settings-picker-body filter-drawer-list" data-view="${view}" ${picked ? `role="listbox" aria-label="${escapeHtml(picked.label)}"` : ''}>
      ${(picked ? picked.options!.map(optionHtml) : rows.map(rowHtml)).join('')}
    </div>
    <div class="filter-drawer-foot">
      ${padHintsHtml(hints)}
      <button type="button" ${picked ? 'data-filter-back' : 'data-filter-close'}><span class="pad-glyph" data-pad-btn="cancel"></span>${escapeHtml(picked ? t('settings.back') : t('common.close'))}</button>
    </div>
  `;
  el.classList.add('open');
  el.setAttribute('aria-hidden', 'false');
  el.querySelector<HTMLElement>('.filter-drawer-list')!.scrollTop = scrollTop;
  const focused = el.querySelector<HTMLElement>('.focused-row');
  if (focused) focused.scrollIntoView({ block: 'nearest' });
  refreshGlyphs();
}

export function filterDrawerAction(action: string) {
  const drawer = state.filterDrawer;
  const rows = getFilterDrawerRows();
  const picked = pickedFilterRow(rows);
  if (action === 'r3') {
    closeFilterDrawer();
    return;
  }
  if (action === 'cancel') {
    if (!picked) {
      closeFilterDrawer();
      return;
    }
    drawer.picker = null;
  } else if (action === 'up' || action === 'down') {
    const delta = action === 'down' ? 1 : -1;
    if (picked) drawer.picker!.index = loopStep(drawer.picker!.index, delta, picked.options!.length);
    else drawer.focusIndex = loopStep(drawer.focusIndex, delta, rows.length);
  } else if (picked && action === 'left') {
    drawer.picker = null; // comme dans les Réglages
  } else if (picked) {
    if (action !== 'confirm') return;
    const { value } = picked.options![drawer.picker!.index];
    drawer.picker = null;
    if (value !== picked.value) setFilterRow(picked, value);
  } else {
    const row = rows[drawer.focusIndex];
    const side = { left: -1, right: 1 }[action] || 0;
    if (!side && action !== 'confirm') return;
    if (row.toggle) setFilterRow(row, !row.value);
    else if (row.options) {
      const at = Math.max(0, row.options.findIndex((o) => o.value === row.value));
      if (side) setFilterRow(row, row.options[(at + side + row.options.length) % row.options.length].value);
      else drawer.picker = { rowId: row.id, index: at };
    } else if (!side) row.run!();
  }
  if (drawer.open) renderFilterDrawer();
}

export async function runBatchAction(action: string | null) {
  if (action === 'start') {
    state.batchMode = true;
    state.batchSelectedIds.clear();
    renderStage();
    return;
  }
  if (action === 'cancel') {
    state.batchMode = false;
    state.batchSelectedIds.clear();
    renderStage();
    return;
  }
  const ids = Array.from(state.batchSelectedIds);
  if (!ids.length) return;
  const targets = ids.map((id) => state.games.find((g) => g.id === id)).filter(Boolean);
  if (action === 'favorite') {
    for (let i = 0; i < targets.length; i++) {
      const game = targets[i];
      await setGameFavorite(game!, !isFavorite(game!.id), { silent: i > 0 });
    }
    state.batchMode = false;
    state.batchSelectedIds.clear();
    renderStage();
  } else if (action === 'hide') {
    const undoAll = async () => {
      for (const game of targets) {
        if (!hasTauri) game!.hidden = false;
        else {
          try {
            applyLibrarySettingsUpdate(await invokeBackend('set_game_hidden', { gameId: game!.id, hidden: false }));
          } catch (_) {}
        }
      }
      renderStage();
      showToast(tCount(targets.length, 'home.batch.unhidden_toast_one', 'home.batch.unhidden_toast_many'), false, { kind: 'success' });
    };
    for (const game of targets) {
      if (!hasTauri) game!.hidden = true;
      else {
        try {
          applyLibrarySettingsUpdate(await invokeBackend('set_game_hidden', { gameId: game!.id, hidden: true }));
        } catch (_) {}
      }
    }
    state.batchMode = false;
    state.batchSelectedIds.clear();
    renderStage();
    showToast(tCount(targets.length, 'home.batch.hidden_toast_one', 'home.batch.hidden_toast_many'), false, { actionLabel: t('common.cancel'), onAction: undoAll });
  }
}

// Stick droit en Bibliothèque : de lettre en lettre si elle est triée par nom, sinon trois lignes à la fois
const FAST_ROWS = 3;

export function scrollGames(delta: number) {
  if (state.screen !== 'library') return;
  const items = getVisibleItems();
  if (!items.length) return;
  previousMove = lastMove;
  lastMove = performance.now();
  state.zone = 'cards';
  if (isSortedByName() && jumpLetter(items, delta)) return;
  const step = delta * FAST_ROWS * gridColumns(document.getElementById('gameRail')!);
  state.selectedIndex = Math.max(0, Math.min(items.length - 1, state.selectedIndex + step));
  renderStage();
}

// Au premier jeu de la lettre suivante ou précédente. Renvoie false s'il n'y a qu'une lettre
function jumpLetter(items: VisibleItem[], delta: number) {
  const letters = [...new Set(items.filter((item) => item.game).map((item) => firstLetterOf(item.game!.title)))];
  if (letters.length < 2) return false;
  const current = items[state.selectedIndex];
  const from = Math.max(0, letters.indexOf(current && current.game ? firstLetterOf(current.game.title) : letters[0]));
  const letter = letters[Math.max(0, Math.min(letters.length - 1, from + delta))];
  state.selectedIndex = items.findIndex((item) => item.game && firstLetterOf(item.game.title) === letter);
  renderStage();
  showAzHud(letter);
  return true;
}

const SCREENS = ['home', 'library', 'media', 'deals'];

/** L1 / R1 : l'écran voisin, partout pareil */
export function changeScreen(delta: number) {
  const screens = SCREENS.filter((screen) => screen !== 'deals' || dealsShown());
  showScreen(screens[loopStep(screens.indexOf(state.screen), delta, screens.length)], { side: delta });
}

/** L2 / R2 : l'onglet voisin dans l'écran, rangée de l'accueil ou boutique */
export function changeTab(delta: number) {
  if (state.screen === 'home') {
    if (!changeHomeRow(delta)) bump(delta > 0 ? 'rt' : 'lt');
  } else if (state.screen === 'library') {
    state.zone = 'cards';
    switchStoreFilter(delta);
  }
}

export function moveSelection(direction: string) {
  previousMove = lastMove;
  lastMove = performance.now();
  if (state.zone === 'header') {
    const count = getHeaderButtons().length;
    if (direction === 'down') state.zone = 'cards';
    else if (direction === 'right') state.headerIndex = loopStep(state.headerIndex, 1, count);
    else if (direction === 'left') state.headerIndex = loopStep(state.headerIndex, -1, count);
    if (state.screen === 'media') renderMediaStage();
    renderHeader();
    renderStageHints();
    return;
  }

  if (state.screen === 'media' || state.screen === 'deals') {
    if (state.screen === 'media' ? moveMediaSelection(direction) : moveInDeals(direction)) return;
    state.zone = 'header';
    state.headerIndex = SCREENS.indexOf(state.screen);
    renderStage();
    return;
  }

  const count = getVisibleItems().length;
  const library = state.screen === 'library';
  const look = homeLook();
  const grid = look === 'grid';
  const columns = library ? gridColumns(document.getElementById('gameRail')!) : grid ? homeColumns() : 1;
  if (!count && direction !== 'up') {
    const buttons = document.querySelectorAll<HTMLElement>('#gameRail [data-empty-action]').length;
    if (direction !== 'down') state.emptyFocus = Math.max(0, Math.min(buttons - 1, state.emptyFocus + (direction === 'right' ? 1 : -1)));
    renderStage();
    return;
  }
  if (state.zone === 'dock') {
    if (direction === 'up') enterZone('cards');
    else if (direction !== 'down') {
      moveInDock(direction === 'right' ? 1 : -1);
      enterZone('dock');
    }
    return;
  }
  if (look === 'console' && direction === 'down') {
    enterZone('dock');
    return;
  }
  if (!library && !grid && direction === 'down') {
    const cur = getVisibleItems()[state.selectedIndex];
    if (cur && cur.kind === 'game') {
      if (state.zone === 'cards' && momentButton()) {
        enterZone('moment');
        return;
      }
      enterZone('cards');
      stopBackdropVideo();
      openGameHub(cur.game.id);
    }
    return;
  }
  if (state.zone === 'moment') {
    enterZone('cards');
    if (direction === 'up') return;
  }
  const next = (grid ? nextInMosaic : nextCardIndex)(direction, state.selectedIndex, count, columns);
  // Au-dessus des jaquettes : l'en-tête, sur l'écran actuel
  if (direction === 'up' && (grid ? next === state.selectedIndex : !library || !count || state.selectedIndex < columns)) {
    state.zone = 'header';
    state.headerIndex = library ? 1 : 0;
    renderHeader();
    renderStageHints();
    return;
  }
  if (!count || next === state.selectedIndex) return;
  // Un bouton maintenu s'arrête au bout au lieu de repartir de l'autre côté
  const sideways = direction === 'left' || direction === 'right';
  if (sideways && isMovingFast() && Math.abs(next - state.selectedIndex) > columns) return;
  state.selectedIndex = next;
  // La rangée se place d'abord : une fois la page modifiée, la mesurer la recalculerait en entier
  if (!library && isRail(look)) {
    scrollRail(document.getElementById('gameRail')!, next);
    railPlaced = count;
  }
  try {
    renderStage();
  } finally {
    railPlaced = -1;
  }
}

// A / ✕ / Entrée : bouton de l'en-tête, sélection par lot, ou jeu choisi
export function confirmFocus() {
  if (state.zone === 'header') {
    const btn = getHeaderButtons()[state.headerIndex];
    if (btn && !(btn as HTMLButtonElement).disabled) btn.click();
    return;
  }
  if (state.zone === 'moment') {
    openShownMoment();
    return;
  }
  if (state.zone === 'dock') {
    pressDock();
    return;
  }
  if (state.screen === 'media') {
    launchMediaApp();
    return;
  }
  if (state.screen === 'deals') {
    openDeal();
    return;
  }
  const current = getVisibleItems()[state.selectedIndex];
  if (current && current.kind === 'see-all') {
    openSeeAll(current);
    return;
  }
  if (state.screen === 'library' && state.batchMode && current && current.kind === 'game') {
    if (state.batchSelectedIds.has(current.game.id)) state.batchSelectedIds.delete(current.game.id);
    else state.batchSelectedIds.add(current.game.id);
    renderStage();
    return;
  }
  playChosen();
}

/** Lance ou installe le jeu choisi, peut-être trouvé par une recherche */
export function playChosen() {
  rememberSearch();
  activatePrimaryAction();
}

/** B / ○ / Échap : un cran en arrière. À l'accueil : le premier jeu, puis la première rangée. Faux quand on y est déjà */
export function goBack() {
  if (state.zone === 'header') {
    state.zone = 'cards';
    if (state.screen === 'media') renderMediaStage();
    renderHeader();
    renderStageHints();
  } else if (state.zone === 'moment' || state.zone === 'dock') enterZone('cards');
  else if (state.screen === 'library' && state.batchMode) runBatchAction('cancel');
  else if (state.searchQuery) clearSearch();
  else if (state.screen === 'deals' && backToTopDeals()) return true;
  else if (state.screen !== 'home') showScreen('home');
  else if (state.selectedIndex > 0) {
    state.selectedIndex = 0;
    renderStage();
  } else {
    const rows = getHomeRows();
    const index = homeRowIndex(rows);
    if (index < 1) return false;
    state.rowIndexes[rows[0].id] = 0;
    changeHomeRow(-index);
  }
  return true;
}
