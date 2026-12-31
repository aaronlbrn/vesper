/* Goûts de ce PC, gardés par la page : ambiance, démarrage, écran de veille, sons, fond, densité, Ambilight */
import { keepInPage } from './page-store.js';

const KEY = 'vesper.prefs';
const DEFAULTS = {
  locale: 'auto',
  ambience: true,
  ambience_volume: 50, // 50 : le volume d'origine, 100 : le double
  ambience_mood: 'auto', // 'auto' (selon l'heure) | 'day' | 'evening'
  boot: true,
  boot_style: 'full', // 'full' | 'short' : la durée de l'animation de démarrage
  boot_sound: true,
  saver: 'images',
  sounds: 'auto',
  sounds_volume: 50, // les effets sonores. 50 : le volume d'origine, 100 : le double
  shape: 'portrait', // 'portrait' | 'square' : les jaquettes de l'accueil et de la bibliothèque
  outline: 'auto', // 'auto' (clair, teinté par le jeu) | 'theme' | 'game' | '#rrggbb' : la couleur du cadre
  backdrop: 'game', // 'game' | 'captures' (ses propres captures) | 'soft' | 'color' | 'wallpaper'
  wallpaper: '', // le fond quand backdrop vaut 'wallpaper' : 'own' ou un de la boutique, voir look.ts
  wallpaper_picture: '', // l'image du joueur, gardée même quand un autre fond la remplace
  accent: 'theme', // 'theme' | '#rrggbb'
  frame: 'glow', // 'glow' | 'thin' | 'flat' : le cadre autour de ce qui est choisi
  theme_evening: 'none', // 'none' | le thème qui prend la place de l'autre le soir
  dusk: 'off', // 'off' | '18'…'23' : l'heure où la lumière bleue baisse, voir dusk.ts
  home_info: 'short', // 'full' | 'short' | 'none' : ce qui est dit du jeu à droite de l'accueil
  notify: 'all', // 'all' | 'important' | 'none'
  home_look: 'covers', // 'covers' | 'cinema' | 'console' | 'grid' | 'minimal' : la disposition de l'accueil, voir home-looks.ts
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
export const usualPrefs: Readonly<Prefs> = DEFAULTS;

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
  savePrefs();
}

export function savePrefs() {
  keepInPage(KEY, JSON.stringify(prefs));
}

/** Animations réduites : le choix fait dans Accessibilité, sinon celui de Windows */
export function prefersReducedMotion() {
  if (prefs.motion !== 'auto') return prefs.motion === 'reduced';
  return Boolean(window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches);
}
