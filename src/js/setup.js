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
import { applyHandheldMode, refreshBrightness, refreshSystemBattery } from './handheld.js';
import { renderStage } from './home.js';
import { t } from './i18n.js';
import { hasTauri, state } from './state.js';
import { startTour } from './tour.js';
import { toggleTvModeHardware } from './tv.js';

/* Le départ : Vesper trouve la télé, bascule dessus et demande seulement si l'image et le son arrivent.
   « Régler moi-même » mène aux étapes détaillées */

export function openSetupWizard() {
  Object.assign(state, { setupOpen: true, setupStep: 'tv', setupFocusIndex: 0, setupTrail: [], setupTv: null });
  renderSetupWizard();
  document.getElementById('setupModal').classList.add('open');
  refreshHardware();
}

function goTo(step) {
  state.setupTrail.push(state.setupStep);
  state.setupStep = step;
  state.setupFocusIndex = 0;
}

function goBack() {
  if (state.setupTrail.length) {
    state.setupStep = state.setupTrail.pop();
    state.setupFocusIndex = 0;
    renderSetupWizard();
  } else if (state.globalProfile.setup_completed) {
    closeSetupWizard();
  }
}

/** Manette et clavier */
export function setupAction(action) {
  const choices = getSetupStepChoices();
  const step = { down: 1, right: 1, up: -1, left: -1 }[action];
  if (step && choices.length) {
    state.setupFocusIndex = (state.setupFocusIndex + step + choices.length) % choices.length;
    renderSetupWizard();
  } else if (action === 'confirm') choose(choices[state.setupFocusIndex]);
  else if (action === 'north' && state.setupStep === 'display') lookForDisplays();
  else if (action === 'cancel') goBack();
}

async function choose(choice) {
  if (!choice || state.busyMessage) return;
  await choice.apply();
  if (state.setupOpen) renderSetupWizard();
}

async function lookForDisplays() {
  await refreshHardware();
  showToast(t('setup.refresh_toast'), false, { kind: 'tv' });
}

/* Trouver la télé */

/** Une télé se reconnaît à son nom, à sa 4K, et au fait que Windows ne la prend pas pour écran principal */
function likelyTv(displays) {
  const score = (d) =>
    (/\b(tv|bravia|oled|qled|viera|hisense|tcl|philips)\b/i.test(`${d.name} ${d.label}`) ? 4 : 0) +
    (d.is_primary ? 0 : 2) +
    ((d.resolutions || []).includes('3840x2160') ? 1 : 0);
  return displays.reduce((best, d) => (!best || score(d) > score(best) ? d : best), null);
}

function proposedTv() {
  const { displays } = state.hardware;
  return (
    displays.find((d) => d.id === state.setupTv) ||
    displays.find((d) => state.globalProfile.setup_completed && d.id === state.globalProfile.target_display) ||
    likelyTv(displays)
  );
}

const nextIn = (list, item) => list[(list.indexOf(item) + 1) % list.length];

/** La bonne télé : image, fréquence et son s'accordent à elle, puis Vesper y passe pour de vrai */
async function useTv(tv) {
  const gp = state.globalProfile;
  const isAnother = gp.target_display !== tv.id;
  Object.assign(gp, { desktop_only: false, handheld_mode: false, target_display: tv.id, target_display_name: tv.name });
  // Assistant refait plus tard : ce qui a été réglé à la main reste
  if (!gp.setup_completed) Object.assign(gp, { resolution: 'native', refresh_hz: 0, hdr_mode: 'keep', audio_device_id: 'tv_auto' });
  if (hasTauri) {
    try {
      await invokeBackend('save_global_profile', { profile: gp });
    } catch (err) {
      showToast(String(err), true);
      return;
    }
  }
  // Déjà sur une télé, mais pas celle-ci : repasser par le Bureau
  if (isAnother && state.tvStatus.tv_mode_active) await toggleTvModeHardware();
  // Un seul écran : c'est déjà lui
  if (state.hardware.displays.length > 1 && !state.tvStatus.tv_mode_active) {
    await toggleTvModeHardware();
    if (!state.tvStatus.tv_mode_active) return;
    state.setupOnTv = true;
  }
  goTo('sound');
  if (!state.tvCheck) playTest();
}

/** L'image est gardée, ou le son vient de passer sur la télé : c'est le moment de l'écouter. Faux hors de l'assistant */
export function setupHeard() {
  if (!state.setupOpen || state.setupStep !== 'sound') return false;
  refreshHardware();
  if (!state.tvCheck) playTest();
  return true;
}

/** « Voyez-vous bien cette image ? » : sans réponse, le Bureau est revenu. On repose la première question */
export function setupScreenChanged() {
  if (!state.setupOpen || state.setupStep !== 'sound' || !state.setupOnTv || state.tvStatus.tv_mode_active) return;
  state.setupOnTv = false;
  goBack();
}

/* Le son */

const playTest = () => window.VesperSounds.play('boot');

const pluggedOutputs = () => state.hardware.audio_outputs.filter((o) => !o.is_unplugged);

function currentOutput() {
  const outputs = pluggedOutputs();
  return outputs.find((o) => o.id === state.globalProfile.audio_device_id) || outputs.find((o) => o.is_default) || null;
}

async function tryNextOutput() {
  const next = nextIn(pluggedOutputs(), currentOutput());
  try {
    await invokeBackend('sound_select_output', { id: next.id });
    state.globalProfile.audio_device_id = next.id;
  } catch (err) {
    showToast(String(err), true);
    return;
  }
  playTest();
}

/** Les deux seules questions. Aucun chiffre à lire */
function guidedChoices() {
  if (state.setupStep === 'tv') {
    const tv = proposedTv();
    const { displays } = state.hardware;
    return [
      ...(tv ? [{ title: t('common.yes'), apply: () => useTv(tv) }] : []),
      ...(displays.length > 1
        ? [
            {
              title: t('setup.tv.other'),
              apply: () => {
                state.setupTv = nextIn(displays, tv).id;
                state.setupFocusIndex = 0;
              }
            }
          ]
        : []),
      { title: t('setup.tv.none'), apply: () => goTo('mode') },
      { title: t('setup.manual'), apply: () => goTo('display') }
    ];
  }
  return [
    { title: t('common.yes'), apply: () => finishSetup() },
    ...(pluggedOutputs().length > 1 ? [{ title: t('setup.sound.other'), apply: tryNextOutput }] : []),
    { title: t('setup.sound.again'), apply: playTest }
  ];
}

const isGuided = () => ['tv', 'sound'].includes(state.setupStep);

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
  if (isGuided()) return guidedChoices();
  const gp = state.globalProfile;
  // Sans télé : console portable ou bureau
  if (state.setupStep === 'mode') {
    return [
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

  // Choix de l’écran Télé
  if (state.setupStep === 'display') {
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
        goTo('resolution');
      }
    }));
    return displays;
  }

  // Résolution
  if (state.setupStep === 'resolution') {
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
        goTo('hz');
      }
    }));
  }

  // Fréquence (Hz)
  if (state.setupStep === 'hz') {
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
        goTo('hdr');
      }
    }));
  }

  // HDR
  if (state.setupStep === 'hdr') {
    return [
      {
        title: t('setup.hdr.keep_title'),
        sub: t('setup.hdr.keep_sub'),
        badge: gp.hdr_mode === 'keep' ? t('setup.badge.selected') : t('setup.badge.safe'),
        badgeOk: true,
        apply: () => {
          gp.hdr_mode = 'keep';
          goTo('audio');
        }
      },
      {
        title: t('setup.hdr.on_title'),
        sub: t('setup.hdr.on_sub'),
        badge: gp.hdr_mode === 'on' ? t('setup.badge.selected') : t('setup.hdr.on_badge'),
        badgeOk: gp.hdr_mode === 'on',
        apply: () => {
          gp.hdr_mode = 'on';
          goTo('audio');
        }
      },
      {
        title: t('setup.hdr.off_title'),
        sub: t('setup.hdr.off_sub'),
        badge: gp.hdr_mode === 'off' ? t('setup.badge.selected') : '',
        badgeOk: gp.hdr_mode === 'off',
        apply: () => {
          gp.hdr_mode = 'off';
          goTo('audio');
        }
      }
    ];
  }

  // Audio
  if (state.setupStep === 'audio') {
    const audioChoices = state.hardware.audio_outputs.map((a) => ({
      title: a.name,
      sub: a.is_default ? t('setup.audio.default_sub') : t('setup.audio.detected_sub'),
      badge: gp.audio_device_id === a.id ? t('setup.badge.selected') : a.is_default ? t('setup.audio.current_badge') : '',
      badgeOk: gp.audio_device_id === a.id,
      apply: () => {
        gp.audio_device_id = a.id;
        goTo('done');
      }
    }));
    audioChoices.unshift({
      title: t('setup.audio.auto_title'),
      sub: t('setup.audio.auto_sub'),
      badge: gp.audio_device_id === 'tv_auto' ? t('setup.badge.selected') : t('setup.badge.recommended'),
      badgeOk: true,
      apply: () => {
        gp.audio_device_id = 'tv_auto';
        goTo('done');
      }
    });
    audioChoices.push({
      title: t('setup.audio.keep_title'),
      sub: t('setup.audio.keep_sub'),
      badge: gp.audio_device_id === 'keep' ? t('setup.badge.selected') : '',
      badgeOk: gp.audio_device_id === 'keep',
      apply: () => {
        gp.audio_device_id = 'keep';
        goTo('done');
      }
    });
    return audioChoices;
  }

  // Prêt (action par défaut sûre : enregistrer et lancer la visite guidée)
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

const TV_ICON =
  '<svg viewBox="0 0 64 48" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="3" width="58" height="35" rx="3"/><path d="M22 45h20"/></svg>';
const SOUND_ICON =
  '<svg viewBox="0 0 64 48" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M14 18v12h8l11 9V9L22 18z"/><path class="setup-wave" d="M40 17a10 10 0 0 1 0 14"/><path class="setup-wave" d="M46 11a18 18 0 0 1 0 26"/></svg>';

function guidedHtml(choices) {
  const onTv = state.setupStep === 'tv';
  const games = state.games.length;
  const shown = onTv ? proposedTv() : currentOutput();
  return `
    <p class="setup-progress">${escapeHtml(
      games && onTv ? t(games > 1 ? 'setup.found_many' : 'setup.found_one', { count: games }) : t('setup.step0.prog')
    )}</p>
    <h1>${escapeHtml(t(!onTv ? 'setup.sound.heading' : shown ? 'setup.tv.heading' : 'setup.tv.missing'))}</h1>
    <div class="setup-picture ${onTv ? '' : 'is-sound'}">${onTv ? TV_ICON : SOUND_ICON}${
      shown ? `<strong>${escapeHtml(onTv ? shown.label : shown.name)}</strong>` : ''
    }</div>
    <p class="setup-sub">${escapeHtml(t(onTv ? 'setup.tv.sub' : 'setup.sound.sub'))}</p>
    <div class="setup-actions">${choices
      .map(
        ({ title }, idx) =>
          `<button type="button" class="${idx ? 'btn-secondary' : 'btn-play'} ${idx === state.setupFocusIndex ? 'focused-row' : ''}" data-sidx="${idx}">${escapeHtml(title)}</button>`
      )
      .join('')}</div>`;
}

const HEADINGS = { mode: 'step0', display: 'step1', resolution: 'step2', hz: 'step3', hdr: 'step4', audio: 'step5', done: 'step6' };

function detailedHtml(choices) {
  const gp = state.globalProfile;
  const step = HEADINGS[state.setupStep];
  const sub =
    state.setupStep === 'mode'
      ? t('setup.welcome.sub_empty')
      : state.setupStep === 'done'
        ? [
            (findDisplay(gp.target_display) || {}).label || t('settings.cat.tv'),
            formatRes(gp.resolution),
            formatHz(gp.refresh_hz),
            formatHdr(gp.hdr_mode),
            findAudioName(gp.audio_device_id)
          ].join(' · ')
        : t(`setup.${step}.sub`);
  return `
    <p class="setup-progress">${escapeHtml(t(`setup.${step}.prog`))}</p>
    <h1>${escapeHtml(t(`setup.${step}.heading`))}</h1>
    <p class="setup-sub">${escapeHtml(sub)}</p>
    <div class="setup-options">${choices
      .map(
        (c, idx) => `<button type="button" class="pick-option ${idx === state.setupFocusIndex ? 'focused-row' : ''}" data-sidx="${idx}">
          <span class="set-label">${escapeHtml(c.title)}${c.sub ? `<small>${escapeHtml(c.sub)}</small>` : ''}</span>
          ${c.badge ? `<span class="setup-badge ${c.badgeOk ? 'ok' : ''}">${escapeHtml(c.badge)}</span>` : ''}
        </button>`
      )
      .join('')}</div>`;
}

export function renderSetupWizard() {
  const body = document.getElementById('setupBody');
  const choices = getSetupStepChoices();
  state.setupFocusIndex = Math.max(0, Math.min(choices.length - 1, state.setupFocusIndex));
  const canLeave = state.setupTrail.length || state.globalProfile.setup_completed;
  const scrollTop = body.querySelector('.setup-options')?.scrollTop || 0;
  body.innerHTML = `${isGuided() ? guidedHtml(choices) : detailedHtml(choices)}
    <footer class="setup-footer">
      ${state.setupStep === 'display' ? `<button type="button" id="btnSetupRefreshDisplays"><span class="pad-glyph" data-pad-btn="north"></span>${escapeHtml(t('setup.refresh_displays'))}</button>` : ''}
      ${padHintsHtml([['confirm', t('settings.choose')]])}
      ${canLeave ? `<button type="button" id="btnSetupBack"><span class="pad-glyph" data-pad-btn="cancel"></span>${escapeHtml(t(state.setupTrail.length ? 'settings.back' : 'common.close'))}</button>` : ''}
    </footer>`;
  refreshGlyphs();
  const list = body.querySelector('.setup-options');
  if (list) list.scrollTop = scrollTop;
  const focused = body.querySelector('.focused-row');
  if (list && focused) focused.scrollIntoView({ block: 'nearest' });

  body.querySelectorAll('[data-sidx]').forEach((btn) => {
    btn.onclick = () => {
      state.setupFocusIndex = Number(btn.getAttribute('data-sidx'));
      choose(choices[state.setupFocusIndex]);
    };
  });
  const on = (id, run) => {
    const btn = document.getElementById(id);
    if (btn) btn.onclick = run;
  };
  on('btnSetupBack', goBack);
  on('btnSetupRefreshDisplays', lookForDisplays);
}
