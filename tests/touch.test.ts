// Le doigt, sur une console portable (audit n° 9) : curseurs, réveil, aides du bas, clavier, appui long
import assert from 'node:assert/strict';
import { after, beforeEach, test } from 'node:test';
import { calls, dispatchControllerAction, errors, replies, settle, state, tap, type Loose } from './helpers.js';
import { css } from './css.js';

const js = (name: string) => import(`../src/js/${name}.js`);
const { showScreen, renderStage, chooseInView } = await js('home');
const { openGameHub, closeGameHub } = await js('game-hub');
const { closeQuickMenu, openQuickMenu, showQuickPage } = await js('quick-menu');
const { closeSettings, openSettings } = await js('settings');
const { closeLaunchModeModal } = await js('launch');
const { finishArrange, startArrange } = await js('arrange');
const { closeKeyboard, refreshBattery } = await js('controller-help');
const { checkIdle, isResting, wakeUp } = await js('idle');
const { closeYear, openYear } = await js('year');
const { sayGoodNight, goodNightAction } = await js('good-night');
const { closeLibraryModal, openAddGame } = await js('library');
const { setUsingPad } = await js('feedback');
const { chooseMediaApp, loadMediaApps } = await js('media-apps');
const { closeSessionEnd, showSessionEnd } = await js('session-end');
const { t } = await js('i18n');

globalThis.Event = window.Event; // le clavier à l'écran prévient le champ
const $ = (sel: string) => window.document.querySelector<HTMLElement>(sel)!;
const apps = (...ids: string[]) => ids.map((id) => ({ id, name: id, tagline: '', accent: '#e50914', url: 'https://x', default_url: 'https://x', configurable_url: false, installed: true, launch_kind: 'web', native_path: null, control: 'pointer', needs_chrome: false, custom: false, image: '' }));
const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

type Point = { x?: number; y?: number; by?: string };
/** La page simulée ne connaît pas PointerEvent : une souris à qui l'on dit ce qui la tient */
function point(el: Element, type: string, { x = 0, y = 0, by = 'touch' }: Point = {}) {
  const e = new window.MouseEvent(type, { bubbles: true, cancelable: true, clientX: x, clientY: y, detail: type === 'click' ? 1 : 0 });
  Object.assign(e, { pointerType: by, isPrimary: true, pointerId: 1 });
  return el.dispatchEvent(e);
}
/** Le doigt se pose et se relève au même endroit */
const touch = (el: Element, at?: Point) => {
  const down = point(el, 'pointerdown', at);
  point(el, 'pointerup', at);
  point(el, 'click', at);
  return down;
};
/** Le texte d'une aide, sans celui de ses boutons dessinés */
const said = (el: HTMLElement) => [...el.childNodes].filter((n) => n.nodeType === 3).map((n) => n.textContent).join('').trim();
const hint = (inside: string, text: string) => [...window.document.querySelectorAll<HTMLElement>(`${inside} .pad-hints > span`)].find((el) => said(el) === text)!;

after(() => setTimeout(() => process.exit(), 50));

const { hasFocus } = window.document;
beforeEach(() => {
  wakeUp();
  if (state.goodNight) goodNightAction('cancel');
  closeYear();
  closeSessionEnd();
  closeKeyboard();
  closeLaunchModeModal();
  closeLibraryModal();
  closeQuickMenu();
  closeSettings();
  closeGameHub();
  finishArrange(false);
  state.batchMode = false;
  state.launching = null;
  $('#launchScreen').classList.remove('open');
  Object.assign(state.globalProfile, { handheld_mode: true, desktop_only: false, setup_completed: true });
  setUsingPad(true);
  showScreen('home', { fresh: true });
  state.zone = 'cards';
  state.selectedIndex = 0;
  renderStage();
  window.document.hasFocus = () => true;
  calls.length = 0;
});

/* D1 : les curseurs */

const wide = (el: HTMLElement) => (el.getBoundingClientRect = () => ({ left: 0, width: 100, top: 0, height: 10, right: 100, bottom: 10 }) as DOMRect);

test('luminosité au doigt : un geste interrompu garde la dernière valeur, il ne tombe pas au minimum', async () => {
  replies.set_brightness = ({ percent }: Loose) => ({ supported: true, percent });
  state.brightness = { supported: true, percent: 55 };
  openQuickMenu();
  showQuickPage('brightness');
  const slider = $('#quickMenu [data-quick-slider]');
  const { getBoundingClientRect } = window.Element.prototype;
  window.Element.prototype.getBoundingClientRect = () => ({ left: 0, width: 100, top: 0, height: 10, right: 100, bottom: 10 }) as DOMRect;
  try {
    point(slider, 'pointerdown', { x: 55 });
    await wait(50);
    point(window.document.body, 'pointermove', { x: 80 });
    point(window.document.body, 'pointercancel', { x: 0 });
    await settle();
    assert.equal(state.brightness.percent, 80);
    point(window.document.body, 'pointermove', { x: 20 });
    await settle();
    assert.equal(state.brightness.percent, 80, 'lâché, il ne suit plus le doigt');
  } finally {
    window.Element.prototype.getBoundingClientRect = getBoundingClientRect;
  }
});

test('volume de la musique au doigt : un geste interrompu ne coupe pas le son', async () => {
  const volumes: number[] = [];
  replies.music_volume = ({ delta }: Loose) => {
    volumes.push(delta);
    return null;
  };
  state.music.volume = 50;
  const bar = window.document.createElement('div');
  bar.dataset.playerAction = 'volume';
  bar.innerHTML = '<span class="apple-bar"><i></i></span><span class="apple-vol-val"></span>';
  $('#settingsView').append(bar);
  wide(bar.querySelector<HTMLElement>('.apple-bar')!);
  try {
    point(bar, 'pointerdown', { x: 60 });
    point(window.document.body, 'pointercancel', { x: 0 });
    assert.equal(bar.querySelector('.apple-vol-val')!.textContent, '60\u00a0%');
    assert.ok(volumes.every((delta) => delta > 0), `baisses demandées : ${volumes}`);
  } finally {
    bar.remove();
  }
});

test('les curseurs gardent le doigt : le navigateur n’en fait pas un défilement', () => {
  for (const name of ['.quick-slider', '.apple-volume']) {
    assert.match(css, new RegExp(`\\n${name.replace('.', '\\.')} \\{[^}]*touch-action: none`), name);
  }
});

/* D2 : l'écran de repos */

test('au repos, le premier toucher réveille l’écran et n’atteint rien dessous', () => {
  checkIdle(Date.now() + 6 * 60000);
  assert.ok(isResting());
  const poster = $('#gameRail .poster:nth-child(3)');
  const reached: string[] = [];
  for (const type of ['pointerdown', 'click']) poster.addEventListener(type, () => reached.push(type));

  touch(poster);
  assert.ok(!isResting(), 'réveillé');
  assert.deepEqual(reached, []);
  assert.equal(state.selectedIndex, 0);

  touch(poster);
  assert.equal(state.selectedIndex, 2, 'le toucher suivant agit');
  assert.ok(!calls.some((c) => /^launch/.test(c.cmd)));
});

test('un réveil au doigt n’avale pas le bouton suivant de la manette', () => {
  checkIdle(Date.now() + 6 * 60000);
  point($('#gameRail .poster'), 'pointerdown');
  point($('#gameRail .poster'), 'pointercancel');
  let clicked = 0;
  const btn = window.document.createElement('button');
  btn.onclick = () => clicked++;
  window.document.body.append(btn);
  btn.click(); // ce que fait la manette sur une fenêtre ouverte
  btn.remove();
  assert.equal(clicked, 1);
});

test('chaque toucher repousse le repos', (ctx) => {
  ctx.mock.timers.enable({ apis: ['Date'], now: Date.now() });
  wakeUp();
  ctx.mock.timers.tick(4 * 60000);
  point($('#gameRail .poster'), 'pointerdown');
  ctx.mock.timers.tick(4 * 60000);
  checkIdle();
  assert.ok(!isResting(), 'touché il y a 4 minutes');
  ctx.mock.timers.tick(2 * 60000);
  checkIdle();
  assert.ok(isResting());
  wakeUp();
});

/* D3 : toute aide affichée se touche */

test('Fiche : « Retour » ferme, « Options » s’ouvre, LB et RB changent de jeu', () => {
  openGameHub(state.games[1].id);
  const other = hint('#gameHub', t('hub.other_game'));
  touch(other.querySelector('[data-pad-btn="rb"]')!);
  assert.notEqual(state.gameHub.gameId, state.games[1].id, 'jeu suivant');
  touch(hint('#gameHub', t('hub.other_game')).querySelector('[data-pad-btn="lb"]')!);
  assert.equal(state.gameHub.gameId, state.games[1].id, 'jeu précédent');

  touch(hint('#gameHub', t('settings.back')));
  assert.equal(state.gameHub.open, false);

  openGameHub(state.games[1].id);
  touch(hint('#gameHub', t('hero.options')));
  assert.equal(state.settings.mode, 'game');
});

test('« Bonne nuit » et le bilan se quittent au doigt', () => {
  let slept = false;
  sayGoodNight(() => (slept = true));
  touch(hint('#goodNight', t('common.cancel')));
  assert.equal(state.goodNight, null);
  assert.equal(slept, false);

  openYear();
  touch(hint('#yearReview', t('common.close')));
  assert.equal(state.year, null, 'fermé, et non passé à la page suivante');
  openYear();
  state.year!.pages = Array(3).fill(state.year!.pages[0]);
  touch(hint('#yearReview', t('year.finish')));
  assert.equal(state.year!.index, 1, 'une seule page à la fois');
});

test('écran de lancement : « Revenir à Vesper » se touche', async () => {
  replies.launch_installed_game = () => new Promise(() => {});
  tap('confirm');
  await settle();
  assert.ok(state.launching);
  touch(hint('#launchScreen', t('launch.choice_leave')));
  assert.equal(state.launching, null);
});

test('accueil : Rechercher et Réglages, en bas, s’ouvrent au doigt', () => {
  touch(hint('#stageHints', t('header.settings')));
  assert.equal(state.settings.mode, 'global');
  closeSettings();
  touch(hint('#stageHints', t('header.search')));
  assert.equal(state.screen, 'library');
  assert.ok(window.VesperKeyboard.isOpen());
});

test('accueil : « Maintenir : ranger » range tout de suite, sans lancer le jeu', () => {
  touch(hint('#stageHints', t('arrange.hold')));
  assert.ok(state.arrange);
  assert.equal(state.launching, null);
});

test('à la souris, une aide marche aussi, sans faire croire à une manette', () => {
  setUsingPad(false);
  openGameHub(state.games[1].id);
  touch(hint('#gameHub', t('settings.back')), { by: 'mouse' });
  assert.equal(state.gameHub.open, false);
  assert.equal(state.usingPad, false);
});

test('une aide qui explique un geste ne se touche pas : la croix règle, rien à presser', () => {
  touch(hint('#stageHints', t('arrange.hold')));
  const move = hint('#stageHints', t('arrange.move_game'));
  assert.ok(!move.hasAttribute('data-press'));
  const before = JSON.stringify(state.layout);
  touch(move);
  assert.ok(state.arrange);
  assert.equal(JSON.stringify(state.layout), before);
});

test('les barres d’aide laissent passer le doigt jusqu’à leurs boutons', () => {
  assert.match(css, /\[data-press\] \{[^}]*pointer-events: auto/);
});

test('clavier à l’écran : ses aides se touchent aussi', () => {
  touch(hint('#stageHints', t('header.search')));
  const foot = (name: string) => $(`.vk-foot [data-pad-btn="${name}"]`);
  touch(foot('north'));
  assert.equal(($('#librarySearch') as HTMLInputElement).value, ' ');
  touch(foot('west'));
  assert.equal(($('#librarySearch') as HTMLInputElement).value, '');
  touch(foot('menu'));
  assert.ok(!window.VesperKeyboard.isOpen());
});

/* D7 : une seule barre dans la Bibliothèque */

test('Bibliothèque en portable : les grands boutons suffisent, l’aide ne les répète plus dessous', () => {
  showScreen('library', { fresh: true });
  assert.equal($('#stageHints').textContent, '');
  state.globalProfile.handheld_mode = false;
  renderStage();
  assert.notEqual($('#stageHints').textContent, '', 'sur la télé, elle reste la seule barre');
});

test('Bibliothèque en portable : quand l’aide revient, elle remplace les grands boutons au lieu de passer dessus', () => {
  // La page simulée garde sa première réponse à un `:has()` : on vérifie la règle, puis ce qu'elle regarde
  assert.match(css, /body\.handheld-mode \.library-mode:has\(\.stage-hints \[data-pad-btn\]\) \.hero-actions:not\(\.arrange-actions\) \{\s*visibility: hidden;/);
  const helped = () => window.document.querySelectorAll('.library-mode .stage-hints [data-pad-btn]').length > 0;
  showScreen('library', { fresh: true });
  assert.equal(helped(), false, 'les grands boutons sont la seule barre');
  state.batchMode = true;
  renderStage();
  assert.equal(helped(), true, 'A coche : « Jouer » serait faux');
  assert.match($('#stageHints').textContent!, new RegExp(t('home.hint.select')));
  state.batchMode = false;
  state.zone = 'header';
  state.headerIndex = 0;
  renderStage();
  assert.equal(helped(), true, 'A ouvre le bouton choisi en haut');
  assert.match($('#stageHints').textContent!, new RegExp(t('settings.back')));
});

/* D11 : les champs de texte */

test('toucher le champ Rechercher ouvre le clavier de Vesper, pas celui de Windows', () => {
  setUsingPad(false);
  showScreen('library', { fresh: true });
  const search = $('#librarySearch');
  assert.equal(touch(search), false, 'le champ ne prend pas la main : Windows ne montre pas son clavier');
  assert.ok(window.VesperKeyboard.isOpen());
  assert.ok(search.classList.contains('typing'));
});

test('à la souris, ou sur un PC de bureau, le champ reste un champ ordinaire', () => {
  showScreen('library', { fresh: true });
  assert.equal(touch($('#librarySearch'), { by: 'mouse' }), true);
  assert.ok(!window.VesperKeyboard.isOpen());
  state.globalProfile.handheld_mode = false;
  assert.equal(touch($('#librarySearch')), true);
  assert.ok(!window.VesperKeyboard.isOpen());
});

test('ajouter un jeu : chaque champ touché s’écrit avec le clavier de Vesper', () => {
  openAddGame();
  $('#btnMoreOptions').click();
  const title = $('#manualTitleInput');
  touch(title);
  assert.ok(title.classList.contains('typing'));
  const args = $('#manualArgsInput');
  touch(args);
  assert.ok(args.classList.contains('typing'));
  assert.ok(!title.classList.contains('typing'), 'un seul champ à la fois');
  assert.ok(window.VesperKeyboard.isOpen());
});

test('un réglage qui s’écrit, touché du doigt : le champ ne prend pas la main non plus', async () => {
  setUsingPad(false);
  openSettings('game', 'note');
  touch($('.set-row.focused-row'));
  await settle();
  assert.ok(window.VesperKeyboard.isOpen());
  assert.notEqual(window.document.activeElement, $('#settingsInput'));
});

const letter = (c: string) => [...window.document.querySelectorAll<HTMLElement>('.vk-key')].find((el) => el.textContent!.trim().toLowerCase() === c)!;

test('fin de partie : la note s’écrit au doigt, les lettres touchées ne ferment pas la carte', async () => {
  replies.save_game_meta = () => ({ global_profile: state.globalProfile, game_meta: {} });
  showSessionEnd({ game_id: state.games[0].id, title: state.games[0].title, seconds: 5400 });
  touch($('#btnSessionNote'));
  ($('#sessionNote') as HTMLInputElement).value = '';
  touch(letter('o'));
  touch(letter('k'));
  assert.match(($('#sessionNote') as HTMLInputElement | null)?.value ?? 'carte fermée', /ok$/i);
  touch($('.vk-hint[data-press="menu"]'));
  await settle();
  assert.ok(calls.some((c) => c.cmd === 'save_game_meta'));
  touch($('#gameRail'));
  assert.equal(window.document.body.classList.contains('session-open'), false, 'à côté, la carte se ferme toujours');
});

test('ajouter un site : le champ Nom touché mène à l’image, comme à la manette', async () => {
  replies.media_apps_list = apps('netflix');
  showScreen('media', { fresh: true });
  await loadMediaApps();
  await settle();
  chooseMediaApp(1); // après la seule application, la case Ajouter
  touch($('#btnMediaMain'));
  assert.ok($('#mediaUrl').classList.contains('typing'));
  touch($('#mediaName'));
  assert.ok($('#mediaName').classList.contains('typing'));
  touch(letter('a'));
  touch($('.vk-hint[data-press="menu"]'));
  await settle();
  assert.equal(state.confirmModal.open, true, 'la question de l’image suit');
  replies.save_media_site = () => apps('netflix', 'site');
  dispatchControllerAction('cancel', 'xbox');
  assert.equal(state.confirmModal.open, true, 'puis celle de Discord');
  dispatchControllerAction('cancel', 'xbox');
  await settle();
  assert.ok(calls.some((c) => c.cmd === 'save_media_site'), 'puis le site est ajouté');
  assert.equal(state.mediaApps.editing, false);
});

/* D12 : après un glissé, le jeu choisi est à l'écran */

/** Des jaquettes de 100 px, rangées comme à l'écran, vues par une fenêtre qui a défilé */
function layOut(rail: HTMLElement, { columns = 99, width = 500, height = 100, left = 0, top = 0 }) {
  rail.getBoundingClientRect = () => ({ left: 0, top: 0, right: width, bottom: height, width, height }) as DOMRect;
  rail.querySelectorAll<HTMLElement>('.poster').forEach((el, i) => {
    const x = (i % columns) * 100 - left;
    const y = Math.floor(i / columns) * 100 - top;
    el.getBoundingClientRect = () => ({ left: x, top: y, right: x + 100, bottom: y + 100, width: 100, height: 100 }) as DOMRect;
  });
}

test('rangée glissée au doigt : une jaquette visible est choisie, et Jouer la lance', () => {
  const rail = $('#gameRail');
  layOut(rail, { left: 300 });
  chooseInView(rail);
  assert.equal(state.selectedIndex, 4, 'la deuxième visible : la rangée n’a pas à bouger');
  state.selectedIndex = 8;
  renderStage();
  layOut(rail, { left: 0 });
  chooseInView(rail);
  assert.equal(state.selectedIndex, 3, 'en revenant, l’avant-dernière visible');
});

test('une jaquette encore à l’écran reste choisie', () => {
  const rail = $('#gameRail');
  state.selectedIndex = 3;
  renderStage();
  layOut(rail, { left: 140 });
  chooseInView(rail);
  assert.equal(state.selectedIndex, 3);
});

test('grille glissée au doigt : même colonne, première rangée visible', () => {
  showScreen('library', { fresh: true });
  const rail = $('#gameRail');
  state.selectedIndex = 1;
  renderStage();
  layOut(rail, { columns: 3, width: 300, height: 100, top: 100 });
  chooseInView(rail);
  assert.equal(state.selectedIndex, 4);
});

test('seul un glissé du doigt change le choix : la manette et la souris gardent le leur', () => {
  const rail = $('#gameRail');
  layOut(rail, { left: 300 });
  rail.dispatchEvent(new window.Event('scrollend'));
  assert.equal(state.selectedIndex, 0);
  const poster = rail.querySelector('.poster')!;
  point(poster, 'pointerdown', { by: 'mouse' });
  point(poster, 'pointercancel', { by: 'mouse' });
  rail.dispatchEvent(new window.Event('scrollend'));
  assert.equal(state.selectedIndex, 0);

  point(poster, 'pointerdown');
  point(poster, 'pointercancel'); // le navigateur prend le geste pour un défilement
  rail.dispatchEvent(new window.Event('scrollend'));
  assert.equal(state.selectedIndex, 4);
});

/* D13 : éteindre la manette */

test('« Éteindre la manette » n’est proposé que si une manette peut l’être', async () => {
  const shown = async (pads: Loose[]) => {
    replies.pad_battery = null;
    replies.pad_levels = pads;
    await refreshBattery();
    openQuickMenu();
    showQuickPage('pad');
    const { textContent } = $('#quickMenu');
    closeQuickMenu();
    return textContent!.includes(t('quick.pad.turn_off'));
  };
  assert.equal(await shown([]), false, 'la manette intégrée');
  assert.equal(await shown([{ id: 'xinput:0', name: 'Manette Xbox', battery: null, can_turn_off: false }]), false);
  assert.equal(await shown([{ id: 'xinput:0', name: 'Manette Xbox', battery: null, can_turn_off: false }, { id: 'a', name: 'DualSense', battery: null, can_turn_off: true }]), true);
});

/* D16 : l'appui long */

const HELD = 600;

test('appui long sur un jeu : son menu s’ouvre, et relâcher ne choisit rien', async () => {
  const poster = $('#gameRail .poster:nth-child(3)');
  const title = poster.getAttribute('aria-label')!;
  point(poster, 'pointerdown', { x: 50, y: 50 });
  await wait(HELD);
  assert.ok(state.launchModeModal.open);
  const body = $('#launchModeModalBody');
  assert.match(body.textContent!, new RegExp(title));
  assert.deepEqual([...body.querySelectorAll('[data-launch-choice]')].map((el) => el.textContent!.trim()), [t('hero.hub'), t('hero.options'), t('arrange.open_home')]);
  assert.equal(state.selectedIndex, 2);
  point(poster, 'pointerup', { x: 50, y: 50 });
  point(poster, 'click', { x: 50, y: 50 });
  assert.ok(state.launchModeModal.open, 'le menu reste');
  assert.equal(state.launching, null);
});

test('le menu du jeu mène à la Fiche, aux Options et au rangement', async () => {
  const pick = async (label: string) => {
    point($('#gameRail .poster:nth-child(2)'), 'pointerdown');
    await wait(HELD);
    touch([...window.document.querySelectorAll('#launchModeModalBody [data-launch-choice]')].find((el) => el.textContent!.trim() === label)!);
    await settle();
    assert.equal(state.launchModeModal.open, false);
  };
  await pick(t('hero.hub'));
  assert.ok(state.gameHub.open);
  closeGameHub();
  await pick(t('hero.options'));
  assert.equal(state.settings.mode, 'game');
  closeSettings();
  await pick(t('arrange.open_home'));
  assert.ok(state.arrange);
  assert.equal(state.arrange!.index, 1);
});

test('dans la Bibliothèque, classée d’elle-même, le menu ne propose pas de ranger', async () => {
  showScreen('library', { fresh: true });
  point($('#gameRail .poster'), 'pointerdown');
  await wait(HELD);
  assert.ok(state.launchModeModal.open);
  assert.doesNotMatch($('#launchModeModalBody').textContent!, new RegExp(t('arrange.open_home')));
});

test('glisser, lâcher vite ou poser un deuxième doigt n’ouvre pas le menu', async () => {
  const poster = $('#gameRail .poster:nth-child(2)');
  const hold = async (then: () => unknown) => {
    point(poster, 'pointerdown', { x: 50, y: 50 });
    then();
    await wait(HELD);
    assert.equal(state.launchModeModal.open, false);
  };
  await hold(() => point(poster, 'pointermove', { x: 80, y: 50 }));
  await hold(() => point(poster, 'pointercancel'));
  await hold(() => point(poster, 'pointerup', { x: 50, y: 50 }));
  await hold(() => tap('right'));
  // Un doigt tremble : quelques points ne comptent pas
  point(poster, 'pointerdown', { x: 50, y: 50 });
  point(poster, 'pointermove', { x: 54, y: 52 });
  await wait(HELD);
  assert.ok(state.launchModeModal.open);
});

test('à la souris, garder le bouton enfoncé ne change rien', async () => {
  point($('#gameRail .poster:nth-child(2)'), 'pointerdown', { by: 'mouse' });
  await wait(HELD);
  assert.equal(state.launchModeModal.open, false);
});

test('appui long sur une application : elle se range tout de suite', async () => {
  replies.media_apps_list = apps('netflix', 'twitch', 'plex');
  showScreen('media', { fresh: true });
  await loadMediaApps();
  await settle();
  const poster = $('#mediaRail .poster:nth-child(2)');
  point(poster, 'pointerdown');
  await wait(HELD);
  assert.ok(state.arrange);
  assert.equal(state.mediaApps.index, 1);
});

test('l’appui long n’ouvre pas le menu de Windows, sauf dans un champ', () => {
  const asks = (el: Element, by: string) => point(el, 'contextmenu', { by });
  assert.equal(asks($('#gameRail .poster'), 'touch'), false, 'empêché');
  assert.equal(asks($('#librarySearch'), 'touch'), true, 'Coller reste possible');
  assert.equal(asks($('#librarySearch'), 'mouse'), true);
});

test('clic droit sur un jeu : son menu, jamais celui de la page (Actualiser, Imprimer…)', () => {
  const poster = $('#gameRail .poster:nth-child(3)');
  const title = poster.getAttribute('aria-label')!;
  point(poster, 'pointerdown', { by: 'mouse' });
  assert.equal(point(poster, 'contextmenu', { by: 'mouse' }), false);
  assert.ok(state.launchModeModal.open);
  assert.match($('#launchModeModalBody').textContent!, new RegExp(title));
  assert.equal(state.selectedIndex, 2);
  closeLaunchModeModal();
  assert.equal(point($('.tv-stage'), 'contextmenu', { by: 'mouse' }), false);
  assert.equal(state.launchModeModal.open, false, 'à côté d’un jeu, rien');
});

test('un clic droit qui réveille l’écran ne fait que réveiller', () => {
  const poster = $('#gameRail .poster:nth-child(3)');
  checkIdle(Date.now() + 6 * 60000);
  assert.ok(isResting());
  point(poster, 'pointerdown', { by: 'mouse' });
  assert.equal(point(poster, 'contextmenu', { by: 'mouse' }), false);
  assert.ok(!isResting(), 'réveillé');
  assert.equal(state.launchModeModal.open, false);
});

test('le doigt sur une console portable compte comme la manette : les aides montrent ses boutons', () => {
  dispatchControllerAction('right', 'xbox');
  setUsingPad(false);
  touch($('#gameRail .poster:nth-child(2)'));
  assert.equal(state.usingPad, true);
  setUsingPad(false);
  state.globalProfile.handheld_mode = false;
  touch($('#gameRail .poster:nth-child(3)'));
  assert.equal(state.usingPad, false, 'sur un PC à écran tactile, le clavier est là');
});

/* D6 : les petites commandes. La taille réelle se mesure sur un vrai écran ; ici, aucune ne doit être oubliée */

const rule = (end: RegExp) => css.match(new RegExp(`body\\.handheld-mode :is\\(([^{}]*)\\)${end.source} \\{([^{}]*)\\}`));

test('une petite commande se touche sur 3.2rem, sans être dessinée plus grande', async () => {
  const [, small, zone] = rule(/::after/)!;
  assert.match(zone, /width: max\(100%, 3\.2rem\)/);
  assert.match(zone, /height: max\(100%, 3\.2rem\)/);
  assert.match(zone, /z-index: -1/); // derrière les boutons dessinés : « LB RB » sait lequel est touché
  const has = (sel: string) => {
    const el = $(sel);
    assert.ok(el, `${sel} n'existe pas`);
    assert.ok(el.matches(small), `${sel} est oublié`);
  };
  for (const sel of ['#detailsPeek', '#btnProfile', '.screen-tab', '.header-btn', '.row-tab', '.stage-hints [data-press]']) has(sel);
  showScreen('library');
  has('.store-tab');
  state.batchMode = true;
  renderStage();
  has('.lib-chip');
  state.batchMode = false;
  openSettings('global');
  has('#btnSettingsBack');
  closeSettings();
  openAddGame();
  has('.modal-tab');
  closeLibraryModal();
  showScreen('home');
  startArrange();
  has('.row-tabs .arrange-arrow');
});

test('les rangées d’onglets ne coupent pas la zone de leurs onglets', () => {
  assert.match(css, /body\.handheld-mode :is\(\.row-tabs, \.store-tab-list\) \{[^}]*padding-block: 0\.25rem;[^}]*margin-block: -0\.25rem;/);
});

test('un curseur du centre de contrôle se touche sur 3.2rem de haut', () => {
  const [, body] = css.match(/body\.handheld-mode \.quick-slider \{([^}]*)\}/)!;
  const [, pad] = body.match(/padding-block: ([\d.]+)rem/)!;
  const [, track] = css.match(/\.quick-slider-track \{[^}]*height: ([\d.]+)rem/)!;
  assert.ok(Number(pad) * 2 + Number(track) >= 3.2);
});

test('le volume de la musique se touche sur 3.2rem de haut', () => {
  assert.match(css, /body\.handheld-mode \.apple-volume \{[^}]*min-height: 3\.2rem;/);
});

test('un champ à écrire se touche sur 3.2rem de haut', () => {
  assert.match(css, /body\.handheld-mode :is\(\.library-search, \.form-input\) \{[^}]*height: 3\.2rem;/);
});

test('aucune erreur dans l’interface', () => {
  window.document.hasFocus = hasFocus;
  assert.deepEqual(errors, []);
});
