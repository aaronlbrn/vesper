/* Écran des réglages : catégories, lignes et panneau de choix */
import { syncAmbienceVeil } from './ambience.js';
import { invokeBackend } from './backend.js';
import { closeViewer, getClipSettings, refreshClipStatus } from './clips.js';
import { openKeyboardFor, padHintsHtml } from './controller-help.js';
import { pulsePress } from './cursor.js';
import { refreshHardware } from './displays.js';
import { bump, claimFeedback, feedback, refreshGlyphs, showToast } from './feedback.js';
import { escapeHtml, safeColor, safeCssUrl } from './format.js';
import { t } from './i18n.js';
import { loopStep } from './navigation.js';
import { renderGameHub } from './game-hub.js';
import { getVisibleItems } from './games.js';
import { renderHeader } from './header.js';
import { renderStage } from './home.js';
import {
  applePlayerHtml,
  getMusicSettings,
  handleApplePlayerNav,
  isMusicPlayerCategory,
  loadMusicLyrics,
  loadMusicScreen,
  nowPlayingHtml,
  scrollToActiveLyric,
  syncMusicProgressTicker
} from './music.js';
import {
  gameTitleHtml,
  getAchievementCategories,
  getProfileSettings,
  loadAchievements,
  profileHeadHtml,
  progressHtml
} from './profile.js';
import { prefersReducedMotion } from './prefs.js';
import { isPro, openProPage } from './pro.js';
import { categoryIcon } from './setting-icons.js';
import { ARTWORK_KINDS, EMPTY_OVERRIDE, getGameSettings } from './settings-game.js';
import { getGlobalSettings, getSettingsPages } from './settings-global.js';
import { searchEntries, searchSettings } from './settings-search.js';
import { saveProfile, state } from './state.js';
import { focusStorageTopbar, handleStorageNav, isStorageCategory, loadStorageOverview, storagePanelHtml } from './storage.js';
import { sceneHtml } from './theme.js';
import { getUpdatesSettings } from './updates.js';
import type { SettingsCategory, SettingsOption, SettingsPicker, SettingsRow, SettingsView } from './types.js';

const MUSIC_ICONS = ['music', 'playlists', 'overview'];

function settingsGame() {
  return state.games.find((g) => g.id === state.settings.gameId) || null;
}

function getSettingsCategories(): SettingsCategory[] {
  const st = state.settings;
  if (st.page === 'search') return [(searchShown ??= searchPage())];
  if (st.page) return getSettingsPages().filter((p) => p.id === st.page);
  if (st.mode === 'global') return getGlobalSettings();
  if (st.mode === 'profile') return getProfileSettings();
  if (st.mode === 'achievements') return getAchievementCategories();
  if (st.mode === 'music') return getMusicSettings().map((c, i) => ({ ...c, icon: MUSIC_ICONS[i] }));
  if (st.mode === 'updates') return getUpdatesSettings();
  if (st.mode === 'clips') return getClipSettings();
  const game = settingsGame();
  return game ? getGameSettings(game) : [];
}

function getSettingsRows(): SettingsRow[] {
  const category = getSettingsCategories()[state.settings.category];
  return category ? category.rows : [];
}

// `rowId` : réglage à présélectionner, même dans une page ; `initialCategory` : onglet, ou page, à ouvrir
/** `forGame` : les options de ce jeu, sinon celles du jeu ouvert ou choisi */
export function openSettings(mode: string, rowId?: string | null, initialCategory?: string | number, forGame?: string) {
  let gameId = null;
  if (mode === 'game') {
    if (forGame) {
      gameId = forGame;
    } else if (state.gameHub.open && state.gameHub.gameId) {
      gameId = state.gameHub.gameId;
    } else {
      const cur = getVisibleItems()[state.selectedIndex];
      if (!cur || cur.kind !== 'game') return;
      gameId = cur.game.id;
    }
  }
  dropPreview();
  const cat = typeof initialCategory === 'number' ? initialCategory : 0;
  const page = typeof initialCategory === 'string' ? initialCategory : null;
  state.settings = {
    mode,
    page,
    gameId,
    category: cat,
    row: 0,
    zone: page || mode === 'updates' || mode === 'clips' || (mode === 'music' && cat === 0) ? 'rows' : 'categories',
    playerFocus: state.music.now ? 'toggle' : 'open',
    picker: null
  };
  if (rowId) {
    const rowIn = (category: SettingsCategory) => category.rows.findIndex((r) => r.id === rowId);
    getSettingsCategories().forEach((category, c) => {
      const row = rowIn(category);
      if (row >= 0) Object.assign(state.settings, { category: c, row, zone: 'rows' });
    });
    const inPage = mode === 'global' && getSettingsPages().find((p) => rowIn(p) >= 0);
    if (inPage) Object.assign(state.settings, { page: inPage.id, row: rowIn(inPage), zone: 'rows' });
  }
  renderSettings();
  renderSettingsPicker();
  document.body.classList.add('settings-open');
  syncAmbienceVeil();
  if (mode === 'global') {
    refreshHardware();
    refreshClipStatus();
  }
  if (mode === 'profile') loadAchievements();
  if (mode === 'music') loadMusicScreen();
}

/** Une ligne des Réglages qui ouvre toute une page (Streaming, Émulation…) */
export function openSettingsPage(page: string) {
  state.settings = { ...state.settings, page, category: 0, row: 0, zone: 'rows', picker: null, back: state.settings };
  renderSettings();
  document.getElementById('settingsRows')!.scrollTop = 0;
  slideRows(1, 'X');
}

/* Recherche : la page « search », avec les vraies lignes des réglages trouvés. Elles se changent sur place */

/** Relue plusieurs fois à chaque déplacement : refaite seulement quand l'écran l'est */
let searchShown: SettingsCategory | null = null;

/** Des phrases à choisir tant que rien n'est tapé, chacune pour un réglage. Sans télé, les suivantes prennent la place */
const EXAMPLES = ['tv_margin', 'audio', 'density', 'power_on', 'dusk', 'page-storage', 'pad_test'];

const allEntries = () => searchEntries(getGlobalSettings(), getSettingsPages(), (page) => page !== 'stream' || isPro());

function searchPage(): SettingsCategory {
  const { query, found } = state.settings;
  const entries = allEntries();
  const page = { id: 'search', label: t('settings.title') };
  if (!query || !query.trim()) {
    const examples = EXAMPLES.filter((id) => entries.some(({ row }) => row.id === id)).slice(0, 5);
    const rows = examples.map((id) => ({ id: `example-${id}`, label: t(`settings.search_example.${id}`) }));
    return { ...page, note: t('settings.search_note'), rows: rows.map((row) => ({ ...row, run: () => (setSettingsQuery(row.label), showFound()) })) };
  }
  if (!found!.length) return { ...page, note: t('settings.search_none'), rows: entries.filter(({ row }) => row.id === 'report').map(({ row }) => row) };
  // Les mêmes lignes, dans le même ordre, tant que la phrase ne change pas : en changer une ne la déplace pas
  const rows = found!.flatMap((key) => entries.filter((entry) => entry.key === key));
  return { ...page, rows: rows.map(({ row, place }) => ({ ...row, hint: row.hint ? `${place} · ${row.hint}` : place })) };
}

const canSearch = () => state.settings.mode === 'global' && (!state.settings.page || state.settings.page === 'search');

export function setSettingsQuery(query: string) {
  if (!enterSearch()) return;
  Object.assign(state.settings, { query, row: 0, found: searchSettings(query, allEntries()).map(({ key }) => key) });
  renderSettings();
  document.getElementById('settingsRows')!.scrollTop = 0;
}

/** Le champ, puis ses réponses à droite. Faux si cet écran ne se cherche pas */
export function enterSearch() {
  if (!canSearch()) return false;
  const st = state.settings;
  if (st.page === 'search') return true;
  state.settings = { ...st, page: 'search', query: '', found: [], category: 0, row: 0, zone: 'search', picker: null, back: st };
  renderSettings();
  return true;
}

export function openSettingsSearch() {
  if (!enterSearch()) return;
  state.settings.zone = 'search';
  focusSettings();
  const input = document.getElementById('settingsSearch') as HTMLInputElement;
  if (state.usingPad) openKeyboardFor(input, { search: true, onConfirm: showFound, onClose: showFound });
  else {
    input.focus();
    input.select();
  }
}

/** La phrase est finie : le cadre passe sur les réponses, ou sur les exemples */
export function showFound() {
  if (state.settings.page !== 'search') return;
  document.getElementById('settingsSearch')!.blur();
  state.settings.zone = 'rows';
  renderSettings();
}

function renderSearchField() {
  const { page, query } = state.settings;
  const input = document.getElementById('settingsSearch') as HTMLInputElement;
  input.hidden = !canSearch();
  document.getElementById('settingsSearchHint')!.hidden = input.hidden;
  const text = (page === 'search' && query) || '';
  if (input.value !== text) input.value = text;
}

/** Le cadre est sur le champ, sans qu'on y écrive encore */
function searchFieldAction(action: string) {
  const { page, category } = state.settings;
  if (action === 'confirm') openSettingsSearch();
  else if (action === 'cancel') leaveSettings();
  else if (page === 'search') {
    if (action === 'down') showFound();
    else bump(action);
  } else if (action === 'down') showSettingsCategory(0, 'categories');
  else if (action === 'up') showSettingsCategory(-1, 'categories');
  else if (action === 'lb' || action === 'rb') showSettingsCategory(category + (action === 'rb' ? 1 : -1), 'categories');
  else bump(action);
}

/** Le panneau se ferme sans valider : ce qu'il montrait en direct redevient comme avant */
function dropPreview() {
  const { picker } = state.settings;
  if (picker && picker.previewed && picker.cancelPreview) picker.cancelPreview();
}

export function closeSettings() {
  const wasLive = Boolean(state.settings.picker && state.settings.picker.live);
  closeViewer();
  dropPreview();
  state.settings.mode = null;
  state.settings.picker = null;
  document.getElementById('settingsPicker')!.classList.remove('open');
  document.body.classList.remove('settings-open', 'settings-live');
  syncAmbienceVeil();
  const view = document.getElementById('settingsView');
  if (view) {
    view.classList.remove('music-view', 'music-player-open', 'storage-view-open');
    view.style.setProperty('--music-art', 'none');
  }
  syncMusicProgressTicker();
  if (wasLive) renderStage();
  if (state.gameHub.open) renderGameHub();
  if (document.activeElement) (document.activeElement as HTMLElement).blur();
}

// Un cran en arrière : l'écran d'où vient cette page ou ces succès, sinon la fin des réglages
export function leaveSettings() {
  const { back } = state.settings;
  if (!back) {
    closeSettings();
    return;
  }
  state.settings = back;
  renderSettings();
  slideRows(-1, 'X');
}

export function settingsHeadHtml() {
  const { mode, page, progress } = state.settings;
  if (page) return `<h2>${escapeHtml(getSettingsCategories()[0].label)}</h2>`;
  if (mode === 'global') return `<h2>${escapeHtml(t('settings.title'))}</h2>`;
  if (mode === 'updates') return `<h2>${escapeHtml(t('settings.updates'))}</h2>`;
  if (mode === 'clips') return `<h2>${escapeHtml(t('quick.clips'))}</h2>`;
  if (mode === 'profile') return profileHeadHtml();
  if (mode === 'music')
    return isMusicPlayerCategory()
      ? `<h2>${escapeHtml(t('quick.music'))}</h2>`
      : `<h2>${escapeHtml(t('quick.music'))}</h2>${nowPlayingHtml()}`;
  const game = mode === 'game' ? settingsGame() : state.games.find((g) => g.id === progress!.library_id);
  const title = gameTitleHtml(game ? game.title : progress!.title, game && game.logo_data_url);
  return mode === 'game' ? title : `${title}<p>${escapeHtml(progress!.source)}</p><p>${progressHtml(progress!)}</p>`;
}

function settingsRowKey(row: SettingsRow, idx: number, seen: Map<string, number>) {
  const base = row.id ? `id:${row.id}` : `lbl:${row.label || idx}`;
  const count = (seen.get(base) || 0) + 1;
  seen.set(base, count);
  return count === 1 ? base : `${base}#${count}`;
}

const swatchHtml = ({ color, wheel }: Pick<SettingsOption, 'color' | 'wheel'>) =>
  `<span class="swatch ${wheel ? 'wheel' : ''}" style="background-color:${safeColor(color)}"></span>`;

const MORE = '<svg class="set-more" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m9 5.5 6.5 6.5L9 18.5"/></svg>';

function settingsRowParts(row: SettingsRow) {
  let end = '';
  if (row.toggle) {
    end = '<span class="switch" aria-hidden="true"></span>';
  } else if (row.progress) {
    end = progressHtml(row.progress);
  } else if (row.share != null) {
    end = progressHtml({ unlocked: row.share * 100, total: 100, text: `${Math.floor(row.share * 100)}\u00a0%` });
  } else {
    const option = row.options && row.options.find((o) => o.value === row.value);
    const text = row.options ? (option ? option.label : t('settings.unset')) : row.text;
    if (text) end = `<span class="set-value">${option && option.color ? swatchHtml(option) : ''}${escapeHtml(text)}</span>`;
  }
  if (row.page) end += MORE;
  const shape = row.wide != null ? 'wide' : row.poster != null ? 'poster' : row.cover != null ? 'cover' : row.icon != null ? 'icon' : '';
  const image = row.wide || row.poster || row.cover || row.icon;
  const thumb = shape
    ? `<span class="set-thumb ${shape}">${image ? `<img src="${escapeHtml(image)}" alt="" loading="lazy" />` : ''}</span>`
    : '';
  const inner = `${thumb}<span class="set-label">${escapeHtml(row.label)}${row.hint ? `<small>${escapeHtml(row.hint)}</small>` : ''}</span>${end}`;
  return { inner };
}

function settingsRowHtml(row: SettingsRow, idx: number, key: string) {
  const { inner } = settingsRowParts(row);
  return `
    <button type="button" class="set-row ${row.danger ? 'danger' : ''}" data-row="${idx}" data-row-key="${escapeHtml(key)}" ${
      row.group ? `data-group="${escapeHtml(row.group)}"` : ''
    } ${row.toggle ? `role="switch" aria-checked="${Boolean(row.value)}"` : ''}>
      ${inner}
    </button>`;
}

// Met à jour les lignes en place dans la même catégorie pour préserver les transitions CSS (ex. .switch)
function renderSettingsRows(rowsEl: HTMLElement, st: SettingsView, category: SettingsCategory) {
  if (category.player) {
    rowsEl.dataset.view = '';
    rowsEl.innerHTML = applePlayerHtml();
    return;
  }
  if (category.storage) {
    rowsEl.dataset.view = '';
    rowsEl.innerHTML = storagePanelHtml();
    return;
  }
  // Une catégorie qui se dessine elle-même : ses tuiles restent des `set-row`, dans l'ordre de ses lignes
  if (category.html != null) {
    rowsEl.dataset.view = '';
    rowsEl.innerHTML = category.html;
    return;
  }
  const viewKey = [st.mode, st.page || '', st.gameId || '', st.category, Boolean(category.example), category.note || ''].join('|');
  const seen = new Map<string, number>();
  const keys = category.rows.map((row, idx) => settingsRowKey(row, idx, seen));
  if (rowsEl.dataset.view !== viewKey) {
    rowsEl.dataset.view = viewKey;
    rowsEl.innerHTML =
      (category.example ? exampleHtml() : '') +
      (category.note ? `<p class="set-note">${escapeHtml(category.note)}</p>` : '') +
      category.rows.map((row, idx) => settingsRowHtml(row, idx, keys[idx])).join('');
    return;
  }
  const existing = new Map([...rowsEl.querySelectorAll<HTMLElement>(':scope > .set-row[data-row-key]')].map((el) => [el.dataset.rowKey, el]));
  const prefixCount = rowsEl.querySelectorAll<HTMLElement>(':scope > .set-example, :scope > .set-note').length;
  const kept = new Set<HTMLElement>();
  const nodes = category.rows.map((row, idx) => {
    const key = keys[idx];
    const { inner } = settingsRowParts(row);
    const prev = existing.get(key);
    const sameToggle = prev && Boolean(row.toggle) === (prev.getAttribute('role') === 'switch');
    if (sameToggle) {
      kept.add(prev);
      prev.dataset.row = String(idx);
      prev.classList.toggle('danger', Boolean(row.danger));
      // Une ligne gardée n'ouvre plus forcément son groupe
      if (row.group) prev.dataset.group = row.group;
      else delete prev.dataset.group;
      if (row.toggle) prev.setAttribute('aria-checked', String(Boolean(row.value)));
      if (prev.dataset.inner !== inner) {
        prev.dataset.inner = inner;
        // Conserver .switch intact quand seul aria-checked a changé
        if (!row.toggle || !prev.querySelector<HTMLElement>(':scope > .switch') || prev.dataset.label !== `${row.label}|${row.hint || ''}`) {
          prev.innerHTML = inner;
          prev.dataset.label = `${row.label}|${row.hint || ''}`;
        }
      }
      return prev;
    }
    const tpl = document.createElement('template');
    tpl.innerHTML = settingsRowHtml(row, idx, key).trim();
    const el = tpl.content.firstElementChild as HTMLElement;
    el.dataset.inner = inner;
    el.dataset.label = `${row.label}|${row.hint || ''}`;
    return el;
  });
  for (const el of existing.values()) {
    if (!kept.has(el)) el.remove();
  }
  nodes.forEach((node, i) => {
    const at = rowsEl.children[prefixCount + i] || null;
    if (at !== node) rowsEl.insertBefore(node, at);
  });
}

// Accessibilité : du texte, une barre qui bouge et deux boutons, tels que Vesper les montre
function exampleHtml() {
  return `<div class="set-example" aria-hidden="true">
      <strong>${escapeHtml(t('a11y.example'))}</strong>
      <p>${escapeHtml(t('a11y.example_text'))}</p>
      <span class="launch-pulse"></span>
      ${padHintsHtml([
        ['confirm', t('settings.choose')],
        ['cancel', t('settings.back')]
      ])}
    </div>`;
}

export function renderSettings() {
  searchShown = null;
  const st = state.settings;
  const categories = getSettingsCategories();
  if (!categories.length) {
    closeSettings(); // le jeu n'est plus dans la bibliothèque
    return;
  }
  st.category = Math.min(st.category, categories.length - 1);
  const category = categories[st.category];
  st.row = Math.max(0, Math.min(st.row, category.rows.length - 1));

  const view = document.getElementById('settingsView');
  if (view) {
    const isMusic = st.mode === 'music' && !st.page;
    const art = isMusic && state.music.now && state.music.now.art ? safeCssUrl(state.music.now.art) : 'none';
    view.classList.toggle('music-view', isMusic);
    view.classList.toggle('music-player-open', Boolean(category.player));
    view.classList.toggle('storage-view-open', Boolean(category.storage));
    view.style.setProperty('--music-art', art);
  }

  renderStatus();
  renderSearchField();
  document.getElementById('settingsHead')!.innerHTML = settingsHeadHtml();
  document.getElementById('settingsCategories')!.innerHTML =
    categories.length > 1
      ? categories
          .map((c, idx) => `<button type="button" class="set-category" data-category="${idx}">${categoryIcon(c)}<span>${escapeHtml(c.label)}</span></button>`)
          .join('')
      : '';
  renderSettingsRows(document.getElementById('settingsRows')!, st, category);
  document.getElementById('settingsBumpers')!.hidden = categories.length < 2;
  const version = document.getElementById('settingsVersion');
  version!.hidden = st.mode !== 'global';
  version!.textContent = `Vesper ${state.appUpdate.current_version}`;
  markMore();
  focusSettings();
  refreshGlyphs();
  syncMusicProgressTicker();
  if (category.storage && !(state.storage && (state.storage.loaded || state.storage.loading))) {
    loadStorageOverview();
  }
  if (category.player && state.music.showLyrics) {
    loadMusicLyrics(false);
    scrollToActiveLyric('auto');
  }
}

let watching = false;

/** L'heure, les batteries et la minuterie de l'en-tête : les mêmes, à la même place. Elles suivent tout ce qui y change */
function renderStatus() {
  const header = document.querySelector('.tv-header .tv-header-status');
  const box = document.getElementById('settingsStatus');
  if (!header || !box) return;
  if (!watching && typeof MutationObserver === 'function') {
    watching = true;
    new MutationObserver(() => state.settings.mode && renderStatus()).observe(header, {
      subtree: true,
      childList: true,
      characterData: true,
      attributes: true
    });
  }
  box.innerHTML = [...header.querySelectorAll(':scope > span:not([hidden])')]
    .map((el) => el.outerHTML.replace(/ id="[^"]*"/g, ''))
    .join('');
}

// La liste s'estompe en bas tant qu'il reste des lignes plus loin
export function markMore() {
  for (const id of ['settingsRows', 'settingsCategories']) {
    const list = document.getElementById(id)!;
    list.classList.toggle('has-more', list.scrollHeight - list.clientHeight - list.scrollTop > 4);
  }
}

// Un écran, une sortie audio ou un raccourci a changé : garder le choix en cours et la saisie
export function refreshSettings() {
  const { picker, row } = state.settings;
  const options = () => ((picker && picker.asked) || getSettingsRows()[row]).options || [];
  renderSettings();
  if (!picker || picker.kind !== 'list') return;
  picker.index = Math.min(picker.index, options().length - 1);
  renderSettingsPicker();
}

function focusSettings() {
  const st = state.settings;
  document.querySelectorAll<HTMLElement>('#settingsCategories .set-category').forEach((el, idx) => {
    const active = idx === st.category;
    el.classList.toggle('active', active);
    el.classList.toggle('focused-row', st.zone === 'categories' && active);
    if (active && typeof el.scrollIntoView === 'function') el.scrollIntoView({ block: 'nearest' });
  });
  document.getElementById('settingsSearch')!.classList.toggle('focused-row', st.zone === 'search');
  // Le tiroir des filtres de la Bibliothèque a aussi des `set-row`, qui restent dans la page une fois fermé
  document.querySelectorAll<HTMLElement>('#settingsRows .set-row').forEach((el, idx) => {
    const focused = st.zone === 'rows' && idx === st.row;
    el.classList.toggle('focused-row', focused);
    if (focused && typeof el.scrollIntoView === 'function') el.scrollIntoView({ block: 'nearest' });
  });
  focusStorageTopbar();
  const focusedStorage = document.querySelector<HTMLElement>('#settingsRows .storage-row.focused-row');
  if (focusedStorage && typeof focusedStorage.scrollIntoView === 'function') {
    focusedStorage.scrollIntoView({ block: 'nearest' });
  }
  const category = st.zone === 'rows' && getSettingsCategories()[st.category];
  if (category && category.onFocus) category.onFocus(st.row);
}

let slidAt = -1000;

/** Ce qui arrive vient du côté du geste. Bouton maintenu, ou appuis qui s'enchaînent : tout droit */
function slideRows(delta: number, axis = 'Y') {
  const now = performance.now();
  const rushed = state.held || now - slidAt < 180;
  slidAt = now;
  if (!delta || rushed || prefersReducedMotion()) return;
  document.getElementById('settingsRows')!.animate(
    [{ opacity: 0.4, transform: `translate${axis}(${Math.sign(delta) * 1.2}rem)` }, { opacity: 1, transform: 'none' }],
    { duration: 160, easing: 'cubic-bezier(0.22, 1, 0.36, 1)' }
  );
}

export function showSettingsCategory(index: number, zone: string) {
  const count = getSettingsCategories().length;
  const delta = index - state.settings.category;
  Object.assign(state.settings, { category: (index + count) % count, row: 0, zone });
  renderSettings();
  document.getElementById('settingsRows')!.scrollTop = 0;
  slideRows(delta);
}

// Applique un réglage et l'enregistre ; en cas d'échec, l'affichage revient à ce qui est enregistré
export async function changeSetting(apply: () => unknown) {
  const { mode, gameId } = state.settings;
  const before = JSON.stringify([state.globalProfile, state.gameOverrides]);
  apply();
  try {
    if (mode === 'profile') {
      saveProfile();
    } else if (mode === 'global' || mode === 'music') {
      await invokeBackend('save_global_profile', { profile: state.globalProfile });
    } else {
      await invokeBackend('save_game_tv_override', {
        gameId: gameId!,
        overrideCfg: state.gameOverrides[gameId!] || EMPTY_OVERRIDE
      });
    }
  } catch (err) {
    [state.globalProfile, state.gameOverrides] = JSON.parse(before);
    showToast(String(err), true);
  }
  renderStage();
  if (state.settings.mode) renderSettings();
}

/** Un interrupteur monte en marche, descend en arrêt */
function switchFeedback(on: boolean) {
  pulsePress();
  claimFeedback();
  feedback(on ? 'switchOn' : 'switchOff');
}

export async function activateSettingsRow(index: number) {
  const st = state.settings;
  const row = getSettingsRows()[index];
  if (!row) return;
  st.zone = 'rows';
  st.row = index;
  focusSettings();
  if (row.run) {
    try {
      await row.run();
    } catch (err) {
      showToast(String(err), true);
    }
  } else if (row.toggle) {
    const on = !row.value;
    // Couper les sons s'entend encore ; les remettre s'entend déjà
    if (!on) switchFeedback(false);
    const changed = changeSetting(() => row.set!(on));
    if (on) switchFeedback(true);
    await changed;
  }
  else if (row.options || row.artwork || row.input || row.level) openSettingsPicker(row);
}

/* Panneau de choix : liste, images, saisie ou barre de volume */

/** Demande un texte, ou règle une barre, qui n'est pas celle d'une ligne. `row` : { label, input } ou { label, level } */
export const askInSettings = (row: SettingsRow) => openSettingsPicker(row, row);

function openSettingsPicker(row: SettingsRow, asked: SettingsRow | null = null) {
  const kind = row.options ? 'list' : row.artwork ? 'artwork' : row.level ? 'level' : 'input';
  const picker: SettingsPicker = {
    kind,
    asked,
    artwork: row.artwork,
    index: kind === 'list' ? Math.max(0, row.options!.findIndex((o) => o.value === row.value)) : 0,
    cols: kind === 'artwork' ? ARTWORK_KINDS[row.artwork!].cols : row.grid || 1,
    images: row.images ? row.images() : null,
    value: row.value, // un aperçu change ce que dit la ligne, pas ce qui est enregistré
    level: row.level,
    live: row.live, // le côté du panneau : l'accueil se voit à côté
    preview: row.preview,
    cancelPreview: row.cancelPreview,
    previewed: false
  };
  if (row.images) {
    picker.index = Math.max(0, picker.images!.findIndex((i) => i.value === state.profile.avatar));
  }
  state.settings.picker = picker;
  renderSettingsPicker();
  if (kind === 'artwork' && !picker.images) loadArtworkChoices(picker);
}

export function closeSettingsPicker(confirmed = false) {
  const { picker } = state.settings;
  if (!confirmed) dropPreview();
  state.settings.picker = null;
  renderSettingsPicker();
  if (picker && picker.live) renderStage(); // la couleur du jeu, mise de côté pendant l'aperçu
  if (!picker || picker.kind !== 'level') return;
  // Réglé en direct : la ligne derrière montre encore l'ancienne valeur
  if (picker.level!.save) changeSetting(() => {});
  else renderSettings();
}

function previewSettingsPickerOption() {
  const { picker, row: rowIndex } = state.settings;
  if (!picker || picker.kind !== 'list' || !picker.preview) return;
  const row = getSettingsRows()[rowIndex];
  const option = row && row.options && row.options[picker.index];
  if (!option) return;
  picker.previewed = true;
  picker.preview(option.value);
}

async function loadArtworkChoices(picker: SettingsPicker) {
  const st = state.settings;
  const isOpen = () => state.settings === st && st.picker === picker;
  try {
    st.artworks = st.artworks || (await invokeBackend('list_sgdb_artworks', { gameId: st.gameId! })) || {};
  } catch (err) {
    if (isOpen()) {
      closeSettingsPicker();
      showToast(String(err), true);
    }
    return;
  }
  const { list, currentKey, max } = ARTWORK_KINDS[picker.artwork!];
  picker.images = (st.artworks[list!] || []).slice(0, max);
  picker.currentUrl = currentKey ? st.artworks[currentKey] || null : null;
  if (picker.currentUrl) {
    const matchIdx = picker.images.findIndex((img) => img.url === picker.currentUrl);
    if (matchIdx >= 0) picker.index = matchIdx;
  }
  if (isOpen()) renderSettingsPicker();
}

function pickerBodyHtml(row: SettingsRow, picker: SettingsPicker) {
  if (picker.kind === 'level') {
    return `${picker.level!.html()}
      <button type="button" class="btn-play" data-pick="0">${escapeHtml(t('setup.signin.finish'))}</button>`;
  }
  if (picker.kind === 'input') {
    const { secret, hasSaved, current, maxLength, note, action } = row.input!;
    const placeholder =
      secret && hasSaved ? t('settings.secret_placeholder') : '';
    return `
      <input id="settingsInput" class="set-input" type="${secret ? 'password' : 'text'}" aria-label="${escapeHtml(row.label)}"
        autocomplete="off" spellcheck="false" ${maxLength ? `maxlength="${maxLength}"` : ''} ${
          placeholder ? `placeholder="${escapeHtml(placeholder)}"` : ''
        } value="${escapeHtml(current)}" />
      <p class="set-note">${escapeHtml(note)}</p>
      <button type="button" class="btn-play" data-pick="0">${escapeHtml(action || t('common.save'))}</button>
    `;
  }
  if (picker.kind === 'artwork') {
    if (!picker.images) return `<p class="set-note">${escapeHtml(t('settings.artwork_searching'))}</p>`;
    if (!picker.images.length) return `<p class="set-note">${escapeHtml(t('settings.artwork_none'))}</p>`;
    const checkBadge =
      '<i class="pick-current-badge" aria-hidden="true"><svg viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="3.2" stroke-linecap="round" stroke-linejoin="round"><path d="M5.5 12.5 10 17l8.5-9.5"/></svg></i>';
    return `<div class="pick-images" data-kind="${picker.artwork}">${picker.images
      .map((img, idx) => {
        const isCurrent =
          picker.artwork === 'avatar'
            ? img.value === state.profile.avatar
            : Boolean(picker.currentUrl && img.url === picker.currentUrl);
        return `<button type="button" class="pick-image ${isCurrent ? 'is-current' : ''}" data-pick="${idx}" aria-pressed="${isCurrent}" aria-label="${escapeHtml(
          img.label || t('settings.image_n', { n: idx + 1 })
        )}">${
          img.value === 'import'
            ? `<span class="pick-import"><b aria-hidden="true">+</b>${escapeHtml(img.label)}</span>`
            : img.thumb
            ? `<img src="${escapeHtml(img.thumb)}" alt="" loading="lazy" />`
            : `<span class="pick-initial" style="background:${safeColor(state.profile.color)}">${escapeHtml((state.profile.name.trim()[0] || 'J').toUpperCase())}</span>`
        }${isCurrent ? checkBadge : ''}</button>`;
      })
      .join('')}</div>`;
  }
  const list = row.options!
    .map((o, idx) => {
      const current = o.value === picker.value;
      return `
        <button type="button" class="pick-option" data-pick="${idx}" aria-pressed="${current}">
          ${o.scene ? sceneHtml(o.scene) : o.color ? swatchHtml(o) : ''}
          <span class="set-label">${escapeHtml(o.label)}${o.sub ? `<small>${escapeHtml(o.sub)}</small>` : ''}</span>
          ${
            current
              ? '<svg class="pick-check" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" aria-hidden="true"><path d="M5 12.5l4.5 4.5L19 7.5"/></svg>'
              : ''
          }
        </button>`;
    })
    .join('');
  return (row.note ? `<p class="set-note">${escapeHtml(row.note)}</p>` : '') + (row.grid ? `<div class="pick-grid">${list}</div>` : list);
}

function renderSettingsPicker() {
  const { picker, row: index } = state.settings;
  const panel = document.getElementById('settingsPicker')!;
  panel.classList.toggle('open', Boolean(picker));
  document.body.classList.toggle('settings-live', Boolean(picker && picker.live));
  if (picker) panel.classList.toggle('from-left', picker.live === 'left'); // fermé, il repart du côté où il était
  if (!picker) {
    const input = document.getElementById('settingsInput') as HTMLInputElement | null;
    if (input) input.blur();
    // Il garde ses choix le temps de s'effacer, mais le cadre ne doit plus y revenir
    panel.querySelectorAll<HTMLElement>('.focused-row').forEach((el) => el.classList.remove('focused-row'));
    return;
  }
  const row = picker.asked || getSettingsRows()[index];
  document.getElementById('settingsPickerTitle')!.textContent = row.label;
  const body = document.getElementById('settingsPickerBody')!;
  body.innerHTML = pickerBodyHtml(row, picker);
  body.onpointerdown = (picker.level && picker.level.drag) || null;
  focusSettingsPicker();
  const input = document.getElementById('settingsInput') as HTMLInputElement | null;
  if (input) {
    if (state.usingPad) {
      openKeyboardFor(input, {
        onConfirm: () => confirmSettingsPicker(0),
        onClose: closeSettingsPicker
      });
    } else {
      input.focus();
      input.select();
    }
  }
}

function focusSettingsPicker() {
  document.querySelectorAll<HTMLElement>('#settingsPickerBody [data-pick]').forEach((el, idx) => {
    const focused = idx === state.settings.picker!.index;
    el.classList.toggle('focused-row', focused);
    if (focused) el.scrollIntoView({ block: 'nearest' });
  });
}

export async function confirmSettingsPicker(index: number) {
  const { picker, gameId, row: rowIndex } = state.settings;
  const row = picker!.asked || getSettingsRows()[rowIndex];
  if (picker!.kind === 'level') {
    closeSettingsPicker();
    return;
  }
  if (picker!.kind === 'list') {
    const option = row.options![index];
    const unchanged = !option || option.value === picker!.value;
    // L'aperçu s'en va avant la page Vesper Pro, sinon il resterait à l'écran et serait enregistré avec le choix suivant
    if (!unchanged && option.locked) {
      closeSettingsPicker();
      openProPage();
      return;
    }
    // Un choix qui se règle encore : sa barre prend la place de la liste
    if (option && option.level) {
      if (!unchanged) row.set!(option.value);
      askInSettings({ label: option.label, level: option.level, live: row.live });
      return;
    }
    closeSettingsPicker(!unchanged);
    if (unchanged) return;
    if (!row.choose) {
      await changeSetting(() => row.set!(option.value));
      return;
    }
    try {
      await row.choose(option.value);
    } catch (err) {
      showToast(String(err), true);
    }
    return;
  }
  if (picker!.kind === 'input') {
    const value = (document.getElementById('settingsInput') as HTMLInputElement).value.trim();
    closeSettingsPicker();
    try {
      await row.input!.save(value);
    } catch (err) {
      showToast(String(err), true);
    }
    renderHeader();
    if (state.settings.mode) renderSettings();
    return;
  }
  const image = picker!.images && picker!.images[index];
  if (!image) return;
  closeSettingsPicker();
  if (row.choose) {
    row.choose(image);
    return;
  }
  showToast(t('settings.artwork_downloading'));
  try {
    await invokeBackend('apply_sgdb_artwork', { gameId: gameId!, kind: picker!.artwork!, url: image.url! });
    const spec = ARTWORK_KINDS[picker!.artwork!];
    if (state.settings.artworks && spec && spec.currentKey) {
      state.settings.artworks[spec.currentKey] = image.url;
    }
    showToast(t('settings.artwork_saved'), false, { kind: 'success' });
  } catch (err) {
    showToast(String(err), true);
  }
}

function moveSettingsPicker(action: string) {
  const { picker } = state.settings;
  if (picker!.kind === 'level') {
    picker!.level!.nudge(action);
    return;
  }
  const { cols, index } = picker!;
  const last = document.querySelectorAll<HTMLElement>('#settingsPickerBody [data-pick]').length - 1;
  if (action === 'left' && index % cols === 0) {
    if (picker!.kind === 'list') closeSettingsPicker();
    else bump(action);
    return;
  }
  if (action === 'right' && index % cols === cols - 1) {
    bump(action);
    return;
  }
  let next = index + { left: -1, right: 1, up: -cols, down: cols }[action]!;
  // Dernière ligne incomplète : aller à la dernière image
  if (action === 'down' && next > last && Math.floor(index / cols) < Math.floor(last / cols)) next = last;
  if (next < 0 || next > last) {
    bump(action);
    return;
  }
  picker!.index = next;
  focusSettingsPicker();
  previewSettingsPickerOption();
}

// L2 / R2 dans une longue liste
function jumpSettingsRows(delta: number) {
  const st = state.settings;
  const { picker } = st;
  if (picker) {
    const last = document.querySelectorAll<HTMLElement>('#settingsPickerBody [data-pick]').length - 1;
    if (last < 0 || picker.kind === 'input') return;
    picker.index = Math.max(0, Math.min(last, picker.index + delta));
    focusSettingsPicker();
    previewSettingsPickerOption();
  } else if (st.zone === 'rows' && !isMusicPlayerCategory()) {
    st.row = Math.max(0, Math.min(getSettingsRows().length - 1, st.row + delta));
    focusSettings();
  }
}

// Manette et clavier
export function settingsAction(action: string) {
  const st = state.settings;
  if (action === 'menu') {
    closeSettings();
    return;
  }
  const isArrow = ['left', 'right', 'up', 'down'].includes(action);
  if (action === 'scroll_up' || action === 'scroll_down') {
    jumpSettingsRows(action === 'scroll_down' ? 3 : -3);
    return;
  }
  if (action === 'lt' || action === 'rt') {
    if (st.zone === 'rows' && isStorageCategory(getSettingsCategories()[st.category])) {
      handleStorageNav(action);
      return;
    }
    jumpSettingsRows(action === 'rt' ? 8 : -8);
    return;
  }
  if (st.picker) {
    if (action === 'cancel') closeSettingsPicker();
    else if (action === 'confirm') confirmSettingsPicker(st.picker.index);
    else if (isArrow) moveSettingsPicker(action);
    return;
  }
  if (action === 'north' && canSearch()) {
    openSettingsSearch();
    return;
  }
  if (st.zone === 'search') {
    searchFieldAction(action);
    return;
  }
  const categories = getSettingsCategories();
  const curCat = categories[st.category];
  const hasCategories = categories.length > 1;
  if (st.zone === 'rows' && isStorageCategory(curCat) && (action === 'west' || action === 'north')) {
    handleStorageNav(action);
    return;
  }
  // Sans rôle ici : ils répondent quand même
  if (['west', 'north', 'create', 'l3', 'r3'].includes(action) || (!hasCategories && (action === 'lb' || action === 'rb'))) {
    bump(action);
    return;
  }
  if (action === 'lb' || action === 'rb') showSettingsCategory(st.category + (action === 'rb' ? 1 : -1), st.zone);
  else if (st.zone === 'categories') {
    if (action === 'up' && st.category === 0 && canSearch()) {
      st.zone = 'search';
      focusSettings();
    } else if (action === 'up') showSettingsCategory(st.category - 1, 'categories');
    else if (action === 'down') showSettingsCategory(st.category + 1, 'categories');
    else if (action === 'cancel') leaveSettings();
    else if (action === 'left') bump(action);
    else if (action === 'right' || action === 'confirm') {
      if (isMusicPlayerCategory()) {
        st.zone = 'rows';
        st.playerFocus = state.music.now ? 'toggle' : 'open';
        renderSettings();
      } else if (isStorageCategory(curCat)) {
        st.zone = 'rows';
        renderSettings();
      } else if (getSettingsRows().length) {
        st.zone = 'rows';
        focusSettings();
      }
    }
  } else if (isMusicPlayerCategory()) {
    handleApplePlayerNav(action);
  } else if (isStorageCategory(curCat)) {
    handleStorageNav(action);
  } else if (curCat.next && isArrow) {
    // Des tuiles en grille : la catégorie dit où l'on va, ou null au bord
    const next = curCat.next(st.row, action);
    if (next != null) {
      st.row = next;
      focusSettings();
    } else if (action === 'left' && hasCategories) {
      st.zone = 'categories';
      focusSettings();
    } else bump(action);
  } else if (action === 'up' || action === 'down') {
    const count = getSettingsRows().length;
    if (!count) return;
    if (action === 'up' && st.row === 0 && st.page === 'search') {
      st.zone = 'search';
      focusSettings();
      return;
    }
    st.row = loopStep(st.row, action === 'down' ? 1 : -1, count);
    focusSettings();
  } else if (action === 'confirm') {
    activateSettingsRow(st.row);
  } else if (hasCategories && (action === 'left' || (action === 'cancel' && !st.back))) {
    st.zone = 'categories';
    focusSettings();
  } else if (action === 'cancel') leaveSettings();
  else if (isArrow) bump(action);
}
