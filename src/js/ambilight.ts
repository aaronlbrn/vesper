/* Ambilight dynamique : couleur d'accent tirée de l'image du jeu et barre lumineuse DualSense */
import { invokeBackend } from './backend.js';
import { shownDusk } from './dusk.js';
import { isLowBattery } from './format.js';
import { getHomeRows, getVisibleItems, homeRowIndex } from './games.js';
import { prefs } from './prefs.js';
import { hasTauri, state } from './state.js';
import type { Game } from './types.js';

interface AccentColor {
  hex: string;
  r: number;
  g: number;
  b: number;
  /** Plus vives sur la barre lumineuse de la manette */
  ledR?: number;
  ledG?: number;
  ledB?: number;
}

const cache = new Map<string, AccentColor | null>(); // src -> { hex, r, g, b, ledR, ledG, ledB } | null
const SAMPLE_SIZE = 16;
const LIGHTBAR_DEBOUNCE_MS = 120;
const WARM_WAIT_MS = 400;
const WARM_AROUND = 24;
const WARM_NEXT_ROW = 8;

let activeGameId: string | null = null;
let lightbarTimer: ReturnType<typeof setTimeout> | null = null;
let lastLightbarKey = '';
let lastLedRgb = [125, 180, 255];
let warmTimer: ReturnType<typeof setTimeout> | null = null;
let warmRun = 0; // un nouveau choix arrête la préparation en cours

function isCanvasSupported() {
  if (typeof document === 'undefined' || typeof Image !== 'function') return false;
  if (typeof navigator !== 'undefined' && /jsdom/i.test(navigator.userAgent || '')) return false;
  return true;
}

function rgbToHsl(r: number, g: number, b: number) {
  const rn = r / 255;
  const gn = g / 255;
  const bn = b / 255;
  const max = Math.max(rn, gn, bn);
  const min = Math.min(rn, gn, bn);
  const l = (max + min) / 2;
  if (max === min) return [0, 0, l];
  const d = max - min;
  const s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
  let h;
  if (max === rn) h = (gn - bn) / d + (gn < bn ? 6 : 0);
  else if (max === gn) h = (bn - rn) / d + 2;
  else h = (rn - gn) / d + 4;
  return [h * 60, s, l];
}

function hslToRgb(h: number, s: number, l: number) {
  const hn = ((h % 360) + 360) % 360;
  const c = (1 - Math.abs(2 * l - 1)) * s;
  const x = c * (1 - Math.abs(((hn / 60) % 2) - 1));
  const m = l - c / 2;
  let r1 = 0;
  let g1 = 0;
  let b1 = 0;
  if (hn < 60) [r1, g1, b1] = [c, x, 0];
  else if (hn < 120) [r1, g1, b1] = [x, c, 0];
  else if (hn < 180) [r1, g1, b1] = [0, c, x];
  else if (hn < 240) [r1, g1, b1] = [0, x, c];
  else if (hn < 300) [r1, g1, b1] = [x, 0, c];
  else [r1, g1, b1] = [c, 0, x];
  return [
    Math.max(0, Math.min(255, Math.round((r1 + m) * 255))),
    Math.max(0, Math.min(255, Math.round((g1 + m) * 255))),
    Math.max(0, Math.min(255, Math.round((b1 + m) * 255)))
  ];
}

function toLedRgb(r: number, g: number, b: number) {
  const [h, s] = rgbToHsl(r, g, b);
  // Une couleur quasi neutre (ex. thème Noir OLED) reste un blanc bleuté doux
  if (s < 0.12) return [160, 185, 225];
  // Sur LED physique DualSense, une forte saturation + luminosité ~0.48 donne une vraie couleur franche (jamais délavée en blanc)
  const ledS = Math.max(0.88, Math.min(1, s * 1.35));
  return hslToRgb(h, ledS, 0.48);
}

function toAccentResult(r: number, g: number, b: number): AccentColor {
  const [h, s, l] = rgbToHsl(r, g, b);
  // Pousse doucement la saturation et la luminosité pour rester lisible et élégant sur fond TV sombre
  const tunedS = Math.max(0.48, Math.min(0.88, s * 1.12));
  const tunedL = Math.max(0.58, Math.min(0.76, l < 0.58 ? 0.58 + l * 0.16 : l));
  const [rr, gg, bb] = hslToRgb(h, tunedS, tunedL);
  const [ledR, ledG, ledB] = toLedRgb(r, g, b);
  const hex = `#${[rr, gg, bb].map((v) => v.toString(16).padStart(2, '0')).join('')}`;
  return { hex, r: rr, g: gg, b: bb, ledR, ledG, ledB };
}

function extractColorFromImage(img: HTMLImageElement) {
  try {
    const canvas = document.createElement('canvas');
    canvas.width = SAMPLE_SIZE;
    canvas.height = SAMPLE_SIZE;
    const ctx = canvas.getContext('2d', { willReadFrequently: true });
    if (!ctx) return null;
    ctx.drawImage(img, 0, 0, SAMPLE_SIZE, SAMPLE_SIZE);
    const { data } = ctx.getImageData(0, 0, SAMPLE_SIZE, SAMPLE_SIZE);

    // 12 compartiments de teinte (30° chacun) pondérés par la vivacité
    const bins = Array.from({ length: 12 }, () => ({ r: 0, g: 0, b: 0, w: 0 }));
    for (let i = 0; i < data.length; i += 4) {
      const a = data[i + 3];
      if (a < 180) continue;
      const r = data[i];
      const g = data[i + 1];
      const b = data[i + 2];
      const [h, s, l] = rgbToHsl(r, g, b);
      if (l < 0.12 || l > 0.9 || s < 0.18) continue;
      const weight = s * (1 - Math.abs(l - 0.5) * 1.4);
      if (weight <= 0) continue;
      const bin = bins[Math.floor(h / 30) % 12];
      bin.r += r * weight;
      bin.g += g * weight;
      bin.b += b * weight;
      bin.w += weight;
    }

    let best = null;
    for (const bin of bins) {
      if (bin.w > 0 && (!best || bin.w > best.w)) best = bin;
    }
    if (!best) return null;
    return toAccentResult(best.r / best.w, best.g / best.w, best.b / best.w);
  } catch (_) {
    return null;
  }
}

function activePlayerSlot() {
  const idx = Array.isArray(state.players) ? state.players.findIndex((p) => p.id === state.profile.id) : -1;
  return Math.min(4, Math.max(1, (idx >= 0 ? idx : 0) + 1));
}

function activeMuteLed() {
  return state.night || Boolean(state.quickMenu && state.quickMenu.volume && state.quickMenu.volume.muted) ? 1 : 0;
}

export function syncDualSenseLightbar(r: number, g: number, b: number) {
  const rawR = Math.max(0, Math.min(255, Math.round(r)));
  const rawG = Math.max(0, Math.min(255, Math.round(g)));
  const rawB = Math.max(0, Math.min(255, Math.round(b)));
  lastLedRgb = [rawR, rawG, rawB];
  if (!hasTauri || state.globalProfile.dualsense_effects === false) return;
  const night = Boolean(state.night);
  const dusk = shownDusk(); // le soir : moins forte et plus chaude
  const rr = Math.round(rawR * (night ? 0.16 : 1 - 0.5 * dusk));
  const gg = Math.round(rawG * (night ? 0.14 : 1 - 0.58 * dusk));
  const bb = Math.round(rawB * (night ? 0.1 : 1 - 0.68 * dusk));
  const lowBattery = night ? false : isLowBattery(state.padBattery);
  const playerSlot = activePlayerSlot();
  const muteLed = activeMuteLed();
  const key = `${rr},${gg},${bb},${lowBattery ? 1 : 0},${playerSlot},${muteLed}`;
  if (key === lastLightbarKey) return;

  if (lightbarTimer) clearTimeout(lightbarTimer);
  lightbarTimer = setTimeout(() => {
    lightbarTimer = null;
    lastLightbarKey = key;
    invokeBackend('pad_dualsense_lightbar', { r: rr, g: gg, b: bb, lowBattery, playerSlot, muteLed }).catch(() => {});
  }, LIGHTBAR_DEBOUNCE_MS);
  if (lightbarTimer && typeof lightbarTimer.unref === 'function') lightbarTimer.unref();
}

/** Réapplique immédiatement la barre lumineuse et les LEDs (changement de mode nuit, joueur ou muet) */
export function refreshDualSenseLightbar() {
  syncDualSenseLightbar(lastLedRgb[0], lastLedRgb[1], lastLedRgb[2]);
}

let playerFlashTimer: ReturnType<typeof setTimeout> | null = null;

/** Bref éclat de la barre DualSense à la couleur du joueur lors d'un changement de profil (« Qui joue ? ») */
export function flashPlayerLightbar(hexColor: string) {
  if (!hasTauri || state.globalProfile.dualsense_effects === false || typeof hexColor !== 'string') return;
  const m = hexColor.trim().match(/^#([0-9a-f]{6})$/i);
  if (!m) return;
  const raw = m[1];
  const r = parseInt(raw.slice(0, 2), 16);
  const g = parseInt(raw.slice(2, 4), 16);
  const b = parseInt(raw.slice(4, 6), 16);
  const prev = [...lastLedRgb];
  const [ledR, ledG, ledB] = toLedRgb(r, g, b);
  syncDualSenseLightbar(ledR, ledG, ledB);
  clearTimeout(playerFlashTimer!);
  playerFlashTimer = setTimeout(() => {
    playerFlashTimer = null;
    syncDualSenseLightbar(prev[0], prev[1], prev[2]);
  }, 1100);
  if (playerFlashTimer && typeof playerFlashTimer.unref === 'function') playerFlashTimer.unref();
}

function parseRootAccentRgb() {
  if (typeof document === 'undefined') return [125, 180, 255];
  const root = document.documentElement;
  let raw = root && root.style ? root.style.getPropertyValue('--accent-rgb') : '';
  if (!raw && typeof getComputedStyle === 'function' && root) {
    try {
      raw = getComputedStyle(root).getPropertyValue('--accent-rgb');
    } catch (_) {}
  }
  const nums = String(raw || '').match(/\d+/g);
  if (nums && nums.length >= 3) {
    return [Number(nums[0]), Number(nums[1]), Number(nums[2])];
  }
  return [125, 180, 255];
}

export function syncThemeLightbar() {
  const [r, g, b] = parseRootAccentRgb();
  const [ledR, ledG, ledB] = toLedRgb(r, g, b);
  syncDualSenseLightbar(ledR, ledG, ledB);
}

let glow = 0;
let glowColor: string | null = null;

/** Halo du fond : la nouvelle couleur prend le calque libre, qui paraît pendant que l'autre s'efface (styles.css) */
function paintGlow(color: string | null) {
  const backdrop = document.querySelector<HTMLElement>('.backdrop');
  if (!backdrop || color === glowColor) return;
  glowColor = color;
  if (color) {
    glow = 1 - glow;
    backdrop.style.setProperty(`--glow-${glow}`, color);
    backdrop.dataset.glow = String(glow);
  } else delete backdrop.dataset.glow;
}

const PAGE_WAIT_MS = 320;
let pageTimer: ReturnType<typeof setTimeout> | null = null;
let pageDue = 0; // quand le geste en cours sera fini

/** La poser sur la page recalcule chaque élément : elle attend que le cadre et la jaquette soient arrivés.
    Un jeu passé au vol ne la pose jamais */
function paintPage(color: string | null) {
  clearTimeout(pageTimer!);
  const paint = () => {
    const root = document.documentElement;
    if (color) root.style.setProperty('--game-accent', color);
    else root.style.removeProperty('--game-accent');
    root.classList.toggle('has-game-accent', Boolean(color));
  };
  const wait = pageDue - performance.now();
  if (wait <= 0) {
    paint();
    return;
  }
  pageTimer = setTimeout(paint, wait);
  if (typeof pageTimer.unref === 'function') pageTimer.unref();
}

function applyAccentColor(color: AccentColor | null) {
  if (typeof document === 'undefined') return;
  paintGlow(color ? color.hex : null);
  paintPage(color ? color.hex : null);
  if (color) syncDualSenseLightbar(color.ledR ?? color.r, color.ledG ?? color.g, color.ledB ?? color.b);
  else syncThemeLightbar();
}

export function clearGameAmbilight() {
  activeGameId = null;
  warmRun++;
  pageDue = 0;
  applyAccentColor(null);
}

type AmbilightGame = Pick<Game, 'id' | 'hero_data_url' | 'cover_data_url'>;

const imageOf = (game: Pick<Game, 'hero_data_url' | 'cover_data_url'> | null | undefined) =>
  (game && (game.hero_data_url || game.cover_data_url)) || null;
const whenIdle = (run: () => void, timeout: number) =>
  typeof window.requestIdleCallback === 'function' ? window.requestIdleCallback(run, { timeout }) : setTimeout(run, 30);

/** Lit la couleur d'une image, quand la page souffle : la décoder prend 10 à 30 ms. `wanted` : sert-elle encore ? */
function readColor(src: string, wanted: () => boolean, done: () => void, timeout: number) {
  const img = new Image();
  img.crossOrigin = 'anonymous';
  img.onload = () =>
    whenIdle(() => {
      if (!wanted()) return;
      if (!cache.has(src)) cache.set(src, extractColorFromImage(img));
      done();
    }, timeout);
  img.onerror = () => {
    cache.set(src, null);
    if (wanted()) done();
  };
  img.src = src;
}

/** Teinte (degrés) et force (0 à 1) de la couleur d'une image, null si elle n'en a pas */
export function colorOf(src: string | null): Promise<[number, number] | null> {
  if (!src || !isCanvasSupported()) return Promise.resolve(null);
  return new Promise((done) => {
    const tell = () => {
      const color = cache.get(src);
      done(color ? (rgbToHsl(color.r, color.g, color.b).slice(0, 2) as [number, number]) : null);
    };
    if (cache.has(src)) tell();
    else readColor(src, () => true, tell, 500);
  });
}

/** Images dont la couleur servira bientôt : autour du choix d'abord, puis le début des rangées voisines (L2 / R2) */
export function imagesAhead(
  games: (Pick<Game, 'hero_data_url' | 'cover_data_url'> | null | undefined)[],
  index: number,
  neighbours: (Pick<Game, 'hero_data_url' | 'cover_data_url'> | null | undefined)[][] = []
): string[] {
  const near = games
    .map((game, i) => ({ game, away: Math.abs(i - index) }))
    .sort((a, b) => a.away - b.away)
    .slice(0, WARM_AROUND)
    .map(({ game }) => game);
  const all = [...near, ...neighbours.flatMap((row) => row.slice(0, WARM_NEXT_ROW))].map(imageOf);
  // Une image encore sur internet n'est pas demandée d'avance
  return [...new Set(all)].filter((src): src is string => Boolean(src) && !/^https:/i.test(src!));
}

/** Le choix s'est posé : les couleurs d'à côté se préparent une à une, pour que le prochain appui n'en lise aucune */
function warmSoon() {
  const mine = ++warmRun;
  const wanted = () => mine === warmRun && !document.hidden && !state.overGame && !state.launching;
  clearTimeout(warmTimer!);
  const prepare = () => {
    if (!wanted() || state.screen === 'media') return;
    const rows = state.screen === 'home' ? getHomeRows() : [];
    const at = homeRowIndex(rows);
    const next = [rows[at + 1], rows[at - 1]].filter(Boolean).map((row) => row.games);
    const todo = imagesAhead(getVisibleItems().map((item) => item.game), state.selectedIndex, next).filter((src) => !cache.has(src));
    const step = () => {
      const src = todo.shift();
      if (src) readColor(src, wanted, step, 2000);
    };
    step();
  };
  warmTimer = setTimeout(() => whenIdle(prepare, 2000), WARM_WAIT_MS);
  if (warmTimer && typeof warmTimer.unref === 'function') warmTimer.unref();
}

export function applyGameAmbilight(game: AmbilightGame | null | undefined) {
  const src = prefs.ambilight === false ? null : imageOf(game);
  if (!src || !game) {
    clearGameAmbilight();
    return;
  }
  if (activeGameId !== game.id) {
    clearTimeout(pageTimer!); // la couleur du jeu quitté n'arrive pas pendant ce geste
    pageDue = performance.now() + PAGE_WAIT_MS;
  }
  activeGameId = game.id;
  if (cache.has(src)) applyAccentColor(cache.get(src) ?? null);
  if (!isCanvasSupported()) return;
  // Passé entre-temps à un autre jeu : l'image n'est pas lue pour rien
  const wanted = () => activeGameId === game.id && prefs.ambilight !== false;
  if (!cache.has(src)) readColor(src, wanted, () => applyAccentColor(cache.get(src) ?? null), 150);
  warmSoon();
}
