/* En-tête et image du profil */
import { openTitle } from './close-game.js';
import { AVATARS } from './constants.js';
import { dealsShown } from './deals.js';
import { escapeHtml, safeColor } from './format.js';
import { getVisibleGames } from './games.js';
import { isNoTvMode, renderSystemBatteryHeader } from './handheld.js';
import { renderAddGameBadge, renderStoreTabs } from './home.js';
import { renderDock } from './home-looks.js';
import { t } from './i18n.js';
import { renderGiftButton, renderGifts } from './free-games.js';
import { onPassTab } from './game-pass.js';
import { onLunaTab } from './luna.js';
import { onCloudTab } from './xcloud.js';
import { onGfnTab } from './gfn.js';
import { chosenOwnedStore, onOwnedTab, ownedStores } from './owned.js';
import { ownPicture } from './picture.js';
import { state } from './state.js';
import type { PickerImage } from './types.js';

export function renderHeader() {
  const inHeader = state.zone === 'header';
  document.querySelector<HTMLElement>('[data-screen="deals"]')!.hidden = !dealsShown();
  document.querySelectorAll<HTMLElement>('[data-screen]').forEach((btn) => {
    const active = btn.getAttribute('data-screen') === state.screen;
    btn.classList.toggle('active', active);
    btn.setAttribute('aria-current', active ? 'page' : 'false');
  });
  const chosen = getHeaderButtons()[state.headerIndex];
  document.querySelector<HTMLElement>('.tv-stage')!.classList.toggle('header-focus', inHeader);

  const avatar = (document.getElementById('btnProfile') as HTMLButtonElement | null);
  const face = avatarHtml();
  // Sans recréer l'image à chaque déplacement
  if (avatar!.dataset.face !== face) {
    avatar!.dataset.face = face;
    avatar!.innerHTML = face;
  }
  avatar!.style.background = safeColor(state.profile.color);
  // Les mêmes boutons au Bureau et sur la télé : en voir partir en changeant d'écran ressemble à une panne
  const onTv = Boolean(state.tvStatus && state.tvStatus.tv_mode_active);
  (document.getElementById('btnMusic') as HTMLButtonElement).hidden = !(state.music.installed || state.music.now);
  const eq = (document.getElementById('headerEqualizer') as HTMLButtonElement | null);
  if (eq) eq.hidden = !(onTv && state.music.now && state.music.now.playing);
  const updatesBtn = (document.getElementById('btnUpdates') as HTMLButtonElement | null);
  updatesBtn!.hidden = !state.updates.length;
  updatesBtn!.querySelector<HTMLElement>('.count-badge')!.textContent = String(state.updates.length);
  updatesBtn!.title = t('header.updates_count', { count: state.updates.length });
  updatesBtn!.setAttribute('aria-label', updatesBtn!.title);
  renderGiftButton();
  renderGifts();
  avatar!.title = t('header.profile_of', { name: state.profile.name });
  avatar!.setAttribute('aria-label', avatar!.title);

  const searchBtn = (document.getElementById('btnSearch') as HTMLButtonElement | null);
  if (searchBtn) searchBtn.hidden = state.screen === 'library';

  const filtersBtn = (document.getElementById('btnFilters') as HTMLButtonElement | null);
  if (filtersBtn) {
    const owned = onOwnedTab();
    filtersBtn.hidden = state.screen !== 'library' || (owned && ownedStores().length < 2);
    const f = state.libraryFilters || {};
    const active = owned ? [chosenOwnedStore()] : onPassTab() ? Object.values(state.passFilters) : onLunaTab() ? Object.values(state.lunaFilters) : onCloudTab() ? Object.values(state.cloudFilters) : onGfnTab() ? Object.values(state.gfnFilters) : [f.status, f.collection, f.genre, f.duration, f.controller, f.unplayed];
    const activeCount = active.filter(Boolean).length;
    const count = state.batchMode ? state.batchSelectedIds.size : activeCount;
    const key = state.batchMode ? 'header.selection_count' : count ? 'header.filters_count' : 'header.filters';
    filtersBtn.setAttribute('aria-label', t(key, { count }));
    const badge = filtersBtn.querySelector<HTMLElement>('.count-badge');
    badge!.hidden = !count;
    badge!.textContent = String(count);
    filtersBtn.classList.toggle('is-active', activeCount > 0 || state.batchMode);
  }

  renderStoreTabs();
  renderAddGameBadge();

  const appUpdateBtn = (document.getElementById('btnAppUpdate') as HTMLButtonElement | null);
  if (appUpdateBtn) {
    const ready = Boolean(state.appUpdate && state.appUpdate.state === 'ready');
    appUpdateBtn.hidden = !ready;
    appUpdateBtn.textContent = t('header.update_app');
    appUpdateBtn.setAttribute('aria-label', t('header.update_app'));
    appUpdateBtn.title =
      ready && state.appUpdate.version
        ? t('appupdate.restart_to_install', { version: state.appUpdate.version }).trim()
        : t('header.update_app');
    appUpdateBtn.disabled = Boolean(state.busyMessage);
  }

  renderCloseRunning();

  const isTv = Boolean(state.tvStatus && state.tvStatus.tv_mode_active);
  const isStream = Boolean(state.tvStatus && state.tvStatus.stream_mode_active);
  const noTvMode = isNoTvMode();
  const switchBtn = (document.getElementById('btnToggleTvMode') as HTMLButtonElement | null);
  switchBtn!.hidden = noTvMode && !isTv;
  const switchLabel =
    state.busyMessage || (isStream ? t('header.quit_stream') : isTv ? t('header.return_desk') : t('header.switch_tv'));
  switchBtn!.textContent = switchLabel;
  switchBtn!.setAttribute('aria-label', switchLabel);
  switchBtn!.classList.toggle('active-tv', isTv);
  switchBtn!.disabled = Boolean(state.busyMessage);
  focusHeaderButton(chosen, inHeader);
  renderSystemBatteryHeader();

  document
    .getElementById('recoveryBanner')!
    .classList.toggle('visible', Boolean(state.tvStatus && state.tvStatus.pending_crash_recovery));
  fitHeader();
  if (markedTab !== tabMark()) positionTabIndicator();
  renderHeaderTip();
  renderDock();
}

/** Un jeu est ouvert derrière Vesper : le fermer est à portée depuis tous les écrans, et son nom dit lequel */
function renderCloseRunning() {
  const btn = document.getElementById('btnCloseRunning') as HTMLButtonElement;
  const title = openTitle();
  btn.hidden = !title;
  if (!title) return;
  const label = t('header.close_running', { title });
  btn.querySelector('span')!.textContent = label;
  btn.setAttribute('aria-label', label);
  btn.title = label;
}

/** Des boutons ont pu apparaître ou partir : le même reste choisi, ou le plus proche */
function focusHeaderButton(chosen: HTMLElement | undefined, inHeader: boolean) {
  const buttons = getHeaderButtons();
  const place = chosen ? buttons.indexOf(chosen) : -1;
  if (inHeader) state.headerIndex = place >= 0 ? place : Math.max(0, Math.min(state.headerIndex, buttons.length - 1));
  document.querySelectorAll<HTMLElement>('#tvHeader .nav-focus, .recovery-banner .nav-focus').forEach((btn) => btn.classList.remove('nav-focus'));
  const focused = inHeader ? buttons[state.headerIndex] : undefined;
  if (!focused) return;
  focused.classList.add('nav-focus');
  if (focused.scrollIntoView) focused.scrollIntoView({ block: 'nearest', inline: 'nearest' });
}

const MAX_TIGHT = 3;
let fittedFor = '';

/** Grande taille, langue longue, mise à jour prête : l'en-tête se resserre par étapes (voir data-tight) pour tout montrer */
export function fitHeader(force = false) {
  const header = document.getElementById('tvHeader');
  const root = document.documentElement;
  const shown = [...header!.querySelectorAll<HTMLElement>('button, .tv-header-status > span')].filter((el) => !el.hidden);
  const key = [
    window.innerWidth,
    root.className,
    root.dataset.density,
    root.dataset.brand,
    onConsole() && state.zone === 'header', // là où l'en-tête se déroule, au-dessus des rangées
    onConsole(),
    ...shown.map((el) => el.id + el.textContent.trim().length)
  ].join('|');
  // Mesurer coûte un calcul de la page : seulement quand l'en-tête a changé
  if (!force && key === fittedFor) return;
  fittedFor = key;
  const right = header!.querySelector<HTMLElement>('.tv-header-right');
  header!.style.removeProperty('--tabs-x');
  for (let tight = 0; tight <= MAX_TIGHT; tight++) {
    header!.dataset.tight = String(tight);
    if (right!.scrollWidth <= right!.clientWidth + 1) break;
  }
  if (onConsole()) centerTabs(header!, right!);
  positionTabIndicator();
  renderHeaderTip();
}

const onConsole = () => document.querySelector<HTMLElement>('.tv-stage')!.classList.contains('look-console');

/** Console : les écrans se déroulent au milieu, ou aussi près que les boutons de droite le permettent. Les rangées, dessous,
    s'alignent sur eux */
function centerTabs(header: HTMLElement, right: HTMLElement) {
  const nav = header.querySelector<HTMLElement>('.screen-tabs')!;
  const tabs = [...nav.querySelectorAll<HTMLElement>('.screen-tab:not([hidden])')];
  const last = tabs[tabs.length - 1];
  const middle = nav.offsetLeft + (tabs[0].offsetLeft + last.offsetLeft + last.offsetWidth) / 2;
  const room = right.offsetLeft - nav.offsetLeft - nav.offsetWidth - parseFloat(getComputedStyle(header).columnGap || '0');
  const wanted = header.clientWidth / 2 - middle;
  const shift = Math.max(0, Math.min(room, wanted)) || 0;
  header.style.setProperty('--tabs-x', `${shift}px`);
  // Poussées d'une ligne, ou entre l'en-tête et le nom du jeu s'il y a moins de place
  const rows = document.getElementById('rowName')!;
  const title = document.querySelector<HTMLElement>('main.hero')!;
  const between = (header.offsetTop + header.offsetHeight + title.offsetTop) / 2 - (rows.offsetTop + rows.offsetHeight / 2);
  rows.style.setProperty('--rows-x', `${shift - wanted || 0}px`);
  rows.style.setProperty('--rows-y', `${Math.max(0, between) || 0}px`);
}

let hoveredHeaderBtn: HTMLElement | null = null;
let headerTipBound = false;

/** Vrai quand le bouton ne montre qu'une icône, sans son nom écrit dessus */
function isHeaderIcon(btn: HTMLElement | null | undefined, header: HTMLElement) {
  if (!btn || btn.hidden) return false;
  if (btn.classList.contains('header-icon-btn') || btn.classList.contains('avatar-btn') || btn.id === 'headerEqualizer') {
    return true;
  }
  const tight = Number(header.dataset.tight) >= 2;
  const disabled = (btn as HTMLButtonElement).disabled;
  if (btn.id === 'btnToggleTvMode') return !disabled && (tight || onConsole());
  if (btn.id === 'btnAppUpdate') return !disabled && tight;
  if (btn.id === 'btnCloseRunning') return tight;
  return false;
}

function headerIconLabel(btn: HTMLElement) {
  return (btn.getAttribute('aria-label') || btn.textContent || '').trim();
}

function ensureHeaderTip(header: HTMLElement) {
  let tip = document.getElementById('headerTip');
  if (!tip) {
    tip = document.createElement('span');
    tip.id = 'headerTip';
    tip.className = 'header-tip';
    tip.setAttribute('aria-hidden', 'true');
    header.appendChild(tip);
  }
  if (!headerTipBound) {
    headerTipBound = true;
    const iconFrom = (target: EventTarget | null) =>
      target && (target as Element).closest ? (target as Element).closest<HTMLElement>('#tvHeader button') : null;
    header.addEventListener('mouseover', (e) => {
      const btn = iconFrom(e.target);
      const next = btn && isHeaderIcon(btn, header) ? btn : null;
      if (next === hoveredHeaderBtn) return;
      hoveredHeaderBtn = next;
      renderHeaderTip();
    });
    header.addEventListener('mouseout', (e) => {
      if (!hoveredHeaderBtn) return;
      const related = iconFrom(e.relatedTarget);
      if (related === hoveredHeaderBtn) return;
      hoveredHeaderBtn = related && isHeaderIcon(related, header) ? related : null;
      renderHeaderTip();
    });
    header.addEventListener('mouseleave', () => {
      if (!hoveredHeaderBtn) return;
      hoveredHeaderBtn = null;
      renderHeaderTip();
    });
    const right = header.querySelector<HTMLElement>('.tv-header-right');
    if (right) right.addEventListener('scroll', () => renderHeaderTip(), { passive: true });
  }
  return tip;
}

/** Nom de l'icône choisie (manette) ou survolée (souris), posé dessous sans rien décaler */
export function renderHeaderTip() {
  const header = document.getElementById('tvHeader');
  if (!header) return;
  const tip = ensureHeaderTip(header);
  if (hoveredHeaderBtn && (!hoveredHeaderBtn.isConnected || !isHeaderIcon(hoveredHeaderBtn, header))) {
    hoveredHeaderBtn = null;
  }
  let target = hoveredHeaderBtn;
  if (!target && state.zone === 'header') {
    const focused = getHeaderButtons()[state.headerIndex];
    if (isHeaderIcon(focused, header)) target = focused;
  }
  const label = target ? headerIconLabel(target) : '';
  if (!label) {
    tip.classList.remove('visible');
    tip.textContent = '';
    return;
  }
  if (tip.textContent !== label) tip.textContent = label;
  tip.classList.add('visible');
  const hb = header.getBoundingClientRect();
  const bb = target!.getBoundingClientRect();
  if (hb.width > 0 && bb.width > 0) {
    const w = tip.offsetWidth;
    const center = bb.left - hb.left + bb.width / 2;
    const x = Math.max(0, Math.min(hb.width - w, center - w / 2));
    tip.style.transform = `translate3d(${Math.round(x)}px, 0, 0)`;
  }
}

let markedTab = ''; // l'onglet sous lequel la barre est posée

function tabMark() {
  const active = document.querySelector<HTMLElement>('.screen-tabs .screen-tab.active');
  return active ? `${active.dataset.screen}|${active.textContent}` : '';
}

/** Barre lumineuse glissante sous l'onglet actif (Jeux / Bibliothèque / Multimédia / Boutique). La mesurer à chaque appui
    recalculerait la page : renderHeader ne la replace que si l'onglet change, fitHeader si la place change */
export function positionTabIndicator() {
  const indicator = document.getElementById('screenTabIndicator');
  const active = document.querySelector<HTMLElement>('.screen-tabs .screen-tab.active');
  if (!indicator || !active) return;
  const nav = active.parentElement;
  if (!nav || !active.offsetWidth) return;
  const inset = Math.min(12, active.offsetWidth * 0.16);
  const width = Math.max(12, active.offsetWidth - inset * 2);
  const left = active.offsetLeft + inset;
  indicator.style.width = `${width}px`;
  indicator.style.transform = `translate3d(${left}px, 0, 0)`;
  indicator.classList.add('ready');
  markedTab = tabMark();
}

/** Ce qui change la place sans passer par renderHeader : fenêtre, polices, batterie, minuteur */
export function watchHeaderFit() {
  window.addEventListener('resize', () => fitHeader());
  window.addEventListener('vesper-device', () => renderHeader());
  if (document.fonts) document.fonts.ready.then(() => fitHeader(true));
  if (typeof ResizeObserver === 'function') {
    new ResizeObserver(() => fitHeader()).observe(document.querySelector<HTMLElement>('.tv-header-status')!);
  }
}

export function getHeaderButtons() {
  const recovery = document.querySelector<HTMLElement>('.recovery-banner.visible [data-nav]');
  return Array.from(document.querySelectorAll<HTMLElement>('#tvHeader [data-nav]:not([hidden])')).concat(recovery || []);
}

/** Nom du bouton choisi, pour l'aide du bas : les icônes n'ont pas de texte */
export function focusedHeaderLabel() {
  const btn = getHeaderButtons()[state.headerIndex];
  return btn ? btn.getAttribute('aria-label') || btn.textContent.trim() : '';
}

function avatarSrc(avatar: string | null) {
  if (!avatar) return null;
  if (avatar.startsWith('game:')) {
    const game = state.games.find((g) => g.id === avatar.slice(5));
    return (game && game.cover_data_url) || null;
  }
  if (avatar.startsWith('own:')) return ownPicture(avatar.slice(4));
  return AVATARS.includes(avatar) ? `assets/avatars/${avatar}.svg` : null;
}

// Image du profil, ou l'initiale du nom
export function avatarHtml(profile = state.profile) {
  const src = avatarSrc(profile.avatar);
  return src
    ? `<img src="${escapeHtml(src)}" alt="" />`
    : escapeHtml((profile.name.trim()[0] || 'J').toUpperCase());
}

/** L'initiale, une image à importer, celle déjà importée, les dessins, puis les jeux */
export function avatarChoices(): PickerImage[] {
  const { avatar } = state.profile;
  const mine = avatar && avatar.startsWith('own:') ? [{ value: avatar, thumb: avatarSrc(avatar), label: t('profile.avatar_mine') }] : [];
  const drawn = AVATARS.map((name) => ({ value: name, thumb: avatarSrc(name) }));
  const games = getVisibleGames()
    .filter((g) => g.cover_data_url)
    .slice(0, 24)
    .map((g) => ({ value: `game:${g.id}`, thumb: g.cover_data_url, label: g.title }));
  return [{ value: null, label: t('header.avatar_initial') }, { value: 'import', label: t('profile.avatar_import') }, ...mine, ...drawn, ...games];
}
