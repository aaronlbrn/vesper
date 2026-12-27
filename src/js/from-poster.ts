/* On renonce au lancement : l'écran redevient la jaquette. Seuls transform et opacity bougent */
import { getVisibleItems } from './games.js';
import { railOffset } from './home.js';
import { prefersReducedMotion } from './prefs.js';
import { state } from './state.js';
import { boxOf } from './tv-margin.js';
import type { Game } from './types.js';

const EASE = 'cubic-bezier(0.3, 0.9, 0.25, 1)';
const SHRINK_MS = 340;

export interface PosterBox {
  left: number;
  top: number;
  width: number;
  height: number;
  src: string | null | undefined;
  look: string;
}

interface Flight {
  screen: HTMLElement;
  moves: Animation[];
  cover: HTMLElement;
}

let flight: Flight | null = null; // en cours

/** La jaquette de ce jeu, si c'est bien elle qu'on a sous les yeux. Null : l'écran s'ouvre simplement */
export function posterOf(game: Pick<Game, 'id'>): PosterBox | null {
  const chosen = getVisibleItems()[state.selectedIndex];
  if (!chosen || !chosen.game || ![chosen.game, ...(chosen.game.versions || [])].some((g) => g.id === game.id)) return null;
  // Une carte carrée ne montre pas la jaquette, voir cardPicture dans home.ts
  const shown = document.querySelector('#gameRail .poster.selected .poster-img');
  return posterFrom('#gameRail', (shown && shown.getAttribute('src')) || chosen.cover);
}

export function posterFrom(rail: string, src: string | null | undefined): PosterBox | null {
  const el = document.querySelector<HTMLElement>(`${rail} .poster.selected`);
  if (!el || state.quickMenu.open || state.settings.mode || prefersReducedMotion()) return null;
  const { left, top, width, height } = boxOf(el);
  if (!width) return null;
  const ahead = railOffset(el);
  return { left: left + ahead.x, top: top + ahead.y, width, height, src, look: src ? '' : window.getComputedStyle(el).background };
}

function drawCover(screen: HTMLElement, { left, top, width, height, src, look }: PosterBox) {
  const cover = document.createElement(src ? 'img' : 'div');
  cover.className = 'poster-flight';
  if (src) Object.assign(cover, { src, alt: '' });
  Object.assign(cover.style, {
    left: `${left}px`,
    top: `${top}px`,
    width: `${width}px`,
    height: `${height}px`,
    background: look,
    zIndex: window.getComputedStyle(screen).zIndex // posée juste avant l'écran : elle passe dessous
  });
  screen.before(cover);
  return cover;
}

/** L'écran, déjà fermé, s'efface pendant que la jaquette reprend sa place. `parts` : ses textes, partis les premiers */
export function shrinkTo(screen: HTMLElement, poster: PosterBox, parts: Iterable<Element>) {
  land(flight, true);
  const { left, top, width, height } = poster;
  const cover = drawCover(screen, poster);
  const scale = Math.max(window.innerWidth / width, window.innerHeight / height);
  const full = `translate(${window.innerWidth / 2 - left - width / 2}px, ${window.innerHeight / 2 - top - height / 2}px) scale(${scale})`;
  const timing = { duration: SHRINK_MS };
  // La visibilité reste tenue : un écran qui se ferme est déjà caché par sa classe
  const visible = { visibility: 'visible' };
  const cursor = document.getElementById('cursor');
  screen.classList.add('from-poster');
  const moves = [
    cover.animate([{ transform: full }, { transform: 'none' }], { ...timing, easing: EASE }),
    screen.animate([{ ...visible, opacity: 1 }, { ...visible, opacity: 0, offset: 0.55 }, { ...visible, opacity: 0 }], timing),
    ...Array.from(parts, (el) => el.animate([{ opacity: 1 }, { opacity: 0, offset: 0.35 }, { opacity: 0 }], timing)),
    // Le cadre attend que ce qu'il entoure soit là
    ...(cursor ? [cursor.animate([{ opacity: 0, offset: 0 }, { opacity: 0, offset: 0.7 }], timing)] : [])
  ];
  const mine: Flight = { screen, moves, cover };
  flight = mine;
  const landed = () => land(mine);
  Promise.all(moves.map((move) => move.finished)).then(landed, landed);
}

/** Relancé pendant ce retour : l'écran repart de ce qu'il montre encore. Null : rien n'était en vol */
export function catchFlight() {
  if (!flight) return null;
  const { opacity } = window.getComputedStyle(flight.screen);
  land(flight, true);
  return opacity;
}

function land(landing: Flight | null, cut = false) {
  if (!landing || flight !== landing) return;
  flight = null;
  if (cut) landing.moves.forEach((move) => move.cancel());
  landing.cover.remove();
  landing.screen.classList.remove('from-poster');
}
