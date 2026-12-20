/* Mode nuit : volume réduit de moitié, menus muets et interface assombrie */
import { invokeBackend } from './backend.js';
import { showToast } from './feedback.js';
import { renderQuickMenu } from './quick-menu.js';
import { state } from './state.js';

const KEY = 'vesper.night';

export function loadNight() {
  try {
    state.night = JSON.parse(localStorage.getItem(KEY)) || null;
  } catch (_) {
    state.night = null;
  }
  show();
}

function show() {
  document.documentElement.classList.toggle('night', Boolean(state.night));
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
  state.night = before ? null : { from: null, to: null };
  show();
  remember();
  try {
    const volume = await invokeBackend('get_volume');
    if (volume && !before && state.night) {
      const to = Math.max(1, Math.round(volume.percent / 2));
      state.night = { from: volume.percent, to };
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
