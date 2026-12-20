import assert from 'node:assert/strict';
import { after, beforeEach, test } from 'node:test';
import { calls, dispatchControllerAction, emit, errors, press, replies, settle, state } from './helpers.js';

const $ = (id) => document.getElementById(id);
const toast = () => $('toast').textContent;
const last = (cmd) => calls.filter((c) => c.cmd === cmd).at(-1)?.args;
const pad = async (...actions) => {
  for (const action of actions) dispatchControllerAction(action, 'playstation');
  await settle();
};
const status = (active, ...notes) => ({ tv_mode_active: active, pending_crash_recovery: false, active_game_title: null, last_actions: notes });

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
  assert.ok($('launchScreen').classList.contains('open'));

  // Un second appui ne relance pas le jeu
  await pad('confirm');
  assert.equal(calls.filter((c) => c.cmd === 'launch_installed_game').length, 1);

  emit('vesper://launch', { game_id: 'steam:1', state: 'front', message: null });
  assert.equal(state.launching, null);
  assert.ok(!$('launchScreen').classList.contains('open'));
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
  assert.match($('launchScreen').textContent, /Steam attend une réponse/);
  await pad('confirm');
  assert.ok(calls.some((c) => c.cmd === 'show_launcher'));
  await pad('right', 'confirm');
  assert.equal(state.launching, null);
});

test('un lancement raté ferme l’écran et dit pourquoi', async () => {
  state.tvStatus = status(true);
  replies.launch_installed_game = () => Promise.reject('Jeu introuvable');
  await pad('confirm');
  assert.equal(state.launching, null);
  assert.equal(toast(), 'Jeu introuvable');
  assert.deepEqual(errors.splice(0), ['launch_installed_game : Jeu introuvable']);
  replies.launch_installed_game = null;
});

// --- Passage sur la télé

test('aller sur la télé, puis revenir au Bureau', async () => {
  replies.activate_tv_mode = status(true, 'Télé allumée');
  replies.restore_desktop_now = status(false, 'Bureau restauré');
  $('btnToggleTvMode').click();
  assert.ok(state.busyMessage, 'les boutons sont bloqués pendant la bascule');
  await pad('right');
  assert.equal(state.busyMessage, null);
  assert.equal(state.selectedIndex, 0);
  assert.equal(state.tvStatus.tv_mode_active, true);
  assert.equal(toast(), 'Télé allumée');
  $('btnToggleTvMode').click();
  await settle();
  assert.equal(state.tvStatus.tv_mode_active, false);
  assert.equal(toast(), 'Bureau restauré');
});

test('télé absente : le message s’affiche et Vesper reste utilisable', async () => {
  replies.activate_tv_mode = () => Promise.reject('Télé non détectée');
  $('btnToggleTvMode').click();
  await settle();
  assert.equal(toast(), 'Télé non détectée');
  assert.equal(state.busyMessage, null);
  assert.equal(state.tvStatus.tv_mode_active, false);
  errors.length = 0;
});

// --- Ajout de jeux

const type = (id, value) => ($(id).value = value);

test('ajouter un jeu à la main', async () => {
  const added = { ...state.games[0], id: 'manual:1', store_id: 'manual', title: 'Celeste' };
  replies.add_manual_game = {
    library: { games: [added, ...state.games], stores: state.stores },
    settings: { manual_games: [{ id: 'manual:1', title: 'Celeste', exe_path: 'D:\\Celeste.exe' }] }
  };
  $('btnAddGame').click();
  assert.equal(state.libraryModal.open, true);
  type('manualExeInput', 'D:\\Celeste.exe');
  type('manualTitleInput', 'Celeste');
  $('btnSubmitManualForm').click();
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
  type('manualTitleInput', '<img src=x onerror=alert(1)>"');
  await press('rb');
  assert.equal(state.libraryModal.tab, 'folders');
  await press('lb');
  assert.equal($('manualTitleInput').value, '<img src=x onerror=alert(1)>"');
  assert.equal(document.querySelectorAll('#libraryModalBody img').length, 0);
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
  document.querySelector(`[data-unhide-id="${id}"]`).click();
  await settle();
  assert.deepEqual(last('set_game_hidden'), { gameId: id, hidden: false });
  assert.ok(state.games.every((g) => !g.hidden));
  closeLibraryModal();
});

test('retirer un jeu demande confirmation, « Annuler » d’abord', async () => {
  const { openRemoveManualConfirm } = await import('../src/js/library.js');
  const game = { id: 'manual:1', title: 'Celeste' };
  replies.remove_manual_game = { library: { games: state.games.filter((g) => g.id !== game.id), stores: state.stores }, settings: {} };
  openRemoveManualConfirm(game);
  await pad('confirm');
  assert.equal(state.confirmModal.open, false);
  assert.equal(last('remove_manual_game'), undefined);
  openRemoveManualConfirm(game);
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

test('l’assistant se fait entièrement à la manette', async () => {
  const { openSetupWizard } = await import('../src/js/setup.js');
  const tv = { id: 'tv', name: 'TV', label: 'TV du salon', is_active: true, current_width: 3840, current_height: 2160, current_hz: 60, resolutions: ['3840x2160'], refresh_rates: [120, 60] };
  replies.refresh_hardware = { displays: [tv], audio_outputs: [], xinput_controllers: 1 };
  state.globalProfile.setup_completed = false;
  openSetupWizard();
  await settle();
  await pad('confirm');
  assert.equal(state.globalProfile.target_display, 'tv');
  assert.equal(state.setupStep, 1);
  await pad('cancel');
  assert.equal(state.setupStep, 0, 'retour en arrière');
  for (let i = 0; i < 5; i++) await pad('confirm');
  assert.equal(state.setupStep, 5);
  await pad('down', 'confirm');
  assert.equal(state.setupOpen, false);
  assert.equal(last('save_global_profile').profile.setup_completed, true);
  assert.equal(last('activate_tv_mode'), undefined, 'resté sur cet écran');
});

// --- Centre de contrôle PS5 et notifications

test('le Centre de contrôle navigue entre le dock, les cartes et le tiroir Son', async () => {
  replies.get_volume = { percent: 60, muted: false };
  replies.sound_mixer = { outputs: [{ id: 'tv', name: 'TV HDMI', current: true }], sessions: [] };
  replies.change_volume = ({ delta }) => ({ percent: 60 + delta, muted: false });

  await pad('guide');
  assert.equal(state.quickMenu.open, true);
  assert.equal(state.quickMenu.zone, 'dock');
  assert.ok(document.querySelectorAll('#quickMenuDock .quick-dock-btn').length >= 5);
  assert.ok(document.querySelectorAll('#quickMenuItems .quick-card').length >= 1);

  // Haut passe sur les cartes d'activité, Bas revient sur le dock
  await pad('up');
  assert.equal(state.quickMenu.zone, 'cards');
  await pad('down');
  assert.equal(state.quickMenu.zone, 'dock');

  // Aller sur l'icône Son, ouvrir le tiroir, ajuster le volume à droite, puis revenir
  const dockButtons = [...document.querySelectorAll('#quickMenuDock .quick-dock-btn')];
  const soundIdx = dockButtons.findIndex((b) => b.getAttribute('aria-label') === 'Son');
  assert.ok(soundIdx >= 0);
  for (let i = 0; i < soundIdx; i++) await pad('right');
  assert.equal(state.quickMenu.dockIndex, soundIdx);

  await pad('confirm');
  assert.equal(state.quickMenu.page, 'sound');
  assert.ok($('quickMenuSurface').classList.contains('is-popover'));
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
  $('notifStack').innerHTML = '';
  emit('vesper://notify', {
    kind: 'clip',
    title: 'Clip enregistré',
    body: 'Jeu 1 · 1 min',
    thumb: 'http://vesper-clip.localhost/thumb.jpg'
  });
  await settle();
  const card = document.querySelector('#notifStack .ps-notif.ps-notif-clip');
  assert.ok(card);
  assert.match(card.textContent, /Clip enregistré/);
  assert.match(card.textContent, /Jeu 1 · 1 min/);
  assert.ok(card.querySelector('.ps-notif-thumb img'));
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
  assert.match($('quickMenuHints').textContent, /Retour au jeu/);

  await pad('cancel');
  assert.ok(last('resume_game') === undefined && calls.some((c) => c.cmd === 'resume_game'));
  assert.ok(overGame(), 'l’accueil ne doit pas passer à l’écran avant le jeu');
  await backToGame();
  assert.equal(overGame(), false);
});

test('par-dessus le jeu : fermer demande confirmation, annuler ramène au menu', async () => {
  await guide();
  await pad('confirm', 'down', 'confirm');
  assert.equal(state.confirmModal.open, true);
  assert.ok(overGame());
  await pad('cancel');
  assert.equal(state.quickMenu.open, true);
  assert.ok(overGame());

  replies.close_game = true;
  await pad('confirm', 'down', 'confirm', 'right', 'confirm');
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

test('raccourci direct Favori à la manette (west)', async () => {
  const favIds = new Set(state.favoriteGameIds);
  replies.set_game_favorite = ({ gameId, favorite }) => {
    if (favorite) favIds.add(gameId);
    else favIds.delete(gameId);
    return { favorite_game_ids: [...favIds] };
  };
  const gameId = state.games[0].id;
  const wasFav = favIds.has(gameId);
  await pad('west');
  assert.equal(state.favoriteGameIds.includes(gameId), !wasFav);
  assert.equal(document.getElementById('btnGameFavorite').classList.contains('is-fav'), !wasFav);
  await pad('west');
  assert.equal(state.favoriteGameIds.includes(gameId), wasFav);
  assert.equal(document.getElementById('btnGameFavorite').classList.contains('is-fav'), wasFav);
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
  assert.match(document.getElementById('gameHub').textContent, /Jeu 1/);
  assert.match(document.getElementById('gameHub').textContent, /Clips et captures \(1\)/);

  // Changer le statut (3e bouton d'action : Jouer -> Favori -> Statut)
  await pad('right', 'right', 'confirm');
  assert.match(document.getElementById('gameHub').textContent, /À faire/);

  // Enregistrer une note personnelle
  const { saveGameNote } = await import('../src/js/game-hub.js');
  saveGameNote(state.games[0].id, 'Finir la quête secondaire');
  assert.match(document.getElementById('gameHub').textContent, /Finir la quête secondaire/);

  // Fermer le hub avec Retour (cancel)
  await pad('cancel');
  assert.equal(state.gameHub.open, false);
  assert.equal(document.body.classList.contains('hub-open'), false);
});

test('hub d’un jeu : l’étiquette de mise à jour dit l’avancement réel', async () => {
  const update = { game_id: 'steam:1', store: 'steam', title: 'Jeu 1', state: 'downloading', progress: 0.42, new_install: false };
  const pill = () => [...document.querySelectorAll('#gameHub .hub-pill')].map((el) => el.textContent).join(' | ');

  state.updates = [update];
  await pad('create');
  assert.match(pill(), /Téléchargement · 42 %/);
  await pad('cancel');

  // Epic ne donne pas d'avancement : pas de « 0 % » inventé
  state.updates = [{ ...update, state: 'available', progress: null }];
  await pad('create');
  assert.match(pill(), /Mise à jour disponible/);
  assert.doesNotMatch(pill(), /%/);
  await pad('cancel');
  state.updates = [];
});

test('réglages Streaming (Moonlight) et passage en mode Streaming', async () => {
  const { getGlobalSettings } = await import('../src/js/settings-global.js');
  const cat = getGlobalSettings().find((c) => c.label === 'Streaming (Moonlight)');
  assert.ok(cat, 'la catégorie Streaming (Moonlight) existe');
  assert.ok(cat.rows.some((r) => r.label === 'Écran virtuel'));
  assert.ok(cat.rows.some((r) => r.label === 'Exclure l’écran virtuel du Bureau'));

  replies.activate_stream_mode = () => ({
    tv_mode_active: true,
    stream_mode_active: true,
    pending_crash_recovery: false,
    active_game_title: null,
    last_actions: ['Écran Virtuel allumé, écrans du bureau éteints']
  });
  const row = cat.rows.find((r) => r.label === 'Passer en mode Streaming maintenant');
  row.run();
  await settle();
  assert.equal(state.tvStatus.stream_mode_active, true);
  assert.equal(document.getElementById('btnToggleTvMode').textContent, 'Quitter Streaming');

  state.tvStatus.tv_mode_active = false;
  state.tvStatus.stream_mode_active = false;
});

test('aucune erreur imprévue pendant ces essais', () => assert.deepEqual(errors, []));
