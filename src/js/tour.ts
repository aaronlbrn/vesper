/* Visite guidée interactive en 5 étapes sur l’écran d’accueil */
import { invokeBackend } from './backend.js';
import { padHintsHtml, padLabels } from './controller-help.js';
import { refreshGlyphs } from './feedback.js';
import { escapeHtml } from './format.js';
import { showScreen } from './home.js';
import { t } from './i18n.js';
import { hasTauri, state } from './state.js';
import { boxOf } from './tv-margin.js';

function getTourSteps() {
  const gp = state.globalProfile || {};
  const isHandheld = Boolean(gp.handheld_mode);
  const isDesktop = Boolean(gp.desktop_only);

  const step4 = isHandheld
    ? {
        target: '#btnPlay',
        title: t('tour.step4.handheld_title'),
        body: t('tour.step4.handheld_body')
      }
    : isDesktop
      ? {
          target: '#btnPlay',
          title: t('tour.step4.desktop_title'),
          body: t('tour.step4.desktop_body')
        }
      : {
          target: '#btnToggleTvMode',
          title: t('tour.step4.tv_title'),
          body: state.usingPad
            ? t('tour.step4.tv_body_pad', { combo: padLabels().tvCombo })
            : t('tour.step4.tv_body_kb')
        };

  const b = padLabels();
  return [
    {
      target: '#gameRail',
      title: t('tour.step1.title'),
      body: state.usingPad
        ? t('tour.step1.body_pad', { lt: b.lt, rt: b.rt, lb: b.lb, rb: b.rb })
        : t('tour.step1.body_kb')
    },
    {
      target: '#heroDetails',
      title: t('tour.step2.title'),
      body: t('tour.step2.body')
    },
    {
      target: '#btnQuickMenu',
      title: t('tour.step3.title'),
      body: isHandheld
        ? state.usingPad
          ? t('tour.step3.body_handheld_pad', { guide: b.guide })
          : t('tour.step3.body_handheld_kb')
        : state.usingPad
          ? t('tour.step3.body_tv_pad', { guide: b.guide })
          : t('tour.step3.body_tv_kb')
    },
    {
      // Un geste à faire en jeu : rien à montrer sur cet écran
      target: null,
      title: t('tour.clips.title'),
      body: [
        state.usingPad ? t('tour.clips.body_pad', { create: b.create }) : t('tour.clips.body_kb'),
        ...(gp.clips_enabled ? [] : [t('tour.clips.off')])
      ].join(' ')
    },
    step4
  ];
}

export function startTour() {
  if (state.screen !== 'home') showScreen('home');
  state.zone = 'cards';
  state.tour = { open: true, step: 0 };
  renderTour();
}

export function closeTour(markCompleted = true) {
  state.tour = { open: false, step: 0 };
  const overlay = document.getElementById('tourOverlay');
  if (overlay) {
    overlay.classList.remove('open');
    overlay.setAttribute('aria-hidden', 'true');
    overlay.innerHTML = '';
  }
  if (markCompleted && !state.globalProfile.tour_completed) {
    state.globalProfile.tour_completed = true;
    if (hasTauri) {
      invokeBackend('save_global_profile', { profile: state.globalProfile }).catch(() => {});
    }
  }
}

export function tourAction(action: string) {
  if (!state.tour || !state.tour.open) return;
  const steps = getTourSteps();
  if (action === 'cancel') {
    closeTour(true);
  } else if (action === 'confirm' || action === 'right' || action === 'rb') {
    if (state.tour.step < steps.length - 1) {
      state.tour.step += 1;
      renderTour();
    } else {
      closeTour(true);
    }
  } else if ((action === 'left' || action === 'lb') && state.tour.step > 0) {
    state.tour.step -= 1;
    renderTour();
  }
}

export function renderTour() {
  const overlay = document.getElementById('tourOverlay');
  if (!overlay || !state.tour || !state.tour.open) return;
  const steps = getTourSteps();
  const idx = Math.max(0, Math.min(state.tour.step, steps.length - 1));
  state.tour.step = idx;
  const step = steps[idx];
  const isLast = idx === steps.length - 1;

  const anchor = step.target && document.querySelector<HTMLElement>(step.target);
  const rect =
    anchor && anchor.offsetParent !== null && typeof anchor.getBoundingClientRect === 'function'
      ? boxOf(anchor)
      : null;

  let spotStyle = 'display:none';
  if (rect && rect.width > 0 && rect.height > 0) {
    const pad = 10;
    spotStyle = `left:${Math.max(4, rect.left - pad)}px;top:${Math.max(4, rect.top - pad)}px;width:${rect.width + pad * 2}px;height:${rect.height + pad * 2}px;`;
  }

  const nextLabel = isLast ? t('tour.start') : t('tour.next');
  overlay.classList.add('open');
  overlay.setAttribute('aria-hidden', 'false');
  overlay.innerHTML = `
    <div class="tour-spotlight" style="${spotStyle}" aria-hidden="true"></div>
    <div class="tour-card" role="dialog" aria-modal="true" aria-label="${escapeHtml(t('tour.aria'))}">
      <div class="tour-head">
        <span class="tour-step mono">${escapeHtml(t('tour.step_counter', { current: idx + 1, total: steps.length }))}</span>
        <div class="tour-dots" aria-hidden="true">
          ${steps.map((_, i) => `<i class="${i === idx ? 'active' : i < idx ? 'done' : ''}"></i>`).join('')}
        </div>
      </div>
      <h3 class="tour-title">${escapeHtml(step.title)}</h3>
      <p class="tour-body">${escapeHtml(step.body)}</p>
      <div class="tour-actions">
        <button type="button" class="btn-secondary btn-compact" id="btnTourSkip">${escapeHtml(t('tour.skip'))}</button>
        <div class="tour-nav">
          ${idx > 0 ? `<button type="button" class="btn-secondary btn-compact" id="btnTourPrev">${escapeHtml(t('tour.prev'))}</button>` : ''}
          <button type="button" class="btn-play btn-compact" id="btnTourNext">${escapeHtml(nextLabel)}</button>
        </div>
      </div>
      <div class="tour-hints">${padHintsHtml([
        ['confirm', nextLabel],
        ['cancel', t('tour.skip')]
      ])}</div>
    </div>
  `;

  (document.getElementById('btnTourSkip') as HTMLButtonElement).onclick = () => closeTour(true);
  (document.getElementById('btnTourNext') as HTMLButtonElement).onclick = () => tourAction('confirm');
  const prev = (document.getElementById('btnTourPrev') as HTMLButtonElement | null);
  if (prev) prev.onclick = () => tourAction('left');
  refreshGlyphs();
}

if (typeof window !== 'undefined' && typeof window.addEventListener === 'function') {
  window.addEventListener('vesper-device', () => {
    if (state.tour && state.tour.open) renderTour();
  });
}
