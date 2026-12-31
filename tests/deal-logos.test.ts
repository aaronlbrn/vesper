// Les logos des offres montrées en grand : un logo illisible laisse le nom écrit
import assert from 'node:assert/strict';
import { after, afterEach, test } from 'node:test';
import { calls, errors, press, replies, settle, state } from './helpers.js';

const { showScreen } = await import('../src/js/home.js');
const { cropOf } = await import('../src/js/deal-logos.js');
type Deal = import('../src/js/backend-types.js').Deal;

const W = 20;
const H = 10;
type Color = [number, number, number, number];
/** Une image vide, sauf là où `at` donne une couleur */
const picture = (at: (x: number, y: number) => Color | null) =>
  Uint8ClampedArray.from(Array.from({ length: W * H }, (_, i) => at(i % W, Math.floor(i / W)) ?? [0, 0, 0, 0]).flat());
const WHITE: Color = [255, 255, 255, 255];
/** Des barres, de 5 à 14 en largeur et de 2 à 7 en hauteur */
const bars = (color: Color) => picture((x, y) => (x >= 5 && x < 15 && y >= 2 && y < 8 && (x % 2 || x === 14) ? color : null));

afterEach(() => assert.deepEqual(errors.splice(0), []));
after(() => setTimeout(() => process.exit(), 50));

test('un logo se lit : ses bords vides sont coupés', () => {
  assert.equal(cropOf(bars(WHITE), W, H), '20.0% 25.0% 20.0% 25.0%');
  assert.ok(cropOf(bars([220, 20, 10, 255]), W, H), 'le rouge se lit aussi');
});

test('vide, noir, ou une image entière : pas de logo', () => {
  assert.equal(cropOf(picture(() => null), W, H), null);
  assert.equal(cropOf(bars([5, 5, 5, 255]), W, H), null);
  assert.equal(cropOf(picture(() => WHITE), W, H), null);
});

test('en grand : le logo s’il se lit, le deuxième si le premier manque, sinon le nom', async () => {
  const pixels: Record<string, Uint8ClampedArray> = { 'https://s/good.png': bars(WHITE), 'https://s/black.png': bars([0, 0, 0, 255]) };
  let shown = '';
  Object.assign(globalThis, {
    Image: class {
      src = '';
      naturalWidth = W;
      naturalHeight = H;
      async decode() {
        if (!pixels[this.src]) throw new Error('404');
        shown = this.src;
      }
    }
  });
  window.HTMLCanvasElement.prototype.getContext = (() => {
    const data = pixels[shown];
    return { drawImage() {}, getImageData: () => ({ data }) };
  }) as never;
  const deal = (id: string, title: string, off: number): Deal => ({
    id, store: 'steam', title, price: 500, full_price: 5000, off, liked: 90, discreet: false, card: null, hero: null, until: null, about: null, genres: [], page: ''
  });
  replies.owned_games = [];
  replies.deals = { currency: 'EUR', list: [deal('steam:901', 'Le <b>Lisible</b>', 90), deal('steam:902', 'Le Noir', 60), deal('steam:903', 'Le Muet', 30)] };
  replies.deal_logos = ({ gameId }: { gameId: string }) => {
    if (gameId === 'steam:903') return [];
    return gameId === 'steam:901' ? ['https://s/missing.png', 'https://s/good.png'] : ['https://s/black.png'];
  };
  state.usingPad = true;
  state.ownedGames = [];
  state.globalProfile.show_deals = true;
  showScreen('home', { fresh: true });
  await settle();
  showScreen('deals', { fresh: true });
  await settle();
  await settle();
  const title = () => document.querySelector('#dealsHero h1')!;
  const logo = title().querySelector('img')!;
  assert.equal(logo.getAttribute('src'), 'https://s/good.png');
  assert.equal(logo.alt, 'Le <b>Lisible</b>');
  assert.equal(title().textContent, '');
  await press('right');
  assert.equal(title().textContent, 'Le Noir');
  assert.ok(!title().classList.contains('is-waiting'));
  await press('right');
  assert.equal(title().textContent, 'Le Muet');
  await press('left', 'left');
  assert.equal(calls.filter(({ cmd }) => cmd === 'deal_logos').length, 3, 'une fois chacun');
});
