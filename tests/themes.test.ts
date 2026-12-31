// Boutique de thèmes : catalogue, apparence de chaque joueur, essai sur l'accueil, jaquettes carrées
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { after, afterEach, beforeEach, test } from 'node:test';
import type { Look, ShopTheme } from '../src/js/backend-types.js';
import type { Game } from '../src/js/types.js';
import { calls, chosen, emit, errors, press, replies, settle, state } from './helpers.js';

const { contrast } = await import('../src/js/accent.js');
const { getLayoutRows } = await import('../src/js/arrange.js');
const { getGameSettings } = await import('../src/js/settings-game.js');
const { renderStage, showScreen } = await import('../src/js/home.js');
const { cursorTarget } = await import('../src/js/cursor.js');
const { setLocale } = await import('../src/js/i18n.js');
const { checkIdle, wakeUp } = await import('../src/js/idle.js');
const { loadThemes, lookFromPrefs, usualLook } = await import('../src/js/look.js');
const { applyPlayers } = await import('../src/js/players.js');
const { prefs, setPref } = await import('../src/js/prefs.js');
const { closeQuickMenu, toggleQuickMenu } = await import('../src/js/quick-menu.js');
const { closeSettings, openSettings } = await import('../src/js/settings.js');
const { applyTheme, checkEvening, getHomeLookRows, getThemeRows, THEMES } = await import('../src/js/theme.js');
const { closeShop, openShop, shopAction } = await import('../src/js/theme-shop.js');

const CATALOG: ShopTheme[] = JSON.parse(readFileSync('themes/v1/catalog.json', 'utf8')).themes.map((th: Partial<ShopTheme>) => ({ home: '', wallpaper: '', ...th }));
const PLAYERS = [
  { id: 'owner', name: 'Un', color: '#7db4ff', avatar: null, theme: 'nuit' },
  { id: 'p-2', name: 'Deux', color: '#ffa27c', avatar: null, theme: 'prune' }
];
const FREE = { active: false, edition: null, key_hint: null, issued: null };
const PRO = { active: true, edition: 'pro', key_hint: '••••-TEST', issued: '2026-12-25' };
const REAL_NOW = Date.now;
const { games } = state;

const $ = (sel: string) => document.querySelector<HTMLElement>(sel);
const root = document.documentElement;
const color = (name: string) => root.style.getPropertyValue(name);
const called = (cmd: string) => calls.filter((c) => c.cmd === cmd);
const cards = () => [...document.querySelectorAll<HTMLElement>('#themeShop [data-shop]')];
const focused = () => $('#themeShop .focused-row .shop-name')!.firstChild!.textContent;
const settings = (extra = {}) => ({ players: PLAYERS, active_player: 'owner', favorite_game_ids: [], collections: [], ...extra }) as never;
const look = (extra: Partial<Look> = {}): Look => ({ ...usualLook(), ...extra });
const savedPrefs = () => JSON.parse(localStorage.getItem('vesper.prefs')!);

/** Ouvre la boutique sur ce thème */
async function shopAt(id: string) {
  openShop();
  await settle();
  state.shop!.index = [...CATALOG, ...THEMES].findIndex((th) => th.id === id);
}

beforeEach(async () => {
  setLocale('fr');
  state.pro = { ...PRO };
  state.games = games;
  state.themes = [];
  Object.assign(prefs, { shape: 'portrait', outline: 'auto', frame: 'glow', backdrop: 'game', wallpaper: '', wallpaper_picture: '', accent: 'theme', home_look: 'covers', theme_evening: 'none' });
  replies.theme_catalog = replies.refresh_theme_catalog = () => structuredClone(CATALOG);
  replies.bring_wallpaper = null;
  replies.save_player = null;
  applyPlayers(settings({ players: PLAYERS.map((p) => ({ ...p, look: look() })) }));
  showScreen('home', { fresh: true });
  await settle();
  calls.length = 0;
});

afterEach(() => {
  Date.now = REAL_NOW;
  closeShop();
  closeQuickMenu();
  closeSettings();
  wakeUp();
  assert.deepEqual(errors, []);
});

after(() => setTimeout(() => process.exit(), 50));

test('catalogue : des noms dans les neuf langues, des textes lisibles et aucun numéro déjà pris', () => {
  for (const theme of CATALOG) {
    assert.deepEqual(Object.keys(theme.names).sort(), ['de', 'en', 'es', 'fr', 'it', 'ja', 'pt', 'ru', 'zh'], theme.id);
    assert.ok(contrast(theme.accent, theme.surface) >= 4.5, `${theme.id} : couleur lisible`);
    assert.ok(contrast('#9aa3b2', theme.surface) >= 4.5, `${theme.id} : texte gris lisible`);
    assert.ok(!THEMES.some((own) => own.id === theme.id), theme.id);
  }
});

test('première ouverture après la mise à jour : chaque joueur garde ce qui était à l’écran', async () => {
  Object.assign(prefs, { frame: 'thin', backdrop: 'soft', accent: '#ffa27c' });
  applyPlayers(settings());
  await settle();
  assert.deepEqual([prefs.shape, prefs.outline, prefs.frame, prefs.backdrop, prefs.accent], ['portrait', 'auto', 'thin', 'soft', '#ffa27c']);
  const saved = called('save_player').map((c) => c.args.player);
  assert.deepEqual(saved.map((p) => p.id), ['owner', 'p-2']);
  for (const player of saved) assert.deepEqual(player.look, look({ frame: 'thin', backdrop: 'soft', accent: '#ffa27c' }));
  // Une fois donnée, elle n'est plus jamais écrasée
  calls.length = 0;
  applyPlayers(settings({ players: saved }));
  assert.equal(called('save_player').length, 0);
});

test('chaque joueur a son apparence complète', () => {
  const players = [{ ...PLAYERS[0], look: look({ shape: 'square', outline: '#ff8a4c' }) }, { ...PLAYERS[1], look: look({ backdrop: 'color', frame: 'flat' }) }];
  applyPlayers(settings({ players }));
  assert.deepEqual([root.dataset.shape, root.dataset.outline, color('--outline'), root.dataset.frame], ['square', 'custom', '#ff8a4c', 'glow']);
  assert.deepEqual(called('want_square_covers').at(-1)!.args, { on: true });

  applyPlayers(settings({ players, active_player: 'p-2' }));
  assert.deepEqual([root.dataset.shape, root.dataset.outline, color('--outline'), root.dataset.frame, root.dataset.backdrop], ['portrait', 'auto', '', 'flat', 'color']);
  assert.deepEqual(called('want_square_covers').at(-1)!.args, { on: false });
  assert.equal(called('save_player').length, 0);
});

test('le thème du soir ne change que les couleurs', () => {
  Date.now = () => new Date(2026, 5, 1, 22).getTime();
  const theme = CATALOG.find((th) => th.id === 'carre')!;
  const own = look({ shape: 'square', outline: 'theme', frame: 'flat', backdrop: 'color', theme });
  applyPlayers(settings({ players: [{ ...PLAYERS[0], theme: 'carre', look: own }] }));
  assert.equal(color('--bg'), theme.bg);
  setPref('theme_evening', 'prune');
  checkEvening();
  assert.equal(color('--bg'), THEMES.find((th) => th.id === 'prune')!.bg);
  assert.deepEqual([root.dataset.shape, root.dataset.frame, root.dataset.backdrop], ['square', 'flat', 'color']);
});

test('jaquettes carrées : l’image carrée, sinon la grande image et le titre, sinon la jaquette', () => {
  const art = (name: string) => `http://vesper-art.localhost/${name}?v=1`;
  const game = (id: string, extra: Partial<Game>) => ({ id, title: `Jeu ${id}`, store_id: 'steam', store_name: 'Steam', cover_data_url: art(`${id}/poster`), ...extra }) as Game;
  state.games = [
    game('a', { square_data_url: art('a/square'), hero_data_url: art('a/hero') }),
    game('b', { hero_data_url: art('b/hero'), logo_data_url: art('b/logo') }),
    game('c', { hero_data_url: art('c/hero') }),
    game('d', {}),
    game('e', { cover_data_url: null })
  ];
  const shown = () =>
    Object.fromEntries(
      [...document.querySelectorAll('#gameRail .poster')].map((el) => [
        el.getAttribute('aria-label')!.slice(-1),
        [...el.querySelectorAll('img, .poster-title, .poster-name')].map((part) => part.getAttribute('src') || part.textContent!.replace('Steam', ''))
      ])
    );
  renderStage();
  assert.deepEqual(shown().a, [art('a/poster')], 'verticales : rien ne change');

  prefs.shape = 'square';
  renderStage();
  assert.deepEqual(shown(), {
    a: [art('a/square')],
    b: [`${art('b/hero')}&tile`, art('b/logo')],
    c: [`${art('c/hero')}&tile`, 'Jeu c'],
    d: [art('d/poster')],
    e: ['Jeu e']
  });
  assert.ok($('#gameRail .is-cropped'));

  // Une image carrée trouvée plus tard prend sa place
  emit('vesper://cover-ready', { game_id: 'c', square_data_url: art('c/square') });
  renderStage();
  assert.deepEqual(shown().c, [art('c/square')]);
});

test('la boutique s’ouvre depuis Apparence, se parcourt à la manette et revient au même endroit', async () => {
  openSettings('global', 'theme_shop');
  await press('confirm');
  await settle();
  assert.equal(state.settings.mode, null);
  assert.equal(cards().length, CATALOG.length + THEMES.length);
  assert.equal(focused(), 'Nuit', 'le thème en place est choisi');
  assert.equal($('#themeShop [aria-current]')!.dataset.shop, String(CATALOG.length));
  assert.match($('#themeShop .shop-hints')!.textContent!, /Essayer[^]*Personnaliser[^]*Retour/);

  await press('right');
  assert.equal(focused(), 'Crépuscule');
  assert.doesNotMatch($('#themeShop .shop-hints')!.textContent!, /Personnaliser/);
  await press('cancel');
  assert.equal(state.shop, null);
  assert.ok(!$('#themeShop')!.classList.contains('open'));
  assert.equal(state.settings.mode, 'global');
  assert.match($('#settingsRows .focused-row')!.textContent!, /Boutique de thèmes/);
});

test('« Personnaliser » mène aux réglages du thème en place, et à aucun autre', async () => {
  await shopAt('corail');
  shopAction('west');
  assert.ok(state.shop, 'un autre thème doit d’abord être essayé');
  await shopAt('nuit');
  shopAction('west');
  assert.equal(state.shop, null);
  assert.match($('#settingsRows .focused-row')!.textContent!, /Forme des jaquettes/);
});

test('essayer montre le thème sur l’accueil sans rien enregistrer, annuler remet tout', async () => {
  Object.assign(prefs, { frame: 'thin', accent: '#ffa27c' });
  state.profile.look = lookFromPrefs();
  applyTheme();
  renderStage();
  const before = { look: lookFromPrefs(), bg: color('--bg'), accent: color('--accent'), prefs: localStorage.getItem('vesper.prefs') };
  await shopAt('corail');
  await press('confirm');
  await settle();
  const corail = CATALOG.find((th) => th.id === 'corail')!;
  assert.ok($('#themeShop')!.classList.contains('trying'));
  assert.deepEqual([color('--bg'), color('--accent'), root.dataset.shape, root.dataset.backdrop], [corail.bg, corail.accent, 'square', 'wallpaper']);
  assert.match($('.backdrop-img.active')!.getAttribute('src')!, new RegExp(corail.wallpaper));
  assert.match($('.shop-tried')!.textContent!, /Vous essayez « Corail »/);

  // Un autre jeu, pour voir son contour
  const first = chosen()!.dataset.idx;
  await press('right');
  assert.notEqual(chosen()!.dataset.idx, first);

  await press('cancel');
  assert.ok(state.shop, 'retour à la boutique');
  assert.deepEqual(lookFromPrefs(), before.look);
  assert.deepEqual([color('--bg'), color('--accent')], [before.bg, before.accent]);
  assert.equal(localStorage.getItem('vesper.prefs'), before.prefs);
  assert.equal(called('save_player').length, 0);
});

test('garder enregistre l’apparence entière du joueur, et le thème reste même retiré du catalogue', async () => {
  await shopAt('corail');
  await press('confirm', 'confirm');
  assert.equal(state.shop, null);
  const { player } = called('save_player').at(-1)!.args;
  const corail = CATALOG.find((th) => th.id === 'corail')!;
  assert.equal(player.theme, 'corail');
  assert.deepEqual(player.look, look({ shape: 'square', outline: 'theme', frame: 'glow', backdrop: 'wallpaper', wallpaper: corail.wallpaper, theme: corail }));
  assert.equal(savedPrefs().shape, 'square');
  assert.deepEqual(called('want_square_covers').at(-1)!.args, { on: true });

  replies.refresh_theme_catalog = () => CATALOG.filter((th) => th.id !== 'corail');
  openShop();
  await settle();
  assert.equal(focused(), 'Corail');
  assert.equal(cards().length, CATALOG.length + THEMES.length);
  closeShop();
  const row = getThemeRows().find((r) => r.id === 'theme')!;
  assert.deepEqual([row.value, row.options![0].label], ['corail', 'Corail']);

  // Un thème de Vesper remet l'apparence d'origine
  await shopAt('nuit');
  state.shop!.index = cards().length - THEMES.length;
  await press('confirm', 'confirm');
  assert.deepEqual(called('save_player').at(-1)!.args.player.look, look());
});

test('sans Vesper Pro, un thème Pro s’essaie mais ne se garde pas', async () => {
  state.pro = { ...FREE };
  await shopAt('neon');
  assert.match(cards()[state.shop!.index].textContent!, /Pro/);
  await press('confirm');
  assert.equal(root.dataset.shape, 'square');
  await press('confirm');
  assert.equal(state.shop, null);
  assert.equal(state.settings.page, 'pro');
  assert.deepEqual(lookFromPrefs(), look());
  assert.equal(color('--bg'), THEMES[0].bg);
  assert.equal(called('save_player').length, 0);
});

test('pendant l’essai, la forme des jaquettes et l’accueil se choisissent à la main', async () => {
  const hints = () => $('#themeShop .shop-hints')!.textContent!;
  const stage = $('.tv-stage')!.classList;
  await shopAt('carre');
  await press('confirm');
  assert.match(hints(), /Garder[^]*Jaquettes : Carrées[^]*Accueil : Console[^]*Annuler/);

  await press('west');
  assert.equal(root.dataset.shape, 'portrait');
  assert.match(hints(), /Jaquettes : Verticales/);
  // Les accueils défilent, puis reviennent au premier
  const seen = [];
  for (let i = 0; i < 5; i++) {
    await press('north');
    seen.push(prefs.home_look);
  }
  assert.deepEqual(seen, ['grid', 'minimal', 'cinema', 'covers', 'console']);
  await press('north', 'north', 'north');
  assert.ok(stage.contains('cinema'));
  assert.match(hints(), /Accueil : Cinéma/);
  assert.equal(called('save_player').length, 0, 'rien n’est enregistré avant « Garder »');

  await press('confirm');
  const carre = CATALOG.find((th) => th.id === 'carre')!;
  const own = look({ outline: 'theme', frame: 'flat', backdrop: 'color', home: 'cinema', theme: carre });
  assert.deepEqual(called('save_player').at(-1)!.args.player.look, own);

  // Rouvrir la boutique, ou essayer de nouveau ce thème, garde ces choix
  await shopAt('carre');
  assert.deepEqual([cards()[0].querySelector<HTMLElement>('.scene')!.dataset.shape, cards()[0].querySelector<HTMLElement>('.scene')!.dataset.look], ['portrait', 'cinema']);
  await press('confirm');
  assert.deepEqual(lookFromPrefs(), own);
  await press('west', 'cancel');
  assert.deepEqual(lookFromPrefs(), own, 'annuler remet les choix d’avant');
});

test('sans Vesper Pro, l’accueil Cinéma s’essaie sur un thème gratuit mais ne se garde pas', async () => {
  state.pro = { ...FREE };
  await shopAt('carre');
  await press('confirm', 'north', 'north', 'north');
  assert.equal(prefs.home_look, 'cinema');
  assert.match($('#themeShop .shop-hints')!.textContent!, /Cinéma · Pro/);
  await press('confirm');
  assert.equal(state.settings.page, 'pro');
  assert.deepEqual(lookFromPrefs(), look());
  assert.equal(called('save_player').length, 0);
  closeSettings();

  // Déjà en place, il reste
  prefs.home_look = 'cinema';
  state.profile.look = lookFromPrefs();
  await shopAt('corail');
  await press('confirm', 'confirm');
  assert.equal(state.settings.mode, null);
  assert.equal(state.profile.look!.home, 'cinema');
});

/** Ouvre la liste d'une ligne d'Apparence et va jusqu'à ce choix, à la manette : l'accueil le montre déjà */
async function lookAt(id: string, value: string) {
  openSettings('global', id);
  await press('confirm');
  const at = () => getHomeLookRows(getLayoutRows().find((r) => r.id === 'home_look')!).find((r) => r.id === id)!.options![state.settings.picker!.index].value;
  for (let i = 0; i < 30 && at() !== value; i++) await press('down');
  assert.equal(at(), value);
}

test('sans Vesper Pro, l’accueil Cinéma vu dans les Réglages s’en va quand on le confirme', async () => {
  state.pro = { ...FREE };
  await lookAt('home_look', 'cinema');
  assert.equal(prefs.home_look, 'cinema', 'l’aperçu le montre');
  await press('confirm');
  assert.equal(state.settings.page, 'pro');
  assert.equal(prefs.home_look, 'covers');
  closeSettings();
  assert.ok(!$('.tv-stage')!.classList.contains('cinema'));

  // Un autre choix d'apparence n'enregistre pas Cinéma au passage
  getHomeLookRows(getLayoutRows().find((r) => r.id === 'home_look')!).find((r) => r.id === 'shape')!.set!('square');
  assert.equal(state.profile.look!.home, 'covers');
});

test('sans Vesper Pro, un fond Pro vu dans les Réglages s’en va quand on le confirme', async () => {
  state.pro = { ...FREE };
  state.themes = structuredClone(CATALOG);
  const neon = CATALOG.find((th) => th.pro && th.wallpaper)!;
  await lookAt('backdrop', neon.wallpaper);
  assert.equal(prefs.wallpaper, neon.wallpaper, 'l’aperçu le montre');
  await press('confirm');
  assert.equal(state.settings.page, 'pro');
  assert.deepEqual(lookFromPrefs(), look());
});

test('avec Vesper Pro, l’accueil Cinéma confirmé dans les Réglages est gardé', async () => {
  await lookAt('home_look', 'cinema');
  await press('confirm');
  await settle();
  assert.equal(prefs.home_look, 'cinema');
  assert.equal(state.profile.look!.home, 'cinema');
});

/* Les fonds, pendant l'essai */

const wallNames = () => [...document.querySelectorAll('#themeShop [data-wall]')].map((tile) => tile.getAttribute('aria-label'));
const wallShown = () => $('#themeShop [data-wall].focused-row')!.getAttribute('aria-label');
const told = () => $('.shop-tried')!.textContent!;

/** Va jusqu'à ce fond dans la rangée ouverte */
async function wallAt(name: string) {
  for (let i = 0; i < wallNames().length && wallShown() !== name; i++) await press('right');
  assert.equal(wallShown(), name);
}

test('pendant l’essai, le fond se choisit dans une rangée et se voit tout de suite sur l’accueil', async () => {
  const [carre, dune] = ['carre', 'dune'].map((id) => CATALOG.find((th) => th.id === id)!);
  await shopAt('carre');
  await press('confirm');
  assert.match($('#themeShop .shop-hints')!.textContent!, /Garder[^]*Fond d’écran[^]*Annuler/);
  await press('menu');
  assert.deepEqual(wallNames(), ['Image du jeu', 'Image du jeu adoucie', 'Vos captures', 'Couleurs du thème', 'Corail', 'Dune', 'Aurore', 'Encre', 'Néon', 'Choisir une image…']);
  assert.equal(wallShown(), 'Couleurs du thème', 'la rangée s’ouvre sur le fond en place');
  assert.equal(told(), 'Couleurs du thème');
  assert.equal(cursorTarget().el, $('#themeShop [data-wall].focused-row'), 'le cadre suit le fond, pas la carte cachée derrière');
  assert.match($('#themeShop .shop-hints')!.textContent!, /Choisir[^]*Annuler/);

  await press('left');
  assert.equal(prefs.backdrop, 'captures');
  await press('right', 'right', 'right');
  await settle();
  assert.equal(told(), 'Dune');
  assert.match($('.backdrop-img.active')!.getAttribute('src')!, new RegExp(dune.wallpaper));
  assert.equal(color('--bg'), carre.bg, 'les couleurs restent celles du thème essayé');

  // Annuler ferme la rangée et remet le fond d'avant, l'essai continue
  await press('cancel');
  assert.deepEqual([prefs.backdrop, state.shop!.wall, state.shop!.tried], ['color', null, 'carre']);
  assert.equal(cursorTarget().el, chosen(), 'et revient sur le jeu');
  assert.match(told(), /Vous essayez « Carré »/);

  await press('menu');
  await wallAt('Dune');
  await press('confirm');
  assert.deepEqual([state.shop!.wall, state.shop!.tried], [null, 'carre']);
  assert.equal(called('save_player').length, 0, 'rien n’est enregistré avant « Garder »');
  await press('confirm');
  const own = look({ shape: 'square', outline: 'theme', frame: 'flat', backdrop: 'wallpaper', wallpaper: dune.wallpaper, home: 'console', theme: carre });
  assert.deepEqual(called('save_player').at(-1)!.args.player.look, own);

  // Le thème en place se rouvre avec ce fond, et annuler l'essai le laisse
  await shopAt('carre');
  await press('confirm', 'menu');
  assert.equal(wallShown(), 'Dune');
  await press('left', 'confirm', 'cancel');
  assert.deepEqual(lookFromPrefs(), own);
});

test('sans Vesper Pro, un fond Pro se regarde mais ne se garde pas, sauf s’il est déjà en place', async () => {
  const [corail, neon] = ['corail', 'neon'].map((id) => CATALOG.find((th) => th.id === id)!);
  state.pro = { ...FREE };
  await shopAt('corail');
  await press('confirm', 'menu');
  await wallAt('Néon · Pro');
  assert.equal(prefs.wallpaper, neon.wallpaper);
  await press('confirm', 'confirm');
  assert.equal(state.shop, null);
  assert.equal(state.settings.page, 'pro');
  assert.deepEqual(lookFromPrefs(), look());
  assert.equal(called('save_player').length, 0);
  closeSettings();

  const own = look({ backdrop: 'wallpaper', wallpaper: neon.wallpaper, theme: corail });
  applyPlayers(settings({ players: [{ ...PLAYERS[0], theme: 'corail', look: own }] }));
  await shopAt('corail');
  await press('confirm', 'west', 'confirm');
  assert.equal(state.settings.mode, null, 'pas de page Pro');
  assert.deepEqual(state.profile.look, { ...own, shape: 'square' });
});

test('sa propre image pendant l’essai : enregistrée seulement avec le thème', async () => {
  let picked: ArrayBuffer | null = new ArrayBuffer(8);
  replies.pick_picture = () => picked;
  replies.save_wallpaper_picture = 'abc123';
  globalThis.createImageBitmap = async () => ({ width: 1920, height: 1080 }) as never;
  const canvas = window.HTMLCanvasElement.prototype;
  canvas.getContext = () => ({ drawImage() {} }) as never;
  canvas.toDataURL = function (this: HTMLCanvasElement) {
    return `data:image/webp;base64,${this.width}x${this.height}`;
  } as never;
  const pickOwn = async () => {
    await press('menu');
    await wallAt(wallNames().at(-1)!);
    await press('confirm');
    await settle();
  };

  // Sans Pro, on ne choisit même pas l'image
  state.pro = { ...FREE };
  await shopAt('carre');
  await press('confirm');
  await pickOwn();
  assert.equal(state.settings.page, 'pro');
  assert.equal(called('pick_picture').length, 0);
  assert.deepEqual(lookFromPrefs(), look());
  closeSettings();

  // On renonce dans Windows : la rangée reste ouverte
  state.pro = { ...PRO };
  picked = null;
  await shopAt('carre');
  await press('confirm');
  await pickOwn();
  assert.equal(wallShown(), 'Choisir une image…');
  await press('cancel');

  // Choisie, elle se voit. Annuler l'essai ne laisse rien derrière
  picked = new ArrayBuffer(8);
  await pickOwn();
  assert.equal(state.shop!.wall, null);
  assert.equal($('.backdrop-img.active')!.getAttribute('src'), 'data:image/webp;base64,1920x1080');
  await press('menu');
  assert.equal(wallShown(), 'Votre image');
  await press('cancel', 'cancel');
  assert.deepEqual(lookFromPrefs(), look());
  assert.equal(called('save_wallpaper_picture').length, 0);

  await press('confirm');
  await pickOwn();
  await press('confirm');
  await settle();
  assert.equal(state.shop, null);
  assert.equal(called('save_wallpaper_picture').length, 1);
  const { look: saved } = called('save_player').at(-1)!.args.player;
  assert.deepEqual([saved.backdrop, saved.wallpaper, saved.picture, saved.theme!.id], ['wallpaper', 'own', 'abc123', 'carre']);
  assert.match($('.backdrop-img.active')!.getAttribute('src')!, /mine\/abc123-wide/);
});

test('l’image ne s’enregistre pas : l’essai continue, et rien n’est perdu', async () => {
  replies.pick_picture = () => new ArrayBuffer(8);
  replies.save_wallpaper_picture = () => Promise.reject('disque plein');
  await shopAt('carre');
  await press('confirm', 'menu');
  await wallAt('Choisir une image…');
  await press('confirm');
  await settle();
  await press('confirm');
  await settle();
  assert.equal(state.shop!.tried, 'carre');
  assert.equal(prefs.wallpaper, 'own');
  assert.equal(called('save_player').length, 0);
  assert.ok(errors.every((line) => line.includes('disque plein')));
  errors.length = 0;
  await press('cancel');
  assert.deepEqual(lookFromPrefs(), look());
});

test('le bouton PS ou une image arrivée trop tard : la rangée des fonds ne laisse rien', async () => {
  let give = (_: ArrayBuffer) => {};
  replies.pick_picture = () => new Promise((ok) => (give = ok));
  await shopAt('carre');
  await press('confirm', 'menu');
  await wallAt('Choisir une image…');
  await press('confirm', 'confirm', 'left');
  assert.equal(called('pick_picture').length, 1, 'une seule fenêtre de Windows');
  assert.equal(wallShown(), 'Choisir une image…');
  toggleQuickMenu();
  assert.equal(state.shop, null);
  give(new ArrayBuffer(8));
  await settle();
  assert.deepEqual(lookFromPrefs(), look());
  assert.ok(!$('#themeShop')!.classList.contains('choosing'));
  closeQuickMenu();
});

test('à la souris et au clavier : M ouvre les fonds, cliquer en montre un', async () => {
  await shopAt('carre');
  const key = (name: string) => document.dispatchEvent(new window.KeyboardEvent('keydown', { key: name, bubbles: true, cancelable: true }));
  key('Enter');
  key('m');
  document.querySelectorAll<HTMLElement>('#themeShop [data-wall]')[1].querySelector<HTMLElement>('.scene')!.click();
  assert.deepEqual([prefs.backdrop, wallShown()], ['soft', 'Image du jeu adoucie']);
  key('Enter');
  assert.deepEqual([state.shop!.wall, prefs.backdrop], [null, 'soft']);
  key('m');
  key('ArrowLeft');
  key('Escape');
  assert.deepEqual([state.shop!.tried, prefs.backdrop], ['carre', 'soft']);
});

test('au clavier, F et Y changent les jaquettes et l’accueil', async () => {
  await shopAt('carre');
  const key = (name: string) => document.dispatchEvent(new window.KeyboardEvent('keydown', { key: name, bubbles: true, cancelable: true }));
  key('Enter');
  key('f');
  key('y');
  assert.deepEqual([prefs.shape, prefs.home_look], ['portrait', 'grid']);
});

test('un thème Pro déjà en place le reste sans Pro', async () => {
  const neon = CATALOG.find((th) => th.id === 'neon')!;
  applyPlayers(settings({ players: [{ ...PLAYERS[0], theme: 'neon', look: look({ shape: 'square', theme: neon }) }] }));
  state.pro = { ...FREE };
  await shopAt('neon');
  await press('confirm', 'confirm');
  assert.equal(state.shop, null);
  assert.equal(state.settings.mode, null, 'pas de page Pro');
  assert.equal(state.profile.theme, 'neon');
});

test('sans internet : la boutique s’ouvre, un thème s’essaie et dit que son fond manque', async () => {
  replies.refresh_theme_catalog = () => Promise.reject('hors ligne');
  replies.bring_wallpaper = () => Promise.reject('hors ligne');
  const far = { ...CATALOG.find((th) => th.id === 'dune')!, id: 'loin', wallpaper: 'f'.repeat(64) };
  replies.theme_catalog = [far];
  await loadThemes();
  openShop();
  await settle();
  assert.equal(cards().length, 1 + THEMES.length);
  state.shop!.index = 0;
  await press('confirm');
  await settle();
  assert.match($('.shop-tried')!.textContent!, /dès que Vesper aura internet/);
  assert.equal(root.dataset.backdrop, 'color', 'les couleurs du thème, en attendant');
  await press('confirm');
  assert.equal(state.profile.look!.wallpaper, far.wallpaper);
  assert.ok(errors.every((line) => line.includes('hors ligne')));
  errors.length = 0;
});

test('le bouton PS, ou l’écran de repos, pendant un essai : l’apparence d’avant revient', async () => {
  await shopAt('corail');
  await press('confirm');
  toggleQuickMenu();
  assert.equal(state.shop, null);
  assert.deepEqual(lookFromPrefs(), look());
  assert.equal(color('--bg'), THEMES[0].bg);
  closeQuickMenu();

  const { hasFocus } = document;
  document.hasFocus = () => true;
  state.tvStatus.tv_mode_active = true;
  await shopAt('corail');
  await press('confirm');
  checkIdle(Date.now() + 6 * 60000);
  assert.deepEqual(lookFromPrefs(), look());
  assert.equal(called('save_player').length, 0);
  wakeUp();
  state.tvStatus.tv_mode_active = false;
  document.hasFocus = hasFocus;
});

test('à la souris et au clavier : cliquer une carte l’essaie, Échap annule puis ferme', async () => {
  openShop();
  await settle();
  cards()[2].querySelector<HTMLElement>('.scene')!.click();
  assert.equal(state.shop!.tried, CATALOG[2].id);
  const key = (name: string) => document.dispatchEvent(new window.KeyboardEvent('keydown', { key: name, bubbles: true, cancelable: true }));
  key('Escape');
  assert.equal(state.shop!.tried, null);
  key('ArrowRight');
  assert.equal(state.shop!.index, 3);
  key('Escape');
  assert.equal(state.shop, null);
  assert.equal(state.settings.mode, 'global');
});

test('sa propre image en fond : réservée à Pro, puis au joueur', async () => {
  replies.pick_picture = () => new ArrayBuffer(8);
  replies.save_wallpaper_picture = 'abc123';
  globalThis.createImageBitmap = async () => ({ width: 3000, height: 3000 }) as never;
  const canvas = window.HTMLCanvasElement.prototype;
  const drawn: number[] = [];
  canvas.getContext = () => ({ drawImage() {} }) as never;
  canvas.toDataURL = function (this: HTMLCanvasElement, _type: string, quality: number) {
    drawn.push(quality);
    // Une image très détaillée pèse trop lourd tant que sa qualité ne baisse pas
    return `data:image/webp;base64,${this.width > 480 && quality > 0.7 ? 'x'.repeat(4 * 1024 * 1024 + 1) : `${this.width}x${this.height}`}`;
  } as never;
  const row = () => getHomeLookRows({ id: 'home_look', options: [] } as never).find((r) => r.id === 'backdrop')!;

  state.pro = { ...FREE };
  row().set!('import');
  await settle();
  assert.equal(state.settings.page, 'pro');
  assert.equal(called('pick_picture').length, 0);
  closeSettings();

  state.pro = { ...PRO };
  row().set!('import');
  await settle();
  assert.deepEqual(called('save_wallpaper_picture').at(-1)!.args.picture, { poster: '480x270', wide: '2560x1440' });
  assert.deepEqual(drawn, [0.88, 0.88, 0.75, 0.6]);
  const { look: saved } = called('save_player').at(-1)!.args.player;
  assert.deepEqual([saved.backdrop, saved.wallpaper, saved.picture], ['wallpaper', 'own', 'abc123']);
  assert.match($('.backdrop-img.active')!.getAttribute('src')!, /mine\/abc123-wide/);
  assert.equal(row().value, 'own');

  // Un autre fond la remplace sans la perdre
  row().set!('color');
  assert.equal(called('save_player').at(-1)!.args.player.look.picture, 'abc123');
  assert.ok(row().options!.some((o) => o.value === 'own'));
});

test('options d’un jeu : l’image carrée se choisit quand les jaquettes sont carrées', () => {
  state.globalProfile.steamgriddb_api_key = 'key';
  const kinds = () =>
    getGameSettings(state.games[0])
      .flatMap((c) => c.rows)
      .map((r) => r.label);
  assert.ok(!kinds().includes('Changer la jaquette carrée'));
  prefs.shape = 'square';
  assert.ok(kinds().includes('Changer la jaquette carrée') && kinds().includes('Importer une jaquette carrée locale'));
  delete (state.globalProfile as any).steamgriddb_api_key;
});
