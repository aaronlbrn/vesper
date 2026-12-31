/* Actions de la manette, envoyées à l’écran affiché */
import { arrangeAction, arrangeNow, cancelHold, finishArrange, releaseHold, startHold } from './arrange.js';
import { endBoot, isBooting } from './boot.js';
import { viewerAction } from './clips.js';
import { askToClose } from './close-game.js';
import { closeConfirmModal, moveInConfirmModal } from './confirm.js';
import { refreshBattery } from './controller-help.js';
import { pricesAction } from './deal-prices.js';
import { bump, hidePointer, refreshGlyphs, setUsingPad, withFeedback } from './feedback.js';
import { giftsAction } from './free-games.js';
import { galaxyAction } from './galaxy.js';
import { gameHubAction, toggleSelectedFavorite } from './game-hub.js';
import { goodNightAction } from './good-night.js';
import {
  changeScreen,
  changeTab,
  confirmFocus,
  editMomentNote,
  filterDrawerAction,
  goBack,
  isChosenOpen,
  moveSelection,
  openChosenHub,
  openFilterDrawer,
  openSearch,
  runBatchAction,
  scrollGames
} from './home.js';
import { wakeBy } from './idle.js';
import {
  closeLaunchModeModal,
  confirmLaunchModeChoice,
  gameNorth,
  launchScreenAction,
  leaveLaunch,
  moveLaunchChoice
} from './launch.js';
import { libraryModalAction } from './library.js';
import { openSwitcher, quickMenuAction, releaseRowHold, toggleQuickMenu } from './quick-menu.js';
import { mediaNorth, mediaWest } from './media-apps.js';
import { gestureAction } from './gesture-recorder.js';
import { padTestAction } from './pad-test.js';
import { sessionEndAction } from './session-end.js';
import { openSettings, settingsAction } from './settings.js';
import { prefs } from './prefs.js';
import { setupAction } from './setup.js';
import { setupPadSeen } from './setup-pad.js';
import { hasTauri, state } from './state.js';
import { leaveTab } from './tab-focus.js';
import { dropTouchHold } from './touch.js';
import { tourAction } from './tour.js';
import { shopAction } from './theme-shop.js';
import { tvCheckAction } from './tv-check.js';
import { lockedGuide } from './player-lock.js';
import { whoAction } from './players.js';
import { yearAction } from './year.js';
import type { PadBrand } from './types.js';

/* Routeur d'action manette unifié (appelé par Rust `vesper://pad` ET en secours par Web Gamepad API) */
export function dispatchControllerAction(pressed: string, brand?: PadBrand | null, held = false) {
  state.held = held;
  const action = (prefs.swap_confirm && { confirm: 'cancel', cancel: 'confirm', confirm_up: 'cancel_up', cancel_up: 'confirm_up' }[pressed]) || pressed;
  // Bouton relâché : seul celui qui valide compte, et seulement s'il était maintenu
  if (action === 'confirm_up' || action === 'cancel_up') {
    if (action === 'confirm_up') {
      releaseHold();
      releaseRowHold();
    }
    return;
  }
  // Maintien de □ (Effacer en continu) : actif uniquement sur le clavier à l'écran
  if (action === 'west' && held && !window.VesperKeyboard.isOpen()) return;
  // L1 / R1 maintenus ne servent qu'à y déplacer le curseur ; L2 / R2 maintenus n'y changent les touches qu'une fois
  if ((action === 'lb' || action === 'rb') && held && !window.VesperKeyboard.isOpen()) return;
  if ((action === 'lt' || action === 'rt') && held && window.VesperKeyboard.isOpen()) return;
  if (brand && state.detectedPadBrand !== brand) {
    state.detectedPadBrand = brand;
    refreshGlyphs();
  }
  // Même un appui qui ne fait que passer l'animation ou réveiller l'écran vient d'une manette
  setUsingPad(true);
  const wasAwaited = setupPadSeen();
  if (action === 'connected') {
    refreshBattery();
    return;
  }
  cancelHold();
  dropTouchHold();
  if (isBooting()) {
    endBoot();
    return;
  }
  if (wasAwaited) return;
  if (wakeBy(held ? null : action) && action !== 'guide' && action !== 'guide_hold') return;
  if (state.busyMessage) return;

  leaveTab();
  hidePointer(true);
  (document.getElementById('librarySearch') as HTMLInputElement).blur();
  withFeedback(action, () => runPadAction(action));
}

/** Une aide touchée ou cliquée fait ce que ferait son bouton, sans prétendre qu'une manette sert */
export function pressHint(action: string) {
  if (state.busyMessage) return;
  if (action === 'hold') {
    arrangeNow();
    return;
  }
  state.held = false;
  withFeedback(action, () => runPadAction(action));
  // Un toucher est un appui court : ce qui attend de savoir se décide tout de suite
  releaseHold();
  releaseRowHold();
}

function runPadAction(action: string) {
  if (state.tvCheck) {
    tvCheckAction(action);
    return;
  }
  if (state.goodNight) {
    goodNightAction(action);
    return;
  }
  if (sessionEndAction(action)) return;
  if (action === 'guide' || action === 'guide_hold') {
    leaveLaunch();
    if (state.locked) {
      lockedGuide();
      return;
    }
    finishArrange();
    if (action === 'guide') toggleQuickMenu();
    else openSwitcher();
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
  if (state.who) {
    whoAction(action);
    return;
  }
  if (state.gifts) {
    giftsAction(action);
    return;
  }
  if (state.dealSheet) {
    pricesAction(action);
    return;
  }
  if (state.year) {
    yearAction(action);
    return;
  }
  if (state.padTest) {
    padTestAction(action);
    return;
  }
  if (state.gesture) {
    gestureAction(action);
    return;
  }
  if (state.galaxy) {
    galaxyAction(action);
    return;
  }
  if (state.shop) {
    shopAction(action);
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
      moveLaunchChoice(action === 'up' || action === 'left' ? -1 : 1);
    } else if (action === 'confirm') {
      confirmLaunchModeChoice();
    }
    return;
  }

  if (state.confirmModal.open) {
    if (action === 'cancel') {
      closeConfirmModal();
    } else if (action === 'left' || action === 'right' || action === 'up' || action === 'down') {
      moveInConfirmModal(action);
    } else if (action === 'confirm') {
      const btn = document.getElementById(
        state.confirmModal.focusIndex === 1 ? 'btnConfirmOk' : 'btnConfirmCancel'
      );
      if (btn) btn.click();
    }
    return;
  }

  if (state.libraryModal.open) {
    libraryModalAction(action);
    return;
  }

  if (state.setupOpen) {
    setupAction(action);
    return;
  }

  if (state.tour && state.tour.open) {
    tourAction(action);
    return;
  }

  if (state.quickMenu.open) {
    quickMenuAction(action);
    return;
  }

  if (state.settings.mode) {
    settingsAction(action);
    return;
  }

  if (state.gameHub.open) {
    gameHubAction(action);
    return;
  }

  if (state.filterDrawer && state.filterDrawer.open) {
    filterDrawerAction(action);
    return;
  }

  if (state.arrange) {
    arrangeAction(action);
    return;
  }

  if (action === 'create' && state.pendingUndo && Date.now() < state.pendingUndo.expires) {
    state.pendingUndo.run();
    return;
  }

  if (state.screen === 'media' && state.zone === 'cards' && (action === 'north' || action === 'west')) {
    if (action === 'north') mediaNorth();
    else mediaWest();
    return;
  }

  if (action === 'menu') openSettings('global');
  else if (['left', 'right', 'up', 'down'].includes(action)) moveSelection(action);
  else if (action === 'confirm') {
    if (!startHold()) confirmFocus();
  } else if (action === 'cancel') {
    if (!goBack()) bump(action);
  } else if (action === 'lb' || action === 'rb') changeScreen(action === 'rb' ? 1 : -1);
  else if (action === 'lt' || action === 'rt') changeTab(action === 'rt' ? 1 : -1);
  else if (action === 'north') {
    if (state.screen === 'library' && state.batchMode) runBatchAction('hide');
    else gameNorth();
  } else if (action === 'west') {
    if (state.zone === 'header') openSearch();
    else if (state.zone === 'moment') editMomentNote();
    else if (state.screen === 'library' && state.batchMode) runBatchAction('favorite');
    else if (isChosenOpen()) askToClose();
    else toggleSelectedFavorite();
  } else if (action === 'create') openChosenHub();
  else if (action === 'l3') openSearch();
  else if (action === 'r3') openFilterDrawer();
  else if (action === 'scroll_up' || action === 'scroll_down') scrollGames(action === 'scroll_down' ? 1 : -1);
}

/* Boucle Web Gamepad API conservée uniquement pour l'aperçu hors Tauri */
const gpPrev: Record<string, boolean> = {};

export function pollBrowserGamepadFallback() {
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
      const cur: Record<string, boolean> = {
        confirm: Boolean(b[0] && b[0].pressed),
        cancel: Boolean(b[1] && b[1].pressed),
        west: Boolean(b[2] && b[2].pressed),
        north: Boolean(b[3] && b[3].pressed),
        lb: Boolean(b[4] && b[4].pressed),
        rb: Boolean(b[5] && b[5].pressed),
        lt: Boolean(b[6] && b[6].pressed),
        rt: Boolean(b[7] && b[7].pressed),
        create: Boolean(b[8] && b[8].pressed),
        l3: Boolean(b[10] && b[10].pressed),
        r3: Boolean(b[11] && b[11].pressed),
        scroll_up: (pad.axes[3] || 0) < -0.6,
        scroll_down: (pad.axes[3] || 0) > 0.6,
        menu: Boolean((b[9] && b[9].pressed) || (b[16] && b[16].pressed)),
        up: Boolean((b[12] && b[12].pressed) || axY < -0.55),
        down: Boolean((b[13] && b[13].pressed) || axY > 0.55),
        left: Boolean((b[14] && b[14].pressed) || axX < -0.55),
        right: Boolean((b[15] && b[15].pressed) || axX > 0.55)
      };
      Object.keys(cur).forEach((k) => {
        if (cur[k] && !gpPrev[k]) dispatchControllerAction(k, brand);
        if (!cur[k] && gpPrev[k] && (k === 'confirm' || k === 'cancel')) dispatchControllerAction(`${k}_up`, brand);
        gpPrev[k] = cur[k];
      });
    }
    requestAnimationFrame(pollBrowserGamepadFallback);
  }
}
