// Lot C (audit n° 5) : matière OLED, verre unifié, P4 transitions, M4 profondeur, M5 parallaxe Fiche, C2/C4/C5
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { after, beforeEach, test } from 'node:test';
import { errors, replies, settle, state, tap } from './helpers.js';
import { css } from './css.js';

const js = (name: string) => import(`../src/js/${name}.js`);
const { fallbackHue, showScreen } = await js('home');
const { renderHeader } = await js('header');
const { openGameHub, closeGameHub } = await js('game-hub');
const { setPref } = await js('prefs');
const $ = (sel: string) => window.document.querySelector<HTMLElement>(sel);

after(() => setTimeout(() => process.exit(), 50));

beforeEach(() => {
  closeGameHub();
  showScreen('home', { fresh: true });
  setPref('motion', 'full');
  state.tvStatus.tv_mode_active = false;
  state.music.now = null;
  replies.set_game_favorite = ({ gameId, favorite }: { gameId: string; favorite: boolean }) => {
    const ids = state.favoriteGameIds.filter((id) => id !== gameId);
    if (favorite) ids.push(gameId);
    return { favorite_game_ids: ids };
  };
});

test('C2 : les jeux sans jaquette reçoivent une teinte stable et le nom de la boutique', () => {
  const h1 = fallbackHue('Hollow Knight');
  const h2 = fallbackHue('Hollow Knight');
  const h3 = fallbackHue('Celeste');
  assert.equal(h1, h2);
  assert.ok(h1 >= 0 && h1 < 360);
  assert.notEqual(h1, h3);

  const card = $('#gameRail .poster.is-fallback');
  assert.ok(card, 'les jeux de test sans image portent .is-fallback');
  assert.match(card.getAttribute('style') || '', /--poster-hue:\d+/);
  assert.ok(card.querySelector<HTMLElement>('.poster-fallback-store'), 'nom de boutique discret affiché');
});

test('C4 : ajouter un favori anime le rebond d’étoile (.star-pop)', async () => {
  state.favoriteGameIds = [];
  tap('west');
  await settle();
  const star = $('#btnGameFavorite .btn-fav-star');
  assert.ok(star!.classList.contains('star-pop'));
});

test('C5 : l’égaliseur discret n’apparaît dans l’en-tête qu’en mode Télé quand une musique joue', () => {
  const eq = $('#headerEqualizer');
  assert.ok(eq, 'égaliseur présent dans l’en-tête');
  state.tvStatus.tv_mode_active = false;
  state.music.now = { playing: true, title: 'Song' } as never;
  renderHeader();
  assert.equal(eq.hidden, true, 'caché sur le Bureau (où le bouton Musique est déjà affiché)');

  state.tvStatus.tv_mode_active = true;
  renderHeader();
  assert.equal(eq.hidden, false, 'visible sur la télé pendant la lecture');

  state.music.now = { playing: false, title: 'Song' } as never;
  renderHeader();
  assert.equal(eq.hidden, true, 'caché en pause');
});

test('M5 : la Fiche du jeu met à jour --hub-scroll et la barre collante au défilement', async () => {
  openGameHub(state.games[0].id);
  const hub = $('#gameHub');
  const shell = hub!.querySelector<HTMLElement>('.hub-shell');
  assert.ok(hub!.querySelector<HTMLElement>('.hub-sticky-bar'), 'barre collante présente');
  assert.equal(hub!.classList.contains('is-scrolled'), false);

  shell!.scrollTop = 360;
  shell!.dispatchEvent(new window.Event('scroll'));
  assert.ok(Number(hub!.style.getPropertyValue('--hub-scroll')) > 0);
  assert.equal(hub!.classList.contains('is-scrolled'), true);

  closeGameHub();
  await settle(); // elle s'efface telle quelle, puis repart de zéro
  assert.equal(hub!.classList.contains('is-scrolled'), false);
  assert.equal(hub!.style.getPropertyValue('--hub-scroll'), '');
});

test('C1, C2, C3, C4, C5, P4 & M4 : règles CSS de matière, grain OLED, verre, profondeur et transitions présentes', () => {
  const kbCss = readFileSync(new URL('../src/keyboard.css', import.meta.url), 'utf8');
  assert.match(css, /--oled-grain:/);
  assert.match(css, /--glass-panel:/);
  assert.match(css, /--glass-card:/);
  assert.match(css, /--rim-light:/);
  assert.match(css, /@keyframes ghost-shimmer/);
  assert.match(css, /@keyframes gold-glint/);
  assert.match(css, /@keyframes star-pop/);
  assert.match(css, /@keyframes year-bar-y/);
  assert.match(css, /@keyframes year-bar-x/);
  assert.match(css, /@keyframes eq-bounce/);
  assert.match(css, /\.screen-tab-indicator/);
  assert.match(css, /\.tv-stage:not\(\.library-mode\):not\(\.arranging\) \.poster:not\(\.selected\)/);
  assert.match(css, /\.clip-viewer\s*\{[^}]*visibility:\s*hidden/);
  assert.match(css, /\.year-review\s*\{[^}]*visibility:\s*hidden/);
  assert.match(css, /\.who-screen\s*\{[^}]*visibility:\s*hidden/);
  assert.match(kbCss, /backdrop-filter:\s*blur/);
  assert.deepEqual(errors, []);
});
