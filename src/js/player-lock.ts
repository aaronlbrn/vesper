/* Le profil verrouillé, au démarrage et au réveil du PC : rien ne s'ouvre avant le code, sauf la veille, l'arrêt et le jeu d'où l'on vient */
import { finishArrange } from './arrange.js';
import { invokeBackend } from './backend.js';
import { closeViewer } from './clips.js';
import { closeConfirmModal } from './confirm.js';
import { closeKeyboard, padHintsHtml } from './controller-help.js';
import { closePrices } from './deal-prices.js';
import { escapeHtml } from './format.js';
import { closeGifts } from './free-games.js';
import { closeGalaxy } from './galaxy.js';
import { closeGameHub } from './game-hub.js';
import { closeGesture } from './gesture-recorder.js';
import { closeFilterDrawer } from './home.js';
import { t } from './i18n.js';
import { closeLaunchModeModal } from './launch.js';
import { closeLibraryModal } from './library.js';
import { setOverGame } from './over-game.js';
import { closePadTest } from './pad-test.js';
import { hasCode, newPad } from './player-code.js';
import { renderWho } from './players.js';
import { closeQuickMenu, powerOffLocked, returnUnder } from './quick-menu.js';
import { closeSettings, closeSettingsPicker } from './settings.js';
import { state } from './state.js';
import { closeShop, stopTrying } from './theme-shop.js';
import { closeTour } from './tour.js';
import { closeYear } from './year.js';
import type { GuideEvent } from './backend-types.js';

const SAME_WAKE_MS = 30000; // le même réveil est dit par la veille elle-même, par le moteur et par la page

let sleepLockAt = 0;
let openedAt = 0;
const waiting: (() => unknown)[] = [];

/** Tout ce qui passe devant « Qui joue ? », ou montrerait le profil une fois ouvert par un autre */
function closeScreens() {
  if (state.arrange) finishArrange();
  if (window.VesperKeyboard.isOpen()) closeKeyboard();
  if (state.viewer) closeViewer();
  if (state.confirmModal.open) closeConfirmModal(); // avant le menu : annuler peut le rouvrir
  if (state.launchModeModal.open) closeLaunchModeModal();
  if (state.libraryModal.open) closeLibraryModal();
  if (state.filterDrawer.open) closeFilterDrawer();
  if (state.tour.open) closeTour(false);
  if (state.year) closeYear();
  if (state.galaxy) closeGalaxy();
  if (state.shop) {
    stopTrying();
    closeShop();
  }
  if (state.padTest) closePadTest();
  if (state.gesture) closeGesture();
  if (state.gifts) closeGifts();
  if (state.dealSheet) closePrices();
  if (state.quickMenu.open) closeQuickMenu();
  if (state.settings.picker) closeSettingsPicker();
  if (state.settings.mode) closeSettings();
  if (state.gameHub.open) closeGameHub();
  (document.activeElement as HTMLElement | null)?.blur?.();
}

/** `choose` : le choix du joueur d'abord, au lieu du code de celui qui jouait. Faux s'il n'a pas de code */
export function lockPlayer({ choose = false, over = null as GuideEvent | null } = {}) {
  if (state.locked) return true;
  if (!hasCode(state.profile)) return false;
  const { quickMenu: menu, overGame } = state;
  // Le menu était ouvert sur le jeu ou sur le Bureau : on y reviendra
  const from = menu.open && (menu.fromGame || menu.fromDesktopOverlay)
    ? { title: menu.resumeTitle, over_game: overGame, desktop_overlay: Boolean(menu.fromDesktopOverlay), page: null }
    : null;
  closeScreens();
  if (state.overGame) setOverGame(false); // le jeu ne se voit plus derrière
  state.locked = true;
  const { id } = state.profile;
  state.who = {
    index: Math.max(0, state.players.findIndex((p) => p.id === id)),
    pad: choose ? null : newPad(id),
    power: null,
    over: over || from
  };
  renderWho();
  return true;
}

/** Le PC se réveille. `seenAt` : la dernière fois que la page l'a vu éveillé, un code tapé depuis suffit */
export function lockAfterSleep(seenAt = Infinity) {
  if (openedAt > seenAt || Date.now() - sleepLockAt < SAME_WAKE_MS) return;
  if (lockPlayer()) sleepLockAt = Date.now();
}

/** Tout de suite si rien n'est verrouillé, sinon une fois le profil ouvert */
export function onceOpen(run: () => unknown) {
  if (state.locked) waiting.push(run);
  else run();
}

export function unlocked() {
  if (!state.locked) return;
  state.locked = false;
  openedAt = Date.now();
  waiting.splice(0).forEach((run) => run());
}

/* Le bouton PS */

export const POWER = [
  { action: 'sleep', label: 'quick.power.sleep' },
  { action: 'shut_down', label: 'quick.power.shutdown' }
];

/** Il ramène au jeu ou au Bureau d'où l'on vient ; à l'accueil, il propose la veille et l'arrêt */
export async function lockedGuide() {
  const { who } = state;
  if (!who) return;
  if (who.over) {
    const { over } = who;
    who.over = null;
    renderWho();
    returnUnder(over);
    return;
  }
  who.power = who.power ? null : { index: 0, game: '' };
  renderWho();
  const { power } = who;
  if (!power) return;
  power.game = (await invokeBackend('resumable_game').catch(() => null)) || '';
}

/** Le bouton PS par-dessus un jeu ou le Bureau, verrouillé */
export function lockOver(over: GuideEvent) {
  if (!state.who) return;
  state.who.over = over;
  state.who.power = null;
  renderWho();
}

export function lockedPowerAction(action: string, index?: number) {
  const power = state.who!.power!;
  if (action === 'left' || action === 'right') {
    power.index = action === 'left' ? 0 : POWER.length - 1;
    renderWho();
  } else if (action === 'cancel') {
    state.who!.power = null;
    renderWho();
  } else if (action === 'confirm') {
    const chosen = POWER[index ?? power.index].action;
    state.who!.power = null;
    renderWho();
    powerOffLocked(chosen, power.game);
  }
}

export function lockedPowerHtml(index: number) {
  return `<h1>${escapeHtml(t('quick.power'))}</h1>
    <div class="who-power">${POWER.map(
      ({ label }, i) => `<button type="button" class="btn-secondary ${i === index ? 'focused-row' : ''}" data-who-power="${i}" tabindex="-1">${escapeHtml(t(label))}</button>`
    ).join('')}</div>
    <footer>${padHintsHtml([['confirm', t('settings.choose')], ['cancel', t('common.cancel')]])}</footer>`;
}
