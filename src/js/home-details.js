/* Accueil, vers le bas : tout sur le jeu choisi, en cartes */
import { openClips, openViewer } from './clips.js';
import { DURATION_KINDS, durationsOf, igdbReady } from './durations.js';
import { escapeHtml, formatClipLength, formatMoment, formatPlayed, plural } from './format.js';
import { gameClipsFor, getGameStatus, loadGameExtras, openGameHub } from './game-hub.js';
import { getVisibleItems } from './games.js';
import { nextInRows } from './navigation.js';
import { lastPlayed, lastSession, playedSeconds } from './play-time.js';
import { achievementsOfGame, openAchievements, progressHtml } from './profile.js';
import { openSettings } from './settings.js';
import { state } from './state.js';

const shownGame = () => {
  const item = getVisibleItems()[state.selectedIndex];
  return item ? item.game : null;
};

const isDown = () => state.screen === 'home' && state.zone === 'details';

// Les boutons du jeu, puis les cartes, ligne par ligne
function focusRows() {
  const all = (selector) => [...document.querySelectorAll(selector)];
  return [all('.hero-actions > button'), all('#homeDetails [data-line="1"]'), all('#homeDetails [data-line="2"]')];
}

function applyFocus() {
  document.querySelectorAll('.hero-actions > .focused-row').forEach((el) => el.classList.remove('focused-row'));
  document.querySelectorAll('#homeDetails .focused-row').forEach((el) => el.classList.remove('focused-row'));
  if (!isDown()) return;
  const { row, col } = state.homeFocus;
  const target = focusRows()[row][col];
  if (target) target.classList.add('focused-row');
}

export function openHomeDetails() {
  const game = shownGame();
  if (!game || state.screen !== 'home') return;
  state.zone = 'details';
  state.homeFocus = { row: 1, col: 0 };
  showHomeDetails();
  slide(5);
  loadGameExtras(renderHomeDetails);
}

export function closeHomeDetails() {
  state.zone = 'cards';
  showHomeDetails();
  slide(-5);
}

function slide(rem) {
  if (window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches) return;
  document
    .getElementById(isDown() ? 'homeDetails' : 'gameRail')
    .animate([{ transform: `translateY(${rem}rem)`, opacity: 0 }, { transform: 'none', opacity: 1 }], {
      duration: 260,
      easing: 'cubic-bezier(0.22, 1, 0.36, 1)'
    });
}

/** Met la page en haut ou en bas selon la zone choisie */
export function showHomeDetails() {
  document.querySelector('.tv-stage').classList.toggle('details-mode', isDown());
  document.querySelector('.backdrop').classList.toggle('deep', isDown());
  renderHomeDetails();
}

export function moveInHomeDetails(direction) {
  const next = nextInRows(direction, state.homeFocus, focusRows().map((line) => line.length));
  if (!next) {
    closeHomeDetails();
    return;
  }
  state.homeFocus = next;
  applyFocus();
}

export function confirmHomeDetails() {
  const target = focusRows()[state.homeFocus.row][state.homeFocus.col];
  if (target) target.click();
}

const cardHtml = (action, line, wide, title, body, extra = '') =>
  `<button type="button" class="info-card ${wide}" data-info="${action}" data-line="${line}" tabindex="-1" ${extra}><span class="info-name">${title}</span>${body}</button>`;

function durationCard(game) {
  const times = durationsOf(game);
  if (!times) {
    const why = igdbReady()
      ? 'Aucune durée fiable, comme souvent pour les jeux en ligne. Vous pouvez l’écrire vous-même.'
      : 'Pas encore connue. Choisissez cette carte pour l’ajouter.';
    return cardHtml('duration', 1, 'wide', 'Durée du jeu', `<span class="info-empty">${why}</span>`);
  }
  const played = playedSeconds(game.id);
  const longest = Math.max(times.main, times.extra, times.full);
  const lines = DURATION_KINDS.filter(({ id }) => times[id])
    .map(({ id, label }) => {
      const size = (times[id] * 100) / longest;
      const done = Math.min(100, (played * 100) / times[id]);
      return `<span class="time-line"><span>${label}</span><span class="time-track"><i style="width:${size}%"><b style="width:${done}%"></b></i></span><strong>${formatPlayed(times[id])}</strong></span>`;
    })
    .join('');
  const goal = times.main || times.extra || times.full;
  const left = goal - played;
  const you =
    played < 60
      ? 'Vous n’avez pas encore commencé.'
      : left > 0
        ? `Vous y avez joué ${formatPlayed(played)}. Encore ${formatPlayed(left)} environ${times.main ? ' pour finir l’histoire' : ''}.`
        : `Vous y avez joué ${formatPlayed(played)}, plus que la durée habituelle${times.main ? ' de l’histoire' : ''}.`;
  return cardHtml('duration', 1, 'wide', 'Durée du jeu', `<span class="time-lines">${lines}</span><span class="info-sub">${you}</span>`);
}

function playedCard(game) {
  const played = playedSeconds(game.id);
  const last = lastSession(game.id);
  const when = last ? last.start : lastPlayed(game);
  const status = getGameStatus(game.id);
  return cardHtml(
    'hub',
    1,
    '',
    'Temps de jeu',
    `<strong class="info-big">${played >= 60 ? formatPlayed(played) : when ? 'Non mesuré' : 'Jamais joué'}</strong>
     <span class="info-sub">${when ? `Dernière partie le ${formatMoment(when)}` : 'Aucune partie enregistrée'}</span>
     ${status.id ? `<span class="hero-status-pill status-${status.id}">${escapeHtml(status.label)}</span>` : ''}`
  );
}

function achievementsCard(game) {
  const progress = achievementsOfGame(game.id);
  if (!progress) {
    return cardHtml('hub', 1, '', 'Succès', '<span class="info-empty">Aucun succès suivi pour ce jeu.</span>');
  }
  const last = ((state.achievements && state.achievements.recent) || []).find((a) => a.game_key === progress.key);
  return cardHtml(
    'achievements',
    1,
    '',
    'Succès',
    `<strong class="info-big">${progress.total ? Math.floor((progress.unlocked * 100) / progress.total) : 0} %</strong>
     ${progressHtml(progress)}
     ${last ? `<span class="info-last">${last.icon ? `<img src="${escapeHtml(last.icon)}" alt="" />` : ''}<span>${escapeHtml(last.title)}</span></span>` : ''}`
  );
}

function clipsCard(game) {
  const clips = gameClipsFor(game);
  if (!clips.length) {
    const how = state.globalProfile.clips_enabled
      ? 'Rien pour l’instant. En jeu, gardez le bouton Create appuyé une seconde.'
      : 'Les clips sont désactivés. Vous pouvez les activer dans Réglages.';
    return cardHtml('clips', 2, 'wide', 'Clips et captures', `<span class="info-empty">${how}</span>`);
  }
  const thumbs = clips
    .slice(0, 3)
    .map(
      (c) =>
        `<span class="info-thumb">${c.thumb ? `<img src="${escapeHtml(c.thumb)}" alt="" />` : ''}<i>${
          c.kind === 'video' ? formatClipLength((c.duration_ms || 0) / 1000) : 'Capture'
        }</i></span>`
    )
    .join('');
  return cardHtml(
    'clip',
    2,
    'wide',
    `Clips et captures (${clips.length})`,
    `<span class="info-thumbs">${thumbs}</span>`,
    `data-clip="${escapeHtml(clips[0].id)}"`
  );
}

function aboutCard(game) {
  const d = game.details || {};
  const line = [...(d.genres || []), d.year, d.developer || d.publisher].filter(Boolean).join(' · ');
  const note = (state.gameMeta[game.id] || {}).note;
  return cardHtml(
    'hub',
    2,
    'wide',
    note ? 'Votre note' : 'À propos',
    `<span class="info-text">${escapeHtml(note || d.description || 'Aucune description pour ce jeu.')}</span>
     ${line ? `<span class="info-sub">${escapeHtml(line)}</span>` : ''}`
  );
}

// Ce qui attend en dessous, en une ligne
function peekText(game) {
  const times = durationsOf(game);
  const progress = achievementsOfGame(game.id);
  const clips = gameClipsFor(game).length;
  return [
    times ? `Histoire : ${formatPlayed(times.main || times.extra || times.full)}` : 'Durée du jeu',
    progress ? `${progress.unlocked} succès sur ${progress.total}` : 'Temps de jeu',
    clips ? plural(clips, 'clip') : 'Clips et captures'
  ];
}

export function renderHomeDetails() {
  const peek = document.getElementById('detailsPeek');
  const panel = document.getElementById('homeDetails');
  const game = state.screen === 'home' ? shownGame() : null;
  if (!game && state.zone === 'details') state.zone = 'cards';
  const down = isDown();
  peek.hidden = !game || down;
  panel.hidden = !down;
  document.querySelector('.tv-stage').classList.toggle('details-mode', down);
  if (game && !down) {
    const html = `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m6 9 6 6 6-6"/></svg>${peekText(
      game
    )
      .map((text) => `<span>${escapeHtml(text)}</span>`)
      .join('')}`;
    if (peek.dataset.shown !== html) {
      peek.dataset.shown = html;
      peek.innerHTML = html;
    }
  }
  if (down) {
    panel.innerHTML = [durationCard, playedCard, achievementsCard, clipsCard, aboutCard].map((card) => card(game)).join('');
  }
  applyFocus();
}

export function handleHomeDetailsClick(e) {
  const card = e.target.closest('[data-info]');
  const game = shownGame();
  if (!card || !game) return;
  const action = card.getAttribute('data-info');
  if (action === 'duration') openSettings('game', 'duration-main');
  else if (action === 'clip') openViewer(card.getAttribute('data-clip'));
  else if (action === 'clips') {
    if (state.globalProfile.clips_enabled) openClips();
    else openSettings('global', 'clips');
  } else if (action === 'achievements') {
    document.body.classList.add('settings-open');
    openAchievements(achievementsOfGame(game.id));
    state.settings.back = null;
  } else openGameHub(game.id);
}
