/* Jeux possédés mais pas installés (owned.rs) : onglet « À installer » de la bibliothèque */
import { invokeBackend } from './backend.js';
import { showToast } from './feedback.js';
import { normalizeText } from './format.js';
import { plainName } from './game-pass.js';
import { compareText, isEmulated } from './games.js';
import { renderStage } from './home.js';
import { t } from './i18n.js';
import { pointerHelpText } from './quick-menu.js';
import { state } from './state.js';
import type { OwnedGame, StoreSummary } from './backend-types.js';
import type { Game, MissingGame } from './types.js';

export const OWNED_TAB = 'owned';
export const onOwnedTab = () => state.screen === 'library' && state.activeFilter === OWNED_TAB;

// Les boutiques n'écrivent pas un nom de la même façon : « PAYDAY 2 », « Apex Legends™ »
export const sameName = (title: string) => normalizeText(title).replace(/[^\p{L}\p{N}]+/gu, '') || title;

// Demandée plusieurs fois par affichage : la liste n'est refaite que si l'une des deux autres change
let missing: { owned: OwnedGame[] | null; games: Game[] | null; list: MissingGame[]; stores: StoreSummary[] } = { owned: null, games: null, list: [], stores: [] };

function findMissing() {
  const { ownedGames: owned, games } = state;
  if (missing.owned !== owned || missing.games !== games) {
    const ids = new Set(games.map((g) => g.id));
    const installed = new Set(games.filter((g) => !isEmulated(g)).map((g) => sameName(g.title)));
    const byName = new Map<string, MissingGame>();
    // Steam, Epic, GOG : toujours dans l'ordre où Vesper les lit
    const stores = new Map(owned.map((copy) => [copy.store_id, { id: copy.store_id, name: copy.store_name, count: 0 }]));
    for (const copy of owned) {
      const name = sameName(copy.title);
      if (ids.has(copy.id) || installed.has(name)) continue;
      const known = byName.get(name);
      if (known) {
        known.copies.push(copy);
        known.cover_data_url = known.cover_data_url || copy.cover_data_url;
      } else byName.set(name, { ...copy, copies: [copy] });
    }
    const list = [...byName.values()].sort((a, b) => compareText(a.title, b.title));
    list.forEach((game) => storeCopies(game).forEach((copy) => (stores.get(copy.store_id)!.count += 1)));
    missing = { owned, games, list, stores: [...stores.values()].filter((s) => s.count) };
  }
  return missing;
}

/** Une jaquette par jeu, avec toutes ses `copies`. Installé par une boutique, il n'est plus à installer par une autre */
export const getMissingGames = () => findMissing().list;

/** Les boutiques de l'onglet, avec leur nombre de jeux */
export const ownedStores = () => findMissing().stores;

/** La boutique choisie dans les filtres, tant qu'il y en a d'autres */
export function chosenOwnedStore() {
  const stores = ownedStores();
  return (stores.length > 1 && stores.find((s) => s.id === state.ownedStore)) || null;
}

/** Un exemplaire par boutique */
export const storeCopies = (game: Pick<MissingGame, 'copies'>) =>
  game.copies.filter((copy, i) => game.copies.findIndex((c) => c.store_id === copy.store_id) === i);

export const storeNames = (game: Pick<MissingGame, 'copies'>) => storeCopies(game).map((copy) => copy.store_name).join(' / ');

// Le programme qui garde la liste des jeux sur ce PC
const LIBRARY_OF: Record<string, string> = { epic: 'Epic Games Launcher', gog: 'GOG Galaxy' };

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

let mine: { owned: OwnedGame[] | null; games: Game[] | null; ids: Set<string>; names: Set<string> } = { owned: null, games: null, ids: new Set(), names: new Set() };

/** Ce jeu d'une boutique est-il déjà à soi, installé ou non, là ou ailleurs ? */
export function isMine({ id, title }: { id: string; title: string }) {
  const { ownedGames: owned, games } = state;
  if (mine.owned !== owned || mine.games !== games) {
    const all = [...games.filter((g) => !isEmulated(g)), ...owned];
    mine = { owned, games, ids: new Set(all.map((g) => g.id)), names: new Set(all.map((g) => plainName(g.title))) };
  }
  return mine.ids.has(id) || mine.names.has(plainName(title));
}

let lastLoad = 0;
let reading: Promise<void> = Promise.resolve();

/** Une fois la dernière lecture finie, réussie ou non */
export const whenOwnedKnown = () => reading;

/** Les noms viennent dans la langue de Vesper : à redemander quand elle change */
export const loadOwnedGames = () => (reading = readOwnedGames());

async function readOwnedGames() {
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
export async function installOwnedGame(game: Game) {
  if (state.batchMode) return;
  const withPad = state.usingPad;
  try {
    await invokeBackend('install_owned_game', { gameId: game.id, withPad });
    showToast(t('owned.opening', { title: game.title, store: game.store_name, help: withPad ? pointerHelpText() : '' }).trim(), false, { kind: 'update' });
  } catch (err) {
    showToast(String(err), true);
  }
}
