// Démarrage : version courte, sans son, sans focus, et rejoué depuis les Réglages
import assert from 'node:assert/strict';
import { after, afterEach, beforeEach, mock, test } from 'node:test';
import { calls, errors, press, replies, state } from './helpers.js';

const { afterBoot, endBoot, isBooting, previewBoot } = await import('../src/js/boot.js');
const { closeSettings, openSettings } = await import('../src/js/settings.js');
const { applyTheme } = await import('../src/js/theme.js');
const { setPref } = await import('../src/js/prefs.js');
const $ = (sel: string) => window.document.querySelector<HTMLElement>(sel);

const played: string[] = [];
const real = { ...window.VesperSounds };
let focused = true;
let hidden = false;
window.document.hasFocus = () => focused;
Object.defineProperty(window.document, 'hidden', { get: () => hidden, configurable: true });

after(() => setTimeout(() => process.exit(), 50));

beforeEach(() => {
  played.length = 0;
  focused = true;
  hidden = false;
  state.globalProfile.menu_sounds = true;
  applyTheme();
  window.VesperSounds.play = (name) => {
    played.push(name);
  };
  window.VesperSounds.hush = () => {
    played.push('silence');
  };
  window.VesperSounds.warm = () => {
    played.push('prépare');
  };
});

afterEach(() => {
  mock.timers.reset();
  endBoot(true);
  Object.assign(window.VesperSounds, real);
  delete window.__TAURI__!.window;
  setPref('boot', false);
  setPref('boot_style', 'full');
  setPref('boot_sound', true);
  setPref('motion', 'auto');
  assert.deepEqual(errors, []);
});

test('« Revoir le démarrage » rejoue le style choisi, et n’importe quel bouton le coupe sans rien faire d’autre', async () => {
  openSettings('global');
  const { category, row, zone } = state.settings;
  for (const [style, sound] of [['full', 'boot'], ['short', 'bootShort']] as const) {
    for (const button of ['confirm', 'cancel', 'down', 'guide']) {
      played.length = 0;
      setPref('boot_style', style);
      assert.equal(previewBoot(), true);
      assert.ok(isBooting());
      assert.equal($('#boot')!.dataset.length, style);
      assert.ok($('#boot')!.classList.contains('playing') && !$('#boot')!.classList.contains('leaving'));
      assert.deepEqual(played, [sound]);
      calls.length = 0;
      await press(button);
      assert.ok(!isBooting());
      assert.ok($('#boot')!.classList.contains('leaving'));
      assert.deepEqual(played, [sound, 'silence'], 'le bouton ne fait que couper, son compris');
      assert.deepEqual(calls.filter((c) => c.cmd === 'pad_haptic'), []);
    }
  }
  assert.ok(window.document.body.classList.contains('settings-open'));
  assert.deepEqual([state.settings.category, state.settings.row, state.settings.zone], [category, row, zone]);
  closeSettings();
  // Son effacement attend encore, sur la vraie horloge : l'horloge simulée des tests suivants ne saurait pas l'annuler
  previewBoot();
  endBoot(true);
});

test('rejoué jusqu’au bout, il s’efface seul et ne relance pas ce qui attendait le premier démarrage', () => {
  mock.timers.enable({ apis: ['setTimeout'] });
  let runs = 0;
  setPref('boot_style', 'short');
  previewBoot();
  assert.equal(previewBoot(), false, 'déjà en cours');
  afterBoot(() => runs++);
  mock.timers.tick(999);
  assert.ok(isBooting());
  mock.timers.tick(1);
  assert.ok(!isBooting());
  assert.equal(runs, 1);
  assert.ok(!$('.tv-stage')!.classList.contains('stage-arriving'), 'l’accueil ne se remet pas en scène derrière les Réglages');
  mock.timers.tick(400);
  assert.equal($('#boot'), null);

  previewBoot();
  endBoot();
  assert.equal(runs, 1);
  mock.timers.tick(5000);
  assert.equal($('#boot'), null);
  assert.ok(!played.includes('prépare'));
});

test('sans le son du démarrage, avec les sons coupés ou la nuit : rien ne se joue ; en animations réduites : rien à montrer', () => {
  setPref('boot_sound', false);
  previewBoot();
  endBoot(true);
  setPref('boot_sound', true);
  state.globalProfile.menu_sounds = false;
  applyTheme();
  previewBoot();
  endBoot(true);
  state.globalProfile.menu_sounds = true;
  applyTheme();
  state.night = { from: 50, to: 20 };
  previewBoot();
  endBoot(true);
  state.night = null;
  assert.deepEqual(played.filter((name) => name !== 'silence'), []);

  setPref('motion', 'reduced');
  assert.equal(previewBoot(), false);
  assert.ok(!isBooting());
  assert.equal($('#boot'), null);
});

/** Un démarrage tout neuf, comme à l'ouverture de Vesper */
async function freshBoot(name: string): Promise<typeof import('../src/js/boot.js')> {
  previewBoot(); // remet l'écran dans la page
  const node = $('#boot')!;
  endBoot(true);
  node.className = 'boot';
  window.document.body.prepend(node);
  played.length = 0;
  setPref('boot', true);
  mock.timers.enable({ apis: ['setTimeout'] });
  return import(`../src/js/boot.js?${name}`);
}

const soon = async () => {
  for (let i = 0; i < 6; i++) await Promise.resolve();
};

test('visible sans avoir le focus : après 1,5 s l’animation se joue quand même, sans son, puis l’accueil', async () => {
  focused = false;
  const boot = await freshBoot('sansfocus');
  boot.startBoot();
  await soon();
  mock.timers.tick(1499);
  await soon();
  assert.ok(!$('#boot')!.classList.contains('playing'));
  mock.timers.tick(1);
  await soon();
  assert.ok($('#boot')!.classList.contains('playing'));
  assert.deepEqual(played, []);
  boot.bootReady();
  mock.timers.tick(3000);
  assert.ok(!boot.isBooting());
  boot.endBoot(true);
});

test('lancé caché avec Windows : l’animation attend, puis se joue avec son dès que la fenêtre a le focus', async () => {
  focused = false;
  let shown = false;
  window.__TAURI__!.window = {
    getCurrentWindow: () => ({
      isFullscreen: async () => false,
      setFullscreen: async () => {},
      isVisible: async () => shown,
      isMinimized: async () => false
    })
  };
  const boot = await freshBoot('cache');
  boot.startBoot();
  await soon();
  for (let i = 0; i < 5; i++) {
    mock.timers.tick(60000);
    await soon();
    window.dispatchEvent(new window.Event('resize'));
  }
  assert.ok(boot.isBooting());
  assert.ok(!$('#boot')!.classList.contains('playing'));
  shown = true;
  focused = true;
  window.dispatchEvent(new window.Event('focus'));
  assert.ok($('#boot')!.classList.contains('playing'));
  assert.deepEqual(played.filter((name) => name !== 'prépare'), ['boot']);
  boot.endBoot(true);
  $('#boot')?.remove();
});

test('ouvert avec Windows : derrière l’écran d’attente, l’animation ne se joue pas ; elle commence quand il part', async () => {
  let uncover = () => {};
  replies.until_uncovered = () => new Promise<null>((done) => (uncover = () => done(null)));
  const boot = await freshBoot('couvert');
  boot.startBoot();
  boot.bootReady();
  await soon();
  mock.timers.tick(10000);
  window.dispatchEvent(new window.Event('focus'));
  await soon();
  assert.ok(boot.isBooting() && !$('#boot')!.classList.contains('playing'));
  uncover();
  await soon();
  assert.ok($('#boot')!.classList.contains('playing'));
  assert.deepEqual(played.filter((name) => name !== 'prépare'), ['boot']);
  replies.until_uncovered = null;
  boot.endBoot(true);
  $('#boot')?.remove();
});

test('les sons se préparent même sans animation de démarrage, mais jamais s’ils sont coupés', async () => {
  const boot = await freshBoot('sons');
  setPref('boot', false);
  boot.startBoot();
  assert.deepEqual(played, ['prépare']);
  assert.ok(!boot.isBooting());

  played.length = 0;
  state.globalProfile.menu_sounds = false;
  applyTheme();
  const tag = 'muets';
  const muted: typeof import('../src/js/boot.js') = await import(`../src/js/boot.js?${tag}`);
  previewBoot();
  endBoot(true);
  played.length = 0;
  window.document.body.prepend(Object.assign(window.document.createElement('div'), { id: 'boot' }));
  muted.startBoot();
  assert.deepEqual(played, []);
});
