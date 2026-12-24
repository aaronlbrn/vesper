/* Jeux affichés : rangées, filtres, recherche et tri */
import { inOrder } from './arrange.js';
import { durationsOf } from './durations.js';
import { normalizeText } from './format.js';
import { getGameStatus } from './game-hub.js';
import { renderStage } from './home.js';
import { getIntlLocale, t } from './i18n.js';
import { isRunning } from './launch.js';
import { lastPlayed, playedSeconds } from './play-time.js';
import { filteredPassGames, getPassGames, leavingPassGames, newPassGames, onPassTab } from './game-pass.js';
import { chosenOwnedStore, getMissingGames, onOwnedTab, storeNames } from './owned.js';
import { OWNER, state } from './state.js';
import type { Game, GameItem, HomeRow, MissingGame, SeeAllItem, VisibleItem } from './types.js';

/** Une rangée avant d'être coupée à la bonne longueur. `total` : ce qu'elle cache */
type RawRow = Omit<HomeRow, 'totalCount'> & { total?: number };

export function getVisibleGames() {
  const games = state.games.filter((g) => !g.hidden);
  // Vesper les trie pour le premier joueur ; les autres ont leur propre ordre
  return state.profile.id === OWNER ? games : games.sort((a, b) => lastPlayed(b) - lastPlayed(a));
}

export function getHiddenGames() {
  return state.games.filter((g) => Boolean(g.hidden));
}

export function isFavorite(gameId: string) {
  return state.favoriteGameIds.includes(gameId);
}

function getSearchWords() {
  return normalizeText(state.searchQuery).split(/\s+/).filter(Boolean);
}

export const isEmulated = (game: Pick<Game, 'store_id'>) => game.store_id.startsWith('emu-');

// Les versions de Minecraft partagent la même image et le même logo : seul leur nom les distingue
const MINECRAFT_LAUNCHERS: Record<string, string> = { lunar: 'Lunar', prism: 'Prism' };

export function minecraftVersion(game: Pick<Game, 'store_id' | 'title'>) {
  const launcher = MINECRAFT_LAUNCHERS[game.store_id];
  if (!launcher) return null;
  return { launcher, version: game.title.replace(/^Minecraft /, '').replace(/ \(Lunar\)$/, '') };
}

// Un comparateur gardé : le recréer à chaque comparaison coûte dix fois plus sur une grande bibliothèque
let collator: { locale: string | null; compare: (a: string, b: string) => number } = { locale: null, compare: null! };

export function compareText(a: string, b: string) {
  const locale = getIntlLocale();
  if (collator.locale !== locale) {
    collator = { locale, compare: new Intl.Collator(locale, { numeric: true, sensitivity: 'base' }).compare };
  }
  return collator.compare(a, b);
}

/** Une seule jaquette pour toutes les versions de Minecraft de la liste, gardées dans `versions` : la dernière jouée
    d'abord. La jaquette vaut pour celle-ci, ou pour celle qui tourne */
export function groupMinecraft(list: Game[]) {
  const versions = list.filter(minecraftVersion).sort((a, b) => lastPlayed(b) - lastPlayed(a));
  if (versions.length < 2) return list;
  const first = list.find(minecraftVersion);
  const shown = { ...(versions.find(isRunning) || versions[0]), versions };
  return list.filter((g) => g === first || !minecraftVersion(g)).map((g) => (g === first ? shown : g));
}

const byTitle = (a: Game, b: Game) => compareText(a.title, b.title);
const HOME_RECENT = 12;
const HOME_CONTINUE_MIN = 4; // en dessous, « Continuer » serait une rangée presque vide
export const HOME_ROW_LIMIT = 24;

// Un affichage demande les rangées plusieurs fois : elles ne sont calculées qu'une fois
let homeRows: HomeRow[] | null = null;
let rowIds: string[] = [];

export function forgetHomeRows() {
  homeRows = null;
}

export function getHomeRows() {
  if (!homeRows) {
    homeRows = buildHomeRows();
    queueMicrotask(forgetHomeRows);
  }
  return homeRows;
}

/** Toutes les rangées dans l'ordre affiché, même vides : elles gardent leur place pour plus tard */
export function homeRowIds() {
  getHomeRows();
  return rowIds;
}

const byChoice = (rowId: string, list: Game[]) => inOrder(list, state.layout.orders[rowId]);

function favoriteGames(games: Game[]) {
  const list = games.filter((g) => isFavorite(g.id));
  const { favorites_sort: sort } = state.layout;
  if (sort === 'name') return list.sort(byTitle);
  return sort === 'custom' ? byChoice('favorites', list) : list;
}

// Rangées de l'accueil : « Continuer » d'abord, puis tout le reste. Limitées à 24 éléments + carte « Tout voir » si la rangée en compte davantage
function buildHomeRows() {
  const games = getVisibleGames(); // déjà du plus récent au plus ancien
  const main = groupMinecraft(games);
  const recent = main.filter((g) => lastPlayed(g) > 0).slice(0, HOME_RECENT);
  const others = main.filter((g) => !isEmulated(g) && !recent.includes(g)).sort(byTitle);
  const pc = (list: Game[]) => ({ id: 'main', games: byChoice('main', list) });
  const localCoop = games.filter((g) => Boolean(g.details && g.details.local_coop)).sort(byTitle);
  const first =
    recent.length < HOME_CONTINUE_MIN
      ? [
          { id: 'recent', games: [] },
          { ...pc([...recent, ...others]), label: t('home.row.main') }
        ]
      : [
          { id: 'recent', label: t('home.row.continue'), games: recent, total: main.length },
          { ...pc(main.filter((g) => !isEmulated(g)).sort(byTitle)), label: t('home.row.pc') }
        ];
  const raw: RawRow[] = [
    ...first,
    { id: 'favorites', label: t('home.row.favorites'), games: groupMinecraft(favoriteGames(games)) },
    { id: 'local_coop', label: t('home.row.couch'), games: groupMinecraft(byChoice('local_coop', localCoop)) },
    ...state.collections.map((c) => ({ id: c.id, label: c.name, games: groupMinecraft(byChoice(c.id, games.filter((g) => c.game_ids.includes(g.id)))) }))
  ];
  const consoles = new Map<string, RawRow>();
  games.filter(isEmulated).forEach((g) => {
    if (!consoles.has(g.store_id)) consoles.set(g.store_id, { id: g.store_id, label: g.store_name, games: [] });
    consoles.get(g.store_id)!.games.push(g);
  });
  const order = (row: Pick<HomeRow, 'id'>) => state.stores.findIndex((s) => s.id === row.id);
  raw.push(...Array.from(consoles.values()).sort((a, b) => order(a) - order(b)));
  consoles.forEach((row) => (row.games = byChoice(row.id, row.games.sort(byTitle))));
  raw.push(
    { id: 'pass-new', kind: 'pass', label: t('pass.row_new'), games: newPassGames() },
    { id: 'pass-leaving', kind: 'pass', label: t('pass.row_leaving'), games: leavingPassGames() }
  );
  const rows = inOrder(raw, state.layout.rows);
  rowIds = rows.map((row) => row.id);
  // Pendant qu'on range, tous les jeux d'une rangée sont là
  const limit = state.arrange ? Infinity : HOME_ROW_LIMIT;
  return rows
    .filter((row) => row.games.length)
    .map(({ total, ...row }) => ({
      ...row,
      totalCount: total || row.games.length,
      games: row.games.slice(0, limit)
    }));
}

export function homeRowIndex(rows: HomeRow[]) {
  return Math.max(0, rows.findIndex((row) => row.id === state.homeRowId));
}

export function hasActiveLibraryFilters() {
  const f = state.libraryFilters || {};
  return Boolean(f.status || f.collection || f.genre || f.duration || f.controller || f.unplayed);
}

export function resetLibraryFilters() {
  state.libraryFilters = { status: '', collection: '', genre: '', duration: '', controller: '', unplayed: false };
  state.passFilters = { show: '', genre: '' };
  state.selectedIndex = 0;
}

export function clearLibraryFilters() {
  resetLibraryFilters();
  renderStage();
}

export function getAvailableGenres() {
  const set = new Set<string>();
  for (const g of getVisibleGames()) {
    for (const genre of (g.details && g.details.genres) || []) {
      if (genre && genre.trim()) set.add(genre.trim());
    }
  }
  return Array.from(set).sort(compareText);
}

function matchesLibraryFilters(game: Game) {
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

// Nouveautés et derniers jours du Game Pass sont par date
export const isSortedByName = () => (onPassTab() ? !state.passFilters.show : state.librarySort === 'name' || onOwnedTab());

function sortLibrary(list: Game[]) {
  if (state.librarySort === 'name') return list.slice().sort(byTitle);
  if (state.librarySort === 'played') return list.slice().sort((a, b) => playedSeconds(b.id) - playedSeconds(a.id));
  return list;
}

// 'game' : installé ; 'owned' : à installer ; 'pass' : dans le catalogue du Game Pass
const itemOf = (kind: GameItem['kind'], game: Game) => ({
  kind,
  game,
  cover: game.cover_data_url || game.hero_data_url || null,
  hero: game.hero_data_url || game.cover_data_url || null
}) as GameItem;

export function getVisibleItems(): VisibleItem[] {
  if (state.screen === 'media') return []; // les boutons des jeux n'y font rien
  const visible = getVisibleGames();
  const words = getSearchWords();
  const home = state.screen === 'home';
  const matchesSearch = (g: Game) => {
    const haystack = normalizeText(`${g.title} ${g.copies && !g.pass ? storeNames(g as MissingGame) : g.store_name}`);
    return words.every((w) => haystack.includes(w));
  };
  const missing = () => getMissingGames().filter(matchesSearch).map((g) => itemOf('owned', g));
  if (onOwnedTab()) {
    const store = chosenOwnedStore();
    return missing().filter(({ game }) => !store || game.copies!.some((c) => c.store_id === store.id));
  }
  if (onPassTab()) return filteredPassGames().filter(matchesSearch).map((g) => itemOf('pass', g));
  let list = visible;
  let seeAll: SeeAllItem | null = null;
  let kind: GameItem['kind'] = 'game';

  if (home) {
    const rows = getHomeRows();
    const row = rows.length ? rows[homeRowIndex(rows)] : null;
    list = row ? row.games : [];
    kind = (row && row.kind) || kind;
    if (row && row.totalCount > row.games.length) {
      seeAll = { kind: 'see-all', rowId: row.id, count: row.totalCount, more: row.totalCount - row.games.length };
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
    list = list.filter(matchesSearch);
  }
  // Dans l'onglet de leur lanceur, et pour les sélectionner, les versions restent séparées
  if (!home && !state.batchMode && !minecraftVersion({ store_id: state.activeFilter, title: '' })) list = groupMinecraft(list);

  const items: VisibleItem[] = list.map((g) => itemOf(kind, g));
  if (seeAll) items.push(seeAll);
  // Chercher un jeu qu'on possède doit le trouver, même s'il reste à installer
  if (!home && words.length && state.activeFilter === 'all' && !hasActiveLibraryFilters() && !state.batchMode) {
    items.push(...missing());
    // Un jeu déjà acheté ailleurs est au-dessus : pas deux fois
    items.push(...getPassGames().filter((g) => !g.copies.length && matchesSearch(g)).map((g) => itemOf('pass', g)));
  }
  return items;
}

export function setSearchQuery(query: string) {
  state.searchQuery = query.trim();
  state.selectedIndex = 0;
  renderStage();
}

export function clearSearch() {
  const input = (document.getElementById('librarySearch') as HTMLInputElement | null);
  input!.value = '';
  input!.blur();
  setSearchQuery('');
}
