// Premier démarrage : les bords de la télé et la taille du texte. Et les services à clé, derrière une seule page
import assert from 'node:assert/strict';
import { after, afterEach, beforeEach, test } from 'node:test';
import type { SettingsRow } from '../src/js/types.js';
import { calls, errors, press, replies, settle, state } from './helpers.js';

const { closeSetupWizard, goTo, openSetupWizard, renderSetupWizard } = await import('../src/js/setup.js');
const { prefs, setPref } = await import('../src/js/prefs.js');
const { applyTheme } = await import('../src/js/theme.js');
const { closeSettings, openSettings } = await import('../src/js/settings.js');
const { getGlobalSettings, getSettingsPages } = await import('../src/js/settings-global.js');
const { getMusicSettings } = await import('../src/js/music.js');
const { getProfileSettings } = await import('../src/js/profile.js');
const body = () => window.document.getElementById('setupBody')!;
const onTv = (on: boolean) => (state.tvStatus = { tv_mode_active: on, notes: [] } as never);

after(() => setTimeout(() => process.exit(), 50));
beforeEach(() => {
  calls.length = 0;
  errors.length = 0;
  state.globalProfile.setup_completed = false;
  state.globalProfile.tv_margin = 0;
  setPref('density', 'auto');
  setPref('contrast', false);
});
afterEach(() => {
  closeSetupWizard();
  closeSettings();
  onTv(false);
  applyTheme();
  state.globalProfile.setup_completed = true;
});

function hear() {
  openSetupWizard('tv');
  goTo('sound');
  renderSetupWizard();
}

test('sur la télé : les bords, puis le texte, chacun passé d’un appui', async () => {
  onTv(true);
  hear();
  await press('confirm');
  assert.equal(state.setupStep, 'edges');
  assert.ok(body().querySelector('[data-tv-margin]'), 'les coins s’affichent avec cette barre');
  await press('right', 'right');
  assert.equal(state.globalProfile.tv_margin, 10);
  await press('left');
  assert.equal(state.globalProfile.tv_margin, 5);
  await press('confirm');
  assert.equal(state.setupStep, 'reading');
  await press('confirm');
  assert.equal(['music', 'capture'].includes(state.setupStep), true);
  assert.equal(prefs.density, 'auto', 'rien touché : rien de changé');
  await press('cancel');
  await press('cancel');
  assert.equal(state.setupStep, 'edges', 'retour en arrière');
});

test('au bureau, aucun bord n’est coupé : on passe tout de suite au texte', async () => {
  hear();
  await press('confirm');
  assert.equal(state.setupStep, 'reading');
});

test('la taille du texte se voit tout de suite, et le contraste aussi', async () => {
  onTv(true);
  openSetupWizard('reading');
  assert.match(body().textContent!, /Grande/, 'part de la taille montrée');
  await press('right');
  assert.equal(prefs.density, 'large');
  assert.match(body().querySelector('.level-value')!.textContent!, /Très grande/);
  await press('right');
  assert.equal(prefs.density, 'large', 'pas de tour complet');
  await press('left', 'left', 'left', 'left');
  assert.equal(prefs.density, 'compact');
  await press('down', 'confirm');
  assert.equal(prefs.contrast, true);
  assert.equal(state.setupStep, 'reading', 'on reste pour juger');
  assert.match(body().textContent!, /Contraste renforcé : Oui/);
});

const TECHNICAL = /client id|ID client|clé API|developer|dev\.twitch|Application ID/i;
const words = (rows: SettingsRow[]) => rows.map((r) => `${r.label} ${r.hint || ''}`).join('\n');

test('personne ne voit une clé sans l’avoir cherchée', () => {
  const pages = getSettingsPages();
  const services = pages.find((p) => p.id === 'services')!;
  assert.match(services.note!, /nécessaire/);
  for (const name of ['Spotify', 'IGDB', 'SteamGridDB', 'RetroAchievements', 'Xbox', 'Epic Games', 'Discord']) {
    const row = services.rows.find((r) => r.label === name)!;
    assert.ok(row, name);
    assert.equal(row.input, undefined, `${name} : la clé est dans sa page`);
    assert.ok(pages.some((p) => p.id === row.id), `${name} a sa page`);
  }
  assert.doesNotMatch(words(services.rows), TECHNICAL);
  assert.doesNotMatch(words(getMusicSettings().flatMap((c) => c.rows)), TECHNICAL);
  assert.doesNotMatch(words(getProfileSettings().flatMap((c) => c.rows)), TECHNICAL);
  assert.doesNotMatch(words(getGlobalSettings().flatMap((c) => c.rows)), TECHNICAL);
});

test('un service s’ouvre, et Retour ramène d’où l’on vient', async () => {
  openSettings('global', null, 'services');
  await press('confirm');
  assert.equal(state.settings.page, 'service-spotify');
  assert.match(window.document.getElementById('settingsRows')!.textContent!, /Client ID Spotify/);
  await press('cancel');
  assert.equal(state.settings.page, 'services');
  openSettings('music', 'spotify');
  await press('confirm');
  assert.equal(state.settings.page, 'service-spotify');
  await press('cancel');
  assert.deepEqual([state.settings.mode, state.settings.page], ['music', null]);
});

test('une clé demandée ailleurs mène droit à sa ligne', () => {
  openSettings('global', 'sgdb');
  assert.equal(state.settings.page, 'service-sgdb');
  openSettings('global', 'igdb');
  assert.equal(state.settings.page, 'service-igdb');
});

test('aucune erreur dans l’interface', async () => {
  replies.spotify_account = null;
  await settle();
  assert.deepEqual(errors, []);
});
