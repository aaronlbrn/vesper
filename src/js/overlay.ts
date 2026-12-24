/* Fenêtre overlay transparente : reçoit les notifications Rust et les affiche en haut à droite */
import { isAllowed, keepNotification } from './notif-log.js';
import { closeNotification, pushNotification, translated } from './notifications.js';
import { plainError } from './plain-error.js';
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

const WATCHING_AFTER_MS = 15000; // le temps de lire « La manette commande… »
let videoSince = 0; // une application Multimédia tient l'écran depuis ce moment

const isWatching = () => videoSince > 0 && Date.now() - videoSince > WATCHING_AFTER_MS;

function readable(raw: unknown) {
  const { text, detail } = plainError(raw);
  if (detail !== null) window.__TAURI__!.core.invoke('log_frontend_error', { message: `Affiché « ${text} » : ${detail}` }).catch(() => {});
  return text;
}

// Par-dessus un jeu, seuls les succès sonnent : le reste se lit d'un coup d'œil
function show(message: NotificationLike) {
  reloadPrefs(); // la langue se change dans l'autre fenêtre
  syncThemeVars();
  const notif = { ...translated(message) };
  if (notif.kind === 'error') {
    notif.title = readable(notif.title);
    if (notif.body) notif.body = readable(notif.body);
  }
  const allowed = isAllowed(message, isWatching());
  keepNotification(notif, allowed);
  if (!allowed) return;
  pushNotification(stack, notif);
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
  await tauri.event.listen('vesper://pointer', ({ payload }) => {
    const video = payload.active && (payload.profile === 'media' || payload.profile === 'remote');
    videoSince = video ? videoSince || Date.now() : 0;
  });
  try {
    const queued = await tauri.core.invoke('overlay_ready');
    if (Array.isArray(queued)) {
      queued.forEach(show);
    }
  } catch (_) {}
}

boot();
