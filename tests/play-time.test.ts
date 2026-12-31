import assert from 'node:assert/strict';
import { after, beforeEach, test } from 'node:test';
import type { Session } from '../src/js/backend-types.js';
import type { Game } from '../src/js/types.js';
import { calls, replies, state } from './helpers.js';

const { getPlayTimeRows, playedByStore, playedSeconds, storeTimesText } = await import('../src/js/play-time.js');
const { openGameHub } = await import('../src/js/game-hub.js');
const { getGameSettings } = await import('../src/js/settings-game.js');

const HOUR = 3600;
const game = (id: string, title: string): Game => ({
  id,
  store_id: id.startsWith('emu:') ? 'emu-gamecube' : id.split(':')[0],
  store_name: id.split(':')[0],
  title
});
const played = (game_id: string, title: string, hours: number, extra?: Partial<Session>): Session => ({
  game_id,
  title,
  start: 1_700_000_000,
  seconds: hours * HOUR,
  ...extra
});
const hours = (stores: Record<string, number>): Record<string, number> =>
  Object.fromEntries(Object.entries(stores).map(([store, h]) => [store, h * HOUR]));
const set = (games: Game[], shops: Record<string, Record<string, number>> = {}, sessions: Session[] = []) => {
  state.games = games;
  state.play = { sessions, playnite: [], shops: Object.fromEntries(Object.entries(shops).map(([id, stores]) => [id, hours(stores)])) };
};
const total = (id: string) => playedSeconds(id) / HOUR;

beforeEach(() => {
  state.profile.id = 'owner';
  state.gameMeta = {};
});
after(() => setTimeout(() => process.exit(), 50));

test('Fortnite : 1000 h sur Xbox et 500 h sur Epic font 1500 h', () => {
  set([game('epic:Fortnite', 'Fortnite')], { 'epic:Fortnite': { epic: 500, xbox: 1000 } });
  assert.equal(total('epic:Fortnite'), 1500);
  assert.match(storeTimesText('epic:Fortnite'), /^Xbox 1\D?000\D+ · Epic 500\D+$/);
  openGameHub('epic:Fortnite');
  assert.ok(document.getElementById('gameHub')!.textContent!.includes(storeTimesText('epic:Fortnite')));
});

test('les parties de Vesper comptent dans la boutique du jeu, sans doubler les siennes', () => {
  const sessions = [played('epic:Fortnite', 'Fortnite', 300), played('epic:Fortnite', 'Fortnite', 300, { start: 1_600_000_000 })];
  set([game('epic:Fortnite', 'Fortnite')], { 'epic:Fortnite': { epic: 500, xbox: 1000 } }, sessions);
  assert.equal(total('epic:Fortnite'), 1600);
  set([game('epic:Fortnite', 'Fortnite')], { 'epic:Fortnite': { xbox: 1000 } }, sessions);
  assert.equal(total('epic:Fortnite'), 1600, 'même quand Epic ne donne aucun temps');
});

test('Ubisoft, EA et Rockstar comptent les mêmes heures que Steam et Epic', () => {
  set([game('epic:Pigeon', 'Trackmania')], { 'epic:Pigeon': { epic: 2.2, ubisoft: 2 } });
  assert.equal(total('epic:Pigeon'), 2.2);
  assert.equal(storeTimesText('epic:Pigeon'), '');
  set([game('ea:apex', 'Apex')], { 'ea:apex': { ea: 60, steam: 10, epic: 5, xbox: 184 } });
  assert.equal(total('ea:apex'), 244);
  assert.deepEqual(playedByStore('ea:apex').parts.map((p) => p.store), ['xbox', 'ea']);
});

test('une origine inconnue ne s’additionne jamais', () => {
  set([game('manual:a', 'Jeu')], { 'manual:a': { steam: 5, other: 3 } }, [played('manual:a', 'Jeu', 4)]);
  assert.equal(total('manual:a'), 5);
  set([game('manual:a', 'Jeu')], { 'manual:a': { steam: 5, other: 30 } });
  assert.equal(total('manual:a'), 30);
  assert.equal(storeTimesText('manual:a'), '');
});

test('un jeu présent dans deux boutiques n’a qu’un temps et qu’une ligne', () => {
  const games = [game('epic:Fortnite', 'Fortnite'), game('xbox:Fortnite', 'FORTNITE'), game('steam:1', '原神'), game('steam:2', '鳴潮')];
  const sessions = [played('epic:Fortnite', 'Fortnite', 2), played('xbox:Fortnite', 'FORTNITE', 3), played('gog:gone', 'Fortnite', 1), played('steam:1', '原神', 1), played('steam:2', '鳴潮', 1)];
  set(games, {}, sessions);
  assert.equal(total('epic:Fortnite'), 6, 'désinstallé de GOG, son temps reste');
  assert.equal(total('xbox:Fortnite'), 6);
  assert.deepEqual(getPlayTimeRows().map((r) => r.label), ['Fortnite', '原神', '鳴潮']);
});

test('un jeu émulé ne se mêle pas à celui du même nom sur PC', () => {
  set([game('steam:9', 'Resident Evil 4'), game('emu:gamecube:re4', 'Resident Evil 4')], {}, [
    played('steam:9', 'Resident Evil 4', 10),
    played('emu:gamecube:re4', 'Resident Evil 4', 4)
  ]);
  assert.equal(total('steam:9'), 10);
  assert.equal(total('emu:gamecube:re4'), 4);
});

test('les heures des boutiques sont celles du propriétaire du PC', () => {
  set([game('epic:Fortnite', 'Fortnite')], { 'epic:Fortnite': { epic: 500, xbox: 1000 } }, [played('epic:Fortnite', 'Fortnite', 2, { player: 'p-2' })]);
  state.profile.id = 'p-2';
  assert.equal(total('epic:Fortnite'), 2);
  assert.equal(total('steam:inconnu'), 0);
});

const playtimeRow = (g: Game) => getGameSettings(g).flatMap((c) => c.rows).find((r) => r.id === 'playtime');
const type = (g: Game, text: string) => playtimeRow(g)!.input!.save(text);

test('le temps de jeu ne s’écrit à la main que sur un jeu ajouté ou émulé', () => {
  const [added, emulated, steam] = [game('manual:a', 'Ajouté'), game('emu:gamecube:re4', 'Resident Evil 4'), game('steam:1', 'Jeu')];
  set([added, emulated, steam]);
  assert.ok(playtimeRow(added));
  assert.ok(playtimeRow(emulated));
  assert.equal(playtimeRow(steam), undefined);
});

test('les parties suivantes s’ajoutent au temps écrit à la main', async () => {
  const added = game('manual:a', 'Ajouté');
  set([added], {}, [played('manual:a', 'Ajouté', 3)]);
  assert.equal(playtimeRow(added)!.input!.current, '3h00');
  await type(added, '40');
  assert.equal(total('manual:a'), 40);
  const saved = calls.filter((c) => c.cmd === 'save_game_meta').at(-1)!.args;
  assert.equal(saved.meta.added_seconds, 37 * HOUR, 'enregistré');
  openGameHub('manual:a');
  assert.match(document.getElementById('gameHub')!.textContent!, /40\sh/);
  assert.deepEqual(getPlayTimeRows().map((r) => r.label), ['Ajouté']);

  state.play = { ...state.play, sessions: [...state.play.sessions, played('manual:a', 'Ajouté', 2, { start: 1_710_000_000 })] };
  assert.equal(total('manual:a'), 42);
});

test('le temps écrit à la main se corrige, à la baisse aussi, et s’efface', async () => {
  const emulated = game('emu:gamecube:re4', 'Resident Evil 4');
  set([emulated], { 'emu:gamecube:re4': { other: 10 } });
  await type(emulated, '25h30');
  assert.equal(total('emu:gamecube:re4'), 25.5);
  await type(emulated, '4');
  assert.equal(total('emu:gamecube:re4'), 4);
  await type(emulated, '0');
  assert.equal(total('emu:gamecube:re4'), 0);
  await type(emulated, playtimeRow(emulated)!.input!.current!);
  assert.equal(total('emu:gamecube:re4'), 0, 'rouvert puis validé : toujours zéro');
  await type(emulated, '');
  assert.equal(total('emu:gamecube:re4'), 10, 'vide : le temps compté revient');
  assert.deepEqual(state.gameMeta, {});
});

test('valider sans rien changer ne touche pas au temps, et un texte illisible est refusé', async () => {
  const added = game('manual:a', 'Ajouté');
  set([added], {}, [played('manual:a', 'Ajouté', 1234.505)]);
  await type(added, playtimeRow(added)!.input!.current!);
  assert.deepEqual(state.gameMeta, {});
  await assert.rejects(async () => type(added, 'beaucoup'));
  assert.deepEqual(state.gameMeta, {});
});

test('la partie en cours, pas encore relue, n’est pas comptée en plus', async () => {
  const added = game('manual:a', 'Ajouté');
  set([added]);
  replies.play_time = { sessions: [played('manual:a', 'Ajouté', 1)], playnite: [], shops: {} };
  await type(added, '20');
  delete replies.play_time;
  assert.equal(total('manual:a'), 20);
});

test('deux exemplaires du même jeu partagent le temps écrit, et chaque joueur a le sien', async () => {
  const games = [game('manual:a', 'Jeu'), game('manual:b', 'Jeu')];
  set(games, {}, [played('manual:a', 'Jeu', 2)]);
  await type(games[0], '10');
  assert.equal(total('manual:b'), 10);
  await type(games[1], '30');
  assert.equal(total('manual:a'), 30);

  state.profile.id = 'p-2';
  state.gameMeta = {};
  assert.equal(total('manual:a'), 0);
});
