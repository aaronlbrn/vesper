/* Jeux affichés : rangées, filtres, recherche et tri */
import { continuedAt, isWaiting } from './arrivals.js';
import { inOrder } from './arrange.js';
import { durationsOf } from './durations.js';
import { normalizeText } from './format.js';
import { getGameStatus } from './game-hub.js';
import { renderStage } from './home.js';
import { getIntlLocale, t } from './i18n.js';
import { isRunning } from './launch.js';
import { mosaicRoom } from './navigation.js';
import { lastPlayed, playedSeconds } from './play-time.js';
import { prefs } from './prefs.js';
import { filteredPassGames, getPassGames, leavingPassGames, newPassGames, onPassTab } from './game-pass.js';
import { filteredLunaGames, getLunaGames, onLunaTab } from './luna.js';
import { chosenOwnedStore, getMissingGames, onOwnedTab, storeNames } from './owned.js';
import { OWNER, state } from './state.js';
import { filteredCloudGames, getCloudGames, onCloudTab } from './xcloud.js';
import { filteredGfnGames, onGfnTab } from './gfn.js';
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

// Sans accents ni ponctuation : « Spider-Man » donne deux mots
const wordsOf = (text: string) => normalizeText(text).split(/[^\p{L}\p{N}\p{M}]+/u).filter(Boolean);

const getSearchWords = () => wordsOf(state.searchQuery);

interface SearchKey {
  of: string;
  glued: string;
  starts: number[];
  first: number;
  words: string;
  store: string;
}

// Chaque lettre tapée relit toute la bibliothèque : ce qu'il faut d'un titre n'est préparé qu'une fois
const searchKeys = new WeakMap<Game, SearchKey>();

function searchKey(game: Game): SearchKey {
  let key = searchKeys.get(game);
  if (!key || key.of !== game.title) {
    const words = wordsOf(game.title);
    const starts: number[] = [];
    words.reduce((at, word) => (starts.push(at), at + word.length), 0);
    // « The Last of Us » se cherche et se range à « Last »
    const first = words[0] === 'the' && words.length > 1 ? 1 : 0;
    key = {
      of: game.title,
      glued: words.join(''),
      starts,
      first: starts[first],
      words: ` ${words.join(' ')}`,
      store: wordsOf(game.copies && !game.pass ? storeNames(game as MissingGame) : game.store_name).join(' ')
    };
    searchKeys.set(game, key);
  }
  return key;
}

/** Les jeux trouvés : le titre commence par la recherche, puis un de ses mots, puis le reste. À égalité, l'ordre de la liste */
export function searchGames<T extends Game>(list: T[], words = getSearchWords()): T[] {
  if (!words.length) return list;
  const asked = words[0] === 'the' && words.length > 1 ? words.slice(1) : words;
  // Lettres à la suite : « spiderman » trouve « Spider-Man », et « assassins » « Assassin's »
  const typed = words.join('');
  const found: [T[], T[], T[]] = [[], [], []];
  for (const game of list) {
    const key = searchKey(game);
    if (key.glued.startsWith(typed) || key.glued.startsWith(typed, key.first)) found[0].push(game);
    else if (key.starts.some((at) => key.glued.startsWith(typed, at)) || asked.every((w) => key.words.includes(` ${w}`))) found[1].push(game);
    else if (asked.every((w) => key.words.includes(w) || key.store.includes(w))) found[2].push(game);
  }
  return found.flat();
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

/** L'accueil Grille : des jaquettes verticales sont plus étroites, il en tient deux colonnes de plus */
export const homeColumns = () => (prefs.shape === 'square' ? 8 : 10);

// Un affichage demande les rangées plusieurs fois : elles ne sont calculées qu'une fois
let homeRows: HomeRow[] | null = null;
let rowIds: string[] = [];
let hiddenRows: RawRow[] = [];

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

export const isRowHidden = (row: Pick<HomeRow, 'id'>) => state.layout.hidden_rows.includes(row.id);

/** Les rangées masquées qui ont des jeux */
export function hiddenHomeRows() {
  getHomeRows();
  return hiddenRows;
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
  // La Grille montre tout d'un coup : ce qui tient à l'écran, et rien qui défile
  const room = prefs.home_look === 'grid' && !state.arrange && !state.tour.open ? mosaicRoom(homeColumns()) : 0;
  // Un jeu tout juste installé n'est là qu'à partir de son entrée, voir arrivals.ts
  const settled = main.filter((g) => !isWaiting(g));
  const recent = settled
    .filter((g) => continuedAt(g) > 0)
    .sort((a, b) => continuedAt(b) - continuedAt(a))
    .slice(0, room || HOME_RECENT);
  const others = settled.filter((g) => !isEmulated(g) && !recent.includes(g)).sort(byTitle);
  const pc = (list: Game[]) => ({ id: 'main', games: byChoice('main', list) });
  const localCoop = games.filter((g) => Boolean(g.details && g.details.local_coop)).sort(byTitle);
  const first =
    recent.length < HOME_CONTINUE_MIN
      ? [
          { id: 'recent', games: [] },
          { ...pc([...recent, ...others]), label: t('home.row.main') }
        ]
      : [
          { id: 'recent', label: t('home.row.continue'), games: recent, total: settled.length },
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
  const limit = (row: RawRow) => {
    if (state.arrange) return Infinity;
    if (!room) return HOME_ROW_LIMIT;
    return (row.total || row.games.length) > room ? room - 1 : room; // « Voir tout » prend une place
  };
  const filled = rows.filter((row) => row.games.length);
  const shown = filled.filter((row) => !isRowHidden(row));
  // Pendant qu'on range, les rangées masquées restent là pour être remises. L'accueil n'est jamais vide
  const kept = state.arrange || !shown.length ? filled : shown;
  hiddenRows = shown.length ? filled.filter((row) => !shown.includes(row)) : [];
  return kept.map((raw) => {
    const { total, ...row } = raw;
    return { ...row, totalCount: total || row.games.length, games: row.games.slice(0, limit(raw)) };
  });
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
  state.lunaFilters = { show: '' };
  state.cloudFilters = { show: '' };
  state.gfnFilters = { show: '' };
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

// Une recherche a son propre ordre ; nouveautés et derniers jours du Game Pass sont par date
export const isSortedByName = () =>
  !getSearchWords().length && (onPassTab() ? !state.passFilters.show : state.librarySort === 'name' || onOwnedTab() || onLunaTab() || onCloudTab() || onGfnTab());

function sortLibrary(list: Game[]) {
  if (state.librarySort === 'name') return list.slice().sort(byTitle);
  if (state.librarySort === 'played') return list.slice().sort((a, b) => playedSeconds(b.id) - playedSeconds(a.id));
  return list;
}

/** L'icône du jeu, à la place d'une jaquette qui n'existe pas */
export const isIconCover = (game: Pick<Game, 'cover_data_url' | 'cover_missing'>) => Boolean(game.cover_missing && game.cover_data_url);

// 'game' : installé ; 'owned' : à installer ; 'pass' : dans le catalogue du Game Pass ; 'luna' : sur Amazon Luna ;
// 'xcloud' : sur Xbox Cloud Gaming ; 'gfn' : sur GeForce NOW
const itemOf = (kind: GameItem['kind'], game: Game) => ({
  kind,
  game,
  cover: game.cover_data_url || game.hero_data_url || null,
  hero: game.hero_data_url || game.cover_data_url || null
}) as GameItem;

export function getVisibleItems(): VisibleItem[] {
  if (state.screen === 'media' || state.screen === 'deals') return []; // les boutons des jeux n'y font rien
  const visible = getVisibleGames();
  const words = getSearchWords();
  const home = state.screen === 'home';
  const missing = () => searchGames(getMissingGames(), words).map((g) => itemOf('owned', g));
  if (onOwnedTab()) {
    const store = chosenOwnedStore();
    return missing().filter(({ game }) => !store || game.copies!.some((c) => c.store_id === store.id));
  }
  if (onPassTab()) return searchGames(filteredPassGames(), words).map((g) => itemOf('pass', g));
  if (onLunaTab()) return searchGames(filteredLunaGames(), words).map((g) => itemOf('luna', g));
  if (onCloudTab()) return searchGames(filteredCloudGames(), words).map((g) => itemOf('xcloud', g));
  // Dans « Tous », ces jeux sont déjà là : installés, ou à installer
  if (onGfnTab()) return searchGames(filteredGfnGames(), words).map((g) => itemOf('gfn', g));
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
  if (!home) list = searchGames(sortLibrary(list), words);
  // Dans l'onglet de leur lanceur, et pour les sélectionner, les versions restent séparées
  if (!home && !state.batchMode && !minecraftVersion({ store_id: state.activeFilter, title: '' })) list = groupMinecraft(list);

  const items: VisibleItem[] = list.map((g) => itemOf(kind, g));
  if (seeAll) items.push(seeAll);
  // Chercher un jeu qu'on possède doit le trouver, même s'il reste à installer
  if (!home && words.length && state.activeFilter === 'all' && !hasActiveLibraryFilters() && !state.batchMode) {
    items.push(...missing());
    // Un jeu déjà acheté ailleurs est au-dessus : pas deux fois
    const pass = getPassGames().filter((g) => !g.copies.length);
    items.push(...searchGames(pass, words).map((g) => itemOf('pass', g)));
    // Celui du Game Pass a déjà « Jouer dans le cloud »
    const inPass = new Set(pass.map((g) => `xcloud:${g.pass.id}`));
    items.push(...searchGames(getCloudGames().filter((g) => !g.installed && !inPass.has(g.id)), words).map((g) => itemOf('xcloud', g)));
    // Installé, il est déjà en haut
    items.push(...searchGames(getLunaGames().filter((g) => !g.installed), words).map((g) => itemOf('luna', g)));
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
