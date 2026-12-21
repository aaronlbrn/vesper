/* Hub complet d’un jeu et raccourci direct Favori */
import { durationsOf } from './durations.js';
import { invokeBackend } from './backend.js';
import { openViewer } from './clips.js';
import { GAME_STATUSES, PEGI_LOGOS } from './constants.js';
import { openKeyboardFor, padHintsHtml } from './controller-help.js';
import { effectivePresetForGame, findAudioName } from './displays.js';
import { refreshGlyphs, showToast } from './feedback.js';
import {
  escapeHtml,
  formatClipLength,
  formatHdr,
  formatHz,
  formatMoment,
  formatPlayed,
  formatRes,
  formatUnlockDate,
  normalizeText
} from './format.js';
import { getVisibleItems, isFavorite } from './games.js';
import { activatePrimaryAction, isRunning } from './launch.js';
import { setGameFavorite } from './library.js';
import { allSessions, lastPlayed, playedSeconds } from './play-time.js';
import { achievementsOfGame, loadAchievements, openAchievements, progressHtml } from './profile.js';
import { openSettings } from './settings.js';
import { hasTauri, saveGameMeta, state } from './state.js';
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
  const entry = { ...getGameMeta(gameId), status: next.id };
  if (!entry.status) delete entry.status;
  if (Object.keys(entry).length) state.gameMeta[gameId] = entry;
  else delete state.gameMeta[gameId];
  saveGameMeta();
  showToast(next.id ? `Statut : ${next.label}` : 'Statut effacé.');
  if (state.gameHub.open && state.gameHub.gameId === gameId) renderGameHub();
}

export function saveGameNote(gameId, rawNote) {
  if (!gameId) return;
  const note = String(rawNote || '').trim().slice(0, 240);
  const entry = { ...getGameMeta(gameId), note };
  if (!entry.note) delete entry.note;
  if (Object.keys(entry).length) state.gameMeta[gameId] = entry;
  else delete state.gameMeta[gameId];
  saveGameMeta();
  state.gameHub.editingNote = false;
  showToast(note ? 'Note personnelle enregistrée.' : 'Note effacée.');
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

export function openGameHub(gameId) {
  let id = gameId;
  if (!id) {
    const cur = getVisibleItems()[state.selectedIndex];
    if (!cur || cur.kind !== 'game') return;
    id = cur.game.id;
  }
  const game = state.games.find((g) => g.id === id);
  if (!game) return;

  state.gameHub = { open: true, gameId: game.id, focusIndex: 0, editingNote: false };
  document.body.classList.add('hub-open');
  renderGameHub();

  loadGameExtras(() => {
    if (state.gameHub.open && state.gameHub.gameId === game.id) renderGameHub();
  });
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
  state.gameHub.open = false;
  state.gameHub.editingNote = false;
  document.body.classList.remove('hub-open');
  const el = document.getElementById('gameHub');
  if (el) {
    el.setAttribute('aria-hidden', 'true');
    el.innerHTML = '';
  }
}

function hubFocusElements() {
  return Array.from(document.querySelectorAll('#gameHub [data-hub-focus]'));
}

export function applyGameHubFocus() {
  const els = hubFocusElements();
  if (!els.length) return;
  state.gameHub.focusIndex = Math.max(0, Math.min(els.length - 1, state.gameHub.focusIndex));
  els.forEach((el, idx) => el.classList.toggle('focused-row', idx === state.gameHub.focusIndex));
  const target = els[state.gameHub.focusIndex];
  if (target && typeof target.scrollIntoView === 'function') {
    const reduced = window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    target.scrollIntoView({ behavior: reduced ? 'auto' : 'smooth', block: 'nearest', inline: 'nearest' });
  }
}

function startNoteEdit(game) {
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
    ? `<img class="hub-pegi" src="assets/pegi/${PEGI_LOGOS[details.pegi]}" alt="${
        details.pegi === '!' ? 'PEGI, accord parental recommandé' : `PEGI ${details.pegi}`
      }" />`
    : '';

  const tags = [
    `<span class="hub-pill">${escapeHtml(game.store_name)}</span>`,
    status.id ? `<span class="hub-pill hub-pill-status status-${escapeHtml(status.id)}">${escapeHtml(status.label)}</span>` : '',
    preset.hasCustom ? '<span class="hub-pill hub-pill-accent">Profil télé personnalisé</span>' : '',
    update ? `<span class="hub-pill hub-pill-accent">${escapeHtml(updateText(update))}</span>` : ''
  ]
    .filter(Boolean)
    .join('');

  const metaLine = [...(details.genres || []), details.year, details.developer || details.publisher]
    .filter(Boolean)
    .join(' · ');

  const notices = [
    details.online_interactions && 'Interactions en ligne',
    details.in_game_purchases && 'Achats intégrés'
  ].filter(Boolean);

  const lastPlayedLabel = sessions.length
    ? `Dernière partie : ${formatMoment(sessions[0].start)}`
    : lastPlayed(game) > 0
      ? `Dernière partie : ${formatMoment(lastPlayed(game))}`
      : 'Aucune session enregistrée';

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
              clip.kind === 'video' ? formatClipLength((clip.duration_ms || 0) / 1000) : 'Capture'
            }</span>
          </span>
          <span class="hub-clip-date">${escapeHtml(formatMoment(clip.created))}</span>
        </button>`
        )
        .join('')}</div>`
    : `<div class="hub-empty">
        <p>${
          state.globalProfile.clips_enabled
            ? 'Aucun clip ni capture pour ce jeu. En partie, maintenez Create ou ouvrez le Centre de contrôle.'
            : 'Aucun clip pour ce jeu. Activez les clips dans Réglages pour enregistrer vos meilleurs moments.'
        }</p>
        ${
          !state.globalProfile.clips_enabled
            ? '<button type="button" class="btn-secondary btn-compact" data-hub-focus data-hub-action="clips-settings">Activer les clips</button>'
            : ''
        }
      </div>`;

  const noteHtml = state.gameHub.editingNote
    ? `<div class="hub-note-editor">
        <input type="text" id="hubNoteInput" class="hub-note-input" maxlength="240" value="${escapeHtml(meta.note || '')}" placeholder="Ex. Chapitre 4, battre le boss de feu…" autocomplete="off" />
        <div class="hub-note-actions">
          <button type="button" class="btn-play btn-compact" data-hub-action="save-note">Enregistrer</button>
          <button type="button" class="btn-secondary btn-compact" data-hub-action="cancel-note">Annuler</button>
        </div>
      </div>`
    : `<button type="button" class="hub-note-box" data-hub-focus data-hub-action="edit-note">
        <span class="hub-note-text ${meta.note ? '' : 'is-placeholder'}">${escapeHtml(
          meta.note || 'Ajouter une note personnelle (objectif, build, chapitre en cours…)'
        )}</span>
        <span class="hub-note-cta">${meta.note ? 'Modifier' : 'Écrire'}</span>
      </button>`;

  const sessionsHtml = sessions.length
    ? `<section class="hub-card">
        <h3>Dernières sessions</h3>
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
          <h3>Succès</h3>
          <button type="button" class="btn-secondary btn-compact" data-hub-focus data-hub-action="achievements">Tout voir</button>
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
            : `<p class="hub-muted">${progress.unlocked} succès débloqués sur ${progress.total}.</p>`
        }
      </section>`
    : '';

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
              <span>${starting ? 'Démarrage…' : isRunning(game) ? 'Reprendre' : 'Jouer'}</span>
            </button>
            <button type="button" class="btn-secondary btn-fav ${fav ? 'is-fav' : ''}" data-hub-focus data-hub-action="favorite" aria-pressed="${fav}">
              <span class="pad-glyph" data-pad-btn="west"></span>
              <svg class="btn-fav-star" viewBox="0 0 24 24" fill="${fav ? 'currentColor' : 'none'}" stroke="currentColor" stroke-width="1.9" stroke-linejoin="round" aria-hidden="true"><path d="M12 2.6l2.9 5.9 6.5.9-4.7 4.6 1.1 6.5L12 17.4l-5.8 3.1 1.1-6.5L2.6 9.4l6.5-.9z"></path></svg>
              <span>${fav ? 'Dans les favoris' : 'Ajouter aux favoris'}</span>
            </button>
            <button type="button" class="btn-secondary" data-hub-focus data-hub-action="status">
              <span>Statut : ${escapeHtml(status.id ? status.label : 'Aucun')}</span>
            </button>
            <button type="button" class="btn-secondary" data-hub-focus data-hub-action="options">
              <span class="pad-glyph" data-pad-btn="north"></span>
              <span>Options</span>
            </button>
            <button type="button" class="btn-secondary" data-hub-focus data-hub-action="close">
              <span class="pad-glyph" data-pad-btn="cancel"></span>
              <span>Retour</span>
            </button>
          </div>
        </div>
      </header>

      <div class="hub-kpis">
        <div class="hub-kpi">
          <span class="hub-kpi-label">Temps de jeu</span>
          <strong class="hub-kpi-value mono">${played >= 60 ? escapeHtml(formatPlayed(played)) : '—'}</strong>
          <span class="hub-kpi-sub">${escapeHtml(lastPlayedLabel)}</span>
        </div>
        <div class="hub-kpi">
          <span class="hub-kpi-label">Succès</span>
          <strong class="hub-kpi-value mono">${progress ? `${progress.unlocked} / ${progress.total}` : '—'}</strong>
          <span class="hub-kpi-sub">${
            progress && progress.total
              ? `${Math.round((progress.unlocked * 100) / progress.total)} % complétés`
              : 'Aucun suivi disponible'
          }</span>
        </div>
        <button type="button" class="hub-kpi hub-kpi-btn" data-hub-focus data-hub-action="options">
          <span class="hub-kpi-label">Profil Télé (${preset.hasCustom ? 'personnalisé' : 'global'})</span>
          <strong class="hub-kpi-value">${escapeHtml(`${formatRes(preset.resolution)} · ${formatHz(preset.refresh_hz)}`)}</strong>
          <span class="hub-kpi-sub">${escapeHtml(`${formatHdr(preset.hdr_mode)} · ${audioName}`)}</span>
        </button>
        <div class="hub-kpi">
          <span class="hub-kpi-label">Durée du jeu</span>
          <strong class="hub-kpi-value mono">${times ? formatPlayed(times.main || times.extra || times.full) : '—'}</strong>
          <span class="hub-kpi-sub">${
            times ? (times.full ? `${formatPlayed(times.full)} pour tout faire` : times.main ? 'Pour finir l’histoire' : 'Avec les extras') : 'À ajouter dans Options'
          }</span>
        </div>
      </div>

      <div class="hub-grid">
        <div class="hub-col">
          <section class="hub-card">
            <h3>À propos</h3>
            <p class="hub-description">${escapeHtml(
              details.description || 'Aucune description disponible pour ce jeu.'
            )}</p>
            ${notices.length ? `<p class="hub-muted">${escapeHtml(notices.join(' · '))}</p>` : ''}
          </section>
          <section class="hub-card">
            <h3>Note personnelle</h3>
            ${noteHtml}
          </section>
          ${sessionsHtml}
        </div>
        <div class="hub-col">
          <section class="hub-card">
            <h3>Clips et captures (${clips.length})</h3>
            ${clipsSectionHtml}
          </section>
          ${achievementsSectionHtml}
        </div>
      </div>

      <footer class="hub-foot">
        ${padHintsHtml([
          ['confirm', 'Choisir'],
          ['west', fav ? 'Retirer des favoris' : 'Favori'],
          ['north', 'Options'],
          ['cancel', 'Retour']
        ])}
      </footer>
    </div>
  `;

  refreshGlyphs();
  applyGameHubFocus();
}

export function handleGameHubClick(e) {
  const btn = e.target.closest('[data-hub-action]');
  if (!btn) return;
  const game = state.games.find((g) => g.id === state.gameHub.gameId);
  if (!game) return;
  const action = btn.getAttribute('data-hub-action');
  if (action === 'play') {
    closeGameHub();
    activatePrimaryAction();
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
    state.gameHub.editingNote = false;
    renderGameHub();
  } else if (action === 'clip') {
    const id = btn.getAttribute('data-clip-id');
    if (id) openViewer(id);
  } else if (action === 'clips-settings') {
    closeGameHub();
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
    } else {
      closeGameHub();
    }
    return;
  }
  if (state.gameHub.editingNote) return;
  if (action === 'west') {
    toggleSelectedFavorite(game);
    return;
  }
  if (action === 'north') {
    openSettings('game');
    return;
  }
  const els = hubFocusElements();
  if (!els.length) return;
  if (action === 'right' || action === 'down') {
    state.gameHub.focusIndex = (state.gameHub.focusIndex + 1) % els.length;
    applyGameHubFocus();
  } else if (action === 'left' || action === 'up') {
    state.gameHub.focusIndex = (state.gameHub.focusIndex - 1 + els.length) % els.length;
    applyGameHubFocus();
  } else if (action === 'confirm') {
    const target = els[state.gameHub.focusIndex];
    if (target) target.click();
  }
}
