/* GeForce NOW (gfn.rs) : les jeux que l'on possède déjà, joués sur un PC de NVIDIA dans son application. L'onglet n'est
   là que si on le demande dans Réglages → Jeux et stockage, et si l'application est sur ce PC */
import { invokeBackend } from './backend.js';
import { showToast } from './feedback.js';
import { formatPlayed } from './format.js';
import { compareText, isEmulated, isFavorite } from './games.js';
import { renderStage } from './home.js';
import { t } from './i18n.js';
import { whenOwnedKnown } from './owned.js';
import { playedSeconds } from './play-time.js';
import { hasTauri, state } from './state.js';
import { cloudCopy } from './xcloud.js';
import type { CloudEntry, Game, VisibleItem } from './types.js';
import type { GfnMatch, OwnedGame } from './backend-types.js';

export const GFN_TAB = 'gfn';

const gfnShown = () => state.gfnInstalled && state.globalProfile.show_gfn === true;
export const onGfnTab = () => state.screen === 'library' && state.activeFilter === GFN_TAB;

interface GfnEntry extends CloudEntry {
  /** Les exemplaires du joueur, installés ou non */
  owned: string[];
}

let known: { from: GfnMatch[] | null; games: Game[] | null; owned: OwnedGame[] | null; list: GfnEntry[] } = { from: null, games: null, owned: null, list: [] };

/** Les jeux du joueur que GeForce NOW sait lancer, par nom. Un jeu déjà installé reste là : `installed` le dit */
export function getGfnGames(): GfnEntry[] {
  if (!gfnShown()) return [];
  const { gfnGames: from, games, ownedGames: owned } = state;
  if (known.from !== from || known.games !== games || known.owned !== owned) {
    const installed = new Map(games.map((g) => [g.id, g]));
    const toInstall = new Map(owned.map((g) => [g.id, g]));
    const list = from
      .filter((g) => g.owned.some((id) => (installed.has(id) ? !installed.get(id)!.hidden : toInstall.has(id))))
      .map((g) => {
        const here = g.owned.map((id) => installed.get(id)).find((game) => game);
        const cover = here && !here.cover_missing ? here.cover_data_url : null;
        return {
          id: g.id,
          store_id: GFN_TAB,
          store_name: 'GeForce NOW',
          title: g.title,
          // Les images choisies par le joueur d'abord
          cover_data_url: cover || g.cover,
          hero_data_url: (here && here.hero_data_url) || g.hero,
          details: (here && here.details) || {},
          installed: Boolean(here),
          owned: g.owned
        };
      })
      .sort((a, b) => compareText(a.title, b.title));
    known = { from, games, owned, list };
  }
  return known.list;
}

/** Ce que montre l'onglet, avec son filtre */
export const filteredGfnGames = () => (state.gfnFilters.show === 'favorites' ? getGfnGames().filter((g) => isFavorite(g.id)) : getGfnGames());

/** Ce jeu, installé ou non, à jouer sur GeForce NOW. `undefined` : il n'y est pas */
export function gfnCopy({ id, copies = [] }: Pick<Game, 'id' | 'copies'>) {
  const ids = [id, ...copies.map((copy) => copy.id)];
  return getGfnGames().find((g) => g.owned.some((own) => ids.includes(own)));
}

/** Un jeu à installer, ou du Game Pass, qui se joue aussi en ligne : le bouton à côté d'« Installer » */
export function onlineCopy(item: VisibleItem | null | undefined): { kind: 'xcloud' | 'gfn'; game: CloudEntry; label: string } | null {
  if (!item || (item.kind !== 'pass' && item.kind !== 'owned')) return null;
  const cloud = item.kind === 'pass' && cloudCopy(item.game);
  if (cloud) return { kind: 'xcloud', game: cloud, label: t('xcloud.play') };
  const gfn = gfnCopy(item.game);
  return gfn ? { kind: 'gfn', game: gfn, label: t('gfn.play') } : null;
}

/** Le nom de la partie en cours (commands/gfn.rs) : un jeu installé peut porter le même titre */
export const gfnTitle = ({ title }: Pick<Game, 'title'>) => `${title} (GeForce NOW)`;
export const isGfnRunning = (game: Pick<Game, 'title'>) => (state.tvStatus || {}).active_game_title === gfnTitle(game);

/** Sous le titre */
export function gfnLine(game: CloudEntry) {
  const played = playedSeconds(game.id);
  return ['GeForce NOW', game.installed && t('luna.installed'), played >= 60 && t('home.played_time', { time: formatPlayed(played) })]
    .filter(Boolean)
    .join(' · ');
}

let lastLoad = 0;

/** `loud` : l'utilisateur vient de le demander, le résultat se dit */
export async function loadGfnGames(loud = false) {
  if (!hasTauri) return;
  const load = ++lastLoad;
  const installed = await invokeBackend('gfn_installed').catch(() => false);
  if (load !== lastLoad) return;
  state.gfnInstalled = Boolean(installed);
  const leave = () => {
    if (state.activeFilter === GFN_TAB) state.activeFilter = 'all'; // son onglet n'existe plus
    renderStage();
  };
  if (!gfnShown()) {
    state.gfnGames = [];
    leave();
    return;
  }
  if (loud) showToast(t('gfn.searching'));
  await whenOwnedKnown();
  // Un jeu renommé dans Vesper garde son vrai nom dans la liste de sa boutique : les deux sont envoyés
  const owned = [...state.games.filter((g) => !isEmulated(g)), ...state.ownedGames].map(({ id, title }) => ({ id, title }));
  try {
    const games = await invokeBackend('gfn_games', { owned });
    if (load !== lastLoad || !gfnShown()) return;
    state.gfnGames = games || [];
    const count = getGfnGames().length;
    if (count) renderStage();
    else leave();
    if (loud) showToast(count ? t('gfn.found', { count }) : t('gfn.none'), false, { kind: count ? 'success' : 'info' });
  } catch (err) {
    if (loud && load === lastLoad) showToast(String(err), true); // sinon la liste d'avant reste
  }
}
