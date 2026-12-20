/* Passage sur la télé et retour au Bureau */
import { invokeBackend } from './backend.js';
import { setBusy, showToast } from './feedback.js';
import { renderStage } from './home.js';
import { hasTauri, state } from './state.js';

export async function toggleFullscreenWindow() {
  if (hasTauri && window.__TAURI__.window) {
    try {
      const win = window.__TAURI__.window.getCurrentWindow();
      const isFs = await win.isFullscreen();
      await win.setFullscreen(!isFs);
      return;
    } catch (_) {}
  }
  if (!document.fullscreenElement) {
    document.documentElement.requestFullscreen().catch(() => {});
  } else {
    document.exitFullscreen().catch(() => {});
  }
}

export async function toggleTvModeHardware() {
  if (state.busyMessage) return;
  if (!hasTauri) {
    state.tvStatus.tv_mode_active = !state.tvStatus.tv_mode_active;
    renderStage();
    showToast(state.tvStatus.tv_mode_active ? 'Mode Télé activé (aperçu)' : 'Bureau restauré (aperçu)');
    return;
  }
  const restoring = Boolean(state.tvStatus.tv_mode_active);
  setBusy(restoring ? 'Retour au Bureau…' : 'Passage sur la Télé…');
  try {
    if (restoring) {
      const status = await invokeBackend('restore_desktop_now');
      state.tvStatus = status;
      renderStage();
      showToast(status.last_actions.join(' · ') || 'Bureau restauré.');
    } else {
      const status = await invokeBackend('activate_tv_mode');
      state.tvStatus = status;
      renderStage();
      showToast(status.last_actions.join(' · ') || 'Mode Télé activé.');
    }
  } catch (err) {
    showToast(String(err), true);
  } finally {
    setBusy(null);
  }
}

export async function activateStreamModeHardware() {
  if (state.busyMessage) return;
  if (!hasTauri) {
    state.tvStatus.tv_mode_active = true;
    state.tvStatus.stream_mode_active = true;
    renderStage();
    showToast('Mode Streaming (Moonlight) activé (aperçu)');
    return;
  }
  setBusy('Passage en mode Streaming (Moonlight)…');
  try {
    const status = await invokeBackend('activate_stream_mode');
    state.tvStatus = status;
    renderStage();
    showToast(status.last_actions.join(' · ') || 'Mode Streaming (Moonlight) activé.');
  } catch (err) {
    showToast(String(err), true);
  } finally {
    setBusy(null);
  }
}

export async function minimizeToDesktop() {
  if (state.busyMessage) return;
  if (hasTauri) {
    const restoring = Boolean(state.tvStatus && state.tvStatus.tv_mode_active);
    if (restoring) setBusy('Retour au Bureau…');
    try {
      await invokeBackend('hide_to_tray');
      return;
    } catch (err) {
      showToast(String(err), true);
      return;
    } finally {
      if (restoring) setBusy(null);
    }
  }
  showToast('Mis en veille dans la barre des tâches');
}
