// Xbox Cloud Gaming : seulement avec une formule qui l'a, un onglet à part, et « Jouer dans le cloud » dans le Game Pass
import assert from 'node:assert/strict';
import { after, beforeEach, test } from 'node:test';
import { calls, errors, press, replies, settle, state } from './helpers.js';

after(() => setTimeout(() => process.exit(), 50));

const { getVisibleItems, setSearchQuery } = await import('../src/js/games.js');
const { renderStage, showScreen } = await import('../src/js/home.js');
const { loadPassGames } = await import('../src/js/game-pass.js');
const { playedSeconds } = await import('../src/js/play-time.js');
const { getGlobalSettings } = await import('../src/js/settings-global.js');

const $ = (id: string) => document.getElementById(id)!;
const game = (n: number, title: string, extra = {}) => ({
  id: `9AAAAAAAAA0${n}`,
  package: `Studio.Jeu${n}`,
  title,
  cover: `https://store-images.s-microsoft.com/image/c${n}`,
  hero: null,
  description: `Description ${n}`,
  genres: ['Action'],
  developer: 'Studio',
  year: 2024,
  pegi: '12',
  local_coop: false,
  size: 0,
  plans: ['premium', 'ultimate'],
  is_new: false,
  is_leaving: false,
  since: null,
  until: null,
  ...extra
});
// « Jeu 2 » est installé par Steam, voir helpers.ts. Le 1 est aussi dans le Game Pass sur PC
const CLOUD = [
  game(1, 'Avowed'),
  game(2, 'Jeu 2 pour Xbox Series X|S'),
  game(3, 'Zelda <b>Party</b>', { cover: null }),
  game(4, 'Le grand jeu', { plans: ['ultimate'] })
];
const PASS = [game(1, 'Avowed', { plans: ['premium', 'pc', 'ultimate'] }), game(5, 'Sur PC seulement', { plans: ['premium', 'pc', 'ultimate'] })];
const titles = () => getVisibleItems().map((item) => item.game && item.game.title);
const kinds = () => getVisibleItems().map((item) => item.kind);
const tab = (id = 'xcloud') => document.querySelector<HTMLElement>(`#storeTabList [data-filter="${id}"]`);
const called = (cmd: string) => calls.filter((c) => c.cmd === cmd);
const row = () => getGlobalSettings().flatMap((c) => c.rows).find((r) => r.id === 'xcloud');

async function choose(plan: string | null) {
  replies.game_pass_plan = plan;
  await loadPassGames();
  await settle();
  showScreen('library', { fresh: true });
}
async function openTab(id?: string) {
  tab(id)!.click();
  await settle();
}

beforeEach(async () => {
  Object.assign(replies, { xcloud_games: CLOUD, game_pass_games: PASS, launch_xcloud_game: null, resumable_game: null });
  Object.assign(state, { launching: null, cloudFilters: { show: '' }, favoriteGameIds: [], activeFilter: 'all', selectedIndex: 0, zone: 'cards', usingPad: false });
  state.tvStatus = { ...state.tvStatus, tv_mode_active: false, active_game_title: null };
  state.globalProfile.show_xcloud = true;
  state.globalProfile.show_game_pass = true;
  setSearchQuery('');
  await choose(null);
  calls.length = 0;
});

test('sans abonnement, ou avec PC Game Pass : ni onglet, ni réglage, ni bouton, et rien n’est demandé', async () => {
  for (const plan of [null, 'pc']) {
    await choose(plan);
    assert.equal(called('xcloud_games').length, 0, String(plan));
    assert.equal(tab(), null);
    assert.equal(row(), undefined);
  }
  await openTab('gamepass');
  assert.deepEqual(titles(), ['Avowed', 'Sur PC seulement']);
  assert.equal($('btnPlayCloud').hidden, true);
  await press('north');
  assert.equal(called('launch_xcloud_game').length, 0);
});

test('abonné : les jeux de sa formule, par nom, et seulement eux', async () => {
  await choose('premium');
  await openTab();
  assert.equal(tab()!.textContent, 'Xbox Cloud Gaming (3)');
  assert.deepEqual(titles(), ['Avowed', 'Jeu 2 pour Xbox Series X|S', 'Zelda <b>Party</b>']);
  assert.equal(document.querySelector('#gameRail b'), null, 'un titre n’est jamais du HTML');
  const cards = [...document.querySelectorAll<HTMLElement>('#gameRail .poster')];
  assert.deepEqual(cards.map((c) => /Déjà installé/.test(c.textContent!)), [false, true, false]);
  await choose('ultimate');
  assert.equal(tab()!.textContent, 'Xbox Cloud Gaming (4)');
});

test('l’abonnement s’arrête pendant que l’onglet est ouvert : il disparaît', async () => {
  await choose('ultimate');
  await openTab();
  replies.game_pass_plan = null;
  window.dispatchEvent(new window.Event('focus'));
  await settle();
  await settle();
  assert.equal(state.activeFilter, 'all');
  assert.equal(tab(), null);
  assert.deepEqual(state.cloudGames, []);
});

test('le réglage le masque, même avec le Game Pass visible, et l’inverse', async () => {
  await choose('ultimate');
  assert.equal(row()!.value, true);
  assert.match(row()!.hint!, /^Ultimate/);
  row()!.set!(false as never);
  await settle();
  assert.equal(tab(), null);
  assert.ok(tab('gamepass'));
  state.globalProfile.show_xcloud = true;
  state.globalProfile.show_game_pass = false;
  await choose('ultimate');
  assert.ok(tab());
  assert.equal(tab('gamepass'), null);
});

test('Jouer ouvre la page du jeu, une fois', async () => {
  await choose('ultimate');
  await openTab();
  assert.equal($('btnPlayLabel').textContent, 'Jouer');
  let opened!: () => void;
  replies.launch_xcloud_game = () => new Promise<void>((resolve) => (opened = resolve));
  await press('confirm', 'confirm');
  opened();
  await settle();
  assert.deepEqual(called('launch_xcloud_game').map((c) => c.args), [{ gameId: 'xcloud:9AAAAAAAAA01', closeRunning: false }]);
  assert.equal(called('launch_installed_game').length, 0);
});

test('dans le Game Pass : Installer, ou Triangle pour jouer dans le cloud quand le jeu y est', async () => {
  await choose('ultimate');
  await openTab('gamepass');
  state.usingPad = true;
  renderStage();
  assert.equal($('btnPlayLabel').textContent, 'Installer');
  assert.equal($('btnPlayCloud').hidden, false);
  assert.match($('stageHints').textContent!, /Jouer dans le cloud/);
  await press('north');
  await settle();
  assert.deepEqual(called('launch_xcloud_game').map((c) => c.args), [{ gameId: 'xcloud:9AAAAAAAAA01', closeRunning: false }]);
  assert.equal(called('open_game_pass_page').length, 0);
  state.launching = null;
  state.selectedIndex = 1;
  renderStage();
  assert.equal($('btnPlayCloud').hidden, true);
  assert.doesNotMatch($('stageHints').textContent!, /cloud/);
});

test('le bouton du cloud ne reste pas sur un jeu installé', async () => {
  await choose('ultimate');
  await openTab('gamepass');
  assert.equal($('btnPlayCloud').hidden, false);
  await openTab('all');
  assert.equal($('btnPlayCloud').hidden, true);
});

test('une recherche ne montre jamais deux fois le même jeu', async () => {
  await choose('ultimate');
  setSearchQuery('avowed');
  assert.deepEqual(kinds(), ['pass']);
  setSearchQuery('jeu 2');
  assert.deepEqual(kinds(), ['game']);
  setSearchQuery('zelda');
  assert.deepEqual(kinds(), ['xcloud']);
});

test('un autre jeu ouvert n’est fermé qu’avec un accord ; la partie ouverte se reprend sans question', async () => {
  await choose('ultimate');
  await openTab();
  state.tvStatus = { ...state.tvStatus, tv_mode_active: true, active_game_title: 'Alan Wake 2 (Luna)' };
  replies.resumable_game = 'Alan Wake 2 (Luna)';
  await press('confirm');
  await settle();
  assert.equal(called('launch_xcloud_game').length, 0);
  assert.match(state.confirmModal.title!, /Alan Wake 2/);
  await state.confirmModal.onConfirm!();
  await settle();
  assert.deepEqual(called('launch_xcloud_game').map((c) => c.args), [{ gameId: 'xcloud:9AAAAAAAAA01', closeRunning: true }]);
  Object.assign(state, { launching: null });
  state.confirmModal.open = false;
  calls.length = 0;
  state.tvStatus = { ...state.tvStatus, active_game_title: 'Avowed (Xbox Cloud)' };
  renderStage();
  assert.equal($('btnPlayLabel').textContent, 'Reprendre');
  await press('confirm');
  await settle();
  assert.deepEqual(called('launch_xcloud_game').map((c) => c.args), [{ gameId: 'xcloud:9AAAAAAAAA01', closeRunning: false }]);
});

test('Carré met en favori, et l’onglet sait ne montrer qu’eux', async () => {
  replies.set_game_favorite = ({ gameId }: { gameId: string }) => ({ favorite_game_ids: [gameId] });
  await choose('ultimate');
  await openTab();
  await press('west');
  await settle();
  assert.deepEqual(called('set_game_favorite').map((c) => c.args), [{ gameId: 'xcloud:9AAAAAAAAA01', favorite: true }]);
  state.cloudFilters.show = 'favorites';
  assert.deepEqual(titles(), ['Avowed']);
});

test('liste en panne : celle d’avant reste, sans message ; pays sans cloud : pas d’onglet', async () => {
  await choose('ultimate');
  $('notifStack').innerHTML = '';
  replies.xcloud_games = () => Promise.reject('Xbox Cloud Gaming ne répond pas');
  await choose('ultimate');
  assert.equal(tab()!.textContent, 'Xbox Cloud Gaming (4)');
  assert.equal($('notifStack').textContent, '');
  assert.ok(errors.every((e) => /xcloud_games/.test(e)), errors.join());
  replies.xcloud_games = [];
  await choose('ultimate');
  assert.equal(tab(), null);
});

test('Xbox compte déjà le temps passé dans son cloud : pas deux fois', () => {
  const session = (game_id: string, title: string, start: number) => ({ game_id, title, start, seconds: 3600, player: '' });
  const sessions = [session('xbox:Studio.Jeu1', 'Avowed', 1000), session('xcloud:9AAAAAAAAA01', 'Avowed (Xbox Cloud)', 9000)];
  state.play = { sessions, shops: {}, playnite: [] };
  assert.equal(playedSeconds('xcloud:9AAAAAAAAA01'), 7200);
  state.play = { sessions, shops: { 'xbox:Studio.Jeu1': { xbox: 9000 } }, playnite: [] };
  assert.equal(playedSeconds('xcloud:9AAAAAAAAA01'), 9000);
});
