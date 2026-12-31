/* Ajout, modification et masquage des jeux, dossiers surveillés */
import { keepInPage } from './page-store.js';
import { applyBootstrap } from './app.js';
import { receiveArrivals } from './arrivals.js';
import { invokeBackend } from './backend.js';
import { openConfirmModal } from './confirm.js';
import { openKeyboardFor, padHintsHtml } from './controller-help.js';
import { applyEmulation } from './emulation.js';
import { claimFeedback, feedback, refreshGlyphs, sayDone, showToast } from './feedback.js';
import { escapeHtml, formatSizeMb, normalizeText } from './format.js';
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
    folder: t('library.all_watched_folders'),
    allFolders: true,
    candidates: found.candidates.slice(),
    truncated: found.truncated
  };
}

export function applyWatchedCandidates(found: WatchedCandidates) {
  state.watchedCandidates = found;
  renderAddGameBadge();
  const lm = state.libraryModal;
  if (!lm.open || lm.tab !== 'folders' || lm.scanningFolder) return;
  if (lm.scanResult ? lm.scanResult.allFolders : found.count) {
    // La liste change de longueur : le même bouton garde le focus
    const actionAt = (el: Element) => el && el.getAttribute('data-modal-action');
    const focused = actionAt(getLibraryModalActionElements()[lm.focusIndex]);
    showWatchedCandidates();
    renderLibraryModal();
    const idx = getLibraryModalActionElements().findIndex((el) => actionAt(el) === focused);
    if (idx >= 0) {
      lm.focusIndex = idx;
      applyLibraryModalFocus();
    }
  }
}

export function openLibraryModal(tab: string, editingManualId?: string | null) {
  const lm = state.libraryModal;
  lm.open = true;
  lm.tab = tab || 'form';
  lm.editingId = editingManualId || null;
  lm.focusIndex = 0;

  if (lm.editingId) {
    const existing = state.manualGames.find((m) => m.id === lm.editingId);
    if (existing) {
      lm.form = {
        title: existing.title || '',
        exePath: existing.exe_path || '',
        arguments: existing.arguments || '',
        workingDir: existing.working_dir || '',
        coverPath: existing.cover_path || ''
      };
    }
  } else if (lm.tab === 'form') {
    lm.form = {
      title: '',
      exePath: '',
      arguments: '',
      workingDir: '',
      coverPath: ''
    };
  } else if (lm.tab === 'folders' && state.watchedCandidates.count) {
    lm.scanResult = null;
    lm.selectedCandidates = {};
    showWatchedCandidates();
  }

  renderLibraryModal();
  document.getElementById('libraryModal')!.classList.add('open');
  if (lm.scanResult && lm.scanResult.allFolders) {
    lm.focusIndex = Math.max(
      0,
      getLibraryModalActionElements().findIndex((el) => el.id === 'btnAddSelectedCandidates')
    );
    applyLibraryModalFocus();
  }
}

// Quitter la modification d'un jeu ne doit pas laisser un formulaire d'ajout prérempli (doublon)
export function leaveManualEdit() {
  const lm = state.libraryModal;
  if (!lm.editingId) return;
  lm.editingId = null;
  lm.form = { title: '', exePath: '', arguments: '', workingDir: '', coverPath: '' };
}

export function closeLibraryModal() {
  state.libraryModal.open = false;
  document.getElementById('libraryModal')!.classList.remove('open');
}

export function syncLibraryFormFromDom() {
  const f = state.libraryModal.form;
  const elTitle = (document.getElementById('manualTitleInput') as HTMLInputElement | null);
  const elExe = (document.getElementById('manualExeInput') as HTMLInputElement | null);
  const elArgs = (document.getElementById('manualArgsInput') as HTMLInputElement | null);
  const elWd = (document.getElementById('manualWdInput') as HTMLInputElement | null);
  const elCover = (document.getElementById('manualCoverInput') as HTMLInputElement | null);
  if (elTitle) f.title = elTitle.value;
  if (elExe) f.exePath = elExe.value;
  if (elArgs) f.arguments = elArgs.value;
  if (elWd) f.workingDir = elWd.value;
  if (elCover) f.coverPath = elCover.value;
}

export function getLibraryModalActionElements() {
  return Array.from(document.querySelectorAll<HTMLElement>('#libraryModalBody [data-modal-action]'));
}

export function applyLibraryModalFocus() {
  const els = getLibraryModalActionElements();
  if (!els.length) return;
  if (state.libraryModal.focusIndex >= els.length) {
    state.libraryModal.focusIndex = els.length - 1;
  }
  if (state.libraryModal.focusIndex < 0) {
    state.libraryModal.focusIndex = 0;
  }
  els.forEach((el, idx) => {
    el.classList.toggle('focused-row', idx === state.libraryModal.focusIndex);
  });
  const target = els[state.libraryModal.focusIndex];
  if (target && typeof target.scrollIntoView === 'function') {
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

// Manette et clavier
export function libraryModalAction(action: string) {
  const lm = state.libraryModal;
  if (action === 'cancel') {
    closeLibraryModal();
  } else if (action === 'lb' || action === 'rb') {
    if (lm.tab === 'form') syncLibraryFormFromDom();
    const delta = action === 'rb' ? 1 : -1;
    lm.tab = MODAL_TABS[(MODAL_TABS.indexOf(lm.tab) + delta + MODAL_TABS.length) % MODAL_TABS.length];
    if (lm.tab !== 'form') leaveManualEdit();
    lm.focusIndex = 0;
    renderLibraryModal();
  } else if (['up', 'down', 'left', 'right'].includes(action)) {
    const count = getLibraryModalActionElements().length;
    if (!count) return;
    const delta = action === 'down' || action === 'right' ? 1 : -1;
    lm.focusIndex = loopStep(lm.focusIndex, delta, count);
    applyLibraryModalFocus();
  } else if (action === 'confirm') {
    const target = getLibraryModalActionElements()[lm.focusIndex];
    if (!target || (target as HTMLButtonElement).disabled) return;
    if (target.tagName !== 'INPUT') target.click();
    else if (state.usingPad) openKeyboardFor(target as HTMLInputElement);
    else target.focus();
  }
}

export function renderLibraryModal() {
  const body = document.getElementById('libraryModalBody');
  const lm = state.libraryModal;
  const hiddenGames = getHiddenGames();
  const isEditing = Boolean(lm.editingId);

  let html = `
    <div class="modal-header">
      <div>
        <h2 class="setup-title" style="margin-top: 0;">${escapeHtml(isEditing ? t('library.modal.title_edit') : t('library.modal.title_add'))}</h2>
        <p class="setup-sub">${escapeHtml(t('library.modal.subtitle'))}</p>
      </div>
      <button type="button" class="btn-secondary btn-compact" id="btnCloseLibModalTop">${escapeHtml(t('common.close'))}</button>
    </div>
    <div class="modal-tabs" role="tablist">
      <button type="button" class="modal-tab ${lm.tab === 'form' ? 'active' : ''}" data-lib-tab="form">${escapeHtml(isEditing ? t('library.tab.edit_game') : t('library.tab.add_game'))}</button>
      <button type="button" class="modal-tab ${lm.tab === 'folders' ? 'active' : ''}" data-lib-tab="folders">${escapeHtml(t('library.tab.folders', { count: state.watchedFolders.length }))}</button>
      <button type="button" class="modal-tab ${lm.tab === 'hidden' ? 'active' : ''}" data-lib-tab="hidden">${escapeHtml(t('library.tab.hidden', { count: hiddenGames.length }))}</button>
    </div>
  `;

  if (lm.tab === 'form') {
    const f = lm.form;
    html += `
      <div class="modal-form">
        <div class="form-field">
          <label class="form-label" for="manualExeInput">${escapeHtml(t('library.form.exe_label'))}</label>
          <div class="form-row">
            <input type="text" id="manualExeInput" data-modal-action="type-exe" class="form-input mono" placeholder="${escapeHtml(t('library.form.exe_placeholder'))}" value="${escapeHtml(f.exePath)}" />
            <button type="button" class="btn-secondary btn-compact" id="btnPickGameFile" data-modal-action="pick-exe">${escapeHtml(t('library.form.browse'))}</button>
          </div>
        </div>

        <div class="form-field">
          <label class="form-label" for="manualTitleInput">${escapeHtml(t('library.form.title_label'))}</label>
          <input type="text" id="manualTitleInput" data-modal-action="type-title" class="form-input" placeholder="${escapeHtml(t('library.form.title_placeholder'))}" value="${escapeHtml(f.title)}" />
        </div>

        <div class="form-field">
          <label class="form-label" for="manualArgsInput">${escapeHtml(t('library.form.args_label'))}</label>
          <input type="text" id="manualArgsInput" data-modal-action="type-args" class="form-input mono" placeholder="${escapeHtml(t('library.form.args_placeholder'))}" value="${escapeHtml(f.arguments)}" />
        </div>

        <div class="form-field">
          <label class="form-label" for="manualWdInput">${escapeHtml(t('library.form.wd_label'))}</label>
          <input type="text" id="manualWdInput" data-modal-action="type-wd" class="form-input mono" placeholder="${escapeHtml(t('library.form.wd_placeholder'))}" value="${escapeHtml(f.workingDir)}" />
        </div>

        <div class="form-field">
          <label class="form-label" for="manualCoverInput">${escapeHtml(t('library.form.cover_label'))}</label>
          <div class="form-row">
            <input type="text" id="manualCoverInput" data-modal-action="type-cover" class="form-input mono" placeholder="${escapeHtml(t('library.form.cover_placeholder'))}" value="${escapeHtml(f.coverPath)}" />
            <button type="button" class="btn-secondary btn-compact" id="btnPickCoverFile" data-modal-action="pick-cover">${escapeHtml(t('library.form.pick_cover'))}</button>
            ${f.coverPath ? `<button type="button" class="btn-secondary btn-compact" id="btnClearCoverFile" data-modal-action="clear-cover">${escapeHtml(t('library.form.clear'))}</button>` : ''}
          </div>
        </div>
      </div>
      <div class="modal-footer">
        ${padHintsHtml([['lb rb', t('library.hint.tabs')], ['confirm', t('settings.choose')], ['cancel', t('common.close')]])}
        <div class="modal-footer-actions">
          <button type="button" class="btn-secondary btn-compact" id="btnCancelManualForm" data-modal-action="cancel">${escapeHtml(t('common.cancel'))}</button>
          <button type="button" class="btn-play btn-compact" id="btnSubmitManualForm" data-modal-action="submit">
            ${escapeHtml(isEditing ? t('common.save') : t('library.form.add_btn'))}
          </button>
        </div>
      </div>
    `;
  } else if (lm.tab === 'folders') {
    const scan = lm.scanResult;
    const selectedCount = scan
      ? scan.candidates.filter((c) => Boolean(lm.selectedCandidates[c.exe_path])).length
      : 0;
    const foldersNoteHtml = escapeHtml(t('library.folders.note', { example: '__EX__' })).replace(
      '__EX__',
      `<span class="mono">${escapeHtml(t('library.folders.example_path'))}</span>`
    );

    html += `
      <div class="modal-section-head">
        <p class="modal-note">${foldersNoteHtml}</p>
        <button type="button" class="btn-secondary btn-compact" id="btnPickWatchedFolder" data-modal-action="pick-folder" ${lm.scanningFolder ? 'disabled' : ''}>
          ${escapeHtml(lm.scanningFolder ? t('library.folders.scanning') : t('library.folders.pick_btn'))}
        </button>
      </div>
    `;

    if (state.watchedFolders.length) {
      html += `<div class="setting-group-title" style="padding: 0; margin-top: 1rem;">${escapeHtml(t('library.folders.saved_title'))}</div><div class="modal-list">`;
      state.watchedFolders.forEach((folder, idx) => {
        const isScanning = lm.scanningFolder === folder;
        html += `
          <div class="modal-list-item">
            <div class="modal-item-main">
              <div class="modal-item-title mono">${escapeHtml(folder)}</div>
            </div>
            <div class="modal-item-actions">
              <button type="button" class="btn-secondary btn-compact" data-scan-folder-idx="${idx}" data-modal-action="scan-folder-${idx}" ${lm.scanningFolder ? 'disabled' : ''}>
                ${escapeHtml(isScanning ? t('library.folders.scanning_short') : t('library.folders.scan_btn'))}
              </button>
              <button type="button" class="btn-secondary btn-compact" data-remove-folder-idx="${idx}" data-modal-action="remove-folder-${idx}" ${lm.scanningFolder ? 'disabled' : ''}>
                ${escapeHtml(t('library.folders.remove_btn'))}
              </button>
            </div>
          </div>
        `;
      });
      html += `</div>`;
    } else {
      html += `<p class="modal-note" style="margin-top: 0.9rem;">${escapeHtml(t('library.folders.empty'))}</p>`;
    }

    if (scan) {
      html += `
        <div class="modal-section-head" style="margin-top: 1.2rem;">
          <div>
            <div class="setting-group-title" style="padding: 0; margin: 0;">${escapeHtml(t('library.folders.candidates_title'))} — <span class="mono">${escapeHtml(scan.folder)}</span></div>
            ${scan.truncated ? `<p class="modal-note">${escapeHtml(t('library.folders.truncated'))}</p>` : ''}
          </div>
          ${scan.candidates.length ? `
            <div class="modal-item-actions">
              <button type="button" class="btn-secondary btn-compact" id="btnTickAllCandidates" data-modal-action="tick-all">${escapeHtml(t('library.folders.tick_all'))}</button>
              <button type="button" class="btn-secondary btn-compact" id="btnUntickAllCandidates" data-modal-action="untick-all">${escapeHtml(t('library.folders.untick_all'))}</button>
            </div>
          ` : ''}
        </div>
      `;

      if (!scan.candidates.length) {
        html += `<p class="modal-note" style="margin-top: 0.65rem;">${escapeHtml(t('library.folders.no_candidates'))}</p>`;
      } else {
        html += `<div class="modal-list">`;
        scan.candidates.forEach((c, idx) => {
          const checked = Boolean(lm.selectedCandidates[c.exe_path]);
          html += `
            <button type="button" class="candidate-row" data-cand-idx="${idx}" data-modal-action="cand-${idx}" role="checkbox" aria-checked="${checked}">
              <span class="candidate-check ${checked ? 'checked' : ''}">${checked ? '✓' : ''}</span>
              <div class="modal-item-main">
                <div class="modal-item-title">${escapeHtml(c.title)}</div>
                <div class="modal-item-sub mono">${escapeHtml(c.exe_path)} · ${escapeHtml(formatSizeMb(c.size_bytes))}</div>
              </div>
            </button>
          `;
        });
        html += `</div>`;
      }
    }

    html += `
      <div class="modal-footer">
        ${padHintsHtml([['lb rb', t('library.hint.tabs')], ['confirm', t('library.hint.validate')], ['cancel', t('common.close')]])}
        <div class="modal-footer-actions">
          <button type="button" class="btn-secondary btn-compact" id="btnCloseFoldersFooter" data-modal-action="close-folders">${escapeHtml(t('common.close'))}</button>
          ${scan && scan.candidates.length ? `
            <button type="button" class="btn-play" style="height: 2.45rem; padding: 0 1.2rem; font-size: 0.86rem;" id="btnAddSelectedCandidates" data-modal-action="add-selected" ${selectedCount === 0 ? 'disabled' : ''}>
              ${escapeHtml(t('library.folders.add_selected', { count: selectedCount }))}
            </button>
          ` : ''}
        </div>
      </div>
    `;
  } else if (lm.tab === 'hidden') {
    html += `
      <div class="modal-section-head">
        <p class="modal-note">${escapeHtml(t('library.hidden.note'))}</p>
        ${hiddenGames.length > 1 ? `<button type="button" class="btn-secondary btn-compact" id="btnUnhideAll" data-modal-action="unhide-all">${escapeHtml(t('library.hidden.unhide_all'))}</button>` : ''}
      </div>
    `;

    if (!hiddenGames.length) {
      html += `<p class="modal-note" style="margin-top: 1rem;">${escapeHtml(t('library.hidden.empty'))}</p>`;
    } else {
      html += `<div class="modal-list">`;
      hiddenGames.forEach((g, idx) => {
        html += `
          <div class="modal-list-item">
            <div class="modal-item-main">
              <div class="modal-item-title">${escapeHtml(g.title)}</div>
              <div class="modal-item-sub">${escapeHtml(g.store_name)}</div>
            </div>
            <div class="modal-item-actions">
              <button type="button" class="btn-secondary btn-compact" data-unhide-id="${escapeHtml(g.id)}" data-modal-action="unhide-${idx}">${escapeHtml(t('library.hidden.unhide_btn'))}</button>
            </div>
          </div>
        `;
      });
      html += `</div>`;
    }

    html += `
      <div class="modal-footer">
        ${padHintsHtml([['lb rb', t('library.hint.tabs')], ['confirm', t('library.hint.validate')], ['cancel', t('common.close')]])}
        <button type="button" class="btn-secondary btn-compact" id="btnCloseHiddenFooter" data-modal-action="close-hidden">${escapeHtml(t('common.close'))}</button>
      </div>
    `;
  }

  body!.innerHTML = html;

  refreshGlyphs();

  const btnTopClose = (document.getElementById('btnCloseLibModalTop') as HTMLButtonElement | null);
  if (btnTopClose) btnTopClose.onclick = closeLibraryModal;

  body!.querySelectorAll<HTMLElement>('[data-lib-tab]').forEach((tabBtn) => {
    tabBtn.onclick = () => {
      if (lm.tab === 'form') syncLibraryFormFromDom();
      lm.tab = tabBtn.getAttribute('data-lib-tab')!;
      if (lm.tab !== 'form') leaveManualEdit();
      lm.focusIndex = 0;
      renderLibraryModal();
    };
  });

  if (lm.tab === 'form') {
    const btnPickExe = (document.getElementById('btnPickGameFile') as HTMLButtonElement | null);
    if (btnPickExe) {
      btnPickExe.onclick = async () => {
        syncLibraryFormFromDom();
        if (!hasTauri) {
          showToast(t('library.toast.picker_windows_only'));
          return;
        }
        try {
          const picked = await invokeBackend('pick_game_file');
          if (picked) {
            lm.form.exePath = picked.path || '';
            if (!lm.form.title.trim() && picked.suggested_title) {
              lm.form.title = picked.suggested_title;
            }
            if (!lm.form.arguments.trim() && picked.suggested_arguments) {
              lm.form.arguments = picked.suggested_arguments;
            }
            if (!lm.form.workingDir.trim() && picked.suggested_working_dir) {
              lm.form.workingDir = picked.suggested_working_dir;
            }
            renderLibraryModal();
          }
        } catch (err) {
          showToast(String(err), true);
        }
      };
    }

    const btnPickCover = (document.getElementById('btnPickCoverFile') as HTMLButtonElement | null);
    if (btnPickCover) {
      btnPickCover.onclick = async () => {
        syncLibraryFormFromDom();
        if (!hasTauri) {
          showToast(t('library.toast.picker_windows_only'));
          return;
        }
        try {
          const path = await invokeBackend('pick_cover_image');
          if (path) {
            lm.form.coverPath = path;
            renderLibraryModal();
          }
        } catch (err) {
          showToast(String(err), true);
        }
      };
    }

    const btnClearCover = (document.getElementById('btnClearCoverFile') as HTMLButtonElement | null);
    if (btnClearCover) {
      btnClearCover.onclick = () => {
        syncLibraryFormFromDom();
        lm.form.coverPath = '';
        renderLibraryModal();
      };
    }

    const btnCancel = (document.getElementById('btnCancelManualForm') as HTMLButtonElement | null);
    if (btnCancel) btnCancel.onclick = closeLibraryModal;

    const btnSubmit = (document.getElementById('btnSubmitManualForm') as HTMLButtonElement | null);
    if (btnSubmit) {
      btnSubmit.onclick = async () => {
        syncLibraryFormFromDom();
        const input = {
          title: (lm.form.title || '').trim(),
          exe_path: (lm.form.exePath || '').trim(),
          arguments: (lm.form.arguments || '').trim() || null,
          working_dir: (lm.form.workingDir || '').trim() || null,
          cover_path: (lm.form.coverPath || '').trim() || null,
          install_dir: null
        };
        if (!hasTauri) {
          showToast(t('library.toast.add_windows_only'));
          return;
        }
        try {
          const update = lm.editingId
            ? await invokeBackend('update_manual_game', { id: lm.editingId, input })
            : await invokeBackend('add_manual_game', { input });
          applyLibrarySettingsUpdate(update);
          const savedTitle = input.title;
          const wasEdit = Boolean(lm.editingId);
          closeLibraryModal();
          if (!wasEdit) {
            state.screen = 'library';
            state.activeFilter = 'manual';
            state.selectedIndex = 0;
            renderStage();
          }
          showToast(
            wasEdit
              ? t('library.toast.game_updated', { title: savedTitle })
              : t('library.toast.game_added', { title: savedTitle }),
            false,
            { kind: 'success' }
          );
        } catch (err) {
          showToast(String(err), true);
        }
      };
    }
  } else if (lm.tab === 'folders') {
    // Les jeux recompilés des dossiers surveillés entrent seuls dans la bibliothèque
    const renewLibrary = async () => {
      const library = await invokeBackend('look_for_games').catch(() => null);
      if (library) applyLibrarySettingsUpdate({ library });
    };

    const scanFolder = async (folder: string, isNew = false) => {
      if (!hasTauri) return;
      lm.scanningFolder = folder;
      renderLibraryModal();
      try {
        if (isNew) await renewLibrary();
        const result = await invokeBackend('scan_watched_folder', { folder });
        lm.scanResult = result;
        lm.selectedCandidates = {};
        if (result!.candidates.length) {
          showToast(tCount(result!.candidates.length, 'library.toast.candidates_found_one', 'library.toast.candidates_found_many'));
        } else {
          showToast(t('library.toast.no_new_games'));
        }
      } catch (err) {
        showToast(String(err), true);
      } finally {
        lm.scanningFolder = null;
        renderLibraryModal();
      }
    };

    const btnPickFolder = (document.getElementById('btnPickWatchedFolder') as HTMLButtonElement | null);
    if (btnPickFolder) {
      btnPickFolder.onclick = async () => {
        if (!hasTauri) {
          showToast(t('library.toast.scan_windows_only'));
          return;
        }
        try {
          const folder = await invokeBackend('pick_watched_folder');
          if (!folder) return;
          const updatedSettings = await invokeBackend('add_watched_folder', { folder });
          if (updatedSettings) {
            state.watchedFolders = updatedSettings.watched_folders || [];
          }
          await scanFolder(folder, true);
        } catch (err) {
          showToast(String(err), true);
        }
      };
    }

    body!.querySelectorAll<HTMLElement>('[data-scan-folder-idx]').forEach((btn) => {
      btn.onclick = () => {
        const idx = Number(btn.getAttribute('data-scan-folder-idx'));
        const folder = state.watchedFolders[idx];
        if (folder) scanFolder(folder);
      };
    });

    body!.querySelectorAll<HTMLElement>('[data-remove-folder-idx]').forEach((btn) => {
      btn.onclick = async () => {
        const idx = Number(btn.getAttribute('data-remove-folder-idx'));
        const folder = state.watchedFolders[idx];
        if (!folder || !hasTauri) return;
        try {
          const updatedSettings = await invokeBackend('remove_watched_folder', { folder });
          state.watchedFolders = (updatedSettings && updatedSettings.watched_folders) || [];
          if (lm.scanResult && lm.scanResult.folder === folder) {
            lm.scanResult = null;
            lm.selectedCandidates = {};
          }
          renderLibraryModal();
          showToast(t('library.toast.folder_removed'), false, { kind: 'success' });
          await renewLibrary();
        } catch (err) {
          showToast(String(err), true);
        }
      };
    });

    const btnTickAll = (document.getElementById('btnTickAllCandidates') as HTMLButtonElement | null);
    if (btnTickAll && lm.scanResult) {
      btnTickAll.onclick = () => {
        lm.scanResult!.candidates.forEach((c) => {
          lm.selectedCandidates[c.exe_path] = true;
        });
        renderLibraryModal();
      };
    }

    const btnUntickAll = (document.getElementById('btnUntickAllCandidates') as HTMLButtonElement | null);
    if (btnUntickAll) {
      btnUntickAll.onclick = () => {
        lm.selectedCandidates = {};
        renderLibraryModal();
      };
    }

    body!.querySelectorAll<HTMLElement>('[data-cand-idx]').forEach((rowBtn) => {
      rowBtn.onclick = () => {
        if (!lm.scanResult) return;
        const idx = Number(rowBtn.getAttribute('data-cand-idx'));
        const cand = lm.scanResult.candidates[idx];
        if (!cand) return;
        lm.selectedCandidates[cand.exe_path] = !lm.selectedCandidates[cand.exe_path];
        renderLibraryModal();
      };
    });

    const btnAddSelected = (document.getElementById('btnAddSelectedCandidates') as HTMLButtonElement | null);
    if (btnAddSelected && lm.scanResult) {
      btnAddSelected.onclick = async () => {
        const chosen = lm.scanResult!.candidates.filter((c) => Boolean(lm.selectedCandidates[c.exe_path]));
        if (!chosen.length || !hasTauri) return;
        const inputs = chosen.map((c) => ({
          title: c.title,
          exe_path: c.exe_path,
          arguments: null,
          working_dir: null,
          cover_path: null,
          install_dir: c.install_dir || null
        }));
        try {
          const update = await invokeBackend('add_manual_games_batch', { inputs });
          applyLibrarySettingsUpdate(update);
          const addedSet = new Set(chosen.map((c) => c.exe_path));
          lm.scanResult!.candidates = lm.scanResult!.candidates.filter((c) => !addedSet.has(c.exe_path));
          lm.selectedCandidates = {};
          renderLibraryModal();
          showToast(tCount(chosen.length, 'library.toast.batch_added_one', 'library.toast.batch_added_many'), false, { kind: 'success' });
        } catch (err) {
          showToast(String(err), true);
        }
      };
    }

    const btnCloseFolders = (document.getElementById('btnCloseFoldersFooter') as HTMLButtonElement | null);
    if (btnCloseFolders) btnCloseFolders.onclick = closeLibraryModal;
  } else if (lm.tab === 'hidden') {
    const btnUnhideAll = (document.getElementById('btnUnhideAll') as HTMLButtonElement | null);
    if (btnUnhideAll) {
      btnUnhideAll.onclick = async () => {
        if (!hasTauri) return;
        try {
          const update = await invokeBackend('unhide_all_games');
          applyLibrarySettingsUpdate(update);
          renderLibraryModal();
          showToast(t('library.toast.all_unhidden'), false, { kind: 'success' });
        } catch (err) {
          showToast(String(err), true);
        }
      };
    }

    body!.querySelectorAll<HTMLElement>('[data-unhide-id]').forEach((btn) => {
      btn.onclick = async () => {
        const gameId = btn.getAttribute('data-unhide-id');
        if (!gameId || !hasTauri) return;
        try {
          const update = await invokeBackend('set_game_hidden', { gameId, hidden: false });
          applyLibrarySettingsUpdate(update);
          renderLibraryModal();
          showToast(t('library.toast.game_unhidden'), false, { kind: 'success' });
        } catch (err) {
          showToast(String(err), true);
        }
      };
    });

    const btnCloseHidden = (document.getElementById('btnCloseHiddenFooter') as HTMLButtonElement | null);
    if (btnCloseHidden) btnCloseHidden.onclick = closeLibraryModal;
  }

  applyLibraryModalFocus();
}
