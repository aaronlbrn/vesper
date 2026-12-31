// Accueils Console, Grille et Minimal : où vont les boutons, ce qui est montré, et ce que chaque thème propose
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { after, afterEach, beforeEach, test } from 'node:test';
import type { ShopTheme } from '../src/js/backend-types.js';
import type { Game } from '../src/js/types.js';
import { calls, chosen, dispatchControllerAction, errors, press, replies, settle, state, tap } from './helpers.js';

const { getLayoutRows, startArrange } = await import('../src/js/arrange.js');
const { closeConfirmModal } = await import('../src/js/confirm.js');
const { getHomeRows, getVisibleItems, homeColumns } = await import('../src/js/games.js');
const { fitHeader } = await import('../src/js/header.js');
const { goHome, renderStage, showScreen } = await import('../src/js/home.js');
const { homeLook } = await import('../src/js/home-looks.js');
const { setLocale } = await import('../src/js/i18n.js');
const { usualLook } = await import('../src/js/look.js');
const { mosaicRoom, nextInMosaic } = await import('../src/js/navigation.js');
const { applyPlayers } = await import('../src/js/players.js');
const { prefs } = await import('../src/js/prefs.js');
const { closeQuickMenu } = await import('../src/js/quick-menu.js');
const { closeSettings } = await import('../src/js/settings.js');
const { sceneHtml } = await import('../src/js/theme.js');
const { closeShop, openShop } = await import('../src/js/theme-shop.js');
const { startTour } = await import('../src/js/tour.js');

const CATALOG: ShopTheme[] = JSON.parse(readFileSync('themes/v1/catalog.json', 'utf8')).themes.map((th: Partial<ShopTheme>) => ({ home: '', wallpaper: '', ...th }));
const { games, tvStatus } = state;
const $ = (sel: string) => document.querySelector<HTMLElement>(sel);
const shown = (sel: string) => Boolean($(sel)) && !$(sel)!.hidden;
const classes = () => $('.tv-stage')!.classList;
const row = () => getLayoutRows().find((r) => r.id === 'home_look')!;
const choose = (look: string) => row().set!(look);
const dock = () => [...document.querySelectorAll<HTMLElement>('#homeDock [data-dock]')];
const onDock = () => $('#homeDock .focused-row')?.closest<HTMLElement>('[data-dock]')?.dataset.dock;
const hints = () => [...document.querySelectorAll<HTMLElement>('#stageHints .pad-hints > span')].map((el) => el.lastChild!.textContent!.trim());
const many = (count: number): Game[] =>
  Array.from({ length: count }, (_, i) => ({ id: `steam:${100 + i}`, store_id: 'steam', store_name: 'Steam', title: `Jeu ${100 + i}`, last_played_unix: 9000 - i }) as Game);

beforeEach(async () => {
  setLocale('fr');
  state.games = games;
  state.usingPad = true;
  state.updates = [];
  state.tvStatus = tvStatus;
  Object.assign(prefs, { shape: 'square', home_look: 'covers' });
  replies.save_player = null;
  applyPlayers({ players: [{ id: 'owner', name: 'Un', color: '#7db4ff', avatar: null, theme: 'nuit', look: { ...usualLook(), shape: 'square' } }], active_player: 'owner', favorite_game_ids: [], collections: [] } as never);
  showScreen('home', { fresh: true });
  await settle();
  calls.length = 0;
});

afterEach(() => {
  closeConfirmModal();
  closeQuickMenu();
  closeSettings();
  closeShop();
  if (state.arrange) tap('cancel');
  if (state.gameHub.open) tap('cancel');
  assert.deepEqual(errors, []);
});

after(() => setTimeout(() => process.exit(), 50));

test('les trois sont gratuites et gardées avec l’apparence du joueur', () => {
  state.pro = { active: false, edition: null, key_hint: null, issued: null } as never;
  assert.deepEqual(row().options!.map((o) => o.value), ['covers', 'console', 'grid', 'minimal', 'cinema']);
  for (const look of ['console', 'grid', 'minimal']) {
    choose(look);
    assert.equal(homeLook(), look);
    assert.ok(classes().contains(`look-${look}`));
    assert.equal(state.profile.look!.home, look);
  }
  const saved = calls.filter((c) => c.cmd === 'save_player').at(-1)!;
  assert.equal(saved.args.player.look.home, 'minimal');
  choose('covers');
  assert.ok(!/look-/.test(classes().value), 'plus rien des autres');
  state.pro = { active: true, edition: 'pro', key_hint: '••••-TEST', issued: '2026-12-25' } as never;
});

test('seulement à l’accueil, avec des jeux, et jamais pendant qu’on range', () => {
  choose('console');
  showScreen('library');
  assert.ok(!classes().contains('look-console'));
  assert.ok($('#homeDock')!.hidden);
  showScreen('media');
  assert.ok(!classes().contains('look-console'));
  showScreen('home');
  assert.ok(classes().contains('look-console'));
  startArrange();
  assert.ok(state.arrange && !classes().contains('look-console') && $('#homeDock')!.hidden);
  tap('cancel');
  assert.ok(classes().contains('look-console'));
  state.games = [];
  renderStage();
  assert.ok(!classes().contains('look-console'), 'sans jeu, l’accueil habituel guide');
});

test('la visite guidée montre l’accueil habituel, puis l’autre revient', async () => {
  choose('minimal');
  startTour();
  assert.ok(state.tour.open && !classes().contains('look-minimal'));
  tap('cancel');
  await settle();
  assert.ok(!state.tour.open && classes().contains('look-minimal'));
});

test('Console : Bas va aux icônes, Haut et ○ en reviennent', async () => {
  choose('console');
  assert.deepEqual(dock().map((el) => el.dataset.dock).filter((id) => id !== 'tv'), ['library', 'media', 'deals', 'search', 'pads', 'settings', 'power']);
  await press('right', 'down');
  assert.equal(state.zone, 'dock');
  assert.equal(onDock(), 'library');
  assert.deepEqual(hints(), ['Bibliothèque', 'Retour']);
  await press('left');
  assert.equal(onDock(), 'power', 'la ligne fait le tour');
  await press('right', 'right', 'down');
  assert.equal(onDock(), 'media', 'rien plus bas');
  await press('up');
  assert.equal(state.zone, 'cards');
  assert.equal(onDock(), undefined);
  assert.equal(state.selectedIndex, 1, 'le même jeu reste choisi');
  await press('down', 'cancel');
  assert.equal(state.zone, 'cards');
  await press('up');
  assert.equal(state.zone, 'header');
});

test('Console : les écrans se mettent au milieu, et les rangées restent sous eux', () => {
  choose('console');
  const header = $('#tvHeader')!;
  const tabs = [...document.querySelectorAll<HTMLElement>('.screen-tab:not([hidden])')];
  const place = (el: HTMLElement, left: number, width: number) => {
    Object.defineProperty(el, 'offsetLeft', { value: left, configurable: true });
    Object.defineProperty(el, 'offsetWidth', { value: width, configurable: true });
  };
  Object.defineProperty(header, 'clientWidth', { value: 1800, configurable: true });
  const nav = $('.screen-tabs')!;
  const right = $('.tv-header-right')!;
  place(nav, 200, 600);
  tabs.forEach((tab, i) => place(tab, (i * 600) / tabs.length, 600 / tabs.length));
  const shift = (rightAt: number) => {
    place(right, rightAt, 300);
    fitHeader(true);
    return [header.style.getPropertyValue('--tabs-x'), $('#rowName')!.style.getPropertyValue('--rows-x')];
  };
  try {
    assert.deepEqual(shift(1500), ['400px', '0px']);
    assert.deepEqual(shift(1100), ['300px', '-100px'], 'arrêtés par les boutons de droite, les rangées les suivent');
    choose('covers');
    fitHeader(true);
    assert.equal(header.style.getPropertyValue('--tabs-x'), '', 'à gauche sur les autres accueils');
  } finally {
    for (const el of [nav, right, ...tabs]) for (const key of ['offsetLeft', 'offsetWidth']) delete (el as never)[key];
    delete (header as never)['clientWidth'];
  }
});

test('Console : chaque icône ouvre son écran', async () => {
  choose('console');
  const open = async (id: string) => {
    state.zone = 'dock';
    state.homeDock = dock().findIndex((el) => el.dataset.dock === id);
    renderStage();
    await press('confirm');
    await settle();
  };
  await open('settings');
  assert.equal(state.settings.mode, 'global');
  closeSettings();
  await open('pads');
  assert.ok(state.quickMenu.open);
  assert.equal(state.quickMenu.page, 'pad');
  closeQuickMenu();
  await open('power');
  assert.equal(state.quickMenu.page, 'power');
  closeQuickMenu();
  await open('media');
  assert.equal(state.screen, 'media');
  goHome();
  $('[data-dock="library"]')!.click();
  assert.equal(state.screen, 'library', 'à la souris aussi');
});

test('Console : mises à jour et jeu ouvert n’apparaissent que s’il y en a', () => {
  choose('console');
  const ids = () => dock().map((el) => el.dataset.dock);
  assert.ok(!ids().includes('updates') && !ids().includes('close'));
  state.updates = [{ id: 'a' }, { id: 'b' }] as never;
  state.tvStatus = { ...tvStatus, active_game_title: games[0].title };
  renderStage();
  assert.equal(ids()[0], 'close');
  assert.match(dock()[0].textContent, new RegExp(games[0].title));
  assert.equal($('[data-dock="updates"] .count-badge')!.textContent, '2');
  assert.deepEqual(hints(), ['Reprendre', 'Fermer', 'Fiche', 'Options']);
  state.usingPad = false;
  renderStage();
  assert.deepEqual(hints(), ['Reprendre', 'Fiche', 'Options'], 'au clavier, F ne ferme pas le jeu');
});

test('Console : moins d’icônes qu’avant, le choix reste sur l’une d’elles', () => {
  choose('console');
  state.zone = 'dock';
  state.homeDock = 99;
  renderStage();
  assert.equal(onDock(), 'power');
  choose('covers');
  assert.equal(state.zone, 'cards', 'les autres accueils n’ont pas ces icônes');
});

test('Console et Grille écrivent le nom du jeu, les autres montrent son titre dessiné', () => {
  state.games = [{ ...games[0], logo_data_url: 'logo.png' }, ...games.slice(1)];
  for (const [look, logo] of [['covers', true], ['console', false], ['grid', false], ['minimal', true]] as const) {
    choose(look);
    assert.equal(shown('#heroLogo'), logo, look);
    assert.equal(shown('#heroTitle'), !logo, look);
  }
});

test('Grille : la première jaquette prend quatre places', () => {
  assert.equal(mosaicRoom(8), 21);
  assert.equal(mosaicRoom(10), 27);
  const go = (from: number, ...moves: string[]) => moves.reduce((at, move) => nextInMosaic(move, at, 21, 8), from);
  assert.equal(go(0, 'right'), 1);
  assert.equal(go(0, 'down'), 13, 'sous elle');
  assert.equal(go(13, 'up'), 0);
  assert.equal(go(14, 'up'), 0, 'sa deuxième colonne');
  assert.equal(go(15, 'up'), 7);
  assert.equal(go(1, 'down'), 7);
  assert.equal(go(7, 'up'), 1);
  assert.equal(go(12, 'down'), 20);
  assert.equal(go(7, 'left'), 0, 'à gauche de la deuxième ligne');
  assert.equal(go(6, 'right'), 7, 'dans l’ordre des jeux');
  assert.equal(go(20, 'right'), 0);
  assert.equal(go(0, 'left'), 20);
  for (const top of [0, 1, 6]) assert.equal(go(top, 'up'), top);
  for (const low of [13, 20]) assert.equal(go(low, 'down'), low);
});

test('Grille : lignes incomplètes, on ne sort jamais des jeux', () => {
  assert.equal(nextInMosaic('down', 0, 5, 8), 0);
  assert.equal(nextInMosaic('down', 6, 9, 8), 8, 'la dernière de la ligne');
  assert.equal(nextInMosaic('down', 12, 15, 8), 14);
  for (const columns of [8, 10]) {
    for (let count = 1; count <= mosaicRoom(columns); count++) {
      for (let at = 0; at < count; at++) {
        for (const move of ['left', 'right', 'up', 'down']) {
          const next = nextInMosaic(move, at, count, columns);
          assert.ok(next >= 0 && next < count, `${move} depuis ${at} sur ${count}`);
        }
      }
    }
  }
});

test('Grille : tout ce qui tient à l’écran, puis « Tout voir »', () => {
  state.games = many(40);
  choose('grid');
  assert.equal(homeColumns(), 8);
  assert.equal(getVisibleItems().length, 21);
  assert.equal($('#gameRail')!.style.getPropertyValue('--cols'), '8');
  const all = getHomeRows().find((r) => r.id !== 'recent')!;
  state.homeRowId = all.id;
  renderStage();
  assert.equal(getVisibleItems().length, 21);
  assert.equal(getVisibleItems().at(-1)!.kind, 'see-all');
  prefs.shape = 'portrait';
  renderStage();
  assert.equal(getVisibleItems().length, 27, 'plus étroites, il en tient plus');
  state.homeRowId = null;
  choose('covers');
  assert.ok(getVisibleItems().length < 21, 'la rangée habituelle ne change pas');
});

test('Grille : Haut mène à l’en-tête depuis la première ligne seulement, Bas n’ouvre pas la Fiche', async () => {
  state.games = many(40);
  choose('grid');
  await press('down');
  assert.equal(chosen()!.dataset.idx, '13');
  await press('down');
  assert.equal(chosen()!.dataset.idx, '13');
  assert.ok(!state.gameHub.open);
  await press('up', 'up');
  assert.equal(state.zone, 'header');
  assert.equal($('#btnGameHub')!.style.display, '', 'la Fiche a son bouton');
});

test('Minimal : ✕ joue aussitôt, Bas ouvre la Fiche, les voisins sont écrits', async () => {
  choose('minimal');
  assert.ok($('.backdrop')!.classList.contains('minimal'));
  const names = () => [$('#heroPrev span')!.textContent, $('#heroNext span')!.textContent];
  state.games = many(3);
  renderStage();
  assert.deepEqual(names(), ['Jeu 102', 'Jeu 101']);
  $('#heroNext')!.click();
  assert.equal(state.selectedIndex, 1);
  assert.deepEqual(names(), ['Jeu 100', 'Jeu 102']);
  assert.deepEqual(hints(), ['Options', 'Fiche', 'Menu']);
  await press('down');
  assert.ok(state.gameHub.open);
  tap('cancel');
  calls.length = 0;
  await new Promise((resolve) => setTimeout(resolve, 210));
  dispatchControllerAction('confirm', 'playstation');
  assert.ok(calls.some((c) => /launch|play/.test(c.cmd)) || state.launching || state.launchModeModal.open, 'sans attendre que le bouton soit relâché');
  dispatchControllerAction('confirm_up', 'playstation');
});

test('Minimal : un seul jeu n’a pas de voisin', () => {
  state.games = many(1);
  choose('minimal');
  assert.equal(getVisibleItems().length, 1);
  assert.ok(!shown('#heroPrev') && !shown('#heroNext'));
});

test('un thème apporte sa disposition, et la remporte ; celle qu’on a choisie reste', async () => {
  state.themes = CATALOG;
  replies.theme_catalog = replies.refresh_theme_catalog = () => structuredClone(CATALOG);
  const keep = async (id: string) => {
    openShop();
    await settle();
    const cards = [...document.querySelectorAll<HTMLElement>('#themeShop [data-shop]')];
    state.shop!.index = cards.findIndex((el) => el.textContent.includes(id));
    await press('confirm', 'confirm');
    await settle();
    closeShop();
  };
  await keep('Carré');
  assert.equal(homeLook(), 'console');
  assert.equal(state.profile.look!.home, 'console');
  await keep('Nuit');
  assert.equal(homeLook(), 'covers', 'partie avec le thème');
  choose('minimal');
  await keep('Crépuscule');
  assert.equal(homeLook(), 'minimal', 'choisie par le joueur');
  await keep('Carré');
  assert.equal(homeLook(), 'console');
});

test('chaque choix a son petit dessin', () => {
  const cards = (look: string) => (sceneHtml({ look }).match(/<b/g) || []).length;
  assert.equal(cards('grid'), 15);
  for (const look of ['covers', 'cinema', 'console', 'minimal']) assert.equal(cards(look), 4);
  assert.match(sceneHtml({ look: 'console' }), /data-look="console"/);
});
