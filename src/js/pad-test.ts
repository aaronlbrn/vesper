/* Réglages, Manette : chaque bouton s'allume quand on l'appuie, et un stick lâché dit s'il dérive.
   Pendant le test, les boutons ne font rien d'autre (pad_test.rs) : tous peuvent s'essayer, même PS ou Xbox */
import { invokeBackend } from './backend.js';
import { padFamily, padHintsHtml, padLabels } from './controller-help.js';
import { feedback, refreshGlyphs, setUsingPad, withFeedback } from './feedback.js';
import { escapeHtml } from './format.js';
import { t } from './i18n.js';
import { wakeUp } from './idle.js';
import { prefs } from './prefs.js';
import { state } from './state.js';
import type { PadState } from './backend-types.js';
import type { PadBrand } from './types.js';

const ASK_MS = 1000; // le moteur rend la manette sans nouvelles pendant quatre secondes
const LEAVE_MS = 1200;
const SAMPLE_MS = 50;
const REST_SAMPLES = 40; // deux secondes
const PRESSED = 0.08; // une gâchette qui bouge
const PULLED = 0.9;
const REACHED = 0.85; // un bon stick va plus loin, même usé
const NEAR = 0.35;
const STUCK = 0.85;
const STEADY = 0.02; // un pouce tremble davantage
// Les jeux ignorent d'habitude 10 à 25 % de la course
const FINE = 0.08;
const SLIGHT = 0.2;
const DOT_TRAVEL = 42; // % du cercle

export interface StickPoint {
  x: number;
  y: number;
}
type Side = 'l' | 'r';
type Verdict = 'fine' | 'slight' | 'strong';

/** Écart au centre d'un stick lâché depuis deux secondes. Null s'il sert encore */
export function driftOf(points: StickPoint[]): number | null {
  if (points.length < REST_SAMPLES) return null;
  const far = Math.max(...points.map(({ x, y }) => Math.hypot(x, y)));
  if (far <= NEAR) return far;
  const spread = (axis: 'x' | 'y') => Math.max(...points.map((p) => p[axis])) - Math.min(...points.map((p) => p[axis]));
  return far <= STUCK && spread('x') + spread('y') < STEADY ? far : null;
}

export const verdictOf = (drift: number): Verdict => (drift <= FINE ? 'fine' : drift <= SLIGHT ? 'slight' : 'strong');

// Place de chaque bouton sur le dessin, large de 1000 et haut de 640
type Place = [x: number, y: number];
const AROUND = (x: number, y: number, gap: number, [up, right, down, left]: string[]): Record<string, Place> => ({
  [up]: [x, y - gap],
  [right]: [x + gap, y],
  [down]: [x, y + gap],
  [left]: [x - gap, y]
});
const DPAD = ['dpad_up', 'dpad_right', 'dpad_down', 'dpad_left'];
const FACE = ['north', 'cancel', 'confirm', 'west'];
const TOP: Record<string, Place> = { lt: [262, 34], rt: [738, 34], lb: [262, 92], rb: [738, 92] };
const PLACES: Record<string, Record<string, Place>> = {
  xbox: { ...TOP, ...AROUND(392, 372, 44, DPAD), ...AROUND(718, 246, 62, FACE), l3: [282, 246], r3: [608, 372], create: [440, 246], menu: [560, 246], guide: [500, 172] },
  nintendo: { ...TOP, ...AROUND(392, 372, 44, DPAD), ...AROUND(718, 246, 62, ['north', 'confirm', 'cancel', 'west']), l3: [282, 246], r3: [608, 372], create: [426, 190], menu: [574, 190], guide: [540, 256] },
  playstation: { ...TOP, ...AROUND(282, 250, 46, DPAD), ...AROUND(718, 250, 62, FACE), l3: [380, 382], r3: [620, 382], create: [366, 168], menu: [634, 168], touchpad: [500, 206], guide: [500, 330], mute: [500, 396] }
};
const BODY =
  'M286 134C232 134 192 156 170 210C130 312 94 430 94 510C94 574 130 604 174 604C238 604 272 550 314 486C328 464 348 452 376 452H624C652 452 672 464 686 486C728 550 762 604 826 604C870 604 906 574 906 510C906 430 870 312 830 210C808 156 768 134 714 134Z';
const ARROWS: Record<string, number> = { dpad_up: 0, dpad_right: 90, dpad_down: 180, dpad_left: 270 };
const WAYS = ['up', 'right', 'down', 'left'];

let pad: PadState | null = null;
let layout = '';
let seen = new Set<string>();
let held = new Set<string>(); // enfoncés avant le test : ils ne comptent pas tant qu'on ne les relâche pas
let points: Record<Side, StickPoint[]> = { l: [], r: [] };
let timers: ReturnType<typeof setInterval>[] = [];
let leaving: ReturnType<typeof setTimeout> | null = null;

const el = () => document.getElementById('padTest')!;
const part = (name: string) => el().querySelector<HTMLElement>(`.pt-${name}`)!;
const button = (name: string) => el().querySelector<HTMLElement>(`[data-b="${name}"]`);
const panel = (side: Side) => el().querySelector<HTMLElement>(`[data-stick="${side}"]`)!;
const names = () => Object.keys(PLACES[layout]).filter((b) => (b !== 'touchpad' && b !== 'mute') || pad?.[b] != null);
const leaveButton = () => (prefs.swap_confirm ? 'confirm' : 'cancel');

const valueOf = (name: string) => Number(pad![name as keyof PadState]);
const isDown = (name: string) => valueOf(name) > (name === 'lt' || name === 'rt' ? PRESSED : 0);

function faceHtml(name: string) {
  if (name in ARROWS) return `<svg viewBox="0 0 24 24" aria-hidden="true" style="rotate:${ARROWS[name]}deg"><path d="M12 7l6 9H6z"/></svg>`;
  if (FACE.includes(name) || name === 'menu' || name === 'create') {
    const glyphs = window.VesperGlyphs;
    // Le dessin montre la manette telle qu'elle est, même si Valider et Retour sont échangés
    const drawn = name === 'create' ? 'view' : (glyphs.swapped && { confirm: 'cancel', cancel: 'confirm' }[name]) || name;
    return glyphs.render(layout, drawn, false, String(state.globalProfile.button_style).endsWith('_color'));
  }
  if (name === 'touchpad' || name === 'mute') return `<span>${escapeHtml(t(`padtest.${name}`))}</span>`;
  if (name === 'guide' && layout === 'nintendo') return window.VesperGlyphs.render(layout, name);
  if (name === 'guide') return `<span>${layout === 'playstation' ? 'PS' : 'Xbox'}</span>`;
  return `<span>${escapeHtml(padLabels(true, false, layout)[name as 'lb'])}</span>`;
}

/** Le dessin suit la manette tenue : sur celles de Nintendo, A et B ne sont pas à la même place */
function layoutOf(now: PadState) {
  if (now.touchpad != null) return 'playstation';
  if (now.brand === 'nintendo') return 'nintendo';
  return padFamily() === 'nintendo' ? 'xbox' : padFamily();
}

const stickHtml = (side: Side) => `<section class="pt-stick" data-stick="${side}">
  <h3>${escapeHtml(t(`padtest.stick_${side}`))}</h3>
  <div class="pt-circle">
    ${WAYS.map((way) => `<i class="pt-way" data-way="${way}"></i>`).join('')}
    <div class="pt-dot"><i></i></div>
  </div>
  <p class="pt-drift">—</p>
  <p class="pt-verdict" aria-live="polite">${escapeHtml(t('padtest.turn'))}</p>
</section>`;

function render() {
  el().innerHTML = `<header class="pt-head">
      <div><h2>${escapeHtml(t('padtest.title'))}</h2><p>${escapeHtml(t('padtest.intro'))}</p></div>
      <p class="pt-count" aria-live="polite"></p>
    </header>
    <div class="pt-body">${stickHtml('l')}
      <div class="pt-pad"><svg viewBox="0 0 1000 640" aria-hidden="true"><path d="${BODY}"/></svg><div class="pt-buttons"></div></div>
      ${stickHtml('r')}</div>
    <p class="pt-note" role="status"></p>
    <footer class="pt-hints"></footer>`;
  renderButtons();
  renderHints();
}

function renderButtons() {
  part('buttons').innerHTML = names()
    .map((name) => {
      const [x, y] = PLACES[layout][name];
      return `<span class="pt-b${seen.has(name) ? ' seen' : ''}" data-b="${name}" style="left:${x / 10}%;top:${y / 6.4}%">${faceHtml(name)}</span>`;
    })
    .join('');
  renderCount();
}

function renderHints() {
  part('hints').innerHTML = `${padHintsHtml([['cancel', escapeHtml(t(state.usingPad ? 'padtest.leave' : 'settings.back'))]])}<i class="pt-leaving"></i>`;
  refreshGlyphs();
}

function renderCount() {
  const wanted = [...names(), 'stick_l', 'stick_r'];
  const done = wanted.filter((name) => seen.has(name)).length;
  const all = done === wanted.length;
  part('count').innerHTML = all ? escapeHtml(t('padtest.all')) : `<strong>${done}</strong> / ${wanted.length}`;
  if (all && !el().classList.contains('done')) feedback('confirm');
  el().classList.toggle('done', all);
}

function renderNote() {
  const text = !pad ? 'padtest.press' : !pad.connected ? 'padtest.off' : state.pads.length > 1 ? 'padtest.several' : '';
  part('note').textContent = text && t(text);
}

function check(name: string) {
  if (seen.has(name)) return;
  seen.add(name);
  button(name)?.classList.add('seen');
  renderCount();
}

function showStick(side: Side, x: number, y: number) {
  const box = panel(side);
  box.querySelector<HTMLElement>('.pt-dot')!.style.transform = `translate(${x * DOT_TRAVEL}%, ${-y * DOT_TRAVEL}%)`;
  button(`${side}3`)!.style.translate = `${x * 22}% ${-y * 22}%`;
  [y, x, -y, -x].forEach((reach, i) => {
    if (reach < REACHED || seen.has(`${side}_${WAYS[i]}`)) return;
    seen.add(`${side}_${WAYS[i]}`);
    box.querySelector(`[data-way="${WAYS[i]}"]`)!.classList.add('seen');
    if (WAYS.every((way) => seen.has(`${side}_${way}`))) check(`stick_${side}`);
  });
}

/** Ce que la manette vient de dire */
export function applyPadState(now: PadState) {
  if (!state.padTest) return;
  const first = !pad;
  const usedPad = state.usingPad;
  pad = now;
  if (now.connected) {
    const known = state.detectedPadBrand === now.brand;
    state.detectedPadBrand = now.brand as PadBrand;
    setUsingPad(true);
    if (!known) refreshGlyphs();
  }
  const drawn = layoutOf(now);
  if (now.connected && (drawn !== layout || names().some((b) => !button(b)))) {
    layout = drawn;
    renderButtons();
  }
  if (usedPad !== state.usingPad) renderHints();
  for (const name of names()) {
    const down = now.connected && isDown(name);
    if (first && down) held.add(name);
    if (!down) held.delete(name);
    const on = down && !held.has(name);
    const drawnAt = button(name)!;
    drawnAt.classList.toggle('on', on);
    if (name === 'lt' || name === 'rt') drawnAt.style.setProperty('--pull', String(on ? now[name] : 0));
    if (on) {
      wakeUp();
      if ((name !== 'lt' && name !== 'rt') || now[name] >= PULLED) check(name);
    }
  }
  showStick('l', now.lx, now.ly);
  showStick('r', now.rx, now.ry);
  renderNote();
  holdToLeave(now.connected && isDown(leaveButton()) && !held.has(leaveButton()));
}

function holdToLeave(down: boolean) {
  if (down === Boolean(leaving)) return;
  part('hints').classList.toggle('holding', down);
  clearTimeout(leaving!);
  leaving = down ? setTimeout(() => withFeedback('cancel', closePadTest), LEAVE_MS) : null;
}

/** Vingt fois par seconde : la position des sticks, et leur dérive une fois lâchés */
export function readSticks() {
  if (!pad?.connected) {
    points = { l: [], r: [] };
    return;
  }
  for (const side of ['l', 'r'] as const) {
    points[side] = [...points[side].slice(1 - REST_SAMPLES), { x: pad[`${side}x`], y: pad[`${side}y`] }];
    const drift = driftOf(points[side]);
    if (drift === null) continue;
    const box = panel(side);
    const percent = `${Math.round(drift * 100)}\u00a0%`;
    const verdict = verdictOf(drift);
    if (box.dataset.verdict !== verdict) {
      box.dataset.verdict = verdict;
      box.querySelector('.pt-verdict')!.innerHTML = `<strong>${escapeHtml(t(`padtest.${verdict}`))}</strong>${escapeHtml(t(`padtest.${verdict}_sub`))}`;
    }
    const told = box.querySelector('.pt-drift')!;
    if (told.textContent !== percent) told.textContent = percent;
  }
}

/** Une question ou un menu a besoin de la manette */
export const isPadNeeded = () =>
  Boolean(state.tvCheck || state.goodNight || state.launching || state.busyMessage || state.confirmModal.open || state.quickMenu.open);

function ask() {
  if (isPadNeeded()) closePadTest();
  else invokeBackend('pad_test', { on: true }).catch(() => {});
}

export function openPadTest() {
  closePadTest();
  pad = null;
  layout = padFamily();
  seen = new Set();
  held = new Set();
  points = { l: [], r: [] };
  state.padTest = true;
  render();
  renderNote();
  el().classList.remove('done');
  el().classList.add('open');
  timers = [setInterval(ask, ASK_MS), setInterval(readSticks, SAMPLE_MS)];
  ask();
}

export function closePadTest() {
  if (!state.padTest) return;
  state.padTest = false;
  timers.forEach(clearInterval);
  clearTimeout(leaving!);
  leaving = null;
  el().classList.remove('open');
  invokeBackend('pad_test', { on: false }).catch(() => {});
}

/** Clavier, souris ou doigt : seul Retour sert ici */
export function padTestAction(action: string) {
  if (action === 'cancel') closePadTest();
}
