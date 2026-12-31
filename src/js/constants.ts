/* Listes et textes fixes */
import { t } from './i18n.js';

function demoPosterSvg(title: string, c1: string, c2: string, accent: string) {
  const safe = String(title).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
  const svg =
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 400 600">` +
    `<defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1">` +
    `<stop offset="0%" stop-color="${c1}"/><stop offset="100%" stop-color="${c2}"/>` +
    `</linearGradient></defs>` +
    `<rect width="400" height="600" fill="url(#g)"/>` +
    `<circle cx="310" cy="140" r="140" fill="${accent}" opacity="0.22"/>` +
    `<circle cx="90" cy="460" r="160" fill="${accent}" opacity="0.14"/>` +
    `<rect x="28" y="468" width="64" height="5" rx="2.5" fill="${accent}"/>` +
    `<text x="28" y="520" fill="#f5f6f8" font-family="system-ui,sans-serif" font-size="30" font-weight="700">${safe}</text>` +
    `</svg>`;
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}

/* Aperçu de secours uniquement si ouvert hors Tauri dans un simple navigateur */
export const BROWSER_DEMO_GAMES = [
  { id: 'steam:1245620', store_id: 'steam', store_name: 'Steam', title: 'Elden Ring', cover_data_url: demoPosterSvg('Elden Ring', '#1c1914', '#3d2f18', '#e2b561'), last_played_unix: 1734301200 },
  { id: 'gog:1423049311', store_id: 'gog', store_name: 'GOG', title: 'Cyberpunk 2077', cover_data_url: demoPosterSvg('Cyberpunk 2077', '#1a1626', '#2e1b3b', '#f2e04b'), last_played_unix: 1734200000 },
  { id: 'epic:alanwake2', store_id: 'epic', store_name: 'Epic Games', title: 'Alan Wake 2', cover_data_url: demoPosterSvg('Alan Wake 2', '#0d141a', '#1d2d3a', '#7db4ff'), last_played_unix: 1734100000 },
  { id: 'steam:1145350', store_id: 'steam', store_name: 'Steam', title: 'Hades II', cover_data_url: demoPosterSvg('Hades II', '#121c18', '#1d3a2f', '#5ce1a8'), last_played_unix: 1734050000 },
  { id: 'xbox:ForzaHorizon5', store_id: 'xbox', store_name: 'Xbox', title: 'Forza Horizon 5', cover_data_url: demoPosterSvg('Forza Horizon 5', '#241417', '#4a1f2d', '#ff7b9c'), last_played_unix: 1733950000 },
  { id: 'steam:1086940', store_id: 'steam', store_name: 'Steam', title: 'Baldur’s Gate 3', cover_data_url: demoPosterSvg('Baldur’s Gate 3', '#1d1421', '#3b1e2e', '#d98aff'), last_played_unix: 1733850000 }
];

export const BUTTON_STYLE_MODES = [
  'xbox',
  'xbox_color',
  'playstation',
  'playstation_color',
  'nintendo',
  'nintendo_color',
  'auto',
  'auto_color'
];

export const BUTTON_STYLE_LABELS: Record<string, string> = {
  get xbox() {
    return t('settings.btn_style.xbox');
  },
  get xbox_color() {
    return t('settings.btn_style.xbox_color');
  },
  get playstation() {
    return t('settings.btn_style.playstation');
  },
  get playstation_color() {
    return t('settings.btn_style.playstation_color');
  },
  get nintendo() {
    return t('settings.btn_style.nintendo');
  },
  get nintendo_color() {
    return t('settings.btn_style.nintendo_color');
  },
  get auto() {
    return t('settings.btn_style.auto');
  },
  get auto_color() {
    return t('settings.btn_style.auto_color');
  }
};

export const PEGI_LOGOS: Record<string, string> = { 3: '3.svg', 7: '7.svg', 12: '12.svg', 16: '16.svg', 18: '18.svg', '!': 'parental.png' };

export const SETTINGS_KEYS: Record<string, string> = {
  ArrowLeft: 'left',
  ArrowRight: 'right',
  ArrowUp: 'up',
  ArrowDown: 'down',
  Enter: 'confirm',
  ' ': 'confirm',
  Escape: 'cancel',
  Backspace: 'cancel',
  PageUp: 'lt',
  PageDown: 'rt',
  b: 'cancel',
  m: 'menu',
  q: 'lb',
  '[': 'lb',
  e: 'rb',
  ']': 'rb'
};
/** Seules touches qui agissent encore tant qu'on les garde enfoncées : elles font défiler */
export const REPEATING_KEYS = new Set(['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown', 'PageUp', 'PageDown', 'Tab']);
export const PROFILE_KEY = 'vesper.profile';
export const GAME_HUB_META_KEY = 'vesper.game.meta';

export const GAME_STATUSES = [
  { id: '', get label() { return t('status.none'); }, short: '' },
  { id: 'backlog', get label() { return t('status.backlog'); }, get short() { return t('status.backlog'); } },
  { id: 'playing', get label() { return t('status.playing'); }, get short() { return t('status.playing'); } },
  { id: 'completed', get label() { return t('status.completed'); }, get short() { return t('status.completed'); } },
  { id: 'platinum', get label() { return t('status.platinum'); }, get short() { return t('status.platinum_short'); } },
  { id: 'dropped', get label() { return t('status.dropped'); }, get short() { return t('status.dropped'); } }
];

// Images de profil fournies avec Vesper (src/assets/avatars)
export const AVATARS = [
  'renard', 'chat', 'chouette', 'panda', 'loup', 'ours-polaire', 'pieuvre', 'grenouille', 'dragon',
  'robot', 'astronaute', 'ninja', 'fantome', 'sorcier', 'champignon', 'dinosaure', 'requin', 'pingouin'
];

export const PROFILE_COLORS = [
  { get name() { return t('color.blue'); }, value: '#7db4ff' },
  { get name() { return t('color.midnight'); }, value: '#4a63e0' },
  { get name() { return t('color.purple'); }, value: '#a583f5' },
  { get name() { return t('color.pink'); }, value: '#ff85c0' },
  { get name() { return t('color.red'); }, value: '#d63645' },
  { get name() { return t('color.coral'); }, value: '#ff9478' },
  { get name() { return t('color.orange'); }, value: '#e67a0b' },
  { get name() { return t('color.yellow'); }, value: '#f2c14e' },
  { get name() { return t('color.lime'); }, value: '#b4d94c' },
  { get name() { return t('color.green'); }, value: '#6fd3a5' },
  { get name() { return t('color.turquoise'); }, value: '#2fb5c7' },
  { get name() { return t('color.gray'); }, value: '#c9cfda' }
];

const luminance = (hex: string) =>
  [0.2126, 0.7152, 0.0722].reduce((sum, weight, i) => {
    const v = parseInt(hex.slice(1 + i * 2, 3 + i * 2), 16) / 255;
    return sum + weight * (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
  }, 0);

/** L’initiale posée sur une couleur de profil : noire ou blanche, celle qui s’y lit le mieux */
export const inkOn = (hex: string) => (/^#[0-9a-f]{6}$/i.test(hex) && luminance(hex) < 0.18 ? '#ffffff' : '#0b0d11');

export const LIBRARY_SORTS = [
  { id: 'recent', get label() { return t('sort.recent'); } },
  { id: 'name', get label() { return t('sort.name'); } },
  { id: 'played', get label() { return t('sort.played'); } }
];
export const STANDARD_RESOLUTIONS = ['native', '3840x2160', '2560x1440', '1920x1080'];
export const DPI_OPTIONS = [0, 100, 125, 150, 175, 200, 225];
