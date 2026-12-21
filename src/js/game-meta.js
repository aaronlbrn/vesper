/* Statuts, notes et durées écrites à la main : à chaque joueur les siens, gardés dans settings.json */
import { invokeBackend } from './backend.js';
import { GAME_HUB_META_KEY, GAME_STATUSES } from './constants.js';
import { showToast } from './feedback.js';
import { OWNER, hasTauri, state } from './state.js';

// Avant, ils étaient dans le cache de la page, qui peut être vidé
const IMPORTED_KEY = `${GAME_HUB_META_KEY}.imported`;
const localKey = (id) => (id === OWNER ? GAME_HUB_META_KEY : `${GAME_HUB_META_KEY}.${id}`);

function cleanEntry(raw) {
  const { status, note, times } = raw && typeof raw === 'object' ? raw : {};
  const entry = {};
  if (status && GAME_STATUSES.some((s) => s.id === status)) entry.status = status;
  if (typeof note === 'string' && note.trim()) entry.note = note.trim().slice(0, 240);
  const own = {};
  for (const kind of ['main', 'extra', 'full']) {
    const seconds = Math.round(Number(times && times[kind]));
    if (seconds > 0) own[kind] = seconds;
  }
  if (Object.keys(own).length) entry.times = own;
  return entry;
}

/** Ce que la page gardait pour un joueur. Null s'il n'y a rien */
function readLocal(id) {
  try {
    const saved = JSON.parse(localStorage.getItem(localKey(id)));
    if (!saved || typeof saved !== 'object') return null;
    const entries = Object.entries(saved).map(([gameId, raw]) => [gameId, cleanEntry(raw)]);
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
export function applyGameMeta(settings) {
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
export async function importLocalGameMeta(settings) {
  if (!hasTauri) return;
  const saved = settings.game_meta || {};
  const meta = {};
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

/** Change le statut, la note ou les durées d'un jeu, et l'enregistre */
export async function saveGameMeta(gameId, changes) {
  const entry = cleanEntry({ ...state.gameMeta[gameId], ...changes });
  if (Object.keys(entry).length) state.gameMeta[gameId] = entry;
  else delete state.gameMeta[gameId];
  try {
    if (hasTauri) await invokeBackend('save_game_meta', { playerId: state.profile.id, gameId, meta: entry });
    else localStorage.setItem(localKey(state.profile.id), JSON.stringify(state.gameMeta));
  } catch (err) {
    showToast(`Rien n’a été enregistré : ${err}`, true);
  }
}
