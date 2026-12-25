/* « Votre galaxie » : une planète par jeu terminé, de la plus ancienne à la dernière. S'ouvre depuis le profil */
import { bootStars } from './boot.js';
import { padHintsHtml } from './controller-help.js';
import { refreshGlyphs } from './feedback.js';
import { escapeHtml, formatPlayed } from './format.js';
import { openGameHub } from './game-hub.js';
import { getIntlLocale, t } from './i18n.js';
import { isResting } from './idle.js';
import { hslRgb, makePlanetPainter } from './planet-painter.js';
import { diceOf, finishedForGalaxy, planetOf, sizeOf, worldOf } from './planets.js';
import { prefersReducedMotion } from './prefs.js';
import { openPick } from './profile-home.js';
import { closeSettings } from './settings.js';
import { state } from './state.js';
import type { Planet, PlanetPainter, Skin } from './planet-painter.js';
import type { Finished } from './planets.js';
import type { PadHint } from './types.js';

// L'écran est pensé en 1600 sur 900, la planète choisie au milieu
const WIDE = 1600;
const TALL = 900;
const MIDDLE = 394;
const SEEN = 5; // planètes visibles de chaque côté
const READY = 6; // celles d'après se préparent
const KEPT = 8; // plus loin, la carte graphique les oublie
const YEARS_SHOWN = 7;
const CALM_AFTER_MS = 10000; // sans appui, une image sur deux suffit à une rotation si lente
const SLOW_FRAME_MS = 24;
const CLOSE_MS = 300;
const WHEEL_MS = 160;

interface Star extends Finished {
  planet: Planet | null;
  skin: Skin | null;
  asked: boolean;
  /** De 0 à 1 : elle paraît quand elle est prête */
  shown: number;
  size: number;
  phase: number;
  turn: number;
}

let stars: Star[] = [];
let painter: PlanetPainter | null = null;
let run = 0; // une galaxie refermée n'achève pas ce qu'elle préparait
let dressers = 0;
let frame = 0;
let camera = 0;
let opened = 0;
let lastMove = 0;
let quality = 1;
let drawnAt: { index: number; x: number; y: number; r: number }[] = [];

const el = () => document.getElementById('galaxy')!;
const unit = (v: number) => Math.max(0, Math.min(1, v));
const mix = (a: number, b: number, k: number) => a + (b - a) * k;
/** Null : aucune date, même approchée */
const yearOf = ({ at }: Pick<Finished, 'at'>) => (at ? new Date(at * 1000).getFullYear() : null);
const years = () => [...new Set(stars.map(yearOf))];

function starOf(game: Finished): Star {
  return { ...game, planet: null, skin: null, asked: false, shown: 0, size: sizeOf(game.seconds), phase: 0, turn: 0 };
}

/* Les planètes arrivent autour du choix, la plus proche d'abord */

async function dress(star: Star, mine: number) {
  star.asked = true;
  const planet = planetOf(await worldOf(star), star.ring);
  if (!planet || !painter || mine !== run) return;
  const roll = diceOf(planet.seed + 1);
  Object.assign(star, { planet, phase: roll() * 6.3, turn: roll() * 6.28 });
  if (state.galaxy && stars[state.galaxy.index] === star) paintHalo();
  const skin = await painter.load(planet);
  if (mine === run) star.skin = skin;
}

/** Deux à la fois, et toujours les plus proches : on peut traverser toute la galaxie sans attendre celles qu'on a passées */
function dressAround() {
  for (let i = dressers; i < 2; i++) dressNearest(run);
}

async function dressNearest(mine: number) {
  dressers++;
  while (mine === run && painter && state.galaxy) {
    const { index } = state.galaxy;
    const next = stars
      .map((star, i) => ({ star, away: Math.abs(i - index) }))
      .filter(({ star, away }) => !star.asked && away <= READY)
      .sort((a, b) => a.away - b.away)[0];
    if (!next) break;
    // Une carte refusée ne bloque pas les autres
    await dress(next.star, mine).catch(() => {});
  }
  if (mine === run) dressers--;
}

function forgetFar(index: number) {
  stars.forEach((star, i) => {
    if (!star.skin || Math.abs(i - index) <= KEPT) return;
    painter?.forget(star.skin);
    Object.assign(star, { skin: null, asked: false, shown: 0 });
  });
}

/* Le dessin */

/** Chaque nappe d'étoiles se répète : le ciel n'a pas de bout */
function openSky() {
  const sky = bootStars();
  if (!sky) return;
  sky.querySelectorAll('g').forEach((group) => {
    group.innerHTML += `<g transform="translate(${WIDE} 0)">${group.innerHTML}</g>`;
  });
  el().prepend(sky);
}

function moveSky() {
  el()
    .querySelectorAll('.boot-stars > g')
    .forEach((group, i) => group.setAttribute('transform', `translate(${(-camera * (14 + i * 13)) % WIDE} 0)`));
}

let ticks = 0;
let slow = 0;
let before = 0;

/** Une carte graphique qui peine dessine moins de points plutôt que moins d'images */
function watchPace(took: number) {
  if (took > 250) return;
  slow = took > SLOW_FRAME_MS ? slow + 1 : Math.max(0, slow - 1);
  if (slow > 30 && quality > 0.5) {
    quality = Math.max(0.5, quality * 0.8);
    slow = 0;
  }
}

function draw(now: number) {
  frame = requestAnimationFrame(draw);
  if (!state.galaxy || !painter || document.hidden || isResting()) return;
  const calm = prefersReducedMotion();
  const quiet = now - lastMove > CALM_AFTER_MS;
  if (quiet && ++ticks % 2) return;
  const took = now - before;
  before = now;
  if (!quiet) watchPace(took);
  // Le même mouvement à 60 et à 120 images par seconde
  const beats = Math.min(took / 16.7, 4);

  const canvas = el().querySelector('canvas')!;
  const dots = Math.min(2, window.devicePixelRatio || 1) * quality;
  const [width, height] = [canvas.clientWidth, canvas.clientHeight].map((v) => Math.round(v * dots));
  if (canvas.width !== width || canvas.height !== height) Object.assign(canvas, { width, height });
  const scale = Math.min(width / WIDE, height / TALL);

  const { index } = state.galaxy;
  const seconds = calm ? 6 : (now - opened) / 1000;
  const from = camera;
  camera = calm || Math.abs(index - camera) < 0.001 ? index : camera + (index - camera) * (1 - 0.88 ** beats);
  if (camera !== from) moveSky();

  painter.clear();
  drawnAt = [];
  stars
    .map((star, i) => ({ star, i, away: i - camera }))
    .filter(({ away }) => Math.abs(away) < SEEN)
    // Les plus lointaines derrière
    .sort((a, b) => Math.abs(b.away) - Math.abs(a.away))
    .forEach(({ star, i, away }) => {
      if (!star.skin || !star.planet) return;
      star.shown = calm ? 1 : Math.min(1, star.shown + 0.04 * beats);
      const far = Math.abs(away);
      const near = Math.min(1, far);
      const aside = near * near * (3 - 2 * near);
      const x = WIDE / 2 + Math.sign(away) * (aside * 408 + Math.max(0, far - 1) * 168);
      const y = mix(MIDDLE, MIDDLE + Math.sin(i * 1.9) * 92, aside) + Math.sin(seconds * 0.6 + star.phase) * mix(5, 3, near);
      const large = star.ring ? 128 + 26 * star.size : 176 + 44 * star.size;
      const r = mix(large, (38 + 38 * star.size) * (1 - Math.max(0, far - 1) * 0.12), aside);
      const view = { x: width / 2 + (x - WIDE / 2) * scale, y: height / 2 + (y - TALL / 2) * scale, r: r * scale * (0.9 + 0.1 * (1 - (1 - star.shown) ** 3)) };
      painter!.draw(star.planet, star.skin, {
        ...view,
        spin: star.turn + seconds * mix(0.085, 0.05, near),
        sun: [-0.74, 0.44, 0.5],
        lit: mix(1, 0.86, aside),
        drift: seconds * 0.0022 + star.phase,
        alpha: unit((SEEN - 0.3 - far) / 1.6) * (1 - (1 - star.shown) ** 3)
      });
      drawnAt.push({ index: i, x: view.x / dots, y: view.y / dots, r: view.r / dots });
    });
}

/* Autour des planètes */

function paintHalo() {
  const planet = state.galaxy && stars[state.galaxy.index]?.planet;
  if (!planet) return;
  const [r, g, b] = hslRgb(planet.hue, Math.min(1, planet.strength * 0.9 + 0.1), 0.62).map((v) => Math.round(v * 255));
  el().style.setProperty('--tint', `rgb(${r}, ${g}, ${b})`);
}

function yearsHtml(index: number) {
  const all = years();
  if (all.length < 2) return '';
  const now = all.indexOf(yearOf(stars[index]));
  const first = Math.max(0, Math.min(now - (YEARS_SHOWN >> 1), all.length - YEARS_SHOWN));
  const tabs = all
    .slice(first, first + YEARS_SHOWN)
    .map((year, i) => `<button type="button" data-year="${first + i}" ${first + i === now ? 'aria-current="true"' : ''}>${escapeHtml(year ? String(year) : t('galaxy.earlier'))}</button>`);
  return `<span class="pad-glyph" data-pad-btn="lb"></span>${tabs.join('')}<span class="pad-glyph" data-pad-btn="rb"></span>`;
}

function aboutHtml({ title, at, dated, seconds, ring }: Finished) {
  const day = new Date(at * 1000).toLocaleDateString(getIntlLocale(), { day: 'numeric', month: 'long', year: 'numeric' });
  const facts = [
    dated && t('galaxy.finished_on', { date: day }),
    seconds >= 60 && t('home.played_time', { time: formatPlayed(seconds) }),
    ring && t('status.platinum_short')
  ];
  return `<div><h2>${escapeHtml(title)}</h2><p>${escapeHtml(facts.filter(Boolean).join(' · '))}</p></div>`;
}

function renderAround() {
  const { index } = state.galaxy!;
  const star = stars[index];
  el().classList.toggle('is-empty', !star);
  const part = (name: string) => el().querySelector<HTMLElement>(`.galaxy-${name}`)!;
  const hints: PadHint[] = [['cancel', t('settings.back')]];
  if (!star) hints.unshift(['confirm', t('profile.wall_add')]);
  else if (star.game) hints.unshift(['confirm', t('idle.see_game')]);
  part('years').innerHTML = star ? yearsHtml(index) : '';
  part('about').innerHTML = star ? aboutHtml(star) : `<div><h2>${escapeHtml(t('galaxy.title'))}</h2><p>${escapeHtml(t('galaxy.empty'))}</p></div>`;
  part('hints').innerHTML = padHintsHtml(hints);
  el().querySelectorAll<HTMLButtonElement>('[data-go]').forEach((arrow) => {
    arrow.hidden = !stars[index + Number(arrow.dataset.go)];
  });
  paintHalo();
  refreshGlyphs();
}

function choose(index: number) {
  if (!state.galaxy || !stars[index] || index === state.galaxy.index) return;
  state.galaxy.index = index;
  lastMove = performance.now();
  forgetFar(index);
  renderAround();
  dressAround();
}

/** L1 / R1 : le premier jeu fini de l'année d'à côté */
function chooseYear(place: number) {
  const all = years();
  if (place in all) choose(stars.findIndex((star) => yearOf(star) === all[place]));
}

function openChosen() {
  const star = stars[state.galaxy!.index];
  if (star && !star.game) return;
  closeGalaxy();
  if (!star) {
    openPick('finished');
    return;
  }
  closeSettings();
  openGameHub(star.id);
}

async function light(mine: number) {
  const canvas = el().querySelector('canvas')!;
  const made = await makePlanetPainter(canvas).catch(() => null);
  if (mine !== run) return made?.close();
  painter = made;
  if (!painter) return;
  // Au réveil du PC, la carte graphique a pu tout oublier
  canvas.addEventListener('webglcontextlost', () => mine === run && state.galaxy && openGalaxy(stars[state.galaxy.index]?.id));
  dressAround();
  opened = lastMove = before = performance.now();
  frame = requestAnimationFrame(draw);
}

/** Sur la dernière planète née, ou sur ce jeu */
export function openGalaxy(id?: string) {
  stop();
  stars = finishedForGalaxy().map(starOf);
  const found = stars.findIndex((star) => star.id === id);
  camera = found >= 0 ? found : Math.max(0, stars.length - 1);
  state.galaxy = { index: camera };
  el().innerHTML = `<i class="galaxy-halo"></i><canvas></canvas>
    <div class="galaxy-years"></div>
    <button type="button" class="galaxy-arrow" data-go="-1" aria-label="${escapeHtml(t('galaxy.before'))}">‹</button>
    <button type="button" class="galaxy-arrow" data-go="1" aria-label="${escapeHtml(t('galaxy.after'))}">›</button>
    <div class="galaxy-about" aria-live="polite"></div>
    <footer class="galaxy-hints"></footer>`;
  openSky();
  moveSky();
  el().classList.add('open');
  renderAround();
  if (stars.length) light(run);
}

/** Les succès viennent d'arriver : des planètes de plus, sous le même choix */
export function refreshGalaxy() {
  if (!state.galaxy) return;
  const known = new Map(stars.map((star) => [star.id, star]));
  const now = finishedForGalaxy();
  if (now.length === stars.length && now.every(({ id, ring, at }, i) => id === stars[i].id && ring === stars[i].ring && at === stars[i].at)) return;
  openGalaxy(known.size ? stars[state.galaxy.index].id : undefined);
}

function stop() {
  run++;
  dressers = 0;
  cancelAnimationFrame(frame);
  painter?.close();
  painter = null;
  stars = [];
  drawnAt = [];
}

export function closeGalaxy() {
  if (!state.galaxy) return;
  state.galaxy = null;
  el().classList.remove('open');
  const mine = run;
  // Pendant le fondu, la dernière image reste
  cancelAnimationFrame(frame);
  setTimeout(() => {
    if (mine !== run || state.galaxy) return;
    stop();
    el().replaceChildren();
  }, CLOSE_MS);
}

export function galaxyAction(action: string) {
  const { index } = state.galaxy!;
  if (action === 'left') choose(index - 1);
  else if (action === 'right') choose(index + 1);
  else if (action === 'lb' || action === 'rb') chooseYear(years().indexOf(yearOf(stars[index] || { at: 0 })) + (action === 'lb' ? -1 : 1));
  else if (action === 'confirm') openChosen();
  else if (action === 'cancel') closeGalaxy();
}

let turnedAt = 0;

/** La molette va d'une planète à l'autre, sans s'emballer */
export function turnGalaxy({ deltaX, deltaY }: WheelEvent) {
  const now = performance.now();
  if (!state.galaxy || now - turnedAt < WHEEL_MS) return;
  turnedAt = now;
  choose(state.galaxy.index + (deltaX + deltaY > 0 ? 1 : -1));
}

/** Souris et doigt : une flèche, une année, ou la planète elle-même. Celle du milieu s'ouvre */
export function handleGalaxyClick(e: MouseEvent) {
  if (!state.galaxy) return;
  const target = e.target as HTMLElement;
  const go = target.closest<HTMLElement>('[data-go]');
  const year = target.closest<HTMLElement>('[data-year]');
  const hint = target.closest<HTMLElement>('.pad-hints > span')?.querySelector<HTMLElement>('[data-pad-btn]');
  if (go) choose(state.galaxy.index + Number(go.dataset.go));
  else if (year) chooseYear(Number(year.dataset.year));
  else if (hint) galaxyAction(hint.dataset.padBtn!);
  else {
    // Une télé qui coupe les bords resserre l'image, voir tv-margin.ts
    const box = el().getBoundingClientRect();
    const zoom = box.width / el().clientWidth;
    const hit = drawnAt.findLast(({ x, y, r }) => Math.hypot((e.clientX - box.left) / zoom - x, (e.clientY - box.top) / zoom - y) < r + 12);
    if (hit && hit.index === state.galaxy.index) openChosen();
    else if (hit) choose(hit.index);
  }
}
