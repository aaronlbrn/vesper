/* Messages, sons, vibrations, horloge et icônes de la manette */
import { invokeBackend } from './backend.js';
import { renderHeader } from './header.js';
import { inferKindFromMessage, pushNotification } from './notifications.js';
import { hasTauri, state } from './state.js';

function computeToastDuration(msg, isError) {
  return Math.min(10000, Math.max(isError ? 6200 : 3800, 2200 + String(msg || '').length * 55));
}

export function showNotification(notif) {
  if (!notif || !notif.title) return;
  const isError = notif.kind === 'error';
  const live = document.getElementById('toast');
  if (live) {
    live.textContent = notif.body ? `${notif.title} — ${notif.body}` : notif.title;
    live.classList.toggle('error', isError);
  }
  if (isError) feedback('error');
  const stack = document.getElementById('notifStack');
  pushNotification(stack, {
    ...notif,
    duration_ms: notif.duration_ms || computeToastDuration(notif.body || notif.title, isError)
  });
}

export function showToast(msg, isError, extra) {
  const text = String(msg == null ? '' : msg);
  const el = document.getElementById('toast');
  if (el) {
    el.textContent = text;
    el.classList.toggle('error', Boolean(isError));
    el.classList.add('visible');
  }
  if (isError) feedback('error');
  if (state.toastTimer) clearTimeout(state.toastTimer);
  const shown = computeToastDuration(text, isError);
  state.toastTimer = setTimeout(() => el && el.classList.remove('visible'), shown);
  if (state.toastTimer && typeof state.toastTimer.unref === 'function') state.toastTimer.unref();

  const stack = document.getElementById('notifStack');
  if (stack) {
    const kind = (extra && extra.kind) || inferKindFromMessage(text, isError);
    let title = (extra && extra.title) || text;
    let body = (extra && extra.body) || '';
    if (!extra || !extra.title) {
      const sep = text.indexOf(' : ');
      if (sep > 0 && sep < 42 && text.length > 48) {
        title = text.slice(0, sep);
        body = text.slice(sep + 3);
      }
    }
    pushNotification(stack, {
      kind,
      title,
      body: body || null,
      thumb: (extra && extra.thumb) || null,
      duration_ms: shown
    });
  }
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
    [qm.open, qm.page, qm.zone, qm.index],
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
