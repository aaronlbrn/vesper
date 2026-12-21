/* Assistant du premier démarrage (Express 3 modes + lancement de la visite guidée) */
import { invokeBackend } from './backend.js';
import { padHintsHtml } from './controller-help.js';
import {
  availableRefreshRates,
  availableResolutions,
  findAudioName,
  findDisplay,
  refreshHardware
} from './displays.js';
import { refreshGlyphs, showToast } from './feedback.js';
import { escapeHtml, formatHdr, formatHz, formatRes } from './format.js';
import { applyHandheldMode, refreshBrightness, refreshSystemBattery } from './handheld.js';
import { renderStage } from './home.js';
import { hasTauri, state } from './state.js';
import { startTour } from './tour.js';
import { toggleTvModeHardware } from './tv.js';

export function openSetupWizard() {
  state.setupOpen = true;
  state.setupStep = 0;
  state.setupFocusIndex = 0;
  renderSetupWizard();
  document.getElementById('setupModal').classList.add('open');
  refreshHardware();
}

export function closeSetupWizard() {
  state.setupOpen = false;
  document.getElementById('setupModal').classList.remove('open');
}

async function finishSetup({ switchNow = false, toast = null } = {}) {
  const gp = state.globalProfile;
  gp.setup_completed = true;
  applyHandheldMode();
  if (hasTauri) {
    await invokeBackend('save_global_profile', { profile: gp }).catch(() => {});
  }
  closeSetupWizard();
  renderStage();
  if (gp.handheld_mode) {
    refreshSystemBattery();
    refreshBrightness();
  }
  if (switchNow) {
    await toggleTvModeHardware();
    return;
  }
  if (toast) showToast(toast);
  if (!gp.tour_completed) {
    startTour();
  }
}

export function getSetupStepChoices() {
  const gp = state.globalProfile;
  // Étape 0 : Choix du mode d’utilisation (Télé / Console portable / Bureau)
  if (state.setupStep === 0) {
    return [
      {
        title: 'Télé de salon (PC → Télé)',
        sub: 'Transformez votre PC en console de salon : bascule image, son et manette vers votre télé',
        badge: 'Console TV',
        badgeOk: true,
        apply: () => {
          gp.desktop_only = false;
          gp.handheld_mode = false;
          state.setupStep = 1;
          state.setupFocusIndex = 0;
        }
      },
      {
        title: 'Console portable (Handheld)',
        sub: 'Pour ROG Ally, Legion Go, MSI Claw… Interface 7–8", batterie PC et luminosité intégrées',
        badge: 'Portable',
        badgeOk: true,
        apply: async () => {
          gp.desktop_only = false;
          gp.handheld_mode = true;
          gp.desktop_launch_mode = 'desktop';
          await finishSetup({
            toast: 'Mode Console portable activé. Modifiable dans Réglages.'
          });
        }
      },
      {
        title: 'PC Bureau uniquement (sans télé)',
        sub: 'Lance vos jeux directement sur votre écran PC sans jamais basculer d’écran',
        badge: 'Bureau',
        badgeOk: false,
        apply: async () => {
          gp.desktop_only = true;
          gp.handheld_mode = false;
          gp.desktop_launch_mode = 'desktop';
          await finishSetup({
            toast: 'Mode Bureau seul activé. Modifiable dans Réglages.'
          });
        }
      }
    ];
  }

  // Étape 1 : Choix de l’écran Télé
  if (state.setupStep === 1) {
    const displays = state.hardware.displays.map((d) => ({
      title: d.label,
      sub: `${d.current_width}×${d.current_height} · ${d.current_hz} Hz`,
      badge: d.is_active ? (d.is_primary ? 'Principal' : 'Actif') : 'Veille / Déconnecté',
      badgeOk: d.is_active && !d.is_primary,
      apply: () => {
        gp.desktop_only = false;
        gp.handheld_mode = false;
        gp.target_display = d.id;
        gp.target_display_name = d.name;
        state.setupStep = 2;
        state.setupFocusIndex = 0;
      }
    }));
    return displays;
  }

  // Étape 2 : Résolution
  if (state.setupStep === 2) {
    return availableResolutions().map((r) => ({
      title: formatRes(r),
      sub:
        r === 'native'
          ? 'Recommandé : laisse Windows utiliser la résolution native de votre télé'
          : r === '3840x2160'
            ? '4K Ultra HD'
            : r === '2560x1440'
              ? 'QHD 1440p'
              : 'Full HD 1080p',
      badge: gp.resolution === r ? 'Sélectionné' : r === 'native' ? 'Sûr' : '',
      badgeOk: gp.resolution === r || r === 'native',
      apply: () => {
        gp.resolution = r;
        state.setupStep = 3;
        state.setupFocusIndex = 0;
      }
    }));
  }

  // Étape 3 : Fréquence (Hz)
  if (state.setupStep === 3) {
    return availableRefreshRates().map((hz) => ({
      title: hz === 0 ? 'Fréquence native de la télé' : `${hz} Hz`,
      sub:
        hz === 0
          ? 'Recommandé : utilise la fréquence par défaut de la télé'
          : hz >= 120
            ? 'Très fluide (HDMI 2.1 / Écran rapide)'
            : hz === 60
              ? 'Standard téléviseur'
              : 'Fréquence supportée',
      badge: gp.refresh_hz === hz ? 'Sélectionné' : '',
      badgeOk: gp.refresh_hz === hz,
      apply: () => {
        gp.refresh_hz = hz;
        state.setupStep = 4;
        state.setupFocusIndex = 0;
      }
    }));
  }

  // Étape 4 : HDR
  if (state.setupStep === 4) {
    return [
      {
        title: 'Ne pas modifier (recommandé)',
        sub: 'Garde le réglage HDR actuel de Windows sans risque de décalage de couleurs',
        badge: gp.hdr_mode === 'keep' ? 'Sélectionné' : 'Sûr',
        badgeOk: true,
        apply: () => {
          gp.hdr_mode = 'keep';
          state.setupStep = 5;
          state.setupFocusIndex = 0;
        }
      },
      {
        title: 'Oui — Activer le HDR sur la télé',
        sub: 'Active automatiquement HDR10 sur la télé compatible et le recoupe au retour bureau',
        badge: gp.hdr_mode === 'on' ? 'Sélectionné' : 'TV HDR / OLED',
        badgeOk: gp.hdr_mode === 'on',
        apply: () => {
          gp.hdr_mode = 'on';
          state.setupStep = 5;
          state.setupFocusIndex = 0;
        }
      },
      {
        title: 'Non — Rester en SDR',
        sub: 'Force le mode SDR standard sur la télé',
        badge: gp.hdr_mode === 'off' ? 'Sélectionné' : '',
        badgeOk: gp.hdr_mode === 'off',
        apply: () => {
          gp.hdr_mode = 'off';
          state.setupStep = 5;
          state.setupFocusIndex = 0;
        }
      }
    ];
  }

  // Étape 5 : Audio
  if (state.setupStep === 5) {
    const audioChoices = state.hardware.audio_outputs.map((a) => ({
      title: a.name,
      sub: a.is_default ? 'Sortie Windows actuelle par défaut' : 'Sortie audio détectée sur ce PC',
      badge: gp.audio_device_id === a.id ? 'Sélectionné' : a.is_default ? 'Actuel' : '',
      badgeOk: gp.audio_device_id === a.id,
      apply: () => {
        gp.audio_device_id = a.id;
        state.setupStep = 6;
        state.setupFocusIndex = 0;
      }
    }));
    audioChoices.unshift({
      title: 'Son de la télé (automatique)',
      sub: 'Vesper trouve la sortie HDMI de votre télé dès qu’elle s’allume',
      badge: gp.audio_device_id === 'tv_auto' ? 'Sélectionné' : 'Recommandé',
      badgeOk: true,
      apply: () => {
        gp.audio_device_id = 'tv_auto';
        state.setupStep = 6;
        state.setupFocusIndex = 0;
      }
    });
    audioChoices.push({
      title: 'Ne pas changer le son',
      sub: 'Garde la sortie audio actuelle de Windows',
      badge: gp.audio_device_id === 'keep' ? 'Sélectionné' : '',
      badgeOk: gp.audio_device_id === 'keep',
      apply: () => {
        gp.audio_device_id = 'keep';
        state.setupStep = 6;
        state.setupFocusIndex = 0;
      }
    });
    return audioChoices;
  }

  // Étape 6 : Prêt (action par défaut sûre : enregistrer et lancer la visite guidée)
  return [
    {
      title: 'Enregistrer et découvrir Vesper',
      sub: 'Reste sur cet écran et lance la visite guidée rapide (vous passerez sur la télé quand vous voudrez)',
      badge: 'Recommandé',
      badgeOk: true,
      apply: async () => {
        await finishSetup({
          toast: 'Télé configurée. Tout reste modifiable dans Réglages.'
        });
      }
    },
    {
      title: 'Passer sur la Télé maintenant',
      sub: 'Enregistre ces choix et bascule immédiatement l’affichage sur votre Télé',
      badge: 'Bascule immédiate',
      badgeOk: false,
      apply: async () => {
        await finishSetup({ switchNow: true });
      }
    }
  ];
}

export function renderSetupWizard() {
  const body = document.getElementById('setupBody');
  const choices = getSetupStepChoices();
  if (state.setupFocusIndex >= choices.length) {
    state.setupFocusIndex = Math.max(0, choices.length - 1);
  }

  const gameCount = (state.games || []).filter((g) => !g.hidden).length;
  const welcomeSub = gameCount
    ? `${gameCount} jeu${gameCount > 1 ? 'x' : ''} déjà détecté${gameCount > 1 ? 's' : ''} sur ce PC. Choisissez votre façon de jouer — tout est modifiable ensuite.`
    : 'Choisissez votre façon de jouer. Tout est modifiable à tout moment dans Réglages.';

  const titles = [
    ['Bienvenue sur Vesper', 'Comment allez-vous jouer ?', welcomeSub],
    ['Configuration Télé · 1 / 5', 'Quel est l’écran de votre Télé ?', 'Tous vos écrans Windows apparaissent ici, y compris ceux actuellement en veille.'],
    ['Configuration Télé · 2 / 5', 'Quelle résolution sur la Télé ?', 'Appliquée automatiquement à chaque passage Bureau → Télé.'],
    ['Configuration Télé · 3 / 5', 'Quelle fréquence (Hz) ?', 'Choisissez le taux de rafraîchissement souhaité sur votre Télé.'],
    ['Configuration Télé · 4 / 5', 'Réglage HDR sur la Télé', 'Ajustable aussi jeu par jeu plus tard si besoin.'],
    ['Configuration Télé · 5 / 5', 'Quelle sortie audio pour la Télé ?', 'Vesper bascule le son sur cette sortie puis remet votre casque ou vos enceintes au retour bureau.'],
    [
      'Configuration terminée',
      'Votre profil Télé est prêt',
      `${(findDisplay(state.globalProfile.target_display) || {}).label || 'Télé'} · ${formatRes(state.globalProfile.resolution)} · ${formatHz(state.globalProfile.refresh_hz)} · ${formatHdr(state.globalProfile.hdr_mode)} · ${findAudioName(state.globalProfile.audio_device_id)}`
    ]
  ];
  const [prog, heading, sub] = titles[state.setupStep] || titles[0];

  let html = `
    <div>
      <div class="setup-progress mono">${escapeHtml(prog)}</div>
      <h2 class="setup-title">${escapeHtml(heading)}</h2>
      <p class="setup-sub">${escapeHtml(sub)}</p>
    </div>
    <div class="setup-options">
  `;

  choices.forEach((c, idx) => {
    html += `
      <button type="button" class="setup-choice ${idx === state.setupFocusIndex ? 'focused-row' : ''}" data-sidx="${idx}">
        <div>
          <div style="font-weight: 600; font-size: 0.94rem;">${escapeHtml(c.title)}</div>
          <div style="font-size: 0.78rem; color: var(--ink-muted); margin-top: 0.15rem;">${escapeHtml(c.sub)}</div>
        </div>
        ${c.badge ? `<span class="setup-badge ${c.badgeOk ? 'ok' : ''}">${escapeHtml(c.badge)}</span>` : ''}
      </button>
    `;
  });

  html += `</div><div class="setup-footer">`;
  if (state.setupStep > 0) {
    html += `<button type="button" class="btn-secondary" style="height: 2.4rem; font-size: 0.82rem;" id="btnSetupPrev"><span class="pad-glyph" data-pad-btn="cancel"></span>Retour</button>`;
  } else if (state.globalProfile.setup_completed) {
    html += `<button type="button" class="btn-secondary" style="height: 2.4rem; font-size: 0.82rem;" id="btnSetupClose"><span class="pad-glyph" data-pad-btn="cancel"></span>Fermer</button>`;
  }
  if (state.setupStep === 1) {
    html += `<button type="button" class="btn-secondary" style="height: 2.4rem; font-size: 0.82rem;" id="btnSetupRefreshDisplays"><span class="pad-glyph" data-pad-btn="north"></span>Actualiser les écrans</button>`;
  }
  html += `${padHintsHtml([['confirm', 'Valider']])}</div>`;

  body.innerHTML = html;
  refreshGlyphs();

  body.querySelectorAll('.setup-choice').forEach((btn) => {
    btn.onclick = async () => {
      const idx = Number(btn.getAttribute('data-sidx'));
      state.setupFocusIndex = idx;
      await choices[idx].apply();
      if (state.setupOpen) renderSetupWizard();
    };
  });

  const prevBtn = document.getElementById('btnSetupPrev');
  if (prevBtn) {
    prevBtn.onclick = () => {
      state.setupStep = Math.max(0, state.setupStep - 1);
      state.setupFocusIndex = 0;
      renderSetupWizard();
    };
  }

  const closeBtn = document.getElementById('btnSetupClose');
  if (closeBtn) {
    closeBtn.onclick = closeSetupWizard;
  }

  const refBtn = document.getElementById('btnSetupRefreshDisplays');
  if (refBtn) {
    refBtn.onclick = async () => {
      await refreshHardware();
      showToast('Écrans et sorties audio actualisés.');
    };
  }
}
