/* Durée des jeux : IGDB (clé gratuite) ou saisie à la main ; HowLongToBeat s'ouvre dans le navigateur */
import { invokeBackend } from './backend.js';
import { showToast } from './feedback.js';
import { formatPlayed } from './format.js';
import { getVisibleGames } from './games.js';
import { renderHomeDetails } from './home-details.js';
import { openSettings, refreshSettings } from './settings.js';
import { hasTauri, saveGameMeta, state } from './state.js';

export const DURATION_KINDS = [
  { id: 'main', label: 'Histoire', hint: 'Aller au bout, sans s’attarder' },
  { id: 'extra', label: 'Histoire et extras', hint: 'Avec les quêtes et missions en plus' },
  { id: 'full', label: 'Tout à 100 %', hint: 'Absolument tout voir et tout faire' }
];

export const igdbReady = () => Boolean(state.igdb.client_id && state.igdb.client_secret);

/** Secondes par façon de jouer. Ce qui est saisi à la main passe avant IGDB. Null si rien n'est connu. */
export function durationsOf(game) {
  const found = state.durations[game.id] || {};
  const own = (state.gameMeta[game.id] || {}).times || {};
  const out = { main: 0, extra: 0, full: 0, own: Object.keys(own).length > 0 };
  DURATION_KINDS.forEach(({ id }) => {
    out[id] = own[id] || found[id] || 0;
  });
  return out.main || out.extra || out.full ? out : null;
}

// « 12 », « 12,5 », « 12h30 », « 12 h 30 » ou « 45 min », en secondes
export function parseHours(text) {
  const clean = String(text).trim().toLowerCase().replace(',', '.');
  const minutes = clean.match(/^(\d{1,3})\s*min$/);
  if (minutes) return Number(minutes[1]) * 60;
  const match = clean.match(/^(\d+(?:\.\d+)?)\s*h?\s*(\d{1,2})?(?:\s*min)?$/);
  if (!match) return null;
  const seconds = Math.round(Number(match[1]) * 3600 + Number(match[2] || 0) * 60);
  return seconds <= 9999 * 3600 ? seconds : null;
}

function saveOwnTime(game, kind, text) {
  const seconds = text ? parseHours(text) : 0;
  if (seconds == null) throw new Error('Écrivez un nombre d’heures, par exemple 12 ou 12h30.');
  const meta = { ...(state.gameMeta[game.id] || {}) };
  const times = { ...(meta.times || {}), [kind]: seconds };
  if (!seconds) delete times[kind];
  if (Object.keys(times).length) meta.times = times;
  else delete meta.times;
  if (Object.keys(meta).length) state.gameMeta[game.id] = meta;
  else delete state.gameMeta[game.id];
  saveGameMeta();
  renderHomeDetails();
}

export function getDurationSettings(game) {
  const own = (state.gameMeta[game.id] || {}).times || {};
  const known = durationsOf(game) || {};
  return {
    label: 'Durée du jeu',
    note: igdbReady()
      ? 'Les durées viennent d’IGDB. Ce que vous écrivez ici passe avant.'
      : 'Écrivez les durées vous-même, ou ajoutez une clé IGDB gratuite pour qu’elles se remplissent toutes seules.',
    rows: [
      ...DURATION_KINDS.map(({ id, label, hint }) => ({
        id: `duration-${id}`,
        label,
        hint: own[id] ? `${hint} · saisie par vous` : hint,
        text: known[id] ? formatPlayed(known[id]) : 'Inconnue',
        input: {
          current: own[id] ? formatPlayed(own[id]) : '',
          maxLength: 8,
          note: 'En heures, par exemple 12 ou 12h30. Laissez vide pour revenir à la durée trouvée.',
          save: async (text) => saveOwnTime(game, id, text)
        }
      })),
      ...(igdbReady()
        ? []
        : [
            {
              label: 'Remplir automatiquement',
              hint: 'Avec une clé IGDB gratuite, pour tous vos jeux d’un coup',
              run: () => openSettings('global', 'igdb')
            }
          ]),
      {
        label: 'Voir sur HowLongToBeat',
        hint: 'Ouvre la page du jeu dans le navigateur',
        run: () => invokeBackend('open_howlongtobeat', { title: game.title })
      }
    ]
  };
}

export function getIgdbRows() {
  const { client_id: id, client_secret: secret } = state.igdb;
  return [
    {
      id: 'igdb',
      label: 'ID client IGDB',
      hint: 'Pour afficher la durée des jeux. Gratuit, avec un compte Twitch',
      text: id ? 'Enregistré' : 'Aucun',
      input: {
        current: id,
        note: 'Sur dev.twitch.tv/console, créez une application puis copiez son « ID client ».',
        save: (value) => saveIgdb(value, secret)
      }
    },
    {
      label: 'Secret IGDB',
      hint: 'Sur la même page, bouton « Nouveau secret »',
      text: secret ? 'Enregistré' : 'Aucun',
      input: {
        secret: true,
        hasSaved: Boolean(secret),
        current: '',
        note: 'Il est chiffré et reste sur ce PC. Laissez vide pour l’effacer.',
        save: (value) => saveIgdb(id, value)
      }
    }
  ];
}

async function saveIgdb(clientId, clientSecret) {
  if (clientId && clientSecret) showToast('Vérification auprès d’IGDB…');
  state.igdb = (await invokeBackend('save_igdb_account', { clientId, clientSecret })) || {
    client_id: clientId,
    client_secret: clientSecret
  };
  if (igdbReady()) {
    showToast('IGDB est connecté. Recherche des durées…');
    fillDurations();
  } else if (clientId || clientSecret) showToast(clientId ? 'ID enregistré. Ajoutez maintenant le secret.' : 'Secret enregistré. Ajoutez maintenant l’ID.');
}

let filling = false;

/** Cherche les durées manquantes, un jeu après l'autre : IGDB limite le nombre de demandes par seconde */
export async function fillDurations() {
  if (!hasTauri || filling) return;
  filling = true;
  try {
    state.durations = (await invokeBackend('durations_known')) || {};
    renderHomeDetails();
    if (!igdbReady()) return;
    const games = getVisibleGames();
    for (const { id, title } of games) {
      const known = state.durations[id];
      const found = await invokeBackend('game_duration', { gameId: id, title });
      if (!found) return;
      state.durations[id] = found;
      if (known && known.checked === found.checked) continue;
      renderHomeDetails();
      await new Promise((resolve) => setTimeout(resolve, 600));
    }
  } catch (err) {
    // Hors ligne ou clé refusée : déjà noté dans le journal, on réessaiera au prochain démarrage
  } finally {
    filling = false;
    if (state.settings.mode === 'game') refreshSettings();
  }
}
