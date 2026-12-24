// Lot E : Centre de contrôle (8 icônes, Alimentation, Sélecteur, maintien Fermer, guide_hold), notifications, DND et erreurs lisibles
import assert from 'node:assert/strict';
import { after, afterEach, beforeEach, test } from 'node:test';
import { calls, dispatchControllerAction, emit, errors, replies, settle, state, tap } from './helpers.js';

const { applyPlayers } = await import('../src/js/players.js');
const { closeConfirmModal } = await import('../src/js/confirm.js');
const { showNotification, showToast, tellUnexpected } = await import('../src/js/feedback.js');
const { closeGameHub } = await import('../src/js/game-hub.js');
const { setLocale } = await import('../src/js/i18n.js');
const { clearLog, isAllowed, keepNotification, readLog, unreadCount } = await import('../src/js/notif-log.js');
const { plainError } = await import('../src/js/plain-error.js');
const { prefs, setPref } = await import('../src/js/prefs.js');
const { closeQuickMenu, openQuickMenu, renderQuickMenu, showQuickPage } = await import('../src/js/quick-menu.js');
const { closeSettings } = await import('../src/js/settings.js');
const $ = (sel: string) => window.document.querySelector<HTMLElement>(sel);
const $$ = (sel: string) => [...window.document.querySelectorAll<HTMLElement>(sel)];
const dockIds = () => $$('#quickMenuDock .quick-dock-btn').map((el) => el.dataset.dockId);

after(() => setTimeout(() => process.exit(), 50));

beforeEach(() => {
  calls.length = 0;
  errors.length = 0;
  setLocale('fr');
  setPref('notify', 'all');
  applyPlayers({} as never);
  clearLog();
  closeQuickMenu();
  closeConfirmModal();
  closeGameHub();
  closeSettings();
  $('#notifStack')!.innerHTML = '';
  $('#toast')!.textContent = '';
  state.bluetooth = { loaded: false, available: true, loading: false, devices: [], nearby: [], scanning: false, busyAddress: null };
  state.music.installed = true;
  state.updates = [];
  state.night = null;
  state.tvStatus = { tv_mode_active: true, stream_mode_active: false, pending_crash_recovery: false, active_game_title: null, last_actions: [] };
});

afterEach(() => {
  closeQuickMenu();
  closeConfirmModal();
  closeGameHub();
  closeSettings();
  setLocale('fr');
  setPref('notify', 'all');
  state.music.installed = false;
  state.bluetooth = { loaded: false, available: true, loading: false, devices: [], nearby: [], scanning: false, busyAddress: null };
});

test('dock par défaut : 8 icônes au plus, icône utile sur le moment, Tout afficher, et barre déjà rangée préservée', async () => {
  await openQuickMenu();
  await settle();
  const base = dockIds();
  assert.ok(base.length <= 8, `8 icônes au plus par défaut, obtenu ${base.length} : ${base.join(', ')}`);
  assert.deepEqual(base, ['home', 'game', 'tv', 'sound', 'music', 'pad', 'profile', 'power']);

  // Tout afficher (□) révèle les icônes mises de côté, puis les range à nouveau
  tap('west');
  assert.ok(dockIds().includes('bluetooth'));
  assert.ok(dockIds().includes('notifs'));
  assert.ok(dockIds().includes('night'));
  tap('west');
  assert.deepEqual(dockIds(), base);

  // Une icône utile sur le moment (jumelage Bluetooth) apparaît toute seule
  closeQuickMenu();
  state.bluetooth = { loaded: false, available: true, loading: false, devices: [], nearby: [], scanning: true, busyAddress: null };
  await openQuickMenu();
  await settle();
  assert.ok(dockIds().includes('bluetooth'));
  closeQuickMenu();
  state.bluetooth = { loaded: false, available: true, loading: false, devices: [], nearby: [], scanning: false, busyAddress: null };

  // Un joueur qui a déjà rangé sa barre garde exactement la sienne
  state.layout.orders.dock = ['home', 'tv', 'bluetooth', 'night', 'power'];
  state.layout.hidden_dock = [];
  await openQuickMenu();
  await settle();
  assert.ok(dockIds().includes('bluetooth'));
  assert.ok(dockIds().includes('night'));
  assert.ok(!dockIds().includes('notifs'), 'la nouvelle icône Notifications ne s’impose pas sur une barre déjà rangée');
});

test('Alimentation : sous-titres redondants retirés, les utiles gardés', async () => {
  await openQuickMenu();
  showQuickPage('power');
  const rows = $$('#quickMenuItems .quick-row').map((el) => ({
    label: el.querySelector('.quick-row-label')!.textContent!.trim(),
    sub: el.querySelector('.quick-row-sub')!.textContent!.trim()
  }));
  const subOf = (label: string) => rows.find((r) => r.label === label)?.sub ?? '';
  assert.equal(subOf('Éteindre le PC'), '');
  assert.equal(subOf('Redémarrer le PC'), '');
  assert.equal(subOf('Quitter Vesper'), '');
  assert.ok(subOf('Mettre en veille').length > 0, 'sur la télé, le réveil sur la télé reste expliqué');
  assert.ok(subOf('Réduire Vesper').length > 0);
  assert.ok(subOf('Minuterie').length > 0);
});

test('Sélecteur : initiale à la place du triangle sans jaquette, et Fermer loin de Reprendre avec maintien 0,8 s', async () => {
  const g1 = state.games[0];
  const g2 = state.games[1];
  const prev1 = g1.cover_data_url;
  const prev2 = g2.cover_data_url;
  const prevPlayed2 = g2.last_played_unix;
  g1.cover_data_url = 'http://asset.localhost/g1.jpg';
  g2.cover_data_url = null;
  g2.hero_data_url = null;
  g2.last_played_unix = 400;

  await openQuickMenu(g1.title);
  showQuickPage('game');

  const rows = $$('#quickMenuItems .quick-row');
  assert.equal(rows[0].querySelector('.quick-row-label')!.textContent, 'Reprendre la partie');
  assert.ok(rows[0].querySelector('img.quick-row-cover'));
  assert.equal(rows[1].querySelector('.quick-row-initial')?.textContent, 'J', 'vignette initiale pour un jeu sans jaquette');
  const closeRow = rows.at(-1)!;
  assert.equal(closeRow.querySelector('.quick-row-label')!.textContent, 'Fermer le jeu');
  assert.ok(closeRow.classList.contains('is-apart'), 'Fermer séparé du reste');

  // Aller sur Fermer : un appui court ne ferme pas et dit « Maintenez pour fermer »
  state.quickMenu.index = rows.length - 1;
  renderQuickMenu();
  replies.close_game = true;
  dispatchControllerAction('confirm', 'playstation');
  assert.ok($('#cursor')!.classList.contains('holding'));
  assert.ok($('#cursor')!.classList.contains('on-row'));
  dispatchControllerAction('confirm_up', 'playstation');
  assert.ok(!$('#cursor')!.classList.contains('holding'));
  assert.equal(calls.filter((c) => c.cmd === 'close_game').length, 0);
  assert.equal($$('#quickMenuItems .quick-row').at(-1)!.querySelector('.quick-row-sub')!.textContent, 'Maintenez pour fermer');

  // À la souris : clic ouvre la confirmation
  $$('#quickMenuItems .quick-row').at(-1)!.click();
  assert.equal(state.confirmModal.open, true);
  closeConfirmModal();

  // Maintien 0,8 s à la manette : ferme directement le jeu
  await openQuickMenu(g1.title);
  showQuickPage('game');
  state.quickMenu.index = $$('#quickMenuItems .quick-row').length - 1;
  renderQuickMenu();
  dispatchControllerAction('confirm', 'playstation');
  await new Promise((resolve) => setTimeout(resolve, 860));
  assert.deepEqual(calls.findLast((c) => c.cmd === 'close_game')?.args, { force: false });
  assert.ok(!$('#cursor')!.classList.contains('holding'));
  assert.equal(state.quickMenu.open, false);

  g1.cover_data_url = prev1;
  g2.cover_data_url = prev2;
  g2.last_played_unix = prevPlayed2;
});

test('guide_hold ouvre directement le Sélecteur, sans refermer si on garde appuyé encore', async () => {
  emit('vesper://pad', { action: 'guide_hold', brand: 'playstation' });
  await settle();
  assert.equal(state.quickMenu.open, true);
  assert.equal(state.quickMenu.page, 'game');

  // Garder PS appuyé encore ne referme rien
  emit('vesper://pad', { action: 'guide_hold', brand: 'playstation' });
  await settle();
  assert.equal(state.quickMenu.open, true);
  assert.equal(state.quickMenu.page, 'game');
  closeQuickMenu();

  // Depuis un jeu avec page: 'switcher' dans guide-over-game
  emit('vesper://guide-over-game', { title: 'Jeu 1', over_game: true, page: 'switcher' });
  await settle();
  assert.equal(state.quickMenu.open, true);
  assert.equal(state.quickMenu.page, 'game');
  assert.equal(state.quickMenu.resumeTitle, 'Jeu 1');
});

test('erreurs techniques filtrées dans feedback.js et plain-error.js, phrases du moteur intactes', () => {
  // Erreurs techniques -> phrase générique + détail journalisé
  for (const raw of [
    "TypeError: Cannot read properties of null (reading 'id')",
    'ReferenceError: foo is not defined',
    'Access is denied. (os error 5)',
    'Erreur 0x80070005',
    'The system cannot find the file specified.',
    'command unknown_cmd not found'
  ]) {
    errors.length = 0;
    showToast(raw, true);
    assert.equal($('#toast')!.textContent, 'Un problème est survenu. Réessayez.', raw);
    assert.equal(errors.length, 1, `détail envoyé au journal pour : ${raw}`);
    assert.ok(errors[0].includes(raw));
  }

  // Phrase du moteur suivie d'un détail OS : le début clair reste, le détail part au journal
  errors.length = 0;
  showToast("Impossible d'ouvrir Spotify : Accès refusé. (os error 5)", true);
  assert.equal($('#toast')!.textContent, "Impossible d'ouvrir Spotify.");
  assert.equal(errors.length, 1);

  // Vraies phrases traduites du moteur : passent sans changement, rien au journal
  for (const clear of ['La télé ne répond pas.', 'Son : refusé', 'Aucune manette Bluetooth trouvée.']) {
    errors.length = 0;
    showToast(clear, true);
    assert.equal($('#toast')!.textContent, clear);
    assert.equal(errors.length, 0);
  }

  // En anglais, un message traduit du moteur comme Spotify ne doit pas être confondu avec une erreur réseau brute
  setLocale('en');
  assert.deepEqual(plainError('Spotify connection refused or cancelled.'), {
    text: 'Spotify connection refused or cancelled.',
    detail: null
  });
  assert.equal(plainError('tcp connect error: connection refused').text, 'Something went wrong. Try again.');
  setLocale('fr');

  // tellUnexpected filtre aussi
  errors.length = 0;
  tellUnexpected(['HDR is not supported by this screen', 'Son : refusé']);
  assert.equal($('#toast')!.textContent, 'Un problème est survenu. Réessayez. · Son : refusé');
  assert.equal(errors.length, 1);
});

test('historique des notifications : 50 max par joueur, point sur l’icône, ✕ ouvre, △ efface', async () => {
  const base = Date.now() - 100000;
  for (let i = 0; i < 55; i++) {
    keepNotification({ kind: 'error', title: `Erreur ${i}`, body: '' }, true, base + i * 5000);
  }
  assert.equal(readLog().list.length, 50, 'limité aux 50 dernières');
  assert.equal(readLog().list[0].title, 'Erreur 54');
  assert.ok(unreadCount() > 0);

  // Isolé par joueur
  applyPlayers({ players: [{ id: 'p-2', name: 'Deux', color: '#ffa27c' }], active_player: 'p-2' } as never);
  assert.equal(readLog().list.length, 0, 'autre joueur : historique séparé');
  applyPlayers({ players: [{ id: 'owner', name: 'Un', color: '#7db4ff' }], active_player: 'owner' } as never);
  assert.equal(readLog().list.length, 50);

  // Point visible sur l'icône Notifications (qui devient aussi utile), puis effacé à l'ouverture
  await openQuickMenu();
  await settle();
  assert.ok($('#quickMenuDock [data-dock-id="notifs"] .quick-dock-news'), 'point présent quand il y a du nouveau');
  showQuickPage('notifs');
  assert.equal(unreadCount(), 0);
  assert.equal($('#quickMenuDock [data-dock-id="notifs"] .quick-dock-news'), null);

  // ✕ sur une alerte batterie ouvre la page Manette
  clearLog();
  keepNotification({ kind: 'battery', title: 'Batterie faible', body: '10 %' }, true);
  keepNotification({ kind: 'update', title: 'Jeu 1 mis à jour', body: '' }, true, Date.now() + 4000);
  showQuickPage('notifs');
  // Ligne 0 = réglage DND, ligne 1 = Jeu 1 mis à jour, ligne 2 = Batterie faible
  tap('down');
  tap('down');
  tap('confirm');
  assert.equal(state.quickMenu.page, 'pad');

  // ✕ sur une mise à jour d'un jeu ouvre sa Fiche
  showQuickPage('notifs');
  tap('down');
  tap('confirm');
  assert.equal(state.gameHub.open, true);
  assert.equal(state.gameHub.gameId, 'steam:1');
  closeGameHub();

  // △ efface tout
  await openQuickMenu();
  showQuickPage('notifs');
  assert.ok(readLog().list.length > 0);
  tap('north');
  assert.equal(readLog().list.length, 0);
});

test('Ne pas déranger : all / important / none, vidéo plein écran, et bascule rapide', async () => {
  // important : garde erreur, batterie, mise à jour, manette perdue, clip ; masque succès et info (mais les garde dans l'historique)
  setPref('notify', 'important');
  showNotification({ kind: 'trophy', title: 'Premier pas', body: 'Jeu 1' });
  assert.equal($$('#notifStack .ps-notif').length, 0);
  assert.equal(readLog().list[0]?.title, 'Premier pas', 'gardé dans l’historique');

  showNotification({ kind: 'error', title: 'Disque plein' });
  assert.equal($$('#notifStack .ps-notif').length, 1);

  // none : rien à l'écran pour les messages non demandés, mais réponse directe au joueur toujours affichée
  $('#notifStack')!.innerHTML = '';
  setPref('notify', 'none');
  showNotification({ kind: 'update', title: 'Mise à jour prête' });
  showToast('Batterie faible', false, { kind: 'battery', news: true });
  assert.equal($$('#notifStack .ps-notif').length, 0);
  assert.ok(readLog().list.some((e) => e.title === 'Mise à jour prête'));
  assert.ok(readLog().list.some((e) => e.title === 'Batterie faible'));

  showToast('Ajouté aux favoris', false, { kind: 'success' });
  assert.equal($$('#notifStack .ps-notif').length, 1, 'réponse directe au joueur toujours montrée');

  // Vidéo Multimédia en plein écran (watching = true) : coupe les notifications sauf clip / avertissement minuterie
  setPref('notify', 'all');
  assert.equal(isAllowed({ kind: 'trophy' }, true), false);
  assert.equal(isAllowed({ kind: 'error' }, true), false);
  assert.equal(isAllowed({ kind: 'clip' }, true), true);
  assert.equal(isAllowed({ kind: 'warning' }, true), true);

  // Bascule rapide dans la page Notifications
  await openQuickMenu();
  showQuickPage('notifs');
  assert.equal(prefs.notify, 'all');
  tap('confirm');
  assert.equal(prefs.notify, 'important');
  tap('confirm');
  assert.equal(prefs.notify, 'none');
  tap('left');
  assert.equal(prefs.notify, 'important');
});

test('préparation paresseuse : dessiner le Centre de contrôle fermé ne parle pas au moteur et ne joue aucun son', () => {
  const played: string[] = [];
  const realPlay = window.VesperSounds.play;
  window.VesperSounds.play = (name) => {
    played.push(name);
  };
  calls.length = 0;
  $('#quickMenuDock')!.innerHTML = '';

  renderQuickMenu();
  assert.equal(state.quickMenu.open, false);
  assert.ok(dockIds().length > 0, 'le dock est déjà prêt dans le DOM');
  assert.equal(calls.length, 0, 'aucun appel au moteur');
  assert.equal(played.length, 0, 'aucun son');

  window.VesperSounds.play = realPlay;
});
