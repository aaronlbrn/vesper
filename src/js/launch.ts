/* Lancement : du bouton Jouer jusqu’au jeu affiché */
import { isDirect, setAdminAccess, willAskWindows } from './admin-access.js';
import { invokeBackend } from './backend.js';
import { openConfirmModal } from './confirm.js';
import { padHintsHtml, padLabels } from './controller-help.js';
import { effectivePresetForGame, findDisplay } from './displays.js';
import { playSound, refreshGlyphs, showToast } from './feedback.js';
import { escapeHtml, formatPlayed, formatWhen } from './format.js';
import { openGameHub } from './game-hub.js';
import { forgetHomeRows, getVisibleItems, minecraftVersion } from './games.js';
import { forgetPlaces, renderStage, selectGame } from './home.js';
import { t } from './i18n.js';
import { momentOf } from './moments.js';
import { loopStep } from './navigation.js';
import { openPassPage } from './game-pass.js';
import { chosenOwnedStore, installOwnedGame, onOwnedTab, storeCopies } from './owned.js';
import { lastPlayed, playedSeconds } from './play-time.js';
import { prefersReducedMotion } from './prefs.js';
import { achievementsOfGame } from './profile.js';
import { pointerHelpText } from './quick-menu.js';
import { hasTauri, state } from './state.js';
import { boxOf } from './tv-margin.js';
import type { AppToLaunch, Game, LaunchModal, LaunchingState, MissingGame } from './types.js';
import type { LaunchEvent, MediaAppItem } from './backend-types.js';

// Le jeu ouvert depuis Vesper : le choisir y ramène
export function isRunning(game: Game) {
  const { active_game_title: title } = state.tvStatus || {};
  return Boolean(title && game.title === title);
}

// Un seul jeu à la fois, sauf au Bureau : deux jeux en plein écran se disputent l'image et la manette
async function otherRunningGame(g: Game) {
  const { tv_mode_active: tv, active_game_title: title } = state.tvStatus || {};
  const alone = tv || state.globalProfile.handheld_mode;
  if (!hasTauri || !alone || !title || title === g.title) return null;
  return invokeBackend('resumable_game').catch(() => null);
}

async function executeLaunchGame(g: Game, targetMode: string | null) {
  const running = g && (await otherRunningGame(g));
  if (!running || running === g.title) return startGame(g, targetMode);
  openConfirmModal({
    title: t('launch.close_other_title', { title: running }),
    message: t('launch.close_other_message', { title: g.title }),
    confirmLabel: t('launch.close_other_confirm'),
    onConfirm: () => startGame(g, targetMode, true)
  });
}

/** Ferme le jeu ouvert, puis lance celui-ci au même endroit. L'accord est déjà donné */
export function replaceRunningGame(g: Game) {
  const { desktop_only: desktopOnly, handheld_mode: handheld, desktop_launch_mode: mode } = state.globalProfile;
  const onTv = state.tvStatus && state.tvStatus.tv_mode_active;
  return startGame(g, onTv ? null : mode === 'tv' && !desktopOnly && !handheld ? 'tv' : 'desktop', true);
}

async function startGame(g: Game, targetMode: string | null | undefined, closeRunning?: boolean) {
  if (!g) return;
  if (!hasTauri) {
    if (targetMode === 'tv') {
      state.tvStatus.tv_mode_active = true;
      renderStage();
    }
    const where = targetMode === 'tv' || state.tvStatus.tv_mode_active ? t('launch.preview_on_tv') : t('launch.preview_on_desktop');
    showToast(t('launch.preview_toast', { title: g.title, where }));
    return;
  }
  // Un appui de trop ne relance pas le jeu pendant qu'il démarre
  const before = state.launching;
  if (before && !before.failed && (before.pending || before.id === g.id)) return;
  const launching: LaunchingState = { id: g.id, pending: true, message: null, focus: 0, failed: false, targetMode };
  state.launching = launching;
  renderLaunchScreen();
  renderStage();

  try {
    const updatedLib = await invokeBackend('launch_installed_game', {
      gameId: g.id,
      targetMode: targetMode || null,
      ...(closeRunning ? { closeRunning } : {})
    });
    launching.pending = false;
    if (updatedLib && Array.isArray(updatedLib.games)) {
      state.games = updatedLib.games;
      // Le jeu lancé passe en tête des récents : il reste choisi, l'autre écran repart du début
      forgetPlaces();
      forgetHomeRows();
      selectGame(g.id);
      renderStage();
    }
  } catch (err) {
    // « busy: » : le jeu démarre déjà, ce n'est pas un échec
    const [, busy, message] = String(err).match(/^(busy:)?([^]*)$/)!;
    if (state.launching !== launching) showToast(message, true);
    else if (busy) {
      closeLaunchScreen();
      showToast(message);
    } else launchFailed(message);
  }
}

/* Écran de lancement : du bouton Jouer jusqu'au jeu affiché */

const APP_WAIT_MS = 8000; // une application qui ne passe jamais devant ne garde pas l'écran
const APP_SETTLE_MS = 600; // sa fenêtre a encore à se dessiner : l'accueil ne doit pas repasser entre les deux

/** Une application multimédia s'ouvre comme un jeu. `app` : { id, title, image, poster }, `open` la lance */
export async function launchApp(app: AppToLaunch, open: () => unknown) {
  if (state.launching && !state.launching.failed) return;
  const launching: LaunchingState = { id: `media:${app.id}`, app, pending: true, message: null, focus: 0, failed: false, again: () => launchApp(app, open) };
  state.launching = launching;
  renderLaunchScreen();
  try {
    await open();
  } catch (err) {
    if (state.launching === launching) launchFailed(String(err));
    else showToast(String(err), true);
    return;
  }
  launching.pending = false;
  await untilAppInFront();
  if (state.launching === launching) closeLaunchScreen();
}

// Vesper n'est plus devant : l'application s'affiche
function untilAppInFront() {
  if (!document.hasFocus()) return Promise.resolve();
  return new Promise<void>((resolve) => {
    const done = () => {
      clearTimeout(limit);
      window.removeEventListener('blur', left);
      resolve();
    };
    const left = () => setTimeout(done, APP_SETTLE_MS);
    const limit = setTimeout(done, APP_WAIT_MS);
    window.addEventListener('blur', left);
  });
}

const WAITING_CHOICES = [
  { get label() { return t('launch.choice_show_launcher'); }, run: showLauncher },
  { get label() { return t('launch.choice_leave'); }, run: leaveLaunch }
];

// Boutiques que Vesper sait ouvrir (updates.rs)
const LAUNCHERS = ['steam', 'epic', 'gog', 'xbox', 'ubisoft', 'ea', 'battlenet', 'riot'];

interface LaunchButton {
  readonly label: string;
  run(): unknown;
}

/** Une réponse de la fenêtre « Où jouer ? » */
interface LaunchChoice {
  title: string;
  text?: string;
  badge?: string;
  checked?: boolean;
  /** Absente : la case à cocher, que « Toujours » bascule */
  run?(): unknown;
}

function getLaunchChoices(): LaunchButton[] {
  const { launching } = state;
  if (!launching!.failed) return launching!.message ? WAITING_CHOICES : [];
  if (launching!.app) return [{ label: t('launch.retry'), run: launching!.again! }, { label: t('launch.choice_leave'), run: leaveLaunch }];
  const game = state.games.find((g) => g.id === launching!.id);
  if (!game) return [];
  return [
    { label: t('launch.retry'), run: () => startGame(game, launching!.targetMode) },
    LAUNCHERS.includes(game.store_id)
      ? { label: t('launch.open_store', { store: game.store_name }), run: () => openLauncher(game) }
      : { label: t('hero.hub'), run: () => leaveFor(() => openGameHub(game.id)) }
  ];
}

export function runLaunchChoice(index: number) {
  const choice = getLaunchChoices()[index];
  if (choice) choice.run();
}

/** L'écran de lancement reste, dit pourquoi, et propose de quoi s'en sortir */
function launchFailed(message: string | null) {
  Object.assign(state.launching!, { pending: false, failed: true, message, focus: 0 });
  renderLaunchScreen();
  renderStage();
  playSound('error');
}

function leaveFor(next: () => unknown) {
  closeLaunchScreen();
  return next();
}

function openLauncher(game: Game) {
  return leaveFor(async () => {
    try {
      await invokeBackend('open_launcher', { store: game.store_id });
      if (!state.usingPad) return;
      await invokeBackend('set_pointer', { on: true });
      showToast(pointerHelpText(), false, { kind: 'pad' });
    } catch (err) {
      showToast(String(err), true);
    }
  });
}

function renderLaunchScreen() {
  const { launching } = state;
  const screen = document.getElementById('launchScreen');
  const app = launching && launching.app;
  const game = app || (launching && state.games.find((g) => g.id === launching.id));
  const opening = Boolean(game) && !screen!.classList.contains('open');
  const poster = opening ? (app ? appPoster(app) : launchPoster(game as Game)) : null;
  // Depuis une jaquette, l'écran est là tout de suite : c'est elle qui grandit
  screen!.classList.toggle('from-poster', Boolean(poster));
  screen!.classList.toggle('open', Boolean(game));
  screen!.classList.toggle('is-app', Boolean(app));
  screen!.setAttribute('aria-hidden', String(!game));
  if (!game) return;
  const image = app ? app.image : game.hero_data_url || game.cover_data_url;
  const moment = !app ? momentOf(game as Game) : null;
  const note = (state.gameMeta[game.id] && state.gameMeta[game.id].note) || '';
  const played = playedSeconds(game.id);
  const last = lastPlayed(game as Game);
  const progress = achievementsOfGame(game.id);
  const recapParts = [
    played >= 60 ? t('home.played_time', { time: formatPlayed(played) }) : null,
    progress && progress.total > 0 ? t('launch.achievements', { unlocked: progress.unlocked, total: progress.total }) : null,
    last > 0 ? t('launch.last_played', { moment: formatWhen(last) }) : null,
    app && state.usingPad ? t('media.way_back', { guide: padLabels().guide.replace(/^./, (c) => c.toUpperCase()) }) : null
  ].filter(Boolean);
  const recapHtml =
    moment || note || recapParts.length
      ? `<div class="launch-recap ${moment ? 'has-thumb' : ''}">
          ${moment ? `<img class="launch-recap-thumb" src="${escapeHtml(moment.url)}" alt="" />` : ''}
          <div class="launch-recap-text">
            ${note ? `<p class="launch-note"><span class="launch-note-label">${escapeHtml(t('launch.note_label'))}</span>${escapeHtml(note)}</p>` : ''}
            ${recapParts.length ? `<p class="launch-meta">${escapeHtml(recapParts.join(' · '))}</p>` : ''}
          </div>
        </div>`
      : '';
  const buttons = getLaunchChoices();
  const choices = buttons.length
    ? `<div class="launch-choices">${buttons
        .map(
          ({ label }, idx) =>
            `<button type="button" class="btn-secondary ${idx === launching.focus ? 'focused-row' : ''}" data-launch="${idx}">${escapeHtml(label)}</button>`
        )
        .join('')}</div>`
    : '';
  screen!.innerHTML = `
    ${image ? `<img class="launch-image" src="${escapeHtml(image)}" alt="" />` : ''}
    <div class="launch-content">
      ${
        game.logo_data_url
          ? `<img class="launch-logo" src="${escapeHtml(game.logo_data_url)}" alt="${escapeHtml(game.title)}" />`
          : `<h2>${escapeHtml(game.title)}</h2>`
      }
      ${
        launching.failed
          ? `<p class="launch-state is-failed" role="alert">${escapeHtml(t(app ? 'launch.app_failed' : 'launch.failed_title'))}</p>`
          : `<p class="launch-state">${escapeHtml(t('launch.starting'))}<span class="launch-pulse" aria-hidden="true"></span></p>${recapHtml}`
      }
      ${launching.message ? `<p class="launch-message">${escapeHtml(launching.message)}</p>` : ''}
      ${choices}
    </div>
    <div class="launch-hints">${padHintsHtml(
      buttons.length
        ? [['confirm', t('settings.choose')], ['cancel', t('launch.choice_leave')]]
        : [['cancel', t('launch.choice_leave')]]
    )}</div>`;
  refreshGlyphs();
  if (poster) growPoster(screen!, poster);
}

// La jaquette du jeu lancé, si c'est bien elle qu'on a sous les yeux
function launchPoster(game: Game) {
  const chosen = getVisibleItems()[state.selectedIndex];
  if (!chosen || !chosen.game || ![chosen.game, ...(chosen.game.versions || [])].some((g) => g.id === game.id)) return null;
  return posterFrom('#gameRail', chosen.cover);
}

const appPoster = (app: AppToLaunch) => posterFrom('#mediaRail', app.poster);

function posterFrom(rail: string, src: string | null | undefined) {
  const el = document.querySelector<HTMLElement>(`${rail} .poster.selected`);
  if (!el || state.quickMenu.open || state.gameHub.open || state.settings.mode || prefersReducedMotion()) return null;
  const { left, top, width, height } = boxOf(el);
  return width ? { left, top, width, height, src } : null;
}

interface PosterBox {
  left: number;
  top: number;
  width: number;
  height: number;
  src: string | null | undefined;
}

/** La jaquette devient l'écran de lancement. Le jeu démarre pendant ce temps : rien ne l'attend */
function growPoster(screen: HTMLElement, { left, top, width, height, src }: PosterBox) {
  const timing = { duration: 460, easing: 'cubic-bezier(0.3, 0.9, 0.25, 1)' };
  const from = `inset(${top}px ${window.innerWidth - left - width}px ${window.innerHeight - top - height}px ${left}px round 0.8rem)`;
  screen.animate([{ clipPath: from }, { clipPath: 'inset(0px 0px 0px 0px round 0px)' }], timing);
  screen.querySelector<HTMLElement>('.launch-content')!.animate([{ opacity: 0 }, { opacity: 0, offset: 0.6 }, { opacity: 1 }], timing);
  if (!src) return;
  const cover = document.createElement('img');
  cover.className = 'launch-cover';
  cover.src = src;
  cover.alt = '';
  Object.assign(cover.style, { left: `${left}px`, top: `${top}px`, width: `${width}px`, height: `${height}px` });
  screen.insertBefore(cover, screen.querySelector<HTMLElement>('.launch-content'));
  // Même largeur que la fenêtre qui s'ouvre, du début à la fin : aucun bord ne se voit
  const toCenter = `translate(${window.innerWidth / 2 - left - width / 2}px, ${window.innerHeight / 2 - top - height / 2}px) scale(${window.innerWidth / width})`;
  cover
    .animate([{ transform: 'none', opacity: 1 }, { opacity: 0, offset: 0.75 }, { transform: toCenter, opacity: 0 }], timing)
    .finished.then(() => cover.remove(), () => cover.remove());
}

export function closeLaunchScreen() {
  if (!state.launching) return;
  state.launching = null;
  renderLaunchScreen();
  renderStage();
}

// Le jeu continue de démarrer, mais ne passera plus devant tout seul
export function leaveLaunch() {
  if (!state.launching) return;
  if (!state.launching.failed && !state.launching.app) invokeBackend('leave_launch').catch(() => {});
  closeLaunchScreen();
}

async function showLauncher() {
  try {
    await invokeBackend('show_launcher');
    if (state.usingPad) showToast(pointerHelpText(), false, { kind: 'pad' });
  } catch (err) {
    showToast(String(err), true);
  }
}

export function launchScreenAction(action: string) {
  const { launching } = state;
  if (action === 'cancel') leaveLaunch();
  else if (!getLaunchChoices().length) return;
  else if (action === 'confirm') runLaunchChoice(launching!.focus);
  else if (['left', 'right', 'up', 'down'].includes(action)) {
    launching!.focus = 1 - launching!.focus;
    renderLaunchScreen();
  }
}

export function applyLaunchState({ game_id: id, state: step, message }: LaunchEvent) {
  const { launching } = state;
  if (!launching || launching.failed || launching.id !== id) return;
  if (step === 'failed') launchFailed(message);
  else if (step === 'front' || step === 'ended') {
    closeLaunchScreen();
    if (message) showToast(message, true);
  } else if (step !== 'starting') {
    if (!launching.message) launching.focus = 0;
    launching.message = message;
    renderLaunchScreen();
  }
}

function openLaunchModeModal(kind: string, game: Game | null | undefined, outputs: LaunchModal['outputs'] = []) {
  state.launchModeModal = {
    open: true,
    kind,
    game: game || null,
    outputs,
    always: false,
    focusIndex: 0
  };
  renderLaunchModeModal();
  document.getElementById('launchModeModal')!.classList.add('open');
}

export function closeLaunchModeModal() {
  state.launchModeModal.open = false;
  state.launchModeModal.kind = null;
  state.launchModeModal.game = null;
  document.getElementById('launchModeModal')!.classList.remove('open');
}

/** Le son de la télé n'a pas été trouvé tout seul. Rend faux si ce n'est pas le moment de demander */
export async function askTvSound() {
  const { tv_mode_active: tv, active_game_title: title } = state.tvStatus || {};
  const busy = () => state.launching || state.setupOpen || state.overGame || state.launchModeModal.open || state.confirmModal.open;
  if (!tv || title || busy()) return false;
  const sound = await invokeBackend('sound_mixer').catch(() => null);
  if (!sound || !sound.outputs.length || busy()) return false;
  openLaunchModeModal('tv-sound', null, sound.outputs);
  return true;
}

async function keepTvSound({ id, name }: { id: string; name: string }) {
  const { globalProfile } = state;
  const before = globalProfile.audio_device_id;
  globalProfile.audio_device_id = id;
  try {
    // L'enregistrer change aussi la sortie
    await invokeBackend('save_global_profile', { profile: globalProfile });
    showToast(t('sound.tv_done', { name }), false, { kind: 'audio' });
  } catch (err) {
    globalProfile.audio_device_id = before;
    showToast(String(err), true);
  }
}

// Où lancer le jeu, quelle boutique l'installe, quelle version de Minecraft, ou par où sort le son
function launchChoices({ kind, game, always, outputs }: LaunchModal): LaunchChoice[] {
  if (kind === 'tv-sound') return outputs.map((output) => ({ title: output.name, run: () => keepTvSound(output) }));
  if (kind === 'store') return storeCopies(game as MissingGame).map((copy) => ({ title: copy.store_name, run: () => installOwnedGame(copy) }));
  if (kind === 'version') {
    return game!.versions!.map((g) => {
      const { version, launcher } = minecraftVersion(g)!;
      const last = lastPlayed(g);
      return {
        title: `Minecraft ${version}`,
        text: last > 0 ? t('launch.last_played', { moment: formatWhen(last) }) : '',
        badge: launcher,
        run: () => launchGame(g)
      };
    });
  }
  if (kind === 'admin') {
    return [
      {
        title: t('admin.always'),
        text: t('admin.always_sub'),
        run: async () => {
          if (await setAdminAccess(game!, true)) await chooseWhere(game!);
        }
      },
      { title: t('admin.once'), text: t('admin.once_sub'), run: () => chooseWhere(game!) }
    ];
  }
  const disp = findDisplay(state.globalProfile.target_display);
  const dispName = disp ? disp.label.split(' — ')[0] : t('settings.cat.tv');
  return [
    {
      title: t('launch.mode.tv_title'),
      text: [dispName, ...effectivePresetForGame(game!.id).chosen].join(' · '),
      run: () => launchThere(game!, 'tv', always)
    },
    {
      title: t('launch.mode.desktop_title'),
      text: t('launch.mode.desktop_desc'),
      run: () => launchThere(game!, 'desktop', always)
    },
    {
      title: t('launch.mode.always'),
      text: t('launch.mode.always_sub', { place: `${t('settings.cat.advanced')} → ${t('settings.cat.launch')}` }),
      checked: always
    }
  ];
}

async function launchThere(game: Game, mode: string, always: boolean | undefined) {
  if (always) {
    const { globalProfile } = state;
    globalProfile.desktop_launch_mode = mode;
    try {
      await invokeBackend('save_global_profile', { profile: globalProfile });
    } catch (err) {
      // Le jeu passe d'abord : la question reviendra la prochaine fois
      globalProfile.desktop_launch_mode = 'ask';
      showToast(String(err), true);
    }
  }
  await executeLaunchGame(game, mode);
}

export function moveLaunchChoice(delta: number) {
  const lm = state.launchModeModal;
  const { length } = launchChoices(lm);
  lm.focusIndex = loopStep(lm.focusIndex, delta, length);
  renderLaunchModeModal();
}

export async function confirmLaunchModeChoice(index = state.launchModeModal.focusIndex) {
  const lm = state.launchModeModal;
  // Un deuxième appui arrive quand la fenêtre est déjà fermée
  if (!lm.open) return;
  const choice = launchChoices(lm)[index];
  if (choice.checked !== undefined) {
    lm.always = !lm.always;
    lm.focusIndex = index;
    renderLaunchModeModal();
    return;
  }
  closeLaunchModeModal();
  await choice.run!();
}

// Titre et phrase de la fenêtre, selon ce qu'elle demande
function launchQuestion({ kind, game }: Pick<LaunchModal, 'kind' | 'game'>) {
  switch (kind) {
    case 'tv-sound':
      return [t('sound.tv_title'), t('sound.tv_sub')];
    case 'version':
      return [t('minecraft.choose_title'), t('minecraft.choose_sub')];
    case 'admin':
      return [t('admin.title', { title: game!.title }), `${t('admin.trust')} ${t('admin.how')}`];
    case 'store':
      return [t('owned.choose_title', { title: game!.title }), t('owned.choose_sub')];
    default:
      return [t('launch.mode.title', { title: game!.title }), t('launch.mode.sub')];
  }
}

export function renderLaunchModeModal() {
  const body = document.getElementById('launchModeModalBody');
  const lm = state.launchModeModal;
  const install = lm.kind === 'store';
  const [title, sub] = launchQuestion(lm);
  document.getElementById('launchModeModal')!.setAttribute('aria-label', title);

  body!.innerHTML = `
    <div>
      <h2 class="setup-title" style="margin-top: 0;">${escapeHtml(title)}</h2>
      <p class="setup-sub">${escapeHtml(sub)}</p>
    </div>
    <div class="setup-options">
      ${launchChoices(lm)
        .map(
          (choice, idx) => `<button type="button" class="setup-choice ${choice.checked === undefined ? '' : 'is-check'} ${idx === lm.focusIndex ? 'focused-row' : ''}" data-launch-choice="${idx}"${choice.checked === undefined ? '' : ` role="checkbox" aria-checked="${choice.checked}"`}>
        <div>
          <div style="font-weight: 600; font-size: 0.96rem;">${escapeHtml(choice.title)}</div>
          ${choice.text ? `<div style="font-size: 0.78rem; color: var(--ink-muted); margin-top: 0.15rem;">${escapeHtml(choice.text)}</div>` : ''}
        </div>
        ${choice.badge ? `<span class="setup-badge">${escapeHtml(choice.badge)}</span>` : ''}
        ${choice.checked === undefined ? '' : '<span class="setup-check" aria-hidden="true"></span>'}
      </button>`
        )
        .join('')}
    </div>
    <div class="modal-footer" style="margin-top: 1rem;">
      <div class="modal-footer-actions">
        ${padHintsHtml([['confirm', t(install ? 'owned.install' : 'launch.mode.validate')]])}
        <span class="pad-only">${padHintsHtml([['cancel', t('common.cancel')]])}</span>
      </div>
      <div class="modal-footer-actions pointer-only">
        <button type="button" class="btn-secondary btn-compact" id="btnLaunchChoiceCancel">${escapeHtml(t('common.cancel'))}</button>
      </div>
    </div>
  `;

  body!.querySelectorAll<HTMLElement>('[data-launch-choice]').forEach((btn) => {
    btn.onclick = () => confirmLaunchModeChoice(Number(btn.getAttribute('data-launch-choice')));
  });
  (document.getElementById('btnLaunchChoiceCancel') as HTMLButtonElement).onclick = closeLaunchModeModal;
  // Avec beaucoup de versions, la liste défile
  body!.querySelector<HTMLElement>('.focused-row')!.scrollIntoView({ block: 'nearest' });
  refreshGlyphs();
}

export async function activatePrimaryAction() {
  if (state.busyMessage) return;
  const items = getVisibleItems();
  const current = items[state.selectedIndex];
  if (!current) {
    const emptyAction = document.querySelectorAll<HTMLElement>('#gameRail [data-empty-action]')[state.emptyFocus];
    if (emptyAction) emptyAction.click();
    return;
  }

  if (current.kind === 'owned') await installMissingGame(current.game);
  else if (current.kind === 'pass') await openPassPage(current.game);
  else if (current.game!.versions && !isRunning(current.game!)) openLaunchModeModal('version', current.game);
  else await launchGame(current.game!);
}

// Un jeu possédé dans plusieurs boutiques : à l'utilisateur de dire laquelle, sauf s'il l'a déjà filtrée
async function installMissingGame(game: Game) {
  if (state.batchMode) return;
  const store = onOwnedTab() && chosenOwnedStore();
  const copies = storeCopies(game as MissingGame).filter((copy) => !store || copy.store_id === store.id);
  if (copies.length > 1) openLaunchModeModal('store', game);
  else await installOwnedGame(copies[0]);
}

/** Lance ce jeu, là où les réglages le demandent */
export async function launchGame(g: Game) {
  if (state.busyMessage) return;
  // La manette ne répond pas toujours à la question de Windows : autant l'éviter avant de quitter l'accueil
  if (isDirect(g) && !isRunning(g) && (await willAskWindows(g))) openLaunchModeModal('admin', g);
  else await chooseWhere(g);
}

async function chooseWhere(g: Game) {
  if (isRunning(g) || (state.tvStatus && state.tvStatus.tv_mode_active)) {
    await executeLaunchGame(g, null);
    return;
  }

  if (state.globalProfile.desktop_only || state.globalProfile.handheld_mode) {
    await executeLaunchGame(g, 'desktop');
    return;
  }

  const modePref = state.globalProfile.desktop_launch_mode || 'ask';
  if (modePref === 'tv' || modePref === 'desktop') {
    await executeLaunchGame(g, modePref);
  } else {
    openLaunchModeModal('game', g);
  }
}
