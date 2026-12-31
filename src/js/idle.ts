/* Télé, console portable ou Bureau seul laissés sur l’accueil : vos images défilent, assombries, puis l’écran devient presque noir.
   La Veilleuse montre les mêmes images quand on le demande, jusqu’à l’heure choisie, puis le PC s’endort */
import { applyAmbienceVolume } from './ambience.js';
import { invokeBackend } from './backend.js';
import { padHintsHtml } from './controller-help.js';
import { hidePointer, refreshGlyphs, showToast, withFeedback } from './feedback.js';
import { escapeHtml, nameKey } from './format.js';
import { closeGalaxy } from './galaxy.js';
import { closeGesture } from './gesture-recorder.js';
import { closePadTest } from './pad-test.js';
import { openGameHub } from './game-hub.js';
import { getVisibleGames } from './games.js';
import { closeFilterDrawer, stopBackdropVideo } from './home.js';
import { getIntlLocale, t } from './i18n.js';
import { lockAfterSleep, onceOpen } from './player-lock.js';
import { dropIdleSleep, powerTimerText, startIdleSleep } from './power-timer.js';
import { prefersReducedMotion, prefs } from './prefs.js';
import { closeQuickMenu, offerResumeAfterSleep } from './quick-menu.js';
import { closeSettings } from './settings.js';
import { state } from './state.js';
import { closeShop, stopTrying } from './theme-shop.js';
import { isUpdating, updatesSummary } from './updates.js';

const REST_AFTER_MS = 5 * 60 * 1000;
const DEEP_AFTER_MS = 35 * 60 * 1000;
// Le moteur laisse ensuite deux minutes pour l'empêcher : une heure en tout
const SLEEP_AFTER_MS = 58 * 60 * 1000;
const STOPPED_MS = 60 * 1000;
const MOVE_EVERY_MS = 60 * 1000;
const SLIDE_MS = 14 * 1000;
const CLOCK_FADE_MS = 460;
// Le temps des fondus de .rest-screen et de .rest-slides
const WAKE_FADE_MS = 300;
const DEEP_FADE_MS = 1700;
// Comme .rest-screen.dimming
const LIGHT_FADE_MS = 60 * 1000;
const LIGHT_TOLD_MS = 15 * 1000;
const LIGHT_SETTLES_MS = 1500;
// Une image qui vient d'arriver est encore sous la précédente
const SWITCH_MS = 900;

let last = Date.now();
let quietSince = last;
let tickedAt = last;
let movedAt = 0;
interface RestShow {
  index: number;
  timer: ReturnType<typeof setInterval> | null;
}

/** Le jeu de l'image affichée, et celui d'avant */
interface ShownGame {
  id: string | null;
  at: number;
  before: string | null;
}

let show: RestShow | null = null;
let shown: ShownGame | null = null;
let clockFadeTimer: ReturnType<typeof setTimeout> | null = null;
let slidesTimer: ReturnType<typeof setTimeout> | null = null;

const screen = () => document.getElementById('restScreen');
export const isResting = () => screen()!.classList.contains('visible');

// Rien à ménager : le jeu ou une autre fenêtre est devant, ou quelque chose est regardé
function inUse() {
  const covered = !document.hasFocus() || state.overGame || Boolean(state.launching || state.goodNight || state.viewer || state.busyMessage);
  // Demandée, la Veilleuse s'allume aussi sur un écran qui ne se repose jamais seul
  if (covered || state.nightLight) return covered;
  return (
    !(state.tvStatus.tv_mode_active || state.globalProfile.handheld_mode || state.globalProfile.desktop_only) ||
    (state.settings.mode === 'music' && Boolean(state.music.now && state.music.now.playing))
  );
}

/** Quelqu'un est là. Renvoie vrai si l'écran était au repos : ce premier appui ne fait que le réveiller. */
export function wakeUp() {
  const was = isResting();
  last = quietSince = Date.now();
  dropIdleSleep();
  if (was) {
    clearTimeout(clockFadeTimer!);
    clockFadeTimer = null;
    const clock = document.getElementById('restClock');
    if (clock) clock.classList.remove('fading');
    screen()!.classList.remove('visible', 'deep', 'dimming');
    stopSlides(WAKE_FADE_MS);
    renderRestStatus();
  }
  if (state.nightLight) {
    state.nightLight = null;
    applyAmbienceVolume(1);
  }
  return was;
}

// Un écran qui attend une réponse sous le repos : la fiche d'un jeu ne s'ouvre pas par-dessus
const isAsking = () =>
  Boolean(state.setupOpen || state.tour.open || state.who || state.gifts || state.dealSheet || state.year || state.tvCheck || state.arrange) ||
  [state.confirmModal, state.launchModeModal, state.libraryModal].some((m) => m.open) ||
  window.VesperKeyboard.isOpen();

function gameOnScreen() {
  if (!shown || !isResting() || isAsking()) return null;
  return Date.now() - shown.at < SWITCH_MS ? shown.before || shown.id : shown.id;
}

/** Un bouton pendant le repos. Vrai s'il n'a fait que réveiller l'écran ; △ ouvre en plus la fiche du jeu montré */
export function wakeBy(action: string | null) {
  const id = action === 'north' ? gameOnScreen() : null;
  const was = wakeUp();
  if (id) {
    withFeedback('north', () => {
      closeQuickMenu();
      closeGalaxy();
      closeShop();
      closePadTest();
      closeGesture();
      if (state.settings.mode) closeSettings();
      closeFilterDrawer();
      openGameHub(id);
    });
  }
  return was;
}

/** Vesper montre vos images pendant ce temps, puis s'éteint en douceur et le PC s'endort */
export async function startNightLight(minutes: number) {
  try {
    await invokeBackend('set_power_timer', { action: 'sleep', until: 'night_light', minutes, warning: { title: '', body: '' } });
  } catch (err) {
    showToast(String(err), true);
    return;
  }
  const now = Date.now();
  state.nightLight = { startedAt: now, endsAt: now + minutes * 60000, dimming: false };
  hidePointer(true);
  checkIdle(now);
  applyAmbienceVolume(3);
}

/** La souris bouge encore un peu après le clic qui l'a allumée */
export const isSettling = () => Boolean(state.nightLight) && Date.now() - state.nightLight!.startedAt < LIGHT_SETTLES_MS;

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
  /** Son jeu dans la bibliothèque. `null` : une capture d'un jeu qui n'y est plus */
  gameId: string | null;
}

export function slideList(): Slide[] {
  const ids = new Map(getVisibleGames().map((g) => [nameKey(g.title), g.id]));
  const shots = shuffled((state.clips || []).filter((c) => c.kind === 'image')).map((c): Slide => ({
    src: c.path,
    title: c.game,
    isShot: true,
    created: c.created || 0,
    gameId: ids.get(nameKey(c.game)) || null
  }));
  const games = shuffled(getVisibleGames().filter((g) => g.hero_data_url)).map((g): Slide => ({
    src: g.hero_data_url!,
    title: g.title,
    isShot: false,
    gameId: g.id
  }));
  const out: Slide[] = [];
  while (shots.length || games.length) out.push(...shots.splice(0, 1), ...games.splice(0, 2));
  return out;
}

export function renderRestStatus() {
  const el = document.getElementById('restStatus');
  if (!el) return;
  const fallingAsleep = isResting() && state.powerTimer?.until === 'idle';
  el.classList.toggle('falling-asleep', fallingAsleep);
  if (fallingAsleep) {
    screen()!.classList.remove('deep');
    el.hidden = false;
    el.textContent = `${powerTimerText()}. ${t('idle.stay_awake')}`;
    return;
  }
  if (!isResting() || screen()!.classList.contains('deep')) {
    el.hidden = true;
    el.textContent = '';
    return;
  }
  const parts = [];
  // Au début seulement : ensuite, rien ne brille à côté des images
  if (state.nightLight && Date.now() - state.nightLight.startedAt < LIGHT_TOLD_MS) parts.push(powerTimerText());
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

function renderTitle({ title, isShot, created, gameId }: Slide) {
  const date = isShot ? formatCaptureDate(created!) : '';
  const sub = !isShot ? '' : date ? t('idle.capture_dated', { date }) : t('idle.capture_label');
  document.getElementById('restTitle')!.innerHTML = `${escapeHtml(title)}${sub ? `<small class="rest-sub">${escapeHtml(sub)}</small>` : ''}${
    gameId && !isAsking() ? padHintsHtml([['north', escapeHtml(t('idle.see_game'))]]) : ''
  }`;
  refreshGlyphs();
}

async function startSlides() {
  stopSlides();
  if (prefs.saver !== 'images' && !state.nightLight) return;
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
      shown = { id: slide.gameId, at: Date.now(), before: shown && shown.id };
      renderTitle(slide);
      renderRestStatus();
    };
    img.src = slide.src;
  };
  next();
  mine.timer = setInterval(next, SLIDE_MS);
}

/** `fade` : l'image reste le temps du fondu, sinon un éclair noir passe entre elle et l'accueil */
function stopSlides(fade = 0) {
  if (show) clearInterval(show.timer!);
  show = null;
  shown = null;
  clearTimeout(slidesTimer!);
  slidesTimer = null;
  if (fade) {
    slidesTimer = setTimeout(stopSlides, fade);
    if (typeof slidesTimer.unref === 'function') slidesTimer.unref();
    return;
  }
  document.getElementById('restSlides')!.replaceChildren();
  document.getElementById('restTitle')!.textContent = '';
}

function placeClock(clock: HTMLElement) {
  clock.style.left = `${8 + Math.random() * 70}%`;
  clock.style.top = `${10 + Math.random() * 70}%`;
}

/** La page s'est arrêtée entre deux passages : le PC a dormi, ou Vesper se reposait derrière un jeu. Quelqu'un est là */
export async function tickIdle(now = Date.now()) {
  const seenAt = tickedAt;
  const stopped = now - tickedAt > STOPPED_MS;
  tickedAt = now;
  if (!stopped) return checkIdle(now);
  wakeUp();
  if (!(await invokeBackend('pc_has_slept').catch(() => false))) return;
  lockAfterSleep(seenAt);
  onceOpen(offerResumeAfterSleep);
}

/** Une heure pleine repart quand le moteur refuse : la musique ou la vidéo vient peut-être de finir */
function checkSleep(now: number) {
  if (!state.globalProfile.idle_sleep || state.powerTimer || now - quietSince < SLEEP_AFTER_MS) return;
  quietSince = now;
  startIdleSleep();
}

export function checkIdle(now = Date.now()) {
  if (inUse()) {
    wakeUp();
    return;
  }
  const light = state.nightLight;
  if (!light) {
    if (now - last < REST_AFTER_MS) return;
    checkSleep(now);
  }
  const alreadyResting = isResting();
  if (!alreadyResting) {
    stopTrying();
    stopBackdropVideo();
    startSlides();
  }
  if (light && !light.dimming && now >= light.endsAt - LIGHT_FADE_MS) {
    light.dimming = true;
    screen()!.classList.add('dimming');
    applyAmbienceVolume(LIGHT_FADE_MS / 1000);
  }
  // Personne depuis longtemps : la dalle se repose pour de bon. La Veilleuse, elle, tient jusqu'à son heure
  if (now >= (light ? light.endsAt : last + DEEP_AFTER_MS) && !screen()!.classList.contains('deep')) {
    screen()!.classList.add('deep');
    stopSlides(DEEP_FADE_MS);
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
