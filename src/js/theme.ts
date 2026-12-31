/* Thèmes : couleurs, cadre, fond de l'accueil et timbre des sons */
import { ACCENTS, accentOfHue, HUE_STEP, hueOf, isAccent, readableAccent, rgbOf } from './accent.js';
import { checkAmbience } from './ambience.js';
import { ambienceVolumeHtml, dragLevel, nudgeAmbienceVolume, volumeText } from './ambience-volume.js';
import { clearGameAmbilight, refreshDualSenseLightbar, syncThemeLightbar } from './ambilight.js';
import { previewBoot } from './boot.js';
import { DUSK_HOURS, duskLevel, showDusk } from './dusk.js';
import { showToast } from './feedback.js';
import { escapeHtml, formatTime, safeCssUrl } from './format.js';
import { getVisibleItems } from './games.js';
import { renderStage } from './home.js';
import { getLocaleOptions, getLocalePref, setLocale, t } from './i18n.js';
import { asTheme, completeWallpaper, saveLook, shownBackdrop, wallpaperUrl } from './look.js';
import { importWallpaper, ownPicture } from './picture.js';
import { prefersReducedMotion, prefs, setPref } from './prefs.js';
import { isPro, proTag, requirePro } from './pro.js';
import type { Prefs } from './prefs.js';
import { saveProfile, state } from './state.js';
import { renderSettings } from './settings.js';
import { nudgeSoundsVolume, soundsVolumeHtml } from './sounds-volume.js';
import { applyTvMargin } from './tv-margin.js';
import { openShop } from './theme-shop.js';
import type { SettingsOption, SettingsRow, SettingValue, ThemeScene, ThemeSpec } from './types.js';

export const THEMES: ThemeSpec[] = [
  { id: 'nuit', get name() { return t('theme.name.nuit'); }, bg: '#0b0d11', surface: '#141820', accent: '#7db4ff', sounds: 'verre' },
  { id: 'crepuscule', get name() { return t('theme.name.crepuscule'); }, bg: '#170d13', surface: '#291820', accent: '#ffa27c', sounds: 'velours' },
  { id: 'foret', get name() { return t('theme.name.foret'); }, bg: '#09130f', surface: '#13231c', accent: '#85d7a8', sounds: 'bois' },
  { id: 'abysses', get name() { return t('theme.name.abysses'); }, bg: '#06111a', surface: '#0e2130', accent: '#62cbe8', sounds: 'verre' },
  { id: 'prune', get name() { return t('theme.name.prune'); }, bg: '#130d1e', surface: '#221834', accent: '#c1a3ff', sounds: 'velours' },
  { id: 'noir', get name() { return t('theme.name.noir'); }, bg: '#000000', surface: '#111214', accent: '#e8eaee', sounds: 'bois' }
];

export type Theme = ThemeSpec;
export type { ThemeScene };

const getSoundPacks = (): SettingsOption[] => [
  { value: 'auto', label: t('theme.sounds.auto') },
  { value: 'verre', label: t('theme.sounds.verre'), sub: t('theme.sounds.verre_sub') },
  { value: 'velours', label: t('theme.sounds.velours'), sub: t('theme.sounds.velours_sub') },
  { value: 'bois', label: t('theme.sounds.bois'), sub: t('theme.sounds.bois_sub') },
  { value: 'retro', label: t('theme.sounds.retro'), sub: t('theme.sounds.retro_sub') },
  { value: 'none', label: t('theme.sounds.none'), sub: t('theme.sounds.none_sub') }
];

const EVENING_HOUR = 20;
const MORNING_HOUR = 7;

/** De 20 h à 7 h. Pas `ambienceMood` : la musique du soir peut être choisie pour toute la journée */
function isEvening(now = new Date(Date.now())) {
  return now.getHours() >= EVENING_HOUR || now.getHours() < MORNING_HOUR;
}

/** Celui de la boutique, quand le joueur en a gardé un, puis ceux de Vesper */
const ownThemes = () => {
  const kept = state.profile.look && state.profile.look.theme;
  return kept ? [asTheme(kept), ...THEMES] : THEMES;
};
const themeOf = (id: string | null | undefined) => ownThemes().find((th) => th.id === id);
export const dayTheme = () => themeOf(state.profile.theme) || THEMES[0];
const eveningTheme = () => (isEvening() && themeOf(prefs.theme_evening)) || null;
let tryingTheme: Theme | null = null; // celui qu'on essaie depuis la boutique, même le soir
const currentTheme = () => tryingTheme || eveningTheme() || dayTheme();

/** Montre les couleurs d'un thème sans les enregistrer. Null : celles du joueur */
export function tryTheme(theme: Theme | null) {
  tryingTheme = theme;
  applyTheme();
}
const accentOf = (theme: Theme) => (isAccent(prefs.accent) ? readableAccent(prefs.accent, theme) : theme.accent);

export function areVesperSoundsMuted() {
  return state.globalProfile.menu_sounds === false || prefs.sounds === 'none';
}

export function syncSoundsMuted() {
  const muted = areVesperSoundsMuted();
  try {
    if (muted) localStorage.setItem('vesper.muted', '1');
    else localStorage.removeItem('vesper.muted');
  } catch (_) {}
  checkAmbience();
}

// Vue du canapé, l'interface doit être plus grande que sur le bureau
export function applyDensity() {
  const onTv = Boolean(state.tvStatus && state.tvStatus.tv_mode_active);
  const large = prefs.density === 'large';
  const density = prefs.density === 'auto' ? (onTv ? 'tv' : 'standard') : large ? 'tv' : prefs.density;
  const root = document.documentElement;
  root.classList.toggle('size-large', large);
  if (root.dataset.density !== density) root.dataset.density = density;
  applyTvMargin();
}

function applyThemeSurface(theme: Theme) {
  const root = document.documentElement;
  const colors = { bg: theme.bg, surface: theme.surface, accent: accentOf(theme) };
  const channels: Record<string, string> = {};
  for (const [part, color] of Object.entries(colors)) {
    channels[part] = rgbOf(color).join(' ');
    root.style.setProperty(`--${part}`, color);
    root.style.setProperty(`--${part}-rgb`, channels[part]);
  }
  try {
    localStorage.setItem(
      'vesper.theme_vars',
      JSON.stringify({ accent: colors.accent, accentRgb: channels.accent, surfaceRgb: channels.surface, bgRgb: channels.bg })
    );
  } catch (_) {}
  root.dataset.backdrop = shownBackdrop();
  root.dataset.frame = prefs.frame;
  root.dataset.shape = prefs.shape;
  // Avec 'auto', le cadre garde sa teinte claire (01-base.css)
  root.dataset.outline = isAccent(prefs.outline) ? 'custom' : prefs.outline;
  if (isAccent(prefs.outline)) root.style.setProperty('--outline', prefs.outline);
  else root.style.removeProperty('--outline');
  if (prefs.ambilight === false) clearGameAmbilight();
  else if (!root.classList.contains('has-game-accent')) syncThemeLightbar(); // la couleur du jeu passe devant
  if (prefs.sounds !== 'none') {
    window.VesperSounds.pack = prefs.sounds === 'auto' ? theme.sounds : prefs.sounds;
  }
}

/** « Réduire la lumière bleue le soir ». Pendant un jeu, la barre lumineuse est à lui */
function applyDusk(level = duskLevel()) {
  showDusk(level);
  if (!document.hidden && !state.overGame && !state.tvStatus.active_game_title) refreshDualSenseLightbar();
}

let shown: string | null = null; // le thème affiché
let clock: ReturnType<typeof setInterval> | null = null;

export function applyTheme() {
  const theme = currentTheme();
  const root = document.documentElement;
  shown = theme.id;
  if (!clock) {
    clock = setInterval(checkEvening, 30000);
    if (clock && typeof clock.unref === 'function') clock.unref();
    document.addEventListener('visibilitychange', checkEvening);
  }
  applyThemeSurface(theme);
  completeWallpaper(redraw);
  root.dataset.brand = prefs.brand_logo ? (prefs.brand_name ? 'both' : 'logo') : prefs.brand_name ? 'name' : 'none';
  root.classList.toggle('high-contrast', prefs.contrast);
  root.classList.toggle('reduced-motion', prefersReducedMotion());
  applyDensity();
  syncSoundsMuted();
  applyDusk();
}

function redraw() {
  applyTheme();
  renderStage();
}

/** L'heure du thème du soir, ou du retour au jour : un fondu de tout l'écran, jamais pendant qu'on choisit autre chose */
export function checkEvening() {
  if (!state.settings.picker) applyDusk();
  if (currentTheme().id === shown || state.settings.picker) return;
  const fades = typeof document.startViewTransition === 'function' && !document.hidden && !state.overGame && !prefersReducedMotion();
  if (fades) document.startViewTransition(applyTheme);
  else applyTheme();
}

/** Aperçu en direct : l'accueil montre le choix, rien n'est enregistré avant de valider */
function tried<K extends keyof Prefs>(key: K, live: boolean | 'left' | 'right' = 'right') {
  const saved = prefs[key];
  const show = (value: Prefs[K]) => {
    prefs[key] = value;
    redraw();
  };
  return { live, preview: show, cancelPreview: () => show(saved) };
}

const previewTheme = (id: string) => applyThemeSurface(themeOf(id) || dayTheme());

export function previewSoundPack(pack: string) {
  if (pack === 'none') return;
  const resolved = pack === 'auto' ? currentTheme().sounds : pack;
  window.VesperSounds.pack = resolved;
  if (!areVesperSoundsMuted() && !state.night) {
    window.VesperSounds.play('open');
  }
}

/** Une ligne de Réglages pour un goût de ce PC */
export const prefRow = (key: keyof Prefs, rest: SettingsRow): SettingsRow => ({
  id: key,
  value: prefs[key],
  set: (value: SettingValue) => {
    setPref(key, value);
    applyTheme();
  },
  ...rest
});

/** Un goût qui suit le joueur, voir look.ts */
const lookRow = (key: 'shape' | 'outline' | 'frame', rest: SettingsRow): SettingsRow =>
  prefRow(key, {
    ...tried(key),
    ...rest,
    set: (value: SettingValue) => {
      prefs[key] = value;
      saveLook();
      applyTheme();
    }
  });

export const densityRow = () =>
  prefRow('density', {
    label: t('settings.density'),
    hint: t('settings.density_hint'),
    options: ['auto', 'compact', 'standard', 'tv', 'large'].map((value) => ({
      value,
      label: t(`theme.density.${value}`),
      sub: t(`theme.density.${value}_sub`)
    }))
  });

export function getSoundRows(): SettingsRow[] {
  return [
    {
      id: 'menu_sounds',
      label: t('settings.sounds'),
      hint: t('settings.sounds_hint'),
      toggle: true,
      value: !areVesperSoundsMuted(),
      set: (on: boolean) => {
        state.globalProfile.menu_sounds = Boolean(on);
        if (on && prefs.sounds === 'none') setPref('sounds', 'auto');
        applyTheme();
      }
    },
    ...(areVesperSoundsMuted()
      ? []
      : [{ id: 'sounds_volume', label: t('settings.sounds_volume'), hint: t('settings.sounds_volume_hint'), level: { html: soundsVolumeHtml, nudge: nudgeSoundsVolume }, text: volumeText('sounds_volume') }]),
    prefRow('ambience', {
      label: t('settings.ambience'),
      hint: t('settings.ambience_hint'),
      toggle: true
    }),
    ...(prefs.ambience
      ? [
          { id: 'ambience_volume', label: t('settings.ambience_volume'), level: { html: ambienceVolumeHtml, nudge: nudgeAmbienceVolume }, text: volumeText('ambience_volume') },
          prefRow('ambience_mood', {
            label: t('settings.ambience_mood'),
            hint: t('settings.ambience_mood_hint'),
            options: ['auto', 'day', 'evening'].map((value) => ({ value, label: t(`settings.ambience_mood.${value}`) }))
          })
        ]
      : []),
    prefRow('sounds', {
      label: t('settings.sound_pack'),
      options: getSoundPacks(),
      preview: previewSoundPack,
      cancelPreview: applyTheme
    }),
    prefRow('game_audio', {
      label: t('settings.game_audio'),
      hint: t('settings.game_audio_hint'),
      options: [
        { value: 'off', label: t('theme.game_audio.off') },
        { value: 'preview', label: t('theme.game_audio.preview') },
        { value: 'theme', label: t('theme.game_audio.theme'), sub: t('theme.game_audio.theme_sub') }
      ]
    })
  ];
}

/* Un petit accueil dessiné : en-tête, jaquettes, boutons et détails, avec les couleurs et le style du choix */

export function sceneHtml({ theme = currentTheme(), accent = accentOf(theme), outline = prefs.outline, covers = [], image, ...look }: ThemeScene = {}) {
  const data = Object.entries(look).map(([key, value]) => ` data-${key}="${value}"`);
  const url = image ? safeCssUrl(image) : 'none';
  // Sans couleur choisie, le cadre du dessin reprend celle du thème dessiné
  const line = isAccent(outline) ? outline : outline === 'auto' ? 'initial' : accent;
  const style = `--bg:${theme.bg};--surface:${theme.surface};--accent:${accent};--outline:${line};--shot:${url}`;
  const cards = Array.from({ length: look.look === 'grid' ? 15 : 4 }, (_, i) => (covers[i] ? `<b style="${escapeHtml(`background-image:${safeCssUrl(covers[i])}`)}"></b>` : '<b></b>')).join('');
  return `<span class="scene" aria-hidden="true"${data.join('')} style="${escapeHtml(style)}"><i class="scene-back"></i><i class="scene-tabs"></i><i class="scene-cards">${cards}</i><i class="scene-play"></i><i class="scene-info"></i></span>`;
}

const sceneOption = (key: string, value: string, scene: ThemeScene, sub = true) => ({
  value,
  label: t(`${key}.${value}`),
  sub: sub ? t(`${key}.${value}_sub`) : '',
  scene
});

const themeOption = (theme: Theme) => ({ value: theme.id, label: theme.name, color: theme.accent, scene: { theme } });

/** L'image du jeu choisi, et la dernière capture : le fond se choisit sur ce qu'on verra vraiment */
function backdropOptions(): SettingsOption[] {
  const chosen = getVisibleItems()[state.selectedIndex];
  const game = (chosen && chosen.game && chosen.game.hero_data_url ? chosen.game : state.games.find((g) => g.hero_data_url)) || null;
  const capture = (state.clips || []).find((c) => c.kind === 'image');
  const hero = game ? game.hero_data_url : null;
  const images: Record<string, string | null | undefined> = { game: hero, soft: hero, captures: (capture && capture.path) || hero };
  const usual = ['game', 'soft', 'captures', 'color'].map((value) =>
    sceneOption('theme.backdrop', value, { backdrop: value, image: images[value] }, value === 'captures')
  );
  return [...usual, ...wallpaperOptions()];
}

const scenic = (image: string): ThemeScene => ({ backdrop: 'wallpaper', image });

/** Les fonds de la boutique, celui du thème gardé même s'il n'y est plus, et l'image du joueur */
function wallpaperOptions(): SettingsOption[] {
  const kept = state.profile.look && state.profile.look.theme;
  const themes = [...(kept && !state.themes.some((th) => th.id === kept.id) ? [kept] : []), ...state.themes];
  const own = prefs.wallpaper_picture;
  return [
    ...themes
      .filter((th) => th.wallpaper)
      .map((th) => ({
        value: th.wallpaper,
        label: needsPro(th.wallpaper) ? proTag(asTheme(th).name) : asTheme(th).name,
        sub: t('theme.backdrop.wallpaper_sub'),
        locked: needsPro(th.wallpaper),
        scene: scenic(wallpaperUrl(th.wallpaper))
      })),
    ...(own ? [{ value: 'own', label: t('theme.backdrop.own'), scene: scenic(ownPicture(own)) }] : []),
    { value: 'import', label: proTag(t(own ? 'theme.backdrop.import_other' : 'theme.backdrop.import')), sub: t('theme.backdrop.import_sub'), locked: !isPro() }
  ];
}

/** Un fond Pro déjà gardé reste au joueur */
export function needsPro(wallpaper: string) {
  const theme = state.themes.find((th) => th.wallpaper === wallpaper);
  const kept = state.profile.look && state.profile.look.theme;
  return Boolean(theme && theme.pro && !isPro() && !(kept && kept.id === theme.id));
}

/** De quoi choisir un fond, dans les Réglages ou la boutique. `show` le met sur l'accueil sans rien enregistrer, `cancel` remet celui d'avant */
export function backdropChoice() {
  const saved = { backdrop: prefs.backdrop, wallpaper: prefs.wallpaper };
  const show = (value: string) => {
    const usual = ['game', 'soft', 'captures', 'color'].includes(value);
    Object.assign(prefs, value === 'import' ? saved : usual ? { ...saved, backdrop: value } : { backdrop: 'wallpaper', wallpaper: value });
    redraw();
  };
  const cancel = () => {
    Object.assign(prefs, saved);
    redraw();
  };
  return { value: saved.backdrop === 'wallpaper' ? saved.wallpaper : saved.backdrop, options: backdropOptions(), show, cancel };
}

function backdropRow(): SettingsRow {
  const { value: current, options, show, cancel } = backdropChoice();
  return {
    id: 'backdrop',
    label: t('settings.backdrop'),
    value: current,
    options,
    live: 'right',
    preview: show,
    cancelPreview: cancel,
    set: (value: SettingValue) => {
      if (value === 'import' || needsPro(value)) {
        cancel();
        if (requirePro()) chooseWallpaper();
        return;
      }
      show(value);
      saveLook();
    }
  };
}

/** L'image choisie dans Windows devient le fond de ce joueur */
async function chooseWallpaper() {
  try {
    const id = await importWallpaper();
    if (!id) return;
    Object.assign(prefs, { backdrop: 'wallpaper', wallpaper: 'own', wallpaper_picture: id });
    saveLook();
    redraw();
    if (state.settings.mode) renderSettings();
  } catch (err) {
    showToast(String(err), true);
  }
}

export const languageRow = (): SettingsRow => ({
  id: 'language',
  label: t('settings.language'),
  value: getLocalePref(),
  options: getLocaleOptions(),
  set: (value: SettingValue) => {
    setLocale(value);
    if (typeof window !== 'undefined' && typeof window.dispatchEvent === 'function') {
      window.dispatchEvent(new CustomEvent('vesper:locale-changed'));
    }
  }
});

/* Couleur d'accent */

const isCustom = () => isAccent(prefs.accent) && !ACCENTS.some((a) => a.color === prefs.accent);
/** Au premier essai, la teinte part de la couleur déjà là */
const customAccent = () => (isCustom() ? prefs.accent : accentOfHue(hueOf(accentOf(currentTheme()))));
const hue = () => hueOf(customAccent());

const accentHueHtml = () => `<div class="level-slider hue-slider" data-accent-hue role="slider" aria-label="${escapeHtml(t('settings.accent_hue'))}" aria-valuemin="0" aria-valuemax="${360 - HUE_STEP}" aria-valuenow="${hue()}">
      <div class="level-track"><i style="width:${hue() / 3.6}%"></i></div>
      <span class="swatch"></span>
    </div>
    <p class="set-note">${escapeHtml(t('settings.accent_hue_note'))}</p>`;

/** Le temps de choisir, la couleur du jeu laisse la place à celle qu'on essaie */
function showAccent(value: string) {
  prefs.accent = value;
  applyTheme();
  clearGameAmbilight();
}

let hueTimer: ReturnType<typeof setTimeout> | undefined;

function setHue(degrees: number) {
  setPref('accent', accentOfHue(degrees));
  // Enregistrée chez le joueur une fois la teinte choisie, pas à chaque cran
  clearTimeout(hueTimer);
  hueTimer = setTimeout(saveLook, 400);
  showAccent(prefs.accent);
  document.querySelectorAll<HTMLElement>('[data-accent-hue]').forEach((el) => {
    el.setAttribute('aria-valuenow', String(degrees));
    el.querySelector<HTMLElement>('i')!.style.width = `${degrees / 3.6}%`;
  });
}

const dragHue = (e: PointerEvent) =>
  dragLevel(e, '[data-accent-hue]', (percent) =>
    setHue(Math.max(0, Math.min(360 - HUE_STEP, Math.round((percent * 3.6) / HUE_STEP) * HUE_STEP)))
  );

/** Les teintes tournent en rond : après la dernière, la première */
function nudgeHue(action: string) {
  const steps: Record<string, number> = { left: -HUE_STEP, right: HUE_STEP };
  const step = steps[action];
  if (step) setHue((hue() + step + 360) % 360);
}

function accentRow(): SettingsRow {
  const saved = prefs.accent;
  const custom = customAccent();
  const picked = (value: string) => (value === 'custom' ? custom : value);
  return {
    id: 'accent',
    label: t('settings.accent'),
    hint: t(prefs.ambilight === false ? 'settings.accent_hint' : 'settings.accent_hint_game'),
    note: prefs.ambilight === false ? '' : t('settings.accent_note_game'),
    grid: 4,
    live: 'right',
    value: isCustom() ? 'custom' : ACCENTS.some((a) => a.color === saved) ? saved : 'theme',
    options: [
      { value: 'theme', label: t('theme.accent.theme'), color: currentTheme().accent },
      ...ACCENTS.map(({ id, color }) => ({ value: color, label: t(`theme.accent.${id}`), color })),
      { value: 'custom', label: t('theme.accent.custom'), color: custom, wheel: true, level: { html: accentHueHtml, nudge: nudgeHue, drag: dragHue } }
    ],
    preview: (value: SettingValue) => showAccent(picked(value)),
    cancelPreview: () => showAccent(saved),
    set: (value: SettingValue) => {
      prefs.accent = picked(value);
      saveLook();
      applyTheme();
    }
  };
}

/** Le cadre autour de ce qui est choisi : teinté tout seul, de la couleur du thème ou du jeu, ou d'une autre */
function outlineRow(): SettingsRow {
  const game = document.documentElement.style.getPropertyValue('--game-accent').trim();
  const accent = accentOf(currentTheme());
  return lookRow('outline', {
    id: 'outline',
    label: t('settings.outline'),
    hint: t('settings.outline_hint'),
    grid: 4,
    options: [
      { value: 'auto', label: t('theme.outline.auto'), color: '#f5f6f8' },
      { value: 'theme', label: t('theme.outline.theme'), color: accent },
      { value: 'game', label: t('theme.outline.game'), color: game || accent },
      ...ACCENTS.map(({ id, color }) => ({ value: color, label: t(`theme.accent.${id}`), color }))
    ]
  });
}

export function getThemeRows(): SettingsRow[] {
  const evening = eveningTheme();
  const look = { frame: prefs.frame };
  return [
    { id: 'theme_shop', label: t('shop.title'), hint: t('shop.hint'), run: openShop },
    {
      id: 'theme',
      label: t('settings.theme'),
      hint: evening && evening !== dayTheme() ? t('settings.theme_hint_evening', { theme: evening.name }) : t('settings.theme_hint'),
      value: dayTheme().id,
      options: ownThemes().map(themeOption),
      live: 'right',
      preview: previewTheme,
      cancelPreview: applyTheme,
      set: (value: SettingValue) => {
        state.profile.theme = value;
        saveProfile();
        applyTheme();
      }
    },
    prefRow('theme_evening', {
      id: 'theme_evening',
      label: t('settings.theme_evening'),
      hint: t('settings.theme_evening_hint'),
      options: [{ value: 'none', label: t('theme.evening.none'), sub: t('theme.evening.none_sub'), scene: { theme: dayTheme() } }, ...THEMES.map(themeOption)],
      live: 'right',
      preview: previewTheme,
      cancelPreview: applyTheme
    }),
    prefRow('dusk', {
      id: 'dusk',
      label: proTag(t('settings.dusk')),
      hint: t('settings.dusk_hint'),
      options: [{ value: 'off', label: t('theme.dusk.off') }, ...DUSK_HOURS.map((hour) => ({ value: hour, label: formatTime(new Date(2026, 0, 1, Number(hour))) }))],
      // Une heure choisie se montre comme en pleine soirée
      live: 'right',
      preview: (value: SettingValue) => applyDusk(value === 'off' ? 0 : 1),
      cancelPreview: () => applyDusk(),
      set: (value: SettingValue) => {
        if (value !== 'off' && !requirePro()) {
          applyDusk();
          return;
        }
        setPref('dusk', value);
        applyDusk();
      }
    }),
    accentRow(),
    prefRow('ambilight', {
      id: 'ambilight',
      label: t('settings.ambilight'),
      hint: t('settings.ambilight_hint'),
      toggle: true
    }),
    outlineRow(),
    lookRow('frame', {
      id: 'frame',
      label: t('settings.frame'),
      hint: t('settings.frame_hint'),
      options: ['glow', 'thin', 'flat'].map((frame) => sceneOption('theme.frame', frame, { ...look, frame }))
    })
  ];
}

const brandOf = () => document.documentElement.dataset.brand;

/** Ce que l'accueil montre. `look` : la présentation, qui vient d'arrange.js */
export function getHomeLookRows(look: SettingsRow): SettingsRow[] {
  return [
    {
      ...look,
      ...tried('home_look'),
      options: (look.options || []).map((o) => ({ ...o, scene: { look: o.value } }))
    },
    prefRow('home_info', {
      ...tried('home_info', 'left'),
      id: 'home_info',
      label: t('settings.home_info'),
      hint: t('settings.home_info_hint'),
      options: ['full', 'short', 'none'].map((info) => sceneOption('theme.home_info', info, { info }))
    }),
    backdropRow(),
    lookRow('shape', {
      id: 'shape',
      label: t('settings.shape'),
      hint: t('settings.shape_hint'),
      options: ['portrait', 'square'].map((shape) => sceneOption('theme.shape', shape, { shape }))
    }),
    prefRow('poster_badges', {
      label: t('settings.poster_badges'),
      hint: t('settings.poster_badges_hint'),
      toggle: true
    }),
    prefRow('video_preview', {
      label: t('settings.video_preview'),
      hint: t('settings.video_preview_hint'),
      toggle: true
    })
  ];
}

export function getBootRows(): SettingsRow[] {
  return [
    {
      id: 'boot',
      label: t('settings.boot'),
      value: prefs.boot ? prefs.boot_style : 'none',
      options: ['full', 'short', 'none'].map((value) => ({ value, label: t(`theme.boot.${value}`), sub: t(`theme.boot.${value}_sub`) })),
      set: (value: SettingValue) => {
        setPref('boot', value !== 'none');
        if (value !== 'none') setPref('boot_style', value);
      }
    },
    ...(prefs.boot
      ? [
          prefRow('boot_sound', { id: 'boot_sound', label: t('settings.boot_sound'), hint: t('settings.boot_sound_hint'), toggle: true }),
          ...(prefersReducedMotion() ? [] : [{ id: 'boot_replay', label: t('settings.boot_replay'), hint: t('settings.boot_replay_hint'), run: previewBoot }])
        ]
      : []),
    prefRow('saver', {
      label: t('settings.saver'),
      hint: t('settings.saver_hint'),
      options: [
        { value: 'images', label: t('theme.saver.images'), sub: t('theme.saver.images_sub') },
        { value: 'black', label: t('theme.saver.black'), sub: t('theme.saver.black_sub') }
      ]
    })
  ];
}

/** Le logo et le nom, en haut à gauche */
export const brandRow = (): SettingsRow => ({
  id: 'brand',
  label: t('settings.brand'),
  hint: t('settings.brand_hint'),
  value: brandOf(),
  options: ['both', 'logo', 'name', 'none'].map((value) => ({ value, label: t(`theme.brand.${value}`) })),
  ...triedBrand(),
  set: (value: SettingValue) => {
    setPref('brand_logo', value === 'both' || value === 'logo');
    setPref('brand_name', value === 'both' || value === 'name');
    applyTheme();
  }
});

function triedBrand() {
  const show = (value: string) => {
    document.documentElement.dataset.brand = value;
  };
  return { live: 'right' as const, preview: show, cancelPreview: applyTheme };
}
