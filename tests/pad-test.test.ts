// Réglages, Manette : le test des boutons et de la dérive des sticks. Et Réglages, Clips : le dossier choisi
import assert from 'node:assert/strict';
import { after, afterEach, beforeEach, test } from 'node:test';
import type { PadState } from '../src/js/backend-types.js';
import { calls, emit, errors, replies, settle, state, tap } from './helpers.js';

const { closePadTest, driftOf, openPadTest, readSticks, verdictOf } = await import('../src/js/pad-test.js');
const { setPref } = await import('../src/js/prefs.js');
const { getGlobalSettings, getSettingsPages } = await import('../src/js/settings-global.js');
const { closeSettings, openSettings } = await import('../src/js/settings.js');
const { closeQuickMenu, toggleQuickMenu } = await import('../src/js/quick-menu.js');
const { cursorTarget } = await import('../src/js/cursor.js');
const { openLayer } = await import('../src/js/tab-focus.js');

const $ = (sel: string) => document.querySelector<HTMLElement>(sel);
const has = (name: string, cls: string) => $(`#padTest [data-b="${name}"]`)!.classList.contains(cls);
const BUTTONS = ['dpad_up', 'dpad_down', 'dpad_left', 'dpad_right', 'confirm', 'cancel', 'west', 'north', 'lb', 'rb', 'create', 'menu', 'guide', 'l3', 'r3'] as const;
const rest: PadState = {
  connected: true, brand: 'xbox', touchpad: null, mute: null, lx: 0, ly: 0, rx: 0, ry: 0, lt: 0, rt: 0,
  ...(Object.fromEntries(BUTTONS.map((b) => [b, false])) as Record<(typeof BUTTONS)[number], boolean>)
};
const pad = (now: Partial<PadState> = {}) => emit('vesper://pad-state', { ...rest, ...now });
const count = () => $('#padTest .pt-count')!.textContent!.replace(/\s+/g, ' ').trim();
const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));
const same = (x: number, y: number, n = 40) => Array.from({ length: n }, () => ({ x, y }));

beforeEach(() => {
  calls.length = 0;
  state.pads = [];
  setPref('swap_confirm', false);
});

afterEach(() => {
  closePadTest();
  closeSettings();
  assert.deepEqual(errors, []);
});

after(() => setTimeout(() => process.exit(), 50));

test('la dérive se lit sur un stick lâché, jamais sur un stick qu’on pousse', () => {
  assert.equal(driftOf(same(0.03, 0.04, 10)), null, 'pas encore deux secondes');
  assert.equal(Math.round(driftOf(same(0.03, 0.04))! * 100), 5);
  assert.equal(driftOf([...same(0, 0, 39), { x: 0.9, y: 0 }]), null, 'il vient de bouger');
  assert.equal(driftOf(same(1, 0)), null, 'gardé à fond');
  assert.equal(driftOf(same(0.5, 0)), 0.5, 'coincé au milieu de sa course');
  assert.equal(driftOf(same(0, 0).map((_, i) => ({ x: 0.5 + (i % 2) * 0.05, y: 0 }))), null, 'un pouce tremble');
  assert.deepEqual([0, 0.08, 0.081, 0.2, 0.21, 0.6].map(verdictOf), ['fine', 'fine', 'slight', 'slight', 'strong', 'strong']);
});

test('la ligne des Réglages ouvre le test, devant tout le reste', async () => {
  openSettings('global', 'pad_test');
  const row = getGlobalSettings().flatMap((c) => c.rows).find((r) => r.id === 'pad_test')!;
  row.run!();
  await settle();
  assert.ok(state.padTest && $('#padTest')!.classList.contains('open'));
  assert.equal(openLayer(), $('#padTest'));
  assert.equal(cursorTarget().el, null);
  assert.deepEqual(calls.find((c) => c.cmd === 'pad_test')?.args, { on: true });
});

test('chaque bouton s’allume, puis reste coché', () => {
  openPadTest();
  // Le bouton qui a ouvert l'écran est encore enfoncé : il ne compte pas
  pad({ confirm: true });
  assert.ok(!has('confirm', 'on') && !has('confirm', 'seen'));
  assert.equal(count(), '0 / 19');
  pad();
  pad({ confirm: true });
  assert.ok(has('confirm', 'on') && has('confirm', 'seen'));
  pad();
  assert.ok(!has('confirm', 'on') && has('confirm', 'seen'));
  assert.equal(count(), '1 / 19');

  pad({ lt: 0.5 });
  assert.ok(has('lt', 'on') && !has('lt', 'seen'), 'la gâchette doit aller au bout');
  assert.equal($('#padTest [data-b="lt"]')!.style.getPropertyValue('--pull'), '0.5');
  pad({ lt: 1 });
  assert.ok(has('lt', 'seen'));

  for (const now of [{ lx: 1 }, { lx: -1 }, { ly: 1 }]) pad(now);
  assert.equal(count(), '2 / 19');
  pad({ ly: -1 });
  assert.equal(count(), '3 / 19', 'un stick compte quand il est allé dans les quatre sens');

  for (const b of BUTTONS) pad({ [b]: true });
  pad({ rt: 1 });
  for (const now of [{ rx: 1 }, { rx: -1 }, { ry: 1 }, { ry: -1 }]) pad(now);
  assert.ok($('#padTest')!.classList.contains('done'));
});

test('le pavé tactile et le micro n’apparaissent que si la manette les donne', () => {
  openPadTest();
  pad();
  assert.equal($('#padTest [data-b="touchpad"]'), null);
  pad({ brand: 'playstation', touchpad: false, mute: false });
  assert.ok($('#padTest [data-b="touchpad"]') && $('#padTest [data-b="mute"]'));
  assert.equal(count(), '0 / 21');
  pad({ brand: 'playstation', touchpad: true, mute: false });
  assert.ok(has('touchpad', 'seen'));
});

test('l’aide du bas suit la manette qui sert', () => {
  state.detectedPadBrand = 'playstation';
  state.globalProfile.button_style = 'auto';
  openPadTest();
  pad({ brand: 'playstation' });
  const drawn = () => $('#padTest .pt-hints [data-pad-btn]')!.innerHTML;
  const before = drawn();
  pad({ brand: 'xbox' });
  assert.notEqual(drawn(), before);
});

test('une manette Nintendo est dessinée comme elle est : A à droite, B en bas, X en haut', () => {
  state.globalProfile.button_style = 'auto';
  state.detectedPadBrand = 'nintendo';
  openPadTest();
  pad({ brand: 'nintendo' });
  const at = (name: string) => $(`#padTest [data-b="${name}"]`)!.style;
  const x = (name: string) => parseFloat(at(name).left);
  const y = (name: string) => parseFloat(at(name).top);
  assert.ok(x('confirm') > x('cancel') && y('confirm') < y('cancel'), 'A à droite, B en bas');
  assert.ok(x('west') < x('north') && y('north') < y('west'), 'Y à gauche, X en haut');
  const said = (name: string) => $(`#padTest [data-b="${name}"]`)!.textContent!.trim();
  assert.deepEqual(['lb', 'rb', 'lt', 'rt'].map(said), ['L', 'R', 'ZL', 'ZR']);

  // Même quand les réglages montrent toujours les icônes Xbox
  state.globalProfile.button_style = 'xbox';
  openPadTest();
  pad({ brand: 'nintendo' });
  assert.ok(x('confirm') > x('cancel'));
  assert.equal(said('lt'), 'ZL');
  state.globalProfile.button_style = 'auto';
});

test('un stick lâché donne sa dérive et ce qu’elle vaut', () => {
  openPadTest();
  pad({ lx: 0.12, ry: -0.01 });
  for (let i = 0; i < 40; i++) readSticks();
  assert.match($('#padTest [data-stick="l"] .pt-drift')!.textContent!, /12/);
  assert.equal($('#padTest [data-stick="l"]')!.dataset.verdict, 'slight');
  assert.equal($('#padTest [data-stick="r"]')!.dataset.verdict, 'fine');
  // En le poussant, la dernière mesure reste
  pad({ lx: 1 });
  readSticks();
  assert.equal($('#padTest [data-stick="l"]')!.dataset.verdict, 'slight');
});

test('un appui court sur Retour se teste ; gardé, il quitte. Échap et le Centre de contrôle quittent aussi', async () => {
  openPadTest();
  pad();
  pad({ cancel: true });
  await wait(100);
  pad();
  await wait(1300);
  assert.ok(state.padTest);
  pad({ cancel: true });
  await wait(1300);
  assert.ok(!state.padTest);
  assert.deepEqual(calls.filter((c) => c.cmd === 'pad_test').at(-1)?.args, { on: false });

  openPadTest();
  document.dispatchEvent(new window.KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
  assert.ok(!state.padTest);

  openPadTest();
  toggleQuickMenu();
  assert.ok(!state.padTest);
  closeQuickMenu();
});

test('Valider et Retour échangés : on quitte avec le bouton qui sert de Retour', async () => {
  setPref('swap_confirm', true);
  openPadTest();
  pad();
  pad({ cancel: true });
  await wait(1300);
  assert.ok(state.padTest);
  pad();
  pad({ confirm: true });
  await wait(1300);
  assert.ok(!state.padTest);
});

test('manette éteinte, ou plusieurs à la fois : c’est dit', () => {
  openPadTest();
  assert.notEqual($('#padTest .pt-note')!.textContent, '');
  pad();
  assert.equal($('#padTest .pt-note')!.textContent, '');
  pad({ connected: false, brand: 'xbox' });
  assert.notEqual($('#padTest .pt-note')!.textContent, '');
  state.pads = [{ id: 'a' }, { id: 'b' }] as never;
  pad();
  assert.notEqual($('#padTest .pt-note')!.textContent, '');
});

const clipsPage = () => getSettingsPages().find((p) => p.id === 'clips')!.rows;

test('le dossier des clips se choisit, et l’on revient à celui de départ', async () => {
  const videos = 'C:\\Users\\moi\\Videos\\Vesper';
  replies.clips_status = { available: true, share_button: false, message: '' };
  replies.clips_place = { folder: videos, chosen: false, missing: false, instead: videos };
  openSettings('global', 'clips_folder');
  await settle();
  const row = () => clipsPage().find((r) => r.id === 'clips_folder')!;
  assert.equal(row().text, videos);
  assert.ok(!clipsPage().some((r) => r.id === 'clips_folder_default'));

  replies.clips_choose_folder = null; // la fenêtre est refermée
  await row().run!();
  assert.equal(row().text, videos);

  replies.clips_choose_folder = { folder: 'E:\\Clips\\Vesper', chosen: true, missing: false, instead: videos };
  await row().run!();
  assert.equal(row().text, 'E:\\Clips\\Vesper');

  state.clipsPlace!.missing = true;
  assert.ok(String(row().hint).includes(videos), 'disque débranché : où vont les clips en attendant');

  replies.clips_default_folder = replies.clips_place;
  await clipsPage().find((r) => r.id === 'clips_folder_default')!.run!();
  assert.equal(row().text, videos);
  assert.ok(!clipsPage().some((r) => r.id === 'clips_folder_default'));
});

test('un dossier refusé laisse l’ancien et le dit', async () => {
  replies.clips_choose_folder = () => Promise.reject('refusé');
  openSettings('global', 'clips_folder');
  await settle();
  const before = state.clipsPlace!.folder;
  tap('confirm');
  await settle();
  assert.equal(state.clipsPlace!.folder, before);
  assert.match(document.querySelector('#toast, .toast, #notifStack')?.textContent ?? '', /refusé/);
  errors.length = 0; // l'erreur est aussi dans le journal
});

test('batterie faible : l’image de la manette, à côté du texte', async () => {
  const { refreshBattery } = await import('../src/js/controller-help.js');
  const { existsSync } = await import('node:fs');
  const image = () => [...document.querySelectorAll('.ps-notif-battery .ps-notif-thumb img')].at(-1)?.getAttribute('src');
  const low = { percent: 10, charging: false, rough: false };
  const full = { ...low, percent: 80 };
  const read = async (used: typeof low, other: typeof low) => {
    replies.pad_battery = used;
    replies.pad_levels = [{ id: 'a', name: 'Manette 1', battery: used }, { id: 'b', name: 'Manette 2', battery: other }];
    await refreshBattery();
  };
  await read(full, full);
  await read(low, full);
  assert.equal(document.querySelector('.ps-notif-battery .ps-notif-title')?.textContent, 'Batterie de la manette faible');
  assert.ok(image() && existsSync(`src/${image()}`));

  document.querySelectorAll('.ps-notif').forEach((card) => card.remove());
  await read(full, full);
  await read(full, { ...low, percent: 9 });
  assert.ok(image(), 'l’autre manette aussi');

  // La carte du Centre de contrôle a la sienne, et la perd une fois la manette rechargée
  await read(low, full);
  toggleQuickMenu();
  const card = () => [...document.querySelectorAll<HTMLElement>('.quick-card')].find((c) => c.textContent!.includes('Batterie de la manette faible'));
  const art = card()!.style.getPropertyValue('--card-art').match(/url\("\/(.+)"\)/)?.[1];
  assert.ok(art && existsSync(`src/${art}`));
  closeQuickMenu();
  await read(full, full);

  // Le moteur, par-dessus un jeu, montre la même
  const { readFileSync } = await import('node:fs');
  assert.ok(readFileSync('src-tauri/src/overlay.rs', 'utf8').includes(image()!));
});
