/* Jeux possédés mais pas installés (steam_owned.rs) : onglet « À installer » de la bibliothèque */
import { invokeBackend } from './backend.js';
import { showToast } from './feedback.js';
import { normalizeText } from './format.js';
import { compareText, isEmulated } from './games.js';
import { renderStage } from './home.js';
import { t } from './i18n.js';
import { pointerHelpText } from './quick-menu.js';
import { state } from './state.js';

export const OWNED_TAB = 'owned';
export const onOwnedTab = () => state.screen === 'library' && state.activeFilter === OWNED_TAB;

// Demandée plusieurs fois par affichage : la liste n'est refaite que si l'une des deux autres change
let missing = { owned: null, games: null, list: [] };

/** Un jeu déjà installé par une autre boutique n'est pas à installer non plus */
export function getMissingGames() {
  const { ownedGames: owned, games } = state;
  if (missing.owned !== owned || missing.games !== games) {
    const ids = new Set(games.map((g) => g.id));
    const titles = new Set(games.filter((g) => !isEmulated(g)).map((g) => normalizeText(g.title)));
    const list = owned
      .filter((g) => !ids.has(g.id) && !titles.has(normalizeText(g.title)))
      .sort((a, b) => compareText(a.title, b.title));
    missing = { owned, games, list };
  }
  return missing.list;
}

// Le programme qui garde la liste des jeux sur ce PC
const LIBRARY_OF = { epic: 'Epic Games Launcher', gog: 'GOG Galaxy' };

/** Des jeux de cette boutique sont installés, mais sa liste n'est pas sur ce PC : l'onglet le dit */
export function renderOwnedNote() {
  const note = document.getElementById('ownedNote');
  if (!note) return;
  const unknown = onOwnedTab()
    ? Object.keys(LIBRARY_OF).filter(
        (id) => state.games.some((g) => g.store_id === id) && !state.ownedGames.some((g) => g.store_id === id)
      )
    : [];
  note.hidden = !unknown.length;
  note.textContent = unknown.map((id) => t('owned.no_list', { launcher: LIBRARY_OF[id] })).join(' ');
}

let lastLoad = 0;

/** Les noms viennent dans la langue de Vesper : à redemander quand elle change */
export async function loadOwnedGames() {
  const load = ++lastLoad;
  try {
    const owned = await invokeBackend('owned_games');
    if (load !== lastLoad) return;
    state.ownedGames = owned || [];
    renderStage();
  } catch (_) {
    // Déjà dans le journal : la liste d'avant reste
  }
}

/** La boutique demande où installer le jeu : sa fenêtre passe devant Vesper */
export async function installOwnedGame(game) {
  if (state.batchMode) return;
  const withPad = state.usingPad;
  try {
    await invokeBackend('install_owned_game', { gameId: game.id, withPad });
    showToast(t('owned.opening', { title: game.title, store: game.store_name, help: withPad ? pointerHelpText() : '' }).trim());
  } catch (err) {
    showToast(String(err), true);
  }
}
