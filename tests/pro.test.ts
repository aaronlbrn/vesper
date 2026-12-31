// Vesper Pro : vérification hors ligne, page Réglages → Vesper Pro, verrouillage doux et Galaxie toujours gratuite
import assert from 'node:assert/strict';
import { after, beforeEach, test } from 'node:test';
import { calls, replies, settle, state } from './helpers.js';

const { activateProKey, deactivateProKey, FREE_COLLECTIONS_LIMIT, isPro } = await import('../src/js/pro.js');
const { closeSettings, openSettings, openSettingsPage } = await import('../src/js/settings.js');
const { getCollectionRows } = await import('../src/js/collections.js');
const { closeYear, openYear } = await import('../src/js/year.js');
const { closeGalaxy, openGalaxy } = await import('../src/js/galaxy.js');
const { getLayoutRows } = await import('../src/js/arrange.js');
const { getThemeRows } = await import('../src/js/theme.js');
const { getLaunchRows } = await import('../src/js/game-launch.js');
const { prefs, setPref } = await import('../src/js/prefs.js');
const { setLocale } = await import('../src/js/i18n.js');

after(() => setTimeout(() => process.exit(), 50));

beforeEach(async () => {
  closeGalaxy();
  closeYear();
  closeSettings();
  setLocale('fr');
  state.pro = { active: false, edition: null, key_hint: null, issued: null };
  state.collections = [];
  calls.length = 0;
  replies.pro_activate = { active: true, edition: 'pro', key_hint: '••••-4291', issued: '2026-12-25' };
  replies.pro_deactivate = null;
  replies.save_collections = ({ collections }: { collections: unknown[] }) => collections;
  await settle();
});

test('mode gratuit : la page Vesper Pro s’ouvre, affiche les 4 piliers, et la Galaxie reste gratuite', () => {
  assert.equal(isPro(), false);

  // Votre Galaxie reste toujours accessible en mode gratuit
  openGalaxy();
  assert.ok(state.galaxy, 'la Galaxie reste gratuite');
  closeGalaxy();

  // La Rétrospective de l’année redirige doucement vers la page Vesper Pro
  openYear();
  assert.equal(state.year, null);
  assert.equal(state.settings.page, 'pro');

  const rows = [...document.querySelectorAll<HTMLElement>('#settingsRows .set-row')];
  assert.equal(rows.length, 6);
  const full = rows.map((r) => r.textContent || '').join(' ');
  assert.match(full, /Gratuit/);
  assert.match(full, /Ambiance & Personnalisation/);
  assert.match(full, /Collections & Profil/);
  assert.match(full, /Clips Pro/);
  assert.match(full, /Outils avancés/);
});

test('mode gratuit : 2 collections autorisées, la 3e ouvre Vesper Pro', async () => {
  const newRow = () => getCollectionRows().at(-1)!;
  await newRow().input!.save('RPG');
  await newRow().input!.save('Indés');
  assert.equal(state.collections.length, FREE_COLLECTIONS_LIMIT);

  await newRow().input!.save('Co-op');
  assert.equal(state.collections.length, FREE_COLLECTIONS_LIMIT, 'la 3e attend Pro');
  assert.equal(state.settings.page, 'pro');
});

test('activer une clé Pro débloque tout hors ligne, et retirer la clé repasse en gratuit', async () => {
  openSettings('global');
  openSettingsPage('pro');
  await activateProKey('VESPER-PRO-demo.sig');
  assert.equal(isPro(), true);
  assert.equal(state.pro.key_hint, '••••-4291');
  assert.ok(calls.some((c) => c.cmd === 'pro_activate'));

  // En Pro : la 3e collection passe et la Rétrospective s’ouvre
  state.collections = [
    { id: '1', name: 'RPG', game_ids: [] },
    { id: '2', name: 'Indés', game_ids: [] }
  ];
  const newRow = getCollectionRows().at(-1)!;
  await newRow.input!.save('Co-op');
  assert.equal(state.collections.length, 3);

  openYear();
  assert.ok(state.year, 'Rétrospective débloquée en Pro');
  closeYear();

  await deactivateProKey();
  assert.equal(isPro(), false);
  assert.ok(calls.some((c) => c.cmd === 'pro_deactivate'));
});

test('mode gratuit : Accueil Cinéma, « Réduire la lumière bleue le soir » et options de lancement renvoient vers Vesper Pro', async () => {
  setPref('home_look', 'covers');
  setPref('dusk', 'off');

  const look = getLayoutRows().find((r) => r.id === 'home_look')!;
  look.set!('cinema');
  assert.equal(prefs.home_look, 'covers', 'Cinéma bloqué sans Pro');
  assert.equal(state.settings.page, 'pro');

  closeSettings();
  const dusk = getThemeRows().find((r) => r.id === 'dusk')!;
  dusk.set!('21');
  assert.equal(prefs.dusk, 'off', 'Réduire la lumière bleue le soir bloqué sans Pro');
  assert.equal(state.settings.page, 'pro');

  closeSettings();
  state.gameLaunch = { id: 'steam:1', takes_arguments: true, arguments: '', before: '', after: '' };
  const rows = getLaunchRows(state.games[0]);
  const argsRow = rows.find((r) => r.id === 'launch_arguments')!;
  argsRow.input!.save('--dx12');
  assert.equal(calls.some((c) => c.cmd === 'set_game_arguments'), false, 'arguments bloqués sans Pro');
  assert.equal(state.settings.page, 'pro');
});
