/* Jeux affichés : rangées, filtres, recherche et tri */
import { durationsOf } from './durations.js';
import { normalizeText } from './format.js';
import { getGameStatus } from './game-hub.js';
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
export const HOME_ROW_LIMIT = 24;

// Rangées de l'accueil : limitées à 24 éléments + carte « Tout voir » si la rangée en compte davantage
export function getHomeRows() {
  const games = getVisibleGames(); // déjà du plus récent au plus ancien
  const recent = games.filter((g) => lastPlayed(g) > 0).slice(0, HOME_RECENT);
  const others = games.filter((g) => !isEmulated(g) && !recent.includes(g)).sort(byTitle);
  const localCoop = games.filter((g) => Boolean(g.details && g.details.local_coop)).sort(byTitle);
  const raw = [
    { id: 'main', label: 'Récents et jeux PC', games: [...recent, ...others] },
    { id: 'favorites', label: 'Favoris', games: games.filter((g) => isFavorite(g.id)) },
    ...(localCoop.length ? [{ id: 'local_coop', label: 'Soirée Canapé', games: localCoop }] : []),
    ...state.collections.map((c) => ({ id: c.id, label: c.name, games: games.filter((g) => c.game_ids.includes(g.id)) }))
  ];
  const consoles = new Map();
  games.filter(isEmulated).forEach((g) => {
    if (!consoles.has(g.store_id)) consoles.set(g.store_id, { id: g.store_id, label: g.store_name, games: [] });
    consoles.get(g.store_id).games.push(g);
  });
  const order = (row) => state.stores.findIndex((s) => s.id === row.id);
  raw.push(...Array.from(consoles.values()).sort((a, b) => order(a) - order(b)));
  consoles.forEach((row) => row.games.sort(byTitle));
  return raw
    .filter((row) => row.games.length)
    .map((row) => ({
      ...row,
      totalCount: row.games.length,
      games: row.games.slice(0, HOME_ROW_LIMIT)
    }));
}

export function homeRowIndex(rows) {
  return Math.max(0, rows.findIndex((row) => row.id === state.homeRowId));
}

export function hasActiveLibraryFilters() {
  const f = state.libraryFilters || {};
  return Boolean(f.status || f.collection || f.genre || f.duration || f.controller || f.unplayed);
}

export function clearLibraryFilters() {
  state.libraryFilters = { status: '', collection: '', genre: '', duration: '', controller: '', unplayed: false };
  state.selectedIndex = 0;
  renderStage();
}

export function getAvailableGenres() {
  const set = new Set();
  for (const g of getVisibleGames()) {
    for (const genre of (g.details && g.details.genres) || []) {
      if (genre && genre.trim()) set.add(genre.trim());
    }
  }
  return Array.from(set).sort((a, b) => a.localeCompare(b, 'fr', { sensitivity: 'base' }));
}

function matchesLibraryFilters(game) {
  const f = state.libraryFilters;
  if (!f) return true;
  if (f.status && getGameStatus(game.id).id !== f.status) return false;
  if (f.collection) {
    const col = state.collections.find((c) => c.id === f.collection);
    if (!col || !col.game_ids.includes(game.id)) return false;
  }
  if (f.genre) {
    const genres = (game.details && game.details.genres) || [];
    if (!genres.includes(f.genre)) return false;
  }
  if (f.duration) {
    const dur = durationsOf(game);
    const secs = dur ? dur.main || dur.extra || dur.full : 0;
    const hours = secs ? secs / 3600 : 0;
    if (!hours) return false;
    if (f.duration === 'short' && hours >= 5) return false;
    if (f.duration === 'medium' && (hours < 5 || hours > 20)) return false;
    if (f.duration === 'long' && hours <= 20) return false;
  }
  if (f.controller) {
    const sup = (game.details && game.details.controller_support) || '';
    if (f.controller === 'full' && sup !== 'full') return false;
    if (f.controller === 'any' && sup !== 'full' && sup !== 'partial') return false;
    if (f.controller === 'coop' && !(game.details && game.details.local_coop)) return false;
  }
  if (f.unplayed && (playedSeconds(game.id) > 0 || lastPlayed(game) > 0)) return false;
  return true;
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
  let seeAll = null;

  if (home) {
    const rows = getHomeRows();
    const row = rows.length ? rows[homeRowIndex(rows)] : null;
    list = row ? row.games : [];
    if (row && row.totalCount > row.games.length) {
      seeAll = { kind: 'see-all', rowId: row.id, label: 'Tout voir', count: row.totalCount };
    }
  } else if (state.activeFilter === 'favorites') {
    list = visible.filter((g) => isFavorite(g.id));
  } else if (state.activeFilter !== 'all') {
    list = visible.filter((g) => g.store_id === state.activeFilter);
  }
  if (!home && hasActiveLibraryFilters()) {
    list = list.filter(matchesLibraryFilters);
  }
  if (!home) list = sortLibrary(list);
  if (!home && words.length) {
    list = list.filter((g) => {
      const haystack = normalizeText(`${g.title} ${g.store_name}`);
      return words.every((w) => haystack.includes(w));
    });
  }

  const items = list.map((g) => ({
    kind: 'game',
    game: g,
    cover: g.cover_data_url || g.hero_data_url || null,
    hero: g.hero_data_url || g.cover_data_url || null
  }));
  if (seeAll) items.push(seeAll);
  return items;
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
