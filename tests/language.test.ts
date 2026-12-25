// Rien ne reste en français quand Vesper est dans une autre langue
import assert from 'node:assert/strict';
import { after, test } from 'node:test';
import { emit, errors, press, settle, state } from './helpers.js';

after(() => setTimeout(() => process.exit(), 50));

const { setLocale } = await import('../src/js/i18n.js');
const { getBrightnessItems, renderSystemBatteryHeader, systemBatteryText } = await import('../src/js/handheld.js');
const { refreshGlyphs, setUsingPad } = await import('../src/js/feedback.js');
const $ = (selector: string) => document.querySelector<HTMLElement>(selector);
const key = (name: string) => {
  document.body.dispatchEvent(new window.KeyboardEvent('keydown', { key: name, bubbles: true, cancelable: true }));
};

setLocale('en');
window.dispatchEvent(new window.Event('vesper:locale-changed'));

test('les touches du clavier s’affichent dans la langue choisie', async () => {
  setUsingPad(false);
  refreshGlyphs();
  assert.equal($('#btnPlay .pad-glyph')!.textContent, 'Enter');
  assert.equal($('#btnQuickMenu')!.title, 'Open Control Center');
  setUsingPad(true);
});

test('la fin d’une session se raconte dans la langue choisie', async () => {
  const shown = async () => {
    await settle();
    return $('#sessionCard')!.textContent;
  };
  state.achievements = { recent: [{ game_title: 'Jeu 2', unlocked_at: 1100 } as never, { game_title: 'Jeu 2', unlocked_at: 1200 } as never] } as never;
  emit('vesper://session-ended', { game_id: 'steam:2', title: 'Jeu 2', start_unix: 1000, seconds: 3600 });
  const text = await shown();
  assert.match(text, /Session over/);
  assert.match(text, /Jeu 2/);
  assert.match(text, /2 achievements unlocked/);
  assert.doesNotMatch(text, /succès|terminée| sur /);
});

test('le mode console portable suit la langue choisie', () => {
  assert.equal(systemBatteryText({ present: true, percent: 80, charging: true } as never), '80\u00a0% · Charging');
  assert.equal(systemBatteryText({ present: true, percent: 80, plugged_in: true } as never), '80\u00a0% · Plugged in');
  state.systemBattery = { present: true, percent: 80 } as never;
  renderSystemBatteryHeader();
  assert.equal($('#pcBattery')!.title, 'PC battery: 80\u00a0%');
  state.brightness = { supported: false } as never;
  assert.equal(getBrightnessItems()[0].label, 'Brightness not available');
  state.brightness = { supported: true, percent: 50 };
  const items = getBrightnessItems();
  assert.equal(items[0].label, 'Screen brightness');
  assert.deepEqual([items[2].label, items[2].sub], ['Indoor (50\u00a0%)', 'Current']);
});

test('au clavier, T ouvre les filtres de la bibliothèque', async () => {
  await press('rb');
  assert.equal(state.screen, 'library');
  key('t');
  assert.equal(Boolean(state.filterDrawer.open), true);
  key('Escape');
  assert.equal(Boolean(state.filterDrawer.open), false);
});

test('aucune erreur inattendue', () => assert.deepEqual(errors, []));
