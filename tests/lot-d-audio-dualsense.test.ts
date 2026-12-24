// Lot D (audit n° 5) : magie DualSense (S1), Mode nuit progressif (M6), fondu bande-annonce/OST (S3), spatialisation stéréo (S4), ambiance feutrée (S5)
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { after, afterEach, beforeEach, test } from 'node:test';
import { calls, replies, state } from './helpers.js';

const js = (name: string) => import(`../src/js/${name}.js`);
const { refreshDualSenseLightbar, syncDualSenseLightbar } = await js('ambilight');
const { toggleNight } = await js('night');
const { stopBackdropVideo } = await js('home');
const { spatialPan } = await js('feedback');
const { checkAmbience, isAmbienceMuffled, syncAmbienceVeil } = await js('ambience');
const { prefs } = await js('prefs');
const { closeQuickMenu, openQuickMenu } = await js('quick-menu');
const { closeSettings, openSettings } = await js('settings');

after(() => setTimeout(() => process.exit(), 50));

const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));
const { hasFocus } = document;

beforeEach(() => {
  state.globalProfile.dualsense_effects = true;
  state.night = null;
  document.documentElement.classList.remove('night');
  state.padBattery = { percent: 80, charging: false } as never;
  state.players = [
    { id: 'owner', name: 'Joueur 1', color: '#4d96ff', avatar: null, theme: null },
    { id: 'p-2', name: 'Joueur 2', color: '#ff6b6b', avatar: null, theme: null }
  ];
  state.profile = { ...state.players[0] };
  state.quickMenu.volume = { percent: 60, muted: false };
  replies.pad_dualsense_lightbar = null;
  replies.get_volume = { percent: 60, muted: false };
  replies.change_volume = { percent: 30, muted: false };
});

afterEach(() => {
  closeQuickMenu();
  closeSettings();
  state.gameHub.open = false;
  state.filterDrawer.open = false;
  state.night = null;
  document.documentElement.classList.remove('night');
  document.hasFocus = hasFocus;
  prefs.ambience = false;
});

test('S1 : la barre DualSense transmet playerSlot (1..4) et muteLed selon le joueur et le son', async () => {
  const before = calls.length;
  syncDualSenseLightbar(200, 100, 50);
  await wait(160);
  const first = calls.slice(before).filter((c) => c.cmd === 'pad_dualsense_lightbar').at(-1);
  assert.ok(first, 'pad_dualsense_lightbar appelé');
  assert.equal(first.args.r, 200);
  assert.equal(first.args.g, 100);
  assert.equal(first.args.b, 50);
  assert.equal(first.args.playerSlot, 1);
  assert.equal(first.args.muteLed, 0);

  // Changement de joueur + coupure du son
  state.profile = { ...state.players[1] };
  state.quickMenu.volume = { percent: 60, muted: true };
  const mid = calls.length;
  refreshDualSenseLightbar();
  await wait(160);
  const second = calls.slice(mid).filter((c) => c.cmd === 'pad_dualsense_lightbar').at(-1);
  assert.ok(second, 'refreshDualSenseLightbar réémet');
  assert.equal(second.args.playerSlot, 2);
  assert.equal(second.args.muteLed, 1);
});

test('M6 : le Mode nuit tamise la barre DualSense, allume la LED mute et utilise un fondu CSS', async () => {
  syncDualSenseLightbar(200, 150, 100);
  await wait(160);
  state.padBattery = { percent: 10, charging: false } as never;

  const before = calls.length;
  await toggleNight();
  await wait(160);
  assert.ok(document.documentElement.classList.contains('night'));
  const call = calls.slice(before).filter((c) => c.cmd === 'pad_dualsense_lightbar').at(-1);
  assert.ok(call, 'Mode nuit met à jour la DualSense');
  assert.ok(call.args.r < 50 && call.args.g < 40 && call.args.b < 30, 'LED tamisée en mode nuit');
  assert.equal(call.args.lowBattery, false, 'pas de flash batterie vif la nuit');
  assert.equal(call.args.muteLed, 1, 'LED muet allumée en mode nuit');

  const css = readFileSync(new URL('../src/styles.css', import.meta.url), 'utf8');
  assert.match(css, /html::after\s*\{[\s\S]*?transition:\s*opacity\s+0\.8s/);
  assert.match(css, /html\.night::after\s*\{\s*opacity:\s*1;/);
});

test('S3 : stopBackdropVideo fond le son de la bande-annonce avant pause et ambience.ts utilise un lissage doux', async () => {
  const video = (document.getElementById('bgVideo') as HTMLVideoElement | null);
  assert.ok(video);
  let paused = false;
  let loaded = false;
  video.setAttribute('src', 'https://example.com/trailer.mp4');
  video.classList.add('active');
  video.muted = false;
  video.volume = 0.28;
  Object.defineProperty(video, 'paused', { configurable: true, get: () => paused });
  video.pause = () => {
    paused = true;
  };
  video.load = () => {
    loaded = true;
  };

  stopBackdropVideo();
  assert.ok(!video.classList.contains('active'), 'visuel retiré immédiatement');
  assert.equal(paused, false, 'ne coupe pas sèchement le son à t=0');
  await wait(240);
  assert.equal(paused, true, 'pause après le fondu de 180 ms');
  assert.equal(loaded, true);
  assert.equal(video.muted, true);
  assert.equal(video.getAttribute('src'), null);

  // Instantané : coupe tout de suite
  paused = false;
  video.setAttribute('src', 'https://example.com/trailer2.mp4');
  video.muted = false;
  video.volume = 0.28;
  stopBackdropVideo(true);
  assert.equal(paused, true);
  assert.equal(video.getAttribute('src'), null);

  const src = readFileSync(new URL('../src/js/ambience.ts', import.meta.url), 'utf8');
  assert.match(src, /progress \* progress \* \(3 - 2 \* progress\)/);
});

test('S4 : spatialPan suit la position horizontale réelle de la cible à l’écran', () => {
  const prevWidth = window.innerWidth;
  Object.defineProperty(window, 'innerWidth', { configurable: true, value: 1920 });
  try {
    const fakeEl = (left: any, width: number) => ({ getBoundingClientRect: () => ({ left, width }) });
    const leftPan = spatialPan(0, fakeEl(60, 120));
    const centerPan = spatialPan(0, fakeEl(900, 120));
    const rightPan = spatialPan(0, fakeEl(1740, 120));
    assert.ok(leftPan < -0.25 && leftPan >= -0.38, `attendu gauche négatif, reçu ${leftPan}`);
    assert.equal(centerPan, 0);
    assert.ok(rightPan > 0.25 && rightPan <= 0.38, `attendu droite positif, reçu ${rightPan}`);
    assert.equal(spatialPan(-0.3, fakeEl(0, 0)), -0.3, 'repli sur la direction quand rect.width === 0');
    assert.equal(spatialPan(0.2, null), 0.2);
  } finally {
    Object.defineProperty(window, 'innerWidth', { configurable: true, value: prevWidth });
  }
});

test('S5 : ouvrir un tiroir ou les Réglages feutre le filtre passe-bas de l’ambiance, puis le rouvre', async (t) => {
  const filters: any[] = [];
  const param = () => {
    const p: Record<string, any> = { value: 0, target: null, lastSet: null };
    p.setValueAtTime = (v: any) => ((p.lastSet = v), (p.value = v), p);
    p.setTargetAtTime = (v: any) => ((p.target = v), p);
    p.cancelScheduledValues = () => p;
    p.linearRampToValueAtTime = (v: any) => ((p.target = v), (p.value = v), p);
    return p;
  };
  globalThis.AudioContext = (class {
    [part: string]: any;
    constructor() {
      Object.assign(this, { currentTime: 0, sampleRate: 100, destination: {} });
      const node = () => ({ gain: param(), frequency: param(), Q: param(), pan: param(), start() {}, stop() {}, disconnect() {}, connect: (to: AudioNode) => to });
      for (const kind of ['Oscillator', 'StereoPanner', 'Convolver', 'BufferSource', 'DynamicsCompressor', 'Gain']) this[`create${kind}`] = node;
      this.createBiquadFilter = () => {
        const n = node();
        filters.push(n);
        return n;
      };
      this.createBuffer = (channels: number, length: number) => ({ getChannelData: () => new Float32Array(length) });
    }
    close() {
      return Promise.resolve();
    }
  }) as never;
  document.hasFocus = () => true;
  Object.assign(state.globalProfile, { setup_completed: true, menu_sounds: true });
  Object.assign(prefs, { ambience: true, ambience_volume: 50, sounds: 'auto' });
  t.mock.timers.enable({ apis: ['setTimeout', 'setInterval'] });
  try {
    assert.equal(isAmbienceMuffled(), false);
    checkAmbience();
    const veil = filters[0]; // le filtre veil est créé en premier
    assert.ok(veil, 'filtre veil créé');
    assert.equal(veil.frequency.value, 18000);

    openQuickMenu();
    assert.equal(isAmbienceMuffled(), true);
    assert.equal(veil.frequency.target, 460);

    closeQuickMenu();
    assert.equal(isAmbienceMuffled(), false);
    assert.equal(veil.frequency.target, 18000);

    openSettings('global');
    assert.equal(isAmbienceMuffled(), true);
    assert.equal(veil.frequency.target, 460);

    closeSettings();
    assert.equal(isAmbienceMuffled(), false);
    assert.equal(veil.frequency.target, 18000);

    state.gameHub.open = true;
    syncAmbienceVeil();
    assert.equal(veil.frequency.target, 460);
    state.gameHub.open = false;
    syncAmbienceVeil();
    assert.equal(veil.frequency.target, 18000);
  } finally {
    prefs.ambience = false;
    checkAmbience();
    t.mock.timers.reset();
    delete (globalThis as { AudioContext?: unknown }).AudioContext;
  }
});
