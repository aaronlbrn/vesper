import assert from 'node:assert/strict';
import { after, before, test } from 'node:test';
import { calls, chosen, emit, errors, press, replies, settle, state } from './helpers.js';

after(() => setTimeout(() => process.exit(), 50));

const { showScreen } = await import('../src/js/home.js');
const { setSearchQuery } = await import('../src/js/games.js');
const { loadOwnedGames } = await import('../src/js/owned.js');

const owned = (id: number, title: string) => ({ id: `steam:${id}`, store_id: 'steam', store_name: 'Steam', title, cover_data_url: null });
const LIST = [owned(1, 'Jeu 1'), owned(620, 'Portal 2'), owned(400, 'Portal'), owned(80, 'Jeu 8'), owned(50, 'Abzû')];
const tabs = () => [...document.querySelectorAll<HTMLElement>('#storeTabList [data-filter]')];
const ownedTab = () => tabs().find((el) => el.dataset.filter === 'owned');
const names = () => [...document.querySelectorAll<HTMLElement>('#gameRail .poster')].map((el) => el.getAttribute('aria-label'));
const text = (id: string) => document.getElementById(id)!.textContent;
const called = (cmd: string) => calls.filter((c) => c.cmd === cmd);

async function openOwned() {
  showScreen('library', { fresh: true });
  ownedTab()!.click();
  await settle();
}

before(async () => {
  replies.owned_games = LIST;
  await loadOwnedGames();
});

test('dernier onglet : les jeux possédés qui ne sont installés nulle part, par nom', async () => {
  showScreen('library');
  assert.equal(tabs().at(-1)!.dataset.filter, 'owned');
  assert.equal(ownedTab()!.textContent, 'À installer (3)');
  await openOwned();
  // Jeu 1 est installé, Jeu 8 l'est par une autre boutique
  assert.deepEqual(names(), ['Abzû, pas installé', 'Portal, pas installé', 'Portal 2, pas installé']);
  assert.equal(text('btnPlayLabel'), 'Installer');
  assert.equal(text('heroStore'), 'Steam · Pas installé');
  for (const id of ['btnGameFavorite', 'btnGameHub', 'btnGameOptions']) {
    assert.equal(document.getElementById(id)!.style.display, 'none', id);
  }
  assert.match(text('stageHints'), /Installer/);
  assert.doesNotMatch(text('stageHints'), /Fiche|Filtres/);
});

test('l’accueil et « Tous » ne montrent que les jeux installés', async () => {
  showScreen('library', { fresh: true });
  tabs()[0].click();
  assert.equal(names().length, state.games.length);
  showScreen('home');
  assert.ok(!names().some((n) => n!.startsWith('Portal')));
});

test('une recherche dans « Tous » trouve aussi un jeu à installer, après les autres', async () => {
  showScreen('library');
  setSearchQuery('portal');
  assert.deepEqual(names(), ['Portal, pas installé', 'Portal 2, pas installé']);
  setSearchQuery('jeu');
  assert.equal(names().length, 9);
  setSearchQuery('');
});

test('Croix demande l’installation à Steam, et la manette devient souris', async () => {
  await openOwned();
  await press('right', 'confirm');
  await settle();
  assert.deepEqual(called('install_owned_game').map((c) => c.args), [{ gameId: 'steam:400', withPad: true }]);
  assert.match(document.body.textContent, /Portal : Steam ouvre sa fenêtre/);
  assert.equal(state.launchModeModal.open, false);
  assert.equal(called('launch_installed_game').length, 0);
});

test('un refus de Steam se voit', async () => {
  replies.install_owned_game = () => Promise.reject('Steam introuvable');
  await press('confirm');
  await settle();
  assert.match(document.body.textContent, /Steam introuvable/);
  delete replies.install_owned_game;
});

test('Favori, Options, Fiche et filtres ne font rien sur un jeu absent', async () => {
  await openOwned();
  const favorites = called('set_game_favorite').length;
  await press('west', 'north', 'create', 'r3');
  assert.equal(called('set_game_favorite').length, favorites);
  assert.equal(state.settings.mode, null);
  assert.equal(state.gameHub.open, false);
  assert.equal(state.filterDrawer.open, false);
});

test('le choix multiple laisse de côté les jeux à installer', async () => {
  const before = called('install_owned_game').length;
  await openOwned();
  state.batchMode = true;
  await press('confirm');
  chosen()!.click();
  await settle();
  assert.equal(state.batchSelectedIds.size, 0);
  assert.equal(called('install_owned_game').length, before);
  state.batchMode = false;
});

test('les filtres d’une autre liste ne vident pas l’onglet', async () => {
  state.libraryFilters.unplayed = false;
  state.libraryFilters.genre = 'Action';
  await openOwned();
  assert.equal(names().length, 3);
  assert.equal(document.getElementById('libraryTools')!.hidden, true);
  state.libraryFilters.genre = '';
});

test('le stick droit saute de lettre en lettre, sans changer le tri des autres listes', async () => {
  const sort = state.librarySort;
  await openOwned();
  await press('scroll_down');
  assert.equal(chosen()!.getAttribute('aria-label'), 'Portal, pas installé');
  assert.equal(state.librarySort, sort);
});

test('le téléchargement se suit sur la jaquette, puis le jeu rejoint la bibliothèque', async () => {
  await openOwned();
  await press('right');
  emit('vesper://updates', [
    { game_id: 'steam:400', title: 'Portal', store: 'steam', state: 'downloading', progress: 0.42, new_install: true }
  ]);
  assert.match(chosen()!.querySelector<HTMLElement>('.poster-update')!.textContent, /42\u00a0%/);
  assert.match(text('heroUpdate'), /42\u00a0%/);
  replies.rescan_library = {
    library: {
      games: [...state.games, { ...LIST[2], last_played_unix: 0 }],
      stores: state.stores
    }
  };
  emit('vesper://updates', []);
  await settle();
  assert.deepEqual(names(), ['Abzû, pas installé', 'Portal 2, pas installé']);
  assert.equal(ownedTab()!.textContent, 'À installer (2)');
});

test('Epic et GOG : chaque jeu garde sa boutique, et l’onglet dit quelle liste manque', async () => {
  const note = () => document.getElementById('ownedNote');
  replies.owned_games = LIST;
  await loadOwnedGames();
  await openOwned();
  // gog:8 est installé, mais aucun jeu GOG n’est dans la liste
  assert.equal(note()!.hidden, false);
  assert.match(note()!.textContent, /GOG Galaxy/);
  assert.doesNotMatch(note()!.textContent, /Epic/);

  replies.owned_games = [
    ...LIST,
    { id: 'epic:Sugar', store_id: 'epic', store_name: 'Epic Games', title: 'Rocket League', cover_data_url: null },
    { id: 'gog:77', store_id: 'gog', store_name: 'GOG', title: 'Stellaris', cover_data_url: null }
  ];
  await loadOwnedGames();
  await openOwned();
  assert.equal(note()!.hidden, true);
  assert.ok(names().includes('Rocket League, pas installé') && names().includes('Stellaris, pas installé'));
  tabs()[0].click();
  assert.equal(note()!.hidden, true);
  replies.owned_games = LIST;
  await loadOwnedGames();
});

test('un jeu Rockstar à installer : sa boutique se voit, se filtre, et son launcher s’ouvre', async () => {
  replies.owned_games = [...LIST, { id: 'rockstar:rdr2', store_id: 'rockstar', store_name: 'Rockstar Games', title: 'Red Dead Redemption 2', cover_data_url: null }];
  await loadOwnedGames();
  state.ownedStore = 'rockstar';
  await openOwned();
  assert.deepEqual(names(), ['Red Dead Redemption 2, pas installé']);
  assert.equal(text('heroStore'), 'Rockstar Games · Pas installé');
  await press('confirm');
  await settle();
  assert.deepEqual(called('install_owned_game').at(-1)!.args, { gameId: 'rockstar:rdr2', withPad: true });
  state.ownedStore = '';
  replies.owned_games = LIST;
  await loadOwnedGames();
});

// Portal est dans les trois boutiques, avec les écarts de nom vus en vrai
const copy = (id: string, name: string, title: string) => ({ id, store_id: id.split(':')[0], store_name: name, title, cover_data_url: null });
const MANY = [
  ...LIST,
  copy('epic:Bacon', 'Epic Games', 'PORTAL\u00a0™'),
  copy('epic:Jeu', 'Epic Games', 'JEU\u00a08'),
  copy('epic:Sugar', 'Epic Games', 'Rocket League'),
  copy('gog:400', 'GOG', 'Portal'),
  copy('gog:77', 'GOG', 'Stellaris')
];
const useList = async (list: any) => {
  // Portal, installé plus haut, est désinstallé
  delete replies.rescan_library;
  state.games = state.games.filter((g) => g.id !== 'steam:400');
  replies.owned_games = list;
  await loadOwnedGames();
  await openOwned();
};
const portal = () => [...document.querySelectorAll<HTMLElement>('#gameRail .poster')].find((el) => el.getAttribute('aria-label') === 'Portal, pas installé');

test('un jeu présent dans plusieurs boutiques n’a qu’une jaquette, et demande laquelle l’installe', async () => {
  await useList(MANY);
  assert.equal(ownedTab()!.textContent, 'À installer (5)');
  assert.deepEqual(
    names().map((n) => n!.replace(', pas installé', '')),
    ['Abzû', 'Portal', 'Portal 2', 'Rocket League', 'Stellaris']
  );
  await press('right');
  assert.equal(text('heroStore'), 'Steam / Epic Games / GOG · Pas installé');
  const before = called('install_owned_game').length;
  await press('confirm');
  assert.equal(called('install_owned_game').length, before, 'rien ne part avant le choix');
  assert.equal(state.launchModeModal.open, true);
  assert.deepEqual(
    [...document.querySelectorAll<HTMLElement>('#launchModeModal .setup-choice')].map((el) => el.textContent.trim()),
    ['Steam', 'Epic Games', 'GOG']
  );
  await press('up', 'confirm');
  await settle();
  assert.equal(state.launchModeModal.open, false);
  assert.equal(called('install_owned_game').at(-1)!.args.gameId, 'gog:400');
  assert.match(document.body.textContent, /Portal : GOG ouvre sa fenêtre/);
});

test('annuler le choix de la boutique n’installe rien ; la souris choisit aussi', async () => {
  const before = called('install_owned_game').length;
  await press('confirm', 'cancel');
  assert.equal(state.launchModeModal.open, false);
  assert.equal(called('install_owned_game').length, before);
  await press('confirm');
  document.querySelectorAll<HTMLElement>('#launchModeModal .setup-choice')[1].click();
  await settle();
  assert.equal(called('install_owned_game').at(-1)!.args.gameId, 'epic:Bacon');
});

test('le téléchargement d’une boutique se suit sur la jaquette commune', async () => {
  emit('vesper://updates', [{ game_id: 'gog:400', title: 'Portal', store: 'gog', state: 'downloading', progress: 0.1, new_install: true }]);
  assert.match(portal()!.querySelector<HTMLElement>('.poster-update')!.textContent, /10\u00a0%/);
  emit('vesper://updates', []);
  await settle();
});

test('R3 range l’onglet par boutique, et le choix ne vaut que là', async () => {
  await useList(MANY);
  assert.match(text('stageHints'), /Filtres/);
  await press('r3');
  assert.equal(state.filterDrawer.open, true);
  const rows = () => [...document.querySelectorAll<HTMLElement>('#libraryFilterDrawer .filter-drawer-row')].map((el) => el.textContent.replace(/\s+/g, ' ').trim());
  assert.match(rows()[0], /^Boutique ‹ Toutes ›$/);
  await press('confirm');
  assert.deepEqual(rows(), ['Toutes', 'Steam (3)', 'Epic Games (2)', 'GOG (2)']);
  await press('down', 'down', 'confirm', 'cancel');
  assert.deepEqual(names(), ['Portal, pas installé', 'Rocket League, pas installé']);
  assert.equal(ownedTab()!.textContent, 'À installer (5)');
  assert.match(text('libraryTools'), /Boutique : Epic Games/);
  assert.equal(document.querySelector<HTMLElement>('#btnFilters .count-badge')!.textContent, '1');

  // La boutique est déjà choisie : pas de question
  await press('confirm');
  await settle();
  assert.equal(state.launchModeModal.open, false);
  assert.equal(called('install_owned_game').at(-1)!.args.gameId, 'epic:Bacon');

  tabs()[0].click();
  assert.equal(names().length, state.games.length);
  assert.equal(document.querySelector<HTMLElement>('#btnFilters .count-badge')!.hidden, true);
  await openOwned();
  document.querySelector<HTMLElement>('[data-remove-filter="store"]')!.click();
  assert.equal(names().length, 5);
});

test('la boutique choisie n’a plus rien à installer : tout revient', async () => {
  state.ownedStore = 'gog';
  await useList([...LIST, copy('epic:Sugar', 'Epic Games', 'Rocket League')]);
  assert.equal(names().length, 4);
  state.ownedStore = '';
  replies.owned_games = LIST;
  await loadOwnedGames();
});

test('changer de langue redemande les noms', async () => {
  const before = called('owned_games').length;
  window.dispatchEvent(new window.CustomEvent('vesper:locale-changed'));
  await settle();
  assert.equal(called('owned_games').length, before + 1);
});

test('sans jeu à installer, pas d’onglet', async () => {
  await openOwned();
  replies.owned_games = [];
  await loadOwnedGames();
  assert.equal(ownedTab(), undefined);
  assert.equal(state.activeFilter, 'all');
});

test('une lecture ratée garde la liste d’avant et ne dérange personne', async () => {
  replies.owned_games = LIST;
  await loadOwnedGames();
  replies.owned_games = () => Promise.reject('illisible');
  await loadOwnedGames();
  assert.ok(ownedTab());
});

test('aucune autre erreur que les deux refus demandés', () => {
  assert.deepEqual(errors, ['install_owned_game : Steam introuvable', 'owned_games : illisible']);
});
