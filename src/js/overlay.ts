/* Fenêtre overlay transparente : reçoit les notifications Rust et les affiche en haut à droite */
import { closeNotification, pushNotification, translated } from './notifications.js';
import { reloadPrefs } from './prefs.js';
import type { NotificationLike } from './types.js';

const stack = document.getElementById('overlayStack');

function syncThemeVars() {
  try {
    const raw = localStorage.getItem('vesper.theme_vars');
    if (!raw) return;
    const { accent, accentRgb, surfaceRgb, bgRgb } = JSON.parse(raw);
    const root = document.documentElement;
    if (accent) root.style.setProperty('--accent', accent);
    if (accentRgb) root.style.setProperty('--accent-rgb', accentRgb);
    if (surfaceRgb) root.style.setProperty('--surface-rgb', surfaceRgb);
    if (bgRgb) root.style.setProperty('--bg-rgb', bgRgb);
  } catch (_) {}
}

// Par-dessus un jeu, seuls les succès sonnent : le reste se lit d'un coup d'œil
function show(notif: NotificationLike) {
  reloadPrefs(); // la langue se change dans l'autre fenêtre
  syncThemeVars();
  pushNotification(stack, translated(notif));
  if (notif.kind === 'trophy' && !localStorage.getItem('vesper.night') && !localStorage.getItem('vesper.muted')) {
    window.VesperSounds.play('trophy', { always: true });
  }
}

async function boot() {
  const tauri = window.__TAURI__;
  if (!tauri || !tauri.event || !tauri.core) return;
  await tauri.event.listen('vesper://overlay-notify', (ev) => {
    if (ev && ev.payload) show(ev.payload);
  });
  await tauri.event.listen('vesper://notify-close', (ev) => closeNotification(stack!, ev.payload));
  try {
    const queued = await tauri.core.invoke('overlay_ready');
    if (Array.isArray(queued)) {
      queued.forEach(show);
    }
  } catch (_) {}
}

boot();
