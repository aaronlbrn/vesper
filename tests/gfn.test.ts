// GeForce NOW : seulement les jeux que l'on possède, à activer, et joués dans l'application de NVIDIA
import assert from 'node:assert/strict';
import { after, beforeEach, test } from 'node:test';
import { calls, emit, errors, press, replies, settle, state } from './helpers.js';

after(() => setTimeout(() => process.exit(), 50));

const { getVisibleItems, setSearchQuery } = await import('../src/js/games.js');
const { renderStage, showScreen } = await import('../src/js/home.js');
const { loadGfnGames } = await import('../src/js/gfn.js');
const { loadOwnedGames } = await import('../src/js/owned.js');
const { playedSeconds } = await import('../src/js/play-time.js');
const { getGlobalSettings } = await import('../src/js/settings-global.js');
const { getGameSettings } = await import('../src/js/settings-game.js');

const $ = (id: string) => document.getElementById(id)!;
const mine = (id: string, title: string) => ({ id, store_id: id.split(':')[0], store_name: id.split(':')[0], title, cover_data_url: null });
const match = (id: string, title: string, owned: string[], extra = {}) => ({ id, title, cover: `https://img.nvidiagrid.net/apps/${title.length}/a.jpg;f=webp;w=400`, hero: null, owned, ...extra });
// « Jeu 2 » est installé par Steam, voir helpers.ts ; les autres restent à installer
const OWNED = [mine('steam:2', 'Jeu 2'), mine('steam:70', 'Avowed'), mine('epic:z', 'Zelda <b>Party</b>'), mine('gog:71', 'Pas sur GeForce NOW')];
const GFN = [
  match('gfn:epic:300', 'Zelda <b>Party</b>', ['epic:z'], { cover: null }),
  match('gfn:steam:200', 'Jeu 2', ['steam:2']),
  match('gfn:steam:100', 'Avowed', ['steam:70'])
];
const titles = () => getVisibleItems().map((item) => item.game && item.game.title);
const kinds = () => getVisibleItems().map((item) => item.kind);
const tab = (id = 'gfn') => document.querySelector<HTMLElement>(`#storeTabList [data-filter="${id}"]`);
const called = (cmd: string) => calls.filter((c) => c.cmd === cmd);
const row = () => getGlobalSettings().flatMap((c) => c.rows).find((r) => r.id === 'gfn');
const optionOf = (id: string) => getGameSettings(state.games.find((g) => g.id === id)!).flatMap((c) => c.rows).find((r) => r.id === 'gfn');
const launched = () => called('launch_gfn_game').map((c) => c.args);

async function load() {
  await loadOwnedGames();
  await loadGfnGames();
  await settle();
  showScreen('library', { fresh: true });
}
async function openTab(id?: string) {
  tab(id)!.click();
  await settle();
}

beforeEach(async () => {
  Object.assign(replies, { gfn_installed: true, gfn_games: GFN, owned_games: OWNED, launch_gfn_game: null, resumable_game: null });
  Object.assign(state, { launching: null, gfnFilters: { show: '' }, favoriteGameIds: [], activeFilter: 'all', selectedIndex: 0, zone: 'cards', usingPad: false });
  state.confirmModal.open = false;
  state.tvStatus = { ...state.tvStatus, tv_mode_active: false, active_game_title: null };
  state.globalProfile.show_gfn = true;
  setSearchQuery('');
  calls.length = 0;
  await load();
});

test('éteint : ni onglet, ni bouton, et rien n’est demandé à NVIDIA', async () => {
  state.globalProfile.show_gfn = false;
  calls.length = 0;
  await load();
  assert.equal(called('gfn_games').length, 0);
  assert.equal(tab(), null);
  assert.equal(row()!.value, false);
  assert.equal(optionOf('steam:2'), undefined);
  await openTab('owned');
  assert.equal($('btnPlayCloud').hidden, true);
});

test('sans l’application NVIDIA, rien ne se voit, même réglage allumé', async () => {
  await openTab();
  replies.gfn_installed = false;
  calls.length = 0;
  await load();
  assert.equal(called('gfn_games').length, 0);
  assert.equal(tab(), null);
  assert.equal(row(), undefined);
  assert.equal(state.activeFilter, 'all');
});

test('l’allumer cherche les jeux et dit combien', async () => {
  state.globalProfile.show_gfn = false;
  await load();
  $('notifStack').innerHTML = '';
  row()!.set!(true as never);
  await settle();
  await settle();
  assert.match($('notifStack').textContent!, /3 de vos jeux/);
  assert.ok(tab());
  replies.gfn_games = [];
  row()!.set!(true as never);
  await settle();
  await settle();
  assert.match($('notifStack').textContent!, /Aucun de vos jeux/);
  assert.equal(tab(), null);
});

test('les jeux envoyés sont ceux du joueur, sans les émulés', () => {
  const asked = called('gfn_games').at(-1)!.args.owned as { id: string; title: string }[];
  assert.ok(asked.some((g) => g.id === 'steam:1') && asked.some((g) => g.id === 'gog:71'));
  assert.ok(!asked.some((g) => g.id.startsWith('emu-')));
  assert.deepEqual(Object.keys(asked[0]).sort(), ['id', 'title']);
});

test('l’onglet montre les jeux possédés, par nom, installés ou non', async () => {
  await openTab();
  assert.equal(tab()!.textContent, 'GeForce NOW (3)');
  assert.deepEqual(titles(), ['Avowed', 'Jeu 2', 'Zelda <b>Party</b>']);
  assert.equal(document.querySelector('#gameRail b'), null, 'un titre n’est jamais du HTML');
  const cards = [...document.querySelectorAll<HTMLElement>('#gameRail .poster')];
  assert.deepEqual(cards.map((c) => /Déjà installé/.test(c.textContent!)), [false, true, false]);
});

test('un jeu masqué ou qu’on n’a plus disparaît sans attendre', async () => {
  replies.owned_games = OWNED.filter((g) => g.id !== 'epic:z');
  await loadOwnedGames();
  state.games = state.games.map((g) => (g.id === 'steam:2' ? { ...g, hidden: true } : g));
  await openTab();
  assert.deepEqual(titles(), ['Avowed']);
  state.games = state.games.map((g) => ({ ...g, hidden: false }));
});

test('Jouer lance la version possédée, et l’écran de lancement attend le jeu', async () => {
  await openTab();
  await press('confirm');
  await settle();
  assert.deepEqual(launched(), [{ gameId: 'gfn:steam:100', closeRunning: false }]);
  assert.equal(called('launch_installed_game').length, 0);
  assert.equal(state.launching!.id, 'media:gfn:steam:100');
  emit('vesper://launch', { game_id: 'media:gfn:steam:100', state: 'front', message: null });
  assert.equal(state.launching, null);
});

test('à installer : Installer, ou Triangle pour GeForce NOW quand le jeu y est', async () => {
  await openTab('owned');
  state.usingPad = true;
  renderStage();
  assert.deepEqual(titles(), ['Avowed', 'Pas sur GeForce NOW', 'Zelda <b>Party</b>']);
  assert.equal($('btnPlayLabel').textContent, 'Installer');
  assert.match($('btnPlayCloud').textContent!, /Jouer sur GeForce NOW/);
  assert.equal($('btnPlayCloud').hidden, false);
  assert.match($('stageHints').textContent!, /Jouer sur GeForce NOW/);
  await press('north');
  await settle();
  assert.deepEqual(launched(), [{ gameId: 'gfn:steam:100', closeRunning: false }]);
  state.launching = null;
  state.selectedIndex = 1;
  renderStage();
  assert.equal($('btnPlayCloud').hidden, true);
});

test('installé : le choix est dans les options du jeu', async () => {
  assert.equal(optionOf('steam:1'), undefined);
  await optionOf('steam:2')!.run!();
  await settle();
  assert.deepEqual(launched(), [{ gameId: 'gfn:steam:200', closeRunning: false }]);
});

test('une recherche ne montre jamais deux fois le même jeu', () => {
  setSearchQuery('avowed');
  assert.deepEqual(kinds(), ['owned']);
  setSearchQuery('jeu 2');
  assert.deepEqual(kinds(), ['game']);
});

test('un autre jeu ouvert n’est fermé qu’avec un accord ; la partie ouverte se reprend sans question', async () => {
  await openTab();
  state.tvStatus = { ...state.tvStatus, tv_mode_active: true, active_game_title: 'Jeu 2 (GeForce NOW)' };
  replies.resumable_game = 'Jeu 2 (GeForce NOW)';
  await press('confirm');
  await settle();
  assert.deepEqual(launched(), []);
  assert.match(state.confirmModal.title!, /Jeu 2/);
  await state.confirmModal.onConfirm!();
  await settle();
  assert.deepEqual(launched(), [{ gameId: 'gfn:steam:100', closeRunning: true }]);
  Object.assign(state, { launching: null, selectedIndex: 1 });
  state.confirmModal.open = false;
  calls.length = 0;
  renderStage();
  assert.equal($('btnPlayLabel').textContent, 'Reprendre');
  await press('confirm');
  await settle();
  assert.deepEqual(launched(), [{ gameId: 'gfn:steam:200', closeRunning: false }]);
});

test('Carré met en favori, et l’onglet sait ne montrer qu’eux', async () => {
  replies.set_game_favorite = ({ gameId }: { gameId: string }) => ({ favorite_game_ids: [gameId] });
  await openTab();
  await press('west');
  await settle();
  assert.deepEqual(called('set_game_favorite').map((c) => c.args), [{ gameId: 'gfn:steam:100', favorite: true }]);
  state.gfnFilters.show = 'favorites';
  assert.deepEqual(titles(), ['Avowed']);
});

test('liste en panne : celle d’avant reste, sans message', async () => {
  $('notifStack').innerHTML = '';
  replies.gfn_games = () => Promise.reject('GeForce NOW ne répond pas');
  await load();
  assert.equal(tab()!.textContent, 'GeForce NOW (3)');
  assert.equal($('notifStack').textContent, '');
  assert.ok(errors.every((e) => /gfn_games/.test(e)), errors.join());
});

test('Steam compte déjà le temps passé sur GeForce NOW : pas deux fois', () => {
  const session = (game_id: string, title: string, start: number) => ({ game_id, title, start, seconds: 3600, player: '' });
  const sessions = [session('steam:2', 'Jeu 2', 1000), session('gfn:steam:200', 'Jeu 2 (GeForce NOW)', 9000)];
  state.play = { sessions, shops: {}, playnite: [] };
  assert.equal(playedSeconds('steam:2'), 7200);
  state.play = { sessions, shops: { 'steam:2': { steam: 9000 } }, playnite: [] };
  assert.equal(playedSeconds('steam:2'), 9000);
});
