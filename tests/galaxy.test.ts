// « Votre galaxie » : une planète par jeu terminé, au démarrage et sur son écran
import assert from 'node:assert/strict';
import { after, afterEach, beforeEach, test } from 'node:test';
import type { Game } from '../src/js/types.js';
import { errors, press, settle, state, tap } from './helpers.js';

const { diceOf, finishedForGalaxy, kindOf, planetOf, refreshSky, sizeOf, skyPlanets, worldOf } = await import('../src/js/planets.js');
const { closeGalaxy, galaxyAction, openGalaxy, refreshGalaxy, turnGalaxy } = await import('../src/js/galaxy.js');
const { bootStars, endBoot, previewBoot } = await import('../src/js/boot.js');
const { openBootSky } = await import('../src/js/boot-planets.js');
const { saveGameMeta } = await import('../src/js/game-meta.js');
const { setPref } = await import('../src/js/prefs.js');
const { closeSettings, openSettings } = await import('../src/js/settings.js');
const { closeQuickMenu, toggleQuickMenu } = await import('../src/js/quick-menu.js');
const { openLayer } = await import('../src/js/tab-focus.js');
const { cursorTarget } = await import('../src/js/cursor.js');
const { applyPlayers } = await import('../src/js/players.js');

const $ = (sel: string) => document.querySelector<HTMLElement>(sel);
const text = (sel: string) => $(sel)?.textContent?.trim() ?? '';
const on = (year: number, month = 6) => Math.floor(new Date(year, month - 1, 15).getTime() / 1000);
const game = (id: string, title: string, extra: Partial<Game> = {}): Game => ({ id, title, store_id: 'steam', store_name: 'Steam', hidden: false, ...extra }) as Game;
const progress = (key: string, title: string, unlocked: number, extra = {}) => ({ key, title, source: 'steam', total: 10, unlocked, last_unlock: on(2025), image: null, library_id: null, ...extra });
const realFetch = globalThis.fetch;
let asked: string[] = [];

beforeEach(() => {
  asked = [];
  globalThis.fetch = (async (url: string) => (asked.push(String(url)), { ok: true })) as never;
  state.profile.id = 'owner';
  state.games = [
    game('steam:1', 'Celeste', { details: { genres: ['Plateformes'] } as never }),
    game('steam:2', 'Hadès', { details: { genres: ['Action'] } as never }),
    game('steam:3', 'Portal 2', { details: { genres: ['Puzzle'] } as never }),
    game('steam:4', 'En cours'),
    game('steam:5', 'Caché', { hidden: true })
  ];
  state.gameMeta = {
    'steam:1': { status: 'completed', completed_at: on(2024) },
    'steam:2': { status: 'platinum', completed_at: on(2026, 2) },
    'steam:3': { status: 'completed', completed_at: on(2026, 9) },
    'steam:4': { status: 'playing' },
    'steam:5': { status: 'completed', completed_at: on(2026) }
  };
  state.hiddenGameIds = [];
  state.achievements = { games: [], recent: [] } as never;
  state.play = { sessions: [{ game_id: 'steam:3', title: 'Portal 2', start: on(2026, 9), seconds: 36000, player: 'owner' }], shops: {}, playnite: [] } as never;
});

afterEach(async () => {
  closeGalaxy();
  closeSettings();
  globalThis.fetch = realFetch;
  assert.deepEqual(errors, []);
});

after(() => setTimeout(() => process.exit(), 50));

test('le genre choisit la sorte de monde, dans les neuf langues des boutiques', () => {
  for (const genres of [['Platformer'], ['Plateformes'], ['Plataformas'], ['Piattaforme'], ['Платформер'], ['プラットフォーマー'], ['平台'], ['Metroidvania']]) {
    assert.equal(kindOf(genres, 1), 'ice', genres[0]);
  }
  for (const genres of [['Shooter'], ['FPS', 'Tir'], ['Disparos'], ['Sparatutto'], ['Шутеры'], ['シューティング'], ['射击'], ['Kampfspiel'], ['Файтинг'], ['Horreur']]) {
    assert.equal(kindOf(genres, 4), 'lava', genres[0]);
  }
  assert.ok(['giant', 'earth'].includes(kindOf(['Jeu de rôle (RPG)'], 7)));
  assert.equal(new Set(Array.from({ length: 14 }, (_, seed) => kindOf([], seed))).size, 7, 'sans genre, toutes les sortes sont possibles');
});

test('une planète se lit dans son nom, et rien d’autre n’est accepté', () => {
  const planet = planetOf('lava-14-90-1a2b', true)!;
  assert.deepEqual([planet.kind, planet.hue, planet.strength, planet.seed, planet.ring], ['lava', 14, 0.9, 0x1a2b, true]);
  assert.deepEqual(planetOf('lava-14-90-1a2b', true), planet);
  for (const name of ['', 'sun-1-1-1', 'lava-14-90', '../lava-14-90-1a2b', 'lava-14-90-1a2b/x', 'lava-14-90-"><img>', 'lava-14-90-123456789']) {
    assert.equal(planetOf(name, false), null, name);
  }
  const [a, b] = [diceOf(5), diceOf(5)];
  assert.deepEqual([a(), a(), a()], [b(), b(), b()]);
  assert.ok(sizeOf(0) === 0 && sizeOf(3600 * 40) > sizeOf(3600 * 10) && sizeOf(3600 * 5000) === 1);
});

test('tous les jeux finis, du plus ancien au plus récent, même désinstallés ou finis à 100 % sur le compte', () => {
  state.gameMeta['steam:99'] = { status: 'completed', completed_at: on(2020) };
  state.gameMeta['steam:98'] = { status: 'completed', completed_at: on(2020) }; // jamais lancé par Vesper : pas de titre à montrer
  state.play.sessions.push({ game_id: 'steam:99', title: 'Journey', start: on(2020), seconds: 7200, player: 'owner' } as never);
  state.achievements!.games = [
    progress('steam:50', 'Inside', 10),
    progress('steam:51', 'Commencé', 4),
    progress('steam:52', 'celeste', 10), // le même que celui de la bibliothèque
    progress('steam:4', 'En cours', 9, { library_id: 'steam:4' })
  ] as never;
  const list = finishedForGalaxy();
  assert.deepEqual(list.map((g) => g.title), ['Journey', 'Celeste', 'Inside', 'Hadès', 'Portal 2']);
  assert.deepEqual(list.map((g) => g.ring), [false, false, true, true, false]);
  assert.deepEqual(list.map((g) => Boolean(g.game)), [false, true, false, true, true]);
  assert.equal(list.at(-1)!.seconds, 36000);

  state.hiddenGameIds = ['steam:50', 'steam:99'];
  assert.deepEqual(finishedForGalaxy().map((g) => g.title), ['Celeste', 'Hadès', 'Portal 2']);
  state.hiddenGameIds = [];
  state.profile.id = 'p-2';
  assert.ok(!finishedForGalaxy().some((g) => g.title === 'Inside'), 'les comptes sont ceux du premier joueur');
});

test('un jeu garde sa planète, même quand son genre change ou qu’il est désinstallé', async () => {
  const [celeste] = finishedForGalaxy();
  const world = await worldOf(celeste);
  assert.match(world, /^ice-\d+-30-[0-9a-f]+$/);
  state.games[0].details = { genres: ['Shooter'] } as never;
  assert.equal(await worldOf(finishedForGalaxy()[0]), world);
  state.games.shift();
  const gone = finishedForGalaxy()[0];
  assert.deepEqual([gone.title, gone.game], ['Celeste', null], 'son titre vient de sa planète');
  assert.equal(await worldOf(gone), world);
  assert.equal(JSON.parse(localStorage.getItem('vesper.planets')!).games['steam:1'][1], world);
});

test('le ciel du démarrage garde les cinq derniers, et leurs cartes sont prêtes d’avance', async () => {
  for (const n of [6, 7, 8, 9]) {
    state.games.push(game(`steam:${n}`, `Fini ${n}`));
    state.gameMeta[`steam:${n}`] = { status: 'completed', completed_at: on(2026, n + 3) };
  }
  await refreshSky();
  assert.deepEqual(skyPlanets().map((p) => p.title), ['Fini 6', 'Portal 2', 'Fini 7', 'Fini 8', 'Fini 9']);
  assert.equal(asked.length, 10, 'deux cartes par planète');
  assert.ok(asked.every((url) => /^http:\/\/vesper-art\.localhost\/planet\/[a-z]+-\d+-\d+-[0-9a-f]+-(color|data)\?v=1$/.test(url)), asked[0]);

  asked = [];
  await refreshSky();
  assert.equal(asked.length, 0, 'rien de neuf, rien à refaire');
  await saveGameMeta('steam:4', { status: 'completed' });
  await settle();
  assert.equal(skyPlanets().at(-1)!.title, 'En cours');
  assert.equal(skyPlanets().length, 5);
  assert.equal(asked.length, 2, 'seule la nouvelle est fabriquée');
  await saveGameMeta('steam:4', { status: 'playing' });
  await settle();
  assert.equal(skyPlanets().at(-1)!.title, 'Fini 9');

  state.achievements = null;
  await saveGameMeta('steam:9', { status: 'playing' });
  await settle();
  assert.equal(skyPlanets().length, 5, 'sans les succès, le ciel attend');
});

test('chaque joueur a son ciel', async () => {
  await refreshSky();
  assert.equal(skyPlanets().length, 3);
  const before = { ...state.profile };
  applyPlayers({ players: [{ id: 'owner', name: 'A', color: '#7db4ff' }, { id: 'p-2', name: 'B', color: '#7db4ff' }], active_player: 'p-2', game_meta: { 'p-2': {} } } as never);
  await settle();
  assert.deepEqual(skyPlanets(), []);
  applyPlayers({ players: [before], active_player: 'owner', game_meta: {} } as never);
});

test('un fichier de réglages abîmé ou piégé ne donne pas de planète', async () => {
  const kept = localStorage.getItem('vesper.planets');
  const from = async (value: string, name: string): Promise<typeof import('../src/js/planets.js')> => {
    localStorage.setItem('vesper.planets', value);
    return import(`../src/js/planets.js?${name}`);
  };
  assert.deepEqual((await from('{', 'coupe')).skyPlanets(), []);
  assert.deepEqual((await from('{"games":3,"sky":{"a":1}}', 'formes')).skyPlanets(), []);
  const sky = [null, { title: '<b>x</b>', world: '../../secret', ring: true, size: 1 }, { title: 'Vrai', world: 'moon-1-2-3', ring: 1, size: 'grand' }];
  assert.deepEqual((await from(JSON.stringify({ games: { a: null, b: ['B', 'x'] }, sky }), 'pieges')).skyPlanets(), [{ title: 'Vrai', world: 'moon-1-2-3', ring: true, size: 0 }]);
  if (kept) localStorage.setItem('vesper.planets', kept);
  else localStorage.removeItem('vesper.planets');
});

test('l’écran s’ouvre depuis le profil, sur la dernière planète, et se parcourt', async () => {
  openSettings('profile');
  await settle();
  const tile = [...document.querySelectorAll<HTMLElement>('.overview-line.is-even .action-tile')];
  assert.equal(tile.length, 3);
  assert.ok(tile[0].textContent!.includes('Votre galaxie'));
  tile[0].click();
  assert.ok($('#galaxy')!.classList.contains('open'));
  assert.equal(openLayer()!.id, 'galaxy');
  assert.equal(cursorTarget().el, null, 'le cadre de sélection s’efface');
  assert.equal(text('.galaxy-about h2'), 'Portal 2');
  assert.match(text('.galaxy-about p'), /Terminé le 15 septembre 2026 · 10 h/);
  assert.deepEqual([...document.querySelectorAll('[data-year]')].map((y) => y.textContent), ['2024', '2026']);
  assert.equal(text('[data-year][aria-current]'), '2026');
  assert.ok($('[data-go="1"]')!.hidden && !$('[data-go="-1"]')!.hidden);
  assert.equal(document.querySelectorAll('#galaxy .boot-stars').length, 1);

  await press('right');
  assert.equal(text('.galaxy-about h2'), 'Portal 2', 'rien après la dernière');
  await press('left');
  assert.equal(text('.galaxy-about h2'), 'Hadès');
  assert.match(text('.galaxy-about p'), /· 100\u00a0%$/);
  await press('lb');
  assert.equal(text('.galaxy-about h2'), 'Celeste');
  await press('rb');
  assert.equal(text('.galaxy-about h2'), 'Hadès', 'le premier jeu de l’année');
  assert.equal(state.settings.mode, 'profile');
  await press('cancel');
  assert.equal(state.galaxy, null);
  assert.ok(!$('#galaxy')!.classList.contains('open'));
  assert.equal(state.settings.mode, 'profile', 'Retour rend le profil');
});

test('✕ ouvre la page du jeu ; un jeu désinstallé n’en a pas', async () => {
  state.gameMeta['steam:99'] = { status: 'completed', completed_at: on(2020) };
  state.play.sessions.push({ game_id: 'steam:99', title: 'Journey', start: on(2020), seconds: 7200, player: 'owner' } as never);
  openSettings('profile');
  openGalaxy('steam:99');
  assert.equal(text('.galaxy-about h2'), 'Journey');
  assert.ok(!text('.galaxy-hints').includes('Voir le jeu'));
  await press('confirm');
  assert.ok(state.galaxy);
  galaxyAction('right');
  assert.ok(text('.galaxy-hints').includes('Voir le jeu'));
  await press('confirm');
  assert.equal(state.galaxy, null);
  assert.equal(state.settings.mode, null);
  assert.equal(state.gameHub.gameId, 'steam:1');
  const { closeGameHub } = await import('../src/js/game-hub.js');
  closeGameHub();
});

test('clavier, souris et molette vont aussi d’une planète à l’autre', () => {
  openGalaxy();
  const key = (name: string) => window.dispatchEvent(new window.KeyboardEvent('keydown', { key: name, bubbles: true, cancelable: true }));
  key('ArrowLeft');
  assert.equal(text('.galaxy-about h2'), 'Hadès');
  key('q');
  assert.equal(text('.galaxy-about h2'), 'Celeste');
  key('E');
  assert.equal(text('.galaxy-about h2'), 'Hadès');
  $('[data-go="1"]')!.click();
  assert.equal(text('.galaxy-about h2'), 'Portal 2');
  $('[data-year="0"]')!.click();
  assert.equal(text('.galaxy-about h2'), 'Celeste');
  turnGalaxy({ deltaX: 0, deltaY: 100 } as WheelEvent);
  turnGalaxy({ deltaX: 0, deltaY: 100 } as WheelEvent);
  assert.equal(text('.galaxy-about h2'), 'Hadès', 'un cran à la fois');
  key('Escape');
  assert.equal(state.galaxy, null);
});

test('le bouton PS passe devant la galaxie', () => {
  openGalaxy();
  toggleQuickMenu();
  assert.equal(state.galaxy, null);
  assert.ok(state.quickMenu.open);
  closeQuickMenu();
});

test('sans jeu terminé, l’écran dit comment faire naître la première planète', async () => {
  state.gameMeta = {};
  openSettings('profile');
  openGalaxy();
  assert.equal(text('.galaxy-about h2'), 'Votre galaxie');
  assert.ok(text('.galaxy-about p').startsWith('Terminez un jeu'));
  assert.equal(document.querySelectorAll('.galaxy-years button').length, 0);
  assert.ok($('[data-go="1"]')!.hidden && $('[data-go="-1"]')!.hidden);
  for (const action of ['left', 'right', 'lb', 'rb']) galaxyAction(action);
  assert.equal(state.galaxy!.index, 0);
  tap('confirm');
  assert.equal(state.galaxy, null);
  assert.equal(state.settings.pick?.kind, 'finished');
});

test('des succès qui arrivent ajoutent leurs planètes sans perdre le choix', () => {
  openGalaxy('steam:2');
  refreshGalaxy();
  assert.equal(text('.galaxy-about h2'), 'Hadès');
  state.achievements!.games = [progress('steam:50', 'Inside', 10)] as never;
  refreshGalaxy();
  assert.equal(text('.galaxy-about h2'), 'Hadès');
  assert.equal(state.galaxy!.index, 2);
  closeGalaxy();
  refreshGalaxy();
  assert.equal(state.galaxy, null);
});

test('un jeu fini sans date se range avant les autres', () => {
  state.gameMeta['steam:4'] = { status: 'completed' };
  openGalaxy('steam:4');
  assert.equal(state.galaxy!.index, 0);
  assert.equal(text('[data-year][aria-current]'), 'Plus tôt');
  assert.ok(!text('.galaxy-about p').includes('Terminé le'));
});

test('au démarrage, les planètes viennent devant les étoiles, et repartent avec lui', async () => {
  await refreshSky();
  previewBoot();
  const boot = $('#boot')!;
  assert.deepEqual([...boot.children].map((el) => el.classList[0]), ['boot-stars', 'boot-birth', 'boot-planets', 'boot-bear', 'boot-name']);
  assert.equal(text('.boot-birth'), 'Portal 2');
  endBoot(true);
  assert.equal(boot.querySelector('.boot-planets, .boot-birth'), null);

  setPref('boot_style', 'short');
  previewBoot();
  assert.equal($('.boot-planets'), null, 'la version courte n’a pas le temps');
  endBoot(true);
  setPref('boot_style', 'full');

  state.gameMeta = {};
  await refreshSky();
  previewBoot();
  assert.equal($('.boot-planets'), null, 'sans jeu terminé, les étoiles seules');
  assert.equal(openBootSky($('#boot')!), null);
  endBoot(true);
  assert.equal(bootStars()!.querySelectorAll('g').length, 3, 'la galaxie garde les étoiles du démarrage');
});
