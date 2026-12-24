// Centre de contrôle : déplacer ou masquer les icônes de la barre
import assert from 'node:assert/strict';
import { after, afterEach, beforeEach, test } from 'node:test';
import { calls, errors, settle, state, tap } from './helpers.js';

const js = (name: string) => import(`../src/js/${name}.js`);
const { applyPlayers } = await js('players');
const { getLayoutRows } = await js('arrange');
const { closeQuickMenu, openQuickMenu, toggleQuickMenu } = await js('quick-menu');
const $ = (sel: string) => window.document.querySelector<HTMLElement>(sel);

const icons = () => [...window.document.querySelectorAll<HTMLElement>('#quickMenuDock .quick-dock-btn')];
const names = () => icons().map((el) => el.dataset.dockId);
const held = () => $('#quickMenuDock .focused-row')!.dataset.dockId;
/** L1 jusqu'au début, puis R1 jusqu'à cette icône */
function pick(id: string) {
  for (let i = 0; i < 20; i++) tap('lb');
  for (let i = 0; i < 20 && held() !== id; i++) tap('rb');
  assert.equal(held(), id);
}
const saved = () => calls.filter((c) => c.cmd === 'save_layout').map((c) => c.args.layout);
const key = (name: string) => window.document.body.dispatchEvent(new window.KeyboardEvent('keydown', { key: name, bubbles: true, cancelable: true }));

after(() => setTimeout(() => process.exit(), 50));

beforeEach(async () => {
  calls.length = 0;
  applyPlayers({});
  await openQuickMenu();
  await settle();
});

afterEach(() => {
  closeQuickMenu();
  state.updates = [];
  state.music.installed = false;
  assert.deepEqual(errors, []);
});

test('triangle ouvre le rangement, l’icône tenue suit la direction, valider enregistre', async () => {
  const before = names();
  tap('right');
  const id = held();
  tap('north');
  assert.ok(state.quickMenu.edit);
  tap('right');
  assert.equal(held(), id, 'on tient toujours la même icône');
  assert.equal(names().indexOf(id), before.indexOf(id) + 1);
  assert.equal(saved().length, 0, 'rien n’est enregistré avant de valider');
  tap('confirm');
  assert.equal(state.quickMenu.edit, null);
  assert.ok(state.quickMenu.open, 'valider ne lance pas l’icône');
  assert.equal(saved().length, 1);
  const order = names();
  closeQuickMenu();
  await openQuickMenu();
  assert.deepEqual(names(), order);
});

test('au bord, l’icône s’arrête au lieu de faire le tour', () => {
  tap('north');
  const before = names();
  tap('left');
  assert.deepEqual(names(), before);
});

test('masquer : l’icône reste visible pendant le rangement, puis disparaît, et se retrouve', () => {
  tap('north');
  pick('sound');
  tap('west');
  assert.ok(icons().find((el) => el.dataset.dockId === 'sound')!.classList.contains('is-hidden'));
  tap('confirm');
  assert.ok(!names().includes('sound'));
  assert.ok(saved().at(-1).hidden_dock.includes('sound'));
  tap('north');
  assert.ok(names().includes('sound'));
  pick('sound');
  tap('west');
  tap('confirm');
  assert.ok(names().includes('sound'));
  assert.ok(!saved().at(-1).hidden_dock.includes('sound'));
});

test('Alimentation se déplace mais ne se masque pas : c’est par là qu’on éteint', () => {
  tap('north');
  pick('power');
  assert.equal($('[data-dock-edit="west"]'), null);
  tap('west');
  tap('left');
  tap('confirm');
  assert.ok(names().includes('power'));
  assert.notEqual(names().at(-1), 'power');
  assert.ok(!saved().at(-1).hidden_dock.includes('power'));
});

test('rond annule tout ce qui a été fait, sans fermer le menu', () => {
  const before = names();
  tap('north');
  tap('right');
  tap('west');
  tap('cancel');
  assert.deepEqual(names(), before);
  assert.ok(state.quickMenu.open);
  assert.equal(saved().length, 0);
});

test('triangle pendant le rangement remet l’ordre et les icônes d’origine', () => {
  const before = names();
  tap('north');
  const inEdit = names();
  tap('right');
  tap('west');
  tap('north');
  assert.deepEqual(names(), inEdit);
  tap('confirm');
  assert.deepEqual(names(), before);
});

test('le bouton PS ferme le menu et garde le rangement', () => {
  tap('north');
  tap('right');
  toggleQuickMenu();
  assert.equal(state.quickMenu.open, false);
  assert.equal(saved().length, 1);
});

test('une icône absente pendant le rangement retrouve sa place', async () => {
  tap('north');
  pick('profile');
  tap('left');
  tap('confirm');
  assert.ok(!names().includes('music'));
  state.music.installed = true;
  closeQuickMenu();
  await openQuickMenu();
  assert.ok(names().includes('music'));
  assert.ok(names().indexOf('music') > names().indexOf('sound'));
  assert.ok(names().indexOf('music') < names().indexOf('pad'));
});

test('en jeu, le Sélecteur reste devant tant qu’on ne l’a pas déplacé', async () => {
  tap('north');
  pick('night');
  tap('left');
  tap('confirm');
  assert.equal(names()[0], 'home');
  closeQuickMenu();
  await openQuickMenu('Jeu 1');
  assert.equal(names()[0], 'game');
  // Déplacé par le joueur : sa place compte partout
  tap('north');
  tap('right');
  tap('confirm');
  assert.deepEqual(names().slice(0, 2), ['home', 'game']);
});

test('une réponse tardive du moteur ne change pas l’icône tenue', async () => {
  tap('north');
  pick('sound');
  state.quickMenu.resumeTitle = 'Jeu 1';
  const { renderQuickMenu } = await js('quick-menu');
  renderQuickMenu();
  assert.equal(held(), 'sound');
});

test('au clavier et à la souris', () => {
  key('y');
  assert.ok(state.quickMenu.edit);
  icons().find((el) => el.dataset.dockId === 'pad')!.click();
  assert.equal(held(), 'pad');
  assert.equal(state.quickMenu.page, 'main', 'un clic choisit l’icône, il ne l’ouvre pas');
  const at = names().indexOf('pad');
  $('[data-dock-edit="left"]')!.click();
  assert.equal(names().indexOf('pad'), at - 1);
  key('f');
  assert.ok($('#quickMenuDock .focused-row')!.classList.contains('is-hidden'));
  $('[data-dock-edit="confirm"]')!.click();
  assert.equal(state.quickMenu.edit, null);
  assert.ok(!names().includes('pad'));
});

test('Réglages > Apparence ouvre le rangement', () => {
  closeQuickMenu();
  getLayoutRows().find((row: any) => row.id === 'arrange_dock').run();
  assert.ok(state.quickMenu.open && state.quickMenu.edit);
});
