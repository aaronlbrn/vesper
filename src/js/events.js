/* Souris, clavier et événements envoyés par Vesper (Rust) */
import { applyAppUpdateStatus, installAppUpdate } from './app-update.js';
import { clipSaved, openViewer, viewerAction } from './clips.js';
import { closeConfirmModal, renderConfirmModal } from './confirm.js';
import { SETTINGS_KEYS } from './constants.js';
import { dispatchControllerAction } from './controller.js';
import { closeKeyboard } from './controller-help.js';
import { hidePointer, playSound, setBusy, setUsingPad, showNotification, showToast, tellUnexpected, withFeedback } from './feedback.js';
import {
  closeGameHub,
  gameHubAction,
  handleGameHubClick,
  openGameHub,
  renderGameHub,
  saveGameDuration,
  saveGameNote,
  toggleSelectedFavorite
} from './game-hub.js';
import { clearLibraryFilters, clearSearch, getVisibleItems, setSearchQuery } from './games.js';
import { renderHeader } from './header.js';
import { applyDocumentLocale, t } from './i18n.js';
import {
  chooseHomeRow,
  closeFilterDrawer,
  confirmFocus,
  filterDrawerAction,
  goBack,
  jumpToLetter,
  changeScreen,
  changeTab,
  scrollGames,
  moveSelection,
  openFilterDrawer,
  openSearch,
  openSeeAll,
  renderStage,
  runBatchAction,
  showScreen,
  stopBackdropVideo
} from './home.js';
import { checkIdle, wakeUp } from './idle.js';
import {
  LAUNCH_CHOICES,
  activatePrimaryAction,
  applyLaunchState,
  closeLaunchModeModal,
  closeLaunchScreen,
  confirmLaunchModeChoice,
  launchScreenAction,
  renderLaunchModeModal
} from './launch.js';
import { applyWatchedCandidates, closeLibraryModal, getLibraryModalActionElements, libraryModalAction, openAddGame } from './library.js';
import { setOverGame } from './over-game.js';
import { musicCommand, runApplePlayerAction } from './music.js';
import { editMediaUrl } from './media-apps.js';
import { loadOwnedGames } from './owned.js';
import { loadPlayTime } from './play-time.js';
import {
  closeDesktopOverlayFromBackend,
  closeQuickMenu,
  handleQuickMenuClick,
  handleQuickMenuPointerDown,
  openMenuFromGame,
  quickMenuBack,
  quickMenuCyclePopover,
  quickMenuDirection,
  recoverDesktop,
  renderQuickMenu,
  runQuickItem,
  toggleQuickMenu
} from './quick-menu.js';
import {
  activateSettingsRow,
  closeSettingsPicker,
  confirmSettingsPicker,
  leaveSettings,
  openSettings,
  refreshSettings,
  renderSettings,
  settingsAction,
  showSettingsCategory
} from './settings.js';
import { closeSetupWizard, getSetupStepChoices, renderSetupWizard } from './setup.js';
import { VOLUME_STEP } from './sound.js';
import { hasTauri, state } from './state.js';
import { handleStorageClick } from './storage.js';
import { formatPlayed, normalizeText } from './format.js';
import { leaveTab, moveTab, pressTabbed, tabbedButton } from './tab-focus.js';
import { tourAction } from './tour.js';
import { applyTvCheck, tvCheckAction } from './tv-check.js';
import { toggleFullscreenWindow, toggleTvModeHardware } from './tv.js';
import { applyUpdates } from './updates.js';
import { endBoot, isBooting } from './boot.js';
import { closeWho, whoAction } from './players.js';
import { applyPowerTimer } from './power-timer.js';
import { loadAchievements } from './profile.js';
import { yearAction } from './year.js';

export function bindEvents() {
  document.querySelectorAll('[data-screen]').forEach((btn) => {
    btn.onclick = () => showScreen(btn.getAttribute('data-screen'));
  });
  document.getElementById('btnSearch').onclick = openSearch;
  const filtersBtn = document.getElementById('btnFilters');
  if (filtersBtn) filtersBtn.onclick = openFilterDrawer;
  const filterDrawerEl = document.getElementById('libraryFilterDrawer');
  if (filterDrawerEl) {
    filterDrawerEl.onclick = (e) => {
      if (e.target === filterDrawerEl || e.target.closest('[data-filter-close]')) {
        closeFilterDrawer();
        return;
      }
      if (e.target.closest('[data-filter-back]')) {
        filterDrawerAction('cancel');
        return;
      }
      const option = e.target.closest('[data-filter-option]');
      if (option) {
        state.filterDrawer.picker.index = Number(option.getAttribute('data-filter-option'));
        filterDrawerAction('confirm');
        return;
      }
      const row = e.target.closest('[data-filter-row]');
      if (row) {
        state.filterDrawer.focusIndex = Number(row.getAttribute('data-filter-row'));
        filterDrawerAction('confirm');
      }
    };
  }
  document.getElementById('detailsPeek').onclick = () => openGameHub();
  document.getElementById('rowTabs').onclick = (e) => {
    const tab = e.target.closest('[data-home-row]');
    if (tab) chooseHomeRow(tab.getAttribute('data-home-row'));
  };
  document.getElementById('boot').onclick = () => endBoot();
  document.getElementById('whoScreen').onclick = (e) => {
    const card = e.target.closest('[data-who]');
    if (card) whoAction('confirm', Number(card.getAttribute('data-who')));
  };
  // Comme les récits sur téléphone : à gauche on revient, ailleurs on avance
  document.getElementById('yearReview').onclick = (e) => {
    if (state.year) yearAction(e.clientX < window.innerWidth / 4 ? 'left' : 'confirm');
  };
  document.getElementById('btnOpenSettings').onclick = () => openSettings('global');
  const quickBtn = document.getElementById('btnQuickMenu');
  if (quickBtn) quickBtn.onclick = () => toggleQuickMenu();
  document.getElementById('btnProfile').onclick = () => openSettings('profile');
  document.getElementById('btnUpdates').onclick = () => openSettings('updates');
  document.getElementById('btnMusic').onclick = () => openSettings('music');
  document.getElementById('btnGameOptions').onclick = () => openSettings('game');
  document.getElementById('btnGameFavorite').onclick = () => toggleSelectedFavorite();
  document.getElementById('btnGameHub').onclick = () => openGameHub();
  document.getElementById('heroDetails').onclick = () => openGameHub();
  document.getElementById('gameHub').onclick = handleGameHubClick;
  // Entrée agit sur le choix de Vesper, pas sur le dernier bouton cliqué à la souris
  document.querySelector('.tv-stage').addEventListener('click', (e) => {
    const btn = e.target.closest('button');
    if (btn) btn.blur();
  });
  document.getElementById('launchScreen').onclick = (e) => {
    const choice = e.target.closest('[data-launch]');
    if (choice) LAUNCH_CHOICES[Number(choice.getAttribute('data-launch'))].run();
  };
  const quickMenuEl = document.getElementById('quickMenu');
  quickMenuEl.onclick = handleQuickMenuClick;
  quickMenuEl.addEventListener('pointerdown', handleQuickMenuPointerDown);

  // Image introuvable ou hors ligne : garder la case vide
  document.getElementById('settingsRows').addEventListener('error', (e) => e.target.remove(), true);
  document.getElementById('settingsView').addEventListener('pointerdown', (e) => {
    const vol = e.target.closest('[data-player-action="volume"]');
    if (!vol) return;
    e.preventDefault();
    const applyAt = (clientX) => {
      const bar = vol.querySelector('.apple-bar') || vol;
      const rect = bar.getBoundingClientRect();
      if (!rect.width) return;
      const pct = Math.round(Math.max(0, Math.min(1, (clientX - rect.left) / rect.width)) * 100);
      const cur = state.music.volume != null ? state.music.volume : 0;
      const fill = vol.querySelector('.apple-bar i');
      const val = vol.querySelector('.apple-vol-val');
      if (fill) fill.style.width = `${pct}%`;
      if (val) val.textContent = `${pct} %`;
      const delta = pct - cur;
      if (delta !== 0) musicCommand('music_volume', { delta });
    };
    applyAt(e.clientX);
    let lastSent = 0;
    const onMove = (ev) => {
      const now = Date.now();
      if (now - lastSent < 45) return;
      lastSent = now;
      applyAt(ev.clientX);
    };
    const onUp = (ev) => {
      applyAt(ev.clientX);
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onUp);
      window.removeEventListener('pointercancel', onUp);
    };
    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp);
    window.addEventListener('pointercancel', onUp);
  });
  document.getElementById('settingsView').onclick = (e) => {
    const btn = e.target.closest('button');
    if (btn) btn.blur();
    const { picker } = state.settings;
    if (picker) {
      const pick = e.target.closest('[data-pick]');
      if (pick) confirmSettingsPicker(Number(pick.getAttribute('data-pick')));
      else if (!e.target.closest('.settings-picker-panel')) closeSettingsPicker();
    } else if (handleStorageClick(e)) {
      return;
    } else if (e.target.closest('[data-player-action]')) {
      const target = e.target.closest('[data-player-action]');
      const act = target.getAttribute('data-player-action');
      state.settings.zone = 'rows';
      state.settings.playerFocus = act;
      if (act === 'volume') {
        const bar = target.querySelector('.apple-bar') || target;
        const rect = bar.getBoundingClientRect();
        if (rect.width > 0 && state.music.volume != null) {
          const pct = Math.round(Math.max(0, Math.min(1, (e.clientX - rect.left) / rect.width)) * 100);
          const delta = pct - state.music.volume;
          if (delta !== 0) musicCommand('music_volume', { delta });
        } else {
          const delta = e.clientX - rect.left < rect.width / 2 ? -VOLUME_STEP : VOLUME_STEP;
          musicCommand('music_volume', { delta });
        }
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
  const appUpdateBtn = document.getElementById('btnAppUpdate');
  if (appUpdateBtn) appUpdateBtn.onclick = installAppUpdate;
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
    const items = getVisibleItems();
    const item = items[idx];
    if (item && item.kind === 'see-all') {
      openSeeAll(item);
      return;
    }
    if (state.batchMode && item && item.kind === 'game') {
      if (state.batchSelectedIds.has(item.game.id)) state.batchSelectedIds.delete(item.game.id);
      else state.batchSelectedIds.add(item.game.id);
      renderStage();
      return;
    }
    state.zone = 'cards';
    if (state.selectedIndex === idx) {
      activatePrimaryAction();
    } else {
      state.selectedIndex = idx;
      renderStage();
    }
  });
  const libTools = document.getElementById('libraryTools');
  if (libTools) {
    libTools.addEventListener('click', (e) => {
      const rem = e.target.closest('[data-remove-filter]');
      if (rem) {
        const key = rem.getAttribute('data-remove-filter');
        state.libraryFilters[key] = key === 'unplayed' ? false : '';
        state.selectedIndex = 0;
        renderStage();
      } else if (e.target.closest('[data-lib-reset]')) {
        clearLibraryFilters();
      } else if (e.target.closest('[data-batch-action]')) {
        runBatchAction(e.target.closest('[data-batch-action]').getAttribute('data-batch-action'));
      }
    });
  }
  const azBar = document.getElementById('libraryAzBar');
  if (azBar) {
    azBar.addEventListener('click', (e) => {
      const btn = e.target.closest('[data-az]');
      if (btn && !btn.disabled) jumpToLetter(btn.getAttribute('data-az'));
    });
  }
  // Une molette ne fait défiler que de haut en bas : ces listes vont de gauche à droite
  for (const id of ['gameRail', 'mediaRail', 'rowTabs', 'storeTabList']) {
    const list = document.getElementById(id);
    list.addEventListener(
      'wheel',
      (e) => {
        const grid = id === 'gameRail' && state.screen === 'library';
        if (grid || e.ctrlKey || Math.abs(e.deltaX) > Math.abs(e.deltaY) || list.scrollWidth <= list.clientWidth) return;
        e.preventDefault();
        list.scrollLeft += e.deltaMode === 1 ? e.deltaY * 40 : e.deltaY;
      },
      { passive: false }
    );
  }
  window.addEventListener('mousedown', leaveTab, true);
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
      setUsingPad(false);
      const skipped = isBooting();
      endBoot();
      if (wakeUp() || skipped) {
        e.preventDefault();
        e.stopImmediatePropagation();
        return;
      }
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
    if (!e.movementX && !e.movementY) return;
    setUsingPad(false);
    hidePointer(false);
    wakeUp();
  });
  window.addEventListener('focus', wakeUp);
  window.addEventListener('blur', stopBackdropVideo);
  document.addEventListener('visibilitychange', () => {
    if (document.hidden) stopBackdropVideo();
  });
  setInterval(checkIdle, 5000);

  window.addEventListener('keydown', (e) => {
    if (state.busyMessage) {
      e.preventDefault();
      return;
    }
    if (e.key === 'Tab') {
      if (!e.ctrlKey && !e.altKey && !e.metaKey) moveTab(e);
      return;
    }
    const tabbed = tabbedButton();
    if (tabbed && (e.key === 'Enter' || e.key === ' ')) {
      e.preventDefault();
      if (!e.repeat) withFeedback('confirm', () => pressTabbed(tabbed));
      return;
    }
    if (e.key.startsWith('Arrow')) leaveTab();
    if (state.tvCheck) {
      e.preventDefault();
      const action = SETTINGS_KEYS[e.key];
      if (action && !e.repeat) withFeedback(action, () => tvCheckAction(action));
      return;
    }
    if (document.activeElement && document.activeElement.tagName === 'INPUT') {
      if (state.libraryModal.open && ['ArrowUp', 'ArrowDown', 'Enter'].includes(e.key)) {
        e.preventDefault();
        state.libraryModal.focusIndex = Math.max(0, getLibraryModalActionElements().indexOf(document.activeElement));
        document.activeElement.blur();
        libraryModalAction(e.key === 'ArrowUp' ? 'up' : 'down');
      } else if (e.key === 'Escape') {
        document.activeElement.blur();
        if (state.launchModeModal.open) closeLaunchModeModal();
        else if (state.confirmModal.open) closeConfirmModal();
        else if (state.libraryModal.open) closeLibraryModal();
        else if (state.settings.picker) closeSettingsPicker();
        else if (state.gameHub.open && state.gameHub.editingNote) {
          state.gameHub.editingNote = false;
          renderGameHub();
        } else if (state.gameHub.open && state.gameHub.editingDuration) {
          state.gameHub.editingDuration = null;
          renderGameHub();
        }
      } else if (e.key === 'Enter' && document.activeElement.id === 'settingsInput') {
        e.preventDefault();
        confirmSettingsPicker(0);
      } else if (e.key === 'Enter' && document.activeElement.id === 'hubNoteInput') {
        e.preventDefault();
        saveGameNote(state.gameHub.gameId, document.activeElement.value);
      } else if (e.key === 'Enter' && document.activeElement.id === 'hubDurationInput') {
        e.preventDefault();
        saveGameDuration(state.gameHub.gameId, state.gameHub.editingDuration, document.activeElement.value);
      }
      return;
    }
    if (e.key === 'F11') {
      e.preventDefault();
      toggleFullscreenWindow();
      return;
    }
    if (e.ctrlKey && !e.altKey && !e.shiftKey && e.key.toLowerCase() === 'z' && state.pendingUndo && Date.now() < state.pendingUndo.expires) {
      e.preventDefault();
      state.pendingUndo.run();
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
      const low = e.key.length === 1 ? e.key.toLowerCase() : e.key;
      const action = e.key === 'Delete' ? 'west' : SETTINGS_KEYS[low];
      if (action) withFeedback(action, () => viewerAction(action));
      return;
    }

    if (state.who) {
      e.preventDefault();
      const action = SETTINGS_KEYS[e.key];
      if (action) withFeedback(action, () => whoAction(action));
      return;
    }

    if (state.year) {
      e.preventDefault();
      const action = SETTINGS_KEYS[e.key];
      if (action) withFeedback(action, () => yearAction(action));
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
      } else if (e.key.startsWith('Arrow')) {
        e.preventDefault();
        state.confirmModal.focusIndex = state.confirmModal.focusIndex === 0 ? 1 : 0;
        renderConfirmModal();
      } else if (e.key === 'Enter' || e.key === ' ') {
        e.preventDefault();
        const btn = document.getElementById(
          state.confirmModal.focusIndex === 1 ? 'btnConfirmOk' : 'btnConfirmCancel'
        );
        if (btn) btn.click();
      }
      return;
    }

    if (state.libraryModal.open) {
      if (e.ctrlKey || e.altKey || e.metaKey) return;
      const action = SETTINGS_KEYS[e.key.length === 1 ? e.key.toLowerCase() : e.key];
      if (action) {
        e.preventDefault();
        withFeedback(action, () => libraryModalAction(action));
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
      } else if (e.key === 'Escape' || e.key === 'Backspace') {
        if (state.setupStep > 0) {
          e.preventDefault();
          state.setupStep -= 1;
          state.setupFocusIndex = 0;
          renderSetupWizard();
        } else if (state.globalProfile.setup_completed) {
          e.preventDefault();
          closeSetupWizard();
        }
      }
      return;
    }

    if (state.tour && state.tour.open) {
      e.preventDefault();
      if (e.key === 'Escape' || e.key === 'Backspace') tourAction('cancel');
      else if (e.key === 'ArrowRight' || e.key === 'Enter' || e.key === ' ') tourAction('confirm');
      else if (e.key === 'ArrowLeft') tourAction('left');
      return;
    }

    if (state.quickMenu.open) {
      e.preventDefault();
      const low = e.key.length === 1 ? e.key.toLowerCase() : e.key;
      if (e.key === 'Escape' || e.key === 'Backspace') quickMenuBack();
      else if (low === 'q' || low === '[') quickMenuCyclePopover(-1);
      else if (low === 'e' || low === ']') quickMenuCyclePopover(1);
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

    if (state.gameHub.open) {
      if (e.ctrlKey || e.altKey || e.metaKey) return;
      const low = e.key.length === 1 ? e.key.toLowerCase() : e.key;
      const action = low === 'f' ? 'west' : low === 'y' ? 'north' : SETTINGS_KEYS[low];
      if (action) {
        e.preventDefault();
        withFeedback(action, () => gameHubAction(action));
      }
      return;
    }

    if (state.filterDrawer && state.filterDrawer.open) {
      if (e.ctrlKey || e.altKey || e.metaKey) return;
      const low = e.key.length === 1 ? e.key.toLowerCase() : e.key;
      const action = SETTINGS_KEYS[low];
      if (action) {
        e.preventDefault();
        withFeedback(action, () => filterDrawerAction(action));
      }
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
      const delta = e.key === 'PageDown' ? 1 : -1;
      withFeedback('rt', () => (e.shiftKey ? scrollGames(delta) : changeTab(delta)));
    } else if (e.key.toLowerCase() === 'q' || e.key === '[') {
      withFeedback('lb', () => changeScreen(-1));
    } else if (e.key.toLowerCase() === 'e' || e.key === ']') {
      withFeedback('rb', () => changeScreen(1));
    } else if (state.screen === 'library' && e.key.toLowerCase() === 't') {
      e.preventDefault();
      withFeedback('confirm', () => openFilterDrawer());
    } else if (e.key === 'Enter') {
      e.preventDefault();
      confirmFocus();
    } else if (e.key.toLowerCase() === 'y') {
      if (state.screen === 'media') {
        e.preventDefault();
        editMediaUrl();
      } else openSettings('game');
    } else if (e.key.toLowerCase() === 'f') {
      e.preventDefault();
      withFeedback('west', () => toggleSelectedFavorite());
    } else if (e.key.toLowerCase() === 'i' || e.key.toLowerCase() === 'h') {
      e.preventDefault();
      withFeedback('confirm', () => openGameHub());
    } else if (e.key.toLowerCase() === 'm') {
      e.preventDefault();
      openSettings('global');
    } else if (e.key === 'Escape' || e.key.toLowerCase() === 'b') {
      goBack();
    }
  });

  // Écoute des événements natifs envoyés par Rust (manettes & jaquettes téléchargées en tâche de fond)
  window.addEventListener('vesper:locale-changed', () => {
    applyDocumentLocale();
    renderHeader();
    renderStage();
    loadOwnedGames();
    if (state.settings.mode) renderSettings();
    if (state.gameHub.open) renderGameHub();
    if (state.quickMenu.open) renderQuickMenu();
  });

  if (hasTauri && window.__TAURI__.event) {
    window.__TAURI__.event.listen('vesper://pad', (ev) => {
      if (ev && ev.payload) {
        dispatchControllerAction(ev.payload.action, ev.payload.brand);
      }
    });

    window.__TAURI__.event.listen('vesper://pointer', (ev) => {
      const { active, profile } = (ev && ev.payload) || {};
      state.pointer = Boolean(active) && profile !== 'remote'; // la télécommande n'a pas de souris
      if (state.quickMenu.open) renderQuickMenu();
    });

    window.__TAURI__.event.listen('vesper://played', loadPlayTime);
    window.__TAURI__.event.listen('vesper://session-ended', (ev) => {
      const info = ev && ev.payload;
      if (!info || !info.seconds || info.seconds < 300) return;
      const startUnix = info.start_unix || 0;
      const endUnix = startUnix + info.seconds + 30;
      const unlockedDuring =
        state.achievements && Array.isArray(state.achievements.recent)
          ? state.achievements.recent.filter(
              (a) =>
                a.unlocked_at >= startUnix &&
                a.unlocked_at <= endUnix &&
                normalizeText(a.game_title || '') === normalizeText(info.title || '')
            ).length
          : 0;
      const sessionClip =
        Array.isArray(state.clips) &&
        state.clips.find(
          (c) =>
            c.created >= startUnix &&
            c.created <= endUnix &&
            normalizeText(c.game || '') === normalizeText(info.title || '')
        );
      const parts = [t('session.played', { time: formatPlayed(info.seconds), title: info.title })];
      if (unlockedDuring > 0) {
        parts.push(t(unlockedDuring > 1 ? 'session.unlocked_many' : 'session.unlocked_one', { count: unlockedDuring }));
      }
      const game = state.games.find((g) => g.id === info.game_id);
      showToast(parts.join(' · '), false, {
        kind: unlockedDuring > 0 ? 'trophy' : 'success',
        title: t('session.ended'),
        body: parts.join(' · '),
        thumb: (sessionClip && sessionClip.thumb) || (game && game.cover_data_url) || null,
        ...(sessionClip ? { actionLabel: t('session.view_clip'), onAction: () => openViewer(sessionClip.id) } : {})
      });
    });
    window.__TAURI__.event.listen('vesper://achievement', loadAchievements);

    window.__TAURI__.event.listen('vesper://clip', (ev) => {
      if (!ev || !ev.payload) return;
      if (ev.payload.Ok) {
        clipSaved(ev.payload.Ok);
        if (state.gameHub.open) renderGameHub();
      } else if (ev.payload.Err) showToast(ev.payload.Err, true);
    });

    window.__TAURI__.event.listen('vesper://updates', (ev) => {
      if (ev) applyUpdates(ev.payload);
    });

    window.__TAURI__.event.listen('vesper://power-timer', (ev) => {
      applyPowerTimer(ev && ev.payload);
      if (state.quickMenu.open) renderQuickMenu();
    });

    window.__TAURI__.event.listen('vesper://app-update', (ev) => {
      if (ev && ev.payload) applyAppUpdateStatus(ev.payload);
    });

    window.__TAURI__.event.listen('vesper://launch', (ev) => {
      if (ev && ev.payload) applyLaunchState(ev.payload);
    });

    window.__TAURI__.event.listen('vesper://guide-over-game', (ev) => {
      endBoot(true);
      closeWho();
      wakeUp();
      openMenuFromGame(ev && ev.payload);
    });

    // Le jeu s'est fermé ou réduit : sans fond, on verrait le Bureau de Windows
    window.__TAURI__.event.listen('vesper://over-game', (ev) => {
      if (ev && !ev.payload) setOverGame(false);
    });

    window.__TAURI__.event.listen('vesper://desktop-overlay-dismissed', () => {
      closeDesktopOverlayFromBackend();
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
      if (ev.payload.tv_mode_active && !state.tvStatus.tv_mode_active) hidePointer(true);
      state.tvStatus = ev.payload;
      wakeUp();
      renderStage();
      tellUnexpected(ev.payload.last_actions);
    });

    window.__TAURI__.event.listen('vesper://tv-check', (ev) => {
      if (!ev || !ev.payload) return;
      if (ev.payload.seconds) {
        endBoot(true);
        wakeUp();
      }
      applyTvCheck(ev.payload);
    });

    window.__TAURI__.event.listen('vesper://tv-audio', (ev) => {
      if (!ev || !ev.payload) return;
      if (!ev.payload.ok) showToast(ev.payload.message, true);
      else if (state.tvStatus.tv_mode_active) playSound('welcome'); // le son sort maintenant de la télé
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
      setBusy(ev.payload.busy ? (ev.payload.message || t('app.busy')) : null);
    });

    window.__TAURI__.event.listen('vesper://notify', (ev) => {
      if (ev && ev.payload) showNotification(ev.payload);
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
