// Compte EA : relier, annuler, erreur, session finie, se déconnecter
import assert from 'node:assert/strict';
import { after, beforeEach, test } from 'node:test';
import { calls, replies, settle, state } from './helpers.js';

const { getAchievementServicePages, getAchievementServiceRows } = await import('../src/js/profile.js');

const line = () => getAchievementServiceRows().find((r) => r.id === 'service-ea')!;
const rows = () => getAchievementServicePages().find((p) => p.id === 'service-ea')!.rows;
const toast = () => document.getElementById('toast')?.textContent || document.body.textContent!;
const press = async (index: number) => {
  await rows()[index].run!();
  await settle();
};
const asked = (name: string) => calls.filter((c) => c.cmd === name).length;

beforeEach(() => {
  calls.length = 0;
  state.eaAccount = { name: '', player: '', session: '' };
  state.achievements = { games: [], recent: [] } as never;
  replies.achievements_overview = { games: [], recent: [] };
});

after(() => setTimeout(() => process.exit(), 50));

test('Une fois relié, le nom du compte s’affiche et les succès sont relus', async () => {
  assert.equal(line().text, 'Non connecté');
  assert.equal(rows().length, 1, 'rien à déconnecter');
  replies.ea_sign_in = { name: 'Ziipaf', player: '', session: '__VESPER_SECRET_SET__' };
  await press(0);
  assert.equal(line().text, 'Ziipaf');
  assert.equal(rows().length, 2);
  assert.ok(asked('achievements_overview') > 0);
});

test('Fermer la fenêtre d’EA ne change rien', async () => {
  state.eaAccount = { name: 'Ziipaf', player: '', session: '__VESPER_SECRET_SET__' };
  replies.ea_sign_in = null;
  await press(0);
  assert.equal(line().text, 'Ziipaf');
  assert.equal(asked('achievements_overview'), 0);
});

test('Une session finie se voit sur la ligne du compte', () => {
  state.eaAccount = { name: 'Ziipaf', player: '', session: '__VESPER_SECRET_SET__' };
  state.achievements = { games: [], recent: [], ea_error: 'La connexion à EA a expiré' } as never;
  assert.equal(line().hint, 'La connexion à EA a expiré');
  assert.equal(rows()[0].hint, 'La connexion à EA a expiré');
});

test('Se déconnecter oublie le compte', async () => {
  state.eaAccount = { name: 'Ziipaf', player: '', session: '__VESPER_SECRET_SET__' };
  replies.ea_sign_out = null;
  await press(1);
  assert.equal(asked('ea_sign_out'), 1);
  assert.equal(line().text, 'Non connecté');
  assert.ok(toast().includes('Compte EA déconnecté'));
});
