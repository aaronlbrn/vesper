// Ranger l'accueil et le multimédia : bouton maintenu, déplacement, dispositions
import assert from 'node:assert/strict';
import { after, afterEach, beforeEach, test } from 'node:test';
import { calls, chosen, dispatchControllerAction, errors, press, replies, settle, state, tap } from './helpers.js';

const js = (name: string) => import(`../src/js/${name}.js`);
const { CAPTURE_ROTATE_MS, resetCaptureBackdrop, showScreen, renderStage } = await js('home');
const { applyPlayers } = await js('players');
const { getHomeRows, getVisibleItems } = await js('games');
const { getHeaderButtons, renderHeader } = await js('header');
const { setUsingPad } = await js('feedback');
const { getMediaApps } = await js('media-apps');
const { getLayoutRows, HOLD_MS, inOrder, startArrange } = await js('arrange');
const { prefs } = await js('prefs');
const { t } = await js('i18n');
const $ = (sel: string) => window.document.querySelector<HTMLElement>(sel);

const rows = () => getHomeRows().map((row: any) => row.id);
const favorites = () => getHomeRows().find((row: any) => row.id === 'favorites').games.map((g: any) => g.id);
const saved = () => calls.filter((c) => c.cmd === 'save_layout').map((c) => c.args.layout);
const launches = () => calls.filter((c) => c.cmd === 'launch_game').length + Number(state.launchModeModal.open);
const held = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));
const settings = (extra?: object) => ({ favorite_game_ids: ['steam:3', 'steam:4', 'steam:5'], ...extra });

function openRow(id: string) {
  state.homeRowId = id;
  state.selectedIndex = 0;
  renderStage();
}

after(() => setTimeout(() => process.exit(), 50));

beforeEach(() => {
  calls.length = 0;
  applyPlayers(settings());
  showScreen('home', { fresh: true });
});

afterEach(() => {
  tap('cancel');
  state.launchModeModal.open = false;
  $('#launchModeModal')!.classList.remove('open');
  assert.deepEqual(errors, []);
});

test('un appui court lance au relâchement, maintenir ouvre le rangement sans lancer', async () => {
  openRow('favorites');
  dispatchControllerAction('confirm', 'xbox');
  assert.equal(launches(), 0, 'rien tant que le bouton est enfoncé');
  assert.ok($('#cursor')!.classList.contains('holding'));
  dispatchControllerAction('confirm_up', 'xbox');
  assert.equal(launches(), 1);
  assert.ok(!$('#cursor')!.classList.contains('holding'));
  state.launchModeModal.open = false;
  $('#launchModeModal')!.classList.remove('open');

  dispatchControllerAction('confirm', 'xbox');
  await held(HOLD_MS + 80);
  assert.ok(state.arrange);
  assert.ok($('.tv-stage')!.classList.contains('arranging'));
  dispatchControllerAction('confirm_up', 'xbox');
  assert.ok(state.arrange, 'relâcher ne valide pas');
  assert.equal(launches(), 0);
  tap('cancel');
  assert.equal(state.arrange, null);
});

test('un autre bouton ou la perte de la fenêtre annule l’appui maintenu', () => {
  openRow('favorites');
  dispatchControllerAction('confirm', 'xbox');
  dispatchControllerAction('right', 'xbox');
  dispatchControllerAction('confirm_up', 'xbox');
  dispatchControllerAction('confirm', 'xbox');
  window.dispatchEvent(new window.Event('blur'));
  dispatchControllerAction('confirm_up', 'xbox');
  assert.equal(launches(), 0);
  assert.equal(state.arrange, null);
});

test('Entrée au clavier : pareil, et la répétition de la touche ne valide pas', async () => {
  openRow('favorites');
  const key = (type: string, repeat = false) =>
    window.document.body.dispatchEvent(new window.KeyboardEvent(type, { key: 'Enter', bubbles: true, cancelable: true, repeat }));
  key('keydown');
  key('keydown', true);
  key('keyup');
  assert.equal(launches(), 1);
  state.launchModeModal.open = false;
  $('#launchModeModal')!.classList.remove('open');
  key('keydown');
  await held(HOLD_MS + 80);
  key('keydown', true);
  assert.ok(state.arrange);
  key('keyup');
  key('keydown');
  assert.equal(state.arrange, null);
});

test('les favoris se déplacent, s’arrêtent au bord et sont enregistrés à la validation', () => {
  openRow('favorites');
  assert.deepEqual(favorites(), ['steam:3', 'steam:4', 'steam:5']);
  startArrange();
  assert.ok(!$('#cursor .is-left') && $('#cursor .is-right'), 'pas de flèche au bord');
  const card = chosen();
  tap('right');
  assert.equal(chosen(), card, 'la jaquette est déplacée, pas redessinée');
  assert.equal(card!.dataset.idx, '1');
  assert.ok($('#cursor .is-left') && $('#cursor .is-right'));
  tap('right');
  tap('right');
  assert.deepEqual(favorites(), ['steam:4', 'steam:5', 'steam:3']);
  assert.equal(state.selectedIndex, 2);
  assert.deepEqual(
    [...window.document.querySelectorAll<HTMLElement>('#gameRail .poster')].map((el) => el.dataset.idx),
    ['0', '1', '2']
  );
  assert.equal(saved().length, 0);
  tap('confirm');
  assert.equal(saved().length, 1);
  assert.equal(saved()[0].favorites_sort, 'custom');
  assert.deepEqual(saved()[0].orders.favorites, ['steam:4', 'steam:5', 'steam:3']);
  assert.ok(!$('.tv-stage')!.classList.contains('arranging') && !$('#cursor .arrange-arrow'));
});

test('annuler rend l’ordre, la rangée et le jeu d’avant', () => {
  openRow('favorites');
  const before = rows();
  startArrange();
  tap('right');
  tap('lt');
  assert.notDeepEqual(rows(), before);
  tap('cancel');
  assert.deepEqual(rows(), before);
  assert.deepEqual(favorites(), ['steam:3', 'steam:4', 'steam:5']);
  assert.equal(state.selectedIndex, 0);
  assert.equal(saved().length, 0);
});

test('L2 et R2 déplacent la rangée, « Par défaut » la remet à sa place', () => {
  openRow('favorites');
  const usual = rows();
  startArrange();
  for (const _ of usual) tap('lt');
  assert.deepEqual(rows(), ['favorites', ...usual.filter((id: string) => id !== 'favorites')]);
  assert.equal(state.homeRowId, 'favorites');
  tap('north');
  assert.deepEqual(rows(), usual);
  tap('rt');
  tap('confirm');
  assert.ok(saved()[0].rows.includes('recent'), 'une rangée vide garde aussi sa place');
});

const gamesOf = (id: string) => getHomeRows().find((row: any) => row.id === id).games.map((g: any) => g.id);

function withGames(games: any, run: () => unknown) {
  const usual = state.games;
  state.games = games;
  try {
    renderStage();
    run();
  } finally {
    if (state.arrange) tap('cancel');
    state.games = usual;
    renderStage();
  }
}

test('« Jeux PC » se range aussi, et un nouveau jeu y prend sa place par nom', () => {
  openRow('main');
  assert.deepEqual(gamesOf('main').slice(0, 4), ['steam:1', 'steam:2', 'steam:3', 'steam:4']);
  startArrange();
  assert.ok($('#cursor .is-right'));
  tap('right');
  tap('right');
  assert.deepEqual(gamesOf('main').slice(0, 4), ['steam:2', 'steam:3', 'steam:1', 'steam:4']);
  tap('confirm');
  assert.deepEqual(saved()[0].orders.main, ['steam:2', 'steam:3', 'steam:1'], 'les jeux d’après restent classés par nom');
  assert.equal(saved()[0].favorites_sort, '');

  withGames([...state.games, { ...state.games[1], id: 'steam:new', title: 'Jeu 4 bis' }], () => {
    assert.deepEqual(gamesOf('main').slice(0, 6), ['steam:2', 'steam:3', 'steam:1', 'steam:4', 'steam:new', 'steam:5']);
  });

  openRow('main');
  startArrange();
  tap('right');
  assert.deepEqual(state.layout.orders.main, ['steam:3', 'steam:2', 'steam:1'], 'un jeu déjà placé le reste');
  tap('north');
  assert.deepEqual(gamesOf('main').slice(0, 3), ['steam:1', 'steam:2', 'steam:3']);
});

test('les consoles et « À deux » se rangent aussi', () => {
  const coop = { details: { local_coop: true } };
  const snes = state.games.find((g) => g.id === 'emu-snes:9');
  const games = [
    ...state.games.map((g) => (['steam:2', 'steam:3'].includes(g.id) ? { ...g, ...coop } : g)),
    { ...snes, id: 'emu-snes:10', title: 'Jeu 10' }
  ];
  withGames(games, () => {
    for (const [row, before] of [['emu-snes', ['emu-snes:9', 'emu-snes:10']], ['local_coop', ['steam:2', 'steam:3']]] as [string, string[]][]) {
      openRow(row);
      assert.deepEqual(gamesOf(row), before);
      startArrange();
      tap('right');
      assert.deepEqual(gamesOf(row), before.toReversed());
      tap('confirm');
    }
  });
});

test('« Continuer » suit les dernières parties : ses jaquettes ne bougent pas, et Vesper dit pourquoi', () => {
  const played = state.games.map((g, i) => ({ ...g, last_played_unix: i < 5 ? 900 - i : 0 }));
  withGames(played, () => {
    openRow('recent');
    const before = gamesOf('recent');
    assert.equal(before.length, 5);
    $('#toast')!.textContent = '';
    startArrange();
    assert.equal($('#toast')!.textContent, t('arrange.fixed_row', { row: t('home.row.continue') }));
    tap('right');
    assert.deepEqual(gamesOf('recent'), before);
    assert.equal($('#cursor .arrange-arrow'), null);
    const usual = rows();
    tap('rt');
    assert.notDeepEqual(rows(), usual, 'la rangée, elle, se déplace');
  });
});

test('L1 et R1 prennent une autre jaquette, même après les 24 de l’accueil', () => {
  const many = Array.from({ length: 40 }, (_, i) => ({ ...state.games[1], id: `steam:m${i}`, title: `Jeu ${100 + i}` }));
  withGames(many, () => {
    openRow('main');
    startArrange();
    assert.match($('#stageHints')!.textContent, new RegExp(t('arrange.pick')));
    tap('lb');
    assert.equal(state.selectedIndex, 0, 'rien avant la première');
    for (let i = 0; i < 45; i++) tap('rb');
    assert.equal(state.selectedIndex, 39);
    assert.equal(gamesOf('main')[39], 'steam:m39', 'choisir ne déplace rien');
    tap('scroll_up');
    assert.equal(state.selectedIndex, 38);
    tap('scroll_down');
    for (let i = 0; i < 39; i++) tap('left');
    assert.equal(gamesOf('main')[0], 'steam:m39');
    tap('confirm');
    assert.equal(saved().length, 1);
    assert.equal(chosen()!.dataset.idx, '0');
  });
});

test('un nouveau favori va à la fin, un favori parti retrouve sa place', () => {
  applyPlayers(settings({ layout: { rows: [], favorites_sort: 'custom', orders: { favorites: ['steam:5', 'steam:99', 'steam:3'] } } }));
  renderStage();
  assert.deepEqual(favorites(), ['steam:5', 'steam:3', 'steam:4']);
  openRow('favorites');
  startArrange();
  tap('right');
  tap('confirm');
  assert.deepEqual(saved()[0].orders.favorites, ['steam:3', 'steam:5', 'steam:4', 'steam:99']);
});

test('Réglages : favoris en premier, par nom, et retour par défaut', () => {
  const usual = rows();
  const row = (id: string) => getLayoutRows().find((r: any) => r.id === id);
  assert.equal(row('home_layout').value, 'default');
  row('home_layout').set('favorites');
  renderStage();
  assert.equal(rows()[0], 'favorites');
  assert.equal(row('home_layout').value, 'favorites');
  row('home_layout').set('default');
  renderStage();
  assert.deepEqual(rows(), usual);
  row('favorites_sort').set('name');
  assert.equal(saved().at(-1).favorites_sort, 'name');
});

test('le multimédia se range pareil', async () => {
  showScreen('media');
  await settle();
  const before = getMediaApps().map((app: any) => app.id);
  state.mediaApps.index = 0;
  renderStage();
  const card = $('#mediaRail .poster.selected');
  dispatchControllerAction('confirm', 'xbox');
  await held(HOLD_MS + 80);
  assert.ok(state.arrange);
  tap('right');
  assert.equal($('#mediaRail .poster.selected'), card);
  assert.deepEqual(getMediaApps().map((app: any) => app.id).slice(0, 2), [before[1], before[0]]);
  assert.equal(state.mediaApps.index, 1);
  tap('confirm');
  assert.deepEqual(saved()[0].orders.media.slice(0, 2), [before[1], before[0]]);
  assert.equal(calls.filter((c) => c.cmd === 'launch_media_app').length, 0);
});

test('à la souris : les flèches déplacent, une autre jaquette est prise, un autre bouton valide', () => {
  openRow('favorites');
  startArrange();
  $('#cursor .is-right')!.click();
  assert.deepEqual(favorites(), ['steam:4', 'steam:3', 'steam:5']);
  window.document.querySelector<HTMLElement>('#gameRail .poster[data-idx="2"]')!.click();
  assert.ok(state.arrange);
  assert.equal(state.selectedIndex, 2);
  $('#btnTabLibrary, #storeTabs button, .tv-header button, header button')!.click();
  assert.equal(state.arrange, null);
  assert.equal(saved().length, 1);
});

test('le bouton PS valide avant d’ouvrir le Centre de contrôle', async () => {
  openRow('favorites');
  startArrange();
  tap('right');
  tap('guide');
  assert.equal(state.arrange, null);
  assert.equal(saved().length, 1);
  assert.ok(state.quickMenu.open);
  await press('cancel');
});

test('chaque joueur a sa disposition', () => {
  applyPlayers(settings({ layout: { rows: ['favorites'], favorites_sort: '', orders: {} } }));
  renderStage();
  assert.equal(rows()[0], 'favorites');
  applyPlayers(settings());
  renderStage();
  assert.notEqual(rows()[0], 'favorites');
});

test('un ordre choisi passe devant, le reste garde le sien', () => {
  const list = ['a', 'b', 'c', 'd'].map((id) => ({ id }));
  assert.deepEqual(inOrder(list, ['d', 'x', 'b']).map((i: any) => i.id), ['d', 'b', 'a', 'c']);
  assert.equal(inOrder(list, undefined), list);
});

test('réinitialiser en mode rangement propose Annuler (Create) et restaure l’ordre d’avant', () => {
  openRow('favorites');
  const usual = rows();
  startArrange();
  tap('right');
  tap('lt');
  const customFavs = favorites();
  const customRows = rows();
  assert.notDeepEqual(customRows, usual);
  assert.deepEqual(customFavs, ['steam:4', 'steam:3', 'steam:5']);

  tap('north');
  assert.deepEqual(rows(), usual);
  assert.deepEqual(favorites(), ['steam:3', 'steam:4', 'steam:5']);
  assert.ok(state.pendingUndo, 'un filet Annuler est prêt');
  assert.equal($('#toast')!.textContent, t('arrange.reset_toast'));

  tap('create');
  assert.deepEqual(rows(), customRows);
  assert.deepEqual(favorites(), customFavs);
  assert.equal(state.pendingUndo, null);
  tap('cancel');
});

test('masquer des rangées : X masque/remet en rangement, jamais la dernière, Réglages et Réinitialiser les remettent', () => {
  const usual = rows();
  assert.ok(usual.length >= 2);
  openRow('favorites');
  startArrange();
  assert.match($('#arrangeActions')!.textContent, new RegExp(t('arrange.hide_row')));

  // X masque la rangée affichée, qui reste grisée pendant le rangement
  tap('west');
  assert.ok(state.layout.hidden_rows.includes('favorites'));
  assert.ok($('.tv-stage')!.classList.contains('row-masked'));
  assert.ok($('.row-tab.active')!.classList.contains('is-hidden'));
  assert.match($('#arrangeActions')!.textContent, new RegExp(t('arrange.show_row')));
  assert.ok(rows().includes('favorites'), 'toujours là pendant le rangement pour pouvoir la remettre');

  // Impossible de masquer la dernière rangée visible
  for (const id of usual.filter((r: string) => r !== 'favorites')) {
    openRow(id);
    tap('west');
  }
  const visibleLeft = usual.filter((id: string) => !state.layout.hidden_rows.includes(id));
  assert.equal(visibleLeft.length, 1, 'il reste toujours au moins une rangée visible');
  assert.equal($('#toast')!.textContent, t('arrange.last_row'));

  // Annuler restaure les rangées
  tap('cancel');
  assert.deepEqual(state.layout.hidden_rows, []);

  // Valider retire la rangée de l'accueil mais la Bibliothèque garde tous les jeux
  openRow('favorites');
  startArrange();
  tap('west');
  tap('confirm');
  assert.deepEqual(state.layout.hidden_rows, ['favorites']);
  assert.equal(rows().includes('favorites'), false);
  assert.notEqual(state.homeRowId, 'favorites');
  showScreen('library', { fresh: true });
  assert.equal(getVisibleItems().length, state.games.length, 'aucun jeu ne devient introuvable');
  showScreen('home', { fresh: true });

  // Réglages > Disposition indique le nombre et permet de tout remettre
  const hiddenSetting = getLayoutRows().find((r: any) => r.id === 'hidden_rows');
  assert.ok(hiddenSetting);
  assert.equal(hiddenSetting.text, '1');
  hiddenSetting.run();
  assert.deepEqual(state.layout.hidden_rows, []);
  assert.ok(rows().includes('favorites'));

  // Réinitialiser pendant le rangement remet aussi les rangées masquées
  openRow('favorites');
  startArrange();
  tap('west');
  tap('north');
  assert.deepEqual(state.layout.hidden_rows, []);
  tap('confirm');
});

test('colonne de droite (prefs.home_info) : short par défaut, full et none', () => {
  const savedInfo = prefs.home_info;
  const savedGames = state.games;
  state.games = savedGames.map((g, i) =>
    i
      ? g
      : {
          ...g,
          details: {
            pegi: '12',
            genres: ['Action', 'Aventure', 'RPG'],
            developer: 'Studio Secret',
            year: 2025,
            description: 'Une belle aventure.',
            in_game_purchases: true,
            online_interactions: true,
            controller_support: 'full',
            local_coop: true,
            metacritic: 88
          }
        }
  );
  prefs.home_info = 'short';
  showScreen('home', { fresh: true });
  const details = $('#heroDetails')!;
  assert.equal(details.dataset.info, 'short');
  assert.equal(details.querySelectorAll('.hero-meta-pill').length, 2, '2 étiquettes au plus en mode court');
  assert.match(details.textContent, /Coop|locale/i);
  assert.match(details.textContent, /Manette/i);
  assert.doesNotMatch(details.textContent, /Metacritic|Studio Secret|Achats intégrés/);
  assert.match(details.querySelector<HTMLElement>('.details-top')!.textContent, /Action · Aventure/);

  prefs.home_info = 'full';
  renderStage();
  assert.equal(details.dataset.info, 'full');
  assert.match(details.textContent, /Metacritic 88/);
  assert.match(details.textContent, /Studio Secret/);

  prefs.home_info = 'none';
  renderStage();
  assert.equal(details.dataset.info, 'none');
  assert.equal(details.textContent.trim(), '');

  prefs.home_info = savedInfo;
  state.games = savedGames;
});

test('fond d’accueil sur vos captures (prefs.backdrop = captures) : fondu, 10 min, et repli silencieux sans capture', async (tCtx) => {
  const savedBackdrop = prefs.backdrop;
  const savedClips = state.clips;
  const savedReply = replies.clips_list;
  const savedGames = state.games;
  state.games = savedGames.map((g, i) => (i ? g : { ...g, hero_data_url: 'http://art/hero1.jpg' }));

  // Sans capture : repli sur l'image du jeu, sans message
  $('#toast')!.textContent = '';
  state.clips = [{ id: 'v1', kind: 'video', path: 'http://clip/v1.mp4', game: 'Jeu 1' } as never];
  prefs.backdrop = 'captures';
  resetCaptureBackdrop();
  showScreen('home', { fresh: true });
  assert.equal($('.backdrop')!.classList.contains('is-capture'), false);
  assert.equal($('.backdrop-img.active')!.getAttribute('src'), 'http://art/hero1.jpg');
  assert.equal($('#toast')!.textContent, '');

  // Avec des captures image : en affiche une, puis change toutes les 10 minutes
  tCtx.mock.timers.enable({ apis: ['setInterval'] });
  state.clips = [
    { id: 'c1', kind: 'image', path: 'http://clip/shot1.png', game: 'Jeu 1' } as never,
    { id: 'c2', kind: 'image', path: 'http://clip/shot2.png', game: 'Jeu 2' } as never
  ];
  resetCaptureBackdrop();
  showScreen('home', { fresh: true });
  const first = $('.backdrop-img.active')!.getAttribute('src');
  assert.ok(first !== null && ['http://clip/shot1.png', 'http://clip/shot2.png'].includes(first));
  assert.equal($('.backdrop')!.classList.contains('is-capture'), true);

  // Nouvelle ouverture : évite la dernière capture affichée
  resetCaptureBackdrop();
  renderStage();
  const secondOpen = $('.backdrop-img.active')!.getAttribute('src');
  assert.notEqual(secondOpen, first, 'une nouvelle capture à la réouverture');

  // Toutes les 10 minutes : change de capture
  tCtx.mock.timers.tick(CAPTURE_ROTATE_MS);
  const rotated = $('.backdrop-img.active')!.getAttribute('src');
  assert.notEqual(rotated, secondOpen, 'nouvelle capture après 10 minutes');

  tCtx.mock.timers.reset();
  prefs.backdrop = savedBackdrop;
  state.clips = savedClips;
  replies.clips_list = savedReply;
  state.games = savedGames;
  resetCaptureBackdrop();
  renderStage();
});

test('noms des icônes de l’en-tête : manette et survol souris, « Rendre au Bureau » n’a sa bulle que réduit à une icône', () => {
  const savedTv = state.tvStatus;
  state.tvStatus = { ...savedTv, tv_mode_active: true };
  renderHeader();
  state.zone = 'header';
  const btns = getHeaderButtons();
  state.headerIndex = btns.findIndex((b: HTMLElement) => b.id === 'btnToggleTvMode');
  renderHeader();
  const tip = $('#headerTip')!;
  assert.equal(tip.classList.contains('visible'), false, 'son nom est déjà écrit dessus');
  $('#tvHeader')!.dataset.tight = '2';
  renderHeader();
  assert.ok(tip.classList.contains('visible'));
  assert.equal(tip.textContent, t('header.return_desk'));

  $('#tvHeader')!.dataset.tight = '0';

  // Sur un onglet texte : pas de bulle
  state.headerIndex = btns.findIndex((b: HTMLElement) => b.dataset.screen === 'home');
  renderHeader();
  assert.equal(tip.classList.contains('visible'), false);

  // Hors en-tête, le survol souris montre le nom de l'icône
  state.zone = 'cards';
  renderHeader();
  assert.equal(tip.classList.contains('visible'), false);
  $('#btnOpenSettings')!.dispatchEvent(new window.MouseEvent('mouseover', { bubbles: true }));
  assert.ok(tip.classList.contains('visible'));
  assert.equal(tip.textContent, t('header.settings'));
  $('#tvHeader')!.dispatchEvent(new window.MouseEvent('mouseleave'));
  assert.equal(tip.classList.contains('visible'), false);

  state.tvStatus = savedTv;
  setUsingPad(true);
  renderHeader();
});
