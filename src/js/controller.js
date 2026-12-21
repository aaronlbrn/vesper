/* Actions de la manette, envoyées à l’écran affiché */
import { endBoot, isBooting } from './boot.js';
import { viewerAction } from './clips.js';
import { closeConfirmModal, renderConfirmModal } from './confirm.js';
import { refreshBattery } from './controller-help.js';
import { hidePointer, refreshGlyphs, setUsingPad, withFeedback } from './feedback.js';
import { gameHubAction, openGameHub, toggleSelectedFavorite } from './game-hub.js';
import {
  changeScreen,
  changeTab,
  confirmFocus,
  filterDrawerAction,
  goBack,
  moveSelection,
  openFilterDrawer,
  openSearch,
  runBatchAction,
  scrollGames
} from './home.js';
import { wakeUp } from './idle.js';
import {
  closeLaunchModeModal,
  confirmLaunchModeChoice,
  launchScreenAction,
  leaveLaunch,
  renderLaunchModeModal
} from './launch.js';
import { libraryModalAction } from './library.js';
import { quickMenuBack, quickMenuCyclePopover, quickMenuDirection, runQuickItem, toggleQuickMenu } from './quick-menu.js';
import { editMediaUrl } from './media-apps.js';
import { openSettings, settingsAction } from './settings.js';
import { closeSetupWizard, getSetupStepChoices, renderSetupWizard } from './setup.js';
import { hasTauri, state } from './state.js';
import { leaveTab } from './tab-focus.js';
import { tourAction } from './tour.js';
import { tvCheckAction } from './tv-check.js';
import { whoAction } from './players.js';
import { yearAction } from './year.js';

/* Routeur d'action manette unifié (appelé par Rust `vesper://pad` ET en secours par Web Gamepad API) */
export function dispatchControllerAction(action, brand) {
  if (brand && state.detectedPadBrand !== brand) {
    state.detectedPadBrand = brand;
    refreshGlyphs();
  }
  if (action === 'connected') {
    refreshBattery();
    return;
  }
  if (isBooting()) {
    endBoot();
    return;
  }
  if (wakeUp() && action !== 'guide') return;
  if (state.busyMessage) return;

  setUsingPad(true);
  leaveTab();
  hidePointer(true);
  document.getElementById('librarySearch').blur();
  withFeedback(action, () => runPadAction(action));
}

function runPadAction(action) {
  if (state.tvCheck) {
    tvCheckAction(action);
    return;
  }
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
  if (state.who) {
    whoAction(action);
    return;
  }
  if (state.year) {
    yearAction(action);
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
    libraryModalAction(action);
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
    } else if (action === 'north' && state.setupStep === 1) {
      const ref = document.getElementById('btnSetupRefreshDisplays');
      if (ref) ref.click();
    } else if (action === 'cancel') {
      if (state.setupStep > 0) {
        state.setupStep -= 1;
        state.setupFocusIndex = 0;
        renderSetupWizard();
      } else if (state.globalProfile.setup_completed) {
        closeSetupWizard();
      }
    }
    return;
  }

  if (state.tour && state.tour.open) {
    tourAction(action);
    return;
  }

  if (state.quickMenu.open) {
    if (action === 'cancel') quickMenuBack();
    else if (action === 'lb' || action === 'rb') quickMenuCyclePopover(action === 'rb' ? 1 : -1);
    else if (['left', 'right', 'up', 'down'].includes(action)) quickMenuDirection(action);
    else if (action === 'confirm') runQuickItem(state.quickMenu.index);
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

  if (action === 'create' && state.pendingUndo && Date.now() < state.pendingUndo.expires) {
    state.pendingUndo.run();
    return;
  }

  if (state.screen === 'media' && state.zone === 'cards' && action === 'north') {
    editMediaUrl();
    return;
  }

  if (action === 'menu') openSettings('global');
  else if (['left', 'right', 'up', 'down'].includes(action)) moveSelection(action);
  else if (action === 'confirm') confirmFocus();
  else if (action === 'cancel') goBack();
  else if (action === 'lb' || action === 'rb') changeScreen(action === 'rb' ? 1 : -1);
  else if (action === 'lt' || action === 'rt') changeTab(action === 'rt' ? 1 : -1);
  else if (action === 'north') {
    if (state.screen === 'library' && state.batchMode) runBatchAction('hide');
    else openSettings('game');
  } else if (action === 'west') {
    if (state.zone === 'header') openSearch();
    else if (state.screen === 'library' && state.batchMode) runBatchAction('favorite');
    else toggleSelectedFavorite();
  } else if (action === 'create') openGameHub();
  else if (action === 'l3') openSearch();
  else if (action === 'r3') openFilterDrawer();
  else if (action === 'scroll_up' || action === 'scroll_down') scrollGames(action === 'scroll_down' ? 1 : -1);
}

/* Boucle Web Gamepad API conservée uniquement pour l'aperçu hors Tauri */
const gpPrev = {};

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
      const cur = {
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
        gpPrev[k] = cur[k];
      });
    }
    requestAnimationFrame(pollBrowserGamepadFallback);
  }
}
