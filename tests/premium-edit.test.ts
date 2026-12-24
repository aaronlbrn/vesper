// Édition premium (audit n° 6) : aide des boutons fixe, image de fond qui suit la main, ours endormi, surtitres
import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { after, test } from 'node:test';
import { errors, settle, state } from './helpers.js';

const { renderStage, showScreen } = await import('../src/js/home.js');
const { renderArrange } = await import('../src/js/arrange.js');
const $ = (sel: string) => window.document.querySelector<HTMLElement>(sel);
const css = readFileSync(new URL('../src/styles.css', import.meta.url), 'utf8');

after(() => setTimeout(() => process.exit(), 50));

test('l’aide des boutons reste au même endroit d’un écran à l’autre', () => {
  assert.match(css, /--legend-bottom:/);
  assert.match(css, /--screen-x:/);
  assert.ok(css.split('var(--legend-bottom)').length > 5, 'les écrans partagent la même hauteur');
});

test('les surtitres du Centre de contrôle ne crient plus, dans aucune langue', async () => {
  const dir = new URL('../src/locales/', import.meta.url);
  for (const file of readdirSync(dir).filter((f) => /^[a-z]{2}\.ts$/.test(f))) {
    const source = readFileSync(new URL(file, dir), 'utf8');
    for (const [, text] of source.matchAll(/"quick\.card\.\w+_eyebrow": "([^"]*)"/g)) {
      const letters = text.replace(/\{\w+\}/g, '');
      assert.ok(letters.length < 4 || letters !== letters.toUpperCase() || letters === letters.toLowerCase(), `${file} : ${text}`);
    }
  }
});

test('bibliothèque vide : l’ours dort, avec le même dessin que le logo', async () => {
  const games = state.games;
  try {
    showScreen('home', { fresh: true });
    state.games = [];
    renderStage();
    await settle();
    assert.ok($('#vesperBear'), 'le dessin du logo est réutilisable');
    assert.equal($('.empty-bear use')?.getAttribute('href'), '#vesperBear');
  } finally {
    state.games = games;
    renderStage();
    await settle();
  }
  assert.deepEqual(errors, []);
});

// Un gros logo se décode en 50 ms : sans cela, toute l'image de la télé attend après lui
test('le logo d’un jeu ne retient jamais l’affichage', () => {
  assert.equal($('#heroLogo')!.getAttribute('decoding'), 'async');
  for (const file of ['game-hub', 'launch']) {
    const source = readFileSync(new URL(`../src/js/${file}.ts`, import.meta.url), 'utf8');
    for (const [tag] of source.matchAll(/<img class="[\w-]*logo"[^`]*/g)) assert.match(tag, /decoding="async"/, file);
  }
});

test('au repos, rien ne redessine la télé : le halo s’arrête, la roue cachée ne tourne pas', async () => {
  const ring = $('#cursor')!;
  ring.innerHTML = '<i class="cursor-glow"></i><button class="arrange-arrow"></button>';
  ring.dataset.arrows = 'des flèches d’avant';
  renderArrange();
  assert.ok(ring.querySelector('.cursor-glow'), 'quitter le mode Ranger garde le halo');
  assert.equal(ring.querySelector('.arrange-arrow'), null, 'et retire les flèches');
  const breathe = css.match(/animation: cursor-breathe [^;]*;/g);
  assert.equal(breathe?.length, 1);
  assert.doesNotMatch(breathe![0], /infinite/);
  assert.match(css, /@keyframes cursor-breathe \{\s*from \{\s*opacity: 0;\s*\}\s*to \{\s*opacity: 1;/);
  assert.match(css, /\.busy-overlay:not\(\.visible\) \.busy-spinner \{\s*animation: none;/);
});
