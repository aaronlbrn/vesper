/* La fiche d'une offre de la Boutique (deals.ts) : son prix chez Steam, GOG et Epic Games, le moins cher devant. Le moteur
   cherche le même jeu dans les autres boutiques (deal_prices.rs) ; on achète sur la page de celle qu'on choisit */
import { invokeBackend } from './backend.js';
import { padHintsHtml } from './controller-help.js';
import { percentText, priceHtml, storeName, STORES } from './deals.js';
import { refreshGlyphs, showToast } from './feedback.js';
import { escapeHtml } from './format.js';
import { expectGame, untilText } from './free-games.js';
import { getIntlLocale, t } from './i18n.js';
import { fallbackHue } from './home.js';
import { pointerHelpText } from './quick-menu.js';
import { state } from './state.js';
import type { Deal, StorePrice } from './backend-types.js';

const panel = () => document.getElementById('dealSheet')!;

/** Le prix de l'offre se montre tout de suite, les autres arrivent */
export async function openPrices(offer: Deal) {
  const sheet = { offer, prices: [offer] as StorePrice[], silent: [] as string[], searching: true, index: 0, moved: false };
  state.dealSheet = sheet;
  renderPrices();
  try {
    const { list, silent } = (await invokeBackend('deal_prices', { gameId: offer.id }))!;
    if (list.length) sheet.prices = list;
    sheet.silent = silent;
  } catch {
    sheet.silent = Object.keys(STORES).filter((store) => store !== offer.store);
  }
  sheet.searching = false;
  // Rien n'a encore été choisi : la moins chère. Sinon le choix reste sur sa boutique
  if (sheet.moved) sheet.index = Math.max(0, sheet.prices.findIndex(({ id }) => id === offer.id));
  if (state.dealSheet === sheet) renderPrices();
}

export function closePrices() {
  if (!state.dealSheet) return;
  state.dealSheet = null;
  panel().classList.remove('open');
}

const listOf = (stores: string[]) => new Intl.ListFormat(getIntlLocale(), { type: 'conjunction' }).format(stores.map((store) => storeName({ store })));

/** Ce qui manque à la comparaison */
function statusText() {
  const { prices, silent, searching } = state.dealSheet!;
  if (searching) return t('deals.searching');
  const absent = Object.keys(STORES).filter((store) => !silent.includes(store) && !prices.some((price) => price.store === store));
  return [absent.length && t('deals.not_found', { stores: listOf(absent) }), silent.length && t('deals.silent', { stores: listOf(silent) })].filter(Boolean).join(' · ');
}

function rowHtml(price: StorePrice, index: number, all: StorePrice[]) {
  const cheapest = !index && all.length > 1 && price.price < all[1].price;
  return `<button type="button" class="deal-store" data-price="${index}" tabindex="-1">
      <span class="deal-store-name"><strong>${escapeHtml(storeName(price))}</strong><small>${escapeHtml(untilText(price))}</small></span>
      ${cheapest ? `<span class="deal-cheapest">${escapeHtml(t('deals.cheapest'))}</span>` : ''}
      ${priceHtml(price)}
    </button>`;
}

function renderPrices() {
  const { offer, prices } = state.dealSheet!;
  const el = panel();
  const picture = offer.card ? `<img src="${escapeHtml(offer.card)}" alt="" decoding="async" />` : '';
  const liked = offer.liked ? t('deals.liked_by', { percent: percentText(offer.liked) }) : '';
  el.querySelector('.deal-box')!.innerHTML = `<header>
      <span class="deal-box-picture" style="--poster-hue:${fallbackHue(offer.title)}">${picture}</span>
      <div><h2>${escapeHtml(offer.title)}</h2><p>${escapeHtml(liked)}</p></div>
    </header>
    <div class="deal-stores">${prices.map(rowHtml).join('')}<p class="deal-status" role="status">${escapeHtml(statusText())}</p></div>
    <footer></footer>`;
  el.querySelectorAll('img').forEach((img) => (img.onerror = () => img.remove()));
  el.classList.add('open');
  choose(state.dealSheet!.index);
}

function choose(index: number) {
  const sheet = state.dealSheet!;
  sheet.index = Math.max(0, Math.min(index, sheet.prices.length - 1));
  const el = panel();
  el.querySelectorAll('.deal-store').forEach((row, i) => row.classList.toggle('focused-row', i === sheet.index));
  const see = escapeHtml(t('deals.see', { store: storeName(sheet.prices[sheet.index]) }));
  el.querySelector('footer')!.innerHTML = padHintsHtml([['confirm', see], ['cancel', escapeHtml(t('settings.back'))]]);
  refreshGlyphs();
}

export function pricesAction(action: string) {
  const { index, prices } = state.dealSheet!;
  if (action === 'cancel') closePrices();
  else if (action === 'confirm') openStore(prices[index]);
  else if (action === 'up' || action === 'down') {
    state.dealSheet!.moved = true;
    choose(index + (action === 'down' ? 1 : -1));
  }
}

/** Souris et doigt : une boutique ouvre sa page, un clic à côté ferme */
export function handlePricesClick(e: MouseEvent) {
  const target = e.target as HTMLElement;
  const row = target.closest<HTMLElement>('[data-price]');
  if (row) {
    choose(Number(row.dataset.price));
    pricesAction('confirm');
  } else if (!target.closest('.deal-box')) closePrices();
}

/** La page du jeu passe devant Vesper. La fiche reste ouverte pour le retour */
async function openStore(price: StorePrice) {
  const { title } = state.dealSheet!.offer;
  const withPad = state.usingPad;
  try {
    await invokeBackend('open_deal_page', { gameId: price.id, withPad });
    expectGame();
    const body = t('deals.opening', { store: storeName(price), help: withPad ? pointerHelpText() : '' }).trim();
    showToast(`${title}. ${body}`, false, { kind: 'info', title, body });
  } catch (err) {
    showToast(String(err), true);
  }
}
