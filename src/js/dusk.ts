/* « Réduire la lumière bleue le soir » : à l'heure choisie, l'écran se réchauffe, les sons des menus et la barre lumineuse baissent, en une heure. Fini à 8 h.
   Seulement Vesper : ni les jeux, ni Windows. Le mode nuit (night.ts) reste à part */
import { prefs } from './prefs.js';

export const DUSK_HOURS = ['18', '19', '20', '21', '22', '23'];
const MORNING_HOUR = 8;
const FALL_MINUTES = 60;
const DAY_MINUTES = 24 * 60;
const QUIETEST = 0.45;

let shown = 0;
export const shownDusk = () => shown;

/** De 0, le jour, à 1, une heure après l'heure choisie */
export function duskLevel(now = new Date(Date.now())) {
  if (!DUSK_HOURS.includes(prefs.dusk)) return 0;
  const start = Number(prefs.dusk) * 60;
  const since = (now.getHours() * 60 + now.getMinutes() - start + DAY_MINUTES) % DAY_MINUTES;
  const night = MORNING_HOUR * 60 + DAY_MINUTES - start;
  return since >= night ? 0 : Math.min(1, since / FALL_MINUTES);
}

export function showDusk(level: number) {
  const root = document.documentElement;
  root.style.setProperty('--dusk', level.toFixed(3));
  // Au matin, le voile s'efface d'abord ; il est retiré au passage suivant
  root.classList.toggle('dusk', Boolean(level || shown));
  shown = level;
  applySoundsVolume();
}

/** Le volume choisi pour les effets sonores, baissé le soir */
export function applySoundsVolume() {
  window.VesperSounds.volume = ((1 - (1 - QUIETEST) * shown) * prefs.sounds_volume) / 50;
}
