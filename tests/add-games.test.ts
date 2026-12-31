// La fenêtre « Ajouter des jeux » : un jeu, des dossiers, les jeux masqués
import assert from 'node:assert/strict';
import { after, beforeEach, test } from 'node:test';
import { calls, errors, replies, settle, state } from './helpers.js';
const { applyWatchedCandidates, closeLibraryModal, libraryModalAction, openAddGame, openLibraryModal } = await import('../src/js/library.js');

after(() => setTimeout(() => process.exit(), 50));

const $ = (id: string) => document.getElementById(id);
const last = (cmd: string) => calls.filter((c) => c.cmd === cmd).at(-1)?.args;
const DIR = 'D:\\Jeux';
const cand = (title: string, size_bytes = 1_200_000_000) => ({ title, exe_path: `${DIR}\\${title}\\${title}.exe`, install_dir: null, size_bytes });
const found = (...titles: string[]) => ({ count: titles.length, candidates: titles.map((title) => cand(title)), truncated: false });
const body = () => $('libraryModalBody')!;
const focused = () => {
  const all = body().querySelectorAll<HTMLElement>('.focused-row');
  assert.equal(all.length, 1, 'un seul choix à la fois');
  return all[0].dataset.modalAction;
};
const move = (...actions: string[]) => actions.map((action) => (libraryModalAction(action), focused()));
const click = (action: string) => body().querySelector<HTMLElement>(`[data-modal-action="${action}"]`)!.click();
const input = (id: string) => $(id) as HTMLInputElement | null;
const submit = () => $('btnSubmitManualForm') as HTMLButtonElement;
const tab = (id: string) => body().querySelector<HTMLElement>(`[data-lib-tab="${id}"]`)!;

beforeEach(() => {
  closeLibraryModal();
  state.held = null as never;
  state.watchedFolders = [];
  state.watchedCandidates = found();
  state.manualGames = [];
  calls.length = 0;
});

test('un jeu : choisir le fichier remplit le nom, il ne reste qu’à ajouter', async () => {
  openAddGame();
  assert.equal(focused(), 'pick-exe');
  assert.ok(submit().disabled, 'rien à ajouter encore');
  assert.equal(input('manualTitleInput'), null);
  replies.pick_game_file = { path: `${DIR}\\Celeste\\Celeste.exe`, suggested_title: 'Celeste', suggested_arguments: null, suggested_working_dir: null };
  libraryModalAction('confirm');
  await settle();
  assert.match($('btnPickGameFile')!.textContent!, /Celeste\.exe\s*D:\\Jeux\\Celeste/);
  assert.equal(input('manualTitleInput')!.value, 'Celeste');
  assert.equal(input('manualArgsInput'), null, 'les options restent repliées');
  assert.equal(focused(), 'submit');
  replies.add_manual_game = { library: { games: state.games, stores: state.stores }, settings: {} };
  libraryModalAction('confirm');
  await settle();
  assert.deepEqual(last('add_manual_game').input, {
    title: 'Celeste', exe_path: `${DIR}\\Celeste\\Celeste.exe`, arguments: null, working_dir: null, cover_path: null, install_dir: null
  });
  assert.equal(state.libraryModal.open, false);
});

test('choisir un autre fichier remplace aussi un chemin tapé, et garde le nom', async () => {
  openLibraryModal('form');
  click('more');
  const exe = input('manualExeInput')!;
  exe.value = 'D:\\a.exe';
  exe.dispatchEvent(new window.Event('input', { bubbles: true }));
  assert.equal(input('manualExeInput'), exe, 'le champ n’est pas redessiné pendant la saisie');
  assert.equal(submit().disabled, false);
  input('manualTitleInput')!.value = 'Mon jeu';
  replies.pick_game_file = { path: 'D:\\b.lnk', suggested_title: 'B', suggested_arguments: '-x', suggested_working_dir: null };
  click('pick-exe');
  await settle();
  assert.equal(input('manualExeInput')!.value, 'D:\\b.lnk');
  assert.equal(input('manualTitleInput')!.value, 'Mon jeu');
  assert.equal(input('manualArgsInput')!.value, '-x');
});

test('modifier un jeu : les options remplies sont visibles, et rien n’en reste ensuite', () => {
  state.manualGames = [{ id: 'manual:1', title: 'Celeste', exe_path: 'D:\\Celeste.exe', arguments: '-windowed' }] as never;
  openLibraryModal('form', 'manual:1');
  assert.equal(input('manualArgsInput')!.value, '-windowed');
  libraryModalAction('rb');
  libraryModalAction('lb');
  assert.equal(input('manualArgsInput'), null);
  assert.equal(state.libraryModal.editingId, null);
  assert.ok(submit().disabled);
});

test('la jaquette choisie s’affiche, et s’efface', async () => {
  openLibraryModal('form');
  click('more');
  replies.pick_cover_image = 'D:\\Images\\celeste.png';
  click('pick-cover');
  await settle();
  assert.match(body().querySelector('.add-cover')!.textContent!, /celeste\.png/);
  click('clear-cover');
  assert.equal(state.libraryModal.form.coverPath, '');
  assert.equal(focused(), 'pick-cover');
});

test('les jeux trouvés viennent en premier, déjà cochés, même en arrivant par R1', () => {
  state.watchedFolders = [DIR];
  state.watchedCandidates = found('Celeste', 'Hades', 'Tunic');
  openLibraryModal('form');
  assert.match(tab('folders').textContent!, /3/);
  libraryModalAction('rb');
  assert.equal(focused(), 'add-selected');
  assert.match($('btnAddSelectedCandidates')!.textContent!, /Ajouter 3 jeux/);
  const text = body().querySelector('.add-mid')!.textContent!;
  assert.ok(text.indexOf('Tunic') < text.indexOf('Dossiers surveillés'));
  assert.match(text, /1,2 Go/);
});

test('décocher, tout cocher : le bouton compte, et ne propose rien sans choix', () => {
  state.watchedFolders = [DIR];
  state.watchedCandidates = found('Celeste', 'Hades');
  openAddGame();
  const button = () => $('btnAddSelectedCandidates') as HTMLButtonElement;
  click('cand-0');
  assert.match(button().textContent!, /Ajouter 1 jeu$/);
  assert.equal(focused(), 'cand-0');
  click('tick-all');
  assert.match(button().textContent!, /2 jeux/);
  click('tick-all');
  assert.ok(button().disabled);
  assert.equal(focused(), 'tick-all');
});

test('n’ajoute que les jeux cochés, les autres restent proposés', async () => {
  state.watchedFolders = [DIR];
  state.watchedCandidates = found('Celeste', 'Hades');
  openAddGame();
  click('cand-1');
  replies.add_manual_games_batch = { library: { games: state.games, stores: state.stores }, settings: { watched_folders: [DIR] } };
  click('add-selected');
  await settle();
  assert.deepEqual(last('add_manual_games_batch').inputs.map((i: { title: string }) => i.title), ['Celeste']);
  assert.match(body().textContent!, /1 jeu trouvé/);
  assert.match(tab('folders').textContent!, /1/);
});

test('une trouvaille en arrière-plan ne touche ni au choix ni aux cases', () => {
  state.watchedFolders = [DIR];
  state.watchedCandidates = found('Celeste', 'Hades');
  openAddGame();
  click('cand-0');
  applyWatchedCandidates(found('Celeste', 'Hades', 'Tunic') as never);
  assert.equal(focused(), 'cand-0');
  assert.deepEqual([...body().querySelectorAll('[role=checkbox]')].map((el) => el.getAttribute('aria-checked')), ['false', 'true', 'true']);
});

test('analyser un dossier : tout est coché ; rien trouvé, le choix revient sur le bouton', async () => {
  state.watchedFolders = ['C:\\Autre', DIR];
  openLibraryModal('folders');
  assert.match(body().textContent!, /Rien de nouveau/);
  replies.scan_watched_folder = { folder: DIR, candidates: [], truncated: false };
  click('scan-folder-1');
  assert.match(body().textContent!, /Analyse en cours/);
  await settle();
  assert.equal(last('scan_watched_folder').folder, DIR);
  assert.equal(focused(), 'scan-folder-1');
  replies.scan_watched_folder = { folder: DIR, candidates: [cand('Celeste')], truncated: false };
  click('scan-folder-1');
  await settle();
  assert.equal(focused(), 'add-selected');
  assert.match($('btnAddSelectedCandidates')!.textContent!, /Ajouter 1 jeu$/);
});

test('une analyse qui échoue le dit, et les boutons reviennent', async () => {
  state.watchedFolders = [DIR];
  openLibraryModal('folders');
  replies.scan_watched_folder = () => {
    throw 'Dossier introuvable';
  };
  click('scan-folder-0');
  await settle();
  assert.equal(state.libraryModal.scanningFolder, null);
  assert.equal(focused(), 'scan-folder-0');
  assert.match(document.body.textContent!, /Dossier introuvable/);
  assert.equal(errors.splice(0).length, 1, 'notée au journal');
});

test('les flèches suivent les lignes, et le bas mène au bouton principal', () => {
  state.watchedFolders = ['C:\\Autre', DIR];
  state.watchedCandidates = found('Celeste', 'Hades');
  openAddGame();
  assert.deepEqual(move('down', 'down', 'down', 'right'), ['tick-all', 'cand-0', 'cand-1', 'cand-1']);
  assert.deepEqual(move('down', 'down', 'right', 'down', 'left'), ['pick-folder', 'scan-folder-0', 'remove-folder-0', 'remove-folder-1', 'scan-folder-1']);
  assert.deepEqual(move('down', 'left', 'left', 'right', 'up'), ['add-selected', 'close', 'close', 'add-selected', 'scan-folder-1']);
});

test('direction maintenue : on s’arrête au bout', () => {
  openLibraryModal('form');
  state.held = 'up' as never;
  assert.deepEqual(move('up'), ['pick-exe']);
  state.held = null as never;
  assert.deepEqual(move('up'), ['close'], '« Ajouter » est éteint : il ne se choisit pas');
});

test('masqués : on part sur le premier jeu, pas sur « Tout réafficher »', () => {
  openLibraryModal('hidden');
  assert.match(body().textContent!, /Aucun jeu masqué/);
  assert.equal(focused(), 'close');
  const { games } = state;
  state.games = games.map((g, i) => ({ ...g, hidden: i < 2 }));
  openLibraryModal('hidden');
  assert.equal(focused(), 'unhide-0');
  assert.deepEqual(move('up'), ['unhide-all']);
  state.games = games;
});

test('un seul « Fermer », et il ferme', () => {
  for (const id of ['form', 'folders', 'hidden']) {
    openLibraryModal(id);
    assert.equal([...body().querySelectorAll('button')].filter((b) => /Fermer|Annuler/.test(b.textContent!)).length, 1, id);
    click('close');
    assert.equal(state.libraryModal.open, false);
  }
  assert.deepEqual(errors, []);
});
