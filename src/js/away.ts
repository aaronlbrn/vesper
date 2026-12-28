/* Les jeux que les boutiques connaissent sans qu'ils soient sur ce PC : on a pu y jouer, et les finir */
import { getMissingGames, sameName } from './owned.js';
import { OWNER, state } from './state.js';
import type { Game } from './types.js';

interface Away {
  from: unknown[];
  list: Game[];
  byId: Map<string, Game>;
}

let away: Away = { from: [], list: [], byId: new Map() };

/** Les jeux joués sans être installés, avec leur nom. Les boutiques ne connaissent que le premier joueur */
export const playedAway = () => (state.profile.id === OWNER && state.play.names) || {};

function findAway() {
  const missing = getMissingGames();
  const from = [missing, state.games, state.play, state.profile.id];
  if (from.every((part, i) => part === away.from[i])) return away;
  const installed = new Set(state.games.map((g) => g.id));
  const byName = new Map<string, Game>(missing.map((game) => [sameName(game.title), game]));
  const byId = new Map<string, Game>(missing.flatMap((game) => game.copies.map((copy) => [copy.id, game] as const)));
  for (const [id, title] of Object.entries(playedAway())) {
    if (installed.has(id) || byId.has(id)) continue;
    // Joué dans une boutique et possédé dans une autre : c'est le même jeu
    const name = sameName(title);
    const game = byName.get(name) || { id, store_id: id.split(':')[0], store_name: '', title };
    byName.set(name, game);
    byId.set(id, game);
  }
  away = { from, list: [...byName.values()], byId };
  return away;
}

/** Possédés ou déjà joués, une seule fois chacun */
export const awayGames = () => findAway().list.filter((g) => !state.hiddenGameIds.includes(g.id));

/** Null si aucune boutique ne le connaît plus */
export const awayGame = (id: string) => findAway().byId.get(id) || null;
