/* Goûts de ce PC, gardés par la page : ambiance, démarrage, écran de veille, sons, fond, densité, Ambilight */
const KEY = 'vesper.prefs';
const DEFAULTS = {
  locale: 'auto',
  ambience: true,
  ambience_volume: 50, // 50 : le volume d'origine, 100 : le double
  ambience_mood: 'auto', // 'auto' (selon l'heure) | 'day' | 'evening'
  boot: true,
  saver: 'images',
  sounds: 'auto',
  backdrop: 'game',
  home_look: 'covers', // 'covers' | 'cinema' (l'image du jeu en grand)
  brand_logo: true,
  brand_name: true,
  density: 'auto', // 'auto' | 'compact' | 'standard' | 'tv' | 'large'
  contrast: false,
  motion: 'auto', // 'auto' (comme Windows) | 'reduced' | 'full'
  swap_confirm: false, // le bouton Retour valide, et l'inverse
  density_auto: true, // absent des réglages d'avant la taille automatique
  video_preview: true,
  ambilight: true,
  poster_badges: true,
  game_audio: 'off' // 'off' | 'preview' | 'theme'
};

export type Prefs = typeof DEFAULTS;

export function loadPrefs(stored: Partial<Prefs> | null): Prefs {
  const loaded = { ...DEFAULTS, ...stored };
  // « Standard » était la valeur par défaut, enregistrée avec le reste sans avoir été choisie
  if (stored && !stored.density_auto && stored.density === 'standard') loaded.density = 'auto';
  loaded.density_auto = true;
  return loaded;
}

function readStored() {
  try {
    return JSON.parse(localStorage.getItem(KEY)!);
  } catch (_) {
    return null;
  }
}

export const prefs = loadPrefs(readStored());

/** Pour une fenêtre qui n'est pas celle des réglages */
export function reloadPrefs() {
  Object.assign(prefs, loadPrefs(readStored()));
}

export function setPref<K extends keyof Prefs>(key: K, value: Prefs[K]) {
  prefs[key] = value;
  try {
    localStorage.setItem(KEY, JSON.stringify(prefs));
  } catch (_) {}
}

/** Animations réduites : le choix fait dans Accessibilité, sinon celui de Windows */
export function prefersReducedMotion() {
  if (prefs.motion !== 'auto') return prefs.motion === 'reduced';
  return Boolean(window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches);
}
