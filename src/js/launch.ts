/* Lancement : du bouton Jouer jusqu’au jeu affiché */
import { isDirect, needsMouse, setAdminAccess, willAskWindows } from './admin-access.js';
import { arrangeNow } from './arrange.js';
import { invokeBackend } from './backend.js';
import { openConfirmModal } from './confirm.js';
import { padHintsHtml, padLabels } from './controller-help.js';
import { effectivePresetForGame, findDisplay } from './displays.js';
import { claimFeedback, feedback, playSound, refreshGlyphs, showToast } from './feedback.js';
import { escapeHtml, formatPlayed, formatWhen } from './format.js';
import { catchFlight, posterFrom, posterOf, shrinkTo } from './from-poster.js';
import { closeGameHub, openGameHub } from './game-hub.js';
import { forgetHomeRows, getVisibleItems, minecraftVersion } from './games.js';
import { fallbackHue, forgetPlaces, renderStage, selectGame } from './home.js';
import { t } from './i18n.js';
import { momentOf } from './moments.js';
import { loopStep } from './navigation.js';
import { openPassPage } from './game-pass.js';
import { isLunaRunning, lunaTitle } from './luna.js';
import { chosenOwnedStore, installOwnedGame, onOwnedTab, storeCopies } from './owned.js';
import { lastPlayed, playedSeconds } from './play-time.js';
import { receiveArrivals } from './arrivals.js';
import { prefersReducedMotion } from './prefs.js';
import { achievementsOfGame } from './profile.js';
import { pointerHelpText } from './quick-menu.js';
import { openSettings } from './settings.js';
import { hasTauri, state } from './state.js';
import { boxOf } from './tv-margin.js';
import { gfnTitle, isGfnRunning, onlineCopy } from './gfn.js';
import { cloudTitle, isCloudRunning } from './xcloud.js';
import type { AppToLaunch, CloudEntry, Game, LaunchModal, LaunchingState, LunaEntry, MissingGame } from './types.js';
import type { LaunchEvent } from './backend-types.js';

// Le jeu ouvert depuis Vesper : le choisir y ramène
export function isRunning(game: Game) {
  const { active_game_title: title } = state.tvStatus || {};
  return Boolean(title && game.title === title);
}

// Un seul jeu à la fois, sauf au Bureau : deux jeux en plein écran se disputent l'image et la manette
function otherMayRun(g: Pick<Game, 'title'>) {
  const { tv_mode_active: tv, active_game_title: title } = state.tvStatus || {};
  return Boolean(hasTauri && (tv || state.globalProfile.handheld_mode) && title && title !== g.title);
}

async function executeLaunchGame(g: Game, targetMode: string | null) {
  // Sans autre jeu ouvert, rien à demander : l'écran de lancement s'ouvre dans l'appui
  const running = otherMayRun(g) ? await runningBeside(g) : null;
  if (!running) return startGame(g, targetMode);
  askToClose(running, g.title, () => startGame(g, targetMode, true));
}

/** Le titre de l'autre jeu ouvert, s'il y en a un à fermer d'abord */
async function runningBeside(g: Pick<Game, 'title'>) {
  const running = otherMayRun(g) ? await invokeBackend('resumable_game').catch(() => null) : null;
  return running === g.title ? null : running;
}

function askToClose(running: string, title: string, onConfirm: () => unknown) {
  openConfirmModal({
    title: t('launch.close_other_title', { title: running }),
    message: t('launch.close_other_message', { title }),
    confirmLabel: t('launch.close_other_confirm'),
    onConfirm
  });
}

/** Ferme le jeu ouvert, puis lance celui-ci au même endroit. L'accord est déjà donné */
export function replaceRunningGame(g: Game) {
  const { desktop_only: desktopOnly, handheld_mode: handheld, desktop_launch_mode: mode } = state.globalProfile;
  const onTv = state.tvStatus && state.tvStatus.tv_mode_active;
  return startGame(g, onTv ? null : mode === 'tv' && !desktopOnly && !handheld ? 'tv' : 'desktop', true);
}

/** L'écran de lancement répond lui-même à l'appui : le son part avec lui, même après une attente */
function beginLaunch(launching: LaunchingState) {
  state.launching = launching;
  renderLaunchScreen();
  claimFeedback();
  feedback('launch');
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
  beginLaunch(launching);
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
      receiveArrivals(updatedLib);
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

/** Un jeu joué en ligne : il s'ouvre là où est Vesper, comme une application. `title` : le nom de sa partie.
    `followed` : le moteur dit quand il est là */
async function playOnline(g: Game, title: string, running: boolean, launch: (how: { gameId: string; closeRunning: boolean }) => Promise<unknown>, followed = false) {
  if (state.batchMode) return;
  if (!hasTauri) return showToast(t('media.preview_open', { name: g.title }));
  const open = (closeRunning: boolean) =>
    launchApp({ id: g.id, title: g.title, image: g.hero_data_url || '', poster: g.cover_data_url || '', followed }, () => launch({ gameId: g.id, closeRunning }));
  const other = running ? null : await runningBeside({ title });
  if (!other) return open(false);
  askToClose(other, g.title, () => open(true));
}

export const playOnLuna = (g: LunaEntry) => playOnline(g, lunaTitle(g), isLunaRunning(g), (how) => invokeBackend('launch_luna_game', how));
const playInCloud = (g: CloudEntry) => playOnline(g, cloudTitle(g), isCloudRunning(g), (how) => invokeBackend('launch_xcloud_game', how));
export const playOnGfn = (g: CloudEntry) => playOnline(g, gfnTitle(g), isGfnRunning(g), (how) => invokeBackend('launch_gfn_game', how), true);

/** Le jeu choisi, sans l'installer. Faux : aucun service ne le permet */
export function playChosenInCloud() {
  const current = getVisibleItems()[state.selectedIndex];
  const copy = state.busyMessage ? null : onlineCopy(current);
  if (copy) (copy.kind === 'gfn' ? playOnGfn : playInCloud)(copy.game);
  return Boolean(copy);
}

/** Triangle ou Y sur un jeu : ses options, ou le jouer en ligne quand il n'est pas installé */
export function gameNorth() {
  if (!playChosenInCloud()) openSettings('game');
}

/* Écran de lancement : du bouton Jouer jusqu'au jeu affiché */

const APP_WAIT_MS = 8000; // une application qui ne passe jamais devant ne garde pas l'écran
const APP_SETTLE_MS = 600; // sa fenêtre a encore à se dessiner : l'accueil ne doit pas repasser entre les deux

/** Une application multimédia s'ouvre comme un jeu. `app` : { id, title, image, poster }, `open` la lance */
export async function launchApp(app: AppToLaunch, open: () => unknown) {
  if (state.launching && !state.launching.failed) return;
  const launching: LaunchingState = { id: `media:${app.id}`, app, pending: true, message: null, focus: 0, failed: false, again: () => launchApp(app, open) };
  beginLaunch(launching);
  try {
    await open();
  } catch (err) {
    if (state.launching === launching) launchFailed(String(err));
    else showToast(String(err), true);
    return;
  }
  launching.pending = false;
  if (app.followed) return; // applyLaunchState ferme l'écran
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
const LAUNCHERS = ['steam', 'epic', 'gog', 'xbox', 'ubisoft', 'ea', 'battlenet', 'riot', 'rockstar', 'hoyoplay', 'publisher'];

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
      ? { label: ownsLauncher(game) ? t('launch.open_own_launcher') : t('launch.open_store', { store: game.store_name }), run: () => openLauncher(game) }
      : { label: t('hero.hub'), run: () => backToHub(game) }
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

// La Fiche est là tout de suite, dessous : l'accueil ne se voit pas entre les deux
function backToHub(game: Game) {
  openGameHub(game.id);
  document.getElementById('gameHub')!.animate([{ opacity: 1 }, { opacity: 1 }], 300);
  closeLaunchScreen();
}

/** Son launcher n’est qu’à lui (stores/own_launcher.rs) */
const ownsLauncher = (game: Game) => game.store_id === 'publisher';

/** Ouvre la boutique du jeu ; la manette y tient la souris */
async function openStoreOf(game: Game) {
  if (ownsLauncher(game)) await invokeBackend('open_own_launcher', { gameId: game.id });
  else await invokeBackend('open_launcher', { store: game.store_id });
  if (state.usingPad) await invokeBackend('set_pointer', { on: true });
}

async function openLauncher(game: Game) {
  closeLaunchScreen();
  try {
    await openStoreOf(game);
    if (state.usingPad) showToast(pointerHelpText(), false, { kind: 'pad' });
  } catch (err) {
    showToast(String(err), true);
  }
}

let drawn: { game: string; body: string } | null = null; // ce que montre l'écran : { game, body }

const gameOf = ({ app, id }: Pick<LaunchingState, 'app' | 'id'>): AppToLaunch | Game | undefined =>
  app || state.games.find((g) => g.id === id);
const launchPoster = ({ app }: Pick<LaunchingState, 'app'>, game: AppToLaunch | Game) =>
  app ? posterFrom(/^(?:luna|xcloud|gfn):/.test(app.id) ? '#gameRail' : '#mediaRail', app.poster) : posterOf(game);

function renderLaunchScreen() {
  const { launching } = state;
  if (!launching) return;
  const screen = document.getElementById('launchScreen')!;
  const game = gameOf(launching);
  if (!game) return;
  const opening = !screen.classList.contains('open');
  // Le décor n'est posé qu'une fois : l'image et le logo ne bougent plus, quoi qu'il arrive ensuite
  if (opening || !drawn || drawn.game !== game.id) drawLaunch(screen, game, launching.app);
  drawLaunchBody(screen, game);
  if (!opening) return;
  const caught = catchFlight();
  if (caught !== null) screen.animate([{ opacity: caught }, { opacity: 1 }], 220);
  screen.classList.toggle('from-hub', state.gameHub.open);
  screen.classList.add('open');
  screen.setAttribute('aria-hidden', 'false');
  if (state.gameHub.open) arriveFromHub(screen, launching);
}

const COVER_SCALE = 1.15; // floutée, une jaquette déborde : ses bords ne se voient pas

/** L'écran d'avant montre peut-être déjà cette image, un peu agrandie : on y entre à partir de là, sans saut */
function shownScale(image: string) {
  const shown = document.querySelector<HTMLImageElement>(state.gameHub.open ? '#gameHub .hub-backdrop img' : '.backdrop-img.active');
  if (!shown || shown.getAttribute('src') !== image) return 0;
  return Number((boxOf(shown).width / shown.offsetWidth).toFixed(3)) || 0;
}

function drawLaunch(screen: HTMLElement, game: AppToLaunch | Game, app: AppToLaunch | undefined) {
  screen.classList.toggle('is-app', Boolean(app));
  const image = app ? app.image : game.hero_data_url || game.cover_data_url;
  const look = image ? (app || game.hero_data_url ? '' : 'is-soft') : 'is-plain';
  const from = (image && shownScale(image)) || (look === 'is-soft' ? COVER_SCALE : 1);
  screen.innerHTML = `
    ${
      image
        ? `<img class="launch-image ${look}" src="${escapeHtml(image)}" alt="" decoding="sync" />`
        : `<div class="launch-image ${look}" style="--poster-hue:${fallbackHue(game.title)}"></div>`
    }
    <div class="launch-scrim"></div>
    <div class="launch-content">
      ${
        game.logo_data_url
          ? `<img class="launch-logo" src="${escapeHtml(game.logo_data_url)}" alt="${escapeHtml(game.title)}" decoding="async" />`
          : `<h2>${escapeHtml(game.title)}</h2>`
      }
      <div class="launch-body"></div>
    </div>
    <div class="launch-hints"></div>`;
  screen.querySelector<HTMLElement>('.launch-image')!.style.setProperty('--launch-from', String(from));
  drawn = { game: game.id, body: '' };
}

/** Démarrage, question de la boutique ou échec : tout s'écrit au même endroit, sous le logo */
function drawLaunchBody(screen: HTMLElement, game: AppToLaunch | Game) {
  const launching = state.launching!;
  const { app, failed, message } = launching;
  const choices = getLaunchChoices();
  const html = `
    <p class="launch-state ${failed ? 'is-failed' : ''}" ${failed ? 'role="alert"' : ''}>${escapeHtml(t(failed ? (app ? 'launch.app_failed' : 'launch.failed_title') : 'launch.starting'))}</p>
    ${failed ? '' : '<span class="launch-pulse" aria-hidden="true"></span>'}
    ${message ? `<p class="launch-message">${escapeHtml(message)}</p>` : failed ? '' : recapHtml(game, app)}
    ${
      choices.length
        ? `<div class="launch-choices">${choices
            .map(({ label }, idx) => `<button type="button" class="btn-secondary" data-launch="${idx}">${escapeHtml(label)}</button>`)
            .join('')}</div>`
        : ''
    }`;
  if (html !== drawn!.body) {
    const body = screen.querySelector<HTMLElement>('.launch-body')!;
    body.innerHTML = html;
    if (drawn!.body && !prefersReducedMotion()) body.animate([{ opacity: 0 }, { opacity: 1 }], 220);
    drawn!.body = html;
    screen.querySelector<HTMLElement>('.launch-hints')!.innerHTML = padHintsHtml([
      ...(choices.length ? [['confirm', t('settings.choose')]] : []),
      ['cancel', t('launch.choice_leave')]
    ]);
    refreshGlyphs();
  }
  screen.querySelectorAll('[data-launch]').forEach((btn, idx) => btn.classList.toggle('focused-row', idx === launching.focus));
}

/** Où on en était : la dernière image, la note, le temps de jeu */
function recapHtml(game: AppToLaunch | Game, app: AppToLaunch | undefined) {
  const moment = app ? null : momentOf(game as Game);
  const { note } = state.gameMeta[game.id] || {};
  const played = playedSeconds(game.id);
  const last = lastPlayed(game as Game);
  const progress = achievementsOfGame(game.id);
  const parts = [
    played >= 60 && t('home.played_time', { time: formatPlayed(played) }),
    progress && progress.total > 0 && t('launch.achievements', { unlocked: progress.unlocked, total: progress.total }),
    last > 0 && t('launch.last_played', { moment: formatWhen(last) }),
    app && state.usingPad && t('media.way_back', { guide: padLabels().guide.replace(/^./, (c) => c.toUpperCase()) })
  ].filter(Boolean) as string[];
  if (!parts.length && 'store_name' in game && game.store_name) parts.push(game.store_name);
  if (!moment && !note && !parts.length) return '';
  return `<div class="launch-recap ${moment ? 'has-thumb' : ''}">
      ${moment ? `<img class="launch-recap-thumb" src="${escapeHtml(moment.url)}" alt="" />` : ''}
      <div class="launch-recap-text">
        ${note ? `<p class="launch-note"><span class="launch-note-label">${escapeHtml(t('launch.note_label'))}</span>${escapeHtml(note)}</p>` : ''}
        ${parts.length ? `<p class="launch-meta">${escapeHtml(parts.join(' · '))}</p>` : ''}
      </div>
    </div>`;
}

const HUB_LEAVES_MS = 140;

/** Depuis la Fiche : la même image est déjà là. Ses textes s'effacent, son titre glisse à sa nouvelle place */
function arriveFromHub(screen: HTMLElement, launching: LaunchingState) {
  const hub = document.getElementById('gameHub')!;
  const from = hub.querySelector<HTMLElement>('.hub-logo') || hub.querySelector<HTMLElement>('.hub-title');
  const title = screen.querySelector<HTMLElement>('.launch-content > :first-child')!;
  const same =
    state.gameHub.gameId === launching.id &&
    from &&
    !hub.classList.contains('is-scrolled') &&
    hub.querySelector<HTMLElement>('.hub-shell')!.scrollTop < 4;
  const leave = () => {
    if (state.launching === launching) closeGameHub({ covered: true });
  };
  if (prefersReducedMotion()) {
    leave();
    return;
  }
  if (!same) {
    screen.animate([{ opacity: 0 }, { opacity: 1 }], 260).finished.then(leave, leave);
    return;
  }
  const texts = [...hub.querySelectorAll<HTMLElement>('.hub-hero > :not(.hub-title), .hub-play, .hub-about, .hub-foot, .hub-clock')];
  const leaving = texts.map((el) => el.animate([{ opacity: 0 }], { duration: HUB_LEAVES_MS, fill: 'forwards' }));
  screen.animate([{ opacity: 0 }, { opacity: 0, offset: 0.4 }, { opacity: 1, offset: 0.4 }, { opacity: 1 }], HUB_LEAVES_MS / 0.4);
  const then: KeyframeAnimationOptions = { duration: 320, delay: HUB_LEAVES_MS, easing: 'cubic-bezier(0.3, 0.9, 0.25, 1)', fill: 'backwards' };
  const [a, b] = [from, title].map((el) => el.getBoundingClientRect());
  title.animate([{ transform: `translate(${a.left - b.left}px, ${a.top - b.top}px)` }, { transform: 'none' }], then);
  screen.querySelectorAll<HTMLElement>('.launch-body, .launch-hints').forEach((el) => el.animate([{ opacity: 0 }, { opacity: 1 }], then));
  const covered = () => {
    leave();
    if (state.gameHub.open) leaving.forEach((move) => move.cancel()); // annulé en route : la Fiche revient
  };
  Promise.all(leaving.map((move) => move.finished)).then(covered, covered);
}

/** `toPoster` : on revient à l'accueil, l'écran redevient la jaquette. Sinon il s'efface devant le jeu */
export function closeLaunchScreen({ toPoster = false } = {}) {
  const { launching } = state;
  if (!launching) return;
  const screen = document.getElementById('launchScreen')!;
  const game = gameOf(launching);
  state.launching = null;
  screen.classList.remove('open');
  screen.setAttribute('aria-hidden', 'true');
  renderStage();
  const poster = toPoster && game && !state.gameHub.open && launchPoster(launching, game);
  if (poster) shrinkTo(screen, poster, screen.querySelectorAll('.launch-content, .launch-hints'));
}

// Le jeu continue de démarrer, mais ne passera plus devant tout seul
export function leaveLaunch() {
  if (!state.launching) return;
  if (!state.launching.failed && !state.launching.app) invokeBackend('leave_launch').catch(() => {});
  closeLaunchScreen({ toPoster: true });
}

async function showLauncher() {
  const game = state.games.find((g) => g.id === state.launching?.id);
  try {
    await invokeBackend('show_launcher').catch((err) => {
      // Restée près de l'horloge, la boutique n'a pas encore de fenêtre à montrer
      if (!game || !LAUNCHERS.includes(game.store_id)) throw err;
      return openStoreOf(game);
    });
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

/** Le menu d'un jeu, en gardant le doigt dessus */
export const openGameMenu = (game: Game) => openLaunchModeModal('menu', game);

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

// Où lancer le jeu, quelle boutique l'installe, quelle version de Minecraft, par où sort le son, ou que faire de ce jeu
function launchChoices({ kind, game, always, outputs }: LaunchModal): LaunchChoice[] {
  if (kind === 'menu') {
    return [
      { title: t('hero.hub'), run: () => openGameHub(game!.id) },
      { title: t('hero.options'), run: () => openSettings('game') },
      // La Bibliothèque se classe toute seule
      ...(state.screen === 'home' ? [{ title: t('arrange.open_home'), run: arrangeNow }] : [])
    ];
  }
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
      text: t('launch.mode.always_sub', { place: t('settings.cat.tv_image') }),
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
    case 'menu':
      return [game!.title, ''];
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
  const verb = { store: 'owned.install', menu: 'settings.choose' }[lm.kind!] || 'launch.mode.validate';
  const [title, sub] = launchQuestion(lm);
  document.getElementById('launchModeModal')!.setAttribute('aria-label', title);

  body!.innerHTML = `
    <div>
      <h2 class="setup-title" style="margin-top: 0;">${escapeHtml(title)}</h2>
      ${sub ? `<p class="setup-sub">${escapeHtml(sub)}</p>` : ''}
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
        ${padHintsHtml([['confirm', t(verb)]])}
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
  else if (current.kind === 'luna') await playOnLuna(current.game);
  else if (current.kind === 'xcloud') await playInCloud(current.game);
  else if (current.kind === 'gfn') await playOnGfn(current.game);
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
  else if (!isRunning(g) && needsMouse(g)) {
    openConfirmModal({
      title: t('admin.title', { title: g.title }),
      message: t('admin.launcher_mouse'),
      confirmLabel: t('hero.play'),
      isSafe: true,
      onConfirm: () => chooseWhere(g)
    });
  } else await chooseWhere(g);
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
