// Fermer le jeu ouvert sans passer par le Centre de contrôle : à côté de Reprendre, et dans la barre du haut
import assert from 'node:assert/strict';
import { after, beforeEach, test } from 'node:test';
import { calls, emit, errors, press, replies, settle, state } from './helpers.js';

const { openGameHub, closeGameHub } = await import('../src/js/game-hub.js');
const { setUsingPad } = await import('../src/js/feedback.js');
const { getHeaderButtons } = await import('../src/js/header.js');
const { closeQuickMenu, openQuickMenu, showQuickPage } = await import('../src/js/quick-menu.js');

const $ = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;
const sent = (cmd: string) => calls.filter((c) => c.cmd === cmd).map((c) => c.args);
const open = (title: string | null, tv = true) =>
  emit('vesper://tv-state', { tv_mode_active: tv, stream_mode_active: false, pending_crash_recovery: false, active_game_title: title, last_actions: [] });
const question = () => (state.confirmModal.open ? $('confirmModalBody').textContent! : '');
const pad = async (...actions: string[]) => {
  await press(...actions);
  await settle();
};

beforeEach(() => {
  closeGameHub();
  state.screen = 'home';
  state.zone = 'cards';
  state.selectedIndex = 0;
  replies.close_game = true;
  replies.set_game_favorite = { favorite_game_ids: [] };
  open(null);
  calls.length = 0;
});
after(() => setTimeout(() => process.exit(), 50));

test('« Fermer » n’apparaît à côté de « Reprendre » que pour le jeu ouvert', async () => {
  assert.equal($('btnCloseGame').hidden, true);
  open('Jeu 1');
  assert.equal($('btnPlayLabel').textContent, 'Reprendre');
  assert.equal($('btnCloseGame').hidden, false);
  assert.equal($('btnCloseGame').previousElementSibling, $('btnPlay'));
  await pad('right');
  assert.equal($('btnPlayLabel').textContent, 'Jouer');
  assert.equal($('btnCloseGame').hidden, true, 'un autre jeu est choisi');
});

test('à la manette, carré ferme le jeu ouvert après confirmation, et reste le favori des autres', async () => {
  open('Jeu 1');
  await pad('west');
  assert.match(question(), /Fermer Jeu 1/);
  assert.deepEqual(sent('close_game'), [], 'rien avant l’accord');
  await pad('confirm');
  assert.equal(state.confirmModal.open, false);
  assert.deepEqual(sent('close_game'), [], '« Annuler » est choisi d’avance');
  assert.deepEqual(sent('set_game_favorite'), []);
  assert.equal(state.quickMenu.open, false, 'annuler laisse sur l’accueil');

  await pad('west', 'right', 'confirm');
  assert.deepEqual(sent('close_game'), [{ force: false }]);
  assert.equal($('btnPlayLabel').textContent, 'Jouer', 'fermé : tout de suite, sans attendre le moteur');
  assert.equal($('btnCloseGame').hidden, true);

  open('Jeu 1');
  await pad('right', 'west');
  assert.equal(state.confirmModal.open, false);
  assert.equal(sent('set_game_favorite').length, 1);
});

test('un jeu qui résiste : Vesper propose de forcer, sans rouvrir le Centre de contrôle', async () => {
  replies.close_game = ({ force }: { force: boolean }) => force;
  open('Jeu 1');
  $('btnCloseGame').click();
  await pad('right', 'confirm');
  assert.match(question(), /toujours ouvert/);
  assert.equal($('btnPlayLabel').textContent, 'Reprendre');
  await pad('cancel');
  assert.equal(state.quickMenu.open, false);
  $('btnCloseGame').click();
  await pad('right', 'confirm', 'right', 'confirm');
  assert.deepEqual(sent('close_game'), [{ force: false }, { force: false }, { force: true }]);
});

test('la barre du haut ferme le jeu ouvert depuis tous les écrans, et dit lequel', async () => {
  const button = $<HTMLButtonElement>('btnCloseRunning');
  assert.equal(button.hidden, true);
  for (const usingPad of [true, false]) {
    setUsingPad(usingPad);
    for (const screen of ['home', 'library', 'media']) {
      state.screen = screen as never;
      open('Jeu <b>2</b>');
      assert.equal(button.hidden, false, `${screen}, manette : ${usingPad}`);
      assert.equal(button.textContent!.trim(), 'Fermer Jeu <b>2</b>');
      assert.equal(button.getAttribute('aria-label'), 'Fermer Jeu <b>2</b>');
    }
  }
  state.screen = 'home';
  open('Jeu 2');
  state.zone = 'header';
  state.headerIndex = getHeaderButtons().indexOf(button);
  assert.ok(state.headerIndex >= 0, 'on y va à la manette');
  await pad('confirm');
  assert.match(question(), /Fermer Jeu 2/);
  await pad('right', 'confirm');
  assert.deepEqual(sent('close_game'), [{ force: false }]);
  assert.equal(button.hidden, true);
});

test('dans la Fiche aussi, à côté de Reprendre et dans sa barre du haut', async () => {
  const buttons = () => [...document.querySelectorAll<HTMLElement>('#gameHub [data-hub-action="close-game"]')];
  openGameHub(state.games[0].id);
  assert.equal(buttons().length, 0);
  open('Jeu 1');
  assert.equal(buttons().length, 2);
  assert.ok(buttons().every((b) => (b.previousElementSibling as HTMLElement).dataset.hubAction === 'play'));
  await pad('right', 'confirm');
  assert.match(question(), /Fermer Jeu 1/);
  await pad('cancel', 'west');
  assert.match(question(), /Fermer Jeu 1/, 'carré, comme sur l’accueil');
  await pad('right', 'confirm');
  assert.deepEqual(sent('close_game'), [{ force: false }]);
  assert.equal(buttons().length, 0);
  assert.equal(document.querySelector<HTMLElement>('#gameHub .focused-row')!.dataset.hubAction, 'play', 'le choix revient sur Jouer');
});

test('au clavier, F reste le favori, même quand le jeu est ouvert', async () => {
  const key = async () => {
    window.dispatchEvent(new window.KeyboardEvent('keydown', { key: 'f', bubbles: true }));
    await settle();
  };
  open('Jeu 1');
  await key();
  openGameHub(state.games[0].id);
  await key();
  assert.equal(state.confirmModal.open, false);
  assert.equal(sent('set_game_favorite').length, 2);
  const glyphs = [...document.querySelectorAll('#btnCloseGame .pad-glyph, [data-hub-action="close-game"] .pad-glyph')];
  assert.equal(glyphs.length, 3);
  assert.ok(glyphs.every((g) => g.classList.contains('pad-only')), 'aucune touche annoncée au clavier');
});

test('dans la Bibliothèque, l’aide du bas dit que carré ferme le jeu', async () => {
  setUsingPad(true);
  state.screen = 'library';
  const hint = () => $('stageHints').querySelector('[data-pad-btn="west"]')?.parentElement?.textContent;
  open(null);
  assert.match(hint()!, /Favori/);
  open('Jeu 1');
  assert.match(hint()!, /Fermer/);
});

test('Centre de contrôle : chaque application du Multimédia encore ouverte peut se fermer', async () => {
  const rows = () => [...document.querySelectorAll<HTMLElement>('#quickMenuItems .quick-row')];
  const row = (label: string) => rows().find((el) => el.querySelector('.quick-row-label')!.textContent === label);
  Object.assign(replies, { resumable_game: 'Stremio', open_media_apps: ['Stremio', 'YouTube TV'] });
  await openQuickMenu('Stremio');
  await settle();
  showQuickPage('game');
  assert.ok(row('Fermer Stremio'), 'une application n’est pas un jeu');
  assert.equal(row('Fermer le jeu'), undefined);

  // Celle d'avant, restée ouverte derrière
  row('Fermer YouTube TV')!.click();
  assert.match(question(), /Fermer YouTube TV/);
  assert.doesNotMatch(question(), /partie/, 'rien à enregistrer');
  await pad('right', 'confirm');
  assert.deepEqual(sent('close_game'), [{ force: false, title: 'YouTube TV' }]);

  // Pendant un jeu aussi, sans toucher à la ligne du jeu
  Object.assign(replies, { resumable_game: 'Jeu 1', open_media_apps: ['YouTube TV'] });
  await openQuickMenu('Jeu 1');
  await settle();
  showQuickPage('game');
  assert.ok(row('Fermer le jeu'));
  assert.ok(row('Fermer YouTube TV'));
  closeQuickMenu();
  Object.assign(replies, { resumable_game: null, open_media_apps: [] });
});

test('aucune erreur dans l’interface', () => assert.deepEqual(errors, []));
