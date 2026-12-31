/* Fiche d'un jeu : jouer, votre partie, à propos. Ce qui se règle est dans ses Options (settings-game.ts) */
import { patchHtml } from './patch-html.js';
import { syncAmbienceVeil } from './ambience.js';
import { invokeBackend } from './backend.js';
import { openMediaViewer, openViewer } from './clips.js';
import { askToClose } from './close-game.js';
import { GAME_STATUSES } from './constants.js';
import { closeKeyboard, openKeyboardFor, padHintsHtml } from './controller-help.js';
import { DURATION_KINDS, durationsOf } from './durations.js';
import { bump, refreshGlyphs, sayDone } from './feedback.js';
import { capitalize, escapeHtml, formatAbout, formatBytes, formatClipLength, formatPlayed, formatWhen, nameKey, normalizeText, pegiHtml } from './format.js';
import { getGameRating, renderStarsText, saveGameMeta, setGameRating } from './game-meta.js';
import { getVisibleItems, isFavorite } from './games.js';
import { durationGaugeHtml, durationGoal, fallbackHue, refreshGameFacts, renderStage, selectGame } from './home.js';
import { flyCloseHub, prepareOpenFlight, runOpenFlight, stopHubFlight } from './hub-flight.js';
import { getIntlLocale, t } from './i18n.js';
import { isRunning, launchGame } from './launch.js';
import { setGameFavorite } from './library.js';
import { passNotice } from './game-pass.js';
import { momentHtml, momentOf, openMoment } from './moments.js';
import { loopStep } from './navigation.js';
import { gameSessions, lastDays, lastPlayed, playedSeconds, storeTimesText } from './play-time.js';
import { prefersReducedMotion } from './prefs.js';
import { achievementsOfGame, isPlatinumProgress, loadAchievements, nextAchievements, openAchievements, progressHtml } from './profile.js';
import { openSettings } from './settings.js';
import { hasTauri, state } from './state.js';
import { boxOf } from './tv-margin.js';
import { TRASH_ICON, askUninstall, canUninstall } from './uninstall.js';
import { updateText } from './updates.js';
import type { Game } from './types.js';
import type { Achievement, Clip, GameMedia, GameProgress } from './backend-types.js';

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
          return cur && (cur.kind === 'game' || cur.kind === 'luna' || cur.kind === 'xcloud' || cur.kind === 'gfn') ? cur.game : null;
        })());
  if (!game) return;
  await setGameFavorite(game, !isFavorite(game.id));
  if (state.gameHub.open && state.gameHub.gameId === game.id) renderGameHub();
}

export function gameClipsFor(game: Game) {
  if (!game || !Array.isArray(state.clips)) return [];
  const target = nameKey(game.title);
  if (!target) return [];
  return state.clips.filter((c) => nameKey(c.game) === target);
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

  const flight = prepareOpenFlight(game);
  reachedTopAt = 0;
  // Sur « Jouer », juste sous la dernière image de la partie
  state.gameHub = { open: true, gameId: game.id, focusIndex: momentOf(game) ? 1 : 0, editingNote: false, picker: null };
  document.body.classList.add('hub-open');
  syncAmbienceVeil();
  renderGameHub();
  const shell = document.querySelector<HTMLElement>('#gameHub .hub-shell');
  if (shell) shell.scrollTop = 0;
  if (flight) runOpenFlight(flight);

  const refresh = () => {
    if (state.gameHub.open && state.gameHub.gameId === game.id) renderGameHub();
  };
  loadGameExtras(refresh);
  if (hasTauri) {
    if (!hubDiskSizeCache.has(game.id) && game.install_dir) {
      invokeBackend('game_disk_size', { gameId: game.id })
        .then((bytes) => {
          hubDiskSizeCache.set(game.id, Number(bytes) || 0);
          refresh();
        })
        .catch(() => {});
    }
    if (!hubMediaCache.has(game.id)) {
      invokeBackend('game_media', { gameId: game.id })
        .then((media) => {
          hubMediaCache.set(game.id, media || { trailer_url: null, screenshots: [] });
          refresh();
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

/** `covered` : un autre écran la cache déjà, elle s'en va sans se montrer */
export function closeGameHub({ covered = false } = {}) {
  if (!state.gameHub.open) return;
  closeKeyboard();
  const el = document.getElementById('gameHub');
  const gameId = state.gameHub.gameId;
  state.gameHub.open = false;
  state.gameHub.editingNote = false;
  state.gameHub.picker = null;
  syncAmbienceVeil();
  refreshGameFacts();
  if (!el) {
    stopHubFlight();
    document.body.classList.remove('hub-open');
    return;
  }
  el.setAttribute('aria-hidden', 'true');
  // Elle garde ses textes et sa place dans la page le temps de s'effacer
  const clear = () => {
    if (state.gameHub.open) return;
    el.classList.remove('is-scrolled');
    for (const name of ['--hub-scroll', '--hub-veil']) el.style.removeProperty(name);
    el.innerHTML = '';
  };
  if (!covered && !prefersReducedMotion() && gameId && flyCloseHub(el, gameId, clear)) return;
  stopHubFlight();
  document.body.classList.remove('hub-open');
  // La transition de sa classe part de ce qui est à l'écran : se raviser en route ne fait rien sauter
  if (covered || prefersReducedMotion()) clear();
  else Promise.allSettled(el.getAnimations().map((move) => move.finished)).then(clear);
}

const hubFocusElements = () => Array.from(document.querySelectorAll<HTMLElement>('#gameHub [data-hub-focus]'));

// La dernière image, les boutons, votre partie (deux lignes au plus), vos captures, les images du jeu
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
  if (!next) {
    bump(delta > 0 ? 'rb' : 'lb');
    return;
  }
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

const tileHtml = (label: string, body: string, { action = '', className = '' } = {}) => {
  const inside = `<span class="hub-tile-label">${escapeHtml(label)}</span>${body}`;
  return action
    ? `<button type="button" class="hub-tile ${className}" data-hub-focus data-hub-action="${action}">${inside}</button>`
    : `<div class="hub-tile ${className}">${inside}</div>`;
};
const subHtml = (text: string | false | null | undefined) => (text ? `<span class="hub-tile-sub">${escapeHtml(text)}</span>` : '');
const valueHtml = (text: string) => `<strong class="hub-tile-value">${escapeHtml(text)}</strong>`;

// Jamais lancé : une invitation, pas des zéros
function firstPlayCardHtml(game: Game) {
  const times = durationsOf(game);
  const goal = durationGoal(game);
  const sub = times && times.main
    ? t('hub.first_play_time', { time: formatPlayed(times.main) })
    : goal
      ? t('home.duration.estimated', { goal: formatAbout(goal) })
      : t('hub.first_play_ready');
  return `<button type="button" class="hub-tile hub-first-play" data-hub-focus data-hub-action="first-play">
      <span class="hub-first-play-icon" aria-hidden="true"><svg viewBox="0 0 24 24" fill="currentColor"><path d="M8 5.2v13.6a.9.9 0 0 0 1.4.75l10.2-6.8a.9.9 0 0 0 0-1.5L9.4 4.45A.9.9 0 0 0 8 5.2z"/></svg></span>
      <span class="hub-first-play-text"><span class="hub-tile-label">${escapeHtml(t('home.chip.unplayed'))}</span>${valueHtml(t('hub.first_play'))}${subHtml(sub)}</span>
    </button>`;
}

function timeCardHtml(game: Game, played: number) {
  if (played < 60) return '';
  const sessions = gameSessions(game);
  const known = sessions.reduce((sum, s) => sum + s.seconds, 0);
  // La moyenne ne se dit que si Vesper a vu l'essentiel des parties
  const habit = sessions.length > 1 && known >= played * 0.9 && t('hub.sessions', { count: sessions.length, average: formatPlayed(known / sessions.length) });
  const subs = [storeTimesText(game.id), habit].filter((s): s is string => Boolean(s));
  return tileHtml(
    t('hub.playtime'),
    `${valueHtml(formatPlayed(played))}${(subs.length ? subs : [game.store_name || '']).map(subHtml).join('')}${durationGaugeHtml(game, played, { told: true })}`
  );
}

function recentCardHtml(game: Game) {
  const session = gameSessions(game).filter((s) => s.seconds >= 60).at(-1);
  const last = lastPlayed(game);
  // Jouée sans Vesper depuis : sa durée n'est pas connue
  const own = Boolean(session && last <= session.start + session.seconds + 600);
  const at = own ? session!.start : last || (session && session.start);
  if (!at) return '';
  const length = own ? formatPlayed(session!.seconds) : '';
  const days = lastDays(game);
  const week = days.reduce((sum, d) => sum + d.seconds, 0);
  if (week < 60) {
    const date = new Date(at * 1000).toLocaleDateString(getIntlLocale(), { day: 'numeric', month: 'long', year: 'numeric' });
    return tileHtml(t('hub.last_session'), `${valueHtml(capitalize(formatWhen(at)))}${subHtml(date)}${subHtml(length && t('home.played_time', { time: length }))}`);
  }
  const most = Math.max(...days.map((d) => d.seconds));
  const letter = new Intl.DateTimeFormat(getIntlLocale(), { weekday: 'narrow' });
  const bars = days
    .map((d) => `<span class="${d.seconds ? 'played' : ''}"><i style="height:${d.seconds ? Math.max(8, Math.round((d.seconds * 100) / most)) : 0}%"></i><small>${escapeHtml(letter.format(d.at))}</small></span>`)
    .join('');
  return tileHtml(
    t('hub.week'),
    `<span class="hub-week">${valueHtml(formatPlayed(week))}<span class="hub-days" aria-hidden="true">${bars}</span></span>${subHtml(
      [t('launch.last_played', { moment: formatWhen(at) }), length].filter(Boolean).join(' · ')
    )}`
  );
}

// Une seule durée : la jauge du temps de jeu, ou l'invitation, la donne déjà
function durationCardHtml(game: Game, alone: boolean) {
  const times = durationsOf(game);
  const kinds = times ? DURATION_KINDS.filter(({ id }) => times[id]) : [];
  if (!kinds.length || (kinds.length === 1 && !alone)) return '';
  return tileHtml(
    t('hub.duration'),
    `<span class="hub-durations">${kinds.map(({ id, label }) => `<span><span>${escapeHtml(label)}</span><b>${escapeHtml(formatPlayed(times![id]))}</b></span>`).join('')}</span>`
  );
}

function ratingCardHtml(rating: number) {
  return tileHtml(
    t('hub.rating'),
    `<strong class="hub-tile-value hub-stars ${rating ? 'is-stars' : ''}" ${rating ? `aria-label="${escapeHtml(t('home.rating_aria', { rating }))}"` : 'aria-hidden="true"'}>${
      rating ? renderStarsText(rating) : '☆☆☆☆☆'
    }</strong>${subHtml(t(rating ? 'hub.rating_change' : 'hub.rating_invite'))}`,
    { action: 'rating' }
  );
}

/** Deux lignes au plus, chacune sur toute la largeur : jamais une carte seule dans un coin */
function tilesHtml(tiles: string[]) {
  const cut = tiles.length > 4 ? Math.ceil(tiles.length / 2) : tiles.length;
  return [tiles.slice(0, cut), tiles.slice(cut)]
    .filter((line) => line.length)
    .map((line) => `<div class="hub-tiles" data-hub-row>${line.join('')}</div>`)
    .join('');
}

function achievementCardHtml(progress: GameProgress | null) {
  if (!progress || (!progress.total && !progress.unlocked)) return '';
  const next = nextUp && nextUp.key === progress.key ? nextUp.list[0] : null;
  const done = isPlatinumProgress(progress);
  const summary = done
    ? t('hub.ach_all')
    : progress.total > 0
      ? t('hub.ach_percent', { pct: Math.floor((progress.unlocked * 100) / progress.total) })
      : progress.percent != null
        ? t('hub.ach_percent', { pct: progress.percent })
        : String(progress.unlocked);
  return `<button type="button" class="hub-tile" data-hub-focus data-hub-action="achievements">
      <span class="hub-tile-label">${escapeHtml(done || !next ? t('hub.achievements') : t('hub.next_achievement'))}</span>
      ${
        next
          ? `<span class="hub-next">${next.icon ? `<img src="${escapeHtml(next.icon)}" alt="" />` : ''}<span><strong>${escapeHtml(next.title)}</strong>${
              next.description ? `<small>${escapeHtml(next.description)}</small>` : ''
            }</span></span>`
          : `<strong class="hub-tile-value">${escapeHtml(summary)}</strong>`
      }
      ${progressHtml(progress)}
    </button>`;
}

const CLIPS_IN_ROW = 5;
const clipLength = (clip: Clip) => (clip.kind === 'video' ? formatClipLength((clip.duration_ms || 0) / 1000) : '');
const clipText = (clip: Clip) => [capitalize(formatWhen(clip.created)), clipLength(clip)].filter(Boolean).join(' · ');

function clipCardHtml(clip: Clip) {
  return `<button type="button" class="hub-tile hub-tile-clip" data-hub-focus data-hub-action="clip" data-clip-id="${escapeHtml(clip.id)}">
      ${clip.thumb ? `<img src="${escapeHtml(clip.thumb)}" alt="" loading="lazy" />` : ''}
      <span class="hub-tile-label">${escapeHtml(clip.kind === 'video' ? t('hub.last_clip') : t('hub.last_capture'))}</span>
      ${subHtml(clipText(clip))}
    </button>`;
}

const clipRowHtml = (clips: Clip[]) =>
  shotsHtml(
    clips.map(
      (clip) =>
        `<button type="button" class="hub-shot-card hub-shot-named" data-hub-focus data-hub-action="clip" data-clip-id="${escapeHtml(clip.id)}">${
          clip.thumb ? `<img src="${escapeHtml(clip.thumb)}" alt="" loading="lazy" />` : ''
        }<span>${escapeHtml(clipText(clip))}</span></button>`
    )
  );

const shotsHtml = (cards: string[]) => `<div class="hub-shots" data-hub-row style="--shots:${cards.length}">${cards.join('')}</div>`;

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
  return tileHtml(t('hub.note'), note ? `<span class="hub-note-text">${escapeHtml(note)}</span>` : subHtml(t('hub.note_invite')), { action: 'edit-note' });
}

/* À propos */

/** Tout ce que l'accueil ne dit pas. Une case n'est là que si elle a quelque chose à dire */
function factsHtml(game: Game) {
  const d = game.details || {};
  const disk = hubDiskSizeCache.get(game.id) || 0;
  const list = (...parts: (string | false | null | undefined)[]) => parts.filter(Boolean).join(' · ');
  const rows: [string, string | false | null | undefined][] = [
    [t('hub.fact_studio'), d.developer],
    [t('hub.fact_publisher'), d.publisher !== d.developer && d.publisher],
    [
      t('hub.fact_play'),
      list(
        d.controller_support === 'full' && t('hub.tag_pad_full'),
        d.controller_support === 'partial' && t('hub.tag_pad_partial'),
        d.local_coop && t('hub.tag_local_coop')
      )
    ],
    [t('hub.fact_know'), list(d.online_interactions && t('hub.notice_online'), d.in_game_purchases && t('hub.notice_purchases'))],
    [
      t('hub.fact_reviews'),
      list(Boolean(d.metacritic) && `Metacritic ${d.metacritic}`, d.steam_review_score != null && d.steam_review_desc && `${d.steam_review_desc} · ${d.steam_review_score}\u00a0%`)
    ],
    [t('hub.fact_installed'), list(game.store_name, disk > 0 && formatBytes(disk))],
    [t('settings.cat.collections'), list(...state.collections.filter((c) => c.game_ids.includes(game.id)).map((c) => c.name))]
  ];
  return rows
    .filter((entry): entry is [string, string] => Boolean(entry[1]))
    .map(([label, value]) => `<div><dt>${escapeHtml(label)}</dt><dd>${escapeHtml(value)}</dd></div>`)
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
    ? `<button type="button" class="hub-shot-card hub-shot-named" data-hub-focus data-hub-action="trailer">${
        game.hero_data_url ? `<img src="${escapeHtml(game.hero_data_url)}" alt="" loading="lazy" />` : ''
      }<span>${escapeHtml(t('hub.media_trailer'))}</span></button>`
    : '';
  return shotsHtml([
    ...(trailer ? [trailerHtml] : []),
    ...shots
      .slice(0, trailer ? MEDIA_TILES - 1 : MEDIA_TILES)
      .map(
        (url, idx) =>
          `<button type="button" class="hub-shot-card" data-hub-focus data-hub-action="screenshot" data-shot-idx="${idx}" aria-label="${escapeHtml(t('hub.media_screenshot_aria', { index: idx + 1 }))}"><img src="${escapeHtml(url)}" alt="" loading="lazy" /></button>`
      )
  ]);
}

/* Une petite liste : le statut, ou la note */
const PICKERS = {
  status: {
    title: () => t('hub.status'),
    options: () => GAME_STATUSES.map((s) => s.label),
    chosen: (gameId: string) => GAME_STATUSES.findIndex((s) => s.id === getGameStatus(gameId).id),
    choose: (gameId: string, index: number) => setGameStatus(gameId, GAME_STATUSES[index].id)
  },
  rating: {
    title: () => t('hub.rating'),
    options: () => [...[5, 4, 3, 2, 1].map(renderStarsText), t('hub.rating_none')],
    chosen: (gameId: string) => 5 - getGameRating(gameId),
    choose: (gameId: string, index: number) => {
      const rating = 5 - index;
      setGameRating(gameId, rating);
      sayDone(rating ? t('hub.rating_saved', { rating }) : t('hub.rating_none'));
      refreshGameFacts();
    }
  }
};

type HubPickerKind = keyof typeof PICKERS;

interface HubPicker {
  kind: HubPickerKind;
  index: number;
}

const currentPicker = () => state.gameHub.picker as HubPicker | null;

function pickerHtml(gameId: string) {
  const picker = PICKERS[currentPicker()!.kind];
  const chosen = picker.chosen(gameId);
  return `<div class="hub-picker" role="listbox" aria-label="${escapeHtml(picker.title())}">
      <div class="hub-picker-panel">
        <h3>${escapeHtml(picker.title())}</h3>
        ${picker
          .options()
          .map(
            (label, idx) =>
              `<button type="button" class="pick-option" role="option" data-hub-status="${idx}" aria-selected="${idx === chosen}"><span class="set-label">${escapeHtml(label)}</span>${
                idx === chosen
                  ? '<svg class="pick-check" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" aria-hidden="true"><path d="M5 12.5l4.5 4.5L19 7.5"/></svg>'
                  : ''
              }</button>`
          )
          .join('')}
      </div>
    </div>`;
}

/** L'heure, à la place exacte de celle de l'accueil : elle dépend de la taille du texte et de l'en-tête */
function placeHubClock() {
  const clock = document.getElementById('clock');
  const stage = document.querySelector<HTMLElement>('.tv-stage');
  if (!state.gameHub.open || !clock || !stage) return;
  const { left, top: seen, right, height } = boxOf(clock);
  // Sous la Fiche, l'accueil a glissé vers le haut : son heure se mesure comme s'il n'avait pas bougé
  const top = seen - (boxOf(stage).top - stage.offsetTop);
  const { style } = document.getElementById('gameHub')!;
  style.setProperty('--clock-top', `${top}px`);
  style.setProperty('--clock-right', `${window.innerWidth - right}px`);
  // La barre du haut laisse sa place à l'heure, et s'aligne sur elle
  style.setProperty('--clock-room', `${window.innerWidth - left}px`);
  style.setProperty('--clock-line', `${top * 2 + height}px`);
}
window.addEventListener('resize', placeHubClock);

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
  const running = isRunning(game);
  const playLabel = starting ? t('hub.starting') : running ? t('hub.resume') : t('hero.play');
  const moment = momentOf(game);
  const image = game.hero_data_url || '';
  loadNextUp(progress);

  const pegi = pegiHtml(details.pegi, 'hub-pegi');
  const metaLine = [...(details.genres || []), details.year].filter(Boolean).join(' · ');
  const tags = [
    status.id && `<span class="hub-pill status-${escapeHtml(status.id)}">${escapeHtml(status.label)}</span>`,
    passNotice(game) && `<span class="hub-pill">${escapeHtml(passNotice(game))}</span>`,
    update && `<span class="hub-pill hub-pill-accent">${escapeHtml(updateText(update))}</span>`
  ]
    .filter(Boolean)
    .join('');

  // Une carte n'est là que si elle a quelque chose à dire, ou à proposer
  const started = played >= 60 || lastPlayed(game) > 0;
  const { note } = getGameMeta(game.id);
  const clips = gameClipsFor(game).sort((a, b) => b.created - a.created);
  const manyClips = clips.length > 3;
  const tiles = [
    started ? timeCardHtml(game, played) : firstPlayCardHtml(game),
    started && recentCardHtml(game),
    achievementCardHtml(progress),
    clips.length && !manyClips && clipCardHtml(clips[0]),
    durationCardHtml(game, started && played < 60),
    (started || note || state.gameHub.editingNote) && noteCardHtml(game, note),
    (started || rating) && ratingCardHtml(rating)
  ].filter((card): card is string => Boolean(card));

  const facts = factsHtml(game);
  const media = mediaRowHtml(game);
  const about = Boolean(details.description || facts || media);

  // Un redessin venu du fond (succès, durées, clips) ne doit ni effacer une saisie ni remonter la page
  const scrollTop = el.querySelector<HTMLElement>('.hub-shell')?.scrollTop || 0;
  // Une carte de plus arrive : le choix reste sur le même bouton
  const chosen = el.dataset.game === game.id ? hubFocusElements()[state.gameHub.focusIndex] : null;
  // Un autre jeu est une autre page, qui part de zéro
  if (el.dataset.game !== game.id) el.innerHTML = '';
  el.dataset.game = game.id;

  const html = `
    <div class="hub-backdrop ${image ? '' : game.cover_data_url ? 'is-soft' : 'is-plain'}" style="--poster-hue:${fallbackHue(game.title)}" aria-hidden="true">
      ${image || game.cover_data_url ? `<img src="${escapeHtml(image || game.cover_data_url)}" alt="" />` : ''}
      <div class="hub-scrim"></div>
    </div>
    <div class="hub-sticky-bar" aria-hidden="true">
      <div class="hub-sticky-title">${
        game.logo_data_url
          ? `<img class="hub-sticky-logo" src="${escapeHtml(game.logo_data_url)}" alt="" decoding="async" />`
          : escapeHtml(game.title)
      }</div>
      <div class="hub-sticky-actions">
        <button type="button" class="btn-play" tabindex="-1" data-hub-action="play">
          <span class="pad-glyph" data-pad-btn="confirm" data-pad-theme="on-light"></span>
          <span>${escapeHtml(playLabel)}</span>
        </button>
        ${running ? closeButtonHtml('tabindex="-1"') : ''}
      </div>
    </div>
    <span class="hub-clock clock mono">${escapeHtml(document.getElementById('clock')?.textContent || '')}</span>
    <div class="hub-shell">
      <header class="hub-hero">
        <h2 class="hub-title">
          ${
            game.logo_data_url
              ? `<img class="hub-logo" src="${escapeHtml(game.logo_data_url)}" alt="${escapeHtml(game.title)}" decoding="async" />`
              : escapeHtml(game.title)
          }
        </h2>
        ${metaLine || pegi || tags ? `<div class="hub-meta-line">${pegi}${metaLine ? `<span>${escapeHtml(metaLine)}</span>` : ''}${tags}</div>` : ''}
        ${moment ? `<p class="moment hub-moment" data-hub-row>${momentHtml(moment, { attrs: 'data-hub-focus data-hub-action="moment"' })}</p>` : ''}
        <div class="hub-actions" data-hub-row>
          <button type="button" class="btn-play" data-hub-focus data-hub-action="play">
            <span class="pad-glyph" data-pad-btn="confirm" data-pad-theme="on-light"></span>
            <span>${escapeHtml(playLabel)}</span>
          </button>
          ${running ? closeButtonHtml('data-hub-focus') : ''}
          <button type="button" class="btn-secondary btn-fav ${fav ? 'is-fav' : ''}" data-hub-focus data-hub-action="favorite" aria-pressed="${fav}">
            <span class="pad-glyph ${running ? 'key-only' : ''}" data-pad-btn="west"></span>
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
          ${
            canUninstall(game) && !running
              ? `<button type="button" class="btn-secondary hub-uninstall-btn" data-hub-focus data-hub-action="uninstall">
                  ${TRASH_ICON}
                  <span>${escapeHtml(t('storage.uninstall'))}</span>
                </button>`
              : ''
          }
        </div>
      </header>
      <section class="hub-play">
        <h3>${escapeHtml(t('hub.your_game'))}</h3>
        ${tilesHtml(tiles)}
        ${manyClips ? `<h3>${escapeHtml(t('hub.clips'))}</h3>${clipRowHtml(clips.slice(0, CLIPS_IN_ROW))}` : ''}
      </section>
      ${
        about
          ? `<section class="hub-about">
        <h3>${escapeHtml(t('hub.about'))}</h3>
        ${details.description ? `<p class="hub-description">${escapeHtml(details.description)}</p>` : ''}
        ${facts ? `<dl class="hub-facts">${facts}</dl>` : ''}
        ${media}
      </section>`
          : ''
      }
    </div>
    <footer class="hub-foot">
      ${padHintsHtml([
        ['lb rb', t('hub.other_game')],
        ['north', t('hero.options')],
        ['cancel', t('settings.back')]
      ])}
    </footer>
    ${state.gameHub.picker ? pickerHtml(game.id) : ''}
  `;
  patchHtml(el, html, 'focused-row');

  const fresh = el.querySelector<HTMLInputElement>('[data-edit]');
  const shell = el.querySelector<HTMLElement>('.hub-shell');
  if (scrollTop && shell) shell.scrollTop = scrollTop;
  if (shell) {
    const syncHubScroll = () => {
      const y = shell.scrollTop || 0;
      const span = Math.max(180, window.innerHeight * 0.42);
      const ratio = prefersReducedMotion() ? 0 : Math.max(0, Math.min(1, y / span));
      el.style.setProperty('--hub-scroll', ratio.toFixed(3));
      // Le voile n'est pas un mouvement : il vient aussi en animations réduites, et il est entier en bas de page
      const end = shell.scrollHeight - shell.clientHeight;
      el.style.setProperty('--hub-veil', Math.max(0, Math.min(1, y / Math.min(span, end > 0 ? end : span))).toFixed(3));
      // La barre haute n'apparaît qu'une fois le bouton « Jouer » sorti de l'écran : jamais deux « Jouer » ensemble
      const actions = shell.querySelector<HTMLElement>('.hub-actions');
      const threshold = actions && actions.offsetHeight ? actions.offsetTop + actions.offsetHeight - 24 : 220;
      el.classList.toggle('is-scrolled', y > threshold);
    };
    shell.onscroll = syncHubScroll; // la page reste la même d'un dessin à l'autre
    syncHubScroll();
  }

  placeHubClock();
  refreshGlyphs();
  if (chosen) {
    const { hubAction, shotIdx, clipId } = chosen.dataset;
    const like = hubFocusElements().map((b) => b.dataset).map((d) => d.hubAction === hubAction && d.shotIdx === shotIdx && (d.clipId === clipId ? 2 : 1));
    const same = like.includes(2) ? like.indexOf(2) : like.indexOf(1);
    if (same >= 0) state.gameHub.focusIndex = same;
    else if (hubAction === 'close-game') state.gameHub.focusIndex = 0; // fermé : Reprendre redevient Jouer
  }
  if (!fresh) applyGameHubFocus({ scroll: false });
}

// Le prochain succès n'est lu qu'une fois par jeu et par nombre de succès débloqués
function loadNextUp(progress: GameProgress | null) {
  if (!hasTauri || !progress || isPlatinumProgress(progress)) return;
  if (nextUp && nextUp.key === progress.key && nextUp.unlocked === progress.unlocked) return;
  const asked: NextUp = { key: progress.key, unlocked: progress.unlocked, list: nextUp && nextUp.key === progress.key ? nextUp.list : [] };
  nextUp = asked;
  nextAchievements(progress.key).then((list) => {
    if (nextUp !== asked || !list.length) return;
    asked.list = list;
    if (state.gameHub.open) renderGameHub();
  });
}

function openPicker(kind: HubPickerKind, gameId: string) {
  const next: HubPicker = { kind, index: PICKERS[kind].chosen(gameId) };
  state.gameHub.picker = next;
  renderGameHub();
}

function closePicker() {
  state.gameHub.picker = null;
  renderGameHub();
}

function choosePicked(gameId: string, index: number) {
  const { kind } = currentPicker()!;
  state.gameHub.picker = null;
  PICKERS[kind].choose(gameId, index);
  renderGameHub();
}

const closeButtonHtml = (attrs: string) =>
  `<button type="button" class="btn-secondary is-closing" ${attrs} data-hub-action="close-game"><span class="pad-glyph pad-only" data-pad-btn="west"></span><span>${escapeHtml(t('common.close'))}</span></button>`;

export function handleGameHubClick(e: MouseEvent) {
  const game = state.games.find((g) => g.id === state.gameHub.gameId);
  if (!game) return;
  if (state.gameHub.picker) {
    const option = (e.target as HTMLElement).closest<HTMLElement>('[data-hub-status]');
    if (option) choosePicked(game.id, Number(option.getAttribute('data-hub-status')));
    else if (!(e.target as HTMLElement).closest<HTMLElement>('.hub-picker-panel')) closePicker();
    return;
  }
  const btn = (e.target as HTMLElement).closest<HTMLElement>('[data-hub-action]');
  if (!btn) return;
  const at = hubFocusElements().indexOf(btn);
  if (at >= 0) state.gameHub.focusIndex = at;
  const action = btn.getAttribute('data-hub-action');
  if (action === 'play' || action === 'first-play') {
    launchGame(game); // l'écran de lancement la referme, une fois devant elle
  } else if (action === 'close-game') {
    askToClose();
  } else if (action === 'favorite') {
    toggleSelectedFavorite(game);
  } else if (action === 'status' || action === 'rating') {
    openPicker(action, game.id);
  } else if (action === 'options') {
    openSettings('game');
  } else if (action === 'uninstall') {
    askUninstall(game);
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

function pickerAction(gameId: string, action: string) {
  const picker = currentPicker()!;
  if (action === 'cancel') closePicker();
  else if (action === 'confirm') choosePicked(gameId, picker.index);
  else if (action === 'up' || action === 'down') {
    picker.index = loopStep(picker.index, action === 'down' ? 1 : -1, PICKERS[picker.kind].options().length);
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
    pickerAction(game.id, action);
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
    if (isRunning(game) && state.usingPad) askToClose(); // au clavier, F reste le favori
    else toggleSelectedFavorite(game);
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
  if (!['left', 'right', 'up', 'down'].includes(action)) {
    bump(action);
    return;
  }
  const next = hubNeighbour(current, action);
  if (next) {
    if (action === 'up' && !hubNeighbour(next, 'up')) reachedTopAt = performance.now();
    state.gameHub.focusIndex = els.indexOf(next);
    applyGameHubFocus();
  } else if (action === 'left' || action === 'right') {
    bump(action);
  } else if (action === 'down') {
    const shell = document.querySelector<HTMLElement>('#gameHub .hub-shell');
    if (shell && shell.scrollHeight - shell.clientHeight - shell.scrollTop > 4) toBottom();
    else bump(action);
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
