/* La Boutique (deals.rs) : les jeux en promotion sur Steam, GOG et Epic Games, à côté de Multimédia. Les plus belles
   offres en grand, puis des rangées vers le bas. Rien n'est lu tant qu'on ne l'ouvre pas. Choisir un jeu compare ses prix, voir
   deal-prices.ts ; les jeux offerts ont leur propre icône, voir free-games.ts */
import { applyGameAmbilight, clearGameAmbilight } from './ambilight.js';
import { invokeBackend } from './backend.js';
import { findLogos, logoOf } from './deal-logos.js';
import { openPrices } from './deal-prices.js';
import { refreshGlyphs } from './feedback.js';
import { escapeHtml } from './format.js';
import { untilText } from './free-games.js';
import { plainName } from './game-pass.js';
import { compareText } from './games.js';
import { renderHeader } from './header.js';
import { emptyHtml, fallbackHue, renderStage, renderStageHints, scrollDown, scrollRail, showBackdrop } from './home.js';
import { getIntlLocale, t } from './i18n.js';
import { isMine, whenOwnedKnown } from './owned.js';
import { state } from './state.js';
import type { Deal, OwnedGame, StorePrice } from './backend-types.js';
import type { Game, PadHint } from './types.js';

export const STORES: Record<string, string> = { steam: 'Steam', gog: 'GOG', epic: 'Epic Games' };
const GENRES = ['action', 'adventure', 'rpg', 'strategy', 'simulation', 'horror', 'coop'];
/** Les offres montrées en grand, tout en haut */
const TOP = 'top';
const TOP_COUNT = 5;
/** … dont celles d'une même boutique */
const TOP_EACH = 3;
/** Une rangée : en dessous, elle a l'air vide ; au-delà, on ne va pas jusqu'au bout */
const LEAST = 5;
const MOST = 20;
/** px entre l'en-tête et le nom de la rangée où l'on est */
const ROW_AIR = 12;
const SOON_S = 2 * 86400;
/** Ce que vaut, face à la remise et aux avis, d'être le plus vendu de sa boutique */
const FAME = 40;
/** Epic ne dit pas ce qu'en pensent les joueurs (`liked` à 0) : un avis moyen, pour le classer parmi les autres */
const UNRATED = 80;

export const dealsShown = () => state.globalProfile.show_deals !== false;
const onDeals = () => state.screen === 'deals';

/* Les rayons */

interface Offer extends Deal {
  /** De 0, le plus vendu de sa boutique, à 1 */
  place: number;
  /** Plus il est haut, meilleure est l'offre */
  worth: number;
}

/** Une grosse remise sur un jeu très aimé, et connu */
const worthOf = ({ off, liked }: Deal, place: number) => (off * (liked || UNRATED)) / 100 + FAME * (1 - place);

let known: { from: Deal[] | null; games: Game[] | null; owned: OwnedGame[] | null; list: Offer[] } = { from: null, games: null, owned: null, list: [] };

/** Une offre par jeu, la moins chère, sans ceux qu'on a déjà */
function getOffers(): Offer[] {
  const { games, ownedGames: owned } = state;
  const from = state.deals.list;
  if (known.from !== from || known.games !== games || known.owned !== owned) {
    const byName = new Map<string, Offer>();
    for (const store of Object.keys(STORES)) {
      from.filter((deal) => deal.store === store).forEach((deal, i, all) => {
        if (isMine(deal)) return;
        const place = i / all.length;
        const offer = { ...deal, place, worth: worthOf(deal, place) };
        const name = plainName(deal.title);
        const other = byName.get(name);
        if (!other) byName.set(name, offer);
        // À prix égal, la première lue : Steam. Il prête sa description à GOG, et ses avis à Epic
        else if (offer.price < other.price) {
          const lent = { ...offer, about: offer.about || other.about, liked: offer.liked || other.liked };
          byName.set(name, { ...lent, worth: worthOf(lent, place) });
        }
      });
    }
    known = { from, games, owned, list: [...byName.values()] };
  }
  return known.list;
}

interface Shelf {
  id: string;
  label: string;
  offers: Offer[];
}

type Order = (a: Offer, b: Offer) => number;
const byWorth: Order = (a, b) => b.worth - a.worth || compareText(a.title, b.title);

/** Les plus belles, sans laisser une seule boutique prendre toute la place s'il y a le choix. Les autres sont dans les rangées */
function pickTop(offers: Offer[]) {
  const count: Record<string, number> = {};
  const first = offers.filter(({ hero, store }) => hero && (count[store] = (count[store] || 0) + 1) <= TOP_EACH);
  return [...new Set([...first, ...offers])].slice(0, TOP_COUNT);
}

let made: { from: Offer[] | null; locale: string; ends: number; shelves: Shelf[] } = { from: null, locale: '', ends: 0, shelves: [] };

/** Les offres en grand, puis chaque rangée. La même liste tant que rien ne change : la redessiner à chaque appui coûterait cher */
export function getShelves(): Shelf[] {
  const from = getOffers();
  const locale = getIntlLocale();
  const now = Date.now() / 1000;
  if (made.from === from && made.locale === locale && now < made.ends) return made.shelves;
  const all = from.filter(({ until }) => until === null || until > now).sort(byWorth);
  const top = pickTop(all);
  const shelf = (id: string, order: Order, offers = all): Shelf => ({
    id,
    label: t(`deals.${id}`),
    offers: [...offers].sort((a, b) => order(a, b) || byWorth(a, b)).slice(0, MOST)
  });
  const rows = [
    shelf('best', byWorth, all.filter((offer) => !top.includes(offer))),
    shelf('popular', (a, b) => a.place - b.place),
    shelf('soon', (a, b) => a.until! - b.until!, all.filter(({ until }) => until !== null && until < now + SOON_S)),
    shelf('cheap', (a, b) => a.price - b.price),
    shelf('big', (a, b) => b.off - a.off, all.filter(({ discreet }) => !discreet)),
    shelf('liked', (a, b) => b.liked - a.liked, all.filter(({ liked }) => liked)),
    ...GENRES.map((genre) => shelf(genre, byWorth, all.filter(({ genres }) => genres.includes(genre))))
  ].filter(({ id, offers }) => offers.length >= (id === 'best' ? 1 : LEAST));
  made = {
    from,
    locale,
    ends: Math.min(...all.map(({ until }) => until ?? Infinity)),
    shelves: top.length ? [{ id: TOP, label: t('deals.best'), offers: top }, ...rows] : []
  };
  return made.shelves;
}

/** La rangée où l'on est et l'offre choisie. Chaque rangée se souvient de la sienne */
function chosen() {
  const shelves = getShelves();
  const row = Math.max(0, shelves.findIndex(({ id }) => id === state.deals.shelf));
  const shelf = shelves[row];
  if (!shelf) return null;
  const index = indexIn(shelf);
  return { shelves, shelf, row, index, offer: shelf.offers[index] };
}

const indexIn = ({ id, offers }: Shelf) => Math.min(state.deals.indexes[id] || 0, offers.length - 1);

/* L'écran */

const priceParts = (hundredths: number) =>
  new Intl.NumberFormat(getIntlLocale(), { style: 'currency', currency: state.deals.currency || 'USD', currencyDisplay: 'narrowSymbol' }).formatToParts(hundredths / 100);
const priceText = (hundredths: number) => priceParts(hundredths).map(({ value }) => value).join('');
/** La monnaie en plus petit : c'est le nombre qu'on lit */
const bigPriceHtml = (hundredths: number) =>
  priceParts(hundredths).map(({ type, value }) => (type === 'currency' ? `<small>${escapeHtml(value)}</small>` : escapeHtml(value))).join('');
export const percentText = (percent: number) => new Intl.NumberFormat(getIntlLocale(), { style: 'percent' }).format(percent / 100);
const offText = ({ off, discreet }: StorePrice) => (discreet || !off ? '' : percentText(-off));
export const storeName = ({ store }: Pick<StorePrice, 'store'>) => STORES[store] || store;

export const priceHtml = (offer: StorePrice) => {
  const off = offText(offer);
  return `<p class="deal-price"><strong>${bigPriceHtml(offer.price)}</strong>${off && `<s>${escapeHtml(priceText(offer.full_price))}</s><b>${escapeHtml(off)}</b>`}</p>`;
};
const lineOf = (offer: Offer) => [storeName(offer), untilText(offer)].filter(Boolean).join(' · ');
const nameHtml = (offer: Offer) => `<span class="poster-name">${escapeHtml(offer.title)}</span>`;

function cardHtml(offer: Offer, index: number) {
  const picture = offer.card ? `<img class="poster-img" src="${escapeHtml(offer.card)}" alt="" loading="lazy" decoding="async" />` : nameHtml(offer);
  const label = [offer.title, priceText(offer.price), offText(offer)].filter(Boolean).join(', ');
  return `<div class="deal">
      <button type="button" class="poster deal-poster ${offer.card ? '' : 'is-fallback'}" style="--poster-hue:${fallbackHue(offer.title)}" data-idx="${index}" role="option" aria-selected="false" tabindex="-1" aria-label="${escapeHtml(label)}">${picture}</button>
      ${priceHtml(offer)}
      <p class="deal-line">${escapeHtml(lineOf(offer))}</p>
    </div>`;
}

const rowHtml = ({ id, label, offers }: Shelf) => `<section class="deal-row" data-shelf="${id}">
    <h2>${escapeHtml(label)}</h2>
    <div class="game-rail deal-rail" data-shelf="${id}" role="listbox" aria-label="${escapeHtml(label)}">${offers.map(cardHtml).join('')}</div>
  </section>`;

/** Rien à montrer : on lit encore, les boutiques n'ont pas répondu, ou tout est déjà à soi */
function emptyStage() {
  const { status, error } = state.deals;
  if (status === 'loading') return { title: t('deals.loading'), loading: true, actions: [] };
  const retry = { label: t('home.empty.retry'), run: () => loadDeals() };
  if (status === 'error') return { title: t('deals.error'), text: error, error: true, actions: [retry] };
  return { title: t('deals.none'), actions: [retry] };
}

function renderEmpty(rail: HTMLElement) {
  const empty = emptyStage();
  if (drawOnce(rail, emptyHtml(empty, 8, 0))) rail.querySelectorAll<HTMLElement>('[data-empty-action]').forEach((btn, i) => (btn.onclick = empty.actions[i].run));
}

/** Vrai si le contenu a changé : sinon, ni les images ni l'agrandissement ne repartent de zéro */
function drawOnce(el: HTMLElement, html: string) {
  if (el.dataset.shown === html) return false;
  el.dataset.shown = html;
  el.innerHTML = html;
  return true;
}

/** Le logo du jeu, ou son nom écrit. Tant qu'on ne sait pas, le nom attend un instant : il ne clignote pas avant le logo */
function titleHtml(offer: Offer) {
  const logo = logoOf(offer);
  const name = escapeHtml(offer.title);
  if (!logo) return `<h1 class="hero-title ${logo === undefined ? 'is-waiting' : ''}">${name}</h1>`;
  return `<h1 class="hero-title"><img class="hero-logo" src="${escapeHtml(logo.src)}" style="object-view-box:inset(${logo.crop})" crossorigin="anonymous" alt="${name}" /></h1>`;
}

function heroHtml({ offers }: Shelf, index: number) {
  const offer = offers[index];
  const line = [lineOf(offer), offer.liked && t('deals.liked_by', { percent: percentText(offer.liked) })].filter(Boolean).join(' · ');
  const dots = offers.map(({ title }, i) => `<button type="button" class="deal-dot ${i === index ? 'active' : ''}" data-dot="${i}" tabindex="-1" aria-label="${escapeHtml(title)}"></button>`).join('');
  return `<div class="hero-main">
      ${titleHtml(offer)}
      <p class="hero-meta">${escapeHtml(line)}</p>
      ${offer.about ? `<p class="deal-about">${escapeHtml(offer.about)}</p>` : ''}
      ${priceHtml(offer)}
      <div class="hero-actions"><button type="button" class="btn-play" id="btnDeal">${escapeHtml(t('deals.compare'))}</button>
      ${offers.length > 1 ? `<div class="deal-dots">${dots}</div>` : ''}</div>
    </div>`;
}

let drawn: Shelf[] | null = null;

function drawRows(shelves: Shelf[]) {
  if (drawn === shelves) return false;
  drawn = shelves;
  const rows = document.getElementById('dealRows')!;
  rows.innerHTML = shelves.slice(1).map(rowHtml).join('');
  // Une image qui manque laisse la place au nom. L'erreur d'une image ne remonte pas : on l'attrape en descendant
  rows.querySelectorAll('img').forEach((image) => {
    image.onerror = () => {
      const card = image.closest<HTMLElement>('.poster')!;
      card.classList.add('is-fallback');
      card.innerHTML = nameHtml(shelves.find(({ id }) => id === card.closest<HTMLElement>('.deal-rail')!.dataset.shelf)!.offers[Number(card.dataset.idx)]);
    };
  });
  return true;
}

export function renderDeals() {
  const stage = document.getElementById('dealsStage')!;
  stage.hidden = !onDeals();
  if (stage.hidden) return;
  const page = document.getElementById('dealsPage')!;
  const empty = document.getElementById('dealsEmpty')!;
  const now = chosen();
  page.hidden = !now;
  empty.hidden = Boolean(now);
  const backdrop = document.querySelector<HTMLElement>('.backdrop')!;
  if (!now) {
    renderEmpty(empty);
    backdrop.classList.remove('dimmed');
    showBackdrop(null);
    clearGameAmbilight();
    refreshGlyphs();
    return;
  }
  const { shelves, shelf, index, offer } = now;
  const onTop = shelf.id === TOP;
  const redrawn = drawRows(shelves);
  const hero = document.getElementById('dealsHero')!;
  findLogos(shelves[0].offers, renderDeals);
  drawOnce(hero, heroHtml(shelves[0], indexIn(shelves[0])));
  hero.querySelector('#btnDeal')!.classList.toggle('focused-row', onTop);
  page.querySelectorAll<HTMLElement>('.poster.selected').forEach((card) => {
    card.classList.remove('selected');
    card.setAttribute('aria-selected', 'false');
  });
  page.querySelectorAll<HTMLElement>('.deal-row').forEach((row) => row.classList.toggle('current', row.dataset.shelf === shelf.id));
  if (redrawn) page.querySelectorAll<HTMLElement>('.deal-rail').forEach((rail, i) => scrollRail(rail, indexIn(shelves[i + 1]), 'instant'));
  const row = page.querySelector<HTMLElement>(`.deal-row[data-shelf="${shelf.id}"]`);
  if (row) {
    const rail = row.querySelector<HTMLElement>('.deal-rail')!;
    const card = rail.querySelectorAll<HTMLElement>('.poster')[index];
    card.classList.add('selected');
    card.setAttribute('aria-selected', 'true');
    if (!redrawn) scrollRail(rail, index);
  }
  scrollDown(page, row ? Math.max(0, row.offsetTop - ROW_AIR) : 0, redrawn ? 'instant' : undefined);
  // En bas, l'image du jeu n'est plus qu'une ambiance derrière les rangées
  backdrop.classList.toggle('dimmed', !onTop);
  showBackdrop(offer.hero || offer.card);
  applyGameAmbilight({ id: `deal:${offer.id}`, cover_data_url: offer.card || offer.hero });
  refreshGlyphs();
}

export function dealsHints(): PadHint[] {
  const now = chosen();
  const onTop = !now || now.shelf.id === TOP;
  return [
    ...(now ? [['confirm', t('deals.compare')] as PadHint] : []),
    ...(!now && emptyStage().actions.length ? [['confirm', t('settings.choose')] as PadHint] : []),
    ['cancel', t(onTop ? 'nav.games' : 'settings.back')],
    ['menu', t('header.settings')]
  ];
}

/* Se déplacer */

export function chooseDeal(id: string, index = state.deals.indexes[id] || 0) {
  const shelf = getShelves().find((one) => one.id === id);
  if (!shelf) return;
  state.deals.shelf = id;
  state.deals.indexes[id] = Math.max(0, Math.min(index, shelf.offers.length - 1));
  renderDeals();
  renderStageHints();
}

/** Renvoie false tout en haut : le choix passe à l'en-tête */
export function moveInDeals(direction: string) {
  const now = chosen();
  if (direction === 'up' && !now?.row) return false;
  if (!now) return true;
  const { shelves, shelf, row, index } = now;
  if (direction === 'left' || direction === 'right') chooseDeal(shelf.id, index + (direction === 'right' ? 1 : -1));
  else chooseDeal(shelves[Math.min(row + (direction === 'down' ? 1 : -1), shelves.length - 1)].id);
  return true;
}

/** Rond / B dans les rangées : on remonte d'un coup. Faux quand on est déjà en haut */
export function backToTopDeals() {
  if (!chosen()?.row) return false;
  chooseDeal(TOP);
  return true;
}

/** Le doigt a fait défiler la page : le choix suit, sinon Croix / A ouvrirait un jeu sorti de l'écran */
export function chooseShelfInView() {
  const page = document.getElementById('dealsPage')!;
  const view = page.getBoundingClientRect();
  const middle = (el: Element) => {
    const { top, height } = el.getBoundingClientRect();
    return top + height / 2;
  };
  const rows = [...page.querySelectorAll<HTMLElement>('.deal-rail')].filter((rail) => middle(rail) > view.top && middle(rail) < view.bottom);
  const id = middle(document.getElementById('dealsHero')!) > view.top ? TOP : rows[0]?.dataset.shelf;
  if (!id || rows.some(({ dataset }) => dataset.shelf === state.deals.shelf)) return;
  state.zone = 'cards';
  renderHeader();
  chooseDeal(id);
}

/** Souris et doigt : un clic choisit, un clic sur l'offre choisie compare ses prix */
export function handleDealsClick(e: MouseEvent) {
  const target = e.target as HTMLElement;
  const dot = target.closest<HTMLElement>('[data-dot]');
  const card = target.closest<HTMLElement>('.deal')?.querySelector<HTMLElement>('.poster');
  const button = target.closest('#btnDeal');
  if (!dot && !card && !button) return;
  const id = card ? card.closest<HTMLElement>('.deal-rail')!.dataset.shelf! : TOP;
  const index = card || dot ? Number(card ? card.dataset.idx : dot!.dataset.dot) : undefined;
  const again = Boolean(button) || (state.zone === 'cards' && card?.classList.contains('selected'));
  state.zone = 'cards';
  renderHeader();
  chooseDeal(id, index);
  if (again) openDeal();
}

/* Lire et acheter */

let lastLoad = 0;

/** On entre dans la Boutique : tout en haut, chaque rangée à son début */
export function enterDeals() {
  Object.assign(state.deals, { shelf: TOP, indexes: {} });
  drawn = null;
  loadDeals();
}

/** À chaque visite, et au retour dans Vesper : le moteur garde les listes quelques heures. Celle d'avant reste à l'écran en attendant */
export async function loadDeals() {
  if (!dealsShown()) return;
  const { deals } = state;
  const load = ++lastLoad;
  deals.status = 'loading';
  renderDeals();
  try {
    const { currency, list } = (await invokeBackend('deals')) || { currency: '', list: [] };
    // Sans la liste des jeux déjà à soi, on proposerait d'en racheter un
    await whenOwnedKnown();
    if (load !== lastLoad) return;
    const before = chosen()?.offer.id;
    Object.assign(deals, { currency, list, status: '' });
    // La liste a pu changer d'ordre : on reste sur la même offre
    const shelf = chosen()?.shelf;
    const at = shelf ? shelf.offers.findIndex(({ id }) => id === before) : -1;
    if (at >= 0) deals.indexes[shelf!.id] = at;
  } catch (err) {
    if (load !== lastLoad) return;
    Object.assign(deals, { status: 'error', error: String(err) });
  }
  if (onDeals()) renderStage();
}

/** Croix / A : son prix dans chaque boutique, puis sa page */
export function openDeal() {
  const now = chosen();
  if (now) openPrices(now.offer);
  else emptyStage().actions[0]?.run();
}
