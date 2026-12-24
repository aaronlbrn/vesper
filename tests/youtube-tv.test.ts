import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import vm from 'node:vm';

// Le script ajouté à la page de YouTube TV (src-tauri/src/tv_page.rs), tel que l'app l'embarque
const source = readFileSync(new URL('../src-tauri/generated/youtube_tv.js', import.meta.url), 'utf8');

function page({ hostname = 'www.youtube.com', hdr = false } = {}) {
  const asked: any[] = [];
  // Comme Chrome : tout ce qui n'est pas le format ou le codec est ignoré
  const MediaSource = { isTypeSupported: (type: string) => asked.push(type) > 0 && /vp9|vp09|av01/.test(type) };
  vm.runInNewContext(source, { MediaSource, location: { hostname }, matchMedia: () => ({ matches: hdr }) });
  return { can: (type: string) => MediaSource.isTypeSupported(type), asked };
}
const VP9 = 'video/webm; codecs="vp9"';

test('une demande absurde est refusée : sinon YouTube ne croit plus rien et s’arrête à 720p', () => {
  const { can } = page();
  assert.equal(can(`${VP9}; framerate=9999`), false);
  assert.equal(can(`${VP9}; width=99999; height=99999`), false);
  assert.equal(can(`${VP9}; bitrate=2000000000`), false);
  assert.equal(can(`${VP9}; eotf=catavision`), false);
});

test('la 4K à 60 images par seconde est acceptée, si Chrome sait lire le codec', () => {
  const { can, asked } = page();
  assert.equal(can(`${VP9}; width=3840; height=2160; framerate=60; bitrate=26000000`), true);
  assert.equal(asked.at(-1), VP9, 'Chrome ne reçoit que ce qu’il comprend');
  assert.equal(can('video/mp4; codecs="inconnu"; framerate=60'), false);
});

test('le HDR n’est annoncé que sur un écran HDR', () => {
  const type = `${VP9}; eotf=smpte2084`;
  assert.equal(page().can(type), false);
  assert.equal(page({ hdr: true }).can(type), true);
  const codec = 'video/webm; codecs="vp09.02.51.10.01.09.16.09.00"';
  assert.equal(page().can(codec), false);
  assert.equal(page({ hdr: true }).can(codec), true);
});

test('les autres sites ne sont pas touchés', () => {
  assert.equal(page({ hostname: 'accounts.google.com' }).can(`${VP9}; framerate=9999`), true);
});
