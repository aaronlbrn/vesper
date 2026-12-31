// Audit n° 7 (calme) : pas d'éclair noir au réveil, mode nuit sur tout l'écran, aides justes sans jeu, chiffres vrais, sons au clavier
import assert from 'node:assert/strict';
import { after, beforeEach, test } from 'node:test';
import { css } from './css.js';
import { calls, errors, replies, settle, state, tap, type Loose } from './helpers.js';

const js = (name: string) => import(`../src/js/${name}.js`);
const { checkIdle, isResting, wakeUp } = await js('idle');
const { slideIn, showScreen } = await js('home');
const { closeQuickMenu } = await js('quick-menu');
const { closeSettings, openSettings } = await js('settings');
const { closeConfirmModal, openConfirmModal } = await js('confirm');
const { closeTour, startTour } = await js('tour');
const { closeYear, openYear } = await js('year');
const { detectSessionMilestone } = await js('session-end');
const { showToast } = await js('feedback');
const { t } = await js('i18n');

const $ = (id: string) => document.getElementById(id)!;
const wait = (ms: number) => new Promise((done) => setTimeout(done, ms));
const allGames = state.games;

beforeEach(() => {
  closeSettings();
  closeYear();
  closeTour(false);
  closeConfirmModal();
  closeQuickMenu();
  state.games = allGames;
  state.play = { sessions: [], shops: {}, playnite: [] };
  showScreen('home', { fresh: true });
});

after(() => setTimeout(() => process.exit(), 50));

/** Les sons joués pendant `run` */
async function heard(run: () => unknown) {
  const played: string[] = [];
  const { play } = window.VesperSounds;
  window.VesperSounds.play = (name) => {
    played.push(name);
  };
  try {
    await run();
  } finally {
    window.VesperSounds.play = play;
  }
  return played;
}

const key = (name: string, extra?: object) =>
  document.body.dispatchEvent(new window.KeyboardEvent('keydown', { key: name, bubbles: true, cancelable: true, ...extra }));

test('réveil : l’image reste le temps du fondu, sans éclair noir', async () => {
  const { hasFocus } = document;
  document.hasFocus = () => true;
  state.tvStatus.tv_mode_active = true;
  const slides = $('restSlides');
  const slide = () => slides.append(document.createElement('img'));
  checkIdle(Date.now() + 6 * 60000);
  slide();
  $('restTitle').textContent = 'Hades II';

  wakeUp();
  assert.ok(!isResting());
  assert.equal(slides.children.length, 1, 'encore là pendant que l’écran s’efface');
  assert.equal($('restTitle').textContent, 'Hades II');
  await wait(340);
  assert.equal(slides.children.length, 0, 'puis retirée');
  assert.equal($('restTitle').textContent, '');

  // Un repos qui repart aussitôt n'est pas vidé par le réveil d'avant
  checkIdle(Date.now() + 6 * 60000);
  slide();
  wakeUp();
  checkIdle(Date.now() + 6 * 60000);
  assert.equal(slides.children.length, 0, 'repart d’un écran vide');
  slide();
  await wait(340);
  assert.equal(slides.children.length, 1);

  // Presque noir : l'image s'efface en douceur aussi
  checkIdle(Date.now() + 36 * 60000);
  assert.ok($('restScreen').classList.contains('deep'));
  assert.equal(slides.children.length, 1);
  wakeUp();
  await wait(340);
  state.tvStatus.tv_mode_active = false;
  document.hasFocus = hasFocus;
});

test('mode nuit : le voile couvre aussi le curseur, l’écran de repos et « Bonne nuit », pas le démarrage', () => {
  const layer = (selector: string) => {
    const rule = css.split(`\n${selector} {`)[1];
    assert.ok(rule, selector);
    return Number(/z-index: (\d+)/.exec(rule.split('}')[0])![1]);
  };
  const veil = layer('html::after');
  for (const under of ['.cursor', '.rest-screen', '.good-night']) assert.ok(veil > layer(under), under);
  assert.ok(veil < layer('.boot'));
});

test('changer d’écran ne passe pas par le noir', () => {
  const rail = $('gameRail');
  const { animate } = rail;
  let frames: Loose = null;
  rail.animate = ((given: Loose) => {
    frames = given;
    return { cancel() {} };
  }) as never;
  slideIn(1, ['#gameRail']);
  rail.animate = animate;
  assert.ok(frames[0].opacity >= 0.7, `départ à ${frames[0].opacity}`);
  assert.equal(frames[1].opacity, 1);
});

test('aucun jeu : les aides ne proposent que ce qui marche', async () => {
  const hints = () => [...$('stageHints').querySelectorAll('[data-pad-btn]')].map((el) => (el as HTMLElement).dataset.padBtn);
  state.games = [];
  showScreen('library', { fresh: true });
  await settle();
  assert.deepEqual(hints(), ['confirm', 'l3', 'r3', 'menu']);
  assert.match($('stageHints').textContent!, new RegExp(t('settings.choose')));
  assert.doesNotMatch($('stageHints').textContent!, new RegExp(`${t('hero.play')}|${t('hero.hub')}|${t('hero.options')}`));
  showScreen('home', { fresh: true });
  await settle();
  assert.deepEqual(hints(), ['confirm', 'l3', 'menu']);
});

test('bilan de l’année : un mois ne compte jamais plus d’heures que le total', () => {
  const start = Math.floor(new Date(new Date().getFullYear(), 0, 5, 20).getTime() / 1000);
  state.play = { sessions: [{ game_id: 'steam:1', title: 'Jeu 1', start, seconds: 11 * 3600 + 3000 }], shops: {}, playnite: [] } as never;
  openYear(new Date().getFullYear());
  let months: string | undefined;
  for (let i = 0; i < 8 && !months; i++) {
    months = document.querySelector('.year-months strong')?.textContent || undefined;
    if (!months) tap('right');
  }
  assert.equal(months, t('format.hours', { hours: 11 }), '11 h 50 jouées : 11 h, comme sur la première page');
});

test('fin de partie : le nombre de parties n’est annoncé que si Vesper les a toutes vues', () => {
  const game = allGames[0];
  const now = Math.floor(Date.now() / 1000);
  const info = { game_id: game.id, title: game.title, start_unix: now - 1500, seconds: 1500 };
  const sessions = Array.from({ length: 10 }, (_, i) => ({ game_id: game.id, title: game.title, start: now - 1500 - i * 86400, seconds: 1500 }));
  state.play = { sessions, shops: {}, playnite: [] } as never;
  assert.equal(detectSessionMilestone(info, game), t('session.milestone_sessions', { count: 10 }));
  // 60 h jouées sur Steam avant Vesper : ce n'est pas la 10e partie
  state.play = { sessions, shops: { [game.id]: { steam: 60 * 3600 } }, playnite: [] } as never;
  assert.equal(detectSessionMilestone(info, game), null);
});

test('profil : la date d’un succès n’est jamais coupée', async () => {
  const at = Math.floor(Date.now() / 1000) - 86400;
  replies.achievements_overview = {
    games: [],
    recent: [{ title: 'Seigneur', game_key: 'x', game_title: 'Armored Core VI: Fires of Rubicon', unlocked_at: at, icon: null }]
  };
  openSettings('profile');
  await settle();
  const [name, date] = [...document.querySelectorAll('.latest-tile small > span')].map((el) => el.textContent!);
  assert.equal(name, 'Armored Core VI: Fires of Rubicon');
  assert.match(date, /^· .*\d/);
  assert.match(css, /\.latest-tile small > span \{\s*flex: none;/);
});

test('au clavier, chaque écran répond avec les mêmes sons qu’à la manette', async () => {
  const { goBack } = await js('home');
  while (goBack());
  state.globalProfile.menu_sounds = true;
  assert.deepEqual(await heard(() => key('Escape')), ['open'], 'le Centre de contrôle s’ouvre');
  assert.ok(state.quickMenu.open);
  assert.deepEqual(await heard(() => key('ArrowRight')), ['move']);
  assert.deepEqual(await heard(() => key('Escape')), ['close']);
  assert.ok(!state.quickMenu.open);

  assert.deepEqual(await heard(() => key('m')), ['confirm'], 'les Réglages');
  assert.equal(state.settings.mode, 'global');
  closeSettings();

  openConfirmModal({ title: 'Titre', message: 'Texte', confirmLabel: 'Oui', onConfirm: () => {} });
  assert.deepEqual(await heard(() => key(state.confirmModal.focusIndex === 1 ? 'ArrowLeft' : 'ArrowRight')), ['move']);
  assert.deepEqual(await heard(() => key('Escape')), ['back']);
  assert.ok(!state.confirmModal.open);

  startTour();
  assert.deepEqual(await heard(() => key('ArrowRight')), ['confirm']);
  assert.deepEqual(await heard(() => key('ArrowLeft')), ['move']);
  assert.deepEqual(await heard(() => key('Escape')), ['back']);
  assert.ok(!state.tour.open);
  state.globalProfile.menu_sounds = false;
});

test('une notification coupée en deux garde une majuscule sur la seconde ligne', () => {
  showToast('Impossible de lancer ce jeu : le dossier du jeu n’existe plus sur ce disque');
  const card = $('notifStack').lastElementChild!;
  assert.match(card.textContent!, /Impossible de lancer ce jeu/);
  assert.match(card.textContent!, /Le dossier du jeu/);
  assert.deepEqual(errors, []);
});

/* « Celui-là ! », la Veilleuse et « Réduire la lumière bleue le soir » */

const { closeGameHub, gameClipsFor } = await js('game-hub');
const { isSettling, slideList, startNightLight, wakeBy } = await js('idle');
const { ambienceFits } = await js('ambience');
const { duskLevel } = await js('dusk');
const { syncDualSenseLightbar } = await js('ambilight');
const { getGlobalSettings } = await js('settings-global');
const { checkEvening } = await js('theme');
const { prefs, setPref } = await js('prefs');
const { openQuickMenu, showQuickPage } = await js('quick-menu');

/** Un écran de repos : `run` reçoit de quoi faire arriver l'image, jsdom ne la charge pas */
async function resting(run: (arrive: () => void) => unknown, minutes = 6) {
  const { hasFocus } = document;
  const { games, clips } = state;
  document.hasFocus = () => true;
  state.tvStatus.tv_mode_active = true;
  const made: HTMLImageElement[] = [];
  const { createElement } = document;
  document.createElement = ((tag: string) => {
    const el = createElement.call(document, tag);
    if (tag === 'img') made.push(el as HTMLImageElement);
    return el;
  }) as never;
  try {
    if (minutes) checkIdle(Date.now() + minutes * 60000);
    await settle();
    await run(() => made.filter((img) => img.className.startsWith('rest-slide')).at(-1)!.onload!({} as Event));
  } finally {
    document.createElement = createElement;
    wakeUp();
    closeGameHub();
    Object.assign(state, { games, clips });
    state.tvStatus.tv_mode_active = false;
    document.hasFocus = hasFocus;
  }
}

test('écran de repos : △ ouvre la fiche du jeu montré, les autres boutons ne font que réveiller', async () => {
  const [game] = allGames;
  const image = { ...game, hero_data_url: 'a.jpg' };
  state.games = [image];
  state.clips = [];
  await resting(async (arrive) => {
    arrive();
    assert.match($('restTitle').textContent!, new RegExp(`${game.title}.*${t('idle.see_game')}`));
    assert.ok($('restTitle').querySelector('[data-pad-btn="north"]'));
    tap('confirm');
    assert.ok(!isResting());
    assert.ok(!state.gameHub.open, 'réveille seulement');

    checkIdle(Date.now() + 6 * 60000);
    await settle();
    arrive();
    tap('north');
    assert.ok(!isResting());
    assert.deepEqual([state.gameHub.open, state.gameHub.gameId], [true, game.id]);
    closeGameHub();

    // Au clavier aussi
    checkIdle(Date.now() + 6 * 60000);
    await settle();
    arrive();
    key('y');
    assert.equal(state.gameHub.gameId, game.id);
    closeGameHub();

    // Une question attend dessous : le bouton ne fait que réveiller, et rien ne le promet
    openConfirmModal({ title: 'Titre', message: 'Texte', confirmLabel: 'Oui', onConfirm: () => {} });
    checkIdle(Date.now() + 6 * 60000);
    await settle();
    arrive();
    assert.doesNotMatch($('restTitle').textContent!, new RegExp(t('idle.see_game')));
    assert.ok(wakeBy('north'));
    assert.ok(state.confirmModal.open && !state.gameHub.open);
  });
});

test('une capture retrouve son jeu, même quand le dossier n’a pas gardé les « : » du nom', () => {
  const game = { ...allGames[0], title: 'Armored Core VI: Fires of Rubicon', hero_data_url: null };
  const { clips } = state;
  state.games = [game];
  state.clips = ['Armored Core VI Fires of Rubicon', 'Un jeu parti'].map((name, i) => ({ id: name, game: name, kind: 'image', path: `${i}.png`, created: 1 })) as never;
  const ids = Object.fromEntries(slideList().map((s: Loose) => [s.title, s.gameId]));
  assert.deepEqual(ids, { 'Armored Core VI Fires of Rubicon': game.id, 'Un jeu parti': null });
  assert.equal(gameClipsFor(game).length, 1, 'et la fiche du jeu montre ses captures');
  state.clips = clips;
});

test('Veilleuse : elle tient jusqu’à l’heure choisie, s’éteint en une minute, et un bouton l’arrête', async () => {
  const { calls, emit } = await import('./helpers.js');
  const screen = $('restScreen').classList;
  const asked = (cmd: string) => calls.filter((c) => c.cmd === cmd);
  const { ambience } = prefs;
  const { play } = window.VesperSounds;
  state.globalProfile.menu_sounds = true;
  prefs.ambience = true;
  prefs.saver = 'black';
  state.games = [{ ...allGames[0], hero_data_url: 'a.jpg' }];
  state.clips = [];
  await resting(async (arrive) => {
    openQuickMenu(null);
    showQuickPage('power');
    const row = (text: string) => [...document.querySelectorAll<HTMLElement>('#quickMenu .quick-row')].find((r) => r.textContent!.includes(text))!;
    row(t('timer.night_light')).click();
    assert.equal(state.quickMenu.page, 'night_light');
    assert.equal(document.querySelectorAll('#quickMenu .quick-row').length, 4);
    row('1 h 30').click();
    await settle();
    assert.deepEqual([asked('set_power_timer').at(-1)!.args.until, asked('set_power_timer').at(-1)!.args.minutes], ['night_light', 90]);
    emit('vesper://power-timer', { action: 'sleep', until: 'night_light', seconds_left: 5400 });
    assert.ok(isResting() && !state.quickMenu.open, 'tout de suite');
    assert.ok(isSettling(), 'la souris qui vient de cliquer peut encore bouger');
    arrive();
    assert.match($('restTitle').textContent!, new RegExp(allGames[0].title), 'des images, même avec un écran de veille noir');
    assert.match($('restStatus').textContent!, /1 h 30/);

    state.night = { from: null, to: null, until: Date.now() + 1e8 };
    assert.ok(ambienceFits(), 'la musique continue en mode nuit');
    assert.deepEqual(await heard(() => showToast('Raté', true)), [], 'aucun son');
    const { startedAt } = state.nightLight!;
    checkIdle(startedAt + 88 * 60000);
    assert.ok(!screen.contains('deep') && !screen.contains('dimming'), 'pas presque noir à 35 minutes');
    checkIdle(startedAt + 89 * 60000);
    assert.ok(screen.contains('dimming') && !screen.contains('deep'));
    checkIdle(startedAt + 90 * 60000);
    assert.ok(screen.contains('deep'));
    assert.ok(!ambienceFits());
    emit('vesper://power-timer', null);
    checkIdle(startedAt + 91 * 60000);
    assert.ok(isResting(), 'reste noir pendant que le PC s’endort');
    tap('right');
    assert.ok(!isResting() && !state.nightLight && !screen.contains('dimming'));
    assert.ok(!ambienceFits(), 'le mode nuit reprend');
    state.night = null;

    // Quelqu'un est là avant la fin : le PC ne s'endort plus
    await startNightLight(30);
    emit('vesper://power-timer', { action: 'sleep', until: 'night_light', seconds_left: 1800 });
    const cancelled = asked('cancel_power_timer').length;
    tap('cancel');
    assert.equal(asked('cancel_power_timer').length, cancelled + 1);
    assert.ok(!isResting() && !state.powerTimer && !state.nightLight);

    // Un jeu est ouvert : elle ne se propose pas
    openQuickMenu('Jeu 1');
    showQuickPage('power');
    assert.equal(row(t('timer.night_light')), undefined);
    closeQuickMenu();
  }, 0);
  window.VesperSounds.play = play;
  prefs.ambience = ambience;
  prefs.saver = 'images';
  state.globalProfile.menu_sounds = false;
});

test('« Réduire la lumière bleue le soir » : jamais d’office, en une heure, jusqu’à 8 h', async () => {
  const root = document.documentElement;
  const at = (hours: number, minutes = 0) => Math.round(duskLevel(new Date(2026, 11, 25, hours, minutes)) * 100) / 100;
  assert.equal(prefs.dusk, 'off');
  assert.deepEqual([at(3), at(21), at(23)], [0, 0, 0]);
  setPref('dusk', '21');
  assert.deepEqual([at(20, 59), at(21), at(21, 30), at(22), at(0), at(7, 59), at(8), at(14)], [0, 0, 0.5, 1, 1, 1, 0, 0]);
  setPref('dusk', '23');
  assert.deepEqual([at(22), at(23, 45), at(0, 30), at(8)], [0, 0.75, 1, 0]);

  // Dans les Réglages : une ligne, et l'heure choisie se montre avant de valider
  const row = getGlobalSettings().flatMap((c: Loose) => c.rows).find((r: Loose) => r.id === 'dusk');
  assert.deepEqual(row.options.map((o: Loose) => o.value), ['off', '18', '19', '20', '21', '22', '23']);
  const bars = () => calls.filter((c: Loose) => c.cmd === 'pad_dualsense_lightbar').map((c: Loose) => [c.args.r, c.args.g, c.args.b]);
  syncDualSenseLightbar(200, 100, 50);
  const now = Date.now;
  Date.now = () => new Date(2026, 11, 25, 15).getTime();
  try {
    row.preview('20');
    assert.ok(root.classList.contains('dusk'));
    assert.equal(root.style.getPropertyValue('--dusk'), '1.000');
    assert.ok(window.VesperSounds.volume < 0.5, 'les sons aussi');
    await wait(160);
    assert.deepEqual(bars().at(-1), [100, 42, 16], 'la barre lumineuse aussi');
    row.cancelPreview();
    assert.equal(root.style.getPropertyValue('--dusk'), '0.000');
    checkEvening();
    assert.ok(!root.classList.contains('dusk'), 'le voile est retiré une fois effacé');
    assert.equal(window.VesperSounds.volume, 1);
    Date.now = () => new Date(2026, 11, 25, 23, 30).getTime();
    checkEvening();
    assert.equal(root.style.getPropertyValue('--dusk'), '0.500');
    await wait(160);
    assert.deepEqual(bars().at(-1), [150, 71, 33]);
    state.tvStatus.active_game_title = 'Hades II';
    Date.now = () => new Date(2026, 11, 25, 23, 45).getTime();
    const before = bars().length;
    checkEvening();
    await wait(160);
    assert.equal(bars().length, before, 'pendant un jeu, la barre est à lui');
  } finally {
    Date.now = now;
    state.tvStatus.active_game_title = null;
    setPref('dusk', 'off');
    checkEvening();
    checkEvening();
  }
  assert.match(css, /html\.dusk\.over-game::before \{\s*display: none;/, 'jamais sur un jeu');
  assert.deepEqual(errors, []);
});
