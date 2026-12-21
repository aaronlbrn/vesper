/* Lancement : du bouton Jouer jusqu’au jeu affiché */
import { invokeBackend } from './backend.js';
import { openConfirmModal } from './confirm.js';
import { padHintsHtml } from './controller-help.js';
import { effectivePresetForGame, findDisplay } from './displays.js';
import { refreshGlyphs, showToast } from './feedback.js';
import { escapeHtml, formatMoment, formatPlayed } from './format.js';
import { forgetHomeRows, getVisibleItems } from './games.js';
import { forgetPlaces, renderStage, selectGame } from './home.js';
import { t } from './i18n.js';
import { installOwnedGame } from './owned.js';
import { lastPlayed, playedSeconds } from './play-time.js';
import { achievementsOfGame } from './profile.js';
import { pointerHelpText } from './quick-menu.js';
import { hasTauri, state } from './state.js';

// Le jeu suivi sur la télé : le choisir y ramène
export function isRunning(game) {
  const { tv_mode_active: tv, active_game_title: title } = state.tvStatus || {};
  return Boolean(tv && title && game.title === title);
}

// Un seul jeu à la fois sur la télé : deux jeux en plein écran se disputent l'image et la manette
async function otherRunningGame(g) {
  const { tv_mode_active: tv, active_game_title: title } = state.tvStatus || {};
  if (!hasTauri || !tv || !title || title === g.title) return null;
  return invokeBackend('resumable_game').catch(() => null);
}

async function executeLaunchGame(g, targetMode) {
  const running = g && (await otherRunningGame(g));
  if (!running || running === g.title) return startGame(g, targetMode);
  openConfirmModal({
    title: t('launch.close_other_title', { title: running }),
    message: t('launch.close_other_message', { title: g.title }),
    confirmLabel: t('launch.close_other_confirm'),
    onConfirm: () => startGame(g, targetMode, true)
  });
}

async function startGame(g, targetMode, closeRunning) {
  if (!g) return;
  if (!hasTauri) {
    if (targetMode === 'tv') {
      state.tvStatus.tv_mode_active = true;
      renderStage();
    }
    const where = targetMode === 'tv' || state.tvStatus.tv_mode_active ? t('launch.preview_on_tv') : t('launch.preview_on_desktop');
    showToast(t('launch.preview_toast', { title: g.title, where }));
    return;
  }
  // Un appui de trop ne relance pas le jeu pendant qu'il démarre
  if (state.launching && (state.launching.pending || state.launching.id === g.id)) return;
  const launching = { id: g.id, pending: true, message: null, focus: 0 };
  state.launching = launching;
  renderLaunchScreen();
  renderStage();

  try {
    const updatedLib = await invokeBackend('launch_installed_game', {
      gameId: g.id,
      targetMode: targetMode || null,
      ...(closeRunning ? { closeRunning } : {})
    });
    launching.pending = false;
    if (updatedLib && Array.isArray(updatedLib.games)) {
      state.games = updatedLib.games;
      // Le jeu lancé passe en tête des récents : il reste choisi, l'autre écran repart du début
      forgetPlaces();
      forgetHomeRows();
      selectGame(g.id);
      renderStage();
    }
  } catch (err) {
    if (state.launching === launching) closeLaunchScreen();
    showToast(String(err), true);
  }
}

/* Écran de lancement : du bouton Jouer jusqu'au jeu affiché */

export const LAUNCH_CHOICES = [
  { get label() { return t('launch.choice_show_launcher'); }, run: showLauncher },
  { get label() { return t('launch.choice_leave'); }, run: leaveLaunch }
];

function renderLaunchScreen() {
  const { launching } = state;
  const screen = document.getElementById('launchScreen');
  const game = launching && state.games.find((g) => g.id === launching.id);
  screen.classList.toggle('open', Boolean(game));
  screen.setAttribute('aria-hidden', String(!game));
  if (!game) return;
  const image = game.hero_data_url || game.cover_data_url;
  const note = (state.gameMeta[game.id] && state.gameMeta[game.id].note) || '';
  const played = playedSeconds(game.id);
  const last = lastPlayed(game);
  const progress = achievementsOfGame(game.id);
  const recapParts = [
    played >= 60 ? t('home.played_time', { time: formatPlayed(played) }) : null,
    progress && progress.total > 0 ? t('launch.achievements', { unlocked: progress.unlocked, total: progress.total }) : null,
    last > 0 ? t('launch.last_played', { moment: formatMoment(last) }) : null
  ].filter(Boolean);
  const recapHtml =
    note || recapParts.length
      ? `<div class="launch-recap">
          ${note ? `<p class="launch-note"><span class="launch-note-label">${escapeHtml(t('launch.note_label'))}</span>${escapeHtml(note)}</p>` : ''}
          ${recapParts.length ? `<p class="launch-meta">${escapeHtml(recapParts.join(' · '))}</p>` : ''}
        </div>`
      : '';
  const choices = launching.message
    ? `<div class="launch-choices">${LAUNCH_CHOICES.map(
        ({ label }, idx) =>
          `<button type="button" class="btn-secondary ${idx === launching.focus ? 'focused-row' : ''}" data-launch="${idx}">${escapeHtml(label)}</button>`
      ).join('')}</div>`
    : '';
  screen.innerHTML = `
    ${image ? `<img class="launch-image" src="${escapeHtml(image)}" alt="" />` : ''}
    <div class="launch-content">
      ${
        game.logo_data_url
          ? `<img class="launch-logo" src="${escapeHtml(game.logo_data_url)}" alt="${escapeHtml(game.title)}" />`
          : `<h2>${escapeHtml(game.title)}</h2>`
      }
      <p class="launch-state"><span class="busy-spinner" aria-hidden="true"></span>${escapeHtml(t('launch.starting'))}</p>
      ${recapHtml}
      ${launching.message ? `<p class="launch-message">${escapeHtml(launching.message)}</p>` : ''}
      ${choices}
    </div>
    <div class="launch-hints">${padHintsHtml(
      launching.message
        ? [['confirm', t('settings.choose')], ['cancel', t('launch.choice_leave')]]
        : [['cancel', t('launch.choice_leave')]]
    )}</div>`;
  refreshGlyphs();
}

export function closeLaunchScreen() {
  if (!state.launching) return;
  state.launching = null;
  renderLaunchScreen();
  renderStage();
}

// Le jeu continue de démarrer, mais ne passera plus devant tout seul
export function leaveLaunch() {
  if (!state.launching) return;
  invokeBackend('leave_launch').catch(() => {});
  closeLaunchScreen();
}

async function showLauncher() {
  try {
    await invokeBackend('show_launcher');
    if (state.usingPad) showToast(pointerHelpText());
  } catch (err) {
    showToast(String(err), true);
  }
}

export function launchScreenAction(action) {
  const { launching } = state;
  if (action === 'cancel') leaveLaunch();
  else if (!launching.message) return;
  else if (action === 'confirm') LAUNCH_CHOICES[launching.focus].run();
  else if (['left', 'right', 'up', 'down'].includes(action)) {
    launching.focus = 1 - launching.focus;
    renderLaunchScreen();
  }
}

export function applyLaunchState({ game_id: id, state: step, message }) {
  const { launching } = state;
  if (!launching || launching.id !== id) return;
  if (step === 'front' || step === 'ended' || step === 'failed') {
    closeLaunchScreen();
    if (message) showToast(message, true);
  } else if (step !== 'starting') {
    if (!launching.message) launching.focus = 0;
    launching.message = message;
    renderLaunchScreen();
  }
}

function openLaunchModeModal(kind, game) {
  state.launchModeModal = {
    open: true,
    kind,
    game: game || null,
    focusIndex: 0
  };
  renderLaunchModeModal();
  document.getElementById('launchModeModal').classList.add('open');
}

export function closeLaunchModeModal() {
  state.launchModeModal.open = false;
  state.launchModeModal.kind = null;
  state.launchModeModal.game = null;
  document.getElementById('launchModeModal').classList.remove('open');
}

export async function confirmLaunchModeChoice(mode) {
  const { kind, game } = state.launchModeModal;
  closeLaunchModeModal();
  if (kind === 'game' && game) {
    await executeLaunchGame(game, mode);
  }
}

export function renderLaunchModeModal() {
  const body = document.getElementById('launchModeModalBody');
  const lm = state.launchModeModal;
  const gp = state.globalProfile;
  const disp = findDisplay(gp.target_display);
  const dispName = disp ? disp.label.split(' — ')[0] : t('settings.cat.tv');
  const title = t('launch.mode.title', { title: lm.game ? lm.game.title : '' });
  const sub = t('launch.mode.sub');
  const tvDesc = `${dispName} · ${effectivePresetForGame(lm.game.id).text}`;

  body.innerHTML = `
    <div>
      <h2 class="setup-title" style="margin-top: 0;">${escapeHtml(title)}</h2>
      <p class="setup-sub">${escapeHtml(sub)}</p>
    </div>
    <div class="setup-options">
      <button type="button" class="setup-choice ${lm.focusIndex === 0 ? 'focused-row' : ''}" id="btnLaunchChoiceTv">
        <div>
          <div style="font-weight: 600; font-size: 0.96rem;">${escapeHtml(t('launch.mode.tv_title'))}</div>
          <div style="font-size: 0.78rem; color: var(--ink-muted); margin-top: 0.15rem;">${escapeHtml(tvDesc)}</div>
        </div>
        <span class="setup-badge ok">${escapeHtml(t('settings.cat.tv'))}</span>
      </button>
      <button type="button" class="setup-choice ${lm.focusIndex === 1 ? 'focused-row' : ''}" id="btnLaunchChoiceDesktop">
        <div>
          <div style="font-weight: 600; font-size: 0.96rem;">${escapeHtml(t('launch.mode.desktop_title'))}</div>
          <div style="font-size: 0.78rem; color: var(--ink-muted); margin-top: 0.15rem;">${escapeHtml(t('launch.mode.desktop_desc'))}</div>
        </div>
        <span class="setup-badge">${escapeHtml(t('launch.mode.desktop_badge'))}</span>
      </button>
    </div>
    <div class="modal-footer" style="margin-top: 1rem;">
      ${padHintsHtml([['confirm', t('launch.mode.validate')], ['cancel', t('common.cancel')]])}
      <div class="modal-footer-actions">
        <button type="button" class="btn-secondary btn-compact" id="btnLaunchChoiceCancel">${escapeHtml(t('common.cancel'))}</button>
      </div>
    </div>
  `;

  document.getElementById('btnLaunchChoiceTv').onclick = () => confirmLaunchModeChoice('tv');
  document.getElementById('btnLaunchChoiceDesktop').onclick = () => confirmLaunchModeChoice('desktop');
  document.getElementById('btnLaunchChoiceCancel').onclick = closeLaunchModeModal;
  refreshGlyphs();
}

export async function activatePrimaryAction() {
  if (state.busyMessage) return;
  const items = getVisibleItems();
  const current = items[state.selectedIndex];
  if (!current) {
    const emptyAction = document.querySelectorAll('#gameRail [data-empty-action]')[state.emptyFocus];
    if (emptyAction) emptyAction.click();
    return;
  }

  if (current.kind === 'owned') await installOwnedGame(current.game);
  else await launchGame(current.game);
}

/** Lance ce jeu, là où les réglages le demandent */
export async function launchGame(g) {
  if (state.busyMessage) return;
  if (state.tvStatus && state.tvStatus.tv_mode_active) {
    await executeLaunchGame(g, null);
    return;
  }

  if (state.globalProfile.desktop_only || state.globalProfile.handheld_mode) {
    await executeLaunchGame(g, 'desktop');
    return;
  }

  const modePref = state.globalProfile.desktop_launch_mode || 'ask';
  if (modePref === 'tv' || modePref === 'desktop') {
    await executeLaunchGame(g, modePref);
  } else {
    openLaunchModeModal('game', g);
  }
}
