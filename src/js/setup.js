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
import { t } from './i18n.js';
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
        title: t('setup.mode.tv_title'),
        sub: t('setup.mode.tv_sub'),
        badge: t('setup.mode.tv_badge'),
        badgeOk: true,
        apply: () => {
          gp.desktop_only = false;
          gp.handheld_mode = false;
          state.setupStep = 1;
          state.setupFocusIndex = 0;
        }
      },
      {
        title: t('setup.mode.handheld_title'),
        sub: t('setup.mode.handheld_sub'),
        badge: t('setup.mode.handheld_badge'),
        badgeOk: true,
        apply: async () => {
          gp.desktop_only = false;
          gp.handheld_mode = true;
          gp.desktop_launch_mode = 'desktop';
          await finishSetup({
            toast: t('setup.mode.handheld_toast')
          });
        }
      },
      {
        title: t('setup.mode.desktop_title'),
        sub: t('setup.mode.desktop_sub'),
        badge: t('setup.mode.desktop_badge'),
        badgeOk: false,
        apply: async () => {
          gp.desktop_only = true;
          gp.handheld_mode = false;
          gp.desktop_launch_mode = 'desktop';
          await finishSetup({
            toast: t('setup.mode.desktop_toast')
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
      badge: d.is_active ? (d.is_primary ? t('setup.display.primary') : t('setup.display.active')) : t('setup.display.standby'),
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
          ? t('setup.res.native_sub')
          : r === '3840x2160'
            ? t('setup.res.4k_sub')
            : r === '2560x1440'
              ? t('setup.res.qhd_sub')
              : t('setup.res.fhd_sub'),
      badge: gp.resolution === r ? t('setup.badge.selected') : r === 'native' ? t('setup.badge.safe') : '',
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
      title: hz === 0 ? t('setup.hz.native_title') : `${hz} Hz`,
      sub:
        hz === 0
          ? t('setup.hz.native_sub')
          : hz >= 120
            ? t('setup.hz.fast_sub')
            : hz === 60
              ? t('setup.hz.standard_sub')
              : t('setup.hz.supported_sub'),
      badge: gp.refresh_hz === hz ? t('setup.badge.selected') : '',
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
        title: t('setup.hdr.keep_title'),
        sub: t('setup.hdr.keep_sub'),
        badge: gp.hdr_mode === 'keep' ? t('setup.badge.selected') : t('setup.badge.safe'),
        badgeOk: true,
        apply: () => {
          gp.hdr_mode = 'keep';
          state.setupStep = 5;
          state.setupFocusIndex = 0;
        }
      },
      {
        title: t('setup.hdr.on_title'),
        sub: t('setup.hdr.on_sub'),
        badge: gp.hdr_mode === 'on' ? t('setup.badge.selected') : t('setup.hdr.on_badge'),
        badgeOk: gp.hdr_mode === 'on',
        apply: () => {
          gp.hdr_mode = 'on';
          state.setupStep = 5;
          state.setupFocusIndex = 0;
        }
      },
      {
        title: t('setup.hdr.off_title'),
        sub: t('setup.hdr.off_sub'),
        badge: gp.hdr_mode === 'off' ? t('setup.badge.selected') : '',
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
      sub: a.is_default ? t('setup.audio.default_sub') : t('setup.audio.detected_sub'),
      badge: gp.audio_device_id === a.id ? t('setup.badge.selected') : a.is_default ? t('setup.audio.current_badge') : '',
      badgeOk: gp.audio_device_id === a.id,
      apply: () => {
        gp.audio_device_id = a.id;
        state.setupStep = 6;
        state.setupFocusIndex = 0;
      }
    }));
    audioChoices.unshift({
      title: t('setup.audio.auto_title'),
      sub: t('setup.audio.auto_sub'),
      badge: gp.audio_device_id === 'tv_auto' ? t('setup.badge.selected') : t('setup.badge.recommended'),
      badgeOk: true,
      apply: () => {
        gp.audio_device_id = 'tv_auto';
        state.setupStep = 6;
        state.setupFocusIndex = 0;
      }
    });
    audioChoices.push({
      title: t('setup.audio.keep_title'),
      sub: t('setup.audio.keep_sub'),
      badge: gp.audio_device_id === 'keep' ? t('setup.badge.selected') : '',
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
      title: t('setup.done.discover_title'),
      sub: t('setup.done.discover_sub'),
      badge: t('setup.badge.recommended'),
      badgeOk: true,
      apply: async () => {
        await finishSetup({
          toast: t('setup.done.discover_toast')
        });
      }
    },
    {
      title: t('setup.done.switch_title'),
      sub: t('setup.done.switch_sub'),
      badge: t('setup.done.switch_badge'),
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
    ? gameCount > 1
      ? t('setup.welcome.sub_games_plural', { count: gameCount })
      : t('setup.welcome.sub_games_one', { count: gameCount })
    : t('setup.welcome.sub_empty');

  const titles = [
    [t('setup.step0.prog'), t('setup.step0.heading'), welcomeSub],
    [t('setup.step1.prog'), t('setup.step1.heading'), t('setup.step1.sub')],
    [t('setup.step2.prog'), t('setup.step2.heading'), t('setup.step2.sub')],
    [t('setup.step3.prog'), t('setup.step3.heading'), t('setup.step3.sub')],
    [t('setup.step4.prog'), t('setup.step4.heading'), t('setup.step4.sub')],
    [t('setup.step5.prog'), t('setup.step5.heading'), t('setup.step5.sub')],
    [
      t('setup.step6.prog'),
      t('setup.step6.heading'),
      `${(findDisplay(state.globalProfile.target_display) || {}).label || t('settings.cat.tv')} · ${formatRes(state.globalProfile.resolution)} · ${formatHz(state.globalProfile.refresh_hz)} · ${formatHdr(state.globalProfile.hdr_mode)} · ${findAudioName(state.globalProfile.audio_device_id)}`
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
    html += `<button type="button" class="btn-secondary" style="height: 2.4rem; font-size: 0.82rem;" id="btnSetupPrev"><span class="pad-glyph" data-pad-btn="cancel"></span>${escapeHtml(t('settings.back'))}</button>`;
  } else if (state.globalProfile.setup_completed) {
    html += `<button type="button" class="btn-secondary" style="height: 2.4rem; font-size: 0.82rem;" id="btnSetupClose"><span class="pad-glyph" data-pad-btn="cancel"></span>${escapeHtml(t('common.close'))}</button>`;
  }
  if (state.setupStep === 1) {
    html += `<button type="button" class="btn-secondary" style="height: 2.4rem; font-size: 0.82rem;" id="btnSetupRefreshDisplays"><span class="pad-glyph" data-pad-btn="north"></span>${escapeHtml(t('setup.refresh_displays'))}</button>`;
  }
  html += `${padHintsHtml([['confirm', t('setup.validate')]])}</div>`;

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
      showToast(t('setup.refresh_toast'));
    };
  }
}
