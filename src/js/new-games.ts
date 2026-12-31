/* Un jeu installé ou retiré ailleurs : la bibliothèque se met à jour toute seule */
import { invokeBackend } from './backend.js';
import { closeGameHub } from './game-hub.js';
import { applyLibrarySettingsUpdate } from './library.js';
import { closeSettings } from './settings.js';
import { isStorageCategory, loadStorageOverview } from './storage.js';
import { hasTauri, state } from './state.js';
import type { Game } from './types.js';

/** Un jeu retiré ou installé depuis Vesper : on regarde aussi quand sa boutique est devant */
const EXPECTED_FOR = 10 * 60000;
/** Plus long que ça entre deux minutes : le PC a dormi */
const ASLEEP = 3 * 60000;

let lastSearch = Date.now(); // celle du démarrage
let lastTick = Date.now();
let searching = false;
let expectedUntil = 0;

const isBusy = () =>
  state.loading !== 'ready' || state.launching || state.batchMode || state.arrange || state.tvStatus.active_game_title;
const seen = ({ games, arrivals }: { games: Game[]; arrivals?: Record<string, number> }) =>
  JSON.stringify([games.map((g) => [g.id, g.title, g.last_played_unix, g.hidden]), Object.entries(arrivals || {}).sort()]);

const SOON = 10000;

/** Un jeu va être retiré ou installé hors de Vesper */
export function expectChange(now = Date.now()) {
  expectedUntil = now + EXPECTED_FOR;
}

/** Sans message. Une demi-seconde de travail pour le PC : au plus toutes les dix secondes, et jamais pendant un jeu */
export async function lookForGames(now = Date.now(), force = false) {
  if (!hasTauri || searching || (!force && now - lastSearch < SOON) || isBusy()) return;
  searching = true;
  lastSearch = now;
  const library = await invokeBackend('look_for_games').catch(() => null);
  searching = false;
  if (!library || isBusy() || seen(library) === seen(state)) return;
  applyLibrarySettingsUpdate({ library });
  if (state.settings.mode === 'game' && state.settings.gameId && !state.games.some((g) => g.id === state.settings.gameId)) {
    closeSettings();
  }
  if (state.gameHub.open && state.gameHub.gameId && !state.games.some((g) => g.id === state.gameHub.gameId)) {
    closeGameHub({ covered: true });
  }
  if (state.settings.mode && isStorageCategory()) loadStorageOverview(true);
  else if (state.storage) state.storage.loaded = false;
}

/** Chaque demi-minute, tant que Vesper est devant. Au réveil du PC, la fenêtre peut être restée devant sans avoir la main */
export function checkWake(now = Date.now()) {
  const slept = now - lastTick > ASLEEP;
  lastTick = now;
  if (slept || now < expectedUntil || (document.hasFocus() && !document.hidden)) lookForGames(now);
}
