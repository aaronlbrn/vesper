/* Mode Console portable (Handheld — ROG Ally, Legion Go, MSI Claw) : batterie PC et luminosité */
import { invokeBackend } from './backend.js';
import { showToast, sliderFeedback } from './feedback.js';
import { isLowBattery } from './format.js';
import { t } from './i18n.js';
import { renderQuickMenu } from './quick-menu.js';
import { hasTauri, state } from './state.js';
import type { SystemBattery } from './backend-types.js';
import type { QuickItem, UsageMode } from './types.js';

export const BRIGHTNESS_STEP = 5;

export function applyHandheldMode() {
  const on = Boolean(state.globalProfile && state.globalProfile.handheld_mode);
  document.body.classList.toggle('handheld-mode', on);
}

/** Sur quoi joue-t-on ? */
export const usageMode = (): UsageMode =>
  state.globalProfile.handheld_mode ? 'handheld' : state.globalProfile.desktop_only ? 'desktop' : 'tv';

export function isNoTvMode() {
  const gp = state.globalProfile || {};
  return Boolean(gp.desktop_only || gp.handheld_mode);
}

export function systemBatteryText(bat: SystemBattery | null) {
  if (!bat || !bat.present) return '';
  const suffix = bat.charging ? ` · ${t('handheld.charging')}` : bat.plugged_in ? ` · ${t('handheld.plugged_in')}` : '';
  return `${bat.percent}\u00a0%${suffix}`;
}

export async function refreshSystemBattery() {
  if (!hasTauri) return;
  let bat = null;
  try {
    bat = await invokeBackend('system_battery');
  } catch (_) {}
  state.systemBattery = bat && bat.present ? bat : null;
  renderSystemBatteryHeader();
}

export function renderSystemBatteryHeader() {
  const el = document.getElementById('pcBattery');
  if (!el) return;
  const bat = state.systemBattery;
  const show = Boolean(bat && bat.present);
  el.hidden = !show;
  if (!show) return;
  el.classList.toggle('low', isLowBattery(bat));
  el.classList.toggle('charging', Boolean(bat!.charging || bat!.plugged_in));
  el.title = t('handheld.pc_battery', { level: systemBatteryText(bat) });
  const fill = el.querySelector<HTMLElement>('i');
  if (fill) fill.style.width = `${bat!.percent}%`;
  const text = el.querySelector<HTMLElement>('span');
  if (text) text.textContent = `${bat!.percent}\u00a0%${bat!.charging ? ' ⚡' : ''}`;
}

export async function refreshBrightness() {
  if (!hasTauri) return;
  try {
    const res = await invokeBackend('get_brightness');
    if (res) state.brightness = res;
  } catch (_) {}
}

export async function setScreenBrightness(percent: number) {
  const clamped = Math.max(5, Math.min(100, Math.round(percent)));
  const prev = state.brightness && state.brightness.percent;
  state.brightness = { ...(state.brightness || { supported: true }), supported: true, percent: clamped };
  if (clamped !== prev) sliderFeedback(clamped);
  if (state.quickMenu.open) renderQuickMenu();
  if (!hasTauri) return;
  try {
    const res = await invokeBackend('set_brightness', { percent: clamped });
    if (res) state.brightness = res;
  } catch (err) {
    showToast(String(err), true);
  }
  if (state.quickMenu.open) renderQuickMenu();
}

export function adjustScreenBrightness(deltaSteps: number) {
  const current = (state.brightness && state.brightness.percent) || 70;
  return setScreenBrightness(current + deltaSteps * BRIGHTNESS_STEP);
}

export function getBrightnessItems(): QuickItem[] {
  const br = state.brightness || { supported: false, percent: 100 };
  if (!br.supported) {
    return [
      {
        label: t('handheld.brightness_unavailable'),
        sub: t('handheld.brightness_unavailable_sub'),
        keepOpen: true,
        run: () => {}
      }
    ];
  }
  const pct = br.percent;
  const preset = (value: number, label: string) => ({
    label,
    sub: pct === value ? t('handheld.current') : `${value}\u00a0%`,
    keepOpen: true,
    run: () => setScreenBrightness(value)
  });
  return [
    {
      label: t('handheld.brightness'),
      sub: `${pct}\u00a0%`,
      level: pct,
      setPercent: (p) => setScreenBrightness(p),
      adjust: (dir) => adjustScreenBrightness(dir),
      keepOpen: true,
      run: () => {}
    },
    preset(25, t('handheld.preset_night')),
    preset(50, t('handheld.preset_indoor')),
    preset(75, t('handheld.preset_comfort')),
    preset(100, t('handheld.preset_max'))
  ];
}
