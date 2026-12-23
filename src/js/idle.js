/* Télé, console portable ou Bureau seul laissés sur l’accueil : vos images défilent, assombries, puis l’écran devient presque noir */
import { invokeBackend } from './backend.js';
import { getVisibleGames } from './games.js';
import { prefs } from './prefs.js';
import { state } from './state.js';

const REST_AFTER_MS = 5 * 60 * 1000;
const DEEP_AFTER_MS = 35 * 60 * 1000;
const MOVE_EVERY_MS = 60 * 1000;
const SLIDE_MS = 14 * 1000;

let last = Date.now();
let movedAt = 0;
let show = null;

const screen = () => document.getElementById('restScreen');
export const isResting = () => screen().classList.contains('visible');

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
    screen().classList.remove('visible', 'deep');
    stopSlides();
  }
  return was;
}

function shuffled(list) {
  const out = [...list];
  for (let i = out.length - 1; i > 0; i--) {
    const j = Math.floor(Math.random() * (i + 1));
    [out[i], out[j]] = [out[j], out[i]];
  }
  return out;
}

/** Une capture, puis deux images de jeux, et ainsi de suite */
export function slideList() {
  const shots = shuffled((state.clips || []).filter((c) => c.kind === 'image')).map((c) => ({ src: c.path, title: c.game }));
  const games = shuffled(getVisibleGames().filter((g) => g.hero_data_url)).map((g) => ({ src: g.hero_data_url, title: g.title }));
  const out = [];
  while (shots.length || games.length) out.push(...shots.splice(0, 1), ...games.splice(0, 2));
  return out;
}

async function startSlides() {
  stopSlides();
  if (prefs.saver !== 'images') return;
  const mine = { index: 0, timer: null };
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
      const old = [...box.children];
      box.append(img);
      requestAnimationFrame(() => requestAnimationFrame(() => img.classList.add('shown')));
      setTimeout(() => old.forEach((o) => o.remove()), 2600);
      document.getElementById('restTitle').textContent = slide.title;
    };
    img.src = slide.src;
  };
  next();
  mine.timer = setInterval(next, SLIDE_MS);
}

function stopSlides() {
  if (show) clearInterval(show.timer);
  show = null;
  document.getElementById('restSlides').replaceChildren();
  document.getElementById('restTitle').textContent = '';
}

export function checkIdle(now = Date.now()) {
  if (inUse()) {
    wakeUp();
    return;
  }
  if (now - last < REST_AFTER_MS) return;
  if (!isResting()) startSlides();
  // Personne depuis longtemps : la dalle se repose pour de bon
  if (now - last >= DEEP_AFTER_MS && !screen().classList.contains('deep')) {
    screen().classList.add('deep');
    stopSlides();
  }
  if (isResting() && now - movedAt < MOVE_EVERY_MS) return;
  movedAt = now;
  const clock = document.getElementById('restClock');
  clock.style.left = `${8 + Math.random() * 70}%`;
  clock.style.top = `${10 + Math.random() * 70}%`;
  screen().classList.add('visible');
}
