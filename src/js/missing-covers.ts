/* Une jaquette introuvable partout : l'icône du jeu la remplace (covers.rs), et une notification invite à choisir
   une image. Une seule fois par jeu : c'est le moteur qui retient lesquels ont été annoncés */
import { isCalm } from './arrivals.js';
import { invokeBackend } from './backend.js';
import { showToast } from './feedback.js';
import { t } from './i18n.js';
import { openSettings } from './settings.js';
import { state } from './state.js';
import type { Game } from './types.js';

/** Les recherches se suivent : un seul message, une fois qu'elles sont finies */
const SETTLE_MS = 8000;
const LOOK_AGAIN_MS = 2000;
/** Noms donnés dans le message */
const NAMED = 3;

/** Ceux dont le moteur a déjà dit s'il fallait en parler */
const asked = new Set<string>();

const missing = () => state.games.filter((g) => g.cover_missing && !g.hidden && !asked.has(g.id));

/** Là où l'on choisit la jaquette de ce jeu */
export const openCoverChoice = (game: Game) => openSettings('game', 'import-poster', undefined, game.id);

const bodyOf = (game: Game) => t('covers.missing_body', { title: game.title });

/** Le jeu dont parlait ce message, pour le retrouver dans l'historique */
export const gameOfMessage = (body: string) => state.games.find((g) => bodyOf(g) === body);

function tell(games: Game[]) {
  const [first] = games;
  const alone = games.length === 1;
  const title = alone ? t('covers.missing_title') : t('covers.missing_many_title', { count: games.length });
  const names = games.slice(0, NAMED).map((g) => g.title).join(', ');
  const body = alone ? bodyOf(first) : t('covers.missing_many_body', { titles: `${names}${games.length > NAMED ? '…' : '.'}` });
  showToast(`${title}. ${body}`, false, {
    news: true,
    kind: 'picture',
    title,
    body,
    ...(alone && { thumb: first.cover_data_url, actionLabel: t('covers.choose'), onAction: () => openCoverChoice(first) })
  });
}

/** Vrai si le moment était bon, qu'il y ait eu quelque chose à dire ou non */
export async function tellMissingCovers() {
  if (!isCalm()) return false;
  missing().forEach((g) => asked.add(g.id));
  const ids = await invokeBackend('take_missing_covers').catch(() => null);
  const games = (ids || []).map((id) => state.games.find((g) => g.id === id)).filter((g) => g !== undefined);
  if (games.length) tell(games);
  return true;
}

let timer: ReturnType<typeof setTimeout> | null = null;

function wait(delay: number) {
  if (timer) clearTimeout(timer);
  timer = setTimeout(async () => {
    timer = null;
    if (!(await tellMissingCovers())) wait(LOOK_AGAIN_MS);
  }, delay);
  if (typeof timer.unref === 'function') timer.unref();
}

/** À chaque bibliothèque et à chaque réponse sur une jaquette */
export function watchMissingCovers() {
  if (missing().length) wait(SETTLE_MS);
}
