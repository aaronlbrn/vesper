/* Fiche d'un jeu : jouer, votre partie, à propos. Ce qui se règle est dans ses Options (settings-game.ts) */
import { syncAmbienceVeil } from './ambience.js';
import { invokeBackend } from './backend.js';
import { openMediaViewer, openViewer } from './clips.js';
import { GAME_STATUSES } from './constants.js';
import { closeKeyboard, openKeyboardFor, padHintsHtml } from './controller-help.js';
import { DURATION_KINDS, durationsOf } from './durations.js';
import { refreshGlyphs, sayDone } from './feedback.js';
import { capitalize, escapeHtml, formatBytes, formatClipLength, formatPlayed, formatWhen, normalizeText, pegiHtml } from './format.js';
import { getGameRating, renderStarsText, saveGameMeta } from './game-meta.js';
import { getVisibleItems, isFavorite } from './games.js';
import { durationGaugeHtml, refreshGameFacts, renderStage, selectGame } from './home.js';
import { t } from './i18n.js';
import { isRunning, launchGame } from './launch.js';
import { setGameFavorite } from './library.js';
import { passNotice } from './game-pass.js';
import { momentHtml, momentOf, openMoment } from './moments.js';
import { allSessions, lastPlayed, playedSeconds } from './play-time.js';
import { prefersReducedMotion } from './prefs.js';
import { achievementsOfGame, loadAchievements, nextAchievements, openAchievements, progressHtml } from './profile.js';
import { openSettings } from './settings.js';
import { hasTauri, state } from './state.js';
import { updateText } from './updates.js';
import type { Game } from './types.js';
import type { Achievement, Clip, GameMedia, GameProgress, Session } from './backend-types.js';

export function getGameMeta(gameId: string | null) {
  return (gameId && state.gameMeta[gameId]) || {};
}

export function getGameStatus(gameId: string | null) {
  const id = getGameMeta(gameId).status || '';
  return GAME_STATUSES.find((s) => s.id === id) || GAME_STATUSES[0];
}

export function setGameStatus(gameId: string, id: string) {
  saveGameMeta(gameId, { status: id });
  const status = getGameStatus(gameId);
  sayDone(status.id ? t('hub.status_toast', { label: status.label }) : t('hub.status_cleared'));
  refreshGameFacts();
}

export function saveGameNote(gameId: string | null, rawNote: string) {
  if (!gameId) return;
  const note = String(rawNote || '').trim().slice(0, 240);
  saveGameMeta(gameId, { note });
  state.gameHub.editingNote = false;
  closeKeyboard();
  sayDone(note ? t('hub.note_saved') : t('hub.note_cleared'));
  if (state.gameHub.open && state.gameHub.gameId === gameId) renderGameHub();
}

export async function toggleSelectedFavorite(explicitGame?: Game | null) {
  const game =
    explicitGame ||
    (state.gameHub.open
      ? state.games.find((g) => g.id === state.gameHub.gameId)
      : (() => {
          const cur = getVisibleItems()[state.selectedIndex];
          return cur && cur.kind === 'game' ? cur.game : null;
        })());
  if (!game) return;
  await setGameFavorite(game, !isFavorite(game.id));
  if (state.gameHub.open && state.gameHub.gameId === game.id) renderGameHub();
}

export function gameClipsFor(game: Game) {
  if (!game || !Array.isArray(state.clips)) return [];
  const target = normalizeText(game.title);
  if (!target) return [];
  return state.clips.filter((c) => normalizeText(c.game || '') === target);
}

function lastSessionOf(gameId: string) {
  return allSessions()
    .filter((s) => s.game_id === gameId && s.seconds >= 60)
    .reduce<Session | null>((last, s) => (!last || (s.start || 0) > (last.start || 0) ? s : last), null);
}

function gameUpdateFor(game: Game) {
  if (!game || !Array.isArray(state.updates)) return null;
  const low = normalizeText(game.title);
  return state.updates.find((u) => u.game_id === game.id || normalizeText(u.title || '') === low) || null;
}

/** Le prochain succès d'un jeu, et pour quel nombre de succès débloqués il a été lu */
interface NextUp {
  key: string;
  unlocked: number;
  list: Achievement[];
}

const hubDiskSizeCache = new Map<string, number>();
const hubMediaCache = new Map<string, Partial<GameMedia>>();
let nextUp: NextUp | null = null; // { key, list } : succès à débloquer du jeu affiché
let reachedTopAt = 0;

export function openGameHub(gameId?: string | null) {
  let id = gameId;
  if (!id) {
    const cur = getVisibleItems()[state.selectedIndex];
    if (!cur || cur.kind !== 'game') return;
    id = cur.game.id;
  }
  const game = state.games.find((g) => g.id === id);
  if (!game) return;

  reachedTopAt = 0;
  // Sur « Jouer », juste sous la dernière image de la partie
  state.gameHub = { open: true, gameId: game.id, focusIndex: momentOf(game) ? 1 : 0, editingNote: false, picker: null };
  document.body.classList.add('hub-open');
  syncAmbienceVeil();
  renderGameHub();
  const shell = document.querySelector<HTMLElement>('#gameHub .hub-shell');
  if (shell) shell.scrollTop = 0;

  loadGameExtras(() => {
    if (state.gameHub.open && state.gameHub.gameId === game.id) renderGameHub();
  });
  if (hasTauri) {
    if (!hubDiskSizeCache.has(game.id) && game.install_dir) {
      invokeBackend('game_disk_size', { gameId: game.id })
        .then((bytes) => {
          hubDiskSizeCache.set(game.id, Number(bytes) || 0);
          if (state.gameHub.open && state.gameHub.gameId === game.id) renderGameHub();
        })
        .catch(() => {});
    }
    if (!hubMediaCache.has(game.id)) {
      invokeBackend('game_media', { gameId: game.id })
        .then((media) => {
          hubMediaCache.set(game.id, media || { trailer_url: null, screenshots: [] });
          if (state.gameHub.open && state.gameHub.gameId === game.id) renderGameHub();
        })
        .catch(() => {});
    }
  }
}

// Clips et succès, demandés la première fois qu'un jeu est regardé de près
export function loadGameExtras(refresh: () => unknown) {
  if (hasTauri && state.clips === null) {
    invokeBackend('clips_list')
      .then((list) => {
        state.clips = list || [];
        refresh();
      })
      .catch(() => {
        state.clips = [];
      });
  }
  if (hasTauri && !state.achievements) loadAchievements().then(refresh);
}

export function closeGameHub() {
  if (!state.gameHub.open) return;
  closeKeyboard();
  state.gameHub.open = false;
  state.gameHub.editingNote = false;
  state.gameHub.picker = null;
  document.body.classList.remove('hub-open');
  syncAmbienceVeil();
  const el = document.getElementById('gameHub');
  if (el) {
    el.classList.remove('is-scrolled');
    el.style.removeProperty('--hub-scroll');
    el.setAttribute('aria-hidden', 'true');
    el.innerHTML = '';
  }
  refreshGameFacts();
}

const hubFocusElements = () => Array.from(document.querySelectorAll<HTMLElement>('#gameHub [data-hub-focus]'));

// Quatre rangées au plus : la dernière image, les boutons, votre partie, les images
const hubRows = () =>
  Array.from(document.querySelectorAll<HTMLElement>('#gameHub [data-hub-row]'))
    .map((row) => Array.from(row.querySelectorAll<HTMLElement>('[data-hub-focus]')))
    .filter((row) => row.length);

/** Le choix suivant dans ce sens. Vers le haut ou le bas : celui qui est le plus en face */
function hubNeighbour(current: HTMLElement, direction: string) {
  const rows = hubRows();
  const at = rows.findIndex((row) => row.includes(current));
  if (at < 0) return null;
  if (direction === 'left' || direction === 'right') {
    return rows[at][rows[at].indexOf(current) + (direction === 'right' ? 1 : -1)] || null;
  }
  const row = rows[at + (direction === 'down' ? 1 : -1)];
  if (!row) return null;
  const center = (el: HTMLElement) => {
    const { left, right } = el.getBoundingClientRect();
    return (left + right) / 2;
  };
  const from = center(current);
  return row.reduce((best, el) => (Math.abs(center(el) - from) < Math.abs(center(best) - from) ? el : best));
}

const scrollHub = (top: (shell: HTMLElement) => number) => {
  const shell = document.querySelector<HTMLElement>('#gameHub .hub-shell');
  if (shell && typeof shell.scrollTo === 'function') shell.scrollTo({ top: top(shell), behavior: prefersReducedMotion() ? 'auto' : 'smooth' });
};
const toTop = () => scrollHub(() => 0);
const toBottom = () => scrollHub((shell) => shell.scrollHeight);

function applyGameHubFocus({ scroll = true } = {}) {
  const { picker } = state.gameHub;
  const options = document.querySelectorAll<HTMLElement>('#gameHub [data-hub-status]');
  options.forEach((el, idx) => el.classList.toggle('focused-row', idx === picker!.index));
  const els = hubFocusElements();
  if (!els.length) return;
  state.gameHub.focusIndex = Math.max(0, Math.min(els.length - 1, state.gameHub.focusIndex));
  els.forEach((el, idx) => el.classList.toggle('focused-row', !picker && idx === state.gameHub.focusIndex));
  if (!scroll || picker) return;
  const target = els[state.gameHub.focusIndex];
  if (target.closest<HTMLElement>('.hub-hero')) toTop();
  else if (!hubNeighbour(target, 'down')) toBottom();
  else if (typeof target.scrollIntoView === 'function') {
    target.scrollIntoView({ behavior: prefersReducedMotion() ? 'auto' : 'smooth', block: 'center', inline: 'nearest' });
  }
}

/** L1 / R1 : le jeu d'à côté, sans repasser par l'accueil */
function stepGame(delta: number) {
  const games = getVisibleItems().filter((item) => item.kind === 'game');
  const at = games.findIndex(({ game }) => game.id === state.gameHub.gameId || (game.versions || []).some((v) => v.id === state.gameHub.gameId));
  const next = at < 0 ? null : games[at + delta];
  if (!next) return;
  openGameHub(next.game.id);
  selectGame(next.game.id);
  renderStage();
}

function startNoteEdit(game: Game) {
  state.gameHub.editingNote = true;
  renderGameHub();
  const input = (document.getElementById('hubNoteInput') as HTMLInputElement | null);
  if (!input) return;
  if (state.usingPad) {
    openKeyboardFor(input, {
      onConfirm: () => saveGameNote(game.id, input.value),
      onClose: () => {
        state.gameHub.editingNote = false;
        renderGameHub();
      }
    });
  } else {
    input.focus();
    input.setSelectionRange(input.value.length, input.value.length);
  }
}

/* Votre partie */

function timeCardHtml(game: Game, played: number) {
  const last = lastPlayed(game);
  if (played < 60 && !last) return '';
  const session = lastSessionOf(game.id);
  const when = session ? `${capitalize(formatWhen(session.start))} · ${formatPlayed(session.seconds)}` : last ? capitalize(formatWhen(last)) : '';
  return `<div class="hub-tile">
      <span class="hub-tile-label">${escapeHtml(t('hub.playtime'))}</span>
      <strong class="hub-tile-value">${escapeHtml(played >= 60 ? formatPlayed(played) : t('hub.playtime_unmeasured'))}</strong>
      ${when ? `<span class="hub-tile-sub">${escapeHtml(when)}</span>` : ''}
      ${played >= 60 ? durationGaugeHtml(game, played) : ''}
    </div>`;
}

function achievementCardHtml(progress: GameProgress | null) {
  if (!progress || !progress.total) return '';
  const next = nextUp && nextUp.key === progress.key ? nextUp.list[0] : null;
  const done = progress.unlocked >= progress.total;
  return `<button type="button" class="hub-tile" data-hub-focus data-hub-action="achievements">
      <span class="hub-tile-label">${escapeHtml(done || !next ? t('hub.achievements') : t('hub.next_achievement'))}</span>
      ${
        next
          ? `<span class="hub-next">${next.icon ? `<img src="${escapeHtml(next.icon)}" alt="" />` : ''}<span><strong>${escapeHtml(next.title)}</strong>${
              next.description ? `<small>${escapeHtml(next.description)}</small>` : ''
            }</span></span>`
          : `<strong class="hub-tile-value">${escapeHtml(done ? t('hub.ach_all') : t('hub.ach_percent', { pct: Math.floor((progress.unlocked * 100) / progress.total) }))}</strong>`
      }
      ${progressHtml(progress)}
    </button>`;
}

function clipCardHtml(clips: Clip[]) {
  if (!clips.length) return '';
  const clip = clips.reduce((last, c) => (c.created > last.created ? c : last));
  const length = clip.kind === 'video' ? formatClipLength((clip.duration_ms || 0) / 1000) : '';
  return `<button type="button" class="hub-tile hub-tile-clip" data-hub-focus data-hub-action="clip" data-clip-id="${escapeHtml(clip.id)}">
      ${clip.thumb ? `<img src="${escapeHtml(clip.thumb)}" alt="" loading="lazy" />` : ''}
      <span class="hub-tile-label">${escapeHtml(clip.kind === 'video' ? t('hub.last_clip') : t('hub.last_capture'))}</span>
      <span class="hub-tile-sub">${escapeHtml([capitalize(formatWhen(clip.created)), length].filter(Boolean).join(' · '))}</span>
    </button>`;
}

function noteCardHtml(game: Game, note: string | undefined) {
  if (state.gameHub.editingNote) {
    return `<div class="hub-tile hub-note-editor">
        <span class="hub-tile-label">${escapeHtml(t('hub.note'))}</span>
        <input type="text" id="hubNoteInput" data-edit="${escapeHtml(game.id)}|note" class="hub-note-input" maxlength="240" value="${escapeHtml(note || '')}" placeholder="${escapeHtml(t('hub.note_placeholder'))}" autocomplete="off" />
        <div class="hub-note-actions">
          <button type="button" class="btn-play btn-compact" data-hub-action="save-note">${escapeHtml(t('common.save'))}</button>
          <button type="button" class="btn-secondary btn-compact" data-hub-action="cancel-note">${escapeHtml(t('common.cancel'))}</button>
        </div>
      </div>`;
  }
  if (!note) return '';
  return `<button type="button" class="hub-tile" data-hub-focus data-hub-action="edit-note">
      <span class="hub-tile-label">${escapeHtml(t('hub.note'))}</span>
      <span class="hub-note-text">${escapeHtml(note)}</span>
    </button>`;
}

/* À propos */

function factsHtml(game: Game, played: number) {
  const { details = {} } = game;
  const d = details || {};
  const times = durationsOf(game);
  const disk = hubDiskSizeCache.get(game.id) || 0;
  return [
    game.store_name,
    disk > 0 && formatBytes(disk),
    ...(times && played < 60 ? DURATION_KINDS.filter(({ id }) => times[id]).map(({ id, label }) => `${label} : ${formatPlayed(times[id])}`) : []),
    d.controller_support === 'full' && t('hub.tag_pad_full'),
    d.controller_support === 'partial' && t('hub.tag_pad_partial'),
    d.local_coop && t('hub.tag_local_coop'),
    d.metacritic && `Metacritic ${d.metacritic}`,
    d.steam_review_score != null && d.steam_review_desc && `${d.steam_review_desc} · ${d.steam_review_score} %`,
    d.online_interactions && t('hub.notice_online'),
    d.in_game_purchases && t('hub.notice_purchases')
  ]
    .filter(Boolean)
    .map((text) => `<span class="hub-pill">${escapeHtml(text)}</span>`)
    .join('');
}

const MEDIA_TILES = 5;

function mediaOf(game: Game) {
  const found = hubMediaCache.get(game.id) || {};
  const own = (game.details && game.details.screenshots) || [];
  return { trailer: found.trailer_url || null, shots: found.screenshots && found.screenshots.length ? found.screenshots : own };
}

function mediaRowHtml(game: Game) {
  const { trailer, shots } = mediaOf(game);
  if (!trailer && !shots.length) return '';
  const trailerHtml = trailer
    ? `<button type="button" class="hub-shot-card hub-trailer" data-hub-focus data-hub-action="trailer">${
        game.hero_data_url ? `<img src="${escapeHtml(game.hero_data_url)}" alt="" loading="lazy" />` : ''
      }<span>${escapeHtml(t('hub.media_trailer'))}</span></button>`
    : '';
  return `<div class="hub-shots" data-hub-row>${trailerHtml}${shots
    .slice(0, trailer ? MEDIA_TILES - 1 : MEDIA_TILES)
    .map(
      (url, idx) =>
        `<button type="button" class="hub-shot-card" data-hub-focus data-hub-action="screenshot" data-shot-idx="${idx}" aria-label="${escapeHtml(t('hub.media_screenshot_aria', { index: idx + 1 }))}"><img src="${escapeHtml(url)}" alt="" loading="lazy" /></button>`
    )
    .join('')}</div>`;
}

function statusPickerHtml(status: (typeof GAME_STATUSES)[number]) {
  return `<div class="hub-picker" role="listbox" aria-label="${escapeHtml(t('hub.status'))}">
      <div class="hub-picker-panel">
        <h3>${escapeHtml(t('hub.status'))}</h3>
        ${GAME_STATUSES.map(
          (s, idx) =>
            `<button type="button" class="pick-option" role="option" data-hub-status="${idx}" aria-selected="${s.id === status.id}"><span class="set-label">${escapeHtml(s.label)}</span>${
              s.id === status.id
                ? '<svg class="pick-check" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" aria-hidden="true"><path d="M5 12.5l4.5 4.5L19 7.5"/></svg>'
                : ''
            }</button>`
        ).join('')}
      </div>
    </div>`;
}

export function renderGameHub() {
  const el = document.getElementById('gameHub');
  if (!el) return;
  const game = state.gameHub.open ? state.games.find((g) => g.id === state.gameHub.gameId) : null;
  if (!game) {
    el.setAttribute('aria-hidden', 'true');
    return;
  }
  el.setAttribute('aria-hidden', 'false');

  const fav = isFavorite(game.id);
  const status = getGameStatus(game.id);
  const details = game.details || {};
  const progress = achievementsOfGame(game.id);
  const played = playedSeconds(game.id);
  const update = gameUpdateFor(game);
  const rating = getGameRating(game.id);
  const starting = Boolean(state.launching && state.launching.id === game.id);
  const moment = momentOf(game);
  const image = game.hero_data_url || '';
  loadNextUp(progress);

  const pegi = pegiHtml(details.pegi, 'hub-pegi');
  const metaLine = [...(details.genres || []), details.year, details.developer || details.publisher].filter(Boolean).join(' · ');
  const tags = [
    status.id && `<span class="hub-pill status-${escapeHtml(status.id)}">${escapeHtml(status.label)}</span>`,
    passNotice(game) && `<span class="hub-pill">${escapeHtml(passNotice(game))}</span>`,
    rating && `<span class="hub-pill is-stars" aria-label="${escapeHtml(t('home.rating_aria', { rating }))}">${renderStarsText(rating)}</span>`,
    update && `<span class="hub-pill hub-pill-accent">${escapeHtml(updateText(update))}</span>`
  ]
    .filter(Boolean)
    .join('');

  const tiles = [timeCardHtml(game, played), achievementCardHtml(progress), clipCardHtml(gameClipsFor(game)), noteCardHtml(game, getGameMeta(game.id).note)].filter(Boolean);

  // Un redessin venu du fond (succès, durées, clips) ne doit ni effacer une saisie ni remonter la page
  const scrollTop = el.querySelector<HTMLElement>('.hub-shell')?.scrollTop || 0;
  const typing = el.querySelector<HTMLInputElement>('[data-edit]');
  const typingFocused = typing && typing === document.activeElement;
  const caret = typingFocused ? ([typing.selectionStart, typing.selectionEnd] as const) : null;
  // Une carte de plus arrive : le choix reste sur le même bouton
  const chosen = el.dataset.game === game.id ? hubFocusElements()[state.gameHub.focusIndex] : null;
  el.dataset.game = game.id;

  el.innerHTML = `
    <div class="hub-backdrop ${image ? '' : 'is-soft'}" aria-hidden="true">
      ${image || game.cover_data_url ? `<img src="${escapeHtml(image || game.cover_data_url)}" alt="" />` : ''}
      <div class="hub-scrim"></div>
    </div>
    <div class="hub-sticky-bar" aria-hidden="true">
      <div class="hub-sticky-title">${
        game.logo_data_url
          ? `<img class="hub-sticky-logo" src="${escapeHtml(game.logo_data_url)}" alt="" />`
          : escapeHtml(game.title)
      }</div>
      <button type="button" class="btn-play" tabindex="-1" data-hub-action="play">
        <span class="pad-glyph" data-pad-btn="confirm" data-pad-theme="on-light"></span>
        <span>${escapeHtml(starting ? t('hub.starting') : isRunning(game) ? t('hub.resume') : t('hero.play'))}</span>
      </button>
    </div>
    <div class="hub-shell">
      <header class="hub-hero">
        <h2 class="hub-title">
          ${
            game.logo_data_url
              ? `<img class="hub-logo" src="${escapeHtml(game.logo_data_url)}" alt="${escapeHtml(game.title)}" />`
              : escapeHtml(game.title)
          }
        </h2>
        ${metaLine || pegi || tags ? `<div class="hub-meta-line">${pegi}${metaLine ? `<span>${escapeHtml(metaLine)}</span>` : ''}${tags}</div>` : ''}
        ${moment ? `<p class="moment hub-moment" data-hub-row>${momentHtml(moment, { attrs: 'data-hub-focus data-hub-action="moment"' })}</p>` : ''}
        <div class="hub-actions" data-hub-row>
          <button type="button" class="btn-play" data-hub-focus data-hub-action="play">
            <span class="pad-glyph" data-pad-btn="confirm" data-pad-theme="on-light"></span>
            <span>${escapeHtml(starting ? t('hub.starting') : isRunning(game) ? t('hub.resume') : t('hero.play'))}</span>
          </button>
          <button type="button" class="btn-secondary btn-fav ${fav ? 'is-fav' : ''}" data-hub-focus data-hub-action="favorite" aria-pressed="${fav}">
            <span class="pad-glyph" data-pad-btn="west"></span>
            <svg class="btn-fav-star" viewBox="0 0 24 24" fill="${fav ? 'currentColor' : 'none'}" stroke="currentColor" stroke-width="1.9" stroke-linejoin="round" aria-hidden="true"><path d="M12 2.6l2.9 5.9 6.5.9-4.7 4.6 1.1 6.5L12 17.4l-5.8 3.1 1.1-6.5L2.6 9.4l6.5-.9z"></path></svg>
            <span>${escapeHtml(fav ? t('hero.favorite_on') : t('hero.favorite_add'))}</span>
          </button>
          <button type="button" class="btn-secondary" data-hub-focus data-hub-action="status" aria-haspopup="listbox">
            <span>${escapeHtml(status.id ? t('hub.status_btn', { label: status.label }) : t('hub.status'))}</span>
          </button>
          <button type="button" class="btn-secondary" data-hub-focus data-hub-action="options">
            <span class="pad-glyph" data-pad-btn="north"></span>
            <span>${escapeHtml(t('hero.options'))}</span>
          </button>
        </div>
      </header>
      ${
        tiles.length
          ? `<section class="hub-play"><h3>${escapeHtml(t('hub.your_game'))}</h3><div class="hub-tiles" data-hub-row style="--tiles:${tiles.length}">${tiles.join('')}</div></section>`
          : ''
      }
      <section class="hub-about">
        <h3>${escapeHtml(t('hub.about'))}</h3>
        ${details.description ? `<p class="hub-description">${escapeHtml(details.description)}</p>` : ''}
        <div class="hub-tags">${factsHtml(game, played)}</div>
        ${mediaRowHtml(game)}
      </section>
    </div>
    <footer class="hub-foot">
      ${padHintsHtml([
        ['lb rb', t('hub.other_game')],
        ['north', t('hero.options')],
        ['cancel', t('settings.back')]
      ])}
    </footer>
    ${state.gameHub.picker ? statusPickerHtml(status) : ''}
  `;

  const fresh = el.querySelector<HTMLInputElement>('[data-edit]');
  if (typing && fresh && typing.dataset.edit === fresh.dataset.edit) {
    fresh.replaceWith(typing);
    if (typingFocused) {
      typing.focus({ preventScroll: true });
      typing.setSelectionRange(...caret!);
    }
  }
  const shell = el.querySelector<HTMLElement>('.hub-shell');
  if (scrollTop && shell) shell.scrollTop = scrollTop;
  if (shell) {
    const syncHubScroll = () => {
      const y = shell.scrollTop || 0;
      const span = Math.max(180, window.innerHeight * 0.42);
      const ratio = prefersReducedMotion() ? 0 : Math.max(0, Math.min(1, y / span));
      el.style.setProperty('--hub-scroll', ratio.toFixed(3));
      const hero = shell.querySelector<HTMLElement>('.hub-hero');
      const threshold = hero && hero.offsetHeight ? hero.offsetHeight * 0.65 : 220;
      el.classList.toggle('is-scrolled', y > threshold);
    };
    shell.addEventListener('scroll', syncHubScroll, { passive: true });
    syncHubScroll();
  }

  refreshGlyphs();
  if (chosen) {
    const { hubAction, shotIdx } = chosen.dataset;
    const same = hubFocusElements().findIndex((b) => b.dataset.hubAction === hubAction && b.dataset.shotIdx === shotIdx);
    if (same >= 0) state.gameHub.focusIndex = same;
  }
  if (!fresh) applyGameHubFocus({ scroll: false });
}

// Le prochain succès n'est lu qu'une fois par jeu et par nombre de succès débloqués
function loadNextUp(progress: GameProgress | null) {
  if (!hasTauri || !progress || progress.unlocked >= progress.total) return;
  if (nextUp && nextUp.key === progress.key && nextUp.unlocked === progress.unlocked) return;
  const asked: NextUp = { key: progress.key, unlocked: progress.unlocked, list: nextUp && nextUp.key === progress.key ? nextUp.list : [] };
  nextUp = asked;
  nextAchievements(progress.key).then((list) => {
    if (nextUp !== asked || !list.length) return;
    asked.list = list;
    if (state.gameHub.open) renderGameHub();
  });
}

function openStatusPicker(gameId: string) {
  state.gameHub.picker = { index: GAME_STATUSES.findIndex((s) => s.id === getGameStatus(gameId).id) };
  renderGameHub();
}

function closeStatusPicker() {
  state.gameHub.picker = null;
  renderGameHub();
}

function chooseStatus(gameId: string, index: number) {
  state.gameHub.picker = null;
  setGameStatus(gameId, GAME_STATUSES[index].id);
  renderGameHub();
}

export function handleGameHubClick(e: MouseEvent) {
  const game = state.games.find((g) => g.id === state.gameHub.gameId);
  if (!game) return;
  if (state.gameHub.picker) {
    const option = (e.target as HTMLElement).closest<HTMLElement>('[data-hub-status]');
    if (option) chooseStatus(game.id, Number(option.getAttribute('data-hub-status')));
    else if (!(e.target as HTMLElement).closest<HTMLElement>('.hub-picker-panel')) closeStatusPicker();
    return;
  }
  const btn = (e.target as HTMLElement).closest<HTMLElement>('[data-hub-action]');
  if (!btn) return;
  const at = hubFocusElements().indexOf(btn);
  if (at >= 0) state.gameHub.focusIndex = at;
  const action = btn.getAttribute('data-hub-action');
  if (action === 'play') {
    closeGameHub();
    launchGame(game);
  } else if (action === 'favorite') {
    toggleSelectedFavorite(game);
  } else if (action === 'status') {
    openStatusPicker(game.id);
  } else if (action === 'options') {
    openSettings('game');
  } else if (action === 'edit-note') {
    startNoteEdit(game);
  } else if (action === 'save-note') {
    const input = (document.getElementById('hubNoteInput') as HTMLInputElement | null);
    saveGameNote(game.id, input ? input.value : '');
  } else if (action === 'cancel-note') {
    closeKeyboard();
    state.gameHub.editingNote = false;
    renderGameHub();
  } else if (action === 'moment') {
    openMoment(game);
  } else if (action === 'trailer') {
    openMediaViewer({ kind: 'video', src: mediaOf(game).trailer!, title: game.title });
  } else if (action === 'screenshot') {
    const { shots } = mediaOf(game);
    const idx = Number(btn.getAttribute('data-shot-idx')) || 0;
    if (shots[idx]) openMediaViewer({ kind: 'image', src: shots[idx], title: game.title, gallery: shots, index: idx });
  } else if (action === 'clip') {
    openViewer(btn.getAttribute('data-clip-id')!);
  } else if (action === 'achievements') {
    const progress = achievementsOfGame(game.id);
    if (progress) {
      document.body.classList.add('settings-open');
      openAchievements(progress);
      state.settings.back = null;
    }
  }
}

function statusPickerAction(gameId: string, action: string) {
  const { picker } = state.gameHub;
  if (action === 'cancel') closeStatusPicker();
  else if (action === 'confirm') chooseStatus(gameId, picker!.index);
  else if (action === 'up' || action === 'down') {
    picker!.index = (picker!.index + (action === 'down' ? 1 : -1) + GAME_STATUSES.length) % GAME_STATUSES.length;
    applyGameHubFocus();
  }
}

export function gameHubAction(action: string) {
  const game = state.games.find((g) => g.id === state.gameHub.gameId);
  if (!game) {
    closeGameHub();
    return;
  }
  if (state.gameHub.picker) {
    statusPickerAction(game.id, action);
    return;
  }
  if (action === 'cancel') {
    if (state.gameHub.editingNote) {
      state.gameHub.editingNote = false;
      renderGameHub();
    } else {
      closeGameHub();
    }
    return;
  }
  if (state.gameHub.editingNote) return;
  if (action === 'lb' || action === 'rb') {
    stepGame(action === 'rb' ? 1 : -1);
    return;
  }
  if (action === 'west') {
    toggleSelectedFavorite(game);
    return;
  }
  if (action === 'north') {
    openSettings('game');
    return;
  }
  if (action === 'scroll_up' || action === 'scroll_down') {
    const shell = document.querySelector<HTMLElement>('#gameHub .hub-shell');
    if (shell) shell.scrollBy({ top: (action === 'scroll_down' ? 1 : -1) * (window.innerHeight * 0.24), behavior: 'smooth' });
    return;
  }
  const els = hubFocusElements();
  const current = els[state.gameHub.focusIndex];
  if (!current) return;
  if (action === 'confirm') {
    current.click();
    return;
  }
  if (!['left', 'right', 'up', 'down'].includes(action)) return;
  const next = hubNeighbour(current, action);
  if (next) {
    if (action === 'up' && !hubNeighbour(next, 'up')) reachedTopAt = performance.now();
    state.gameHub.focusIndex = els.indexOf(next);
    applyGameHubFocus();
  } else if (action === 'down') {
    toBottom();
  } else if (action === 'up') {
    const shell = document.querySelector<HTMLElement>('#gameHub .hub-shell');
    if (shell && shell.scrollTop > 4) {
      toTop();
      reachedTopAt = performance.now();
    } else if (performance.now() - reachedTopAt >= 260) {
      closeGameHub();
    }
  }
}
