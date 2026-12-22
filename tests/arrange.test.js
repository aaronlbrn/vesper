// Ranger l'accueil et le multimédia : bouton maintenu, déplacement, dispositions
import assert from 'node:assert/strict';
import { after, afterEach, beforeEach, test } from 'node:test';
import { calls, chosen, dispatchControllerAction, errors, press, settle, state, tap } from './helpers.js';

const js = (name) => import(`../src/js/${name}.js`);
const { showScreen, renderStage } = await js('home');
const { applyPlayers } = await js('players');
const { getHomeRows } = await js('games');
const { getMediaApps } = await js('media-apps');
const { getLayoutRows, HOLD_MS, inOrder, startArrange } = await js('arrange');
const $ = (sel) => window.document.querySelector(sel);

const rows = () => getHomeRows().map((row) => row.id);
const favorites = () => getHomeRows().find((row) => row.id === 'favorites').games.map((g) => g.id);
const saved = () => calls.filter((c) => c.cmd === 'save_layout').map((c) => c.args.layout);
const launches = () => calls.filter((c) => c.cmd === 'launch_game').length + Number(state.launchModeModal.open);
const held = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const settings = (extra) => ({ favorite_game_ids: ['steam:3', 'steam:4', 'steam:5'], ...extra });

function openRow(id) {
  state.homeRowId = id;
  state.selectedIndex = 0;
  renderStage();
}

after(() => setTimeout(() => process.exit(), 50));

beforeEach(() => {
  calls.length = 0;
  applyPlayers(settings());
  showScreen('home', { fresh: true });
});

afterEach(() => {
  tap('cancel');
  state.launchModeModal.open = false;
  $('#launchModeModal').classList.remove('open');
  assert.deepEqual(errors, []);
});

test('un appui court lance au relâchement, maintenir ouvre le rangement sans lancer', async () => {
  openRow('favorites');
  dispatchControllerAction('confirm', 'xbox');
  assert.equal(launches(), 0, 'rien tant que le bouton est enfoncé');
  assert.ok($('#cursor').classList.contains('holding'));
  dispatchControllerAction('confirm_up', 'xbox');
  assert.equal(launches(), 1);
  assert.ok(!$('#cursor').classList.contains('holding'));
  state.launchModeModal.open = false;
  $('#launchModeModal').classList.remove('open');

  dispatchControllerAction('confirm', 'xbox');
  await held(HOLD_MS + 80);
  assert.ok(state.arrange);
  assert.ok($('.tv-stage').classList.contains('arranging'));
  dispatchControllerAction('confirm_up', 'xbox');
  assert.ok(state.arrange, 'relâcher ne valide pas');
  assert.equal(launches(), 0);
  tap('cancel');
  assert.equal(state.arrange, null);
});

test('un autre bouton ou la perte de la fenêtre annule l’appui maintenu', () => {
  openRow('favorites');
  dispatchControllerAction('confirm', 'xbox');
  dispatchControllerAction('right', 'xbox');
  dispatchControllerAction('confirm_up', 'xbox');
  dispatchControllerAction('confirm', 'xbox');
  window.dispatchEvent(new window.Event('blur'));
  dispatchControllerAction('confirm_up', 'xbox');
  assert.equal(launches(), 0);
  assert.equal(state.arrange, null);
});

test('Entrée au clavier : pareil, et la répétition de la touche ne valide pas', async () => {
  openRow('favorites');
  const key = (type, repeat = false) =>
    window.document.body.dispatchEvent(new window.KeyboardEvent(type, { key: 'Enter', bubbles: true, cancelable: true, repeat }));
  key('keydown');
  key('keydown', true);
  key('keyup');
  assert.equal(launches(), 1);
  state.launchModeModal.open = false;
  $('#launchModeModal').classList.remove('open');
  key('keydown');
  await held(HOLD_MS + 80);
  key('keydown', true);
  assert.ok(state.arrange);
  key('keyup');
  key('keydown');
  assert.equal(state.arrange, null);
});

test('les favoris se déplacent, s’arrêtent au bord et sont enregistrés à la validation', () => {
  openRow('favorites');
  assert.deepEqual(favorites(), ['steam:3', 'steam:4', 'steam:5']);
  startArrange();
  assert.ok(!$('#cursor .is-left') && $('#cursor .is-right'), 'pas de flèche au bord');
  const card = chosen();
  tap('right');
  assert.equal(chosen(), card, 'la jaquette est déplacée, pas redessinée');
  assert.equal(card.dataset.idx, '1');
  assert.ok($('#cursor .is-left') && $('#cursor .is-right'));
  tap('right');
  tap('right');
  assert.deepEqual(favorites(), ['steam:4', 'steam:5', 'steam:3']);
  assert.equal(state.selectedIndex, 2);
  assert.deepEqual(
    [...window.document.querySelectorAll('#gameRail .poster')].map((el) => el.dataset.idx),
    ['0', '1', '2']
  );
  assert.equal(saved().length, 0);
  tap('confirm');
  assert.equal(saved().length, 1);
  assert.equal(saved()[0].favorites_sort, 'custom');
  assert.deepEqual(saved()[0].orders.favorites, ['steam:4', 'steam:5', 'steam:3']);
  assert.ok(!$('.tv-stage').classList.contains('arranging') && !$('#cursor .arrange-arrow'));
});

test('annuler rend l’ordre, la rangée et le jeu d’avant', () => {
  openRow('favorites');
  const before = rows();
  startArrange();
  tap('right');
  tap('lt');
  assert.notDeepEqual(rows(), before);
  tap('cancel');
  assert.deepEqual(rows(), before);
  assert.deepEqual(favorites(), ['steam:3', 'steam:4', 'steam:5']);
  assert.equal(state.selectedIndex, 0);
  assert.equal(saved().length, 0);
});

test('L2 et R2 déplacent la rangée, « Par défaut » la remet à sa place', () => {
  openRow('favorites');
  const usual = rows();
  startArrange();
  for (const _ of usual) tap('lt');
  assert.deepEqual(rows(), ['favorites', ...usual.filter((id) => id !== 'favorites')]);
  assert.equal(state.homeRowId, 'favorites');
  tap('north');
  assert.deepEqual(rows(), usual);
  tap('rt');
  tap('confirm');
  assert.ok(saved()[0].rows.includes('recent'), 'une rangée vide garde aussi sa place');
});

test('une rangée classée par Vesper ne change pas l’ordre de ses jeux', () => {
  openRow('main');
  startArrange();
  const before = getHomeRows().find((r) => r.id === 'main').games.map((g) => g.id);
  tap('right');
  assert.deepEqual(getHomeRows().find((r) => r.id === 'main').games.map((g) => g.id), before);
  assert.equal($('#cursor .arrange-arrow'), null);
  tap('cancel');
});

test('un nouveau favori va à la fin, un favori parti retrouve sa place', () => {
  applyPlayers(settings({ layout: { rows: [], favorites_sort: 'custom', orders: { favorites: ['steam:5', 'steam:99', 'steam:3'] } } }));
  renderStage();
  assert.deepEqual(favorites(), ['steam:5', 'steam:3', 'steam:4']);
  openRow('favorites');
  startArrange();
  tap('right');
  tap('confirm');
  assert.deepEqual(saved()[0].orders.favorites, ['steam:3', 'steam:5', 'steam:4', 'steam:99']);
});

test('Réglages : favoris en premier, par nom, et retour par défaut', () => {
  const usual = rows();
  const row = (id) => getLayoutRows().find((r) => r.id === id);
  assert.equal(row('home_layout').value, 'default');
  row('home_layout').set('favorites');
  renderStage();
  assert.equal(rows()[0], 'favorites');
  assert.equal(row('home_layout').value, 'favorites');
  row('home_layout').set('default');
  renderStage();
  assert.deepEqual(rows(), usual);
  row('favorites_sort').set('name');
  assert.equal(saved().at(-1).favorites_sort, 'name');
});

test('le multimédia se range pareil', async () => {
  showScreen('media');
  await settle();
  const before = getMediaApps().map((app) => app.id);
  state.mediaApps.index = 0;
  renderStage();
  const card = $('#mediaRail .poster.selected');
  dispatchControllerAction('confirm', 'xbox');
  await held(HOLD_MS + 80);
  assert.ok(state.arrange);
  tap('right');
  assert.equal($('#mediaRail .poster.selected'), card);
  assert.deepEqual(getMediaApps().map((app) => app.id).slice(0, 2), [before[1], before[0]]);
  assert.equal(state.mediaApps.index, 1);
  tap('confirm');
  assert.deepEqual(saved()[0].orders.media.slice(0, 2), [before[1], before[0]]);
  assert.equal(calls.filter((c) => c.cmd === 'launch_media_app').length, 0);
});

test('à la souris : les flèches déplacent, une autre jaquette est prise, un autre bouton valide', () => {
  openRow('favorites');
  startArrange();
  $('#cursor .is-right').click();
  assert.deepEqual(favorites(), ['steam:4', 'steam:3', 'steam:5']);
  window.document.querySelector('#gameRail .poster[data-idx="2"]').click();
  assert.ok(state.arrange);
  assert.equal(state.selectedIndex, 2);
  $('#btnTabLibrary, #storeTabs button, .tv-header button, header button').click();
  assert.equal(state.arrange, null);
  assert.equal(saved().length, 1);
});

test('le bouton PS valide avant d’ouvrir le Centre de contrôle', async () => {
  openRow('favorites');
  startArrange();
  tap('right');
  tap('guide');
  assert.equal(state.arrange, null);
  assert.equal(saved().length, 1);
  assert.ok(state.quickMenu.open);
  await press('cancel');
});

test('chaque joueur a sa disposition', () => {
  applyPlayers(settings({ layout: { rows: ['favorites'], favorites_sort: '', orders: {} } }));
  renderStage();
  assert.equal(rows()[0], 'favorites');
  applyPlayers(settings());
  renderStage();
  assert.notEqual(rows()[0], 'favorites');
});

test('un ordre choisi passe devant, le reste garde le sien', () => {
  const list = ['a', 'b', 'c', 'd'].map((id) => ({ id }));
  assert.deepEqual(inOrder(list, ['d', 'x', 'b']).map((i) => i.id), ['d', 'b', 'a', 'c']);
  assert.equal(inOrder(list, undefined), list);
});
