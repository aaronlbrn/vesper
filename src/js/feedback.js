/* Messages, sons, vibrations, horloge et icônes de la manette */
import { isHolding } from './arrange.js';
import { invokeBackend } from './backend.js';
import { padLabels } from './controller-help.js';
import { nudgeCursor } from './cursor.js';
import { renderHeader } from './header.js';
import { t } from './i18n.js';
import { pushNotification, translated } from './notifications.js';
import { prefs } from './prefs.js';
import { hasTauri, state } from './state.js';
import { areVesperSoundsMuted } from './theme.js';

// Accessibilité : des messages qui restent plus longtemps
const linger = (ms) => (ms * (state.globalProfile.message_scale || 100)) / 100;

function computeToastDuration(msg, isError) {
  return Math.min(10000, Math.max(isError ? 6200 : 3800, 2200 + String(msg || '').length * 55));
}

export function showNotification(message) {
  const notif = translated(message);
  if (!notif || !notif.title) return;
  const isError = notif.kind === 'error';
  const live = document.getElementById('toast');
  if (live) {
    live.textContent = notif.body ? `${notif.title} — ${notif.body}` : notif.title;
    live.classList.toggle('error', isError);
  }
  if (isError) feedback('error');
  else if (notif.kind === 'trophy') feedback('trophy');
  else playSound('notify');
  const stack = document.getElementById('notifStack');
  pushNotification(stack, {
    ...notif,
    duration_ms: linger(notif.duration_ms || computeToastDuration(notif.body || notif.title, isError))
  });
}

/** Ce qu'on vient de faire se voit déjà à l'écran : seul un lecteur d'écran l'entend, rien ne s'affiche */
export function sayDone(text) {
  const live = document.getElementById('toast');
  live.textContent = text;
  live.classList.remove('error');
}

/** `extra.kind` choisit l'icône : sans lui, une erreur ou une simple information */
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
  const shown = linger(computeToastDuration(text, isError));
  state.toastTimer = setTimeout(() => el && el.classList.remove('visible'), shown);
  if (state.toastTimer && typeof state.toastTimer.unref === 'function') state.toastTimer.unref();

  if (extra && typeof extra.onAction === 'function') {
    const undoDuration = Math.max(shown, 6500);
    state.pendingUndo = {
      run: () => {
        const cur = state.pendingUndo;
        state.pendingUndo = null;
        if (cur && cur.card && cur.card.isConnected) cur.card.remove();
        return extra.onAction();
      },
      expires: Date.now() + undoDuration,
      card: null
    };
  }
  const stack = document.getElementById('notifStack');
  if (stack) {
    const kind = (extra && extra.kind) || (isError ? 'error' : 'info');
    let title = (extra && extra.title) || text;
    let body = (extra && extra.body) || '';
    if (!extra || !extra.title) {
      const sep = text.indexOf(' : ');
      if (sep > 0 && sep < 42 && text.length > 48) {
        title = text.slice(0, sep);
        body = text.slice(sep + 3);
      }
    }
    const card = pushNotification(stack, {
      kind,
      title,
      body: body || null,
      thumb: (extra && extra.thumb) || null,
      actionLabel: extra && extra.actionLabel,
      actionGlyph: extra && extra.onAction ? 'view' : null,
      onAction: extra && extra.onAction,
      duration_ms: extra && extra.onAction ? Math.max(shown, 6500) : shown
    });
    if (extra && typeof extra.onAction === 'function' && state.pendingUndo) {
      state.pendingUndo.card = card;
      refreshGlyphs();
    }
  }
}

const HAPTIC_OF = { tab: 'move', open: 'confirm', close: 'back', launch: 'launch', trophy: 'trophy', limit: 'limit' };

// Son et petite vibration des menus
function feedback(kind, how) {
  const { menu_vibrations: vibrations } = state.globalProfile;
  if (!areVesperSoundsMuted() && !state.night) window.VesperSounds.play(kind, how);
  if (hasTauri && state.usingPad && vibrations !== false && !state.night) {
    invokeBackend('pad_haptic', { kind: HAPTIC_OF[kind] || kind }).catch(() => {});
  }
}

// Ce qui est choisi à l'écran : si rien ne change, rien ne sonne
function focusSignature() {
  const { settings: st, quickMenu: qm, launchModeModal: launch, confirmModal: confirm, libraryModal: library } = state;
  return JSON.stringify([
    [state.screen, state.zone, state.headerIndex, state.homeRowId, state.selectedIndex, state.activeFilter, state.mediaApps.index],
    state.arrange && state.arrange.moves,
    [qm.open, qm.page, qm.zone, qm.index],
    [st.mode, st.page, st.category, st.row, st.zone, st.playerFocus, st.picker && [st.picker.kind, st.picker.index]],
    [launch.open, launch.focusIndex, confirm.open, confirm.focusIndex],
    [library.open, library.tab, library.focusIndex],
    [state.setupOpen, state.setupStep, state.setupFocusIndex],
    [state.year && state.year.index, state.who],
    [state.gameHub.open, state.gameHub.gameId, state.gameHub.focusIndex, state.gameHub.picker && state.gameHub.picker.index],
    [state.filterDrawer.open, state.filterDrawer.focusIndex, state.filterDrawer.picker && state.filterDrawer.picker.index],
    state.launching && state.launching.focus,
    state.tvCheck && state.tvCheck.focus,
    state.emptyFocus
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
  rt: 'tab',
  l3: 'confirm',
  r3: 'confirm'
};

// D'où vient le son : il suit le sens du déplacement
const HOW = {
  left: { pan: -0.3 },
  right: { pan: 0.3 },
  up: { pitch: 1.06 },
  down: { pitch: 0.944 },
  lb: { pan: -0.4, pitch: 0.944 },
  lt: { pan: -0.4, pitch: 0.944 },
  rb: { pan: 0.4, pitch: 1.06 },
  rt: { pan: 0.4, pitch: 1.06 }
};

/** Sons qui ne viennent pas d'un bouton : arrivée sur la télé, notification */
export function playSound(kind) {
  if (!areVesperSoundsMuted() && !state.night) window.VesperSounds.play(kind);
}

// Ailleurs, gauche et droite règlent aussi des valeurs : ce n'est pas un bord
const onGames = () =>
  !['settings-open', 'hub-open'].some((c) => document.body.classList.contains(c)) &&
  ![state.quickMenu, state.launchModeModal, state.confirmModal, state.libraryModal].some((m) => m.open) &&
  !state.setupOpen &&
  !state.year &&
  !state.who &&
  !state.launching;

export function withFeedback(action, run) {
  const before = focusSignature();
  const typing = window.VesperKeyboard.isOpen();
  const menu = state.quickMenu.open;
  const launching = state.launching;
  run();
  if (isHolding()) return; // rien n'a encore été fait : le son viendra au relâchement
  if (state.launching && !launching) feedback('launch');
  else if (state.quickMenu.open !== menu && action !== 'confirm') feedback(menu ? 'close' : 'open');
  else if (action === 'confirm' || typing || focusSignature() !== before) feedback(FEEDBACK_OF[action] || 'move', HOW[action]);
  else if (['left', 'right', 'up', 'down'].includes(action) && onGames()) {
    feedback('limit', HOW[action]);
    nudgeCursor(action);
  }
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
  const time = `${String(now.getHours()).padStart(2, '0')}:${String(now.getMinutes()).padStart(2, '0')}`;
  document.getElementById('clock').textContent = time;
  document.getElementById('restClock').textContent = time;
}

// À la manette, le pointeur de la souris n'a rien à faire sur la télé : il revient dès qu'elle bouge
export function hidePointer(hidden) {
  document.documentElement.classList.toggle('no-pointer', hidden);
}

// Une console ne raconte pas ce qui se passe comme prévu : seul le reste est dit. Tout est dans les journaux
const ROUTINE = [
  /^Bureau (sauvegardé|restauré)/,
  /^Le bureau est déjà en place$/,
  / allumée(, écrans du bureau éteints)?$/,
  /^\d+×\d+ à \d+ Hz$/,
  /^HDR (dés)?activé$/,
  /^Son : /,
  / fermé — retour à l’accueil Télé$/
];

export function tellUnexpected(actions) {
  const said = (actions || []).filter((text) => !ROUTINE.some((usual) => usual.test(text)));
  if (said.length) showToast(said.join(' · '), false, { kind: 'tv' });
}

export function refreshGlyphs() {
  window.VesperGlyphs.swapped = prefs.swap_confirm;
  window.VesperGlyphs.applyAll(state.globalProfile.button_style, state.detectedPadBrand, state.usingPad, {
    enter: t('padhelp.key.enter'),
    escape: t('padhelp.key.escape'),
    del: t('padhelp.key.delete'),
    arrows: t('padhelp.key.arrows'),
    pgup: t('padhelp.key.pgup'),
    pgdn: t('padhelp.key.pgdn')
  });
  const quickBtn = document.getElementById('btnQuickMenu');
  if (quickBtn) {
    quickBtn.title = state.usingPad
      ? `${t('header.quick_menu_title')} (${padLabels().guide})`
      : t('header.quick_menu_title');
  }
}

export function setUsingPad(next) {
  const value = Boolean(next);
  if (state.usingPad === value) return;
  state.usingPad = value;
  refreshGlyphs();
  if (typeof window !== 'undefined' && typeof window.dispatchEvent === 'function') {
    window.dispatchEvent(new window.Event('vesper-device'));
  }
}
