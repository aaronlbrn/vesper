/* Thèmes : couleurs, fond de l'accueil et timbre des sons */
import { checkAmbience } from './ambience.js';
import { ambienceVolumeHtml, ambienceVolumeText, nudgeAmbienceVolume } from './ambience-volume.js';
import { clearGameAmbilight, syncThemeLightbar } from './ambilight.js';
import { getLocaleOptions, getLocalePref, setLocale, t } from './i18n.js';
import { prefersReducedMotion, prefs, setPref } from './prefs.js';
import type { Prefs } from './prefs.js';
import { saveProfile, state } from './state.js';
import { applyTvMargin } from './tv-margin.js';
import type { SettingsOption, SettingsRow, SettingValue } from './types.js';

export const THEMES = [
  { id: 'nuit', get name() { return t('theme.name.nuit'); }, bg: '#0b0d11', surface: '#141820', accent: '#7db4ff', sounds: 'verre' },
  { id: 'crepuscule', get name() { return t('theme.name.crepuscule'); }, bg: '#170d13', surface: '#291820', accent: '#ffa27c', sounds: 'velours' },
  { id: 'foret', get name() { return t('theme.name.foret'); }, bg: '#09130f', surface: '#13231c', accent: '#85d7a8', sounds: 'bois' },
  { id: 'abysses', get name() { return t('theme.name.abysses'); }, bg: '#06111a', surface: '#0e2130', accent: '#62cbe8', sounds: 'verre' },
  { id: 'prune', get name() { return t('theme.name.prune'); }, bg: '#130d1e', surface: '#221834', accent: '#c1a3ff', sounds: 'velours' },
  { id: 'noir', get name() { return t('theme.name.noir'); }, bg: '#000000', surface: '#111214', accent: '#e8eaee', sounds: 'bois' }
];

export type Theme = (typeof THEMES)[number];

const getBackdrops = (): SettingsOption[] => [
  { value: 'game', label: t('theme.backdrop.game') },
  { value: 'soft', label: t('theme.backdrop.soft') },
  { value: 'color', label: t('theme.backdrop.color') }
];

const getSoundPacks = (): SettingsOption[] => [
  { value: 'auto', label: t('theme.sounds.auto') },
  { value: 'verre', label: t('theme.sounds.verre'), sub: t('theme.sounds.verre_sub') },
  { value: 'velours', label: t('theme.sounds.velours'), sub: t('theme.sounds.velours_sub') },
  { value: 'bois', label: t('theme.sounds.bois'), sub: t('theme.sounds.bois_sub') },
  { value: 'retro', label: t('theme.sounds.retro'), sub: t('theme.sounds.retro_sub') },
  { value: 'none', label: t('theme.sounds.none'), sub: t('theme.sounds.none_sub') }
];

const currentTheme = () => THEMES.find((t) => t.id === state.profile.theme) || THEMES[0];
const channels = (hex: string) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16)).join(' ');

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

function applyThemeSurface(theme: Theme, backdrop = prefs.backdrop, soundPref = prefs.sounds) {
  const root = document.documentElement;
  for (const part of ['bg', 'surface', 'accent'] as const) {
    root.style.setProperty(`--${part}`, theme[part]);
    root.style.setProperty(`--${part}-rgb`, channels(theme[part]));
  }
  try {
    localStorage.setItem(
      'vesper.theme_vars',
      JSON.stringify({
        accent: theme.accent,
        accentRgb: channels(theme.accent),
        surfaceRgb: channels(theme.surface),
        bgRgb: channels(theme.bg)
      })
    );
  } catch (_) {}
  root.dataset.backdrop = backdrop;
  if (prefs.ambilight === false) clearGameAmbilight();
  else syncThemeLightbar();
  if (soundPref !== 'none') {
    window.VesperSounds.pack = soundPref === 'auto' ? theme.sounds : soundPref;
  }
}

export function applyTheme() {
  const theme = currentTheme();
  const root = document.documentElement;
  applyThemeSurface(theme, prefs.backdrop, prefs.sounds);
  root.dataset.brand = prefs.brand_logo ? (prefs.brand_name ? 'both' : 'logo') : prefs.brand_name ? 'name' : 'none';
  root.classList.toggle('high-contrast', prefs.contrast);
  root.classList.toggle('reduced-motion', prefersReducedMotion());
  applyDensity();
  syncSoundsMuted();
}

export function previewTheme(themeId: string) {
  const theme = THEMES.find((th) => th.id === themeId);
  if (theme) applyThemeSurface(theme, prefs.backdrop, prefs.sounds);
}

export function previewSoundPack(pack: string) {
  if (pack === 'none') return;
  const resolved = pack === 'auto' ? currentTheme().sounds : pack;
  window.VesperSounds.pack = resolved;
  if (!areVesperSoundsMuted() && !state.night) {
    window.VesperSounds.play('open');
  }
}

export function previewBackdrop(mode: string) {
  if (typeof document !== 'undefined') document.documentElement.dataset.backdrop = mode;
}

/** Une ligne de Réglages pour un goût de ce PC */
export const prefRow = (key: keyof Prefs, rest: SettingsRow) => ({
  value: prefs[key],
  set: (value: SettingValue) => {
    setPref(key, value);
    applyTheme();
  },
  ...rest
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
    prefRow('sounds', {
      label: t('settings.sound_pack'),
      options: getSoundPacks(),
      preview: previewSoundPack,
      cancelPreview: applyTheme
    }),
    prefRow('ambience', {
      label: t('settings.ambience'),
      hint: t('settings.ambience_hint'),
      toggle: true
    }),
    ...(prefs.ambience
      ? [
          { id: 'ambience_volume', label: t('settings.ambience_volume'), level: { html: ambienceVolumeHtml, nudge: nudgeAmbienceVolume }, text: ambienceVolumeText() },
          prefRow('ambience_mood', {
            label: t('settings.ambience_mood'),
            hint: t('settings.ambience_mood_hint'),
            options: ['auto', 'day', 'evening'].map((value) => ({ value, label: t(`settings.ambience_mood.${value}`) }))
          })
        ]
      : []),
    prefRow('game_audio', {
      label: t('settings.game_audio'),
      hint: t('settings.game_audio_hint'),
      options: [
        { value: 'off', label: t('theme.game_audio.off') },
        { value: 'preview', label: t('theme.game_audio.preview') },
        { value: 'theme', label: t('theme.game_audio.theme') }
      ]
    })
  ];
}

export function getThemeRows(): SettingsRow[] {
  return [
    {
      id: 'language',
      label: t('settings.language'),
      hint: t('settings.language_hint'),
      value: getLocalePref(),
      options: getLocaleOptions(),
      set: (value: SettingValue) => {
        setLocale(value);
        if (typeof window !== 'undefined' && typeof window.dispatchEvent === 'function') {
          window.dispatchEvent(new CustomEvent('vesper:locale-changed'));
        }
      }
    },
    {
      id: 'theme',
      label: t('settings.theme'),
      hint: t('settings.theme_hint'),
      value: currentTheme().id,
      options: THEMES.map((th) => ({ value: th.id, label: th.name, color: th.accent })),
      preview: previewTheme,
      cancelPreview: applyTheme,
      set: (value: SettingValue) => {
        state.profile.theme = value;
        saveProfile();
        applyTheme();
      }
    },
    prefRow('backdrop', {
      label: t('settings.backdrop'),
      options: getBackdrops(),
      preview: previewBackdrop,
      cancelPreview: applyTheme
    }),
    prefRow('brand_logo', { label: t('settings.brand_logo'), hint: t('settings.brand_hint'), toggle: true }),
    prefRow('brand_name', { label: t('settings.brand_name'), hint: t('settings.brand_hint'), toggle: true }),
    prefRow('ambilight', {
      label: t('settings.ambilight'),
      hint: t('settings.ambilight_hint'),
      toggle: true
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
    }),
    prefRow('boot', { label: t('settings.boot'), toggle: true }),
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
