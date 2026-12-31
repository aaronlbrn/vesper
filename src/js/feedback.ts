/* Messages, sons, vibrations, horloge et icônes de la manette */
import { isHolding } from './arrange.js';
import { invokeBackend, logError } from './backend.js';
import { padLabels } from './controller-help.js';
import { cursorTarget, nudgeCursor, pulsePress } from './cursor.js';
import { renderHeader } from './header.js';
import { capitalize, formatTime } from './format.js';
import { t } from './i18n.js';
import { isAllowed, keepNotification } from './notif-log.js';
import { pushNotification, translated } from './notifications.js';
import { plainError } from './plain-error.js';
import { prefs, prefersReducedMotion } from './prefs.js';
import { hasTauri, state } from './state.js';
import { areVesperSoundsMuted } from './theme.js';
import { boxOf } from './tv-margin.js';
import type { NotificationLike, QuickMenuState, SoundHow, ToastExtra } from './types.js';

type ToastOptions = ToastExtra & { news?: boolean };
type QuickMenuWithShowAll = QuickMenuState & { showAll?: boolean };

// Accessibilité : des messages qui restent plus longtemps
const linger = (ms: number) => (ms * (state.globalProfile.message_scale || 100)) / 100;

function computeToastDuration(msg: string | null | undefined, isError: boolean | undefined) {
  return Math.min(10000, Math.max(isError ? 6200 : 3800, 2200 + String(msg || '').length * 55));
}

/** Ce que lit le joueur. Un détail technique part au journal */
function readable(raw: unknown) {
  const { text, detail } = plainError(raw);
  if (detail !== null) logError(`Affiché « ${text} » : ${detail}`);
  return text;
}

/* Place des notifications */

const NOTIF_GAP = 0.7; // rem
let place: { x: number; y: number } | null = null; // { x, y } des notifications affichées

/** Sous l'en-tête, à droite. Si elle couvrirait ce qui est choisi : à sa gauche, sinon dessous */
function placeNotifications() {
  const stack = document.getElementById('notifStack');
  if (!stack || !stack.children.length) return;
  const gap = NOTIF_GAP * parseFloat(getComputedStyle(document.documentElement).fontSize) || 0;
  const head = boxOf(
    document.querySelector<HTMLElement>('.quick-menu.open .quick-status, body.settings-open #settingsStatus') ||
      document.getElementById('tvHeader')!
  );
  const width = Math.max(...[...stack.children].map((card) => (card as HTMLElement).offsetWidth));
  const home = { x: 0, y: head.bottom + gap };
  const right = stack.offsetLeft + stack.offsetWidth;
  const { el } = cursorTarget();
  const chosen = el && boxOf(el);
  const covers = ({ x, y }: { x: number; y: number }) =>
    Boolean(
      chosen &&
      right + x > chosen.left - gap &&
      right + x - width < chosen.right + gap &&
      y < chosen.bottom + gap &&
      y + stack.offsetHeight > chosen.top - gap
    );
  const isOnScreen = ({ x, y }: { x: number; y: number }) => right + x - width > gap && y + stack.offsetHeight < window.innerHeight - gap;
  // Une ligne large (Réglages) laisse la place dessous ; une jaquette, sur sa gauche
  const beside = chosen && { x: chosen.left - 2 * gap - right, y: home.y };
  const below = chosen && { x: 0, y: chosen.bottom + 2 * gap };
  const wide = chosen && chosen.width > window.innerWidth * 0.45;
  const places = [place, home, ...(wide ? [below, beside] : [beside, below])];
  // Elle glisse seulement si elle était déjà là
  stack.classList.toggle('moving', Boolean(place) && !prefersReducedMotion());
  place = places.find((spot): spot is { x: number; y: number } => Boolean(spot && isOnScreen(spot) && !covers(spot))) || home;
  stack.style.translate = `${Math.round(place.x)}px ${Math.round(place.y)}px`;
}

const SETTLE_MS = 260; // le temps que la rangée défile
let settling: ReturnType<typeof setTimeout> | null = null;

function settleNotifications() {
  const stack = document.getElementById('notifStack');
  if (!stack || !stack.children.length) return;
  if (settling) clearTimeout(settling);
  settling = setTimeout(placeNotifications, SETTLE_MS);
  if (typeof settling.unref === 'function') settling.unref();
}

function display(notif: NotificationLike) {
  const stack = document.getElementById('notifStack');
  if (!stack) return null;
  if (!stack.children.length) place = null;
  const card = pushNotification(stack, notif);
  placeNotifications();
  return card;
}

export function showNotification(message: NotificationLike | null) {
  if (!message) return;
  const notif = { ...translated(message) };
  if (!notif.title) return;
  const isError = notif.kind === 'error';
  if (isError) {
    notif.title = readable(notif.title);
    if (notif.body) notif.body = readable(notif.body);
  }
  const allowed = isAllowed(message);
  keepNotification(notif, allowed);
  if (!allowed) return;
  const live = document.getElementById('toast');
  if (live) {
    live.textContent = notif.body ? `${notif.title} — ${notif.body}` : notif.title;
    live.classList.toggle('error', isError);
  }
  if (isError) feedback('error');
  else if (notif.kind === 'trophy') feedback('trophy');
  else {
    const sound = notif.sound && window.VesperSounds && window.VesperSounds.names.includes(notif.sound) ? notif.sound : 'notify';
    playSound(sound);
    haptic('notify');
  }
  display({
    ...notif,
    duration_ms: linger(notif.duration_ms || computeToastDuration(notif.body || notif.title, isError))
  });
}

/** Ce qu'on vient de faire se voit déjà à l'écran : seul un lecteur d'écran l'entend, rien ne s'affiche */
export function sayDone(text: string) {
  const live = document.getElementById('toast');
  live!.textContent = text;
  live!.classList.remove('error');
}

// Arrivé tout seul : une installation finie, une batterie faible. Le reste répond au joueur, et s'affiche toujours
const isNews = (kind: string, extra: ToastOptions | undefined) =>
  Boolean(extra && (extra.news || kind === 'battery' || (kind === 'update' && 'thumb' in extra)));

/** `extra.kind` choisit l'icône : sans lui, une erreur ou une simple information. `extra.news` : le joueur n'a rien demandé */
export function showToast(msg: string | null | undefined, isError?: boolean, extra?: ToastOptions) {
  const text = isError ? readable(msg) : String(msg == null ? '' : msg);
  const kind = (extra && extra.kind) || (isError ? 'error' : 'info');
  let title = (extra && extra.title) || text;
  let body = (extra && extra.body) || '';
  if (!extra || !extra.title) {
    const sep = text.indexOf(' : ');
    if (sep > 0 && sep < 42 && text.length > 48) {
      title = text.slice(0, sep);
      body = capitalize(text.slice(sep + 3));
    }
  }
  const news = isNews(kind, extra);
  const allowed = !news || isAllowed({ kind });
  // « Enregistrement… » ne vaut pas d'être gardé ; « Clip enregistré », si
  if (isError || news || (extra && extra.title)) keepNotification({ kind, title, body }, allowed);
  if (!allowed) return;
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
        return extra.onAction!();
      },
      expires: Date.now() + undoDuration,
      card: null
    };
  }
  const card = display({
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

const HAPTIC_OF: Record<string, string> = {
  tab: 'move',
  open: 'confirm',
  close: 'back',
  launch: 'launch',
  trophy: 'trophy',
  notify: 'move',
  limit: 'limit',
  favoriteOn: 'success',
  favoriteOff: 'back',
  switchOn: 'confirm',
  switchOff: 'back',
  press: 'move',
  tick: 'move',
  key: 'move',
  backspace: 'back'
};

/** Hauteur du cran de curseur (volume, luminosité, ambiance) : monte doucement de 0 % à 100 % */
export function sliderPitch(percent: number) {
  const ratio = Math.max(0, Math.min(100, Number(percent) || 0)) / 100;
  return 0.78 + ratio * 0.54;
}

let lastTickAt = 0;

/** Petit cran sonore et haptique sur les curseurs, légèrement espacé pendant un glissé à la souris */
export function sliderFeedback(percent: number, { throttleMs = 55 } = {}) {
  const now = Date.now();
  if (throttleMs > 0 && now - lastTickAt < throttleMs) return;
  lastTickAt = now;
  feedback('tick', { pitch: sliderPitch(percent) });
}

// La nuit, et pendant que la Veilleuse endort quelqu'un
const isQuiet = () => areVesperSoundsMuted() || Boolean(state.night || state.nightLight);

function haptic(kind: string) {
  if (hasTauri && state.usingPad && state.globalProfile.menu_vibrations !== false && !state.night && !state.nightLight) {
    invokeBackend('pad_haptic', { kind: HAPTIC_OF[kind] || kind }).catch(() => {});
  }
}

// Son et petite vibration des menus
export function feedback(kind: string, how?: SoundHow) {
  if (!isQuiet()) window.VesperSounds.play(kind, how);
  haptic(kind);
}

// Ce qui est choisi à l'écran : si rien ne change, rien ne sonne
function focusSignature() {
  const { settings: st, launchModeModal: launch, confirmModal: confirm, libraryModal: library } = state;
  const qm = state.quickMenu as QuickMenuWithShowAll;
  return JSON.stringify([
    [state.screen, state.zone, state.headerIndex, state.homeDock, state.homeRowId, state.selectedIndex, state.activeFilter, state.mediaApps.index, state.deals.shelf, state.deals.indexes],
    state.arrange && state.arrange.moves,
    [state.layout.hidden_media.length, state.mediaApps.showHidden, state.mediaApps.editing],
    [qm.open, qm.page, qm.zone, qm.index, qm.showAll, Boolean(qm.edit), state.layout.orders.dock, state.layout.hidden_dock, prefs.notify],
    [st.mode, st.page, st.category, st.row, st.zone, st.playerFocus, st.picker && [st.picker.kind, st.picker.index]],
    [launch.open, launch.focusIndex, confirm.open, confirm.focusIndex],
    [library.open, library.tab, library.focusIndex],
    [state.setupOpen, state.setupStep, state.setupFocusIndex],
    [state.tour.open, state.tour.step],
    [state.year && state.year.index, state.galaxy && state.galaxy.index, state.who, state.gifts, state.dealSheet && [state.dealSheet.index, state.dealSheet.prices.length], state.padTest, state.gesture && [Boolean(state.gesture.found), state.gesture.focus], state.shop && [state.shop, prefs.shape, prefs.home_look]],
    [state.gameHub.open, state.gameHub.gameId, state.gameHub.focusIndex, state.gameHub.picker && state.gameHub.picker.index],
    [state.filterDrawer.open, state.filterDrawer.focusIndex, state.filterDrawer.picker && state.filterDrawer.picker.index],
    state.launching && state.launching.focus,
    state.tvCheck && state.tvCheck.focus,
    Boolean(state.goodNight),
    state.emptyFocus
  ]);
}

const FEEDBACK_OF: Record<string, string> = {
  confirm: 'confirm',
  menu: 'confirm',
  guide: 'confirm',
  guide_hold: 'confirm',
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
const HOW: Record<string, SoundHow> = {
  left: { pan: -0.3 },
  right: { pan: 0.3 },
  up: { pitch: 1.06 },
  down: { pitch: 0.944 },
  lb: { pan: -0.4, pitch: 0.944 },
  lt: { pan: -0.4, pitch: 0.944 },
  rb: { pan: 0.4, pitch: 1.06 },
  rt: { pan: 0.4, pitch: 1.06 }
};

/** Panoramique stéréo calé sur la position horizontale réelle de l'élément choisi à l'écran */
export function spatialPan(fallback = 0, el = cursorTarget().el) {
  if (el && typeof el.getBoundingClientRect === 'function' && typeof window !== 'undefined' && window.innerWidth > 0) {
    const rect = el.getBoundingClientRect();
    if (rect && rect.width > 0) {
      const norm = (rect.left + rect.width / 2) / window.innerWidth - 0.5;
      return Math.max(-0.38, Math.min(0.38, Math.round(norm * 0.72 * 1000) / 1000));
    }
  }
  return fallback;
}

function spatialHow(action: string) {
  const base = HOW[action];
  const pan = spatialPan(base && typeof base.pan === 'number' ? base.pan : 0);
  if (!base && !pan) return undefined;
  return { ...(base || {}), pan };
}

/** Sons qui ne viennent pas d'un bouton : arrivée sur la télé, notification */
export function playSound(kind: string) {
  if (!isQuiet()) window.VesperSounds.play(kind);
}

// Ailleurs, gauche et droite règlent aussi des valeurs : ce n'est pas un bord
const onGames = () =>
  !['settings-open', 'hub-open'].some((c) => document.body.classList.contains(c)) &&
  ![state.quickMenu, state.launchModeModal, state.confirmModal, state.libraryModal].some((m) => m.open) &&
  !state.setupOpen &&
  !state.tour.open &&
  !state.year &&
  !state.who &&
  !state.gifts &&
  !state.dealSheet &&
  !state.goodNight &&
  !state.launching;

let bumpedAt = -1000;

/** Au bout, ou un bouton sans effet ici : un petit choc, et le cadre bute. Bouton maintenu : une seule fois */
export function bump(action: string) {
  claimFeedback();
  const again = state.held && performance.now() - bumpedAt < 400;
  bumpedAt = performance.now();
  if (again) return;
  feedback('limit', HOW[action]);
  nudgeCursor(action);
}

let feedbackClaimed = false;

/** Une action déclenche son propre son / retour haptique (ex. favori) : éviter le double son de `withFeedback` */
export function claimFeedback() {
  feedbackClaimed = true;
}

export function withFeedback(action: string | null | undefined, run: () => unknown) {
  const before = focusSignature();
  const typing = window.VesperKeyboard.isOpen();
  const menu = state.quickMenu.open;
  const hub = state.gameHub.open;
  feedbackClaimed = false;
  if (typing) window.VesperKeyboard.lastSound = null;
  run();
  settleNotifications();
  if (isHolding() || feedbackClaimed) return; // rien n'a encore été fait, ou l'action joue déjà son propre son
  if (state.quickMenu.open !== menu) {
    if (action === 'confirm') pulsePress();
    feedback(action === 'confirm' ? 'confirm' : menu ? 'close' : 'open');
  } else if (state.gameHub.open !== hub) feedback(hub ? 'close' : 'open');
  else if (typing) {
    const kbSound = window.VesperKeyboard.lastSound || FEEDBACK_OF[action!] || 'move';
    if (kbSound === 'key' || kbSound === 'backspace' || kbSound === 'confirm') pulsePress();
    feedback(kbSound, spatialHow(action!));
  } else if (action === 'confirm' || focusSignature() !== before) {
    if (action === 'confirm') pulsePress();
    feedback(FEEDBACK_OF[action!] || 'move', spatialHow(action!));
  } else if (['left', 'right', 'up', 'down'].includes(action!) && onGames()) bump(action!);
}

export function setBusy(message: string | null) {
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
  const recBtn = document.getElementById('btnRecoverDesktop') as HTMLButtonElement | null;
  if (recBtn) recBtn.disabled = Boolean(state.busyMessage);
  const playBtn = document.getElementById('btnPlay') as HTMLButtonElement | null;
  if (playBtn) playBtn.disabled = Boolean(state.busyMessage);
}

export function updateClock() {
  const time = formatTime(new Date());
  document.getElementById('restClock')!.textContent = time;
  // Celle de l'accueil, et la même dans la Fiche
  document.querySelectorAll('.clock').forEach((clock) => {
    clock.textContent = time;
  });
}

// À la manette, le pointeur de la souris n'a rien à faire sur la télé : il revient dès qu'elle bouge
export function hidePointer(hidden: boolean) {
  document.documentElement.classList.toggle('no-pointer', hidden);
}

// Une console ne raconte pas ce qui se passe comme prévu : le moteur le garde pour ses journaux, et n'envoie que le reste
export function tellUnexpected(actions: string[] | null | undefined) {
  if (actions?.length) showToast(actions.map(readable).join(' · '), false, { kind: 'tv' });
}

export function refreshGlyphs() {
  document.documentElement.classList.toggle('with-pad', state.usingPad);
  window.VesperGlyphs.swapped = prefs.swap_confirm;
  window.VesperGlyphs.applyAll(state.globalProfile.button_style, state.detectedPadBrand, state.usingPad, {
    enter: t('padhelp.key.enter'),
    escape: t('padhelp.key.escape'),
    del: t('padhelp.key.delete'),
    arrows: t('padhelp.key.arrows'),
    pgup: t('padhelp.key.pgup'),
    pgdn: t('padhelp.key.pgdn')
  });
  const quickBtn = document.getElementById('btnQuickMenu') as HTMLButtonElement | null;
  if (quickBtn) {
    quickBtn.title = state.usingPad
      ? `${t('header.quick_menu_title')} (${padLabels().guide})`
      : t('header.quick_menu_title');
  }
}

export function setUsingPad(next: boolean) {
  const value = Boolean(next);
  if (state.usingPad === value) return;
  state.usingPad = value;
  refreshGlyphs();
  if (typeof window !== 'undefined' && typeof window.dispatchEvent === 'function') {
    window.dispatchEvent(new window.Event('vesper-device'));
  }
}
