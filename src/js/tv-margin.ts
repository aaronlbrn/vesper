/* Marges de l'écran : certaines télés coupent les bords de l'image. Toute l'interface se resserre pour tenir dans ce qu'on voit */
import { escapeHtml } from './format.js';
import { getIntlLocale, t } from './i18n.js';
import { state } from './state.js';

const MAX = 80; // millièmes de l'écran, de chaque côté
const STEP = 5;

let scale = 1;

export const tvMarginText = () => `${new Intl.NumberFormat(getIntlLocale()).format((state.globalProfile.tv_margin || 0) / 10)}\u00a0%`;
const filled = () => ((state.globalProfile.tv_margin || 0) * 100) / MAX;

/** Au Bureau, rien n'est coupé : seule la télé est concernée */
export function applyTvMargin() {
  const margin = state.tvStatus && state.tvStatus.tv_mode_active ? Math.min(MAX, state.globalProfile.tv_margin || 0) : 0;
  const next = 1 - (margin * 2) / 1000;
  if (next === scale) return;
  scale = next;
  const root = document.documentElement;
  root.classList.toggle('tv-margin', scale !== 1);
  root.style.setProperty('--tv-scale', String(scale));
  window.dispatchEvent(new window.Event('resize')); // le curseur se replace
}

/** La place d'un élément dans l'interface, comme si elle n'était pas resserrée */
export function boxOf(el: HTMLElement) {
  const box = el.getBoundingClientRect();
  if (scale === 1) return box;
  const left = (box.left - (window.innerWidth * (1 - scale)) / 2) / scale;
  const top = (box.top - (window.innerHeight * (1 - scale)) / 2) / scale;
  const [width, height] = [box.width / scale, box.height / scale];
  return { left, top, width, height, right: left + width, bottom: top + height };
}

export function tvMarginHtml(note = true) {
  return `<div class="level-slider" data-tv-margin role="slider" aria-label="${escapeHtml(t('settings.tv_margin'))}" aria-valuemin="0" aria-valuemax="${MAX / 10}" aria-valuenow="${(state.globalProfile.tv_margin || 0) / 10}" aria-valuetext="${tvMarginText()}">
      <div class="level-track"><i style="width:${filled()}%"></i></div>
      <span class="level-value mono">${tvMarginText()}</span>
    </div>
    ${note ? `<p class="set-note">${escapeHtml(t('settings.tv_margin_note'))}</p>` : ''}`;
}

/** Se voit tout de suite : les repères des quatre coins bougent avec l'image */
export function setTvMargin(percent: number) {
  state.globalProfile.tv_margin = Math.max(0, Math.min(MAX, Math.round((percent * MAX) / 100 / STEP) * STEP));
  applyTvMargin();
  document.querySelectorAll<HTMLElement>('[data-tv-margin]').forEach((el) => {
    el.setAttribute('aria-valuenow', String(state.globalProfile.tv_margin / 10));
    el.setAttribute('aria-valuetext', tvMarginText());
    el.querySelector<HTMLElement>('i')!.style.width = `${filled()}%`;
    el.querySelector<HTMLElement>('.level-value')!.textContent = tvMarginText();
  });
}

export function nudgeTvMargin(action: string) {
  const step = { left: -STEP, right: STEP }[action];
  if (step) setTvMargin((((state.globalProfile.tv_margin || 0) + step) * 100) / MAX);
}
