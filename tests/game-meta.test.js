import assert from 'node:assert/strict';
import { after, beforeEach, test } from 'node:test';
import { calls, dispatchControllerAction, errors, replies, settle, state } from './helpers.js';

const { importLocalGameMeta, saveGameMeta } = await import('../src/js/game-meta.js');
const { applyPlayers } = await import('../src/js/players.js');

const $ = (id) => document.getElementById(id);
const last = (cmd) => calls.filter((c) => c.cmd === cmd).at(-1)?.args;
const pad = async (...actions) => {
  for (const action of actions) dispatchControllerAction(action, 'playstation');
  await settle();
};
const KEY = 'vesper.game.meta';
const store = window.localStorage;

beforeEach(() => {
  calls.length = 0;
});
after(() => setTimeout(() => process.exit(), 50));

test('les notes gardées par la page passent dans les réglages, puis l’ancienne copie est effacée', async () => {
  const players = [{ id: 'owner', name: 'Un' }, { id: 'p2', name: 'Deux' }];
  store.setItem(
    KEY,
    JSON.stringify({
      'steam:1': { note: 'Chapitre 4', status: 'playing', times: { main: 3600.4 } },
      'steam:2': { note: 'vieille' },
      'steam:3': 7
    })
  );
  store.setItem(`${KEY}.p2`, JSON.stringify({ 'steam:1': { status: 'inconnu', note: 'la sienne' } }));

  const first = { players, game_meta: { owner: { 'steam:2': { note: 'récente' } } } };
  applyPlayers(first);
  await importLocalGameMeta(first);
  assert.deepEqual(last('import_game_meta').meta, {
    owner: { 'steam:1': { note: 'Chapitre 4', status: 'playing', times: { main: 3600 } }, 'steam:2': { note: 'vieille' } },
    p2: { 'steam:1': { note: 'la sienne' } }
  });
  assert.equal(state.gameMeta['steam:1'].note, 'Chapitre 4', 'affichée tout de suite');
  assert.equal(state.gameMeta['steam:2'].note, 'récente', 'les réglages passent avant');
  assert.ok(store.getItem(KEY), 'gardée tant que le fichier n’a pas été relu');

  // Réglages repris d'une copie plus ancienne : on recommence
  calls.length = 0;
  applyPlayers({ players });
  await importLocalGameMeta({ players });
  assert.ok(last('import_game_meta'));

  // Relues dans le fichier : l'ancienne copie part, une note effacée ne revient pas
  calls.length = 0;
  const next = { players, game_meta: { owner: {}, p2: {} } };
  applyPlayers(next);
  await importLocalGameMeta(next);
  assert.equal(last('import_game_meta'), undefined);
  assert.deepEqual(state.gameMeta, {});
  assert.equal(store.getItem(KEY), null);
  assert.equal(store.getItem(`${KEY}.p2`), null);
});

test('un import raté garde l’ancienne copie', async () => {
  store.setItem(KEY, JSON.stringify({ 'steam:1': { note: 'à garder' } }));
  replies.import_game_meta = () => Promise.reject('disque plein');
  applyPlayers({ players: [{ id: 'owner', name: 'Un' }] });
  await importLocalGameMeta({});
  assert.equal(state.gameMeta['steam:1'].note, 'à garder');
  assert.ok(store.getItem(KEY));
  assert.equal(store.getItem(`${KEY}.imported`), null);
  assert.deepEqual(errors.splice(0), ['import_game_meta : disque plein']);
  replies.import_game_meta = null;
  store.removeItem(KEY);
});

test('chaque changement est enregistré pour ce jeu et ce joueur, un échec est dit', async () => {
  state.gameMeta = { 'steam:1': { note: 'x' } };
  await saveGameMeta('steam:1', { status: 'playing' });
  assert.deepEqual(last('save_game_meta'), {
    playerId: 'owner',
    gameId: 'steam:1',
    meta: { note: 'x', status: 'playing' }
  });
  await saveGameMeta('steam:1', { status: '', note: '' });
  assert.deepEqual(last('save_game_meta').meta, {});
  assert.deepEqual(state.gameMeta, {});

  replies.save_game_meta = () => Promise.reject('disque plein');
  await saveGameMeta('steam:1', { note: 'y' });
  assert.match($('toast').textContent, /Rien n’a été enregistré : disque plein/);
  assert.deepEqual(errors.splice(0), ['save_game_meta : disque plein']);
  replies.save_game_meta = null;
  state.gameMeta = {};
});

test('filtres : une liste de choix, à la manette et à la souris', async () => {
  const { openFilterDrawer } = await import('../src/js/home.js');
  const drawer = $('libraryFilterDrawer');
  const focused = () => drawer.querySelector('.focused-row');
  openFilterDrawer();
  await pad('down', 'confirm');
  assert.equal(drawer.querySelector('h3').textContent, 'Statut');
  await pad('up');
  assert.equal(state.libraryFilters.status, '', 'parcourir ne filtre pas');
  await pad('cancel');
  assert.equal(state.filterDrawer.open, true, 'Retour revient aux filtres');
  assert.match(focused().textContent, /Statut/);

  await pad('confirm', 'down', 'down', 'confirm');
  assert.equal(state.libraryFilters.status, 'playing');
  assert.equal(state.filterDrawer.picker, null);
  assert.match(focused().textContent, /En cours/);

  focused().click();
  assert.equal(drawer.querySelector('[aria-selected="true"]').textContent.trim(), 'En cours');
  drawer.querySelector('[data-filter-option="0"]').click();
  assert.equal(state.libraryFilters.status, '');

  // Gauche ou droite sur une action ne la déclenche pas
  const rows = [...drawer.querySelectorAll('[data-filter-row]')];
  state.filterDrawer.focusIndex = rows.findIndex((r) => /Rechercher/.test(r.textContent));
  await pad('left');
  assert.equal(state.filterDrawer.open, true);
  await pad('cancel');
  assert.equal(state.filterDrawer.open, false);
});

test('réglages : chaque chose à sa place, et un seul assistant', async () => {
  const { getGlobalSettings, getSettingsPages } = await import('../src/js/settings-global.js');
  const categories = [...getGlobalSettings(), ...getSettingsPages()];
  const where = (label) => categories.filter((c) => c.rows.some((r) => r.label === label)).map((c) => c.label);
  assert.deepEqual(where('Sons de Vesper'), ['Son']);
  assert.deepEqual(where('ID d’application Discord'), ['Comptes et clés']);
  assert.deepEqual(where('Refaire la configuration initiale'), []);
  assert.deepEqual(where('Refaire l’assistant de premier démarrage'), ['Avancé']);

  const sounds = categories.flatMap((c) => c.rows).find((r) => r.label === 'Sons de Vesper');
  sounds.set(true);
  assert.equal(state.globalProfile.menu_sounds, true);
  sounds.set(false);
  assert.equal(state.globalProfile.menu_sounds, false);
});

test('aucune erreur imprévue', () => assert.deepEqual(errors, []));
