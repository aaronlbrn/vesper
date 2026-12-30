// Jeux offerts : une icône seulement s'il reste quelque chose à prendre, sa liste, une notification par cadeau, un rappel le dernier jour
import assert from 'node:assert/strict';
import { after, beforeEach, test } from 'node:test';
import { calls, press, replies, settle, state, type Loose } from './helpers.js';

after(() => setTimeout(() => process.exit(), 50));

const { renderStage, showScreen } = await import('../src/js/home.js');
const { checkClaimed, closeGifts, loadFreeGames, tellGifts } = await import('../src/js/free-games.js');
const { loadOwnedGames } = await import('../src/js/owned.js');
const { clearLog, readLog } = await import('../src/js/notif-log.js');
const { getNotifItems } = await import('../src/js/notif-page.js');
const { getGlobalSettings } = await import('../src/js/settings-global.js');
const { cursorTarget } = await import('../src/js/cursor.js');

const $ = (id: string) => document.getElementById(id)!;
const HOUR = 3600;
const DAY = 24 * HOUR;
const NOW = Math.floor(Date.now() / 1000);
const gift = (id: string, title: string, until: number | null, extra = {}) => ({
  id, title, until, store: id.split(':')[0], cover: 'https://cdn1.epicgames.com/a.png', since: 0, ...extra
});
// « Jeu 2 » est installé par Steam, voir helpers.ts ; « Portal » est à soi, pas installé
const NEAR = gift('epic:proche', 'Proche <b>x</b>', NOW + 3 * DAY);
const FAR = gift('epic:loin', 'Loin', NOW + 9 * DAY);
const FOREVER = gift('steam:9001', 'Zelda', null);
const OWNED_GIFT = gift('steam:400', 'Portal', NOW + 5 * DAY);
const LIST = [FOREVER, FAR, NEAR, OWNED_GIFT, gift('epic:jeu-2', 'Jeu 2', NOW + 6 * DAY)];
const OWNED = [{ id: 'steam:400', store_id: 'steam', store_name: 'Steam', title: 'Portal', cover_data_url: null }];

const button = () => $('btnGifts') as HTMLButtonElement;
const badge = () => button().querySelector('.count-badge')!.textContent;
const isOpen = () => $('giftPanel').classList.contains('open');
const rows = () => [...document.querySelectorAll<HTMLElement>('#giftPanel .gift-row')];
const titles = () => rows().map((row) => row.querySelector('strong')!.textContent);
const lines = () => rows().map((row) => row.querySelector('small')!.textContent!);
const chosen = () => document.querySelector('#giftPanel .focused-row strong')?.textContent;
const called = (cmd: string) => calls.filter((c) => c.cmd === cmd);
const told = () => readLog().list.filter((n) => n.kind === 'gift').map((n) => n.title);
const key = (code: string) => document.dispatchEvent(new window.KeyboardEvent('keydown', { key: code, bubbles: true, cancelable: true }));

async function load(list: Loose[] = LIST) {
  replies.free_games = list;
  await loadFreeGames();
}

async function open(list: Loose[] = LIST) {
  await load(list);
  button().click();
}

/** Comme si le joueur l'avait appris il y a `hours` heures */
const toldAgo = (game: { id: string; until: number | null }, hours: number) =>
  localStorage.setItem('vesper.gifts.told', JSON.stringify([{ key: `${game.id}|${game.until ?? ''}`, at: Date.now() - hours * HOUR * 1000 }]));

beforeEach(async () => {
  document.hasFocus = () => true;
  closeGifts();
  localStorage.removeItem('vesper.gifts.told');
  clearLog();
  Object.assign(replies, { free_games: [], owned_games: OWNED, open_free_game_page: null });
  Object.assign(state, { activeFilter: 'all', selectedIndex: 0, zone: 'cards', freeGames: [], launching: null, pendingUndo: null });
  state.tvStatus = { ...state.tvStatus, active_game_title: null };
  state.globalProfile.show_free_games = true;
  await loadOwnedGames();
  showScreen('home');
  calls.length = 0;
});

test('rien à prendre, pas d’icône : aucun cadeau, ou des jeux déjà à soi', async () => {
  await load([]);
  assert.equal(button().hidden, true);
  await load([OWNED_GIFT, LIST[4]]);
  assert.equal(button().hidden, true);
  assert.deepEqual(told(), []);
});

test('l’icône est juste avant le profil, avec le nombre de jeux à prendre', async () => {
  await load();
  assert.equal(button().hidden, false);
  assert.equal(button().nextElementSibling, $('btnProfile'));
  assert.equal(badge(), '3');
  assert.equal(button().getAttribute('aria-label'), 'Offerts (3)');
  assert.ok(!button().classList.contains('is-last'));
  assert.equal(document.querySelector('#storeTabList [data-filter="gifts"]'), null);
});

test('la liste : le premier fini d’abord, sans date à la fin, sa boutique et sa fin', async () => {
  await open();
  assert.ok(isOpen());
  assert.deepEqual(titles(), ['Proche <b>x</b>', 'Loin', 'Zelda']);
  assert.match(lines()[0], /^Epic Games · jusqu’au \d/);
  assert.equal(lines()[2], 'Steam');
  assert.equal(chosen(), 'Proche <b>x</b>');
  assert.ok(cursorTarget().el!.classList.contains('gift-row'));
});

test('aujourd’hui et demain, c’est l’heure qui compte', async () => {
  const at = (days: number) => {
    const date = new Date();
    date.setDate(date.getDate() + days);
    return Math.floor(date.setHours(23, 59, 59, 0) / 1000);
  };
  await open([gift('epic:a', 'A', at(0)), gift('epic:b', 'B', at(1))]);
  assert.deepEqual(lines(), ['Epic Games · jusqu’à 23:59', 'Epic Games · jusqu’à demain, 23:59']);
});

test('haut et bas choisissent sans faire le tour, B ferme', async () => {
  await open();
  await press('up');
  assert.equal(chosen(), 'Proche <b>x</b>');
  for (let i = 0; i < 5; i++) await press('down');
  assert.equal(chosen(), 'Zelda');
  await press('cancel');
  assert.equal(isOpen(), false);
  assert.equal(state.gifts, null);
});

test('au clavier aussi', async () => {
  await open();
  key('ArrowDown');
  assert.equal(chosen(), 'Loin');
  key('f');
  assert.deepEqual(titles(), ['Proche <b>x</b>', 'Zelda']);
  key('Escape');
  assert.equal(isOpen(), false);
});

test('à la souris : un clic choisit, le suivant ouvre la page, à côté ferme', async () => {
  await open();
  rows()[1].click();
  assert.equal(chosen(), 'Loin');
  assert.equal(called('open_free_game_page').length, 0);
  rows()[1].click();
  await settle();
  assert.equal(called('open_free_game_page')[0].args.gameId, 'epic:loin');
  $('giftPanel').click();
  assert.equal(isOpen(), false);
});

test('récupérer ouvre sa page ; au retour, le jeu pris quitte la liste, et l’icône part avec le dernier', async () => {
  await open([NEAR, FAR]);
  await press('confirm');
  await settle();
  assert.deepEqual(called('open_free_game_page').map((c) => c.args.gameId), ['epic:proche']);
  assert.ok(isOpen(), 'la liste attend le retour');
  const mine = (title: string) => ({ id: `epic:${title}`, store_id: 'epic', store_name: 'Epic Games', title, cover_data_url: null });
  replies.owned_games = [...OWNED, mine(NEAR.title)];
  checkClaimed();
  await settle();
  assert.deepEqual(titles(), ['Loin']);
  assert.equal(chosen(), 'Loin');
  assert.equal(badge(), '1');
  replies.owned_games = [...OWNED, mine(NEAR.title), mine(FAR.title)];
  checkClaimed();
  await settle();
  assert.equal(isOpen(), false);
  assert.equal(button().hidden, true);
});

test('« J’ai déjà ce jeu » le retire pour de bon, et s’annule', async () => {
  await open([NEAR, FAR]);
  await press('west');
  assert.deepEqual(titles(), ['Loin']);
  await load([NEAR, FAR]);
  assert.equal(badge(), '1');
  await press('create');
  assert.deepEqual(titles(), ['Proche <b>x</b>', 'Loin']);
  assert.equal(chosen(), 'Loin', 'le choix ne saute pas');
});

test('un cadeau qui finit pendant qu’on regarde s’en va', async () => {
  await open([NEAR, FAR]);
  state.freeGames = [{ ...NEAR, until: NOW - 5 }, FAR] as never;
  await press('confirm');
  assert.equal(called('open_free_game_page').length, 0);
  assert.deepEqual(titles(), ['Loin']);
});

test('annoncé une fois, jamais pour un jeu à soi, et le message ouvre la liste', async () => {
  await load([NEAR, OWNED_GIFT]);
  assert.deepEqual(told(), ['« Proche <b>x</b> » est offert']);
  await load([NEAR, OWNED_GIFT]);
  assert.equal(tellGifts(), true);
  assert.equal(told().length, 1);
  await load();
  assert.deepEqual(told(), ['2 jeux sont offerts', '« Proche <b>x</b> » est offert']);
  getNotifItems(() => {}, () => {}).find((i) => i.label === '2 jeux sont offerts')!.run!();
  assert.ok(isOpen());
});

test('vu dans la liste, un cadeau n’est plus annoncé', async () => {
  state.tvStatus = { ...state.tvStatus, active_game_title: 'Hades' };
  await open([NEAR]);
  closeGifts();
  state.tvStatus = { ...state.tvStatus, active_game_title: null };
  assert.equal(tellGifts(), true);
  assert.deepEqual(told(), []);
});

test('la liste ouverte le dernier jour, le rappel n’a plus rien à apprendre', async () => {
  const last = gift('epic:fin', 'Fin', NOW + 10 * HOUR);
  toldAgo(last, 6 * 24);
  state.tvStatus = { ...state.tvStatus, active_game_title: 'Hades' };
  await open([last]);
  closeGifts();
  state.tvStatus = { ...state.tvStatus, active_game_title: null };
  assert.equal(tellGifts(), true);
  assert.deepEqual(told(), []);
});

test('pendant une partie, la notification attend', async () => {
  state.tvStatus = { ...state.tvStatus, active_game_title: 'Hades' };
  await load();
  assert.equal(tellGifts(), false);
  assert.equal(told().length, 0);
  state.tvStatus = { ...state.tvStatus, active_game_title: null };
  assert.equal(tellGifts(), true);
  assert.equal(told().length, 1);
});

test('le dernier jour : icône orange, et un seul rappel', async () => {
  const last = gift('epic:fin', 'The Survivalists', NOW + 10 * HOUR);
  toldAgo(last, 6 * 24);
  await load([last]);
  assert.ok(button().classList.contains('is-last'));
  assert.deepEqual(told(), ['Dernier jour pour The Survivalists']);
  await load([last]);
  assert.equal(told().length, 1);
});

test('offert un seul jour, ou appris la veille au soir : pas de rappel', async () => {
  const short = gift('epic:court', 'Court', NOW + 20 * HOUR);
  await load([short]);
  assert.deepEqual(told(), ['« Court » est offert']);
  toldAgo(short, 3);
  await load([short]);
  const evening = gift('epic:veille', 'Veille', NOW + 23 * HOUR);
  toldAgo(evening, 3);
  await load([evening]);
  assert.equal(told().length, 1);
});

test('pas de rappel pour un jeu que le joueur dit avoir', async () => {
  const last = gift('epic:fin', 'Fin', NOW + 10 * HOUR);
  localStorage.setItem('vesper.gifts.told', JSON.stringify([{ key: `${last.id}|${last.until}`, at: Date.now() - 6 * DAY * 1000, mine: true }]));
  await load([last]);
  assert.deepEqual(told(), []);
  assert.equal(button().hidden, true);
});

test('des souvenirs illisibles ne cassent rien', async () => {
  localStorage.setItem('vesper.gifts.told', '[null, "epic:x|1", {"at":1}]');
  await load([NEAR]);
  assert.equal(badge(), '1');
  assert.equal(told().length, 1);
});

test('Console : l’icône est dans la barre, avec son nombre', async () => {
  const { prefs } = await import('../src/js/prefs.js');
  const before = prefs.home_look;
  prefs.home_look = 'console';
  await load([gift('epic:fin', 'Fin', NOW + HOUR)]);
  renderStage();
  const item = document.querySelector<HTMLElement>('[data-dock="gifts"]')!;
  assert.equal(item.querySelector('.count-badge')!.textContent, '1');
  assert.ok(item.classList.contains('is-last'));
  item.click();
  assert.ok(isOpen());
  prefs.home_look = before;
  renderStage();
});

test('éteint : rien n’est demandé, l’icône s’en va ; allumé au départ', async () => {
  await load();
  const row = getGlobalSettings().flatMap((c) => c.rows).find((r) => r.id === 'free_games')!;
  assert.equal(row.value, true);
  calls.length = 0;
  row.set!(false as never);
  await settle();
  assert.equal(called('free_games').length, 0);
  assert.equal(button().hidden, true);
  row.set!(true as never);
  await settle();
  assert.equal(called('free_games').length, 1);
  assert.equal(button().hidden, false);
});

test('boutiques en panne : la liste d’avant reste', async () => {
  await load();
  replies.free_games = () => Promise.reject('Les boutiques ne répondent pas');
  await loadFreeGames();
  assert.equal(badge(), '3');
});
