// Catalogue du Game Pass : seulement pour un abonné, un onglet, deux rangées à l'accueil, et une alerte avant un départ
import assert from 'node:assert/strict';
import { after, beforeEach, test } from 'node:test';
import { calls, errors, press, replies, settle, state } from './helpers.js';

after(() => setTimeout(() => process.exit(), 50));

const { getVisibleItems, setSearchQuery } = await import('../src/js/games.js');
const { chooseHomeRow, showScreen } = await import('../src/js/home.js');
const { loadPassGames } = await import('../src/js/game-pass.js');

const $ = (id: string) => document.getElementById(id);
const inDays = (n: number) => new Date(Date.now() + n * 86400000).toISOString();
const game = (n: number, extra: object) => ({
  id: `9AAAAAAAAA0${n}`,
  package: `Studio.Jeu${n}`,
  title: `Passe ${n}`,
  cover: null,
  hero: null,
  description: `Description ${n}`,
  genres: ['Action'],
  developer: 'Studio',
  year: 2024,
  pegi: '12',
  local_coop: false,
  size: 0,
  plans: ['pc', 'ultimate'],
  is_new: false,
  is_leaving: false,
  since: null,
  until: null,
  ...extra
});
const LIST = [
  game(1, { plans: ['premium', 'pc', 'ultimate'], genres: ['Sport'] }),
  game(2, { is_new: true, since: inDays(-10) }),
  game(3, { is_new: true, since: inDays(-3) }),
  game(4, { is_new: true, since: inDays(-400) }),
  game(5, { is_leaving: true, until: inDays(9) }),
  game(6, { is_leaving: true, until: inDays(2) }),
  game(7, { is_leaving: true, until: inDays(-1) }),
  game(8, { title: 'Jeu 2 - Standard Edition (Windows)' })
];
const titles = () => getVisibleItems().map((item) => item.game && item.game.title);
const tab = () => document.querySelector<HTMLElement>('#storeTabList [data-filter="gamepass"]');
const called = (cmd: string) => calls.filter((c) => c.cmd === cmd);
const cards = () => [...document.querySelectorAll<HTMLElement>('#notifStack .ps-notif')].map((c) => c.textContent);

async function choose(plan: any) {
  replies.game_pass_plan = plan;
  await loadPassGames();
}
async function openTab() {
  showScreen('library', { fresh: true });
  tab()!.click();
  await settle();
}

beforeEach(() => {
  calls.length = 0;
  $('notifStack')!.innerHTML = '';
  replies.game_pass_games = LIST;
  state.passFilters = { show: '', genre: '' };
  state.globalProfile.show_game_pass = true;
});

test('sans abonnement dans l’app Xbox : aucun jeu Game Pass, et rien n’est demandé à Microsoft', async () => {
  await choose(null);
  showScreen('library', { fresh: true });
  assert.equal(called('game_pass_games').length, 0);
  assert.equal(tab(), null);
  setSearchQuery('passe');
  assert.deepEqual(titles(), []);
  setSearchQuery('');
  showScreen('home', { fresh: true });
  assert.doesNotMatch($('rowTabs')!.textContent, /Game Pass/);
});

test('abonné : tout ce que contient sa formule', async () => {
  await choose('pc');
  await openTab();
  // Le 7 est déjà parti ; le 8 est « Jeu 2 », installé par une autre boutique
  assert.equal(tab()!.textContent, 'Game Pass (6)');
  assert.deepEqual(titles(), ['Passe 1', 'Passe 2', 'Passe 3', 'Passe 4', 'Passe 5', 'Passe 6']);
  assert.match($('stageHints')!.textContent, /Installer.*Filtres/);
  assert.doesNotMatch($('stageHints')!.textContent, /Fiche/);
});

test('l’abonnement s’arrête, ou le catalogue est masqué : l’onglet ouvert disparaît', async () => {
  await choose('pc');
  await openTab();
  await choose(null);
  assert.equal(state.activeFilter, 'all');
  assert.equal(tab(), null);
  assert.ok(titles().length > 0);
  await choose('pc');
  state.globalProfile.show_game_pass = false;
  calls.length = 0;
  await loadPassGames();
  assert.equal(tab(), null);
  assert.equal(called('game_pass_games').length, 0);
});

test('abonné à l’instant : le retour sur Vesper suffit', async () => {
  await choose(null);
  replies.game_pass_plan = 'ultimate';
  window.dispatchEvent(new window.Event('focus'));
  await settle();
  await settle();
  assert.equal(state.passGames.length, LIST.length);
  calls.length = 0;
  window.dispatchEvent(new window.Event('focus'));
  await settle();
  assert.equal(called('game_pass_games').length, 0, 'rien de neuf : la liste n’est pas relue');
});

test('Réglages : « Aucun abonnement », puis un interrupteur une fois la formule trouvée', async () => {
  await choose(null);
  const { getGlobalSettings } = await import('../src/js/settings-global.js');
  const row = () => getGlobalSettings().flatMap((c) => c.rows).find((r) => r.id === 'game_pass');
  assert.equal(row()!.text, 'Aucun abonnement');
  await row()!.run!();
  assert.match(cards().join(), /application Xbox/);
  replies.game_pass_plan = 'pc';
  await row()!.run!();
  assert.match(cards().join(), /PC Game Pass trouvé/);
  assert.equal(row()!.toggle, true);
  assert.match(row()!.hint!, /^PC Game Pass/);
});

test('abonné : seulement sa formule, et « Installer »', async () => {
  await choose('premium');
  await openTab();
  assert.deepEqual(titles(), ['Passe 1']);
  assert.equal($('btnPlayLabel')!.textContent, 'Installer');
});

test('accueil : les derniers arrivés d’abord, les premiers partis d’abord', async () => {
  await choose('pc');
  showScreen('home', { fresh: true });
  chooseHomeRow('pass-new');
  assert.deepEqual(titles(), ['Passe 3', 'Passe 2'], 'pas un jeu arrivé l’an dernier');
  assert.match($('heroStore')!.textContent, /arrivé il y a 3 jours/);
  assert.match($('heroDetails')!.textContent, /Action · 2024.*Description 3/s);
  chooseHomeRow('pass-leaving');
  assert.deepEqual(titles(), ['Passe 6', 'Passe 5']);
  assert.match($('heroStore')!.textContent, /Quitte le Game Pass le \d/);
  assert.equal(document.querySelectorAll<HTMLElement>('#gameRail .poster-badge').length, 2, 'la date sur chaque jaquette');
  await press('down');
  assert.equal(state.gameHub.open, false, 'pas de Fiche pour un jeu qu’on n’a pas');
});

test('Croix ouvre la page du jeu, et la manette devient souris', async () => {
  await choose('pc');
  await openTab();
  replies.open_game_pass_page = 'Xbox';
  await press('confirm');
  await settle();
  assert.deepEqual(called('open_game_pass_page').map((c) => c.args), [{ productId: '9AAAAAAAAA01', withPad: true }]);
  assert.equal(called('launch_installed_game').length, 0);
  assert.match(cards().join(), /Passe 1La page du jeu s’ouvre dans Xbox/);
});

test('filtres : nouveautés, derniers jours, genre ; la croix de l’étiquette les retire', async () => {
  await choose('pc');
  await openTab();
  await press('r3');
  const labels = [...document.querySelectorAll<HTMLElement>('#libraryFilterDrawer .filter-drawer-row')].map((el) => el.textContent);
  assert.equal(labels.length, 3, labels.join(' / '));
  await press('right');
  assert.equal(state.passFilters.show, 'new');
  assert.deepEqual(titles(), ['Passe 3', 'Passe 2']);
  await press('cancel');
  document.querySelector<HTMLElement>('[data-remove-filter="pass-show"]')!.click();
  assert.equal(titles().length, 6);
  state.passFilters = { show: 'new', genre: 'Sport' };
  showScreen('library');
  assert.deepEqual(titles(), []);
  document.querySelector<HTMLElement>('#gameRail [data-empty-action]')!.click();
  assert.equal(titles().length, 6, '« Effacer les filtres » vide aussi ceux du Game Pass');
});

test('un jeu déjà acheté ailleurs le dit, et la recherche ne le montre qu’une fois', async () => {
  state.ownedGames = [{ id: 'steam:777', store_id: 'steam', store_name: 'Steam', title: 'Passe 1', cover_data_url: null }];
  await choose('pc');
  await openTab();
  assert.match($('heroStore')!.textContent, /Déjà à vous \(Steam\)/);
  document.querySelector<HTMLElement>('#storeTabList [data-filter="all"]')!.click();
  setSearchQuery('passe');
  assert.equal(titles().filter((title) => title === 'Passe 1').length, 1);
  assert.ok(titles().includes('Passe 2'));
  setSearchQuery('');
  state.ownedGames = [];
});

test('un jeu installé va partir : prévenu une fois, et seulement un abonné', async () => {
  const { games } = state;
  state.games = [{ id: 'xbox:Studio.Jeu6', store_id: 'xbox', store_name: 'Xbox', title: 'Autre nom', last_played_unix: 900 }, ...games];
  await choose(null);
  assert.deepEqual(cards(), [], 'sans abonnement, il est acheté');
  await choose('pc');
  assert.equal(cards().length, 1);
  assert.match(cards()[0], /« Autre nom » va quitter le Game Pass.*Quitte le Game Pass le \d.*acheté/s);
  showScreen('home', { fresh: true });
  assert.equal(titles()[0], 'Autre nom');
  assert.match($('heroStore')!.textContent, /^Quitte le Game Pass le/);
  await press('down');
  assert.match($('gameHub')!.textContent, /Quitte le Game Pass le/);
  await press('cancel');
  $('notifStack')!.innerHTML = '';
  await choose('pc');
  assert.deepEqual(cards(), [], 'une seule fois');
  state.games = games;
});

test('Microsoft ne répond pas : la liste d’avant reste, et l’erreur ne se dit que si on vient de demander', async () => {
  await choose('pc');
  replies.game_pass_games = () => Promise.reject('Le catalogue ne répond pas');
  await loadPassGames();
  assert.equal(state.passGames.length, LIST.length);
  assert.deepEqual(cards(), []);
  await loadPassGames(true);
  assert.match(cards().join(), /ne répond pas/);
  await choose(null);
  assert.equal(state.passGames.length, 0);
  assert.ok(errors.every((e) => /game_pass_games/.test(e)), errors.join());
});
