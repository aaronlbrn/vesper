/* Options d'un jeu : le cadre reste sur la ligne choisie, même après le tiroir des filtres ou un panneau de saisie */
import assert from 'node:assert/strict';
import { after, test } from 'node:test';
import { press, settle, state } from './helpers.js';

const { cursorTarget } = await import('../src/js/cursor.js');
const { openSettings } = await import('../src/js/settings.js');

// L'horloge et la batterie tournent sans fin
after(() => setTimeout(() => process.exit(), 50));

const marked = () => [...document.querySelectorAll<HTMLElement>('#settingsRows .set-row')].findIndex((el) => el.classList.contains('focused-row'));

test('le tiroir des filtres, une fois fermé, ne prend plus le choix des Réglages', async () => {
  await press('rb', 'r3');
  assert.equal(state.filterDrawer.open, true);
  await press('cancel');
  assert.equal(state.filterDrawer.open, false);
  assert.ok(document.querySelector('#libraryFilterDrawer .set-row'), 'ses lignes restent dans la page');

  openSettings('game', null, 0, 'steam:1');
  await press('right');
  assert.equal(marked(), 0);
  await press('down');
  assert.equal(marked(), 1);
  assert.equal(cursorTarget().el, document.querySelectorAll('#settingsRows .set-row')[1]);
  await press('menu');
});

test('un panneau de saisie fermé ne garde pas le cadre', async () => {
  openSettings('game', 'note', 0, 'steam:1');
  await press('confirm');
  assert.equal(state.settings.picker!.kind, 'input');
  await press('cancel');
  await settle();
  assert.equal(state.settings.picker, null);
  assert.equal(document.querySelector('#settingsPicker .focused-row'), null);
  await press('menu');
});
