// Feeling console : le bouton PS, les touches affichées, l'accueil, le curseur et le retour d'une partie
import assert from 'node:assert/strict';
import { after, beforeEach, test } from 'node:test';
import { calls, emit, replies, settle, state, tap } from './helpers.js';

const $ = (id: string) => document.getElementById(id);
const pad = async (...actions: string[]) => {
  for (const action of actions) tap(action);
  await settle();
};
const js = (name: string) => import(`../src/js/${name}.js`);
const status = (active: boolean, title: string | null = null) => ({ tv_mode_active: active, stream_mode_active: false, pending_crash_recovery: false, active_game_title: title, last_actions: [] });
const { showScreen } = await js('home');
const { setUsingPad } = await js('feedback');
const { renderHeader } = await js('header');

/** PS, puis l'icône Accueil, où qu'elle soit dans la barre */
async function psHome() {
  await pad('guide');
  assert.equal(state.quickMenu.open, true, 'PS ouvre toujours le Centre de contrôle');
  document.querySelector<HTMLElement>('#quickMenuDock [aria-label="Accueil"]')!.click();
  await settle();
}
const onlyHome = () => {
  assert.equal(state.screen, 'home');
  assert.equal(state.quickMenu.open, false);
  assert.equal(state.gameHub.open, false);
  assert.equal(state.filterDrawer.open, false);
  assert.equal(state.batchMode, false);
  assert.equal(state.searchQuery, '');
  assert.equal(state.year, null);
  assert.equal(state.who, null);
  assert.equal(document.body.classList.contains('hub-open'), false);
};

beforeEach(() => {
  calls.length = 0;
  state.tvStatus = status(false);
  showScreen('home', { fresh: true });
});
after(() => setTimeout(() => process.exit(), 50));

// --- Bouton PS

test('PS puis Accueil referme la Fiche et garde le jeu choisi', async () => {
  await pad('right', 'right');
  const index = state.selectedIndex;
  await pad('down');
  assert.equal(state.gameHub.open, true);
  await psHome();
  onlyHome();
  assert.equal(state.selectedIndex, index);
});

test('PS puis Accueil referme les filtres, la recherche et la sélection par lot', async () => {
  await pad('rb', 'r3');
  assert.equal(state.filterDrawer.open, true);
  await psHome();
  onlyHome();

  await pad('rb');
  state.batchMode = true;
  state.searchQuery = 'jeu';
  await psHome();
  onlyHome();
});

test('PS pendant le Bilan de l’année ou « Qui joue ? » : le menu passe devant', async () => {
  const { openYear } = await js('year');
  openYear();
  await pad('guide');
  assert.equal(state.quickMenu.open, true);
  assert.equal(state.year, null);
  assert.equal($('yearReview')!.classList.contains('open'), false);
  await pad('cancel');
  assert.equal(state.quickMenu.open, false, 'rond agit bien sur le menu');

  const { openWho } = await js('players');
  openWho();
  await pad('guide');
  assert.equal(state.quickMenu.open, true);
  assert.equal(state.who, null);
  await pad('cancel');
});

test('PS pendant la visite guidée ne cache pas le menu derrière elle', async () => {
  const { startTour } = await js('tour');
  startTour();
  await pad('guide');
  assert.equal(state.quickMenu.open, false);
  await pad('cancel');
  assert.equal(state.tour.open, false);
});

// --- Touches affichées

const keyboardShown = () => /Entrée|Échap/.test(document.querySelector<HTMLElement>('.tv-stage')!.textContent + $('quickMenuHints')!.textContent);

test('manette branchée : aucun nom de touche du clavier, dès le départ', async () => {
  const { applyBootstrap } = await js('app');
  setUsingPad(false);
  assert.equal(keyboardShown(), true);
  applyBootstrap({ ...replies.get_bootstrap_state, pad_brand: 'playstation' });
  assert.equal(state.usingPad, true);
  assert.equal(keyboardShown(), false);
});

test('une manette qui se connecte, ou PS en jeu, passe aux boutons de la manette', async () => {
  setUsingPad(false);
  emit('vesper://pad', { action: 'connected', brand: 'playstation' });
  assert.equal(state.usingPad, true);

  setUsingPad(false);
  emit('vesper://guide-over-game', { title: 'Jeu 1', over_game: true });
  await settle();
  assert.equal(state.usingPad, true);
  assert.equal(keyboardShown(), false);
  await pad('cancel');
  await new Promise((resolve) => setTimeout(resolve, 450)); // le temps que le jeu repasse devant
});

// --- Un seul curseur

const { chase, cursorTarget } = await js('cursor');

test('chaque écran donne au curseur un élément, et un seul', async () => {
  const at = () => cursorTarget().el;
  assert.ok(at().matches('#gameRail .poster.selected'));
  await pad('up');
  assert.ok(at().matches('#tvHeader .nav-focus'));
  await pad('cancel', 'guide');
  assert.ok(at().matches('#quickMenuDock .focused-row'));
  await pad('up');
  assert.ok(at().matches('#quickMenuItems .quick-card'));
  await pad('cancel', 'rb', 'r3');
  assert.ok(at().matches('.filter-drawer-row'));
  await pad('cancel', 'cancel', 'down');
  assert.ok(at().matches('#gameHub [data-hub-focus]'));
  await pad('cancel', 'menu');
  assert.ok(at().matches('.set-category'));
  await pad('cancel', 'rb', 'rb');
  assert.equal(state.screen, 'media');
  assert.ok(at().matches('#mediaRail .poster'));
  await pad('confirm');
  const { openWho } = await js('players');
  openWho();
  assert.ok(at().matches('.who-card .settings-avatar'), 'autour de l’image, pas du nom');
  await pad('cancel');
});

test('le curseur va vite au but, à 60 comme à 120 images par seconde', () => {
  const run = (frame: any) => {
    const from = { x: 0, y: 0, w: 100, h: 150, r: 8 };
    for (let t = 0; t < 100; t += frame) chase(from, { x: 300, y: 40, w: 200, h: 60, r: 30 }, frame);
    return from;
  };
  assert.ok(run(16.7).x > 280);
  assert.ok(Math.abs(run(16.7).x - run(8.35).x) < 6);
});

// --- Messages

const cards = () => [...document.querySelectorAll<HTMLElement>('#notifStack .ps-notif')].map((c) => c.textContent);

test('ce qui se voit déjà n’est pas annoncé : favori et statut', async () => {
  const { setGameStatus } = await js('game-hub');
  $('notifStack')!.innerHTML = '';
  replies.set_game_favorite = ({ gameId, favorite }: { gameId: string; favorite: boolean }) => ({ favorite_game_ids: favorite ? ['steam:3', gameId] : ['steam:3'] });
  await pad('west');
  assert.match($('toast')!.textContent, /favori/i, 'dit aux lecteurs d’écran');
  for (const status of ['playing', 'completed', '']) setGameStatus('steam:1', status);
  assert.deepEqual(cards(), []);
  await pad('west');
  state.gameMeta = {};
});

test('un seul message ordinaire à la fois ; une erreur reste lisible', async () => {
  const { showToast } = await js('feedback');
  $('notifStack')!.innerHTML = '';
  showToast('Premier');
  showToast('Second');
  assert.deepEqual(cards(), ['Second']);
  showToast('Télé introuvable', true);
  showToast('Troisième');
  assert.deepEqual(cards(), ['Télé introuvable', 'Troisième']);
  $('notifStack')!.innerHTML = '';
});

// --- Accueil

const DAY = 86400;
const now = () => Math.floor(Date.now() / 1000);

test('l’accueil commence par « Continuer » dès qu’il y a de quoi la remplir', async () => {
  const saved = state.games;
  state.games = saved.map((g, i) => ({ ...g, last_played_unix: i < 5 ? now() - i * DAY : 0 }));
  showScreen('home', { fresh: true });
  const tabs = [...document.querySelectorAll<HTMLElement>('.row-tab')].map((el) => el.textContent);
  assert.deepEqual(tabs.slice(0, 2), ['Continuer', 'Jeux PC']);
  const posters = () => [...document.querySelectorAll<HTMLElement>('#gameRail .poster')].map((el) => el.getAttribute('aria-label'));
  assert.deepEqual(posters(), ['Jeu 1', 'Jeu 2', 'Jeu 3', 'Jeu 4', 'Jeu 5', 'Voir tous les jeux (9)']);
  await pad('rt');
  assert.deepEqual(posters(), [1, 2, 3, 4, 5, 6, 7, 8].map((n) => `Jeu ${n}`), 'tous les jeux PC, par nom');
  state.games = saved;
  showScreen('home', { fresh: true });
  assert.equal(document.querySelector<HTMLElement>('.row-tab')!.textContent, 'Récents et jeux PC');
});

test('sous le titre : quand, combien de temps, où ; rien n’est écrit deux fois', async () => {
  const { prefs } = await js('prefs');
  const savedInfo = prefs.home_info;
  const saved = state.games;
  state.games = saved.map((g, i) => (i ? g : { ...g, last_played_unix: now() - DAY }));
  state.play = { sessions: [{ game_id: 'steam:1', title: 'Jeu 1', start: now() - DAY, seconds: 7200 }], shops: {}, playnite: [] };
  prefs.home_info = 'short';
  showScreen('home', { fresh: true });
  assert.equal($('heroStore')!.textContent, 'Hier · 2 h de jeu · steam');
  assert.doesNotMatch($('heroDetails')!.textContent, /2 h/);
  state.gameMeta = { 'steam:1': { times: { main: 36000 } } };
  showScreen('home', { fresh: true });
  assert.equal($('heroStore')!.textContent, 'Hier · 2 h de jeu · steam', 'en mode court, la jauge n’est pas à droite');
  prefs.home_info = 'full';
  showScreen('home', { fresh: true });
  assert.equal($('heroStore')!.textContent, 'Hier · steam', 'la jauge le dit déjà');
  assert.match($('heroDetails')!.textContent, /2 h/);
  assert.equal(document.querySelectorAll<HTMLElement>('#gameRail .poster.selected .poster-badge').length, 1);
  assert.equal($('detailsPeek')!.textContent.trim(), 'Fiche');
  assert.equal($('btnGameHub')!.style.display, 'none');
  await pad('rb');
  assert.equal($('btnGameHub')!.style.display, '');
  prefs.home_info = savedInfo;
  state.games = saved;
  state.play = { sessions: [], shops: {}, playnite: [] };
  state.gameMeta = {};
});

test('les dates se disent comme on les dit', async () => {
  const { formatWhen } = await js('format');
  const noon = new Date(2026, 5, 15, 12).getTime();
  const ago = (seconds: number) => formatWhen(noon / 1000 - seconds, noon);
  assert.deepEqual(
    [10, 300, 5 * 3600, 13 * 3600, 3 * DAY, 8 * DAY, 70 * DAY, 800 * DAY].map(ago),
    ['maintenant', 'il y a 5 minutes', 'aujourd’hui', 'hier', 'il y a 3 jours', 'la semaine dernière', 'il y a 2 mois', 'il y a 2 ans']
  );
});

// --- Passer d'un écran à l'autre

test('l’écran arrive du côté du bouton, et des appuis qui s’enchaînent n’attendent rien', async () => {
  const proto = window.Element.prototype;
  const { animate } = proto;
  let moves: any[] = [];
  proto.animate = (function (this: Element, frames: any) {
    moves.push([this.id || this.className, frames[0].transform]);
    return { cancel() {}, finished: Promise.resolve() };
  }) as never;
  const calm = () => new Promise((r) => setTimeout(r, 300));
  const after = async (...actions: string[]) => {
    await calm();
    moves = [];
    actions.forEach(tap);
    return moves;
  };
  showScreen('home', { fresh: true });
  assert.ok((await after('rb')).some(([who, from]) => who === 'gameRail' || (who === 'stage-rail-wrap' && from === 'translateX(6rem)')));
  assert.equal(state.screen, 'library');
  assert.ok((await after('lb')).every(([, from]) => from === 'translateX(-6rem)'));
  // De Jeux à Multimédia par la gauche : le tour se fait dans le même sens
  assert.deepEqual(await after('lb'), [['mediaStage', 'translateX(-6rem)']]);
  // Deuxième appui tout de suite : plus aucun mouvement
  await after('rb');
  moves = [];
  tap('rb');
  assert.deepEqual(moves, []);
  // Les boutiques de la Bibliothèque aussi
  assert.equal(state.screen, 'library');
  assert.deepEqual(await after('rt'), [['gameRail', 'translateX(6rem)']]);
  proto.animate = animate;
  showScreen('home', { fresh: true });
});

const HEADER_IDS = ['btnToggleTvMode', 'btnSearch', 'btnAddGame', 'btnUpdates', 'btnMusic', 'btnOpenSettings', 'btnQuickMenu', 'btnProfile'];

test('passer sur la télé ne retire aucun bouton de l’en-tête, à la manette comme à la souris', async () => {
  const { tvStatus, music, updates } = state;
  state.music = { ...music, installed: true };
  state.updates = [{ id: 'steam:1' }] as never;
  for (const withPad of [true, false]) {
    setUsingPad(withPad);
    state.tvStatus = status(false);
    showScreen('home');
    emit('vesper://tv-state', status(true));
    await settle();
    assert.equal(state.tvStatus.tv_mode_active, true);
    const gone = HEADER_IDS.filter((id) => $(id)!.hidden);
    assert.deepEqual(gone, [], withPad ? 'manette' : 'souris');
    assert.equal($('btnToggleTvMode')!.getAttribute('aria-label'), 'Rendre au Bureau');
  }
  setUsingPad(true);
  Object.assign(state, { tvStatus, music, updates });
  showScreen('home');
});

// --- Lancer, puis revenir

test('au lancement, on entre dans la grande image du jeu : elle part du cadrage de l’écran d’avant et ne recommence jamais', async () => {
  const { applyLaunchState, closeLaunchScreen, launchGame } = await js('launch');
  const { closeGameHub, openGameHub } = await js('game-hub');
  state.tvStatus = status(true);
  const game = state.games[0];
  const { hero_data_url: hero, cover_data_url: cover } = game;
  const image = () => document.querySelector<HTMLElement>('#launchScreen .launch-image')!;
  const from = () => image().style.getPropertyValue('--launch-from');
  const { getBoundingClientRect } = window.Element.prototype;
  const offsetWidth = Object.getOwnPropertyDescriptor(window.HTMLElement.prototype, 'offsetWidth')!;
  try {
    // L'accueil Cinéma recule lentement : l'image est à 1,05 quand on appuie. Celle de la Fiche est à 1,02
    game.hero_data_url = 'data:image/png;base64,aGVybw==';
    for (const id of ['bgA', 'bgB']) $(id)!.classList.remove('active');
    $('bgA')!.setAttribute('src', game.hero_data_url);
    $('bgA')!.classList.add('active');
    window.Element.prototype.getBoundingClientRect = function (this: Element) {
      const width = this.id === 'bgA' ? 1050 : this.matches('.hub-backdrop img') ? 1020 : 0;
      return width ? ({ left: 0, top: 0, width, height: 600 } as DOMRect) : getBoundingClientRect.call(this);
    };
    Object.defineProperty(window.HTMLElement.prototype, 'offsetWidth', { configurable: true, get: () => 1000 });
    await launchGame(game);
    assert.equal($('launchScreen')!.classList.contains('open'), true);
    assert.ok(calls.some((c) => c.cmd === 'launch_installed_game'));
    assert.equal(image().getAttribute('src'), game.hero_data_url);
    assert.equal(from(), '1.05');
    assert.equal(image().classList.contains('is-soft'), false);
    assert.equal(document.querySelector('.poster-flight'), null, 'la jaquette ne grandit plus');

    // Un message du lanceur : le texte change, l'image continue son mouvement
    const before = image();
    applyLaunchState({ game_id: game.id, state: 'waiting', message: 'Steam attend' });
    assert.match($('launchScreen')!.textContent, /Steam attend/);
    assert.equal(image(), before);
    closeLaunchScreen();

    openGameHub(game.id);
    await launchGame(game);
    assert.equal(from(), '1.02', 'depuis la Fiche, c’est son image qu’on a sous les yeux');
    await settle();
    closeLaunchScreen();
    closeGameHub({ covered: true });

    // Sans grande image, la jaquette sert de fond flou
    game.hero_data_url = null;
    game.cover_data_url = 'data:image/png;base64,Y292ZXI=';
    await launchGame(game);
    assert.equal(image().classList.contains('is-soft'), true);
    assert.equal(from(), '1.15');
  } finally {
    closeLaunchScreen();
    closeGameHub({ covered: true });
    Object.assign(game, { hero_data_url: hero, cover_data_url: cover });
    window.Element.prototype.getBoundingClientRect = getBoundingClientRect;
    Object.defineProperty(window.HTMLElement.prototype, 'offsetWidth', offsetWidth);
    showScreen('home', { fresh: true });
  }
});

const START = 1_700_000_000;
const endSession = async (extra?: object) => {
  emit('vesper://session-ended', { game_id: 'steam:1', title: 'Jeu 1', start_unix: START, seconds: 3720, ...extra });
  await settle();
};
const cardOpen = () => $('sessionCard')!.classList.contains('open');
const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

test('fin de partie : durée, succès, rappel ; elle s’efface au premier geste, qui agit quand même', async () => {
  await endSession({ seconds: 60 });
  assert.equal(cardOpen(), false, 'un aller-retour de une minute n’est pas une partie');

  state.achievements = { games: [], recent: [{ game_title: 'Jeu 1', unlocked_at: START + 60 } as never, { game_title: 'Jeu 1', unlocked_at: START - 60 } as never] } as never;
  state.gameMeta = { 'steam:1': { note: 'Prendre le pont' } };
  await endSession();
  assert.match($('sessionCard')!.textContent, /Partie terminée.*Jeu 1.*1 h 02.*1 succès débloqué.*Prendre le pont/s);
  assert.equal($('btnSessionStep'), null);
  await pad('right');
  assert.equal(cardOpen(), true, 'bouton encore enfoncé en quittant le jeu');
  assert.equal(state.selectedIndex, 1);
  await wait(1250);
  await pad('left');
  assert.equal(cardOpen(), false);
  assert.equal(state.selectedIndex, 0);
});

test('fin de partie : l’histoire est finie, Create la marque ; sinon Create ouvre le clip', async () => {
  state.gameMeta = { 'steam:1': { times: { main: 3600 } } };
  state.play = { sessions: [{ game_id: 'steam:1', title: 'Jeu 1', start: START, seconds: 3720 }], shops: {}, playnite: [] };
  state.clips = [{ id: 'c1', game: 'Jeu 1', created: START + 100, thumb: null, bytes: 1, seconds: 30 }] as never;
  await endSession();
  assert.match($('btnSessionStep')!.textContent, /Marquer comme terminé/);
  await pad('create');
  assert.equal(state.gameMeta['steam:1'].status, 'completed');
  assert.equal(cardOpen(), false);
  assert.equal(state.gameHub.open, false);

  await endSession();
  assert.match($('btnSessionStep')!.textContent, /Voir le clip/);
  await pad('create');
  assert.ok(state.viewer);
  await pad('cancel');
  Object.assign(state, { gameMeta: {}, clips: [], achievements: null, play: { sessions: [], shops: {}, playnite: [] } });
});

// --- Centre de contrôle

const ccCards = () => [...document.querySelectorAll<HTMLElement>('#quickMenuItems .quick-card')].map((el) => el.textContent.replace(/\s+/g, ' ').trim());
const launched = () => calls.filter((c) => c.cmd === 'launch_installed_game').map((c) => c.args);

async function withRecent(run: () => unknown) {
  const { games, globalProfile } = state;
  state.games = games.map((g, i) => ({ ...g, last_played_unix: i < 3 ? now() - i * DAY : 0 }));
  state.tvStatus = status(true);
  try {
    await run();
  } finally {
    Object.assign(state, { games, globalProfile, tvStatus: status(false), padBattery: null });
    if (state.quickMenu.open) await pad('guide');
  }
}

test('Centre de contrôle hors jeu : continuer, changer de jeu, puis « Rendre au Bureau »', () =>
  withRecent(async () => {
    await pad('guide');
    assert.match(ccCards()[0], /^Continuer Jeu 1 Maintenant/);
    assert.match(ccCards()[1], /^Récents Changer de jeu Jeu 2 · Jeu 3/);
    assert.match(ccCards()[2], /^Mode Télé actif Rendre au Bureau/);
    assert.equal(ccCards().length, 3);
    await pad('up', 'confirm');
    assert.equal(state.quickMenu.open, false);
    assert.deepEqual(launched(), [{ gameId: 'steam:1', targetMode: null }]);
    emit('vesper://launch', { game_id: 'steam:1', state: 'front', message: null });
  }));

test('Sélecteur hors jeu : le jeu choisi se lance tout de suite, rien à fermer', () =>
  withRecent(async () => {
    await pad('guide');
    document.querySelector<HTMLElement>('#quickMenuDock [aria-label="Sélecteur"]')!.click();
    const rows = [...document.querySelectorAll<HTMLElement>('#quickMenuItems .quick-row-label')].map((el) => el.textContent);
    assert.deepEqual(rows, ['Jeu 1', 'Jeu 2', 'Jeu 3']);
    await pad('down', 'confirm');
    assert.equal(state.confirmModal.open, false);
    assert.deepEqual(launched(), [{ gameId: 'steam:2', targetMode: null }]);
    emit('vesper://launch', { game_id: 'steam:2', state: 'front', message: null });
  }));

test('Centre de contrôle : une manette presque vide a sa carte', () =>
  withRecent(async () => {
    replies.pad_battery = { percent: 12, charging: false };
    await pad('guide');
    assert.ok(ccCards().some((text) => /12 %.*Batterie de la manette faible/.test(text)));
    assert.deepEqual(cards(), [], 'et pas un message en plus');
    delete replies.pad_battery;
  }));

test('Centre de contrôle : un disque presque plein mène au Stockage, même jamais ouvert', () =>
  withRecent(async () => {
    const drive = (letter: string, total: number, free: number) => ({ drive: `${letter}:\\`, total_bytes: total * 1e9, free_bytes: free * 1e9 });
    // 8 % d'un très grand disque, c'est encore la place de plusieurs jeux
    replies.drive_space = [drive('C', 4000, 320)];
    await pad('guide');
    assert.ok(!ccCards().some((text) => /presque plein/.test(text)));
    await pad('cancel');

    replies.drive_space = [drive('C', 1000, 60), drive('D', 1000, 40)];
    await pad('guide');
    const index = ccCards().findIndex((text) => /D: presque plein 40 Go libres/.test(text));
    assert.ok(index >= 0, ccCards().join(' / '));
    document.querySelectorAll<HTMLElement>('#quickMenuItems .quick-card')[index].click();
    await settle();
    assert.equal(state.settings.mode, 'global');
    assert.match($('settingsHead')!.textContent, /Stockage/);
    await pad('cancel');
    delete replies.drive_space;
  }));

// --- Quand ça se passe mal

test('manette perdue : le message attend son retour, et les autres ne le chassent pas', async () => {
  const { showToast } = await js('feedback');
  const { pushNotification } = await js('notifications');
  const stack = $('notifStack');
  stack!.innerHTML = '';
  const lost = () => stack!.querySelectorAll<HTMLElement>('[data-waits="pad"]:not(.leave)').length;
  pushNotification(stack, { kind: 'pad', title: 'Manette déconnectée', until_closed: 'pad' });
  pushNotification(stack, { kind: 'pad', title: 'Manette déconnectée', until_closed: 'pad' });
  assert.equal(lost(), 1, 'une seule fois');
  for (let i = 0; i < 5; i++) showToast(`Erreur ${i}`, true);
  assert.equal(lost(), 1);
  assert.equal(stack!.children.length <= 4, true);
  emit('vesper://notify-close', 'pad');
  assert.equal(lost(), 0);
  stack!.innerHTML = '';
});

// --- Vous en étiez là

test('dernière image de la partie : à l’accueil avec la note, et nulle part une fois coupée', async () => {
  state.gameMeta = { 'steam:1': { note: 'Prendre le pont' } };
  emit('vesper://moment', { game_id: 'steam:1', url: 'http://asset.localhost/m1.jpg', at: now() - 60 });
  await settle();
  const { momentOf } = await js('moments');
  assert.equal(momentOf(state.games[0]).url, 'http://asset.localhost/m1.jpg');
  assert.match($('heroNote')!.textContent, /Vous en étiez là.*Prendre le pont/);
  assert.match($('heroNote')!.innerHTML, /m1\.jpg/);
  // Bas : l'image d'abord, puis la Fiche
  await pad('down');
  assert.equal(state.gameHub.open, false);
  assert.ok($('heroNote')!.querySelector<HTMLElement>('.moment-picture.focused-row'));
  await pad('confirm');
  assert.equal($('clipViewer')!.querySelector<HTMLImageElement>('img')!.getAttribute('src'), 'http://asset.localhost/m1.jpg', 'en grand');
  assert.match($('clipViewer')!.textContent, /Vous en étiez là/);
  await pad('cancel');
  assert.equal(state.viewer, null);
  await pad('cancel');
  assert.equal(state.zone, 'cards');
  await pad('down');
  await pad('right');
  assert.deepEqual([state.zone, state.selectedIndex], ['cards', 1], 'droite repart dans les jaquettes');
  await pad('left');
  await pad('down');
  await pad('down');
  assert.match($('gameHub')!.querySelector<HTMLElement>('.hub-hero')!.innerHTML, /m1\.jpg[^]*Vous en étiez là/, 'aussi dans la Fiche');
  assert.equal($('gameHub')!.querySelector<HTMLElement>('.focused-row')!.dataset.hubAction, 'play', 'la Fiche s’ouvre toujours sur Jouer');
  await pad('up');
  assert.equal($('gameHub')!.querySelector<HTMLElement>('.focused-row')!.dataset.hubAction, 'moment');
  await pad('confirm');
  assert.equal($('clipViewer')!.querySelector<HTMLImageElement>('img')!.getAttribute('src'), 'http://asset.localhost/m1.jpg');
  await pad('cancel');
  await pad('cancel');

  const { getGlobalSettings } = await js('settings-global');
  const row = getGlobalSettings().flatMap((c: any) => c.rows || []).find((r: any) => /où vous en étiez/.test(r.label));
  row.set(false);
  await settle();
  assert.ok(calls.some((c) => c.cmd === 'forget_moments'), 'les images gardées partent du PC');
  assert.equal(momentOf(state.games[0]), null);
  assert.equal($('heroNote')!.hidden, true);
  await pad('down');
  assert.doesNotMatch($('gameHub')!.innerHTML, /m1\.jpg/);
  await pad('cancel');
  row.set(true);
  state.gameMeta = {};
});

test('la dernière image reste une vignette : derrière, l’image du jeu et sa bande-annonce', async (t) => {
  const game = state.games[0];
  const { hero_data_url } = game;
  game.hero_data_url = 'http://asset.localhost/hero.jpg';
  t.after(() => {
    game.hero_data_url = hero_data_url;
    state.moments = {};
  });
  const { stopBackdropVideo } = await js('home');
  await wait(250); // un défilement rapide retarde le fond
  stopBackdropVideo();
  t.mock.timers.enable({ apis: ['setTimeout'] });
  emit('vesper://moment', { game_id: 'steam:1', url: 'http://asset.localhost/m2.jpg', at: now() - 60 });
  assert.equal(document.querySelector<HTMLElement>('.backdrop-img.active')!.getAttribute('src'), 'http://asset.localhost/hero.jpg');
  assert.ok($('heroNote')!.querySelector<HTMLImageElement>('img[src$="m2.jpg"]'));
  const picture = $('heroNote')!.querySelector<HTMLImageElement>('img');
  showScreen('home');
  assert.equal($('heroNote')!.querySelector<HTMLImageElement>('img'), picture, 'elle ne clignote pas à chaque redessin');
  t.mock.timers.tick(1600);
  t.mock.timers.reset();
  await settle();
  assert.ok(calls.some((c) => c.cmd === 'game_trailer' && c.args.gameId === 'steam:1'));

  $('heroNote')!.querySelector<HTMLButtonElement>('button')!.click();
  assert.match($('clipViewer')!.innerHTML, /m2\.jpg/, 'à la souris aussi');
  await pad('cancel');
  await pad('down');
  await pad('down');
  assert.equal($('gameHub')!.querySelector<HTMLImageElement>('.hub-backdrop img')!.getAttribute('src'), 'http://asset.localhost/hero.jpg');
  await pad('cancel');
});

test('fin de partie : la carte attend l’accueil, et la note s’écrit dessus', async () => {
  await pad('down');
  assert.equal(state.gameHub.open, true);
  await endSession();
  assert.equal(cardOpen(), false, 'pas par-dessus la Fiche');
  await pad('cancel');
  assert.equal(cardOpen(), true);

  await wait(1250);
  await pad('west');
  assert.ok($('sessionNote'), '□ ouvre la note');
  assert.equal(window.VesperKeyboard.isOpen(), true);
  ($('sessionNote')! as HTMLInputElement).value = 'Parler au forgeron';
  $('sessionNote')!.dispatchEvent(new window.KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
  await settle();
  assert.equal(state.gameMeta['steam:1'].note, 'Parler au forgeron');
  assert.match($('sessionCard')!.textContent, /Parler au forgeron/);
  window.VesperKeyboard.handle('cancel');
  await pad('right', 'left');
  assert.equal(cardOpen(), false);
  state.gameMeta = {};
});

// --- Réglages

test('Réglages : sept catégories, une page s’ouvre et rond revient sur sa ligne', async () => {
  const { openSettings } = await js('settings');
  openSettings('global');
  const labels = [...document.querySelectorAll<HTMLElement>('.set-category')].map((el) => el.textContent);
  assert.equal(labels.length, 7, labels.join(', '));
  assert.equal(labels[4], 'Accessibilité');
  while (state.settings.category < 5) await pad('rb');
  if (state.settings.zone === 'categories') await pad('right');
  assert.equal(state.settings.row, 0);
  await pad('confirm');
  assert.equal(state.settings.page, 'storage');
  await pad('cancel');
  assert.equal(state.settings.page || null, null);
  assert.equal(state.settings.category, 5);
  assert.equal(state.settings.row, 0);
  await pad('cancel', 'cancel');
  assert.equal(state.settings.mode, null);
});

test('Accessibilité : la croix et le rond s’inversent, touches affichées comprises', async () => {
  const { prefs, setPref } = await js('prefs');
  const { padLabels } = await js('controller-help');
  const { applyTheme } = await js('theme');
  const before = padLabels(true);
  setPref('swap_confirm', true);
  try {
    assert.equal(padLabels(true).confirm, before.cancel);
    await pad('down');
    assert.equal(state.gameHub.open, true);
    await pad('confirm');
    assert.equal(state.gameHub.open, false, 'l’ancien Valider revient en arrière');
    setPref('density', 'large');
    setPref('contrast', true);
    setPref('motion', 'reduced');
    applyTheme();
    for (const name of ['size-large', 'high-contrast', 'reduced-motion']) {
      assert.ok(document.documentElement.classList.contains(name), name);
    }
  } finally {
    Object.assign(prefs, { swap_confirm: false, density: 'auto', contrast: false, motion: 'auto' });
    applyTheme();
  }
  assert.equal(document.documentElement.classList.contains('high-contrast'), false);
});
