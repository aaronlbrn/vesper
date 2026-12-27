// Amazon Luna : éteint au départ, un onglet à part, une recherche qui le trouve, et une page qui s'ouvre au lancement
import assert from 'node:assert/strict';
import { after, beforeEach, test } from 'node:test';
import { calls, errors, press, replies, settle, state } from './helpers.js';

after(() => setTimeout(() => process.exit(), 50));

const { getVisibleItems, setSearchQuery } = await import('../src/js/games.js');
const { showScreen } = await import('../src/js/home.js');
const { loadLunaGames } = await import('../src/js/luna.js');
const { playedSeconds } = await import('../src/js/play-time.js');
const { getGlobalSettings } = await import('../src/js/settings-global.js');

const $ = (id: string) => document.getElementById(id)!;
const image = (name: string) => `https://m.media-amazon.com/images/I/${name}._SX600_.png`;
const game = (n: number, title: string, extra = {}) => ({
  id: `B0AAAAAAA${n}`,
  slug: `jeu-${n}`,
  title,
  description: `Description ${n}`,
  cover: image(`c${n}`),
  hero: image(`h${n}`),
  tiny: image(`t${n}`),
  ...extra
});
// « Jeu 2 » est installé par Steam, voir helpers.ts
const LIST = [game(1, 'Zelda Party'), game(2, 'Jeu 2'), game(3, 'Alan <b>Wake</b>'), game(4, 'Sans image', { cover: null, hero: null, tiny: null })];
const titles = () => getVisibleItems().map((item) => item.game && item.game.title);
const tab = () => document.querySelector<HTMLElement>('#storeTabList [data-filter="luna"]');
const called = (cmd: string) => calls.filter((c) => c.cmd === cmd);
const card = (n: number) => document.querySelectorAll<HTMLElement>('#gameRail .poster')[n];

async function openTab() {
  await loadLunaGames();
  showScreen('library', { fresh: true });
  tab()!.click();
  await settle();
}

beforeEach(() => {
  calls.length = 0;
  Object.assign(replies, { luna_games: LIST, launch_luna_game: null, resumable_game: null });
  Object.assign(state, { launching: null, lunaFilters: { show: '' }, favoriteGameIds: [], activeFilter: 'all', selectedIndex: 0, zone: 'cards' });
  state.tvStatus = { ...state.tvStatus, tv_mode_active: false, active_game_title: null };
  state.globalProfile.show_luna = true;
  setSearchQuery('');
});

test('éteint : rien n’est demandé à Luna, et il n’y a pas d’onglet', async () => {
  state.globalProfile.show_luna = false;
  await loadLunaGames();
  showScreen('library', { fresh: true });
  assert.equal(called('luna_games').length, 0);
  assert.equal(tab(), null);
});

test('le réglage est éteint au départ, et l’allumer va chercher les jeux', async () => {
  const { state: fresh } = await import('../src/js/state.js');
  assert.equal(fresh, state);
  state.globalProfile.show_luna = false;
  const row = getGlobalSettings().flatMap((c) => c.rows).find((r) => r.id === 'luna')!;
  assert.equal(row.value, false);
  row.set!(true as never);
  await settle();
  assert.equal(called('luna_games').length, 1);
  assert.equal(state.lunaGames.length, LIST.length);
});

test('un onglet à part, par nom ; les jeux de Luna ne se mêlent pas aux autres', async () => {
  await openTab();
  assert.match(tab()!.textContent!, /Amazon Luna \(4\)/);
  assert.deepEqual(titles(), ['Alan <b>Wake</b>', 'Jeu 2', 'Sans image', 'Zelda Party']);
  state.activeFilter = 'all';
  showScreen('home');
  assert.ok(!titles().includes('Zelda Party'));
});

test('les images larges restent entières, et un titre n’est jamais du HTML', async () => {
  await openTab();
  assert.equal(card(0).querySelector<HTMLImageElement>('.poster-wide')!.getAttribute('src'), image('c3'));
  assert.equal(card(0).querySelector('b'), null);
  assert.ok(card(2).classList.contains('is-fallback'));
  assert.match(card(2).textContent!, /Sans image/);
});

test('un jeu déjà installé reste dans l’onglet et le dit ; une recherche ne le montre pas deux fois', async () => {
  await openTab();
  assert.match(card(1).textContent!, /Déjà installé/);
  assert.doesNotMatch(card(3).textContent!, /Déjà installé/);
  state.activeFilter = 'all';
  showScreen('library', { fresh: true });
  setSearchQuery('jeu 2');
  assert.deepEqual(getVisibleItems().map((i) => i.kind), ['game']);
  setSearchQuery('zelda');
  assert.deepEqual(getVisibleItems().map((i) => i.kind), ['luna']);
});

test('Jouer ouvre la page du jeu, une fois', async () => {
  await openTab();
  assert.equal($('btnPlayLabel').textContent, 'Jouer');
  let opened!: () => void;
  replies.launch_luna_game = () => new Promise<void>((resolve) => (opened = resolve));
  await press('confirm', 'confirm'); // le second appui arrive pendant l'ouverture
  opened();
  await settle();
  assert.deepEqual(called('launch_luna_game').map((c) => c.args), [{ gameId: 'luna:B0AAAAAAA3', closeRunning: false }]);
  assert.equal(called('launch_installed_game').length, 0);
});

test('un échec reste à l’écran avec sa raison', async () => {
  await openTab();
  replies.launch_luna_game = () => Promise.reject('Pas de navigateur');
  await press('confirm');
  await settle();
  assert.ok(state.launching!.failed);
  assert.match($('launchScreen').textContent!, /Pas de navigateur/);
});

test('sur la télé, un autre jeu ouvert n’est fermé qu’avec un accord', async () => {
  await openTab();
  state.tvStatus = { ...state.tvStatus, tv_mode_active: true, active_game_title: 'Hades' };
  replies.resumable_game = 'Hades';
  await press('confirm');
  await settle();
  assert.equal(called('launch_luna_game').length, 0);
  assert.equal(state.confirmModal.open, true);
  assert.match(state.confirmModal.title!, /Hades/);
  await state.confirmModal.onConfirm!();
  await settle();
  assert.deepEqual(called('launch_luna_game').map((c) => c.args), [{ gameId: 'luna:B0AAAAAAA3', closeRunning: true }]);
  state.confirmModal.open = false;
});

test('la partie ouverte se reprend sans question ; le jeu installé du même nom n’est pas « en cours »', async () => {
  await openTab();
  state.selectedIndex = 1;
  state.tvStatus = { ...state.tvStatus, tv_mode_active: true, active_game_title: 'Jeu 2 (Luna)' };
  const { renderStage } = await import('../src/js/home.js');
  renderStage();
  assert.equal($('btnPlayLabel').textContent, 'Reprendre');
  await press('confirm');
  await settle();
  assert.deepEqual(called('launch_luna_game').map((c) => c.args), [{ gameId: 'luna:B0AAAAAAA2', closeRunning: false }]);
  const { isRunning } = await import('../src/js/launch.js');
  assert.equal(isRunning(state.games.find((g) => g.title === 'Jeu 2')!), false);
});

test('Carré met en favori, et l’onglet sait ne montrer qu’eux', async () => {
  replies.set_game_favorite = ({ gameId }: { gameId: string }) => ({ favorite_game_ids: [gameId] });
  await openTab();
  await press('west');
  await settle();
  assert.deepEqual(called('set_game_favorite').map((c) => c.args), [{ gameId: 'luna:B0AAAAAAA3', favorite: true }]);
  state.lunaFilters.show = 'favorites';
  assert.deepEqual(titles(), ['Alan <b>Wake</b>']);
});

test('liste en panne : celle d’avant reste', async () => {
  await openTab();
  replies.luna_games = () => Promise.reject('Amazon Luna ne répond pas');
  await loadLunaGames();
  assert.equal(titles().length, 4);
  assert.ok(errors.every((e) => /luna_games|launch_luna_game/.test(e)), errors.join());
});

test('le temps joué sur Luna s’ajoute à celui du même jeu installé', () => {
  const session = (game_id: string, title: string, start: number) => ({ game_id, title, start, seconds: 3600, player: '' });
  const steam = state.games.find((g) => g.title === 'Jeu 2')!;
  state.play = { sessions: [session(steam.id, 'Jeu 2', 1000), session('luna:B0AAAAAAA2', 'Jeu 2 (Luna)', 9000)], shops: {}, playnite: [] };
  assert.equal(playedSeconds(steam.id), 7200);
  assert.equal(playedSeconds('luna:B0AAAAAAA2'), 7200);
});
