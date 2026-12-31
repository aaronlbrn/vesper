/* Les dispositions de l'accueil : Jaquettes et Cinéma, puis Console, Grille et Minimal. Ici, ce que les trois dernières ajoutent :
   les menus en icônes rondes sous les jaquettes, le nom qui suit la jaquette choisie, et les jeux voisins de chaque côté */
import { escapeHtml } from './format.js';
import { getVisibleItems } from './games.js';
import { t } from './i18n.js';
import { loopStep } from './navigation.js';
import { prefs } from './prefs.js';
import { openQuickMenu, showQuickPage } from './quick-menu.js';
import { state } from './state.js';
import type { VisibleItem } from './types.js';

export type HomeLook = 'covers' | 'cinema' | 'console' | 'grid' | 'minimal';

const NEW_LOOKS: HomeLook[] = ['console', 'grid', 'minimal'];

/** Toutes, dans l'ordre des Réglages */
export const HOME_LOOKS: HomeLook[] = ['covers', ...NEW_LOOKS, 'cinema'];

/** Celle qui est à l'écran. Ranger et la visite se font sur l'accueil habituel ; sans aucun jeu, il guide mieux */
export function homeLook(): HomeLook {
  const look = prefs.home_look as HomeLook;
  if (state.screen !== 'home' || !getVisibleItems().length) return 'covers';
  if (NEW_LOOKS.includes(look)) return state.arrange || state.tour.open ? 'covers' : look;
  return look === 'cinema' ? look : 'covers';
}

/** Vrai quand les jaquettes sont sur une ligne qui défile */
export const isRail = (look: HomeLook) => look !== 'grid' && look !== 'minimal';

export function showLookOnStage(look: HomeLook) {
  const { classList } = document.querySelector<HTMLElement>('.tv-stage')!;
  classList.toggle('cinema', look === 'cinema');
  for (const one of NEW_LOOKS) classList.toggle(`look-${one}`, look === one);
}

/* Console : les menus, sous les jaquettes */

interface DockButton {
  id: string;
  /** Le bouton de l'en-tête qu'il remplace : il a son nom, fait la même chose, et disparaît avec lui */
  from?: string;
  label?: string;
  icon?: string;
  run?: () => unknown;
}

const icon = (paths: string) =>
  `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${paths}</svg>`;

const quickPage = (page: string) => () => {
  openQuickMenu();
  showQuickPage(page);
};

const DOCK: DockButton[] = [
  { id: 'close', from: '#btnCloseRunning' },
  { id: 'app-update', from: '#btnAppUpdate', icon: icon('<path d="M12 4v11M7.5 10.5 12 15l4.5-4.5M5 19.5h14"/>') },
  {
    id: 'library',
    from: '[data-screen="library"]',
    icon: icon('<rect x="3.5" y="3.5" width="7" height="7" rx="1.4"/><rect x="13.5" y="3.5" width="7" height="7" rx="1.4"/><rect x="3.5" y="13.5" width="7" height="7" rx="1.4"/><rect x="13.5" y="13.5" width="7" height="7" rx="1.4"/>')
  },
  { id: 'media', from: '[data-screen="media"]', icon: icon('<rect x="2.5" y="4.5" width="19" height="13" rx="2"/><path d="m10.3 8.3 4.4 2.7-4.4 2.7zM8.5 20.5h7"/>') },
  {
    id: 'deals',
    from: '[data-screen="deals"]',
    icon: icon('<path d="M12.4 3.5H19a1.5 1.5 0 0 1 1.5 1.5v6.6L12 20.1a1.7 1.7 0 0 1-2.4 0l-5.7-5.7a1.7 1.7 0 0 1 0-2.4z"/><path d="M16.2 7.8h.01"/>')
  },
  { id: 'search', from: '#btnSearch' },
  { id: 'tv', from: '#btnToggleTvMode', icon: icon('<path d="M3 8V6a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2h-7M3 12a5 5 0 0 1 5 5M3 16h.01M9 20.5h8"/>') },
  { id: 'updates', from: '#btnUpdates' },
  { id: 'gifts', from: '#btnGifts' },
  {
    id: 'pads',
    label: 'home.dock.pads',
    icon: icon('<path d="M6.5 7.5h11a4 4 0 0 1 3.9 4.8l-.9 4.2a2.5 2.5 0 0 1-4.3 1.1L14.5 16h-5l-1.7 1.6a2.5 2.5 0 0 1-4.3-1.1l-.9-4.2A4 4 0 0 1 6.5 7.5z"/><path d="M8.5 10.5v3M7 12h3M15.5 11.2h.01M17.2 12.8h.01"/>'),
    run: quickPage('pad')
  },
  { id: 'settings', from: '#btnOpenSettings' },
  { id: 'power', label: 'home.dock.sleep', icon: icon('<path d="M12 3.5v8"/><path d="M6.6 6.8a7.5 7.5 0 1 0 10.8 0"/>'), run: quickPage('power') }
];

const headerButton = ({ from }: DockButton) => (from ? document.querySelector<HTMLButtonElement>(`#tvHeader ${from}`) : null);

const dockButtons = () => DOCK.filter((item) => !item.from || headerButton(item)?.hidden === false);

export function dockLabel(item = dockButtons()[state.homeDock]) {
  if (!item) return '';
  const button = headerButton(item);
  return button ? button.getAttribute('aria-label') || button.textContent.trim() : t(item.label!);
}

/** `renderHeader` passe avant : ses boutons disent lesquels servent en ce moment */
export function renderDock() {
  const dock = document.getElementById('homeDock')!;
  const on = homeLook() === 'console';
  dock.hidden = !on;
  if (!on) {
    if (state.zone === 'dock') state.zone = 'cards';
    return;
  }
  const items = dockButtons();
  state.homeDock = Math.min(state.homeDock, items.length - 1);
  const html = items
    .map((item) => {
      const button = headerButton(item);
      const count = ['updates', 'gifts'].includes(item.id) ? button!.querySelector('.count-badge')!.textContent : '';
      const label = escapeHtml(dockLabel(item));
      return `<button type="button" class="dock-item is-${item.id} ${button?.classList.contains('is-last') ? 'is-last' : ''}" data-dock="${item.id}" ${button?.disabled ? 'disabled' : ''} aria-label="${label}">
        <i>${item.icon || button!.querySelector('svg')!.outerHTML}${count && `<b class="count-badge mono">${escapeHtml(count)}</b>`}</i><span aria-hidden="true">${label}</span>
      </button>`;
    })
    .join('');
  if (dock.dataset.shown !== html) {
    dock.dataset.shown = html;
    dock.innerHTML = html;
  }
  dock.querySelectorAll<HTMLElement>('.dock-item > i').forEach((circle, i) => circle.classList.toggle('focused-row', state.zone === 'dock' && i === state.homeDock));
}

export function moveInDock(delta: number) {
  state.homeDock = loopStep(state.homeDock, delta, dockButtons().length);
}

export function pressDock(id = dockButtons()[state.homeDock]?.id) {
  const item = dockButtons().find((one) => one.id === id);
  if (!item) return;
  if (item.run) item.run();
  else headerButton(item)!.click();
}

/* Console : le nom du jeu est écrit au-dessus de sa jaquette */

/** La place de la jaquette choisie, comptée et non mesurée : elle glisse encore quand on le demande */
export function placeName(rail: HTMLElement, step: number) {
  const x = state.selectedIndex * step - rail.scrollLeft;
  if (Number.isFinite(x)) document.querySelector<HTMLElement>('.tv-stage')!.style.setProperty('--chosen-x', `${x}px`);
}

/* Minimal : les jeux d'à côté, puisque aucune jaquette ne les montre */

function sideName(item: VisibleItem) {
  if (item.kind === 'see-all') return t('home.see_all_btn');
  return item.game.versions ? 'Minecraft' : item.game.title;
}

export function renderSides(items: VisibleItem[]) {
  const on = homeLook() === 'minimal' && items.length > 1;
  for (const [id, delta] of [['heroPrev', -1], ['heroNext', 1]] as const) {
    const button = document.getElementById(id)!;
    button.hidden = !on;
    if (on) button.querySelector('span')!.textContent = sideName(items[(state.selectedIndex + delta + items.length) % items.length]);
  }
}
