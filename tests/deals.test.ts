// La Boutique : les jeux en promotion sur Steam, GOG et Epic Games, dans leur propre onglet
import assert from 'node:assert/strict';
import { after, afterEach, beforeEach, test } from 'node:test';
import { calls, emit, errors, press, replies, settle, state, tap } from './helpers.js';
import fr from '../src/locales/fr.js';

const { showScreen, renderStage } = await import('../src/js/home.js');
const { cursorTarget } = await import('../src/js/cursor.js');
const { getSettingsPages } = await import('../src/js/settings-global.js');
const { prefs } = await import('../src/js/prefs.js');
type Deal = import('../src/js/backend-types.js').Deal;

const NOW = Math.floor(Date.now() / 1000);
const DAY = 86400;

const deal = (id: string, title: string, price: number, off: number, liked: number, extra: Partial<Deal> = {}): Deal => ({
  id, store: id.split(':')[0], title, price, full_price: Math.round(price / (1 - off / 100)), off, liked, discreet: false,
  card: `https://shared.fastly.steamstatic.com/${id.split(':')[1]}.jpg`, hero: null, until: null, about: null, genres: [], page: '', ...extra
});

// Dans l'ordre où la boutique les vend
const FAMOUS = deal('steam:101', 'Le <b>Connu</b>', 3999, 20, 95, { until: NOW + 3 * DAY, about: 'Tout le monde y joue' });
const GREAT = deal('steam:102', 'Le Bradé', 599, 90, 89);
const DISCREET = deal('steam:103', 'Le Discret', 1799, 70, 87, { discreet: true });
const LOVED = deal('steam:104', 'L’Adoré', 1499, 50, 98);
const TINY = deal('gog:201', 'Le Vieux', 95, 40, 80);
const LIST = [FAMOUS, GREAT, DISCREET, LOVED, TINY];
// De quoi remplir des rangées, sous les cinq en grand
const MANY = [...LIST, ...Array.from({ length: 8 }, (_, i) => deal(`steam:${300 + i}`, `Autre ${i}`, 1000 + i, 30, 75, { genres: i < 6 ? ['horror'] : ['rpg'] }))];

const $ = (id: string) => document.getElementById(id)!;
const rail = (id: string) => document.querySelector<HTMLElement>(`.deal-rail[data-shelf="${id}"]`);
const cards = (id: string) => [...rail(id)!.querySelectorAll<HTMLElement>('.poster')];
const nameOf = (card: Element | null | undefined) => card?.getAttribute('aria-label')?.split(', ')[0];
const titles = (id: string) => cards(id).map(nameOf);
/** Le jeu choisi : en grand, ou dans sa rangée */
const chosen = () => (state.deals.shelf === 'top' ? $('dealsHero').querySelector('h1')!.textContent : nameOf(document.querySelector('.deals-page .poster.selected')));
const tops = () => [...document.querySelectorAll('[data-dot]')].map((dot) => dot.getAttribute('aria-label'));
const rows = () => [...document.querySelectorAll('.deal-row')].map((row) => (row as HTMLElement).dataset.shelf);
const tab = () => document.querySelector<HTMLElement>('[data-screen="deals"]')!;
const plain = (text: string | null | undefined) => text?.replace(/[\u00a0\u202f]/g, ' ').replace(/\s+/g, ' ').trim();
const called = (cmd: string) => calls.filter((c) => c.cmd === cmd);
const row = () => getSettingsPages().flatMap((c) => c.rows).find((r) => r.id === 'deals')!;

async function open(list = LIST, currency = 'EUR') {
  replies.deals = { currency, list };
  showScreen('deals', { fresh: true });
  await settle();
}

const defaultShowDeals = state.globalProfile.show_deals;

beforeEach(async () => {
  Object.assign(replies, { owned_games: [], open_deal_page: null, deal_prices: { list: [], silent: [] } });
  state.dealSheet = null;
  $('dealSheet').classList.remove('open');
  state.globalProfile.show_deals = true;
  state.ownedGames = [];
  state.usingPad = true;
  state.deals = { currency: '', list: [], status: '', error: '', shelf: 'top', indexes: {} };
  showScreen('home', { fresh: true });
  await settle();
  calls.length = 0;
});

afterEach(() => assert.deepEqual(errors.splice(0), []));
after(() => setTimeout(() => process.exit(), 50));

test('la Boutique est éteinte par défaut', () => {
  assert.equal(defaultShowDeals, false);
});

test('l’onglet est le dernier, et rien n’est lu avant qu’on l’ouvre', async () => {
  assert.equal(tab().textContent, fr['nav.deals']);
  assert.equal(tab().hidden, false);
  assert.equal(called('deals').length, 0);
  replies.deals = { currency: 'EUR', list: LIST };
  await press('lb');
  await settle();
  assert.equal(state.screen, 'deals');
  assert.equal(called('deals').length, 1);
  assert.equal($('dealsStage').hidden, false);
  assert.equal($('mediaStage').hidden, true);
  assert.equal(tops().length, 5);
  await press('cancel');
  assert.equal(state.screen, 'home');
  assert.equal($('dealsStage').hidden, true);
});

test('en grand, les plus belles offres : une grosse remise sur un jeu aimé d’abord', async () => {
  await open();
  assert.equal(chosen(), 'Le Bradé');
  assert.deepEqual(rows(), ['popular', 'cheap', 'liked'].filter((id) => rows().includes(id)), 'une rangée presque vide n’est pas montrée');
  assert.equal(rail('big'), null, 'une remise que Steam cache n’y est pas : il en reste quatre');
  await press('left');
  assert.equal(chosen(), 'Le Bradé', 'on s’arrête aux deux bouts');
  await press('right');
  assert.equal(chosen(), tops()[1]);
  await press('right', 'right', 'right', 'right', 'right');
  assert.equal(chosen(), tops()[4]);
});

test('une seule boutique ne prend pas toute la place en grand', async () => {
  const many = (store: string, liked: number) => Array.from({ length: 6 }, (_, i) => deal(`${store}:${500 + i}`, `${store} ${i}`, 500, 80, liked, { hero: 'https://images.gog-statics.com/a.jpg' }));
  await open([...many('steam', 99), ...many('gog', 80)]);
  assert.deepEqual(tops().map((title) => title!.split(' ')[0]).sort(), ['gog', 'gog', 'steam', 'steam', 'steam']);
});

test('Epic ne donne pas d’avis : ses jeux ont leur place, sans avis inventé', async () => {
  const epic = deal('epic:alan-wake-2', 'Alan Wake 2', 500, 99, 0);
  await open([...MANY, epic]);
  assert.equal(chosen(), 'Alan Wake 2');
  assert.match($('dealsHero').querySelector('.hero-meta')!.textContent!, /^Epic Games$/);
  assert.ok(!titles('liked').includes('Alan Wake 2'));
  await press('confirm', 'confirm');
  assert.deepEqual(called('open_deal_page')[0].args, { gameId: 'epic:alan-wake-2', withPad: true });
});

test('moins cher sur Epic, un jeu garde les avis que Steam connaît', async () => {
  await open([...LIST, deal('epic:adore', 'L’Adoré', 100, 95, 0)]);
  assert.equal(tops().length, 5, 'une seule fois');
  assert.equal(chosen(), 'L’Adoré');
  assert.match(plain($('dealsHero').querySelector('.hero-meta')!.textContent)!, /^Epic Games · 98 %/);
});

test('vers le bas, les rangées : chacune son ordre, et les genres à la fin', async () => {
  await open(MANY);
  assert.deepEqual(rows(), ['best', 'popular', 'cheap', 'big', 'liked', 'horror'], 'deux jeux de rôle ne font pas une rangée');
  assert.deepEqual([...document.querySelectorAll('.deal-row h2')].map((h) => h.textContent), rows().map((id) => fr[`deals.${id}` as keyof typeof fr]));
  assert.ok(!titles('best').some((title) => tops().includes(title!)), 'ce qui est en grand n’est pas répété juste en dessous');
  assert.deepEqual(titles('cheap').slice(0, 2), ['Le Vieux', 'Le Bradé']);
  assert.equal(titles('big')[0], 'Le Bradé');
  assert.ok(!titles('big').includes('Le Discret'));
  assert.equal(titles('liked')[0], 'L’Adoré');
  assert.equal(cards('horror').length, 6);
});

test('ce qui finit bientôt a sa rangée, la première à finir devant', async () => {
  await open(MANY.map((one, i) => ({ ...one, until: i < 6 ? NOW + (10 - i) * 3600 : NOW + 9 * DAY })));
  assert.equal(titles('soon').length, 6);
  assert.equal(titles('soon')[0], 'Autre 0');
});

test('chaque rangée se souvient de son offre, et le bas arrête', async () => {
  await open(MANY);
  await press('down');
  assert.equal(state.deals.shelf, 'best');
  assert.equal(chosen(), titles('best')[0]);
  await press('right', 'right');
  const kept = chosen();
  await press('down', 'up');
  assert.equal(chosen(), kept);
  await press('down', 'down', 'down', 'down', 'down', 'down', 'down');
  assert.equal(state.deals.shelf, 'horror');
  assert.equal(document.querySelectorAll('.deals-page .poster.selected').length, 1);
  assert.ok(document.querySelector('.backdrop')!.classList.contains('dimmed'));
});

test('Retour remonte d’abord tout en haut, puis à l’accueil', async () => {
  await open(MANY);
  await press('down', 'down', 'cancel');
  assert.equal(state.screen, 'deals');
  assert.equal(state.deals.shelf, 'top');
  assert.ok(!document.querySelector('.backdrop')!.classList.contains('dimmed'));
  await press('cancel');
  assert.equal(state.screen, 'home');
});

test('on revient dans la Boutique tout en haut', async () => {
  await open(MANY);
  await press('down', 'down', 'right');
  showScreen('media');
  await settle();
  showScreen('deals');
  await settle();
  assert.equal(state.deals.shelf, 'top');
  assert.equal(chosen(), 'Le Bradé');
});

test('le prix, la remise, les avis et la fin de l’offre se lisent d’un coup d’œil', async () => {
  await open([FAMOUS]);
  const hero = $('dealsHero');
  assert.equal(plain(hero.querySelector('.deal-price')!.textContent), '39,99 €49,99 €-20 %');
  assert.match(plain(hero.querySelector('.hero-meta')!.textContent)!, /^Steam · jusqu’au .+ · 95 % d’avis positifs$/);
  assert.equal(hero.querySelector('.deal-about')!.textContent, 'Tout le monde y joue');
  assert.equal(hero.querySelector('h1')!.textContent, 'Le <b>Connu</b>', 'un titre n’est jamais du code');
  await open(MANY);
  assert.ok(cards('popular').some((card) => plain(card.getAttribute('aria-label')) === 'Le <b>Connu</b>, 39,99 €, -20 %'));
});

test('là où Steam cache la remise, Vesper ne la montre pas non plus', async () => {
  await open([DISCREET, ...MANY]);
  const card = cards('popular').find((one) => nameOf(one) === 'Le Discret')!;
  assert.equal(plain(card.closest('.deal')!.querySelector('.deal-price')!.textContent), '17,99 €');
  await open([DISCREET]);
  assert.equal(plain($('dealsHero').querySelector('.deal-price')!.textContent), '17,99 €');
});

test('une monnaie sans centimes s’écrit sans', async () => {
  await open([deal('steam:1010', 'Yen', 263300, 70, 90)], 'JPY');
  assert.match(plain($('dealsHero').querySelector('.deal-price strong')!.textContent)!, /^2 633 /);
});

test('un jeu déjà à soi ne paraît pas, où qu’on l’ait', async () => {
  replies.owned_games = [{ id: 'epic:x', store_id: 'epic', store_name: 'Epic Games', title: 'Le Vieux™', cover_data_url: null }];
  state.ownedGames = replies.owned_games;
  await open([...LIST, deal('steam:2', 'Jeu 2', 500, 50, 90)]);
  assert.deepEqual([...tops()].sort(), LIST.map(({ title }) => title).filter((title) => title !== 'Le Vieux').sort());
});

test('le même jeu dans deux boutiques : la moins chère, et Steam à prix égal', async () => {
  await open([
    deal('steam:19', 'Cher ici', 2000, 50, 90, { about: 'Son histoire' }), deal('gog:19', 'Cher ici', 1500, 60, 90),
    deal('steam:20', 'Pareil', 1000, 50, 90), deal('gog:20', 'Pareil', 1000, 50, 90)
  ]);
  assert.equal(tops().length, 2);
  await press('confirm', 'confirm', 'cancel');
  assert.deepEqual(called('open_deal_page').map((c) => c.args), [{ gameId: 'gog:19', withPad: true }]);
  assert.equal($('dealsHero').querySelector('.deal-about')!.textContent, 'Son histoire', 'GOG n’en donne pas');
  await press('right', 'confirm', 'confirm');
  assert.equal(called('open_deal_page').at(-1)!.args.gameId, 'steam:20');
});

test('une offre finie s’en va', async () => {
  await open([GREAT, { ...FAMOUS, until: NOW - 5 }]);
  assert.equal(chosen(), 'Le Bradé');
  assert.equal(tops().length, 0, 'une seule offre : pas de points');
});

test('acheter : la page s’ouvre, et les jeux à soi sont relus au retour', async () => {
  await open();
  await press('confirm', 'confirm');
  assert.equal(called('open_deal_page')[0].args.gameId, 'steam:102');
  calls.length = 0;
  window.dispatchEvent(new window.Event('focus'));
  await settle();
  assert.equal(called('owned_games').length, 1);
  assert.equal(called('deals').length, 1);
});

test('à la souris : un clic choisit, un deuxième compare ses prix', async () => {
  await open(MANY);
  cards('cheap')[2].click();
  assert.equal(chosen(), titles('cheap')[2]);
  assert.equal(state.dealSheet, null);
  cards('cheap')[2].click();
  await settle();
  assert.equal(state.dealSheet!.offer.title, titles('cheap')[2]);
  $('dealSheet').click();
  assert.equal(state.dealSheet, null, 'un clic à côté ferme');
  document.querySelector<HTMLElement>('[data-dot="3"]')!.click();
  assert.equal(chosen(), tops()[3]);
  cards('cheap')[0].click();
  $('btnDeal').click();
  await settle();
  assert.equal(chosen(), tops()[3], 'le bouton ouvre le jeu qu’il montre');
  assert.equal(state.dealSheet!.offer.title, tops()[3]);
});

test('une image qui manque laisse la place au nom', async () => {
  await open(MANY);
  const card = cards('cheap')[0];
  card.querySelector('img')!.dispatchEvent(new window.Event('error'));
  assert.equal(card.textContent, 'Le Vieux');
  assert.ok(card.classList.contains('is-fallback'));
});

test('les boutiques se taisent : on le dit, et on peut réessayer', async () => {
  replies.deals = () => Promise.reject('Les boutiques ne répondent pas');
  showScreen('deals', { fresh: true });
  await settle();
  assert.match($('dealsEmpty').textContent!, /Les boutiques ne répondent pas/);
  assert.equal($('dealsPage').hidden, true);
  assert.ok(cursorTarget().el!.matches('[data-empty-action]'));
  errors.length = 0;
  replies.deals = { currency: 'EUR', list: LIST };
  await press('confirm');
  await settle();
  assert.equal(tops().length, 5);
  // Une panne plus tard laisse les offres à l'écran
  replies.deals = () => Promise.reject('Les boutiques ne répondent pas');
  window.dispatchEvent(new window.Event('focus'));
  await settle();
  assert.equal(tops().length, 5);
  errors.length = 0;
});

test('la liste relue garde l’offre choisie', async () => {
  await open(MANY);
  await press('down', 'down', 'down', 'right');
  assert.equal(state.deals.shelf, 'cheap');
  const kept = chosen();
  replies.deals = { currency: 'EUR', list: [deal('steam:999', 'Nouveau', 10, 95, 99), ...MANY] };
  window.dispatchEvent(new window.Event('focus'));
  await settle();
  assert.equal(titles('cheap')[0], 'Nouveau');
  assert.equal(chosen(), kept);
});

test('Haut va à son onglet, le cadre suit, et aucun bouton ne casse rien', async () => {
  await open(MANY);
  assert.equal(cursorTarget().el!.id, 'btnDeal');
  await press('down');
  assert.ok(cursorTarget().el!.classList.contains('deal-poster'));
  await press('up', 'up');
  assert.equal(state.zone, 'header');
  assert.ok(tab().classList.contains('nav-focus'));
  await press('down');
  assert.equal(state.zone, 'cards');
  assert.equal(cursorTarget().el!.id, 'btnDeal');
  await press('north', 'west', 'create', 'lt', 'rt', 'scroll_down', 'down');
  assert.equal(state.screen, 'deals');
  assert.equal(state.settings.mode, null, 'pas d’options sans jeu');
});

test('au doigt : le choix suit la rangée et la page', async () => {
  await open(MANY);
  const at = (el: Element, left: number, top: number, width: number, height: number) => (el.getBoundingClientRect = () => new window.DOMRect(left, top, width, height) as unknown as DOMRect);
  const swipe = (from: Element, moved: Element) => {
    from.dispatchEvent(Object.assign(new window.Event('pointercancel', { bubbles: true }), { pointerType: 'touch' }));
    moved.dispatchEvent(new window.Event('scrollend'));
  };
  at(rail('cheap')!, 0, 0, 900, 200);
  cards('cheap').forEach((card, i) => at(card, (i - 4) * 300, 0, 280, 160));
  swipe(cards('cheap')[4], rail('cheap')!);
  assert.equal(state.deals.shelf, 'cheap');
  assert.ok(state.deals.indexes.cheap >= 4 && state.deals.indexes.cheap <= 6);
  // La page descend : les rangées du dessus sont sorties de l'écran
  at($('dealsPage'), 0, 100, 900, 600);
  at($('dealsHero'), 0, -2000, 900, 500);
  rows().forEach((id, i) => at(rail(id!)!, 0, (i - 4) * 400 + 150, 900, 200));
  swipe(cards('horror')[0], $('dealsPage'));
  assert.equal(state.deals.shelf, 'liked');
});

test('éteinte dans les Réglages : ni onglet, ni lecture, et on revient à l’accueil', async () => {
  await open();
  calls.length = 0;
  assert.equal(row().label, fr['nav.deals']);
  row().set!(false);
  renderStage();
  assert.equal(state.screen, 'home');
  assert.equal(tab().hidden, true);
  await press('lb');
  assert.equal(state.screen, 'media', 'L1 / R1 la passent');
  await press('rb');
  assert.equal(state.screen, 'home');
  emit('vesper://played');
  assert.equal(called('deals').length, 0);
  row().set!(true);
  renderStage();
  assert.equal(tab().hidden, false);
});

test('Console : ses icônes ont la Boutique, tant qu’elle est allumée', () => {
  prefs.home_look = 'console';
  renderStage();
  const icon = () => document.querySelector<HTMLElement>('[data-dock="deals"]');
  assert.ok(icon());
  state.globalProfile.show_deals = false;
  renderStage();
  assert.equal(icon(), null);
  prefs.home_look = 'covers';
  renderStage();
  tap('cancel');
});
