// Jeux qui demandent les droits administrateur : la question avant le lancement, et l'option du jeu
import assert from 'node:assert/strict';
import { after, afterEach, beforeEach, test } from 'node:test';
import { calls, errors, press, replies, settle, state } from './helpers.js';

const { launchGame, closeLaunchModeModal, closeLaunchScreen } = await import('../src/js/launch.js');
const { getAdminRows } = await import('../src/js/admin-access.js');
const $ = (id: string) => window.document.getElementById(id);
const count = (cmd: string) => calls.filter((c) => c.cmd === cmd).length;
const game = { id: 'manual:1', store_id: 'manual', store_name: 'Ajouté', title: 'Vieux Jeu', launch_target: { kind: 'executable', path: 'C:\\jeu.exe', args: [], working_dir: null } };
let access: any;

after(() => setTimeout(() => process.exit(), 50));

beforeEach(() => {
  calls.length = 0;
  access = { needed: true, allowed: false, possible: true };
  state.adminAccess = null;
  state.globalProfile.desktop_launch_mode = 'desktop';
  replies.admin_access = () => ({ ...access });
  replies.set_admin_access = ({ allowed }: { allowed: boolean }) => ({ ...(access = { ...access, allowed }) });
});

afterEach(() => {
  closeLaunchModeModal();
  closeLaunchScreen();
  assert.deepEqual(errors, []);
});

test('« Toujours autoriser » demande une fois, puis le jeu démarre sans question', async () => {
  await launchGame(game as never);
  assert.equal(state.launchModeModal.kind, 'admin');
  assert.match($('launchModeModalBody')!.textContent, /Vieux Jeu demande les droits administrateur/);
  assert.equal(count('launch_installed_game'), 0);
  await press('confirm');
  await settle();
  assert.deepEqual(calls.find((c) => c.cmd === 'set_admin_access')!.args, { gameId: 'manual:1', allowed: true });
  assert.equal(count('launch_installed_game'), 1);
  assert.equal(state.busyMessage, null);
  closeLaunchScreen();

  await launchGame(game as never);
  assert.equal(state.launchModeModal.open, false);
  assert.equal(count('launch_installed_game'), 2);
});

test('« Cette fois seulement » lance sans rien enregistrer', async () => {
  await launchGame(game as never);
  await press('down', 'confirm');
  await settle();
  assert.equal(count('set_admin_access'), 0);
  assert.equal(count('launch_installed_game'), 1);
});

test('refuser dans la fenêtre de Windows ne lance rien et rend la main', async () => {
  replies.set_admin_access = () => Promise.reject('Autorisation refusée : rien n’a changé.');
  await launchGame(game as never);
  await press('confirm');
  await settle();
  assert.equal(count('launch_installed_game'), 0);
  assert.equal(state.busyMessage, null);
  assert.match($('toast')!.textContent, /refusée/);
  assert.equal(errors.splice(0).length, 1, 'gardé dans le journal, comme toute commande refusée');
});

test('aucune question si le jeu n’en a pas besoin, sans compte administrateur ou pour un jeu de boutique', async () => {
  access.needed = false;
  await launchGame(game as never);
  closeLaunchScreen();
  access = { needed: true, allowed: false, possible: false };
  await launchGame(game as never);
  closeLaunchScreen();
  assert.equal(count('admin_access'), 2);
  await launchGame({ ...game, id: 'steam:1', store_id: 'steam', launch_target: { kind: 'protocol_uri', uri: 'steam://run/1' } });
  assert.equal(count('admin_access'), 2);
  assert.equal(state.launchModeModal.open, false);
  assert.equal(count('launch_installed_game'), 3);
});

test('launcher administrateur : une souris est demandée avant, et rien n’est autorisé pour toujours', async () => {
  const nikke = { ...game, id: 'publisher:nikke', store_id: 'publisher' };
  access = { needed: true, allowed: false, possible: false, mouse_only: true };
  await launchGame(nikke as never);
  assert.equal(count('launch_installed_game'), 0);
  assert.match($('confirmModalBody')!.textContent, /Vieux Jeu demande les droits administrateur.*souris/s);
  assert.deepEqual(getAdminRows(nikke as never), []);
  $('btnConfirmOk')!.click();
  await settle();
  assert.equal(count('launch_installed_game'), 1);
  closeLaunchScreen();
  // L’avertissement d’un jeu ne passe pas au suivant
  access.mouse_only = false;
  await launchGame({ ...nikke, id: 'publisher:snowbreak' } as never);
  assert.equal(state.confirmModal.open, false);
  assert.equal(count('launch_installed_game'), 2);
});

test('l’option du jeu montre l’état et prévient avant d’autoriser', async () => {
  assert.deepEqual(getAdminRows(game as never), [], 'rien tant que l’état n’est pas lu');
  await settle();
  const [row] = getAdminRows(game as never);
  assert.equal(row.value, false);
  row.run();
  assert.ok(state.confirmModal.open);
  assert.equal(count('set_admin_access'), 0);
  $('btnConfirmOk')!.click();
  await settle();
  assert.equal(getAdminRows(game as never)[0].value, true);
  await getAdminRows(game as never)[0].run();
  assert.equal(getAdminRows(game as never)[0].value, false);
  assert.deepEqual(getAdminRows({ ...game, launch_target: { kind: 'protocol_uri', uri: 'steam://run/1' } }), []);
});
