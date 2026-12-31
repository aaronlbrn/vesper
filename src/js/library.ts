/* Ajout, modification et masquage des jeux, dossiers surveillés */
import { keepInPage } from './page-store.js';
import { applyBootstrap } from './app.js';
import { receiveArrivals } from './arrivals.js';
import { invokeBackend } from './backend.js';
import { openConfirmModal } from './confirm.js';
import { openKeyboardFor } from './controller-help.js';
import { applyEmulation } from './emulation.js';
import { claimFeedback, feedback, refreshGlyphs, sayDone, showToast } from './feedback.js';
import { escapeHtml, formatBytes, normalizeText } from './format.js';
import { getHiddenGames, getVisibleGames, getVisibleItems } from './games.js';
import { watchMissingCovers } from './missing-covers.js';
import { getStoreFilters, renderAddGameBadge, renderStage, slideIn } from './home.js';
import { t, tCount } from './i18n.js';
import { loopStep } from './navigation.js';
import { loadPassGames } from './game-pass.js';
import { loadFreeGames } from './free-games.js';
import { loadGfnGames } from './gfn.js';
import { loadLunaGames } from './luna.js';
import { loadOwnedGames } from './owned.js';
import { patchHtml } from './patch-html.js';
import { prefersReducedMotion } from './prefs.js';
import { closeSettings, renderSettings } from './settings.js';
import { hasTauri, state } from './state.js';
import type { Game } from './types.js';
import type { LibrarySettingsUpdate, WatchedCandidates } from './backend-types.js';

/** L2 / R2 maintenu fait le tour des boutiques, assez lentement pour les lire au passage */
const HELD_TAB_MS = 300;
let tabChangedAt = 0;

export function switchStoreFilter(delta: number) {
  const now = performance.now();
  if (state.held && now - tabChangedAt < HELD_TAB_MS) {
    claimFeedback(); // rien n'a bougé : ni son ni vibration
    return;
  }
  tabChangedAt = now;
  const filters = getStoreFilters().map((f) => f.id);
  const idx = filters.indexOf(state.activeFilter);
  state.activeFilter = filters[(idx + delta + filters.length) % filters.length];
  state.selectedIndex = 0;
  renderStage();
  slideIn(delta, ['#gameRail']);
}

/* Recherches récentes : celles qui ont mené à un jeu, par joueur, sur ce PC */
const SEARCHES_KEY = 'vesper.searches';
const SEARCHES_KEPT = 5;

function readSearches(): Record<string, string[]> {
  try {
    return JSON.parse(localStorage.getItem(SEARCHES_KEY)!) || {};
  } catch (_) {
    return {};
  }
}

function saveSearches(list: string[]) {
  keepInPage(SEARCHES_KEY, JSON.stringify({ ...readSearches(), [state.profile.id]: list }));
}

export const recentSearches = (): string[] => readSearches()[state.profile.id] || [];

/** Un jeu trouvé vient d'être ouvert : cette recherche sera proposée la prochaine fois */
export function rememberSearch() {
  const query = state.searchQuery;
  if (state.screen !== 'library' || !query || !getVisibleItems()[state.selectedIndex]) return;
  const same = (other: string) => normalizeText(other) === normalizeText(query);
  saveSearches([query, ...recentSearches().filter((other) => !same(other))].slice(0, SEARCHES_KEPT));
}

export function forgetSearches() {
  saveSearches([]);
  renderRecentSearches();
}

/** À la souris et au vrai clavier : sous le champ, tant qu'il est vide. À la manette, elles sont sur le clavier à l'écran */
export function renderRecentSearches() {
  const input = document.getElementById('librarySearch') as HTMLInputElement | null;
  const items = document.activeElement === input && !input!.value ? recentSearches() : [];
  const el = document.getElementById('searchRecents');
  el!.hidden = !items.length;
  el!.innerHTML = items.length
    ? `<div class="search-recents-head"><span>${escapeHtml(t('library.recent_searches'))}</span><button type="button" tabindex="-1" data-forget-searches>${escapeHtml(t('library.recent_clear'))}</button></div>${items
        .map((query) => `<button type="button" tabindex="-1" class="search-recent" data-recent-search="${escapeHtml(query)}">${escapeHtml(query)}</button>`)
        .join('')}`
    : '';
}

export async function rescanAllStores() {
  if (state.busyMessage || state.loading === 'loading') return;
  if (!hasTauri) {
    showToast(t('library.rescan_preview'));
    return;
  }
  try {
    showToast(t('library.rescan_progress'));
    // Sans jeu à montrer, l'écran dit qu'il cherche
    if (!state.games.length) {
      state.loading = 'loading';
      renderStage();
    }
    const payload = await invokeBackend('rescan_library');
    state.loading = 'ready';
    applyBootstrap(payload);
    loadOwnedGames();
    loadPassGames();
    loadLunaGames();
    loadGfnGames();
    loadFreeGames();
    const count = getVisibleGames().length;
    showToast(
      count
        ? tCount(count, 'library.rescan_found_one', 'library.rescan_found_plural')
        : t('library.rescan_none'),
      false,
      { kind: count ? 'success' : 'info' }
    );
  } catch (err) {
    state.loading = 'ready';
    renderStage();
    showToast(String(err), true);
  }
}

export function applyLibrarySettingsUpdate(update: Partial<LibrarySettingsUpdate> | null) {
  if (!update) return;
  if (update.library) {
    state.games = update.library.games || [];
    receiveArrivals(update.library);
    watchMissingCovers();
    state.stores = update.library.stores || [];
    state.playniteInstalled = Boolean(update.library.playnite_installed);
    state.playnitePath = update.library.playnite_path || null;
  }
  if (update.settings) {
    if (update.settings.global_profile) {
      state.globalProfile = Object.assign(state.globalProfile, update.settings.global_profile);
    }
    state.gameOverrides = update.settings.game_overrides || {};
    state.manualGames = update.settings.manual_games || [];
    state.hiddenGameIds = update.settings.hidden_game_ids || [];
    state.favoriteGameIds = update.settings.favorite_game_ids || [];
    state.watchedFolders = update.settings.watched_folders || [];
    applyEmulation(update.settings);
  }
  renderStage();
}

export async function setGameFavorite(game: Game, favorite: boolean, { silent = false } = {}) {
  if (!silent) claimFeedback();
  try {
    if (hasTauri) {
      const settings = await invokeBackend('set_game_favorite', { gameId: game.id, favorite });
      state.favoriteGameIds = settings!.favorite_game_ids || [];
    } else {
      state.favoriteGameIds = state.favoriteGameIds.filter((id) => id !== game.id);
      if (favorite) state.favoriteGameIds.push(game.id);
    }
  } catch (err) {
    showToast(String(err), true);
    return;
  }
  if (!silent) feedback(favorite ? 'favoriteOn' : 'favoriteOff');
  renderStage();
  if (favorite && !prefersReducedMotion()) {
    document.querySelectorAll<HTMLElement>('#btnGameFavorite .btn-fav-star, #gameHub .btn-fav-star').forEach((star) => {
      star.classList.remove('star-pop');
      void star.offsetWidth;
      star.classList.add('star-pop');
    });
  }
  if (state.settings.mode === 'game') renderSettings();
  sayDone(favorite ? t('library.favorite_added', { title: game.title }) : t('library.favorite_removed', { title: game.title }));
}

export async function hideGameFromVesper(game: Game) {
  if (!game) return;
  const undoHide = async () => {
    if (!hasTauri) {
      game.hidden = false;
      renderStage();
      showToast(t('library.unhidden_preview', { title: game.title }), false, { kind: 'success' });
      return;
    }
    try {
      const update = await invokeBackend('set_game_hidden', { gameId: game.id, hidden: false });
      applyLibrarySettingsUpdate(update);
      showToast(t('library.unhidden', { title: game.title }), false, { kind: 'success' });
    } catch (err) {
      showToast(String(err), true);
    }
  };
  if (!hasTauri) {
    game.hidden = true;
    closeSettings();
    renderStage();
    showToast(t('library.hidden_preview', { title: game.title }), false, { actionLabel: t('common.cancel'), onAction: undoHide });
    return;
  }
  try {
    const update = await invokeBackend('set_game_hidden', { gameId: game.id, hidden: true });
    applyLibrarySettingsUpdate(update);
    closeSettings();
    showToast(t('library.hidden_toast', { title: game.title }), false, {
      actionLabel: t('common.cancel'),
      onAction: undoHide
    });
  } catch (err) {
    showToast(String(err), true);
  }
}

export function openRemoveManualConfirm(game: Game) {
  openConfirmModal({
    title: t('library.remove_confirm_title', { title: game.title }),
    message: t('library.remove_confirm_message'),
    confirmLabel: t('library.remove_confirm_btn'),
    onConfirm: async () => {
      if (!hasTauri) {
        state.games = state.games.filter((g) => g.id !== game.id);
        closeSettings();
        renderStage();
        showToast(t('library.removed_preview', { title: game.title }), false, { kind: 'success' });
        return;
      }
      try {
        const update = await invokeBackend('remove_manual_game', { id: game.id });
        applyLibrarySettingsUpdate(update);
        closeSettings();
        showToast(t('library.removed_toast', { title: game.title }), false, { kind: 'success' });
      } catch (err) {
        showToast(String(err), true);
      }
    }
  });
}

// Les nouveautés trouvées en tâche de fond sont prêtes à être ajoutées d'un seul clic
export function openAddGame() {
  openLibraryModal(state.watchedCandidates.count ? 'folders' : 'form', null);
}

const emptyForm = () => ({ title: '', exePath: '', arguments: '', workingDir: '', coverPath: '' });

/** Un réglage facultatif est rempli : on le montre */
const hasExtras = () => {
  const f = state.libraryModal.form;
  return Boolean(f.arguments.trim() || f.workingDir.trim() || f.coverPath.trim());
};

function showWatchedCandidates() {
  const lm = state.libraryModal;
  const found = state.watchedCandidates;
  const known = lm.scanResult && lm.scanResult.allFolders
    ? new Set(lm.scanResult.candidates.map((c) => c.exe_path))
    : new Set();
  found.candidates.forEach((c) => {
    // Une case décochée par l'utilisateur le reste
    if (!known.has(c.exe_path)) lm.selectedCandidates[c.exe_path] = true;
  });
  lm.scanResult = {
    folder: '',
    allFolders: true,
    candidates: found.candidates.slice(),
    truncated: found.truncated
  };
}

export function applyWatchedCandidates(found: WatchedCandidates) {
  state.watchedCandidates = found;
  renderAddGameBadge();
  const lm = state.libraryModal;
  if (!lm.open || lm.scanningFolder) return;
  if (lm.tab === 'folders' && (lm.scanResult ? lm.scanResult.allFolders : found.count)) showWatchedCandidates();
  renderLibraryModal(); // le nombre de jeux trouvés se lit de tous les onglets
}

export function openLibraryModal(tab: string, editingManualId?: string | null) {
  const lm = state.libraryModal;
  lm.open = true;
  lm.editingId = editingManualId || null;
  lm.form = emptyForm();
  if (!lm.scanningFolder) {
    lm.scanResult = null;
    lm.selectedCandidates = {};
  }

  const existing = lm.editingId && state.manualGames.find((m) => m.id === lm.editingId);
  if (existing) {
    lm.form = {
      title: existing.title || '',
      exePath: existing.exe_path || '',
      arguments: existing.arguments || '',
      workingDir: existing.working_dir || '',
      coverPath: existing.cover_path || ''
    };
  }
  lm.moreOpen = hasExtras();

  showLibraryTab(tab || 'form');
  document.getElementById('libraryModal')!.classList.add('open');
}

function showLibraryTab(tab: string) {
  const lm = state.libraryModal;
  lm.tab = tab;
  if (tab !== 'form') leaveManualEdit();
  if (tab === 'folders' && !lm.scanResult && !lm.scanningFolder && state.watchedCandidates.count) showWatchedCandidates();
  renderLibraryModal();
  document.querySelector('#libraryModalBody .add-mid')!.scrollTop = 0;
  // « Tout réafficher » est en haut : on ne part pas dessus
  focusModalAction({ folders: 'add-selected', hidden: 'unhide-0' }[tab]);
}

/** Le choix part sur ce bouton, ou sur le premier s'il n'est pas là */
function focusModalAction(action?: string) {
  state.libraryModal.focusIndex = Math.max(0, getLibraryModalActionElements().findIndex((el) => el.dataset.modalAction === action));
  applyLibraryModalFocus();
}

// Quitter la modification d'un jeu ne doit pas laisser un formulaire d'ajout prérempli (doublon)
function leaveManualEdit() {
  const lm = state.libraryModal;
  if (!lm.editingId) return;
  lm.editingId = null;
  lm.form = emptyForm();
  lm.moreOpen = false;
}

export function closeLibraryModal() {
  state.libraryModal.open = false;
  document.getElementById('libraryModal')!.classList.remove('open');
}

const FORM_FIELDS = {
  title: 'manualTitleInput',
  exePath: 'manualExeInput',
  arguments: 'manualArgsInput',
  workingDir: 'manualWdInput'
} as const;
const formFields = () =>
  (Object.keys(FORM_FIELDS) as (keyof typeof FORM_FIELDS)[]).map((name) => ({ name, input: document.getElementById(FORM_FIELDS[name]) as HTMLInputElement | null }));

function syncLibraryFormFromDom() {
  if (state.libraryModal.tab !== 'form') return;
  for (const { name, input } of formFields()) if (input) state.libraryModal.form[name] = input.value;
}

export function getLibraryModalActionElements() {
  return Array.from(document.querySelectorAll<HTMLElement>('#libraryModalBody [data-modal-action]:not(:disabled)'));
}

export function applyLibraryModalFocus() {
  const lm = state.libraryModal;
  const els = getLibraryModalActionElements();
  if (!els.length) return;
  lm.focusIndex = Math.max(0, Math.min(els.length - 1, lm.focusIndex));
  const target = els[lm.focusIndex];
  document.querySelectorAll('#libraryModalBody .focused-row').forEach((el) => el !== target && el.classList.remove('focused-row'));
  target.classList.add('focused-row');
  if (typeof target.scrollIntoView === 'function') {
    target.scrollIntoView({ behavior: prefersReducedMotion() ? 'auto' : 'smooth', block: 'nearest' });
  }
}

/** Un champ touché : la manette reprendra à partir de lui */
export function focusModalField(input: HTMLInputElement) {
  const index = getLibraryModalActionElements().indexOf(input);
  if (index < 0) return;
  state.libraryModal.focusIndex = index;
  applyLibraryModalFocus();
}

const MODAL_TABS = ['form', 'folders', 'hidden'];

/** Les boutons ligne par ligne, comme à l'écran */
function modalRows() {
  const rows: { box: Element | null; els: HTMLElement[] }[] = [];
  for (const el of getLibraryModalActionElements()) {
    const box = el.closest('[data-modal-row]');
    const last = rows[rows.length - 1];
    if (box && last && last.box === box) last.els.push(el);
    else rows.push({ box, els: [el] });
  }
  return rows;
}

function moveInModal(direction: string) {
  const lm = state.libraryModal;
  const els = getLibraryModalActionElements();
  if (!els.length) return;
  const rows = modalRows();
  const row = Math.max(0, rows.findIndex((r) => r.els.includes(els[lm.focusIndex])));
  const { els: line } = rows[row];
  const col = Math.max(0, line.indexOf(els[lm.focusIndex]));
  let target: HTMLElement;
  if (direction === 'left' || direction === 'right') {
    target = line[Math.max(0, Math.min(line.length - 1, col + (direction === 'right' ? 1 : -1)))];
  } else {
    const to = loopStep(row, direction === 'down' ? 1 : -1, rows.length);
    const next = rows[to].els;
    if (to === row) return;
    // En bas, le bouton principal est le dernier. D'un dossier à l'autre, on garde la colonne
    const isFoot = (at: number) => rows[at].box?.classList.contains('add-foot');
    target = next[isFoot(to) ? next.length - 1 : !isFoot(row) && next.length === line.length ? col : 0];
  }
  lm.focusIndex = els.indexOf(target);
  applyLibraryModalFocus();
}

// Manette et clavier
export function libraryModalAction(action: string) {
  const lm = state.libraryModal;
  if (action === 'cancel') {
    closeLibraryModal();
  } else if (action === 'lb' || action === 'rb') {
    syncLibraryFormFromDom();
    const delta = action === 'rb' ? 1 : -1;
    showLibraryTab(MODAL_TABS[(MODAL_TABS.indexOf(lm.tab) + delta + MODAL_TABS.length) % MODAL_TABS.length]);
  } else if (['up', 'down', 'left', 'right'].includes(action)) {
    moveInModal(action);
  } else if (action === 'confirm') {
    const target = getLibraryModalActionElements()[lm.focusIndex];
    if (!target) return;
    if (target.tagName !== 'INPUT') target.click();
    else if (state.usingPad) openKeyboardFor(target as HTMLInputElement);
    else target.focus();
  }
}

const icon = (path: string) =>
  `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${path}</svg>`;
const ICONS = {
  plus: icon('<path d="M12 5v14M5 12h14"/>'),
  pad: icon('<path d="M7.5 7h9a5 5 0 0 1 4.9 4.1l.7 4a2.7 2.7 0 0 1-4.7 2.2L15.6 15H8.4l-1.8 2.3a2.7 2.7 0 0 1-4.7-2.2l.7-4A5 5 0 0 1 7.5 7Z"/><path d="M8.2 9.6v3M6.7 11.1h3M15.6 10.2h.01M17.4 12h.01"/>'),
  folder: icon('<path d="M3.5 7.2A2.2 2.2 0 0 1 5.7 5h3.5l2.1 2.4h7a2.2 2.2 0 0 1 2.2 2.2v7.2a2.2 2.2 0 0 1-2.2 2.2H5.7a2.2 2.2 0 0 1-2.2-2.2Z"/>'),
  hidden: icon('<path d="M3 12s3.3-5.8 9-5.8S21 12 21 12s-3.3 5.8-9 5.8S3 12 3 12Z"/><circle cx="12" cy="12" r="2.5"/><path d="M4.5 19.5l15-15"/>'),
  check: icon('<path d="M5 12.5l4.5 4.5L19 7.5"/>'),
  more: icon('<path d="M9 5l7 7-7 7"/>')
};

/** « D:\Jeux\Celeste\Celeste.exe » : le fichier et son dossier */
function splitPath(path: string) {
  const cut = Math.max(path.lastIndexOf('\\'), path.lastIndexOf('/'));
  return { name: path.slice(cut + 1) || path, folder: cut > 0 ? path.slice(0, cut) : '' };
}

const textHtml = (title: string, sub = '') =>
  `<span class="add-text"><b>${escapeHtml(title)}</b>${sub ? `<small>${escapeHtml(sub)}</small>` : ''}</span>`;

const buttonHtml = (action: string, label: string, attrs = '') =>
  `<button type="button" class="btn-secondary btn-compact" data-modal-action="${action}" ${attrs}>${escapeHtml(label)}</button>`;

const emptyHtml = (drawing: string, title: string, note: string, button = '') =>
  `<div class="add-empty"><span class="add-tile">${drawing}</span><h3>${escapeHtml(title)}</h3><p>${escapeHtml(note)}</p>${button}</div>`;

function fieldHtml(name: keyof typeof FORM_FIELDS, label: string, placeholder: string, mono = true) {
  const id = FORM_FIELDS[name];
  return `
    <div class="add-field">
      <label class="add-label" for="${id}">${escapeHtml(label)}</label>
      <input type="text" id="${id}" data-modal-action="type-${name}" class="form-input ${mono ? 'mono' : ''}" placeholder="${escapeHtml(placeholder)}" value="${escapeHtml(state.libraryModal.form[name])}" />
    </div>`;
}

type ModalPart = { body: string; main?: string };

function formTabHtml(): ModalPart {
  const { form: f, moreOpen, editingId } = state.libraryModal;
  const path = f.exePath.trim();
  const { name, folder } = splitPath(path);
  let body = `
    <button type="button" class="add-pick" id="btnPickGameFile" data-modal-action="pick-exe">
      <span class="add-tile">${path ? ICONS.pad : ICONS.plus}</span>
      ${path ? textHtml(name, folder) : textHtml(t('library.form.pick'), t('library.form.pick_note'))}
      ${path ? `<span class="add-change">${escapeHtml(t('library.form.change'))}</span>` : ''}
    </button>`;
  // Un chemin tapé à la main demande aussi un nom
  if (path || f.title.trim() || moreOpen) body += fieldHtml('title', t('library.form.title_label'), t('library.form.title_placeholder'), false);
  body += `
    <button type="button" class="add-more" id="btnMoreOptions" data-modal-action="more" aria-expanded="${moreOpen}">
      ${ICONS.more}<span>${escapeHtml(t('library.form.more'))}</span><small>${escapeHtml(t('library.form.more_note'))}</small>
    </button>`;
  if (moreOpen) {
    body += `
      <div class="add-extras">
        ${fieldHtml('exePath', t('library.form.exe_label'), t('library.form.exe_placeholder'))}
        ${fieldHtml('arguments', t('library.form.args_label'), t('library.form.args_placeholder'))}
        ${fieldHtml('workingDir', t('library.form.wd_label'), t('library.form.wd_placeholder'))}
        <div class="add-field">
          <span class="add-label">${escapeHtml(t('library.form.cover_label'))}</span>
          <div class="add-cover" data-modal-row>
            ${textHtml(f.coverPath ? splitPath(f.coverPath).name : t('library.form.cover_auto'))}
            ${buttonHtml('pick-cover', t('library.form.pick_cover'), 'id="btnPickCoverFile"')}
            ${f.coverPath ? buttonHtml('clear-cover', t('library.form.clear'), 'id="btnClearCoverFile"') : ''}
          </div>
        </div>
      </div>`;
  }
  return {
    body,
    main: `<button type="button" class="btn-play" id="btnSubmitManualForm" data-modal-action="submit" ${path ? '' : 'disabled'}>${escapeHtml(editingId ? t('common.save') : t('library.form.add_btn'))}</button>`
  };
}

function foldersTabHtml(): ModalPart {
  const lm = state.libraryModal;
  const found = lm.scanResult ? lm.scanResult.candidates : [];
  const busy = lm.scanningFolder ? 'disabled' : '';
  if (!state.watchedFolders.length && !found.length && !busy) {
    return {
      body: emptyHtml(
        ICONS.folder,
        t('library.folders.empty_title'),
        t('library.folders.empty_note'),
        `<button type="button" class="btn-play" id="btnPickWatchedFolder" data-modal-action="pick-folder">${escapeHtml(t('library.folders.empty_btn'))}</button>`
      )
    };
  }

  const chosen = found.filter((c) => lm.selectedCandidates[c.exe_path]).length;
  let body = '';
  if (busy) {
    body += `<p class="add-note" role="status">${escapeHtml(t('library.folders.scanning'))}</p>`;
  } else if (!found.length) {
    body += `<p class="add-note">${escapeHtml(t('library.folders.nothing_new'))}</p>`;
  } else {
    body += `
      <div class="add-section">
        <h3>${escapeHtml(tCount(found.length, 'library.folders.found_one', 'library.folders.found_many'))}</h3>
        <button type="button" class="add-link" data-modal-action="tick-all">${escapeHtml(chosen === found.length ? t('library.folders.untick_all') : t('library.folders.tick_all'))}</button>
      </div>
      ${lm.scanResult!.truncated ? `<p class="add-note">${escapeHtml(t('library.folders.truncated'))}</p>` : ''}
      <div class="add-list">
        ${found
          .map(
            (c, idx) => `
          <button type="button" class="add-row" data-modal-action="cand-${idx}" role="checkbox" aria-checked="${Boolean(lm.selectedCandidates[c.exe_path])}" title="${escapeHtml(c.exe_path)}">
            <span class="add-check">${ICONS.check}</span>
            ${textHtml(c.title, splitPath(c.exe_path).folder)}
            <span class="add-size">${escapeHtml(formatBytes(c.size_bytes))}</span>
          </button>`
          )
          .join('')}
      </div>`;
  }

  body += `
    <div class="add-section">
      <h3>${escapeHtml(t('library.folders.saved_title'))}</h3>
      ${buttonHtml('pick-folder', t('library.folders.pick_btn'), `id="btnPickWatchedFolder" ${busy}`)}
    </div>
    <div class="add-list">
      ${state.watchedFolders
        .map(
          (folder, idx) => `
        <div class="add-row" data-modal-row>
          ${textHtml(folder)}
          ${buttonHtml(`scan-folder-${idx}`, lm.scanningFolder === folder ? t('library.folders.scanning_short') : t('library.folders.scan_btn'), busy)}
          ${buttonHtml(`remove-folder-${idx}`, t('library.folders.remove_btn'), busy)}
        </div>`
        )
        .join('')}
    </div>`;

  return {
    body,
    main: found.length && !busy
      ? `<button type="button" class="btn-play" id="btnAddSelectedCandidates" data-modal-action="add-selected" ${chosen ? '' : 'disabled'}>${escapeHtml(chosen ? tCount(chosen, 'library.folders.add_one', 'library.folders.add_many') : t('library.form.add_btn'))}</button>`
      : ''
  };
}

function hiddenTabHtml(): ModalPart {
  const hidden = getHiddenGames();
  if (!hidden.length) return { body: emptyHtml(ICONS.hidden, t('library.hidden.empty_title'), t('library.hidden.empty_note')) };
  return {
    body: `
      <div class="add-section">
        <p class="add-note">${escapeHtml(t('library.hidden.note'))}</p>
        ${hidden.length > 1 ? `<button type="button" class="add-link" data-modal-action="unhide-all">${escapeHtml(t('library.hidden.unhide_all'))}</button>` : ''}
      </div>
      <div class="add-list">
        ${hidden
          .map(
            (g, idx) => `
          <div class="add-row">
            ${textHtml(g.title, g.store_name)}
            ${buttonHtml(`unhide-${idx}`, t('library.hidden.unhide_btn'), `data-unhide-id="${escapeHtml(g.id)}"`)}
          </div>`
          )
          .join('')}
      </div>`
  };
}

export function renderLibraryModal() {
  const body = document.getElementById('libraryModalBody')!;
  const lm = state.libraryModal;
  const focused = getLibraryModalActionElements()[lm.focusIndex]?.dataset.modalAction;
  const found = lm.scanResult ? lm.scanResult.candidates.length : state.watchedCandidates.count;
  const { body: content, main = '' } = { form: formTabHtml, folders: foldersTabHtml, hidden: hiddenTabHtml }[lm.tab as 'form' | 'folders' | 'hidden']();
  const tab = (id: string, label: string, count = 0) =>
    `<button type="button" class="modal-tab ${lm.tab === id ? 'active' : ''}" role="tab" aria-selected="${lm.tab === id}" data-lib-tab="${id}">${escapeHtml(label)}${count ? `<span class="add-count">${count}</span>` : ''}</button>`;

  // Redessiné en place : ni la saisie, ni le défilement, ni le choix ne bougent
  patchHtml(
    body,
    `<div class="add-head">
      <h2 class="add-title">${escapeHtml(lm.editingId ? t('library.modal.title_edit') : t('library.modal.title_add'))}</h2>
      <div class="add-tabs" role="tablist">
        <span class="pad-glyph" data-pad-btn="lb"></span>
        ${tab('form', lm.editingId ? t('library.tab.edit_game') : t('library.tab.add_game'))}
        ${tab('folders', t('library.tab.folders'), found)}
        ${tab('hidden', t('library.tab.hidden'))}
        <span class="pad-glyph" data-pad-btn="rb"></span>
      </div>
    </div>
    <div class="add-mid">${content}</div>
    <div class="add-foot" data-modal-row>
      <button type="button" class="add-link" id="btnCloseLibModal" data-modal-action="close"><span class="pad-glyph" data-pad-btn="cancel"></span>${escapeHtml(t('common.close'))}</button>
      ${main}
    </div>`,
    'focused-row'
  );
  // Un champ déjà modifié n'écoute plus son attribut `value`
  if (lm.tab === 'form') for (const { name, input } of formFields()) if (input && input.value !== lm.form[name]) input.value = lm.form[name];

  body.onclick = onLibraryModalClick;
  body.oninput = () => {
    syncLibraryFormFromDom();
    renderLibraryModal();
  };
  refreshGlyphs();

  const again = getLibraryModalActionElements().findIndex((el) => el.dataset.modalAction === focused);
  if (again >= 0) lm.focusIndex = again;
  applyLibraryModalFocus();
}

function onLibraryModalClick(e: MouseEvent) {
  const button = (e.target as Element).closest<HTMLElement>('button');
  if (!button) return;
  const tab = button.dataset.libTab;
  if (tab) {
    syncLibraryFormFromDom();
    showLibraryTab(tab);
    return;
  }
  const action = button.dataset.modalAction;
  if (!action) return;
  state.libraryModal.focusIndex = getLibraryModalActionElements().indexOf(button);
  syncLibraryFormFromDom();
  const [, name, index] = action.match(/^(.*?)(?:-(\d+))?$/)!;
  const run = MODAL_ACTIONS[name];
  if (run) Promise.resolve(run(Number(index))).catch((err) => showToast(String(err), true));
}

/** Ce que fait chaque bouton. Une erreur de Windows s'affiche, voir onLibraryModalClick */
const MODAL_ACTIONS: Record<string, (index: number) => unknown> = {
  close: closeLibraryModal,
  more: () => {
    state.libraryModal.moreOpen = !state.libraryModal.moreOpen;
    renderLibraryModal();
  },
  'pick-exe': pickGameFile,
  'pick-cover': pickCover,
  'clear-cover': () => {
    state.libraryModal.form.coverPath = '';
    renderLibraryModal();
    focusModalAction('pick-cover');
  },
  submit: submitManualGame,
  'pick-folder': pickWatchedFolder,
  'scan-folder': (index) => scanFolder(state.watchedFolders[index], `scan-folder-${index}`),
  'remove-folder': removeWatchedFolder,
  'tick-all': () => {
    const lm = state.libraryModal;
    const found = lm.scanResult ? lm.scanResult.candidates : [];
    const on = found.some((c) => !lm.selectedCandidates[c.exe_path]);
    lm.selectedCandidates = Object.fromEntries(found.map((c) => [c.exe_path, on]));
    renderLibraryModal();
  },
  cand: (index) => {
    const lm = state.libraryModal;
    const cand = lm.scanResult && lm.scanResult.candidates[index];
    if (!cand) return;
    lm.selectedCandidates[cand.exe_path] = !lm.selectedCandidates[cand.exe_path];
    renderLibraryModal();
  },
  'add-selected': addSelectedCandidates,
  'unhide-all': async () => {
    if (!hasTauri) return;
    applyLibrarySettingsUpdate(await invokeBackend('unhide_all_games'));
    renderLibraryModal();
    showToast(t('library.toast.all_unhidden'), false, { kind: 'success' });
  },
  unhide: async (index) => {
    const game = getHiddenGames()[index];
    if (!game || !hasTauri) return;
    applyLibrarySettingsUpdate(await invokeBackend('set_game_hidden', { gameId: game.id, hidden: false }));
    renderLibraryModal();
    showToast(t('library.toast.game_unhidden'), false, { kind: 'success' });
  }
};

async function pickGameFile() {
  const lm = state.libraryModal;
  if (!hasTauri) {
    showToast(t('library.toast.picker_windows_only'));
    return;
  }
  const picked = await invokeBackend('pick_game_file');
  if (!picked) return;
  const f = lm.form;
  f.exePath = picked.path || '';
  if (!f.title.trim()) f.title = picked.suggested_title || '';
  if (!f.arguments.trim()) f.arguments = picked.suggested_arguments || '';
  if (!f.workingDir.trim()) f.workingDir = picked.suggested_working_dir || '';
  lm.moreOpen = lm.moreOpen || hasExtras();
  renderLibraryModal();
  focusModalAction('submit'); // tout est rempli : un appui suffit
}

async function pickCover() {
  if (!hasTauri) {
    showToast(t('library.toast.picker_windows_only'));
    return;
  }
  const path = await invokeBackend('pick_cover_image');
  if (!path) return;
  state.libraryModal.form.coverPath = path;
  renderLibraryModal();
}

async function submitManualGame() {
  const lm = state.libraryModal;
  const input = {
    title: lm.form.title.trim(),
    exe_path: lm.form.exePath.trim(),
    arguments: lm.form.arguments.trim() || null,
    working_dir: lm.form.workingDir.trim() || null,
    cover_path: lm.form.coverPath.trim() || null,
    install_dir: null
  };
  if (!hasTauri) {
    showToast(t('library.toast.add_windows_only'));
    return;
  }
  const wasEdit = Boolean(lm.editingId);
  const update = lm.editingId
    ? await invokeBackend('update_manual_game', { id: lm.editingId, input })
    : await invokeBackend('add_manual_game', { input });
  applyLibrarySettingsUpdate(update);
  closeLibraryModal();
  if (!wasEdit) {
    state.screen = 'library';
    state.activeFilter = 'manual';
    state.selectedIndex = 0;
    renderStage();
  }
  showToast(
    wasEdit ? t('library.toast.game_updated', { title: input.title }) : t('library.toast.game_added', { title: input.title }),
    false,
    { kind: 'success' }
  );
}

// Les jeux recompilés des dossiers surveillés entrent seuls dans la bibliothèque
async function renewLibrary() {
  const library = await invokeBackend('look_for_games').catch(() => null);
  if (library) applyLibrarySettingsUpdate({ library });
}

/** `from` : le bouton qui l'a demandé. Le choix y revient si rien n'est trouvé */
async function scanFolder(folder: string | undefined, from: string, isNew = false) {
  const lm = state.libraryModal;
  if (!hasTauri || !folder) return;
  lm.scanningFolder = folder;
  renderLibraryModal();
  try {
    if (isNew) await renewLibrary();
    const result = await invokeBackend('scan_watched_folder', { folder });
    lm.scanResult = result;
    lm.selectedCandidates = Object.fromEntries(result!.candidates.map((c) => [c.exe_path, true]));
    if (!result!.candidates.length) showToast(t('library.toast.no_new_games'));
  } finally {
    lm.scanningFolder = null;
    renderLibraryModal();
    if (lm.open && lm.tab === 'folders') {
      const found = lm.scanResult && lm.scanResult.candidates.length;
      if (found) document.querySelector('#libraryModalBody .add-mid')!.scrollTop = 0;
      focusModalAction(found ? 'add-selected' : from);
    }
  }
}

async function pickWatchedFolder() {
  if (!hasTauri) {
    showToast(t('library.toast.scan_windows_only'));
    return;
  }
  const folder = await invokeBackend('pick_watched_folder');
  if (!folder) return;
  const settings = await invokeBackend('add_watched_folder', { folder });
  if (settings) state.watchedFolders = settings.watched_folders || [];
  await scanFolder(folder, 'pick-folder', true);
}

async function removeWatchedFolder(index: number) {
  const lm = state.libraryModal;
  const folder = state.watchedFolders[index];
  if (!folder || !hasTauri) return;
  const settings = await invokeBackend('remove_watched_folder', { folder });
  state.watchedFolders = (settings && settings.watched_folders) || [];
  if (lm.scanResult && lm.scanResult.folder === folder) {
    lm.scanResult = null;
    lm.selectedCandidates = {};
  }
  renderLibraryModal();
  showToast(t('library.toast.folder_removed'), false, { kind: 'success' });
  await renewLibrary();
}

async function addSelectedCandidates() {
  const lm = state.libraryModal;
  const chosen = lm.scanResult ? lm.scanResult.candidates.filter((c) => lm.selectedCandidates[c.exe_path]) : [];
  if (!chosen.length || !hasTauri) return;
  const inputs = chosen.map((c) => ({
    title: c.title,
    exe_path: c.exe_path,
    arguments: null,
    working_dir: null,
    cover_path: null,
    install_dir: c.install_dir || null
  }));
  applyLibrarySettingsUpdate(await invokeBackend('add_manual_games_batch', { inputs }));
  const added = new Set(chosen.map((c) => c.exe_path));
  if (lm.scanResult) lm.scanResult.candidates = lm.scanResult.candidates.filter((c) => !added.has(c.exe_path));
  lm.selectedCandidates = {};
  renderLibraryModal();
  showToast(tCount(chosen.length, 'library.toast.batch_added_one', 'library.toast.batch_added_many'), false, { kind: 'success' });
}
