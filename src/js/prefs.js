/* Goûts de ce PC, gardés par la page : ambiance, démarrage, écran de veille, sons, fond, densité, Ambilight */
const KEY = 'vesper.prefs';
const DEFAULTS = {
  locale: 'auto',
  ambience: true,
  boot: true,
  saver: 'images',
  sounds: 'auto',
  backdrop: 'game',
  density: 'standard',
  video_preview: true,
  ambilight: true,
  poster_badges: true,
  game_audio: 'off' // 'off' | 'preview' | 'theme'
};

export const prefs = { ...DEFAULTS };
try {
  Object.assign(prefs, JSON.parse(localStorage.getItem(KEY)));
} catch (_) {}

export function setPref(key, value) {
  prefs[key] = value;
  try {
    localStorage.setItem(KEY, JSON.stringify(prefs));
  } catch (_) {}
}
