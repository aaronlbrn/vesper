// Logo et nom en haut à gauche : chacun se masque depuis Apparence
import assert from 'node:assert/strict';
import { after, test } from 'node:test';
import { errors } from './helpers.js';

after(() => setTimeout(() => process.exit(), 50));

const { loadPrefs } = await import('../src/js/prefs.js');
const { brandRow } = await import('../src/js/theme.js');
const brand = () => document.documentElement.dataset.brand;
const set = (value: string) => brandRow().set!(value);

test('le logo et le nom sont affichés par défaut, même avec d’anciens réglages', () => {
  assert.equal(brand(), 'both');
  const old = loadPrefs({ backdrop: 'soft' });
  assert.ok(old.brand_logo && old.brand_name);
});

test('le logo et le nom se choisissent ensemble ou séparément', () => {
  set('logo');
  assert.equal(brand(), 'logo');
  set('none');
  assert.equal(brand(), 'none');
  set('name');
  assert.equal(brand(), 'name');
  set('both');
  assert.equal(brand(), 'both');
  assert.ok(JSON.parse(localStorage.getItem('vesper.prefs')!).brand_logo);
  assert.ok(JSON.parse(localStorage.getItem('vesper.prefs')!).brand_name);
});

test('aucune erreur imprévue pendant ces essais', () => assert.deepEqual(errors, []));
