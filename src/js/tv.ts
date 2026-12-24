/* Passage sur la télé et retour au Bureau */
import { invokeBackend } from './backend.js';
import { setBusy, showToast, tellUnexpected } from './feedback.js';
import { renderStage } from './home.js';
import { t } from './i18n.js';
import { hasTauri, state } from './state.js';

export async function toggleFullscreenWindow() {
  if (hasTauri && window.__TAURI__!.window) {
    try {
      const win = window.__TAURI__!.window.getCurrentWindow();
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
    showToast(state.tvStatus.tv_mode_active ? t('tv.preview_tv_on') : t('tv.preview_desk_restored'), false, { kind: 'tv' });
    return;
  }
  const restoring = Boolean(state.tvStatus.tv_mode_active);
  setBusy(restoring ? t('tv.busy_returning_desk') : t('busy.switching_tv'));
  try {
    if (restoring) {
      const status = await invokeBackend('restore_desktop_now');
      state.tvStatus = status!;
      renderStage();
      tellUnexpected(status!.last_actions);
    } else {
      const status = await invokeBackend('activate_tv_mode');
      state.tvStatus = status!;
      renderStage();
      tellUnexpected(status!.last_actions);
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
    showToast(t('tv.preview_stream_on'), false, { kind: 'tv' });
    return;
  }
  setBusy(t('tv.busy_switching_stream'));
  try {
    const status = await invokeBackend('activate_stream_mode');
    state.tvStatus = status!;
    renderStage();
    tellUnexpected(status!.last_actions);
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
    if (restoring) setBusy(t('tv.busy_returning_desk'));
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
  showToast(t('tv.minimized_tray'), false, { kind: 'pad' });
}
