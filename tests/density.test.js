// Taille de l'interface : grande sur la télé sans avoir à le demander
import assert from 'node:assert/strict';
import { after, test } from 'node:test';
import { emit, errors, press, state } from './helpers.js';

after(() => setTimeout(() => process.exit(), 50));

const { loadPrefs, prefs, setPref } = await import('../src/js/prefs.js');
const { applyTheme, getThemeRows } = await import('../src/js/theme.js');
const density = () => document.documentElement.dataset.density;
const tv = (tv_mode_active) => emit('vesper://tv-state', { tv_mode_active, last_actions: [] });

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
  const row = getThemeRows().find((r) => r.options?.some((o) => o.value === 'compact'));
  assert.equal(row.options[0].value, 'auto');
});

test('aucune erreur inattendue', async () => {
  await press('right');
  assert.ok(state);
  assert.deepEqual(errors, []);
});
