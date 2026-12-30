/* Temps de jeu */
import { awayGame, playedAway } from './away.js';
import { invokeBackend } from './backend.js';
import { formatMoment, formatPlayed } from './format.js';
import { renderGameHub } from './game-hub.js';
import { refreshGameFacts } from './home.js';
import { t } from './i18n.js';
import { sameName } from './owned.js';
import { refreshSettings } from './settings.js';
import { OWNER, state } from './state.js';
import type { OwnedGame, PlayTime, Session } from './backend-types.js';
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

// Playnite et les boutiques ne connaissent que le premier joueur
const isOwner = () => state.profile.id === OWNER;

interface StorePart {
  store: string;
  seconds: number;
}

interface StorePlay {
  total: number;
  parts: StorePart[];
}

interface MergedPlay {
  play: PlayTime | null;
  player: string | null;
  games: Game[] | null;
  owned: OwnedGame[] | null;
  list: Session[];
  last: Map<string, Session>;
  times: Map<string, StorePlay>;
}

let merged: MergedPlay = { play: null, player: null, games: null, owned: null, list: [], last: new Map(), times: new Map() };

// Les parties de Vesper et celles notées par Playnite, rattachées au même jeu, sans compter deux fois la même
function mergedPlay() {
  if (merged.play === state.play && merged.games === state.games && merged.owned === state.ownedGames && merged.player === state.profile.id) return merged;
  const ids = new Map<string, string>(state.games.map((g) => [sameName(g.title), g.id]));
  const own = state.play.sessions.filter((s) => (s.player || OWNER) === state.profile.id);
  const others = ((isOwner() && state.play.playnite) || [])
    .map((s) => ({ ...s, game_id: ids.get(sameName(s.title)) || s.game_id }))
    .filter((s) => !own.some((o) => o.game_id === s.game_id && o.start < s.start + s.seconds && s.start < o.start + o.seconds));
  const list = [...own, ...others].sort((a, b) => a.start - b.start);
  const last = new Map<string, Session>();
  list.forEach((s) => last.set(s.game_id, s));
  merged = { play: state.play, player: state.profile.id, games: state.games, owned: state.ownedGames, list, last, times: timesByGame(list) };
  return merged;
}

/** Toutes les parties connues, de la plus ancienne à la plus récente */
export const allSessions = () => mergedPlay().list;
export const lastSession = (gameId: string) => mergedPlay().last.get(gameId) || null;
/** Dernière fois que le joueur en cours a lancé ce jeu, 0 si jamais */
export const lastPlayed = (game: Game) =>
  isOwner() ? game.last_played_unix || 0 : (lastSession(game.id) || { start: 0 }).start;

// Les noms courts des boutiques dont le temps s'additionne
const STORE_NAMES: Record<string, string> = {
  steam: 'Steam', epic: 'Epic', gog: 'GOG', xbox: 'Xbox', ubisoft: 'Ubisoft', ea: 'EA', rockstar: 'Rockstar', battlenet: 'Battle.net',
  riot: 'Riot', amazon: 'Amazon', itch: 'itch.io', hoyoplay: 'HoYoPlay', heroic: 'Heroic', prism: 'Prism', lunar: 'Lunar', luna: 'Luna'
};
// Vendus aussi par Steam et Epic, leurs jeux passent toujours par eux : ce sont les mêmes heures
const RESOLD = ['steam', 'epic'];
const RESELLERS = ['ubisoft', 'ea', 'rockstar', 'heroic'];
const NOTHING: StorePlay = { total: 0, parts: [] };

// Xbox compte aussi ce qui est joué dans son cloud : ce sont les mêmes heures
const storeOf = (gameId: string) => gameId.split(':')[0].replace(/^xcloud$/, 'xbox');
// Un jeu émulé n'est pas forcément celui qui porte le même nom sur PC
// Une partie en ligne se nomme « Alan Wake 2 (Luna) » ou « Avowed (Xbox Cloud) », voir luna.ts et xcloud.ts
const gameKey = (id: string, title: string) => (storeOf(id) === 'emu' ? id : sameName(/^(?:luna|xcloud):/.test(id) ? title.replace(/ \((?:Luna|Xbox Cloud)\)$/, '') : title));

function addStores(times: Map<string, number>): StorePlay {
  const sum = (parts: StorePart[]) => parts.reduce((all, p) => all + p.seconds, 0);
  const all: StorePart[] = [...times].map(([store, seconds]) => ({ store, seconds }));
  const known = all.filter((p) => STORE_NAMES[p.store]);
  const pick = (stores: string[]) => known.filter((p) => stores.includes(p.store));
  // Le plus grand des deux côtés, jamais leur somme
  const same = [pick(RESOLD), ...RESELLERS.map((store) => pick([store]))].reduce((a, b) => (sum(b) > sum(a) ? b : a));
  const parts = [...same, ...known.filter((p) => !RESOLD.includes(p.store) && !RESELLERS.includes(p.store))];
  const total = sum(parts);
  // D'origine inconnue (ajout manuel, émulateur) : peut-être les mêmes heures
  const unknown = Math.max(0, ...all.filter((p) => !STORE_NAMES[p.store]).map((p) => p.seconds));
  return unknown > total ? { total: unknown, parts: [] } : { total, parts: parts.sort((a, b) => b.seconds - a.seconds) };
}

// Le même jeu dans deux boutiques n'a qu'un temps, le même pour ses deux exemplaires
function timesByGame(list: Session[]): Map<string, StorePlay> {
  const keys = new Map<string, string>(list.map((s) => [s.game_id, gameKey(s.game_id, s.title)]));
  // Pas installés : possédés, ou connus par le temps qu'une boutique a compté
  Object.entries(playedAway()).forEach(([id, title]) => keys.set(id, gameKey(id, title)));
  state.ownedGames.forEach((g) => keys.set(g.id, gameKey(g.id, g.title)));
  state.games.forEach((g) => keys.set(g.id, gameKey(g.id, g.title)));
  const shops = isOwner() ? state.play.shops : {};
  Object.keys(shops).forEach((id) => keys.has(id) || keys.set(id, id));

  const byKey = new Map<string, Map<string, number>>([...keys.values()].map((key) => [key, new Map()]));
  list.forEach((s) => {
    const times = byKey.get(keys.get(s.game_id)!)!;
    times.set(storeOf(s.game_id), (times.get(storeOf(s.game_id)) || 0) + s.seconds);
  });
  // La boutique compte aussi ce qui est joué sans Vesper : le plus grand des deux est le bon
  Object.entries(shops).forEach(([id, stores]) => {
    const times = byKey.get(keys.get(id)!)!;
    Object.entries(stores).forEach(([store, seconds]) => times.set(store, Math.max(times.get(store) || 0, seconds)));
  });
  const totals = new Map<string, StorePlay>([...byKey].map(([key, times]) => [key, addStores(times)]));
  return new Map<string, StorePlay>([...keys].map(([id, key]) => [id, totals.get(key)!]));
}

/** Le temps de toutes les boutiques réunies, et la part de chacune, la plus grande d'abord */
export const playedByStore = (gameId: string) => mergedPlay().times.get(gameId) || NOTHING;
export const playedSeconds = (gameId: string) => playedByStore(gameId).total;

/** « Xbox 3 665 h · Epic 2 257 h », vide quand une seule boutique a compté */
export function storeTimesText(gameId: string) {
  const parts = playedByStore(gameId).parts.filter((p) => p.seconds >= 60);
  return parts.length > 1 ? parts.map((p) => `${STORE_NAMES[p.store]} ${formatPlayed(p.seconds)}`).join(' · ') : '';
}

/** Les parties de ce jeu, toutes boutiques réunies, de la plus ancienne à la plus récente */
export function gameSessions(game: Pick<Game, 'id' | 'title'>) {
  const key = gameKey(game.id, game.title);
  return allSessions().filter((s) => s.game_id === game.id || gameKey(s.game_id, s.title) === key);
}

/** Le temps de ce jeu, jour par jour, sur les sept derniers : [{ at, seconds }], aujourd'hui à la fin */
export function lastDays(game: Pick<Game, 'id' | 'title'>, now = Date.now()) {
  const midnight = (ms: number, back = 0) => {
    const day = new Date(ms);
    day.setHours(0, 0, 0, 0);
    day.setDate(day.getDate() - back);
    return day.getTime();
  };
  const days = [6, 5, 4, 3, 2, 1, 0].map((back) => ({ at: midnight(now, back), seconds: 0 }));
  gameSessions(game).forEach((s) => {
    const day = days.find((d) => d.at === midnight(s.start * 1000));
    if (day) day.seconds += s.seconds;
  });
  return days;
}

export function playedThisWeek() {
  const since = Date.now() / 1000 - 7 * 24 * 3600;
  return allSessions().reduce((sum, s) => sum + (s.start >= since ? s.seconds : 0), 0);
}

export function getPlayTimeRows() {
  const { last } = mergedPlay();
  // Un jeu désinstallé garde son temps de jeu
  const gone = [...last.values()].filter((s) => !state.games.some((g) => g.id === s.game_id));
  const away = [...gone.map((s) => [s.game_id, s.title]), ...Object.entries(playedAway())].map(
    ([id, title]): Game => ({ store_id: storeOf(id), store_name: '', title, ...awayGame(id), id })
  );
  const rows = new Map<string, { game: Game; session: Session | undefined }>();
  for (const game of [...state.games, ...away]) {
    const key = gameKey(game.id, game.title);
    const session = last.get(game.id);
    const row = rows.get(key);
    if (!row) rows.set(key, { game, session });
    else if (session && (!row.session || session.start > row.session.start)) row.session = session;
  }
  return [...rows.values()]
    .map((row) => ({ ...row, seconds: playedSeconds(row.game.id) }))
    .filter(({ seconds }) => seconds >= 60)
    .sort((a, b) => b.seconds - a.seconds)
    .map(({ game, session, seconds }) => ({
      label: game.title,
      game,
      hint: [
        !state.games.includes(game) && t('owned.not_installed'),
        session && t('playtime.last_session', { duration: formatPlayed(session.seconds), moment: formatMoment(session.start) })
      ]
        .filter(Boolean)
        .join(' · '),
      poster: game.cover_data_url || '',
      text: formatPlayed(seconds)
    }));
}
