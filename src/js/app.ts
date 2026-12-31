/* Démarrage de l’interface */
import { receiveArrivals } from './arrivals.js';
import { applyAppUpdateStatus, refreshAppUpdateStatus } from './app-update.js';
import { invokeBackend, logError } from './backend.js';
import { BROWSER_DEMO_GAMES } from './constants.js';
import { pollBrowserGamepadFallback } from './controller.js';
import { checkPadConflicts, refreshBattery } from './controller-help.js';
import { startCursor } from './cursor.js';
import { applyHardware } from './displays.js';
import { applyEmulation } from './emulation.js';
import { bindEvents } from './events.js';
import { refreshGlyphs, setUsingPad, showToast, updateClock } from './feedback.js';
import { applyGameMeta, importLocalGameMeta } from './game-meta.js';
import { applyHandheldMode, refreshBrightness, refreshSystemBattery } from './handheld.js';
import { watchHeaderFit } from './header.js';
import { renderStage, stopBackdropVideo } from './home.js';
import { applyLibrarySettingsUpdate } from './library.js';
import { watchMissingCovers } from './missing-covers.js';
import { loadMoments } from './moments.js';
import { checkWake } from './new-games.js';
import { refreshMusic } from './music.js';
import { fillDurations } from './durations.js';
import { checkNight, loadNight } from './night.js';
import { startAmbience } from './ambience.js';
import { afterBoot, bootReady, startBoot } from './boot.js';
import { applyDocumentLocale, t } from './i18n.js';
import { loadPlayTime } from './play-time.js';
import { loadPowerTimer } from './power-timer.js';
import { loadOwnedGames } from './owned.js';
import { loadPassGames } from './game-pass.js';
import { loadFreeGames } from './free-games.js';
import { loadGfnGames } from './gfn.js';
import { loadLunaGames } from './luna.js';
import { lockPlayer } from './player-lock.js';
import { applyPlayers, openWho } from './players.js';
import { applyTheme, syncSoundsMuted } from './theme.js';
import { loadThemes } from './look.js';
import { loadAchievements } from './profile.js';
import { openSetupWizard, renderSetupWizard } from './setup.js';
import { hasTauri, state } from './state.js';
import { announceImport } from './transfer.js';
import { applyUpdates } from './updates.js';
import { checkWhatsNew } from './whats-new.js';
import type { BootstrapPayload, LibraryPayload, PersistedState, StoreSummary } from './backend-types.js';
import type { Game } from './types.js';

export function applyBootstrap(payload: BootstrapPayload | null) {
  if (!payload) return;
  if (payload.library) {
    state.games = payload.library.games || [];
    receiveArrivals(payload.library);
    watchMissingCovers();
    state.stores = payload.library.stores || [];
    state.playniteInstalled = Boolean(payload.library.playnite_installed);
    state.playnitePath = payload.library.playnite_path || null;
  }
  applyHardware(payload.hardware);
  state.hotkeyWarning = payload.hotkey_warning || null;
  if (payload.settings) {
    if (payload.settings.global_profile) {
      state.globalProfile = Object.assign(state.globalProfile, payload.settings.global_profile);
      syncSoundsMuted();
      applyHandheldMode();
    }
    state.gameOverrides = payload.settings.game_overrides || {};
    state.manualGames = payload.settings.manual_games || [];
    state.hiddenGameIds = payload.settings.hidden_game_ids || [];
    state.watchedFolders = payload.settings.watched_folders || [];
    applyPlayers(payload.settings);
    lockPlayer({ choose: state.players.length > 1 });
    importLocalGameMeta(payload.settings);
    state.igdb = payload.settings.igdb || state.igdb;
    state.retroAccount = payload.settings.retro_account || state.retroAccount;
    state.xboxAccount = payload.settings.xbox_account || state.xboxAccount;
    state.epicAccount = payload.settings.epic_account || state.epicAccount;
    state.eaAccount = payload.settings.ea_account || state.eaAccount;
    applyEmulation(payload.settings);
  }
  if (payload.emulation_systems) state.emulation.systems = payload.emulation_systems;
  if (payload.pro) state.pro = payload.pro;
  if (payload.tv_status) {
    state.tvStatus = payload.tv_status;
  }
  if (payload.pad_brand) {
    state.detectedPadBrand = payload.pad_brand;
    setUsingPad(true); // une touche ou la souris repasse au clavier
  }
  refreshGlyphs();
  renderStage();
  loadAchievements();
  checkPadConflicts(true);
  if (payload.settings_from_backup) {
    showToast(t('app.settings_restored'), true);
  }
  if (!state.globalProfile.setup_completed && !state.setupOpen) {
    openSetupWizard();
  }
}

// Maintient aria-hidden et inert synchronisés sur toutes les modales ouvertes/fermées
function initModalA11y() {
  const specs = [
    { id: 'quickMenu', open: (el: HTMLElement) => el.classList.contains('open') },
    { id: 'gameHub', open: () => document.body.classList.contains('hub-open') },
    { id: 'settingsView', open: () => document.body.classList.contains('settings-open') },
    { id: 'setupModal', open: (el: HTMLElement) => el.classList.contains('open') },
    { id: 'libraryModal', open: (el: HTMLElement) => el.classList.contains('open') },
    { id: 'libraryFilterDrawer', open: (el: HTMLElement) => el.classList.contains('open') },
    { id: 'confirmModal', open: (el: HTMLElement) => el.classList.contains('open') },
    { id: 'launchModeModal', open: (el: HTMLElement) => el.classList.contains('open') },
    { id: 'clipViewer', open: (el: HTMLElement) => el.classList.contains('open') },
    { id: 'yearReview', open: (el: HTMLElement) => el.classList.contains('open') },
    { id: 'galaxy', open: (el: HTMLElement) => el.classList.contains('open') },
    { id: 'themeShop', open: (el: HTMLElement) => el.classList.contains('open') },
    { id: 'padTest', open: (el: HTMLElement) => el.classList.contains('open') },
    { id: 'gestureScreen', open: (el: HTMLElement) => el.classList.contains('open') },
    { id: 'whoScreen', open: (el: HTMLElement) => el.classList.contains('open') },
    { id: 'giftPanel', open: (el: HTMLElement) => el.classList.contains('open') },
    { id: 'dealSheet', open: (el: HTMLElement) => el.classList.contains('open') },
    { id: 'goodNight', open: (el: HTMLElement) => el.classList.contains('open') },
    { id: 'tvCheck', open: (el: HTMLElement) => el.classList.contains('open') }
  ];
  const sync = () => {
    let anyOpen = false;
    for (const spec of specs) {
      const el = document.getElementById(spec.id);
      if (!el) continue;
      const isOpen = spec.open(el);
      if (isOpen) anyOpen = true;
      const hidden = String(!isOpen);
      if (el.getAttribute('aria-hidden') !== hidden) el.setAttribute('aria-hidden', hidden);
      if (isOpen) {
        el.inert = false;
        el.removeAttribute('inert');
      } else {
        el.inert = true;
        if (!el.hasAttribute('inert')) el.setAttribute('inert', '');
      }
    }
    if (anyOpen) stopBackdropVideo();
  };
  sync();
  if (typeof MutationObserver === 'function') {
    const obs = new MutationObserver(sync);
    obs.observe(document.body, { attributes: true, attributeFilter: ['class'] });
    for (const spec of specs) {
      const el = document.getElementById(spec.id);
      if (el) obs.observe(el, { attributes: true, attributeFilter: ['class'] });
    }
  }
}

/** Les jeux de la dernière fois sont déjà à l'écran : ceux que la recherche trouve prennent leur place */
async function showFoundGames() {
  let library: LibraryPayload | null = null;
  try {
    library = await invokeBackend('scanned_library');
  } catch (err) {
    logError(err);
  }
  const wasEmpty = state.loading === 'loading';
  state.loading = 'ready';
  const said = ({ games, stores }: { games: Game[]; stores: StoreSummary[] }) => JSON.stringify([games, stores]);
  if (library && said(library) !== said(state)) {
    applyLibrarySettingsUpdate({ library });
    fillDurations();
    if (state.setupOpen) renderSetupWizard();
  } else if (wasEmpty) renderStage();
}

/** Cherche les jeux et les réglages. Peut être refait après un échec */
async function loadLibrary() {
  if (state.loading !== 'loading') {
    state.loading = 'loading';
    renderStage();
  }
  state.loadError = null;
  try {
    const payload = await invokeBackend('get_bootstrap_state');
    const { library_is_last: isLast, library } = payload!;
    // Au tout premier démarrage il n'y a encore rien : l'assistant s'ouvre, les jeux arrivent derrière lui
    state.loading = isLast && !library.games.length ? 'loading' : 'ready';
    applyBootstrap(payload);
    if (isLast) showFoundGames();
    return true;
  } catch (err) {
    state.loading = 'error';
    state.loadError = String(err);
    renderStage();
    return false;
  } finally {
    bootReady();
  }
}

let polling = false;

export async function startLibrary() {
  if (!(await loadLibrary())) return;
  afterBoot(() => {
    if (state.players.length > 1 && !state.locked && !state.overGame && !state.launching && !state.setupOpen && !state.tour.open) openWho();
  });
  afterBoot(announceImport);
  refreshMusic();
  refreshBattery();
  refreshSystemBattery();
  refreshBrightness();
  refreshAppUpdateStatus().then(() => checkWhatsNew());
  loadPlayTime();
  loadMoments();
  loadOwnedGames();
  loadThemes();
  afterBoot(loadPassGames);
  afterBoot(loadLunaGames);
  afterBoot(loadGfnGames);
  afterBoot(() => void loadFreeGames());
  fillDurations();
  if (!polling) {
    polling = true;
    setInterval(() => {
      refreshBattery();
      refreshSystemBattery();
    }, 60000);
    // Vesper reste souvent ouvert plusieurs jours. Le moteur ne relit les listes que deux fois par jour
    setInterval(loadPassGames, 6 * 3600000);
    setInterval(loadLunaGames, 6 * 3600000);
    setInterval(loadGfnGames, 6 * 3600000);
    // Un cadeau commence et finit à heure fixe : le moteur sait quand relire
    setInterval(() => void loadFreeGames(), 10 * 60000);
  }
  // Un échec est déjà dans le journal : les jeux, eux, sont là
  applyUpdates((await invokeBackend('game_updates').catch(() => null)) || []);
}

async function init() {
  window.addEventListener('error', (ev) => logError(`${ev.message} (${ev.filename}:${ev.lineno})`));
  window.addEventListener('unhandledrejection', (ev) => logError((ev.reason && ev.reason.stack) || ev.reason));
  updateClock();
  setInterval(updateClock, 15000);
  bindEvents();
  initModalA11y();
  loadNight();
  setInterval(checkNight, 60000);
  setInterval(() => checkWake(), 30000);
  loadPowerTimer();
  applyDocumentLocale();
  applyTheme();
  applyHandheldMode();
  startBoot();
  startCursor();
  startAmbience();
  watchHeaderFit();
  refreshGlyphs();

  if (hasTauri) {
    renderStage();
    await startLibrary();
  } else {
    state.games = BROWSER_DEMO_GAMES;
    applyGameMeta({} as PersistedState);
    state.stores = [
      { id: 'steam', name: 'Steam', count: 3 },
      { id: 'epic', name: 'Epic Games', count: 1 },
      { id: 'xbox', name: 'Xbox', count: 1 },
      { id: 'gog', name: 'GOG', count: 1 },
      { id: 'manual', name: 'Ajoutés', count: 0 }
    ];
    state.playniteInstalled = true;
    state.loading = 'ready';
    applyAppUpdateStatus(state.appUpdate);
    bootReady();
    renderStage();
    requestAnimationFrame(pollBrowserGamepadFallback);
  }
}

init();
