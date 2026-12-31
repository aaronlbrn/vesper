import assert from 'node:assert/strict';
import { after, beforeEach, test } from 'node:test';
import { calls, dispatchControllerAction, emit, errors, press, replies, settle, state, tap } from './helpers.js';
import type { Loose } from './helpers.js';
import { css } from './css.js';

const $ = (id: string) => document.getElementById(id);
const toast = () => $('toast')!.textContent;
const last = (cmd: string) => calls.filter((c) => c.cmd === cmd).at(-1)?.args;
const pad = async (...actions: string[]) => {
  for (const action of actions) tap(action);
  await settle();
};
const status = (active: boolean, ...notes: string[]) => ({ tv_mode_active: active, stream_mode_active: false, pending_crash_recovery: false, active_game_title: null, last_actions: notes });

beforeEach(() => {
  calls.length = 0;
  state.tvStatus = status(false);
  state.zone = 'cards';
  state.selectedIndex = 0;
});
after(() => setTimeout(() => process.exit(), 50));

// --- Lancement d'un jeu

test('depuis le Bureau, Vesper demande où jouer', async () => {
  replies.launch_installed_game = null;
  await pad('confirm');
  assert.equal(state.launchModeModal.open, true);
  assert.equal(last('launch_installed_game'), undefined, 'rien ne part avant le choix');
  await pad('down', 'confirm');
  assert.deepEqual(last('launch_installed_game'), { gameId: 'steam:1', targetMode: 'desktop' });
  assert.ok($('launchScreen')!.classList.contains('open'));

  // Un second appui ne relance pas le jeu
  await pad('confirm');
  assert.equal(calls.filter((c) => c.cmd === 'launch_installed_game').length, 1);

  emit('vesper://launch', { game_id: 'steam:1', state: 'front', message: null });
  assert.equal(state.launching, null);
  assert.ok(!$('launchScreen')!.classList.contains('open'));
});

test('annuler le choix ne lance rien', async () => {
  await pad('confirm', 'cancel');
  assert.equal(state.launchModeModal.open, false);
  assert.equal(last('launch_installed_game'), undefined);
});

test('déjà sur la télé : le jeu part sans question', async () => {
  state.tvStatus = status(true);
  await pad('confirm');
  assert.deepEqual(last('launch_installed_game'), { gameId: 'steam:1', targetMode: null });
  await pad('cancel');
  assert.equal(state.launching, null);
  assert.ok(last('leave_launch') === undefined && calls.some((c) => c.cmd === 'leave_launch'));
});

test('un jeu qui attend une réponse propose de l’afficher', async () => {
  state.tvStatus = status(true);
  await pad('confirm');
  emit('vesper://launch', { game_id: 'steam:1', state: 'waiting', message: 'Steam attend une réponse' });
  assert.match($('launchScreen')!.textContent, /Steam attend une réponse/);
  await pad('confirm');
  assert.ok(calls.some((c) => c.cmd === 'show_launcher'));
  await pad('right', 'confirm');
  assert.equal(state.launching, null);
});

test('la boutique cachée près de l’horloge s’ouvre quand on demande à la voir', async () => {
  state.tvStatus = status(true);
  await pad('confirm');
  emit('vesper://launch', { game_id: 'steam:1', state: 'slow', message: 'Steam attend une réponse' });
  replies.show_launcher = () => Promise.reject('Aucune fenêtre à afficher pour le moment.');
  const game = state.games.find((g) => g.id === 'steam:1')!;
  try {
    await pad('confirm');
    assert.deepEqual(last('open_launcher'), { store: 'steam' });
    assert.deepEqual(last('set_pointer'), { on: true });
    assert.notEqual(state.launching, null, 'le jeu démarre toujours');

    // Un jeu sans boutique : rien d'autre à montrer
    calls.length = 0;
    game.store_id = 'manual';
    await pad('confirm');
    assert.equal(last('open_launcher'), undefined);
    assert.equal(toast(), 'Aucune fenêtre à afficher pour le moment.');
  } finally {
    game.store_id = 'steam';
    delete replies.show_launcher;
    errors.length = 0;
    await pad('cancel');
  }
});

test('un lancement raté reste à l’écran, dit pourquoi, et propose de quoi s’en sortir', async () => {
  state.tvStatus = status(true);
  replies.launch_installed_game = () => Promise.reject('Steam est introuvable.');
  await pad('confirm');
  const screen = $('launchScreen');
  assert.ok(screen!.classList.contains('open'), 'l’écran reste');
  assert.match(screen!.textContent, /Le jeu n’a pas démarré/);
  assert.match(screen!.textContent, /Steam est introuvable/);
  const labels = () => [...screen!.querySelectorAll<HTMLElement>('[data-launch]')].map((b) => b.textContent);
  assert.deepEqual(labels(), ['Réessayer', 'Ouvrir steam']);

  // Réessayer relance le même jeu
  calls.length = 0;
  await pad('confirm');
  assert.equal(last('launch_installed_game').gameId ?? last('launch_installed_game').game_id, 'steam:1');

  // L'autre bouton ouvre la boutique, et la manette tient la souris
  await pad('right', 'confirm');
  assert.deepEqual(last('open_launcher'), { store: 'steam' });
  assert.deepEqual(last('set_pointer'), { on: true });
  assert.equal(state.launching, null);

  // Un jeu qui démarre déjà n'est pas un échec
  replies.launch_installed_game = () => Promise.reject('busy:Ce jeu démarre déjà.');
  await pad('confirm');
  assert.equal(state.launching, null);
  assert.equal(toast(), 'Ce jeu démarre déjà.');
  assert.equal(errors.splice(0).length, 3);
  replies.launch_installed_game = null;
});

// --- Passage sur la télé

for (const [store, name, button, command, args] of [
  ['rockstar', 'Rockstar Games', 'Ouvrir Rockstar Games', 'open_launcher', { store: 'rockstar' }],
  ['hoyoplay', 'HoYoPlay', 'Ouvrir HoYoPlay', 'open_launcher', { store: 'hoyoplay' }],
  ['publisher', 'Launcher officiel', 'Ouvrir son launcher', 'open_own_launcher', { gameId: 'steam:1' }]
] as const) test(`un jeu ${name} qui ne démarre pas : son launcher s’ouvre d’ici`, async () => {
  state.tvStatus = status(true);
  const game = state.games.find((g) => g.id === 'steam:1')!;
  const { store_id, store_name } = game;
  Object.assign(game, { store_id: store, store_name: name });
  replies.launch_installed_game = () => Promise.reject('Raté.');
  try {
    await pad('confirm');
    const labels = [...$('launchScreen')!.querySelectorAll<HTMLElement>('[data-launch]')].map((b) => b.textContent);
    assert.deepEqual(labels, ['Réessayer', button]);
    await pad('right', 'confirm');
    assert.deepEqual(last(command), args);
    assert.equal(state.launching, null);
  } finally {
    Object.assign(game, { store_id, store_name });
    delete replies.launch_installed_game;
    errors.length = 0;
  }
});

test('aller sur la télé, puis revenir au Bureau', async () => {
  $('toast')!.textContent = '';
  replies.activate_tv_mode = status(true);
  replies.restore_desktop_now = status(false);
  $('btnToggleTvMode')!.click();
  assert.ok(state.busyMessage, 'les boutons sont bloqués pendant la bascule');
  await pad('right');
  assert.equal(state.busyMessage, null);
  assert.equal(state.selectedIndex, 0);
  assert.equal(state.tvStatus.tv_mode_active, true);
  assert.equal(toast(), '', 'tout va bien : rien à dire');
  $('btnToggleTvMode')!.click();
  await settle();
  assert.equal(state.tvStatus.tv_mode_active, false);
  assert.equal(toast(), '');
  // Le moteur garde pour ses journaux ce qui se passe comme prévu : une phrase en anglais technique est remplacée, une phrase traduite passe telle quelle
  emit('vesper://tv-state', status(true, 'HDR is not supported by this screen', 'Son : refusé'));
  assert.equal(toast(), 'Un problème est survenu. Réessayez. · Son : refusé');
});

test('accueil laissé sur la télé : l’écran se repose, le premier appui ne fait que le réveiller', async () => {
  const { checkIdle, isResting } = await import('../src/js/idle.js');
  const later = (minutes: number) => Date.now() + minutes * 60000;
  document.hasFocus = () => true;
  checkIdle(later(6));
  assert.equal(isResting(), false, 'au Bureau, jamais');
  state.tvStatus = status(true);
  checkIdle(Date.now());
  checkIdle(later(4));
  assert.equal(isResting(), false);
  checkIdle(later(6));
  assert.equal(isResting(), true);
  await pad('confirm');
  assert.equal(isResting(), false);
  assert.equal(last('launch_installed_game'), undefined, 'le jeu choisi n’est pas lancé');

  document.hasFocus = () => false;
  checkIdle(later(20));
  assert.equal(isResting(), false, 'un jeu est devant');
});

test('le pointeur se cache à la manette et revient avec la souris', async () => {
  const hidden = () => document.documentElement.classList.contains('no-pointer');
  await pad('right');
  assert.equal(hidden(), true);
  const move = new window.Event('mousemove');
  Object.assign(move, { movementX: 3, movementY: 0 });
  window.dispatchEvent(move);
  assert.equal(hidden(), false);
});

test('télé absente : le message s’affiche et Vesper reste utilisable', async () => {
  replies.activate_tv_mode = () => Promise.reject('Télé non détectée');
  $('btnToggleTvMode')!.click();
  await settle();
  assert.equal(toast(), 'Télé non détectée');
  assert.equal(state.busyMessage, null);
  assert.equal(state.tvStatus.tv_mode_active, false);
  errors.length = 0;
});

// --- Ajout de jeux

const type = (id: string, value: any) => {
  ($(id)! as HTMLInputElement).value = value;
  $(id)!.dispatchEvent(new window.Event('input', { bubbles: true }));
};

test('ajouter un jeu à la main', async () => {
  const added = { ...state.games[0], id: 'manual:1', store_id: 'manual', title: 'Celeste' };
  replies.add_manual_game = {
    library: { games: [added, ...state.games], stores: state.stores },
    settings: { manual_games: [{ id: 'manual:1', title: 'Celeste', exe_path: 'D:\\Celeste.exe' }] }
  };
  $('btnAddGame')!.click();
  assert.equal(state.libraryModal.open, true);
  $('btnMoreOptions')!.click();
  type('manualExeInput', 'D:\\Celeste.exe');
  type('manualTitleInput', 'Celeste');
  $('btnSubmitManualForm')!.click();
  await settle();
  const { input } = last('add_manual_game');
  assert.equal(input.title, 'Celeste');
  assert.equal(input.exe_path, 'D:\\Celeste.exe');
  assert.ok(state.games.some((g) => g.id === 'manual:1'));
  assert.equal(state.manualGames.length, 1);
});

test('la saisie survit au changement d’onglet, et un nom piégé reste du texte', async () => {
  const { openLibraryModal, closeLibraryModal } = await import('../src/js/library.js');
  openLibraryModal('form', null);
  $('btnMoreOptions')!.click();
  type('manualTitleInput', '<img src=x onerror=alert(1)>"');
  await press('rb');
  assert.equal(state.libraryModal.tab, 'folders');
  await press('lb');
  assert.equal(($('manualTitleInput')! as HTMLInputElement).value, '<img src=x onerror=alert(1)>"');
  assert.equal(document.querySelectorAll<HTMLImageElement>('#libraryModalBody img').length, 0);
  closeLibraryModal();
});

test('réafficher un jeu masqué', async () => {
  const { openLibraryModal, closeLibraryModal } = await import('../src/js/library.js');
  state.games[1].hidden = true;
  const { id } = state.games[1];
  replies.set_game_hidden = {
    library: { games: state.games.map((g) => ({ ...g, hidden: false })), stores: state.stores },
    settings: {}
  };
  openLibraryModal('hidden', null);
  document.querySelector<HTMLElement>(`[data-unhide-id="${id}"]`)!.click();
  await settle();
  assert.deepEqual(last('set_game_hidden'), { gameId: id, hidden: false });
  assert.ok(state.games.every((g) => !g.hidden));
  closeLibraryModal();
});

test('retirer un jeu demande confirmation, « Annuler » d’abord', async () => {
  const { openRemoveManualConfirm } = await import('../src/js/library.js');
  const game = { id: 'manual:1', title: 'Celeste' };
  replies.remove_manual_game = { library: { games: state.games.filter((g) => g.id !== game.id), stores: state.stores }, settings: {} };
  openRemoveManualConfirm(game as never);
  await pad('confirm');
  assert.equal(state.confirmModal.open, false);
  assert.equal(last('remove_manual_game'), undefined);
  openRemoveManualConfirm(game as never);
  await pad('right', 'confirm');
  assert.deepEqual(last('remove_manual_game'), { id: 'manual:1' });
});

test('la console affichée disparaît avec son dernier jeu : retour à « Tous »', async () => {
  const { renderStage } = await import('../src/js/home.js');
  const { games, stores } = state;
  state.screen = 'library';
  state.activeFilter = 'emu-snes';
  state.games = games.filter((g) => g.store_id !== 'emu-snes');
  state.stores = stores.filter((s) => s.id !== 'emu-snes');
  renderStage();
  assert.equal(state.activeFilter, 'all');
  Object.assign(state, { games, stores, screen: 'home' });
  renderStage();
});

// --- Premier démarrage

const screenOf = (id: string, extra?: object) => ({ id, name: id, label: id, is_active: true, current_width: 3840, current_height: 2160, current_hz: 60, resolutions: ['3840x2160'], refresh_rates: [120, 60], ...extra });

async function firstRun(displays: any, audio_outputs: any[] = []) {
  const { openSetupWizard } = await import('../src/js/setup.js');
  replies.refresh_hardware = { displays, audio_outputs, xinput_controllers: 1 };
  Object.assign(state.globalProfile, { setup_completed: false, tour_completed: true, desktop_only: false, handheld_mode: false });
  state.hardware.displays = displays;
  state.hardware.audio_outputs = audio_outputs;
  state.tvStatus = status(false);
  openSetupWizard();
  await settle();
  await pad('confirm'); // « Télé », déjà choisie
}

test('premier démarrage : la télé est trouvée, Vesper y passe, et quelques appuis mènent à l’accueil', async () => {
  const outputs = [
    { id: 'casque', name: 'Casque', is_default: false, is_unplugged: false },
    { id: 'hdmi', name: 'LG TV', is_default: true, is_unplugged: false },
    { id: 'vieux', name: 'Débranché', is_default: false, is_unplugged: true }
  ];
  await firstRun([screenOf('Dell', { is_primary: true, resolutions: ['2560x1440'] }), screenOf('LG TV')], outputs);
  assert.match($('setupBody')!.textContent, /Cette télé est-elle la bonne/);
  assert.match($('setupBody')!.textContent, /LG TV/, 'la télé, pas l’écran du bureau');
  assert.doesNotMatch($('setupBody')!.textContent, /Hz|HDR|×/, 'aucun chiffre à lire');

  replies.activate_tv_mode = status(true);
  calls.length = 0;
  await pad('confirm');
  assert.equal(state.globalProfile.target_display, 'LG TV');
  assert.match($('setupBody')!.textContent, /Passer sur la télé maintenant/);
  assert.equal(last('activate_tv_mode'), undefined, 'rien ne bouge avant la réponse');
  await pad('confirm');
  assert.equal(state.tvStatus.tv_mode_active, true);
  assert.match($('setupBody')!.textContent, /Entendez-vous ce son/);

  // Pas de son : une autre sortie, jamais celle qui est débranchée
  await pad('right', 'confirm');
  assert.deepEqual(last('sound_select_output'), { id: 'casque' });
  await pad('confirm');
  assert.deepEqual(last('sound_select_output'), { id: 'hdmi' });

  await pad('left', 'confirm');
  assert.match($('setupBody')!.textContent, /quatre coins en entier/);
  await pad('confirm');
  assert.match($('setupBody')!.textContent, /Le texte se lit bien/);
  await pad('confirm');
  assert.match($('setupBody')!.textContent, /Create deux fois|\(View\) deux fois/);
  await pad('confirm');
  assert.match($('setupBody')!.textContent, /Créer ma clé gratuite/);
  await pad('left', 'confirm'); // « Plus tard »
  assert.match($('setupBody')!.textContent, /Ouvrir Vesper quand le PC s’allume/);
  // Continuer d'appuyer ne change rien au PC : « Pas maintenant » est déjà choisi
  await pad('confirm');
  assert.equal(state.setupOpen, false);
  assert.equal(last('save_global_profile').profile.setup_completed, true);
  assert.equal(last('save_global_profile').profile.audio_device_id, 'hdmi');
  assert.equal(last('save_global_profile').profile.start_with_windows, false);
});

test('premier démarrage : mauvaise télé, on propose la suivante ; image refusée, on revient à la question', async () => {
  await firstRun([screenOf('Dell', { is_primary: true }), screenOf('LG TV'), screenOf('Projecteur')]);
  await pad('right', 'confirm');
  assert.match($('setupBody')!.textContent, /Projecteur/);
  await pad('confirm');
  await pad('confirm');
  assert.equal(state.setupStep, 'sound');
  await emit('vesper://tv-state', status(false));
  assert.equal(state.setupStep, 'tv');
  assert.equal(state.setupOpen, true);
});

test('premier démarrage : déjà sur une télé, en choisir une autre y passe pour de vrai', async () => {
  await firstRun([screenOf('Dell', { is_primary: true }), screenOf('LG TV'), screenOf('Projecteur')]);
  replies.activate_tv_mode = status(true);
  replies.restore_desktop_now = status(false);
  await pad('confirm');
  await pad('confirm');
  await pad('cancel');
  assert.equal(state.setupStep, 'tv');
  calls.length = 0;
  await pad('right', 'confirm');
  await pad('confirm');
  const moves = calls.map((c) => c.cmd).filter((cmd) => ['restore_desktop_now', 'activate_tv_mode'].includes(cmd));
  assert.deepEqual(moves, ['restore_desktop_now', 'activate_tv_mode']);
  assert.equal(state.globalProfile.target_display, 'Projecteur');
  assert.equal(state.setupStep, 'sound');
});

test('premier démarrage : rester sur le bureau garde la télé choisie et continue les réglages', async () => {
  await firstRun([screenOf('Dell', { is_primary: true }), screenOf('LG TV')]);
  calls.length = 0;
  await pad('confirm');
  assert.equal(state.setupStep, 'switch');
  await pad('cancel');
  assert.equal(state.setupStep, 'tv', 'retour en arrière');
  await pad('confirm', 'confirm');
  assert.equal(state.setupStep, 'switch', 'un double appui ne saute pas la question');
  assert.deepEqual(state.setupTrail, ['mode', 'tv']);
  await pad('right', 'confirm');
  assert.equal(state.setupStep, 'reading', 'pas de son à écouter, ni de bords : il est encore au bureau');
  await pad('confirm');
  assert.equal(state.setupStep, 'capture');
  await pad('confirm');
  assert.equal(state.setupStep, 'artwork');
  await pad('left', 'confirm'); // « Plus tard »
  assert.equal(state.setupStep, 'power');
  await pad('confirm');
  assert.equal(state.setupOpen, false);
  assert.equal(last('activate_tv_mode'), undefined);
  const { profile } = last('save_global_profile');
  assert.equal(profile.setup_completed, true);
  assert.equal(profile.target_display, 'LG TV');
  assert.equal(profile.desktop_only, false);
});

test('premier démarrage : « Régler moi-même » garde les étapes détaillées et la visite guidée', async () => {
  await firstRun([screenOf('LG TV')]);
  state.globalProfile.tour_completed = false;
  await pad('left', 'confirm');
  assert.equal(state.setupStep, 'display');
  await pad('confirm');
  assert.equal(state.globalProfile.target_display, 'LG TV');
  assert.equal(state.setupStep, 'resolution');
  await pad('cancel');
  assert.equal(state.setupStep, 'display', 'retour en arrière');
  for (let i = 0; i < 7; i++) await pad('confirm');
  assert.equal(state.setupStep, 'artwork');
  await pad('left', 'confirm'); // « Plus tard »
  assert.equal(state.setupStep, 'power');
  await pad('confirm');
  assert.equal(state.setupStep, 'done');
  calls.length = 0;
  await pad('confirm');
  assert.equal(state.setupOpen, false);
  assert.equal(last('activate_tv_mode'), undefined, 'resté sur cet écran');
  assert.equal(state.tour.open, true);
  assert.equal(state.tour.step, 0);
  await pad('confirm', 'confirm', 'confirm', 'confirm', 'confirm');
  assert.equal(state.tour.open, false);
  assert.equal(state.globalProfile.tour_completed, true);
});

test('le geste pour garder un clip est dit à la visite, puis dans le menu Clips', async () => {
  const { startTour, closeTour } = await import('../src/js/tour.js');
  const { getClipItems } = await import('../src/js/clips.js');
  const { clips_enabled: before } = state.globalProfile;
  const step = () => document.querySelector<HTMLElement>('.tour-card')!.textContent;
  state.globalProfile.clips_enabled = false;

  await pad('up');
  startTour();
  await pad('confirm', 'confirm', 'confirm');
  assert.match(step(), /(Create|Affichage \(View\)) deux fois/);
  assert.match(step(), /vous propose de les activer/);
  closeTour(false);
  assert.match(getClipItems()[0].sub!, /deux fois/, 'éteints : on sait quand même');

  state.globalProfile.clips_enabled = true;
  startTour();
  await pad('confirm', 'confirm', 'confirm');
  assert.doesNotMatch(step(), /vous propose de les activer/, 'déjà allumés');
  closeTour(false);
  assert.match(getClipItems()[0].sub!, /60 dernières secondes.*deux fois/);
  assert.match(getClipItems()[1].sub!, /gardé appuyé/);

  state.usingPad = false;
  startTour();
  tourStep(3);
  assert.match(step(), /Ctrl \+ Alt \+ C/);
  closeTour(false);
  assert.match(getClipItems()[0].sub!, /Ctrl \+ Alt \+ C/);
  state.usingPad = true;
  state.globalProfile.clips_enabled = before;

  function tourStep(n: number) {
    for (let i = 0; i < n; i++) (document.getElementById('btnTourNext') as HTMLButtonElement).click();
  }
});

// --- Centre de contrôle PS5 et notifications

test('le Centre de contrôle navigue entre le dock, les cartes et le tiroir Son', async () => {
  replies.get_volume = { percent: 60, muted: false };
  replies.sound_mixer = { outputs: [{ id: 'tv', name: 'TV HDMI', current: true }], sessions: [] };
  replies.change_volume = ({ delta }: { delta: number }) => ({ percent: 60 + delta, muted: false });

  await pad('guide');
  assert.equal(state.quickMenu.open, true);
  assert.equal(state.quickMenu.zone, 'dock');
  assert.ok(document.querySelectorAll<HTMLElement>('#quickMenuDock .quick-dock-btn').length >= 5);
  assert.ok(document.querySelectorAll<HTMLElement>('#quickMenuItems .quick-card').length >= 1);

  // Haut passe sur les cartes d'activité, Bas revient sur le dock
  await pad('up');
  assert.equal(state.quickMenu.zone, 'cards');
  await pad('down');
  assert.equal(state.quickMenu.zone, 'dock');

  // Aller sur l'icône Son, ouvrir le tiroir, ajuster le volume à droite, puis revenir
  const dockButtons = [...document.querySelectorAll<HTMLElement>('#quickMenuDock .quick-dock-btn')];
  const soundIdx = dockButtons.findIndex((b) => b.getAttribute('aria-label') === 'Son');
  assert.ok(soundIdx >= 0);
  for (let i = 0; i < soundIdx; i++) await pad('right');
  assert.equal(state.quickMenu.dockIndex, soundIdx);

  await pad('confirm');
  assert.equal(state.quickMenu.page, 'sound');
  assert.ok($('quickMenuSurface')!.classList.contains('is-popover'));
  await pad('right');
  assert.deepEqual(last('change_volume'), { delta: 5 });

  await pad('cancel');
  assert.equal(state.quickMenu.page, 'main');
  assert.equal(state.quickMenu.zone, 'dock');
  assert.equal(state.quickMenu.dockIndex, soundIdx, 'revient sur l’icône ouverte');

  await pad('cancel');
  assert.equal(state.quickMenu.open, false);
});

test('les notifications style PlayStation s’affichent pour les événements menu et Rust', async () => {
  $('notifStack')!.innerHTML = '';
  emit('vesper://notify', {
    kind: 'clip',
    title: 'Clip enregistré',
    body: 'Jeu 1 · 1 min',
    thumb: 'http://vesper-clip.localhost/thumb.jpg'
  });
  await settle();
  const card = document.querySelector<HTMLElement>('#notifStack .ps-notif.ps-notif-clip');
  assert.ok(card);
  assert.match(card.textContent, /Clip enregistré/);
  assert.match(card.textContent, /Jeu 1 · 1 min/);
  assert.ok(card.querySelector<HTMLImageElement>('.ps-notif-thumb img'));
});

test('un message du moteur suit la langue choisie, avec le nom du bouton de la manette', async () => {
  const { setLocale } = await import('../src/js/i18n.js');
  const off = (pad: any) => ({
    kind: 'clip',
    title: 'Les clips sont éteints',
    text: { title: 'clips.off_title', body: 'clips.off_pad', vars: { pad } }
  });
  const shown = async (notif: any) => {
    $('notifStack')!.innerHTML = '';
    emit('vesper://notify', notif);
    await settle();
    return document.querySelector<HTMLElement>('#notifStack .ps-notif')!.textContent;
  };
  assert.match(await shown(off('playstation')), /Les clips sont éteints.*Create/);
  setLocale('en');
  assert.match(await shown(off('xbox')), /Clips are off.*View/);
  setLocale('fr');
});

test('clips activés à la manette en jeu : les réglages le savent, et ne les éteignent pas au prochain changement', async () => {
  state.globalProfile.clips_enabled = false;
  emit('vesper://clips-enabled');
  assert.equal(state.globalProfile.clips_enabled, true);
  state.globalProfile.clips_enabled = false;
});

// --- Centre de contrôle par-dessus le jeu

const overGame = () => document.documentElement.classList.contains('over-game');
const guide = async (over = true) => {
  emit('vesper://guide-over-game', { title: 'Jeu 1', over_game: over });
  await settle();
};
const backToGame = () => new Promise((resolve) => setTimeout(resolve, 450));

test('bouton PS en jeu : le menu s’ouvre par-dessus, rond ramène au jeu', async () => {
  state.tvStatus = status(true);
  replies.resumable_game = 'Jeu 1';
  await guide();
  assert.ok(overGame());
  assert.deepEqual(last('over_game_state'), { shown: true }, 'Vesper attend cette réponse pour se montrer');
  assert.equal(state.quickMenu.resumeTitle, 'Jeu 1');
  assert.match($('quickMenuHints')!.textContent, /Retour au jeu/);

  await pad('cancel');
  assert.ok(last('resume_game') === undefined && calls.some((c) => c.cmd === 'resume_game'));
  assert.ok(overGame(), 'l’accueil ne doit pas passer à l’écran avant le jeu');
  await backToGame();
  assert.equal(overGame(), false);
});

test('par-dessus le jeu : fermer demande confirmation à la souris, annuler ramène au menu', async () => {
  await guide();
  await pad('confirm');
  document.querySelector<HTMLElement>('#quickMenuItems .quick-row.is-danger')!.click();
  assert.equal(state.confirmModal.open, true);
  assert.ok(overGame());
  await pad('cancel');
  assert.equal(state.quickMenu.open, true);
  assert.ok(overGame());

  replies.close_game = true;
  await pad('confirm');
  document.querySelector<HTMLElement>('#quickMenuItems .quick-row.is-danger')!.click();
  await pad('right', 'confirm');
  assert.deepEqual(last('close_game'), { force: false });
  assert.equal(overGame(), false, 'le jeu fermé, il n’y a plus que le Bureau derrière');
  assert.equal(state.quickMenu.open, false);
});

test('Accueil, ou un jeu qui se réduit : Vesper reprend son fond', async () => {
  await guide();
  await pad('right', 'confirm');
  assert.equal(overGame(), false);
  assert.equal(calls.some((c) => c.cmd === 'resume_game'), false);

  await guide();
  emit('vesper://over-game', false);
  assert.equal(overGame(), false);
  assert.equal(state.quickMenu.open, true, 'le menu reste ouvert');
  await pad('cancel');

  await guide(false);
  assert.equal(overGame(), false, 'plein écran exclusif : menu habituel');
  await pad('cancel');
  replies.resumable_game = null;
});

test('jeu réduit derrière le menu : rond ramène quand même au jeu, pas à l’accueil', async () => {
  state.tvStatus = status(true);
  replies.resumable_game = 'Jeu 1';
  await guide(false);
  assert.match($('quickMenuHints')!.textContent, /Retour au jeu/);
  await pad('cancel');
  assert.equal(calls.filter((c) => c.cmd === 'resume_game').length, 1);
  await guide(false);
  await pad('guide');
  assert.equal(calls.filter((c) => c.cmd === 'resume_game').length, 2, 'le bouton PS aussi, une seule fois');

  // Ouvert depuis l'accueil de Vesper, rond y reste
  await pad('guide');
  assert.match($('quickMenuHints')!.textContent, /Fermer/);
  await pad('cancel');
  assert.equal(calls.filter((c) => c.cmd === 'resume_game').length, 2);
  replies.resumable_game = null;
});

test('un seul jeu à la fois : le précédent est fermé avant, si on le veut bien', async () => {
  state.tvStatus = { ...status(true), active_game_title: 'Autre jeu' } as never;
  replies.resumable_game = 'Autre jeu';
  await pad('confirm');
  assert.match($('confirmModalBody')!.textContent, /Fermer Autre jeu/);
  assert.equal(last('launch_installed_game'), undefined);
  await pad('cancel');
  assert.equal(last('launch_installed_game'), undefined);
  await pad('confirm');
  await pad('right', 'confirm');
  assert.deepEqual(last('launch_installed_game'), { gameId: 'steam:1', targetMode: null, closeRunning: true });
  emit('vesper://launch', { game_id: 'steam:1', state: 'front', message: null });
  replies.resumable_game = null;

  // Le jeu en cours lui-même : on y retourne
  emit('vesper://tv-state', { ...status(true), active_game_title: 'Jeu 1' });
  assert.equal($('btnPlayLabel')!.textContent, 'Reprendre');
  emit('vesper://tv-state', status(true));
  assert.equal($('btnPlayLabel')!.textContent, 'Jouer');
});

test('un jeu ouvert sur le Bureau : l’accueil propose aussi d’y revenir', async () => {
  replies.launch_installed_game = null;
  state.launching = null;
  emit('vesper://tv-state', { ...status(false), active_game_title: 'Jeu 1' });
  assert.equal($('btnPlayLabel')!.textContent, 'Reprendre');
  await pad('confirm');
  assert.equal(state.launchModeModal.open, false, 'il est déjà quelque part : rien à demander');
  assert.deepEqual(last('launch_installed_game'), { gameId: 'steam:1', targetMode: null });
  emit('vesper://launch', { game_id: 'steam:1', state: 'front', message: null });

  // Sur une console portable, un seul jeu à la fois, comme sur la télé
  calls.length = 0;
  emit('vesper://tv-state', { ...status(false), active_game_title: 'Autre jeu' });
  replies.resumable_game = 'Autre jeu';
  state.globalProfile.handheld_mode = true;
  await pad('confirm');
  assert.match($('confirmModalBody')!.textContent, /Fermer Autre jeu/);
  assert.equal(last('launch_installed_game'), undefined);
  await pad('cancel');
  state.globalProfile.handheld_mode = false;

  // Au bureau, deux jeux peuvent rester ouverts
  state.globalProfile.desktop_only = true;
  await pad('confirm');
  assert.deepEqual(last('launch_installed_game'), { gameId: 'steam:1', targetMode: 'desktop' });
  state.globalProfile.desktop_only = false;
  emit('vesper://launch', { game_id: 'steam:1', state: 'front', message: null });
  replies.resumable_game = null;
  emit('vesper://tv-state', status(false));
});

test('raccourci direct Favori à la manette (west)', async () => {
  const favIds = new Set(state.favoriteGameIds);
  replies.set_game_favorite = ({ gameId, favorite }: { gameId: string; favorite: boolean }) => {
    if (favorite) favIds.add(gameId);
    else favIds.delete(gameId);
    return { favorite_game_ids: [...favIds] };
  };
  const gameId = state.games[0].id;
  const wasFav = favIds.has(gameId);
  await pad('west');
  assert.equal(state.favoriteGameIds.includes(gameId), !wasFav);
  assert.equal((document.getElementById('btnGameFavorite') as HTMLButtonElement).classList.contains('is-fav'), !wasFav);
  await pad('west');
  assert.equal(state.favoriteGameIds.includes(gameId), wasFav);
  assert.equal((document.getElementById('btnGameFavorite') as HTMLButtonElement).classList.contains('is-fav'), wasFav);
});

test('hub complet d’un jeu : ouverture, statut, note, clips et retour à la manette', async () => {
  state.clips = [
    {
      id: 'clip-hub-1',
      game: state.games[0].title,
      kind: 'video',
      path: 'vesper-clip://clip-hub-1',
      thumb: '',
      duration_ms: 42000,
      size: 1024,
      created: 1734301200
    }
  ];
  await pad('create');
  assert.equal(state.gameHub.open, true);
  assert.equal(document.body.classList.contains('hub-open'), true);
  assert.match(document.getElementById('gameHub')!.textContent, /Jeu 1/);
  assert.match(document.getElementById('gameHub')!.textContent, /Dernier clip/);

  // Le statut se choisit dans une petite liste, sans passer par les autres
  const { GAME_STATUSES } = await import('../src/js/constants.js');
  await pad('right', 'right', 'confirm');
  assert.equal(document.querySelectorAll<HTMLElement>('#gameHub [data-hub-status]').length, GAME_STATUSES.length);
  await pad('down', 'down', 'confirm');
  assert.equal(state.gameMeta['steam:1'].status, GAME_STATUSES[2].id);
  assert.equal(document.querySelector<HTMLElement>('#gameHub .hub-picker'), null);
  assert.ok($('gameHub')!.textContent.includes(GAME_STATUSES[2].label));
  // Retour ferme la liste, pas la Fiche
  await pad('confirm', 'cancel');
  assert.equal(state.gameHub.open, true);

  // Enregistrer une note personnelle
  const { saveGameNote } = await import('../src/js/game-hub.js');
  saveGameNote(state.games[0].id, 'Finir la quête secondaire');
  assert.match(document.getElementById('gameHub')!.textContent, /Finir la quête secondaire/);

  // Fermer le hub avec Retour (cancel)
  await pad('cancel');
  assert.equal(state.gameHub.open, false);
  assert.equal(document.body.classList.contains('hub-open'), false);
});

test('hub d’un jeu : l’étiquette de mise à jour dit l’avancement réel', async () => {
  const update = { game_id: 'steam:1', store: 'steam', title: 'Jeu 1', state: 'downloading', progress: 0.42, new_install: false };
  const pill = () => [...document.querySelectorAll<HTMLElement>('#gameHub .hub-pill')].map((el) => el.textContent).join(' | ');

  state.updates = [update as never];
  await pad('create');
  assert.match(pill(), /Téléchargement · 42\u00a0%/);
  await pad('cancel');

  // Epic ne donne pas d'avancement : pas de « 0 % » inventé
  state.updates = [{ ...update, state: 'available', progress: null } as never];
  await pad('create');
  assert.match(pill(), /Mise à jour disponible/);
  assert.doesNotMatch(pill(), /%/);
  await pad('cancel');
  state.updates = [];
});

test('réglages Streaming (Moonlight) et passage en mode Streaming', async () => {
  const { getGlobalSettings, getSettingsPages } = await import('../src/js/settings-global.js');
  assert.ok(!getGlobalSettings().some((c) => /Moonlight/.test(`${c.label} ${c.note}`)), 'hors des catégories');
  const cat = getSettingsPages().find((c) => c.label === 'Jouer sur un autre appareil');
  assert.ok(cat, 'la page du streaming existe');
  assert.ok(cat.rows.some((r) => r.label === 'Écran virtuel'));
  assert.ok(cat.rows.some((r) => r.label === 'Exclure l’écran virtuel du Bureau'));

  replies.activate_stream_mode = () => ({
    tv_mode_active: true,
    stream_mode_active: true,
    pending_crash_recovery: false,
    active_game_title: null,
    last_actions: []
  });
  const row = cat.rows.find((r) => r.label === 'Passer en mode Streaming maintenant');
  row!.run!();
  await settle();
  assert.equal(state.tvStatus.stream_mode_active, true);
  assert.equal((document.getElementById('btnToggleTvMode') as HTMLButtonElement).textContent, 'Quitter Streaming');

  state.tvStatus.tv_mode_active = false;
  state.tvStatus.stream_mode_active = false;
});

// --- Accueil vers le bas, collections, mode nuit, bilan

test('vers le bas et #detailsPeek ouvrent la Fiche du jeu, durées dans Options et retour sur le même jeu', async () => {
  const { getGameSettings } = await import('../src/js/settings-game.js');
  state.gameMeta['steam:1'] = { times: { main: 36000, full: 72000 } };
  state.play = { sessions: [{ game_id: 'steam:1', title: 'Jeu 1', start: 1_700_000_000, seconds: 18000 }], shops: {}, playnite: [] };

  assert.equal($('homeDetails'), null, 'le panneau doublon sous l’accueil a été supprimé');

  // Ouvrir la Fiche avec Bas depuis l'accueil
  await pad('down');
  assert.equal(state.gameHub.open, true);
  assert.equal(state.gameHub.gameId, 'steam:1');
  assert.match($('gameHub')!.textContent, /5 h/);
  assert.match($('gameHub')!.textContent, /10 h/);

  // La durée se corrige dans Options, et la Fiche suit
  const main = getGameSettings(state.games[0]).flatMap((c) => c.rows).find((r) => r.id === 'duration-main');
  await main!.input!.save('8h30');
  assert.equal(state.gameMeta['steam:1'].times!.main, 8.5 * 3600);
  const { renderGameHub } = await import('../src/js/game-hub.js');
  renderGameHub();
  assert.match($('gameHub')!.textContent, /8 h 30/);

  // Retour (B) ramène sur le même jeu dans la même rangée
  await pad('cancel');
  assert.equal(state.gameHub.open, false);
  assert.equal(state.screen, 'home');
  assert.equal(state.selectedIndex, 0);

  // Depuis un autre jeu et une autre rangée, via #detailsPeek et Échap : retour exact sur le même jeu
  await pad('right');
  const secondIdx = state.selectedIndex;
  await pad('down');
  assert.equal(state.gameHub.open, true);
  // Flèche du haut depuis le tout haut de la Fiche referme et ramène au même jeu sur l'accueil
  await pad('up');
  assert.equal(state.gameHub.open, false, 'haut depuis le haut de la Fiche ramène à l’accueil');
  assert.equal(state.selectedIndex, secondIdx, 'retour sur le même jeu de la rangée');

  await pad('rt');
  const otherRow = state.homeRowId;
  assert.ok(otherRow && otherRow !== 'main', 'changé de rangée sur l’accueil');
  const savedIdx = state.selectedIndex;
  $('detailsPeek')!.click();
  assert.equal(state.gameHub.open, true);
  document.body.dispatchEvent(new window.KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }));
  await settle();
  assert.equal(state.gameHub.open, false);
  assert.equal(state.homeRowId, otherRow);
  assert.equal(state.selectedIndex, savedIdx);

  await pad('lt');
  delete state.gameMeta['steam:1'];
});

test('durées écrites à la main', async () => {
  const { parseHours } = await import('../src/js/durations.js');
  assert.equal(parseHours('12'), 43200);
  assert.equal(parseHours('12,5'), 45000);
  assert.equal(parseHours('12 h 30'), 45000);
  assert.equal(parseHours('12:30'), 45000, 'l’exemple donné en russe');
  assert.equal(parseHours('45 min'), 2700);
  assert.equal(parseHours('long'), null);
});

test('une collection devient une rangée de l’accueil', async () => {
  const { getGameCollectionSettings } = await import('../src/js/collections.js');
  replies.save_collections = ({ collections }: { collections: any }) => collections;
  const rows = () => getGameCollectionSettings(state.games[1], () => {}).rows as Loose[];
  await rows().at(-1).input.save('À deux');
  assert.deepEqual(last('save_collections').collections[0].game_ids, [state.games[1].id]);
  const tabs = () => [...document.querySelectorAll<HTMLElement>('.row-tab')].map((t) => t.textContent);
  assert.ok(tabs().includes('À deux'));
  assert.equal(rows()[0].value, true);
  await rows()[0].run();
  assert.ok(!tabs().includes('À deux'), 'vide, elle ne prend pas de place');
  state.collections = [];
});

test('mode nuit : volume réduit de moitié, puis remis', async () => {
  const { toggleNight } = await import('../src/js/night.js');
  let percent = 60;
  replies.get_volume = () => ({ percent, muted: false });
  replies.change_volume = ({ delta }: { delta: number }) => ({ percent: (percent += delta), muted: false });
  await toggleNight();
  assert.equal(percent, 30);
  assert.ok(document.documentElement.classList.contains('night'));
  await toggleNight();
  assert.equal(percent, 60);
  await toggleNight();
  percent = 45;
  await toggleNight();
  assert.equal(percent, 45, 'changé à la main : on n’y touche pas');
  assert.equal(state.night, null);
});

test('bilan de l’année : Vesper et Playnite sans compter deux fois', async () => {
  const { openYear, yearReview } = await import('../src/js/year.js');
  const at = (month: number, day: number) => new Date(2026, month, day, 20).getTime() / 1000;
  state.play = {
    sessions: [{ game_id: 'steam:1', title: 'Jeu 1', start: at(5, 2), seconds: 3600 }],
    shops: {},
    playnite: [
      { game_id: 'playnite:a', title: 'JEU 1', start: at(5, 2) + 60, seconds: 3500 },
      { game_id: 'playnite:b', title: 'Ailleurs', start: at(6, 3), seconds: 7200 },
      { game_id: 'playnite:b', title: 'Ailleurs', start: new Date(2025, 1, 1).getTime() / 1000, seconds: 7200 }
    ]
  };
  const review = yearReview(2026);
  assert.equal(review.total, 10800);
  assert.deepEqual(review.top.map((g) => g.title), ['Ailleurs', 'Jeu 1']);
  openYear(2026);
  const pages = state.year!.pages.length;
  for (let i = 1; i < pages; i++) await pad('confirm');
  assert.equal(state.year!.index, pages - 1);
  await pad('left');
  assert.equal(state.year!.index, pages - 2);
  await pad('cancel');
  assert.equal(state.year, null);
  assert.ok(!$('yearReview')!.classList.contains('open'));
});

test('sons : déplacement, bord de rangée, menu et lancement', async () => {
  const played: any[] = [];
  const real = window.VesperSounds.play;
  window.VesperSounds.play = (name) => played.push(name);
  state.globalProfile.menu_sounds = true;
  state.homeRowId = null;
  state.screen = 'home';
  await pad('right', 'left', 'left', 'guide', 'cancel', 'down', 'cancel');
  assert.deepEqual(played, ['move', 'move', 'limit', 'open', 'close', 'open', 'close']);
  state.night = { from: null, to: null };
  await pad('right');
  assert.equal(played.length, 7, 'muets en mode nuit');
  state.night = null;
  state.globalProfile.menu_sounds = false;
  window.VesperSounds.play = real;
});

test('joueurs : chacun ses favoris, son temps de jeu et son thème', async () => {
  const { applyPlayers, openWho } = await import('../src/js/players.js');
  const { playedSeconds } = await import('../src/js/play-time.js');
  const players = [
    { id: 'owner', name: 'Un', color: '#7db4ff' },
    { id: 'p-2', name: 'Deux', color: '#ffa27c', theme: 'prune' }
  ];
  const before = { favorites: state.favoriteGameIds, collections: state.collections, play: state.play };
  const owner = { players, active_player: 'owner', favorite_game_ids: ['steam:3'], collections: [] };
  replies.switch_player = ({ id }: { id: string }) => (id === 'owner' ? owner : { ...owner, active_player: id, favorite_game_ids: ['gog:8'] });
  state.play = {
    sessions: [
      { game_id: 'steam:1', title: 'Jeu 1', start: 1000, seconds: 3600 },
      { game_id: 'steam:1', title: 'Jeu 1', start: 9000, seconds: 600, player: 'p-2' }
    ],
    shops: {},
    playnite: []
  };
  applyPlayers(owner as never);
  const bg = () => document.documentElement.style.getPropertyValue('--bg');
  const night = bg();
  assert.equal(playedSeconds('steam:1'), 3600);

  openWho();
  await pad('right', 'confirm');
  assert.equal(state.who, null);
  assert.equal(state.profile.name, 'Deux');
  assert.deepEqual(state.favoriteGameIds, ['gog:8']);
  assert.equal(playedSeconds('steam:1'), 600);
  assert.notEqual(bg(), night);

  openWho();
  await pad('left', 'confirm');
  assert.equal(state.profile.id, 'owner');
  assert.equal(playedSeconds('steam:1'), 3600);
  assert.equal(bg(), night);

  openWho();
  await pad('right', 'cancel');
  assert.equal(state.profile.id, 'owner', 'rond : on reste le même');
  state.favoriteGameIds = before.favorites;
  state.collections = before.collections;
  state.play = before.play;
});

test('écran de veille : images, puis presque noir, et un appui réveille sans rien lancer', async () => {
  const { checkIdle, isResting, slideList } = await import('../src/js/idle.js');
  const hasFocus = document.hasFocus;
  document.hasFocus = () => true;
  const tv = state.tvStatus.tv_mode_active;
  state.tvStatus.tv_mode_active = true;
  const clips = state.clips;
  state.clips = [{ id: 'a', kind: 'image', path: 'a.png', game: 'Jeu 1' } as never, { id: 'b', kind: 'video', path: 'b.mp4', game: 'Jeu 2' } as never];
  assert.deepEqual(slideList().map((s) => s.src), ['a.png'], 'jamais une vidéo');
  checkIdle(Date.now() + 6 * 60000);
  assert.ok(isResting());
  assert.ok(!$('restScreen')!.classList.contains('deep'));
  checkIdle(Date.now() + 36 * 60000);
  assert.ok($('restScreen')!.classList.contains('deep'));
  const launches = calls.filter((c) => /launch/.test(c.cmd)).length;
  await pad('confirm');
  assert.ok(!isResting());
  assert.equal(calls.filter((c) => /launch/.test(c.cmd)).length, launches);
  state.tvStatus.tv_mode_active = tv;
  state.clips = clips;
  document.hasFocus = hasFocus;
});

test('musique d’ambiance : seulement sur l’accueil, quand rien d’autre ne joue', async () => {
  const { ambienceFits } = await import('../src/js/ambience.js');
  const { prefs } = await import('../src/js/prefs.js');
  const hasFocus = document.hasFocus;
  const prevMenuSounds = state.globalProfile.menu_sounds;
  const prevPack = prefs.sounds;
  document.hasFocus = () => true;
  state.globalProfile.menu_sounds = true;
  prefs.sounds = 'auto';
  prefs.ambience = true;
  assert.ok(ambienceFits());
  const off = (set: any, undo: any) => {
    set();
    assert.ok(!ambienceFits(), String(set));
    undo();
  };
  const now = state.music.now;
  off(() => (state.music.now = { playing: true } as never), () => (state.music.now = now));
  off(() => (state.night = {} as never), () => (state.night = null));
  off(() => (state.overGame = true), () => (state.overGame = false));
  off(() => (document.hasFocus = () => false), () => (document.hasFocus = () => true));
  off(() => (state.globalProfile.menu_sounds = false), () => (state.globalProfile.menu_sounds = true));
  off(() => (prefs.sounds = 'none'), () => (prefs.sounds = 'auto'));
  prefs.ambience = false;
  assert.ok(!ambienceFits());
  prefs.sounds = prevPack;
  state.globalProfile.menu_sounds = prevMenuSounds;
  document.hasFocus = hasFocus;
});

test('mode Bureau seul (sans télé) : assistant, en-tête, lancement direct et menu rapide', async () => {
  const { openSetupWizard } = await import('../src/js/setup.js');
  const prevDesktopOnly = state.globalProfile.desktop_only;
  const prevHandheld = state.globalProfile.handheld_mode;
  const prevLaunchMode = state.globalProfile.desktop_launch_mode;
  const monitor = { id: 'desk', name: 'Ecran PC', label: 'Écran PC', is_active: true, current_width: 2560, current_height: 1440, current_hz: 144, resolutions: ['2560x1440'], refresh_rates: [144] };
  replies.refresh_hardware = { displays: [monitor], audio_outputs: [], xinput_controllers: 1 };
  state.globalProfile.setup_completed = false;
  state.globalProfile.tour_completed = true;
  state.globalProfile.desktop_only = false;
  state.globalProfile.handheld_mode = false;
  state.globalProfile.desktop_launch_mode = 'ask';

  openSetupWizard();
  await settle();
  // « PC Bureau », juste après « Télé »
  await pad('down', 'confirm');
  assert.equal(state.setupStep, 'reading');
  await pad('confirm');
  assert.equal(state.setupStep, 'capture');
  await pad('confirm');
  assert.equal(state.setupStep, 'artwork');
  await pad('left', 'confirm'); // « Plus tard »
  assert.equal(state.setupStep, 'power');
  await pad('confirm');
  assert.equal(state.setupOpen, false);
  assert.equal(state.globalProfile.desktop_only, true);
  assert.equal(state.globalProfile.handheld_mode, false);
  assert.equal(state.globalProfile.setup_completed, true);
  assert.equal($('btnToggleTvMode')!.hidden, true, 'bouton télé masqué');

  // Lancer un jeu part directement sur le Bureau sans modale de choix
  calls.length = 0;
  state.tvStatus.tv_mode_active = false;
  state.screen = 'home';
  state.zone = 'cards';
  await pad('confirm');
  assert.equal(state.launchModeModal.open, false);
  assert.equal(last('launch_installed_game').targetMode, 'desktop');

  // Menu rapide sans bouton Télé ni Image ni carte « Passer sur la Télé »
  await pad('guide');
  assert.equal(state.quickMenu.open, true);
  const dockLabels = [...document.querySelectorAll<HTMLButtonElement>('#quickMenuDock button')].map((b) => b.getAttribute('aria-label'));
  assert.ok(!dockLabels.includes('Télé'));
  assert.ok(!dockLabels.includes('Image'));
  const cardTexts = [...document.querySelectorAll<HTMLElement>('#quickMenuItems .quick-card-title')].map((el) => el.textContent);
  assert.ok(!cardTexts.includes('Passer sur la Télé'), 'aucune carte Télé en mode Bureau seul');
  await pad('cancel');

  state.globalProfile.desktop_only = prevDesktopOnly;
  state.globalProfile.handheld_mode = prevHandheld;
  state.globalProfile.desktop_launch_mode = prevLaunchMode;
});

test('mode Console portable (Handheld), glyphes Xbox LT/RT, média universel et auto-updater', async () => {
  const { openSetupWizard } = await import('../src/js/setup.js');
  const { applyAppUpdateStatus } = await import('../src/js/app-update.js');
  const { applePlayerHtml } = await import('../src/js/music.js');

  // Glyphes Xbox LT / RT ne sont plus des cercles vides
  assert.match(window.VesperGlyphs.render('xbox', 'lt'), />LT</);
  assert.match(window.VesperGlyphs.render('xbox', 'rt'), />RT</);

  // Glyphes Nintendo : les mêmes lettres que sur Xbox, mais X et Y ont échangé leur place
  const glyph = (family: string, btn: string) => window.VesperGlyphs.render(family, btn);
  assert.equal(glyph('nintendo', 'confirm'), glyph('xbox', 'confirm'));
  assert.equal(glyph('nintendo', 'cancel'), glyph('xbox', 'cancel'));
  assert.equal(glyph('nintendo', 'west'), glyph('xbox', 'north'));
  assert.equal(glyph('nintendo', 'north'), glyph('xbox', 'west'));
  for (const [btn, label] of [['lb', 'L'], ['rb', 'R'], ['lt', 'ZL'], ['rt', 'ZR'], ['l3', 'L3'], ['r3', 'R3']]) {
    assert.match(glyph('nintendo', btn), new RegExp(`>${label}<`));
  }
  assert.ok(new Set(['menu', 'view', 'dpad', 'dpad_up', 'dpad_down', 'rs'].map((btn) => glyph('nintendo', btn))).size === 6);

  const prevHandheld = state.globalProfile.handheld_mode;
  const prevDesktopOnly = state.globalProfile.desktop_only;
  replies.system_battery = { present: true, percent: 68, charging: true, plugged_in: true, power_saver: false, remaining_minutes: null };
  replies.get_brightness = { supported: true, percent: 65 };
  replies.set_brightness = ({ percent }: { percent: number }) => ({ supported: true, percent });

  state.globalProfile.setup_completed = false;
  state.globalProfile.tour_completed = true;
  openSetupWizard();
  await settle();
  // « Console portable », juste avant « Télé »
  await pad('up', 'confirm', 'confirm', 'confirm');
  assert.equal(state.setupStep, 'artwork');
  await pad('left', 'confirm'); // « Plus tard »
  await pad('confirm');
  assert.equal(state.globalProfile.handheld_mode, true);
  assert.ok(document.body.classList.contains('handheld-mode'));
  assert.equal($('btnToggleTvMode')!.hidden, true);
  assert.equal($('pcBattery')!.hidden, false);

  // Carte de mise à jour Vesper + Luminosité dans le Menu rapide
  applyAppUpdateStatus({ current_version: '0.1.0', state: 'ready', version: '0.2.0', progress: 100 } as never);
  await pad('guide');
  assert.equal(state.quickMenu.open, true);
  const dockLabels = [...document.querySelectorAll<HTMLButtonElement>('#quickMenuDock button')].map((b) => b.getAttribute('aria-label'));
  assert.ok(dockLabels.includes('Luminosité'), 'bouton Luminosité présent');
  assert.ok(!dockLabels.includes('Télé'), 'bouton Télé masqué en Handheld');
  const cardTexts = [...document.querySelectorAll<HTMLElement>('#quickMenuItems .quick-card-title')].map((el) => el.textContent);
  assert.ok(cardTexts.some((t) => t.includes('0.2.0')), 'carte mise à jour Vesper prête affichée');
  await pad('cancel');

  // Lecteur média universel : Apple Music (hors navigateur) affiche son nom
  state.music.now = {
    title: 'Midnight City',
    artist: 'M83',
    album: 'Hurry Up',
    playing: true,
    art: null,
    position_ms: 12000,
    duration_ms: 240000,
    can_next: true,
    can_previous: true,
    app_name: 'Apple Music',
    is_spotify: false
  };
  assert.match(applePlayerHtml(), /Apple Music/);

  state.music.now = null;
  // Rien en lecture : même conteneur qu'un morceau (c'est lui qui écarte la pochette du texte), et la phrase d'aide passe à la ligne
  const empty = document.createElement('div');
  empty.innerHTML = applePlayerHtml();
  assert.deepEqual([...empty.querySelector('.apple-player.empty > .apple-deck')!.children].map((el) => el.className), ['apple-art', 'apple-info']);
  assert.match(css, /\.apple-player\.empty \.apple-artist \{[^}]*white-space: normal;/);
  state.globalProfile.handheld_mode = prevHandheld;
  state.globalProfile.desktop_only = prevDesktopOnly;
  document.body.classList.toggle('handheld-mode', Boolean(prevHandheld));
  applyAppUpdateStatus({ current_version: '0.1.0', state: 'idle' } as never);
});

test('images du jeu : aperçu actuel dans l’onglet et badge « Actuel » dans le sélecteur', async () => {
  const { openSettings } = await import('../src/js/settings.js');
  const prevKey = state.globalProfile.steamgriddb_api_key;
  const game = state.games[0];
  const prevCover = game.cover_data_url;
  game.cover_data_url = 'http://vesper-art.localhost/current-cover';
  state.globalProfile.steamgriddb_api_key = '__VESPER_SECRET_SET__';
  replies.list_sgdb_artworks = {
    grids: [
      { id: 1, url: 'https://cdn2.steamgriddb.com/grid/other.png', thumb: 'https://cdn2.steamgriddb.com/thumb/other.png' },
      { id: 2, url: 'https://cdn2.steamgriddb.com/grid/selected.png', thumb: 'https://cdn2.steamgriddb.com/thumb/selected.png' }
    ],
    heroes: [],
    logos: [],
    current_poster: 'https://cdn2.steamgriddb.com/grid/selected.png',
    current_hero: null,
    current_logo: null
  };

  openSettings('game');
  // Aller sur la catégorie « Images du jeu » (index 1 quand Mode Télé actif)
  const cats = [...document.querySelectorAll<HTMLElement>('#settingsCategories .set-category')];
  const imgIdx = cats.findIndex((c) => c.textContent === 'Images du jeu');
  assert.ok(imgIdx >= 0);
  cats[imgIdx].click();
  await settle();
  // La ligne « Changer la jaquette » affiche l'aperçu actuel du jeu
  assert.ok(document.querySelector<HTMLImageElement>('#settingsRows .set-thumb.poster img')?.getAttribute('src') === game.cover_data_url);

  // Ouvrir le sélecteur de jaquettes : 2e image marquée par la coche verte et présélectionnée
  document.querySelector<HTMLElement>('#settingsRows [data-row="0"]')!.click();
  await settle();
  assert.equal(state.settings.picker!.index, 1, 'focus placé sur l’image déjà sélectionnée');
  const currentTile = document.querySelector<HTMLElement>('#settingsPickerBody .pick-image.is-current');
  assert.ok(currentTile && currentTile.querySelector<HTMLElement>('.pick-current-badge svg'));

  await pad('cancel', 'cancel');
  game.cover_data_url = prevCover;
  state.globalProfile.steamgriddb_api_key = prevKey;
});

test('Bluetooth dans le Centre de contrôle', async () => {
  replies.bluetooth_list = {
    available: true,
    devices: [
      { address: 'AA:BB:CC:11:22:33', name: 'Sony WH-1000XM5', kind: 'audio', connected: false, paired: true }
    ]
  };
  replies.bluetooth_connect = 'Connexion demandée.';

  await pad('guide');
  // Bluetooth est mis de côté par défaut et revient avec « Tout afficher » (□ / X)
  await pad('west');
  const btBtn = [...document.querySelectorAll<HTMLElement>('#quickMenuDock [data-quick-dock]')].find((b) =>
    b.getAttribute('aria-label')?.includes('Bluetooth')
  );
  assert.ok(btBtn, 'icône Bluetooth présente après « Tout afficher »');
  btBtn.click();
  await settle();
  assert.equal(state.quickMenu.page, 'bluetooth');
  assert.match($('quickMenuItems')!.textContent, /Sony WH-1000XM5/);

  await pad('confirm');
  assert.deepEqual(last('bluetooth_connect'), { address: 'AA:BB:CC:11:22:33', kind: 'audio' });
  await pad('cancel', 'cancel');

});

test('Afficher sur Discord : un interrupteur, dans Notifications', async () => {
  const { getGlobalSettings, getSettingsPages } = await import('../src/js/settings-global.js');
  const row = () => getSettingsPages().find((p) => p.id === 'notifications')!.rows.find((r) => r.label === 'Afficher sur Discord')!;
  const gp = state.globalProfile;
  assert.ok(!getGlobalSettings().some((c) => c.rows.some((r) => r.id === 'discord_status')), 'à un seul endroit');
  assert.deepEqual([row().toggle, row().value], [true, true]);
  row().set!(false);
  assert.deepEqual([gp.discord_rpc_enabled, row().value], [false, false]);
  row().set!(true);
  assert.deepEqual([gp.discord_rpc_enabled, gp.discord_in_menus, row().value], [true, true, true]);

  // « Seulement les jeux », choisi avant l'interrupteur, tient tant qu'on n'y touche pas
  gp.discord_in_menus = false;
  assert.deepEqual([row().value, gp.discord_in_menus], [true, false]);
  row().set!(false);
  row().set!(true);
  assert.equal(gp.discord_in_menus, true);
});

test('Bibliothèque 100 % manette : tiroir Filtres, saut A–Z sur LT/RT, Undo et labels dynamiques', async () => {
  const { openFilterDrawer, showScreen } = await import('../src/js/home.js');
  const { padLabels } = await import('../src/js/controller-help.js');
  const { showToast } = await import('../src/js/feedback.js');

  // Noms de boutons dynamiques selon la manette
  state.globalProfile.button_style = 'playstation';
  assert.equal(padLabels().guide, 'bouton PS');
  assert.equal(padLabels().create, 'Create');
  state.globalProfile.button_style = 'xbox';
  assert.equal(padLabels().guide, 'bouton Xbox');
  assert.equal(padLabels().create, 'Affichage (View)');
  state.globalProfile.button_style = 'auto';

  // Tiroir Filtres pilotable à la manette
  showScreen('library');
  openFilterDrawer();
  assert.equal(state.filterDrawer.open, true);
  assert.match($('libraryFilterDrawer')!.textContent, /Filtres, tri et sélection/);
  await pad('down', 'right');
  assert.ok(state.libraryFilters.status, 'le statut a été modifié au D-pad');
  await pad('cancel');
  assert.equal(state.filterDrawer.open, false);

  // Réinitialiser les filtres et tester le saut alphabétique au stick droit avec grande lettre HUD
  state.libraryFilters = { status: '', collection: '', genre: '', duration: '', unplayed: false } as never;
  state.librarySort = 'name';
  const savedGames = state.games;
  state.games = [
    { ...savedGames[0], id: 'steam:a', title: 'Apex Legends' },
    { ...savedGames[0], id: 'steam:z', title: 'Zelda Echoes' }
  ];
  showScreen('library');
  await pad('scroll_down');
  assert.equal($('azHud')!.textContent, 'Z');
  assert.ok($('azHud')!.classList.contains('visible'));
  await pad('scroll_up');
  assert.equal($('azHud')!.textContent, 'A');
  state.games = savedGames;
  showScreen('home');

  // Annuler (Undo) directement à la manette pendant que le toast Undo est actif
  let undone = false;
  showToast('Jeu masqué.', false, { actionLabel: 'Annuler', onAction: () => { undone = true; } });
  await pad('create');
  assert.equal(undone, true, 'Create déclenche Annuler quand un toast Undo est actif');
  assert.equal(state.gameHub.open, false);
});

test('Hub jeu : navigation 2D entre rangées et colonnes + détection conflits manette', async () => {
  state.clips = [
    { id: 'c1', game: state.games[0].title, kind: 'video', path: 'vesper-clip://c1', thumb: '', duration_ms: 15000, size: 512, created: 1734301200 },
    { id: 'c2', game: state.games[0].title, kind: 'video', path: 'vesper-clip://c2', thumb: '', duration_ms: 15000, size: 512, created: 1734301201 }
  ];
  await pad('create');
  assert.equal(state.gameHub.open, true);
  // Les boutons, puis « Votre partie » : le dernier clip seulement
  await pad('down');
  assert.equal(document.querySelector<HTMLElement>('#gameHub .focused-row')?.getAttribute('data-clip-id'), 'c2');
  assert.equal(document.querySelectorAll<HTMLElement>('#gameHub [data-clip-id]').length, 1);
  await pad('cancel');
  assert.equal(state.gameHub.open, false);

  // Vérification des conflits manette dans Réglages
  replies.pad_conflicts = [{ id: 'ds4windows', app_name: 'DS4Windows', detail: 'Double entrée', advice: 'Fermez DS4Windows.' }];
  const { checkPadConflicts } = await import('../src/js/controller-help.js');
  const found = await checkPadConflicts(false);
  assert.equal(found.length, 1);
  assert.equal(found[0].app_name, 'DS4Windows');
  const { getGlobalSettings } = await import('../src/js/settings-global.js');
  const conflictRow = getGlobalSettings()
    .flatMap((c) => c.rows)
    .find((r) => r.label === 'Logiciels qui gênent la manette');
  assert.ok(conflictRow && conflictRow.text!.includes('DS4Windows'));
  state.padConflicts = [];
});

test('Fiche : du haut en bas en trois appuis, zones vides absentes, L1 / R1 change de jeu', async () => {
  const { getVisibleItems } = await import('../src/js/games.js');
  const game = state.games[0];
  const { clips } = state;
  state.clips = [];
  state.gameMeta['steam:1'] = {};
  const { details } = game;
  game.details = { screenshots: ['a.jpg', 'b.jpg'] };
  await pad('down');
  const cur = () => document.querySelector<HTMLElement>('#gameHub .focused-row');
  const rows = () => document.querySelectorAll<HTMLElement>('#gameHub [data-hub-row]').length;
  state.gameMeta['steam:1'] = { note: 'Chapitre 4' };
  const { renderGameHub } = await import('../src/js/game-hub.js');
  renderGameHub();
  assert.equal(cur()?.dataset.hubAction, 'play');
  await pad('down');
  assert.equal(cur()?.dataset.hubAction, 'edit-note');
  await pad('down');
  assert.equal(cur()?.dataset.hubAction, 'screenshot');
  assert.equal(rows(), 3);
  await pad('down');
  assert.equal(cur()?.dataset.hubAction, 'screenshot', 'le bas de la page');
  assert.equal($('gameHub')!.querySelector<HTMLElement>('[data-hub-action="close"]'), null, 'Retour est le bouton de la manette');

  const second = getVisibleItems().filter((i) => i.kind === 'game')[1].game;
  await pad('rb');
  assert.equal(state.gameHub.gameId, second.id);
  await pad('lb');
  assert.equal(state.gameHub.gameId, game.id);
  await pad('lb');
  assert.equal(state.gameHub.gameId, game.id, 'rien avant le premier');
  await pad('cancel');
  assert.equal(state.gameHub.open, false);
  game.details = details;
  state.gameMeta = {};
  state.clips = clips;
});

test('Bibliothèque allégée : un seul champ recherche, un seul Filtres, puces retirables et index A–Z', async () => {
  const { renderStage, showScreen } = await import('../src/js/home.js');
  // Sur l'accueil, le bouton Rechercher est visible
  showScreen('home');
  assert.equal($('btnSearch')!.hidden, false);

  // En Bibliothèque, pas de doublon Rechercher ni de <select> en ligne, et barre outils cachée sans filtre
  showScreen('library');
  assert.equal($('btnSearch')!.hidden, true);
  assert.equal($('btnSort'), null);
  assert.equal($('btnFilters')!.hidden, false);
  assert.equal(document.querySelectorAll<HTMLSelectElement>('#libraryTools select').length, 0);
  assert.equal($('libraryTools')!.hidden, true);

  // Activer deux filtres : les puces apparaissent et se retirent au clic sans ouvrir le tiroir
  state.libraryFilters.status = 'backlog';
  state.libraryFilters.unplayed = true;
  renderStage();
  assert.equal($('libraryTools')!.hidden, false);
  const statusChip = document.querySelector<HTMLElement>('#libraryTools [data-remove-filter="status"]');
  const unplayedChip = document.querySelector<HTMLElement>('#libraryTools [data-remove-filter="unplayed"]');
  assert.ok(statusChip, 'puce Statut affichée');
  assert.ok(unplayedChip, 'puce Jamais joué affichée');

  statusChip.click();
  assert.equal(state.libraryFilters.status, '');
  assert.equal(state.libraryFilters.unplayed, true);
  assert.equal(document.querySelector<HTMLElement>('#libraryTools [data-remove-filter="status"]'), null);
  assert.equal($('libraryTools')!.hidden, false);

  document.querySelector<HTMLElement>('#libraryTools [data-remove-filter="unplayed"]')!.click();
  assert.equal(state.libraryFilters.unplayed, false);
  assert.equal($('libraryTools')!.hidden, true, 'barre masquée quand plus aucun filtre n’est actif');

  // Index A–Z affiché uniquement quand le tri est A–Z
  state.librarySort = 'recent';
  renderStage();
  assert.equal($('libraryAzBar')!.hidden, true);
  state.librarySort = 'name';
  const savedGames = state.games;
  state.games = [
    { ...savedGames[0], id: 'steam:a', title: 'Apex' },
    { ...savedGames[0], id: 'steam:b', title: 'Balatro' }
  ];
  renderStage();
  assert.equal($('libraryAzBar')!.hidden, false);
  state.games = savedGames;
  state.librarySort = 'recent';
  showScreen('home');
});

test('aides de boutons : bascule en direct entre manette et clavier/souris + visionneuse de clips', async () => {
  const { openViewer, closeViewer } = await import('../src/js/clips.js');
  const { padLabels } = await import('../src/js/controller-help.js');

  // 1) Manette PlayStation active
  await pad('right');
  assert.equal(state.usingPad, true);
  assert.equal(padLabels().guide, 'bouton PS');
  assert.ok(document.querySelector<HTMLElement>('#btnPlay .pad-glyph svg'), 'glyphe manette dans Jouer');
  assert.ok(!document.querySelector<HTMLElement>('#tvHeader .screen-tabs .bumper-hint')!.classList.contains('pad-hint-empty'));

  // 2) Frappe clavier : bascule immédiate sur les touches réelles
  document.body.dispatchEvent(new window.KeyboardEvent('keydown', { key: 'Shift', bubbles: true, cancelable: true }));
  assert.equal(state.usingPad, false);
  assert.equal(document.querySelector<HTMLElement>('#btnPlay .pad-glyph')?.textContent, 'Entrée');
  assert.equal(document.querySelector<HTMLElement>('#btnGameFavorite .pad-glyph')?.textContent, 'F');
  assert.equal(document.querySelector<HTMLElement>('#btnGameHub .pad-glyph')?.textContent, 'I');
  assert.equal(document.querySelector<HTMLElement>('#btnGameOptions .pad-glyph')?.textContent, 'Y');
  assert.equal(document.querySelector<HTMLElement>('#rowName [data-pad-btn="lt"]')?.textContent, 'Page préc.');
  assert.equal(document.querySelector<HTMLElement>('#rowName [data-pad-btn="rt"]')?.textContent, 'Page suiv.');
  assert.ok(
    document.querySelector<HTMLElement>('#tvHeader .screen-tabs [data-pad-btn="lb"]')!.classList.contains('pad-hint-empty'),
    'aucune touche inventée pour LB/RB sur l’accueil'
  );
  assert.doesNotMatch(padLabels().guide, /bouton PS|bouton Xbox/i);
  assert.doesNotMatch($('btnQuickMenu')!.title, /bouton PS|bouton Xbox/i);

  // 3) Visionneuse de clips : touches réelles (Suppr, Q, E) et libellé conservé quand aucune touche (north)
  state.clips = [
    { id: 'v1', path: 'v1.png', kind: 'image', game: 'Jeu 1', created: 1, size: 1 } as never,
    { id: 'v2', path: 'v2.png', kind: 'image', game: 'Jeu 1', created: 2, size: 1 } as never
  ];
  openViewer('v1');
  assert.equal(document.querySelector<HTMLElement>('#clipViewer [data-clip-action="lb"] .pad-glyph')?.textContent, 'Q');
  assert.equal(document.querySelector<HTMLElement>('#clipViewer [data-clip-action="rb"] .pad-glyph')?.textContent, 'E');
  assert.equal(document.querySelector<HTMLElement>('#clipViewer [data-clip-action="west"] .pad-glyph')?.textContent, 'Suppr');
  assert.equal(document.querySelector<HTMLElement>('#clipViewer [data-clip-action="cancel"] .pad-glyph')?.textContent, 'Échap');
  const folderBtn = document.querySelector<HTMLElement>('#clipViewer [data-clip-action="north"]');
  assert.ok(folderBtn!.querySelector<HTMLElement>('.pad-glyph')!.classList.contains('pad-hint-empty'), 'pas de touche inventée pour Ouvrir le dossier');
  assert.match(folderBtn!.textContent, /Ouvrir le dossier/, 'le bouton garde son libellé');

  // 4) Un appui manette rebascule immédiatement sur les glyphes manette
  dispatchControllerAction('right', 'xbox');
  assert.equal(state.usingPad, true);
  assert.ok(document.querySelector<HTMLElement>('#clipViewer [data-clip-action="west"] .pad-glyph svg'), 'retour aux glyphes manette');
  assert.ok(!document.querySelector<HTMLElement>('#clipViewer [data-clip-action="north"] .pad-glyph')!.classList.contains('pad-hint-empty'));

  // 5) Un mouvement souris rebascule sur les touches clavier
  const move = new window.Event('mousemove');
  Object.assign(move, { movementX: 4, movementY: 0 });
  window.dispatchEvent(move);
  assert.equal(state.usingPad, false);
  assert.equal(document.querySelector<HTMLElement>('#clipViewer [data-clip-action="west"] .pad-glyph')?.textContent, 'Suppr');

  closeViewer();
});

test('Fiche : une saisie en cours survit aux succès et durées qui arrivent en arrière-plan', async () => {
  const { openGameHub, closeGameHub, renderGameHub } = await import('../src/js/game-hub.js');
  document.body.dispatchEvent(new window.KeyboardEvent('keydown', { key: 'Shift', bubbles: true }));
  state.gameMeta['steam:1'] = { note: 'Chapitre 3' };
  openGameHub('steam:1');
  const press = (selector: string) => document.querySelector<HTMLElement>(`#gameHub ${selector}`)!.click();

  press('[data-hub-action="edit-note"]');
  const note = $('hubNoteInput');
  (note! as HTMLInputElement).value = 'Chapitre 4';
  renderGameHub();
  assert.equal($('hubNoteInput'), note, 'même champ : le clavier à l’écran y écrit encore');
  assert.equal((note! as HTMLInputElement).value, 'Chapitre 4');
  assert.equal(document.activeElement, note);
  press('[data-hub-action="cancel-note"]');

  closeGameHub();
});

test('Stockage (camembert SVG), Notation 1–5★ + Mur des jeux finis, Soirée canapé et bilan de sortie', async () => {
  const { openSettings, closeSettings } = await import('../src/js/settings.js');
  const { getGlobalSettings } = await import('../src/js/settings-global.js');
  const { getProfileSettings } = await import('../src/js/profile.js');
  const { openGameHub, closeGameHub } = await import('../src/js/game-hub.js');
  const { getHomeRows } = await import('../src/js/games.js');
  const { renderStage } = await import('../src/js/home.js');

  // 1. Stockage : catégorie présente, camembert SVG interactif et liste triée
  replies.storage_overview = () => ({
    total_games_bytes: 120 * 1024 ** 3,
    drives: [{ drive: 'C:\\', total_bytes: 1000 * 1024 ** 3, free_bytes: 400 * 1024 ** 3, games_bytes: 120 * 1024 ** 3 }],
    games: [
      { game_id: 'steam:1', title: 'Jeu 1', store_id: 'steam', store_name: 'Steam', install_dir: 'C:\\Games\\J1', drive: 'C:\\', bytes: 80 * 1024 ** 3 },
      { game_id: 'steam:2', title: 'Jeu 2', store_id: 'steam', store_name: 'Steam', install_dir: 'C:\\Games\\J2', drive: 'C:\\', bytes: 40 * 1024 ** 3 }
    ]
  });
  assert.ok(getGlobalSettings().some((c) => c.rows.some((r) => r.label === 'Stockage')), 'Stockage s’ouvre depuis Réglages');
  state.storage = { loading: false, loaded: false, data: null, drive: 'all', mode: 'games', focusIndex: 0 };
  openSettings('global', null, 'storage');
  await settle();
  assert.ok(document.querySelector<HTMLElement>('#settingsRows svg.storage-donut'), 'camembert SVG affiché');
  assert.equal(document.querySelectorAll<HTMLElement>('#settingsRows .storage-row').length, 2);
  closeSettings();
  delete replies.storage_overview;

  // 2. Notation 1–5★ dans la Fiche + Mur des jeux finis dans le Profil
  const { getGameSettings } = await import('../src/js/settings-game.js');
  getGameSettings(state.games[0]).flatMap((c) => c.rows).find((r) => r.id === 'rating')!.choose!(5);
  assert.equal(state.gameMeta['steam:1'].rating, 5);
  openGameHub('steam:1');
  assert.match($('gameHub')!.querySelector<HTMLElement>('.is-stars')!.textContent, /★★★★★/);
  state.gameMeta['steam:1'].status = 'completed';
  closeGameHub();

  const wallCat = getProfileSettings().find((c) => c.label.includes('Mur des jeux finis'));
  assert.ok(wallCat, 'catégorie Mur des jeux finis présente');
  assert.ok(wallCat.rows.some((r) => r.label === state.games[0].title && (r.hint || '').includes('★')), 'jeu fini + étoiles dans le Mur');

  // 3. Badges riches (Manette, Coop locale -> rangée Soirée canapé, Metacritic, Avis Steam) + jauge durée
  const { prefs, setPref } = await import('../src/js/prefs.js');
  const prevInfo = prefs.home_info;
  const prevDetails = state.games[0].details;
  setPref('home_info', 'full');
  state.games[0].details = {
    ...(prevDetails || {}),
    controller_support: 'full',
    local_coop: true,
    metacritic: 94,
    steam_review_score: 96,
    steam_review_desc: 'Extrêmement positif'
  };
  renderStage();
  assert.ok(getHomeRows().some((r) => r.id === 'local_coop' && r.label === 'Soirée canapé'), 'rangée Soirée canapé générée');
  const heroText = $('heroDetails')!.textContent;
  assert.ok(heroText.includes('Manette complète'));
  assert.ok(heroText.includes('Coop locale'));
  assert.ok(heroText.includes('Metacritic 94'));
  assert.ok(heroText.includes('Extrêmement positif'));
  state.games[0].details = prevDetails;
  setPref('home_info', prevInfo);

  // 4. Bilan de sortie de partie (> 5 min)
  emit('vesper://session-ended', { game_id: 'steam:1', title: 'Jeu 1', start_unix: 1_700_000_000, seconds: 3720 });
  await settle();
  assert.match($('sessionCard')!.textContent, /Partie terminée/);
  assert.match($('sessionCard')!.textContent, /Jeu 1/);

  // 5. Sons favoris disponibles
  assert.ok(window.VesperSounds.names.includes('favoriteOn'));
  assert.ok(window.VesperSounds.names.includes('favoriteOff'));
});

test('Stockage : la croix monte jusqu’aux disques, même quand l’un d’eux est vide', async () => {
  const { openSettings, closeSettings } = await import('../src/js/settings.js');
  const drive = (mount: any) => ({ drive: mount, total_bytes: 1e12, free_bytes: 4e11 });
  const game = (id: string, bytes: number) => ({ game_id: id, title: id, store_id: 'steam', install_dir: 'C:\\Games', drive: 'C:\\', bytes });
  replies.storage_overview = { drives: [drive('C:\\'), drive('D:\\')], games: [game('steam:1', 8e10), game('steam:2', 4e10)] };
  const focused = () => [...document.querySelectorAll<HTMLElement>('#settingsRows .focused-row')];
  const focusedDrive = () => focused()[0]?.getAttribute('data-storage-drive');
  state.storage = null as never;
  openSettings('global', null, 'storage');
  await settle();

  await pad('up');
  assert.equal(focused().length, 1, 'un seul élément en évidence');
  assert.equal(focusedDrive(), 'all');
  await pad('left');
  assert.equal(focusedDrive(), 'all', 'butée à gauche');
  await pad('right', 'confirm');
  assert.equal(state.storage.drive, 'C:\\');
  assert.equal(focusedDrive(), 'C:\\', 'le disque choisi reste en évidence');

  // Sans jeu, il n'y a que la barre du haut
  await pad('right', 'confirm');
  assert.equal(state.storage.drive, 'D:\\');
  assert.equal(document.querySelectorAll<HTMLElement>('#settingsRows .storage-row').length, 0);
  await pad('down', 'right', 'right', 'confirm');
  assert.equal(state.storage.mode, 'disk');
  assert.equal(focused()[0].getAttribute('data-storage-mode'), 'disk');
  await pad('left', 'left', 'left', 'confirm');
  assert.equal(state.storage.drive, 'C:\\');

  await pad('down');
  assert.equal(focused()[0].getAttribute('data-storage-idx'), '0');
  await pad('down');
  assert.equal(focused()[0].getAttribute('data-storage-idx'), '1');

  // X change encore de disque, et un disque vide laisse la main sur sa pastille
  await pad('west');
  assert.equal(focusedDrive(), 'D:\\');
  closeSettings();
  delete replies.storage_overview;
});

test('aucune erreur imprévue pendant ces essais', () => assert.deepEqual(errors, []));
