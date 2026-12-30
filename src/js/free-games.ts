/* Jeux offerts (free_games.rs) : des jeux payants qu'Epic Games et Steam donnent quelques jours. Un cadeau en haut de
   l'écran tant qu'il en reste à prendre ; il ouvre leur liste. On les récupère sur la page de la boutique : Steam
   interdit à un programme de le faire à la place du joueur */
import { isCalm } from './arrivals.js';
import { invokeBackend } from './backend.js';
import { padHintsHtml } from './controller-help.js';
import { refreshGlyphs, showToast } from './feedback.js';
import { escapeHtml, formatTime } from './format.js';
import { plainName } from './game-pass.js';
import { compareText, isEmulated } from './games.js';
import { fallbackHue, renderStage } from './home.js';
import { getIntlLocale, t } from './i18n.js';
import { loadOwnedGames, whenOwnedKnown } from './owned.js';
import { keepInPage } from './page-store.js';
import { pointerHelpText } from './quick-menu.js';
import { hasTauri, state } from './state.js';
import type { FreeGame, OwnedGame } from './backend-types.js';
import type { Game } from './types.js';

const NOTES_KEY = 'vesper.gifts.told';
const STORES: Record<string, string> = { epic: 'Epic Games', steam: 'Steam' };
/** Cadeaux dont on se souvient */
const KEPT = 60;
const LOOK_AGAIN_MS = 2000;
/** Le temps de récupérer un jeu et de revenir */
const CLAIM_MS = 3600000;
const DAY_MS = 86400000;

const giftsShown = () => state.globalProfile.show_free_games !== false;

const left = ({ until }: FreeGame) => (until === null ? Infinity : until * 1000 - Date.now());
const isLast = (gift: FreeGame) => left(gift) <= DAY_MS;
const storeName = ({ store }: FreeGame) => STORES[store] || store;

/* Ce qu'on retient de chaque cadeau */

interface GiftNote {
  key: string;
  /** Quand le joueur l'a su */
  at: number;
  /** Son dernier jour a été rappelé */
  last?: boolean;
  /** Le joueur dit l'avoir : le lanceur d'Epic ne l'apprend qu'à son prochain démarrage */
  mine?: boolean;
}

// Offert de nouveau l'an prochain, un jeu a une autre date de fin
const keyOf = ({ id, until }: FreeGame) => `${id}|${until ?? ''}`;

function readNotes(): GiftNote[] {
  try {
    const list = JSON.parse(localStorage.getItem(NOTES_KEY)!);
    return Array.isArray(list) ? list.filter((note) => note && typeof note.key === 'string') : [];
  } catch (_) {
    return [];
  }
}

const noteOf = (gift: FreeGame) => readNotes().find((note) => note.key === keyOf(gift));

/** Une boutique muette ne doit pas faire oublier : les cadeaux qui ne sont plus là restent un moment */
function note(gifts: FreeGame[], change: Partial<GiftNote> = {}) {
  const before = readNotes();
  const keys = gifts.map(keyOf);
  const changed = keys.map((key) => ({ at: Date.now(), ...before.find((n) => n.key === key), ...change, key }));
  keepInPage(NOTES_KEY, JSON.stringify([...changed, ...before.filter((n) => !keys.includes(n.key))].slice(0, KEPT)));
}

/* Les cadeaux */

let known: { from: FreeGame[] | null; games: Game[] | null; owned: OwnedGame[] | null; list: FreeGame[] } = { from: null, games: null, owned: null, list: [] };

/** Ceux qui ne sont pas déjà à soi, le premier fini d'abord */
function notOwned() {
  const { freeGames: from, games, ownedGames: owned } = state;
  if (known.from !== from || known.games !== games || known.owned !== owned) {
    const names = new Set([...games.filter((g) => !isEmulated(g)), ...owned].map((g) => plainName(g.title)));
    const ids = new Set(owned.map((g) => g.id));
    const list = from
      .filter((gift) => !ids.has(gift.id) && !names.has(plainName(gift.title)))
      .sort((a, b) => (a.until ?? Infinity) - (b.until ?? Infinity) || compareText(a.title, b.title));
    known = { from, games, owned, list };
  }
  return known.list;
}

/** Ce qu'il reste à prendre en ce moment */
export function getGifts(): FreeGame[] {
  if (!giftsShown() || !state.freeGames.length) return [];
  const taken = new Set(readNotes().filter((n) => n.mine).map((n) => n.key));
  return notOwned().filter((gift) => left(gift) > 0 && !taken.has(keyOf(gift)));
}

/** « jusqu’à 17:00 », « jusqu’à demain, 17:00 », puis la date */
function untilText({ until }: FreeGame) {
  if (until === null) return '';
  const end = new Date(until * 1000);
  const days = Math.round((new Date(end).setHours(0, 0, 0, 0) - new Date().setHours(0, 0, 0, 0)) / DAY_MS);
  if (days <= 0) return t('gifts.until_today', { time: formatTime(end) });
  if (days === 1) return t('gifts.until_tomorrow', { time: formatTime(end) });
  const locale = getIntlLocale();
  const date = end.toLocaleDateString(locale, { day: 'numeric', month: 'long' });
  return t('gifts.until', { date: locale.startsWith('fr') ? date.replace(/^1 /, '1er ') : date });
}

const giftLine = (gift: FreeGame) => [storeName(gift), untilText(gift)].filter(Boolean).join(' · ');

/** Le bouton de l'en-tête : là seulement s'il reste un cadeau, orange quand l'un d'eux finit bientôt */
export function renderGiftButton() {
  const btn = document.getElementById('btnGifts') as HTMLButtonElement;
  const gifts = getGifts();
  btn.hidden = !gifts.length;
  btn.classList.toggle('is-last', gifts.some(isLast));
  btn.querySelector<HTMLElement>('.count-badge')!.textContent = String(gifts.length);
  btn.title = t('gifts.count', { count: gifts.length });
  btn.setAttribute('aria-label', btn.title);
}

/* Leur liste, sous l'en-tête */

const panel = () => document.getElementById('giftPanel')!;

export function openGifts() {
  const gifts = getGifts();
  if (!gifts.length) {
    showToast(t('gifts.none'));
    return;
  }
  // Vus ici, ils n'ont plus à être annoncés, ni leur dernier jour rappelé
  note(gifts.filter((gift) => !isLast(gift)));
  note(gifts.filter(isLast), { last: true });
  state.gifts = { index: 0, id: gifts[0].id };
  renderGifts();
  panel().querySelector('.gift-list')!.scrollTop = 0;
}

export function closeGifts() {
  if (!state.gifts) return;
  state.gifts = null;
  panel().classList.remove('open');
}

function rowHtml(gift: FreeGame, index: number) {
  const cover = gift.cover
    ? `<img src="${escapeHtml(gift.cover)}" alt="" decoding="async" />`
    : '';
  return `<button type="button" class="gift-row" data-gift="${index}" tabindex="-1">
      <span class="gift-cover" style="--poster-hue:${fallbackHue(gift.title)}">${cover}</span>
      <span class="gift-text">
        <strong>${escapeHtml(gift.title)}</strong>
        <small class="${isLast(gift) ? 'is-last' : ''}">${escapeHtml(giftLine(gift))}</small>
        <span class="gift-get"><span class="pad-glyph" data-pad-btn="confirm"></span>${escapeHtml(t('gifts.get'))}</span>
      </span>
    </button>`;
}

/** Ouverte, la liste suit ce qui arrive : le même jeu reste choisi, et elle se ferme avec le dernier */
export function renderGifts() {
  if (!state.gifts) return;
  const gifts = getGifts();
  if (!gifts.length) {
    closeGifts();
    return;
  }
  const same = gifts.findIndex((gift) => gift.id === state.gifts!.id);
  const el = panel();
  const html = `<h2>${escapeHtml(t('gifts.title'))}</h2>
    <div class="gift-list">${gifts.map(rowHtml).join('')}</div>
    <footer>${padHintsHtml([['west', escapeHtml(t('gifts.have'))], ['cancel', escapeHtml(t('common.close'))]])}</footer>`;
  if (el.dataset.shown !== html) {
    const top = el.querySelector('.gift-list')?.scrollTop || 0;
    el.dataset.shown = html;
    el.querySelector('.gift-box')!.innerHTML = html;
    el.querySelector('.gift-list')!.scrollTop = top;
    el.querySelectorAll('img').forEach((img) => (img.onerror = () => img.remove()));
    refreshGlyphs();
  }
  el.classList.add('open');
  choose(same >= 0 ? same : Math.min(state.gifts.index, gifts.length - 1), gifts);
}

function choose(index: number, gifts = getGifts()) {
  state.gifts = { index, id: gifts[index].id };
  panel().querySelectorAll<HTMLElement>('.gift-row').forEach((row, i) => {
    row.classList.toggle('focused-row', i === index);
    if (i === index && row.scrollIntoView) row.scrollIntoView({ block: 'nearest' });
  });
}

export function giftsAction(action: string) {
  const gifts = getGifts();
  const gift = gifts.find((one) => one.id === state.gifts!.id);
  if (action === 'cancel') closeGifts();
  else if (action === 'create' && state.pendingUndo && Date.now() < state.pendingUndo.expires) state.pendingUndo.run();
  // Fini pendant qu'on le regardait
  else if (!gift) renderStage();
  else if (action === 'up' || action === 'down') choose(Math.max(0, Math.min(gifts.length - 1, gifts.indexOf(gift) + (action === 'down' ? 1 : -1))), gifts);
  else if (action === 'confirm') openGiftPage(gift);
  else if (action === 'west') markMine(gift);
}

/** À la souris : un clic choisit, un clic sur le jeu choisi ouvre sa page, un clic à côté ferme */
export function handleGiftsClick(e: MouseEvent) {
  const target = e.target as HTMLElement;
  const row = target.closest<HTMLElement>('[data-gift]');
  if (row) {
    const index = Number(row.dataset.gift);
    if (index === state.gifts?.index || target.closest('.gift-get')) giftsAction('confirm');
    else choose(index);
  } else if (!target.closest('.gift-box')) closeGifts();
}

/** Le joueur l'a : ni liste, ni rappel */
function markMine(gift: FreeGame) {
  const set = (mine: boolean) => {
    note([gift], { mine });
    renderStage();
  };
  set(true);
  showToast(t('gifts.hidden', { title: gift.title }), false, { actionLabel: t('common.cancel'), onAction: () => set(false) });
}

/* Une notification par cadeau, une seule fois, puis une le dernier jour s'il n'est toujours pas pris */

const toTell = () => getGifts().filter((gift) => !noteOf(gift));

/** Annoncé à moins d'un jour de sa fin, le rappel redirait la même chose */
const toRemind = () =>
  getGifts().filter((gift) => {
    const told = noteOf(gift);
    return told && !told.last && isLast(gift) && gift.until! * 1000 - told.at > DAY_MS && Date.now() - told.at > DAY_MS / 2;
  });

function tell(gifts: FreeGame[], one: string, many: string) {
  const [first] = gifts;
  const alone = gifts.length === 1;
  const title = alone ? t(one, { title: first.title }) : t(many, { count: gifts.length });
  const body = alone ? giftLine(first) : gifts.map((g) => g.title).join(', ');
  showToast(`${title}. ${body}`, false, {
    news: true,
    kind: 'gift',
    title,
    body,
    ...(alone && { thumb: first.cover }),
    actionLabel: t('quick.card.see'),
    onAction: openGifts
  });
}

/** Vrai si le moment était bon, qu'il y ait eu quelque chose à dire ou non. Les deux à la fois : le rappel attend la prochaine lecture */
export function tellGifts() {
  if (!isCalm()) return false;
  const fresh = toTell();
  const late = toRemind();
  if (fresh.length) {
    note(fresh);
    tell(fresh, 'gifts.alert_one', 'gifts.alert_many');
  } else if (late.length) {
    note(late, { last: true });
    tell(late, 'gifts.last_one', 'gifts.last_many');
  }
  return true;
}

let timer: ReturnType<typeof setTimeout> | null = null;

function tellWhenCalm() {
  if (timer) clearTimeout(timer);
  timer = null;
  if ((!toTell().length && !toRemind().length) || tellGifts()) return;
  timer = setTimeout(tellWhenCalm, LOOK_AGAIN_MS);
  if (typeof timer.unref === 'function') timer.unref();
}

let lastLoad = 0;

/** `loud` : l'utilisateur vient de le demander, le résultat se dit */
export async function loadFreeGames(loud = false) {
  if (!hasTauri) return;
  const load = ++lastLoad;
  if (!giftsShown()) {
    state.freeGames = [];
    renderStage();
    return;
  }
  try {
    const games = await invokeBackend('free_games');
    // Sans la liste des jeux déjà à soi, on annoncerait un jeu qu'on a
    await whenOwnedKnown();
    if (load !== lastLoad || !giftsShown()) return;
    state.freeGames = games || [];
    renderStage();
    if (!loud) tellWhenCalm();
    else if (!getGifts().length) showToast(t('gifts.none'));
  } catch (err) {
    if (loud && load === lastLoad) showToast(String(err), true); // sinon la liste d'avant reste
  }
}

let claimedAt = 0;

/** Le jeu se récupère sur sa page, qui passe devant Vesper. La liste reste ouverte pour le retour */
async function openGiftPage(gift: FreeGame) {
  const withPad = state.usingPad;
  try {
    await invokeBackend('open_free_game_page', { gameId: gift.id, withPad });
    claimedAt = Date.now();
    const body = t('gifts.opening', { help: withPad ? pointerHelpText() : '' }).trim();
    showToast(`${gift.title}. ${body}`, false, { kind: 'info', title: gift.title, body });
  } catch (err) {
    showToast(String(err), true);
  }
}

/** Retour sur Vesper, peut-être avec le jeu */
export function checkClaimed() {
  if (claimedAt && Date.now() - claimedAt < CLAIM_MS) loadOwnedGames();
}
