/* Téléchargements et mises à jour des jeux, suivis en direct */
import { invokeBackend } from './backend.js';
import { showToast } from './feedback.js';
import { escapeHtml, formatBytes, normalizeText, remainingTime } from './format.js';
import { getVisibleItems, isEmulated } from './games.js';
import { renderHeader } from './header.js';
import { cardAt } from './home.js';
import { t, tCount } from './i18n.js';
import { launchGame } from './launch.js';
import { applyLibrarySettingsUpdate } from './library.js';
import { getMissingGames } from './owned.js';
import { pointerHelpText, renderQuickMenu } from './quick-menu.js';
import { renderSettings } from './settings.js';
import { state } from './state.js';
import type { Game } from './types.js';
import type { GameUpdate } from './backend-types.js';

/* Téléchargements et mises à jour des jeux, suivis en direct (updates.rs) */

const UPDATE_LABEL_KEYS: Record<string, string> = {
  queued: 'updates.state.queued',
  downloading: 'updates.state.downloading',
  paused: 'updates.state.paused',
  installing: 'updates.state.installing',
  available: 'updates.state.available'
};
const updateStateLabel = (st: string) => (UPDATE_LABEL_KEYS[st] ? t(UPDATE_LABEL_KEYS[st]) : '');
export const isUpdating = (update: GameUpdate) => update.state === 'downloading' || update.state === 'installing';

// Un même jeu peut être connu par deux boutiques : le nom les rapproche
function gameOfUpdate(update: GameUpdate) {
  const title = normalizeText(update.title);
  return (
    state.games.find((g) => g.id === update.game_id) ||
    state.games.find((g) => !isEmulated(g) && normalizeText(g.title) === title) ||
    getMissingGames().find((g) => g.copies.some((c) => c.id === update.game_id)) ||
    null
  );
}

function updateOfGame(game: Game | undefined) {
  return state.updates.find((u) => gameOfUpdate(u) === game) || null;
}

export function updateText(update: GameUpdate) {
  const percent = update.progress == null ? '' : `${Math.floor(update.progress * 100)}\u00a0%`;
  const speed = update.state === 'downloading' && update.speed ? `${formatBytes(update.speed)}/s` : '';
  const left = update.state === 'downloading' ? remainingTime(update) : '';
  return [updateStateLabel(update.state), percent, speed, left && t('updates.remaining', { time: left })].filter(Boolean).join(' · ');
}

export function updatesSummary() {
  const active = state.updates.filter(isUpdating);
  if (!active.length) return tCount(state.updates.length, 'updates.game_one', 'storage.games_count');
  const [first] = active;
  const percent = first.progress == null ? updateStateLabel(first.state) : `${Math.floor(first.progress * 100)}\u00a0%`;
  return `${first.title} : ${percent}`;
}

// Sur la jaquette : une barre pendant le téléchargement, sinon un mot
export function decorateUpdates() {
  document.querySelectorAll<HTMLElement>('#gameRail .poster-update').forEach((el) => el.remove());
  if (!state.updates.length) return;
  const items = getVisibleItems();
  state.updates.forEach((update) => {
    const game = gameOfUpdate(update);
    const index = game ? items.findIndex((item) => item.game === game) : -1;
    // Une grande bibliothèque n'a dans la page que les jaquettes proches de l'écran
    const card = index < 0 ? null : cardAt(index);
    if (!card) return;
    const share = update.progress == null ? null : Math.floor(update.progress * 100);
    const word = share != null && update.state !== 'available' ? `${share}\u00a0%` : update.state === 'available' ? t('updates.badge_available') : updateStateLabel(update.state);
    card.insertAdjacentHTML(
      'beforeend',
      `<span class="poster-update">${escapeHtml(word)}${
        share != null && update.state !== 'available' ? `<i><b style="width:${share}%"></b></i>` : ''
      }</span>`
    );
  });
}

export function renderHeroUpdate() {
  const current = getVisibleItems()[state.selectedIndex];
  const update = current && updateOfGame(current.game);
  const tag = document.getElementById('heroUpdate');
  tag!.hidden = !update;
  tag!.textContent = update ? updateText(update) : '';
}

export function applyUpdates(updates: GameUpdate[]) {
  const before = state.updates;
  state.updates = updates || [];
  const done = before.filter((old) => isUpdating(old) && !state.updates.some((u) => u.game_id === old.game_id));
  done.forEach((old) => {
    const game = gameOfUpdate(old);
    const installed = game && state.games.includes(game) ? game : null;
    showToast(old.new_install ? t('updates.installed_toast', { title: old.title }) : t('updates.updated_toast', { title: old.title }), false, {
      kind: 'update',
      thumb: (game && game.cover_data_url) || null,
      ...(installed
        ? {
            actionLabel: t('hero.play'),
            onAction: () => launchGame(installed)
          }
        : {})
    });
  });
  renderHeader();
  decorateUpdates();
  renderHeroUpdate();
  if (state.quickMenu.open && state.quickMenu.page === 'main') renderQuickMenu();
  if (state.settings.mode === 'updates') renderSettings();
  if (done.some((old) => old.new_install)) refreshLibraryQuietly();
}

// Un jeu vient d'être installé : il rejoint la bibliothèque tout seul
async function refreshLibraryQuietly() {
  try {
    const payload = await invokeBackend('rescan_library');
    if (payload) applyLibrarySettingsUpdate(payload);
  } catch (_) {}
}

async function openStoreDownloads(update: GameUpdate) {
  const store = state.stores.find((s) => s.id === update.store);
  try {
    await invokeBackend('open_store_downloads', { store: update.store });
    if (state.usingPad) await invokeBackend('set_pointer', { on: true });
    showToast(
      t('updates.opening_store', {
        store: store ? store.name : t('updates.store_fallback'),
        help: state.usingPad ? pointerHelpText() : ''
      }),
      false,
      { kind: 'update' }
    );
  } catch (err) {
    showToast(String(err), true);
  }
}

export function getUpdatesSettings() {
  return [
    {
      label: t('quick.updates'),
      note: state.updates.length
        ? t('updates.note_active')
        : t('updates.note_empty'),
      rows: state.updates.map((update) => {
        const game = gameOfUpdate(update);
        const size = update.total ? formatBytes(update.total) : '';
        return {
          label: update.title,
          hint: [updateText(update), size].filter(Boolean).join(' · '),
          poster: game ? game.cover_data_url || '' : null,
          share: update.state === 'available' ? null : update.progress,
          run: () => openStoreDownloads(update)
        };
      })
    }
  ];
}
