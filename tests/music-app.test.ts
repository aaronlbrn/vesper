// Application de musique : on choisit parmi celles du PC, et c'est elle qui s'ouvre
import assert from 'node:assert/strict';
import { after, beforeEach, test } from 'node:test';
import { calls, dispatchControllerAction, errors, replies, settle, state } from './helpers.js';

after(() => setTimeout(() => process.exit(), 50));

const { applePlayerHtml, chosenMusicApp, getMusicItems, getMusicSettings, refreshMusic, runApplePlayerAction } = await import('../src/js/music.js');
const { closeSettings, openSettings } = await import('../src/js/settings.js');

const SPOTIFY = { id: 'spotify', name: 'Spotify' };
const APPLE = { id: 'apple_music', name: 'Apple Music' };
const DEEZER = { id: 'deezer', name: 'Deezer' };
const pad = async (...actions: string[]) => {
  for (const action of actions) dispatchControllerAction(action);
  await settle();
};
const music = (apps: { id: string; name: string }[]) => ({
  installed: apps.length > 0, spotify_installed: apps.includes(SPOTIFY), apps, searching_apps: false, now: null, volume: null
});
const opened = () => calls.filter((c) => c.cmd === 'music_open').map((c) => c.args);
const button = () => {
  const el = document.createElement('div');
  el.innerHTML = applePlayerHtml();
  return el.querySelector('[data-player-action="open"]')?.textContent;
};

async function have(...apps: { id: string; name: string }[]) {
  replies.music_state = replies.music_open = music(apps);
  await refreshMusic();
}

beforeEach(async () => {
  closeSettings();
  replies.spotify_account = { client_id: null, connected: false, name: null, error: null };
  state.globalProfile.music_app = '';
  state.usingPad = false;
  await have(SPOTIFY, APPLE, DEEZER);
  calls.length = 0;
  errors.length = 0;
});

test('sans choix : Spotify, sinon la première trouvée ; une application désinstallée ne reste pas choisie', async () => {
  assert.equal(button(), 'Ouvrir Spotify');
  await have(APPLE, DEEZER);
  assert.equal(button(), 'Ouvrir Apple Music');
  state.globalProfile.music_app = 'deezer';
  assert.equal(button(), 'Ouvrir Deezer');
  await have(APPLE);
  assert.equal(chosenMusicApp()!.id, 'apple_music');
});

test('aucune application : ni bouton, ni onglet pour choisir, ni icône Musique', async () => {
  await have();
  assert.equal(button(), undefined);
  assert.equal(getMusicSettings().length, 3);
  assert.ok(!getMusicItems().some((i) => i.label.startsWith('Ouvrir')));
  assert.equal((document.getElementById('btnMusic') as HTMLButtonElement).hidden, true);
});

test('Windows cherche encore : l’icône vient toute seule, et rien ne s’ouvre à la place de l’application choisie', async () => {
  state.globalProfile.music_app = 'deezer';
  replies.music_state = { ...music([SPOTIFY]), searching_apps: true };
  await refreshMusic();
  assert.equal(button(), undefined);
  replies.music_state = music([SPOTIFY, DEEZER]);
  await new Promise((resolve) => setTimeout(resolve, 1700));
  assert.equal(button(), 'Ouvrir Deezer');
  const asked = calls.length;
  await new Promise((resolve) => setTimeout(resolve, 1700));
  assert.equal(calls.length, asked, 'plus rien à demander une fois la liste complète');
});

test('l’icône Musique apparaît sans Spotify', async () => {
  await have(DEEZER);
  assert.equal((document.getElementById('btnMusic') as HTMLButtonElement).hidden, false);
});

test('Spotify s’ouvre derrière, les autres devant avec la manette en souris', async () => {
  state.usingPad = true;
  runApplePlayerAction('open');
  await settle();
  state.globalProfile.music_app = 'deezer';
  runApplePlayerAction('open');
  await settle();
  state.usingPad = false;
  runApplePlayerAction('open');
  await settle();
  assert.deepEqual(opened(), [
    { appId: 'spotify', withPad: false },
    { appId: 'deezer', withPad: true },
    { appId: 'deezer', withPad: false }
  ]);
});

test('menu rapide : il reste ouvert pour Spotify et laisse la place aux autres', () => {
  const item = () => getMusicItems().find((i) => i.label.startsWith('Ouvrir'))!;
  assert.deepEqual([item().label, item().keepOpen], ['Ouvrir Spotify', true]);
  state.globalProfile.music_app = 'apple_music';
  assert.deepEqual([item().label, item().keepOpen], ['Ouvrir Apple Music', false]);
});

test('à la manette : choisir Deezer dans l’écran Musique l’enregistre et change le bouton', async () => {
  openSettings('music', null, 2);
  await settle();
  state.settings.zone = 'rows';
  await pad('confirm');
  assert.equal(state.settings.picker!.index, 0);
  await pad('down', 'down', 'confirm');
  await settle();
  const saved = calls.filter((c) => c.cmd === 'save_global_profile');
  assert.equal(saved.length, 1);
  assert.equal(saved[0].args.profile.music_app, 'deezer');
  assert.ok(!calls.some((c) => c.cmd === 'save_game_tv_override'));
  assert.match(document.getElementById('settingsRows')!.textContent!, /Deezer/);
  assert.equal(button(), 'Ouvrir Deezer');
});

test('un nom d’application ne devient jamais du HTML', async () => {
  await have({ id: 'deezer', name: '<img src=x>' });
  assert.equal(button(), 'Ouvrir <img src=x>');
});
