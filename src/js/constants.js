/* Listes et textes fixes */

/* Aperçu de secours uniquement si ouvert hors Tauri dans un simple navigateur */
export const BROWSER_DEMO_GAMES = [
  { id: 'steam:1245620', store_id: 'steam', store_name: 'Steam', title: 'Elden Ring', cover_data_url: 'assets/game_elden.jpg', last_played_unix: 1734301200 },
  { id: 'gog:1423049311', store_id: 'gog', store_name: 'GOG', title: 'Cyberpunk 2077', cover_data_url: 'assets/game_cyber.jpg', last_played_unix: 1734200000 },
  { id: 'epic:alanwake2', store_id: 'epic', store_name: 'Epic Games', title: 'Alan Wake 2', cover_data_url: 'assets/game_alan.jpg', last_played_unix: 1734100000 },
  { id: 'steam:1145350', store_id: 'steam', store_name: 'Steam', title: 'Hades II', cover_data_url: 'assets/game_hades.jpg', last_played_unix: 1734050000 },
  { id: 'xbox:ForzaHorizon5', store_id: 'xbox', store_name: 'Xbox', title: 'Forza Horizon 5', cover_data_url: 'assets/game_rocket.jpg', last_played_unix: 1733950000 },
  { id: 'steam:1086940', store_id: 'steam', store_name: 'Steam', title: 'Baldur’s Gate 3', cover_data_url: 'assets/game_bg3.jpg', last_played_unix: 1733850000 }
];

export const BUTTON_STYLE_MODES = [
  'xbox',
  'xbox_color',
  'playstation',
  'playstation_color',
  'auto',
  'auto_color'
];

export const BUTTON_STYLE_LABELS = {
  xbox: 'Xbox (Blanc)',
  xbox_color: 'Xbox (Couleur)',
  playstation: 'PlayStation (Blanc)',
  playstation_color: 'PlayStation (Couleur)',
  auto: 'Auto selon manette (Blanc)',
  auto_color: 'Auto selon manette (Couleur)'
};
export const PEGI_LOGOS = { 3: '3.svg', 7: '7.svg', 12: '12.svg', 16: '16.svg', 18: '18.svg', '!': 'parental.png' };

export const SETTINGS_KEYS = {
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
export const PROFILE_KEY = 'vesper.profile';
export const GAME_HUB_META_KEY = 'vesper.game.meta';

export const GAME_STATUSES = [
  { id: '', label: 'Aucun statut', short: '' },
  { id: 'backlog', label: 'À faire', short: 'À faire' },
  { id: 'playing', label: 'En cours', short: 'En cours' },
  { id: 'completed', label: 'Terminé', short: 'Terminé' },
  { id: 'platinum', label: 'Platiné / 100 %', short: '100 %' },
  { id: 'dropped', label: 'Abandonné', short: 'Abandonné' }
];

// Images de profil fournies avec Vesper (src/assets/avatars)
export const AVATARS = [
  'renard', 'chat', 'chouette', 'panda', 'loup', 'ours-polaire', 'pieuvre', 'grenouille', 'dragon',
  'robot', 'astronaute', 'ninja', 'fantome', 'sorcier', 'champignon', 'dinosaure', 'requin', 'pingouin'
];

export const PROFILE_COLORS = [
  { name: 'Bleu', value: '#7db4ff' },
  { name: 'Vert', value: '#6fd3a5' },
  { name: 'Jaune', value: '#f2c14e' },
  { name: 'Corail', value: '#ff9478' },
  { name: 'Gris', value: '#c9cfda' }
];

export const LIBRARY_SORTS = [
  { id: 'recent', label: 'Récents d’abord' },
  { id: 'name', label: 'De A à Z' },
  { id: 'played', label: 'Les plus joués' }
];
export const STANDARD_RESOLUTIONS = ['native', '3840x2160', '2560x1440', '1920x1080'];
export const DPI_OPTIONS = [0, 100, 125, 150, 175, 200, 225];
