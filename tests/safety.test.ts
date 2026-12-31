import assert from 'node:assert/strict';
import { after, beforeEach, test } from 'node:test';
import { calls, dispatchControllerAction, emit, press, replies, settle, state } from './helpers.js';

const { openViewer, closeViewer } = await import('../src/js/clips.js');
const { renderStage } = await import('../src/js/home.js');
const { startLibrary } = await import('../src/js/app.js');
const { openLibraryModal, closeLibraryModal } = await import('../src/js/library.js');

const $ = (id: string) => document.getElementById(id);
const called = (cmd: string) => calls.filter((c) => c.cmd === cmd).length;
const key = (name: string, options = {}) =>
  (document.activeElement || document.body).dispatchEvent(
    new window.KeyboardEvent('keydown', { key: name, bubbles: true, cancelable: true, ...options })
  );
const bootstrap = replies.get_bootstrap_state;

beforeEach(() => {
  calls.length = 0;
  state.zone = 'cards';
  state.screen = 'home';
  state.selectedIndex = 0;
});
after(() => setTimeout(() => process.exit(), 50));

// --- « Garder cette image ? »

test('l’image de la télé se confirme, et la question passe avant tout', async () => {
  state.launching = { id: 'steam:1', pending: true, message: null, focus: 0 };
  emit('vesper://tv-check', { seconds: 15 });
  assert.ok($('tvCheck')!.classList.contains('open'));
  assert.equal($('tvCheckSeconds')!.textContent, '15');
  await press('right', 'confirm');
  assert.equal(called('keep_tv_settings'), 1);
  assert.equal(called('restore_desktop_now'), 0);
  assert.equal(called('leave_launch'), 0, 'le lancement derrière n’a rien reçu');
  assert.ok(!$('tvCheck')!.classList.contains('open'));
  state.launching = null;
});

test('un appui au hasard sur un écran noir ramène le Bureau', async () => {
  for (const action of ['confirm', 'cancel']) {
    calls.length = 0;
    emit('vesper://tv-check', { seconds: 15 });
    await press(action);
    assert.equal(called('restore_desktop_now'), 1);
    assert.equal(called('keep_tv_settings'), 0);
  }
});

test('le délai écoulé ferme la question sans rien demander de plus', () => {
  emit('vesper://tv-check', { seconds: 15 });
  emit('vesper://tv-check', { seconds: 0 });
  assert.equal(state.tvCheck, null);
  assert.ok(!$('tvCheck')!.classList.contains('open'));
  assert.equal(calls.length, 0);
});

test('la question se répond aussi au clavier', async () => {
  emit('vesper://tv-check', { seconds: 15 });
  key('ArrowRight');
  key('Enter');
  await settle();
  assert.equal(called('keep_tv_settings'), 1);
});

// --- Souris et clavier

test('la visionneuse se pilote à la souris', async () => {
  state.clips = ['a', 'b'].map((id) => ({ id, path: `${id}.png`, kind: 'image', game: 'Jeu', created: 1, size: 1 })) as never;
  openViewer('a');
  const button = (action: string) => document.querySelector<HTMLElement>(`#clipViewer [data-clip-action="${action}"]`);
  assert.equal((button('lb')! as HTMLInputElement).disabled, true, 'rien avant la première');
  button('rb')!.click();
  assert.equal(state.viewer!.id, 'b');
  button('west')!.click();
  assert.equal(state.confirmModal.open, true);
  key('Escape');
  button('cancel')!.click();
  assert.equal(state.viewer, null);
  closeViewer();
});

test('Tab n’ouvre plus les Réglages, M oui', () => {
  key('Tab');
  assert.equal(state.settings.mode, null);
  key('m');
  assert.equal(state.settings.mode, 'global');
  key('Escape');
});

test('Tab reste dans la fenêtre ouverte et Entrée agit sur le bouton atteint', () => {
  openLibraryModal('form');
  const panel = $('libraryModal');
  for (let i = 0; i < 30; i++) {
    key('Tab');
    assert.ok(panel!.contains(document.activeElement), `sorti au bout de ${i + 1} Tab`);
  }
  $('btnCloseLibModal')!.focus();
  key('Enter');
  assert.equal(state.libraryModal.open, false);
});

test('les flèches parcourent la fenêtre d’ajout, même depuis un champ', () => {
  openLibraryModal('form');
  state.usingPad = false;
  key('ArrowDown');
  key('Enter'); // « Plus d'options » montre le nom au-dessus
  key('ArrowUp');
  key('Enter');
  assert.equal(document.activeElement!.id, 'manualTitleInput');
  key('ArrowDown');
  assert.equal(document.querySelector<HTMLElement>('#libraryModalBody .focused-row')!.id, 'btnMoreOptions');
  key('e');
  assert.equal(state.libraryModal.tab, 'folders');
  key('Escape');
  assert.equal(state.libraryModal.open, false);
  closeLibraryModal();
});

test('la molette fait défiler les jeux de l’accueil', () => {
  const rail = $('gameRail');
  Object.defineProperties(rail, { scrollWidth: { value: 900, configurable: true }, clientWidth: { value: 300, configurable: true } });
  rail!.scrollLeft = 0;
  rail!.dispatchEvent(new window.WheelEvent('wheel', { deltaY: 120, bubbles: true, cancelable: true }));
  assert.equal(rail!.scrollLeft, 120);
});

// --- Chargement, erreur, vide

test('un chargement raté le dit, et se réessaie à la manette', async () => {
  const { games } = state;
  state.games = [];
  replies.get_bootstrap_state = () => Promise.reject('fichier illisible');
  await startLibrary();
  const text = $('gameRail')!.textContent;
  assert.match(text, /n’ont pas pu être chargés/);
  assert.match(text, /fichier illisible/);
  assert.doesNotMatch(text, /Aucun jeu/);

  let answer!: (reply: unknown) => void;
  replies.get_bootstrap_state = () => new Promise((resolve) => (answer = resolve));
  await press('confirm');
  assert.match($('gameRail')!.textContent, /Recherche de vos jeux/);
  assert.equal(document.querySelectorAll<HTMLButtonElement>('#gameRail button').length, 0, 'rien à lancer pendant la recherche');
  assert.equal(document.querySelector<HTMLElement>('.hero')!.style.display, 'none');
  answer(bootstrap);
  await settle();
  assert.equal(state.games.length, games.length);
  assert.ok(document.querySelector<HTMLElement>('#gameRail .poster.selected'));
  replies.get_bootstrap_state = bootstrap;
});

test('sans aucun jeu : chercher à nouveau, ou en ajouter un', async () => {
  const { games } = state;
  state.games = [];
  replies.rescan_library = { library: { games: [], stores: [] } };
  renderStage();
  await press('right', 'confirm'); // le premier bouton mène à une boutique
  await settle();
  assert.equal(called('rescan_library'), 1);
  assert.match($('gameRail')!.textContent, /Aucun jeu installé/);
  await press('right', 'right', 'confirm');
  assert.equal(state.libraryModal.open, true);
  closeLibraryModal();
  state.games = games;
  renderStage();
});

test('des filtres sans résultat ne parlent pas de jeux non installés', async () => {
  state.screen = 'library';
  state.libraryFilters.status = 'dropped';
  renderStage();
  assert.match($('gameRail')!.textContent, /ces filtres/);
  dispatchControllerAction('confirm', 'playstation');
  assert.equal(state.libraryFilters.status, '');
  assert.ok(document.querySelector<HTMLElement>('#gameRail .poster'));
});
