// Le volume des effets sonores : menus, démarrage et succès, à part de la musique d'ambiance
import assert from 'node:assert/strict';
import { after, afterEach, beforeEach, test } from 'node:test';
import { press, settle, state } from './helpers.js';
const { ambienceFits } = await import('../src/js/ambience.js');
const { showDusk } = await import('../src/js/dusk.js');
const { prefs } = await import('../src/js/prefs.js');
const { closeSettings, openSettings } = await import('../src/js/settings.js');
const { setSoundsVolume } = await import('../src/js/sounds-volume.js');
const { applyTheme } = await import('../src/js/theme.js');

after(() => setTimeout(() => process.exit(), 50));

const { hasFocus } = document;
const { play } = window.VesperSounds;
let played: string[] = [];

async function pad(...actions: string[]) {
  await press(...actions);
  await settle();
}
const slider = () => document.querySelector<HTMLElement>('#settingsPicker [data-sounds-volume]')!;
const row = () => document.querySelector<HTMLElement>('.set-row.focused-row')!.textContent;

beforeEach(() => {
  state.globalProfile.menu_sounds = true;
  Object.assign(prefs, { sounds: 'auto', sounds_volume: 50, ambience: true, ambience_volume: 50, dusk: 'off' });
  applyTheme();
  played = [];
  window.VesperSounds.play = (name) => void played.push(name);
});

afterEach(() => {
  closeSettings();
  window.VesperSounds.play = play;
  document.hasFocus = hasFocus;
  prefs.ambience = false;
  state.globalProfile.menu_sounds = false;
  setSoundsVolume(50);
});

test('réglages : la barre se règle en direct, s’entend à chaque cran, et la ligne suit', async () => {
  openSettings('global', 'sounds_volume');
  assert.match(row(), /50\u00a0%/);
  await pad('confirm');
  played = [];
  await pad('right');
  assert.equal(prefs.sounds_volume, 55);
  assert.deepEqual(played, ['tick'], 'un seul son, au nouveau volume');
  await pad('right');
  assert.equal(slider().getAttribute('aria-valuenow'), '60');
  assert.equal(window.VesperSounds.volume, 1.2);
  assert.equal(JSON.parse(localStorage.getItem('vesper.prefs')!).sounds_volume, 60, 'gardé pour la prochaine fois');
  assert.equal(prefs.ambience_volume, 50, 'la musique garde le sien');
  await pad('cancel');
  assert.match(row(), /60\u00a0%/);
});

test('la barre reste entre 0 et 100, à la souris comme à la manette', async () => {
  openSettings('global', 'sounds_volume');
  await pad('confirm');
  const el = slider();
  el.setPointerCapture = () => {};
  el.querySelector<HTMLElement>('.level-track')!.getBoundingClientRect = () => ({ left: 100, width: 200 }) as never;
  const point = (type: string, clientX: number) => el.dispatchEvent(new window.MouseEvent(type, { bubbles: true, cancelable: true, clientX }));
  point('pointerdown', 150);
  assert.equal(prefs.sounds_volume, 25);
  point('pointermove', 900);
  assert.equal(prefs.sounds_volume, 100);
  point('pointermove', 0);
  point('pointerup', 0);
  await pad('left');
  assert.equal(prefs.sounds_volume, 0);
});

test('sons coupés : pas de volume à régler', () => {
  state.globalProfile.menu_sounds = false;
  openSettings('global', 'sounds_volume');
  assert.equal(state.settings.zone, 'categories');
});

test('à zéro, les effets se taisent et la musique d’ambiance continue', () => {
  document.hasFocus = () => true;
  setSoundsVolume(0);
  assert.equal(window.VesperSounds.volume, 0);
  assert.ok(ambienceFits());
});

test('le soir baisse les effets à partir du volume choisi', () => {
  setSoundsVolume(100);
  showDusk(1);
  assert.equal(window.VesperSounds.volume.toFixed(2), '0.90');
  setSoundsVolume(50);
  assert.equal(window.VesperSounds.volume.toFixed(2), '0.45', 'régler le volume le soir garde la baisse du soir');
  showDusk(0);
  assert.equal(window.VesperSounds.volume, 1);
});

test('le volume arrive jusqu’à la sortie ; à zéro, rien n’est joué, sauf un son au volume imposé', async () => {
  const usual = window.VesperSounds;
  const gains: { gain: { value: number } }[] = [];
  let started = 0;
  const param = () => ({ value: 0, setValueAtTime() {}, linearRampToValueAtTime() {}, exponentialRampToValueAtTime() {}, setTargetAtTime() {} });
  const node = () => {
    const mine: Record<string, unknown> = { connect: (next: unknown) => next, disconnect() {}, start: () => started++, stop() {} };
    for (const name of ['gain', 'frequency', 'Q', 'pan', 'threshold', 'ratio', 'attack', 'release']) mine[name] = param();
    return mine;
  };
  (globalThis as any).AudioContext = class {
    state = 'running';
    sampleRate = 100;
    currentTime = 0;
    constructor() {
      for (const kind of ['Convolver', 'DynamicsCompressor', 'BiquadFilter', 'Oscillator', 'BufferSource', 'StereoPanner']) (this as any)[`create${kind}`] = node;
    }
    createGain() {
      const made = node() as never;
      gains.push(made);
      return made;
    }
    createBuffer = (_sides: number, length: number) => ({ getChannelData: () => new Float32Array(length) });
    suspend() {}
  };
  try {
    const fresh = 'volume';
    await import(`../src/js/sounds.js?${fresh}`);
    const sounds = window.VesperSounds;
    assert.notEqual(sounds, usual);
    sounds.volume = 1.5;
    sounds.play('confirm');
    assert.equal(gains[1].gain.value, 1.5, 'la première est la sortie générale, la suivante le niveau du son');
    sounds.volume = 0;
    started = 0;
    sounds.play('back');
    assert.equal(started, 0);
    sounds.play('boot', { volume: 1 });
    assert.ok(started > 0, 'l’essai de la sortie audio s’entend toujours');
  } finally {
    delete (globalThis as any).AudioContext;
    window.VesperSounds = usual;
  }
});
