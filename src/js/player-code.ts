/* Le code d'un profil : 4 chiffres, demandés dans « Qui joue ? » avant de l'ouvrir. Le moteur le garde et le vérifie (player_code.rs) */
import { invokeBackend } from './backend.js';
import { openConfirmModal } from './confirm.js';
import { padHintsHtml } from './controller-help.js';
import { refreshGlyphs, showToast, withFeedback } from './feedback.js';
import { escapeHtml, safeColor } from './format.js';
import { avatarHtml } from './header.js';
import { PROFILE_COLORS, inkOn } from './constants.js';
import { t } from './i18n.js';
import { applyPlayers, closeWho, enter, ownerName, renderWho } from './players.js';
import { renderSettings } from './settings.js';
import { OWNER, state } from './state.js';
import type { CodeAnswer } from './backend-types.js';
import type { CodePad, PlayerLooks, SettingsRow } from './types.js';

const LENGTH = 4;
const COLUMNS = 3;
const KEYS = ['1', '2', '3', '4', '5', '6', '7', '8', '9', '', '0', 'erase'];
const FIRST = KEYS.indexOf('5'); // au milieu : aucun chiffre n'est loin
const BLANK = KEYS.indexOf('');
const ZERO = KEYS.indexOf('0');
const FORGOT = KEYS.length; // sous le pavé

type Goal = CodePad['goal'];

/** Un code oublié s'en va tout seul à l'heure dite */
export const hasCode = (player: PlayerLooks | null | undefined) =>
  Boolean(player?.code?.digits && !(player.code.drops_at && player.code.drops_at * 1000 <= Date.now()));

const playerOf = (pad: CodePad) => state.players.find((p) => p.id === pad.player) || state.profile;
const isShown = (pad: CodePad) => state.who?.pad === pad;
const waitLeft = (pad: CodePad) => Math.max(0, Math.ceil((pad.waitUntil - Date.now()) / 1000));

/** Le pavé seul, sans l'écran autour : « Qui joue ? » l'ouvre en se dessinant */
export function newPad(player: string, goal: Goal = 'open'): CodePad {
  const step = goal === 'open' ? 'open' : goal === 'set' ? 'new' : 'old';
  return { player, goal, step, index: FIRST, typed: '', old: '', first: '', error: '', waitUntil: 0, busy: false };
}

export function openPad(player: string, goal: Goal = 'open') {
  const at = Math.max(0, state.players.findIndex((p) => p.id === player));
  const { index = at, over = null } = state.who || {};
  state.who = { index, pad: newPad(player, goal), power: null, over };
  renderWho();
}

/** Au choix du joueur, ou aux Réglages quand on en vient */
function leavePad(pad: CodePad) {
  if (pad.goal !== 'open') return closeWho();
  state.who!.pad = null;
  renderWho();
}

/* Les touches */

function move(pad: CodePad, action: string) {
  const { index } = pad;
  const column = index % COLUMNS;
  let to = index;
  if (index === FORGOT) to = action === 'up' ? ZERO : index;
  else if (action === 'left') to = column ? index - 1 : index;
  else if (action === 'right') to = column < COLUMNS - 1 ? index + 1 : index;
  else if (action === 'up') to = index - COLUMNS;
  else if (action === 'down') to = index + COLUMNS;
  if (to === BLANK) to = action === 'down' ? ZERO : index;
  if (to >= KEYS.length) to = pad.goal === 'open' ? FORGOT : index;
  if (to < 0 || to === index) return;
  pad.index = to;
  document.querySelectorAll<HTMLElement>('#whoScreen [data-key]').forEach((key) => key.classList.toggle('focused-row', Number(key.dataset.key) === to));
}

function erase(pad: CodePad) {
  if (!pad.typed) return;
  pad.typed = pad.typed.slice(0, -1);
  renderWho();
}

function type(pad: CodePad, digit: string) {
  if (waitLeft(pad) || pad.typed.length >= LENGTH) return;
  pad.typed += digit;
  pad.error = '';
  if (pad.typed.length === LENGTH) void submit(pad);
  if (isShown(pad)) renderWho();
}

function press(pad: CodePad, index: number) {
  pad.index = index;
  if (index === FORGOT) forgot(pad);
  else if (KEYS[index] === 'erase') erase(pad);
  else type(pad, KEYS[index]);
}

export function padAction(action: string, index?: number) {
  const pad = state.who!.pad!;
  if (pad.busy) return;
  if (action === 'confirm') press(pad, index ?? pad.index);
  else if (action === 'west') erase(pad);
  else if (action === 'cancel') leavePad(pad);
  else move(pad, action);
}

/** Les chiffres du clavier, ceux du haut sans Maj sur un clavier français. Vrai si la touche a servi */
export function padKey(e: Pick<KeyboardEvent, 'key' | 'code'>) {
  const pad = state.who?.pad;
  if (!pad) return false;
  const digit = /^(?:Digit|Numpad)(\d)$/.exec(e.code || '')?.[1] ?? /^\d$/.exec(e.key)?.[0];
  if (digit == null && e.key !== 'Backspace' && e.key !== 'Delete') return false;
  withFeedback(digit == null ? 'west' : 'confirm', () => {
    if (pad.busy) return;
    if (digit == null) erase(pad);
    else press(pad, KEYS.indexOf(digit));
  });
  return true;
}

/* Le code est tapé */

function again(pad: CodePad, step: CodePad['step'], error = '') {
  Object.assign(pad, { step, error, typed: '', index: FIRST });
}

let ticking: ReturnType<typeof setInterval> | null = null;

/** Le temps d'attente s'écrit à la place de l'erreur, seconde après seconde */
function countDown(pad: CodePad) {
  clearInterval(ticking!);
  ticking = setInterval(() => {
    if (!isShown(pad) || !waitLeft(pad)) clearInterval(ticking!);
    if (!isShown(pad)) return;
    if (!waitLeft(pad)) pad.error = '';
    const message = document.querySelector<HTMLElement>('#whoScreen .code-message');
    if (message) message.textContent = messageOf(pad);
  }, 500);
  if (typeof ticking.unref === 'function') ticking.unref();
}

function refused(pad: CodePad, { left, wait }: CodeAnswer) {
  again(pad, pad.step, t('players.code_wrong', { count: left }));
  if (!wait) return;
  pad.waitUntil = Date.now() + wait * 1000;
  countDown(pad);
}

/** Enregistre (`code` vide : retire) */
async function save(pad: CodePad, code: string) {
  const answer = await invokeBackend('set_player_code', { id: pad.player, current: pad.old, code });
  if (!answer!.open) {
    if (pad.goal !== 'remove') pad.step = 'old';
    return refused(pad, answer!);
  }
  applyPlayers(answer!.settings);
  if (!isShown(pad)) return;
  closeWho();
  if (state.settings.mode) renderSettings();
  showToast(t(code ? 'players.code_saved' : 'players.code_removed'), false, { kind: 'success' });
}

async function submit(pad: CodePad) {
  const code = pad.typed;
  if (pad.step === 'new') {
    pad.first = code;
    return again(pad, 'again');
  }
  if (pad.step === 'again' && code !== pad.first) return again(pad, 'new', t('players.code_differs'));
  pad.busy = true;
  try {
    if (pad.step === 'again') return await save(pad, code);
    if (pad.goal === 'remove') {
      pad.old = code;
      return await save(pad, '');
    }
    const answer = await invokeBackend('open_player', { id: pad.player, code });
    if (!answer!.open) return refused(pad, answer!);
    if (pad.goal === 'change') {
      pad.old = code;
      return again(pad, 'new');
    }
    // Le PC s'est rendormi entre-temps : le profil change, mais reste verrouillé
    if (!isShown(pad)) return applyPlayers(answer!.settings);
    enter(answer!.settings, answer!.kept);
  } catch (err) {
    again(pad, pad.step);
    showToast(String(err), true);
  } finally {
    pad.busy = false;
    if (isShown(pad)) renderWho();
  }
}

/* Code oublié */

function forgot(pad: CodePad) {
  if (pad.player !== OWNER) {
    pad.error = t('players.code_forgot_other', { owner: ownerName() });
    renderWho();
    return;
  }
  void askWindows(pad);
}

/** Windows demande qui est là. Sans code PIN sur ce PC, le code s'en va au bout d'un jour */
async function askWindows(pad: CodePad) {
  pad.busy = true;
  try {
    const settings = await invokeBackend('forget_player_code');
    const owner = settings!.players.find((p) => p.id === OWNER);
    if (!isShown(pad)) return applyPlayers(settings);
    if (!hasCode(owner as PlayerLooks)) {
      const opened = await invokeBackend('open_player', { id: OWNER, code: '' });
      enter(opened!.settings);
      showToast(t('players.code_removed'), false, { kind: 'success' });
      return;
    }
    state.players.find((p) => p.id === OWNER)!.code = owner!.code;
    if (owner!.code.drops_at) pad.error = dropText(owner!.code.drops_at);
  } catch (err) {
    showToast(String(err), true);
  } finally {
    pad.busy = false;
    if (isShown(pad)) renderWho();
  }
}

const dropText = (at: number) => t('players.code_drops', { hours: Math.max(1, Math.ceil((at * 1000 - Date.now()) / 3600000)) });

/* Le pavé */

const ERASE_ICON =
  '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M9 5h11v14H9l-6-7 6-7Zm3 4.5 5 5m0-5-5 5" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/></svg>';
export const LOCK_ICON =
  '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M7 11V8a5 5 0 0 1 10 0v3" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"/><rect x="5" y="11" width="14" height="9.5" rx="2.4" fill="currentColor"/></svg>';

const messageOf = (pad: CodePad) => (waitLeft(pad) ? t('players.code_wait', { seconds: waitLeft(pad) }) : pad.error);

function titleOf(pad: CodePad) {
  if (pad.step === 'new') return t('players.code_new');
  if (pad.step === 'again') return t('players.code_again');
  if (pad.step === 'old') return t('players.code_old');
  return t('players.code_of', { name: playerOf(pad).name });
}

function keyHtml(pad: CodePad, key: string, index: number) {
  if (!key) return '<span></span>';
  const look = index === pad.index ? 'focused-row' : '';
  const label = key === 'erase' ? `aria-label="${escapeHtml(t('players.code_erase'))}"` : '';
  return `<button type="button" class="code-key ${look}" data-key="${index}" tabindex="-1" ${label}>${key === 'erase' ? ERASE_ICON : key}</button>`;
}

export function padHtml(pad: CodePad) {
  const player = playerOf(pad);
  const bg = safeColor(player.color || PROFILE_COLORS[0].value);
  const message = messageOf(pad);
  const dots = Array.from({ length: LENGTH }, (_, i) => `<i class="${i < pad.typed.length ? 'on' : ''}"></i>`).join('');
  return `<div class="code-pad">
      <span class="settings-avatar" style="background:${bg};color:${inkOn(bg)}">${avatarHtml(player)}</span>
      <h1>${escapeHtml(titleOf(pad))}</h1>
      <div class="code-dots ${message && !pad.typed ? 'refused' : ''}" aria-hidden="true">${dots}</div>
      <p class="code-message" role="status">${escapeHtml(message)}</p>
      <div class="code-keys">${KEYS.map((key, i) => keyHtml(pad, key, i)).join('')}</div>
      ${pad.goal === 'open' ? `<button type="button" class="code-forgot ${pad.index === FORGOT ? 'focused-row' : ''}" data-key="${FORGOT}" tabindex="-1">${escapeHtml(t('players.code_forgot'))}</button>` : ''}
    </div>
    <footer>${padHintsHtml([
      ['confirm', t('settings.choose')],
      ['west', t('players.code_erase')],
      ['cancel', t(pad.goal === 'open' ? 'common.who_plays' : 'common.cancel')]
    ])}</footer>`;
}

/* Profil → Joueurs */

function removeOther(player: PlayerLooks) {
  openConfirmModal({
    title: t('players.code_remove_title', { name: player.name }),
    message: t('players.code_remove_message'),
    confirmLabel: t('players.code_remove'),
    onConfirm: async () => {
      try {
        applyPlayers((await invokeBackend('set_player_code', { id: player.id, current: '', code: '' }))!.settings);
        if (state.settings.mode) renderSettings();
        refreshGlyphs();
      } catch (err) {
        showToast(String(err), true);
      }
    }
  });
}

export function codeRows(): SettingsRow[] {
  const { id } = state.profile;
  const mine = id === OWNER;
  const others = mine ? state.players.filter((p) => p.id !== id && hasCode(p)) : [];
  return [
    ...(hasCode(state.profile)
      ? [
          { id: 'code-change', label: t('players.code_change'), hint: t('players.code_change_hint'), run: () => openPad(id, 'change') },
          { id: 'code-remove', label: t('players.code_remove'), run: () => openPad(id, 'remove') }
        ]
      : [
          {
            id: 'code-set',
            label: t('players.code_set'),
            hint: mine ? t('players.code_set_hint') : t('players.code_set_hint_other', { owner: ownerName() }),
            run: () => openPad(id, 'set')
          }
        ]),
    ...others.map((p) => ({ id: `code-remove-${p.id}`, label: t('players.code_remove_of', { name: p.name }), run: () => removeOther(p) }))
  ];
}
