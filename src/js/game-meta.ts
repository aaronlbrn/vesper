/* Statuts, notes, durées et temps de jeu écrits à la main : à chaque joueur les siens, gardés dans settings.json */
import { invokeBackend } from './backend.js';
import { GAME_HUB_META_KEY, GAME_STATUSES } from './constants.js';
import { showToast } from './feedback.js';
import { refreshSky } from './planets.js';
import { t } from './i18n.js';
import { OWNER, hasTauri, state } from './state.js';
import type { GameMeta, PersistedState } from './backend-types.js';

// Avant, ils étaient dans le cache de la page, qui peut être vidé
const IMPORTED_KEY = `${GAME_HUB_META_KEY}.imported`;
const localKey = (id: string) => (id === OWNER ? GAME_HUB_META_KEY : `${GAME_HUB_META_KEY}.${id}`);

export const isFinished = (status: string | undefined) => status === 'completed' || status === 'platinum';

/** Tout est vérifié ici : ce qui a été gardé peut avoir été abîmé */
function cleanEntry(raw: unknown): GameMeta {
  const { status, note, times, rating, title, completed_at: completedAt, added_seconds: added } = (raw && typeof raw === 'object' ? raw : {}) as Record<string, any>;
  const entry: GameMeta = {};
  if (status && GAME_STATUSES.some((s) => s.id === status)) entry.status = status;
  if (typeof note === 'string' && note.trim()) entry.note = note.trim().slice(0, 240);
  const own: Record<string, number> = {};
  for (const kind of ['main', 'extra', 'full']) {
    const seconds = Math.round(Number(times && times[kind]));
    if (seconds > 0) own[kind] = seconds;
  }
  if (Object.keys(own).length) entry.times = own;
  if (rating != null && rating !== '') {
    const num = Number(rating);
    if (Number.isFinite(num) && num >= 1 && num <= 5) {
      entry.rating = Math.min(5, Math.max(1, Math.round(num)));
    }
  }
  const doneAt = Math.round(Number(completedAt));
  if (Number.isFinite(doneAt) && doneAt > 0) entry.completed_at = doneAt;
  const addedSeconds = Math.round(Number(added));
  if (Number.isFinite(addedSeconds) && addedSeconds) entry.added_seconds = addedSeconds;
  // Désinstallé, un jeu fini garde sa place sur le mur : il lui faut son nom
  if (typeof title === 'string' && title.trim() && isFinished(entry.status)) entry.title = title.trim().slice(0, 200);
  return entry;
}

/** Ce que la page gardait pour un joueur. Null s'il n'y a rien */
function readLocal(id: string): Record<string, GameMeta> | null {
  try {
    const saved = JSON.parse(localStorage.getItem(localKey(id))!);
    if (!saved || typeof saved !== 'object') return null;
    const entries = Object.entries(saved).map(([gameId, raw]) => [gameId, cleanEntry(raw)] as const);
    return Object.fromEntries(entries.filter(([, entry]) => Object.keys(entry).length));
  } catch (_) {
    return null;
  }
}

function forgetLocal() {
  Object.keys(localStorage)
    .filter((key) => key === GAME_HUB_META_KEY || key.startsWith(`${GAME_HUB_META_KEY}.`))
    .forEach((key) => localStorage.removeItem(key));
}

/** Réglages lus : ce qui appartient au joueur en cours */
export function applyGameMeta(settings: PersistedState) {
  if (!hasTauri) {
    state.gameMeta = readLocal(state.profile.id) || {};
    return;
  }
  state.gameMeta = { ...((settings.game_meta || {})[state.profile.id] || {}) };
}

/**
 * Déplace dans settings.json ce que la page gardait. L'ancienne copie n'est effacée qu'au démarrage
 * suivant, une fois relue dans le fichier.
 */
export async function importLocalGameMeta(settings: PersistedState) {
  if (!hasTauri) return;
  const saved = settings.game_meta || {};
  const meta: Record<string, Record<string, GameMeta>> = {};
  for (const id of new Set([OWNER, ...state.players.map((p) => p.id)])) {
    const local = readLocal(id);
    if (local) meta[id] = local;
  }
  const ids = Object.keys(meta);
  if (!ids.length) return;
  try {
    if (localStorage.getItem(IMPORTED_KEY) && ids.every((id) => saved[id])) {
      forgetLocal();
      return;
    }
    // Affichés tout de suite ; ce qui est déjà dans le fichier passe avant
    state.gameMeta = { ...meta[state.profile.id], ...state.gameMeta };
    await invokeBackend('import_game_meta', { meta });
    localStorage.setItem(IMPORTED_KEY, '1');
  } catch (_) {
    // Déjà dans le journal. L'ancienne copie reste : nouvel essai au prochain démarrage
  }
}

/** Change le statut, la note, les étoiles ou les durées d'un jeu, et l'enregistre */
export async function saveGameMeta(gameId: string, changes: GameMeta) {
  const prev = state.gameMeta[gameId] || {};
  const next = { ...prev, ...changes };
  if (changes && 'status' in changes) {
    if (isFinished(changes.status)) {
      next.title = state.games.find((g) => g.id === gameId)?.title || next.title;
      if (!next.completed_at) next.completed_at = Math.floor(Date.now() / 1000);
    } else if (!('completed_at' in changes)) {
      next.completed_at = 0;
    }
  }
  const entry = cleanEntry(next);
  // Un nouvel objet : le temps de jeu se recalcule quand il change (play-time.ts)
  const { [gameId]: _, ...others } = state.gameMeta;
  state.gameMeta = Object.keys(entry).length ? { ...others, [gameId]: entry } : others;
  if ('status' in changes || 'completed_at' in changes) refreshSky();
  try {
    if (hasTauri) await invokeBackend('save_game_meta', { playerId: state.profile.id, gameId, meta: entry });
    else localStorage.setItem(localKey(state.profile.id), JSON.stringify(state.gameMeta));
  } catch (err) {
    showToast(t('meta.save_error', { error: err }), true);
  }
}

/** Note personnelle d'un jeu : 0 si non noté, sinon 1..5 */
export function getGameRating(gameId: string | null) {
  const r = Number(gameId && state.gameMeta[gameId] && state.gameMeta[gameId].rating);
  return Number.isFinite(r) && r >= 1 && r <= 5 ? Math.round(r) : 0;
}

/** Enregistre une note personnelle (1..5), ou efface si hors borne / 0 */
export function setGameRating(gameId: string, rating: number) {
  if (!gameId) return;
  const num = Number(rating);
  const value = Number.isFinite(num) && num >= 1 && num <= 5 ? Math.round(num) : 0;
  return saveGameMeta(gameId, { rating: value });
}

/** Représentation textuelle des étoiles (ex. '★★★★☆', ou '' si 0) */
export function renderStarsText(rating: number) {
  const r = Math.round(Number(rating));
  if (!Number.isFinite(r) || r < 1 || r > 5) return '';
  return '★'.repeat(r) + '☆'.repeat(5 - r);
}
