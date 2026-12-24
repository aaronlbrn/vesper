/* Centre de contrôle par-dessus le jeu : la page perd son fond, le jeu reste visible derrière (over_game.rs) */
import { invokeBackend } from './backend.js';
import { hasTauri, state } from './state.js';

// Le temps que le jeu repasse devant : remettre le fond plus tôt ferait voir l'accueil
const BACK_TO_GAME_MS = 400;

export function setOverGame(on: boolean) {
  const was = state.overGame;
  state.overGame = Boolean(on);
  document.documentElement.classList.toggle('over-game', state.overGame);
  if (hasTauri && (was || state.overGame)) {
    invokeBackend('over_game_state', { shown: state.overGame }).catch(() => {});
  }
}

// Le menu se ferme sur le jeu : le fond ne revient qu'une fois Vesper caché, ou si le jeu n'est pas revenu
export async function keepOverGameUntil(action: Promise<unknown> | unknown) {
  try {
    await action;
    await new Promise((resolve) => setTimeout(resolve, BACK_TO_GAME_MS));
  } finally {
    if (state.overGame && !state.quickMenu.open) setOverGame(false);
  }
}
