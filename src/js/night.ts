/* Mode nuit : volume réduit de moitié, menus muets et interface assombrie, jusqu'au matin */
import { refreshDualSenseLightbar } from './ambilight.js';
import { invokeBackend } from './backend.js';
import { showToast } from './feedback.js';
import { renderQuickMenu } from './quick-menu.js';
import { state } from './state.js';

const KEY = 'vesper.night';
const MORNING_HOUR = 8;

function nextMorning(now: number) {
  const morning = new Date(now);
  if (morning.getHours() >= MORNING_HOUR) morning.setDate(morning.getDate() + 1);
  return morning.setHours(MORNING_HOUR, 0, 0, 0);
}

export function loadNight() {
  try {
    state.night = JSON.parse(localStorage.getItem(KEY)!) || null;
  } catch (_) {
    state.night = null;
  }
  // Enregistré par une version qui ne l'arrêtait jamais
  if (state.night && !state.night.until) state.night.until = nextMorning(Date.now());
  show();
  if (nightIsOver(Date.now())) toggleNight();
}

const nightIsOver = (now: number) => Boolean(state.night) && now >= state.night!.until!;

/** Le matin, tout redevient normal. Pas pendant un jeu, un film ou une musique : le son monterait d'un coup */
export async function checkNight(now = Date.now()) {
  if (!nightIsOver(now) || document.hidden || !document.hasFocus() || state.overGame) return;
  if (state.music.now && state.music.now.playing) return;
  await toggleNight();
}

function show() {
  document.documentElement.classList.toggle('night', Boolean(state.night));
  refreshDualSenseLightbar();
}

function remember() {
  try {
    if (state.night) localStorage.setItem(KEY, JSON.stringify(state.night));
    else localStorage.removeItem(KEY);
  } catch (_) {}
}

export async function toggleNight() {
  const before = state.night;
  // Tout de suite à l'écran : le volume suit
  const until = nextMorning(Date.now());
  state.night = before ? null : { from: null, to: null, until };
  show();
  remember();
  try {
    const volume = await invokeBackend('get_volume');
    if (volume && !before && state.night) {
      const to = Math.max(1, Math.round(volume.percent / 2));
      state.night = { from: volume.percent, to, until };
      if (to < volume.percent) state.quickMenu.volume = await invokeBackend('change_volume', { delta: to - volume.percent });
    } else if (volume && before && before.from != null && volume.percent === before.to) {
      // Changé entre-temps à la main : on n'y touche plus
      state.quickMenu.volume = await invokeBackend('change_volume', { delta: before.from - volume.percent });
    }
    remember();
  } catch (err) {
    showToast(String(err), true);
  }
  if (state.quickMenu.open) renderQuickMenu();
}
