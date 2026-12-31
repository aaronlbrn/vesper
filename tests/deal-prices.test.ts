// La fiche d'une offre : le prix du même jeu chez Steam, GOG et Epic Games
import assert from 'node:assert/strict';
import { after, afterEach, beforeEach, test } from 'node:test';
import { calls, errors, press, replies, settle, state } from './helpers.js';
import fr from '../src/locales/fr.js';

const { showScreen } = await import('../src/js/home.js');
type Deal = import('../src/js/backend-types.js').Deal;
type StorePrice = import('../src/js/backend-types.js').StorePrice;

const price = (id: string, cents: number, off = 80): StorePrice => ({
  id, store: id.split(':')[0], price: cents, full_price: Math.round(cents / (1 - off / 100)), off, discreet: false, until: null
});
const OFFER: Deal = { ...price('steam:900', 579), title: 'Hello <b>Neighbor</b>', liked: 82, card: null, hero: null, about: null, genres: [], page: '' };
const ALL = [price('epic:hello-neighbor', 559), price('steam:900', 579), price('gog:912', 2949, 0)];

const sheet = () => document.getElementById('dealSheet')!;
const isOpen = () => sheet().classList.contains('open');
const rows = () => [...sheet().querySelectorAll<HTMLElement>('.deal-store')];
const stores = () => rows().map((row) => row.querySelector('strong')!.textContent);
const chosen = () => sheet().querySelector('.focused-row strong')?.textContent;
const status = () => sheet().querySelector('.deal-status')!.textContent;
const plain = (text: string | null) => text!.replace(/[\u00a0\u202f]/g, ' ').replace(/\s+/g, ' ').trim();
const opened = () => calls.filter((c) => c.cmd === 'open_deal_page').map((c) => c.args.gameId);

async function open(list = ALL, silent: string[] = []) {
  replies.deal_prices = { list, silent };
  await press('confirm');
  await settle();
}

beforeEach(async () => {
  Object.assign(replies, { owned_games: [], open_deal_page: null, deals: { currency: 'EUR', list: [OFFER] } });
  Object.assign(state, { dealSheet: null, ownedGames: [], usingPad: true });
  state.globalProfile.show_deals = true;
  sheet().classList.remove('open');
  showScreen('deals', { fresh: true });
  await settle();
  calls.length = 0;
});

afterEach(() => assert.deepEqual(errors.splice(0), []));
after(() => setTimeout(() => process.exit(), 50));

test('choisir un jeu montre ses prix, le moins cher devant et déjà choisi', async () => {
  await open();
  assert.ok(isOpen());
  assert.deepEqual(calls.find((c) => c.cmd === 'deal_prices')!.args, { gameId: 'steam:900' });
  assert.equal(sheet().querySelector('h2')!.textContent, 'Hello <b>Neighbor</b>');
  assert.deepEqual(stores(), ['Epic Games', 'Steam', 'GOG']);
  assert.equal(chosen(), 'Epic Games');
  assert.equal(sheet().querySelectorAll('.deal-cheapest').length, 1);
  assert.ok(rows()[0].querySelector('.deal-cheapest'));
  assert.match(plain(rows()[0].textContent), /5,59 €/);
  assert.match(plain(rows()[0].textContent), /-80 %/);
  assert.equal(rows()[2].querySelector('s'), null, 'plein tarif : ni ancien prix, ni remise');
  assert.equal(status(), '');
  assert.deepEqual(opened(), []);
});

test('deux appuis ouvrent la moins chère, et la fiche reste pour le retour', async () => {
  await open();
  await press('confirm');
  assert.deepEqual(opened(), ['epic:hello-neighbor']);
  assert.ok(isOpen());
  await press('up', 'down', 'confirm');
  assert.deepEqual(opened(), ['epic:hello-neighbor', 'steam:900']);
  assert.match(sheet().querySelector('footer')!.textContent!, /Steam/);
  await press('down', 'down', 'down');
  assert.equal(chosen(), 'GOG', 'on s’arrête en bas');
  await press('cancel');
  assert.ok(!isOpen());
  assert.equal(state.screen, 'deals', 'Retour ferme la fiche, pas la Boutique');
});

test('en attendant les autres, le prix connu est là et s’ouvre déjà', async () => {
  let answer!: (value: unknown) => void;
  replies.deal_prices = () => new Promise((done) => (answer = done));
  await press('confirm');
  assert.deepEqual(stores(), ['Steam']);
  assert.equal(status(), fr['deals.searching']);
  assert.equal(sheet().querySelector('.deal-cheapest'), null, 'on ne sait pas encore');
  await press('down');
  answer({ list: ALL, silent: [] });
  await settle();
  assert.equal(chosen(), 'Steam', 'le choix du joueur ne saute pas ailleurs');
});

test('une réponse en retard ne rouvre pas la fiche fermée', async () => {
  let answer!: (value: unknown) => void;
  replies.deal_prices = () => new Promise((done) => (answer = done));
  await press('confirm', 'cancel');
  answer({ list: ALL, silent: [] });
  await settle();
  assert.ok(!isOpen());
});

test('ce qui manque à la comparaison est dit', async () => {
  await open([price('steam:900', 579)], ['epic']);
  assert.equal(status(), 'Introuvable sur GOG · Sans réponse : Epic Games');
  assert.equal(sheet().querySelector('.deal-cheapest'), null, 'seul, il n’est pas « le moins cher »');
  await press('cancel');
  replies.deal_prices = () => Promise.reject('hors ligne');
  await press('confirm');
  await settle();
  assert.deepEqual(stores(), ['Steam']);
  assert.equal(status(), 'Sans réponse : GOG et Epic Games');
  assert.deepEqual(errors.splice(0), ['deal_prices : hors ligne']);
});

test('au même prix, aucune n’est « la moins chère »', async () => {
  await open([price('steam:900', 579), price('gog:912', 579)]);
  assert.equal(sheet().querySelector('.deal-cheapest'), null);
});

test('au clavier et à la souris', async () => {
  await open();
  const key = (name: string) => document.dispatchEvent(new window.KeyboardEvent('keydown', { key: name, bubbles: true, cancelable: true }));
  key('ArrowDown');
  assert.equal(chosen(), 'Steam');
  rows()[2].click();
  await settle();
  assert.deepEqual(opened(), ['gog:912']);
  key('Escape');
  assert.ok(!isOpen());
});
