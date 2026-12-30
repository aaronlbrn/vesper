/* Xbox Cloud Gaming (xcloud.rs) : les jeux que l'abonnement laisse jouer en ligne, dans une fenêtre du navigateur.
   La formule est lue dans l'application Xbox, avec le Game Pass : sans elle, rien ne se voit et rien n'est demandé */
import { invokeBackend } from './backend.js';
import { showToast } from './feedback.js';
import { formatPlayed } from './format.js';
import { plainName } from './game-pass.js';
import { compareText, isEmulated, isFavorite } from './games.js';
import { renderStage } from './home.js';
import { t } from './i18n.js';
import { playedSeconds } from './play-time.js';
import { hasTauri, state } from './state.js';
import type { CloudEntry, Game, PassEntry } from './types.js';
import type { PassGame } from './backend-types.js';

export const CLOUD_TAB = 'xcloud';
// « PC Game Pass » ne donne pas accès au cloud
const CLOUD_PLANS = ['essential', 'premium', 'ultimate'];

export const planHasCloud = () => CLOUD_PLANS.includes(state.passPlan!);
const cloudShown = () => planHasCloud() && state.globalProfile.show_xcloud !== false;
export const onCloudTab = () => state.screen === 'library' && state.activeFilter === CLOUD_TAB;

// « EA SPORTS FC 26 pour Xbox Series X|S » : sur PC, le même jeu ne dit pas sa console
const CONSOLE = /[\s([–-]*(?:\b(?:pour|sur|for|on|para|en|für|auf|per|su)\s+)?\bxbox (?:one|series)\b.*$/i;
const nameOnPc = (title: string) => plainName(title.replace(CONSOLE, ''));

let known: { from: PassGame[] | null; games: Game[] | null; plan: string | null; list: CloudEntry[] } = { from: null, games: null, plan: null, list: [] };

/** Les jeux de la formule, par nom. Un jeu déjà installé reste là : `installed` le dit */
export function getCloudGames(): CloudEntry[] {
  if (!cloudShown()) return [];
  const { cloudGames: from, games, passPlan: plan } = state;
  if (known.from !== from || known.games !== games || known.plan !== plan) {
    const installed = new Set(games.filter((g) => !isEmulated(g)).map((g) => plainName(g.title)));
    const ids = new Set(games.map((g) => g.id));
    const list = from
      .filter((g) => g.plans.includes(plan!))
      .map((g) => ({
        id: `xcloud:${g.id}`,
        store_id: CLOUD_TAB,
        store_name: 'Xbox Cloud Gaming',
        title: g.title,
        cover_data_url: g.cover,
        hero_data_url: g.hero,
        details: { genres: g.genres, year: g.year, developer: g.developer, pegi: g.pegi, description: g.description, local_coop: g.local_coop },
        installed: Boolean(g.package && ids.has(`xbox:${g.package}`)) || installed.has(nameOnPc(g.title))
      }))
      .sort((a, b) => compareText(a.title, b.title));
    known = { from, games, plan, list };
  }
  return known.list;
}

/** Ce que montre l'onglet, avec son filtre */
export const filteredCloudGames = () => (state.cloudFilters.show === 'favorites' ? getCloudGames().filter((g) => isFavorite(g.id)) : getCloudGames());

/** Ce jeu du Game Pass, à jouer sans l'installer. `undefined` : la formule ne le permet pas */
export const cloudCopy = ({ pass }: Pick<PassEntry, 'pass'>) => getCloudGames().find((g) => g.id === `xcloud:${pass.id}`);

/** Le nom de la partie en cours (commands/xcloud.rs) : un jeu installé peut porter le même titre */
export const cloudTitle = ({ title }: Pick<Game, 'title'>) => `${title} (Xbox Cloud)`;
export const isCloudRunning = (game: Pick<Game, 'title'>) => (state.tvStatus || {}).active_game_title === cloudTitle(game);

/** Sous le titre */
export function cloudLine(game: CloudEntry) {
  const played = playedSeconds(game.id);
  return ['Xbox Cloud Gaming', game.installed && t('luna.installed'), played >= 60 && t('home.played_time', { time: formatPlayed(played) })]
    .filter(Boolean)
    .join(' · ');
}

let lastLoad = 0;

/** Suit la lecture de l'abonnement (loadPassGames). `loud` : l'utilisateur vient de le demander, un échec se dit */
export async function loadCloudGames(loud = false) {
  if (!hasTauri) return;
  const load = ++lastLoad;
  if (!cloudShown()) {
    state.cloudGames = [];
    if (state.activeFilter === CLOUD_TAB) state.activeFilter = 'all'; // son onglet n'existe plus
    renderStage();
    return;
  }
  try {
    const games = await invokeBackend('xcloud_games');
    if (load !== lastLoad || !cloudShown()) return;
    state.cloudGames = games || [];
    if (!state.cloudGames.length && state.activeFilter === CLOUD_TAB) state.activeFilter = 'all';
    renderStage();
  } catch (err) {
    if (loud && load === lastLoad) showToast(String(err), true); // sinon la liste d'avant reste
  }
}
