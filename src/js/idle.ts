/* Télé, console portable ou Bureau seul laissés sur l’accueil : vos images défilent, assombries, puis l’écran devient presque noir */
import { invokeBackend } from './backend.js';
import { escapeHtml } from './format.js';
import { getVisibleGames } from './games.js';
import { getIntlLocale, t } from './i18n.js';
import { prefersReducedMotion, prefs } from './prefs.js';
import { state } from './state.js';
import { isUpdating, updatesSummary } from './updates.js';

const REST_AFTER_MS = 5 * 60 * 1000;
const DEEP_AFTER_MS = 35 * 60 * 1000;
const MOVE_EVERY_MS = 60 * 1000;
const SLIDE_MS = 14 * 1000;
const CLOCK_FADE_MS = 460;

let last = Date.now();
let movedAt = 0;
interface RestShow {
  index: number;
  timer: ReturnType<typeof setInterval> | null;
}

let show: RestShow | null = null;
let clockFadeTimer: ReturnType<typeof setTimeout> | null = null;

const screen = () => document.getElementById('restScreen');
export const isResting = () => screen()!.classList.contains('visible');

// Rien à ménager : le jeu ou une autre fenêtre est devant, ou quelque chose est regardé
function inUse() {
  return (
    !(state.tvStatus.tv_mode_active || state.globalProfile.handheld_mode || state.globalProfile.desktop_only) ||
    !document.hasFocus() ||
    state.overGame ||
    Boolean(state.launching || state.goodNight || state.viewer || state.busyMessage) ||
    (state.settings.mode === 'music' && Boolean(state.music.now && state.music.now.playing))
  );
}

/** Quelqu'un est là. Renvoie vrai si l'écran était au repos : ce premier appui ne fait que le réveiller. */
export function wakeUp() {
  const was = isResting();
  last = Date.now();
  if (was) {
    clearTimeout(clockFadeTimer!);
    clockFadeTimer = null;
    const clock = document.getElementById('restClock');
    if (clock) clock.classList.remove('fading');
    screen()!.classList.remove('visible', 'deep');
    stopSlides();
    renderRestStatus();
  }
  return was;
}

function shuffled<T>(list: T[]): T[] {
  const out = [...list];
  for (let i = out.length - 1; i > 0; i--) {
    const j = Math.floor(Math.random() * (i + 1));
    [out[i], out[j]] = [out[j], out[i]];
  }
  return out;
}

function formatCaptureDate(created: number) {
  if (!created) return '';
  try {
    const ms = created > 1e12 ? created : created * 1000;
    return new Intl.DateTimeFormat(getIntlLocale(), { day: 'numeric', month: 'short' }).format(new Date(ms));
  } catch (_) {
    return '';
  }
}

/** Une capture, puis deux images de jeux, et ainsi de suite */
interface Slide {
  src: string;
  title: string;
  isShot: boolean;
  created?: number;
}

export function slideList(): Slide[] {
  const shots = shuffled((state.clips || []).filter((c) => c.kind === 'image')).map((c): Slide => ({
    src: c.path,
    title: c.game,
    isShot: true,
    created: c.created || 0
  }));
  const games = shuffled(getVisibleGames().filter((g) => g.hero_data_url)).map((g): Slide => ({
    src: g.hero_data_url!,
    title: g.title,
    isShot: false
  }));
  const out: Slide[] = [];
  while (shots.length || games.length) out.push(...shots.splice(0, 1), ...games.splice(0, 2));
  return out;
}

export function renderRestStatus() {
  const el = document.getElementById('restStatus');
  if (!el) return;
  if (!isResting() || screen()!.classList.contains('deep')) {
    el.hidden = true;
    el.textContent = '';
    return;
  }
  const parts = [];
  if (Array.isArray(state.updates) && state.updates.some(isUpdating)) {
    parts.push(updatesSummary());
  }
  const music = state.music && state.music.now;
  if (music && music.playing && music.title) {
    parts.push(`♪ ${music.title}${music.artist ? ` — ${music.artist}` : ''}`);
  }
  const text = parts.join(' · ');
  el.hidden = !text;
  el.textContent = text;
}

async function startSlides() {
  stopSlides();
  if (prefs.saver !== 'images') return;
  const mine: RestShow = { index: 0, timer: null };
  show = mine;
  if (state.clips === null) {
    try {
      state.clips = (await invokeBackend('clips_list')) || [];
    } catch (_) {}
  }
  const list = slideList();
  if (show !== mine || !list.length) return;
  const box = document.getElementById('restSlides');
  const next = () => {
    const slide = list[mine.index++ % list.length];
    const img = document.createElement('img');
    img.alt = '';
    img.className = `rest-slide way-${mine.index % 4}`;
    img.onload = () => {
      if (show !== mine) return;
      const old = [...box!.children];
      box!.append(img);
      requestAnimationFrame(() => requestAnimationFrame(() => img.classList.add('shown')));
      setTimeout(() => old.forEach((o) => o.remove()), 2600);
      const titleEl = document.getElementById('restTitle');
      if (slide.isShot) {
        const date = formatCaptureDate(slide.created!);
        const sub = date ? t('idle.capture_dated', { date }) : t('idle.capture_label');
        titleEl!.innerHTML = `${escapeHtml(slide.title)}<small class="rest-sub">${escapeHtml(sub)}</small>`;
      } else {
        titleEl!.textContent = slide.title;
      }
      renderRestStatus();
    };
    img.src = slide.src;
  };
  next();
  mine.timer = setInterval(next, SLIDE_MS);
}

function stopSlides() {
  if (show) clearInterval(show.timer!);
  show = null;
  document.getElementById('restSlides')!.replaceChildren();
  document.getElementById('restTitle')!.textContent = '';
}

function placeClock(clock: HTMLElement) {
  clock.style.left = `${8 + Math.random() * 70}%`;
  clock.style.top = `${10 + Math.random() * 70}%`;
}

export function checkIdle(now = Date.now()) {
  if (inUse()) {
    wakeUp();
    return;
  }
  if (now - last < REST_AFTER_MS) return;
  const alreadyResting = isResting();
  if (!alreadyResting) startSlides();
  // Personne depuis longtemps : la dalle se repose pour de bon
  if (now - last >= DEEP_AFTER_MS && !screen()!.classList.contains('deep')) {
    screen()!.classList.add('deep');
    stopSlides();
  }
  renderRestStatus();
  if (alreadyResting && now - movedAt < MOVE_EVERY_MS) return;
  movedAt = now;
  const clock = document.getElementById('restClock');
  if (alreadyResting && !prefersReducedMotion()) {
    clearTimeout(clockFadeTimer!);
    clock!.classList.add('fading');
    clockFadeTimer = setTimeout(() => {
      clockFadeTimer = null;
      if (!isResting()) return;
      placeClock(clock!);
      clock!.classList.remove('fading');
    }, CLOCK_FADE_MS);
    if (clockFadeTimer && typeof clockFadeTimer.unref === 'function') clockFadeTimer.unref();
  } else {
    placeClock(clock!);
  }
  screen()!.classList.add('visible');
  renderRestStatus();
}
