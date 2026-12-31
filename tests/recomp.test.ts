// Les jeux recompilés d'un dossier surveillé entrent seuls dans la bibliothèque
import assert from 'node:assert/strict';
import { after, test } from 'node:test';
import { calls, replies, settle, state } from './helpers.js';
const { openLibraryModal, closeLibraryModal } = await import('../src/js/library.js');
const { getStoreFilters } = await import('../src/js/home.js');

after(() => setTimeout(() => process.exit(), 50));

const LAST = replies.get_bootstrap_state.library;
const KART = { id: 'recomp:mario-kart-world', store_id: 'recomp', store_name: 'Recomp', title: 'Mario Kart World', last_played_unix: 0 };
const library = (games: any, count: number) => ({ ...LAST, games, stores: [...LAST.stores, { id: 'recomp', name: 'Recomp', count }] });
const order = () => calls.map((c) => c.cmd).filter((c) => /watched_folder|look_for/.test(c));
const tab = () => getStoreFilters().find((f) => f.id === 'recomp');

test('ajouter puis retirer un dossier surveillé met la bibliothèque à jour', async () => {
  Object.assign(replies, {
    pick_watched_folder: 'A:\\Recomps',
    add_watched_folder: { watched_folders: ['A:\\Recomps'] },
    remove_watched_folder: { watched_folders: [] },
    scan_watched_folder: { folder: 'A:\\Recomps', candidates: [], truncated: false },
    look_for_games: library([...LAST.games, KART], 1)
  });
  openLibraryModal('folders');
  calls.length = 0;
  (document.getElementById('btnPickWatchedFolder') as HTMLButtonElement).click();
  await settle();
  // Cherchés avant l'analyse, qui sinon les proposerait en plus
  assert.deepEqual(order(), ['pick_watched_folder', 'add_watched_folder', 'look_for_games', 'scan_watched_folder']);
  assert.ok(state.games.some((g) => g.id === KART.id));
  assert.equal(tab()?.label, 'Recomp (1)');

  replies.look_for_games = library(LAST.games, 0);
  document.querySelector<HTMLElement>('[data-modal-action="remove-folder-0"]')!.click();
  await settle();
  assert.ok(!state.games.some((g) => g.id === KART.id));
  assert.equal(tab(), undefined, 'pas d’onglet vide');
  closeLibraryModal();
});
