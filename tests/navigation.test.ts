import assert from 'node:assert/strict';
import { after, test } from 'node:test';
import { calls, chosen, COLUMNS, dispatchControllerAction, emit, errors, format, nextCardIndex, press, replies, settle, state, tap } from './helpers.js';

// L'horloge et la batterie tournent sans fin
after(() => setTimeout(() => process.exit(), 50));

test('déplacement dans une grille de 3 colonnes et 8 jeux', () => {
  const go = (direction: string, index: number) => nextCardIndex(direction, index, 8, 3);
  assert.equal(go('right', 7), 0);
  assert.equal(go('left', 0), 7);
  assert.equal(go('up', 1), 1);
  assert.equal(go('up', 4), 1);
  assert.equal(go('down', 1), 4);
  assert.equal(go('down', 5), 7, 'dernière ligne incomplète');
  assert.equal(go('down', 6), 6);
});

test('au démarrage, le dernier jeu joué est choisi', () => {
  assert.equal(state.screen, 'home');
  assert.equal(state.games.length, 9);
  assert.equal(chosen()!.getAttribute('aria-label'), 'Jeu 1');
});

test('accueil : gauche / droite, rangées et en-tête', async () => {
  await press('right');
  assert.equal(chosen()!.getAttribute('aria-label'), 'Jeu 2');
  await press('rt');
  assert.equal(state.homeRowId, 'favorites');
  assert.equal(document.querySelector<HTMLElement>('.row-tab.active')!.textContent, 'Favoris');
  assert.equal(chosen()!.getAttribute('aria-label'), 'Jeu 3');
  await press('lt');
  assert.equal(chosen()!.getAttribute('aria-label'), 'Jeu 2', 'la rangée se souvient de son jeu');
  await press('up');
  assert.equal(state.zone, 'header');
  await press('cancel');
  assert.equal(state.zone, 'cards');
});

test('bibliothèque : grille, filtres et retour', async () => {
  await press('rb');
  assert.equal(state.screen, 'library');
  state.selectedIndex = 0;
  await press('down');
  assert.equal(state.selectedIndex, COLUMNS);
  await press('rt');
  assert.notEqual(state.activeFilter, 'all');
  assert.equal(state.screen, 'library');
  await press('lt');
  assert.equal(state.activeFilter, 'all');
  await press('cancel');
  assert.equal(state.screen, 'home');
});

test('L1 / R1 ne changent que d’écran, en boucle, quel que soit l’onglet ouvert', async () => {
  const seen = [];
  for (let i = 0; i < 4; i++) {
    await press('rb');
    seen.push(state.screen);
    if (state.screen === 'library') await press('rt', 'up');
  }
  assert.deepEqual(seen, ['library', 'media', 'deals', 'home']);
  for (let i = 0; i < 4; i++) {
    await press('lb');
    seen.push(state.screen);
  }
  assert.deepEqual(seen.slice(4), ['deals', 'media', 'library', 'home']);
  state.activeFilter = 'all';
});

test('l’en-tête et les boutiques montrent les boutons qui les font défiler', () => {
  const pads = (sel: string) => [...document.querySelectorAll<HTMLElement>(`${sel} .bumper-hint`)].map((el) => el.dataset.padBtn);
  assert.deepEqual(pads('.screen-tabs'), ['lb', 'rb']);
  assert.deepEqual(pads('#storeTabs'), ['lt', 'rt']);
  assert.equal(document.querySelector<HTMLElement>('.screen-tabs .home-only'), null);
});

test('au clavier : Q / E pour l’écran, Page pour l’onglet', () => {
  const key = (k: any, extra?: object) => document.body.dispatchEvent(new window.KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true, ...extra }));
  key('e');
  assert.equal(state.screen, 'library');
  key('PageDown');
  assert.notEqual(state.activeFilter, 'all');
  key('PageUp');
  assert.equal(state.activeFilter, 'all');
  key('q');
  assert.equal(state.screen, 'home');
});

const hold = (k: string, times = 8) => {
  for (let i = 0; i < times; i++) {
    (document.activeElement || document.body).dispatchEvent(new window.KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true, repeat: i > 0 }));
  }
};

test('touche maintenue : Échap, Q, E et les raccourcis n’agissent qu’une fois', async () => {
  hold('e');
  assert.equal(state.screen, 'library');
  hold('q');
  assert.equal(state.screen, 'home');

  state.selectedIndex = 0; // sinon Échap revient d'abord au premier jeu
  hold('Escape');
  assert.equal(state.quickMenu.open, true, 'le menu s’ouvre et reste ouvert');
  hold('Escape');
  assert.equal(state.quickMenu.open, false, 'le menu se ferme et reste fermé');

  calls.length = 0;
  replies.set_game_favorite = { favorite_game_ids: ['steam:3'] };
  hold('f');
  assert.equal(calls.filter((c) => c.cmd === 'set_game_favorite').length, 1, 'le favori ne clignote pas');
  await settle();
  delete replies.set_game_favorite;
});

test('touche ou gâchette maintenue : les flèches défilent, les onglets font le tour sans s’emballer', async () => {
  state.selectedIndex = 0;
  hold('ArrowRight', 4);
  assert.equal(state.selectedIndex, 4);
  hold('e');
  const tabs = [...document.querySelectorAll<HTMLElement>('#storeTabList [data-filter]')].map((tab) => tab.dataset.filter);
  assert.equal(state.activeFilter, tabs[0]);
  hold('PageDown', 40);
  assert.equal(state.activeFilter, tabs[1], 'une rafale ne passe qu’un onglet');
  for (let i = 2; i <= tabs.length; i++) {
    await new Promise((resolve) => setTimeout(resolve, 310));
    for (let n = 0; n < 10; n++) dispatchControllerAction('rt', 'playstation', true);
    assert.equal(state.activeFilter, tabs[i % tabs.length], 'un onglet à la fois, puis retour au premier');
  }
  tap('rt');
  tap('rt');
  assert.equal(state.activeFilter, tabs[2], 'des appuis rapides comptent tous');
  tap('lt');
  tap('lt');
  hold('q');
  assert.equal(state.screen, 'home');
});

test('touche maintenue dans la recherche : le texte se répète, pas le raccourci qui l’a ouverte', () => {
  const search = document.getElementById('librarySearch') as HTMLInputElement;
  const repeats = (k: string, first: boolean) => {
    if (first) hold(k, 1);
    return search.dispatchEvent(new window.KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true, repeat: true }));
  };
  hold('/', 1);
  assert.equal(document.activeElement, search);
  assert.equal(repeats('/', false), false, 'le raccourci encore enfoncé n’écrit rien');
  assert.equal(repeats('Backspace', true), true, 'effacer en continu marche toujours');
  assert.equal(repeats('a', true), true);
  hold('Escape');
  assert.equal(state.quickMenu.open, false, 'Échap quitte la recherche sans enchaîner sur le menu');
  assert.equal(state.screen, 'library');
  hold('q');
});

test('bouton maintenu : il s’arrête au bout de la rangée', async () => {
  state.selectedIndex = 0;
  await settle();
  for (let i = 0; i < 30; i++) dispatchControllerAction('right', 'playstation');
  assert.equal(state.selectedIndex, 7);
});

test('chaque écran s’ouvre et se ferme à la manette', async () => {
  await press('guide');
  assert.equal(state.quickMenu.open, true);
  await press('down', 'up', 'cancel');
  assert.equal(state.quickMenu.open, false);

  await press('north');
  assert.equal(state.settings.mode, 'game');
  await press('down', 'up', 'cancel', 'cancel');
  assert.equal(state.settings.mode, null);
});

test('toutes les catégories des réglages s’affichent', async () => {
  const { openSettings, closeSettings } = await import('../src/js/settings.js');
  for (const mode of ['global', 'profile', 'updates', 'music', 'clips', 'game']) {
    openSettings(mode);
    await settle();
    assert.equal(state.settings.mode, mode);
    const tabs = document.querySelectorAll<HTMLElement>('#settingsView [data-category]').length;
    for (let i = 0; i < tabs; i++) dispatchControllerAction('rb', 'playstation');
    closeSettings();
  }
});

test('« Ouvrir les journaux » est dans les réglages', async () => {
  const { getGlobalSettings } = await import('../src/js/settings-global.js');
  const row = getGlobalSettings().flatMap((c) => c.rows).find((r) => r.label === 'Ouvrir les journaux');
  row!.run!();
  assert.ok(calls.some((c) => c.cmd === 'open_logs'));
});

test('une erreur de Vesper est affichée et notée dans le journal', async () => {
  emit('vesper://tv-error', { message: 'Télé introuvable' });
  assert.equal(document.getElementById('toast')!.textContent, 'Télé introuvable');
  replies.open_logs = () => Promise.reject('dossier absent');
  const { invokeBackend } = await import('../src/js/backend.js');
  await assert.rejects(async () => invokeBackend('open_logs'));
  assert.deepEqual(errors.splice(0), ['open_logs : dossier absent']);
});

test('les durées : morceaux en millisecondes, clips en secondes', () => {
  assert.equal(format.formatTrackTime(180000), '3:00');
  assert.equal(format.formatClipLength(95), '1:35');
});

test('menu rapide sur le Bureau : ouvre en transparence et referme sans toucher à la télé', async () => {
  calls.length = 0;
  emit('vesper://guide-over-game', { title: null, over_game: true, desktop_overlay: true });
  await settle();
  assert.equal(state.quickMenu.open, true);
  assert.equal(state.quickMenu.fromDesktopOverlay, true);
  assert.equal(state.overGame, true);
  assert.ok(
    document.getElementById('quickMenuHints')!.textContent.includes('Fermer'),
    'sur le Bureau sans jeu, Rond affiche Fermer'
  );
  await press('cancel');
  assert.equal(state.quickMenu.open, false);
  assert.ok(calls.some((c) => c.cmd === 'dismiss_desktop_overlay'));
  assert.ok(!calls.some((c) => c.cmd === 'activate_tv_mode'));

  // Re-ouvert puis fermé par perte de focus côté Windows
  emit('vesper://guide-over-game', { title: null, over_game: true, desktop_overlay: true });
  await settle();
  assert.equal(state.quickMenu.open, true);
  emit('vesper://desktop-overlay-dismissed');
  await settle();
  assert.equal(state.quickMenu.open, false);
  assert.equal(state.overGame, false);
});

test('fermer le jeu depuis le Sélecteur du menu rapide + cartes d’activité + L1/R1 entre tiroirs', async () => {
  calls.length = 0;
  let closeAttempts = 0;
  replies.close_game = ({ force }: { force: any }) => {
    closeAttempts += 1;
    return force ? true : false;
  };
  replies.active_session_info = () => ({
    game_id: 'steam:1',
    title: 'Hades',
    start_unix: Math.floor(Date.now() / 1000) - 4200,
    elapsed_seconds: 4200
  });
  emit('vesper://guide-over-game', { title: 'Hades', over_game: true, desktop_overlay: true });
  await settle();

  // Plus de doublon "Fermer le jeu" sur le dock ni en carte directe : remplacé par Session en cours
  const cardsText = document.getElementById('quickMenuItems')!.textContent;
  assert.match(cardsText, /En cours.*Hades.*En jeu depuis 1 h 10/s, 'une seule carte pour la partie en cours');
  assert.equal(document.querySelector<HTMLElement>('#quickMenuDock [aria-label="Fermer le jeu"]'), null, 'pas de doublon sur le dock');

  // Ouvrir le tiroir Sélecteur, naviguer vers Son avec R1, revenir avec L1, puis fermer le jeu
  const switcherDock = document.querySelector<HTMLElement>('#quickMenuDock [aria-label="Sélecteur"]');
  assert.ok(switcherDock, 'bouton Sélecteur présent dans la barre');
  switcherDock.click();
  await settle();
  assert.equal(state.quickMenu.page, 'game');

  await press('rb');
  assert.equal(state.quickMenu.page, 'sound', 'R1 passe directement au tiroir suivant');
  await press('lb');
  assert.equal(state.quickMenu.page, 'game', 'L1 revient directement au Sélecteur');

  const closeRow = [...document.querySelectorAll<HTMLElement>('#quickMenuItems [data-quick]')].find((b) =>
    b.textContent.includes('Fermer le jeu')
  );
  assert.ok(closeRow, 'Fermer le jeu disponible dans le Sélecteur');
  closeRow.click();
  await settle();
  assert.equal(state.confirmModal.open, true);
  assert.ok(document.getElementById('confirmModalBody')!.textContent.includes('Fermer Hades'));

  (document.getElementById('btnConfirmOk') as HTMLButtonElement).click();
  await settle();
  assert.equal(closeAttempts, 1);
  assert.ok(calls.some((c) => c.cmd === 'close_game' && c.args.force === false));
  assert.equal(state.confirmModal.open, true, 'propose de forcer la fermeture');

  (document.getElementById('btnConfirmOk') as HTMLButtonElement).click();
  await settle();
  assert.equal(closeAttempts, 2);
  assert.ok(calls.some((c) => c.cmd === 'close_game' && c.args.force === true));
  assert.equal(state.confirmModal.open, false);
  assert.equal(state.quickMenu.resumeTitle, null);
  delete replies.close_game;
  delete replies.active_session_info;
});

const switcherRows = () => [...document.querySelectorAll<HTMLElement>('#quickMenuItems [data-quick]')];
const rowNames = () => switcherRows().map((el) => el.querySelector<HTMLElement>('.quick-row-label')!.textContent);

async function openSwitcher(title: string) {
  emit('vesper://guide-over-game', { title, over_game: true, desktop_overlay: true });
  await settle();
  document.querySelector<HTMLElement>('#quickMenuDock [aria-label="Sélecteur"]')!.click();
  await settle();
}

test('Sélecteur : les 5 derniers autres jeux, sans ceux jamais lancés ni masqués', async () => {
  const saved = state.games;
  state.games = saved.map((g, i) => ({ ...g, last_played_unix: i === 8 ? 0 : 1000 + i, hidden: i === 6 }));
  await openSwitcher('Jeu 8');
  assert.deepEqual(rowNames(), ['Reprendre la partie', 'Jeu 6', 'Jeu 5', 'Jeu 4', 'Jeu 3', 'Jeu 2', 'Fermer le jeu']);
  assert.match(document.getElementById('quickMenuItems')!.textContent, /Récents/);
  state.games = saved;
  await press('cancel', 'cancel');
});

test('Sélecteur : choisir un jeu demande, puis ferme l’autre et lance celui-ci', async () => {
  const saved = state.games;
  const launches = () => calls.filter((c) => c.cmd === 'launch_installed_game').map((c) => c.args);
  calls.length = 0;
  await openSwitcher('Hades');
  assert.deepEqual(rowNames().slice(1, -1), ['Jeu 1']);
  await press('down', 'confirm');
  await settle();
  assert.equal(state.confirmModal.open, true);
  const question = document.getElementById('confirmModalBody')!.textContent;
  assert.match(question, /Fermer Hades/);
  assert.match(question, /avant de lancer Jeu 1/);
  assert.equal(launches().length, 0);

  // Annuler : le menu revient, Hades est toujours là
  (document.getElementById('btnConfirmCancel') as HTMLButtonElement).click();
  await settle();
  assert.equal(state.quickMenu.open, true);
  assert.equal(state.quickMenu.resumeTitle, 'Hades');
  assert.equal(launches().length, 0);

  document.querySelector<HTMLElement>('#quickMenuDock [aria-label="Sélecteur"]')!.click();
  await press('down', 'confirm');
  (document.getElementById('btnConfirmOk') as HTMLButtonElement).click();
  await settle();
  // Le jeu ouvert est sur le bureau : l'autre s'y ouvre aussi, sans question de plus
  assert.deepEqual(launches(), [{ gameId: 'steam:1', targetMode: 'desktop', closeRunning: true }]);
  assert.equal(state.launchModeModal.open, false);
  assert.equal(state.quickMenu.open, false);
  assert.equal(state.launching!.id, 'steam:1');
  emit('vesper://launch', { game_id: 'steam:1', state: 'front', message: null });
  assert.equal(state.launching, null);
  state.games = saved;
});

test('Sélecteur sur la télé : le jeu suivant y reste', async () => {
  const before = state.tvStatus;
  state.tvStatus = { ...before, tv_mode_active: true };
  calls.length = 0;
  await openSwitcher('Hades');
  await press('down', 'confirm');
  (document.getElementById('btnConfirmOk') as HTMLButtonElement).click();
  await settle();
  assert.deepEqual(
    calls.filter((c) => c.cmd === 'launch_installed_game').map((c) => c.args),
    [{ gameId: 'steam:1', targetMode: null, closeRunning: true }]
  );
  emit('vesper://launch', { game_id: 'steam:1', state: 'front', message: null });
  state.tvStatus = before;
});

test('aucune erreur imprévue pendant ces essais', () => assert.deepEqual(errors, []));

test('bibliothèque : le bouton des filtres est une icône, avec leur nombre et un nom complet', async () => {
  const { showScreen } = await import('../src/js/home.js');
  const { renderHeader } = await import('../src/js/header.js');
  showScreen('library');
  const button = (document.getElementById('btnFilters') as HTMLButtonElement | null);
  const badge = button!.querySelector<HTMLElement>('.count-badge');
  assert.ok(button!.querySelector<HTMLElement>('svg'));
  assert.equal(button!.getAttribute('aria-label'), 'Filtres');
  assert.equal(badge!.hidden, true);
  const saved = state.libraryFilters;
  state.libraryFilters = { ...saved, status: 'playing', genre: 'Action' };
  renderHeader();
  assert.equal(button!.getAttribute('aria-label'), 'Filtres (2)');
  assert.equal(badge!.hidden, false);
  assert.equal(badge!.textContent, '2');
  state.libraryFilters = saved;
  showScreen('home');
});
