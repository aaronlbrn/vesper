// Au démarrage : les jeux de la dernière fois tout de suite, puis ce que la recherche a trouvé
import assert from 'node:assert/strict';
import { after, beforeEach, test } from 'node:test';
import { calls, chosen, errors, press, replies, settle, state } from './helpers.js';
const { startLibrary } = await import('../src/js/app.js');
const { closeSetupWizard } = await import('../src/js/setup.js');

after(() => setTimeout(() => process.exit(), 50));

const usual = replies.get_bootstrap_state;
const LAST = usual.library;
const NEW_GAME = { id: 'gog:20', store_id: 'gog', store_name: 'gog', title: 'Nouveau', last_played_unix: 900 };
const FOUND = { ...LAST, games: [NEW_GAME, ...LAST.games.filter((g: any) => g.id !== 'steam:7')] };
const asked = (cmd: string) => calls.filter((c) => c.cmd === cmd).length;

let finish: any;
beforeEach(() => {
  calls.length = 0;
  errors.length = 0;
  replies.get_bootstrap_state = { ...usual, library_is_last: true };
  replies.scanned_library = () => new Promise((resolve, reject) => (finish = { resolve, reject }));
});

test('les jeux de la dernière fois s’affichent sans attendre, les nouveaux arrivent sans déplacer le choix', async () => {
  startLibrary();
  await settle();
  assert.equal(state.loading, 'ready');
  assert.equal(state.games.length, LAST.games.length);
  await press('right', 'right');
  const before = chosen()!.dataset.id || chosen()!.textContent;
  assert.ok(before);

  finish.resolve(FOUND);
  await settle();
  assert.ok(state.games.some((g) => g.id === 'gog:20'));
  assert.ok(!state.games.some((g) => g.id === 'steam:7'), 'désinstallé depuis');
  assert.equal(chosen()!.dataset.id || chosen()!.textContent, before);
  assert.deepEqual(errors, []);
});

test('rien n’a changé depuis la dernière fois : l’écran n’est pas redessiné', async () => {
  startLibrary();
  await settle();
  const card = chosen();
  finish.resolve(structuredClone(LAST));
  await settle();
  assert.equal(chosen(), card);
});

test('la recherche échoue : les jeux de la dernière fois restent', async () => {
  startLibrary();
  await settle();
  finish.reject('illisible');
  await settle();
  assert.equal(state.games.length, LAST.games.length);
  assert.equal(state.loading, 'ready');
});

test('tout premier démarrage : l’assistant n’attend pas les jeux, et dit combien sont arrivés', async () => {
  replies.get_bootstrap_state = {
    ...usual,
    library_is_last: true,
    library: { games: [], stores: [] },
    settings: { ...usual.settings, global_profile: { ...usual.settings.global_profile, setup_completed: false } }
  };
  startLibrary();
  await settle();
  assert.equal(state.setupOpen, true);
  assert.equal(state.loading, 'loading', 'derrière lui, l’accueil dit qu’il cherche');
  finish.resolve(FOUND);
  await settle();
  assert.equal(state.loading, 'ready');
  assert.match(document.getElementById('setupBody')!.textContent, new RegExp(`${FOUND.games.length} jeux`));
  closeSetupWizard();
  state.globalProfile.setup_completed = true;
});

test('la recherche était déjà finie : rien de plus à demander', async () => {
  replies.get_bootstrap_state = { ...usual, library_is_last: false };
  startLibrary();
  await settle();
  assert.equal(asked('scanned_library'), 0);
});
