// Un jeu sans jaquette nulle part : son icône à la place, et une seule invitation à choisir une image
import assert from 'node:assert/strict';
import { after, beforeEach, test } from 'node:test';
import { calls, emit, replies, settle, state, type Loose } from './helpers.js';
const { gameOfMessage, tellMissingCovers } = await import('../src/js/missing-covers.js');
const { applyLibrarySettingsUpdate } = await import('../src/js/library.js');
const { getNotifItems } = await import('../src/js/notif-page.js');
const { clearLog, readLog } = await import('../src/js/notif-log.js');
const { openSettings, closeSettings } = await import('../src/js/settings.js');
const { showScreen } = await import('../src/js/home.js');
const { getGameSettings } = await import('../src/js/settings-game.js');
const { prefs } = await import('../src/js/prefs.js');

after(() => setTimeout(() => process.exit(), 50));

const LAST = structuredClone(replies.get_bootstrap_state.library);
const ICON = 'http://vesper-art.localhost/a?v=1-r';
const unknown = (id: string, extra = {}) => ({ id, store_id: 'manual', store_name: 'Ajoutés', title: `Inconnu ${id}`, last_played_unix: 0, cover_missing: true, cover_data_url: ICON, ...extra });
const receive = (...games: Loose[]) => applyLibrarySettingsUpdate({ library: { ...LAST, games, arrivals: {} } as Loose });
const card = () => window.document.querySelector<HTMLElement>('#gameRail .poster')!;
const cards = () => [...window.document.querySelectorAll<HTMLElement>('#notifStack .ps-notif')];
const asked = () => calls.filter((c) => c.cmd === 'take_missing_covers').length;

document.hasFocus = () => true;
beforeEach(() => {
  calls.length = 0;
  clearLog();
  closeSettings();
  cards().forEach((c) => c.remove());
  Object.assign(state, { launching: null, arrange: null, batchMode: false, loading: 'ready' });
  prefs.shape = 'portrait';
  prefs.notify = 'all';
  showScreen('home', { fresh: true });
});

test('l’icône est montrée entière, avec le nom du jeu', () => {
  receive(unknown('manual:a'));
  assert.ok(card().querySelector('.poster-img.is-icon'));
  assert.match(card().querySelector('.poster-name')!.textContent!, /^Inconnu manual:a/);
  prefs.shape = 'square';
  receive(unknown('manual:a'));
  assert.ok(card().querySelector('.is-icon') && !card().querySelector('.is-cropped'));
  assert.ok(document.querySelector('.backdrop')!.classList.contains('from-icon'));
});

test('une vraie jaquette trouvée ensuite prend sa place', async () => {
  receive(unknown('manual:b'));
  emit('vesper://cover-ready', { game_id: 'manual:b', cover_data_url: 'http://vesper-art.localhost/b?v=1-r', cover_missing: false });
  assert.equal(state.games[0].cover_missing, false);
  receive(...state.games);
  assert.ok(card().querySelector('.poster-img') && !card().querySelector('.is-icon, .poster-name'));
  assert.ok(!document.querySelector('.backdrop')!.classList.contains('from-icon'));
});

test('sans icône, le moteur dit seulement qu’il n’y a rien : la carte garde son nom', () => {
  receive(unknown('emu-snes:c', { cover_missing: false, cover_data_url: null }));
  emit('vesper://cover-ready', { game_id: 'emu-snes:c', cover_data_url: null, cover_missing: true });
  assert.equal(state.games[0].cover_missing, true);
  receive(...state.games);
  assert.ok(card().classList.contains('is-fallback') && !card().querySelector('img'));
});

test('une notification, qui mène là où l’on choisit la jaquette de ce jeu', async () => {
  receive(unknown('manual:d'), unknown('manual:other', { cover_missing: false }));
  state.selectedIndex = 1;
  replies.take_missing_covers = ['manual:d'];
  assert.equal(await tellMissingCovers(), true);
  assert.equal(cards().length, 1);
  assert.equal(cards()[0].querySelector('.ps-notif-title')!.textContent, 'Image introuvable pour la jaquette');
  assert.match(cards()[0].querySelector('.ps-notif-body')!.textContent!, /Inconnu manual:d/);
  cards()[0].querySelector<HTMLButtonElement>('.ps-notif-action')!.click();
  assert.equal(state.settings.mode, 'game');
  assert.equal(state.settings.gameId, 'manual:d');
  assert.equal(getGameSettings(state.games[0])[state.settings.category].rows[state.settings.row].id, 'import-poster');
  closeSettings();

  // Elle reste dans l'historique, et y mène aussi
  const kept = getNotifItems(() => {}, () => {}).find((i) => i.label === 'Image introuvable pour la jaquette')!;
  kept.run!();
  assert.equal(state.settings.gameId, 'manual:d');
});

test('plusieurs jeux : un seul message, qui en nomme trois', async () => {
  const ids = ['manual:1', 'manual:2', 'manual:3', 'manual:4'];
  receive(...ids.map((id) => unknown(id)));
  replies.take_missing_covers = ids;
  await tellMissingCovers();
  assert.equal(cards().length, 1);
  assert.equal(cards()[0].querySelector('.ps-notif-title')!.textContent, '4 jaquettes introuvables');
  assert.match(cards()[0].querySelector('.ps-notif-body')!.textContent!, /^Inconnu manual:1, Inconnu manual:2, Inconnu manual:3… /);
  assert.ok(!cards()[0].querySelector('.ps-notif-action'));
  assert.equal(gameOfMessage(readLog().list[0].body), undefined);
});

test('déjà annoncé : rien. Le moteur le sait, même après un redémarrage', async () => {
  receive(unknown('manual:e'));
  replies.take_missing_covers = [];
  assert.equal(await tellMissingCovers(), true);
  assert.equal(cards().length, 0);
});

test('le message attend que les Réglages ou le jeu soient fermés', async () => {
  receive(unknown('manual:f'));
  replies.take_missing_covers = ['manual:f'];
  openSettings('global');
  assert.equal(await tellMissingCovers(), false);
  closeSettings();
  state.tvStatus.active_game_title = 'Jeu 1';
  assert.equal(await tellMissingCovers(), false);
  state.tvStatus.active_game_title = null;
  assert.equal(asked(), 0, 'pas annoncé, donc pas demandé au moteur');
  assert.equal(await tellMissingCovers(), true);
  assert.equal(cards().length, 1);
});

test('notifications coupées : rien à l’écran, mais gardé dans l’historique', async () => {
  prefs.notify = 'important';
  receive(unknown('manual:g'));
  replies.take_missing_covers = ['manual:g'];
  await tellMissingCovers();
  await settle();
  assert.equal(cards().length, 0);
  assert.equal(readLog().list[0].kind, 'picture');
});
