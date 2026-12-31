/* Désinstallation d'un jeu : partagée entre Stockage, Options du jeu et Fiche du jeu */
import { invokeBackend } from './backend.js';
import { openConfirmModal } from './confirm.js';
import { showToast } from './feedback.js';
import { closeGameHub } from './game-hub.js';
import { t } from './i18n.js';
import { isRunning } from './launch.js';
import { expectChange, lookForGames } from './new-games.js';
import { closeSettings } from './settings.js';
import { hasTauri, state } from './state.js';

// Les boutiques qui savent retirer un jeu (stores/uninstall.rs). Ni les ROM, ni les jeux ajoutés à la main
const CAN_UNINSTALL = [
  'steam',
  'epic',
  'gog',
  'xbox',
  'ubisoft',
  'ea',
  'battlenet',
  'riot',
  'rockstar',
  'amazon',
  'hoyoplay',
  'publisher',
  'itch',
  'heroic'
];

export const TRASH_ICON =
  '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13M10 11v5M14 11v5"/></svg>';

type UninstallCandidate = {
  id?: string;
  game_id?: string;
  store_id?: string;
};

type UninstallTarget = {
  id?: string;
  game_id?: string;
  title: string;
  store_id: string;
  store_name?: string;
};

export function canUninstall(game: UninstallCandidate | null | undefined): boolean {
  if (!game || !game.store_id || !CAN_UNINSTALL.includes(game.store_id)) return false;
  const id = game.id ?? game.game_id ?? '';
  // Un jeu ajouté à Steam à la main n'a pas de numéro Steam : seul Steam sait le retirer
  if (game.store_id === 'steam') return /^steam:\d+$/.test(id);
  return true;
}

/** Confirme dans Vesper, puis retire le jeu (Xbox), lance son désinstalleur ou ouvre sa boutique */
export function askUninstall(target: UninstallTarget) {
  const gameId = target.id ?? target.game_id ?? '';
  if (!gameId) return;
  const full = state.games.find((g) => g.id === gameId);
  if (full && isRunning(full)) {
    showToast(t('uninstall.close_first', { name: target.title }), true);
    return;
  }
  const direct = target.store_id === 'xbox';
  const storeName = target.store_name || (direct ? 'Xbox' : target.store_id);
  openConfirmModal({
    title: t('storage.uninstall_title', { name: target.title }),
    message: direct ? t('uninstall.message_direct', { store: storeName }) : t('storage.uninstall_message'),
    confirmLabel: t('storage.uninstall'),
    onConfirm: async () => {
      if (!hasTauri) {
        showToast(t('uninstall.preview', { name: target.title }));
        return;
      }
      if (direct) showToast(t('uninstall.in_progress', { name: target.title }));
      try {
        const opened = await invokeBackend('uninstall_game', { gameId });
        expectChange();
        if (opened === 'removed') {
          showToast(t('uninstall.done', { name: target.title }), false, { kind: 'success' });
          if (state.settings.mode === 'game' && state.settings.gameId === gameId) closeSettings();
          if (state.gameHub.open && state.gameHub.gameId === gameId) closeGameHub({ covered: true });
          await lookForGames(Date.now(), true);
        } else if (opened === 'store') {
          showToast(t('storage.uninstall_in_store', { store: storeName }));
        }
      } catch (err) {
        showToast(String(err), true);
      }
    }
  });
}
