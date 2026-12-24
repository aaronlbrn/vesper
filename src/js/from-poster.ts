/* La jaquette choisie devient l'écran (Fiche, lancement), et l'écran redevient la jaquette.
   Seuls transform et opacity bougent. Coupé en route, le vol repart d'où il en est */
import { getVisibleItems } from './games.js';
import { railOffset } from './home.js';
import { prefersReducedMotion } from './prefs.js';
import { state } from './state.js';
import { boxOf } from './tv-margin.js';
import type { Game } from './types.js';

const EASE = 'cubic-bezier(0.3, 0.9, 0.25, 1)';
const GROW_MS = 400;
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
  src: string | null | undefined;
  back: boolean;
  moves: Animation[];
  cover: HTMLElement;
  ends: (() => unknown)[];
}

let flight: Flight | null = null; // { screen, src, back, moves, cover, ends } en cours

/** La jaquette de ce jeu, si c'est bien elle qu'on a sous les yeux. Null : l'écran s'ouvre simplement */
export function posterOf(game: Pick<Game, 'id'>): PosterBox | null {
  const chosen = getVisibleItems()[state.selectedIndex];
  if (!chosen || !chosen.game || ![chosen.game, ...(chosen.game.versions || [])].some((g) => g.id === game.id)) return null;
  return posterFrom('#gameRail', chosen.cover);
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

function fly(screen: HTMLElement, poster: PosterBox, back: boolean, parts: Element[], ends: (() => unknown)[]) {
  const { left, top, width, height, src } = poster;
  if (flight && flight.screen === screen && flight.back !== back && flight.src === src) {
    Object.assign(flight, { back, ends });
    flight.moves.forEach((move) => move.reverse());
    // L'écran a pu se redessiner entre-temps : ses nouveaux textes arrivent aussi
    if (!back) parts.forEach((el) => el.animate([{ opacity: 0 }, { opacity: 1 }], GROW_MS));
    return;
  }
  land(flight, true);
  const cover = drawCover(screen, poster);
  const scale = Math.max(window.innerWidth / width, window.innerHeight / height);
  const full = `translate(${window.innerWidth / 2 - left - width / 2}px, ${window.innerHeight / 2 - top - height / 2}px) scale(${scale})`;
  const timing = { duration: back ? SHRINK_MS : GROW_MS };
  const path = [{ transform: 'none' }, { transform: full }];
  if (back) path.reverse();
  // La visibilité reste tenue : un écran qui se ferme est déjà caché par sa classe
  const visible = { visibility: 'visible' };
  const cursor = document.getElementById('cursor');
  screen.classList.add('from-poster');
  const moves = [
    cover.animate(path, { ...timing, easing: EASE }),
    screen.animate([{ ...visible, opacity: back ? 1 : 0 }, { ...visible, opacity: back ? 0 : 1, offset: 0.55 }, { ...visible, opacity: back ? 0 : 1 }], timing),
    ...parts.map((el) => el.animate(back ? [{ opacity: 1 }, { opacity: 0, offset: 0.35 }, { opacity: 0 }] : [{ opacity: 0 }, { opacity: 0, offset: 0.35 }, { opacity: 1 }], timing)),
    // Le cadre attend que ce qu'il entoure soit là
    ...(cursor ? [cursor.animate([{ opacity: 0, offset: 0 }, { opacity: 0, offset: back ? 0.7 : 0.45 }], timing)] : [])
  ];
  const mine: Flight = { screen, src, back, moves, cover, ends };
  flight = mine;
  const landed = () => land(mine);
  Promise.all(moves.map((move) => move.finished)).then(landed, landed);
}

function land(landing: Flight | null, cut = false) {
  if (!landing || flight !== landing) return;
  flight = null;
  if (cut) landing.moves.forEach((move) => move.cancel());
  landing.cover.remove();
  landing.screen.classList.remove('from-poster');
  landing.ends.forEach((end) => end());
}

/** L'écran se redessine une fois en place : ses textes ne sautent pas pendant qu'il arrive */
export function onceLanded(run: () => unknown) {
  if (flight) flight.ends.push(run);
  else run();
}

/** `parts` : les textes de l'écran, qui n'arrivent qu'une fois l'image là */
export const growFrom = (screen: HTMLElement, poster: PosterBox, parts: Element[]) => fly(screen, poster, false, parts, []);

/** L'écran s'efface pendant que la jaquette reprend sa place, puis `end` */
export const shrinkTo = (screen: HTMLElement, poster: PosterBox, parts: Element[], end: () => unknown) => fly(screen, poster, true, parts, [end]);
