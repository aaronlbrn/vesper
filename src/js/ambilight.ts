/* Ambilight dynamique : couleur d'accent tirée de l'image du jeu et barre lumineuse DualSense */
import { invokeBackend } from './backend.js';
import { isLowBattery } from './format.js';
import { prefs } from './prefs.js';
import { hasTauri, state } from './state.js';
import type { Game } from './types.js';

const cache = new Map(); // src -> { hex, rgb, r, g, b } | null
const SAMPLE_SIZE = 16;
const LIGHTBAR_DEBOUNCE_MS = 120;

let activeGameId: string | null = null;
let lightbarTimer: ReturnType<typeof setTimeout> | null = null;
let lastLightbarKey = '';
let lastLedRgb = [125, 180, 255];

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

function toAccentResult(r: number, g: number, b: number) {
  const [h, s, l] = rgbToHsl(r, g, b);
  // Pousse doucement la saturation et la luminosité pour rester lisible et élégant sur fond TV sombre
  const tunedS = Math.max(0.48, Math.min(0.88, s * 1.12));
  const tunedL = Math.max(0.58, Math.min(0.76, l < 0.58 ? 0.58 + l * 0.16 : l));
  const [rr, gg, bb] = hslToRgb(h, tunedS, tunedL);
  const [ledR, ledG, ledB] = toLedRgb(r, g, b);
  const hex = `#${[rr, gg, bb].map((v) => v.toString(16).padStart(2, '0')).join('')}`;
  return { hex, rgb: `${rr} ${gg} ${bb}`, r: rr, g: gg, b: bb, ledR, ledG, ledB };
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
  const rr = night ? Math.round(rawR * 0.16) : rawR;
  const gg = night ? Math.round(rawG * 0.14) : rawG;
  const bb = night ? Math.round(rawB * 0.10) : rawB;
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

interface AccentColor {
  r: number;
  g: number;
  b: number;
  hex: string;
  rgb: string;
  /** Plus vives sur la barre lumineuse de la manette */
  ledR?: number;
  ledG?: number;
  ledB?: number;
}

function applyAccentColor(color: AccentColor | null) {
  if (typeof document === 'undefined') return;
  const root = document.documentElement;
  if (!color) {
    root.style.removeProperty('--game-accent');
    root.style.removeProperty('--game-accent-rgb');
    root.classList.remove('has-game-accent');
    syncThemeLightbar();
    return;
  }
  root.style.setProperty('--game-accent', color.hex);
  root.style.setProperty('--game-accent-rgb', color.rgb);
  root.classList.add('has-game-accent');
  syncDualSenseLightbar(color.ledR ?? color.r, color.ledG ?? color.g, color.ledB ?? color.b);
}

export function clearGameAmbilight() {
  activeGameId = null;
  if (typeof document !== 'undefined') {
    const root = document.documentElement;
    root.style.removeProperty('--game-accent');
    root.style.removeProperty('--game-accent-rgb');
    root.classList.remove('has-game-accent');
  }
  syncThemeLightbar();
}

export function applyGameAmbilight(game: Pick<Game, 'id' | 'hero_data_url' | 'cover_data_url'> | null | undefined) {
  if (prefs.ambilight === false || !game) {
    clearGameAmbilight();
    return;
  }
  const src = game.hero_data_url || game.cover_data_url;
  if (!src) {
    clearGameAmbilight();
    return;
  }
  const targetId = game.id;
  activeGameId = targetId;

  if (cache.has(src)) {
    applyAccentColor(cache.get(src));
    return;
  }
  if (!isCanvasSupported()) return;

  try {
    const img = new Image();
    img.crossOrigin = 'anonymous';
    img.onload = () => {
      const color = extractColorFromImage(img);
      cache.set(src, color);
      if (activeGameId !== targetId || prefs.ambilight === false) return;
      applyAccentColor(color);
    };
    img.onerror = () => {
      cache.set(src, null);
      if (activeGameId === targetId) applyAccentColor(null);
    };
    img.src = src;
  } catch (_) {}
}
