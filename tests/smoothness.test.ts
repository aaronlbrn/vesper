// Fluidité : couleur du jeu sans recalculer la page, animations réduites, premier appui préparé, style du cadre
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { after, test } from 'node:test';
import type { Game } from '../src/js/types.js';
import { errors, state, type Loose } from './helpers.js';

const { applyGameAmbilight, clearGameAmbilight, imagesAhead } = await import('../src/js/ambilight.js');
const { showScreen } = await import('../src/js/home.js');
const css = readFileSync(new URL('../src/styles.css', import.meta.url), 'utf8').replace(/\/\*[\s\S]*?\*\//g, '');
const $ = (sel: string) => window.document.querySelector<HTMLElement>(sel);
const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

after(() => setTimeout(() => process.exit(), 50));

/** Corps de la règle dont le sélecteur est exactement celui-là */
const rule = (selector: string) => {
  const at = css.replace(/\r/g, '').split(/}\s*/).find((part) => part.slice(0, part.indexOf('{')).trim() === selector);
  return at ? at.slice(at.indexOf('{') + 1) : '';
};

test('la couleur du jeu n’a jamais de fondu sur :root : toute la page serait recalculée à chaque image', () => {
  assert.ok(rule(':root').includes('--live-accent'));
  assert.doesNotMatch(rule(':root'), /transition/);
  assert.match(rule('.screen-tab-indicator'), /transition:[^;]*background-color/);
  assert.match(rule('html.has-game-accent .btn-play'), /transition:[^;]*box-shadow/);
  assert.match(rule('.backdrop::before,\n.backdrop::after'), /transition: opacity/);
});

test('animations réduites : les pseudo-éléments aussi, et une animation sans fin ne fait qu’un tour', () => {
  assert.doesNotMatch(css, /:is\([^)]*::(before|after)/, ':is() ignore les pseudo-éléments');
  const reduced = rule('.reduced-motion *,\n.reduced-motion *::before,\n.reduced-motion *::after');
  assert.match(reduced, /animation-iteration-count: 1 !important/);
  assert.match(reduced, /animation-duration: 0\.01ms !important/);
  assert.match(reduced, /transition-duration: 0\.01ms !important/);
  // La jauge du bouton maintenu dit combien de temps il reste : elle garde sa durée et son attente
  assert.match(rule('.reduced-motion .cursor.holding::after'), /animation-duration: 0\.5s !important;\s*animation-delay: 0\.3s !important/);
});

test('style du cadre : épaisseur laissée au contraste élevé, aucun halo ni animation pour le trait net', () => {
  for (const style of ['thin', 'flat']) {
    assert.match(rule(`html[data-frame='${style}']:not(.high-contrast)`), /--focus-width/);
    assert.equal(rule(`html[data-frame='${style}']`), '', 'jamais devant le contraste élevé');
  }
  assert.match(rule("html:is([data-frame='thin'], [data-frame='flat']) #cursor::before"), /animation: none/);
  assert.match(rule("html:is([data-frame='thin'], [data-frame='flat']) #cursor .cursor-glow"), /display: none/);
  assert.match(rule("html[data-frame='flat'] #cursor"), /transition: none/);
  assert.match(rule("html[data-frame='flat'] #cursor::before"), /transition: none/);
  assert.doesNotMatch(rule("html[data-frame='flat'] .poster.selected"), /live-accent/);
});

test('les couleurs se préparent autour du choix, puis au début des rangées voisines, sans rien demander à internet', () => {
  const game = (n: number, extra?: Partial<Game>): Game => ({
    id: `g${n}`,
    store_id: 'steam',
    store_name: 'Steam',
    title: `Jeu ${n}`,
    hero_data_url: `/h${n}.jpg`,
    ...extra
  });
  const row: (Game | undefined)[] = [0, 1, 2, 3, 4].map((n) => game(n));
  row.push(undefined); // la carte « Tout voir » n'a pas de jeu
  const below = [game(3), ...Array.from({ length: 20 }, (_, i) => game(100 + i))];
  const above = [game(200, { hero_data_url: null, cover_data_url: '/c200.jpg' }), game(201, { hero_data_url: 'https://exemple.test/x.jpg' })];
  const list = imagesAhead(row, 2, [below, above]);
  assert.deepEqual(list.slice(0, 5), ['/h2.jpg', '/h1.jpg', '/h3.jpg', '/h0.jpg', '/h4.jpg']);
  assert.deepEqual(list.slice(5), [...[100, 101, 102, 103, 104, 105, 106].map((n) => `/h${n}.jpg`), '/c200.jpg']);
  assert.equal(imagesAhead(Array.from({ length: 500 }, (_, i) => game(i)), 250).length, 24, 'une grande bibliothèque reste légère');
});

test('un jeu voisin déjà préparé donne sa couleur dans l’instant ; un jeu survolé n’est pas lu ; les deux halos se relaient', async () => {
  const loaded: string[] = [];
  const read: string[] = [];
  const colors: Record<string, [number, number, number]> = {
    '/a.jpg': [220, 40, 40],
    '/b.jpg': [40, 200, 60],
    '/c.jpg': [40, 60, 220],
    '/d.jpg': [200, 180, 40]
  };
  let drawn = '';
  const proto = window.HTMLCanvasElement.prototype;
  const realContext = proto.getContext;
  const realUa = Object.getOwnPropertyDescriptor(window.navigator, 'userAgent');
  const { games, selectedIndex } = state;
  proto.getContext = (() => ({
    drawImage: (img: { url: string }) => read.push((drawn = img.url)),
    getImageData: () => ({ data: Array.from({ length: 256 }, () => [...colors[drawn], 255]).flat() })
  })) as never;
  try {
    state.games = Object.keys(colors).map((url, i) => ({
      ...games[i],
      id: `steam:c${i}`,
      title: `Couleur ${i}`,
      last_played_unix: 900 - i,
      cover_data_url: url
    }));
    showScreen('home', { fresh: true });
    (globalThis as Loose).Image = class {
      url = '';
      onload?: () => void;
      set src(url: string) {
        this.url = url;
        loaded.push(url);
        setTimeout(() => this.onload?.(), 1);
      }
    };
    Object.defineProperty(window.navigator, 'userAgent', { value: 'Mozilla/5.0 Chrome/130', configurable: true });
    const [a, b, c, d] = state.games;
    const accent = () => window.document.documentElement.style.getPropertyValue('--game-accent');
    const glow = () => $('.backdrop')!.style.getPropertyValue(`--glow-${$('.backdrop')!.dataset.glow}`);

    applyGameAmbilight(d); // survolé
    applyGameAmbilight(a);
    for (let i = 0; i < 30 && !read.length; i++) await wait(15);
    assert.deepEqual(read, ['/a.jpg'], 'l’image du jeu survolé n’est pas décodée pour rien');
    const red = accent();
    assert.match(red, /^#[0-9a-f]{6}$/);
    assert.equal(glow(), red);
    const first = $('.backdrop')!.dataset.glow;

    await wait(900);
    assert.deepEqual([...read].sort(), Object.keys(colors), 'toute la rangée est prête');
    loaded.length = 0;
    applyGameAmbilight(b);
    assert.notEqual(accent(), red, 'au prochain appui, la couleur est déjà là');
    assert.equal(glow(), accent());
    assert.notEqual($('.backdrop')!.dataset.glow, first, 'l’autre calque prend le relais');
    applyGameAmbilight(c);
    assert.equal($('.backdrop')!.dataset.glow, first);
    await wait(500);
    assert.deepEqual(loaded, [], 'aucune image relue');

    clearGameAmbilight();
    assert.equal($('.backdrop')!.dataset.glow, undefined);
    assert.equal(accent(), '');
  } finally {
    clearGameAmbilight();
    delete (globalThis as Loose).Image;
    proto.getContext = realContext;
    if (realUa) Object.defineProperty(window.navigator, 'userAgent', realUa);
    else delete (window.navigator as Loose).userAgent;
    state.games = games;
    state.selectedIndex = selectedIndex;
    showScreen('home', { fresh: true });
  }
  assert.deepEqual(errors, []);
});

test('la sortie audio est prête avant le premier son, et un vieux son en attente ne part pas en rafale', async () => {
  const usual = window.VesperSounds;
  const made: string[] = [];
  const started: number[] = [];
  let wake: (() => void) | null = null;
  const param = () => ({ value: 0, setValueAtTime() {}, linearRampToValueAtTime() {}, exponentialRampToValueAtTime() {}, setTargetAtTime() {} });
  const node = () => {
    const mine: Record<string, unknown> = { connect: (next: unknown) => next, disconnect() {}, start: () => started.push(1), stop() {} };
    for (const name of ['gain', 'frequency', 'Q', 'pan', 'threshold', 'ratio', 'attack', 'release']) mine[name] = param();
    return mine;
  };
  let lastContext: { state: string } | null = null;
  (globalThis as Loose).AudioContext = class {
    state = 'running';
    sampleRate = 100;
    currentTime = 0;
    constructor() {
      made.push('sortie');
      for (const kind of ['Convolver', 'DynamicsCompressor', 'Gain', 'BiquadFilter', 'Oscillator', 'BufferSource', 'StereoPanner']) {
        (this as Loose)[`create${kind}`] = node;
      }
      lastContext = this;
    }
    createBuffer(_sides: number, length: number) {
      made.push('matière');
      return { getChannelData: () => new Float32Array(length) };
    }
    resume() {
      return new Promise<void>((resolve) => {
        wake = resolve;
      });
    }
    suspend() {
      this.state = 'suspended';
    }
  };
  const realNow = Date.now;
  try {
    const tag = 'neuf';
    await import(`../src/js/sounds.js?${tag}`);
    const sounds = window.VesperSounds;
    assert.notEqual(sounds, usual);
    sounds.warm();
    assert.deepEqual(made, [], 'rien tant que la page est occupée');
    await wait(90);
    assert.equal(made[0], 'sortie');
    assert.ok(made.length < 3, 'une matière à la fois');
    await wait(400);
    assert.deepEqual(made, ['sortie', 'matière', 'matière']);
    assert.deepEqual(started, [], 'aucun son pendant la préparation');
    sounds.play('move');
    assert.equal(made.length, 3, 'le premier appui n’a plus rien à fabriquer');
    assert.ok(started.length > 0);

    // Sortie refusée tant que personne n'a rien touché
    lastContext!.state = 'suspended';
    started.length = 0;
    sounds.play('confirm');
    Date.now = () => realNow() + 5000;
    wake!();
    await wait(5);
    assert.deepEqual(started, [], 'cinq secondes après, il ne répond plus à rien');
    sounds.play('confirm');
    wake!();
    await wait(5);
    assert.ok(started.length > 0);
  } finally {
    Date.now = realNow;
    delete (globalThis as Loose).AudioContext;
    window.VesperSounds = usual;
  }
});
