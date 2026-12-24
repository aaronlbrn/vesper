// Accueil Cinéma : l'image du jeu en grand, de petites jaquettes en bas
import assert from 'node:assert/strict';
import { after, afterEach, beforeEach, test } from 'node:test';
import { errors, press, state, tap } from './helpers.js';

const js = (name: string) => import(`../src/js/${name}.js`);
const { renderStage, showScreen } = await js('home');
const { getLayoutRows } = await js('arrange');
const { loadPrefs, prefs, setPref } = await js('prefs');
const $ = (sel: string) => window.document.querySelector<HTMLElement>(sel);
const row = () => getLayoutRows().find((r: any) => r.id === 'home_look');
const isCinema = () => $('.tv-stage')!.classList.contains('cinema') && $('.backdrop')!.classList.contains('cinema');
const isUsual = () => !$('.tv-stage')!.classList.contains('cinema') && !$('.backdrop')!.classList.contains('cinema');
const games = state.games;

after(() => setTimeout(() => process.exit(), 50));

beforeEach(() => {
  row().set('cinema');
  showScreen('home', { fresh: true });
});

afterEach(() => {
  if (state.gameHub.open) tap('cancel');
  state.games = games;
  setPref('home_look', 'covers');
  assert.deepEqual(errors, []);
});

test('l’accueil d’origine reste celui par défaut, le choix est immédiat et gardé', () => {
  assert.equal(loadPrefs(null).home_look, 'covers');
  assert.ok(isCinema());
  assert.equal(JSON.parse(window.localStorage.getItem('vesper.prefs')!).home_look, 'cinema');
  assert.equal(row().value, 'cinema');
  row().set('covers');
  assert.ok(isUsual());
  assert.equal(prefs.home_look, 'covers');
});

test('seulement à l’accueil : ni la Bibliothèque ni le multimédia', () => {
  showScreen('library');
  assert.ok(isUsual());
  showScreen('media');
  assert.ok(isUsual());
  showScreen('home');
  assert.ok(isCinema());
});

test('sans aucun jeu, l’accueil habituel guide vers les boutiques', () => {
  state.games = [];
  renderStage();
  assert.ok(isUsual());
  state.games = games;
  renderStage();
  assert.ok(isCinema());
});

test('une jaquette agrandie en fond est floutée, une vraie image non', () => {
  const game = { ...games[0], cover_data_url: 'cover.jpg', hero_data_url: null };
  state.games = [game];
  renderStage();
  assert.ok($('.backdrop')!.classList.contains('from-cover'));
  state.games = [{ ...game, hero_data_url: 'hero.jpg' }];
  renderStage();
  assert.ok(!$('.backdrop')!.classList.contains('from-cover'));
});

test('la Fiche garde un bouton, à la souris aussi', () => {
  assert.equal($('#btnGameHub')!.style.display, '');
  row().set('covers');
  assert.equal($('#btnGameHub')!.style.display, 'none');
});

test('« Vous en étiez là » se lit dans la Fiche : Bas y mène tout droit', async () => {
  const game = games[0];
  state.moments = { [game.id]: { url: 'm.jpg', at: 1 } };
  renderStage();
  assert.ok($('#heroNote')!.hidden);
  await press('down');
  assert.ok(state.gameHub.open);
});
