/* Assistant du premier démarrage */
import { ambienceVolumeHtml, nudgeAmbienceVolume } from './ambience-volume.js';
import { invokeBackend } from './backend.js';
import { gestureText } from './clip-gesture.js';
import { padFamily, padHintsHtml } from './controller-help.js';
import {
  availableRefreshRates,
  availableResolutions,
  findAudioName,
  findDisplay,
  refreshHardware
} from './displays.js';
import { refreshGlyphs, showToast } from './feedback.js';
import { capitalize, escapeHtml, formatHdr, formatHz, formatRes } from './format.js';
import { applyHandheldMode, refreshBrightness, refreshSystemBattery, usageMode } from './handheld.js';
import { renderStage } from './home.js';
import { openGesture } from './gesture-recorder.js';
import { t, tCount } from './i18n.js';
import { loopStep } from './navigation.js';
import { canOpenOnTv, loadSignIn, openSignIn, powerOnMode, setPowerOnMode } from './power-on.js';
import { prefersReducedMotion, prefs } from './prefs.js';
import { artworkChoices, artworkQuestion, needsArtworkKey } from './setup-artwork.js';
import { comfortChoices, comfortQuestion, isComfortStep, nudgeComfort } from './setup-comfort.js';
import { awaitPad, isPadStep, needsPad, padChoices, padQuestion } from './setup-pad.js';
import { hasTauri, state } from './state.js';
import { areVesperSoundsMuted } from './theme.js';
import { startTour } from './tour.js';
import { toggleTvModeHardware } from './tv.js';
import type { SetupChoice, SetupQuestion, UsageMode } from './types.js';
import type { DisplayInfo, Step } from './backend-types.js';

/* Le départ : Vesper demande sur quoi l'on joue, attend la manette si aucune n'est là, puis, pour la télé, la trouve, demande avant d'y passer, puis si l'image et le son arrivent,
   laisse régler les bords de l'image, la taille du texte, la musique d'ambiance et les gestes d'un clip ou d'une capture, invite à créer une clé SteamGridDB, puis propose de s'ouvrir à l'allumage du PC. « Régler moi-même » mène aux étapes détaillées */

let lastSetupStep: string | null = null;
let setupDirection = 0;

/** L'ordre de la première question */
const USAGES: UsageMode[] = ['desktop', 'handheld', 'tv'];

const usageOf = ({ desktop_only, handheld_mode, desktop_launch_mode } = state.globalProfile) => ({ desktop_only, handheld_mode, desktop_launch_mode });
/** Le mode enregistré : revenir à la première question le remet */
let savedUsage = usageOf();

export function openSetupWizard(step = 'mode') {
  savedUsage = usageOf();
  awaitPad();
  lastSetupStep = step;
  setupDirection = 0;
  Object.assign(state, { setupOpen: true, setupStep: step, setupFocusIndex: 0, setupTrail: [], setupTv: null, setupToast: null });
  if (step === 'mode') focusUsage();
  if (step === 'signin') focusLast();
  renderSetupWizard();
  document.getElementById('setupModal')!.classList.add('open');
  refreshHardware();
  loadSignIn();
}

export function goTo(step: string) {
  state.setupTrail.push(state.setupStep);
  state.setupStep = step;
  state.setupFocusIndex = 0;
  setupDirection = 1;
}

function goBack() {
  if (state.setupTrail.length) {
    state.setupStep = state.setupTrail.pop()!;
    state.setupFocusIndex = 0;
    setupDirection = -1;
    if (state.setupStep === 'mode') {
      focusUsage();
      Object.assign(state.globalProfile, savedUsage);
    }
    renderSetupWizard();
  } else if (state.globalProfile.setup_completed) {
    closeSetupWizard();
  }
}

/** Manette et clavier */
export function setupAction(action: string) {
  if (state.setupStep === 'music' && nudgeAmbienceVolume(action)) return;
  if (nudgeComfort(action)) return;
  const choices = getSetupStepChoices();
  const step = { down: 1, right: 1, up: -1, left: -1 }[action];
  if (step && choices.length) {
    state.setupFocusIndex = loopStep(state.setupFocusIndex, step, choices.length);
    renderSetupWizard();
  } else if (action === 'confirm') choose(choices[state.setupFocusIndex]);
  else if (action === 'north' && state.setupStep === 'display') lookForDisplays();
  else if (action === 'cancel') goBack();
}

async function choose(choice: SetupChoice | undefined) {
  if (!choice || state.busyMessage) return;
  await choice.apply();
  if (state.setupOpen) renderSetupWizard();
}

async function lookForDisplays() {
  await refreshHardware();
  showToast(t('setup.refresh_toast'), false, { kind: 'tv' });
}

/* Sur quoi joue-t-on ? */

function focusUsage() {
  state.setupFocusIndex = USAGES.indexOf(usageMode());
}

function chooseUsage(mode: UsageMode) {
  const gp = state.globalProfile;
  // Sans télé, les jeux se lancent toujours ici. En y revenant, Vesper redemande
  const launchMode = mode !== 'tv' ? 'desktop' : usageMode() === 'tv' ? gp.desktop_launch_mode : 'ask';
  Object.assign(gp, { desktop_only: mode === 'desktop', handheld_mode: mode === 'handheld', desktop_launch_mode: launchMode });
  // Une console portable a déjà sa manette
  if (mode !== 'handheld' && needsPad()) goTo('pad');
  else startUsage();
}

/** La suite de la réponse, une fois la manette là */
export function startUsage() {
  const mode = usageMode();
  if (mode === 'tv') goTo('tv');
  else askComfort(t(`setup.mode.${mode}_toast`));
}

/* Trouver la télé */

/** Une télé se reconnaît à son nom, à sa 4K, et au fait que Windows ne la prend pas pour écran principal */
function likelyTv(displays: DisplayInfo[]) {
  const score = (d: DisplayInfo) =>
    (/\b(tv|bravia|oled|qled|viera|hisense|tcl|philips)\b/i.test(`${d.name} ${d.label}`) ? 4 : 0) +
    (d.is_primary ? 0 : 2) +
    ((d.resolutions || []).includes('3840x2160') ? 1 : 0);
  return displays.reduce<DisplayInfo | null>((best, d) => (!best || score(d) > score(best) ? d : best), null);
}

function proposedTv() {
  const { displays } = state.hardware;
  return (
    displays.find((d) => d.id === state.setupTv) ||
    displays.find((d) => state.globalProfile.setup_completed && d.id === state.globalProfile.target_display) ||
    likelyTv(displays)
  );
}

const nextIn = <T>(list: T[], item: T) => list[(list.indexOf(item) + 1) % list.length];

/** Un seul écran : c'est déjà lui. Déjà sur une télé : la question a eu sa réponse */
const wouldLeaveDesktop = () => state.hardware.displays.length > 1 && !state.tvStatus.tv_mode_active;

/** La bonne télé : image, fréquence et son s'accordent à elle. Quitter le bureau se demande d'abord */
async function useTv(tv: DisplayInfo) {
  const gp = state.globalProfile;
  const isAnother = gp.target_display !== tv.id;
  const wasOnTv = state.tvStatus.tv_mode_active;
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
  savedUsage = usageOf();
  // Double appui : le premier a déjà répondu
  if (state.setupStep !== 'tv') return;
  // Déjà sur une télé, mais pas celle-ci : repasser par le Bureau
  if (isAnother && wasOnTv) await toggleTvModeHardware();
  if (wasOnTv) await switchToTv();
  else if (wouldLeaveDesktop()) goTo('switch');
  else listen();
}

/** L'étape « switch » ne reste pas dans le chemin : image refusée ou retour, on repose la question de la télé */
async function switchToTv() {
  if (wouldLeaveDesktop()) {
    await toggleTvModeHardware();
    if (!state.tvStatus.tv_mode_active) return;
    state.setupOnTv = true;
  }
  if (state.setupStep === 'switch') state.setupStep = state.setupTrail.pop()!;
  listen();
}

function listen() {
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

// Toujours au volume d'origine : baissé dans les Réglages, il ferait croire à une sortie muette
const playTest = () => window.VesperSounds.play('boot', { volume: 1 });

const pluggedOutputs = () => state.hardware.audio_outputs.filter((o) => !o.is_unplugged);

function currentOutput() {
  const outputs = pluggedOutputs();
  return outputs.find((o) => o.id === state.globalProfile.audio_device_id) || outputs.find((o) => o.is_default) || null;
}

async function tryNextOutput() {
  const next = nextIn(pluggedOutputs(), currentOutput());
  try {
    await invokeBackend('sound_select_output', { id: next!.id });
    state.globalProfile.audio_device_id = next!.id;
  } catch (err) {
    showToast(String(err), true);
    return;
  }
  playTest();
}

/* Le confort : ce qui se voit d'abord, avant l'accueil */

/** Les bords ne se règlent que devant la télé : au Bureau, rien n'est coupé */
function askComfort(toast: string | null = null) {
  state.setupToast = toast;
  goTo(state.tvStatus.tv_mode_active ? 'edges' : 'reading');
}

const afterComfort = () => (state.setupStep === 'edges' ? goTo('reading') : askMusic(state.setupToast));

/* La musique d'ambiance */

/** Elle joue déjà derrière l'assistant : chaque cran s'entend. Éteinte, il n'y a rien à régler */
function askMusic(toast: string | null = null) {
  if (!prefs.ambience || areVesperSoundsMuted()) {
    askCapture(toast);
    return;
  }
  state.setupToast = toast;
  goTo('music');
}

/* Les gestes d'un clip et d'une capture */

function askCapture(toast: string | null = null) {
  state.setupToast = toast;
  goTo('capture');
}

/** Changer un geste enregistre les réglages : revenir à la première question part de là */
const changeGesture = (kind: 'clip' | 'image') =>
  openGesture(kind, () => {
    savedUsage = usageOf();
    if (state.setupOpen) renderSetupWizard();
  });

/* Les images des jeux */

/** Une clé déjà là : rien à demander */
function askArtwork(toast: string | null = null) {
  if (!needsArtworkKey()) {
    askPower(toast);
    return;
  }
  state.setupToast = toast;
  goTo('artwork');
}

/* L'allumage */

/** Rien ne change sans un « Oui » : au premier démarrage, c'est « Pas maintenant » qui est choisi */
function askPower(toast: string | null = null) {
  state.setupToast = toast;
  goTo('power');
  state.setupFocusIndex = ['here', 'tv'].includes(powerOnMode()) ? 0 : 1;
}

async function answerPower(yes: boolean) {
  const gp = state.globalProfile;
  const before = powerOnMode();
  const opens = ['here', 'tv'].includes(before);
  if (yes) setPowerOnMode(canOpenOnTv() ? 'tv' : 'here');
  else if (opens) setPowerOnMode('off');
  if (hasTauri && powerOnMode() !== before) {
    try {
      await invokeBackend('save_global_profile', { profile: gp });
    } catch (err) {
      setPowerOnMode(before);
      showToast(String(err), true);
      return;
    }
    savedUsage = usageOf();
  }
  await loadSignIn();
  if (yes && !state.signIn.automatic) {
    goTo('signin');
    focusLast();
  } else await afterPower();
}

function focusLast() {
  state.setupFocusIndex = getSetupStepChoices().length - 1;
}

async function afterPower() {
  if (state.setupTrail.includes('audio')) goTo('done');
  else await finishSetup({ toast: state.setupToast });
}

/** Windows garde ses propres fenêtres : Vesper les ouvre et regarde ce qui est fait */
function signInChoices(): SetupChoice[] {
  const { automatic, hello_only: helloOnly, asks_on_waking: asksOnWaking, wrong_account: wrong } = state.signIn;
  const step = (id: string, page: Step, done: boolean | null, sub = t(`setup.signin.${id}_sub`)) => ({
    title: t(`setup.signin.${id}_title`),
    sub,
    badge: done == null ? '' : t(done ? 'setup.signin.done' : 'setup.signin.todo'),
    badgeOk: Boolean(done),
    apply: () => openSignIn(page).catch((err) => showToast(String(err), true))
  });
  return [
    step('hello', 'options', automatic || !helloOnly),
    step('accounts', 'accounts', automatic, wrong == null ? undefined : t('setup.signin.accounts_wrong', { name: wrong })),
    step('wake', 'options', asksOnWaking == null ? null : !asksOnWaking),
    {
      title: t(automatic ? 'setup.signin.finish' : 'setup.later'),
      // Ouvert depuis les Réglages : il n'y a rien d'autre à demander
      apply: () => (state.setupTrail.length ? afterPower() : closeSetupWizard())
    }
  ];
}

/** Les seules questions. Aucun chiffre à lire */
function guidedChoices() {
  if (isPadStep()) return padChoices();
  if (isComfortStep()) return comfortChoices(afterComfort);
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
                state.setupTv = nextIn(displays, tv)!.id;
                state.setupFocusIndex = 0;
              }
            }
          ]
        : []),
      { title: t('setup.manual'), apply: () => goTo('display') }
    ];
  }
  if (state.setupStep === 'switch') {
    return [
      { title: t('setup.switch.yes'), apply: switchToTv },
      // Le son sort encore du bureau : rien à écouter, la suite des réglages
      { title: t('setup.switch.stay'), apply: () => askComfort(t('setup.done.discover_toast')) }
    ];
  }
  if (state.setupStep === 'music') return [{ title: t('tour.next'), apply: () => askCapture(state.setupToast) }];
  if (state.setupStep === 'capture') {
    return [
      { title: t('tour.next'), apply: () => askArtwork(state.setupToast) },
      { title: t('setup.capture.clip'), apply: () => changeGesture('clip') },
      { title: t('setup.capture.image'), apply: () => changeGesture('image') }
    ];
  }
  if (state.setupStep === 'artwork') return artworkChoices(() => askPower(state.setupToast));
  if (state.setupStep === 'power') {
    return [
      { title: t('common.yes'), apply: () => answerPower(true) },
      { title: t('setup.not_now'), apply: () => answerPower(false) }
    ];
  }
  return [
    { title: t('common.yes'), apply: () => askComfort() },
    ...(pluggedOutputs().length > 1 ? [{ title: t('setup.sound.other'), apply: tryNextOutput }] : []),
    { title: t('setup.sound.again'), apply: playTest }
  ];
}

const isGuided = () => ['pad', 'pair', 'tv', 'switch', 'sound', 'edges', 'reading', 'music', 'capture', 'artwork', 'power'].includes(state.setupStep);

export function closeSetupWizard() {
  state.setupOpen = false;
  document.getElementById('setupModal')!.classList.remove('open');
}

async function finishSetup({ switchNow = false, toast = null }: { switchNow?: boolean; toast?: string | null } = {}) {
  const gp = state.globalProfile;
  gp.setup_completed = true;
  gp.last_seen_version = state.appUpdate.current_version;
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
  if (state.setupStep === 'signin') return signInChoices();
  const gp = state.globalProfile;
  if (state.setupStep === 'mode') {
    const current = gp.setup_completed ? usageMode() : null;
    return USAGES.map((mode) => ({
      title: t(`setup.mode.${mode}_title`),
      sub: t(`setup.mode.${mode}_sub`),
      badge: mode === current ? t('setup.badge.selected') : '',
      badgeOk: true,
      apply: () => chooseUsage(mode)
    }));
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
        askComfort();
      }
    }));
    audioChoices.unshift({
      title: t('setup.audio.auto_title'),
      sub: t('setup.audio.auto_sub'),
      badge: gp.audio_device_id === 'tv_auto' ? t('setup.badge.selected') : t('setup.badge.recommended'),
      badgeOk: true,
      apply: () => {
        gp.audio_device_id = 'tv_auto';
        askComfort();
      }
    });
    audioChoices.push({
      title: t('setup.audio.keep_title'),
      sub: t('setup.audio.keep_sub'),
      badge: gp.audio_device_id === 'keep' ? t('setup.badge.selected') : '',
      badgeOk: gp.audio_device_id === 'keep',
      apply: () => {
        gp.audio_device_id = 'keep';
        askComfort();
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
const MUSIC_ICON =
  '<svg viewBox="0 0 64 48" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M25 36V11l19-4v25"/><circle cx="20" cy="36" r="5"/><circle cx="39" cy="32" r="5"/></svg>';
const CAPTURE_ICON =
  '<svg viewBox="0 0 64 48" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="6" y="10" width="38" height="28" rx="5"/><path d="m44 21 14-7v20l-14-7"/><circle cx="25" cy="24" r="6"/></svg>';
const POWER_ICON =
  '<svg viewBox="0 0 64 48" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" aria-hidden="true"><path d="M32 6v17"/><path d="M22 12a16 16 0 1 0 20 0"/></svg>';

/** Le dessin, le nom de l'appareil et la question */
function question(): SetupQuestion {
  if (isPadStep()) return padQuestion();
  if (isComfortStep()) return comfortQuestion();
  if (state.setupStep === 'tv') {
    const tv = proposedTv();
    return {
      icon: TV_ICON,
      name: tv && tv.label,
      heading: tv ? 'setup.tv.heading' : 'setup.tv.missing',
      sub: wouldLeaveDesktop() ? 'setup.tv.sub_ask' : 'setup.tv.sub'
    };
  }
  if (state.setupStep === 'switch') {
    const tv = findDisplay(state.globalProfile.target_display);
    return { icon: TV_ICON, name: tv && tv.label, heading: 'setup.switch.heading', sub: 'setup.switch.sub' };
  }
  if (state.setupStep === 'music') {
    return { icon: MUSIC_ICON, look: 'is-small', heading: 'setup.music.heading', control: ambienceVolumeHtml(), sub: 'setup.music.sub' };
  }
  if (state.setupStep === 'capture') {
    const said = (kind: 'clip' | 'image') => capitalize(gestureText(kind, state.globalProfile, padFamily()));
    return {
      icon: CAPTURE_ICON,
      look: 'is-small is-gestures',
      heading: 'setup.capture.heading',
      ways: [
        [t('gesture.clip'), said('clip')],
        [t('gesture.image'), said('image')]
      ],
      sub: state.globalProfile.clips_enabled ? 'setup.capture.sub' : 'setup.capture.sub_off'
    };
  }
  if (state.setupStep === 'artwork') return artworkQuestion();
  if (state.setupStep === 'power') {
    return { icon: POWER_ICON, look: 'is-power', heading: 'setup.power.heading', sub: canOpenOnTv() ? 'setup.power.sub_tv' : 'setup.power.sub' };
  }
  const output = currentOutput();
  return { icon: SOUND_ICON, look: 'is-sound', name: output && output.name, heading: 'setup.sound.heading', sub: 'setup.sound.sub' };
}

function guidedHtml(choices: SetupChoice[]) {
  const { icon, look = '', name, heading, ways = [], control = '', sub, vars, busy } = question();
  return `
    <p class="setup-progress">${escapeHtml(t('setup.step0.prog'))}</p>
    <h1>${escapeHtml(t(heading))}</h1>
    <div class="setup-picture ${look}">${icon}${name ? `<strong>${escapeHtml(name)}</strong>` : ''}</div>
    ${ways.length ? `<dl class="setup-ways">${ways.map(([who, how]) => `<div><dt>${escapeHtml(who)}</dt><dd>${escapeHtml(how)}</dd></div>`).join('')}</dl>` : ''}
    ${control}
    <p class="setup-sub ${busy ? 'is-busy' : ''}" aria-live="polite">${escapeHtml(t(sub, vars))}</p>
    <div class="setup-actions">${choices
      .map(
        ({ title }, idx) =>
          `<button type="button" class="${idx ? 'btn-secondary' : 'btn-play'} ${idx === state.setupFocusIndex ? 'focused-row' : ''}" data-sidx="${idx}">${escapeHtml(title)}</button>`
      )
      .join('')}</div>`;
}

const HEADINGS: Record<string, string> = { mode: 'step0', display: 'step1', resolution: 'step2', hz: 'step3', hdr: 'step4', audio: 'step5', done: 'step6', signin: 'signin' };

function detailedHtml(choices: SetupChoice[]) {
  const gp = state.globalProfile;
  const step = HEADINGS[state.setupStep];
  const games = state.games.length;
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
        : t(state.setupStep === 'signin' && state.signIn.automatic ? 'setup.signin.sub_done' : `setup.${step}.sub`);
  return `
    <p class="setup-progress">${escapeHtml(games && state.setupStep === 'mode' ? tCount(games, 'setup.found_one', 'setup.found_many') : t(`setup.${step}.prog`))}</p>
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
  const stepChanged = state.setupStep !== lastSetupStep;
  const dir = stepChanged ? setupDirection : 0;
  lastSetupStep = state.setupStep;
  setupDirection = 0;
  const canLeave = state.setupTrail.length || state.globalProfile.setup_completed;
  const scrollTop = body!.querySelector<HTMLElement>('.setup-options')?.scrollTop || 0;
  body!.innerHTML = `${isGuided() ? guidedHtml(choices) : detailedHtml(choices)}
    <footer class="setup-footer">
      ${state.setupStep === 'display' ? `<button type="button" id="btnSetupRefreshDisplays"><span class="pad-glyph" data-pad-btn="north"></span>${escapeHtml(t('setup.refresh_displays'))}</button>` : ''}
      ${padHintsHtml([...(state.setupStep === 'music' || isComfortStep() ? [['dpad', t('quick.hint.adjust')]] : []), ['confirm', t('settings.choose')]])}
      ${canLeave ? `<button type="button" id="btnSetupBack"><span class="pad-glyph" data-pad-btn="cancel"></span>${escapeHtml(t(state.setupTrail.length ? 'settings.back' : 'common.close'))}</button>` : ''}
    </footer>`;
  if (dir !== 0 && !prefersReducedMotion() && typeof body!.animate === 'function') {
    body!.animate(
      [
        { transform: `translateX(${dir * 2.8}rem)`, opacity: 0 },
        { transform: 'none', opacity: 1 }
      ],
      { duration: 240, easing: 'cubic-bezier(0.22, 1, 0.36, 1)' }
    );
  }
  refreshGlyphs();
  const list = body!.querySelector<HTMLElement>('.setup-options');
  if (list) list.scrollTop = scrollTop;
  const focused = body!.querySelector<HTMLElement>('.focused-row');
  if (list && focused) focused.scrollIntoView({ block: 'nearest' });

  body!.querySelectorAll<HTMLElement>('[data-sidx]').forEach((btn) => {
    btn.onclick = () => {
      state.setupFocusIndex = Number(btn.getAttribute('data-sidx'));
      choose(choices[state.setupFocusIndex]);
    };
  });
  const on = (id: string, run: () => unknown) => {
    const btn = document.getElementById(id);
    if (btn) btn.onclick = run;
  };
  on('btnSetupBack', goBack);
  on('btnSetupRefreshDisplays', lookForDisplays);
}
