/* Son : volume général, sortie, puis chaque application */
import { refreshDualSenseLightbar } from './ambilight.js';
import { invokeBackend } from './backend.js';
import { sayDone, showToast, sliderFeedback } from './feedback.js';
import { t } from './i18n.js';
import { prefs, setPref } from './prefs.js';
import { renderQuickMenu, showQuickPage } from './quick-menu.js';
import { hasTauri, state } from './state.js';
import { applyTheme, areVesperSoundsMuted, syncSoundsMuted } from './theme.js';
import type { Commands, SoundOutput } from './backend-types.js';
import type { QuickItem } from './types.js';

/* Son : volume général, sortie, puis chaque application */

export function getSoundItems(): QuickItem[] {
  const { volume, sound } = state.quickMenu;
  const current = sound && sound.outputs.find((o) => o.current);
  const vesperMuted = areVesperSoundsMuted();
  return [
    {
      label: t('sound.master'),
      sub: !volume ? t('sound.unavailable') : volume.muted ? t('sound.muted') : `${volume.percent}\u00a0%`,
      ...(volume && {
        level: volume.muted ? 0 : volume.percent,
        adjust: (delta: number) => changeVolume('change_volume', { delta: delta * VOLUME_STEP }),
        setPercent: (pct: number) => {
          const cur = state.quickMenu.volume ? state.quickMenu.volume.percent : 0;
          const delta = Math.round(pct) - cur;
          if (delta !== 0) changeVolume('change_volume', { delta });
        },
        confirmLabel: volume.muted ? t('sound.unmute') : t('sound.mute')
      }),
      keepOpen: true,
      run: () => changeVolume('toggle_mute')
    },
    {
      label: t('sound.output'),
      sub: current ? current.name : t('sound.searching'),
      confirmLabel: t('sound.change_output'),
      keepOpen: true,
      run: () => sound && showQuickPage('output')
    },
    {
      label: t('settings.sounds'),
      sub: vesperMuted ? t('sound.disabled') : t('sound.enabled'),
      confirmLabel: vesperMuted ? t('sound.enable') : t('sound.cut'),
      keepOpen: true,
      run: toggleVesperSounds
    },
    ...((sound && sound.sessions) || []).map((app) => ({
      label: app.name,
      sub: app.muted ? t('sound.muted') : `${app.volume}\u00a0%`,
      level: app.muted ? 0 : app.volume,
      adjust: (delta: number) => changeAppSound('sound_app_volume', { id: app.id, delta: delta * VOLUME_STEP }),
      setPercent: (pct: number) => {
        const latest =
          state.quickMenu.sound &&
          state.quickMenu.sound.sessions &&
          state.quickMenu.sound.sessions.find((s) => s.id === app.id);
        const cur = latest ? latest.volume : app.volume;
        const delta = Math.round(pct) - cur;
        if (delta !== 0) changeAppSound('sound_app_volume', { id: app.id, delta });
      },
      confirmLabel: app.muted ? t('sound.unmute') : t('sound.mute'),
      keepOpen: true,
      run: () => changeAppSound('sound_app_mute', { id: app.id })
    }))
  ];
}

export function getOutputItems() {
  const { sound } = state.quickMenu;
  return sound!.outputs.map((output) => ({
    label: output.name,
    sub: output.current ? t('sound.output_current') : t('sound.output_send'),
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

async function changeAppSound<K extends 'sound_app_volume' | 'sound_app_mute'>(command: K, args: Commands[K]['args']) {
  const menu = state.quickMenu;
  try {
    const app = await invokeBackend(command, args);
    if (!app || !menu.sound) return;
    menu.sound.sessions = menu.sound.sessions.map((s) => (s.id === app.id ? { ...s, ...app, kind: s.kind } : s));
    if (command === 'sound_app_volume') sliderFeedback(app.volume);
    if (menu.open) renderQuickMenu();
  } catch (err) {
    // L'application s'est fermée entre-temps
    showToast(String(err), true);
    loadSound();
  }
}

async function selectSoundOutput(output: SoundOutput) {
  try {
    await invokeBackend('sound_select_output', { id: output.id });
    sayDone(t('sound.output_selected', { name: output.name }));
    if (state.quickMenu.open) showQuickPage('sound');
    const volume = await invokeBackend('get_volume');
    state.quickMenu.volume = volume || state.quickMenu.volume;
    if (state.quickMenu.open) renderQuickMenu();
  } catch (err) {
    showToast(String(err), true);
  }
}

export const VOLUME_STEP = 5;

export async function changeVolume<K extends 'change_volume' | 'toggle_mute'>(command: K, args?: Commands[K]['args']) {
  try {
    const volume = await invokeBackend(command, args!);
    state.quickMenu.volume = volume || null;
    if (volume && command === 'change_volume') sliderFeedback(volume.percent);
    refreshDualSenseLightbar();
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
