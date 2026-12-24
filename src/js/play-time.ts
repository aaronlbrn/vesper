/* Temps de jeu */
import { invokeBackend } from './backend.js';
import { formatMoment, formatPlayed, normalizeText } from './format.js';
import { renderGameHub } from './game-hub.js';
import { refreshGameFacts } from './home.js';
import { t } from './i18n.js';
import { refreshSettings } from './settings.js';
import { OWNER, state } from './state.js';
import type { PlayTime, Session } from './backend-types.js';
import type { Game } from './types.js';

/* Temps de jeu (play.rs) */

export async function loadPlayTime() {
  try {
    const play = await invokeBackend('play_time');
    if (!play) return;
    state.play = play;
    refreshGameFacts();
    if (state.gameHub.open) renderGameHub();
    if (state.settings.mode === 'profile') refreshSettings();
  } catch (_) {}
}

const nameKey = (title: string) => normalizeText(title).replace(/[^a-z0-9]/g, '');
// Playnite et les boutiques ne connaissent que le premier joueur
const isOwner = () => state.profile.id === OWNER;
interface MergedPlay {
  play: PlayTime | null;
  player: string | null;
  games: Game[] | null;
  list: Session[];
  /** Par jeu */
  seconds: Map<string, number>;
  last: Map<string, Session>;
}

let merged: MergedPlay = { play: null, player: null, games: null, list: [], seconds: new Map(), last: new Map() };

// Les parties de Vesper et celles notées par Playnite, rattachées au même jeu, sans compter deux fois la même
function mergedPlay() {
  if (merged.play === state.play && merged.games === state.games && merged.player === state.profile.id) return merged;
  const ids = new Map<string, string>(state.games.map((g) => [nameKey(g.title), g.id]));
  const own = state.play.sessions.filter((s) => (s.player || OWNER) === state.profile.id);
  const others = ((isOwner() && state.play.playnite) || [])
    .map((s) => ({ ...s, game_id: ids.get(nameKey(s.title)) || s.game_id }))
    .filter((s) => !own.some((o) => o.game_id === s.game_id && o.start < s.start + s.seconds && s.start < o.start + o.seconds));
  const list = [...own, ...others].sort((a, b) => a.start - b.start);
  const seconds = new Map<string, number>();
  const last = new Map<string, Session>();
  list.forEach((s) => {
    seconds.set(s.game_id, (seconds.get(s.game_id) || 0) + s.seconds);
    last.set(s.game_id, s);
  });
  merged = { play: state.play, player: state.profile.id, games: state.games, list, seconds, last };
  return merged;
}

/** Toutes les parties connues, de la plus ancienne à la plus récente */
export const allSessions = () => mergedPlay().list;
export const lastSession = (gameId: string) => mergedPlay().last.get(gameId) || null;
/** Dernière fois que le joueur en cours a lancé ce jeu, 0 si jamais */
export const lastPlayed = (game: Game) =>
  isOwner() ? game.last_played_unix || 0 : (lastSession(game.id) || { start: 0 }).start;

// Steam compte aussi ce qui est joué sans Vesper : le plus grand des deux est le bon
export function playedSeconds(gameId: string) {
  return Math.max(mergedPlay().seconds.get(gameId) || 0, (isOwner() && state.play.shops[gameId]) || 0);
}

export function playedThisWeek() {
  const since = Date.now() / 1000 - 7 * 24 * 3600;
  return allSessions().reduce((sum, s) => sum + (s.start >= since ? s.seconds : 0), 0);
}

export function getPlayTimeRows() {
  const { last } = mergedPlay();
  // Un jeu désinstallé garde son temps de jeu
  const gone = [...last.values()].filter((s) => !state.games.some((g) => g.id === s.game_id));
  return [...state.games, ...gone.map((s) => ({ id: s.game_id, title: s.title }) as Game)]
    .map((game) => ({ game, seconds: playedSeconds(game.id) }))
    .filter(({ seconds }) => seconds >= 60)
    .sort((a, b) => b.seconds - a.seconds)
    .map(({ game, seconds }) => {
      const session = last.get(game.id);
      return {
        label: game.title,
        hint: session ? t('playtime.last_session', { duration: formatPlayed(session.seconds), moment: formatMoment(session.start) }) : '',
        poster: game.cover_data_url || '',
        text: formatPlayed(seconds)
      };
    });
}
