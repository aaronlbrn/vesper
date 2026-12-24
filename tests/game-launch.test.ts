// Options de lancement d'un jeu, et retour au jeu laissé ouvert pendant la veille
import assert from 'node:assert/strict';
import { after, test } from 'node:test';
import { calls, errors, press, replies, settle, state } from './helpers.js';

after(() => setTimeout(() => process.exit(), 50));

const { getLaunchRows } = await import('../src/js/game-launch.js');
const { closeQuickMenu, offerResumeAfterSleep } = await import('../src/js/quick-menu.js');
const game = () => state.games[0];
const last = (cmd: string) => calls.filter((c) => c.cmd === cmd).at(-1);
const row = (id: string) => getLaunchRows(game()).find((r) => r.id === id);
let launch = { arguments: '', before: '', after: '', takes_arguments: true };

test('arguments et programmes se règlent pour n’importe quel jeu', async () => {
  replies.game_launch = () => ({ ...launch });
  replies.set_game_arguments = ({ arguments: value }: { arguments: string }) => (launch = { ...launch, arguments: value });
  replies.pick_game_program = ({ after }: { after: boolean }) => (launch = { ...launch, [after ? 'after' : 'before']: 'C:\\Outils\\écran.cmd' });
  replies.clear_game_program = ({ after }: { after: boolean }) => (launch = { ...launch, [after ? 'after' : 'before']: '' });
  assert.deepEqual(getLaunchRows(game()), [], 'rien avant la réponse du moteur');
  await settle();
  assert.equal(row('launch_arguments')!.text, 'Aucun');

  await row('launch_arguments')!.input!.save('-windowed');
  assert.deepEqual(last('set_game_arguments')!.args, { gameId: game().id, arguments: '-windowed' });
  assert.equal(row('launch_arguments')!.text, '-windowed');

  assert.equal(row('launch_after_clear'), undefined);
  await row('launch_after')!.run!();
  await settle();
  assert.deepEqual(last('pick_game_program')!.args, { gameId: game().id, after: true });
  assert.equal(row('launch_after')!.text, 'écran.cmd');
  assert.equal(row('launch_before')!.text, 'Aucun');
  await row('launch_after_clear')!.run!();
  await settle();
  assert.equal(row('launch_after')!.text, 'Aucun');

  replies.pick_game_program = null;
  await row('launch_before')!.run!();
  await settle();
  assert.equal(row('launch_arguments')!.text, '-windowed', 'fenêtre refermée : rien ne change');
});

test('un jeu que sa boutique lance seule ne propose pas d’arguments', async () => {
  launch = { ...launch, takes_arguments: false };
  state.gameLaunch = null;
  getLaunchRows(game());
  await settle();
  assert.equal(row('launch_arguments'), undefined);
  assert.ok(row('launch_before'));
});

test('au réveil, « Reprendre » est déjà choisi quand un jeu est resté ouvert', async () => {
  document.hasFocus = () => true;
  replies.resumable_game = null;
  await offerResumeAfterSleep();
  assert.equal(state.quickMenu.open, false, 'aucun jeu : l’accueil');

  replies.resumable_game = 'Jeu 1';
  replies.resume_game = null;
  await offerResumeAfterSleep();
  await settle();
  assert.equal(state.quickMenu.open, true);
  assert.match(document.querySelector('#quickMenuItems .focused-row')!.textContent!, /Jeu 1/);
  await press('confirm');
  await settle();
  assert.ok(last('resume_game'));
  closeQuickMenu();

  // Le jeu, ou l'écran verrouillé, est devant : on attend d'être vus
  const asked = calls.filter((c) => c.cmd === 'resumable_game').length;
  document.hasFocus = () => false;
  await offerResumeAfterSleep();
  assert.equal(calls.filter((c) => c.cmd === 'resumable_game').length, asked);
  document.hasFocus = () => true;
  window.dispatchEvent(new window.Event('focus'));
  await settle();
  assert.equal(state.quickMenu.open, true);
  closeQuickMenu();
  window.dispatchEvent(new window.Event('focus'));
  await settle();
  assert.equal(state.quickMenu.open, false, 'proposé une seule fois');
});

test('revenir d’un jeu derrière lequel Vesper se reposait n’est pas un réveil du PC', async () => {
  const { tickIdle } = await import('../src/js/idle.js');
  const later = (minutes: number) => Date.now() + minutes * 60000;
  replies.resumable_game = 'Jeu 1';
  replies.pc_has_slept = false;
  await tickIdle(later(10));
  await settle();
  assert.equal(state.quickMenu.open, false, 'la page seule s’était arrêtée');

  replies.pc_has_slept = true;
  await tickIdle(later(20));
  await settle();
  assert.equal(state.quickMenu.open, true);
  closeQuickMenu();
});

test('aucune erreur dans l’interface', () => assert.deepEqual(errors, []));
