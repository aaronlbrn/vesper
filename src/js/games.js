/* Jeux affichés : rangées, filtres, recherche et tri */
import { normalizeText } from './format.js';
import { renderStage } from './home.js';
import { lastPlayed, playedSeconds } from './play-time.js';
import { OWNER, state } from './state.js';

export function getVisibleGames() {
  const games = state.games.filter((g) => !g.hidden);
  // Vesper les trie pour le premier joueur ; les autres ont leur propre ordre
  return state.profile.id === OWNER ? games : games.sort((a, b) => lastPlayed(b) - lastPlayed(a));
}

export function getHiddenGames() {
  return state.games.filter((g) => Boolean(g.hidden));
}

export function isFavorite(gameId) {
  return state.favoriteGameIds.includes(gameId);
}

function getSearchWords() {
  return normalizeText(state.searchQuery).split(/\s+/).filter(Boolean);
}

export const isEmulated = (game) => game.store_id.startsWith('emu-');
const byTitle = (a, b) => a.title.localeCompare(b.title, 'fr', { numeric: true, sensitivity: 'base' });
const HOME_RECENT = 12;

// Rangées de l'accueil : les derniers jeux puis tous ceux du PC, les favoris, les collections, et une rangée par console
export function getHomeRows() {
  const games = getVisibleGames(); // déjà du plus récent au plus ancien
  const recent = games.filter((g) => lastPlayed(g) > 0).slice(0, HOME_RECENT);
  const others = games.filter((g) => !isEmulated(g) && !recent.includes(g)).sort(byTitle);
  const rows = [
    { id: 'main', label: 'Récents et jeux PC', games: [...recent, ...others] },
    { id: 'favorites', label: 'Favoris', games: games.filter((g) => isFavorite(g.id)) },
    ...state.collections.map((c) => ({ id: c.id, label: c.name, games: games.filter((g) => c.game_ids.includes(g.id)) }))
  ];
  const consoles = new Map();
  games.filter(isEmulated).forEach((g) => {
    if (!consoles.has(g.store_id)) consoles.set(g.store_id, { id: g.store_id, label: g.store_name, games: [] });
    consoles.get(g.store_id).games.push(g);
  });
  const order = (row) => state.stores.findIndex((s) => s.id === row.id);
  rows.push(...Array.from(consoles.values()).sort((a, b) => order(a) - order(b)));
  consoles.forEach((row) => row.games.sort(byTitle));
  return rows.filter((row) => row.games.length);
}

export function homeRowIndex(rows) {
  return Math.max(0, rows.findIndex((row) => row.id === state.homeRowId));
}

function sortLibrary(list) {
  if (state.librarySort === 'name') return list.slice().sort(byTitle);
  if (state.librarySort === 'played') return list.slice().sort((a, b) => playedSeconds(b.id) - playedSeconds(a.id));
  return list;
}

export function getVisibleItems() {
  const visible = getVisibleGames();
  const words = getSearchWords();
  const home = state.screen === 'home';
  let list = visible;
  if (home) {
    const rows = getHomeRows();
    list = rows.length ? rows[homeRowIndex(rows)].games : [];
  } else if (state.activeFilter === 'favorites') {
    list = visible.filter((g) => isFavorite(g.id));
  } else if (state.activeFilter !== 'all') {
    list = visible.filter((g) => g.store_id === state.activeFilter);
  }
  if (!home) list = sortLibrary(list);
  if (!home && words.length) {
    list = list.filter((g) => {
      const haystack = normalizeText(`${g.title} ${g.store_name}`);
      return words.every((w) => haystack.includes(w));
    });
  }

  return list.map((g) => ({
    kind: 'game',
    game: g,
    cover: g.cover_data_url || g.hero_data_url || null,
    hero: g.hero_data_url || g.cover_data_url || null
  }));
}

export function setSearchQuery(query) {
  state.searchQuery = query.trim();
  state.selectedIndex = 0;
  renderStage();
}

export function clearSearch() {
  const input = document.getElementById('librarySearch');
  input.value = '';
  input.blur();
  setSearchQuery('');
}
