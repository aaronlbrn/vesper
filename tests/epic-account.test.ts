// Compte Epic : trouvé dans le lanceur, tapé à la main, déconnecté, repris
import assert from 'node:assert/strict';
import { after, beforeEach, test } from 'node:test';
import { calls, replies, settle, state } from './helpers.js';

const { getAchievementServicePages, getAchievementServiceRows } = await import('../src/js/profile.js');

const LAUNCHER = 'a'.repeat(32);
const TYPED = 'b'.repeat(32);
const line = () => getAchievementServiceRows().find((r) => r.id === 'service-epic')!;
const rows = () => getAchievementServicePages().find((p) => p.id === 'service-epic')!.rows;
const labels = () => rows().map((r) => r.label);
const press = async (label: string) => {
  await rows().find((r) => r.label === label)!.run!();
  await settle();
};
const saved = () => calls.filter((c) => c.cmd === 'save_epic_account').at(-1)!.args.accountId;
const found = (epic_launcher_id: string | null) => {
  replies.achievements_overview = { games: [], recent: [], epic_launcher_id };
  state.achievements = replies.achievements_overview as never;
};

beforeEach(() => {
  calls.length = 0;
  state.epicAccount = { account_id: '', off: false };
  found(LAUNCHER);
});

after(() => setTimeout(() => process.exit(), 50));

test('Le compte du lanceur sert tout seul', () => {
  assert.equal(line().text, 'aaaaaaaa…');
  assert.match(line().hint!, /lanceur Epic/);
  assert.deepEqual(labels(), ['ID de compte Epic', 'Ne plus lire les succès Epic']);
});

test('Sans lanceur, on peut encore taper son ID', () => {
  found(null);
  assert.equal(line().text, 'Non connecté');
  assert.deepEqual(labels(), ['ID de compte Epic']);
});

test('Déconnecté, il le reste, et le compte du lanceur se reprend', async () => {
  replies.save_epic_account = { account_id: '', off: true };
  await press('Ne plus lire les succès Epic');
  assert.equal(saved(), '');
  assert.equal(line().text, 'Non connecté');
  assert.doesNotMatch(line().hint!, /trouvé/i);
  assert.deepEqual(labels(), ['ID de compte Epic', 'Utiliser le compte du lanceur Epic']);

  replies.save_epic_account = { account_id: '', off: false };
  await press('Utiliser le compte du lanceur Epic');
  assert.equal(saved(), null);
  assert.equal(line().text, 'aaaaaaaa…');
});

test('Un ID tapé à la main passe avant celui du lanceur', async () => {
  replies.save_epic_account = { account_id: TYPED, off: false };
  await rows()[0].input!.save(TYPED);
  await settle();
  assert.equal(saved(), TYPED);
  assert.equal(line().text, 'bbbbbbbb…');
  assert.deepEqual(labels(), ['ID de compte Epic', 'Utiliser le compte du lanceur Epic', 'Ne plus lire les succès Epic']);
});

test('Une erreur d’Epic se voit sur la ligne du compte', () => {
  state.achievements = { games: [], recent: [], epic_launcher_id: LAUNCHER, epic_error: 'Profil privé' } as never;
  assert.equal(line().hint, 'Profil privé');
  assert.equal(rows()[0].hint, 'Profil privé');
});
