/* La boutique de thèmes : chaque carte est une apparence complète. « Essayer » la montre sur le vrai accueil, où la forme des
   jaquettes, la disposition et le fond se changent à la main, puis on la garde ou on revient à la sienne.
   S'ouvre depuis Réglages, Apparence */
import { isAccent } from './accent.js';
import { padHintsHtml } from './controller-help.js';
import { bump, refreshGlyphs, showToast } from './feedback.js';
import { escapeHtml } from './format.js';
import { getVisibleGames } from './games.js';
import { moveSelection, renderStage, showScreen } from './home.js';
import { HOME_LOOKS } from './home-looks.js';
import { t } from './i18n.js';
import { asTheme, bringWallpaper, hasWallpaper, isMissingWallpaper, keepLook, loadThemes, lookFromPrefs, lookOfTheme, showLook, wallpaperUrl } from './look.js';
import { nextCardIndex } from './navigation.js';
import { DRAFT, draftWallpaper, forgetDraft, ownPicture, saveDraft } from './picture.js';
import { prefs } from './prefs.js';
import { isPro, openProPage, proTag } from './pro.js';
import { closeSettings, openSettings } from './settings.js';
import { state } from './state.js';
import { applyTheme, backdropChoice, dayTheme, needsPro, sceneHtml, THEMES, tryTheme } from './theme.js';
import type { Look, ShopTheme } from './backend-types.js';
import type { PadHint, ThemeSpec } from './types.js';

interface ShopItem {
  theme: ThemeSpec;
  /** Null pour un thème de Vesper : ses jaquettes, son cadre et son fond sont ceux d'origine */
  source: ShopTheme | null;
}

const COLUMNS = 4;
const SHAPES = ['portrait', 'square'];

let shown: ShopItem[] = []; // les cartes dessinées
let before: Look | null = null; // l'apparence à remettre si on renonce
let walls: ReturnType<typeof backdropChoice> | null = null; // les fonds proposés, quand leur rangée est ouverte
let busy = false; // l'image du joueur se choisit dans Windows, ou s'enregistre : un seul appui compte

const el = () => document.getElementById('themeShop')!;

/** Ceux de la boutique d'abord. Un thème gardé puis retiré du catalogue reste là */
function items(): ShopItem[] {
  const kept = state.profile.look && state.profile.look.theme;
  const shop = [...state.themes, ...(kept && !state.themes.some((th) => th.id === kept.id) ? [kept] : [])];
  return [...shop.map((source) => ({ theme: asTheme(source), source })), ...THEMES.map((theme) => ({ theme, source: null }))];
}

const chosen = () => shown[state.shop!.index];
const placeOf = (id: string) => Math.max(0, shown.findIndex(({ theme }) => theme.id === id));
const isActive = ({ theme }: ShopItem) => theme.id === dayTheme().id;
const isLocked = (item: ShopItem) => Boolean(item.source && item.source.pro && !isPro() && !isActive(item));
/** Le thème en place se montre et s'essaie avec ce que le joueur y a changé */
const lookOfItem = (item: ShopItem) => (isActive(item) ? before || lookFromPrefs() : lookOfTheme(item.source));

/* Les cartes */

/** Les jeux de ce PC, dans la forme du thème */
function covers(shape: string) {
  return getVisibleGames()
    .map((g) => (shape === 'square' ? g.square_data_url || g.cover_data_url : g.cover_data_url))
    .filter((src): src is string => Boolean(src))
    .slice(0, 15); // ce que montre le dessin de la Grille, le plus fourni
}

const wallpaperOf = ({ wallpaper, picture }: Look) =>
  wallpaper === 'own' ? Boolean(picture) && ownPicture(picture) : hasWallpaper(wallpaper) && wallpaperUrl(wallpaper);

function cardHtml(item: ShopItem, index: number) {
  const { theme } = item;
  const look = lookOfItem(item);
  const image = look.backdrop === 'wallpaper' ? wallpaperOf(look) : getVisibleGames().find((g) => g.hero_data_url)?.hero_data_url;
  const accent = isAccent(look.accent) ? look.accent : theme.accent;
  const scene = sceneHtml({ theme, accent, image, backdrop: look.backdrop, look: look.home, shape: look.shape, outline: look.outline, covers: covers(look.shape) });
  const active = isActive(item);
  const mark = active
    ? '<svg class="pick-check" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" aria-hidden="true"><path d="M5 12.5l4.5 4.5L19 7.5"/></svg>'
    : isLocked(item)
      ? '<small>Pro</small>'
      : '';
  const label = [theme.name, active ? t('shop.active') : isLocked(item) && 'Pro'].filter(Boolean).join(', ');
  return `<button type="button" class="shop-card ${index === state.shop!.index ? 'focused-row' : ''}" data-shop="${index}" aria-label="${escapeHtml(label)}" ${active ? 'aria-current="true"' : ''}>
      ${scene}<span class="shop-name">${escapeHtml(theme.name)}${mark}</span>
    </button>`;
}

function renderShop() {
  const grid = el().querySelector<HTMLElement>('.shop-grid')!;
  const { scrollTop } = grid;
  grid.innerHTML = shown.map(cardHtml).join('');
  grid.scrollTop = scrollTop;
  focusCard();
}

function focusCard() {
  el().querySelectorAll<HTMLElement>('[data-shop]').forEach((card, i) => {
    const focused = i === state.shop!.index;
    card.classList.toggle('focused-row', focused);
    if (focused) card.scrollIntoView({ block: 'nearest' });
  });
  renderBar();
}

function homeName() {
  const name = t(`cinema.${prefs.home_look}`);
  return prefs.home_look === 'cinema' ? proTag(name) : name;
}

function barText() {
  const { tried, wall } = state.shop!;
  if (wall !== null) return walls!.options[wall].label;
  if (!tried) return '';
  const trying = t('shop.trying', { name: chosen().theme.name });
  return prefs.backdrop === 'wallpaper' && isMissingWallpaper(prefs.wallpaper) ? `${trying}. ${t('shop.no_wallpaper')}` : trying;
}

function barHints(): PadHint[] {
  const { tried, wall } = state.shop!;
  if (wall !== null) return [['confirm', t('settings.choose')], ['cancel', t('common.cancel')]];
  if (tried) {
    return [
      ['confirm', t('shop.keep')],
      ['west', t('shop.shape', { shape: t(`theme.shape.${prefs.shape}`) })],
      ['north', t('shop.home', { home: homeName() })],
      ['menu', t('shop.backdrop')],
      ['cancel', t('common.cancel')]
    ];
  }
  return [['confirm', t('shop.try')], ...(isActive(chosen()) ? [['west', t('shop.customize')] as PadHint] : []), ['cancel', t('settings.back')]];
}

/** Ce qu'on regarde, et ce que font les boutons */
function renderBar() {
  el().querySelector('.shop-tried')!.textContent = barText();
  el().querySelector('.shop-hints')!.innerHTML = padHintsHtml(barHints());
  refreshGlyphs();
}

/* L'écran */

export function openShop() {
  closeSettings();
  shown = items();
  state.shop = { index: placeOf(dayTheme().id), tried: null, wall: null };
  el().innerHTML = `<h2>${escapeHtml(t('shop.title'))}</h2>
    <div class="shop-grid"></div>
    <div class="shop-bar"><div class="shop-walls"></div><p class="shop-tried" aria-live="polite"></p><footer class="shop-hints"></footer></div>`;
  el().classList.remove('trying', 'choosing');
  el().classList.add('open');
  renderShop();
  fillShop();
}

/** Le catalogue de GitHub, puis les fonds qui manquent. Sans internet, les cartes sont déjà là */
async function fillShop() {
  const shop = state.shop;
  const had = JSON.stringify(state.themes);
  await loadThemes(true);
  if (state.shop !== shop) return;
  if (JSON.stringify(state.themes) !== had) {
    // Le choix reste sur son thème, même si la liste a bougé
    const { id } = chosen().theme;
    shown = items();
    shop!.index = placeOf(id);
    renderShop();
  }
  for (const { source } of shown) {
    if (!source || !source.wallpaper || hasWallpaper(source.wallpaper) || !(await bringWallpaper(source.wallpaper))) continue;
    if (state.shop !== shop) return;
    const place = placeOf(source.id);
    el().querySelector(`[data-shop="${place}"]`)!.outerHTML = cardHtml(shown[place], place);
  }
}

/** Ferme sans rien garder de ce qu'on essayait */
export function closeShop() {
  if (!state.shop) return;
  stopTrying();
  state.shop = null;
  el().classList.remove('open');
}

function leaveShop() {
  closeShop();
  openSettings('global', 'theme_shop');
}

function customize() {
  if (!isActive(chosen())) {
    bump('west');
    return;
  }
  closeShop();
  openSettings('global', 'home_look');
}

/* L'essai : le vrai accueil, rien n'est enregistré */

async function tryChosen() {
  const { theme } = chosen();
  const look = lookOfItem(chosen());
  before = lookFromPrefs();
  state.shop!.tried = theme.id;
  showLook(look);
  tryTheme(theme);
  el().classList.add('trying');
  if (state.screen === 'home') renderStage();
  else showScreen('home');
  renderBar();
  await wallpaperHere();
}

/** Sans internet, la barre dit que le fond manque */
async function wallpaperHere() {
  if (prefs.backdrop !== 'wallpaper' || prefs.wallpaper === 'own') return;
  await bringWallpaper(prefs.wallpaper);
  if (state.shop && state.shop.tried) renderBar();
}

/** La valeur suivante, montrée tout de suite sur l'accueil */
function pickNext(key: 'shape' | 'home_look', values: string[]) {
  prefs[key] = values[(values.indexOf(prefs[key]) + 1) % values.length];
  applyTheme();
  renderStage();
  renderBar();
}

/* Les fonds : une rangée au-dessus de la barre, et l'accueil met tout de suite celui qu'on regarde */

function openWalls() {
  walls = backdropChoice();
  const at = Math.max(0, walls.options.findIndex(({ value }) => value === walls!.value));
  el().querySelector('.shop-walls')!.innerHTML = walls.options
    .map(
      ({ label, scene }, i) =>
        `<button type="button" class="shop-wall" data-wall="${i}" aria-label="${escapeHtml(label)}">${scene ? sceneHtml(scene) : '<b aria-hidden="true">+</b>'}</button>`
    )
    .join('');
  el().classList.add('choosing');
  focusWall(at);
}

function focusWall(index: number) {
  state.shop!.wall = index;
  el().querySelectorAll<HTMLElement>('[data-wall]').forEach((tile, i) => {
    tile.classList.toggle('focused-row', i === index);
    if (i === index) tile.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  });
  renderBar();
}

function showWall(index: number) {
  walls!.show(walls!.options[index].value);
  focusWall(index);
}

function closeWalls() {
  state.shop!.wall = null;
  walls = null;
  el().classList.remove('choosing');
  renderBar();
  wallpaperHere();
}

function confirmWall() {
  if (walls!.options[state.shop!.wall!].value !== 'import') closeWalls();
  else if (isPro()) bringOwnPicture();
  else sendToPro();
}

/** L'image choisie dans Windows se montre sur l'accueil. Elle n'est enregistrée qu'avec le thème */
async function bringOwnPicture() {
  const { shop } = state;
  const { tried } = shop!;
  busy = true;
  try {
    if (!(await draftWallpaper())) return;
  } catch (err) {
    showToast(String(err), true);
    return;
  } finally {
    busy = false;
  }
  // L'essai a pu s'arrêter pendant ce temps
  if (state.shop !== shop || shop!.tried !== tried) {
    forgetDraft();
    return;
  }
  Object.assign(prefs, { backdrop: 'wallpaper', wallpaper: 'own', wallpaper_picture: DRAFT });
  applyTheme();
  renderStage();
  closeWalls();
}

/** L'essai est fini, gardé ou non */
function endTrial() {
  before = null;
  walls = null;
  forgetDraft();
  el().classList.remove('trying', 'choosing');
}

/** L'apparence d'avant revient */
export function stopTrying() {
  if (!state.shop || !state.shop.tried || !before) return;
  Object.assign(state.shop, { tried: null, wall: null });
  showLook(before);
  endTrial();
  tryTheme(null);
  renderStage();
  renderBar();
}

function sendToPro() {
  closeShop();
  openProPage();
}

/** Ce qui demande Vesper Pro et n'était pas déjà en place : le thème, l'accueil Cinéma ou un fond pris à un autre thème */
function isTrialLocked() {
  const { home, backdrop, wallpaper } = before!;
  const cinema = prefs.home_look === 'cinema' && home !== 'cinema' && !isPro();
  const wall = prefs.backdrop === 'wallpaper' && needsPro(prefs.wallpaper) && !(backdrop === 'wallpaper' && wallpaper === prefs.wallpaper);
  return isLocked(chosen()) || cinema || wall;
}

async function keepTried() {
  const item = chosen();
  if (isTrialLocked()) {
    sendToPro();
    return;
  }
  if (prefs.wallpaper_picture === DRAFT) {
    busy = true;
    try {
      const id = await saveDraft();
      if (!id || prefs.wallpaper_picture !== DRAFT) return; // l'essai s'est arrêté pendant ce temps
      prefs.wallpaper_picture = id;
    } catch (err) {
      showToast(String(err), true);
      return;
    } finally {
      busy = false;
    }
  }
  state.shop = null;
  endTrial();
  el().classList.remove('open');
  keepLook(item.theme.id, item.source);
  tryTheme(null);
  renderStage();
  showToast(t('shop.kept', { name: item.theme.name }), false, { kind: 'success' });
}

export function shopAction(action: string) {
  const shop = state.shop!;
  const arrow = ['left', 'right', 'up', 'down'].includes(action);
  if (busy) return;
  if (shop.wall !== null) {
    if (action === 'left' || action === 'right') showWall(nextCardIndex(action, shop.wall, walls!.options.length, 1));
    else if (action === 'confirm') confirmWall();
    else if (action === 'cancel' || action === 'menu') {
      walls!.cancel();
      closeWalls();
    } else bump(action);
    return;
  }
  if (shop.tried) {
    if (action === 'confirm') keepTried();
    else if (action === 'cancel') stopTrying();
    // On passe d'un jeu à l'autre pour voir ses jaquettes et son contour
    else if (action === 'left' || action === 'right') moveSelection(action);
    else if (action === 'west') pickNext('shape', SHAPES);
    else if (action === 'north') pickNext('home_look', HOME_LOOKS);
    else if (action === 'menu') openWalls();
    else bump(action);
    return;
  }
  if (arrow) {
    const next = nextCardIndex(action, shop.index, items().length, COLUMNS);
    if (next === shop.index) bump(action);
    shop.index = next;
    focusCard();
  } else if (action === 'confirm') tryChosen();
  else if (action === 'west') customize();
  else if (action === 'cancel') leaveShop();
  else bump(action);
}

/** Souris et doigt : une carte s'essaie, un fond se montre. Pendant l'essai, l'accueil derrière ne répond pas */
export function handleShopClick(e: MouseEvent) {
  const tile = (e.target as HTMLElement).closest<HTMLElement>('[data-wall]');
  if (tile && walls && !busy) {
    showWall(Number(tile.dataset.wall));
    if (walls.options[state.shop!.wall!].value === 'import') confirmWall();
    return;
  }
  const card = (e.target as HTMLElement).closest<HTMLElement>('[data-shop]');
  if (!card || !state.shop || state.shop.tried) return;
  state.shop.index = Number(card.dataset.shop);
  focusCard();
  tryChosen();
}
