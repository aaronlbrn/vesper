/* L'apparence d'un joueur : forme des jaquettes, contour, cadre, fond et couleur, et le thème pris dans la boutique.
   `prefs` dit ce qui est affiché, `state.profile.look` ce qui est enregistré */
import { invokeBackend } from './backend.js';
import { getLocale } from './i18n.js';
import { ownPicture } from './picture.js';
import { prefs, savePrefs, usualPrefs } from './prefs.js';
import { saveProfile, state } from './state.js';
import type { Look, ShopTheme } from './backend-types.js';
import type { Prefs } from './prefs.js';
import type { ThemeSpec } from './types.js';

const lookOf = (from: Prefs, theme: ShopTheme | null): Look => ({
  shape: from.shape,
  outline: from.outline,
  frame: from.frame,
  backdrop: from.backdrop,
  wallpaper: from.wallpaper,
  picture: from.wallpaper_picture,
  accent: from.accent,
  home: from.home_look,
  theme
});

/** Ce qui est à l'écran */
export const lookFromPrefs = () => lookOf(prefs, (state.profile.look && state.profile.look.theme) || null);

/** Celle d'un nouveau joueur */
export const usualLook = () => lookOf(usualPrefs, null);

/** La disposition apportée par un thème part avec lui. Celle qu'on a choisie soi-même reste */
function keptHome() {
  const theme = state.profile.look && state.profile.look.theme;
  return theme && theme.home === prefs.home_look ? usualPrefs.home_look : prefs.home_look;
}

/** Une apparence complète, avec les couleurs d'un thème. L'image du joueur reste à lui, même quand un autre fond la remplace */
export const lookOfTheme = (theme: ShopTheme | null): Look => ({
  ...usualLook(),
  picture: prefs.wallpaper_picture,
  home: (theme && theme.home) || keptHome(),
  ...(theme && { shape: theme.shape, outline: theme.outline, frame: theme.frame, backdrop: theme.backdrop, wallpaper: theme.wallpaper, theme })
});

/** Montre une apparence, sans rien enregistrer. Un choix vide est celui d'origine */
export function showLook(look: Look) {
  prefs.shape = look.shape || usualPrefs.shape;
  prefs.outline = look.outline || usualPrefs.outline;
  prefs.frame = look.frame || usualPrefs.frame;
  prefs.backdrop = look.backdrop || usualPrefs.backdrop;
  prefs.wallpaper = look.wallpaper || usualPrefs.wallpaper;
  prefs.wallpaper_picture = look.picture || usualPrefs.wallpaper_picture;
  prefs.accent = look.accent || usualPrefs.accent;
  prefs.home_look = look.home || usualPrefs.home_look;
}

/** Ce qui est à l'écran devient celui du joueur */
export function saveLook(look = lookFromPrefs()) {
  savePrefs();
  askForSquares();
  if (JSON.stringify(look) === JSON.stringify(state.profile.look)) return;
  state.profile.look = look;
  saveProfile();
}

/** Un thème de la boutique ou de Vesper est gardé, avec tout ce qu'il montre */
export function keepLook(id: string, theme: ShopTheme | null) {
  state.profile.theme = id;
  state.profile.look = lookOf(prefs, theme);
  savePrefs();
  askForSquares();
  saveProfile();
}

let squares = false;

/** Des images carrées ne sont cherchées sur SteamGridDB que si elles sont affichées */
export function askForSquares() {
  const on = prefs.shape === 'square';
  if (on === squares) return;
  squares = on;
  invokeBackend('want_square_covers', { on }).catch(() => (squares = !on));
}

/** Un thème de la boutique, comme ceux de Vesper */
export const asTheme = ({ id, names, bg, surface, accent, sounds }: ShopTheme): ThemeSpec => ({
  id,
  get name() {
    return names[getLocale()] || names.en;
  },
  bg,
  surface,
  accent,
  sounds
});

/* Les fonds de la boutique : téléchargés une fois, puis lus sur ce PC */

const RETRY_MS = 60000;
const here = new Set<string>();
const coming = new Map<string, Promise<boolean>>();
const missed = new Map<string, number>();

export const wallpaperUrl = (name: string) => `http://vesper-art.localhost/wallpaper/${name}?v=1`;

export const hasWallpaper = (name: string) => here.has(name);

/** Vrai quand ce fond n'a pas pu être téléchargé */
export const isMissingWallpaper = (name: string) => missed.has(name) && !here.has(name);

/** Vrai quand ce fond peut être montré */
export function bringWallpaper(name: string): Promise<boolean> {
  if (here.has(name)) return Promise.resolve(true);
  if (!name || Date.now() - (missed.get(name) ?? -RETRY_MS) < RETRY_MS) return Promise.resolve(false);
  const known = coming.get(name);
  if (known) return known;
  const asked = invokeBackend('bring_wallpaper', { name })
    .then(
      () => Boolean(here.add(name)),
      () => {
        missed.set(name, Date.now());
        return false;
      }
    )
    .finally(() => coming.delete(name));
  coming.set(name, asked);
  return asked;
}

/** Le fond choisi à la place de l'image du jeu. Null : il n'y en a pas, ou il n'est pas encore là */
export function wallpaperSrc(): string | null {
  if (prefs.backdrop !== 'wallpaper') return null;
  if (prefs.wallpaper === 'own') return prefs.wallpaper_picture ? ownPicture(prefs.wallpaper_picture, true) : null;
  return here.has(prefs.wallpaper) ? wallpaperUrl(prefs.wallpaper) : null;
}

/** Sans son image, un fond choisi laisse la place aux couleurs du thème */
export const shownBackdrop = () => (prefs.backdrop === 'wallpaper' && !wallpaperSrc() ? 'color' : prefs.backdrop);

/** Va chercher le fond choisi s'il manque, puis redessine */
export async function completeWallpaper(redraw: () => void) {
  const { backdrop, wallpaper } = prefs;
  if (backdrop !== 'wallpaper' || wallpaper === 'own' || here.has(wallpaper)) return;
  if ((await bringWallpaper(wallpaper)) && prefs.backdrop === backdrop && prefs.wallpaper === wallpaper) redraw();
}

/** Le catalogue connu de ce PC. `fresh` : demande aussi à GitHub, seulement quand la boutique s'ouvre */
export async function loadThemes(fresh = false) {
  const themes = await invokeBackend(fresh ? 'refresh_theme_catalog' : 'theme_catalog').catch(() => null);
  if (themes) state.themes = themes;
  return Boolean(themes);
}
