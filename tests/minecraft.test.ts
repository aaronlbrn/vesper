import assert from 'node:assert/strict';
import { after, beforeEach, test } from 'node:test';
import { calls, replies, settle, state, tap } from './helpers.js';

const { renderStage, selectGame, showScreen } = await import('../src/js/home.js');
const { setSearchQuery } = await import('../src/js/games.js');
const $ = (id: string) => document.getElementById(id);
const pad = async (...actions: string[]) => {
  for (const action of actions) tap(action);
  await settle();
};
const art = { cover_data_url: 'http://art/minecraft.jpg', logo_data_url: 'http://art/logo.png' };
const game = (id: string, store_name: any, title: string, last_played_unix: any, extra?: object) => ({ id, store_id: id.split(':')[0], store_name, title, last_played_unix, ...art, ...extra });
const GAMES = [
  game('steam:99', 'Steam', 'Minecraft Dungeons', 990),
  game('lunar:26', 'Lunar Client', 'Minecraft 26.3 (Lunar)', 900),
  game('prism:26.3', 'Prism Launcher', 'Minecraft 26.3', 800),
  game('lunar:18', 'Lunar Client', 'Minecraft 1.8.9', 700),
  game('lunar:v', 'Lunar Client', 'Minecraft 1.8.9 (vanilla)', 0),
  game('lunar:x', 'Lunar Client', '<b>PvP</b>', 0)
];
const names = () => [...document.querySelectorAll<HTMLElement>('#gameRail .poster')].map((el) => el.getAttribute('aria-label'));
const labels = () =>
  [...document.querySelectorAll<HTMLElement>('#gameRail .poster')].map((card) => {
    const label = card.querySelector<HTMLElement>('.poster-version');
    return label && [...label.children].map((el) => el.textContent);
  });
const choices = () => [...document.querySelectorAll<HTMLElement>('[data-launch-choice]')].map((el) => el.textContent.replace(/\s+/g, ' ').trim());
const launched = () => calls.filter((c) => c.cmd === 'launch_installed_game').map((c) => c.args);
const status = (active: boolean, title: string | null = null) => ({ tv_mode_active: active, stream_mode_active: false, pending_crash_recovery: false, active_game_title: title, last_actions: [] });

beforeEach(() => {
  calls.length = 0;
  replies.launch_installed_game = null;
  Object.assign(state, { games: GAMES, stores: [{ id: 'lunar', name: 'Lunar Client', count: 4 }], favoriteGameIds: [], launching: null, zone: 'cards', activeFilter: 'all', tvStatus: status(false) });
  showScreen('home', { fresh: true });
  selectGame('lunar:26');
  renderStage();
});
after(() => setTimeout(() => process.exit(), 50));

test('toutes les versions de Minecraft tiennent dans une jaquette', () => {
  assert.deepEqual(names(), ['Minecraft Dungeons', 'Minecraft, 5 versions']);
  assert.deepEqual(labels(), [null, ['5 versions']]);
  assert.equal($('heroStore')!.textContent, '5 versions · Dernière jouée : Lunar 26.3');
  showScreen('library', { fresh: true });
  assert.deepEqual(names(), ['Minecraft Dungeons', 'Minecraft, 5 versions']);
  selectGame('lunar:18');
  renderStage();
  assert.equal($('heroTitle')!.textContent, 'Minecraft');
  assert.match($('storeTabList')!.textContent, /Tous \(2\)/);
});

test('Jouer demande la version, la dernière jouée en premier', async () => {
  state.tvStatus = status(true);
  await pad('confirm');
  assert.equal(launched().length, 0);
  const shown = choices();
  assert.equal(shown.length, 5);
  assert.match(shown[0], /^Minecraft 26\.3 .*Lunar$/);
  assert.match(shown[1], /^Minecraft 26\.3 .*Prism$/);
  assert.match(shown[2], /^Minecraft 1\.8\.9 .*Lunar$/);
  await pad('down', 'down', 'confirm');
  assert.deepEqual(launched(), [{ gameId: 'lunar:18', targetMode: null }]);
});

test('depuis le Bureau, la question de l’écran vient après, pour cette version', async () => {
  await pad('confirm', 'confirm');
  assert.equal(launched().length, 0);
  assert.match($('launchModeModalBody')!.textContent, /Minecraft 26\.3 \(Lunar\)/);
  await pad('down', 'confirm');
  assert.deepEqual(launched(), [{ gameId: 'lunar:26', targetMode: 'desktop' }]);
});

test('une version déjà ouverte : Jouer y ramène sans question', async () => {
  state.tvStatus = status(true, 'Minecraft 1.8.9');
  renderStage();
  assert.equal($('btnPlayLabel')!.textContent, 'Reprendre');
  await pad('confirm');
  assert.equal(state.launchModeModal.open, false);
  assert.deepEqual(launched(), [{ gameId: 'lunar:18', targetMode: null }]);
});

test('une version seule dans sa rangée ou sa recherche se lance directement', async () => {
  state.tvStatus = status(true);
  state.favoriteGameIds = ['lunar:18'];
  state.homeRowId = 'favorites';
  selectGame('lunar:18');
  renderStage();
  assert.deepEqual(labels(), [['1.8.9', 'Lunar']]);
  assert.match($('heroStore')!.textContent, /^Il y a \d+ ans · Minecraft 1\.8\.9 · Lunar Client$/);
  await pad('confirm');
  assert.deepEqual(launched(), [{ gameId: 'lunar:18', targetMode: null }]);
  state.homeRowId = 'main';

  showScreen('library', { fresh: true });
  setSearchQuery('vanilla');
  assert.deepEqual(names(), ['Minecraft 1.8.9 (vanilla)']);
  setSearchQuery('');
});

test('la boutique du lanceur et la sélection multiple montrent chaque version', () => {
  showScreen('library', { fresh: true });
  state.activeFilter = 'lunar';
  renderStage();
  assert.deepEqual(labels(), [['26.3', 'Lunar'], ['1.8.9', 'Lunar'], ['1.8.9 (vanilla)', 'Lunar'], ['<b>PvP</b>', 'Lunar']]);
  state.activeFilter = 'all';
  state.batchMode = true;
  renderStage();
  assert.equal(names().length, GAMES.length);
  state.batchMode = false;
});
