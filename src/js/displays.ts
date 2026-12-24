/* Écrans et sorties audio branchés */
import { invokeBackend } from './backend.js';
import { STANDARD_RESOLUTIONS } from './constants.js';
import { showToast } from './feedback.js';
import { formatHdr, formatHz, formatRes } from './format.js';
import { renderHeader } from './header.js';
import { t } from './i18n.js';
import { refreshSettings } from './settings.js';
import { getSetupStepChoices, renderSetupWizard } from './setup.js';
import { hasTauri, state } from './state.js';
import type { HardwareSnapshot, StreamProfile } from './backend-types.js';
import type { KnownDisplay, SettingsOption } from './types.js';

export function findAudioName(id: string | null | undefined) {
  if (!id || id === 'keep') return t('displays.audio_keep');
  if (id === 'tv_auto') return t('displays.audio_tv_auto');
  const found = state.hardware.audio_outputs.find((a) => a.id === id);
  return found ? found.name : t('displays.audio_custom');
}

export function findDisplay(id: string | null | undefined): KnownDisplay | null {
  const found = state.hardware.displays.find((d) => d.id === id);
  if (found) return found;
  if (id && id !== 'primary') {
    // Ne jamais afficher un autre écran à la place d'une télé débranchée
    return {
      id,
      label: t('displays.tv_missing', { name: state.globalProfile.target_display_name || t('settings.cat.tv') }),
      is_missing: true,
      resolutions: [],
      refresh_rates: []
    };
  }
  return state.hardware.displays.find((d) => d.is_primary) || state.hardware.displays[0];
}

export function availableResolutions(saved = state.globalProfile.resolution) {
  const disp = findDisplay(state.globalProfile.target_display);
  const set = new Set(['native']);
  // Seulement ce que l'écran annonce. Une télé éteinte n'annonce rien : les plus courantes, et ce qui est déjà choisi
  const known = (disp && disp.resolutions) || [];
  (known.length ? known : STANDARD_RESOLUTIONS).forEach((r) => set.add(r));
  if (saved) set.add(saved);
  return Array.from(set);
}

export function availableRefreshRates(saved = state.globalProfile.refresh_hz) {
  const disp = findDisplay(state.globalProfile.target_display);
  const set = new Set([0]);
  const known = (disp && disp.refresh_rates) || [];
  (known.length ? known : [120, 60, 30]).forEach((hz) => set.add(hz));
  if (saved) set.add(saved);
  const arr = Array.from(set).filter((v) => v > 0).sort((a, b) => b - a);
  return [0, ...arr];
}

export function effectivePresetForGame(gameId: string) {
  const gp = state.globalProfile;
  const ov = state.gameOverrides[gameId] || {};
  const res = ov.resolution || gp.resolution;
  const hz = ov.refresh_hz != null ? ov.refresh_hz : gp.refresh_hz;
  const hdr = ov.hdr_mode || gp.hdr_mode;
  const audio = ov.audio_device_id || gp.audio_device_id;
  const hasCustom =
    ov.resolution != null ||
    ov.refresh_hz != null ||
    ov.hdr_mode != null ||
    ov.audio_device_id != null;

  return {
    /** Ce qui n'est pas laissé à la télé */
    chosen: [
      res !== 'native' && formatRes(res),
      hz && formatHz(hz),
      hdr !== 'keep' && formatHdr(hdr),
      audio && !['keep', 'tv_auto'].includes(audio) && findAudioName(audio)
    ].filter(Boolean),
    resolution: res,
    refresh_hz: hz,
    hdr_mode: hdr,
    audio_device_id: audio,
    shortHz: hz === 0 ? t('displays.auto_hz') : `${hz} Hz`,
    hasCustom
  };
}

export function applyHardware(hardware: HardwareSnapshot | null) {
  if (!hardware) return;
  if (Array.isArray(hardware.displays) && hardware.displays.length) {
    state.hardware.displays = hardware.displays;
  }
  if (Array.isArray(hardware.audio_outputs) && hardware.audio_outputs.length) {
    state.hardware.audio_outputs = hardware.audio_outputs;
  }
  state.hardware.xinput_controllers = hardware.xinput_controllers || 0;
}

let hardwareRequest = 0;

// Voit un écran ou une sortie audio branché(e) depuis l'ouverture de Vesper
export async function refreshHardware() {
  if (!hasTauri) return;
  const request = ++hardwareRequest;
  try {
    const hardware = await invokeBackend('refresh_hardware');
    if (request !== hardwareRequest) return;
    const before = JSON.stringify(state.hardware);
    const focusedChoice = state.setupOpen ? getSetupStepChoices()[state.setupFocusIndex] : null;
    applyHardware(hardware);
    if (JSON.stringify(state.hardware) === before) return;

    renderHeader();
    if (state.settings.mode === 'global') refreshSettings();
    if (state.setupOpen) {
      // La liste a pu changer d'ordre : le même choix reste sélectionné
      const idx = focusedChoice
        ? getSetupStepChoices().findIndex((c) => c.title === focusedChoice.title)
        : -1;
      if (idx >= 0) state.setupFocusIndex = idx;
      renderSetupWizard();
    }
  } catch (err) {
    showToast(String(err), true);
  }
}

export const resolutionOptions = (saved?: string | undefined) => availableResolutions(saved).map((r) => ({ value: r, label: formatRes(r) }));

/** Celles de l'écran virtuel, et les plus courantes : c'est l'appareil qui reçoit l'image qui décide */
export function streamResolutionOptions(sp: StreamProfile) {
  const disp = state.hardware.displays.find((d) => d.id === sp.target_display);
  const list = new Set(['native', ...((disp && disp.resolutions) || []), ...STANDARD_RESOLUTIONS, sp.resolution || 'native']);
  return Array.from(list).map((r) => ({ value: r, label: formatRes(r) }));
}

export const audioOptions = () =>
  ['tv_auto', 'keep', ...state.hardware.audio_outputs.map((a) => a.id)].map((id) => ({
    value: id,
    label: findAudioName(id)
  }));

export function displayOptions() {
  const current = findDisplay(state.globalProfile.target_display);
  const list: KnownDisplay[] = state.hardware.displays.slice();
  if (current && current.is_missing) list.unshift(current);
  return list.map((d) => ({
    value: d.id,
    label: d.label,
    sub: d.is_missing ? null : `${d.current_width}×${d.current_height}, ${d.current_hz} Hz`
  }));
}

export function streamDisplayOptions(sp: StreamProfile) {
  const target = (sp && sp.target_display) || '';
  const list = state.hardware.displays.slice();
  const hasSaved = !target || list.some((d) => d.id === target);
  const options: SettingsOption[] = [{ value: '', label: t('displays.stream_none') }];
  if (!hasSaved) {
    options.push({
      value: target,
      label: t('displays.stream_missing', { name: (sp && sp.target_display_name) || t('settings.stream.display') })
    });
  }
  for (const d of list) {
    options.push({
      value: d.id,
      label: d.label,
      sub: `${d.current_width}×${d.current_height}, ${d.current_hz} Hz`
    });
  }
  return options;
}

export function streamRefreshRates(sp: StreamProfile) {
  const target = sp && sp.target_display;
  const disp = target && state.hardware.displays.find((d) => d.id === target);
  const set = new Set([0]);
  if (disp && Array.isArray(disp.refresh_rates)) {
    disp.refresh_rates.forEach((hz) => set.add(hz));
  }
  [240, 165, 144, 120, 90, 60, 30].forEach((hz) => set.add(hz));
  const arr = Array.from(set).filter((v) => v > 0).sort((a, b) => b - a);
  return [0, ...arr];
}
