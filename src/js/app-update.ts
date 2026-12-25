/* Mises à jour automatiques de Vesper (téléchargement silencieux via GitHub Releases) */
import { invokeBackend } from './backend.js';
import { setBusy, showToast } from './feedback.js';
import { renderHeader } from './header.js';
import { t } from './i18n.js';
import { renderQuickMenu } from './quick-menu.js';
import { refreshSettings } from './settings.js';
import { hasTauri, state } from './state.js';
import type { AppUpdateStatus } from './backend-types.js';

export function applyAppUpdateStatus(status: AppUpdateStatus | null) {
  if (!status) return;
  state.appUpdate = status;
  renderHeader();
  if (state.quickMenu.open) renderQuickMenu();
  if (state.settings.mode === 'global') refreshSettings();
}

export async function refreshAppUpdateStatus() {
  if (!hasTauri) return;
  try {
    applyAppUpdateStatus(await invokeBackend('app_update_status'));
  } catch (_) {}
}

export async function checkAppUpdate() {
  if (!hasTauri) {
    showToast(t('appupdate.windows_only'));
    return;
  }
  showToast(t('appupdate.checking_toast'), false, { kind: 'update' });
  try {
    const status = await invokeBackend('check_app_update');
    applyAppUpdateStatus(status);
    if (status!.state === 'up_to_date') showToast(t('appupdate.up_to_date'), false, { kind: 'update' });
    else if (status!.state === 'ready') showToast(t('appupdate.ready_toast', { version: status!.version }), false, { kind: 'update' });
    else if (status!.message) showToast(status!.message);
  } catch (err) {
    showToast(String(err), true);
  }
}

export async function installAppUpdate() {
  if (!hasTauri) return;
  setBusy(t('appupdate.installing'));
  try {
    await invokeBackend('install_app_update');
  } catch (err) {
    setBusy(null);
    showToast(String(err), true);
  }
}

export function appUpdateSettingsRow() {
  const up = state.appUpdate || { current_version: '0.16.0', state: 'idle' };
  const ver = up.current_version || '0.16.0';
  if (up.state === 'ready') {
    return {
      id: 'app_update',
      label: t('appupdate.restart_to_install', { version: up.version || '' }).trim(),
      hint: t('appupdate.ready_hint'),
      text: t('appupdate.ready_badge'),
      run: installAppUpdate
    };
  }
  if (up.state === 'downloading') {
    return {
      id: 'app_update',
      label: t('appupdate.downloading_label', { version: up.version || '' }).trim(),
      hint: t('appupdate.downloading_hint'),
      text: up.progress != null ? `${up.progress}\u00a0%` : t('appupdate.in_progress'),
      run: () => {}
    };
  }
  return {
    id: 'app_update',
    label: t('appupdate.row_label'),
    hint:
      up.state === 'checking'
        ? t('appupdate.checking_hint')
        : up.message || t('appupdate.version_hint', { version: ver }),
    text: `v${ver}`,
    run: checkAppUpdate
  };
}
