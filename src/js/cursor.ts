/* Le curseur : un seul cadre pour toute l'interface, qui glisse d'un élément à l'autre.
   Chaque écran marque lui-même son choix (`focused-row`, `nav-focus`, `selected`) ; ce cadre ne fait que le suivre. */
import { isSliding, railOffset } from './home.js';
import { prefersReducedMotion } from './prefs.js';
import { state } from './state.js';
import { openLayer } from './tab-focus.js';
import { boxOf } from './tv-margin.js';

const CHASE_MS = 34; // rattrape 95 % de l'écart en 100 ms : fluide, sans jamais faire attendre
const NEAR = 0.4; // px : arrivé
const STILL_FRAMES = 8;

/** L'élément choisi, sur l'écran qui répond à la manette. `layer` change quand un autre écran passe devant */
export function cursorTarget() {
  const root = document.documentElement;
  if (document.querySelector<HTMLElement>('#boot, #restScreen.visible, #busyOverlay.visible, #yearReview.open, #galaxy.open, #padTest.open')) return { el: null, layer: null };
  const keys = document.querySelector<HTMLElement>('.vesper-keyboard.open');
  if (keys) return { el: keys.querySelector<HTMLElement>('.vk-key.focused-row'), layer: keys };
  const layer = openLayer();
  // Pendant l'essai d'un thème, c'est l'accueil qu'on regarde, ou la rangée des fonds quand elle est ouverte
  if (layer && layer.classList.contains('choosing')) return { el: layer.querySelector<HTMLElement>('.shop-wall.focused-row'), layer: 'walls' };
  if (layer && !layer.classList.contains('trying')) return { el: layer.querySelector<HTMLElement>('.who-card.focused-row .settings-avatar, .focused-row:not(.who-card)'), layer };
  if (root.classList.contains('over-game')) return { el: null, layer: null };
  const stage = document.querySelector<HTMLElement>('.tv-stage');
  const rails: Record<string, string> = { media: '#mediaStage:not(.editing) .poster.selected', deals: '#dealsStage .poster.selected, #dealsStage .focused-row' };
  const rail = rails[state.screen] || '#gameRail .poster.selected, #gameRail .focused-row';
  const chosen = state.zone === 'header' ? '.nav-focus' : state.zone === 'moment' ? '#heroNote .focused-row' : state.zone === 'dock' ? '#homeDock .focused-row' : rail;
  return { el: stage!.querySelector<HTMLElement>(chosen), layer: state.screen };
}

let ring: HTMLElement | null = null;
let shown = false;
let settled = false;
/** Le cadre dessiné autour de l'élément choisi */
export interface CursorBox {
  x: number;
  y: number;
  w: number;
  h: number;
  r: number;
}

let at: CursorBox | null = null; // { x, y, w, h, r }, dessiné
let layerAt: HTMLElement | string | null = null;
let elAt: HTMLElement | null = null;
let radius = '0px';
let frame = 0;
let still = 0;
let before = 0;

function measure(el: HTMLElement) {
  const box = boxOf(el);
  if (!box.width || !box.height) return null;
  // Parti sous le titre ou le bas de la fenêtre d'ajout, avec la molette : pas de cadre par-dessus eux
  const list = el.closest<HTMLElement>('.add-mid');
  if (list) {
    const view = boxOf(list);
    const middle = box.top + box.height / 2;
    if (middle < view.top || middle > view.top + view.height) return null;
  }
  if (el !== elAt) {
    elAt = el;
    radius = getComputedStyle(el).borderTopLeftRadius;
  }
  const side = Math.min(box.width, box.height) / 2;
  const own = radius.endsWith('%') ? side * (parseFloat(radius) / 50) : (parseFloat(radius) || 0) * (box.width / (el.offsetWidth || box.width));
  const ahead = railOffset(el);
  return { x: box.left + ahead.x, y: box.top + ahead.y, w: box.width, h: box.height, r: Math.min(side, own) };
}

function show(on: boolean) {
  if (shown === on) return;
  shown = on;
  ring!.classList.toggle('on', on);
}

/** Posé, le halo respire ; il repart de zéro à chaque déplacement */
function settle(on: boolean) {
  if (settled === on || (!on && still)) return;
  settled = on;
  ring!.classList.toggle('settled', on);
}

function draw() {
  ring!.style.transform = `translate3d(${at!.x}px, ${at!.y}px, 0)`;
  ring!.style.width = `${at!.w}px`;
  ring!.style.height = `${at!.h}px`;
  ring!.style.setProperty('--r', `${at!.r}px`);
}

/** Un pas vers la cible, le même quel que soit le nombre d'images par seconde. Renvoie l'écart restant */
export function chase(from: CursorBox, to: CursorBox, elapsed: number) {
  const k = 1 - Math.exp(-elapsed / CHASE_MS);
  let gap = 0;
  for (const key of ['x', 'y', 'w', 'h', 'r'] as const) {
    from[key] += (to[key] - from[key]) * k;
    if (Math.abs(to[key] - from[key]) < NEAR) from[key] = to[key];
    gap = Math.max(gap, Math.abs(to[key] - from[key]));
  }
  return gap;
}

function step(now: number) {
  frame = 0;
  const { el, layer } = cursorTarget();
  const to = el && measure(el);
  if (!to) {
    show(false);
    at = null;
    if (still++ < STILL_FRAMES) follow(true);
    return;
  }
  // Un autre écran : le cadre y est déjà, il ne traverse pas l'image. Pendant qu'il glisse, le cadre glisse avec lui
  const jump = !at || layer !== layerAt || isSliding() || prefersReducedMotion();
  const last = jump ? null : { ...at };
  if (jump) at = to;
  else chase(at!, to, Math.min(50, now - before || 16));
  layerAt = layer;
  before = now;
  draw();
  show(true);
  // L'élément grandit ou la rangée défile encore : on suit jusqu'à ce que plus rien ne bouge
  const moved = !last || (['x', 'y', 'w', 'h'] as const).some((key) => Math.abs(last[key]! - at![key]) > 0.05);
  still = moved ? 0 : still + 1;
  settle(!moved && still >= STILL_FRAMES);
  if (still < STILL_FRAMES) follow(true);
}

function follow(again?: unknown) {
  if (again !== true) still = 0;
  if (!frame) {
    if (again !== true) before = performance.now() - 16;
    frame = requestAnimationFrame(step);
  }
}

const NUDGE: Record<string, number[]> = { left: [-1, 0], right: [1, 0], up: [0, -1], down: [0, 1] };

let pressTimer: ReturnType<typeof setTimeout> | null = null;

/** Retour tactile visuel bref (manette) : la cible et le curseur s'enfoncent puis rebondissent */
export function pulsePress(el = cursorTarget().el) {
  if (prefersReducedMotion()) return;
  clearTimeout(pressTimer!);
  document.querySelectorAll<HTMLElement>('.is-pressed').forEach((node) => node.classList.remove('is-pressed'));
  if (ring) {
    ring.classList.remove('pressing');
    void ring.offsetWidth;
    ring.classList.add('pressing');
  }
  if (el) el.classList.add('is-pressed');
  pressTimer = setTimeout(() => {
    if (ring) ring.classList.remove('pressing');
    if (el) el.classList.remove('is-pressed');
  }, 110);
  if (pressTimer && typeof pressTimer.unref === 'function') pressTimer.unref();
}

/** Bout de la liste : le cadre bute dans le sens de l'appui, puis revient */
export function nudgeCursor(direction: string) {
  if (!ring || !at || !NUDGE[direction] || prefersReducedMotion()) return;
  const [x, y] = NUDGE[direction];
  const push = parseFloat(getComputedStyle(document.documentElement).fontSize) * 0.6;
  at.x += x * push;
  at.y += y * push;
  follow();
}

export function startCursor() {
  if (typeof MutationObserver !== 'function') return;
  ring = document.createElement('div');
  ring.id = 'cursor';
  ring.className = 'cursor';
  ring.setAttribute('aria-hidden', 'true');
  ring.innerHTML = '<i class="cursor-glow"></i>';
  document.body.append(ring);
  document.documentElement.classList.add('has-cursor'); // les cadres dessinés sur chaque élément s'effacent
  new MutationObserver((changes) => {
    if (changes.some((c) => c.target !== ring)) follow();
  }).observe(document.body, { subtree: true, childList: true, attributes: true, attributeFilter: ['class', 'hidden'] });
  window.addEventListener('scroll', follow, { capture: true, passive: true });
  window.addEventListener('resize', follow);
  window.addEventListener('transitionend', follow, true);
  follow();
}
