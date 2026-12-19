/* Temps de jeu */
import { invokeBackend } from './backend.js';
import { formatMoment, formatPlayed } from './format.js';
import { renderHeroDetails } from './home.js';
import { refreshSettings } from './settings.js';
import { state } from './state.js';

/* Temps de jeu (play.rs) */

export async function loadPlayTime() {
  try {
    const play = await invokeBackend('play_time');
    if (!play) return;
    state.play = play;
    renderHeroDetails();
    if (state.settings.mode === 'profile') refreshSettings();
  } catch (_) {}
}

// Steam compte aussi ce qui est joué sans Vesper : le plus grand des deux est le bon
export function playedSeconds(gameId) {
  const followed = state.play.sessions.reduce((sum, s) => sum + (s.game_id === gameId ? s.seconds : 0), 0);
  return Math.max(followed, state.play.shops[gameId] || 0);
}

export function playedThisWeek() {
  const since = Date.now() / 1000 - 7 * 24 * 3600;
  return state.play.sessions.reduce((sum, s) => sum + (s.start >= since ? s.seconds : 0), 0);
}

export function getPlayTimeRows() {
  const last = new Map();
  state.play.sessions.forEach((s) => last.set(s.game_id, s));
  // Un jeu désinstallé garde son temps de jeu
  const gone = [...last.values()].filter((s) => !state.games.some((g) => g.id === s.game_id));
  return [...state.games, ...gone.map((s) => ({ id: s.game_id, title: s.title }))]
    .map((game) => ({ game, seconds: playedSeconds(game.id) }))
    .filter(({ seconds }) => seconds >= 60)
    .sort((a, b) => b.seconds - a.seconds)
    .map(({ game, seconds }) => {
      const session = last.get(game.id);
      return {
        label: game.title,
        hint: session ? `Dernière partie : ${formatPlayed(session.seconds)}, le ${formatMoment(session.start)}` : '',
        poster: game.cover_data_url || '',
        text: formatPlayed(seconds)
      };
    });
}
