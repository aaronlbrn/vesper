import assert from 'node:assert/strict';
import { after, beforeEach, test } from 'node:test';
import type { Session } from '../src/js/backend-types.js';
import type { Game } from '../src/js/types.js';
import { state } from './helpers.js';

const { getPlayTimeRows, playedByStore, playedSeconds, storeTimesText } = await import('../src/js/play-time.js');
const { openGameHub } = await import('../src/js/game-hub.js');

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
