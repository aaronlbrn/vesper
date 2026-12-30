// Clips : le geste au choix, et raccourcir un clip à la manette
import assert from 'node:assert/strict';
import { after, afterEach, beforeEach, test } from 'node:test';
import { calls, errors, press, replies, settle, state } from './helpers.js';

const { closeViewer, getClipItems, openViewer } = await import('../src/js/clips.js');
const { getGlobalSettings, getSettingsPages } = await import('../src/js/settings-global.js');
const { translated } = await import('../src/js/notifications.js');
const { setUsingPad } = await import('../src/js/feedback.js');
const $ = (sel: string) => window.document.querySelector<HTMLElement>(sel);
const clip = { id: 'Jeu/a.mp4', game: 'Jeu', kind: 'video', path: 'http://clip/a.mp4', created: 1_700_000_000, duration_ms: 60_000, size: 9, thumb: null };
const rows = () => [...getGlobalSettings(), ...getSettingsPages()].flatMap((c) => c.rows);

/** jsdom ne lit pas de vidéo : une durée, une position, lecture et pause */
function video(duration = 60) {
  const el = $('#clipViewer video') as HTMLVideoElement;
  const at = { currentTime: 0, paused: true };
  Object.defineProperties(el, {
    duration: { value: duration, configurable: true },
    paused: { get: () => at.paused, configurable: true },
    currentTime: { get: () => at.currentTime, set: (v) => (at.currentTime = v), configurable: true }
  });
  el.play = async () => void (at.paused = false);
  el.pause = () => void (at.paused = true);
  return at;
}

after(() => setTimeout(() => process.exit(), 50));
beforeEach(() => {
  calls.length = 0;
  errors.length = 0;
  setUsingPad(true);
  state.clips = [{ ...clip }];
});
afterEach(() => {
  closeViewer();
  state.clips = null;
  state.clipStatus = null;
  for (const key of ['clip_pad', 'screenshot_pad', 'clip_keys', 'screenshot_keys'] as const) delete state.globalProfile[key];
});

test('le geste choisi est dit partout avec les bons boutons', () => {
  assert.match(getClipItems()[0].sub!, /deux fois/);
  assert.match(getClipItems()[1].sub!, /gardé appuyé/);
  Object.assign(state.globalProfile, { clip_pad: 'hold:create', screenshot_pad: 'tap:create+rb' });
  assert.match(getClipItems()[0].sub!, /gardé appuyé/);
  assert.match(getClipItems()[1].sub!, /(Create \+ R1|\(View\) \+ RB)/);
  state.globalProfile.clip_pad = 'hold:l3+r3';
  assert.match(getClipItems()[0].sub!, /(LS \+ RS|L3 \+ R3) gardés appuyés/);
  setUsingPad(false);
  assert.match(getClipItems()[0].sub!, /Ctrl \+ Alt \+ C/);
  assert.equal(getClipItems()[1].sub, 'Revient au jeu, puis prend l’image', 'aucune touche pour une capture');
  Object.assign(state.globalProfile, { clip_keys: 'Ctrl+Shift+S', screenshot_keys: 'F9' });
  assert.match(getClipItems()[0].sub!, /Ctrl \+ Maj \+ S/);
  assert.match(getClipItems()[1].sub!, /F9/);
  const said = (body: string, vars = {}) => (translated({ title: '', text: { title: 'clips.on_title', body, vars: { pad: 'playstation', ...vars } } } as never) as { body: string }).body;
  assert.equal(said('clips.on_pad'), 'Create deux fois : clip. Create gardé appuyé : capture');
  assert.equal(said('clips.on_pad', { clip: 'hold:l3+r3', image: 'tap:touchpad' }), 'L3 + R3 gardés appuyés : clip. Pavé tactile : capture');
  assert.equal(said('clips.off_kb', { keys: 'Alt+F8' }), 'Alt + F8 pour les activer');
});

test('le bouton Partager n’est proposé que si ce PC sait le lire', () => {
  assert.ok(rows().some((r) => r.id === 'gesture_clip'));
  assert.equal(rows().some((r) => r.id === 'clip_share_button'), false);
  state.clipStatus = { available: true, enabled: true, recording: false, buffered_seconds: 0, message: '', share_button: true };
  assert.ok(rows().some((r) => r.id === 'clip_share_button'));
});

test('raccourcir : début, fin, puis un nouveau clip ; le premier reste', async () => {
  openViewer(clip.id);
  const at = video();
  await press('menu');
  assert.match($('.clip-title')!.textContent!, /Gardé : 0:00 à 1:00/);
  await press('rt', 'rt');
  assert.equal(at.currentTime, 10);
  await press('lb', 'rt', 'right', 'rb');
  assert.match($('.clip-title')!.textContent!, /Gardé : 0:10 à 0:16/);
  assert.match($('.clip-progress i')!.getAttribute('style')!, /left: 16\.6.*width: 10%/);

  await press('north');
  assert.deepEqual([at.currentTime, at.paused], [10, false], 'la partie se regarde depuis son début');
  at.currentTime = 16.1;
  $('#clipViewer video')!.dispatchEvent(new window.Event('timeupdate'));
  assert.equal(at.paused, true, 'et s’arrête à sa fin');

  replies.clip_trim = { ...clip, id: 'Jeu/b.mp4', duration_ms: 6000 };
  await press('confirm');
  await settle();
  assert.deepEqual(calls.find((c) => c.cmd === 'clip_trim')!.args, { id: clip.id, startMs: 10_000, endMs: 16_000 });
  assert.deepEqual(state.clips!.map((c) => c.id), ['Jeu/b.mp4', clip.id]);
  assert.equal(state.viewer!.id, 'Jeu/b.mp4', 'le nouveau clip se regarde');
  assert.equal($('#clipViewer')!.classList.contains('trimming'), false);
});

test('raccourcir : jamais moins d’une seconde, et Retour ne change rien', async () => {
  openViewer(clip.id);
  const at = video();
  await press('menu');
  at.currentTime = 59.5;
  await press('lb');
  assert.match($('.clip-title')!.textContent!, /Gardé : 0:00 à 1:00/);
  await press('cancel');
  assert.ok(state.viewer && !state.viewer.trim, 'Retour ramène au clip, sans le fermer');
  assert.ok($('#clipViewer [data-clip-action="west"]'), 'ses actions sont revenues');
  assert.equal(calls.some((c) => c.cmd === 'clip_trim'), false);
});

test('raccourcir : un échec se dit, et la partie choisie n’est pas perdue', async () => {
  openViewer(clip.id);
  const at = video();
  await press('menu');
  at.currentTime = 20;
  await press('rb');
  replies.clip_trim = () => {
    throw 'Ce clip n’a pas pu être raccourci.';
  };
  await press('confirm');
  await settle();
  assert.deepEqual([state.viewer!.trim!.start, state.viewer!.trim!.end, state.viewer!.trim!.busy], [0, 20, false]);
});

test('une image, ou un clip d’une seconde, ne se raccourcit pas', async () => {
  state.clips = [{ ...clip, kind: 'image', id: 'Jeu/a.png', duration_ms: null }, { ...clip, duration_ms: 1200 }];
  openViewer('Jeu/a.png');
  assert.equal($('[data-clip-action="menu"]'), null);
  await press('menu');
  assert.equal(state.viewer!.trim, undefined);
  openViewer(clip.id);
  assert.equal(($('[data-clip-action="menu"]') as HTMLButtonElement).disabled, true);
});

test('aucune erreur dans l’interface', () => assert.deepEqual(errors, []));
