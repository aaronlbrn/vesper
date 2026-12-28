// Un jeu installé pendant que Vesper tourne : il entre dans « Continuer » sous les yeux du joueur
import assert from 'node:assert/strict';
import { after, beforeEach, test } from 'node:test';
import { calls, chosen, replies, settle, state, type Loose } from './helpers.js';
const { continuedAt, isNew, isWaiting, receiveArrivals, welcomeNext } = await import('../src/js/arrivals.js');
const { applyLibrarySettingsUpdate } = await import('../src/js/library.js');
const { getHomeRows } = await import('../src/js/games.js');
const { openSettings, closeSettings } = await import('../src/js/settings.js');
const { showScreen } = await import('../src/js/home.js');
const { replaceRunningGame } = await import('../src/js/launch.js');

after(() => setTimeout(() => process.exit(), 50));

const LAST = structuredClone(replies.get_bootstrap_state.library);
const AT = 1_800_000_000;
/** L'heure d'un essai où la jaquette s'est assez fait attendre */
let clock = Date.now();
const later = () => (clock += 60000);
const played = (count: number) => LAST.games.map((g: Loose, i: number) => ({ ...g, last_played_unix: i < count ? 1000 - i : 0 }));
const fresh = (id: string, extra = {}) => ({ id, store_id: id.split(':')[0], store_name: 'GOG', title: `Neuf ${id}`, last_played_unix: 0, ...extra });
const receive = (games: Loose[], arrivals: Record<string, number>) => applyLibrarySettingsUpdate({ library: { ...LAST, games, arrivals } as Loose });
const row = (id: string) => getHomeRows().find((r) => r.id === id)?.games.map((g) => g.id) || [];
const cards = () => [...window.document.querySelectorAll<HTMLElement>('#gameRail .poster')];
/** Un premier regard, puis un autre quand on n'attend plus l'image */
const enter = () => welcomeNext(clock) || welcomeNext(later());

document.hasFocus = () => true;
beforeEach(() => {
  calls.length = 0;
  Object.assign(state, { launching: null, arrange: null, batchMode: false, loading: 'ready' });
  state.tvStatus.active_game_title = null;
  receive(played(5), {});
  showScreen('home', { fresh: true });
});

test('le jeu arrive premier, le jeu choisi reste choisi et sa jaquette n’est pas redessinée', () => {
  const card = chosen();
  const name = card!.getAttribute('aria-label');
  const before = getHomeRows()[0].totalCount;
  receive([...played(5), fresh('gog:20')], { 'gog:20': AT });
  assert.ok(!row('recent').includes('gog:20'), 'pas avant son entrée');
  assert.equal(getHomeRows()[0].totalCount, before, 'et rien ne l’annonce');
  assert.equal(enter(), true);
  assert.equal(row('recent')[0], 'gog:20');
  assert.equal(cards()[0].getAttribute('aria-label'), 'Neuf gog:20');
  assert.equal(cards()[0].querySelector('.is-new')!.textContent, 'Nouveau');
  assert.equal(chosen(), card);
  assert.equal(chosen()!.getAttribute('aria-label'), name);
  assert.equal(state.selectedIndex, 1);
  assert.deepEqual(cards().map((c) => Number(c.dataset.idx)), cards().map((_, i) => i));
});

test('une seule entrée, même après un redémarrage, et de nouveau s’il est réinstallé', () => {
  const games = [...played(5), fresh('gog:21')];
  receive(games, { 'gog:21': AT });
  enter();
  receive(games, { 'gog:21': AT });
  assert.equal(enter(), false);
  assert.ok(JSON.parse(localStorage.getItem('vesper.arrivals')!)['gog:21']);
  receive(games, { 'gog:21': AT + 500 });
  assert.equal(enter(), true);
});

test('l’entrée attend l’accueil, sans menu ni jeu par-dessus', () => {
  const game = fresh('gog:22');
  receive([...played(5), game], { 'gog:22': AT });
  showScreen('library');
  assert.equal(enter(), false);
  showScreen('home');
  openSettings('global');
  assert.equal(enter(), false);
  closeSettings();
  state.tvStatus.active_game_title = 'Jeu 1';
  assert.equal(enter(), false);
  state.tvStatus.active_game_title = null;
  state.homeRowId = 'main';
  assert.equal(enter(), false, 'une autre rangée est ouverte');
  state.homeRowId = null;
  assert.equal(enter(), true);
});

test('plusieurs jeux entrent l’un après l’autre, le dernier installé finit premier', () => {
  receive([...played(5), fresh('gog:31'), fresh('gog:30')], { 'gog:30': AT, 'gog:31': AT + 60 });
  assert.equal(enter(), true);
  assert.deepEqual(row('recent').slice(0, 1), ['gog:30']);
  assert.equal(enter(), true);
  assert.deepEqual(row('recent').slice(0, 2), ['gog:31', 'gog:30']);
  assert.equal(enter(), false);
});

test('une dizaine d’un coup : seuls les cinq derniers se font remarquer', () => {
  const ids = Array.from({ length: 9 }, (_, i) => `gog:4${i}`);
  receive([...played(5), ...ids.map((id) => fresh(id))], Object.fromEntries(ids.map((id, i) => [id, AT + i])));
  let count = 0;
  while (enter()) count++;
  assert.equal(count, 5);
  assert.equal(row('recent')[0], 'gog:48');
});

test('la date du dossier ne le fait pas entrer en avance', () => {
  receive([...played(5), fresh('gog:23', { last_played_unix: AT - 5 })], { 'gog:23': AT });
  assert.ok(!row('recent').includes('gog:23'));
  enter();
  assert.equal(row('recent')[0], 'gog:23');
});

test('peu de jeux joués, ou un quatrième : il est sous les yeux, en premier', () => {
  for (const count of [0, 1, 3]) {
    receive(played(count), {});
    showScreen('home', { fresh: true });
    const id = `gog:5${count}`;
    receive([...played(count), fresh(id)], { [id]: AT });
    assert.equal(enter(), true, String(count));
    assert.equal(cards()[0].getAttribute('aria-label'), `Neuf ${id}`, String(count));
  }
});

test('le tout premier jeu du PC', () => {
  receive([], {});
  receive([fresh('steam:60')], { 'steam:60': AT });
  assert.equal(enter(), true);
  assert.equal(chosen()!.getAttribute('aria-label'), 'Neuf steam:60');
});

test('« Continuer » masquée : rien ne bouge, le jeu est dans sa rangée', () => {
  state.layout.hidden_rows = ['recent'];
  showScreen('home', { fresh: true });
  receive([...played(5), fresh('gog:24')], { 'gog:24': AT });
  assert.ok(row('main').includes('gog:24'));
  enter();
  assert.ok(row('main').includes('gog:24'));
  state.layout.hidden_rows = [];
});

test('nouveau jusqu’au premier lancement, puis à sa place parmi les autres', async () => {
  const game = fresh('gog:25');
  receive([...played(5), game], { 'gog:25': AT });
  assert.ok(isNew(state.games.at(-1)!) && isWaiting(state.games.at(-1)!));
  assert.equal(continuedAt(state.games.at(-1)!), AT);
  replies.launch_installed_game = { ...LAST, games: [{ ...game, last_played_unix: AT + 9 }, ...played(5)], arrivals: {} };
  await replaceRunningGame(state.games.at(-1)!);
  await settle();
  assert.ok(!isNew(state.games[0]));
  state.launching = null;
  assert.equal(row('recent')[0], 'gog:25');
  // Lancé par Steam, sans Vesper
  receive([fresh('steam:26', { last_played_unix: AT + 5 })], { 'steam:26': AT });
  assert.ok(!isNew(state.games[0]));
});

test('un moteur plus ancien ne dit rien des nouveautés', () => {
  receiveArrivals({} as Loose);
  assert.deepEqual(state.arrivals, {});
  assert.equal(enter(), false);
});
