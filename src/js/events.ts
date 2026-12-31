/* Souris, clavier et événements envoyés par Vesper (Rust) */
import { dragAmbienceVolume, dragLevel } from './ambience-volume.js';
import { setTextSize } from './setup-comfort.js';
import { setSoundsVolume } from './sounds-volume.js';
import { setTvMargin } from './tv-margin.js';
import { applyAppUpdateStatus, installAppUpdate } from './app-update.js';
import { arrangeAction, arrangeClick, cancelHold, releaseHold, startHold } from './arrange.js';
import { clipSaved, viewerAction } from './clips.js';
import { askToClose } from './close-game.js';
import { closeConfirmModal, moveInConfirmModal } from './confirm.js';
import { REPEATING_KEYS, SETTINGS_KEYS } from './constants.js';
import { dispatchControllerAction } from './controller.js';
import { closeKeyboard } from './controller-help.js';
import { hidePointer, playSound, setBusy, setUsingPad, showNotification, showToast, tellUnexpected, withFeedback } from './feedback.js';
import { galaxyAction, handleGalaxyClick, turnGalaxy } from './galaxy.js';
import { gestureKey, gestureKeysHeld, gesturePad, gestureShortcut } from './gesture-recorder.js';
import { applyPadState, closePadTest } from './pad-test.js';
import {
  gameHubAction,
  handleGameHubClick,
  openGameHub,
  renderGameHub,
  saveGameNote,
  toggleSelectedFavorite
} from './game-hub.js';
import { goodNightAction } from './good-night.js';
import { clearLibraryFilters, clearSearch, getVisibleItems, setSearchQuery } from './games.js';
import { watchMissingCovers } from './missing-covers.js';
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
  followChosen,
  forgetRailGoal,
  scrollGames,
  moveSelection,
  openChosenHub,
  openFilterDrawer,
  openSearch,
  openSeeAll,
  playChosen,
  renderStage,
  runBatchAction,
  renderStageHints,
  showScreen,
  stopBackdropVideo
} from './home.js';
import { pressDock } from './home-looks.js';
import { isSettling, renderRestStatus, tickIdle, wakeBy, wakeUp } from './idle.js';
import {
  applyLaunchState,
  askTvSound,
  closeLaunchModeModal,
  confirmLaunchModeChoice,
  gameNorth,
  launchScreenAction,
  moveLaunchChoice,
  playChosenInCloud,
  runLaunchChoice
} from './launch.js';
import {
  applyWatchedCandidates,
  closeLibraryModal,
  forgetSearches,
  getLibraryModalActionElements,
  libraryModalAction,
  openAddGame,
  renderRecentSearches
} from './library.js';
import { momentTaken } from './moments.js';
import { lookForGames } from './new-games.js';
import { closeNotification } from './notifications.js';
import { setOverGame } from './over-game.js';
import { musicCommand, runApplePlayerAction } from './music.js';
import { loadMediaApps, mediaNorth, mediaWest } from './media-apps.js';
import { loadOwnedGames } from './owned.js';
import { checkPassPlan, loadPassGames } from './game-pass.js';
import { handlePricesClick, pricesAction } from './deal-prices.js';
import { handleDealsClick, loadDeals } from './deals.js';
import { checkClaimed, closeGifts, giftsAction, handleGiftsClick, loadFreeGames, openGifts } from './free-games.js';
import { loadGfnGames } from './gfn.js';
import { loadLunaGames } from './luna.js';
import { loadPlayTime } from './play-time.js';
import {
  closeDesktopOverlayFromBackend,
  handleQuickMenuClick,
  handleQuickMenuPointerDown,
  openMenuFromGame,
  openQuickMenu,
  quickMenuAction,
  recoverDesktop,
  renderQuickMenu,
  toggleQuickMenu
} from './quick-menu.js';
import {
  activateSettingsRow,
  closeSettingsPicker,
  confirmSettingsPicker,
  leaveSettings,
  markMore,
  openSettings,
  refreshSettings,
  renderSettings,
  enterSearch,
  openSettingsSearch,
  setSettingsQuery,
  settingsAction,
  showFound,
  showSettingsCategory
} from './settings.js';
import { loadSignIn } from './power-on.js';
import { setupAction, setupHeard, setupScreenChanged } from './setup.js';
import { VOLUME_STEP } from './sound.js';
import { hasTauri, state } from './state.js';
import { handleStorageClick } from './storage.js';
import { leaveTab, moveTab, pressTabbed, tabbedButton } from './tab-focus.js';
import { bindTouch } from './touch.js';
import { tourAction } from './tour.js';
import { handleShopClick, shopAction } from './theme-shop.js';
import { applyTvCheck, tvCheckAction } from './tv-check.js';
import { toggleFullscreenWindow, toggleTvModeHardware } from './tv.js';
import { applyUpdates } from './updates.js';
import { endBoot, isBooting } from './boot.js';
import { padKey } from './player-code.js';
import { lockAfterSleep, lockOver } from './player-lock.js';
import { closeWho, handleWhoClick, whoAction } from './players.js';
import { applyPowerTimer } from './power-timer.js';
import { loadAchievements } from './profile.js';
import { closeSessionEnd, renderSessionEnd, sessionEndAction, showSessionEnd } from './session-end.js';
import { yearAction } from './year.js';

export function bindEvents() {
  bindTouch();
  document.querySelectorAll<HTMLElement>('[data-screen]').forEach((btn) => {
    btn.onclick = () => showScreen(btn.getAttribute('data-screen'));
  });
  (document.getElementById('btnSearch') as HTMLButtonElement).onclick = openSearch;
  const filtersBtn = (document.getElementById('btnFilters') as HTMLButtonElement | null);
  if (filtersBtn) filtersBtn.onclick = openFilterDrawer;
  const filterDrawerEl = document.getElementById('libraryFilterDrawer');
  if (filterDrawerEl) {
    filterDrawerEl.onclick = (e) => {
      if (e.target === filterDrawerEl || (e.target as HTMLElement).closest<HTMLElement>('[data-filter-close]')) {
        closeFilterDrawer();
        return;
      }
      if ((e.target as HTMLElement).closest<HTMLElement>('[data-filter-back]')) {
        filterDrawerAction('cancel');
        return;
      }
      const option = (e.target as HTMLElement).closest<HTMLElement>('[data-filter-option]');
      if (option) {
        state.filterDrawer.picker!.index = Number(option.getAttribute('data-filter-option'));
        filterDrawerAction('confirm');
        return;
      }
      const row = (e.target as HTMLElement).closest<HTMLElement>('[data-filter-row]');
      if (row) {
        state.filterDrawer.focusIndex = Number(row.getAttribute('data-filter-row'));
        filterDrawerAction('confirm');
      }
    };
  }
  (document.getElementById('detailsPeek') as HTMLButtonElement).onclick = () => openGameHub();
  document.getElementById('homeDock')!.onclick = (e) => {
    const item = (e.target as HTMLElement).closest<HTMLElement>('[data-dock]');
    if (item) pressDock(item.dataset.dock);
  };
  for (const [id, direction] of [['heroPrev', 'left'], ['heroNext', 'right']]) {
    document.getElementById(id)!.onclick = () => {
      state.zone = 'cards';
      moveSelection(direction);
    };
  }
  document.getElementById('gameRail')!.addEventListener('scroll', followChosen, { passive: true });
  document.getElementById('rowTabs')!.onclick = (e) => {
    const tab = (e.target as HTMLElement).closest<HTMLElement>('[data-home-row]');
    if (tab) chooseHomeRow(tab.getAttribute('data-home-row'));
  };
  document.getElementById('boot')!.onclick = () => endBoot();
  document.getElementById('whoScreen')!.onclick = handleWhoClick;
  document.getElementById('giftPanel')!.onclick = handleGiftsClick;
  document.getElementById('dealsStage')!.onclick = handleDealsClick;
  document.getElementById('dealSheet')!.onclick = handlePricesClick;
  // Comme les récits sur téléphone : à gauche on revient, ailleurs on avance
  document.getElementById('yearReview')!.onclick = (e) => {
    if (state.year) yearAction(e.clientX < window.innerWidth / 4 ? 'left' : 'confirm');
  };
  const galaxy = document.getElementById('galaxy')!;
  galaxy.onclick = handleGalaxyClick;
  galaxy.addEventListener('wheel', turnGalaxy, { passive: true });
  document.getElementById('themeShop')!.onclick = handleShopClick;
  (document.getElementById('btnOpenSettings') as HTMLButtonElement).onclick = () => openSettings('global');
  const quickBtn = (document.getElementById('btnQuickMenu') as HTMLButtonElement | null);
  if (quickBtn) quickBtn.onclick = () => toggleQuickMenu();
  (document.getElementById('btnProfile') as HTMLButtonElement).onclick = () => openSettings('profile');
  (document.getElementById('btnUpdates') as HTMLButtonElement).onclick = () => openSettings('updates');
  (document.getElementById('btnGifts') as HTMLButtonElement).onclick = openGifts;
  (document.getElementById('btnMusic') as HTMLButtonElement).onclick = () => openSettings('music');
  const headerEq = (document.getElementById('headerEqualizer') as HTMLButtonElement | null);
  if (headerEq) headerEq.onclick = () => openSettings('music');
  (document.getElementById('btnPlayCloud') as HTMLButtonElement).onclick = () => playChosenInCloud();
  (document.getElementById('btnGameOptions') as HTMLButtonElement).onclick = () => openSettings('game');
  (document.getElementById('btnGameFavorite') as HTMLButtonElement).onclick = () => toggleSelectedFavorite();
  (document.getElementById('btnGameHub') as HTMLButtonElement).onclick = openChosenHub;
  document.getElementById('heroDetails')!.onclick = () => openGameHub();
  document.getElementById('gameHub')!.onclick = handleGameHubClick;
  // Entrée agit sur le choix de Vesper, pas sur le dernier bouton cliqué à la souris
  document.querySelector<HTMLElement>('.tv-stage')!.addEventListener('click', (e) => {
    const btn = (e.target as HTMLElement).closest<HTMLButtonElement>('button');
    if (btn) btn.blur();
  });
  document.getElementById('launchScreen')!.onclick = (e) => {
    const choice = (e.target as HTMLElement).closest<HTMLElement>('[data-launch]');
    if (choice) runLaunchChoice(Number(choice.getAttribute('data-launch')));
  };
  document.addEventListener('pointerdown', (e) => {
    // La note s'écrit avec le clavier de Vesper, posé à côté de la carte
    if (!(e.target as HTMLElement).closest<HTMLElement>('#sessionCard, #vesperKeyboard')) closeSessionEnd();
  });
  document.addEventListener('pointerdown', dragAmbienceVolume);
  document.addEventListener('pointerdown', (e) => dragLevel(e, '[data-sounds-volume]', setSoundsVolume));
  document.addEventListener('pointerdown', (e) => dragLevel(e, '[data-tv-margin]', setTvMargin));
  document.addEventListener('pointerdown', (e) => dragLevel(e, '[data-text-size]', setTextSize));
  window.addEventListener('vesper-device', renderStageHints);
  const quickMenuEl = document.getElementById('quickMenu');
  quickMenuEl!.onclick = handleQuickMenuClick;
  quickMenuEl!.addEventListener('pointerdown', handleQuickMenuPointerDown);

  const settingsSearch = document.getElementById('settingsSearch') as HTMLInputElement;
  settingsSearch.addEventListener('focus', enterSearch);
  settingsSearch.addEventListener('input', () => setSettingsQuery(settingsSearch.value));

  // Image introuvable ou hors ligne : garder la case vide
  for (const id of ['settingsRows', 'settingsCategories']) {
    document.getElementById(id)!.addEventListener('scroll', markMore, { passive: true });
  }
  document.getElementById('settingsRows')!.addEventListener('error', (e) => (e.target as HTMLElement).remove(), true);
  document.getElementById('settingsView')!.addEventListener('pointerdown', (e) => {
    const vol = (e.target as HTMLElement).closest<HTMLElement>('[data-player-action="volume"]');
    if (!vol) return;
    e.preventDefault();
    const applyAt = (clientX: number) => {
      const bar = vol.querySelector<HTMLElement>('.apple-bar') || vol;
      const rect = bar.getBoundingClientRect();
      if (!rect.width) return;
      const pct = Math.round(Math.max(0, Math.min(1, (clientX - rect.left) / rect.width)) * 100);
      const cur = state.music.volume != null ? state.music.volume : 0;
      const fill = vol.querySelector<HTMLElement>('.apple-bar i');
      const val = vol.querySelector<HTMLElement>('.apple-vol-val');
      if (fill) fill.style.width = `${pct}%`;
      if (val) val.textContent = `${pct}\u00a0%`;
      const delta = pct - cur;
      if (delta !== 0) musicCommand('music_volume', { delta });
    };
    applyAt(e.clientX);
    let lastSent = 0;
    const onMove = (ev: PointerEvent) => {
      const now = Date.now();
      if (now - lastSent < 45) return;
      lastSent = now;
      applyAt(ev.clientX);
    };
    // Interrompu (`pointercancel`), le geste n'a plus de position : elle vaut 0, et la musique se couperait
    const onEnd = (ev: PointerEvent) => {
      if (ev.type === 'pointerup') applyAt(ev.clientX);
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onEnd);
      window.removeEventListener('pointercancel', onEnd);
    };
    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onEnd);
    window.addEventListener('pointercancel', onEnd);
  });
  document.getElementById('settingsView')!.onclick = (e) => {
    const btn = (e.target as HTMLElement).closest<HTMLButtonElement>('button');
    if (btn) btn.blur();
    const { picker } = state.settings;
    if (picker) {
      const pick = (e.target as HTMLElement).closest<HTMLElement>('[data-pick]');
      if (pick) confirmSettingsPicker(Number(pick.getAttribute('data-pick')));
      else if (!(e.target as HTMLElement).closest<HTMLElement>('.settings-picker-panel')) closeSettingsPicker();
    } else if (handleStorageClick(e)) {
      return;
    } else if ((e.target as HTMLElement).closest<HTMLElement>('[data-player-action]')) {
      const target = (e.target as HTMLElement).closest<HTMLElement>('[data-player-action]');
      const act = target!.getAttribute('data-player-action');
      state.settings.zone = 'rows';
      state.settings.playerFocus = act!;
      if (act === 'volume') {
        const bar = target!.querySelector<HTMLElement>('.apple-bar') || target;
        const rect = bar!.getBoundingClientRect();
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
  document.getElementById('libraryModal')!.onclick = (e) => {
    if (e.target && (e.target as HTMLElement).id === 'libraryModal') closeLibraryModal();
  };
  document.getElementById('confirmModal')!.onclick = (e) => {
    if (e.target && (e.target as HTMLElement).id === 'confirmModal') closeConfirmModal();
  };
  document.getElementById('launchModeModal')!.onclick = (e) => {
    if (e.target && (e.target as HTMLElement).id === 'launchModeModal') closeLaunchModeModal();
  };

  (document.getElementById('btnPlay') as HTMLButtonElement).onclick = playChosen;
  for (const id of ['btnCloseGame', 'btnCloseRunning']) document.getElementById(id)!.onclick = () => askToClose();

  (document.getElementById('btnAddGame') as HTMLButtonElement).onclick = openAddGame;
  const appUpdateBtn = (document.getElementById('btnAppUpdate') as HTMLButtonElement | null);
  if (appUpdateBtn) appUpdateBtn.onclick = installAppUpdate;
  (document.getElementById('btnToggleTvMode') as HTMLButtonElement).onclick = toggleTvModeHardware;
  (document.getElementById('btnRecoverDesktop') as HTMLButtonElement).onclick = recoverDesktop;

  document.getElementById('storeTabList')!.addEventListener('click', (e) => {
    const tab = (e.target as HTMLElement).closest<HTMLElement>('[data-filter]');
    if (!tab) return;
    state.activeFilter = tab.getAttribute('data-filter')!;
    state.selectedIndex = 0;
    renderStage();
  });
  document.getElementById('gameRail')!.addEventListener('click', (e) => {
    const card = (e.target as HTMLElement).closest<HTMLElement>('.poster');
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
      playChosen();
    } else {
      state.selectedIndex = idx;
      renderStage();
    }
  });
  const libTools = document.getElementById('libraryTools');
  if (libTools) {
    libTools.addEventListener('click', (e) => {
      const rem = (e.target as HTMLElement).closest<HTMLElement>('[data-remove-filter]');
      if (rem) {
        const key = rem.getAttribute('data-remove-filter');
        if (key === 'store') state.ownedStore = '';
        else if (key!.startsWith('pass-')) state.passFilters[key!.slice(5) as keyof typeof state.passFilters] = '';
        else if (key === 'luna-show') state.lunaFilters.show = '';
        else if (key === 'cloud-show') state.cloudFilters.show = '';
        else if (key === 'gfn-show') state.gfnFilters.show = '';
        else (state.libraryFilters as unknown as Record<string, string | boolean>)[key!] = key === 'unplayed' ? false : '';
        state.selectedIndex = 0;
        renderStage();
      } else if ((e.target as HTMLElement).closest<HTMLElement>('[data-lib-reset]')) {
        clearLibraryFilters();
      } else if ((e.target as HTMLElement).closest<HTMLElement>('[data-batch-action]')) {
        runBatchAction((e.target as HTMLElement).closest<HTMLElement>('[data-batch-action]')!.getAttribute('data-batch-action'));
      }
    });
  }
  const azBar = document.getElementById('libraryAzBar');
  if (azBar) {
    azBar.addEventListener('click', (e) => {
      const btn = (e.target as HTMLElement).closest<HTMLElement>('[data-az]');
      if (btn && !(btn as HTMLButtonElement).disabled) jumpToLetter(btn.getAttribute('data-az'));
    });
  }
  // Une molette ne fait défiler que de haut en bas : ces listes vont de gauche à droite
  for (const id of ['gameRail', 'mediaRail', 'rowTabs', 'storeTabList']) {
    const list = document.getElementById(id);
    for (const type of ['wheel', 'pointerdown']) list!.addEventListener(type, forgetRailGoal, { passive: true });
    list!.addEventListener(
      'wheel',
      (e) => {
        const grid = id === 'gameRail' && state.screen === 'library';
        if (grid || e.ctrlKey || Math.abs(e.deltaX) > Math.abs(e.deltaY) || list!.scrollWidth <= list!.clientWidth) return;
        e.preventDefault();
        list!.scrollLeft += e.deltaMode === 1 ? e.deltaY * 40 : e.deltaY;
      },
      { passive: false }
    );
  }
  // La Boutique défile de haut en bas, et ses rangées sont redessinées
  for (const type of ['wheel', 'pointerdown']) document.getElementById('dealsPage')!.addEventListener(type, forgetRailGoal, { passive: true });
  window.addEventListener('mousedown', leaveTab, true);
  const search = document.getElementById('librarySearch') as HTMLInputElement;
  search.addEventListener('input', () => setSearchQuery(search.value));
  for (const type of ['focus', 'blur', 'input']) search.addEventListener(type, renderRecentSearches);
  const recents = document.getElementById('searchRecents')!;
  recents.onmousedown = (e) => e.preventDefault(); // le champ reste choisi pendant le clic
  recents.onclick = (e) => {
    const recent = (e.target as HTMLElement).closest<HTMLElement>('[data-recent-search]');
    if ((e.target as HTMLElement).closest<HTMLElement>('[data-forget-searches]')) forgetSearches();
    if (!recent) return;
    search.value = recent.getAttribute('data-recent-search')!;
    search.blur();
    setSearchQuery(search.value);
  };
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

  // Windows renvoie sans cesse une touche gardée enfoncée : sans ce tri, Échap ouvrirait et fermerait le menu en boucle
  let heldFrom: Element | null = null;
  const ignoresRepeat = (e: KeyboardEvent) => {
    if (!e.repeat || REPEATING_KEYS.has(e.key)) return false;
    // Dans un champ, le texte se répète, sauf si la touche était un raccourci qui vient de l'ouvrir
    const field = document.activeElement;
    const typing = field?.tagName === 'INPUT' && field === heldFrom;
    return !typing || e.key === 'Escape' || e.key === 'Enter';
  };

  // Le vrai clavier prend le relais de celui à l'écran, sans perdre le texte
  window.addEventListener(
    'keydown',
    (e) => {
      setUsingPad(false);
      if (!e.repeat) heldFrom = document.activeElement;
      const skipped = isBooting();
      endBoot();
      if (wakeBy(!skipped && !e.repeat && e.key.toLowerCase() === 'y' ? 'north' : null) || skipped) {
        e.preventDefault();
        e.stopImmediatePropagation();
        return;
      }
      if (ignoresRepeat(e)) {
        e.preventDefault();
        e.stopImmediatePropagation();
        return;
      }
      if (!window.VesperKeyboard.isOpen()) return;
      const input = document.querySelector<HTMLElement>('.typing');
      if (e.key === 'Escape' || !input) closeKeyboard();
      else {
        window.VesperKeyboard.close();
        document.body.classList.remove('keyboard-open');
        input.classList.remove('typing');
        input.focus();
        heldFrom = input;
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
    if ((!e.movementX && !e.movementY) || isSettling()) return;
    setUsingPad(false);
    hidePointer(false);
    wakeUp();
  });
  window.addEventListener('focus', wakeUp);
  window.addEventListener('focus', checkPassPlan);
  window.addEventListener('focus', checkClaimed);
  window.addEventListener('focus', () => lookForGames());
  window.addEventListener('focus', () => {
    if (state.screen === 'media') loadMediaApps(); // Chrome a pu être installé entre-temps
    if (state.screen === 'deals') loadDeals(); // un jeu a pu être acheté, une offre finir
  });
  window.addEventListener('focus', () => {
    if (state.setupOpen && state.setupStep === 'signin') loadSignIn();
  });
  window.addEventListener('blur', () => stopBackdropVideo());
  window.addEventListener('blur', cancelHold);
  window.addEventListener('keyup', (e) => {
    if (e.key === 'Enter') releaseHold();
    gestureKeysHeld(e);
  });
  document.addEventListener(
    'click',
    (e) => {
      if (!arrangeClick(e.target as HTMLElement)) return;
      e.preventDefault();
      e.stopPropagation();
    },
    true
  );
  document.addEventListener('visibilitychange', () => {
    if (document.hidden) stopBackdropVideo();
  });
  setInterval(tickIdle, 5000);

  window.addEventListener('keydown', (e) => {
    state.held = e.repeat;
    if (state.busyMessage) {
      e.preventDefault();
      return;
    }
    // Devant une question du moteur, le choix d'un geste s'est déjà refermé
    if (state.gesture && e.key !== 'Tab') {
      gestureKey(e);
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
    if (e.key !== 'Enter') cancelHold();
    if (e.key.startsWith('Arrow')) leaveTab();
    if (state.tvCheck) {
      e.preventDefault();
      const action = SETTINGS_KEYS[e.key];
      if (action && !e.repeat) withFeedback(action, () => tvCheckAction(action));
      return;
    }
    if (state.goodNight) {
      e.preventDefault();
      const action = SETTINGS_KEYS[e.key];
      if (action && !e.repeat) withFeedback(action, () => goodNightAction(action));
      return;
    }
    if (document.activeElement && document.activeElement.id === 'settingsSearch' && ['ArrowDown', 'Enter', 'Escape'].includes(e.key)) {
      if (e.isComposing) return; // Entrée choisit d'abord les signes, en japonais et en chinois
      e.preventDefault();
      showFound();
      if (e.key === 'Escape') leaveSettings();
      return;
    }
    if (document.activeElement && document.activeElement.tagName === 'INPUT') {
      if (state.libraryModal.open && ['ArrowUp', 'ArrowDown', 'Enter'].includes(e.key)) {
        e.preventDefault();
        state.libraryModal.focusIndex = Math.max(0, getLibraryModalActionElements().indexOf(document.activeElement as HTMLElement));
        (document.activeElement as HTMLElement).blur();
        libraryModalAction(e.key === 'ArrowUp' ? 'up' : 'down');
      } else if (e.key === 'Escape') {
        (document.activeElement as HTMLElement).blur();
        if (state.launchModeModal.open) closeLaunchModeModal();
        else if (state.confirmModal.open) closeConfirmModal();
        else if (state.libraryModal.open) closeLibraryModal();
        else if (state.settings.picker) closeSettingsPicker();
        else if (state.gameHub.open && state.gameHub.editingNote) {
          state.gameHub.editingNote = false;
          renderGameHub();
        }
      } else if (e.key === 'Enter' && document.activeElement.id === 'settingsInput') {
        e.preventDefault();
        confirmSettingsPicker(0);
      } else if (e.key === 'Enter' && document.activeElement.id === 'hubNoteInput') {
        e.preventDefault();
        saveGameNote(state.gameHub.gameId, (document.activeElement as HTMLInputElement).value);
      }
      return;
    }
    if (e.key === 'F11') {
      e.preventDefault();
      toggleFullscreenWindow();
      return;
    }
    // La carte de fin de partie : Ctrl + Z fait ce qu'elle propose, toute autre touche l'efface
    const undoKey = e.ctrlKey && !e.altKey && !e.shiftKey && e.key.toLowerCase() === 'z';
    if (e.key !== 'Control' && sessionEndAction(undoKey ? 'create' : e.key)) {
      e.preventDefault();
      return;
    }
    if (undoKey && state.pendingUndo && Date.now() < state.pendingUndo.expires) {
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
      if (padKey(e)) return;
      const action = SETTINGS_KEYS[e.key];
      if (action) withFeedback(action, () => whoAction(action));
      return;
    }

    if (state.gifts) {
      e.preventDefault();
      const low = e.key.length === 1 ? e.key.toLowerCase() : e.key;
      const action = low === 'f' ? 'west' : SETTINGS_KEYS[low];
      if (action) withFeedback(action, () => giftsAction(action));
      return;
    }

    if (state.dealSheet) {
      e.preventDefault();
      const action = SETTINGS_KEYS[e.key];
      if (action) withFeedback(action, () => pricesAction(action));
      return;
    }

    if (state.year) {
      e.preventDefault();
      const action = SETTINGS_KEYS[e.key];
      if (action) withFeedback(action, () => yearAction(action));
      return;
    }

    if (state.padTest) {
      e.preventDefault();
      if (e.key === 'Escape' || e.key === 'Backspace') withFeedback('cancel', closePadTest);
      return;
    }

    if (state.galaxy) {
      e.preventDefault();
      const action = SETTINGS_KEYS[e.key.length === 1 ? e.key.toLowerCase() : e.key];
      if (action) withFeedback(action, () => galaxyAction(action));
      return;
    }

    if (state.shop) {
      if (e.ctrlKey || e.altKey || e.metaKey) return;
      e.preventDefault();
      const low = e.key.length === 1 ? e.key.toLowerCase() : e.key;
      const action = low === 'f' ? 'west' : low === 'y' ? 'north' : SETTINGS_KEYS[low];
      if (action) withFeedback(action, () => shopAction(action));
      return;
    }

    if (state.launchModeModal.open) {
      if (e.key === 'Escape') {
        e.preventDefault();
        withFeedback('cancel', () => closeLaunchModeModal());
      } else if (
        e.key === 'ArrowUp' ||
        e.key === 'ArrowDown' ||
        e.key === 'ArrowLeft' ||
        e.key === 'ArrowRight'
      ) {
        e.preventDefault();
        withFeedback(e.key.slice(5).toLowerCase(), () => moveLaunchChoice(e.key === 'ArrowUp' || e.key === 'ArrowLeft' ? -1 : 1));
      } else if (e.key === 'Enter' || e.key === ' ') {
        e.preventDefault();
        withFeedback('confirm', () => confirmLaunchModeChoice());
      }
      return;
    }

    if (state.confirmModal.open) {
      if (e.key === 'Escape') {
        e.preventDefault();
        withFeedback('cancel', () => closeConfirmModal());
      } else if (e.key.startsWith('Arrow')) {
        e.preventDefault();
        const way = e.key.slice(5).toLowerCase();
        withFeedback(way, () => moveInConfirmModal(way));
      } else if (e.key === 'Enter' || e.key === ' ') {
        e.preventDefault();
        const btn = document.getElementById(
          state.confirmModal.focusIndex === 1 ? 'btnConfirmOk' : 'btnConfirmCancel'
        );
        if (btn) withFeedback('confirm', () => btn.click());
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
      const action = e.key === 'y' ? 'north' : SETTINGS_KEYS[e.key];
      if (action) {
        e.preventDefault();
        withFeedback(action, () => setupAction(action));
      }
      return;
    }

    if (state.tour && state.tour.open) {
      e.preventDefault();
      const forward = e.key === 'ArrowRight' || e.key === 'Enter' || e.key === ' ';
      const action = e.key === 'Escape' || e.key === 'Backspace' ? 'cancel' : forward ? 'confirm' : e.key === 'ArrowLeft' ? 'left' : null;
      if (action) withFeedback(action, () => tourAction(action));
      return;
    }

    if (state.quickMenu.open) {
      e.preventDefault();
      const low = e.key.length === 1 ? e.key.toLowerCase() : e.key;
      const action = low === 'f' ? 'west' : low === 'y' ? 'north' : SETTINGS_KEYS[low];
      if (action) withFeedback(action, () => quickMenuAction(action));
      return;
    }

    if (state.settings.mode) {
      const low = e.key.length === 1 ? e.key.toLowerCase() : e.key;
      if (!state.settings.picker && !e.altKey && (e.key === '/' || (e.ctrlKey && low === 'f'))) {
        e.preventDefault();
        openSettingsSearch();
        return;
      }
      if (e.ctrlKey || e.altKey || e.metaKey) return;
      const action = low === 'y' ? 'north' : SETTINGS_KEYS[low];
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

    if (state.arrange) {
      if (e.ctrlKey || e.altKey || e.metaKey) return;
      e.preventDefault();
      const low = e.key.length === 1 ? e.key.toLowerCase() : e.key;
      const action = low === 'f' ? 'west' : low === 'y' ? 'north' : SETTINGS_KEYS[low];
      // Entrée est encore enfoncée quand le rangement commence
      if (action && !(e.repeat && action === 'confirm')) withFeedback(action, () => arrangeAction(action));
      return;
    }

    if (e.key === '/' || (e.ctrlKey && !e.altKey && e.key.toLowerCase() === 'f')) {
      e.preventDefault();
      withFeedback('l3', () => openSearch());
      return;
    }
    // Ctrl+Alt+B, Ctrl+R… ne sont pas les raccourcis à une lettre ci-dessous
    if ((e.ctrlKey || e.altKey || e.metaKey) && !e.getModifierState('AltGraph')) return;

    const arrows: Record<string, string> = { ArrowLeft: 'left', ArrowRight: 'right', ArrowUp: 'up', ArrowDown: 'down' };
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
      if (e.repeat) return;
      withFeedback('confirm', () => {
        if (!startHold()) confirmFocus();
      });
    } else if (e.key.toLowerCase() === 'y') {
      if (state.screen === 'media') {
        e.preventDefault();
        withFeedback('north', () => mediaNorth());
      } else withFeedback('north', gameNorth);
    } else if (e.key.toLowerCase() === 'f') {
      e.preventDefault();
      withFeedback('west', () => (state.screen === 'media' ? mediaWest() : toggleSelectedFavorite()));
    } else if (e.key.toLowerCase() === 'i' || e.key.toLowerCase() === 'h') {
      e.preventDefault();
      withFeedback('confirm', openChosenHub);
    } else if (e.key.toLowerCase() === 'm') {
      e.preventDefault();
      withFeedback('menu', () => openSettings('global'));
    } else if (e.key === 'Escape' || e.key.toLowerCase() === 'b') {
      // Sans manette, Échap ouvre aussi le menu
      withFeedback('cancel', () => {
        if (!goBack()) openQuickMenu();
      });
    }
  });

  // Écoute des événements natifs envoyés par Rust (manettes & jaquettes téléchargées en tâche de fond)
  window.addEventListener('vesper:locale-changed', () => {
    applyDocumentLocale();
    renderHeader();
    renderStage();
    loadOwnedGames();
    loadPassGames();
    loadLunaGames();
    loadGfnGames();
    loadFreeGames();
    if (state.screen === 'deals') loadDeals();
    if (state.settings.mode) renderSettings();
    if (state.gameHub.open) renderGameHub();
    if (state.quickMenu.open) renderQuickMenu();
  });

  if (hasTauri && window.__TAURI__!.event) {
    window.__TAURI__!.event.listen('vesper://pad', (ev) => {
      if (ev && ev.payload) {
        dispatchControllerAction(ev.payload.action, ev.payload.brand, Boolean(ev.payload.repeat));
      }
    });

    window.__TAURI__!.event.listen('vesper://pad-state', (ev) => {
      applyPadState(ev.payload);
      gesturePad(ev.payload);
    });

    window.__TAURI__!.event.listen('vesper://shortcut-tried', (ev) => gestureShortcut(ev.payload));

    window.__TAURI__!.event.listen('vesper://pointer', (ev) => {
      const { active, profile } = (ev && ev.payload) || {};
      state.pointer = Boolean(active) && profile !== 'remote'; // la télécommande n'a pas de souris
      if (state.quickMenu.open) renderQuickMenu();
    });

    window.__TAURI__!.event.listen('vesper://played', () => loadPlayTime().then(renderSessionEnd));
    window.__TAURI__!.event.listen('vesper://session-ended', (ev) => showSessionEnd(ev && ev.payload));
    window.__TAURI__!.event.listen('vesper://achievement', () => loadAchievements().then(renderSessionEnd));

    window.__TAURI__!.event.listen('vesper://clip', (ev) => {
      if (!ev || !ev.payload) return;
      if (ev.payload.Ok) {
        clipSaved(ev.payload.Ok);
        renderSessionEnd();
        if (state.gameHub.open) renderGameHub();
      } else if (ev.payload.Err) showToast(ev.payload.Err, true);
    });

    // Activés en jeu, par le geste : sans ça, le prochain réglage changé les éteindrait
    window.__TAURI__!.event.listen('vesper://clips-enabled', () => {
      state.globalProfile.clips_enabled = true;
      if (state.settings.mode === 'global') refreshSettings();
      if (state.quickMenu.open) renderQuickMenu();
    });

    window.__TAURI__!.event.listen('vesper://updates', (ev) => {
      if (ev) applyUpdates(ev.payload);
    });

    window.__TAURI__!.event.listen('vesper://pc-woke', () => lockAfterSleep());

    window.__TAURI__!.event.listen('vesper://power-timer', (ev) => {
      applyPowerTimer(ev && ev.payload);
      renderRestStatus();
      if (state.quickMenu.open) renderQuickMenu();
    });

    window.__TAURI__!.event.listen('vesper://app-update', (ev) => {
      if (ev && ev.payload) applyAppUpdateStatus(ev.payload);
    });

    window.__TAURI__!.event.listen('vesper://launch', (ev) => {
      if (ev && ev.payload) applyLaunchState(ev.payload);
    });

    window.__TAURI__!.event.listen('vesper://guide-over-game', (ev) => {
      endBoot(true);
      if (state.locked) {
        wakeUp();
        lockOver(ev.payload);
        return;
      }
      closeWho();
      closeGifts();
      wakeUp();
      openMenuFromGame(ev && ev.payload);
    });

    // Le jeu s'est fermé ou réduit : sans fond, on verrait le Bureau de Windows
    window.__TAURI__!.event.listen('vesper://over-game', (ev) => {
      if (ev && !ev.payload) setOverGame(false);
    });

    window.__TAURI__!.event.listen('vesper://desktop-overlay-dismissed', () => {
      closeDesktopOverlayFromBackend();
    });

    window.__TAURI__!.event.listen('vesper://cover-ready', (ev) => {
      if (!ev || !ev.payload) return;
      const { game_id, cover_data_url, cover_missing, hero_data_url, logo_data_url, square_data_url, details } = ev.payload;
      const target = state.games.find((g) => g.id === game_id);
      if (target) {
        if (cover_data_url || cover_missing) Object.assign(target, { cover_data_url, cover_missing: Boolean(cover_missing) });
        if (hero_data_url) target.hero_data_url = hero_data_url;
        if (logo_data_url) target.logo_data_url = logo_data_url;
        if (square_data_url) target.square_data_url = square_data_url;
        if (details) target.details = details;
        renderSoon(game_id);
        watchMissingCovers();
      }
    });

    window.__TAURI__!.event.listen('vesper://tv-state', (ev) => {
      if (!ev || !ev.payload) return;
      if (ev.payload.tv_mode_active && !state.tvStatus.tv_mode_active) hidePointer(true);
      state.tvStatus = ev.payload;
      wakeUp();
      renderStage();
      if (state.gameHub.open) renderGameHub();
      setupScreenChanged();
      tellUnexpected(ev.payload.last_actions);
    });

    window.__TAURI__!.event.listen('vesper://tv-check', (ev) => {
      if (!ev || !ev.payload) return;
      if (ev.payload.seconds) {
        endBoot(true);
        wakeUp();
      }
      applyTvCheck(ev.payload);
      if (!ev.payload.seconds) setupHeard();
    });

    window.__TAURI__!.event.listen('vesper://tv-audio', async (ev) => {
      if (!ev || !ev.payload) return;
      if (!ev.payload.ok) {
        if (!ev.payload.choose || !(await askTvSound())) showToast(ev.payload.message, true);
      }
      else if (state.tvStatus.tv_mode_active && !setupHeard()) playSound('welcome'); // le son sort maintenant de la télé
    });

    window.__TAURI__!.event.listen('vesper://watched-candidates', (ev) => {
      if (ev && ev.payload) applyWatchedCandidates(ev.payload);
    });

    window.__TAURI__!.event.listen('vesper://hotkeys', (ev) => {
      if (!ev || !ev.payload) return;
      state.hotkeyWarning = ev.payload.warning || null;
      if (state.hotkeyWarning) showToast(state.hotkeyWarning, true);
      if (state.settings.mode === 'global') refreshSettings();
    });

    window.__TAURI__!.event.listen('vesper://tv-busy', (ev) => {
      if (!ev || !ev.payload) return;
      setBusy(ev.payload.busy ? (ev.payload.message || t('app.busy')) : null);
    });

    window.__TAURI__!.event.listen('vesper://notify', (ev) => {
      if (ev && ev.payload) showNotification(ev.payload);
    });

    window.__TAURI__!.event.listen('vesper://notify-close', (ev) => closeNotification(document.getElementById('notifStack')!, ev.payload));

    window.__TAURI__!.event.listen('vesper://moment', (ev) => momentTaken(ev.payload));

    window.__TAURI__!.event.listen('vesper://tv-error', (ev) => {
      if (!ev || !ev.payload || !ev.payload.message) return;
      showToast(ev.payload.message, true);
    });
  }
}

// Les jaquettes arrivent par dizaines : un seul affichage pour toutes celles d'un même instant
let renderTimer: ReturnType<typeof setTimeout> | null = null;
let settingsToRender = false;

function renderSoon(gameId: string) {
  if (state.settings.mode === 'game' && state.settings.gameId === gameId) settingsToRender = true;
  if (renderTimer) return;
  renderTimer = setTimeout(() => {
    renderTimer = null;
    renderStage();
    if (settingsToRender && state.settings.mode === 'game' && !state.settings.picker) renderSettings();
    settingsToRender = false;
  }, 250);
}
