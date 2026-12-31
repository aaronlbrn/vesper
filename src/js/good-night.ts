/* « Bonne nuit » : la mise en veille, l'arrêt et le redémarrage, avec un compte à rebours pour changer d'avis, puis le noir.
   Quand un jeu est ouvert, la question vient d'abord (quick-menu.ts) */
import { padHintsHtml } from './controller-help.js';
import { playSound, refreshGlyphs } from './feedback.js';
import { escapeHtml, formatPlayed } from './format.js';
import { t } from './i18n.js';
import { momentOf } from './moments.js';
import { allSessions } from './play-time.js';
import { prefersReducedMotion } from './prefs.js';
import { state } from './state.js';

export const GOOD_NIGHT_MS = 5000;
const DOUBLE_PRESS_MS = 1000; // un double appui sur « Éteindre » ne saute pas le compte
const LEAVING_MS = 8000; // Windows se ferme : l'accueil ne revient pas entre-temps
const FADE_MS = 900; // comme .good-night::after
const STUCK_MS = 3000; // toujours là dans le noir : un appui rend l'écran
const DAY_STARTS = 5; // à 1 h du matin, la soirée n'est pas finie

const STATES: Record<string, string> = {
  sleep: 'quick.power.sleeping',
  shut_down: 'quick.power.shutting_down',
  restart: 'quick.power.restarting'
};

let timer: ReturnType<typeof setTimeout> | null = null;
let ticking: ReturnType<typeof setInterval> | null = null;

/** Les parties de la journée, sans compter ce qui a été joué avant 5 h du matin */
export function playedToday(now = new Date()) {
  const start = new Date(now);
  start.setHours(DAY_STARTS, 0, 0, 0);
  if (start > now) start.setDate(start.getDate() - 1);
  const since = start.getTime() / 1000;
  const sessions = allSessions().filter((s) => s.start >= since);
  return { sessions, seconds: sessions.reduce((sum, s) => sum + s.seconds, 0) };
}

const isEvening = (hour: number) => hour >= 19 || hour < DAY_STARTS;

/** `run` met le PC en veille, l'éteint ou le redémarre, et répond `false` en cas d'échec.
    Après une veille, l'écran se referme quand elle a répondu, donc au réveil. `note` : ce qu'il faut savoir avant */
export function sayGoodNight(run: () => unknown, action = 'sleep', note = '') {
  stopTimers();
  state.goodNight = { run, action, note, startedAt: Date.now(), end: Date.now() + GOOD_NIGHT_MS, asleepAt: 0 };
  render();
  timer = setTimeout(fallAsleep, GOOD_NIGHT_MS);
  if (action !== 'sleep') ticking = setInterval(showSeconds, 250);
}

function stopTimers() {
  clearTimeout(timer!);
  clearInterval(ticking!);
}

function showSeconds() {
  const left = document.getElementById('goodNightSeconds');
  if (left && state.goodNight) left.textContent = String(Math.max(0, Math.ceil((state.goodNight.end - Date.now()) / 1000)));
}

function close() {
  stopTimers();
  state.goodNight = null;
  document.getElementById('goodNight')!.classList.remove('open', 'asleep');
}

async function fallAsleep() {
  const night = state.goodNight;
  if (!night || night.asleepAt) return;
  stopTimers();
  night.asleepAt = Date.now();
  playSound('goodNight');
  document.getElementById('goodNight')!.classList.add('asleep');
  if (!prefersReducedMotion()) await new Promise((r) => setTimeout(r, FADE_MS));
  const done = await night.run();
  if (night.action !== 'sleep' && done !== false) await new Promise((r) => setTimeout(r, LEAVING_MS));
  if (state.goodNight === night) close();
}

export function goodNightAction(action: string) {
  const { asleepAt, startedAt, action: power } = state.goodNight!;
  if (asleepAt) {
    if (Date.now() - asleepAt > STUCK_MS) close();
  } else if (action === 'confirm') {
    if (power === 'sleep' || Date.now() - startedAt >= DOUBLE_PRESS_MS) fallAsleep();
  } else if (action === 'cancel' || action === 'guide') close();
}

const BEAR_SVG = `<svg class="good-night-bear" viewBox="-10 -10 532 532" aria-hidden="true">
  <path class="gn-screen" d="M176 363h163c48 0 86-39 86-89s-38-89-89-89H176c-50 0-89 39-89 89s39 89 89 89Z"/>
  <path class="gn-body" d="M68.0 151.6L68.4 156.4L66.8 161.6L55.7 176.8L45.0 195.4L36.7 215.4L31.1 236.1L28.3 257.4L28.0 283.9L30.2 310.8L36.7 336.8L47.4 361.4L62.0 383.9L80.0 403.8L106.5 424.0L110.4 428.7L112.0 434.5L112.0 441.0L113.8 451.0L119.8 461.7L128.9 469.4L138.2 473.1L145.0 474.0L167.9 474.0L177.8 472.6L187.7 467.7L196.3 458.8L200.2 452.7L205.9 448.8L210.7 448.0L301.3 448.0L308.0 449.7L312.7 453.8L317.8 461.7L326.1 468.9L336.4 473.1L344.1 474.0L367.0 474.0L377.9 471.9L388.5 465.5L396.0 455.9L399.8 443.4L400.0 434.5L402.7 426.9L411.2 420.3L432.0 403.8L450.0 383.9L464.7 361.2L475.3 336.8L481.8 310.8L484.0 283.9L484.0 268.1L481.8 241.4L475.3 215.4L464.7 190.8L450.2 168.3L443.6 155.7L451.0 123.6L452.6 110.0L449.0 91.9L440.1 77.2L427.2 66.3L414.9 61.0L376.3 51.3L364.6 49.8L349.3 51.8L334.0 59.1L322.0 70.8L314.7 84.4L311.3 96.0L306.4 101.6L298.6 104.0L213.4 104.0L205.0 101.2L200.2 94.7L194.6 78.2L183.2 63.2L169.1 54.1L152.7 50.0L137.5 50.9L98.8 60.5L83.4 67.2L70.8 78.5L63.1 91.7L59.4 110.2L60.6 121.8L67.2 148.7ZM176 362c-50 0-88-38-88-88s38-88 85-88h163c50 0 88 38 88 88s-38 88-88 88Z"/>
  <g class="gn-asleep"><path d="M140 274h76"/><path d="M296 274h76"/></g>
  <g class="gn-awake"><path class="gn-cross" d="M195 257v-23c0-5-4-8-9-8h-17c-5 0-8 4-8 9v22h-22c-5 0-9 4-9 9v16c0 5 4 9 9 9h22v22c0 5 4 9 9 9h16c5 0 9-4 9-9v-22h22c5 0 9-4 9-9v-16c0-5-4-9-9-9Z"/><circle class="gn-button" cx="334" cy="274" r="38"/></g>
</svg>`;

function render() {
  const el = document.getElementById('goodNight');
  const { action, note } = state.goodNight!;
  const stateKey = STATES[action];
  const restarts = action === 'restart'; // on revient tout de suite : ni « Bonne nuit », ni bilan de la journée
  const now = new Date();
  const title = restarts ? stateKey : isEvening(now.getHours()) ? 'night.title' : 'night.title_day';
  const { sessions, seconds } = playedToday(now);
  // Le dernier joué d'abord, chacun une fois
  const played = [...new Map(sessions.map((s) => [s.game_id, s])).values()].sort((a, b) => b.start - a.start);
  const last = allSessions().at(-1);
  const game = last && state.games.find((g) => g.id === last.game_id);
  const moment = momentOf(game);
  const image = (moment && moment.url) || (game && (game.hero_data_url || game.cover_data_url));
  el!.innerHTML = `
    ${image ? `<img class="good-night-image" src="${escapeHtml(image)}" alt="" />` : ''}
    <div class="good-night-body">
      ${BEAR_SVG}
      <h2>${escapeHtml(t(title))}</h2>
      ${
        seconds >= 60 && !restarts
          ? `<p class="good-night-played">${escapeHtml(t('night.played', { time: formatPlayed(seconds) }))}</p>
             <p class="good-night-games">${escapeHtml(played.slice(0, 3).map((s) => s.title).join(' · '))}</p>`
          : ''
      }
      <p class="good-night-state">
        ${restarts ? '' : escapeHtml(t(stateKey))}
        ${action === 'sleep' ? '' : '<strong id="goodNightSeconds" class="good-night-count mono"></strong>'}
        <span class="good-night-bar" aria-hidden="true"></span>
        ${note ? `<span>${escapeHtml(note)}</span>` : ''}
      </p>
    </div>
    <div class="launch-hints">
      <span class="pad-only">${padHintsHtml([['confirm', t('night.now')], ['cancel', t('common.cancel')]])}</span>
      <button type="button" class="btn-secondary pointer-only" id="btnGoodNightCancel">${escapeHtml(t('common.cancel'))}</button>
    </div>`;
  (document.getElementById('btnGoodNightCancel') as HTMLButtonElement).onclick = () => goodNightAction('cancel');
  el!.setAttribute('data-i18n-aria', stateKey);
  el!.setAttribute('aria-label', t(stateKey));
  showSeconds();
  el!.classList.remove('asleep');
  el!.classList.add('open');
  refreshGlyphs();
}
