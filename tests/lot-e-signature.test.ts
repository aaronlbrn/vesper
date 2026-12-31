// Lot E (audit n° 5) : U1 aperçu live, U2 pastille/compteur, U3 notif actionnable, U4 vignette/note, U5 continuité, U7 repos OLED, W1 jalons, W2 profil, W3 clavier rapide, C7 ours vivant, W4 ciel boot
import assert from 'node:assert/strict';
import { after, afterEach, beforeEach, test } from 'node:test';
import { calls, dispatchControllerAction, press, replies, state } from './helpers.js';
import { css } from './css.js';

const js = (name: string) => import(`../src/js/${name}.js`);
const { closeSettings, openSettings } = await js('settings');
const { cancelHold, startHold } = await js('arrange');
const { renderStage, showScreen } = await js('home');
const { applyUpdates } = await js('updates');
const { closeLaunchScreen, launchGame } = await js('launch');
const { closeSetupWizard, goTo, openSetupWizard, renderSetupWizard } = await js('setup');
const { checkIdle, renderRestStatus, slideList, wakeUp } = await js('idle');
const { closeSessionEnd, detectSessionMilestone, showSessionEnd } = await js('session-end');
const { switchPlayer } = await js('players');
const { sayGoodNight, goodNightAction } = await js('good-night');
const { bootSkyTone } = await js('boot');
const { applyTheme } = await js('theme');
const { setPref } = await js('prefs');

after(() => setTimeout(() => process.exit(), 50));

const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));
const { hasFocus } = document;

beforeEach(() => {
  closeSettings();
  closeLaunchScreen();
  closeSetupWizard();
  closeSessionEnd();
  if (state.goodNight) goodNightAction('cancel');
  if (window.VesperKeyboard.isOpen()) window.VesperKeyboard.close();
  cancelHold();
  wakeUp();
  setPref('motion', 'full');
  setPref('backdrop', 'game');
  state.profile = { id: 'owner', name: 'Joueur 1', color: '#4d96ff', avatar: null, theme: 'nuit', look: null };
  state.players = [
    { id: 'owner', name: 'Joueur 1', color: '#4d96ff', avatar: null, theme: 'nuit', look: null },
    { id: 'p-2', name: 'Alex', color: '#ff6b6b', avatar: null, theme: 'crepuscule', look: null }
  ];
  applyTheme();
  state.moments = {};
  state.updates = [];
  state.music.now = null;
  state.play = { sessions: [], shops: {}, playnite: [] };
  state.tvStatus.tv_mode_active = false;
  state.globalProfile.desktop_launch_mode = 'desktop';
  showScreen('home', { fresh: true });
});

afterEach(() => {
  closeSettings();
  closeLaunchScreen();
  closeSetupWizard();
  closeSessionEnd();
  if (state.goodNight) goodNightAction('cancel');
  if (window.VesperKeyboard.isOpen()) window.VesperKeyboard.close();
  cancelHold();
  wakeUp();
  document.hasFocus = hasFocus;
});

test('U1 : parcourir Thème et Fond prévisualise en direct et Annuler restaure', async () => {
  openSettings('global', 'theme');
  await press('confirm');
  assert.ok(state.settings.picker, 'tiroir de choix ouvert');
  const initialAccent = document.documentElement.style.getPropertyValue('--accent');
  assert.equal(initialAccent, '#7db4ff');

  await press('down');
  assert.equal(document.documentElement.style.getPropertyValue('--accent'), '#ffa27c', 'aperçu Crépuscule immédiat');
  assert.equal(state.profile.theme, 'nuit', 'profil non modifié avant validation');

  await press('cancel');
  assert.equal(document.documentElement.style.getPropertyValue('--accent'), '#7db4ff', 'thème initial restauré');
});

test('U2 : pastille « Ranger… » au maintien, fondu #rowTabs et compteur de rail', async () => {
  // Crée un faux #cursor si absent
  let ring = document.getElementById('cursor');
  if (!ring) {
    ring = document.createElement('div');
    ring.id = 'cursor';
    document.body.appendChild(ring);
  }
  assert.equal(startHold(), true);
  const pill = ring.querySelector<HTMLElement>('.cursor-hold-pill');
  assert.ok(pill, 'pastille ajoutée au curseur');
  assert.match(pill.textContent, /Ranger/);
  cancelHold();
  assert.equal(ring.querySelector<HTMLElement>('.cursor-hold-pill'), null, 'pastille retirée au relâchement');

  const counter = document.getElementById('rowCounter');
  assert.ok(counter && !counter.hidden, 'compteur visible sur l’accueil');
  assert.match(counter.textContent, /^1 \/ \d+$/);
  await press('right');
  assert.match(counter.textContent, /^2 \/ \d+$/);

  assert.match(css, /\.row-tabs\.more-before/);
});

test('U3 : la notification de fin de téléchargement inclut jaquette et action Jouer', async () => {
  const game = state.games[0];
  game.cover_data_url = 'vesper-art://cover/1';
  state.updates = [{ game_id: game.id, title: game.title, store: 'steam', state: 'downloading', progress: 0.9, new_install: false } as never];
  state.pendingUndo = null;
  replies.launch_installed_game = { games: state.games };

  applyUpdates([]);
  assert.ok(state.pendingUndo && typeof (state.pendingUndo as { run: unknown }).run === 'function', 'action rapide Jouer enregistrée');
  const card = document.querySelector<HTMLElement>('#notifStack .ps-notif:last-child');
  assert.ok(card, 'notification affichée');
  assert.ok(card.querySelector<HTMLImageElement>('img[src="vesper-art://cover/1"]'), 'jaquette du jeu présente');
  assert.match(card.textContent, /Jouer/);
});

test('U4 : vignette « Vous en étiez là » au lancement et édition de note sur place avec □', async () => {
  const game = state.games[0];
  state.moments[game.id] = { url: 'vesper-art://moment/1', at: Math.floor(Date.now() / 1000) - 60 };
  renderStage();

  // Zone moment + □ : ouvre le champ de note directement à l'accueil
  state.zone = 'moment';
  dispatchControllerAction('west', 'playstation', false);
  const input = (document.getElementById('heroNoteInput') as HTMLInputElement | null);
  assert.ok(input, 'champ de note ouvert directement sur la vignette');
  window.VesperKeyboard.close();

  // Écran de lancement avec vignette
  replies.launch_installed_game = { games: state.games };
  await launchGame(game);
  const thumb = document.querySelector<HTMLElement>('#launchScreen .launch-recap.has-thumb .launch-recap-thumb');
  assert.ok(thumb, 'vignette présente dans .launch-recap');
  assert.equal(thumb.getAttribute('src'), 'vesper-art://moment/1');
});

test('U5 : transition directionnelle des étapes de l’assistant et continuité Accueil → Fiche', () => {
  const animated: any[] = [];
  const body = document.getElementById('setupBody');
  const origAnimate = body!.animate;
  body!.animate = ((frames: any, opts: any) => {
    animated.push({ frames, opts });
    return { cancel() {}, finished: Promise.resolve() };
  }) as never;
  try {
    openSetupWizard('tv');
    assert.equal(animated.length, 0, 'pas de glissement à l’ouverture initiale');
    goTo('sound');
    renderSetupWizard();
    assert.equal(animated.length, 1, 'glissement avant au changement d’étape');
    assert.match(animated[0].frames[0].transform, /translateX\(2\.8rem\)/);
  } finally {
    body!.animate = origAnimate;
  }

  assert.match(css, /body\.hub-open \.tv-stage/);
});

test('U7 : écran d’attente OLED : date de capture, ligne de statut et fondu d’horloge', () => {
  state.clips = [{ id: 'c1', kind: 'image', path: 'vesper-art://clip/1', game: 'Hades', created: 1734134400 } as never];
  const slides = slideList();
  assert.equal(slides[0].isShot, true);
  assert.equal(slides[0].created, 1734134400);

  document.hasFocus = () => true;
  state.tvStatus.tv_mode_active = true;
  state.music.now = { playing: true, title: 'Ori', artist: 'Gareth Coker' } as never;
  const screen = document.getElementById('restScreen');
  screen!.classList.add('visible');
  renderRestStatus();
  const statusEl = document.getElementById('restStatus');
  assert.equal(statusEl!.hidden, false);
  assert.match(statusEl!.textContent, /Ori — Gareth Coker/);

  // Déplacement d'horloge avec fondu .fading
  checkIdle(Date.now() + 10 * 60 * 1000);
  assert.ok(document.getElementById('restClock')!.classList.contains('fading'));
});

test('W1 : détection de jalons locaux sur la carte de Fin de partie', () => {
  const game = state.games[0];
  const now = Math.floor(Date.now() / 1000);
  // Cap des 10 h franchi pendant cette session de 2 h
  state.play = {
    sessions: [
      { game_id: game.id, title: game.title, start: now - 50000, seconds: 9 * 3600 },
      { game_id: game.id, title: game.title, start: now - 7200, seconds: 2 * 3600 }
    ],
    shops: {},
    playnite: []
  };
  const m1 = detectSessionMilestone({ game_id: game.id, title: game.title, start_unix: now - 7200, seconds: 2 * 3600 }, game);
  assert.match(m1 || '', /10 h/);

  // Record de session
  state.play = {
    sessions: [
      { game_id: game.id, title: game.title, start: now - 90000, seconds: 1200 },
      { game_id: game.id, title: game.title, start: now - 50000, seconds: 1800 },
      { game_id: game.id, title: game.title, start: now - 3600, seconds: 3600 }
    ],
    shops: {},
    playnite: []
  };
  const m2 = detectSessionMilestone({ game_id: game.id, title: game.title, start_unix: now - 3600, seconds: 3600 }, game);
  assert.match(m2 || '', /record/i);

  showSessionEnd({ game_id: game.id, title: game.title, start_unix: now - 3600, seconds: 3600 });
  assert.ok(document.querySelector<HTMLElement>('#sessionCard .session-milestone'), 'jalon affiché sur la carte');
});

test('W2 : changer de joueur joue le voile coloré et un flash DualSense', async () => {
  replies.switch_player = {
    players: state.players,
    active_player: 'p-2',
    favorite_game_ids: [],
    collections: [],
    layout: {}
  };
  const before = calls.length;
  await switchPlayer('p-2');
  const veil = document.getElementById('profileVeil');
  assert.ok(veil && veil.classList.contains('active'), 'voile coloré actif');
  assert.equal(veil.style.getPropertyValue('--profile-color'), '#ff6b6b');
  await wait(160);
  const ledCall = calls.slice(before).filter((c) => c.cmd === 'pad_dualsense_lightbar').at(-1);
  assert.ok(ledCall, 'flash DualSense envoyé');
});

test('W3 : clavier rapide (barre d’adresse, curseur L1/R1, répétition □ gardée)', () => {
  let value = '';
  let cursorPos = 0;
  window.VesperKeyboard.open({
    value: 'site',
    address: true,
    onInput: (v, c) => {
      value = v;
      cursorPos = c;
    },
    onCursor: (c) => {
      cursorPos = c;
    }
  });
  const snippets = [...document.querySelectorAll<HTMLElement>('#vesperKeyboard .vk-key-snippet')].map((el) => el.textContent);
  assert.deepEqual(snippets, ['https://', '.com', '.fr', '.tv', '.org']);

  // L1 recule le curseur de 2 crans ('si|te'), le second en restant appuyé
  dispatchControllerAction('lb', 'playstation');
  dispatchControllerAction('lb', 'playstation', true);
  assert.equal(cursorPos, 2);
  window.VesperKeyboard.handle('confirm'); // lettre 'a' (position par défaut inchangée)
  assert.equal(value, 'siate');
  assert.equal(cursorPos, 3);

  // Clic sur '.fr' après être revenu à la fin (R1, le second en restant appuyé)
  dispatchControllerAction('rb', 'playstation');
  dispatchControllerAction('rb', 'playstation', true);
  document.querySelectorAll<HTMLElement>('#vesperKeyboard .vk-key-snippet')[2].click();
  assert.equal(value, 'siate.fr');

  // Maintien □ (held: true) : efface dans le clavier
  dispatchControllerAction('west', 'playstation', true);
  assert.equal(value, 'siate.f');

  // Hors du clavier, held: true sur west est ignoré (ne bascule pas le favori en boucle)
  window.VesperKeyboard.close();
  const favBefore = [...state.favoriteGameIds];
  dispatchControllerAction('west', 'playstation', true);
  assert.deepEqual(state.favoriteGameIds, favBefore);
});

test('clavier : L2 maintenu ne change les majuscules qu’une fois', () => {
  let value = '';
  window.VesperKeyboard.open({ onInput: (v) => (value = v) });
  dispatchControllerAction('lt', 'playstation');
  dispatchControllerAction('lt', 'playstation', true);
  window.VesperKeyboard.handle('confirm');
  assert.equal(value, 'A');
});

test('clavier : R2 maintenu ne change la page de symboles qu’une fois', () => {
  const keys = () => document.querySelector<HTMLElement>('#vesperKeyboard .vk-keys')!.textContent;
  window.VesperKeyboard.open({});
  const letters = keys();
  dispatchControllerAction('rt', 'playstation');
  const symbols = keys();
  assert.notEqual(symbols, letters);
  dispatchControllerAction('rt', 'playstation', true);
  assert.equal(keys(), symbols);
});

test('L1 ou R1 maintenu hors du clavier ne fait pas défiler les écrans', () => {
  const before = state.screen;
  for (const button of ['lb', 'rb']) {
    dispatchControllerAction(button, 'playstation', true);
    assert.equal(state.screen, before, button);
  }
});

test('C7 & W4 : ours sur « Bonne nuit », ours endormi en Mode nuit et ciel de boot horaire', () => {
  sayGoodNight(async () => {});
  const bear = document.querySelector<HTMLElement>('#goodNight .good-night-bear');
  assert.ok(bear, 'ours présent sur l’écran Bonne nuit');
  assert.ok(bear.querySelector<HTMLElement>('.gn-awake') && bear.querySelector<HTMLElement>('.gn-asleep'));

  assert.ok(document.querySelector<HTMLElement>('.brand-bear .brand-bear-eyes-awake'));
  assert.ok(document.querySelector<HTMLElement>('.brand-bear .brand-bear-eyes-asleep'));

  assert.equal(bootSkyTone(new Date(2026, 0, 15, 7, 0)), 'dawn');
  assert.equal(bootSkyTone(new Date(2026, 5, 15, 14, 0)), 'day');
  assert.equal(bootSkyTone(new Date(2026, 9, 15, 20, 0)), 'dusk');
  assert.equal(bootSkyTone(new Date(2026, 11, 23, 23, 30)), 'night');
});
