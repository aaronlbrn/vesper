/* Lancement : du bouton Jouer jusqu’au jeu affiché */
import { invokeBackend } from './backend.js';
import { padHintsHtml } from './controller-help.js';
import { effectivePresetForGame, findDisplay } from './displays.js';
import { refreshGlyphs, showToast } from './feedback.js';
import { escapeHtml } from './format.js';
import { getVisibleItems } from './games.js';
import { renderStage } from './home.js';
import { POINTER_HELP } from './quick-menu.js';
import { hasTauri, state } from './state.js';

async function executeLaunchGame(g, targetMode) {
  if (!g) return;
  if (!hasTauri) {
    if (targetMode === 'tv') {
      state.tvStatus.tv_mode_active = true;
      renderStage();
    }
    const where = targetMode === 'tv' || state.tvStatus.tv_mode_active ? 'sur la Télé' : 'sur le Bureau';
    showToast(`Aperçu navigateur : lancement simulé de ${g.title} ${where}`);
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
      targetMode: targetMode || null
    });
    launching.pending = false;
    if (updatedLib && Array.isArray(updatedLib.games)) {
      state.games = updatedLib.games;
      state.selectedIndex = 0;
      state.homeRowId = null;
      renderStage();
    }
  } catch (err) {
    if (state.launching === launching) closeLaunchScreen();
    showToast(String(err), true);
  }
}

/* Écran de lancement : du bouton Jouer jusqu'au jeu affiché */

export const LAUNCH_CHOICES = [
  { label: 'Afficher ce qui attend', run: showLauncher },
  { label: 'Revenir à Vesper', run: leaveLaunch }
];

function renderLaunchScreen() {
  const { launching } = state;
  const screen = document.getElementById('launchScreen');
  const game = launching && state.games.find((g) => g.id === launching.id);
  screen.classList.toggle('open', Boolean(game));
  screen.setAttribute('aria-hidden', String(!game));
  if (!game) return;
  const image = game.hero_data_url || game.cover_data_url;
  const choices = launching.message
    ? `<div class="launch-choices">${LAUNCH_CHOICES.map(
        ({ label }, idx) =>
          `<button type="button" class="btn-secondary ${idx === launching.focus ? 'focused-row' : ''}" data-launch="${idx}">${label}</button>`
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
      <p class="launch-state"><span class="busy-spinner" aria-hidden="true"></span>Démarrage…</p>
      ${launching.message ? `<p class="launch-message">${escapeHtml(launching.message)}</p>` : ''}
      ${choices}
    </div>
    <div class="launch-hints">${padHintsHtml(
      launching.message ? [['confirm', 'Choisir'], ['cancel', 'Revenir à Vesper']] : [['cancel', 'Revenir à Vesper']]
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
    showToast(POINTER_HELP);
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
  const dispName = disp ? disp.label.split(' — ')[0] : 'Télé';
  const title = `Lancer « ${lm.game ? lm.game.title : ''} »`;
  const sub = 'Vous êtes actuellement sur le Bureau. Où voulez-vous jouer\u00a0?';
  const tvDesc = `${dispName} · ${effectivePresetForGame(lm.game.id).text}`;

  body.innerHTML = `
    <div>
      <h2 class="setup-title" style="margin-top: 0;">${escapeHtml(title)}</h2>
      <p class="setup-sub">${escapeHtml(sub)}</p>
    </div>
    <div class="setup-options">
      <button type="button" class="setup-choice ${lm.focusIndex === 0 ? 'focused-row' : ''}" id="btnLaunchChoiceTv">
        <div>
          <div style="font-weight: 600; font-size: 0.96rem;">Lancer sur la Télé</div>
          <div style="font-size: 0.78rem; color: var(--ink-muted); margin-top: 0.15rem;">${escapeHtml(tvDesc)}</div>
        </div>
        <span class="setup-badge ok">Télé</span>
      </button>
      <button type="button" class="setup-choice ${lm.focusIndex === 1 ? 'focused-row' : ''}" id="btnLaunchChoiceDesktop">
        <div>
          <div style="font-weight: 600; font-size: 0.96rem;">Lancer sur le Bureau</div>
          <div style="font-size: 0.78rem; color: var(--ink-muted); margin-top: 0.15rem;">Conserve vos écrans et votre sortie audio actuels</div>
        </div>
        <span class="setup-badge">Bureau</span>
      </button>
    </div>
    <div class="modal-footer" style="margin-top: 1rem;">
      ${padHintsHtml([['confirm', 'Valider'], ['cancel', 'Annuler']])}
      <div class="modal-footer-actions">
        <button type="button" class="btn-secondary btn-compact" id="btnLaunchChoiceCancel">Annuler</button>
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
    const emptyAction = document.getElementById('btnEmptyAction');
    if (emptyAction) emptyAction.click();
    return;
  }

  const g = current.game;
  if (state.tvStatus && state.tvStatus.tv_mode_active) {
    await executeLaunchGame(g, null);
    return;
  }

  const modePref = state.globalProfile.desktop_launch_mode || 'ask';
  if (modePref === 'tv' || modePref === 'desktop') {
    await executeLaunchGame(g, modePref);
  } else {
    openLaunchModeModal('game', g);
  }
}
