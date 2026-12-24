/* Écran Stockage : répartition par disque, graphique interactif et jeux triés par taille */
import { invokeBackend } from './backend.js';
import { padHintsHtml } from './controller-help.js';
import { refreshGlyphs, showToast } from './feedback.js';
import { escapeHtml, formatBytes } from './format.js';
import { openGameHub } from './game-hub.js';
import { expectChange } from './new-games.js';
import { openConfirmModal } from './confirm.js';
import { getIntlLocale, t, tCount } from './i18n.js';
import { closeSettings, leaveSettings, refreshSettings } from './settings.js';
import { hasTauri, state } from './state.js';
import type { SettingsCategory, StorageGame, StorageData } from './types.js';

const PALETTE = [
  '#7db4ff',
  '#6fd3a5',
  '#f2c14e',
  '#ff9478',
  '#c1a3ff',
  '#5fd4e8',
  '#ff7eb6',
  '#a6e22e'
];
const OTHER_GAMES_COLOR = '#687387';
const SYSTEM_COLOR = 'rgba(255,255,255,0.28)';
const FREE_COLOR = 'rgba(255,255,255,0.14)';

const DONUT_RADIUS = 86;
const DONUT_CIRCUMFERENCE = 2 * Math.PI * DONUT_RADIUS;
const TOP_SLICES = 8;

const DEMO_GB = [68.4, 94.2, 42.7, 21.5, 118.6, 54.1, 31.8, 15.3, 82.0, 12.4, 27.6, 48.9];

function ensureStorageState() {
  if (!state.storage) {
    state.storage = {
      loading: false,
      loaded: false,
      data: null,
      drive: 'all',
      focusZone: 'list', // 'top' : disques, vue du graphique et Actualiser
      topIndex: 0,
      focusIndex: 0,
      mode: 'games',
      error: null
    };
  }
  return state.storage;
}

function normalizeDriveKey(raw: unknown) {
  const s = String(raw || '').trim();
  if (!s) return '';
  const m = s.match(/^([A-Za-z]):/);
  return m ? `${m[1].toUpperCase()}:\\` : s;
}

function hashString(str: string) {
  let h = 2166136261;
  for (let i = 0; i < str.length; i++) {
    h ^= str.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return Math.abs(h);
}

function buildDemoStorageOverview() {
  const sourceGames = Array.isArray(state.games) ? state.games : [];
  const games = sourceGames.map((g, idx) => {
    const h = hashString(String(g.id || g.title || idx));
    const baseGb = DEMO_GB[(idx + h) % DEMO_GB.length];
    const jitter = ((h % 19) - 9) * 0.25;
    const sizeBytes = Math.max(1.2, baseGb + jitter) * 1000 * 1000 * 1000;
    const slug = String(g.title || `Game${idx}`).replace(/[^a-zA-Z0-9 _-]/g, '').trim() || `Game${idx}`;
    return {
      game_id: g.id,
      title: g.title || t('storage.untitled_game'),
      store_id: g.store_id || '',
      store_name: g.store_name || g.store_id || t('storage.game_fallback'),
      size_bytes: Math.round(sizeBytes),
      drive: 'C:\\',
      install_dir: `C:\\Games\\${slug}`,
      cover_data_url: g.cover_data_url || g.hero_data_url || ''
    };
  });
  games.sort((a, b) => b.size_bytes - a.size_bytes);
  const gamesBytes = games.reduce((sum, g) => sum + g.size_bytes, 0);
  const totalBytes = Math.max(1000 * 1000 * 1000 * 1000, Math.round(gamesBytes * 2.1));
  const systemBytes = Math.round(142 * 1000 * 1000 * 1000);
  const usedBytes = Math.min(totalBytes - 48 * 1000 * 1000 * 1000, gamesBytes + systemBytes);
  const freeBytes = Math.max(0, totalBytes - usedBytes);
  return {
    drives: [
      {
        mount: 'C:\\',
        label: t('storage.demo_drive_label'),
        total_bytes: totalBytes,
        free_bytes: freeBytes,
        used_bytes: usedBytes,
        games_bytes: gamesBytes,
        game_count: games.length
      }
    ],
    games,
    total_games_bytes: gamesBytes
  };
}

/** La réponse du moteur, ou les anciens noms des mêmes champs */
type RawOverview = { games?: Record<string, any>[]; drives?: Record<string, any>[]; total_games_bytes?: number };
type StorageView = ReturnType<typeof getStorageViewModel>;

function normalizeOverview(raw: RawOverview | null): StorageData {
  if (!raw || typeof raw !== 'object') return { drives: [], games: [], total_games_bytes: 0 };
  const gameLookup = new Map((state.games || []).map((g) => [g.id, g]));

  const games = (Array.isArray(raw.games) ? raw.games : [])
    .map((entry) => {
      const gameId = entry.game_id || entry.id || '';
      const lib = gameLookup.get(gameId);
      const installDir = entry.install_dir || (lib && lib.install_dir) || '';
      const drive = normalizeDriveKey(entry.drive || installDir);
      return {
        game_id: gameId,
        title: entry.title || (lib && lib.title) || t('storage.untitled_game'),
        store_id: entry.store_id || (lib && lib.store_id) || '',
        store_name: entry.store_name || (lib && lib.store_name) || entry.store_id || t('storage.game_fallback'),
        size_bytes: Math.max(0, Number(entry.size_bytes ?? entry.bytes ?? 0) || 0),
        drive,
        install_dir: installDir,
        cover_data_url: entry.cover_data_url || (lib && (lib.cover_data_url || lib.hero_data_url)) || ''
      };
    })
    .sort((a, b) => b.size_bytes - a.size_bytes);

  const drives = (Array.isArray(raw.drives) ? raw.drives : []).map((d) => {
    const mount = normalizeDriveKey(d.drive || d.mount || d.root || d.letter || d.path || '');
    const total = Math.max(0, Number(d.total_bytes || 0));
    const free = Math.max(0, Number(d.free_bytes ?? d.available_bytes ?? 0));
    const used = d.used_bytes != null ? Math.max(0, Number(d.used_bytes)) : Math.max(0, total - free);
    const driveGames = games.filter((g) => g.drive === mount);
    const gamesBytes = d.games_bytes != null ? Math.max(0, Number(d.games_bytes)) : driveGames.reduce((s, g) => s + g.size_bytes, 0);
    return {
      mount,
      label: d.label || d.name || '',
      total_bytes: total,
      free_bytes: free,
      used_bytes: used,
      games_bytes: gamesBytes,
      game_count: d.game_count != null ? Number(d.game_count) : driveGames.length
    };
  });

  const totalGamesBytes =
    raw.total_games_bytes != null
      ? Number(raw.total_games_bytes)
      : games.reduce((sum, g) => sum + g.size_bytes, 0);

  return { drives, games, total_games_bytes: totalGamesBytes };
}

export function isStorageCategory(category?: SettingsCategory) {
  return category ? Boolean(category.storage) : state.settings.page === 'storage';
}

export async function loadStorageOverview(force = false) {
  const st = ensureStorageState();
  if (st.loading) return st.data;
  if (!force && st.loaded && st.data) return st.data;

  st.loading = true;
  st.error = null;
  if (isStorageCategory()) refreshStorageView();

  try {
    const raw = hasTauri ? await invokeBackend('storage_overview') : buildDemoStorageOverview();
    st.data = normalizeOverview(raw);
    st.loaded = true;
    // Si le disque filtré n'existe plus, revenir à tous les disques
    if (st.drive !== 'all' && !st.data.drives.some((d) => d.mount === st.drive)) {
      st.drive = 'all';
      st.mode = 'games';
    }
    st.focusIndex = 0;
  } catch (err) {
    st.error = String(err);
    showToast(st.error, true);
  } finally {
    st.loading = false;
    if (state.settings.mode === 'global') refreshSettings();
  }
  return st.data;
}

// Les boutiques qui savent retirer un jeu (stores/uninstall.rs). Ni les ROM, ni les jeux ajoutés à la main
const CAN_UNINSTALL = ['steam', 'epic', 'gog', 'xbox', 'ubisoft', 'ea', 'battlenet', 'riot', 'rockstar', 'amazon'];
// Une icône, pas le mot : trois boutons de texte ne laissaient plus de place au nom du jeu
const TRASH_ICON =
  '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13M10 11v5M14 11v5"/></svg>';
const canUninstall = (game: StorageGame | null | undefined) => Boolean(game) && CAN_UNINSTALL.includes(game!.store_id);
const northHint = (game: StorageGame) => t(canUninstall(game) ? 'storage.uninstall' : 'common.open_folder');

/** Vesper ouvre le désinstalleur du jeu, ou sa boutique : c'est là que le jeu se retire vraiment */
function askUninstall(game: StorageGame) {
  openConfirmModal({
    title: t('storage.uninstall_title', { name: game.title }),
    message: t('storage.uninstall_message'),
    confirmLabel: t('storage.uninstall'),
    onConfirm: async () => {
      try {
        const opened = await invokeBackend('uninstall_game', { gameId: game.game_id });
        expectChange();
        if (opened === 'store') showToast(t('storage.uninstall_in_store', { store: game.store_name }));
      } catch (err) {
        showToast(String(err), true);
      }
    }
  });
}

function getStorageViewModel() {
  const st = ensureStorageState();
  const data = st.data || { drives: [], games: [], total_games_bytes: 0 };
  const drives = data.drives || [];
  const selectedDrive = st.drive === 'all' ? null : drives.find((d) => d.mount === st.drive) || null;
  const effectiveMode = selectedDrive && st.mode === 'disk' ? 'disk' : 'games';

  const games = selectedDrive
    ? (data.games || []).filter((g) => g.drive === selectedDrive.mount)
    : (data.games || []);

  const gamesTotal = games.reduce((sum, g) => sum + g.size_bytes, 0);
  const largestGameBytes = games.length ? Math.max(1, games[0].size_bytes) : 1;

  // Regrouper la capacité disque pour la barre d'espace libre
  const capacity = selectedDrive
    ? {
        label: selectedDrive.label ? `${selectedDrive.mount} (${selectedDrive.label})` : selectedDrive.mount,
        total: selectedDrive.total_bytes,
        used: selectedDrive.used_bytes,
        free: selectedDrive.free_bytes,
        games: gamesTotal
      }
    : drives.reduce(
        (acc, d) => ({
          label: drives.length > 1 ? t('storage.drives_count', { count: drives.length }) : (d.label ? `${d.mount} (${d.label})` : d.mount || t('storage.drives')),
          total: acc.total + d.total_bytes,
          used: acc.used + d.used_bytes,
          free: acc.free + d.free_bytes,
          games: gamesTotal
        }),
        { label: t('storage.drives'), total: 0, used: 0, free: 0, games: gamesTotal }
      );

  // Construction des parts du graphique en anneau
  const slices: { key: string; gameId: string | null; label: string; bytes: number; color: string; kind: string }[] = [];
  const topGames = games.slice(0, TOP_SLICES);
  const restGames = games.slice(TOP_SLICES);

  topGames.forEach((g, idx) => {
    if (g.size_bytes <= 0) return;
    slices.push({
      key: String(idx),
      gameId: g.game_id,
      label: g.title,
      bytes: g.size_bytes,
      color: PALETTE[idx % PALETTE.length],
      kind: 'game'
    });
  });

  if (restGames.length) {
    const restBytes = restGames.reduce((sum, g) => sum + g.size_bytes, 0);
    if (restBytes > 0) {
      slices.push({
        key: 'other',
        gameId: null,
        label: t('storage.other_games', { count: restGames.length }),
        bytes: restBytes,
        color: OTHER_GAMES_COLOR,
        kind: 'other'
      });
    }
  }

  if (effectiveMode === 'disk' && selectedDrive) {
    const systemBytes = Math.max(0, selectedDrive.used_bytes - gamesTotal);
    if (systemBytes > 0) {
      slices.push({
        key: 'system',
        gameId: null,
        label: t('storage.system_and_other'),
        bytes: systemBytes,
        color: SYSTEM_COLOR,
        kind: 'system'
      });
    }
    if (selectedDrive.free_bytes > 0) {
      slices.push({
        key: 'free',
        gameId: null,
        label: t('storage.free_space'),
        bytes: selectedDrive.free_bytes,
        color: FREE_COLOR,
        kind: 'free'
      });
    }
  }

  const slicesSum = slices.reduce((sum, s) => sum + s.bytes, 0);
  const chartTotal = effectiveMode === 'disk' && selectedDrive ? Math.max(selectedDrive.total_bytes, slicesSum) : slicesSum;

  const focusedIdx = games.length ? Math.max(0, Math.min(games.length - 1, st.focusIndex)) : -1;
  // Sans jeu, il ne reste que la barre du haut
  const topFocused = state.settings.zone === 'rows' && (st.focusZone === 'top' || focusedIdx < 0);
  const listFocused = state.settings.zone === 'rows' && !topFocused;
  const focusedGame = listFocused ? games[focusedIdx] : null;

  return {
    st,
    drives,
    selectedDrive,
    effectiveMode,
    games,
    gamesTotal,
    largestGameBytes,
    capacity,
    slices,
    chartTotal,
    focusedIdx,
    topFocused,
    listFocused,
    focusedGame
  };
}

function formatShare(bytes: number, total: number) {
  if (!total || bytes <= 0) return '0 %';
  const pct = (bytes * 100) / total;
  if (pct < 1) return '< 1 %';
  return `${pct.toLocaleString(getIntlLocale(), { maximumFractionDigits: pct < 10 ? 1 : 0 })} %`;
}

function centerCopy(vm: StorageView) {
  if (vm.focusedGame) {
    return {
      val: formatBytes(vm.focusedGame.size_bytes),
      sub: `${formatShare(vm.focusedGame.size_bytes, vm.chartTotal)} ${vm.effectiveMode === 'disk' ? t('storage.of_disk') : t('storage.of_games')}`,
      name: vm.focusedGame.title
    };
  }
  const countLabel = tCount(vm.games.length, 'updates.game_one', 'storage.games_count');
  if (vm.effectiveMode === 'disk' && vm.selectedDrive) {
    return {
      val: formatBytes(vm.selectedDrive.used_bytes),
      sub: t('storage.of_total', { total: formatBytes(vm.selectedDrive.total_bytes) }),
      name: `${formatBytes(vm.gamesTotal)} · ${countLabel}`
    };
  }
  return {
    val: formatBytes(vm.gamesTotal),
    sub: countLabel,
    name: vm.selectedDrive ? vm.selectedDrive.mount : t('storage.all_drives')
  };
}

function activeSliceKeyFor(vm: StorageView) {
  if (!vm.listFocused || vm.focusedIdx < 0) return null;
  return vm.focusedIdx < TOP_SLICES ? String(vm.focusedIdx) : 'other';
}

function donutSvgHtml(vm: StorageView) {
  const activeKey = activeSliceKeyFor(vm);
  const center = centerCopy(vm);
  let offset = 0;
  const arcs = vm.chartTotal > 0
    ? vm.slices
        .map((slice) => {
          const frac = slice.bytes / vm.chartTotal;
          const arcLen = frac * DONUT_CIRCUMFERENCE;
          const gap = vm.slices.length > 1 ? Math.min(2.2, arcLen * 0.25) : 0;
          const dashLen = Math.max(0.6, arcLen - gap);
          const dashOffset = -offset;
          offset += arcLen;
          const isActive = activeKey === slice.key;
          const interactive = slice.kind === 'game' || slice.kind === 'other';
          return `<circle
            class="storage-slice ${isActive ? 'active' : ''} ${interactive ? 'is-interactive' : ''}"
            cx="120"
            cy="120"
            r="${DONUT_RADIUS}"
            fill="none"
            stroke="${slice.color}"
            stroke-width="${isActive ? 32 : 28}"
            stroke-dasharray="${dashLen.toFixed(2)} ${(DONUT_CIRCUMFERENCE - dashLen).toFixed(2)}"
            stroke-dashoffset="${dashOffset.toFixed(2)}"
            data-storage-slice="${escapeHtml(slice.key)}"
            ${slice.gameId ? `data-storage-game="${escapeHtml(slice.gameId)}"` : ''}
          ><title>${escapeHtml(`${slice.label} — ${formatBytes(slice.bytes)} (${formatShare(slice.bytes, vm.chartTotal)})`)}</title></circle>`;
        })
        .join('')
    : '';

  return `
    <div class="storage-donut-wrap">
      <svg class="storage-donut" viewBox="0 0 240 240" role="img" aria-label="${escapeHtml(t('storage.chart_aria'))}">
        <circle class="storage-ring-bg" cx="120" cy="120" r="${DONUT_RADIUS}" fill="none" stroke="rgba(255,255,255,0.08)" stroke-width="28" />
        <g transform="rotate(-90 120 120)">${arcs}</g>
      </svg>
      <div class="storage-donut-center">
        <strong class="storage-center-val mono" data-storage-center-val>${escapeHtml(center.val)}</strong>
        <span class="storage-center-sub" data-storage-center-sub>${escapeHtml(center.sub)}</span>
        <span class="storage-center-name" data-storage-center-name>${escapeHtml(center.name)}</span>
      </div>
    </div>`;
}

function legendHtml(vm: StorageView) {
  if (!vm.slices.length) return '';
  const activeKey = activeSliceKeyFor(vm);
  const items = vm.slices
    .slice(0, 11)
    .map((slice) => {
      const interactive = slice.kind === 'game' || slice.kind === 'other';
      const isActive = activeKey === slice.key;
      return `<button type="button" class="storage-legend-item ${isActive ? 'active' : ''}" ${
        interactive ? `data-storage-slice="${escapeHtml(slice.key)}"` : 'disabled'
      }>
        <span class="storage-dot" style="background:${slice.color}"></span>
        <span class="storage-legend-label">${escapeHtml(slice.label)}</span>
        <span class="storage-legend-val mono">${escapeHtml(formatBytes(slice.bytes))}</span>
      </button>`;
    })
    .join('');
  return `<div class="storage-legend">${items}</div>`;
}

function driveSpaceBarHtml(vm: StorageView) {
  const { capacity } = vm;
  if (!capacity.total) return '';
  const gamesPct = Math.min(100, (capacity.games * 100) / capacity.total);
  const sysBytes = Math.max(0, capacity.used - capacity.games);
  const sysPct = Math.min(100 - gamesPct, (sysBytes * 100) / capacity.total);
  return `
    <div class="storage-drive-bar">
      <div class="storage-drive-bar-head">
        <strong>${escapeHtml(capacity.label)}</strong>
        <span class="mono">${escapeHtml(t('storage.free_of_total', { free: formatBytes(capacity.free), total: formatBytes(capacity.total) }))}</span>
      </div>
      <div class="storage-drive-track" aria-hidden="true">
        <i class="seg-games" style="width:${gamesPct.toFixed(1)}%"></i>
        <i class="seg-sys" style="width:${sysPct.toFixed(1)}%"></i>
      </div>
      <div class="storage-drive-bar-meta">
        <span>${escapeHtml(t('storage.games_label'))} <strong class="mono">${escapeHtml(formatBytes(capacity.games))}</strong></span>
        <span>${escapeHtml(t('storage.system_label'))} <strong class="mono">${escapeHtml(formatBytes(sysBytes))}</strong></span>
      </div>
    </div>`;
}

export function storagePanelHtml() {
  const st = ensureStorageState();
  if (!st.loaded && !st.loading) {
    loadStorageOverview(false);
  }
  if (st.loading && !st.data) {
    return `
      <div class="storage-panel is-loading">
        <p class="set-note">${escapeHtml(t('storage.analyzing'))}</p>
      </div>`;
  }
  if (st.error && !st.data) {
    return `
      <div class="storage-panel is-error">
        <p class="set-note">${escapeHtml(st.error)}</p>
        <button type="button" class="btn-secondary btn-compact" data-storage-refresh="1">${escapeHtml(t('storage.retry'))}</button>
      </div>`;
  }

  const vm = getStorageViewModel();

  const drivePillsHtml = [
    `<button type="button" class="storage-pill ${st.drive === 'all' ? 'active' : ''}" data-storage-drive="all" aria-pressed="${st.drive === 'all'}">${escapeHtml(t('storage.all_drives'))}</button>`,
    ...vm.drives.map((d) => {
      const active = st.drive === d.mount;
      const caption = d.label ? `${d.mount} ${d.label}` : d.mount;
      return `<button type="button" class="storage-pill ${active ? 'active' : ''}" data-storage-drive="${escapeHtml(d.mount)}" aria-pressed="${active}">${escapeHtml(caption)}</button>`;
    })
  ].join('');

  const modeToggleHtml = vm.selectedDrive
    ? `<div class="storage-mode-toggle" role="group" aria-label="${escapeHtml(t('storage.chart_mode_aria'))}">
        <button type="button" class="storage-mode-btn ${vm.effectiveMode === 'games' ? 'active' : ''}" data-storage-mode="games" aria-pressed="${vm.effectiveMode === 'games'}">${escapeHtml(t('storage.mode_games'))}</button>
        <button type="button" class="storage-mode-btn ${vm.effectiveMode === 'disk' ? 'active' : ''}" data-storage-mode="disk" aria-pressed="${vm.effectiveMode === 'disk'}">${escapeHtml(t('storage.mode_disk'))}</button>
      </div>`
    : '';

  const listHtml = vm.games.length
    ? vm.games
        .map((game, idx) => {
          const color = idx < TOP_SLICES ? PALETTE[idx % PALETTE.length] : OTHER_GAMES_COLOR;
          const focused = vm.listFocused && idx === vm.focusedIdx;
          const pct = Math.max(2, (game.size_bytes * 100) / vm.largestGameBytes);
          const initial = (game.title.trim()[0] || '?').toUpperCase();
          return `
            <div class="storage-row ${focused ? 'focused-row' : ''}" role="button" tabindex="0" data-storage-game="${escapeHtml(game.game_id)}" data-storage-idx="${idx}">
              <span class="storage-dot" style="background:${color}"></span>
              <span class="storage-thumb">
                ${
                  game.cover_data_url
                    ? `<img src="${escapeHtml(game.cover_data_url)}" alt="" loading="lazy" />`
                    : `<span class="storage-thumb-fallback">${escapeHtml(initial)}</span>`
                }
              </span>
              <span class="storage-meta">
                <span class="storage-title">${escapeHtml(game.title)}</span>
                <span class="storage-badges">
                  <span class="storage-badge">${escapeHtml(game.store_name || game.store_id || t('storage.game_fallback'))}</span>
                  ${game.drive ? `<span class="storage-badge drive mono">${escapeHtml(game.drive)}</span>` : ''}
                </span>
                <span class="storage-bar-track"><i style="width:${pct.toFixed(1)}%;background:${color}"></i></span>
              </span>
              <span class="storage-size mono">${escapeHtml(formatBytes(game.size_bytes))}</span>
              <span class="storage-row-actions">
                <button type="button" class="storage-open-btn" data-storage-open="${escapeHtml(game.game_id)}" tabindex="-1">${escapeHtml(t('hero.hub'))}</button>
                ${
                  game.install_dir
                    ? `<button type="button" class="storage-folder-btn" data-storage-folder="${escapeHtml(game.install_dir)}" tabindex="-1">${escapeHtml(t('storage.folder'))}</button>`
                    : ''
                }
                ${
                  canUninstall(game)
                    ? `<button type="button" class="storage-folder-btn storage-trash-btn" data-storage-uninstall="${escapeHtml(game.game_id)}" tabindex="-1" aria-label="${escapeHtml(t('storage.uninstall'))}" title="${escapeHtml(t('storage.uninstall'))}">${TRASH_ICON}</button>`
                    : ''
                }
              </span>
            </div>`;
        })
        .join('')
    : `<p class="set-note">${escapeHtml(t('storage.no_games'))}</p>`;

  return `
    <div class="storage-panel">
      <div class="storage-topbar">
        <div class="storage-drives">${drivePillsHtml}</div>
        <div class="storage-topbar-right">
          ${modeToggleHtml}
          <button type="button" class="storage-refresh-btn" data-storage-refresh="1" ${st.loading ? 'disabled' : ''}>${escapeHtml(
            st.loading ? t('storage.analyzing_short') : t('storage.refresh')
          )}</button>
        </div>
      </div>

      <div class="storage-body">
        <div class="storage-chart-col">
          ${donutSvgHtml(vm)}
          ${legendHtml(vm)}
          ${driveSpaceBarHtml(vm)}
        </div>
        <div class="storage-list-col">
          <div class="storage-list">${listHtml}</div>
        </div>
      </div>
    </div>`;
}

export function refreshStorageView() {
  if (!isStorageCategory()) return;
  const container = document.getElementById('settingsRows');
  if (!container) return;
  const prevScroll = container.querySelector<HTMLElement>('.storage-list')?.scrollTop || 0;
  container.innerHTML = storagePanelHtml();
  const nextList = container.querySelector<HTMLElement>('.storage-list');
  if (nextList && prevScroll) nextList.scrollTop = prevScroll;
  focusStorageTopbar();
  refreshGlyphs();
}

const topbarButtons = () => [...document.querySelectorAll<HTMLButtonElement>('#settingsRows .storage-topbar button')];

/** Les boutons propres au Stockage, dans la barre du bas des Réglages : toujours à l'écran */
function showStorageHints() {
  const el = document.getElementById('settingsStorageHints');
  if (!el) return;
  const vm = isStorageCategory() ? getStorageViewModel() : null;
  const game = vm && vm.listFocused ? vm.games[vm.focusedIdx] : null;
  el.hidden = !vm || !vm.games.length;
  const html = el.hidden ? '' : padHintsHtml([...(game ? [['north', northHint(game)]] : []), ['west', t('storage.switch_drive')]]);
  if (el.dataset.html === html) return;
  el.dataset.html = html;
  el.innerHTML = html;
  refreshGlyphs();
}

/** Marque le bouton choisi dans la barre du haut, s'il y en a un */
export function focusStorageTopbar() {
  showStorageHints();
  const st = ensureStorageState();
  const buttons = topbarButtons();
  if (!buttons.length) return;
  const { topFocused } = getStorageViewModel();
  st.topIndex = Math.max(0, Math.min(buttons.length - 1, st.topIndex || 0));
  buttons.forEach((el, idx) => {
    const focused = topFocused && idx === st.topIndex;
    el.classList.toggle('focused-row', focused);
    if (focused && typeof el.scrollIntoView === 'function') el.scrollIntoView({ block: 'nearest' });
  });
}

/** Place du disque affiché dans la barre du haut : « Tous » d'abord, puis chaque disque */
function shownDriveIndex() {
  const st = ensureStorageState();
  const drives = (st.data && st.data.drives) || [];
  return drives.findIndex((d) => d.mount === st.drive) + 1;
}

function handleTopbarNav(action: string) {
  const st = ensureStorageState();
  const buttons = topbarButtons();
  if (!buttons.length) {
    // Analyse ratée : seul « Réessayer » est à l'écran
    if (action === 'confirm') loadStorageOverview(true);
    return;
  }
  if (action === 'left' || action === 'right') {
    st.topIndex! += action === 'right' ? 1 : -1;
    focusStorageTopbar();
  } else if (action === 'confirm') {
    st.focusZone = 'top';
    handleStorageClick({ target: buttons[st.topIndex!] } as unknown as MouseEvent);
  } else if (action === 'down' && getStorageViewModel().games.length) {
    st.focusZone = 'list';
    refreshStorageView();
  }
}

function updateStorageFocusInPlace() {
  const container = document.getElementById('settingsRows');
  if (!container || !container.querySelector<HTMLElement>('.storage-panel')) {
    refreshStorageView();
    return;
  }
  const vm = getStorageViewModel();
  const activeKey = activeSliceKeyFor(vm);
  const center = centerCopy(vm);

  focusStorageTopbar();
  container.querySelectorAll<HTMLElement>('.storage-row[data-storage-idx]').forEach((el) => {
    const idx = Number(el.getAttribute('data-storage-idx'));
    const focused = vm.listFocused && idx === vm.focusedIdx;
    el.classList.toggle('focused-row', focused);
    if (focused && typeof el.scrollIntoView === 'function') {
      el.scrollIntoView({ block: 'nearest' });
    }
  });

  container.querySelectorAll<HTMLElement>('.storage-slice[data-storage-slice]').forEach((el) => {
    const key = el.getAttribute('data-storage-slice');
    const isActive = activeKey === key;
    el.classList.toggle('active', isActive);
    el.setAttribute('stroke-width', isActive ? '32' : '28');
  });

  container.querySelectorAll<HTMLElement>('.storage-legend-item[data-storage-slice]').forEach((el) => {
    const key = el.getAttribute('data-storage-slice');
    el.classList.toggle('active', activeKey === key);
  });

  const valEl = container.querySelector<HTMLElement>('[data-storage-center-val]');
  const subEl = container.querySelector<HTMLElement>('[data-storage-center-sub]');
  const nameEl = container.querySelector<HTMLElement>('[data-storage-center-name]');
  if (valEl) valEl.textContent = center.val;
  if (subEl) subEl.textContent = center.sub;
  if (nameEl) nameEl.textContent = center.name;
}

function cycleDriveFilter(delta = 1) {
  const st = ensureStorageState();
  const drives = (st.data && st.data.drives) || [];
  const choices = ['all', ...drives.map((d) => d.mount)];
  if (choices.length <= 1) return;
  const idx = choices.indexOf(st.drive);
  const next = choices[(idx + delta + choices.length) % choices.length];
  st.drive = next;
  if (next === 'all') st.mode = 'games';
  st.topIndex = shownDriveIndex();
  st.focusIndex = 0;
  refreshStorageView();
}

async function openInstallFolder(installDir: string | null) {
  if (!installDir) {
    showToast(t('storage.folder_not_found'));
    return;
  }
  if (!hasTauri) {
    showToast(t('storage.folder_preview', { dir: installDir }));
    return;
  }
  try {
    await invokeBackend('open_game_folder', { installDir });
  } catch (err) {
    showToast(String(err), true);
  }
}

export function handleStorageNav(action: string) {
  const st = ensureStorageState();
  const vm = getStorageViewModel();

  if (action === 'cancel') {
    st.focusZone = 'list';
    leaveSettings();
    return;
  }
  if (action === 'west') {
    cycleDriveFilter(1);
    return;
  }
  if (vm.topFocused) {
    handleTopbarNav(action);
    return;
  }
  if (action === 'left' || action === 'right') {
    if (vm.selectedDrive) {
      st.mode = st.mode === 'disk' ? 'games' : 'disk';
      refreshStorageView();
    }
    return;
  }
  if (action === 'up' && vm.focusedIdx === 0) {
    st.focusZone = 'top';
    st.topIndex = shownDriveIndex();
    refreshStorageView();
    return;
  }
  if (action === 'up' || action === 'down') {
    const next = Math.max(0, Math.min(vm.games.length - 1, st.focusIndex + (action === 'down' ? 1 : -1)));
    if (next !== st.focusIndex) {
      st.focusIndex = next;
      updateStorageFocusInPlace();
    }
    return;
  }
  if (action === 'lt' || action === 'rt') {
    const next = Math.max(0, Math.min(vm.games.length - 1, st.focusIndex + (action === 'rt' ? 6 : -6)));
    if (next !== st.focusIndex) {
      st.focusIndex = next;
      updateStorageFocusInPlace();
    }
    return;
  }
  const focused = vm.games[vm.focusedIdx];
  if (!focused) return;

  if (action === 'north' && canUninstall(focused)) {
    askUninstall(focused);
  } else if (action === 'north') {
    openInstallFolder(focused.install_dir);
  } else if (action === 'confirm') {
    if (focused.game_id) {
      closeSettings();
      openGameHub(focused.game_id);
    }
  }
}

export function handleStorageClick(e: Pick<MouseEvent, 'target' | 'stopPropagation'>) {
  const target = e && e.target;
  if (!target || typeof (target as HTMLElement).closest !== 'function') return false;
  const st = ensureStorageState();

  const folderBtn = (target as HTMLElement).closest<HTMLElement>('[data-storage-folder]');
  if (folderBtn) {
    e.stopPropagation();
    openInstallFolder(folderBtn.getAttribute('data-storage-folder'));
    return true;
  }

  const uninstallBtn = (target as HTMLElement).closest<HTMLElement>('[data-storage-uninstall]');
  if (uninstallBtn) {
    e.stopPropagation();
    const id = uninstallBtn.getAttribute('data-storage-uninstall');
    const game = getStorageViewModel().games.find((g) => g.game_id === id);
    if (game) askUninstall(game);
    return true;
  }

  const openBtn = (target as HTMLElement).closest<HTMLElement>('[data-storage-open]');
  if (openBtn) {
    e.stopPropagation();
    const gameId = openBtn.getAttribute('data-storage-open');
    if (gameId) {
      closeSettings();
      openGameHub(gameId);
    }
    return true;
  }

  const refreshBtn = (target as HTMLElement).closest<HTMLElement>('[data-storage-refresh]');
  if (refreshBtn) {
    loadStorageOverview(true);
    return true;
  }

  const driveBtn = (target as HTMLElement).closest<HTMLElement>('[data-storage-drive]');
  if (driveBtn) {
    const drive = driveBtn.getAttribute('data-storage-drive') || 'all';
    st.drive = drive;
    if (drive === 'all') st.mode = 'games';
    st.topIndex = shownDriveIndex();
    st.focusIndex = 0;
    refreshStorageView();
    return true;
  }

  const modeBtn = (target as HTMLElement).closest<HTMLElement>('[data-storage-mode]');
  if (modeBtn) {
    st.mode = modeBtn.getAttribute('data-storage-mode') === 'disk' ? 'disk' : 'games';
    refreshStorageView();
    return true;
  }

  const sliceEl = (target as HTMLElement).closest<HTMLElement>('[data-storage-slice]');
  if (sliceEl) {
    const key = sliceEl.getAttribute('data-storage-slice');
    const vm = getStorageViewModel();
    if (key === 'other' && vm.games.length > TOP_SLICES) {
      state.settings.zone = 'rows';
      st.focusZone = 'list';
      st.focusIndex = TOP_SLICES;
      updateStorageFocusInPlace();
      return true;
    }
    const idx = Number(key);
    if (Number.isInteger(idx) && idx >= 0 && idx < vm.games.length) {
      state.settings.zone = 'rows';
      st.focusZone = 'list';
      st.focusIndex = idx;
      updateStorageFocusInPlace();
      return true;
    }
    return false;
  }

  const rowEl = (target as HTMLElement).closest<HTMLElement>('[data-storage-idx]');
  if (rowEl) {
    const idx = Number(rowEl.getAttribute('data-storage-idx'));
    const vm = getStorageViewModel();
    if (!Number.isInteger(idx) || idx < 0 || idx >= vm.games.length) return false;
    const alreadyFocused = vm.listFocused && st.focusIndex === idx;
    state.settings.zone = 'rows';
    st.focusZone = 'list';
    st.focusIndex = idx;
    updateStorageFocusInPlace();
    if (alreadyFocused && vm.games[idx].game_id) {
      closeSettings();
      openGameHub(vm.games[idx].game_id);
    }
    return true;
  }

  return false;
}
