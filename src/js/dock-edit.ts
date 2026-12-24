/* Ranger la barre du Centre de contrôle : △ / Y, puis déplacer ou masquer une icône. Chaque joueur a la sienne */
import { inOrder } from './arrange.js';
import { escapeHtml } from './format.js';
import { t } from './i18n.js';
import { state } from './state.js';
import type { DockItem, QuickMenuState } from './types.js';

type DockQuickMenu = Omit<QuickMenuState, 'dockIds'> & { dockIds?: string[] | null; showAll?: boolean };

const DOCK_IDS = ['home', 'game', 'tv', 'sound', 'brightness', 'music', 'clips', 'updates', 'image', 'bluetooth', 'pad', 'night', 'notifs', 'profile', 'power'];

// Tant que rien n'est rangé, celles-ci ne se montrent qu'au bon moment, de la plus pressée à la moins pressée
const SET_ASIDE = ['bluetooth', 'clips', 'notifs', 'updates', 'night', 'brightness', 'image'];
const MAX_USEFUL = 2;

const isArranged = () => Boolean(state.layout.orders.dock) || state.layout.hidden_dock.length > 0;
const wasPlaced = (id: string) => (state.layout.orders.dock || []).includes(id);

/** Un joueur garde exactement la barre qu'il a rangée, même si une icône est arrivée depuis */
function hiddenIds() {
  if (!isArranged()) return SET_ASIDE;
  return wasPlaced('notifs') ? state.layout.hidden_dock : [...state.layout.hidden_dock, 'notifs'];
}

/** Avant le premier changement : la barre d'origine devient celle de ce joueur */
function keepAsShown() {
  if (wasPlaced('notifs')) return;
  const { layout } = state;
  const hidden = [...hiddenIds()];
  layout.orders.dock = wholeOrder().filter((id) => id !== 'game' || wasPlaced('game'));
  layout.hidden_dock = hidden;
}

/** En jeu, le Sélecteur passe devant */
const usualOrder = () => (state.quickMenu.resumeTitle ? ['game', ...DOCK_IDS.filter((id) => id !== 'game')] : DOCK_IDS);

/** Toutes les icônes dans l'ordre choisi. Celle qui n'a pas été rangée reste derrière sa voisine habituelle */
function wholeOrder() {
  const usual = usualOrder();
  const order = (state.layout.orders.dock || []).filter((id) => usual.includes(id));
  usual.forEach((id, i) => {
    if (!order.includes(id)) order.splice(i ? order.indexOf(usual[i - 1]) + 1 : 0, 0, id);
  });
  return order;
}

/** C'est par là qu'on éteint : elle ne se masque pas */
export const canHide = (id: string) => id !== 'power';
export const isDockHidden = (id: string) => canHide(id) && hiddenIds().includes(id);

/** Les icônes à montrer. `item.useful` : elle sert en ce moment. Pendant le rangement, celles qui sont masquées reviennent, estompées */
export function arrangedDock(items: DockItem[]) {
  const sorted = inOrder(items, wholeOrder());
  const qm = state.quickMenu as DockQuickMenu;
  if (qm.edit || qm.showAll) return sorted;
  // Une fois à l'écran, elle y reste jusqu'à la fermeture du menu
  const onScreen = (item: DockItem) => (qm.dockIds || []).includes(item.id);
  const useful = isArranged()
    ? []
    : inOrder(items.filter((item) => SET_ASIDE.includes(item.id) && (item.useful || onScreen(item))), SET_ASIDE)
        .sort((a, b) => Number(onScreen(b)) - Number(onScreen(a)))
        .slice(0, MAX_USEFUL);
  return sorted.filter((item) => !isDockHidden(item.id) || useful.includes(item));
}

/** Passe devant ou derrière `neighbor`, la voisine à l'écran : d'autres icônes peuvent être absentes entre les deux */
export function moveDockIcon(id: string, neighbor: string, delta: number) {
  keepAsShown();
  const { orders } = state.layout;
  const gameIsPlaced = [id, neighbor, ...(orders.dock || [])].includes('game');
  const order = wholeOrder().filter((other) => other !== id);
  order.splice(order.indexOf(neighbor) + (delta > 0 ? 1 : 0), 0, id);
  orders.dock = gameIsPlaced ? order : order.filter((other) => other !== 'game');
}

export function toggleDockIcon(id: string) {
  const { layout } = state;
  if (!canHide(id)) return;
  keepAsShown();
  layout.hidden_dock = isDockHidden(id) ? layout.hidden_dock.filter((other) => other !== id) : [...layout.hidden_dock, id];
}

export function resetDock() {
  delete state.layout.orders.dock;
  state.layout.hidden_dock = [];
}

/** Ce que dit la légende sous l'icône tenue */
export const dockEditNote = (id: string) => (isDockHidden(id) ? t('media.hidden') : canHide(id) ? '' : t('dock.always'));

export function dockEditHtml(id: string) {
  const button = (action: string, look: string, label: string) =>
    `<button type="button" class="${look}" data-dock-edit="${action}" tabindex="-1"><span class="pad-glyph" data-pad-btn="${action}" ${action === 'confirm' ? 'data-pad-theme="on-light"' : ''}></span><span>${escapeHtml(label)}</span></button>`;
  const arrow = (action: string, path: string, label: string) =>
    `<button type="button" class="btn-secondary dock-edit-arrow" data-dock-edit="${action}" tabindex="-1" aria-label="${escapeHtml(label)}"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="${path}"/></svg></button>`;
  return `
    <strong class="dock-edit-title">${escapeHtml(t('dock.title'))}</strong>
    <p class="dock-edit-sub">${escapeHtml(t('dock.sub'))}</p>
    <div class="dock-edit-actions">
      ${arrow('left', 'M15 5l-7 7 7 7', t('arrange.move_left'))}
      ${arrow('right', 'M9 5l7 7-7 7', t('arrange.move_right'))}
      ${canHide(id) ? button('west', 'btn-secondary', t(isDockHidden(id) ? 'dock.show' : 'dock.hide')) : ''}
      ${button('north', 'btn-secondary', t('arrange.reset'))}
      ${button('cancel', 'btn-secondary', t('common.cancel'))}
      ${button('confirm', 'btn-play', t('home.drawer.hint_validate'))}
    </div>`;
}
