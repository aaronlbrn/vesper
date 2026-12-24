/* Premier démarrage : les bords de la télé, puis la taille du texte. Chaque étape se passe d'un appui */
import { escapeHtml } from './format.js';
import { t } from './i18n.js';
import { prefs, setPref } from './prefs.js';
import { state } from './state.js';
import { applyTheme } from './theme.js';
import { nudgeTvMargin, tvMarginHtml } from './tv-margin.js';
import type { SetupChoice, SetupQuestion } from './types.js';

const SIZES = ['compact', 'standard', 'tv', 'large'];

const EDGES_ICON =
  '<svg viewBox="0 0 64 48" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 13V5h10M49 5h10v8M59 35v8H49M15 43H5v-8"/></svg>';
const TEXT_ICON =
  '<svg viewBox="0 0 64 48" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 38 32 8l12 30M24.5 27h15M50 38l5-12 5 12M52 34h6"/></svg>';

export const isComfortStep = () => ['edges', 'reading'].includes(state.setupStep);

/** « Automatique » vaut une de ces tailles : c'est d'elle qu'on part */
const sizeIndex = () => Math.max(0, SIZES.indexOf(prefs.density === 'auto' ? (state.tvStatus.tv_mode_active ? 'tv' : 'standard') : prefs.density));

export function setTextSize(percent: number) {
  setPref('density', SIZES[Math.round((Math.max(0, Math.min(100, percent)) * (SIZES.length - 1)) / 100)] as typeof prefs.density);
  applyTheme();
  document.querySelectorAll<HTMLElement>('[data-text-size]').forEach((el) => {
    const { at, name } = shownSize();
    el.setAttribute('aria-valuenow', String(at));
    el.setAttribute('aria-valuetext', name);
    el.querySelector<HTMLElement>('i')!.style.width = `${(at * 100) / (SIZES.length - 1)}%`;
    el.querySelector<HTMLElement>('.level-value')!.textContent = name;
  });
}

function shownSize() {
  const at = sizeIndex();
  return { at, name: t(`theme.density.${SIZES[at]}`) };
}

function textSizeHtml() {
  const { at, name } = shownSize();
  return `<div class="level-slider" data-text-size role="slider" aria-label="${escapeHtml(t('settings.density'))}" aria-valuemin="0" aria-valuemax="${SIZES.length - 1}" aria-valuenow="${at}" aria-valuetext="${escapeHtml(name)}">
      <div class="level-track"><i style="width:${(at * 100) / (SIZES.length - 1)}%"></i></div>
      <span class="level-value is-word">${escapeHtml(name)}</span>
    </div>`;
}

/** Gauche et droite règlent. Faux pour un autre bouton : il choisit */
export function nudgeComfort(action: string) {
  if (!isComfortStep() || !['left', 'right'].includes(action)) return false;
  if (state.setupStep === 'edges') nudgeTvMargin(action);
  else setTextSize(((sizeIndex() + (action === 'right' ? 1 : -1)) * 100) / (SIZES.length - 1));
  return true;
}

export function comfortChoices(next: () => void): SetupChoice[] {
  return [
    { title: t('tour.next'), apply: next },
    ...(state.setupStep === 'reading'
      ? [
          {
            title: `${t('a11y.contrast')} : ${t(prefs.contrast ? 'common.yes' : 'common.no')}`,
            apply: () => {
              setPref('contrast', !prefs.contrast);
              applyTheme();
            }
          }
        ]
      : [])
  ];
}

export function comfortQuestion(): SetupQuestion {
  return state.setupStep === 'edges'
    ? { icon: EDGES_ICON, look: 'is-small', heading: 'setup.edges.heading', control: tvMarginHtml(false), sub: 'setup.edges.sub' }
    : { icon: TEXT_ICON, look: 'is-small', heading: 'setup.reading.heading', control: textSizeHtml(), sub: 'setup.reading.sub' };
}
