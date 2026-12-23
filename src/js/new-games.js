/* Un jeu installé ou retiré ailleurs : la bibliothèque se met à jour toute seule */
import { invokeBackend } from './backend.js';
import { applyLibrarySettingsUpdate } from './library.js';
import { hasTauri, state } from './state.js';

const EVERY = 10 * 60000;
/** Plus long que ça entre deux minutes : le PC a dormi */
const ASLEEP = 3 * 60000;

let lastSearch = Date.now(); // celle du démarrage
let lastTick = Date.now();
let searching = false;

const isBusy = () =>
  state.loading !== 'ready' || state.launching || state.batchMode || state.arrange || state.tvStatus.active_game_title;
const seen = (games) => JSON.stringify(games.map((g) => [g.id, g.title, g.last_played_unix, g.hidden]));

/** Sans message, et au plus toutes les dix minutes */
export async function lookForGames(now = Date.now()) {
  if (!hasTauri || searching || now - lastSearch < EVERY || isBusy()) return;
  searching = true;
  lastSearch = now;
  const library = await invokeBackend('look_for_games').catch(() => null);
  searching = false;
  if (library && !isBusy() && seen(library.games) !== seen(state.games)) applyLibrarySettingsUpdate({ library });
}

/** Chaque minute : au réveil du PC, la fenêtre peut être restée devant */
export function checkWake(now = Date.now()) {
  const slept = now - lastTick > ASLEEP;
  lastTick = now;
  if (slept) lookForGames(now);
}
