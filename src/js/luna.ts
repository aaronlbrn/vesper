/* Amazon Luna (luna.rs) : ses jeux, lus sur son site public, et joués dans une fenêtre du navigateur. Rien sur le PC
   ne dit qui est abonné : l'onglet n'est là que si on le demande dans Réglages → Jeux et stockage */
import { invokeBackend } from './backend.js';
import { showToast } from './feedback.js';
import { formatPlayed } from './format.js';
import { plainName } from './game-pass.js';
import { compareText, isEmulated, isFavorite } from './games.js';
import { renderStage } from './home.js';
import { t } from './i18n.js';
import { playedSeconds } from './play-time.js';
import { hasTauri, state } from './state.js';
import type { Game, LunaEntry } from './types.js';
import type { LunaGame } from './backend-types.js';

export const LUNA_TAB = 'luna';

const lunaShown = () => state.globalProfile.show_luna === true;
export const onLunaTab = () => state.screen === 'library' && state.activeFilter === LUNA_TAB;

let known: { from: LunaGame[] | null; games: Game[] | null; list: LunaEntry[] } = { from: null, games: null, list: [] };

/** Tous les jeux de Luna, par nom. Un jeu déjà installé reste là : `installed` le dit */
export function getLunaGames(): LunaEntry[] {
  if (!lunaShown()) return [];
  const { lunaGames: from, games } = state;
  if (known.from !== from || known.games !== games) {
    const installed = new Set(games.filter((g) => !isEmulated(g)).map((g) => plainName(g.title)));
    const list = from
      .map((luna) => ({
        id: `luna:${luna.id}`,
        store_id: LUNA_TAB,
        store_name: 'Amazon Luna',
        title: luna.title,
        cover_data_url: luna.cover,
        hero_data_url: luna.hero,
        details: { description: luna.description },
        installed: installed.has(plainName(luna.title)),
        luna
      }))
      .sort((a, b) => compareText(a.title, b.title));
    known = { from, games, list };
  }
  return known.list;
}

/** Ce que montre l'onglet, avec son filtre */
export const filteredLunaGames = () => (state.lunaFilters.show === 'favorites' ? getLunaGames().filter((g) => isFavorite(g.id)) : getLunaGames());

/** Le nom de la partie en cours (commands/luna.rs) : un jeu installé peut porter le même titre */
export const lunaTitle = ({ title }: Pick<Game, 'title'>) => `${title} (Luna)`;
export const isLunaRunning = (game: Pick<Game, 'title'>) => (state.tvStatus || {}).active_game_title === lunaTitle(game);

/** Sous le titre */
export function lunaLine(game: Pick<LunaEntry, 'id' | 'installed'>) {
  const played = playedSeconds(game.id);
  return ['Amazon Luna', game.installed && t('luna.installed'), played >= 60 && t('home.played_time', { time: formatPlayed(played) })]
    .filter(Boolean)
    .join(' · ');
}

let lastLoad = 0;

/** `loud` : l'utilisateur vient de le demander, le résultat se dit */
export async function loadLunaGames(loud = false) {
  if (!hasTauri) return;
  const load = ++lastLoad;
  if (!lunaShown()) {
    state.lunaGames = [];
    if (state.activeFilter === LUNA_TAB) state.activeFilter = 'all'; // son onglet n'existe plus
    renderStage();
    return;
  }
  if (loud) showToast(t('luna.searching'));
  try {
    const games = await invokeBackend('luna_games');
    if (load !== lastLoad || !lunaShown()) return;
    state.lunaGames = games || [];
    renderStage();
    if (loud) showToast(t('luna.found', { count: state.lunaGames.length }), false, { kind: 'success' });
  } catch (err) {
    if (loud && load === lastLoad) showToast(String(err), true); // sinon la liste d'avant reste
  }
}
