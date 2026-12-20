/* Écrans Jeux et Bibliothèque : jaquettes, fond et déplacements */
import { LIBRARY_SORTS, PEGI_LOGOS } from './constants.js';
import { openKeyboardFor } from './controller-help.js';
import { effectivePresetForGame } from './displays.js';
import { refreshGlyphs } from './feedback.js';
import { escapeHtml, formatPlayed } from './format.js';
import { getGameStatus } from './game-hub.js';
import {
  clearSearch,
  getHomeRows,
  getVisibleGames,
  getVisibleItems,
  homeRowIndex,
  isFavorite
} from './games.js';
import { getHeaderButtons, renderHeader } from './header.js';
import { closeHomeDetails, confirmHomeDetails, moveInHomeDetails, openHomeDetails, renderHomeDetails } from './home-details.js';
import { activatePrimaryAction, isRunning } from './launch.js';
import { openAddGame } from './library.js';
import { nextCardIndex } from './navigation.js';
import { playedSeconds } from './play-time.js';
import { achievementsOfGame } from './profile.js';
import { openQuickMenu } from './quick-menu.js';
import { state } from './state.js';
import { decorateUpdates, renderHeroUpdate } from './updates.js';

let backdropTimer = null;

// Le fond attend la fin d'un défilement rapide : les grandes images passées au vol ne sont pas chargées
function showBackdrop(src) {
  clearTimeout(backdropTimer);
  if (!isMovingFast()) {
    swapBackdrop(src);
    return;
  }
  backdropTimer = setTimeout(() => swapBackdrop(src), 220);
}

function swapBackdrop(src) {
  const a = document.getElementById('bgA');
  const b = document.getElementById('bgB');
  if (!src) {
    a.classList.remove('active');
    b.classList.remove('active');
    return;
  }
  const next = state.bgSlotA ? b : a;
  const prev = state.bgSlotA ? a : b;
  if (prev.getAttribute('src') === src && prev.classList.contains('active')) return;
  next.setAttribute('src', src);
  next.classList.add('active');
  prev.classList.remove('active');
  state.bgSlotA = !state.bgSlotA;
}

// Onglets affichés : les boutiques sans jeu restent cachées, sauf celle déjà ouverte
export function getStoreFilters() {
  const visible = getVisibleGames();
  const favorites = visible.filter((g) => isFavorite(g.id)).length;
  return [
    { id: 'all', label: `Tous (${visible.length})` },
    { id: 'favorites', label: `Favoris (${favorites})` },
    ...state.stores
      .filter((s) => s.count > 0 || s.id === state.activeFilter)
      .map((s) => ({ id: s.id, label: `${s.name} (${s.count})` }))
  ];
}

let renderedTabs = null;

export function renderStoreTabs() {
  const list = document.getElementById('storeTabList');
  const html = getStoreFilters()
    .map(({ id, label }) => {
      const active = id === state.activeFilter;
      return `<button type="button" class="store-tab ${active ? 'active' : ''}" role="tab" aria-selected="${active}" data-filter="${escapeHtml(id)}">${escapeHtml(label)}</button>`;
    })
    .join('');
  if (renderedTabs !== html) {
    renderedTabs = html;
    list.innerHTML = html;
  }
  if (state.screen !== 'library') return;
  const active = list.querySelector('.active');
  list.scrollLeft = active.offsetLeft - list.offsetLeft - (list.clientWidth - active.offsetWidth) / 2;
}

export function cycleLibrarySort() {
  const index = LIBRARY_SORTS.findIndex((s) => s.id === state.librarySort);
  state.librarySort = LIBRARY_SORTS[(index + 1) % LIBRARY_SORTS.length].id;
  try {
    localStorage.setItem('vesper.library.sort', state.librarySort);
  } catch (_) {}
  state.selectedIndex = 0;
  renderStage();
}

export function renderAddGameBadge() {
  const count = state.watchedCandidates.count;
  const badge = document.getElementById('addGameBadge');
  badge.hidden = count === 0;
  badge.textContent = count > 99 ? '99+' : String(count);
  document.getElementById('btnAddGame').title = count
    ? `${count} nouveau(x) jeu(x) trouvé(s) dans vos dossiers surveillés`
    : 'Ajouter un jeu sans lanceur, analyser un dossier ou gérer les jeux masqués';
}

export function showScreen(screen) {
  state.screen = screen;
  state.zone = 'cards';
  state.selectedIndex = 0;
  state.homeRowId = null;
  state.rowIndexes = {};
  if (screen === 'home' && state.searchQuery) {
    document.getElementById('librarySearch').value = '';
    state.searchQuery = '';
  }
  renderStage();
}

export function openSearch() {
  if (state.screen !== 'library') {
    state.activeFilter = 'all';
    showScreen('library');
  }
  const search = document.getElementById('librarySearch');
  if (state.usingPad) {
    state.zone = 'cards';
    renderHeader();
    openKeyboardFor(search);
    return;
  }
  search.focus();
  search.select();
}

// Dernier choix affiché : le même jeu reste choisi quand la liste bouge autour de lui
let shownChoice = { view: '', index: 0, id: null };

function keepChoice(items) {
  const view = [state.profile.id, state.screen, state.homeRowId, state.activeFilter, state.searchQuery, state.librarySort].join('|');
  const { index, id } = shownChoice;
  if (view === shownChoice.view && index === state.selectedIndex && id) {
    const now = items.findIndex((item) => item.game.id === id);
    if (now >= 0) state.selectedIndex = now;
  }
  state.selectedIndex = Math.max(0, Math.min(items.length - 1, state.selectedIndex));
  const chosen = items[state.selectedIndex];
  shownChoice = { view, index: state.selectedIndex, id: chosen ? chosen.game.id : null };
}

let lastMove = -1000;
let previousMove = -2000;
const isMovingFast = () => lastMove - previousMove < 200 && performance.now() - lastMove < 200;

function renderRowNames() {
  const rows = state.screen === 'home' ? getHomeRows() : [];
  const index = homeRowIndex(rows);
  document.getElementById('rowName').hidden = !rows.length;
  const tabs = document.getElementById('rowTabs');
  const html = rows
    .map(
      (row, i) =>
        `<button type="button" class="row-tab ${i === index ? 'active' : ''}" role="tab" aria-selected="${i === index}" data-home-row="${escapeHtml(row.id)}">${escapeHtml(row.label)}</button>`
    )
    .join('');
  if (tabs.dataset.shown !== html) {
    tabs.dataset.shown = html;
    tabs.innerHTML = html;
  }
  const active = tabs.querySelector('.active');
  if (active) tabs.scrollLeft = active.offsetLeft - tabs.offsetLeft - (tabs.clientWidth - active.offsetWidth) / 2;
}

export function chooseHomeRow(id) {
  const rows = getHomeRows();
  const delta = rows.findIndex((r) => r.id === id) - homeRowIndex(rows);
  if (delta) changeHomeRow(delta);
}

// L2 / R2 à l'accueil. Chaque rangée se souvient de son jeu
export function changeHomeRow(delta) {
  const rows = getHomeRows();
  const index = homeRowIndex(rows);
  const next = rows[index + delta];
  if (!next) return false;
  state.zone = 'cards';
  state.rowIndexes[rows[index].id] = state.selectedIndex;
  state.homeRowId = next.id;
  state.selectedIndex = state.rowIndexes[next.id] || 0;
  renderStage();
  if (!isMovingFast()) {
    document
      .getElementById('gameRail')
      .animate([{ transform: `translateX(${Math.sign(delta) * 6}rem)`, opacity: 0 }, { transform: 'none', opacity: 1 }], {
        duration: 220,
        easing: 'cubic-bezier(0.22, 1, 0.36, 1)'
      });
  }
  return true;
}

export function renderStage() {
  // Une console disparaît avec son dernier jeu : son onglet ne peut pas rester ouvert
  if (!getStoreFilters().some((f) => f.id === state.activeFilter)) state.activeFilter = 'all';
  const items = getVisibleItems();
  keepChoice(items);
  renderHeader();
  renderRowNames();

  const library = state.screen === 'library';
  document.querySelector('.tv-stage').classList.toggle('library-mode', library);
  document.querySelector('.backdrop').classList.toggle('dimmed', library);
  const rail = document.getElementById('gameRail');
  document.querySelector('.hero').style.display = items.length ? '' : 'none';

  if (items.length === 0) {
    clearTimeout(backdropTimer);
    swapBackdrop(null);
    renderedCards = null;
    renderHomeDetails();
    renderEmptyLibrary(rail);
    return;
  }

  const current = items[state.selectedIndex];
  showBackdrop(current.hero || current.cover);
  renderHero(current);
  const sameView = renderedCards && renderedCards.view === shownChoice.view;
  renderCards(rail, items);
  const behavior = sameView && !isMovingFast() ? 'smooth' : 'instant';

  if (library) {
    const selectedEl = rail.querySelector('.poster.selected');
    if (selectedEl) selectedEl.scrollIntoView({ behavior, block: 'nearest' });
  } else {
    // Calculé et non mesuré : les jaquettes changent de largeur pendant l'animation
    const rem = parseFloat(getComputedStyle(document.documentElement).fontSize);
    const railStyle = getComputedStyle(rail);
    const step =
      (parseFloat(railStyle.getPropertyValue('--card')) +
        parseFloat(railStyle.getPropertyValue('--card-gap'))) *
      rem;
    rail.scrollTo({ left: Math.max(0, state.selectedIndex - 1) * step, behavior });
  }

  refreshGlyphs();
}

function renderEmptyLibrary(rail) {
  const manualTab = state.screen === 'library' && state.activeFilter === 'manual';
  const text = state.searchQuery
    ? `Aucun jeu ne correspond à « ${state.searchQuery} ».`
    : state.screen === 'library' && state.activeFilter === 'favorites'
      ? 'Aucun favori pour le moment. Ouvrez les Options d’un jeu pour l’épingler ici.'
      : manualTab
        ? 'Aucun jeu ajouté pour le moment.'
        : 'Aucun jeu installé trouvé sur ce PC.';
  rail.innerHTML = `
    <div class="empty-box">
      <span>${escapeHtml(text)}</span>
      <button type="button" class="btn-secondary btn-compact" id="btnEmptyAction"><span class="pad-glyph" data-pad-btn="confirm"></span>${
        state.searchQuery ? 'Effacer la recherche' : 'Ajouter un jeu'
      }</button>
    </div>
  `;
  document.getElementById('btnEmptyAction').onclick = () => {
    if (state.searchQuery) clearSearch();
    else openAddGame();
  };
  refreshGlyphs();
}

function renderHero(current) {
  const logo = document.getElementById('heroLogo');
  const title = document.getElementById('heroTitle');
  const store = document.getElementById('heroStore');
  const name = current.game.title;
  // Le logo remplace le nom ; dans la bibliothèque le nom reste en texte, sur une ligne
  const logoSrc = state.screen === 'home' ? current.game.logo_data_url : null;

  logo.hidden = !logoSrc;
  title.hidden = Boolean(logoSrc);
  title.textContent = name;
  logo.alt = logoSrc ? name : '';
  if (logoSrc) {
    if (logo.getAttribute('src') !== logoSrc) logo.setAttribute('src', logoSrc);
  } else {
    logo.removeAttribute('src');
  }

  store.textContent = current.game.store_name;
  document.getElementById('heroOverrideTag').hidden = !effectivePresetForGame(current.game.id).hasCustom;
  const starting = state.launching && state.launching.id === current.game.id;
  document.getElementById('btnPlayLabel').textContent = starting
    ? 'Démarrage…'
    : isRunning(current.game)
      ? 'Reprendre'
      : 'Jouer';
  document.getElementById('btnPlay').classList.toggle('starting', Boolean(starting));
  const favBtn = document.getElementById('btnGameFavorite');
  if (favBtn) {
    const fav = isFavorite(current.game.id);
    favBtn.classList.toggle('is-fav', fav);
    favBtn.setAttribute('aria-pressed', String(fav));
    const star = favBtn.querySelector('.btn-fav-star');
    if (star) star.setAttribute('fill', fav ? 'currentColor' : 'none');
    const lbl = document.getElementById('btnGameFavoriteLabel');
    if (lbl) lbl.textContent = fav ? 'Favori' : 'Favori';
  }
  document.getElementById('btnGameOptions').style.display = '';
  renderHeroDetails();
  renderHeroUpdate();
  renderHomeDetails();
}

export function renderHeroDetails() {
  const current = getVisibleItems()[state.selectedIndex];
  document.getElementById('heroDetails').innerHTML =
    current && current.kind === 'game' ? detailsHtml(current.game) : '';
}

function detailsHtml(game) {
  const progress = achievementsOfGame(game.id);
  const played = playedSeconds(game.id);
  const status = getGameStatus(game.id);
  const statusBadge = status.id
    ? `<span class="hero-status-pill status-${escapeHtml(status.id)}">${escapeHtml(status.label)}</span>`
    : '';
  const achievements = [
    played >= 60 && `${formatPlayed(played)} de jeu`,
    progress && `${progress.unlocked} succès sur ${progress.total}`
  ]
    .filter(Boolean)
    .map((text) => `<p class="details-sub">${text}</p>`)
    .join('');
  const d = game.details;
  if (!d) return `${statusBadge}${achievements}`;
  const line = [...(d.genres || []), d.year].filter(Boolean).join(' · ');
  const notices = [
    d.online_interactions && 'Interactions en ligne',
    d.in_game_purchases && 'Achats intégrés'
  ].filter(Boolean);
  const pegi = PEGI_LOGOS[d.pegi]
    ? `<img class="pegi" src="assets/pegi/${PEGI_LOGOS[d.pegi]}" alt="${
        d.pegi === '!' ? 'PEGI, accord parental recommandé' : `PEGI ${d.pegi}`
      }" />`
    : '';
  return `
    ${statusBadge}
    <div class="details-top">
      ${pegi}
      <div>
        <strong>${escapeHtml(line)}</strong>
        <span class="details-sub">${escapeHtml(d.developer || d.publisher || '')}</span>
      </div>
    </div>
    ${d.description ? `<p class="details-text">${escapeHtml(d.description)}</p>` : ''}
    ${notices.length ? `<p class="details-sub">${notices.join(' · ')}</p>` : ''}
    ${achievements}
  `;
}

// Contenu des cartes affichées : se déplacer dans une grande bibliothèque ne doit pas tout recréer
let renderedCards = null;

function renderCards(rail, items) {
  const cards = items.map((item) => [item.game.id, item.game.title, isFavorite(item.game.id), item.cover]);
  const before = renderedCards && renderedCards.cards;
  const sameGames = before && before.length === cards.length && cards.every((card, i) => card[0] === before[i][0]);
  if (!sameGames) {
    rail.innerHTML = items.map(cardHtml).join('');
  } else {
    // Une jaquette qui arrive ne change que sa carte
    cards.forEach((card, i) => {
      if (!card.every((value, k) => value === before[i][k])) rail.children[i].outerHTML = cardHtml(items[i], i);
    });
  }
  renderedCards = { cards, view: shownChoice.view };
  const old = rail.querySelector('.poster.selected');
  const chosen = rail.children[state.selectedIndex];
  if (old && old !== chosen) {
    old.classList.remove('selected');
    old.setAttribute('aria-selected', 'false');
  }
  chosen.classList.add('selected');
  chosen.setAttribute('aria-selected', 'true');
  decorateUpdates();
}

function cardHtml(item, idx) {
  const name = item.game.title;
  const picture = item.cover
    ? `<img class="poster-img" src="${escapeHtml(item.cover)}" alt="" loading="lazy" decoding="async" />`
    : `<span class="poster-name">${escapeHtml(name)}</span>`;
  const star = isFavorite(item.game.id)
    ? `<svg class="poster-fav" viewBox="0 0 24 24" fill="currentColor" role="img" aria-label="Favori"><path d="M12 2.6l2.9 5.9 6.5.9-4.7 4.6 1.1 6.5L12 17.4l-5.8 3.1 1.1-6.5L2.6 9.4l6.5-.9z"></path></svg>`
    : '';
  return `<button type="button" class="poster" data-idx="${idx}" role="option" aria-selected="false" tabindex="-1" aria-label="${escapeHtml(name)}">${picture}${star}</button>`;
}

export function moveSelection(direction) {
  previousMove = lastMove;
  lastMove = performance.now();
  if (state.zone === 'header') {
    const count = getHeaderButtons().length;
    if (direction === 'down') state.zone = 'cards';
    else if (direction === 'right') state.headerIndex = (state.headerIndex + 1) % count;
    else if (direction === 'left') state.headerIndex = (state.headerIndex - 1 + count) % count;
    renderHeader();
    return;
  }

  if (state.zone === 'details') {
    moveInHomeDetails(direction);
    return;
  }

  const count = getVisibleItems().length;
  const library = state.screen === 'library';
  const columns = library
    ? getComputedStyle(document.getElementById('gameRail')).gridTemplateColumns.split(' ').length
    : 1;
  if (!library && direction === 'down') {
    openHomeDetails();
    return;
  }
  // Au-dessus des jaquettes : l'en-tête, sur l'écran actuel
  if (direction === 'up' && (!library || !count || state.selectedIndex < columns)) {
    state.zone = 'header';
    state.headerIndex = library ? 1 : 0;
    renderHeader();
    return;
  }
  if (!count) return;
  const next = nextCardIndex(direction, state.selectedIndex, count, columns);
  if (next === state.selectedIndex) return;
  // Un bouton maintenu s'arrête au bout au lieu de repartir de l'autre côté
  if (isMovingFast() && Math.abs(next - state.selectedIndex) > columns) return;
  state.selectedIndex = next;
  renderStage();
}

// L2 / R2 : une page de jaquettes dans la bibliothèque, une rangée à l'accueil
export function movePage(delta) {
  if (state.screen === 'home') {
    changeHomeRow(delta);
    return;
  }
  const count = getVisibleItems().length;
  if (!count) return;
  state.zone = 'cards';
  const rail = document.getElementById('gameRail');
  const columns = getComputedStyle(rail).gridTemplateColumns.split(' ').length;
  const card = rail.querySelector('.poster').getBoundingClientRect().height;
  const step = columns * Math.max(1, Math.floor(rail.clientHeight / card));
  state.selectedIndex = Math.max(0, Math.min(count - 1, state.selectedIndex + delta * step));
  renderStage();
}

// A / ✕ / Entrée : bouton de l'en-tête, ou jeu choisi
export function confirmFocus() {
  if (state.zone === 'header') {
    const btn = getHeaderButtons()[state.headerIndex];
    if (btn && !btn.disabled) btn.click();
    return;
  }
  if (state.zone === 'details') {
    confirmHomeDetails();
    return;
  }
  activatePrimaryAction();
}

// B / ○ / Échap : un cran en arrière, jusqu'au menu rapide
export function goBack() {
  if (state.zone === 'header') {
    state.zone = 'cards';
    renderHeader();
  } else if (state.zone === 'details') closeHomeDetails();
  else if (state.searchQuery) clearSearch();
  else if (state.screen === 'library') showScreen('home');
  else openQuickMenu();
}
