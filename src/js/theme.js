/* Thèmes : couleurs, fond de l'accueil et timbre des sons */
import { checkAmbience } from './ambience.js';
import { clearGameAmbilight, syncThemeLightbar } from './ambilight.js';
import { prefs, setPref } from './prefs.js';
import { saveProfile, state } from './state.js';

export const THEMES = [
  { id: 'nuit', name: 'Nuit', bg: '#0b0d11', surface: '#141820', accent: '#7db4ff', sounds: 'verre' },
  { id: 'crepuscule', name: 'Crépuscule', bg: '#170d13', surface: '#291820', accent: '#ffa27c', sounds: 'velours' },
  { id: 'foret', name: 'Forêt', bg: '#09130f', surface: '#13231c', accent: '#85d7a8', sounds: 'bois' },
  { id: 'abysses', name: 'Abysses', bg: '#06111a', surface: '#0e2130', accent: '#62cbe8', sounds: 'verre' },
  { id: 'prune', name: 'Prune', bg: '#130d1e', surface: '#221834', accent: '#c1a3ff', sounds: 'velours' },
  { id: 'noir', name: 'Noir OLED', bg: '#000000', surface: '#111214', accent: '#e8eaee', sounds: 'bois' }
];

const BACKDROPS = [
  { value: 'game', label: 'Image du jeu' },
  { value: 'soft', label: 'Image du jeu adoucie' },
  { value: 'color', label: 'Couleurs du thème' }
];

const SOUND_PACKS = [
  { value: 'auto', label: 'Assortis au thème' },
  { value: 'verre', label: 'Verre', sub: 'Clairs et fins' },
  { value: 'velours', label: 'Velours', sub: 'Graves et feutrés' },
  { value: 'bois', label: 'Bois', sub: 'Courts et naturels' },
  { value: 'retro', label: 'Rétro', sub: 'Vieille console' },
  { value: 'none', label: 'Aucun (muet)', sub: 'Coupe tous les sons de Vesper' }
];

const currentTheme = () => THEMES.find((t) => t.id === state.profile.theme) || THEMES[0];
const channels = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16)).join(' ');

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

export function applyTheme() {
  const theme = currentTheme();
  const root = document.documentElement;
  for (const part of ['bg', 'surface', 'accent']) {
    root.style.setProperty(`--${part}`, theme[part]);
    root.style.setProperty(`--${part}-rgb`, channels(theme[part]));
  }
  root.dataset.backdrop = prefs.backdrop;
  root.dataset.density = prefs.density || 'standard';
  if (prefs.ambilight === false) clearGameAmbilight();
  else syncThemeLightbar();
  if (prefs.sounds !== 'none') {
    window.VesperSounds.pack = prefs.sounds === 'auto' ? theme.sounds : prefs.sounds;
  }
  syncSoundsMuted();
}

const choice = (key, rest) => ({
  value: prefs[key],
  set: (value) => {
    setPref(key, value);
    applyTheme();
  },
  ...rest
});

export function getThemeRows() {
  return [
    {
      id: 'theme',
      label: 'Thème',
      hint: 'Chaque joueur garde le sien',
      value: currentTheme().id,
      options: THEMES.map((t) => ({ value: t.id, label: t.name, color: t.accent })),
      set: (value) => {
        state.profile.theme = value;
        saveProfile();
        applyTheme();
      }
    },
    choice('backdrop', { label: 'Fond de l’accueil', options: BACKDROPS }),
    choice('ambilight', {
      label: 'Couleur d’accent adaptée au jeu',
      hint: 'Teinte subtilement le halo et la barre lumineuse DualSense selon la jaquette',
      toggle: true
    }),
    choice('poster_badges', {
      label: 'Badges discrets sur les jaquettes',
      hint: 'Affiche le statut (En cours, 100 % doré) et le temps restant estimé',
      toggle: true
    }),
    choice('video_preview', {
      label: 'Aperçu vidéo sur l’accueil',
      hint: 'Lance un aperçu (votre clip ou la bande-annonce officielle) après 1,5 s sur un jeu',
      toggle: true
    }),
    choice('game_audio', {
      label: 'Ambiance sonore par jeu',
      hint: 'Baisse doucement la musique de l’accueil pendant l’aperçu ou joue un thème local (theme.mp3/.ogg)',
      options: [
        { value: 'off', label: 'Désactivée (aperçu muet)' },
        { value: 'preview', label: 'Son de l’aperçu vidéo (fondu doux)' },
        { value: 'theme', label: 'Thème musical du jeu (ou aperçu)' }
      ]
    }),
    choice('density', {
      label: 'Taille d’interface',
      hint: 'Adapte la densité entre un moniteur de bureau et un salon 10-foot',
      options: [
        { value: 'compact', label: 'Compact Bureau', sub: 'Plus de jaquettes visibles à l’écran' },
        { value: 'standard', label: 'Standard', sub: 'Équilibré Bureau et Télé' },
        { value: 'tv', label: 'Salon (10-foot)', sub: 'Textes et cartes plus grands à distance' }
      ]
    }),
    {
      label: 'Sons de Vesper',
      hint: 'Menus, démarrage, succès et musique d’ambiance',
      toggle: true,
      value: !areVesperSoundsMuted(),
      set: (on) => {
        state.globalProfile.menu_sounds = Boolean(on);
        if (on && prefs.sounds === 'none') setPref('sounds', 'auto');
        applyTheme();
      }
    },
    choice('sounds', { label: 'Famille de sons', options: SOUND_PACKS }),
    choice('ambience', {
      label: 'Musique d’ambiance',
      hint: 'Très douce, sur l’accueil. Elle s’arrête pour un jeu, Spotify ou le mode nuit',
      toggle: true
    }),
    choice('boot', { label: 'Animation de démarrage', toggle: true }),
    choice('saver', {
      label: 'Écran de veille',
      hint: 'Après 5 minutes sans bouger, sur la télé',
      options: [
        { value: 'images', label: 'Mes images', sub: 'Captures et images de vos jeux' },
        { value: 'black', label: 'Presque noir', sub: 'Seulement l’heure' }
      ]
    })
  ];
}
