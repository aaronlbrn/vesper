/* Démarrage de l’interface */
import { invokeBackend, logError } from './backend.js';
import { BROWSER_DEMO_GAMES } from './constants.js';
import { pollBrowserGamepadFallback } from './controller.js';
import { refreshBattery } from './controller-help.js';
import { applyHardware } from './displays.js';
import { applyEmulation } from './emulation.js';
import { bindEvents } from './events.js';
import { refreshGlyphs, showToast, updateClock } from './feedback.js';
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
    }
    state.gameOverrides = payload.settings.game_overrides || {};
    state.manualGames = payload.settings.manual_games || [];
    state.hiddenGameIds = payload.settings.hidden_game_ids || [];
    state.watchedFolders = payload.settings.watched_folders || [];
    applyPlayers(payload.settings);
    state.igdb = payload.settings.igdb || state.igdb;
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
  window.addEventListener('error', (ev) => logError(`${ev.message} (${ev.filename}:${ev.lineno})`));
  window.addEventListener('unhandledrejection', (ev) => logError((ev.reason && ev.reason.stack) || ev.reason));
  updateClock();
  setInterval(updateClock, 15000);
  bindEvents();
  loadNight();
  applyTheme();
  startBoot();
  startAmbience();
  refreshGlyphs();

  if (hasTauri) {
    try {
      const payload = await invokeBackend('get_bootstrap_state');
      applyBootstrap(payload);
      bootReady();
      afterBoot(() => {
        if (state.players.length > 1 && !state.overGame && !state.launching && !state.setupOpen) openWho();
      });
      refreshMusic();
      refreshBattery();
      loadPlayTime();
      fillDurations();
      applyUpdates(await invokeBackend('game_updates'));
      setInterval(refreshBattery, 60000);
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
    bootReady();
    renderStage();
    requestAnimationFrame(pollBrowserGamepadFallback);
  }
}

init();
