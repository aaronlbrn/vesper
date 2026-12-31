/* Droits administrateur : Windows demande une seule fois, puis plus jamais pour ce jeu (admin_games.rs) */
import { invokeBackend } from './backend.js';
import { openConfirmModal } from './confirm.js';
import { setBusy, showToast } from './feedback.js';
import { t } from './i18n.js';
import { renderSettings } from './settings.js';
import { hasTauri, state } from './state.js';
import type { Game } from './types.js';

/** Lancé par Vesper, et non par sa boutique : c'est alors à lui que Windows pose la question */
export const isDirect = (game: Game) => hasTauri && Boolean(game.launch_target && game.launch_target.kind === 'executable');

async function readAccess(game: Game) {
  const access = isDirect(game) ? await invokeBackend('admin_access', { gameId: game.id }).catch(() => null) : null;
  state.adminAccess = { id: game.id, ...access };
  return state.adminAccess;
}

/** Windows va poser sa question au lancement, et on peut l'éviter pour les prochaines fois */
export async function willAskWindows(game: Game) {
  const { needed, allowed, possible } = await readAccess(game);
  return Boolean(needed && possible && !allowed);
}

/** « Jouer » se trouve dans un launcher où Windows bloque la manette. À lire après `willAskWindows` */
export const needsMouse = (game: Game) => state.adminAccess?.id === game.id && Boolean(state.adminAccess.mouse_only);

/** Vrai si c'est fait. Refuser dans la fenêtre de Windows ne change rien */
export async function setAdminAccess(game: Game, allowed: boolean) {
  setBusy(t('admin.waiting'));
  try {
    state.adminAccess = { id: game.id, ...(await invokeBackend('set_admin_access', { gameId: game.id, allowed })) };
    return true;
  } catch (err) {
    showToast(String(err), true);
    return false;
  } finally {
    setBusy(null);
  }
}

/** Options du jeu. Rien pour un jeu lancé par sa boutique, ni sans compte administrateur */
export function getAdminRows(game: Game) {
  if (!isDirect(game)) return [];
  const redraw = () => state.settings.mode && renderSettings();
  const known = state.adminAccess;
  if (!known || known.id !== game.id) {
    readAccess(game).then(redraw);
    return [];
  }
  if (!known.possible) return [];
  const change = async (allowed: boolean) => {
    await setAdminAccess(game, allowed);
    redraw();
  };
  return [
    {
      id: 'admin',
      label: t('admin.always'),
      hint: t(known.needed || known.allowed ? 'admin.row_hint' : 'admin.row_hint_unneeded'),
      toggle: true,
      value: known.allowed,
      run: () => {
        if (known.allowed) return change(false);
        openConfirmModal({
          title: t('admin.title', { title: game.title }),
          message: `${t('admin.trust')} ${t('admin.how')}`,
          confirmLabel: t('admin.always'),
          onConfirm: () => change(true)
        });
      }
    }
  ];
}
