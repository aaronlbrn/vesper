// Le premier démarrage sans manette : Vesper l'attend, aide à la relier, et n'oblige à rien
import assert from 'node:assert/strict';
import { after, beforeEach, test } from 'node:test';
import { calls, errors, press, replies, settle, state } from './helpers.js';
const { closeSetupWizard, openSetupWizard, setupAction } = await import('../src/js/setup.js');
const { dispatchControllerAction } = await import('../src/js/controller.js');

after(() => setTimeout(() => process.exit(), 50));

const body = () => document.getElementById('setupBody')!.textContent;
const button = (text: string) => [...document.querySelectorAll<HTMLButtonElement>('#setupBody button')].find((b) => b.textContent.includes(text));
const asked = (cmd: string) => calls.filter((c) => c.cmd === cmd);
const TV = { id: 'LG', name: 'LG TV', label: 'LG TV', is_active: true, current_width: 3840, current_height: 2160, current_hz: 60, resolutions: ['3840x2160'], refresh_rates: [60] };
const DUALSENSE = { address: 'AA:BB', name: 'DualSense', kind: 'gamepad', connected: false, paired: false };
const HEADSET = { address: 'CC:DD', name: 'Casque', kind: 'audio', connected: false, paired: false };

/** « Télé », déjà choisie, au clavier : aucune manette ne se fait connaître */
async function chooseTv() {
  openSetupWizard();
  setupAction('confirm');
  await settle();
}

beforeEach(async () => {
  closeSetupWizard();
  await settle();
  Object.assign(state.globalProfile, { setup_completed: false, tour_completed: true, desktop_only: false, handheld_mode: false });
  Object.assign(state.hardware, { displays: [TV], xinput_controllers: 0 });
  replies.refresh_hardware = { displays: [TV], audio_outputs: [], xinput_controllers: 0 };
  replies.bluetooth_scan = { available: true, devices: [] };
  replies.bluetooth_pair = 'Appareil appairé et connecté.';
  state.detectedPadBrand = null;
  calls.length = 0;
  errors.length = 0;
});

test('aucune manette connue : Vesper l’attend, et le premier appui ne fait que la présenter', async () => {
  await chooseTv();
  assert.match(body(), /Allumez votre manette/);
  dispatchControllerAction('confirm', 'playstation');
  await settle();
  assert.match(body(), /Cette télé est-elle la bonne/);
  assert.equal(asked('activate_tv_mode').length, 0, 'cet appui n’a rien choisi');
});

test('une manette qui se connecte sans appui suffit', async () => {
  await chooseTv();
  assert.equal(state.setupStep, 'pad');
  dispatchControllerAction('connected', 'xbox');
  assert.equal(state.setupStep, 'tv');
});

test('une manette déjà là, ou l’assistant refait plus tard : rien à attendre', async () => {
  state.hardware.xinput_controllers = 1;
  await chooseTv();
  assert.equal(state.setupStep, 'tv');
  closeSetupWizard();
  state.hardware.xinput_controllers = 0;
  state.globalProfile.setup_completed = true;
  await chooseTv();
  assert.equal(state.setupStep, 'tv');
});

test('sans manette, on continue au clavier', async () => {
  await chooseTv();
  setupAction('down');
  setupAction('confirm');
  await settle();
  assert.equal(state.setupStep, 'tv');
});

test('manette jamais reliée : Vesper la cherche, seules les manettes sont proposées, un clic la relie', async () => {
  let scans = 0;
  replies.bluetooth_scan = () => ({ available: true, devices: ++scans < 3 ? [HEADSET] : [HEADSET, DUALSENSE] });
  await chooseTv();
  button('pas encore reliée')!.click();
  await settle();
  await settle();
  assert.match(body(), /Create/, 'dit quels boutons maintenir');
  assert.equal(scans, 3, 'cherche encore tant qu’il n’y a rien, puis s’arrête');
  assert.ok(!button('Casque'));
  button('DualSense')!.click();
  await settle();
  assert.deepEqual(asked('bluetooth_pair')[0].args, { address: 'AA:BB' });
  dispatchControllerAction('connected', 'playstation');
  assert.equal(state.setupStep, 'tv');
  assert.deepEqual(errors, []);
});

test('une manette refuse de se relier : la recherche reprend', async () => {
  replies.bluetooth_scan = { available: true, devices: [DUALSENSE] };
  replies.bluetooth_pair = () => Promise.reject('refusé');
  await chooseTv();
  button('pas encore reliée')!.click();
  await settle();
  const before = asked('bluetooth_scan').length;
  button('DualSense')!.click();
  await settle();
  assert.ok(asked('bluetooth_scan').length > before);
  assert.equal(state.setupStep, 'pair');
});

test('sans Bluetooth, il reste le câble : la recherche ne tourne pas pour rien', async () => {
  replies.bluetooth_scan = { available: false, devices: [] };
  await chooseTv();
  button('pas encore reliée')!.click();
  await settle();
  assert.match(body(), /pas de Bluetooth/);
  assert.equal(asked('bluetooth_scan').length, 1);
});

test('la recherche s’arrête en quittant l’étape, et Windows peut prendre le relais', async () => {
  let found!: (reply: unknown) => void;
  replies.bluetooth_scan = () => new Promise((resolve) => (found = resolve));
  await chooseTv();
  button('pas encore reliée')!.click();
  await settle();
  button('Bluetooth de Windows')!.click();
  await settle();
  assert.equal(asked('open_bluetooth_settings').length, 1);
  await press('cancel'); // la touche Échap du clavier fait la même chose, mais une manette est maintenant là
  assert.equal(state.setupStep, 'tv');
  found({ available: true, devices: [] });
  await settle();
  assert.equal(asked('bluetooth_scan').length, 1);
});
