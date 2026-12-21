/* Démarrage de l’interface */
import { applyAppUpdateStatus, refreshAppUpdateStatus } from './app-update.js';
import { invokeBackend, logError } from './backend.js';
import { BROWSER_DEMO_GAMES } from './constants.js';
import { pollBrowserGamepadFallback } from './controller.js';
import { refreshBattery } from './controller-help.js';
import { applyHardware } from './displays.js';
import { applyEmulation } from './emulation.js';
import { bindEvents } from './events.js';
import { refreshGlyphs, showToast, updateClock } from './feedback.js';
import { applyHandheldMode, refreshBrightness, refreshSystemBattery } from './handheld.js';
import { renderStage } from './home.js';
import { refreshMusic } from './music.js';
import { fillDurations } from './durations.js';
import { loadNight } from './night.js';
import { startAmbience } from './ambience.js';
import { afterBoot, bootReady, startBoot } from './boot.js';
import { loadPlayTime } from './play-time.js';
import { applyPlayers, openWho } from './players.js';
import { applyTheme, syncSoundsMuted } from './theme.js';
import { loadAchievements } from './profile.js';
import { openSetupWizard } from './setup.js';
import { hasTauri, state } from './state.js';
import { applyUpdates } from './updates.js';

export function applyBootstrap(payload) {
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
      syncSoundsMuted();
      applyHandheldMode();
    }
    state.gameOverrides = payload.settings.game_overrides || {};
    state.manualGames = payload.settings.manual_games || [];
    state.hiddenGameIds = payload.settings.hidden_game_ids || [];
    state.watchedFolders = payload.settings.watched_folders || [];
    applyPlayers(payload.settings);
    state.igdb = payload.settings.igdb || state.igdb;
    state.retroAccount = payload.settings.retro_account || state.retroAccount;
    state.xboxAccount = payload.settings.xbox_account || state.xboxAccount;
    state.epicAccount = payload.settings.epic_account || state.epicAccount;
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

// Maintient aria-hidden et inert synchronisés sur toutes les modales ouvertes/fermées
function initModalA11y() {
  const specs = [
    { id: 'quickMenu', open: (el) => el.classList.contains('open') },
    { id: 'gameHub', open: () => document.body.classList.contains('hub-open') },
    { id: 'settingsView', open: () => document.body.classList.contains('settings-open') },
    { id: 'setupModal', open: (el) => el.classList.contains('open') },
    { id: 'libraryModal', open: (el) => el.classList.contains('open') },
    { id: 'confirmModal', open: (el) => el.classList.contains('open') },
    { id: 'launchModeModal', open: (el) => el.classList.contains('open') },
    { id: 'clipViewer', open: (el) => el.classList.contains('open') },
    { id: 'yearReview', open: (el) => el.classList.contains('open') },
    { id: 'whoScreen', open: (el) => el.classList.contains('open') }
  ];
  const sync = () => {
    for (const spec of specs) {
      const el = document.getElementById(spec.id);
      if (!el) continue;
      const isOpen = spec.open(el);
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

async function init() {
  window.addEventListener('error', (ev) => logError(`${ev.message} (${ev.filename}:${ev.lineno})`));
  window.addEventListener('unhandledrejection', (ev) => logError((ev.reason && ev.reason.stack) || ev.reason));
  updateClock();
  setInterval(updateClock, 15000);
  bindEvents();
  initModalA11y();
  loadNight();
  applyTheme();
  applyHandheldMode();
  startBoot();
  startAmbience();
  refreshGlyphs();

  if (hasTauri) {
    try {
      const payload = await invokeBackend('get_bootstrap_state');
      applyBootstrap(payload);
      bootReady();
      afterBoot(() => {
        if (state.players.length > 1 && !state.overGame && !state.launching && !state.setupOpen && !state.tour.open) openWho();
      });
      refreshMusic();
      refreshBattery();
      refreshSystemBattery();
      refreshBrightness();
      refreshAppUpdateStatus();
      loadPlayTime();
      fillDurations();
      applyUpdates(await invokeBackend('game_updates'));
      setInterval(() => {
        refreshBattery();
        refreshSystemBattery();
      }, 60000);
    } catch (err) {
      bootReady();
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
    applyAppUpdateStatus(state.appUpdate);
    bootReady();
    renderStage();
    requestAnimationFrame(pollBrowserGamepadFallback);
  }
}

init();
