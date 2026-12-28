// Un jeu installé ou retiré ailleurs : la bibliothèque se met à jour sans « Actualiser »
import assert from 'node:assert/strict';
import { after, beforeEach, test } from 'node:test';
import { calls, chosen, errors, press, replies, settle, state } from './helpers.js';
const { checkWake, lookForGames } = await import('../src/js/new-games.js');
const { showScreen } = await import('../src/js/home.js');

after(() => setTimeout(() => process.exit(), 50));

const MINUTE = 60000;
const LAST = replies.get_bootstrap_state.library;
const NEW_GAME = { id: 'gog:20', store_id: 'gog', store_name: 'gog', title: 'Nouveau', last_played_unix: 0 };
const looked = () => calls.filter((c) => c.cmd === 'look_for_games').length;
const back = () => window.dispatchEvent(new window.Event('focus'));

let clock = Date.now();
beforeEach(() => {
  calls.length = 0;
  clock += 60 * MINUTE;
  Object.assign(state, { games: structuredClone(LAST.games), loading: 'ready', launching: null, batchMode: false, arrange: null });
  state.tvStatus.active_game_title = null;
  replies.look_for_games = { ...LAST, games: [...LAST.games.filter((g: any) => g.id !== 'steam:7'), NEW_GAME] };
});

test('de retour devant Vesper, le jeu installé est là et le choix ne bouge pas', async () => {
  for (const screen of ['home', 'library']) {
    state.games = structuredClone(LAST.games);
    showScreen(screen, { fresh: true });
    await press('right', 'right');
    const before = chosen()!.getAttribute('aria-label');
    clock += 60 * MINUTE;
    await lookForGames(clock);
    assert.ok(state.games.some((g) => g.id === 'gog:20'), screen);
    assert.ok(!state.games.some((g) => g.id === 'steam:7'), 'retiré du PC');
    assert.equal(chosen()!.getAttribute('aria-label'), before);
  }
  showScreen('home', { fresh: true });
});

test('au plus une recherche toutes les dix secondes', async () => {
  await lookForGames(clock);
  await lookForGames(clock + 9000);
  assert.equal(looked(), 1);
  await lookForGames(clock + 11000);
  assert.equal(looked(), 2);
  clock += 11000;
});

test('devant Vesper, la recherche se fait chaque demi-minute, sans rien toucher', async (t) => {
  const { hasFocus } = document;
  t.after(() => (document.hasFocus = hasFocus));
  document.hasFocus = () => true;
  checkWake(clock);
  await settle();
  checkWake(clock + MINUTE / 2);
  await settle();
  assert.equal(looked(), 2);
  assert.ok(state.games.some((g) => g.id === 'gog:20'));
  // Une autre fenêtre est devant : la boutique travaille, Vesper attend
  document.hasFocus = () => false;
  checkWake(clock + MINUTE);
  await settle();
  assert.equal(looked(), 2);
  clock += MINUTE;
});

test('le retour de la fenêtre et le réveil du PC lancent la recherche', async (t) => {
  const { hasFocus } = document;
  t.after(() => (document.hasFocus = hasFocus));
  document.hasFocus = () => false;
  t.mock.timers.enable({ apis: ['Date'], now: clock });
  back();
  await Promise.resolve();
  assert.equal(looked(), 1);
  // Une minute après l'autre : rien. Un trou : le PC a dormi
  checkWake(clock + 20 * MINUTE);
  checkWake(clock + 21 * MINUTE);
  const before = looked();
  t.mock.timers.reset();
  await settle();
  checkWake(clock + 120 * MINUTE);
  assert.equal(looked(), before + 1);
  await settle();
  clock += 120 * MINUTE;
});

test('jamais pendant un jeu, un lancement ou un rangement', async () => {
  const busy = [{ launching: { id: 'steam:1' } }, { batchMode: true }, { arrange: { screen: 'home' } }, { loading: 'loading' }];
  for (const change of busy) {
    const usual = Object.fromEntries(Object.keys(change).map((key) => [key, state[key as keyof typeof state]]));
    Object.assign(state, change);
    await lookForGames(clock);
    Object.assign(state, usual);
  }
  state.tvStatus.active_game_title = 'Jeu 1';
  await lookForGames(clock);
  state.tvStatus.active_game_title = null;
  assert.equal(looked(), 0);
  // Et la recherche n'est pas perdue : elle se fait juste après
  await lookForGames(clock);
  assert.equal(looked(), 1);
});

test('rien de nouveau, ou une recherche ratée : l’écran n’est pas redessiné', async () => {
  showScreen('home', { fresh: true });
  const card = chosen();
  replies.look_for_games = structuredClone(LAST);
  await lookForGames(clock);
  assert.equal(chosen(), card);
  replies.look_for_games = () => Promise.reject('illisible');
  clock += 60 * MINUTE;
  await lookForGames(clock);
  assert.equal(chosen(), card);
  assert.equal(state.games.length, LAST.games.length);
  assert.deepEqual(errors, ['look_for_games : illisible'], 'gardé dans le journal seulement');
});
