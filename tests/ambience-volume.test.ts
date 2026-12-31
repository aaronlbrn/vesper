// Le volume de la musique d'ambiance : au premier démarrage et dans les Réglages
import assert from 'node:assert/strict';
import { after, afterEach, beforeEach, test } from 'node:test';
import { press, replies, settle, state } from './helpers.js';
const { ambienceFits, checkAmbience } = await import('../src/js/ambience.js');
const { prefs } = await import('../src/js/prefs.js');
const { closeSetupWizard, openSetupWizard } = await import('../src/js/setup.js');
const { closeSettings, openSettings } = await import('../src/js/settings.js');

after(() => setTimeout(() => process.exit(), 50));

async function pad(...actions: string[]) {
  await press(...actions);
  await settle();
}
const $ = (id: string) => document.getElementById(id);
const slider = (where: string) => $(where)!.querySelector<HTMLElement>('[data-ambience-volume]');
const { hasFocus } = document;

beforeEach(() => {
  Object.assign(state.globalProfile, { setup_completed: false, tour_completed: true, desktop_only: false, handheld_mode: false, menu_sounds: true });
  Object.assign(prefs, { ambience: true, ambience_volume: 50, sounds: 'auto' });
});

afterEach(() => {
  closeSetupWizard();
  closeSettings();
  document.hasFocus = hasFocus;
  prefs.ambience = false;
  state.globalProfile.menu_sounds = false;
  state.globalProfile.setup_completed = true;
});

async function reachSound() {
  const tv = { id: 'LG TV', name: 'LG TV', label: 'LG TV', is_active: true, current_width: 3840, current_height: 2160, current_hz: 60, resolutions: ['3840x2160'], refresh_rates: [60] };
  replies.refresh_hardware = { displays: [tv], audio_outputs: [], xinput_controllers: 1 };
  state.hardware.displays = [tv as never];
  openSetupWizard('tv');
  await settle();
  await pad('confirm');
  assert.equal(state.setupStep, 'sound');
}

test('premier démarrage : après le son, gauche et droite règlent la musique, puis on continue', async () => {
  await reachSound();
  await pad('confirm', 'confirm');
  assert.equal(state.setupStep, 'music');
  assert.equal(slider('setupBody')!.getAttribute('aria-valuenow'), '50');
  await pad('left', 'left', 'left');
  assert.equal(prefs.ambience_volume, 35);
  assert.equal(slider('setupBody')!.getAttribute('aria-valuenow'), '35');
  assert.match($('setupBody')!.textContent, /35\u00a0%/);
  await pad('right');
  assert.equal(prefs.ambience_volume, 40);
  assert.equal(JSON.parse(localStorage.getItem('vesper.prefs')!).ambience_volume, 40, 'gardé pour la prochaine fois');
  await pad('confirm');
  assert.equal(state.setupStep, 'capture');
  await pad('confirm');
  assert.equal(state.setupStep, 'artwork');
  await pad('left', 'confirm'); // « Plus tard »
  assert.equal(state.setupStep, 'power');
  await pad('cancel', 'cancel', 'cancel');
  assert.equal(state.setupStep, 'music', 'retour en arrière');
});

test('premier démarrage : sans musique à entendre, rien à régler', async () => {
  prefs.ambience = false;
  await reachSound();
  await pad('confirm', 'confirm');
  assert.equal(state.setupStep, 'capture');
  await pad('confirm');
  assert.equal(state.setupStep, 'artwork');
  await pad('left', 'confirm'); // « Plus tard »
  assert.equal(state.setupStep, 'power');
});

test('premier démarrage : sans télé non plus, la musique se règle, et le message de fin reste', async () => {
  openSetupWizard();
  await settle();
  await pad('down', 'confirm'); // « PC Bureau »
  await pad('confirm');
  assert.equal(state.setupStep, 'music');
  const toast = state.setupToast;
  assert.ok(toast);
  await pad('confirm');
  assert.equal(state.setupStep, 'capture');
  await pad('confirm');
  assert.equal(state.setupStep, 'artwork');
  await pad('left', 'confirm'); // « Plus tard »
  assert.equal(state.setupStep, 'power');
  assert.equal(state.setupToast, toast);
});

test('réglages : la barre s’ouvre, se règle en direct, et la ligne suit', async () => {
  state.globalProfile.setup_completed = true;
  openSettings('global', 'ambience_volume');
  const row = () => document.querySelector<HTMLElement>('.set-row.focused-row')!.textContent;
  assert.match(row(), /50\u00a0%/);
  await pad('confirm');
  await pad('right', 'right');
  assert.equal(prefs.ambience_volume, 60);
  assert.equal(slider('settingsPicker')!.getAttribute('aria-valuenow'), '60');
  await pad('cancel');
  assert.equal(state.settings.picker, null);
  assert.equal(state.settings.mode, 'global');
  assert.match(row(), /60\u00a0%/);

  await pad('confirm', 'left', 'confirm');
  assert.equal(state.settings.picker, null, '« Terminé » ferme aussi');
  assert.match(row(), /55\u00a0%/);

  closeSettings();
  prefs.ambience = false;
  openSettings('global', 'ambience_volume');
  assert.equal(state.settings.zone, 'categories', 'pas de volume pour une musique éteinte');
});

test('la barre reste entre 0 et 100, à la souris comme à la manette', async () => {
  state.globalProfile.setup_completed = true;
  openSettings('global', 'ambience_volume');
  await pad('confirm');
  const el = slider('settingsPicker');
  el!.setPointerCapture = () => {};
  el!.querySelector<HTMLElement>('.level-track')!.getBoundingClientRect = () => ({ left: 100, width: 200 }) as never;
  const point = (type: string, clientX: number) => el!.dispatchEvent(new window.MouseEvent(type, { bubbles: true, cancelable: true, clientX }));
  point('pointerdown', 150);
  assert.equal(prefs.ambience_volume, 25);
  point('pointermove', 900);
  assert.equal(prefs.ambience_volume, 100);
  point('pointermove', 0);
  assert.equal(prefs.ambience_volume, 0);
  point('pointerup', 0);
  point('pointermove', 200);
  assert.equal(prefs.ambience_volume, 0, 'relâchée, elle ne suit plus');
  await pad('left');
  assert.equal(prefs.ambience_volume, 0);
});

test('le volume change la musique qui joue ; à zéro, elle s’arrête', async (t) => {
  const opened: any[] = [];
  const param = () => {
    const p: Record<string, number | null> = { value: 0, target: null };
    for (const name of ['setValueAtTime', 'setTargetAtTime', 'cancelScheduledValues']) p[name] = (() => p) as never;
    p.linearRampToValueAtTime = ((value: any) => ((p.target = value), p)) as never;
    return p;
  };
  globalThis.AudioContext = (class {
    [part: string]: any;
    constructor() {
      Object.assign(this, { currentTime: 0, sampleRate: 100, gains: [], destination: {} });
      const node = () => ({ gain: param(), frequency: param(), Q: param(), pan: param(), start() {}, stop() {}, disconnect() {}, connect: (to: AudioNode) => to });
      for (const kind of ['BiquadFilter', 'Oscillator', 'StereoPanner', 'Convolver', 'BufferSource', 'DynamicsCompressor']) this[`create${kind}`] = node;
      this.createGain = () => {
        const n = node();
        this.gains.push(n);
        return n;
      };
      this.createBuffer = (_channels: number, length: number) => ({ getChannelData: () => new Float32Array(length) });
      opened.push(this);
    }
    close() {
      return Promise.resolve();
    }
  }) as never;
  document.hasFocus = () => true;
  state.globalProfile.setup_completed = true;
  const { setAmbienceVolume } = await import('../src/js/ambience-volume.js');
  t.mock.timers.enable({ apis: ['setTimeout', 'setInterval'] });
  try {
    checkAmbience();
    const level = () => opened[0].gains[0].gain.target; // la sortie générale est créée en premier
    const usual = level();
    assert.ok(usual > 0);
    setAmbienceVolume(100);
    assert.equal(level(), usual * 2);
    setAmbienceVolume(25);
    assert.equal(level(), usual / 2);
    assert.ok(ambienceFits());
    setAmbienceVolume(0);
    assert.equal(level(), 0);
    assert.ok(!ambienceFits());
    assert.equal(opened.length, 1);
  } finally {
    prefs.ambience = false;
    checkAmbience();
    t.mock.timers.reset();
    delete (globalThis as { AudioContext?: unknown }).AudioContext;
  }
});
