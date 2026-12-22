/* Fenêtre overlay transparente : reçoit les notifications Rust et les affiche en haut à droite */
import { closeNotification, pushNotification } from './notifications.js';

const stack = document.getElementById('overlayStack');

// Par-dessus un jeu, seuls les succès sonnent : le reste se lit d'un coup d'œil
function show(notif) {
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
  await tauri.event.listen('vesper://notify-close', (ev) => closeNotification(stack, ev.payload));
  try {
    const queued = await tauri.core.invoke('overlay_ready');
    if (Array.isArray(queued)) {
      queued.forEach(show);
    }
  } catch (_) {}
}

boot();
