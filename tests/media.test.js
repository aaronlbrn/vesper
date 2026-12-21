import assert from 'node:assert/strict';
import { after, test } from 'node:test';
import { calls, emit, errors, press, replies, settle, state } from './helpers.js';

after(() => setTimeout(() => process.exit(), 50));

const { showScreen } = await import('../src/js/home.js');

const app = (id, name, control, extra) => ({
  id, name, control, tagline: '', accent: '#fff', url: `https://${id}`, default_url: `https://${id}`,
  configurable_url: false, installed: control === 'app', launch_kind: 'web', ...extra
});
const LIST = [
  app('youtube_tv', 'YouTube TV', 'remote'),
  app('plex', 'Plex', 'mouse', { configurable_url: true }),
  app('netflix', 'Netflix', 'mouse'),
  app('jellyfin', 'Jellyfin', 'app', { configurable_url: true })
];
replies.media_apps_list = LIST;
replies.launch_media_app = ({ appId }) => LIST.find((a) => a.id === appId).name;

const stage = () => document.getElementById('mediaStage');
const posters = () => [...stage().querySelectorAll('.poster')];
const chosen = () => stage().querySelector('.poster.selected .poster-name').textContent;
const backdrop = () => document.querySelector('.backdrop-img.active').getAttribute('src');
const called = (cmd) => calls.filter((c) => c.cmd === cmd);

test('l’onglet est dans l’en-tête, et L1 / R1 font le tour des écrans', async () => {
  assert.equal(document.querySelector('[data-screen="media"]').textContent, 'Multimédia');
  await press('lb');
  await settle();
  assert.equal(state.screen, 'media');
  assert.equal(stage().hidden, false);
  assert.equal(chosen(), 'YouTube TV');
  await press('lb');
  assert.equal(state.screen, 'library');
  showScreen('media');
  await press('rb');
  assert.equal(state.screen, 'home');
  assert.equal(stage().hidden, true);
});

test('Rond ramène aux jeux, au même endroit', async () => {
  await press('right');
  const { selectedIndex } = state;
  await press('lb', 'cancel');
  assert.equal(state.screen, 'home');
  assert.equal(state.selectedIndex, selectedIndex);
});

test('chaque application dit ce que fera la manette', async () => {
  showScreen('media');
  await settle();
  state.mediaApps.index = 0;
  showScreen('media');
  for (const label of [
    'Manette : télécommande',
    'Manette : souris',
    'Manette : souris',
    'Manette gérée par l’application'
  ]) {
    assert.ok(stage().querySelector('.hero-meta').textContent.includes(label), label);
    await press('right');
  }
});

test('passer d’une jaquette à l’autre sonne comme les jeux, et le bord aussi', async () => {
  state.mediaApps.index = 0;
  showScreen('media');
  const real = window.VesperSounds.play;
  const played = [];
  const { menu_sounds } = state.globalProfile;
  window.VesperSounds.play = (name) => played.push(name);
  state.globalProfile.menu_sounds = true;
  await press('right', 'left', 'left');
  window.VesperSounds.play = real;
  state.globalProfile.menu_sounds = menu_sounds;
  assert.deepEqual(played, ['move', 'move', 'limit']);
});

test('des jaquettes comme les jeux : une image chacune, gardée d’un déplacement à l’autre', async () => {
  state.mediaApps.index = 0;
  showScreen('media');
  assert.equal(posters().length, LIST.length);
  const images = posters().map((p) => p.querySelector('.poster-img').getAttribute('src'));
  assert.equal(new Set(images).size, LIST.length, 'chaque application a la sienne');
  const [first] = posters();
  await press('right');
  assert.equal(posters()[0], first, 'sans redessiner la rangée : l’agrandissement reste animé');
  assert.equal(stage().querySelectorAll('.poster.selected').length, 1);
  assert.equal(stage().querySelector('.hero-title').textContent.trim(), 'Plex');
});

test('le fond plein écran suit l’application choisie, puis rend sa place au jeu', async () => {
  state.mediaApps.index = 0;
  showScreen('media');
  await new Promise((r) => setTimeout(r, 300));
  const first = backdrop();
  assert.ok(first.startsWith('data:image/svg+xml'));
  await new Promise((r) => setTimeout(r, 300));
  await press('right');
  await new Promise((r) => setTimeout(r, 300));
  assert.notEqual(backdrop(), first);
  showScreen('library');
  showScreen('media');
  const { classList } = document.querySelector('.tv-stage');
  assert.equal(classList.contains('library-mode'), false);
  assert.equal(document.querySelector('.backdrop').classList.contains('dimmed'), false);
});

test('Croix ouvre l’application choisie', async () => {
  state.mediaApps.index = 0;
  showScreen('media');
  await press('confirm');
  await settle();
  assert.deepEqual(called('launch_media_app').at(-1).args, { appId: 'youtube_tv' });
  await press('right', 'right', 'confirm');
  await settle();
  assert.deepEqual(called('launch_media_app').at(-1).args, { appId: 'netflix' });
  assert.equal(called('launch_installed_game').length, 0);
});

test('au bout, le choix ne sort pas de la liste, et Haut mène à l’en-tête', async () => {
  state.mediaApps.index = 0;
  await press('up');
  assert.equal(state.zone, 'header');
  assert.ok(document.querySelector('[data-screen="media"]').classList.contains('nav-focus'));
  assert.ok(document.querySelector('.tv-stage').classList.contains('header-focus'));
  await press('down');
  assert.equal(state.zone, 'cards');
  assert.equal(chosen(), 'YouTube TV');
  await press('left', 'down');
  assert.equal(chosen(), 'YouTube TV');
  await press('right', 'right', 'right', 'right', 'right');
  assert.equal(chosen(), 'Jellyfin');
  await press('up');
  assert.equal(state.zone, 'header', 'une seule rangée : Haut sort toujours');
});

test('les boutons des jeux ne touchent pas au jeu resté derrière', async () => {
  const before = called('set_game_favorite').length;
  state.mediaApps.index = 0;
  showScreen('media');
  await press('west', 'north', 'create', 'lt', 'rt', 'scroll_down');
  assert.equal(called('set_game_favorite').length, before);
  assert.equal(state.settings.mode, null);
  assert.equal(state.gameHub.open, false);
  assert.equal(state.screen, 'media');
});

test('l’adresse du serveur se tape avec le clavier à l’écran', async () => {
  window.prompt = () => assert.fail('impossible à la manette');
  replies.save_media_app_url = ({ appId, url }) => LIST.map((a) => (a.id === appId ? { ...a, url } : a));
  showScreen('media');
  state.mediaApps.index = 0;
  await press('right', 'north');
  assert.equal(window.VesperKeyboard.isOpen(), true);
  const input = document.getElementById('mediaUrl');
  assert.equal(input.value, 'https://plex');
  input.value = 'http://192.168.1.20:32400';
  await press('menu');
  await settle();
  assert.deepEqual(called('save_media_app_url').at(-1).args, { appId: 'plex', url: 'http://192.168.1.20:32400' });
  assert.equal(document.getElementById('mediaUrl'), null);

  await press('north', 'cancel');
  assert.equal(window.VesperKeyboard.isOpen(), false);
  assert.equal(document.getElementById('mediaUrl'), null, 'Rond annule');
  assert.equal(called('save_media_app_url').length, 1);
  assert.equal(state.screen, 'media');
});

test('la télécommande n’est pas annoncée comme une souris', () => {
  emit('vesper://pointer', { active: true, profile: 'remote' });
  assert.equal(state.pointer, false);
  emit('vesper://pointer', { active: true, profile: 'media' });
  assert.equal(state.pointer, true);
  emit('vesper://pointer', { active: false, profile: 'standard' });
  assert.equal(state.pointer, false);
});

test('aucune erreur dans l’interface', () => assert.deepEqual(errors, []));

test('dans l’en-tête, l’aide nomme le bouton choisi, même réduit à une icône', async () => {
  showScreen('home');
  state.updates = [{ title: 'A' }, { title: 'B' }];
  const hint = () => document.getElementById('stageHints').textContent;
  await press('up');
  const names = new Set();
  for (let i = 0; i < 14; i++) {
    await press('right');
    const button = document.querySelector('#tvHeader .nav-focus');
    const name = button.getAttribute('aria-label') || button.textContent.trim();
    assert.ok(name, `${button.id} n’a pas de nom`);
    assert.ok(hint().includes(name), `« ${name} » absent de « ${hint()} »`);
    names.add(name);
  }
  for (const name of ['Rechercher', 'Ajouter', 'Mises à jour (2)', 'Réglages', 'Centre de contrôle']) {
    assert.ok(names.has(name), `${name} jamais atteint : ${[...names]}`);
  }
  assert.equal(document.getElementById('btnUpdates').textContent.trim(), '2');
  state.updates = [];
});

test('l’aide affiche le nom du profil tel quel, sans l’interpréter', async () => {
  showScreen('home');
  const { name } = state.profile;
  state.profile.name = '<b id="pirate">Alex</b>';
  await press('up');
  for (let i = 0; i < 14 && document.querySelector('#tvHeader .nav-focus').id !== 'btnProfile'; i++) await press('right');
  await press('left', 'right');
  assert.equal(document.getElementById('pirate'), null);
  assert.ok(document.getElementById('stageHints').textContent.includes('<b id="pirate">Alex</b>'));
  state.profile.name = name;
});

test('horloge et batteries restent hors de la zone de boutons qui défile', () => {
  for (const id of ['clock', 'padBattery', 'pcBattery', 'powerTimer']) {
    assert.equal(document.getElementById(id).closest('.tv-header-right'), null, id);
  }
});
