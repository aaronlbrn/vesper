/* « Bonne nuit » : la mise en veille, sans question. Cinq secondes pour changer d'avis, puis le noir.
   La question reste quand un jeu est ouvert ou quand les écrans du bureau doivent se rallumer (quick-menu.js) */
import { padHintsHtml } from './controller-help.js';
import { refreshGlyphs } from './feedback.js';
import { escapeHtml, formatPlayed } from './format.js';
import { t } from './i18n.js';
import { momentOf } from './moments.js';
import { allSessions } from './play-time.js';
import { prefersReducedMotion } from './prefs.js';
import { state } from './state.js';

export const GOOD_NIGHT_MS = 5000;
const FADE_MS = 900; // comme .good-night::after
const STUCK_MS = 3000; // toujours là dans le noir : un appui rend l'écran
const DAY_STARTS = 5; // à 1 h du matin, la soirée n'est pas finie

let timer = null;

/** Les parties de la journée, sans compter ce qui a été joué avant 5 h du matin */
export function playedToday(now = new Date()) {
  const start = new Date(now);
  start.setHours(DAY_STARTS, 0, 0, 0);
  if (start > now) start.setDate(start.getDate() - 1);
  const since = start.getTime() / 1000;
  const sessions = allSessions().filter((s) => s.start >= since);
  return { sessions, seconds: sessions.reduce((sum, s) => sum + s.seconds, 0) };
}

const isEvening = (hour) => hour >= 19 || hour < DAY_STARTS;

/** `sleep` met le PC en veille. L'écran se referme quand elle a répondu, donc au réveil */
export function sayGoodNight(sleep) {
  clearTimeout(timer);
  state.goodNight = { sleep, end: Date.now() + GOOD_NIGHT_MS, asleepAt: 0 };
  render();
  timer = setTimeout(fallAsleep, GOOD_NIGHT_MS);
}

function close() {
  clearTimeout(timer);
  state.goodNight = null;
  document.getElementById('goodNight').classList.remove('open', 'asleep');
}

async function fallAsleep() {
  const night = state.goodNight;
  if (!night || night.asleepAt) return;
  clearTimeout(timer);
  night.asleepAt = Date.now();
  document.getElementById('goodNight').classList.add('asleep');
  if (!prefersReducedMotion()) await new Promise((r) => setTimeout(r, FADE_MS));
  await night.sleep();
  if (state.goodNight === night) close();
}

export function goodNightAction(action) {
  const { asleepAt } = state.goodNight;
  if (asleepAt) {
    if (Date.now() - asleepAt > STUCK_MS) close();
  } else if (action === 'confirm') fallAsleep();
  else if (action === 'cancel' || action === 'guide') close();
}

function render() {
  const el = document.getElementById('goodNight');
  const now = new Date();
  const { sessions, seconds } = playedToday(now);
  // Le dernier joué d'abord, chacun une fois
  const played = [...new Map(sessions.map((s) => [s.game_id, s])).values()].sort((a, b) => b.start - a.start);
  const last = allSessions().at(-1);
  const game = last && state.games.find((g) => g.id === last.game_id);
  const moment = momentOf(game);
  const image = (moment && moment.url) || (game && (game.hero_data_url || game.cover_data_url));
  el.innerHTML = `
    ${image ? `<img class="good-night-image" src="${escapeHtml(image)}" alt="" />` : ''}
    <div class="good-night-body">
      <h2>${escapeHtml(t(isEvening(now.getHours()) ? 'night.title' : 'night.title_day'))}</h2>
      ${
        seconds >= 60
          ? `<p class="good-night-played">${escapeHtml(t('night.played', { time: formatPlayed(seconds) }))}</p>
             <p class="good-night-games">${escapeHtml(played.slice(0, 3).map((s) => s.title).join(' · '))}</p>`
          : ''
      }
      <p class="good-night-state">${escapeHtml(t('quick.power.sleeping'))}<span class="good-night-bar" aria-hidden="true"></span></p>
    </div>
    <div class="launch-hints">
      <span class="pad-only">${padHintsHtml([['confirm', t('night.now')], ['cancel', t('common.cancel')]])}</span>
      <button type="button" class="btn-secondary pointer-only" id="btnGoodNightCancel">${escapeHtml(t('common.cancel'))}</button>
    </div>`;
  document.getElementById('btnGoodNightCancel').onclick = () => goodNightAction('cancel');
  el.classList.remove('asleep');
  el.classList.add('open');
  refreshGlyphs();
}
