/* Messages, sons, vibrations, horloge et icônes de la manette */
import { invokeBackend } from './backend.js';
import { renderHeader } from './header.js';
import { hasTauri, state } from './state.js';

export function showToast(msg, isError) {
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

export function withFeedback(action, run) {
  const before = focusSignature();
  const typing = window.VesperKeyboard.isOpen();
  run();
  if (action === 'confirm' || typing || focusSignature() !== before) feedback(FEEDBACK_OF[action] || 'move');
}

export function setBusy(message) {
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

export function updateClock() {
  const now = new Date();
  document.getElementById('clock').textContent =
    `${String(now.getHours()).padStart(2, '0')}:${String(now.getMinutes()).padStart(2, '0')}`;
}

export function refreshGlyphs() {
  window.VesperGlyphs.applyAll(state.globalProfile.button_style, state.detectedPadBrand);
}
