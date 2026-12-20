/* Fenêtre overlay transparente : reçoit les notifications Rust et les affiche en haut à droite */
import { pushNotification } from './notifications.js';

const stack = document.getElementById('overlayStack');

async function boot() {
  const tauri = window.__TAURI__;
  if (!tauri || !tauri.event || !tauri.core) return;
  await tauri.event.listen('vesper://overlay-notify', (ev) => {
    if (ev && ev.payload) pushNotification(stack, ev.payload);
  });
  try {
    const queued = await tauri.core.invoke('overlay_ready');
    if (Array.isArray(queued)) {
      queued.forEach((n) => pushNotification(stack, n));
    }
  } catch (_) {}
}

boot();
