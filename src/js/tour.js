/* Visite guidée interactive en 4 étapes sur l’écran d’accueil */
import { invokeBackend } from './backend.js';
import { padHintsHtml, padLabels } from './controller-help.js';
import { refreshGlyphs } from './feedback.js';
import { escapeHtml } from './format.js';
import { showScreen } from './home.js';
import { hasTauri, state } from './state.js';

function getTourSteps() {
  const gp = state.globalProfile || {};
  const isHandheld = Boolean(gp.handheld_mode);
  const isDesktop = Boolean(gp.desktop_only);

  const step4 = isHandheld
    ? {
        target: '#btnPlay',
        title: 'Prêt pour le mode portable',
        body: 'Lancez vos jeux directement en plein écran. La batterie du PC est toujours visible en haut à droite, et la luminosité est dans le Centre de contrôle.'
      }
    : isDesktop
      ? {
          target: '#btnPlay',
          title: 'Prêt à jouer sur le Bureau',
          body: 'Cliquez ou appuyez sur Jouer pour lancer directement vos jeux. Vous pouvez activer le mode Télé ou Console portable à tout moment dans Réglages.'
        }
      : {
          target: '#btnToggleTvMode',
          title: 'Passez sur la Télé en un geste',
          body: state.usingPad
            ? `Cliquez ici pour basculer image et son vers votre télé, ou utilisez ${padLabels().tvCombo} (Ctrl + Alt + T) depuis Windows. Vesper remettra votre bureau automatiquement en quittant.`
            : 'Cliquez ici pour basculer image et son vers votre télé, ou utilisez Ctrl + Alt + T depuis Windows. Vesper remettra votre bureau automatiquement en quittant.'
        };

  const b = padLabels();
  return [
    {
      target: '#gameRail',
      title: 'Vos jeux réunis au même endroit',
      body: state.usingPad
        ? `Parcourez vos jeux avec le stick, les flèches ou la souris. Utilisez ${b.lt} / ${b.rt} pour changer de rangée (Récents, Favoris, Collections) et ${b.lb} / ${b.rb} pour ouvrir toute la Bibliothèque.`
        : 'Parcourez vos jeux avec les flèches ou la souris. Utilisez Page préc. / Page suiv. pour changer de rangée (Récents, Favoris, Collections) et cliquez sur Bibliothèque pour voir tous vos jeux.'
    },
    {
      target: '#heroDetails',
      title: 'Durée, succès et clips vers le bas',
      body: 'Allez vers le bas (ou cliquez sur Fiche) pour ouvrir la fiche complète : durée du jeu, succès, clips enregistrés et description.'
    },
    {
      target: '#btnQuickMenu',
      title: 'Le Centre de contrôle toujours à portée',
      body: isHandheld
        ? state.usingPad
          ? `Appuyez sur le ${b.guide} ou cliquez sur cette icône pour régler le volume, la luminosité, la musique (tous lecteurs hors navigateurs), les clips ou le mode nuit.`
          : 'Cliquez sur cette icône pour régler le volume, la luminosité, la musique (tous lecteurs hors navigateurs), les clips ou le mode nuit.'
        : state.usingPad
          ? `Appuyez sur le ${b.guide} (même en plein jeu ou sur le Bureau) ou cliquez sur cette icône pour le mixeur audio, la musique avec paroles, les clips et le mode nuit.`
          : 'Cliquez sur cette icône pour ouvrir le Centre de contrôle : mixeur audio, musique avec paroles, clips et mode nuit.'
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

export function tourAction(action) {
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

  const anchor = document.querySelector(step.target);
  const rect =
    anchor && anchor.offsetParent !== null && typeof anchor.getBoundingClientRect === 'function'
      ? anchor.getBoundingClientRect()
      : null;

  let spotStyle = 'display:none';
  if (rect && rect.width > 0 && rect.height > 0) {
    const pad = 10;
    spotStyle = `left:${Math.max(4, rect.left - pad)}px;top:${Math.max(4, rect.top - pad)}px;width:${rect.width + pad * 2}px;height:${rect.height + pad * 2}px;`;
  }

  overlay.classList.add('open');
  overlay.setAttribute('aria-hidden', 'false');
  overlay.innerHTML = `
    <div class="tour-spotlight" style="${spotStyle}" aria-hidden="true"></div>
    <div class="tour-card" role="dialog" aria-modal="true" aria-label="Visite guidée">
      <div class="tour-head">
        <span class="tour-step mono">Visite guidée · ${idx + 1} / ${steps.length}</span>
        <div class="tour-dots" aria-hidden="true">
          ${steps.map((_, i) => `<i class="${i === idx ? 'active' : i < idx ? 'done' : ''}"></i>`).join('')}
        </div>
      </div>
      <h3 class="tour-title">${escapeHtml(step.title)}</h3>
      <p class="tour-body">${escapeHtml(step.body)}</p>
      <div class="tour-actions">
        <button type="button" class="btn-secondary btn-compact" id="btnTourSkip">Passer</button>
        <div class="tour-nav">
          ${idx > 0 ? '<button type="button" class="btn-secondary btn-compact" id="btnTourPrev">Précédent</button>' : ''}
          <button type="button" class="btn-play btn-compact" id="btnTourNext">${isLast ? 'Commencer' : 'Suivant'}</button>
        </div>
      </div>
      <div class="tour-hints">${padHintsHtml([
        ['confirm', isLast ? 'Commencer' : 'Suivant'],
        ['cancel', 'Passer']
      ])}</div>
    </div>
  `;

  document.getElementById('btnTourSkip').onclick = () => closeTour(true);
  document.getElementById('btnTourNext').onclick = () => tourAction('confirm');
  const prev = document.getElementById('btnTourPrev');
  if (prev) prev.onclick = () => tourAction('left');
  refreshGlyphs();
}

if (typeof window !== 'undefined' && typeof window.addEventListener === 'function') {
  window.addEventListener('vesper-device', () => {
    if (state.tour && state.tour.open) renderTour();
  });
}
