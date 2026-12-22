import assert from 'node:assert/strict';
import { after, before, test } from 'node:test';
import { chosen, dispatchControllerAction, emit, errors, press, replies, settle, state } from './helpers.js';

after(() => setTimeout(() => process.exit(), 50));

const { showScreen, renderStage, openSeeAll } = await import('../src/js/home.js');
const { openGameHub, closeGameHub } = await import('../src/js/game-hub.js');
const name = () => chosen().getAttribute('aria-label');
const small = state.games;
const many = Array.from({ length: 90 }, (_, i) => ({
  id: `steam:${i + 1}`,
  store_id: 'steam',
  store_name: 'steam',
  title: `Jeu ${i + 1}`,
  last_played_unix: 0
}));

function useGames(games) {
  state.games = games;
  state.selectedIndex = 0;
  renderStage();
}

test('la Fiche lance son propre jeu, pas celui choisi derrière', async () => {
  openGameHub('steam:5');
  await press('confirm');
  assert.equal(state.launchModeModal.open, true);
  assert.equal(state.launchModeModal.game.id, 'steam:5');
  await press('cancel');
});

test('L1 / R1 : chaque écran garde sa position', async () => {
  showScreen('home');
  await press('right', 'right');
  const home = name();
  await press('rb', 'right');
  const library = name();
  assert.notEqual(state.selectedIndex, 0);
  await press('lb');
  assert.equal(state.screen, 'home');
  assert.equal(name(), home);
  await press('rb');
  assert.equal(name(), library);
  await press('cancel');
  assert.equal(name(), home, 'Rond ramène aussi au même jeu');
});

test('la rangée de l’accueil est gardée elle aussi', async () => {
  await press('rt');
  assert.equal(state.homeRowId, 'favorites');
  await press('rb', 'lb');
  assert.equal(state.homeRowId, 'favorites');
  await press('lt');
});

test('« Tout voir » et un autre filtre repartent du début', async () => {
  await press('rb', 'right', 'right', 'lb');
  openSeeAll({ kind: 'see-all', rowId: 'main' });
  assert.equal(state.selectedIndex, 0);
  await press('cancel');
});

test('un jeu lancé reste choisi après le rechargement de la bibliothèque', async () => {
  showScreen('library');
  state.librarySort = 'name';
  renderStage();
  await press('right', 'right');
  const id = 'steam:3';
  assert.equal(name(), 'Jeu 3');
  state.globalProfile.desktop_launch_mode = 'desktop';
  replies.launch_installed_game = () => ({ games: small.map((g) => (g.id === id ? { ...g, last_played_unix: 900 } : g)) });
  await press('confirm');
  await settle();
  emit('vesper://launch', { game_id: id, state: 'front' });
  assert.equal(name(), 'Jeu 3');
  state.globalProfile.desktop_launch_mode = 'ask';
  state.librarySort = 'recent';
  showScreen('home');
});

test('grande bibliothèque : favori, jaquette et statut se voient tout de suite', async () => {
  useGames(many);
  showScreen('library');
  await press('right');
  assert.equal(name(), 'Jeu 2');
  assert.equal(chosen().querySelector('.poster-fav'), null);
  replies.set_game_favorite = ({ gameId }) => ({ favorite_game_ids: ['steam:3', gameId] });
  await press('west');
  await settle();
  assert.ok(chosen().querySelector('.poster-fav'), 'étoile affichée');

  emit('vesper://cover-ready', { game_id: 'steam:2', cover_data_url: 'http://asset.localhost/2.jpg' });
  await new Promise((r) => setTimeout(r, 300));
  assert.equal(chosen().querySelector('img').getAttribute('src'), 'http://asset.localhost/2.jpg');

  const untouched = document.querySelector('#gameRail [data-idx="4"]');
  state.gameMeta['steam:2'] = { status: 'completed' };
  renderStage();
  assert.ok(chosen().querySelector('.poster-badge.is-done'), 'badge Terminé affiché');
  assert.equal(document.querySelector('#gameRail [data-idx="4"]'), untouched, 'les autres cartes ne sont pas recréées');
});

test('grande bibliothèque défilée : la progression est sur la bonne jaquette', async () => {
  state.selectedIndex = 60;
  const rail = document.getElementById('gameRail');
  Object.defineProperty(rail, 'scrollTop', { value: 5000, configurable: true, writable: true });
  renderStage();
  assert.ok(rail.querySelector('.virtual-spacer'), 'liste raccourcie');
  emit('vesper://updates', [{ game_id: 'steam:61', title: 'Jeu 61', store: 'steam', state: 'downloading', progress: 0.42 }]);
  const badges = [...rail.querySelectorAll('.poster-update')].map((el) => el.parentElement.getAttribute('aria-label'));
  assert.deepEqual(badges, ['Jeu 61']);
  emit('vesper://updates', []);
  rail.scrollTop = 0;
  useGames(small);
  showScreen('home');
});

test('L3 cherche et R3 ouvre les filtres, d’où que l’on soit', async () => {
  showScreen('home');
  await press('l3');
  assert.equal(state.screen, 'library');
  assert.equal(window.VesperKeyboard.isOpen(), true);
  await press('cancel');
  showScreen('home');
  await press('r3');
  assert.equal(state.filterDrawer.open, true);
  await press('r3');
  assert.equal(state.filterDrawer.open, false, 'R3 referme aussi');
  showScreen('home');
});

test('le stick droit fait défiler la Fiche sans changer le choix', async () => {
  openGameHub('steam:5');
  const shell = document.querySelector('#gameHub .hub-shell');
  const moves = [];
  shell.scrollBy = (options) => moves.push(options.top);
  const before = state.gameHub.focusIndex;
  dispatchControllerAction('scroll_down', 'playstation');
  dispatchControllerAction('scroll_up', 'playstation');
  assert.equal(moves.length, 2);
  assert.ok(moves[0] > 0 && moves[1] < 0);
  assert.equal(state.gameHub.focusIndex, before);
  closeGameHub();
});

test('le stick droit saute une page de jaquettes en Bibliothèque', async () => {
  useGames(many);
  showScreen('library');
  dispatchControllerAction('scroll_down', 'playstation');
  assert.ok(state.selectedIndex > 0);
  useGames(small);
  showScreen('home');
});

test('dans l’en-tête, les aides parlent de l’en-tête', async () => {
  const hints = () => document.getElementById('stageHints').textContent;
  assert.ok(hints().includes('Réglages'));
  await press('up');
  assert.equal(state.zone, 'header');
  assert.ok(hints().includes('Jeux') && !hints().includes('Réglages'), hints());
  await press('down');
  assert.ok(hints().includes('Réglages'));
});

test('aucune erreur imprévue pendant ces essais', () => assert.deepEqual(errors, []));
