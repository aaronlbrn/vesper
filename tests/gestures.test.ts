// Choisir le geste d'un clip ou d'une capture : on le fait, Vesper le reconnaît, le garde ou dit pourquoi non
import assert from 'node:assert/strict';
import { after, afterEach, beforeEach, test } from 'node:test';
import type { PadState } from '../src/js/backend-types.js';
import { calls, emit, errors, press, replies, settle, state } from './helpers.js';

const { checkKeys, checkPad, keysWords, padWords, writeKeys } = await import('../src/js/clip-gesture.js');
const { closeGesture, openGesture, padRecorder } = await import('../src/js/gesture-recorder.js');
const { getGlobalSettings, getSettingsPages } = await import('../src/js/settings-global.js');
const { closeSetupWizard, openSetupWizard } = await import('../src/js/setup.js');
const { cursorTarget } = await import('../src/js/cursor.js');
const { openLayer } = await import('../src/js/tab-focus.js');

const $ = (sel: string) => document.querySelector<HTMLElement>(sel);
const BUTTONS = ['dpad_up', 'dpad_down', 'dpad_left', 'dpad_right', 'confirm', 'cancel', 'west', 'north', 'lb', 'rb', 'create', 'menu', 'guide', 'l3', 'r3'] as const;
const rest: PadState = {
  connected: true, brand: 'playstation', touchpad: false, mute: null, lx: 0, ly: 0, rx: 0, ry: 0, lt: 0, rt: 0,
  ...(Object.fromEntries(BUTTONS.map((b) => [b, false])) as Record<(typeof BUTTONS)[number], boolean>)
};
const pad = (now: Partial<PadState> = {}) => emit('vesper://pad-state', { ...rest, ...now });
const key = (init: KeyboardEventInit & { keyCode?: number }, type = 'keydown') => {
  const e = new window.KeyboardEvent(type, { bubbles: true, cancelable: true, ...init });
  window.dispatchEvent(e);
  return e;
};
const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));
const live = () => $('.gesture-live')!.textContent;
const note = () => $('.gesture-note')!.textContent!;
const labels = () => [...document.querySelectorAll('[data-gesture]')].map((b) => b.textContent);
const saved = () => calls.filter((c) => c.cmd === 'save_global_profile').at(-1)?.args.profile;
const rows = () => [...getGlobalSettings(), ...getSettingsPages()].flatMap((c) => c.rows);

beforeEach(() => {
  calls.length = 0;
  Object.assign(state.globalProfile, { clip_pad: 'twice:create', screenshot_pad: 'hold:create', clip_keys: 'Ctrl+Alt+C', screenshot_keys: '', global_hotkeys_enabled: true, button_style: 'auto' });
});
afterEach(() => {
  closeGesture();
  closeSetupWizard();
  delete replies.save_global_profile;
  assert.deepEqual(errors, []);
});
after(() => setTimeout(() => process.exit(), 50));

/** Joue des appuis : [durée en ms, boutons]. La fin de l'attente d'un deuxième appui est jouée aussi */
function record(...steps: [ms: number, down: Partial<PadState>][]) {
  const heard: string[] = [];
  let now = 0;
  let waiting: { at: number; run: () => void } | null = null;
  const recorder = padRecorder((gesture) => heard.push(gesture), ((run: () => void, ms: number) => ((waiting = { at: now + ms, run }), 0)) as never);
  recorder.hear(rest, now);
  for (const [ms, down] of [...steps, [1000, {}] as [number, Partial<PadState>]]) {
    recorder.hear({ ...rest, ...down }, now);
    now += ms;
    if (waiting && (waiting as { at: number }).at <= now) (waiting as { run: () => void }).run();
  }
  return heard;
}

test('le geste fait est le geste reconnu', () => {
  assert.deepEqual(record([120, { touchpad: true }]), ['tap:touchpad']);
  assert.deepEqual(record([120, { create: true }], [120, {}], [120, { create: true }]), ['twice:create']);
  assert.deepEqual(record([1000, { create: true }]), ['hold:create']);
  assert.deepEqual(record([600, { create: true }]), ['tap:create']);
  assert.deepEqual(record([40, { create: true }], [150, { create: true, rb: true }], [40, { rb: true }]), ['tap:create+rb']);
  assert.deepEqual(record([40, { l3: true }], [700, { l3: true, r3: true }]), ['hold:l3+r3']);
  assert.deepEqual(record([90, { lt: 0.8 }], [90, { lt: 0.4, menu: true }]), ['tap:menu+lt'], 'une gâchette à moitié relâchée est encore tenue');
  assert.deepEqual(record([90, { confirm: true }], [90, {}], [90, { cancel: true }]), ['tap:cancel'], 'deux boutons à la suite ne font pas deux appuis');
});

test('le bouton qui a ouvert l’écran ne compte pas', () => {
  const heard: string[] = [];
  const recorder = padRecorder((g) => heard.push(g), (() => 0) as never);
  recorder.hear({ ...rest, confirm: true }, 0);
  recorder.hear(rest, 200);
  assert.deepEqual([heard, recorder.pressed()], [[], []]);
  recorder.hear({ ...rest, confirm: true, create: true }, 300);
  assert.deepEqual(recorder.pressed(), ['create', 'confirm'], 'une fois relâché, si');
  recorder.hear({ ...rest, connected: false }, 400);
  recorder.hear(rest, 500);
  assert.deepEqual(heard, [], 'une manette qui s’éteint ne fait pas de geste');
});

test('ce qui est refusé, et ce qui est seulement dit', () => {
  const chosen = state.globalProfile;
  assert.deepEqual(checkPad('clip', 'tap:guide', chosen), { bad: 'gesture.bad_guide' });
  assert.deepEqual(checkPad('clip', 'hold:menu+lb+rb', chosen), { bad: 'gesture.bad_vesper' });
  assert.deepEqual(checkPad('clip', 'tap:menu+cancel', chosen), { bad: 'gesture.bad_vesper' });
  assert.deepEqual(checkPad('clip', 'hold:create', chosen), { bad: 'gesture.bad_same' });
  assert.deepEqual(checkPad('image', 'hold:create', chosen), {}, 'garder le même geste ne gêne personne');
  assert.deepEqual(checkPad('clip', 'tap:confirm', chosen), { warn: 'gesture.warn_game' });
  assert.deepEqual(checkPad('clip', 'tap:lt+rt', chosen), { warn: 'gesture.warn_game' });
  assert.deepEqual(checkPad('clip', 'tap:create+rb', chosen), {});
  assert.deepEqual(checkPad('clip', 'tap:create', chosen), { warn: 'gesture.warn_game' }, 'View ouvre la carte de beaucoup de jeux');
  const keys = (text: string, kind: 'clip' | 'image' = 'image') => checkKeys(kind, text, chosen);
  assert.deepEqual(keys('C'), { bad: 'gesture.bad_letter' });
  assert.deepEqual(keys('Shift+C'), { bad: 'gesture.bad_letter' });
  assert.deepEqual(keys('?'), { bad: 'gesture.bad_key' });
  assert.deepEqual(keys('Alt+F4'), { bad: 'gesture.bad_close' });
  assert.deepEqual(keys('Ctrl+Alt+T'), { bad: 'gesture.bad_vesper' });
  assert.deepEqual(keys('Ctrl+Alt+C'), { bad: 'gesture.bad_same' });
  assert.deepEqual(keys('F9'), { warn: 'gesture.warn_keys' });
  assert.deepEqual(keys('Ctrl+Shift+S'), {});
  assert.deepEqual(checkKeys('image', 'Ctrl+Shift+S', { ...chosen, global_hotkeys_enabled: false }), { warn: 'gesture.warn_off' });
});

test('une touche se lit de la même façon avec Maj, AltGr ou un autre clavier', () => {
  const read = (e: object) => writeKeys({ key: '', keyCode: 0, ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, ...e });
  assert.equal(read({ key: '€', keyCode: 69, ctrlKey: true, altKey: true }), 'Ctrl+Alt+E');
  assert.equal(read({ key: 'é', keyCode: 50, altKey: true }), 'Alt+2');
  assert.equal(read({ key: 'F12', keyCode: 123 }), 'F12');
  assert.equal(read({ key: 'Control', keyCode: 17, ctrlKey: true }), '');
  assert.match(read({ key: 's', keyCode: 83, metaKey: true }), /\?$/, 'la touche Windows est à Windows');
  assert.match(read({ key: 'Home', keyCode: 36, ctrlKey: true }), /\?$/);
  assert.equal(keysWords('Ctrl+Shift+S'), 'Ctrl + Maj + S');
  assert.equal(padWords('tap:confirm+dpad_up', 'playstation'), 'Croix + ↑');
  assert.equal(padWords('tap:create', 'nintendo'), 'Moins (−)');
  assert.equal(padWords('tap:lt+west+north', 'nintendo'), 'ZL + Y + X');
});

test('des réglages à la manette : le geste, puis Garder', async () => {
  const row = rows().find((r) => r.id === 'gesture_image')!;
  assert.match(row.text!, /gardé appuyé/);
  assert.equal(rows().some((r) => r.id === 'gesture_reset'), false);
  row.run!();
  assert.equal(openLayer(), $('#gestureScreen'));
  assert.deepEqual(calls.find((c) => c.cmd === 'pad_test')!.args, { on: true, gesture: true });
  pad();
  pad({ create: true });
  assert.equal(live(), 'Create');
  pad({ create: true, rb: true });
  assert.equal(live(), 'Create + R1');
  pad({ rb: true });
  assert.deepEqual(labels(), ['Garder', 'Recommencer', 'Annuler']);
  assert.equal(cursorTarget().el!.textContent, 'Garder', 'le cadre montre le choix');
  assert.deepEqual(calls.filter((c) => c.cmd === 'pad_test').at(-1)!.args, { on: false }, 'les boutons servent de nouveau');
  await press('confirm');
  await settle();
  assert.equal(state.gesture, null);
  assert.deepEqual([saved().screenshot_pad, saved().clip_pad], ['tap:create+rb', 'twice:create']);
  assert.ok(rows().some((r) => r.id === 'gesture_reset'));
  await rows().find((r) => r.id === 'gesture_reset')!.run!();
  assert.equal(saved().screenshot_pad, 'hold:create');
});

test('une manette Xbox : ses noms, et son bouton Partager qui se règle à part', async () => {
  const xbox = (now: Partial<PadState> = {}) => pad({ brand: 'xbox', touchpad: null, ...now });
  const before = state.clipStatus;
  state.clipStatus = { share_button: true } as never;
  openGesture('image', () => {});
  xbox();
  xbox({ create: true });
  assert.equal(live(), 'Affichage (View)');
  xbox({ create: true, rb: true, l3: true, rt: 1 });
  assert.equal(live(), 'Affichage (View) + LS + RB + RT');
  assert.match($('#gestureScreen')!.textContent!, /bouton Partager/);
  xbox();
  await press('confirm');
  await settle();
  assert.equal(saved().screenshot_pad, 'tap:create+l3+rb+rt');
  openGesture('image', () => {});
  pad();
  pad({ create: true });
  assert.doesNotMatch($('#gestureScreen')!.textContent!, /bouton Partager/, 'rien à en dire sur PlayStation');
  state.clipStatus = before;
});

test('un geste refusé dit pourquoi, et se refait', async () => {
  openGesture('clip', () => {});
  pad();
  pad({ guide: true });
  pad();
  await wait(400);
  assert.match(note(), /ouvre déjà le menu/);
  assert.deepEqual(labels(), ['Recommencer', 'Annuler']);
  await press('confirm');
  assert.equal(state.gesture!.found, null);
  pad();
  pad({ confirm: true });
  pad();
  await wait(400);
  assert.match(note(), /Beaucoup de jeux/);
  assert.deepEqual(labels(), ['Garder', 'Recommencer', 'Annuler'], 'prévenu, mais libre');
  await press('cancel');
  assert.equal(state.gesture, null);
  assert.equal(saved(), undefined);
});

test('au clavier : Ctrl se voit tout de suite, F11 ne change pas la fenêtre, Échap annule', async () => {
  openGesture('image', () => {});
  key({ key: 'Control', keyCode: 17, ctrlKey: true });
  assert.equal(live(), 'Ctrl');
  key({ key: 'Control', keyCode: 17 }, 'keyup');
  assert.equal(live(), '');
  assert.ok(key({ key: 'F11', keyCode: 122 }).defaultPrevented);
  assert.equal(live(), 'F11');
  assert.equal(calls.some((c) => /fullscreen/.test(c.cmd)), false);
  key({ key: 'Enter', keyCode: 13 });
  await settle();
  assert.equal(saved().screenshot_keys, 'F11');
  openGesture('image', () => {});
  key({ key: 'Escape', keyCode: 27 });
  assert.equal(state.gesture, null);
});

test('un raccourci que Vesper a déjà vient du moteur', () => {
  openGesture('image', () => {});
  emit('vesper://shortcut-tried', 'Ctrl+Alt+C');
  assert.match(note(), /autre action/);
  emit('vesper://shortcut-tried', 'Ctrl+Alt+T');
  assert.match(note(), /autre action/, 'le premier geste reste affiché');
});

test('si l’enregistrement échoue, l’ancien geste revient', async () => {
  replies.save_global_profile = () => {
    throw 'Disque plein';
  };
  openGesture('clip', () => {});
  key({ key: 'F8', keyCode: 119 });
  key({ key: 'Enter', keyCode: 13 });
  await settle();
  assert.equal(state.globalProfile.clip_keys, 'Ctrl+Alt+C');
  assert.deepEqual(errors.splice(0), ['save_global_profile : Disque plein']);
});

test('premier démarrage : les deux gestes sont montrés, et se changent sur place', async () => {
  Object.assign(state.globalProfile, { setup_completed: false, clips_enabled: false });
  openSetupWizard('capture');
  const body = () => $('#setupBody')!.textContent!;
  assert.match(body(), /Create deux fois · Ctrl \+ Alt \+ C/);
  assert.match(body(), /propose d’activer les clips/);
  await press('down', 'confirm');
  assert.equal(state.gesture!.kind, 'clip');
  pad();
  pad({ touchpad: true });
  pad();
  await wait(400);
  await press('confirm');
  await settle();
  assert.equal(state.setupStep, 'capture', 'on reste sur la question');
  assert.match(body(), /Pavé tactile · Ctrl \+ Alt \+ C/);
  await press('up', 'confirm');
  await settle();
  assert.equal(state.setupStep, 'artwork');
  state.globalProfile.setup_completed = true;
});
