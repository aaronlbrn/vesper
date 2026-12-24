/* « Vous en étiez là » : la dernière image de chaque partie, prise par Vesper en quittant le jeu (moments.rs).
   Toujours une vignette, jamais le fond : l'affichage du jeu s'y mêlerait aux textes de Vesper.
   Elle reste sur ce PC, et chaque joueur a les siennes */
import { invokeBackend } from './backend.js';
import { openMediaViewer } from './clips.js';
import { escapeHtml, formatWhen } from './format.js';
import { renderGameHub } from './game-hub.js';
import { renderStage } from './home.js';
import { t } from './i18n.js';
import { renderSessionEnd } from './session-end.js';
import { hasTauri, state } from './state.js';
import type { Game } from './types.js';
import type { Moment } from './backend-types.js';

/** { url, at } du jeu, ou de sa dernière version jouée. Null s'il n'y en a pas */
export function momentOf(game: Game | null | undefined) {
  if (!game || state.globalProfile.moments_enabled === false) return null;
  return state.moments[game.id] || null;
}

/** La vignette et « Vous en étiez là, hier », avec la note laissée en partant */
export function momentHtml(moment: Pick<Moment, 'url' | 'at'>, { note = '', attrs = 'tabindex="-1"' } = {}) {
  return `<button type="button" class="moment-picture" ${attrs} aria-label="${escapeHtml(t('moment.open'))}" title="${escapeHtml(
    t('moment.open')
  )}"><img src="${escapeHtml(moment.url)}" alt="" /></button><span>${escapeHtml(t('moment.here', { when: formatWhen(moment.at) }))}${
    note ? `<b>${escapeHtml(note)}</b>` : ''
  }</span>`;
}

/** L'image en plein écran */
export function openMoment(game: Game) {
  const moment = momentOf(game);
  if (!moment) return;
  openMediaViewer({ kind: 'image', src: moment.url, title: game.title, caption: t('moment.here', { when: formatWhen(moment.at) }) });
}

export async function loadMoments() {
  if (!hasTauri) return;
  try {
    const list = await invokeBackend('game_moments');
    state.moments = Object.fromEntries((list || []).map(({ game_id: id, url, at }) => [id, { url, at }]));
  } catch (_) {
    return; // sans elles, pas de vignette
  }
  showMoments();
}

export function momentTaken({ game_id: id, url, at }: Moment) {
  state.moments[id] = { url, at };
  showMoments();
}

/** Réglage coupé : les images gardées partent aussi */
export function forgetMoments() {
  state.moments = {};
  showMoments();
  invokeBackend('forget_moments').catch(() => {});
}

function showMoments() {
  renderStage();
  renderSessionEnd();
  if (state.gameHub.open) renderGameHub();
}
