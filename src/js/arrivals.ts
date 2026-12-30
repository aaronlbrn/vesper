/* Un jeu vient d'être installé : il prend la première place de « Continuer » sous les yeux du joueur.
   Le moteur dit lesquels sont nouveaux (stores/arrivals.rs) ; ici, on retient lesquels ont déjà eu leur entrée */
import { isBooting } from './boot.js';
import { playSound, sayDone } from './feedback.js';
import { getHomeRows, getVisibleGames, getVisibleItems, homeRowIndex } from './games.js';
import { cardAt, isMovingFast, renderStage } from './home.js';
import { homeLook, isRail } from './home-looks.js';
import { t } from './i18n.js';
import { isResting } from './idle.js';
import { keepInPage } from './page-store.js';
import { lastPlayed, lastSession } from './play-time.js';
import { prefersReducedMotion } from './prefs.js';
import { state } from './state.js';
import { openLayer } from './tab-focus.js';
import type { Game } from './types.js';
import type { LibraryPayload } from './backend-types.js';

const KEY = 'vesper.arrivals';
const LOOK_AGAIN_MS = 1000;
const NEXT_MS = 750;
/** Sa jaquette arrive juste après lui : on l'attend un peu */
const COVER_WAIT_MS = 10000;
/** Au-delà, les plus anciens prennent leur place sans se faire remarquer */
const MOST = 5;

const EASE = 'cubic-bezier(0.22, 1, 0.36, 1)';
const SLIDE_MS = 520;
const LAND_MS = 640;
const LAND_AFTER_MS = 140;

/** Ceux qui sont déjà entrés, avec la date de leur installation : réinstallé, un jeu entre de nouveau */
let welcomed: Record<string, number> | null = null;

function entered() {
  if (!welcomed) {
    try {
      welcomed = JSON.parse(localStorage.getItem(KEY)!) || {};
    } catch (_) {
      welcomed = {};
    }
  }
  return welcomed!;
}

function letIn(games: Game[]) {
  welcomed = { ...entered() };
  games.forEach((g) => (welcomed![g.id] = state.arrivals[g.id]));
  // Un jeu lancé n'est plus dans la liste du moteur : rien à retenir
  for (const id of Object.keys(welcomed)) if (!state.arrivals[id]) delete welcomed[id];
  keepInPage(KEY, JSON.stringify(welcomed));
}

/** Installé et pas encore lancé. Steam sait aussi quand on y joue sans Vesper */
export function isNew(game: Game) {
  const at = state.arrivals[game.id];
  if (!at) return false;
  const session = lastSession(game.id);
  return Math.max(session ? session.start : 0, game.store_id === 'steam' ? game.last_played_unix || 0 : 0) < at;
}

/** Son entrée n'a pas encore été vue : il n'est pas dans « Continuer » */
export const isWaiting = (game: Game) => isNew(game) && entered()[game.id] !== state.arrivals[game.id];

/** Sa date dans « Continuer » : un jeu installé compte comme si on venait d'y jouer */
export const continuedAt = (game: Game) => Math.max(lastPlayed(game), isNew(game) ? state.arrivals[game.id] : 0);

/** Le dernier installé entre en dernier : il finit premier */
const waiting = () =>
  getVisibleGames()
    .filter(isWaiting)
    .sort((a, b) => state.arrivals[a.id] - state.arrivals[b.id]);

const covers = new Map<string, { since: number; src: string | null; loaded: boolean }>();

/** Son image est prête à être dessinée, ou s'est trop fait attendre */
function hasCover(game: Game, now: number) {
  const src = game.cover_data_url || null;
  let cover = covers.get(game.id);
  if (!cover) covers.set(game.id, (cover = { since: now, src: null, loaded: false }));
  if (src && cover.src !== src) {
    cover.src = src;
    const image = new window.Image();
    image.onload = image.onerror = () => (cover.loaded = true);
    image.src = src;
  }
  return cover.loaded || now - cover.since > COVER_WAIT_MS;
}

/** Le joueur regarde ses jeux, et rien d'autre ne se passe */
export function isCalm() {
  if (state.loading !== 'ready' || isBooting() || isResting() || isMovingFast()) return false;
  if (document.hidden || !document.hasFocus() || openLayer() || state.overGame || state.busyMessage) return false;
  return !state.launching && !state.arrange && !state.batchMode && !state.tvStatus.active_game_title;
}

/** La première place est sous les yeux */
function canWelcome() {
  if (state.screen !== 'home' || !isCalm()) return false;
  const rows = getHomeRows();
  const row = rows[homeRowIndex(rows)];
  if (row && row.id !== 'recent' && (row.id !== 'main' || rows.some((r) => r.id === 'recent'))) return false;
  const look = homeLook();
  // Minimal ne montre que le jeu choisi et ses voisins
  return look === 'minimal' ? state.selectedIndex === 0 : !isRail(look) || document.getElementById('gameRail')!.scrollLeft < 8;
}

interface Place {
  x: number;
  y: number;
  width: number;
}

const placeOf = (card: HTMLElement, rail: HTMLElement): Place => ({
  x: card.offsetLeft + card.offsetWidth / 2 - rail.scrollLeft,
  y: card.offsetTop,
  width: card.offsetWidth
});

function land(el: HTMLElement) {
  if (prefersReducedMotion()) {
    el.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 240, easing: 'ease-out' });
    return;
  }
  el.classList.add('is-arriving');
  const done = () => el.classList.remove('is-arriving');
  el.animate(
    [
      { opacity: 0, translate: '0 -1.8rem', scale: 1.14 },
      { opacity: 1, offset: 0.45 },
      { opacity: 1, translate: '0 0', scale: 1 }
    ],
    { duration: LAND_MS, delay: LAND_AFTER_MS, easing: EASE, fill: 'backwards' }
  ).finished.then(() => setTimeout(done, 700), done);
}

function welcome(game: Game) {
  const rail = document.getElementById('gameRail')!;
  const before = new Map(([...rail.children] as HTMLElement[]).map((card) => [card, placeOf(card, rail)]));
  const name = document.querySelector<HTMLElement>('main.hero .hero-main')!;
  const nameFrom = name.getBoundingClientRect().left;
  letIn([game]);
  covers.delete(game.id);
  const hadContinue = getHomeRows().some((r) => r.id === 'recent');
  renderStage();
  // Un quatrième jeu : « Continuer » se sépare de « Jeux PC », et c'est elle qu'on regarde
  if (!hadContinue && state.homeRowId === 'main' && getHomeRows().some((r) => r.id === 'recent')) {
    state.homeRowId = 'recent';
    renderStage();
  }
  const index = getVisibleItems().findIndex((item) => item.game && item.game.id === game.id);
  const minimal = homeLook() === 'minimal';
  const side = [index === state.selectedIndex - 1 && 'heroPrev', index === state.selectedIndex + 1 && 'heroNext'].find(Boolean);
  const card = minimal ? side && document.getElementById(side) : cardAt(index);
  if (!card || (!minimal && before.has(card))) return;
  if (!minimal && !prefersReducedMotion()) {
    before.forEach((from, el) => {
      if (!el.isConnected) return;
      const to = placeOf(el, rail);
      const x = from.x - to.x;
      const y = from.y - to.y;
      if (!to.width || (!x && !y)) return;
      el.animate([{ translate: `${x}px ${y}px`, scale: from.width / to.width }, { translate: '0 0', scale: 1 }], { duration: SLIDE_MS, easing: EASE });
    });
  }
  // Accueil Console : le nom est au-dessus de sa jaquette, il glisse avec elle
  const nameBy = nameFrom - name.getBoundingClientRect().left;
  if (nameBy && homeLook() === 'console' && !prefersReducedMotion()) {
    name.animate([{ translate: `${nameBy}px 0` }, { translate: '0 0' }], { duration: SLIDE_MS, easing: EASE, composite: 'add' });
  }
  land(card);
  playSound('arrive');
  sayDone(t('updates.installed_toast', { title: game.title }));
}

/** Le suivant entre, si c'est le moment. Vrai s'il est entré */
export function welcomeNext(now = Date.now()) {
  const games = waiting();
  if (games.length > MOST) letIn(games.splice(0, games.length - MOST));
  if (!games.length || !hasCover(games[0], now) || !canWelcome()) return false;
  welcome(games[0]);
  return true;
}

let timer: ReturnType<typeof setTimeout> | null = null;

function watch(delay: number) {
  if (timer || !waiting().length) return;
  timer = setTimeout(() => {
    timer = null;
    watch(welcomeNext() ? NEXT_MS : LOOK_AGAIN_MS);
  }, delay);
  if (typeof timer.unref === 'function') timer.unref();
}

/** À chaque bibliothèque reçue du moteur, avant de la dessiner */
export function receiveArrivals({ arrivals }: Pick<LibraryPayload, 'arrivals'>) {
  state.arrivals = arrivals || {};
  watch(LOOK_AGAIN_MS);
}
