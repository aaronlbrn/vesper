// Taille de l'interface : grande sur la télé sans avoir à le demander
import assert from 'node:assert/strict';
import { after, test } from 'node:test';
import { emit, errors, press, state } from './helpers.js';

after(() => setTimeout(() => process.exit(), 50));

const { loadPrefs, prefs, setPref } = await import('../src/js/prefs.js');
const { applyTheme, densityRow } = await import('../src/js/theme.js');
const density = () => document.documentElement.dataset.density;
const tv = (tv_mode_active: boolean) => emit('vesper://tv-state', { tv_mode_active, last_actions: [] });

test('la taille suit l’écran : grande sur la télé, normale sur le bureau', () => {
  assert.equal(prefs.density, 'auto');
  assert.equal(density(), 'standard');
  tv(true);
  assert.equal(density(), 'tv');
  tv(false);
  assert.equal(density(), 'standard');
});

test('une taille choisie à la main ne bouge plus', () => {
  setPref('density', 'compact');
  applyTheme();
  tv(true);
  assert.equal(density(), 'compact');
  tv(false);
  setPref('density', 'auto');
  applyTheme();
});

test('l’ancienne valeur par défaut passe une seule fois en automatique', () => {
  assert.equal(loadPrefs({ density: 'standard' }).density, 'auto');
  assert.equal(loadPrefs({ density: 'tv' }).density, 'tv');
  // Choisie depuis que « Automatique » existe
  assert.equal(loadPrefs({ density: 'standard', density_auto: true }).density, 'standard');
  assert.equal(loadPrefs(null).density, 'auto');
});

test('le réglage propose « Automatique » en premier', () => {
  const row = densityRow();
  assert.equal(row.options![0].value, 'auto');
});

test('l’en-tête se resserre jusqu’à tout montrer, et pas plus', async () => {
  const { fitHeader } = await import('../src/js/header.js');
  const header = document.getElementById('tvHeader');
  const right = header!.querySelector<HTMLElement>('.tv-header-right');
  // Largeur demandée par les boutons selon le resserrement : 900, 700, 500, 300 px
  Object.defineProperty(right, 'scrollWidth', { configurable: true, get: () => 900 - 200 * Number(header!.dataset.tight || 0) });
  const room = (px: number) => Object.defineProperty(right, 'clientWidth', { configurable: true, get: () => px });
  const tightFor = (px: number) => (room(px), fitHeader(true), header!.dataset.tight);
  assert.equal(tightFor(900), '0');
  assert.equal(tightFor(720), '1');
  assert.equal(tightFor(510), '2');
  assert.equal(tightFor(100), '3', 'au plus serré, on s’arrête là');
  assert.equal(tightFor(900), '0', 'la place revenue, tout revient');
  // Rien n’a changé dans l’en-tête : un déplacement à la manette ne mesure rien
  room(100);
  fitHeader();
  assert.equal(header!.dataset.tight, '0');
  delete (right as { scrollWidth?: number }).scrollWidth;
  delete (right as { clientWidth?: number }).clientWidth;
});

test('aucune erreur inattendue', async () => {
  await press('right');
  assert.ok(state);
  assert.deepEqual(errors, []);
});
