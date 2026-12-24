import assert from 'node:assert/strict';
import { after, before, test } from 'node:test';
import { chosen, dispatchControllerAction, emit, errors, press, replies, settle, state } from './helpers.js';

after(() => setTimeout(() => process.exit(), 50));

const { showScreen, renderStage, openSeeAll, railFirst, gridTop, railOffset } = await import('../src/js/home.js');
const { openGameHub, closeGameHub } = await import('../src/js/game-hub.js');
const name = () => chosen()!.getAttribute('aria-label');
const small = state.games;
const many = Array.from({ length: 90 }, (_, i) => ({
  id: `steam:${i + 1}`,
  store_id: 'steam',
  store_name: 'steam',
  title: `Jeu ${i + 1}`,
  last_played_unix: 0
}));

function useGames(games: any) {
  state.games = games;
  state.selectedIndex = 0;
  renderStage();
}

test('la Fiche lance son propre jeu, pas celui choisi derrière', async () => {
  openGameHub('steam:5');
  await press('confirm');
  assert.equal(state.launchModeModal.open, true);
  assert.equal(state.launchModeModal.game!.id, 'steam:5');
  await press('cancel');
  closeGameHub({ covered: true });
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
  openSeeAll({ kind: 'see-all', rowId: 'main' } as never);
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
  assert.equal(chosen()!.querySelector<HTMLElement>('.poster-fav'), null);
  replies.set_game_favorite = ({ gameId }: { gameId: string }) => ({ favorite_game_ids: ['steam:3', gameId] });
  await press('west');
  await settle();
  assert.ok(chosen()!.querySelector<HTMLElement>('.poster-fav'), 'étoile affichée');

  emit('vesper://cover-ready', { game_id: 'steam:2', cover_data_url: 'http://asset.localhost/2.jpg' });
  await new Promise((r) => setTimeout(r, 300));
  assert.equal(chosen()!.querySelector<HTMLImageElement>('img')!.getAttribute('src'), 'http://asset.localhost/2.jpg');

  const untouched = document.querySelector<HTMLElement>('#gameRail [data-idx="4"]');
  state.gameMeta['steam:2'] = { status: 'completed' };
  renderStage();
  assert.ok(chosen()!.querySelector<HTMLElement>('.poster-badge.is-done'), 'badge Terminé affiché');
  assert.equal(document.querySelector<HTMLElement>('#gameRail [data-idx="4"]'), untouched, 'les autres cartes ne sont pas recréées');
});

test('grande bibliothèque défilée : la progression est sur la bonne jaquette', async () => {
  state.selectedIndex = 60;
  const rail = document.getElementById('gameRail');
  Object.defineProperty(rail, 'scrollTop', { value: 5000, configurable: true, writable: true });
  renderStage();
  assert.ok(rail!.querySelector<HTMLElement>('.virtual-spacer'), 'liste raccourcie');
  emit('vesper://updates', [{ game_id: 'steam:61', title: 'Jeu 61', store: 'steam', state: 'downloading', progress: 0.42 }]);
  const badges = [...rail!.querySelectorAll<HTMLElement>('.poster-update')].map((el) => el.parentElement!.getAttribute('aria-label'));
  assert.deepEqual(badges, ['Jeu 61']);
  emit('vesper://updates', []);
  rail!.scrollTop = 0;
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
  const shell = document.querySelector<HTMLElement>('#gameHub .hub-shell');
  const moves: any[] = [];
  shell!.scrollBy = (options?: number | ScrollToOptions) => moves.push((options as ScrollToOptions).top);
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
  const hints = () => document.getElementById('stageHints')!.textContent;
  assert.ok(hints().includes('Réglages'));
  await press('up');
  assert.equal(state.zone, 'header');
  assert.ok(hints().includes('Jeux') && !hints().includes('Réglages'), hints());
  await press('down');
  assert.ok(hints().includes('Réglages'));
});

test('aucune erreur imprévue pendant ces essais', () => assert.deepEqual(errors, []));

test('la rangée reste immobile tant que le choix tient à l’écran', () => {
  const walk = (first: any, indexes: any) => indexes.map((i: any) => (first = railFirst(first, i, 12, 6)));
  // Vers la droite : rien ne bouge avant l'avant-dernière jaquette visible
  assert.deepEqual(walk(0, [0, 1, 2, 3, 4, 5, 6]), [0, 0, 0, 0, 0, 1, 2]);
  // Au bout, la dernière jaquette se cale à droite, sans vide
  assert.deepEqual(walk(4, [9, 10, 11]), [5, 6, 6]);
  // Au retour, elle ne repart qu'en approchant du bord gauche
  assert.deepEqual(walk(6, [10, 9, 8, 7, 6, 5]), [6, 6, 6, 6, 5, 4]);
  assert.equal(railFirst(5, 1, 3, 6), 0, 'une rangée courte ne défile jamais');
  assert.equal(railFirst(0, 3, 12, 2), 2, 'écran très étroit : le choix reste visible');
});

test('Bibliothèque : la grille ne défile que si la jaquette dépasse', () => {
  const at = (from: any, top: any) => gridTop(from, { top, height: 300, margin: 20, view: 700, max: 2000 });
  assert.equal(at(500, 700), 500, 'déjà visible : rien ne bouge');
  assert.equal(at(500, 400), 380, 'au-dessus');
  assert.equal(at(500, 1000), 620, 'en dessous');
  assert.equal(at(500, 5), 0);
  assert.equal(at(1900, 2500), 2000);
});

test('Bibliothèque : le cadre attend la jaquette là où elle s’arrête', async () => {
  showScreen('library');
  const rail = document.getElementById('gameRail');
  const set = (el: HTMLElement, values: any) => {
    for (const [key, value] of Object.entries(values)) Object.defineProperty(el, key, { value, configurable: true, writable: true });
  };
  set(rail!, { scrollTop: 600, clientHeight: 700, scrollHeight: 2700 });
  set(chosen()!, { offsetTop: 300, offsetHeight: 300 });
  renderStage();
  const { x, y } = railOffset(chosen()!);
  assert.equal(x, 0);
  assert.ok(y >= 300, 'le défilement qui reste est compté d’avance');
  rail!.dispatchEvent(new window.Event('wheel'));
  assert.deepEqual(railOffset(chosen()!), { x: 0, y: 0 }, 'la molette reprend la main');
  for (const key of ['scrollTop', 'clientHeight', 'scrollHeight']) delete (rail as unknown as Record<string, unknown>)[key];
  showScreen('home');
});
