/* Assistant du premier démarrage */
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
import { renderStage } from './home.js';
import { hasTauri, state } from './state.js';
import { toggleTvModeHardware } from './tv.js';

export function openSetupWizard() {
  state.setupOpen = true;
  state.setupStep = 0;
  state.setupFocusIndex = 0;
  renderSetupWizard();
  document.getElementById('setupModal').classList.add('open');
  refreshHardware();
}

function closeSetupWizard() {
  state.setupOpen = false;
  document.getElementById('setupModal').classList.remove('open');
}

export function getSetupStepChoices() {
  const gp = state.globalProfile;
  if (state.setupStep === 0) {
    const displays = state.hardware.displays.map((d) => ({
      title: d.label,
      sub: `${d.current_width}×${d.current_height} · ${d.current_hz} Hz`,
      badge: d.is_active ? (d.is_primary ? 'Principal' : 'Actif') : 'Déconnecté / Virtuel',
      badgeOk: !d.is_active,
      apply: () => {
        gp.desktop_only = false;
        gp.target_display = d.id;
        gp.target_display_name = d.name;
        state.setupStep = 1;
        state.setupFocusIndex = 0;
      }
    }));
    displays.push({
      title: 'Pas de télé — utiliser uniquement sur le Bureau',
      sub: 'Lance vos jeux sur votre écran PC sans jamais basculer d’écran. Modifiable plus tard dans Réglages.',
      badge: 'Bureau seul',
      badgeOk: true,
      apply: async () => {
        gp.desktop_only = true;
        gp.desktop_launch_mode = 'desktop';
        gp.setup_completed = true;
        if (hasTauri) {
          await invokeBackend('save_global_profile', { profile: gp }).catch(() => {});
        }
        closeSetupWizard();
        renderStage();
        showToast('Mode Bureau seul activé. Modifiable dans Réglages.');
      }
    });
    return displays;
  }
  if (state.setupStep === 1) {
    return availableResolutions().map((r) => ({
      title: formatRes(r),
      sub: r === '3840x2160' ? '4K Ultra HD' : r === '2560x1440' ? 'QHD 1440p' : r === '1920x1080' ? 'Full HD 1080p' : 'Laisser la résolution par défaut',
      badge: gp.resolution === r ? 'Sélectionné' : '',
      badgeOk: gp.resolution === r,
      apply: () => {
        gp.resolution = r;
        state.setupStep = 2;
        state.setupFocusIndex = 0;
      }
    }));
  }
  if (state.setupStep === 2) {
    return availableRefreshRates().map((hz) => ({
      title: hz === 0 ? 'Fréquence native de la télé' : `${hz} Hz`,
      sub: hz >= 120 ? 'Très fluide (HDMI 2.1 / Écran rapide)' : hz === 60 ? 'Standard téléviseur' : 'Fréquence supportée',
      badge: gp.refresh_hz === hz ? 'Sélectionné' : '',
      badgeOk: gp.refresh_hz === hz,
      apply: () => {
        gp.refresh_hz = hz;
        state.setupStep = 3;
        state.setupFocusIndex = 0;
      }
    }));
  }
  if (state.setupStep === 3) {
    return [
      {
        title: 'Oui — Activer le HDR',
        sub: 'Active automatiquement HDR10 sur la télé et le recoupe au retour bureau',
        badge: 'Recommandé OLED',
        badgeOk: true,
        apply: () => {
          gp.hdr_mode = 'on';
          state.setupStep = 4;
          state.setupFocusIndex = 0;
        }
      },
      {
        title: 'Non — Rester en SDR',
        sub: 'Force le mode SDR standard sur la télé',
        badge: '',
        badgeOk: false,
        apply: () => {
          gp.hdr_mode = 'off';
          state.setupStep = 4;
          state.setupFocusIndex = 0;
        }
      },
      {
        title: 'Ne pas modifier',
        sub: 'Garde le réglage HDR actuel de Windows',
        badge: '',
        badgeOk: false,
        apply: () => {
          gp.hdr_mode = 'keep';
          state.setupStep = 4;
          state.setupFocusIndex = 0;
        }
      }
    ];
  }
  if (state.setupStep === 4) {
    const audioChoices = state.hardware.audio_outputs.map((a) => ({
      title: a.name,
      sub: a.is_default ? 'Sortie Windows actuelle par défaut' : 'Sortie audio détectée sur ce PC',
      badge: gp.audio_device_id === a.id ? 'Sélectionné' : (a.is_default ? 'Actuel' : ''),
      badgeOk: gp.audio_device_id === a.id,
      apply: () => {
        gp.audio_device_id = a.id;
        state.setupStep = 5;
        state.setupFocusIndex = 0;
      }
    }));
    audioChoices.unshift({
      title: 'Son de la télé (automatique)',
      sub: 'Vesper trouve la sortie de votre télé dès qu’elle s’allume, même si elle est éteinte maintenant',
      badge: gp.audio_device_id === 'tv_auto' ? 'Sélectionné' : 'Recommandé',
      badgeOk: true,
      apply: () => {
        gp.audio_device_id = 'tv_auto';
        state.setupStep = 5;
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
        state.setupStep = 5;
        state.setupFocusIndex = 0;
      }
    });
    return audioChoices;
  }
  return [
    {
      title: 'Passer sur la Télé maintenant',
      sub: 'Enregistre ces choix et bascule immédiatement l’affichage sur votre Télé',
      badge: '1 clic',
      badgeOk: true,
      apply: async () => {
        gp.setup_completed = true;
        if (hasTauri) {
          await invokeBackend('save_global_profile', { profile: gp }).catch(() => {});
        }
        closeSetupWizard();
        renderStage();
        await toggleTvModeHardware();
      }
    },
    {
      title: 'Enregistrer et rester sur cet écran',
      sub: 'Vous n’aurez plus besoin d’ouvrir les réglages : cliquez sur « Passer sur la Télé » quand vous voudrez',
      badge: '',
      badgeOk: false,
      apply: async () => {
        gp.setup_completed = true;
        if (hasTauri) {
          await invokeBackend('save_global_profile', { profile: gp }).catch(() => {});
        }
        closeSetupWizard();
        renderStage();
        showToast('Télé configurée. Tout se modifie dans Réglages.');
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

  const titles = [
    ['Étape 1 sur 5', 'Quel est l’écran de votre Télé ?', 'Tous vos écrans Windows apparaissent ici, y compris les écrans virtuels ou actuellement déconnectés.'],
    ['Étape 2 sur 5', 'Quelle résolution sur la Télé ?', 'Sera appliquée automatiquement à chaque passage Bureau → Télé.'],
    ['Étape 3 sur 5', 'Quelle fréquence (Hz) ?', 'Choisissez le taux de rafraîchissement souhaité sur votre Télé.'],
    ['Étape 4 sur 5', 'Activer le HDR sur la Télé ?', 'Vous pourrez toujours ajuster ce choix jeu par jeu plus tard si besoin.'],
    ['Étape 5 sur 5', 'Quelle sortie audio pour la Télé ?', 'Vesper basculera automatiquement le son sur cette sortie puis remettra votre casque/enceintes au retour bureau.'],
    ['Configuration terminée', 'Votre passage Bureau → Télé est prêt', `${(findDisplay(state.globalProfile.target_display) || {}).label || 'Télé'} · ${formatRes(state.globalProfile.resolution)} · ${formatHz(state.globalProfile.refresh_hz)} · ${formatHdr(state.globalProfile.hdr_mode)} · ${findAudioName(state.globalProfile.audio_device_id)}`]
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
  } else {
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

  const refBtn = document.getElementById('btnSetupRefreshDisplays');
  if (refBtn) {
    refBtn.onclick = async () => {
      await refreshHardware();
      showToast('Écrans et sorties audio actualisés.');
    };
  }
}
