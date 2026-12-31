/* Icônes des catégories des Réglages : le même trait que celles du Centre de contrôle */
import type { SettingsCategory } from './types.js';

const PATHS: Record<string, string> = {
  general: '<path d="M4 7h9M19 7h1M4 12h1M11 12h9M4 17h7M17 17h3"/><circle cx="16" cy="7" r="2.4"/><circle cx="8" cy="12" r="2.4"/><circle cx="14" cy="17" r="2.4"/>',
  help: '<circle cx="12" cy="12" r="8.7"/><path d="M9.6 9.6a2.5 2.5 0 1 1 3.6 2.3c-.8.4-1.2.9-1.2 1.8M12 16.6h.01"/>',
  tv: '<rect x="2.5" y="4.5" width="19" height="12.5" rx="2"/><path d="M8.5 20h7"/>',
  sound: '<path d="M4 9.5h3.5l4.5-4v13l-4.5-4H4z"/><path d="M16 9a4 4 0 0 1 0 6M18.6 6.4a7.6 7.6 0 0 1 0 11.2"/>',
  pad: '<path d="M6.5 7.5h11a4 4 0 0 1 3.9 4.8l-.9 4.2a2.5 2.5 0 0 1-4.3 1.1L14.5 16h-5l-1.7 1.6a2.5 2.5 0 0 1-4.3-1.1l-.9-4.2A4 4 0 0 1 6.5 7.5z"/><path d="M8.5 10.5v3M7 12h3M15.5 11.2h.01M17.2 12.8h.01"/>',
  appearance: '<path d="M12 3.5a8.5 8.5 0 1 0 0 17c1.3 0 1.9-.9 1.9-1.8 0-1.3-1-1.5-1-2.6 0-.9.7-1.6 1.7-1.6h2.1a3.8 3.8 0 0 0 3.8-3.9c0-4.2-3.8-7.1-8.5-7.1z"/><path d="M7.5 12.2h.01M9.5 8.2h.01M14.3 7.7h.01"/>',
  accessibility: '<circle cx="12" cy="12" r="8.7"/><path d="M12 7.3h.01M8 10.2l4 .9 4-.9M12 11.1V14l-2.1 3.3M12 14l2.1 3.3"/>',
  games: '<rect x="4" y="3.5" width="10.5" height="14" rx="1.8"/><path d="M8 20.5h9.5A2.5 2.5 0 0 0 20 18V7"/>',
  image: '<rect x="3" y="4.5" width="18" height="15" rx="2.2"/><circle cx="8.3" cy="9.6" r="1.6"/><path d="m4 17.2 5-4.5 3.5 3 3.5-3.5 4.5 4"/>',
  collections: '<path d="M3.5 7.5a2 2 0 0 1 2-2h3.6l2 2.3h7.4a2 2 0 0 1 2 2v7.7a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2z"/>',
  flag: '<path d="M6 20.5v-16M6 5c4-2 7 2 12 0v9c-5 2-8-2-12 0"/>',
  achievements: '<path d="M8 4h8v6a4 4 0 0 1-8 0zM8 6H5c0 3 1 4.5 3.5 5M16 6h3c0 3-1 4.5-3.5 5M12 14v4M8.5 20h7"/>',
  overview: '<circle cx="12" cy="8.3" r="3.8"/><path d="M4.8 20a7.2 7.2 0 0 1 14.4 0"/>',
  wall: '<rect x="4" y="4" width="6.7" height="6.7" rx="1.4"/><rect x="13.3" y="4" width="6.7" height="6.7" rx="1.4"/><rect x="4" y="13.3" width="6.7" height="6.7" rx="1.4"/><rect x="13.3" y="13.3" width="6.7" height="6.7" rx="1.4"/>',
  recent: '<path d="m12 3.3 2.7 5.5 6 .9-4.4 4.2 1 6-5.3-2.8-5.3 2.8 1-6-4.4-4.2 6-.9z"/>',
  playtime: '<circle cx="12" cy="12" r="8.7"/><path d="M12 7.2V12l3.2 2"/>',
  players: '<circle cx="9" cy="8.8" r="3.2"/><path d="M3 19.2a6 6 0 0 1 12 0M15.5 5.9a3.2 3.2 0 0 1 0 5.8M17.5 13.9a6 6 0 0 1 3.5 5.3"/>',
  accounts: '<path d="M10 13.5a4 4 0 0 0 6 .4l2.6-2.6a4 4 0 0 0-5.7-5.7l-1.4 1.4M14 10.5a4 4 0 0 0-6-.4l-2.6 2.6a4 4 0 0 0 5.7 5.7l1.4-1.4"/>',
  identity: '<rect x="3" y="5" width="18" height="14" rx="2.2"/><circle cx="8.7" cy="10.7" r="1.9"/><path d="M5.7 15.9a3 3 0 0 1 6 0M14.7 10.2h3.3M14.7 13.7h3.3"/>',
  music: '<path d="M9 18V5l11-2v13"/><circle cx="6" cy="18" r="3"/><circle cx="17" cy="16" r="3"/>',
  playlists: '<path d="M4 6.5h11M4 11.5h11M4 16.5h6"/><path d="M17.5 17.5v-7l3 1"/><circle cx="15.5" cy="17.5" r="2"/>'
};

/** `category.icon`, sinon son `id`. Rien pour une catégorie qui n'en a pas */
export function categoryIcon({ icon, id }: Pick<SettingsCategory, 'icon' | 'id'>) {
  const key = icon || id;
  const path = key ? PATHS[key] : undefined;
  return path
    ? `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${path}</svg>`
    : '';
}
