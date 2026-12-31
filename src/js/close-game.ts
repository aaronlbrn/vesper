/* Fermer le jeu ouvert : à côté de Reprendre, dans la barre du haut ou depuis le Centre de contrôle */
import { invokeBackend } from './backend.js';
import { openConfirmModal } from './confirm.js';
import { setBusy, showToast } from './feedback.js';
import { renderGameHub } from './game-hub.js';
import { renderStage } from './home.js';
import { t } from './i18n.js';
import { hasTauri, state } from './state.js';
import type { ConfirmOptions } from './types.js';

type Ask = (options: ConfirmOptions & { onConfirm: () => unknown }) => unknown;

/** Le jeu ou l'application que Vesper a ouvert, tant qu'il l'est */
export const openTitle = () => state.tvStatus?.active_game_title || null;

/** `ask` : la question posée par-dessus un jeu doit pouvoir ramener au menu. `force` : il a déjà résisté.
    `media` : une application du Multimédia, peut-être derrière ce qui est au premier plan */
export function askToClose(title = openTitle(), ask: Ask = openConfirmModal, force = false, media = false) {
  if (!title) return;
  ask({
    title: force ? t('quick.close.still_open', { title }) : t('quick.close.title', { title }),
    message: force ? t('quick.close.force_msg') : media ? '' : t('quick.close.normal_msg'),
    confirmLabel: force ? t('quick.close.force_btn') : media ? t('header.close_running', { title }) : t('quick.close_game'),
    onConfirm: () => closeGame(title, ask, force, media)
  });
}

export async function closeGame(title: string, ask: Ask = openConfirmModal, force = false, media = false) {
  if (!hasTauri) {
    showToast(t('quick.close.simulated'));
    return;
  }
  setBusy(t('quick.close.closing', { title }));
  let closed: boolean | null = false;
  try {
    closed = await invokeBackend('close_game', media ? { force, title } : { force });
  } catch (err) {
    showToast(String(err), true);
    return;
  } finally {
    setBusy(null);
  }
  if (!closed) {
    askToClose(title, ask, true, media);
    return;
  }
  // Sur la télé, le moteur annonce lui-même la fin de ce qu'il suit, et de rien d'autre
  const told = state.tvStatus?.tv_mode_active && title === openTitle();
  forget(title);
  if (!told) showToast(t('quick.close.closed', { title }), false, { kind: 'success' });
}

/** Le moteur le dira aussi, quelques secondes plus tard */
function forget(title: string) {
  if (state.quickMenu.resumeTitle === title) state.quickMenu.resumeTitle = null;
  if (openTitle() !== title) return;
  state.tvStatus.active_game_title = null;
  renderStage();
  if (state.gameHub.open) renderGameHub();
}
