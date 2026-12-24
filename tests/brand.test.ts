// Logo et nom en haut à gauche : chacun se masque depuis Apparence
import assert from 'node:assert/strict';
import { after, test } from 'node:test';
import { errors } from './helpers.js';

after(() => setTimeout(() => process.exit(), 50));

const { loadPrefs } = await import('../src/js/prefs.js');
const { getThemeRows } = await import('../src/js/theme.js');
const { t } = await import('../src/js/i18n.js');
const brand = () => document.documentElement.dataset.brand;
const set = (key: string, on: boolean) => getThemeRows().find((row) => row.label === t(`settings.${key}`))!.set!(on);

test('le logo et le nom sont affichés par défaut, même avec d’anciens réglages', () => {
  assert.equal(brand(), 'both');
  const old = loadPrefs({ backdrop: 'soft' });
  assert.ok(old.brand_logo && old.brand_name);
});

test('le logo et le nom se masquent séparément', () => {
  set('brand_name', false);
  assert.equal(brand(), 'logo');
  set('brand_logo', false);
  assert.equal(brand(), 'none');
  set('brand_name', true);
  assert.equal(brand(), 'name');
  set('brand_logo', true);
  assert.equal(brand(), 'both');
  assert.ok(JSON.parse(localStorage.getItem('vesper.prefs')!).brand_logo);
});

test('aucune erreur imprévue pendant ces essais', () => assert.deepEqual(errors, []));
