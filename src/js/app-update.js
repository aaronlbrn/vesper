/* Mises à jour automatiques de Vesper (téléchargement silencieux via GitHub Releases) */
import { invokeBackend } from './backend.js';
import { setBusy, showToast } from './feedback.js';
import { renderQuickMenu } from './quick-menu.js';
import { refreshSettings } from './settings.js';
import { hasTauri, state } from './state.js';

export function applyAppUpdateStatus(status) {
  if (!status) return;
  state.appUpdate = status;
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
    showToast('Vérification disponible uniquement dans l’application Windows.');
    return;
  }
  showToast('Recherche d’une mise à jour de Vesper…');
  try {
    const status = await invokeBackend('check_app_update');
    applyAppUpdateStatus(status);
    if (status.state === 'up_to_date') showToast('Vesper est déjà à jour.');
    else if (status.state === 'ready') showToast(`Vesper ${status.version} prête : redémarrez pour l’installer.`);
    else if (status.message) showToast(status.message);
  } catch (err) {
    showToast(String(err), true);
  }
}

export async function installAppUpdate() {
  if (!hasTauri) return;
  setBusy('Installation de la mise à jour…');
  try {
    await invokeBackend('install_app_update');
  } catch (err) {
    setBusy(null);
    showToast(String(err), true);
  }
}

export function appUpdateSettingsRow() {
  const up = state.appUpdate || { current_version: '0.1.0', state: 'idle' };
  const ver = up.current_version || '0.1.0';
  if (up.state === 'ready') {
    return {
      id: 'app_update',
      label: `Redémarrer pour installer Vesper ${up.version || ''}`.trim(),
      hint: 'Téléchargée en arrière-plan · Sera aussi appliquée automatiquement à la fermeture',
      text: 'Prête',
      run: installAppUpdate
    };
  }
  if (up.state === 'downloading') {
    return {
      id: 'app_update',
      label: `Téléchargement de Vesper ${up.version || ''}…`.trim(),
      hint: 'Téléchargement silencieux en arrière-plan',
      text: up.progress != null ? `${up.progress} %` : 'En cours',
      run: () => {}
    };
  }
  return {
    id: 'app_update',
    label: 'Mises à jour de Vesper',
    hint:
      up.state === 'checking'
        ? 'Vérification en cours…'
        : up.message || `Version actuelle : v${ver} · Téléchargement automatique via GitHub Releases`,
    text: `v${ver}`,
    run: checkAppUpdate
  };
}
