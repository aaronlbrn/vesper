// Lot B (audit n° 5) : tactilité, curseur vivant, enfoncement 0 ms, arrivée après boot, sons calibrés
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { after, beforeEach, test } from 'node:test';
import { calls, dispatchControllerAction, errors, replies, settle, state, tap } from './helpers.js';

const js = (name: string) => import(`../src/js/${name}.js`);
const { showScreen } = await js('home');
const { openGameHub, closeGameHub } = await js('game-hub');
const { showNotification, sliderPitch } = await js('feedback');
const { changeVolume } = await js('sound');
const { setScreenBrightness } = await js('handheld');
const { sayGoodNight, goodNightAction } = await js('good-night');
const { setPref } = await js('prefs');
const $ = (sel: string) => window.document.querySelector<HTMLElement>(sel);

after(() => setTimeout(() => process.exit(), 50));

beforeEach(() => {
  calls.length = 0;
  closeGameHub();
  showScreen('home', { fresh: true });
  state.globalProfile.menu_sounds = true;
  state.globalProfile.menu_vibrations = true;
  state.night = null;
  setPref('motion', 'full');
  setPref('sounds', 'auto');
});

test('S2 : toutes les nouvelles recettes sonores existent et les curseurs montent en hauteur', async () => {
  for (const name of ['press', 'tick', 'key', 'backspace', 'goodNight', 'padConnect', 'padDisconnect']) {
    assert.ok(window.VesperSounds.names.includes(name), `recette manquante : ${name}`);
  }
  assert.ok(sliderPitch(0) < sliderPitch(50));
  assert.ok(sliderPitch(50) < sliderPitch(100));

  const played: any[] = [];
  const orig = window.VesperSounds.play;
  window.VesperSounds.play = (name, how) => played.push([name, how]);
  try {
    replies.change_volume = () => ({ percent: 40, muted: false });
    await changeVolume('change_volume', { delta: 5 });
    assert.equal(played.at(-1)[0], 'tick');
    assert.ok(Math.abs(played.at(-1)[1].pitch - sliderPitch(40)) < 1e-6);

    await new Promise((r) => setTimeout(r, 65));
    await setScreenBrightness(85);
    assert.equal(played.at(-1)[0], 'tick');
    assert.ok(Math.abs(played.at(-1)[1].pitch - sliderPitch(85)) < 1e-6);
  } finally {
    window.VesperSounds.play = orig;
  }
});

test('S2 : le clavier à l’écran joue key / backspace / tab au lieu du gros accord confirm', () => {
  const played: any[] = [];
  const orig = window.VesperSounds.play;
  window.VesperSounds.play = (name) => played.push(name);
  try {
    window.VesperKeyboard.open({ value: '' });
    tap('confirm'); // caractère
    assert.equal(played.at(-1), 'key');
    tap('west'); // effacer
    assert.equal(played.at(-1), 'backspace');
    tap('north'); // espace
    assert.equal(played.at(-1), 'key');
    tap('lb'); // majuscules
    assert.equal(played.at(-1), 'tab');
    tap('menu'); // valider
    assert.equal(played.at(-1), 'confirm');
  } finally {
    window.VesperKeyboard.close();
    window.VesperSounds.play = orig;
  }
});

test('S2 : Bonne nuit joue goodNight et les notifs manette jouent padConnect / padDisconnect', async () => {
  const played: any[] = [];
  const orig = window.VesperSounds.play;
  window.VesperSounds.play = (name) => played.push(name);
  try {
    showNotification({ kind: 'pad', title: 'Manette connectée', sound: 'padConnect' });
    assert.equal(played.at(-1), 'padConnect');
    showNotification({ kind: 'pad', title: 'Manette déconnectée', sound: 'padDisconnect' });
    assert.equal(played.at(-1), 'padDisconnect');

    let slept = false;
    sayGoodNight(() => {
      slept = true;
    });
    setPref('motion', 'reduced');
    goodNightAction('confirm');
    await settle();
    assert.ok(slept);
    assert.ok(played.includes('goodNight'));
  } finally {
    window.VesperSounds.play = orig;
    setPref('motion', 'full');
  }
});

test('M1, M2 & M3 : enfoncement 0 ms sur maintien, soulèvement en rangement, et pulsePress à la validation', () => {
  const played: any[] = [];
  const orig = window.VesperSounds.play;
  window.VesperSounds.play = (name) => played.push(name);
  try {
    // M3 : dès l’appui sur ✕ / A à l’accueil, .is-holding + micro-clic press
    dispatchControllerAction('confirm', 'xbox');
    assert.ok($('#gameRail .poster.selected')!.classList.contains('is-holding'));
    assert.ok($('#cursor')!.classList.contains('holding'));
    assert.equal(played.at(-1), 'press');
    dispatchControllerAction('right', 'xbox'); // annule le maintien
    assert.ok(!$('#gameRail .poster.selected')!.classList.contains('is-holding'));

    // M1 & M2 : validation dans la Fiche déclenche .pressing sur #cursor et .is-pressed sur la cible
    openGameHub(state.games[0].id);
    tap('right');
    tap('right'); // bouton Statut (ouvre le picker sans lancer)
    tap('confirm');
    assert.ok($('#cursor')!.classList.contains('pressing'));
    closeGameHub();
  } finally {
    window.VesperSounds.play = orig;
  }
  assert.deepEqual(errors, []);
});

test('M1, M2, M3 & C6 : styles tactiles, respiration curseur et chorégraphie d’arrivée présents dans le CSS', () => {
  const css = readFileSync(new URL('../src/styles.css', import.meta.url), 'utf8');
  const kbCss = readFileSync(new URL('../src/keyboard.css', import.meta.url), 'utf8');
  assert.match(css, /@keyframes cursor-breathe/);
  assert.match(css, /\.cursor\.pressing::before/);
  assert.match(css, /:is\(:active,\s*\.is-pressed\)/);
  assert.match(css, /\.poster\.selected:is\(:active,\s*\.is-pressed,\s*\.is-holding\)/);
  assert.match(css, /\.arranging \.poster\.selected\s*\{[^}]*scale\(1\.18\)/);
  assert.match(css, /\.tv-stage\.stage-arriving \.game-rail \.poster/);
  assert.match(kbCss, /\.vk-key\.vk-pressed/);
});
