/* Durée des jeux : IGDB (clé gratuite) ou saisie à la main ; HowLongToBeat s'ouvre dans le navigateur */
import { invokeBackend } from './backend.js';
import { showToast } from './feedback.js';
import { renderGameHub } from './game-hub.js';
import { saveGameMeta } from './game-meta.js';
import { getVisibleGames } from './games.js';
import { refreshGameFacts } from './home.js';
import { t } from './i18n.js';
import { refreshSettings } from './settings.js';
import { hasTauri, state } from './state.js';
import type { GameDuration } from './backend-types.js';
import type { Game, SettingsRow } from './types.js';

export type DurationKind = 'main' | 'extra' | 'full';

export const DURATION_KINDS: { id: DurationKind; readonly label: string; readonly hint: string }[] = [
  { id: 'main', get label() { return t('dur.kind.main'); }, get hint() { return t('dur.kind.main_hint'); } },
  { id: 'extra', get label() { return t('dur.kind.extra'); }, get hint() { return t('dur.kind.extra_hint'); } },
  { id: 'full', get label() { return t('dur.kind.full'); }, get hint() { return t('dur.kind.full_hint'); } }
];

export const igdbReady = () => Boolean(state.igdb.client_id && state.igdb.client_secret);

/** Secondes par façon de jouer. Ce qui est saisi à la main passe avant IGDB. Null si rien n'est connu. */
export function durationsOf(game: Game) {
  const found = state.durations[game.id] || ({} as Partial<GameDuration>);
  const own = (state.gameMeta[game.id] || {}).times || {};
  const out = { main: 0, extra: 0, full: 0, own: Object.keys(own).length > 0 };
  DURATION_KINDS.forEach(({ id }) => {
    out[id] = own[id] || found[id] || 0;
  });
  return out.main || out.extra || out.full ? out : null;
}

// « 12 », « 12,5 », « 12h30 », « 12:30 », « 12 h 30 » ou « 45 min », en secondes
export function parseHours(text: string) {
  const clean = String(text).trim().toLowerCase().replace(',', '.');
  const minutes = clean.match(/^(\d{1,3})\s*min$/);
  if (minutes) return Number(minutes[1]) * 60;
  const match = clean.match(/^(\d+(?:\.\d+)?)\s*[h:]?\s*(\d{1,2})?(?:\s*min)?$/);
  if (!match) return null;
  const seconds = Math.round(Number(match[1]) * 3600 + Number(match[2] || 0) * 60);
  return seconds <= 9999 * 3600 ? seconds : null;
}

export function saveOwnTime(game: Game, kind: DurationKind, text: string) {
  const seconds = text ? parseHours(text) : 0;
  if (seconds == null) throw new Error(t('dur.invalid_hours'));
  saveGameMeta(game.id, { times: { ...(state.gameMeta[game.id] || {}).times, [kind]: seconds } });
  refreshGameFacts();
  if (state.gameHub.open && state.gameHub.gameId === game.id) renderGameHub();
}

export function getIgdbRows(): SettingsRow[] {
  const { client_id: id, client_secret: secret } = state.igdb;
  return [
    {
      id: 'igdb',
      label: t('dur.igdb_client_id'),
      hint: t('dur.igdb_client_id_hint'),
      text: id ? t('dur.saved') : t('dur.none'),
      input: {
        current: id,
        note: t('dur.igdb_client_id_note'),
        save: (value) => saveIgdb(value, secret)
      }
    },
    {
      label: t('dur.igdb_secret'),
      hint: t('dur.igdb_secret_hint'),
      text: secret ? t('dur.saved') : t('dur.none'),
      input: {
        secret: true,
        hasSaved: Boolean(secret),
        current: '',
        note: t('dur.igdb_secret_note'),
        save: (value) => saveIgdb(id, value)
      }
    }
  ];
}

async function saveIgdb(clientId: string, clientSecret: string) {
  if (clientId && clientSecret) showToast(t('dur.igdb_checking'));
  state.igdb = (await invokeBackend('save_igdb_account', { clientId, clientSecret })) || {
    client_id: clientId,
    client_secret: clientSecret
  };
  if (igdbReady()) {
    showToast(t('dur.igdb_connected'), false, { kind: 'success' });
    fillDurations();
  } else if (clientId || clientSecret) showToast(clientId ? t('dur.igdb_id_saved') : t('dur.igdb_secret_saved'), false, { kind: 'success' });
}

let filling = false;

/** Cherche les durées manquantes, un jeu après l'autre : IGDB limite le nombre de demandes par seconde */
export async function fillDurations() {
  if (!hasTauri || filling) return;
  filling = true;
  try {
    state.durations = (await invokeBackend('durations_known')) || {};
    refreshGameFacts();
    if (state.gameHub.open) renderGameHub();
    if (!igdbReady()) return;
    const games = getVisibleGames();
    for (const { id, title } of games) {
      const known = state.durations[id];
      const found = await invokeBackend('game_duration', { gameId: id, title });
      if (!found) return;
      state.durations[id] = found;
      if (known && known.checked === found.checked) continue;
      refreshGameFacts();
      if (state.gameHub.open && state.gameHub.gameId === id) renderGameHub();
      await new Promise((resolve) => setTimeout(resolve, 600));
    }
  } catch (err) {
    // Hors ligne ou clé refusée : déjà noté dans le journal, on réessaiera au prochain démarrage
  } finally {
    filling = false;
    if (state.settings.mode === 'game') refreshSettings();
  }
}
