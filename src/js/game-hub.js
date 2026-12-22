/* Hub complet d’un jeu et raccourci direct Favori */
import { invokeBackend } from './backend.js';
import { openClips, openMediaViewer, openViewer } from './clips.js';
import { GAME_STATUSES, PEGI_LOGOS } from './constants.js';
import { closeKeyboard, openKeyboardFor, padHintsHtml, padLabels } from './controller-help.js';
import { effectivePresetForGame, findAudioName } from './displays.js';
import { DURATION_KINDS, durationsOf, igdbReady, saveOwnTime } from './durations.js';
import { refreshGlyphs, showToast } from './feedback.js';
import {
  escapeHtml,
  formatBytes,
  formatClipLength,
  formatHdr,
  formatHz,
  formatMoment,
  formatPlayed,
  formatRes,
  formatUnlockDate,
  normalizeText
} from './format.js';
import { getGameRating, saveGameMeta, setGameRating } from './game-meta.js';
import { getVisibleItems, isFavorite } from './games.js';
import { renderDetailsPeek, renderHeroDetails } from './home.js';
import { t } from './i18n.js';
import { isRunning, launchGame } from './launch.js';
import { setGameFavorite } from './library.js';
import { allSessions, lastPlayed, playedSeconds } from './play-time.js';
import { achievementsOfGame, loadAchievements, openAchievements, progressHtml } from './profile.js';
import { openSettings } from './settings.js';
import { hasTauri, state } from './state.js';
import { updateText } from './updates.js';

export function getGameMeta(gameId) {
  return (gameId && state.gameMeta[gameId]) || {};
}

export function getGameStatus(gameId) {
  const id = getGameMeta(gameId).status || '';
  return GAME_STATUSES.find((s) => s.id === id) || GAME_STATUSES[0];
}

export function cycleGameStatus(gameId) {
  if (!gameId) return;
  const current = getGameStatus(gameId);
  const next = GAME_STATUSES[(GAME_STATUSES.findIndex((s) => s.id === current.id) + 1) % GAME_STATUSES.length];
  saveGameMeta(gameId, { status: next.id });
  showToast(next.id ? t('hub.status_toast', { label: next.label }) : t('hub.status_cleared'));
  if (state.gameHub.open && state.gameHub.gameId === gameId) renderGameHub();
}

export function saveGameNote(gameId, rawNote) {
  if (!gameId) return;
  const note = String(rawNote || '').trim().slice(0, 240);
  saveGameMeta(gameId, { note });
  state.gameHub.editingNote = false;
  closeKeyboard();
  showToast(note ? t('hub.note_saved') : t('hub.note_cleared'));
  if (state.gameHub.open && state.gameHub.gameId === gameId) renderGameHub();
}

export function saveGameDuration(gameId, kind, rawValue) {
  if (!gameId || !kind) return;
  const game = state.games.find((g) => g.id === gameId);
  if (!game) return;
  const clean = String(rawValue || '').trim();
  try {
    saveOwnTime(game, kind, clean);
  } catch (err) {
    showToast(err && err.message ? err.message : String(err), true);
    return;
  }
  state.gameHub.editingDuration = null;
  closeKeyboard();
  showToast(clean ? t('hub.duration_saved') : t('hub.duration_cleared'));
  if (state.gameHub.open && state.gameHub.gameId === gameId) renderGameHub();
}

export async function toggleSelectedFavorite(explicitGame) {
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

export function gameClipsFor(game) {
  if (!game || !Array.isArray(state.clips)) return [];
  const target = normalizeText(game.title);
  if (!target) return [];
  return state.clips.filter((c) => normalizeText(c.game || '') === target);
}

function gameSessionsFor(gameId) {
  return allSessions()
    .filter((s) => s.game_id === gameId && s.seconds >= 60)
    .slice()
    .sort((a, b) => (b.start || 0) - (a.start || 0))
    .slice(0, 5);
}

function gameUpdateFor(game) {
  if (!game || !Array.isArray(state.updates)) return null;
  const low = normalizeText(game.title);
  return state.updates.find((u) => u.game_id === game.id || normalizeText(u.title || '') === low) || null;
}

const hubDiskSizeCache = new Map();
const hubMediaCache = new Map();
let reachedTopAt = 0;

export function openGameHub(gameId) {
  let id = gameId;
  if (!id) {
    const cur = getVisibleItems()[state.selectedIndex];
    if (!cur || cur.kind !== 'game') return;
    id = cur.game.id;
  }
  const game = state.games.find((g) => g.id === id);
  if (!game) return;

  reachedTopAt = 0;
  state.gameHub = { open: true, gameId: game.id, focusIndex: 0, editingNote: false, editingDuration: null };
  document.body.classList.add('hub-open');
  renderGameHub();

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
export function loadGameExtras(refresh) {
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
  state.gameHub.editingDuration = null;
  document.body.classList.remove('hub-open');
  const el = document.getElementById('gameHub');
  if (el) {
    el.setAttribute('aria-hidden', 'true');
    el.innerHTML = '';
  }
  renderHeroDetails();
  renderDetailsPeek();
}

function hubFocusElements() {
  return Array.from(document.querySelectorAll('#gameHub [data-hub-focus]'));
}

// Rectangles 2D : vraies positions à l'écran, ou grille visuelle fidèle en test (jsdom)
function hubElementRects(els) {
  const real = els.map((el) => {
    const r = typeof el.getBoundingClientRect === 'function' ? el.getBoundingClientRect() : null;
    if (!r) return { left: 0, right: 0, top: 0, bottom: 0, width: 0, height: 0, cx: 0, cy: 0 };
    return {
      left: r.left,
      right: r.right,
      top: r.top,
      bottom: r.bottom,
      width: r.width,
      height: r.height,
      cx: (r.left + r.right) / 2,
      cy: (r.top + r.bottom) / 2
    };
  });
  if (real.some((r) => r.width > 0 && r.height > 0)) return real;

  // Secours structurel 2D pour jsdom (reproduit exactement les colonnes et rangées visuelles)
  const map = new Map();
  const box = (left, top, width, height) => ({
    left,
    top,
    right: left + width,
    bottom: top + height,
    width,
    height,
    cx: left + width / 2,
    cy: top + height / 2
  });

  const actions = Array.from(document.querySelectorAll('#gameHub .hub-actions [data-hub-focus]'));
  actions.forEach((el, i) => map.set(el, box(200 + i * 170, 0, 155, 50)));

  const kpis = Array.from(document.querySelectorAll('#gameHub .hub-kpis [data-hub-focus]'));
  kpis.forEach((el, i) => map.set(el, box(250 + i * 260, 100, 240, 80)));

  const cols = document.querySelectorAll('#gameHub .hub-col');
  const leftCol = cols[0];
  const rightCol = cols[1];

  if (leftCol) {
    let y = 220;
    const leftEls = Array.from(leftCol.querySelectorAll('[data-hub-focus]'));
    const handled = new Set();
    leftEls.forEach((el) => {
      if (handled.has(el)) return;
      const group = el.closest('.hub-duration-actions, .hub-stars');
      if (group) {
        const siblings = Array.from(group.querySelectorAll('[data-hub-focus]'));
        const w = Math.floor(490 / Math.max(1, siblings.length));
        siblings.forEach((sib, idx) => {
          map.set(sib, box(idx * w, y, Math.max(50, w - 12), 50));
          handled.add(sib);
        });
        y += 70;
      } else {
        map.set(el, box(0, y, 490, 56));
        handled.add(el);
        y += 76;
      }
    });
  }

  if (rightCol) {
    let y = 220;
    const clips = Array.from(rightCol.querySelectorAll('.hub-clips-grid [data-hub-focus]'));
    clips.forEach((el, i) => {
      const col = i % 2;
      const row = Math.floor(i / 2);
      map.set(el, box(520 + col * 240, y + row * 120, 220, 100));
    });
    if (clips.length) y += Math.ceil(clips.length / 2) * 120 + 20;
    const rest = Array.from(rightCol.querySelectorAll('[data-hub-focus]')).filter((el) => !map.has(el));
    rest.forEach((el) => {
      map.set(el, box(520, y, 460, 56));
      y += 76;
    });
  }

  return els.map((el, i) => map.get(el) || box(0, 600 + i * 60, 200, 50));
}

function findSpatialNext(els, currentIdx, direction) {
  const rects = hubElementRects(els);
  const cur = rects[currentIdx];
  if (!cur) return -1;
  let bestIdx = -1;
  let bestScore = Infinity;

  for (let i = 0; i < rects.length; i++) {
    if (i === currentIdx) continue;
    const cand = rects[i];
    let primaryGap = 0;
    let perpGap = 0;
    let centerPerp = 0;

    if (direction === 'right') {
      if (cand.cx <= cur.cx + 2) continue;
      if (cand.left < cur.right - 2 && cand.right <= cur.right + 2) continue;
      primaryGap = Math.max(0, cand.left - cur.right);
      perpGap = cand.top > cur.bottom ? cand.top - cur.bottom : cur.top > cand.bottom ? cur.top - cand.bottom : 0;
      centerPerp = Math.abs(cand.cy - cur.cy);
    } else if (direction === 'left') {
      if (cand.cx >= cur.cx - 2) continue;
      if (cand.right > cur.left + 2 && cand.left >= cur.left - 2) continue;
      primaryGap = Math.max(0, cur.left - cand.right);
      perpGap = cand.top > cur.bottom ? cand.top - cur.bottom : cur.top > cand.bottom ? cur.top - cand.bottom : 0;
      centerPerp = Math.abs(cand.cy - cur.cy);
    } else if (direction === 'down') {
      if (cand.cy <= cur.cy + 2) continue;
      if (cand.top < cur.bottom - 2 && cand.bottom <= cur.bottom + 2) continue;
      primaryGap = Math.max(0, cand.top - cur.bottom);
      perpGap = cand.left > cur.right ? cand.left - cur.right : cur.left > cand.right ? cur.left - cand.right : 0;
      centerPerp =
        perpGap === 0 && cand.width < cur.width * 0.7
          ? Math.abs(cand.left - cur.left)
          : Math.abs(cand.cx - cur.cx);
    } else if (direction === 'up') {
      if (cand.cy >= cur.cy - 2) continue;
      if (cand.bottom > cur.top + 2 && cand.top >= cur.top - 2) continue;
      primaryGap = Math.max(0, cur.top - cand.bottom);
      perpGap = cand.left > cur.right ? cand.left - cur.right : cur.left > cand.right ? cur.left - cand.right : 0;
      centerPerp =
        perpGap === 0 && cand.width < cur.width * 0.7
          ? Math.abs(cand.left - cur.left)
          : Math.abs(cand.cx - cur.cx);
    } else {
      continue;
    }

    const score = primaryGap + perpGap * 4 + centerPerp * 0.25;
    if (score < bestScore) {
      bestScore = score;
      bestIdx = i;
    }
  }
  return bestIdx;
}

export function applyGameHubFocus({ scroll = true } = {}) {
  const els = hubFocusElements();
  if (!els.length) return;
  state.gameHub.focusIndex = Math.max(0, Math.min(els.length - 1, state.gameHub.focusIndex));
  els.forEach((el, idx) => el.classList.toggle('focused-row', idx === state.gameHub.focusIndex));
  if (!scroll) return;
  const target = els[state.gameHub.focusIndex];
  if (!target) return;
  const reduced = window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  const behavior = reduced ? 'auto' : 'smooth';
  const shell = document.querySelector('#gameHub .hub-shell');
  if (shell && target.closest('.hub-actions') && typeof shell.scrollTo === 'function') {
    shell.scrollTo({ top: 0, behavior });
  } else if (shell && findSpatialNext(els, state.gameHub.focusIndex, 'down') < 0 && typeof shell.scrollTo === 'function') {
    shell.scrollTo({ top: shell.scrollHeight, behavior });
  } else if (typeof target.scrollIntoView === 'function') {
    target.scrollIntoView({ behavior, block: 'nearest', inline: 'nearest' });
  }
}

function startNoteEdit(game) {
  state.gameHub.editingDuration = null;
  state.gameHub.editingNote = true;
  renderGameHub();
  const input = document.getElementById('hubNoteInput');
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

function startDurationEdit(game, kind) {
  state.gameHub.editingNote = false;
  state.gameHub.editingDuration = kind;
  renderGameHub();
  const input = document.getElementById('hubDurationInput');
  if (!input) return;
  if (state.usingPad) {
    openKeyboardFor(input, {
      onConfirm: () => saveGameDuration(game.id, kind, input.value),
      onClose: () => {
        state.gameHub.editingDuration = null;
        renderGameHub();
      }
    });
  } else {
    input.focus();
    input.select();
  }
}

function durationCardHtml(game, times, played) {
  const own = (state.gameMeta[game.id] || {}).times || {};
  const known = times || {};
  let summaryHtml = '';
  if (times) {
    const longest = Math.max(times.main, times.extra, times.full);
    const lines = DURATION_KINDS.filter(({ id }) => times[id])
      .map(({ id, label }) => {
        const size = (times[id] * 100) / longest;
        const done = Math.min(100, (played * 100) / times[id]);
        return `<span class="time-line"><span>${escapeHtml(label)}</span><span class="time-track"><i style="width:${size}%"><b style="width:${done}%"></b></i></span><strong class="mono">${escapeHtml(formatPlayed(times[id]))}</strong></span>`;
      })
      .join('');
    const goal = times.main || times.extra || times.full;
    const left = goal - played;
    const you =
      played < 60
        ? t('hub.dur_not_started')
        : left > 0
          ? t(times.main ? 'hub.dur_left_main' : 'hub.dur_left', { played: formatPlayed(played), left: formatPlayed(left) })
          : t(times.main ? 'hub.dur_over_main' : 'hub.dur_over', { played: formatPlayed(played) });
    summaryHtml = `<div class="time-lines">${lines}</div><p class="hub-muted">${escapeHtml(you)}</p>`;
  } else {
    const why = igdbReady()
      ? t('hub.dur_none_igdb')
      : t('hub.dur_none');
    summaryHtml = `<p class="hub-muted">${escapeHtml(why)}</p>`;
  }

  const rowsHtml = DURATION_KINDS.map(({ id, label }) => {
    if (state.gameHub.editingDuration === id) {
      const current = own[id] ? formatPlayed(own[id]) : '';
      return `<div class="hub-duration-editor">
        <label class="hub-duration-edit-label" for="hubDurationInput">${escapeHtml(t('hub.dur_edit_label', { label }))}</label>
        <input type="text" id="hubDurationInput" data-edit="${escapeHtml(game.id)}|${id}" class="hub-note-input mono" maxlength="10" value="${escapeHtml(current)}" placeholder="${escapeHtml(t('hub.dur_edit_placeholder'))}" autocomplete="off" />
        <div class="hub-note-actions">
          <button type="button" class="btn-play btn-compact" data-hub-action="save-duration" data-duration-kind="${id}">${escapeHtml(t('common.save'))}</button>
          <button type="button" class="btn-secondary btn-compact" data-hub-action="cancel-duration">${escapeHtml(t('common.cancel'))}</button>
        </div>
      </div>`;
    }
    const val = known[id] ? formatPlayed(known[id]) : t('hub.dur_define');
    return `<button type="button" class="hub-duration-row" data-hub-focus data-hub-action="edit-duration" data-duration-kind="${id}">
      <span>${escapeHtml(label)}${own[id] ? ` <small class="hub-duration-own">${escapeHtml(t('hub.dur_own_tag'))}</small>` : ''}</span>
      <strong class="mono">${escapeHtml(val)}</strong>
    </button>`;
  }).join('');

  const actionsHtml = `<div class="hub-duration-actions">
    <button type="button" class="btn-secondary btn-compact" data-hub-focus data-hub-action="hltb">HowLongToBeat</button>
    ${!igdbReady() ? `<button type="button" class="btn-secondary btn-compact" data-hub-focus data-hub-action="igdb-settings">${escapeHtml(t('hub.dur_fill_igdb'))}</button>` : ''}
  </div>`;

  return `<section class="hub-card">
    <h3>${escapeHtml(t('hub.duration'))}</h3>
    ${summaryHtml}
    <div class="hub-duration-list">${rowsHtml}</div>
    ${actionsHtml}
  </section>`;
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
  const meta = getGameMeta(game.id);
  const details = game.details || {};
  const preset = effectivePresetForGame(game.id);
  const progress = achievementsOfGame(game.id);
  const played = playedSeconds(game.id);
  const sessions = gameSessionsFor(game.id);
  const times = durationsOf(game);
  const clips = gameClipsFor(game);
  const update = gameUpdateFor(game);
  const heroSrc = game.hero_data_url || game.cover_data_url || '';
  const coverSrc = game.cover_data_url || game.hero_data_url || '';
  const starting = Boolean(state.launching && state.launching.id === game.id);

  const pegi = PEGI_LOGOS[details.pegi]
    ? `<img class="hub-pegi" src="assets/pegi/${PEGI_LOGOS[details.pegi]}" alt="${escapeHtml(
        details.pegi === '!' ? t('hub.pegi_parental') : t('hub.pegi_age', { age: details.pegi })
      )}" />`
    : '';

  const rating = getGameRating(game.id);
  const diskBytes = hubDiskSizeCache.get(game.id) || 0;
  const cachedMedia = hubMediaCache.get(game.id) || {};
  const screenshots =
    (cachedMedia.screenshots && cachedMedia.screenshots.length ? cachedMedia.screenshots : details.screenshots) || [];
  const trailerUrl = cachedMedia.trailer_url || null;

  const tags = [
    `<span class="hub-pill">${escapeHtml(game.store_name)}</span>`,
    status.id ? `<span class="hub-pill hub-pill-status status-${escapeHtml(status.id)}">${escapeHtml(status.label)}</span>` : '',
    details.controller_support === 'full'
      ? `<span class="hub-pill hub-pill-accent">${escapeHtml(t('hub.tag_pad_full'))}</span>`
      : details.controller_support === 'partial'
        ? `<span class="hub-pill">${escapeHtml(t('hub.tag_pad_partial'))}</span>`
        : '',
    details.local_coop ? `<span class="hub-pill hub-pill-coop">${escapeHtml(t('hub.tag_local_coop'))}</span>` : '',
    details.metacritic
      ? `<span class="hub-pill hub-pill-mc mono ${details.metacritic >= 75 ? 'is-good' : ''}">Metacritic ${details.metacritic}</span>`
      : '',
    details.steam_review_score != null && details.steam_review_desc
      ? `<span class="hub-pill">${escapeHtml(details.steam_review_desc)} · ${details.steam_review_score} %</span>`
      : '',
    diskBytes > 0 ? `<span class="hub-pill mono">${escapeHtml(formatBytes(diskBytes))}</span>` : '',
    preset.hasCustom ? `<span class="hub-pill hub-pill-accent">${escapeHtml(t('hub.tag_custom_tv'))}</span>` : '',
    update ? `<span class="hub-pill hub-pill-accent">${escapeHtml(updateText(update))}</span>` : ''
  ]
    .filter(Boolean)
    .join('');

  const metaLine = [...(details.genres || []), details.year, details.developer || details.publisher]
    .filter(Boolean)
    .join(' · ');

  const notices = [
    details.online_interactions && t('hub.notice_online'),
    details.in_game_purchases && t('hub.notice_purchases')
  ].filter(Boolean);

  const lastPlayedLabel = sessions.length
    ? t('hub.last_played', { moment: formatMoment(sessions[0].start) })
    : lastPlayed(game) > 0
      ? t('hub.last_played', { moment: formatMoment(lastPlayed(game)) })
      : t('hub.no_sessions');

  const recentAchievements =
    progress && state.achievements && Array.isArray(state.achievements.recent)
      ? state.achievements.recent.filter((a) => a.game_key === progress.key).slice(0, 4)
      : [];

  const audioName = findAudioName(preset.audio_device_id);

  const clipsSectionHtml = clips.length
    ? `<div class="hub-clips-grid">${clips
        .slice(0, 8)
        .map(
          (clip) => `
        <button type="button" class="hub-clip-card" data-hub-focus data-hub-action="clip" data-clip-id="${escapeHtml(clip.id)}">
          <span class="hub-clip-thumb">
            ${clip.thumb ? `<img src="${escapeHtml(clip.thumb)}" alt="" loading="lazy" />` : '<span class="hub-clip-empty"></span>'}
            <span class="hub-clip-badge mono">${
              clip.kind === 'video' ? formatClipLength((clip.duration_ms || 0) / 1000) : escapeHtml(t('hub.clip_screenshot'))
            }</span>
          </span>
          <span class="hub-clip-date">${escapeHtml(formatMoment(clip.created))}</span>
        </button>`
        )
        .join('')}</div>
      <div class="hub-card-foot">
        <button type="button" class="btn-secondary btn-compact" data-hub-focus data-hub-action="all-clips">${escapeHtml(t('hub.clips_all'))}</button>
      </div>`
    : `<div class="hub-empty">
        <p ${state.globalProfile.clips_enabled ? 'data-device-clip-hint' : ''}>${
          state.globalProfile.clips_enabled
            ? state.usingPad
              ? escapeHtml(t('hub.clips_empty_pad', { button: padLabels().create }))
              : escapeHtml(t('hub.clips_empty_kb'))
            : escapeHtml(t('hub.clips_disabled'))
        }</p>
        ${
          state.globalProfile.clips_enabled
            ? `<button type="button" class="btn-secondary btn-compact" data-hub-focus data-hub-action="all-clips">${escapeHtml(t('hub.clips_all'))}</button>`
            : `<button type="button" class="btn-secondary btn-compact" data-hub-focus data-hub-action="clips-settings">${escapeHtml(t('hub.clips_enable'))}</button>`
        }
      </div>`;

  const noteHtml = state.gameHub.editingNote
    ? `<div class="hub-note-editor">
        <input type="text" id="hubNoteInput" data-edit="${escapeHtml(game.id)}|note" class="hub-note-input" maxlength="240" value="${escapeHtml(meta.note || '')}" placeholder="${escapeHtml(t('hub.note_placeholder'))}" autocomplete="off" />
        <div class="hub-note-actions">
          <button type="button" class="btn-play btn-compact" data-hub-action="save-note">${escapeHtml(t('common.save'))}</button>
          <button type="button" class="btn-secondary btn-compact" data-hub-action="cancel-note">${escapeHtml(t('common.cancel'))}</button>
        </div>
      </div>`
    : `<button type="button" class="hub-note-box" data-hub-focus data-hub-action="edit-note">
        <span class="hub-note-text ${meta.note ? '' : 'is-placeholder'}">${escapeHtml(
          meta.note || t('hub.note_empty')
        )}</span>
        <span class="hub-note-cta">${escapeHtml(meta.note ? t('hub.note_edit') : t('hub.note_write'))}</span>
      </button>`;

  const ratingSectionHtml = `<section class="hub-card">
    <div class="hub-card-head">
      <h3>${escapeHtml(t('hub.rating'))}</h3>
      ${rating ? `<span class="hub-muted mono">${rating} / 5</span>` : `<span class="hub-muted">${escapeHtml(t('hub.rating_none'))}</span>`}
    </div>
    <div class="hub-stars" role="group" aria-label="${escapeHtml(t('hub.rating_aria'))}">
      ${[1, 2, 3, 4, 5]
        .map(
          (n) =>
            `<button type="button" class="hub-star-btn ${n <= rating ? 'is-on' : ''}" data-hub-focus data-hub-action="rate" data-rate="${n}" aria-label="${escapeHtml(t(n > 1 ? 'hub.rating_star_other' : 'hub.rating_star_one', { count: n }))}" aria-pressed="${n === rating}">★</button>`
        )
        .join('')}
      ${rating ? `<button type="button" class="btn-secondary btn-compact" data-hub-focus data-hub-action="rate" data-rate="0">${escapeHtml(t('hub.rating_clear'))}</button>` : ''}
    </div>
  </section>`;

  const mediaSectionHtml =
    screenshots.length || trailerUrl
      ? `<section class="hub-card">
          <div class="hub-card-head">
            <h3>${escapeHtml(t('hub.media'))}</h3>
            ${
              trailerUrl
                ? `<button type="button" class="btn-secondary btn-compact" data-hub-focus data-hub-action="trailer">${escapeHtml(t('hub.media_trailer'))}</button>`
                : ''
            }
          </div>
          ${
            screenshots.length
              ? `<div class="hub-shots-grid">${screenshots
                  .slice(0, 6)
                  .map(
                    (url, idx) =>
                      `<button type="button" class="hub-shot-card" data-hub-focus data-hub-action="screenshot" data-shot-idx="${idx}" aria-label="${escapeHtml(t('hub.media_screenshot_aria', { index: idx + 1 }))}"><img src="${escapeHtml(url)}" alt="" loading="lazy" /></button>`
                  )
                  .join('')}</div>`
              : ''
          }
        </section>`
      : '';

  const sessionsHtml = sessions.length
    ? `<section class="hub-card">
        <h3>${escapeHtml(t('hub.sessions'))}</h3>
        <ul class="hub-sessions">
          ${sessions
            .map(
              (s) => `<li><span>${escapeHtml(formatMoment(s.start))}</span><strong class="mono">${escapeHtml(formatPlayed(s.seconds))}</strong></li>`
            )
            .join('')}
        </ul>
      </section>`
    : '';

  const achievementsSectionHtml = progress
    ? `<section class="hub-card">
        <div class="hub-card-head">
          <h3>${escapeHtml(t('hub.achievements'))}</h3>
          <button type="button" class="btn-secondary btn-compact" data-hub-focus data-hub-action="achievements">${escapeHtml(t('hub.ach_see_all'))}</button>
        </div>
        <div class="hub-ach-summary">
          ${progressHtml(progress)}
        </div>
        ${
          recentAchievements.length
            ? `<ul class="hub-ach-list">${recentAchievements
                .map(
                  (a) => `<li>
                ${a.icon ? `<img src="${escapeHtml(a.icon)}" alt="" />` : '<span class="hub-ach-dot"></span>'}
                <div>
                  <strong>${escapeHtml(a.title)}</strong>
                  <span>${escapeHtml(a.description || formatUnlockDate(a.unlocked_at))}</span>
                </div>
              </li>`
                )
                .join('')}</ul>`
            : `<p class="hub-muted">${escapeHtml(t('hub.ach_summary', { unlocked: progress.unlocked, total: progress.total }))}</p>`
        }
      </section>`
    : '';

  // Un redessin venu du fond (succès, durées, clips) ne doit ni effacer une saisie ni remonter la page
  const scrollTop = el.querySelector('.hub-shell')?.scrollTop || 0;
  const typing = el.querySelector('[data-edit]');
  const typingFocused = typing && typing === document.activeElement;
  const caret = typingFocused ? [typing.selectionStart, typing.selectionEnd] : null;

  el.innerHTML = `
    <div class="hub-backdrop" aria-hidden="true">
      ${heroSrc ? `<img src="${escapeHtml(heroSrc)}" alt="" />` : ''}
      <div class="hub-scrim"></div>
    </div>
    <div class="hub-shell">
      <header class="hub-hero">
        <div class="hub-poster">
          ${coverSrc ? `<img src="${escapeHtml(coverSrc)}" alt="${escapeHtml(game.title)}" />` : `<span>${escapeHtml(game.title)}</span>`}
        </div>
        <div class="hub-identity">
          <div class="hub-tags">${tags}</div>
          <h2 class="hub-title">
            ${
              game.logo_data_url
                ? `<img class="hub-logo" src="${escapeHtml(game.logo_data_url)}" alt="${escapeHtml(game.title)}" />`
                : escapeHtml(game.title)
            }
          </h2>
          ${metaLine ? `<p class="hub-meta-line">${pegi}<span>${escapeHtml(metaLine)}</span></p>` : ''}
          <div class="hub-actions">
            <button type="button" class="btn-play" data-hub-focus data-hub-action="play">
              <span class="pad-glyph" data-pad-btn="confirm" data-pad-theme="on-light"></span>
              <span>${escapeHtml(starting ? t('hub.starting') : isRunning(game) ? t('hub.resume') : t('hero.play'))}</span>
            </button>
            <button type="button" class="btn-secondary btn-fav ${fav ? 'is-fav' : ''}" data-hub-focus data-hub-action="favorite" aria-pressed="${fav}">
              <span class="pad-glyph" data-pad-btn="west"></span>
              <svg class="btn-fav-star" viewBox="0 0 24 24" fill="${fav ? 'currentColor' : 'none'}" stroke="currentColor" stroke-width="1.9" stroke-linejoin="round" aria-hidden="true"><path d="M12 2.6l2.9 5.9 6.5.9-4.7 4.6 1.1 6.5L12 17.4l-5.8 3.1 1.1-6.5L2.6 9.4l6.5-.9z"></path></svg>
              <span>${escapeHtml(fav ? t('hero.favorite_on') : t('hero.favorite_add'))}</span>
            </button>
            <button type="button" class="btn-secondary" data-hub-focus data-hub-action="status">
              <span>${escapeHtml(t('hub.status_btn', { label: status.id ? status.label : t('hub.status_none') }))}</span>
            </button>
            <button type="button" class="btn-secondary" data-hub-focus data-hub-action="options">
              <span class="pad-glyph" data-pad-btn="north"></span>
              <span>${escapeHtml(t('hero.options'))}</span>
            </button>
            <button type="button" class="btn-secondary" data-hub-focus data-hub-action="close">
              <span class="pad-glyph" data-pad-btn="cancel"></span>
              <span>${escapeHtml(t('settings.back'))}</span>
            </button>
          </div>
        </div>
      </header>

      <div class="hub-kpis">
        <div class="hub-kpi">
          <span class="hub-kpi-label">${escapeHtml(t('hub.playtime'))}</span>
          <strong class="hub-kpi-value mono">${
            played >= 60 ? escapeHtml(formatPlayed(played)) : escapeHtml(lastPlayed(game) > 0 ? t('hub.playtime_unmeasured') : t('hub.playtime_never'))
          }</strong>
          <span class="hub-kpi-sub">${escapeHtml(lastPlayedLabel)}</span>
        </div>
        <button type="button" class="hub-kpi hub-kpi-btn" data-hub-focus data-hub-action="options">
          <span class="hub-kpi-label">${escapeHtml(preset.hasCustom ? t('hub.tv_profile_custom') : t('hub.tv_profile_global'))}</span>
          <strong class="hub-kpi-value">${escapeHtml(`${formatRes(preset.resolution)} · ${formatHz(preset.refresh_hz)}`)}</strong>
          <span class="hub-kpi-sub">${escapeHtml(`${formatHdr(preset.hdr_mode)} · ${audioName}`)}</span>
        </button>
        <div class="hub-kpi">
          <span class="hub-kpi-label">${escapeHtml(t('hub.achievements'))}</span>
          <strong class="hub-kpi-value mono">${progress ? `${progress.unlocked} / ${progress.total}` : '—'}</strong>
          <span class="hub-kpi-sub">${escapeHtml(
            progress && progress.total
              ? t('hub.ach_percent', { pct: Math.round((progress.unlocked * 100) / progress.total) })
              : t('hub.ach_unavailable')
          )}</span>
        </div>
        <div class="hub-kpi">
          <span class="hub-kpi-label">${escapeHtml(t('hub.duration'))}</span>
          <strong class="hub-kpi-value mono">${times ? formatPlayed(times.main || times.extra || times.full) : '—'}</strong>
          <span class="hub-kpi-sub">${escapeHtml(
            times ? (times.full ? t('hub.dur_full_sub', { time: formatPlayed(times.full) }) : times.main ? t('hub.dur_main_sub') : t('hub.dur_extra_sub')) : t('hub.dur_fill_below')
          )}</span>
        </div>
      </div>

      <div class="hub-grid">
        <div class="hub-col">
          <section class="hub-card">
            <h3>${escapeHtml(t('hub.about'))}</h3>
            <p class="hub-description">${escapeHtml(
              details.description || t('hub.no_description')
            )}</p>
            ${notices.length ? `<p class="hub-muted">${escapeHtml(notices.join(' · '))}</p>` : ''}
          </section>
          <section class="hub-card">
            <h3>${escapeHtml(t('hub.note'))}</h3>
            ${noteHtml}
          </section>
          ${durationCardHtml(game, times, played)}
          ${ratingSectionHtml}
          ${sessionsHtml}
        </div>
        <div class="hub-col">
          ${mediaSectionHtml}
          <section class="hub-card">
            <h3>${escapeHtml(t('hub.clips_count', { count: clips.length }))}</h3>
            ${clipsSectionHtml}
          </section>
          ${achievementsSectionHtml || `<section class="hub-card"><h3>${escapeHtml(t('hub.achievements'))}</h3><p class="hub-muted">${escapeHtml(t('hub.ach_none'))}</p></section>`}
        </div>
      </div>

      <footer class="hub-foot">
        ${padHintsHtml([
          ['confirm', t('settings.choose')],
          ['west', fav ? t('hub.favorite_remove') : t('hero.favorite')],
          ['north', t('hero.options')],
          ['cancel', t('settings.back')]
        ])}
      </footer>
    </div>
  `;

  const fresh = el.querySelector('[data-edit]');
  if (typing && fresh && typing.dataset.edit === fresh.dataset.edit) {
    fresh.replaceWith(typing);
    if (typingFocused) {
      typing.focus({ preventScroll: true });
      typing.setSelectionRange(...caret);
    }
  }
  const shell = el.querySelector('.hub-shell');
  if (scrollTop) shell.scrollTop = scrollTop;

  refreshGlyphs();
  if (!fresh) applyGameHubFocus({ scroll: false });
}

export function handleGameHubClick(e) {
  const btn = e.target.closest('[data-hub-action]');
  if (!btn) return;
  const game = state.games.find((g) => g.id === state.gameHub.gameId);
  if (!game) return;
  const at = hubFocusElements().indexOf(btn);
  if (at >= 0) state.gameHub.focusIndex = at;
  const action = btn.getAttribute('data-hub-action');
  if (action === 'play') {
    closeGameHub();
    launchGame(game);
  } else if (action === 'favorite') {
    toggleSelectedFavorite(game);
  } else if (action === 'status') {
    cycleGameStatus(game.id);
  } else if (action === 'options') {
    openSettings('game');
  } else if (action === 'close') {
    closeGameHub();
  } else if (action === 'edit-note') {
    startNoteEdit(game);
  } else if (action === 'save-note') {
    const input = document.getElementById('hubNoteInput');
    saveGameNote(game.id, input ? input.value : '');
  } else if (action === 'cancel-note') {
    closeKeyboard();
    state.gameHub.editingNote = false;
    renderGameHub();
  } else if (action === 'edit-duration') {
    const kind = btn.getAttribute('data-duration-kind');
    if (kind) startDurationEdit(game, kind);
  } else if (action === 'save-duration') {
    const kind = btn.getAttribute('data-duration-kind') || state.gameHub.editingDuration;
    const input = document.getElementById('hubDurationInput');
    saveGameDuration(game.id, kind, input ? input.value : '');
  } else if (action === 'cancel-duration') {
    closeKeyboard();
    state.gameHub.editingDuration = null;
    renderGameHub();
  } else if (action === 'hltb') {
    invokeBackend('open_howlongtobeat', { gameId: game.id, title: game.title }).catch((err) => showToast(String(err), true));
  } else if (action === 'igdb-settings') {
    openSettings('global', 'igdb');
  } else if (action === 'rate') {
    const value = Number(btn.getAttribute('data-rate'));
    const next = value === getGameRating(game.id) ? 0 : value;
    setGameRating(game.id, next);
    showToast(next ? t('hub.rating_saved', { rating: next }) : t('hub.note_cleared'));
    renderGameHub();
    renderHeroDetails();
  } else if (action === 'trailer') {
    const cachedMedia = hubMediaCache.get(game.id) || {};
    if (cachedMedia.trailer_url) {
      openMediaViewer({ kind: 'video', src: cachedMedia.trailer_url, title: game.title });
    }
  } else if (action === 'screenshot') {
    const cachedMedia = hubMediaCache.get(game.id) || {};
    const shots =
      (cachedMedia.screenshots && cachedMedia.screenshots.length
        ? cachedMedia.screenshots
        : (game.details && game.details.screenshots) || []) || [];
    const idx = Number(btn.getAttribute('data-shot-idx')) || 0;
    if (shots[idx]) {
      openMediaViewer({ kind: 'image', src: shots[idx], title: game.title, gallery: shots, index: idx });
    }
  } else if (action === 'all-clips') {
    openClips();
  } else if (action === 'clip') {
    const id = btn.getAttribute('data-clip-id');
    if (id) openViewer(id);
  } else if (action === 'clips-settings') {
    openSettings('global', 'clips');
  } else if (action === 'achievements') {
    const progress = achievementsOfGame(game.id);
    if (progress) {
      document.body.classList.add('settings-open');
      openAchievements(progress);
      state.settings.back = null;
    }
  }
}

export function gameHubAction(action) {
  const game = state.games.find((g) => g.id === state.gameHub.gameId);
  if (!game) {
    closeGameHub();
    return;
  }
  if (action === 'cancel') {
    if (state.gameHub.editingNote) {
      state.gameHub.editingNote = false;
      renderGameHub();
    } else if (state.gameHub.editingDuration) {
      state.gameHub.editingDuration = null;
      renderGameHub();
    } else {
      closeGameHub();
    }
    return;
  }
  if (state.gameHub.editingNote || state.gameHub.editingDuration) return;
  if (action === 'west') {
    toggleSelectedFavorite(game);
    return;
  }
  if (action === 'north') {
    openSettings('game');
    return;
  }
  if (action === 'scroll_up' || action === 'scroll_down') {
    const shell = document.querySelector('#gameHub .hub-shell');
    if (shell) shell.scrollBy({ top: (action === 'scroll_down' ? 1 : -1) * (window.innerHeight * 0.24), behavior: 'smooth' });
    return;
  }
  const els = hubFocusElements();
  if (!els.length) return;
  if (['left', 'right', 'up', 'down'].includes(action)) {
    const prevEl = els[state.gameHub.focusIndex];
    const nextIdx = findSpatialNext(els, state.gameHub.focusIndex, action);
    if (nextIdx >= 0) {
      const nextEl = els[nextIdx];
      if (action === 'up' && prevEl && !prevEl.closest('.hub-actions') && nextEl && nextEl.closest('.hub-actions')) {
        reachedTopAt = performance.now();
      }
      state.gameHub.focusIndex = nextIdx;
      applyGameHubFocus({ scroll: true });
    } else if (action === 'up') {
      const shell = document.querySelector('#gameHub .hub-shell');
      if (prevEl && prevEl.closest('.hub-actions')) {
        if (shell && shell.scrollTop > 4 && typeof shell.scrollTo === 'function') {
          const reduced = window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches;
          shell.scrollTo({ top: 0, behavior: reduced ? 'auto' : 'smooth' });
          reachedTopAt = performance.now();
        } else if (performance.now() - reachedTopAt >= 260) {
          closeGameHub();
        }
      }
    } else if (action === 'down') {
      const shell = document.querySelector('#gameHub .hub-shell');
      const reduced = window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches;
      if (shell && typeof shell.scrollTo === 'function') {
        shell.scrollTo({ top: shell.scrollHeight, behavior: reduced ? 'auto' : 'smooth' });
      }
    }
  } else if (action === 'confirm') {
    const target = els[state.gameHub.focusIndex];
    if (target) target.click();
  }
}
