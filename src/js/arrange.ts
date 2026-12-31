/* Ranger l'accueil et le multimédia : maintenir ✕ / A sur une jaquette, puis la déplacer */
import { invokeBackend } from './backend.js';
import { padLabels } from './controller-help.js';
import { feedback, showToast, withFeedback } from './feedback.js';
import { escapeHtml } from './format.js';
import { getHomeRows, getVisibleItems, hiddenHomeRows, homeRowIds, homeRowIndex, isRowHidden } from './games.js';
import { changeHomeRow, chooseHomeRow, confirmFocus, renderStage, showScreen } from './home.js';
import { homeLook } from './home-looks.js';
import { t } from './i18n.js';
import { saveLook } from './look.js';
import { getMediaApps } from './media-apps.js';
import { prefersReducedMotion, prefs } from './prefs.js';
import { isPro, proTag, requirePro } from './pro.js';
import { openQuickMenu, startDockEdit } from './quick-menu.js';
import { closeSettings, renderSettings } from './settings.js';
import { hasTauri, state } from './state.js';
import { openLayer } from './tab-focus.js';
import type { Layout } from './backend-types.js';
import type { HomeRow, SettingsRow } from './types.js';

export const HOLD_MS = 800; // un appui franc dure moins ; la barre se montre après 0,3 s

export const emptyLayout = (): Layout => ({ rows: [], favorites_sort: '', orders: {}, hidden_media: [], hidden_dock: [], hidden_rows: [], banner: '', banner_picture: '', banner_position: '', showcase: [] });

/** Ceux dont la place est choisie d'abord, dans cet ordre ; les autres ensuite, comme ils étaient */
export function inOrder<T extends { id?: string }>(list: T[], ids: string[] | null | undefined, idOf: (item: T) => string | undefined = (item) => item.id) {
  if (!ids || !ids.length) return list;
  const places = new Map(ids.map((id, i) => [id, i]));
  const place = (item: T) => (places.has(idOf(item)!) ? places.get(idOf(item)!) : ids.length);
  return list.slice().sort((a, b) => place(a)! - place(b)!);
}

export function saveLayout() {
  if (!hasTauri) return;
  invokeBackend('save_layout', { layout: state.layout }).catch((err) => showToast(String(err), true));
}

/* Maintenir le bouton. Sur ces écrans, un appui court agit donc quand on le relâche */

let hold: ReturnType<typeof setTimeout> | null = null;

const chosenItem = () => getVisibleItems()[state.selectedIndex];

function canHold() {
  if (state.arrange || state.zone !== 'cards' || state.busyMessage || state.launching || openLayer()) return false;
  if (state.screen === 'media') return !state.mediaApps.editing && place() < getMediaApps().length;
  if (homeLook() === 'minimal') return false; // aucune jaquette à ranger : ✕ lance le jeu aussitôt
  const item = state.screen === 'home' && chosenItem();
  return Boolean(item && item.game);
}

const showHold = (on: boolean) => {
  const ring = document.getElementById('cursor');
  if (ring) {
    ring.classList.toggle('holding', on);
    const existing = ring.querySelector<HTMLElement>('.cursor-hold-pill');
    if (on) {
      if (!existing && !state.arrange) {
        const pill = document.createElement('span');
        pill.className = 'cursor-hold-pill';
        pill.textContent = t('arrange.hold_label');
        ring.appendChild(pill);
      }
    } else if (existing) {
      existing.remove();
    }
  }
  document.querySelectorAll<HTMLElement>('.poster.is-holding').forEach((el) => el.classList.remove('is-holding'));
  if (on) {
    const rail = state.screen === 'media' ? '#mediaRail' : '#gameRail';
    const card = document.querySelector<HTMLElement>(`${rail} .poster.selected`);
    if (card) card.classList.add('is-holding');
  }
};

export const isHolding = () => Boolean(hold);

export function cancelHold() {
  if (!hold) return;
  clearTimeout(hold);
  hold = null;
  showHold(false);
}

/** Faux si maintenir ne sert à rien ici : l'appui agit alors tout de suite */
export function startHold() {
  if (!canHold()) return false;
  cancelHold();
  hold = setTimeout(() => {
    cancelHold();
    if (canHold()) withFeedback('menu', startArrange);
  }, HOLD_MS);
  showHold(true);
  feedback('press');
  return true;
}

/** Sans attendre : l'aide « Maintenir » touchée, ou un doigt resté posé */
export function arrangeNow() {
  if (canHold()) withFeedback('menu', startArrange);
}

export function releaseHold() {
  if (!hold) return;
  cancelHold();
  if (canHold()) withFeedback('confirm', confirmFocus);
}

/* Déplacer */

const homeRow = () => {
  const rows = getHomeRows();
  return rows[homeRowIndex(rows)];
};

/** Les dernières parties et le Game Pass suivent des dates : l'ordre de ces rangées change tout seul */
const isFixed = (row: HomeRow) => row.id === 'recent' || row.kind === 'pass';

function movableRow() {
  if (state.screen === 'media') return 'media';
  const row = homeRow();
  return row && !isFixed(row) ? row.id : null;
}

/** Les favoris, les collections et les applications gardent leur ordre en entier : un nouveau va à la fin.
    Ailleurs, seul le début est choisi. La suite reste classée par nom, et un nouveau jeu y trouve sa place */
const isWhole = (row: string | null) => row === 'media' || row === 'favorites' || state.collections.some((c) => c.id === row);

/** Une entrée par jaquette : les versions de Minecraft n'en font qu'une */
function shownIds() {
  if (state.screen === 'media') return getMediaApps().map((app) => [app.id]);
  return getVisibleItems()
    .filter((item) => item.game)
    .map(({ game }) => (game!.versions || [game]).map((g) => g!.id));
}

const place = () => (state.screen === 'media' ? state.mediaApps.index : state.selectedIndex);

/** La jaquette choisie peut-elle aller de ce côté ? */
function canMove(delta: number) {
  const next = place() + delta;
  return Boolean(movableRow()) && next >= 0 && next < shownIds().length;
}

export function startArrange() {
  const rows = getHomeRows();
  state.arrange = {
    screen: state.screen,
    layout: structuredClone(state.layout),
    homeRowId: state.homeRowId,
    index: place(),
    moves: 0
  };
  // La rangée affichée reste celle-ci quand elle change de place
  if (state.screen === 'home' && rows.length) state.homeRowId = rows[homeRowIndex(rows)].id;
  renderStage();
  if (!movableRow()) showToast(t('arrange.fixed_row', { row: homeRow().label }));
}

export function finishArrange(keep = true) {
  const { arrange } = state;
  if (!arrange) return;
  state.arrange = null;
  if (keep) {
    if (JSON.stringify(arrange.layout) !== JSON.stringify(state.layout)) saveLayout();
    // La rangée affichée vient d'être masquée : retour à la première
    if (arrange.screen === 'home' && state.homeRowId && state.layout.hidden_rows.includes(state.homeRowId)) {
      state.homeRowId = null;
      state.selectedIndex = 0;
    }
  } else {
    state.layout = arrange.layout;
    if (arrange.screen === 'media') state.mediaApps.index = arrange.index;
    else {
      state.homeRowId = arrange.homeRowId;
      state.selectedIndex = arrange.index;
    }
  }
  renderStage();
}

const railCards = () => [...document.querySelectorAll<HTMLElement>(state.screen === 'media' ? '#mediaRail .poster' : '#gameRail .poster')];

/** Les deux jaquettes échangées glissent l'une à la place de l'autre */
function slide(render: () => unknown, from: number, to: number) {
  const before = railCards();
  const left = { [from]: before[from] && before[from].offsetLeft, [to]: before[to] && before[to].offsetLeft };
  render();
  if (prefersReducedMotion()) return;
  const after = railCards();
  for (const [now, was] of [[to, from], [from, to]]) {
    if (!after[now]) continue;
    const gap = left[was] - after[now].offsetLeft;
    after[now].animate([{ translate: `${gap}px` }, { translate: '0px' }], { duration: 180, easing: 'cubic-bezier(0.22, 1, 0.36, 1)' });
  }
}

function moveCard(delta: number) {
  if (!canMove(delta)) return;
  const row = movableRow();
  const { layout } = state;
  const from = place();
  const to = from + delta;
  const ids = shownIds();
  const known = layout.orders[row!] || [];
  const placed = ids.filter((game) => game.some((id) => known.includes(id))).length;
  [ids[from], ids[to]] = [ids[to], ids[from]];
  const shown = ids.flat();
  // Un jeu désinstallé pour un temps retrouvera à peu près sa place
  const away = known.filter((id) => !shown.includes(id));
  const chosen = isWhole(row) ? shown : ids.slice(0, Math.max(placed, from + 1, to + 1)).flat();
  layout.orders[row!] = [...chosen, ...away];
  if (row === 'favorites') layout.favorites_sort = 'custom';
  if (state.screen === 'media') state.mediaApps.index = to;
  else state.selectedIndex = to;
  state.arrange!.moves++;
  slide(renderStage, from, to);
}

/** Prendre une autre jaquette sans sortir du rangement */
function pickCard(delta: number) {
  const next = Math.max(0, Math.min(shownIds().length - 1, place() + delta));
  if (next === place()) return;
  if (state.screen === 'media') state.mediaApps.index = next;
  else state.selectedIndex = next;
  renderStage();
}

/** Les onglets de rangées glissent l'un à la place de l'autre (FLIP) */
function slideRows(render: () => unknown) {
  const before = new Map(
    [...document.querySelectorAll<HTMLElement>('#rowTabs .row-tab')].map((el) => [el.dataset.homeRow, el.getBoundingClientRect().left])
  );
  render();
  if (prefersReducedMotion()) return;
  for (const el of document.querySelectorAll<HTMLElement>('#rowTabs .row-tab')) {
    const was = before.get(el.dataset.homeRow);
    if (was == null || typeof el.animate !== 'function') continue;
    const gap = was - el.getBoundingClientRect().left;
    if (Math.abs(gap) > 0.5) {
      el.animate([{ translate: `${gap}px` }, { translate: '0px' }], { duration: 200, easing: 'cubic-bezier(0.22, 1, 0.36, 1)' });
    }
  }
}

function moveRow(delta: number) {
  if (state.screen !== 'home') return;
  const rows = getHomeRows();
  const index = homeRowIndex(rows);
  const next = rows[index + delta];
  if (!next) return;
  const { id } = rows[index];
  const ids = homeRowIds().filter((other) => other !== id);
  ids.splice(ids.indexOf(next.id) + (delta > 0 ? 1 : 0), 0, id);
  state.layout.rows = ids;
  state.arrange!.moves++;
  slideRows(renderStage);
}

/** Masque la rangée affichée, ou la remet. Il en reste toujours une sur l'accueil */
function toggleRow() {
  const row = state.screen === 'home' && homeRow();
  if (!row) return;
  const { layout } = state;
  const hidden = isRowHidden(row);
  if (!hidden && getHomeRows().filter((other) => !isRowHidden(other)).length < 2) {
    showToast(t('arrange.last_row'));
    return;
  }
  layout.hidden_rows = hidden ? layout.hidden_rows.filter((id) => id !== row.id) : [...layout.hidden_rows, row.id];
  state.arrange!.moves++;
  renderStage();
}

function resetArrange() {
  const row = movableRow();
  const { layout } = state;
  const snapshot = {
    screen: state.screen,
    layout: structuredClone(layout),
    homeRowId: state.homeRowId,
    index: place()
  };
  const ids = row && shownIds()[place()];
  if (state.screen === 'home') Object.assign(layout, { rows: [], hidden_rows: [] });
  if (row) delete layout.orders[row];
  if (row === 'favorites') layout.favorites_sort = '';
  const changed = JSON.stringify(snapshot.layout) !== JSON.stringify(state.layout);
  // Le même jeu reste choisi
  if (ids) {
    if (state.screen === 'home') renderStage();
    const now = shownIds().findIndex((other) => other.includes(ids[0]));
    if (state.screen === 'media') state.mediaApps.index = Math.max(0, now);
    else state.selectedIndex = Math.max(0, now);
  }
  state.arrange!.moves++;
  renderStage();
  if (changed) {
    showToast(t('arrange.reset_toast'), false, {
      actionLabel: t('common.cancel'),
      onAction: () => {
        state.layout = snapshot.layout;
        if (snapshot.screen === 'media') state.mediaApps.index = snapshot.index;
        else {
          state.homeRowId = snapshot.homeRowId;
          state.selectedIndex = snapshot.index;
        }
        if (state.arrange) state.arrange.moves++;
        else saveLayout();
        renderStage();
      }
    });
  }
}

export function arrangeAction(action: string | null) {
  if (action === 'left' || action === 'right') moveCard(action === 'right' ? 1 : -1);
  else if (action === 'lb' || action === 'scroll_up') pickCard(-1);
  else if (action === 'rb' || action === 'scroll_down') pickCard(1);
  else if (action === 'lt' || action === 'rt') moveRow(action === 'rt' ? 1 : -1);
  else if ((action === 'up' || action === 'down') && state.screen === 'home') changeHomeRow(action === 'down' ? 1 : -1);
  else if (action === 'west') toggleRow();
  else if (action === 'north') resetArrange();
  else if (action === 'create' && state.pendingUndo && Date.now() < state.pendingUndo.expires) state.pendingUndo.run();
  else if (action === 'confirm') finishArrange();
  else if (action === 'cancel') finishArrange(false);
}

/* À l'écran */

const chevron = (side: string) =>
  `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="${side === 'left' ? 'M15 5l-7 7 7 7' : 'M9 5l7 7-7 7'}"/></svg>`;

const arrowHtml = (action: string, side: string, label: string) =>
  `<button type="button" class="arrange-arrow is-${side}" data-arrange="${action}" tabindex="-1" aria-label="${escapeHtml(label)}">${chevron(side)}</button>`;

/** Les flèches de chaque côté de la jaquette suivent le curseur, puisqu'elles sont dedans */
export function renderArrange() {
  const { arrange } = state;
  document.querySelector<HTMLElement>('.tv-stage')!.classList.toggle('arranging', Boolean(arrange));
  const ring = document.getElementById('cursor');
  if (ring) {
    const html = arrange
      ? (canMove(-1) ? arrowHtml('left', 'left', t('arrange.move_left')) : '') + (canMove(1) ? arrowHtml('right', 'right', t('arrange.move_right')) : '')
      : '';
    if (ring.dataset.arrows !== html) {
      ring.dataset.arrows = html;
      for (const old of ring.querySelectorAll(':scope > :not(.cursor-glow)')) old.remove();
      ring.insertAdjacentHTML('beforeend', html);
    }
  }
  const actions = document.getElementById('arrangeActions');
  actions!.hidden = !arrange;
  const html = arrange ? arrangeButtonsHtml() : '';
  if (actions!.dataset.shown !== html) {
    actions!.dataset.shown = html;
    actions!.innerHTML = html;
  }
}

export function arrangeButtonsHtml() {
  const button = (action: string, look: string, label: string) =>
    `<button type="button" class="${look}" data-arrange="${action}"><span class="pad-glyph" data-pad-btn="${action}" ${action === 'confirm' ? 'data-pad-theme="on-light"' : ''}></span><span>${escapeHtml(label)}</span></button>`;
  const row = state.screen === 'home' && homeRow();
  return (
    button('confirm', 'btn-play', t('home.drawer.hint_validate')) +
    button('cancel', 'btn-secondary', t('common.cancel')) +
    (row ? button('west', 'btn-secondary', t(isRowHidden(row) ? 'arrange.show_row' : 'arrange.hide_row')) : '') +
    button('north', 'btn-secondary pointer-only', t('arrange.reset'))
  );
}

/** Autour du nom de la rangée, pour la déplacer à la souris */
export const rowArrowHtml = (action: string, shown: boolean | null) =>
  shown ? arrowHtml(action, action === 'lt' ? 'left' : 'right', t(action === 'lt' ? 'arrange.row_left' : 'arrange.row_right')) : '';

export function arrangeHints() {
  return [
    ...(canMove(-1) || canMove(1) ? [['dpad', t(state.screen === 'media' ? 'arrange.move_app' : 'arrange.move_game')]] : []),
    ...(movableRow() && shownIds().length > 2 ? [['lb rb', t(state.screen === 'media' ? 'arrange.pick_app' : 'arrange.pick')]] : []),
    ...(state.screen === 'home' && getHomeRows().length > 1 ? [['dpad_down', t('arrange.pick_row')], ['lt rt', t('arrange.move_row')]] : []),
    // Quatre boutons ne tiennent pas sur une ligne : à la manette, celui-ci n'est écrit qu'ici
    ...(state.usingPad ? [['north', t('arrange.reset')]] : [])
  ];
}

/** À la souris : les flèches, une autre jaquette, une autre rangée, ou un bouton ailleurs qui valide d'abord. Vrai si le clic s'arrête là */
export function arrangeClick(target: HTMLElement) {
  if (!state.arrange) return false;
  const button = target.closest<HTMLElement>('[data-arrange]');
  if (button) {
    const action = button.getAttribute('data-arrange');
    withFeedback(action, () => arrangeAction(action));
    return true;
  }
  const card = target.closest<HTMLElement>('.tv-stage .poster');
  if (card) {
    const index = railCards().indexOf(card);
    if (index >= shownIds().length) return true; // au bout du multimédia : la case Ajouter
    if (state.screen === 'media') state.mediaApps.index = index;
    else state.selectedIndex = index;
    renderStage();
    return true;
  }
  const tab = target.closest<HTMLElement>('#rowTabs [data-home-row]');
  if (tab) {
    withFeedback('rt', () => chooseHomeRow(tab.dataset.homeRow ?? null));
    return true;
  }
  if (target.closest<HTMLButtonElement>('button')) finishArrange();
  return false;
}

/* Réglages > Apparence */

const isFavoritesFirst = () => state.layout.rows.length === 1 && state.layout.rows[0] === 'favorites';

const arrangeFrom = (screen: string) => () => {
  closeSettings();
  showScreen(screen);
  // Ce sont les favoris qu'on vient ranger le plus souvent
  if (screen === 'home' && getHomeRows().some((row) => row.id === 'favorites')) {
    state.homeRowId = 'favorites';
    renderStage();
  }
  if (screen === 'media' || (chosenItem() && chosenItem().game)) startArrange();
};

/** Combien de rangées sont masquées, et de quoi les remettre toutes */
function hiddenRowsRow(): SettingsRow[] {
  const rows = hiddenHomeRows();
  if (!rows.length) return [];
  const before = state.layout.hidden_rows;
  const put = (ids: string[]) => {
    state.layout.hidden_rows = ids;
    saveLayout();
    renderStage();
    if (state.settings.mode) renderSettings();
  };
  return [
    {
      id: 'hidden_rows',
      label: t('arrange.hidden_rows'),
      hint: t('arrange.hidden_rows_hint', { rows: rows.map((row) => row.label).join(', ') }),
      text: String(rows.length),
      run: () => {
        put([]);
        showToast(t('arrange.rows_back'), false, { actionLabel: t('common.cancel'), onAction: () => put(before) });
      }
    }
  ];
}

export function getLayoutRows(): SettingsRow[] {
  const { layout } = state;
  const custom = layout.rows.length > 0 && !isFavoritesFirst();
  return [
    {
      id: 'home_look',
      label: t('cinema.label'),
      hint: t('cinema.hint'),
      value: prefs.home_look,
      options: [
        { value: 'covers', label: t('cinema.covers'), sub: t('cinema.covers_sub') },
        ...['console', 'grid', 'minimal'].map((value) => ({ value, label: t(`cinema.${value}`), sub: t(`cinema.${value}_sub`) })),
        { value: 'cinema', label: proTag(t('cinema.cinema')), sub: t('cinema.cinema_sub'), locked: !isPro() }
      ],
      set: (value) => {
        if (value === 'cinema' && !requirePro()) return;
        prefs.home_look = value;
        saveLook();
        renderStage();
      }
    },
    {
      id: 'home_layout',
      label: t('arrange.home_layout'),
      hint: t('arrange.home_layout_hint'),
      value: custom ? 'custom' : isFavoritesFirst() ? 'favorites' : 'default',
      options: [
        { value: 'default', label: t('arrange.layout.default'), sub: t('arrange.layout.default_sub') },
        { value: 'favorites', label: t('arrange.layout.favorites'), sub: t('arrange.layout.favorites_sub') },
        ...(custom ? [{ value: 'custom', label: t('arrange.layout.custom'), sub: t('arrange.layout.custom_sub') }] : [])
      ],
      set: (value) => {
        if (value === 'custom') return;
        layout.rows = value === 'favorites' ? ['favorites'] : [];
        state.homeRowId = null;
        state.selectedIndex = 0;
        saveLayout();
      }
    },
    {
      id: 'favorites_sort',
      label: t('arrange.favorites_sort'),
      hint: t('arrange.favorites_sort_hint'),
      value: layout.favorites_sort || 'recent',
      options: [
        { value: 'recent', label: t('arrange.sort.recent') },
        { value: 'name', label: t('arrange.sort.name') },
        { value: 'custom', label: t('arrange.sort.custom'), sub: t('arrange.sort.custom_sub') }
      ],
      set: (value) => {
        layout.favorites_sort = value === 'recent' ? '' : value;
        saveLayout();
      }
    },
    ...hiddenRowsRow(),
    { id: 'arrange_home', label: t('arrange.open_home'), hint: t('arrange.open_hint', { confirm: padLabels().confirm }), run: arrangeFrom('home') },
    { id: 'arrange_media', label: t('arrange.open_media'), hint: t('arrange.open_hint', { confirm: padLabels().confirm }), run: arrangeFrom('media') },
    {
      id: 'arrange_dock',
      label: t('arrange.open_dock'),
      hint: t('arrange.open_dock_hint', { north: padLabels().north }),
      run: () => {
        closeSettings();
        openQuickMenu();
        startDockEdit();
      }
    }
  ];
}
