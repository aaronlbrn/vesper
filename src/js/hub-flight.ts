/* Le logo voyage entre l'accueil et la Fiche : l'image reste, rien ne se croise. Seuls transform et opacity bougent */
import { getVisibleItems } from './games.js';
import { prefersReducedMotion } from './prefs.js';
import { state } from './state.js';
import { boxOf } from './tv-margin.js';
import type { Game } from './types.js';

const EASE = 'cubic-bezier(0.3, 0.9, 0.25, 1)';
const OPEN_MS = 360;
const CLOSE_MS = 320;
const EXIT_MS = 120;
const BACKDROP_MS = 240;

interface Box {
  left: number;
  top: number;
  width: number;
  height: number;
  right: number;
  bottom: number;
}

export interface PreparedOpenFlight {
  homeLogo: HTMLElement;
  fromRect: Box;
  hasLogo: boolean;
  stageOpacity: number;
  backdropOpacity: number;
}

interface HubFlight {
  moves: Animation[];
  homeLogo: HTMLElement;
  hubLogo: HTMLElement;
}

let active: HubFlight | null = null;

function homeShows(gameId: string) {
  if (state.screen !== 'home') return false;
  if (state.settings.mode || state.quickMenu.open || state.launching) return false;
  if (document.querySelector('#restScreen.visible, #galaxy.open, #yearReview.open')) return false;
  const chosen = getVisibleItems()[state.selectedIndex];
  if (!chosen || chosen.kind !== 'game') return false;
  return [chosen.game, ...(chosen.game.versions || [])].some((g) => g.id === gameId);
}

function homeLogoEl(hasLogo: boolean) {
  const el = document.getElementById(hasLogo ? 'heroLogo' : 'heroTitle');
  return el && !el.hidden ? el : null;
}

function hubLogoEl(hub: HTMLElement, hasLogo: boolean) {
  return hub.querySelector<HTMLElement>(hasLogo ? '.hub-logo' : '.hub-title');
}

function opacityOf(el: Element | null, fallback: number) {
  if (!el) return fallback;
  const val = parseFloat(window.getComputedStyle(el).opacity);
  return Number.isNaN(val) ? fallback : val;
}

const cleanNum = (n: number, digits = 2) => Number(n.toFixed(digits));

/** Décalage et taille pour amener `rest` (posé à sa place) sur `target`, ancré en bas à gauche */
function transformBetween(rest: Box, target: Box, targetEl: HTMLElement, restEl: HTMLElement, isLogo: boolean) {
  const dx = cleanNum(target.left - rest.left, 1);
  const dy = cleanNum(target.bottom - rest.bottom, 1);
  let scale = 1;
  if (isLogo) {
    scale = target.width / rest.width;
  } else {
    const a = parseFloat(window.getComputedStyle(targetEl).fontSize);
    const b = parseFloat(window.getComputedStyle(restEl).fontSize);
    if (a > 0 && b > 0) scale = a / b;
  }
  return `translate(${dx}px, ${dy}px) scale(${cleanNum(scale, 4)})`;
}

export function stopHubFlight() {
  const prev = active;
  active = null;
  if (prev) {
    prev.moves.forEach((move) => move.cancel());
    prev.homeLogo.classList.remove('logo-in-flight');
    prev.hubLogo.style.removeProperty('transform-origin');
  }
  document.body.classList.remove('hub-flight');
}

/** Mesure le logo de l'accueil avant que la Fiche ne s'ouvre. Null : transition habituelle */
export function prepareOpenFlight(game: Game): PreparedOpenFlight | null {
  if (prefersReducedMotion() || state.gameHub.open || !homeShows(game.id)) {
    stopHubFlight();
    return null;
  }
  const hasLogo = Boolean(game.logo_data_url);
  const homeLogo = homeLogoEl(hasLogo);
  if (!homeLogo) {
    stopHubFlight();
    return null;
  }
  const stage = document.querySelector<HTMLElement>('.tv-stage');
  const backdrop = document.querySelector<HTMLElement>('#gameHub .hub-backdrop');
  const midRect = active ? boxOf(active.hubLogo) : null;
  const stageOpacity = active ? opacityOf(stage, 1) : 1;
  const backdropOpacity = active ? opacityOf(backdrop, 0) : 0;
  stopHubFlight();

  const fromRect = midRect && midRect.width > 0 && midRect.height > 0 ? midRect : boxOf(homeLogo);
  if (!fromRect.width || !fromRect.height) return null;

  document.body.classList.add('hub-flight');
  return { homeLogo, fromRect, hasLogo, stageOpacity, backdropOpacity };
}

/** Fait voyager le logo jusqu'à la Fiche : l'accueil part d'abord, la Fiche suit */
export function runOpenFlight(prepared: PreparedOpenFlight) {
  const hub = document.getElementById('gameHub');
  const stage = document.querySelector<HTMLElement>('.tv-stage');
  const backdrop = hub?.querySelector<HTMLElement>('.hub-backdrop');
  const hubLogo = hub && hubLogoEl(hub, prepared.hasLogo);
  const toRect = hubLogo && boxOf(hubLogo);
  if (!hub || !stage || !backdrop || !hubLogo || !toRect || !toRect.width || !toRect.height) {
    document.body.classList.remove('hub-flight');
    return;
  }

  prepared.homeLogo.classList.add('logo-in-flight');
  hubLogo.style.transformOrigin = '0 100%';
  const from = transformBetween(toRect, prepared.fromRect, prepared.homeLogo, hubLogo, prepared.hasLogo);
  const parts = hub.querySelectorAll<HTMLElement>('.hub-hero > :not(.hub-title), .hub-play, .hub-about, .hub-foot');
  const cursor = document.getElementById('cursor');

  const moves: Animation[] = [
    hubLogo.animate([{ transform: from }, { transform: 'none' }], { duration: OPEN_MS, easing: EASE }),
    stage.animate(
      [
        { opacity: prepared.stageOpacity, transform: 'none' },
        { opacity: 0, transform: 'translateY(-1.2rem)' }
      ],
      { duration: EXIT_MS, easing: 'ease-out' }
    ),
    backdrop.animate([{ opacity: prepared.backdropOpacity }, { opacity: 1 }], { duration: BACKDROP_MS, easing: 'ease-out' }),
    ...Array.from(parts, (el) =>
      el.animate(
        [
          { opacity: 0, transform: 'translateY(1.4rem)' },
          { opacity: 1, transform: 'none' }
        ],
        { delay: 110, duration: OPEN_MS - 110, easing: EASE, fill: 'backwards' }
      )
    ),
    ...(cursor ? [cursor.animate([{ opacity: 0, offset: 0 }, { opacity: 0, offset: 0.65 }, { opacity: 1 }], { duration: OPEN_MS })] : [])
  ];

  const mine: HubFlight = { moves, homeLogo: prepared.homeLogo, hubLogo };
  active = mine;
  const land = () => {
    if (active !== mine) return;
    active = null;
    prepared.homeLogo.classList.remove('logo-in-flight');
    hubLogo.style.removeProperty('transform-origin');
    document.body.classList.remove('hub-flight');
  };
  Promise.allSettled(moves.map((move) => move.finished)).then(land);
}

/** Retour à l'accueil : le logo reprend sa place, la Fiche part avant que l'accueil ne revienne */
export function flyCloseHub(hub: HTMLElement, gameId: string, clear: () => void): boolean {
  const shell = hub.querySelector<HTMLElement>('.hub-shell');
  if (hub.classList.contains('is-scrolled') || (shell && shell.scrollTop >= 4) || !homeShows(gameId)) return false;

  const hasLogo = Boolean(hub.querySelector('.hub-logo'));
  const hubLogo = hubLogoEl(hub, hasLogo);
  const homeLogo = homeLogoEl(hasLogo);
  const stage = document.querySelector<HTMLElement>('.tv-stage');
  const backdrop = hub.querySelector<HTMLElement>('.hub-backdrop');
  if (!hubLogo || !homeLogo || !stage || !backdrop) return false;

  const wasFlying = Boolean(active);
  const startRect = wasFlying ? boxOf(hubLogo) : null;
  const backdropOpacity = opacityOf(backdrop, 1);
  const stageOpacity = opacityOf(stage, 0);
  const parts = Array.from(hub.querySelectorAll<HTMLElement>('.hub-hero > :not(.hub-title), .hub-play, .hub-about, .hub-foot'));
  const partOpacities = parts.map((el) => opacityOf(el, 1));

  stopHubFlight();
  document.body.classList.add('hub-flight');
  document.body.classList.remove('hub-open');

  const restRect = boxOf(hubLogo);
  const homeRect = boxOf(homeLogo);
  if (!restRect.width || !restRect.height || !homeRect.width || !homeRect.height) {
    document.body.classList.remove('hub-flight');
    return false;
  }

  homeLogo.classList.add('logo-in-flight');
  hubLogo.style.transformOrigin = '0 100%';
  const from =
    startRect && startRect.width > 0 && startRect.height > 0 ? transformBetween(restRect, startRect, hubLogo, hubLogo, hasLogo) : 'none';
  const to = transformBetween(restRect, homeRect, homeLogo, hubLogo, hasLogo);
  const cursor = document.getElementById('cursor');

  const moves: Animation[] = [
    hubLogo.animate([{ transform: from }, { transform: to }], { duration: CLOSE_MS, easing: EASE, fill: 'forwards' }),
    backdrop.animate([{ opacity: backdropOpacity }, { opacity: 0 }], { duration: BACKDROP_MS, easing: 'ease-out', fill: 'forwards' }),
    ...parts.map((el, i) =>
      el.animate(
        [
          { opacity: partOpacities[i], transform: 'none' },
          { opacity: 0, transform: 'translateY(1rem)' }
        ],
        { duration: 110, easing: 'ease-in', fill: 'forwards' }
      )
    ),
    stage.animate(
      [
        { opacity: stageOpacity, transform: 'translateY(-1rem)' },
        { opacity: 1, transform: 'none' }
      ],
      { delay: 100, duration: CLOSE_MS - 100, easing: EASE, fill: 'backwards' }
    ),
    ...(cursor ? [cursor.animate([{ opacity: 0, offset: 0 }, { opacity: 0, offset: 0.65 }, { opacity: 1 }], { duration: CLOSE_MS })] : [])
  ];

  const mine: HubFlight = { moves, homeLogo, hubLogo };
  active = mine;
  const land = () => {
    if (active !== mine) return;
    active = null;
    homeLogo.classList.remove('logo-in-flight');
    hubLogo.style.removeProperty('transform-origin');
    document.body.classList.remove('hub-flight');
    clear();
  };
  Promise.allSettled(moves.map((move) => move.finished)).then(land);
  return true;
}
