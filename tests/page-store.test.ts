// Les goûts de la page vivent dans settings.json ; la page n'en garde qu'une copie
import assert from 'node:assert/strict';
import { after, beforeEach, test } from 'node:test';
import { calls, errors } from './helpers.js';

after(() => setTimeout(() => process.exit(), 50));

const { restorePage } = await import('../src/js/page-store.js');
const { reloadPrefs, prefs, setPref } = await import('../src/js/prefs.js');
const saved = () => calls.filter((c) => c.cmd === 'save_page').map((c) => c.args.page as Record<string, string>);
const saving = () => new Promise((resolve) => setTimeout(resolve, 360));
/** Le premier enregistrement charge un module : sur un PC occupé, il arrive un peu plus tard */
const savedSoon = async () => {
  await saving();
  for (let i = 0; i < 100 && !saved().length; i++) await new Promise((resolve) => setTimeout(resolve, 20));
};

beforeEach(async () => {
  await saving();
  calls.length = 0;
  sessionStorage.removeItem('vesper.page_restored');
  delete window.__VESPER_PAGE__;
});

test('un curseur ne s’enregistre qu’une fois arrêté, avec tout le reste', async () => {
  localStorage.setItem('vesper.library.sort', 'name');
  localStorage.setItem('vesper.theme_vars', '{}');
  for (const volume of [10, 20, 30]) setPref('ambience_volume', volume);
  assert.equal(saved().length, 0);
  await savedSoon();
  assert.equal(saved().length, 1);
  assert.equal(JSON.parse(saved()[0]['vesper.prefs']).ambience_volume, 30);
  assert.equal(saved()[0]['vesper.library.sort'], 'name');
  assert.equal(saved()[0]['vesper.theme_vars'], undefined, 'recalculé à chaque ouverture');
});

test('à l’ouverture, le fichier l’emporte sur la copie de la page', async () => {
  localStorage.setItem('vesper.searches', '{"owner":["ancien"]}');
  window.__VESPER_PAGE__ = { 'vesper.prefs': JSON.stringify({ saver: 'black' }) };
  restorePage();
  reloadPrefs();
  assert.equal(prefs.saver, 'black');
  assert.equal(localStorage.getItem('vesper.searches'), null);
  await saving();
  assert.equal(saved().length, 0);

  // La page se recharge : le script du moteur redit ce qu'il savait au démarrage
  setPref('saver', 'images');
  restorePage();
  reloadPrefs();
  assert.equal(prefs.saver, 'images');
});

test('les goûts de la version d’avant passent dans le fichier', async () => {
  setPref('saver', 'black');
  await saving();
  calls.length = 0;
  window.__VESPER_PAGE__ = {};
  restorePage();
  await saving();
  assert.equal(JSON.parse(saved()[0]['vesper.prefs']).saver, 'black');
  assert.equal(JSON.parse(localStorage.getItem('vesper.prefs')!).saver, 'black');
});

test('aucune erreur dans l’interface', () => assert.deepEqual(errors, []));
