// Chercher et filtrer dans la Bibliothèque : l'ordre des résultats, le clavier de recherche, les dernières recherches, le pied et le panneau des filtres
import assert from 'node:assert/strict';
import { after, beforeEach, test } from 'node:test';
import type { OwnedGame, PassGame } from '../src/js/backend-types.js';
import type { Game } from '../src/js/types.js';
import { emit, errors, press, replies, settle, state } from './helpers.js';

globalThis.Event = window.Event;

const { getVisibleItems, searchGames, setSearchQuery } = await import('../src/js/games.js');
const { openChosenHub, openFilterDrawer, renderStage, showScreen } = await import('../src/js/home.js');
const { recentSearches } = await import('../src/js/library.js');
const { closeGameHub } = await import('../src/js/game-hub.js');
const { loadPlayTime } = await import('../src/js/play-time.js');

const $ = (id: string) => document.getElementById(id)!;
const all = (selector: string) => [...document.querySelectorAll<HTMLElement>(selector)];
const keyboard = window.VesperKeyboard;
const NOW = Math.floor(Date.now() / 1000);

const game = (id: string, title: string, extra?: Partial<Game>): Game => ({
  id,
  store_id: 'epic',
  store_name: 'Epic Games',
  title,
  last_played_unix: 0,
  ...extra
});
const GAMES: Game[] = [
  game('epic:galaxy', 'Super Mario Galaxy', { last_played_unix: 900 }),
  game('epic:crossing', 'Animal Crossing', { last_played_unix: 800 }),
  game('epic:kart', 'Mario Kart 8 Deluxe', { last_played_unix: 700 }),
  game('epic:max', 'Max Payne', { last_played_unix: 600 }),
  game('epic:tlou', 'The Last of Us™ Part I', { last_played_unix: 500 }),
  game('epic:pokemon', 'Pokémon Écarlate'),
  game('epic:spider', 'Marvel’s Spider-Man 2'),
  game('epic:steamworld', 'SteamWorld Dig')
];

after(() => setTimeout(() => process.exit(), 50));
beforeEach(() => {
  if (keyboard.isOpen()) keyboard.close();
  Object.assign(state, { games: GAMES, activeFilter: 'all', librarySort: 'recent', ownedGames: [], searchQuery: '', selectedIndex: 0 });
  state.libraryFilters = { status: '', collection: '', genre: '', duration: '', controller: '', unplayed: false };
  state.filterDrawer = { open: false, focusIndex: 0, picker: null };
  localStorage.removeItem('vesper.searches');
  ($('librarySearch') as HTMLInputElement).value = '';
  showScreen('library');
});

const found = (query: string) => {
  setSearchQuery(query);
  return getVisibleItems().map((item) => item.game!.title);
};
const keys = () => all('.vk-row').map((row) => [...row.querySelectorAll('.vk-key')].map((key) => key.textContent!.trim()));
const click = (el: Element) => el.dispatchEvent(new window.MouseEvent('click', { bubbles: true }));
const type = (letters: string) => {
  for (const letter of letters) click(all('.vk-key').find((key) => key.textContent!.trim() === letter)!);
};

// --- L'ordre des résultats

test('« ma » : les titres qui commencent ainsi, puis un de leurs mots, puis le milieu d’un mot', () => {
  assert.deepEqual(found('ma'), ['Mario Kart 8 Deluxe', 'Max Payne', 'Marvel’s Spider-Man 2', 'Super Mario Galaxy', 'Animal Crossing']);
  state.librarySort = 'name';
  assert.deepEqual(found('ma').slice(0, 3), ['Mario Kart 8 Deluxe', 'Marvel’s Spider-Man 2', 'Max Payne'], 'à égalité, l’ordre choisi pour la Bibliothèque');
});

test('les accents, « The », la ponctuation et les espaces ne changent rien', () => {
  assert.deepEqual(found('ECARLATE'), ['Pokémon Écarlate']);
  assert.deepEqual(found('écarlate poke'), ['Pokémon Écarlate']);
  assert.equal(found('la')[0], 'The Last of Us™ Part I', '« The » ne compte pas comme le début');
  assert.equal(found('the last')[0], 'The Last of Us™ Part I');
  for (const query of ['spider man', 'spider-man', 'spiderman', 'marvels spider']) assert.deepEqual(found(query), ['Marvel’s Spider-Man 2'], query);
  assert.deepEqual(found('...'), GAMES.map((g) => g.title), 'rien que de la ponctuation : toute la Bibliothèque');
});

test('le nom d’une boutique vient après les titres', () => {
  const list = [game('a', 'Portal', { store_name: 'Steam' }), game('b', 'SteamWorld Dig'), game('c', 'Full Steam Ahead')];
  assert.deepEqual(searchGames(list, ['steam']).map((g) => g.title), ['SteamWorld Dig', 'Full Steam Ahead', 'Portal']);
});

test('les jeux déjà achetés et Game Pass suivent les jeux installés, classés de la même façon', () => {
  const copy = (title: string): OwnedGame => ({ id: `steam:${title}`, title, store_id: 'steam', store_name: 'Steam', cover_data_url: null } as OwnedGame);
  const pass = (id: string, title: string): PassGame => ({ id, title, plans: ['pc'], genres: [], package: id } as unknown as PassGame);
  state.ownedGames = [copy('Enigma'), copy('Mass Effect')];
  state.passPlan = 'pc';
  state.passGames = [pass('p1', 'Automata'), pass('p2', 'Mafia')];
  assert.deepEqual(found('ma').slice(-5), ['Animal Crossing', 'Mass Effect', 'Enigma', 'Mafia', 'Automata']);
  state.passPlan = null;
  state.passGames = [];
});

test('1 500 jeux : une lettre de plus ne se sent pas', () => {
  state.games = Array.from({ length: 1500 }, (_, i) => game(`epic:n${i}`, `${GAMES[i % GAMES.length].title} ${i}`));
  const search = (query: string) => {
    state.searchQuery = query;
    return getVisibleItems();
  };
  search('m');
  const start = performance.now();
  for (const query of ['ma', 'mar', 'mari', 'mario']) search(query);
  const each = (performance.now() - start) / 4;
  assert.ok(each < 25, `${each.toFixed(1)} ms par lettre`);
});

// --- Le clavier de recherche

test('clavier de recherche : quatre rangées, les chiffres avec les accents ; ailleurs, rien ne change', async () => {
  await press('l3');
  assert.ok(document.querySelector('.vesper-keyboard')!.classList.contains('vk-search'));
  assert.equal(keys().length, 4);
  assert.deepEqual(keys()[0].slice(0, 3), ['a', 'z', 'e']);
  const page = all('.vk-key').find((key) => key.textContent!.includes('123'))!;
  click(page);
  assert.deepEqual(keys()[0], ['1', '2', '3', '4', '5', '6', '7', '8', '9', '0']);
  assert.ok(keys().flat().includes('é'));
  keyboard.close();

  const input = document.createElement('input');
  keyboard.open({ input } as never);
  assert.ok(!document.querySelector('.vesper-keyboard')!.classList.contains('vk-search'));
  assert.equal(keys().length, 5);
  assert.equal(keys()[0][0], '1');
  keyboard.close();
});

test('le nombre de jeux trouvés suit chaque lettre, et disparaît avec la recherche', async () => {
  await press('l3');
  const count = $('searchCount');
  assert.equal(count.hidden, true);
  type('ma');
  assert.equal(count.textContent, '5 jeux');
  type('rik');
  assert.equal(count.textContent, 'Aucun jeu');
  setSearchQuery('kart');
  assert.equal(count.textContent, '1 jeu');
  setSearchQuery('');
  assert.equal(count.hidden, true);
});

// --- Les dernières recherches

const remember = (...queries: string[]) => {
  for (const query of queries) {
    setSearchQuery(query);
    openChosenHub();
    closeGameHub();
  }
  setSearchQuery('');
};

test('seule une recherche qui a mené à un jeu est retenue, cinq au plus, la dernière devant', () => {
  remember('max', 'kart', 'last', 'pokemon', 'spider', 'Kart', 'galaxy');
  assert.deepEqual(recentSearches(), ['galaxy', 'Kart', 'spider', 'pokemon', 'last']);
  remember('introuvable');
  assert.equal(recentSearches()[0], 'galaxy', 'aucun jeu trouvé : rien à retenir');
  openChosenHub();
  closeGameHub();
  assert.equal(recentSearches().length, 5, 'sans recherche : rien à retenir');
});

test('chaque joueur a les siennes', () => {
  remember('kart');
  const { profile } = state;
  state.profile = { ...profile, id: 'autre' };
  assert.deepEqual(recentSearches(), []);
  remember('max');
  state.profile = profile;
  assert.deepEqual(recentSearches(), ['kart']);
});

test('à la manette : juste au-dessus du clavier, et une seule touche pour chercher', async () => {
  remember('max', 'kart');
  await press('l3');
  assert.deepEqual(keys()[0], ['kart', 'max', 'Tout effacer']);
  assert.ok(!document.querySelector('.vk-key-recent.focused-row'), 'le clavier s’ouvre sur ses lettres');
  await press('up', 'confirm');
  assert.equal(keyboard.isOpen(), false);
  assert.equal(($('librarySearch') as HTMLInputElement).value, 'kart');
  assert.deepEqual(getVisibleItems().map((item) => item.game!.title), ['Mario Kart 8 Deluxe']);
});

test('dès la première lettre, elles laissent la place aux jeux', async () => {
  remember('kart');
  await press('l3');
  type('m');
  assert.ok(document.querySelector('.vesper-keyboard')!.classList.contains('typed'));
  await press('up', 'up', 'up', 'up', 'up');
  assert.ok(!document.querySelector('.vk-recent .focused-row'), 'on ne choisit pas ce qu’on ne voit pas');
});

test('« Tout effacer » vide la liste', async () => {
  remember('max', 'kart');
  await press('l3');
  await press('up', 'left');
  assert.equal(document.querySelector('.vk-key.focused-row')!.textContent!.trim(), 'Tout effacer');
  await press('confirm');
  assert.deepEqual(recentSearches(), []);
  assert.equal(document.querySelector('.vk-recent'), null);
  assert.equal(keyboard.isOpen(), true, 'on peut écrire tout de suite');
  assert.ok(document.querySelector('.vk-key.focused-row'));
});

test('à la souris : sous le champ, tant qu’il est vide', () => {
  remember('kart');
  const input = $('librarySearch') as HTMLInputElement;
  input.focus();
  const list = $('searchRecents');
  assert.equal(list.hidden, false);
  click(list.querySelector('[data-recent-search]')!);
  assert.equal(input.value, 'kart');
  assert.equal(getVisibleItems().length, 1);
  assert.equal(list.hidden, true);
  input.blur();
});

// --- Le pied

test('pied de la Bibliothèque : le temps de jeu et la dernière partie, ou « Jamais lancé »', async () => {
  replies.play_time = { sessions: [{ game_id: 'epic:galaxy', start: NOW - 86400 - 7200, seconds: 7200 }], shops: {}, playnite: [] };
  await loadPlayTime();
  state.games = GAMES.map((g) => (g.id === 'epic:galaxy' ? { ...g, last_played_unix: NOW - 86400 } : g));
  renderStage();
  assert.equal($('heroStore').textContent, '2 h de jeu · Hier · Epic Games');
  state.selectedIndex = getVisibleItems().findIndex((item) => item.game!.id === 'epic:pokemon');
  renderStage();
  assert.equal($('heroStore').textContent, 'Jamais lancé · Epic Games');
});

// --- Les filtres

test('filtres : le panneau des Réglages, un seul « Fermer », et le nombre de jeux qui suit', async () => {
  openFilterDrawer();
  const drawer = $('libraryFilterDrawer');
  assert.ok(drawer.matches('.settings-picker.open'));
  const closers = () => [...drawer.querySelectorAll('button, .pad-hints span')].filter((el) => el.textContent!.trim() === 'Fermer');
  assert.equal(closers().length, 1);
  assert.match(drawer.textContent!, /8 jeux affichés/);

  const row = [...drawer.querySelectorAll('[role="switch"]')][0];
  assert.equal(row.getAttribute('aria-checked'), 'false');
  click(row);
  assert.equal(drawer.querySelector('[role="switch"]')!.getAttribute('aria-checked'), 'true');
  assert.match(drawer.textContent!, /3 jeux affichés/);
  assert.equal(all('#gameRail .poster').length, 3, 'la Bibliothèque derrière suit');

  click(closers()[0]);
  assert.equal(state.filterDrawer.open, false);
});

test('filtres : dans une liste, rond ou gauche reviennent aux filtres, puis rond ferme', async () => {
  openFilterDrawer();
  await press('confirm');
  assert.ok(document.querySelector('.filter-drawer-row.pick-option'));
  await press('left');
  assert.ok(document.querySelector('.filter-drawer-row.set-row'));
  await press('confirm', 'cancel');
  assert.equal(state.filterDrawer.open, true);
  await press('cancel');
  assert.equal(state.filterDrawer.open, false);
});

test('aucune erreur imprévue pendant ces essais', async () => {
  await settle();
  emit('vesper://pad', { action: 'cancel', brand: 'playstation' });
  assert.deepEqual(errors, []);
});
