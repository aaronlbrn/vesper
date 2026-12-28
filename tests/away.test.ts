// Les jeux finis et le temps de jeu, sans que le jeu soit installé
import assert from 'node:assert/strict';
import { after, afterEach, beforeEach, test } from 'node:test';
import { calls, errors, replies, settle, state, tap } from './helpers.js';

const { finishedForGalaxy } = await import('../src/js/planets.js');
const { finishedGames, openPick } = await import('../src/js/profile-home.js');
const { getPlayTimeRows, playedSeconds } = await import('../src/js/play-time.js');
const { getProfileSettings } = await import('../src/js/profile.js');
const { formatDay, parseDay } = await import('../src/js/format.js');
const { getGameSettings } = await import('../src/js/settings-game.js');
const { activateSettingsRow, closeSettings, openSettings, showSettingsCategory } = await import('../src/js/settings.js');
const { saveGameMeta } = await import('../src/js/game-meta.js');

const HOUR = 3600;
const SPIDER = 'epic:be23';
const owned = (id: string, title: string, store = 'Epic Games') => ({ id, store_id: id.split(':')[0], store_name: store, title, cover_data_url: `https://cdn.test/${id}.jpg` });
const tiles = () => [...document.querySelectorAll<HTMLElement>('#settingsRows .game-tile')];
const options = () => [...document.querySelectorAll<HTMLElement>('#settingsPickerBody .set-label')].map((el) => el.textContent!.trim());
const wallTitles = () => finishedGames().map((f) => f.game.title);
const saved = () => calls.filter((c) => c.cmd === 'save_game_meta').at(-1)!.args;
const pad = async (...actions: string[]) => {
  for (const action of actions) tap(action);
  await settle();
};

const day = (year: number, month: number, date: number) => new Date(year, month - 1, date, 12).getTime() / 1000;
const isToday = (at: number) => Math.abs(at - Date.now() / 1000) < 60;

/** La date demandée, écrite puis validée avec le bouton Menu */
async function answerDay(text: string) {
  const input = document.querySelector<HTMLInputElement>('#settingsInput');
  assert.ok(input, 'la date est demandée');
  input.value = text;
  await pad('menu');
}

async function openWall() {
  openSettings('profile');
  showSettingsCategory(1, 'rows');
  await settle();
}

beforeEach(() => {
  calls.length = 0;
  state.profile.id = 'owner';
  state.games = [{ id: 'epic:Fortnite', store_id: 'epic', store_name: 'Epic Games', title: 'Fortnite', hidden: false }];
  state.ownedGames = [owned('epic:Fortnite', 'Fortnite'), owned(SPIDER, 'Marvel’s Spider-Man Remastered'), owned('steam:817', 'Marvel’s Spider-Man Remastered', 'Steam'), owned('epic:dbd', 'Dead by Daylight')];
  state.play = {
    sessions: [],
    playnite: [],
    shops: { 'epic:Fortnite': { epic: 100 * HOUR }, [SPIDER]: { epic: 30 * HOUR }, 'xbox:Pentiment': { xbox: 12 * HOUR } },
    names: { [SPIDER]: "Marvel's Spider-Man Remastered", 'xbox:Pentiment': 'Pentiment' }
  };
  state.gameMeta = {};
  state.hiddenGameIds = [];
  replies.achievements_overview = () => state.achievements;
  state.achievements = { games: [], recent: [] } as never;
});

afterEach(() => {
  closeSettings();
  assert.deepEqual(errors, []);
});
after(() => setTimeout(() => process.exit(), 50));

test('un jeu pas installé se choisit comme fini, le plus joué d’abord', async () => {
  await openWall();
  openPick('finished');
  assert.deepEqual(tiles().map((el) => el.querySelector('.game-tile-name')!.textContent), ['Fortnite', 'Marvel’s Spider-Man Remastered', 'Pentiment', 'Dead by Daylight']);
  assert.match(tiles()[1].textContent!, /30 h · Pas installé/);
  await pad('right', 'confirm');
  assert.deepEqual(wallTitles(), [], 'rien n’est enregistré avant la date');
  await answerDay('15/09/2023');

  assert.deepEqual(saved(), { playerId: 'owner', gameId: SPIDER, meta: { status: 'completed', completed_at: day(2023, 9, 15), title: 'Marvel’s Spider-Man Remastered' } });
  assert.deepEqual(wallTitles(), ['Marvel’s Spider-Man Remastered']);
  assert.match(tiles()[0].textContent!, /30 h · Pas installé/);
  assert.equal(tiles()[0].querySelector('img')!.getAttribute('src'), 'https://cdn.test/epic:be23.jpg');
  openPick('finished');
  assert.ok(!tiles().some((el) => el.textContent!.includes('Spider-Man')), 'déjà sur le mur');
});

test('il a sa planète, avec ses heures', async () => {
  await saveGameMeta(SPIDER, { status: 'completed', completed_at: day(2023, 9, 15), title: 'Spider-Man' });
  const [planet] = finishedForGalaxy();
  assert.deepEqual([planet.title, planet.game, planet.seconds, planet.dated], ['Marvel’s Spider-Man Remastered', null, 30 * HOUR, true]);
});

test('sur le mur, il s’installe ou se retire', async () => {
  await saveGameMeta(SPIDER, { status: 'completed', completed_at: day(2023, 9, 15), title: 'Spider-Man' });
  await openWall();
  await activateSettingsRow(1);
  assert.deepEqual(options(), ['InstallerEpic Games', 'InstallerSteam', 'Changer la date de fin15 sept. 2023', 'Retirer du mur']);
  await pad('down', 'confirm');
  assert.equal(calls.find((c) => c.cmd === 'install_owned_game')!.args.gameId, 'steam:817');
  await activateSettingsRow(1);
  await pad('down', 'down', 'confirm');
  await answerDay('01/02/2024');
  assert.equal(state.gameMeta[SPIDER].completed_at, day(2024, 2, 1));
  await activateSettingsRow(1);
  assert.match(options()[2], /1 févr\. 2024/);
  await pad('down', 'down', 'down', 'confirm');
  assert.deepEqual(wallTitles(), []);
  assert.deepEqual(state.gameMeta, {});
});

test('le temps des jeux pas installés se voit dans le profil, et mène au mur', async () => {
  assert.equal(playedSeconds(SPIDER), 30 * HOUR);
  assert.equal(playedSeconds('steam:817'), 30 * HOUR, 'le même jeu dans une autre boutique');
  const rows = getPlayTimeRows();
  assert.deepEqual(rows.map((r) => r.label), ['Fortnite', 'Marvel’s Spider-Man Remastered', 'Pentiment']);
  assert.deepEqual(rows.map((r) => r.hint), ['', 'Pas installé', 'Pas installé']);
  assert.equal(rows[1].poster, 'https://cdn.test/epic:be23.jpg');

  openSettings('profile');
  showSettingsCategory(getProfileSettings().findIndex((c) => c.id === 'playtime'), 'rows');
  // Les succès arrivent pendant que le panneau est ouvert : son choix tient
  await activateSettingsRow(2);
  await settle();
  assert.deepEqual(options(), ['Mettre sur le mur des jeux finis']);
  await pad('confirm');
  await answerDay('');
  assert.deepEqual(wallTitles(), ['Pentiment']);
  assert.ok(isToday(state.gameMeta['xbox:Pentiment'].completed_at!), 'rien d’écrit : aujourd’hui');
});

test('un jeu fini puis désinstallé reste sur le mur, même oublié par sa boutique', async () => {
  await saveGameMeta('epic:Fortnite', { status: 'completed' });
  assert.equal(saved().meta.title, 'Fortnite');
  assert.ok(saved().meta.completed_at > 0, 'installé, il vient d’être fini');
  state.games = [];
  state.ownedGames = [];
  assert.deepEqual(wallTitles(), ['Fortnite']);
  state.hiddenGameIds = ['epic:Fortnite'];
  assert.deepEqual(wallTitles(), []);
});

test('fini dans une boutique et installé par une autre, il n’est qu’une fois sur le mur', async () => {
  await saveGameMeta(SPIDER, { status: 'completed', completed_at: day(2023, 9, 15), title: 'Marvel’s Spider-Man Remastered' });
  state.games = [...state.games, { id: 'steam:817', store_id: 'steam', store_name: 'Steam', title: 'Marvel’s Spider-Man Remastered', hidden: false }];
  await saveGameMeta('steam:817', { status: 'completed' });
  assert.equal(finishedGames().length, 1);
  assert.equal(finishedGames()[0].away, false);
});

test('à 100 % sur le compte, il n’est compté qu’une fois', async () => {
  state.achievements = { games: [{ key: 'steam:817', title: 'Marvel’s Spider-Man Remastered', source: 'steam', total: 10, unlocked: 10, last_unlock: 1000, image: null, library_id: null }], recent: [] } as never;
  await saveGameMeta(SPIDER, { status: 'completed', completed_at: day(2023, 9, 15), title: 'x' });
  assert.equal(finishedGames()[0].platinum, true);
  assert.equal(finishedForGalaxy().length, 1);
  openSettings('profile');
  await settle();
  assert.match(document.querySelector('.is-counts')!.textContent!, /1 jeu/);
});

test('le temps des boutiques reste celui du premier joueur', () => {
  state.profile.id = 'p-2';
  assert.equal(playedSeconds(SPIDER), 0);
  assert.deepEqual(getPlayTimeRows(), []);
  state.profile.id = 'owner';
});

test('une date se lit de plusieurs façons, jamais dans le futur', () => {
  const now = new Date(2026, 11, 29, 9);
  for (const text of ['15/09/2023', '15 9 23', '15.09.2023', '15092023', '2023-09-15']) assert.equal(parseDay(text, now), day(2023, 9, 15), text);
  for (const text of ['', 'hier', '2023', '09/2023', '31/02/2023', '15/13/2023', '30/12/2026', '15/09/202', '01/01/1950']) assert.equal(parseDay(text, now), 0, text);
  assert.equal(parseDay('29/12/2026', now), now.getTime() / 1000, 'aujourd’hui, jamais plus tard que maintenant');
  assert.equal(formatDay(day(2023, 9, 15)), '15/09/2023');
});

test('une date incomprise est redemandée ; Retour ne met rien sur le mur', async () => {
  await openWall();
  openPick('finished');
  await pad('confirm');
  await answerDay('45/45/2023');
  assert.match(document.getElementById('toast')!.textContent!, /n’a pas compris cette date/);
  assert.ok(document.getElementById('settingsInput'));
  await pad('cancel');
  assert.deepEqual(state.gameMeta, {});
  assert.equal(state.settings.pick?.kind, 'finished');
});

test('installé, la date se change dans ses options, une fois le jeu fini', async () => {
  const row = () => getGameSettings(state.games[0]).flatMap((c) => c.rows).find((r) => r.id === 'finish-day');
  assert.equal(row(), undefined);
  await saveGameMeta('epic:Fortnite', { status: 'completed' });
  assert.ok(isToday(state.gameMeta['epic:Fortnite'].completed_at!));
  openSettings('game');
  row()!.run!();
  await answerDay('03/04/2022');
  assert.equal(state.gameMeta['epic:Fortnite'].completed_at, day(2022, 4, 3));
  assert.match(row()!.text!, /3 avr\. 2022/);
});
