/* Visite guidée interactive en 5 étapes sur l’écran d’accueil */
import { invokeBackend } from './backend.js';
import { captureWords } from './clip-gesture.js';
import { padFamily, padLabels } from './controller-help.js';
import { refreshGlyphs } from './feedback.js';
import { escapeHtml } from './format.js';
import { renderStage, showScreen } from './home.js';
import { t } from './i18n.js';
import { hasTauri, state } from './state.js';
import { boxOf } from './tv-margin.js';

interface TourSpot {
  left: number;
  top: number;
  width: number;
  height: number;
  right: number;
  bottom: number;
}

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
      target: '#rowName, #gameRail .poster, #gameRail .empty-copy, #gameRail .empty-actions',
      title: t('tour.step1.title'),
      body: state.usingPad
        ? t('tour.step1.body_pad', { lt: b.lt, rt: b.rt, lb: b.lb, rb: b.rb })
        : t('tour.step1.body_kb')
    },
    {
      target: '#detailsPeek',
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
        state.usingPad ? t('tour.clips.body_pad', captureWords(gp, padFamily())) : t('tour.clips.body_kb', captureWords(gp, padFamily())),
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
  renderStage(); // la visite montre l'accueil habituel, puis l'autre revient
  renderTour();
}

export function closeTour(markCompleted = true) {
  state.tour = { open: false, step: 0 };
  renderStage();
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

const ROOM = 10; // px autour de ce qui est montré

/** Le cadre autour de ce dont on parle : tout ce qui est entier à l'écran, sans jamais en toucher le bord */
function spotOf(target: string | null): TourSpot | null {
  if (!target) return null;
  const { innerWidth, innerHeight } = window;
  const boxes = [...document.querySelectorAll<HTMLElement>(target)]
    .filter((el) => el.offsetParent !== null)
    .map(boxOf)
    .filter((b) => b.width > 0 && b.height > 0 && b.left >= 0 && b.top >= 0 && b.left < innerWidth - ROOM && b.bottom <= innerHeight);
  if (!boxes.length) return null;
  const left = Math.max(ROOM, Math.min(...boxes.map((b) => b.left)) - ROOM);
  const top = Math.max(ROOM, Math.min(...boxes.map((b) => b.top)) - ROOM);
  const right = Math.min(innerWidth - ROOM, Math.max(...boxes.map((b) => b.right)) + ROOM);
  const bottom = Math.min(innerHeight - ROOM, Math.max(...boxes.map((b) => b.bottom)) + ROOM);
  return { left, top, width: right - left, height: bottom - top, right, bottom };
}

/** La fenêtre se met en bas, ou en haut si elle y cache moins ce qu'on montre */
function placeCard(card: HTMLElement, spot: TourSpot | null) {
  const hidden = (place: string) => {
    card.dataset.place = place;
    const box = boxOf(card);
    return Math.max(0, Math.min(box.right, spot!.right) - Math.max(box.left, spot!.left)) * Math.max(0, Math.min(box.bottom, spot!.bottom) - Math.max(box.top, spot!.top));
  };
  if (!spot || hidden('bottom') <= hidden('top')) card.dataset.place = 'bottom';
}

export function renderTour() {
  const overlay = document.getElementById('tourOverlay');
  if (!overlay || !state.tour || !state.tour.open) return;
  const steps = getTourSteps();
  const idx = Math.max(0, Math.min(state.tour.step, steps.length - 1));
  state.tour.step = idx;
  const step = steps[idx];
  const isLast = idx === steps.length - 1;

  const spot = spotOf(step.target);
  const button = (id: string, look: string, glyph: string, label: string) =>
    `<button type="button" class="${look} btn-compact" id="${id}"><span class="pad-glyph" data-pad-btn="${glyph}" ${glyph === 'lb' ? 'data-key-label="←"' : ''} ${look === 'btn-play' ? 'data-pad-theme="on-light"' : ''}></span><span>${escapeHtml(label)}</span></button>`;
  const nextLabel = isLast ? t('tour.start') : t('tour.next');
  overlay.classList.add('open');
  overlay.classList.toggle('has-spot', Boolean(spot)); // l'ombre vient alors du cadre, qui laisse voir ce qu'il entoure
  overlay.setAttribute('aria-hidden', 'false');
  overlay.innerHTML = `
    ${spot ? `<div class="tour-spotlight" style="left:${spot.left}px;top:${spot.top}px;width:${spot.width}px;height:${spot.height}px" aria-hidden="true"></div>` : ''}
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
        ${button('btnTourSkip', 'btn-secondary', 'cancel', t('tour.skip'))}
        <div class="tour-nav">
          ${idx > 0 ? button('btnTourPrev', 'btn-secondary', 'lb', t('tour.prev')) : ''}
          ${button('btnTourNext', 'btn-play', 'confirm', nextLabel)}
        </div>
      </div>
    </div>
  `;

  (document.getElementById('btnTourSkip') as HTMLButtonElement).onclick = () => closeTour(true);
  (document.getElementById('btnTourNext') as HTMLButtonElement).onclick = () => tourAction('confirm');
  const prev = (document.getElementById('btnTourPrev') as HTMLButtonElement | null);
  if (prev) prev.onclick = () => tourAction('left');
  refreshGlyphs();
  placeCard(overlay.querySelector<HTMLElement>('.tour-card')!, spot);
}

if (typeof window !== 'undefined' && typeof window.addEventListener === 'function') {
  window.addEventListener('vesper-device', () => {
    if (state.tour && state.tour.open) renderTour();
  });
}
