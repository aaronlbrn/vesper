/* Son : volume général, sortie, puis chaque application */
import { invokeBackend } from './backend.js';
import { showToast } from './feedback.js';
import { prefs, setPref } from './prefs.js';
import { renderQuickMenu, showQuickPage } from './quick-menu.js';
import { hasTauri, state } from './state.js';
import { applyTheme, areVesperSoundsMuted, syncSoundsMuted } from './theme.js';

/* Son : volume général, sortie, puis chaque application */

export function getSoundItems() {
  const { volume, sound } = state.quickMenu;
  const current = sound && sound.outputs.find((o) => o.current);
  const vesperMuted = areVesperSoundsMuted();
  return [
    {
      label: 'Volume général',
      sub: !volume ? 'Indisponible' : volume.muted ? 'Son coupé' : `${volume.percent} %`,
      ...(volume && {
        level: volume.muted ? 0 : volume.percent,
        adjust: (delta) => changeVolume('change_volume', { delta: delta * VOLUME_STEP }),
        setPercent: (pct) => {
          const cur = state.quickMenu.volume ? state.quickMenu.volume.percent : 0;
          const delta = Math.round(pct) - cur;
          if (delta !== 0) changeVolume('change_volume', { delta });
        },
        confirmLabel: volume.muted ? 'Remettre le son' : 'Couper le son'
      }),
      keepOpen: true,
      run: () => changeVolume('toggle_mute')
    },
    {
      label: 'Sortie',
      sub: current ? current.name : 'Recherche…',
      confirmLabel: 'Changer de sortie',
      keepOpen: true,
      run: () => sound && showQuickPage('output')
    },
    {
      label: 'Sons de Vesper',
      sub: vesperMuted ? 'Désactivés' : 'Activés',
      confirmLabel: vesperMuted ? 'Activer' : 'Couper',
      keepOpen: true,
      run: toggleVesperSounds
    },
    ...((sound && sound.sessions) || []).map((app) => ({
      label: app.name,
      sub: app.muted ? 'Son coupé' : `${app.volume} %`,
      level: app.muted ? 0 : app.volume,
      adjust: (delta) => changeAppSound('sound_app_volume', { id: app.id, delta: delta * VOLUME_STEP }),
      setPercent: (pct) => {
        const latest =
          state.quickMenu.sound &&
          state.quickMenu.sound.sessions &&
          state.quickMenu.sound.sessions.find((s) => s.id === app.id);
        const cur = latest ? latest.volume : app.volume;
        const delta = Math.round(pct) - cur;
        if (delta !== 0) changeAppSound('sound_app_volume', { id: app.id, delta });
      },
      confirmLabel: app.muted ? 'Remettre le son' : 'Couper le son',
      keepOpen: true,
      run: () => changeAppSound('sound_app_mute', { id: app.id })
    }))
  ];
}

export function getOutputItems() {
  const { sound } = state.quickMenu;
  return sound.outputs.map((output) => ({
    label: output.name,
    sub: output.current ? 'Utilisée en ce moment' : 'Envoyer le son ici',
    keepOpen: true,
    run: () => selectSoundOutput(output)
  }));
}

export async function loadSound() {
  const menu = state.quickMenu;
  try {
    const sound = await invokeBackend('sound_mixer');
    if (!sound || state.quickMenu !== menu) return;
    menu.sound = sound;
  } catch (err) {
    showToast(String(err), true);
  }
  if (menu.open) renderQuickMenu();
}

async function changeAppSound(command, args) {
  const menu = state.quickMenu;
  try {
    const app = await invokeBackend(command, args);
    if (!app || !menu.sound) return;
    menu.sound.sessions = menu.sound.sessions.map((s) => (s.id === app.id ? { ...s, ...app, kind: s.kind } : s));
    if (menu.open) renderQuickMenu();
  } catch (err) {
    // L'application s'est fermée entre-temps
    showToast(String(err), true);
    loadSound();
  }
}

async function selectSoundOutput(output) {
  try {
    await invokeBackend('sound_select_output', { id: output.id });
    showToast(`Son envoyé sur ${output.name}.`);
    if (state.quickMenu.open) showQuickPage('sound');
    const volume = await invokeBackend('get_volume');
    state.quickMenu.volume = volume || state.quickMenu.volume;
    if (state.quickMenu.open) renderQuickMenu();
  } catch (err) {
    showToast(String(err), true);
  }
}

export const VOLUME_STEP = 5;

export async function changeVolume(command, args) {
  try {
    const volume = await invokeBackend(command, args);
    state.quickMenu.volume = volume || null;
  } catch (err) {
    showToast(String(err), true);
  }
  if (state.quickMenu.open) renderQuickMenu();
}

async function toggleVesperSounds() {
  const enable = areVesperSoundsMuted();
  state.globalProfile.menu_sounds = enable;
  if (enable && prefs.sounds === 'none') {
    setPref('sounds', 'auto');
    applyTheme();
  } else {
    syncSoundsMuted();
  }
  if (state.quickMenu.open) renderQuickMenu();
  if (hasTauri) {
    try {
      await invokeBackend('save_global_profile', { profile: state.globalProfile });
    } catch (err) {
      showToast(String(err), true);
    }
  }
}
