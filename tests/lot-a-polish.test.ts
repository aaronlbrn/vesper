// Lot A (audit n° 5) : zéro faux pli (double son favori, flash fond 16:9, switches, thèmes, Ambilight)
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { after, beforeEach, test } from 'node:test';
import { calls, errors, replies, settle, state, tap } from './helpers.js';

const js = (name: string) => import(`../src/js/${name}.js`);
const { showBackdrop, showScreen } = await js('home');
const { closeGameHub, openGameHub } = await js('game-hub');
const { activateSettingsRow, closeSettings, openSettings } = await js('settings');
const { applyTheme } = await js('theme');
const $ = (sel: string) => window.document.querySelector<HTMLElement>(sel);

after(() => setTimeout(() => process.exit(), 50));

beforeEach(() => {
  calls.length = 0;
  closeGameHub();
  closeSettings();
  showScreen('home', { fresh: true });
  state.globalProfile.menu_sounds = true;
  state.globalProfile.menu_vibrations = true;
  replies.set_game_favorite = ({ gameId, favorite }: { gameId: string; favorite: boolean }) => {
    const ids = state.favoriteGameIds.filter((id) => id !== gameId);
    if (favorite) ids.push(gameId);
    return { favorite_game_ids: ids };
  };
  replies.save_global_profile = () => null;
});

test('P1 : mettre un jeu en favori ne joue qu’un seul son (pas confirm + favoriteOn)', async () => {
  const played: any[] = [];
  const origPlay = window.VesperSounds.play;
  window.VesperSounds.play = (name) => played.push(name);
  try {
    // 1. À l’accueil avec □ / X (west)
    state.favoriteGameIds = [];
    tap('west');
    await settle();
    assert.deepEqual(played, ['favoriteOn']);
    assert.ok(calls.some((c) => c.cmd === 'pad_haptic' && c.args.kind === 'success'));

    // 2. Dans la Fiche du jeu en validant le bouton Favori (confirm)
    played.length = 0;
    calls.length = 0;
    openGameHub(state.games[0].id);
    tap('right'); // bouton Favori
    played.length = 0;
    calls.length = 0;
    tap('confirm');
    await settle();
    assert.deepEqual(played, ['favoriteOff'], 'aucun son confirm superposé');
    assert.ok(calls.some((c) => c.cmd === 'pad_haptic' && c.args.kind === 'back'));
  } finally {
    window.VesperSounds.play = origPlay;
    closeGameHub();
  }
  assert.deepEqual(errors, []);
});

test('P2 : le fond 16:9 attend decode() avant de masquer l’image précédente', async () => {
  const a = $('#bgA') as HTMLImageElement | null;
  const b = $('#bgB') as HTMLImageElement | null;
  showBackdrop('http://tauri.localhost/img/first.jpg');
  const activeBefore = a!.classList.contains('active') ? a : b;
  const nextSlot = activeBefore === a ? b : a;

  let resolveDecode!: () => void;
  const realUa = Object.getOwnPropertyDescriptor(window.navigator, 'userAgent');
  Object.defineProperty(window.navigator, 'userAgent', { value: 'Mozilla/5.0 Chrome/130', configurable: true });
  nextSlot!.decode = () => new Promise<void>((resolve) => (resolveDecode = resolve));
  try {
    showBackdrop('http://tauri.localhost/img/second.jpg');
    assert.equal(nextSlot!.getAttribute('src'), 'http://tauri.localhost/img/second.jpg');
    assert.ok(activeBefore!.classList.contains('active'), 'l’ancien fond reste affiché pendant le décodage');
    assert.ok(!nextSlot!.classList.contains('active'), 'le nouveau fond n’est pas encore basculé');

    resolveDecode();
    await Promise.resolve();
    await Promise.resolve();
    assert.ok(nextSlot!.classList.contains('active'), 'le nouveau fond passe actif une fois décodé');
    assert.ok(!activeBefore!.classList.contains('active'));
  } finally {
    delete (nextSlot as { decode?: unknown }).decode;
    if (realUa) Object.defineProperty(window.navigator, 'userAgent', realUa);
    else delete (window.navigator as { userAgent?: string }).userAgent;
  }
});

test('P3 : basculer un interrupteur dans les Réglages garde le même nœud DOM pour animer .switch', async () => {
  openSettings('global', null, 1); // Apparence (plusieurs toggles)
  const toggleBtn = [...window.document.querySelectorAll<HTMLElement>('#settingsRows .set-row[role="switch"]')][0];
  assert.ok(toggleBtn, 'au moins un interrupteur présent');
  const rowIdx = Number(toggleBtn.dataset.row);
  const before = toggleBtn.getAttribute('aria-checked');

  await activateSettingsRow(rowIdx);
  const afterBtn = window.document.querySelector<HTMLElement>(`#settingsRows .set-row[data-row="${rowIdx}"]`);
  assert.strictEqual(afterBtn, toggleBtn, 'le même élément DOM est conservé en place');
  assert.notEqual(afterBtn.getAttribute('aria-checked'), before);
  closeSettings();
  assert.deepEqual(errors, []);
});

test('P5 & P6 : thèmes partagés avec l’overlay, @property --live-accent et zéro bleu PS5 figé', () => {
  state.profile.theme = 'crepuscule';
  applyTheme();
  const saved = JSON.parse(localStorage.getItem('vesper.theme_vars')!);
  assert.equal(saved.accent, '#ffa27c');
  assert.equal(saved.accentRgb, '255 162 124');

  const css = readFileSync(new URL('../src/styles.css', import.meta.url), 'utf8');
  const notifCss = readFileSync(new URL('../src/notifications.css', import.meta.url), 'utf8');
  assert.match(css, /@property --live-accent/);
  assert.match(css, /\.switch\s*\{[^}]*transition:/);
  assert.match(css, /\.switch::after\s*\{[^}]*transition:/);
  for (const hex of ['#82beff', '#8cc4ff', '#2f88ff', '#9ad0ff', '#dbeeff']) {
    assert.ok(!css.includes(hex), `bleu codé en dur restant dans styles.css : ${hex}`);
  }
  assert.ok(!notifCss.includes('#4ea1ff'), 'bleu codé en dur restant dans notifications.css');
  state.profile.theme = 'nuit';
  applyTheme();
});
