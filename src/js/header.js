/* En-tête et image du profil */
import { AVATARS } from './constants.js';
import { escapeHtml, safeColor } from './format.js';
import { getVisibleGames, hasActiveLibraryFilters } from './games.js';
import { isNoTvMode, renderSystemBatteryHeader } from './handheld.js';
import { renderAddGameBadge, renderStoreTabs } from './home.js';
import { t } from './i18n.js';
import { state } from './state.js';

export function renderHeader() {
  const inHeader = state.zone === 'header';
  document.querySelectorAll('[data-screen]').forEach((btn) => {
    const active = btn.getAttribute('data-screen') === state.screen;
    btn.classList.toggle('active', active);
    btn.setAttribute('aria-current', active ? 'page' : 'false');
  });
  getHeaderButtons().forEach((btn, idx) => {
    btn.classList.toggle('nav-focus', inHeader && idx === state.headerIndex);
  });
  document.querySelector('.tv-stage').classList.toggle('header-focus', inHeader);

  const avatar = document.getElementById('btnProfile');
  const face = avatarHtml();
  // Sans recréer l'image à chaque déplacement
  if (avatar.dataset.face !== face) {
    avatar.dataset.face = face;
    avatar.innerHTML = face;
  }
  avatar.style.background = safeColor(state.profile.color);
  document.getElementById('btnMusic').hidden = !(state.music.installed || state.music.now);
  const updatesBtn = document.getElementById('btnUpdates');
  updatesBtn.hidden = !state.updates.length;
  updatesBtn.textContent = t('header.updates_count', { count: state.updates.length });
  avatar.title = t('header.profile_of', { name: state.profile.name });
  avatar.setAttribute('aria-label', avatar.title);

  const searchBtn = document.getElementById('btnSearch');
  if (searchBtn) searchBtn.hidden = state.screen === 'library';

  const filtersBtn = document.getElementById('btnFilters');
  if (filtersBtn) {
    filtersBtn.hidden = state.screen !== 'library';
    const f = state.libraryFilters || {};
    const activeCount = [f.status, f.collection, f.genre, f.duration, f.controller, f.unplayed].filter(Boolean).length;
    filtersBtn.textContent = state.batchMode
      ? t('header.selection_count', { count: state.batchSelectedIds.size })
      : activeCount > 0
        ? t('header.filters_count', { count: activeCount })
        : t('header.filters');
    filtersBtn.classList.toggle('is-active', activeCount > 0 || state.batchMode);
  }

  renderStoreTabs();
  renderAddGameBadge();

  const appUpdateBtn = document.getElementById('btnAppUpdate');
  if (appUpdateBtn) {
    const ready = Boolean(state.appUpdate && state.appUpdate.state === 'ready');
    appUpdateBtn.hidden = !ready;
    appUpdateBtn.textContent = t('header.update_app');
    appUpdateBtn.title =
      ready && state.appUpdate.version
        ? t('appupdate.restart_to_install', { version: state.appUpdate.version }).trim()
        : t('header.update_app');
    appUpdateBtn.disabled = Boolean(state.busyMessage);
  }

  const isTv = Boolean(state.tvStatus && state.tvStatus.tv_mode_active);
  const isStream = Boolean(state.tvStatus && state.tvStatus.stream_mode_active);
  const noTvMode = isNoTvMode();
  const switchBtn = document.getElementById('btnToggleTvMode');
  switchBtn.hidden = noTvMode && !isTv;
  switchBtn.textContent =
    state.busyMessage || (isStream ? t('header.quit_stream') : isTv ? t('header.return_desk') : t('header.switch_tv'));
  switchBtn.classList.toggle('active-tv', isTv);
  switchBtn.disabled = Boolean(state.busyMessage);
  renderSystemBatteryHeader();

  document
    .getElementById('recoveryBanner')
    .classList.toggle('visible', Boolean(state.tvStatus && state.tvStatus.pending_crash_recovery));
}

export function getHeaderButtons() {
  const recovery = document.querySelector('.recovery-banner.visible [data-nav]');
  return Array.from(document.querySelectorAll('#tvHeader [data-nav]:not([hidden])')).concat(recovery || []);
}

function avatarSrc(avatar) {
  if (!avatar) return null;
  if (avatar.startsWith('game:')) {
    const game = state.games.find((g) => g.id === avatar.slice(5));
    return (game && game.cover_data_url) || null;
  }
  return AVATARS.includes(avatar) ? `assets/avatars/${avatar}.svg` : null;
}

// Image du profil, ou l'initiale du nom
export function avatarHtml(profile = state.profile) {
  const src = avatarSrc(profile.avatar);
  return src
    ? `<img src="${escapeHtml(src)}" alt="" />`
    : escapeHtml((profile.name.trim()[0] || 'J').toUpperCase());
}

export function avatarChoices() {
  const drawn = AVATARS.map((name) => ({ value: name, thumb: avatarSrc(name) }));
  const games = getVisibleGames()
    .filter((g) => g.cover_data_url)
    .slice(0, 24)
    .map((g) => ({ value: `game:${g.id}`, thumb: g.cover_data_url, label: g.title }));
  return [{ value: null, label: t('header.avatar_initial') }, ...drawn, ...games];
}
