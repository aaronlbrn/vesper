// Désinstallation d'un jeu : Fiche du jeu, Options du jeu, Xbox direct, itch/Heroic, jeu en cours
import assert from 'node:assert/strict';
import { after, beforeEach, test } from 'node:test';
import { calls, errors, press, replies, settle, state } from './helpers.js';

after(() => setTimeout(() => process.exit(), 50));

const { openGameHub, closeGameHub } = await import('../src/js/game-hub.js');
const { openSettings, closeSettings } = await import('../src/js/settings.js');
const { getGameSettings } = await import('../src/js/settings-game.js');
const { askUninstall, canUninstall } = await import('../src/js/uninstall.js');

const last = (cmd: string) => calls.filter((c) => c.cmd === cmd).at(-1);
const initialGames = state.games.slice();

beforeEach(() => {
  calls.length = 0;
  closeSettings();
  closeGameHub({ covered: true });
  state.games = initialGames.slice();
  state.tvStatus.active_game_title = null;
  delete replies.uninstall_game;
  delete replies.look_for_games;
});

test('canUninstall reconnaît les boutiques prises en charge (dont itch et Heroic) et exclut raccourcis Steam et jeux manuels', () => {
  for (const [id, store_id] of [
    ['steam:620', 'steam'],
    ['epic:Fortnite', 'epic'],
    ['gog:123', 'gog'],
    ['xbox:Forza', 'xbox'],
    ['itch:cave-1', 'itch'],
    ['heroic:legendary_abc', 'heroic'],
    ['publisher:wuthering_waves', 'publisher']
  ]) {
    assert.equal(canUninstall({ id, store_id }), true, `${store_id} doit être désinstallable`);
  }
  for (const [id, store_id] of [
    ['steam:shortcut_42', 'steam'],
    ['manual:1', 'manual'],
    ['emu-snes:zelda', 'emu-snes'],
    ['recomp:zelda', 'recomp'],
    ['prism:1.21', 'prism']
  ]) {
    assert.equal(canUninstall({ id, store_id }), false, `${id} ne doit pas être désinstallable`);
  }
});

test('Options du jeu : ligne Désinstaller dangereuse sous Masquer, présente seulement pour les jeux désinstallables', async () => {
  const steamGame = state.games.find((g) => g.store_id === 'steam')!;
  const libraryRows = getGameSettings(steamGame)[0].rows;
  const hideIdx = libraryRows.findIndex((r) => /Masquer/.test(r.label));
  const uninstallIdx = libraryRows.findIndex((r) => r.id === 'uninstall');
  assert.equal(uninstallIdx, hideIdx + 1);
  assert.equal(libraryRows[uninstallIdx].danger, true);

  const manualGame = { ...steamGame, id: 'manual:99', store_id: 'manual', store_name: 'Manuel' };
  assert.equal(
    getGameSettings(manualGame)[0].rows.some((r) => r.id === 'uninstall'),
    false,
    'pas de ligne Désinstaller pour un jeu manuel'
  );

  replies.uninstall_game = 'uninstaller';
  openSettings('game', 'uninstall', 0, steamGame.id);
  await press('confirm');
  assert.equal(state.confirmModal.open, true);
  await press('confirm');
  await settle();
  assert.equal(last('uninstall_game'), undefined, 'Annuler reste choisi par défaut');
  await press('confirm', 'right', 'confirm');
  await settle();
  assert.deepEqual(last('uninstall_game')!.args, { gameId: steamGame.id });
});

test('Fiche du jeu : bouton Désinstaller visible hors partie, masqué quand le jeu tourne ou n’est pas désinstallable', async () => {
  const steamGame = state.games.find((g) => g.store_id === 'steam')!;
  replies.uninstall_game = 'uninstaller';

  openGameHub(steamGame.id);
  const btn = () => document.querySelector<HTMLButtonElement>('#gameHub [data-hub-action="uninstall"]');
  assert.ok(btn(), 'bouton Désinstaller présent sur la Fiche');
  btn()!.click();
  assert.equal(state.confirmModal.open, true);
  await press('right', 'confirm');
  await settle();
  assert.deepEqual(last('uninstall_game')!.args, { gameId: steamGame.id });

  // Pendant que le jeu tourne, le bouton est remplacé par Fermer et ne propose pas de désinstaller
  state.tvStatus.active_game_title = steamGame.title;
  openGameHub(steamGame.id);
  assert.equal(btn(), null, 'masqué quand le jeu est en cours');

  // Un jeu manuel n'a pas de bouton Désinstaller
  state.tvStatus.active_game_title = null;
  const manualGame = { ...steamGame, id: 'manual:77', store_id: 'manual', store_name: 'Manuel', title: 'Jeu manuel' };
  state.games = [...state.games, manualGame];
  openGameHub(manualGame.id);
  assert.equal(btn(), null);
});

test('Xbox désinstallation directe : message dédié, fermeture de la Fiche/Options et rafraîchissement immédiat', async () => {
  const xboxGame = {
    ...state.games[0],
    id: 'xbox:PlaygroundGames.ForzaHorizon5',
    store_id: 'xbox',
    store_name: 'Xbox',
    title: 'Forza Horizon 5'
  };
  state.games = [...state.games, xboxGame];
  replies.uninstall_game = 'removed';
  replies.look_for_games = { games: initialGames, stores: [] };

  openGameHub(xboxGame.id);
  openSettings('game', 'uninstall', 0, xboxGame.id);
  await press('confirm');
  assert.equal(state.confirmModal.open, true);
  assert.match(document.getElementById('confirmModalBody')!.textContent, /désinstallé de ce PC/);
  await press('right', 'confirm');
  await settle();

  assert.deepEqual(last('uninstall_game')!.args, { gameId: xboxGame.id });
  assert.equal(state.settings.mode, null, 'les Options du jeu retiré se ferment');
  assert.equal(state.gameHub.open, false, 'la Fiche du jeu retiré se ferme');
  assert.ok(last('look_for_games'), 'la bibliothèque se rafraîchit aussitôt');
  assert.equal(state.games.some((g) => g.id === xboxGame.id), false);
});

test('un jeu en cours ne peut pas être désinstallé avant d’être fermé', async () => {
  const steamGame = state.games.find((g) => g.store_id === 'steam')!;
  state.tvStatus.active_game_title = steamGame.title;
  askUninstall(steamGame);
  await settle();
  assert.equal(state.confirmModal.open, false);
  assert.equal(last('uninstall_game'), undefined);
});

test('aucune erreur imprévue pendant ces essais', () => assert.deepEqual(errors, []));
